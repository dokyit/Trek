#!/usr/bin/env python3
"""The Browser's saved passwords check (macOS), against isolated Trek (browser.md,
"Passwords"). Run from the checkout after `trek-dev start` and `trek-dev open tool:browser`:

    python3 crates/trek-app/src/panels/browser/fixtures/passwords_check.py [port]

It keeps a few passwords as a save in the Browser does (`control browser passwords-add`; every
password made now, at random, and never one of the user's), then on pages it serves on
http://localhost: fills a saved password through the toolbar's key and the bar, saves a new one
after a sign-in (one step and two), and checks that a frame from another origin gets nothing.
Ends with "Browser passwords: all N checks passed." or the ones that failed (exit 1).

The isolated app's authenticator is the stand-in: `control browser passkey-uv allow|deny` stands
in for Touch ID, and the passwords' key lives in memory, never the login keychain.
"""

import json
import os
import secrets
import subprocess
import sys
import time

sys.argv, ARGV = sys.argv[:1], sys.argv[1:]
from check import HERE, check, control, dev, js, results, state, wait  # noqa: E402

PORT = int(ARGV[0]) if ARGV else 47617
SITE = f"http://localhost:{PORT}"
OTHER = f"http://127.0.0.1:{PORT}"


def fake_password():
    """A password made now: letters and digits, no shape any scanner knows."""
    return "pw-" + secrets.token_urlsafe(12).replace("-", "x").replace("_", "y")


def pw_state():
    return state().get("passwords") or {}


def front_tab():
    tabs = pw_state().get("tabs") or []
    active = state().get("active")
    return next((t for t in tabs if t.get("tab") == active), None) or (tabs[-1] if tabs else None)


def bar(kind, timeout=40):
    return wait(f"{kind} bar", lambda: (lambda b: b if b and b.get("kind") == kind else None)(pw_state().get("bar")), timeout)


def load(url):
    control("go", url)
    wait("page", lambda: js("document.readyState") == "complete" and js("typeof window.__at") in ("function", "undefined") and js("location.href") == url)


def click(element_id):
    """A click of the user's own (a trusted event) on the page's element."""
    x, y = js(f"window.__at({json.dumps(element_id)})")
    control("click-page", str(x), str(y))


