#!/usr/bin/env python3
"""The Browser's saved passwords and imported passkeys check (macOS), against isolated Trek
(browser.md, "Passwords"). Run from the checkout after `trek-dev start` and
`trek-dev open tool:browser`:

    python3 crates/trek-app/src/panels/browser/fixtures/passwords_check.py [port]

It writes other managers' exports of its own into a private temporary folder (an Apple Passwords
CSV, a Bitwarden JSON with a passkey in it, and a password-protected Bitwarden JSON; every
password and key made now, at random, and never one of the user's), imports them as Settings ›
Passwords & Passkeys does (`control browser passwords-import`), then on pages it serves on
http://localhost: signs in with the imported passkey (the page checks the signature against the
key it was told about), fills a saved password through the toolbar's key and the bar, saves a new
one after a sign-in (one step and two), and checks that a frame from another origin gets
nothing. Ends with "Browser passwords: all N checks passed." or the ones that failed (exit 1).

The isolated app's authenticator is the stand-in: `control browser passkey-uv allow|deny` stands
in for Touch ID, and the passwords' key lives in memory, never the login keychain.
"""

import base64
import json
import os
import secrets
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

sys.argv, ARGV = sys.argv[:1], sys.argv[1:]
from check import HERE, check, control, dev, js, results, state, wait  # noqa: E402

PORT = int(ARGV[0]) if ARGV else 47617
SITE = f"http://localhost:{PORT}"
OTHER = f"http://127.0.0.1:{PORT}"


def b64u(b):
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode()


def fake_password():
    """A password made now: letters and digits, no shape any scanner knows."""
    return "pw-" + secrets.token_urlsafe(12).replace("-", "x").replace("_", "y")


def openssl(*args, data=None):
    return subprocess.run(["openssl", *args], input=data, capture_output=True, check=True).stdout


def new_p256():
    """A P-256 key made now: (PKCS#8 DER, SubjectPublicKeyInfo DER)."""
    pem = openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout")
    pkcs8 = openssl("pkcs8", "-topk8", "-nocrypt", "-outform", "DER", data=pem)
    spki = openssl("pkey", "-pubout", "-outform", "DER", data=pem)
    return pkcs8, spki


def hmac256(key, data):
    import hmac
    import hashlib
    return hmac.new(key, data, hashlib.sha256).digest()


def enc_string(plain, enc_key, mac_key):
    """Bitwarden's EncString type 2: AES-256-CBC, then HMAC-SHA256 over iv ‖ ciphertext."""
    iv = os.urandom(16)
    ct = openssl("enc", "-aes-256-cbc", "-K", enc_key.hex(), "-iv", iv.hex(), data=plain)
    return "2." + "|".join(base64.b64encode(x).decode() for x in (iv, ct, hmac256(mac_key, iv + ct)))


def protect(doc, password):
    """`doc` as Bitwarden's password-protected export (PBKDF2-SHA256)."""
    import hashlib
    salt = secrets.token_urlsafe(16)
    iterations = 600_000
    key = hashlib.pbkdf2_hmac("sha256", password.encode(), salt.encode(), iterations, 32)
    enc_key, mac_key = hmac256(key, b"enc\x01"), hmac256(key, b"mac\x01")
    return {
        "encrypted": True, "passwordProtected": True, "salt": salt,
        "kdfType": 0, "kdfIterations": iterations,
        "encKeyValidation_DO_NOT_EDIT": enc_string(str(uuid.uuid4()).encode(), enc_key, mac_key),
        "data": enc_string(json.dumps(doc).encode(), enc_key, mac_key),
    }


def write(folder, name, text):
    path = os.path.join(folder, name)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as f:
        f.write(text)
    return path


def pw_state():
    return state().get("passwords") or {}


