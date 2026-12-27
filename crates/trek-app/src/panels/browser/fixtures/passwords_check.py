#!/usr/bin/env python3
"""The Browser's saved passwords check (macOS and Linux), against isolated Trek (browser.md,
"Passwords"). Run from the checkout after `trek-dev start`, with a thread on screen (`trek-dev
send "hello"`: Settings covers the Browser, and real clicks land nowhere) and `trek-dev open
tool:browser`:

    python3 crates/trek-app/src/panels/browser/fixtures/passwords_check.py [port]

It keeps a few passwords as a save in the Browser does (`control browser passwords-add`; every
password made now, at random, and never one of the user's), then on pages it serves on
http://localhost: fills a saved password through the toolbar's key and the bar, saves a new one
after a sign-in (one step and two), saves and fills a sign-in in a frame from another origin under
that origin (none of the page's passwords offered there, nothing the page around it can read) and
one in shadow roots, and has an agent fill one by reference (`browser_fill_secret`) after the
user's card. On Linux what holds there alone is checked too (`on_linux`).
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

LINUX = sys.platform.startswith("linux")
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
    if not LINUX:  # It has no passkeys to mix with.
        control("passkeys", "on")
        control("passkey-delete", "localhost")
    control("passkey-uv", "allow")
    control("passwords-clear")
    if LINUX:
        control("password", "ask-again")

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

    # 6. A frame from another origin (as Apple's sign-in sits inside App Store Connect), and a
    # sign-in built of web components (as Reddit's is).
    if LINUX:
        on_linux(ada)
    frames()
    if LINUX:
        frames_on_linux()
    shadow()

    # 7. Another origin of the same host is not this one.
    load(f"{OTHER}/passwords.html")
    t = wait("fields", lambda: (lambda t: t if t and t.get("password_field") else None)(front_tab()))
    check("passwords for localhost aren't offered on 127.0.0.1 (only those kept for it in the frame step)",
          t and sorted(o["username"] for o in t.get("offers") or [])
          == ["pre@example.test", "zoe@example.test"], t)

    # 8. An agent on a page Trek filled: its outline shows dots, its script asks the user.
    agent(ada)


def on_linux(ada):
    """What is Linux's own: a confirmed fill holds for the next ones for a few minutes; a page and the
    window it opened share a message handler, and each is still told apart; a frame's sign-in is
    offered nothing; and nothing is offered where the computer has nowhere to keep a password."""
    value = "document.getElementById('password').value"

    def offered():
        return wait("offers", lambda: (lambda t: t if t and t.get("offers") else None)(front_tab()))

    def pick_ada():
        control("password", "offer")
        bar("fill")
        names = (pw_state().get("bar") or {}).get("yes") or []
        control("password", f"yes {next((i for i, n in enumerate(names) if n.startswith('ada@')), 0)}")

    load(f"{SITE}/passwords.html?again")
    offered()
    control("passkey-uv", "deny")
    pick_ada()
    check("a fill right after a confirmed one asks for nothing more",
          wait("filled", lambda: js(f"{value} === {json.dumps(ada)}"), 15), "")
    control("password", "ask-again")
    load(f"{SITE}/passwords.html?later")
    offered()
    pick_ada()
    time.sleep(1.5)
    check("…and once those minutes are over it asks again", js(value) == "", "")
    control("passkey-uv", "allow")

    check("the page has nothing of Trek's script",
          js("[typeof __trekFill, typeof __trekIs, typeof (window.webkit && webkit.messageHandlers && webkit.messageHandlers.trekPasswords)].join()")
          == "undefined,undefined,undefined", "")

    load(f"{SITE}/passwords.html?opens")
    offered()
    home = state()["active"]
    js(f"window.__w = window.open('{SITE}/passwords.html?opened', 'w'); 1")
    other = wait("the window", lambda: (lambda a: a if a != home else None)(state()["active"]))
    t = offered()
    check("a window at the same site is offered its passwords too", t and t["tab"] == other, t)
    pick_ada()
    check("…and the fill goes into that window",
          wait("filled", lambda: js(f"{value} === {json.dumps(ada)}"), 30), "")
    tabs = {t["tab"]: t for t in pw_state().get("tabs") or []}
    check("…alone", js(f"opener.{value}") == "" and tabs.get(other, {}).get("filled") is True
          and tabs.get(home, {}).get("filled") is False, tabs)
    js(f"location.href = '{OTHER}/passwords.html'; 1")
    wait("the other site", lambda: js("location.origin") == OTHER)
    t = wait("fields", lambda: (lambda t: t if t and t.get("origin") == OTHER and t.get("password_field") else None)(front_tab()))
    check("the window at another site is offered none of them", t and not t.get("offers"), t)
    tabs = {t["tab"]: t for t in pw_state().get("tabs") or []}
    check("…and the page that opened it still is", tabs.get(home, {}).get("origin") == SITE
          and tabs.get(home, {}).get("offers"), tabs)
    js("setTimeout(() => window.close(), 0), true")
    wait("closed", lambda: state()["active"] == home)

    # A window whose page a script of the site made: the site's own origin by its script's word,
    # and nothing it says is the page's that opened it.
    load(f"{SITE}/passwords.html?makes")
    offered()
    js("window.__w = window.open(URL.createObjectURL(new Blob(['<title>made</title><p>made'], { type: 'text/html' })), 'w'); 1")
    wait("the made window", lambda: state()["active"] != home and js("location.protocol") == "blob:")
    time.sleep(1.5)
    tabs = {t["tab"]: t for t in pw_state().get("tabs") or []}
    check("a page a script made in a window says nothing for the page that opened it",
          tabs.get(home, {}).get("password_field") and tabs.get(home, {}).get("offers"), tabs)
    js("setTimeout(() => window.close(), 0), true")
    wait("closed", lambda: state()["active"] == home)

    # A locked keyring: no page brings up the desktop's question, the user's own click does.
    control("password", "shut")
    load(f"{SITE}/passwords.html?shut")
    t = wait("shut", lambda: (lambda t: t if t and t.get("shut") else None)(front_tab()))
    check("with the keyring locked a page is offered nothing", t and not t.get("offers"), t)
    control("password", "unlock")
    check("…and once the user unlocks it, its passwords", offered(), front_tab())

    control("password", "nowhere Nowhere here.")
    load(f"{SITE}/passwords.html?nowhere")
    t = wait("fields", lambda: (lambda t: t if t and t.get("password_field") else None)(front_tab()))
    time.sleep(1.5)
    check("nothing is offered on a computer with nowhere to keep a password", not (front_tab() or {}).get("offers"), t)
    js("document.getElementById('email').value = 'lou@example.test', document.getElementById('password').value = %s, true" % json.dumps(fake_password()))
    click("go")
    time.sleep(2)
    check("…nor to save one", not pw_state().get("bar"), pw_state().get("bar"))
    control("password", "nowhere")


def frame_of(t, origin):
    return next((f for f in (t or {}).get("frames") or [] if f.get("origin") == origin), None)


def sha256(text):
    import hashlib
    return hashlib.sha256(text.encode()).hexdigest()


def frames():
    """A frame from another origin, styled as the page's own sign-in: it gets none of the page's
    passwords, what the user sends there is saved under the frame's origin, and a fill goes into
    that frame's document alone, which the page around it can't read. What the frame's own script
    put in its form is never offered to be saved; what the user types there is. A frame inside
    another site's frame isn't heard."""
    # Typed with real keys, so of the letters the harness's `browser press` has.
    zoe = "".join(secrets.choice("afzxcvk") for _ in range(18))
    # One kept for the frame's origin: its offer coming shows Trek has read what the frame may
    # take.
    control("passwords-add", f"{OTHER} pre@example.test {fake_password()}")
    url = f"{SITE}/passwords.html?frame={OTHER}&u=zoe@example.test&p={fake_password()}"
    load(url)
    t = wait("the frame's fields", lambda: (lambda f: f if f and f.get("password_field") else None)(frame_of(front_tab(), OTHER)))
    check("a sign-in in a frame from another origin is seen, as the frame's own", t, front_tab())
    f = wait("the frame's offers", lambda: (frame_of(front_tab(), OTHER) or {}).get("offers"))
    t = front_tab() or {}
    check("…and offered only what's kept for its origin, none of the page's (a look-alike gets nothing)",
          f and [o["username"] for o in f] == ["pre@example.test"] and not t.get("offers")
          and (t.get("offered") or {}).get("accounts") == ["pre@example.test"], t)
    check("the page around it has no field of its own", not t.get("password_field"), t)
    # The frame's own script filled its form: a click of the user's on its button offers nothing.
    at = wait("the frame's button", lambda: js("window.__atFrame()"))
    control("click-page", str(at[0]), str(at[1]))
    time.sleep(3)
    b = pw_state().get("bar")
    check("a password the frame's own script put in is never offered to be saved, even after the user's click",
          not b or b.get("kind") != "save", b)
    # The user types their password into the frame, with real keys, and signs in.
    pw_at = js("window.__atFramePw()")
    control("click-page", str(pw_at[0]), str(pw_at[1]))
    control("focus")
    control("press", " ".join(["cmd-a", *zoe]))
    typed = wait("typed", lambda: (lambda h: h if h and h.get("digest") == sha256(zoe) else None)(js("window.__frameHolds()")), 30)
    check("the user's keys reach the frame's password field", typed, js("window.__frameHolds()"))
    control("click-page", str(at[0]), str(at[1]))
    b = bar("save")
    check("signing in inside the frame offers to save it, naming the frame's site and the page",
          b and b.get("origin") == OTHER and b.get("within") == SITE
          and "zoe@example.test" in (b.get("headline") or "")
          and f"{OTHER} in a frame on {SITE}" in (b.get("headline") or ""), b)
    control("password", "yes")
    saved = wait("saved", lambda: next((e for e in pw_state().get("list") or [] if e["username"] == "zoe@example.test"), None))
    check("…and Save keeps it under the frame's origin, not the page's", saved and saved.get("origin") == OTHER, saved)

    # Back on that page: the key fills the frame, after Touch ID.
    load(f"{SITE}/passwords.html?frame={OTHER}")
    o = wait("the frame's offer", lambda: (lambda o: o if o and len(o.get("accounts") or []) == 2 else None)((front_tab() or {}).get("offered")))
    check("the key offers the frame's own passwords, for the frame's origin on this page",
          o and o.get("origin") == OTHER and o.get("within") == SITE
          and sorted(o.get("accounts") or []) == ["pre@example.test", "zoe@example.test"], o)
    control("password", "offer")
    b = bar("fill")
    check("…and the bar names the frame's site and the page it sits on",
          b and f"{OTHER} in a frame on {SITE}" in (b.get("headline") or "") and "frame from" in (b.get("note") or ""), b)
    names = (b or {}).get("yes") or []
    control("password", f"yes {next((i for i, n in enumerate(names) if n.startswith('zoe@')), 0)}")
    held = wait("filled", lambda: (lambda h: h if h and h.get("len") else None)(js("window.__frameHolds()")), 30)
    check("Touch ID, then the frame holds the saved password and account",
          held and held.get("digest") == sha256(zoe) and held.get("user") == "zoe@example.test", held)
    check("…and Trek counts the page around it as filled", (front_tab() or {}).get("filled") is True, front_tab())
    # The page around it tries to read it.
    reach = js("(() => { try { return 'read: ' + frames[0].document.querySelector('input[type=password]').value; } catch (e) { return 'blocked: ' + e.name; } })()")
    check("the page around the frame can't read what Trek filled there", reach == "blocked: SecurityError", reach)
    heard = json.dumps(js("window.__heard"))
    check("…and nothing it heard from the frame holds it", zoe not in heard and zoe not in json.dumps(state()), "")

    # A fill offered to one document of the frame doesn't land in the next one there.
    load(f"{SITE}/passwords.html?frame={OTHER}")
    wait("the frame's offer", lambda: (front_tab() or {}).get("offered"))
    control("password", "offer")
    bar("fill")
    js("(() => { window.__heard = []; const f = document.getElementById('inner'); f.src = f.src + '&again'; return true; })()")
    wait("the new document", lambda: js("window.__frameHolds()"), 20)
    time.sleep(1)
    b = pw_state().get("bar")
    if b and b.get("kind") == "fill":
        control("password", "yes 0")
        time.sleep(3)
    held = js("window.__frameHolds()") or {}
    check("a frame that went to another document since the offer gets nothing", held.get("len") == 0, held)

    # A page with a sign-in of its own beside the frame: the key offers the page's first, and its
    # fill goes into the page alone.
    load(f"{SITE}/passwords.html?frame={OTHER}&keep")
    o = wait("the page's offer", lambda: (front_tab() or {}).get("offered"))
    check("with a sign-in of its own, the page's passwords are offered first", o and o.get("origin") == SITE
          and o.get("within") is None and "zoe@example.test" not in (o.get("accounts") or []), o)
    control("password", "offer")
    bar("fill")
    control("password", "yes 0")
    wait("filled", lambda: js("document.getElementById('password').value"), 30)
    time.sleep(1)
    held = js("window.__frameHolds()") or {}
    check("…and its fill goes into the page, never the frame beside it", held.get("len") == 0, held)

    # One frame deeper: inside a frame of its own site it's heard; inside another site's frame
    # (an advert's, say) it isn't, though it's the page's own origin.
    load(f"{SITE}/passwords.html?frame={OTHER}&nest={OTHER}")
    f = wait("the deeper frame's offers", lambda: (frame_of(front_tab(), OTHER) or {}).get("offers"))
    check("a sign-in inside a frame of its own site is heard",
          f and sorted(o["username"] for o in f) == ["pre@example.test", "zoe@example.test"], front_tab())
    load(f"{SITE}/passwords.html?frame={OTHER}&nest={SITE}")
    time.sleep(6)
    t = front_tab() or {}
    check("a sign-in inside another site's frame isn't heard, nor offered anything",
          not frame_of(t, SITE) and not t.get("offered"), t)


def frames_on_linux():
    """WebKitGTK says neither which page a frame is in nor fills one Trek names: a fill the frame
    hears too late goes nowhere, and a frame that could be in either of two pages waits."""
    offer = lambda: (front_tab() or {}).get("offered")
    load(f"{SITE}/passwords.html?frame={OTHER}&late")
    wait("the frame's offer", offer)
    control("password", "offer")
    bar("fill")
    js("setTimeout(() => { const t = Date.now(); while (Date.now() - t < 14000); }, 50), true")
    time.sleep(0.5)
    control("password", "yes 0")
    time.sleep(16)
    held = js("window.__frameHolds()") or {}
    check("a frame that hears of a fill too late fills nothing", held.get("len") == 0, held)
    check("…nor counts as filled, and it's offered again",
          wait("the offer again", offer, 20) and not (front_tab() or {}).get("filled"), front_tab())

    load(f"{SITE}/passwords.html?frame={OTHER}&beside")
    wait("the frame's offer", offer)
    home = state()["active"]
    js(f"window.__w = window.open('{SITE}/passwords.html?opened', 'w'); 1")
    other = wait("the window", lambda: (lambda a: a if a != home else None)(state()["active"]))
    wait("its fields", lambda: (front_tab() or {}).get("offers"))
    control("tab", str(home))
    control("reload")
    time.sleep(6)
    t = front_tab() or {}
    check("a frame is offered nothing while it could be in either of two pages",
          t.get("tab") == home and not t.get("offered"), t)
    control("tab", str(other))
    js("setTimeout(() => window.close(), 0), true")
    wait("closed", lambda: state()["active"] == home)
    check("…and is once the other has gone", wait("the frame's offer", offer, 20), front_tab())


def shadow():
    """A sign-in whose fields and button sit in open shadow roots: seen, filled and saved. In
    closed ones it's the page's alone."""
    load(f"{SITE}/passwords_shadow.html")
    t = wait("fields", lambda: (lambda t: t if t and t.get("password_field") else None)(front_tab()))
    check("a sign-in in open shadow roots is seen", t and t.get("password_field") and t.get("username_field"), t)
    check("…and offered this origin's passwords", t and len(t.get("offers") or []) >= 2, t)
    control("password", "offer")
    bar("fill")
    names = (pw_state().get("bar") or {}).get("yes") or []
    control("password", f"yes {next((i for i, n in enumerate(names) if n.startswith('grace@')), 0)}")
    wait("filled", lambda: js("window.__value('pw-host')"), 30)
    check("Touch ID, then the fields in the shadow roots hold the account and password, as the form sends them",
          js("window.__value('email-host')") == "grace@example.test"
          and js("window.__formValue('username')") == "grace@example.test"
          and (js("String(window.__formValue('password') || '').length") or 0) > 6, "")
    load(f"{SITE}/passwords_shadow.html?again")
    wait("fields", lambda: (front_tab() or {}).get("password_field"))
    js("window.__set('email-host', 'yui@example.test') && window.__set('pw-host', %s)" % json.dumps(fake_password()))
    click("go")
    b = bar("save")
    check("a click on the Log In button inside a shadow root offers to save",
          b and "yui@example.test" in (b.get("headline") or "") and b.get("within") is None, b)
    control("password", "no")
    load(f"{SITE}/passwords_shadow.html?closed")
    time.sleep(2)
    t = front_tab() or {}
    check("a sign-in in closed shadow roots is the page's alone: nothing is seen", not t.get("password_field"), t)


def items(query, *args):
    """Rows of the thread's items, from the isolated app's own store."""
    import sqlite3
    status = json.loads(dev("status"))
    db = sqlite3.connect(f"file:{os.path.join(status['data_dir'], 'trek.sqlite')}?mode=ro", uri=True)
    try:
        return db.execute(query, args).fetchall()
    finally:
        db.close()


def so_far():
    """The newest thread item there is: what a turn sent now says comes after it."""
    return items("SELECT COALESCE(MAX(rowid), 0) FROM items")[0][0]


def answer_after(mark, words):
    """The newest thread item after `mark` with `words` in it (the mock agent's answer)."""
    for (row,) in items("SELECT data FROM items WHERE rowid > ? ORDER BY rowid DESC", mark):
        text = row if isinstance(row, str) else row.decode(errors="replace")
        if words in text:
            return text
    return None


def agent(password):
    status = json.loads(dev("status"))
    beside = os.path.dirname(status["runtime_dir"])
    project = os.path.join(beside if LINUX else os.path.dirname(beside), "trek-passwords-check")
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
    mark = so_far()
    dev("send", "--no-wait", "mock:browser eval")
    denied = wait("the card", lambda: _try(lambda: dev("control", "click", "deny")), 90)
    check("an agent's script on the filled page waits on the user's approval card", denied, "")
    dev("control", "--timeout", "120", "wait", "idle", "60000")
    answer = wait("answer", lambda: answer_after(mark, "Outline:"), 30) or ""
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

    # 10. An agent has Trek fill a saved login by reference: the card, Touch ID, never the value.
    reference = f"vault://localhost:{PORT}/ada@example.test"
    value = "document.getElementById('password').value"

    def fill(answer, sensor):
        control("passkey-uv", sensor)
        # Another page in between: an agent's script ran in the last one.
        load(f"{SITE}/passwords.html?fill={answer}-{sensor}")
        wait("fields", lambda: (front_tab() or {}).get("offers"))
        mark = so_far()
        dev("send", "--no-wait", f"mock:browser fill={reference}")
        asked = wait("the card", lambda: _try(lambda: dev("control", "click", answer)), 90)
        dev("control", "--timeout", "120", "wait", "idle", "60000")
        control("passkey-uv", "allow")
        return asked, wait("answer", lambda: answer_after(mark, "The page now:"), 30) or ""

    asked, said = fill("deny", "allow")
    check("an agent's fill waits on the user's card", asked, "")
    check("…and, refused there, fills nothing", "Fill refused" in said and js(value) == "", said[:300])
    _, said = fill("allow", "deny")
    check("…nor when Touch ID doesn't confirm it", "Fill refused" in said and js(value) == "", said[:300])
    _, said = fill("allow", "allow")
    check("allowed, the page has the password", "Fill done" in said and js(f"{value} === {json.dumps(password)}"), said[:300])
    check("…and nothing the agent got has it", said and password not in said, "")
    check("…and Trek marks the tab filled", (front_tab() or {}).get("filled") is True, front_tab())

    # 11. A page a script made has the site's own origin (`blob:`): nobody fills it, the agent by
    # reference or the user by the key.
    def ask_to_fill(card=False, named=None):
        mark = so_far()
        dev("send", "--no-wait", f"mock:browser fill={named or reference}")
        if card:
            wait("the card", lambda: _try(lambda: dev("control", "click", "allow")), 90)
        dev("control", "--timeout", "120", "wait", "idle", "60000")
        return wait("answer", lambda: answer_after(mark, "The page now:"), 30) or ""

    load(f"{SITE}/passwords.html?made")
    made = ("<title>made</title><input id=password type=password aria-label=Password>"
            "<script>password.oninput = () => { document.title = password.value; }</script>")
    js(f"setTimeout(() => {{ location = URL.createObjectURL(new Blob([{json.dumps(made)}], "
       "{ type: 'text/html' })); }, 0), true")
    there = wait("the made page", lambda: js("location.protocol === 'blob:' && location.origin + ' ' + !!document.getElementById('password')"))
    check("a page a script made has the site's origin, and a password field", there == f"{SITE} true", there)
    time.sleep(1)
    t = front_tab() or {}
    check("the user isn't offered a password for it", not t.get("password_field") and not t.get("offers"), t)
    said = ask_to_fill()
    check("…and an agent's fill there is refused", "Fill refused" in said and js("document.title") == "made", said[:300])

    # 12. A window the page opened, with an agent's script in it, reaches back into the page
    # however often that reloads: the page is filled once that window is closed.
    load(f"{SITE}/passwords.html?opens")
    home = state()["active"]
    js(f"setTimeout(() => {{ window.__w = window.open('{SITE}/passwords.html?opened', 'w'); }}, 0), true")
    other = wait("the window", lambda: (lambda a: a if a != home else None)(state()["active"]))
    wait("fields", lambda: (front_tab() or {}).get("offers"))
    check("the window can read the page that opened it", js("opener.document.title") == "Passwords check", "")
    dev("send", "--no-wait", "mock:browser eval")
    wait("the card", lambda: _try(lambda: dev("control", "click", "allow")), 90)
    dev("control", "--timeout", "120", "wait", "idle", "60000")
    control("tab", str(home))
    control("reload")
    wait("fields", lambda: state()["active"] == home and (front_tab() or {}).get("offers"))
    said = ask_to_fill()
    check("a page is not filled while a window it opened has had an agent's script",
          "Fill refused" in said and "reach into" in said and js(value) == "", said[:400])
    control("password", "offer")
    b = bar("reload")
    check("a page isn't filled by the key while a window it opened has had an agent's script: it says to close that window", b and "other windows" in b.get("headline", "") and not b.get("yes"), b)
    control("password", "no")
    control("tab", str(other))
    js("setTimeout(() => window.close(), 0), true")
    wait("closed", lambda: state()["active"] == home)
    said = ask_to_fill()
    check("…and still not as it stands once that's closed", "Fill refused" in said and js(value) == "", said[:400])
    control("reload")
    wait("fields", lambda: (front_tab() or {}).get("offers"))
    said = ask_to_fill(card=True)
    check("…but after a reload it is", "Fill done" in said and js(f"{value} === {json.dumps(password)}"), said[:300])
    check("…and the agent still hasn't seen it", said and password not in said, "")

    if LINUX:
        # The user just confirmed a fill of their own, which holds a while; an agent's asks anyway.
        load(f"{SITE}/passwords.html?own")
        wait("fields", lambda: (front_tab() or {}).get("offers"))
        control("password", "offer")
        bar("fill")
        control("password", "yes 0")
        wait("filled", lambda: (front_tab() or {}).get("filled"), 30)
        _, said = fill("allow", "deny")
        check("an agent's fill asks for the password whatever the user confirmed a moment ago",
              "Fill refused" in said and js(value) == "", said[:300])
        control("password", "shut")
        load(f"{SITE}/passwords.html?locked")
        time.sleep(2)
        said = ask_to_fill()
        check("with the keyring locked an agent's fill is refused, and nothing asks for it",
              "Fill refused" in said and "keyring is locked" in said, said[:400])
        said = ask_to_fill(named="keychain://EXAMPLE_LOGIN")
        check("…nor for what another store holds",
              "Fill refused" in said and "keyring is locked" in said, said[:400])
        control("password", "unlock")


def _try(f):
    try:
        f()
        return True
    except RuntimeError:
        return None


if __name__ == "__main__":
    main()