def main():
    server = subprocess.Popen([sys.executable, os.path.join(HERE, "serve.py"), str(PORT)],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(0.6)
        run()
    finally:
        server.terminate()
    failed = [r for r in results if not r[1]]
    if failed:
        print(f"Browser passwords: {len(failed)} of {len(results)} checks failed: "
              + "; ".join(r[0] for r in failed))
        sys.exit(1)
    print(f"Browser passwords: all {len(results)} checks passed.")


def run():
    control("passkeys", "on")
    control("passkey-uv", "allow")
    control("passkey-delete", "localhost")
    control("passwords-clear")

    ada, grace, eve = fake_password(), fake_password(), fake_password()

    # 1. Passwords kept for this site and another.
    control("passwords-add", f"{SITE} ada@example.test {ada}")
    control("passwords-add", f"{SITE}/login grace@example.test {grace}")
    control("passwords-add", f"https://example.org ada {fake_password()}")
    listed = wait("kept", lambda: (lambda l: l if len(l) == 3 else None)(pw_state().get("list") or []))
    check("the passwords are kept, by site and account (never the password)",
          listed and sorted((e["site"], e["username"]) for e in listed)
          == sorted([("example.org", "ada"), (SITE, "ada@example.test"), (SITE, "grace@example.test")])
          and all("password" not in e for e in listed), listed)
    raw = json.dumps(state())
    check("no password appears in the Browser's state", ada not in raw and grace not in raw, "")

    # 2. A page with a password field is offered the ones saved for its origin.
    load(f"{SITE}/passwords.html")
    t = wait("fields", lambda: (lambda t: t if t and t.get("password_field") else None)(front_tab()))
    check("the page's password field is seen", t and t.get("password_field") and t.get("username_field"), t)
    check("…with the two passwords kept for this exact origin on offer",
          t and sorted(o["username"] for o in t.get("offers") or []) == ["ada@example.test", "grace@example.test"]
          and all(o["fill"] == "Exact" for o in t.get("offers") or []), t)
    check("nothing is filled before the user asks", js("document.getElementById('password').value") == "", "")

    # 3. Fill: the toolbar's key, the account, Touch ID (the stand-in says no first).
    control("password", "offer")
    b = bar("fill")
    check("the key asks which account, naming the site", b and "localhost" in (b.get("headline") or "")
          and b.get("yes") and len(b.get("yes")) == 2, b)
    control("passkey-uv", "deny")
    control("password", "yes 0")
    time.sleep(1.5)
    check("a refused Touch ID fills nothing", js("document.getElementById('password').value") == "", "")
    control("passkey-uv", "allow")
    control("password", "offer")
    bar("fill")
    names = (pw_state().get("bar") or {}).get("yes") or []
    pick = next((i for i, n in enumerate(names) if n.startswith("ada@")), 0)
    control("password", f"yes {pick}")
    filled = wait("filled", lambda: js(f"document.getElementById('password').value === {json.dumps(ada)}"), 30)
    check("Touch ID, then the page has the account and its password", filled
          and js("document.getElementById('email').value") == "ada@example.test", "")
    check("…and Trek marks the tab filled (an agent's script there asks the user)",
          (front_tab() or {}).get("filled") is True, front_tab())
    check("…and the password was last used now",
          any(e["username"] == "ada@example.test" and e["used"] for e in pw_state().get("list") or []), "")
    click("go")
    time.sleep(1.5)
    check("signing in with the filled password offers no save", (pw_state().get("bar") or {}).get("kind") != "save",
          pw_state().get("bar"))

    # 4. Save after a sign-in the user makes.
    load(f"{SITE}/passwords.html?auto=mallory@example.test")
    wait("the page's own submit", lambda: js("window.__pw.submitted"), 10)
    time.sleep(1.5)
    check("a submission the page's script made up offers nothing", (pw_state().get("bar") or {}).get("kind") != "save",
          pw_state().get("bar"))
    load(f"{SITE}/passwords.html?new")
    js("document.getElementById('email').value = 'eve@example.test', document.getElementById('password').value = %s, true" % json.dumps(eve))
    click("go")
    b = bar("save")
    check("the user's own sign-in offers to save, naming account and site",
          b and "eve@example.test" in (b.get("headline") or "") and "localhost" in (b.get("headline") or ""), b)
    control("password", "yes")
    wait("saved", lambda: any(e["username"] == "eve@example.test" for e in pw_state().get("list") or []))
    check("…and Save keeps it", any(e["username"] == "eve@example.test" for e in pw_state().get("list") or []), "")
    js("document.getElementById('password').value = %s, true" % json.dumps(fake_password()))
    click("go")
    b = bar("save")
    check("a changed password offers to update", b and "pdate" in (b.get("headline") or "") + str(b.get("yes")), b)
    control("password", "no")

    # 5. Two steps: the account, then the password on its own.
    load(f"{SITE}/passwords.html?step=1")
    js("document.getElementById('email').value = 'kai@example.test', true")
    click("go")
    wait("second step", lambda: js("!!document.getElementById('password')"))
    js("document.getElementById('password').value = %s, true" % json.dumps(fake_password()))
    click("go")
    b = bar("save")
    check("a two-step sign-in offers to save under the account from the first step",
          b and "kai@example.test" in (b.get("headline") or ""), b)
    control("password", "no")

    # 6. A frame from another origin: no offer, no fields seen.
    load(f"{SITE}/passwords.html?frame={OTHER}")
    time.sleep(2)
    t = front_tab() or {}
    check("a password field in another origin's frame is not seen", not t.get("password_field"), t)
    check("…and nothing is offered", not (t.get("offers") or []), t)

    # 7. Another origin of the same host is not this one.
    load(f"{OTHER}/passwords.html")
    t = wait("fields", lambda: (lambda t: t if t and t.get("password_field") else None)(front_tab()))
    check("passwords for localhost aren't offered on 127.0.0.1", t and not t.get("offers"), t)

    # 8. An agent on a page Trek filled: its outline shows dots, its script asks the user.
    agent(ada)


def last_answer(words):
    """The newest thread item with `words` in it (the mock agent's answer)."""
    import sqlite3
    status = json.loads(dev("status"))
    db = sqlite3.connect(f"file:{os.path.join(status['data_dir'], 'trek.sqlite')}?mode=ro", uri=True)
    try:
        for (row,) in db.execute("SELECT data FROM items ORDER BY rowid DESC LIMIT 40"):
            text = row if isinstance(row, str) else row.decode(errors="replace")
            if words in text:
                return text
    finally:
        db.close()
    return None


def agent(password):
    status = json.loads(dev("status"))
    project = os.path.join(os.path.dirname(os.path.dirname(status["runtime_dir"])), "trek-passwords-check")
    os.makedirs(project, exist_ok=True)
    load(f"{SITE}/passwords.html")
    wait("fields", lambda: (front_tab() or {}).get("offers"))
    control("password", "offer")
    bar("fill")
    names = (pw_state().get("bar") or {}).get("yes") or []
    control("password", f"yes {next((i for i, n in enumerate(names) if n.startswith('ada@')), 0)}")
    wait("filled", lambda: (front_tab() or {}).get("filled"), 30)
    time.sleep(9)  # the "filled" toast goes before the card's buttons are wanted
    dev("project", project)
    dev("send", "--no-wait", "mock:browser eval")
    denied = wait("the card", lambda: _try(lambda: dev("control", "click", "deny")), 90)
    check("an agent's script on the filled page waits on the user's approval card", denied, "")
    dev("control", "--timeout", "120", "wait", "idle", "60000")
    answer = wait("answer", lambda: last_answer("Outline:"), 30) or ""
    check("…and, refused there, it gets nothing", "Script refused" in answer, answer[-400:])
    check("the agent's outline of the page shows the password as dots, never itself",
          "•" in answer and password not in answer, answer[:600])
    check("nothing the agent got holds the password", password not in answer, "")

    # 9. That agent's script (refused or not) means: no fill on this page until it reloads.
    load(f"{SITE}/passwords.html")
    wait("fields", lambda: (front_tab() or {}).get("offers"))
    dev("send", "--no-wait", "mock:browser eval")
    wait("the card", lambda: _try(lambda: dev("control", "click", "deny")), 90)
    dev("control", "--timeout", "120", "wait", "idle", "60000")
    control("password", "offer")
    b = bar("reload")
    check("after an agent's script on the page, the key asks for a reload before any fill",
          b and b.get("yes") == ["Reload"], pw_state().get("bar"))
    control("password", "yes")
    wait("reloaded", lambda: (lambda t: t if t and t.get("offers") else None)(front_tab()), 30)
    control("password", "offer")
    check("…and after the reload it fills again", bar("fill"), pw_state().get("bar"))
    control("password", "no")


def _try(f):
    try:
        f()
        return True
    except RuntimeError:
        return None


if __name__ == "__main__":
    main()