def imported(timeout=90):
    """The import's end (done, failed or a password asked for)."""
    return wait("import", lambda: (lambda s: s if s.get("stage") not in (None, "working", "idle") else None)(
        pw_state().get("import") or {}), timeout)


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
    folder = tempfile.mkdtemp(prefix="trek-passwords-check-")
    try:
        time.sleep(0.6)
        run(folder)
    finally:
        server.terminate()
        shutil.rmtree(folder, ignore_errors=True)
    failed = [r for r in results if not r[1]]
    if failed:
        print(f"Browser passwords: {len(failed)} of {len(results)} checks failed: "
              + "; ".join(r[0] for r in failed))
        sys.exit(1)
    print(f"Browser passwords: all {len(results)} checks passed.")


def run(folder):
    control("passkeys", "on")
    control("passkey-uv", "allow")
    control("passkey-delete", "localhost")
    control("passwords-clear")

    ada, grace, eve = fake_password(), fake_password(), fake_password()

    # 1. Apple Passwords' CSV: two usable rows, one app-only row left out.
    apple = write(folder, "Passwords.csv",
                  "Title,URL,Username,Password,Notes,OTPAuth\n"
                  f"localhost,{SITE}/,ada@example.test,{ada},,\n"
                  f"Example,https://example.org/login,ada,{fake_password()},a note,\n"
                  f"App,androidapp://com.example,ada,{fake_password()},,\n")
    control("passwords-import", apple)
    s = imported()
    check("Apple Passwords' export imports", s.get("stage") == "done", s)
    check("…saying what came in and what was left out",
          "From Apple Passwords: 2 passwords added" in (s.get("says") or "")
          and "Left out" in (s.get("says") or ""), s)
    check("…and that the file is plain text, still there to move to the Trash",
          s.get("plain") is True and s.get("file_exists") is True, s)
    listed = pw_state().get("list") or []
    check("the two passwords are kept, by site and account (never the password)",
          sorted((e["site"], e["username"]) for e in listed)
          == [("example.org", "ada"), (SITE, "ada@example.test")]
          and all("password" not in e for e in listed), listed)
    raw = json.dumps(state())
    check("no password appears in the Browser's state", ada not in raw, "")

    # 2. Bitwarden's JSON: a login with a passkey in it.
    pkcs8, spki = new_p256()
    cred_id = uuid.uuid4()
    user_handle = os.urandom(16)
    doc = {"encrypted": False, "folders": [], "items": [{
        "type": 1, "name": "localhost", "notes": None,
        "login": {
            "username": "grace@example.test", "password": grace,
            "uris": [{"uri": SITE}],
            "fido2Credentials": [{
                "credentialId": str(cred_id), "keyType": "public-key", "keyAlgorithm": "ECDSA",
                "keyCurve": "P-256", "keyValue": b64u(pkcs8), "rpId": "localhost",
                "userHandle": b64u(user_handle), "userName": "grace@example.test",
                "userDisplayName": "Grace", "rpName": "Passkeys check", "counter": "7",
                "discoverable": "true", "creationDate": "2026-11-01T10:00:00.000Z",
            }],
        },
    }]}
    bw = write(folder, "bitwarden_export.json", json.dumps(doc))
    control("passwords-import", bw)
    s = imported()
    check("Bitwarden's JSON imports a password and its passkey",
          s.get("stage") == "done" and "1 password added" in (s.get("says") or "")
          and "1 passkey added" in (s.get("says") or ""), s)
    kept = (state().get("passkeys") or {}).get("kept") or []
    check("the passkey is kept for localhost and that account, in the keychain as an import",
          any(k.get("site") == "localhost" and k.get("account") == "grace@example.test" for k in kept), kept)

    # 3. The same again: nothing doubles.
    control("passwords-import", bw)
    s = imported()
    check("importing it again adds nothing", "0 passwords added" in (s.get("says") or "")
          and "1 Trek had already" in (s.get("says") or ""), s)

    # 4. Bitwarden's password-protected export.
    secret = fake_password()
    sealed = protect({"encrypted": False, "items": [{
        "type": 1, "name": "Example", "login": {"username": "lin", "password": fake_password(),
                                                 "uris": [{"uri": "https://example.net"}]}}]}, secret)
    bwp = write(folder, "bitwarden_encrypted_export.json", json.dumps(sealed))
    control("passwords-import", bwp)
    s = imported()
    check("a protected export asks for its password", s.get("stage") == "needs-password" and not s.get("wrong"), s)
    control("passwords-import", f"{bwp} | {fake_password()}")
    s = imported()
    check("…says so when it's the wrong one", s.get("stage") == "needs-password" and s.get("wrong") is True, s)
    control("passwords-import", f"{bwp} | {secret}")
    s = imported()
    check("…and imports with the right one, without calling the file plain text",
          s.get("stage") == "done" and "1 password added" in (s.get("says") or "") and s.get("plain") is False, s)

    # 5. A malformed file says why, and keeps nothing.
    junk = write(folder, "junk.csv", "url,username,password\n\"never closed")
    before = len(pw_state().get("list") or [])
    control("passwords-import", junk)
    s = imported()
    check("a broken file fails with a reason", s.get("stage") == "failed" and s.get("says"), s)
    check("…and keeps nothing", len(pw_state().get("list") or []) == before, before)

    # 6. Sign in with the imported passkey; the page knows only its public key.
    load(f"{SITE}/passkeys.html")
    js("trust({ name: 'grace@example.test', id: %s, publicKey: %s, userHandle: %s, counter: 7 }), true" % (
        json.dumps(b64u(cred_id.bytes)), json.dumps(b64u(spki)), json.dumps(b64u(user_handle))))
    js("setTimeout(() => signIn({ named: 'grace@example.test' }), 0), true")
    ask = wait("passkey bar", lambda: next((a for a in (state().get("passkeys") or {}).get("asks") or []
                                           if "grace@example.test" in (a.get("headline") or "")), None), 60)
    check("the imported passkey is offered on the bar", ask, ask)
    control("passkey", "yes")
    r = wait("signin", lambda: (lambda v: v if isinstance(v, dict) and not v.get("pending") else None)(js("window.__pk.signin")), 60)
    check("the page is signed in with it", r and r.get("ok") is True, r)
    check("…its signature verifies with the key the export carried, flagged backed up, counted on",
          r and all((r.get("checks") or {}).get(k) for k in ("signature", "flags", "counter", "userHandle")), r)

    # 7. A page with no passkey for it offers Import… and the saved password.
    control("passkey-delete", "localhost")
    load(f"{SITE}/passwords.html")
    t = wait("fields", lambda: (lambda t: t if t and t.get("password_field") else None)(front_tab()))
    check("the page's password field is seen", t and t.get("password_field") and t.get("username_field"), t)
    check("…with the two passwords kept for this exact origin on offer",
          t and sorted(o["username"] for o in t.get("offers") or []) == ["ada@example.test", "grace@example.test"]
          and all(o["fill"] == "Exact" for o in t.get("offers") or []), t)
    check("nothing is filled before the user asks", js("document.getElementById('password').value") == "", "")

    # 8. Fill: the toolbar's key, the account, Touch ID (the stand-in says no first).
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

    # 9. Save after a sign-in the user makes.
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

    # 10. Two steps: the account, then the password on its own.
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

    # 11. A frame from another origin: no offer, no fields seen.
    load(f"{SITE}/passwords.html?frame={OTHER}")
    time.sleep(2)
    t = front_tab() or {}
    check("a password field in another origin's frame is not seen", not t.get("password_field"), t)
    check("…and nothing is offered", not (t.get("offers") or []), t)

    # 12. Another origin of the same host is not this one.
    load(f"{OTHER}/passwords.html")
    t = wait("fields", lambda: (lambda t: t if t and t.get("password_field") else None)(front_tab()))
    check("passwords for localhost aren't offered on 127.0.0.1", t and not t.get("offers"), t)

    # 13. An agent on a page Trek filled: its outline shows dots, its script asks the user.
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

    # 14. That agent's script (refused or not) means: no fill on this page until it reloads.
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
