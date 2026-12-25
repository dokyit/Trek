#!/usr/bin/env python3
"""The Chrome APIs Trek adds to WebKit's extensions, live (macOS; browser.md, "Extensions").
Run from the checkout after `trek-dev start` and `trek-dev open tool:browser`, with one other
extension on at most (it clicks its toolbar button, and the toolbar has room for two):

    python3 crates/trek-app/src/panels/browser_extensions/fixtures/check.py

It installs `api/` (a small extension that calls each API from its background) and, for a while,
`other/` (one that must not reach `api/`'s pages), puts a native
messaging host for it in the test profile's own `NativeMessagingHosts` (never the user's), drives
it through the driver's `control browser ext-*` commands, and ends with
"Extension APIs: all N checks passed." or the ones that failed (exit 1).
"""

import base64
import hashlib
import http.server
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = subprocess.run(
    ["git", "-C", HERE, "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True
).stdout.strip()
DEV = [os.path.join(ROOT, ".agents/skills/verify-trek/scripts/trek-dev")]
# The fixture's id, from its manifest's `key`.
ID = "mlckmdcniommikmhhhiodejcljnoifmh"
# The other one's, which must stay out of its pages (`apart`).
OTHER = "pcamhohpncpceajnjlajidgdbcjiggcj"
HOST = "com.trek.fixture_echo"

results = []


def dev(*args):
    out = subprocess.run([*DEV, *args], capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError(f"trek-dev {' '.join(args)}: {out.stdout.strip()} {out.stderr.strip()}")
    return out.stdout


STATUS = json.loads(dev("status"))
SHOT = os.path.join(STATUS["runtime_dir"], "shot")
DATA = STATUS["data_dir"]


def control(*args):
    dev("control", "--timeout", "240", "browser", *args)


def ext(js, which=ID):
    """`js` in the fixture's own page: its answer (`{ok}` or `{error}`)."""
    path = os.path.join(SHOT, "browser-ext-eval.txt")
    if os.path.exists(path):
        os.remove(path)
    control("ext-eval", which, js)
    with open(path) as f:
        return json.load(f)


def page(js):
    """`js` in the Browser's page in front: its answer."""
    path = os.path.join(SHOT, "browser-eval.json")
    if os.path.exists(path):
        os.remove(path)
    control("eval", js)
    with open(path) as f:
        got = json.load(f)
    return json.loads(got) if isinstance(got, str) else got


def page_says(name, want, seconds=20):
    """The page's `data-<name>`, waited for until it's `want`."""
    got = None
    for _ in range(seconds * 2):
        got = page(f"JSON.stringify(document.documentElement.dataset.{name} || null)")
        if got == want:
            break
        time.sleep(0.5)
    return got


def popup(js):
    """`js` in the popup shown: its answer, or None when none is."""
    path = os.path.join(SHOT, "browser-popup.txt")
    if os.path.exists(path):
        os.remove(path)
    try:
        control("ext-popup", js)
    except RuntimeError:
        return None
    with open(path) as f:
        return f.read()


def reply(command, arg=None):
    """The background's whole reply to `command`: `{ok, origin}` or `{error}`."""
    answer = ext(f"run({json.dumps(command)}, {json.dumps(arg)})")
    return answer.get("ok") if isinstance(answer.get("ok"), dict) else answer


def run(command, arg=None):
    """What `command` came to (the reply's `ok`), or the reply when it failed."""
    r = reply(command, arg)
    return r["ok"] if "ok" in r else r


def start(command, arg=None):
    """Start `command` without waiting (it waits on the user): `finish` reads its answer."""
    ext(f"(window.__{command} = undefined, run({json.dumps(command)}, {json.dumps(arg)}).then(v => window.__{command} = ('ok' in v ? v.ok : v)), 'started')")


def finish(command, seconds=30):
    for _ in range(int(seconds * 2)):
        got = ext(f"window.__{command} === undefined ? 'waiting' : window.__{command}").get("ok")
        if got != "waiting":
            return got
        time.sleep(0.5)
    return "waiting"


def runs_again(seconds=45):
    """How often the background, started again, has been asked (`run`), or its last silence:
    Trek starts one that doesn't come up once more, after some twenty seconds."""
    until, got = time.time() + seconds, None
    while time.time() < until:
        try:
            got = ext("Promise.race([run('run', null).then((v) => v.ok),"
                      " new Promise((r) => setTimeout(() => r('silent'), 3000))])").get("ok")
        except RuntimeError as e:  # Not loaded yet.
            got = str(e)[-200:]
        if isinstance(got, int):
            break
        time.sleep(1)
    return got


def check(name, ok, detail=""):
    results.append((name, bool(ok), detail))
    print(("ok   " if ok else "FAIL ") + name + (f": {detail}" if detail and not ok else ""))


def notifications():
    control("ext-notifications")
    with open(os.path.join(SHOT, "browser-ext-notifications.json")) as f:
        return json.load(f)


class Site(http.server.BaseHTTPRequestHandler):
    """`/auth`: a sign-in page that sends the browser back to the extension's redirect address.
    `/socket`: a WebSocket that sends back what it gets. `/open` and `/strict`: a page that opens
    one to `/from-open` or `/from-strict`, the second under a policy that lets it connect nowhere.
    `/framed`: a page whose policy lets it show no frames (an extension's are shown all the same)."""

    reached = []

    def echo(self):
        key = self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        accept = base64.b64encode(hashlib.sha1(key.encode()).digest()).decode()
        self.wfile.write((f"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                          f"Sec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: echo\r\n\r\n").encode())
        self.close_connection = True
        while True:
            head = self.rfile.read(2)
            if len(head) < 2:
                return
            # The fixture's frames are short: their length is in the second byte.
            length = head[1] & 0x7F
            mask = self.rfile.read(4)
            data = bytes(b ^ mask[i % 4] for i, b in enumerate(self.rfile.read(length)))
            self.wfile.write(bytes([head[0], length]) + data)
            if head[0] & 0x0F == 8:
                return

    def do_GET(self):
        if self.path == "/socket":
            self.echo()
            return
        if self.path.startswith("/auth"):
            self.send_response(302)
            self.send_header("Location", f"https://{ID}.chromiumapp.org/cb?code=42")
            self.end_headers()
            return
        if self.path.startswith("/from-"):
            Site.reached.append(self.path)
            self.send_error(400)
            return
        body = b"<!doctype html><title>fixture tab</title><p>tab"
        self.send_response(200)
        if self.path == "/framed":
            self.send_header("Content-Security-Policy", "frame-src 'none'")
        if self.path in ("/open", "/strict"):
            if self.path == "/strict":
                self.send_header("Content-Security-Policy", "connect-src 'none'")
            body += (b"<script>try { const s = new WebSocket('ws://' + location.host + '/from-' + location.pathname.slice(1));"
                     b"s.onerror = () => { document.documentElement.dataset.socket = 'ended'; }; } catch {}</script>")
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def pack(folder, scratch):
    """The fixture in `folder` as a .zip, as from the store: Trek unpacks it and adds its shim."""
    package = os.path.join(scratch, f"{folder}.zip")
    with zipfile.ZipFile(package, "w") as z:
        for name in os.listdir(os.path.join(HERE, folder)):
            z.write(os.path.join(HERE, folder, name), name)
    return package


def apart(package, site):
    """A second extension with every site: it works on sites, and what it's told of tabs, windows
    and frames leaves the first one's out."""
    def other(command, arg=None):
        got = ext(f"run({json.dumps(command)}, {json.dumps(arg)})", OTHER).get("ok")
        return got if isinstance(got, dict) else {"error": got}

    def tabs():
        return [t for t in other("tabs").get("ok") or [] if t[1] != "about:blank"]

    control("ext-install", package + " +scripting")
    time.sleep(3)
    control("go", site)
    page_says("frame", f"chrome-extension://{ID}")
    seen = tabs()
    here = next((t[0] for t in seen if t[1] == site), None)
    got = other("script", {"id": here, "all": False})
    check("another extension runs a script in a site's page", got.get("ok") == [site], (seen, got))
    got = other("script", {"id": here, "all": True})
    # A frame it was kept from answers nothing.
    check("and in none of an extension's frames there", [u for u in got.get("ok") or [] if u] == [site], got)

    other("style", {"id": here})
    got = other("register", "http://127.0.0.1/*")
    check("it registers a script for a site", got.get("ok") == [["http://127.0.0.1/*"]], got)
    got = other("register", "chrome-extension://*/*")
    check("it registers no script for an extension's pages", "error" in got, got)
    page("(addEventListener('message', (e) => { if (String(e.data).startsWith('fixture seen'))"
         " document.documentElement.dataset.seen = e.data; }),"
         " [...Array(frames.length)].forEach((_, i) => frames[i].postMessage('fixture look', '*')), '1')")
    got = page_says("seen", "fixture seen nothing none")
    check("and leaves nothing on that frame", got == "fixture seen nothing none", got)

    got = other("create", f"chrome-extension://{ID}/options.html")
    time.sleep(2)
    check("it opens no page of another's", "error" in got and len(tabs()) == len(seen), (got, tabs()))
    ext("chrome.runtime.openOptionsPage().then(() => 'opened')")
    time.sleep(2)
    check("nor sees one that's open", tabs() == seen, tabs())
    its = ext(f"chrome.tabs.query({{}}).then((all) => all.filter((t) => t.url && t.url.includes('{ID}')).map((t) => t.id))")["ok"]
    ran = [other("script", {"id": tab, "all": True}) for tab in its]
    check("nor runs a script in it", ran and all("error" in r for r in ran), (its, ran))
    control("ext-remove", OTHER)


KEEP = ("chrome.storage.local.set({kept: 1}).then(() => new Promise((done) => { localStorage.kept = 1;"
        " const o = indexedDB.open('kept', 1); o.onupgradeneeded = () => o.result.createObjectStore('s');"
        " o.onsuccess = () => { o.result.close(); done('kept'); }; }))")
KEPT = ("Promise.all([chrome.storage.local.get('kept'), indexedDB.databases()])"
        ".then(([s, d]) => [s.kept || 0, Number(localStorage.kept || 0), d.length])")


def leaves_nothing(package):
    """What an extension stored stays while it's off, and goes with it, on or off."""
    ext(KEEP)
    control("ext-off", ID)
    time.sleep(3)
    control("ext-on", ID)
    runs_again()
    got = ext(KEPT).get("ok")
    check("turned off and on, it has what it stored", got == [1, 1, 1], got)
    for off in (False, True):
        ext(KEEP)
        if off:
            control("ext-off", ID)
        control("ext-remove", ID)
        time.sleep(1)
        control("ext-install", package + " +scripting")
        got = runs_again()
        got = ext(KEPT).get("ok") if isinstance(got, int) else got
        check(f"removed while {'off' if off else 'on'}, it leaves nothing", got == [0, 0, 0], got)


def withheld(package):
    """Without the user's yes a non-starter that asks for `scripting` doesn't get it: WebKit shows
    no `chrome.scripting` at all, so it can't read other extensions' pages until the user allows it."""
    time.sleep(2)
    control("ext-install", package)
    time.sleep(5)
    control("ext-list")
    with open(os.path.join(SHOT, "browser-extensions.json")) as f:
        row = next((e for e in json.load(f) if e["id"] == ID), {})
    check("scripting is withheld until the user allows it", row.get("scripting_withheld") is True, row)
    got = ext("Promise.resolve(typeof chrome.scripting)")
    check("without it there is no chrome.scripting", got.get("ok") == "undefined", got)
    control("ext-remove", ID)
    time.sleep(2)


# A second non-starter that asks for `scripting` only as an optional permission, kept in its own
# folder (never a starter from a store): the same answer is the user's to give.
OPT = "OptionalFixture"
# Its id, as Trek reads it from the manifest key (sha-256 of the key's bytes, Chromium's letters).
OPT_KEY_BYTES = b"trek-optional-scripting-fixture"
OID = "".join(chr(97 + int(c, 16)) for c in hashlib.sha256(OPT_KEY_BYTES).hexdigest()[:32])
OPT_BG = (
    "let last = 'none';\n"
    "chrome.runtime.onMessage.addListener((m, s, send) => {\n"
    "  if (m === 'ask') { chrome.permissions.request({ permissions: ['scripting'] })"
    ".then((g) => { last = { granted: g }; }, (e) => { last = { err: String(e) }; });"
    " send('asked'); return; }\n"
    "  if (m === 'result') { send(last); return; }\n"
    "  send({ scripting: typeof chrome.scripting });\n"
    "});\n"
)


def opt_row():
    control("ext-list")
    with open(os.path.join(SHOT, "browser-extensions.json")) as f:
        return next((e for e in json.load(f) if e["id"] == OID), {})


def has_scripting(seconds=30):
    """`typeof chrome.scripting`, as the background sees it (waited for until its page is ready)."""
    for _ in range(seconds):
        try:
            got = ext(f"chrome.runtime.sendMessage({json.dumps('has')})", OID).get("ok")
        except RuntimeError:  # Its page isn't loaded yet.
            time.sleep(1)
            continue
        return got.get("scripting") if isinstance(got, dict) else got
    return "unavailable"


def optional_and_row(scratch):
    """`scripting` asked for as an optional permission is still the user's to allow, not the
    ordinary question's; the Extensions page's row allows it and takes it back again."""
    folder = os.path.join(scratch, "opt")
    os.makedirs(folder, exist_ok=True)
    key = base64.b64encode(b"trek-optional-scripting-fixture").decode()
    manifest = {
        "manifest_version": 3, "name": OPT, "version": "1", "key": key,
        "background": {"service_worker": "bg.js"}, "options_page": "o.html",
        "permissions": ["storage", "tabs"],
        "optional_permissions": ["scripting"], "host_permissions": ["<all_urls>"],
    }
    files = {"manifest.json": json.dumps(manifest), "bg.js": OPT_BG,
             "o.html": "<!doctype html><title>o</title><script src=o.js></script>", "o.js": "1"}
    for name, text in files.items():
        with open(os.path.join(folder, name), "w") as f:
            f.write(text)
    control("ext-install", folder)
    time.sleep(5)
    row = opt_row()
    check("an optional scripting permission is withheld too", row.get("scripting_withheld") is True, row)
    check("and there is no chrome.scripting to start", has_scripting() == "undefined", row)

    # The ordinary permission request isn't the way to it: the row is (below).
    ext(f"chrome.runtime.sendMessage({json.dumps('ask')})", OID)
    for _ in range(20):
        try:
            got = ext(f"chrome.runtime.sendMessage({json.dumps('result')})", OID).get("ok")
        except RuntimeError:
            got = None
        if got not in (None, "none"):
            break
        time.sleep(0.5)
    check("asking the ordinary way leaves no chrome.scripting", has_scripting() == "undefined", got)
    # Nor in a page of its own opened since.
    fresh = ext("Promise.resolve(typeof chrome.scripting)", OID)
    check("nor in a page opened after", fresh.get("ok") == "undefined", fresh)
    # And a reload doesn't turn it on either: the row is the only way (below).
    control("ext-off", OID)
    time.sleep(2)
    control("ext-on", OID)
    time.sleep(3)
    check("a reload still withholds it", has_scripting() == "undefined" and opt_row().get("scripting_withheld") is True, opt_row())

    # The row allows it; it reads other extensions, and the user can take that back.
    control("ext-permit", OID)
    time.sleep(5)
    row = opt_row()
    check("the row lets it read other extensions", has_scripting() == "object" and not row.get("scripting_withheld"), row)
    check("and offers the way back", row.get("scripting_revocable") is True, row)
    control("ext-forbid", OID)
    time.sleep(5)
    row = opt_row()
    check("the row takes it back again", has_scripting() == "undefined" and row.get("scripting_withheld") is True, row)
    check("and no longer offers the way back", not row.get("scripting_revocable"), row)
    the_last_answer_holds(folder, scratch)
    control("ext-remove", OID)
    time.sleep(2)


def the_last_answer_holds(folder, scratch):
    """Installed again, the Install card's answer is the one that holds, over the last install's and
    from another folder too; a yes from before the card asked is asked for again."""
    def state():
        time.sleep(5)
        row = opt_row()
        return [has_scripting(), row.get("scripting_withheld"), row.get("scripting_revocable")]

    yes, no = ["object", False, True], ["undefined", True, False]
    elsewhere = os.path.join(scratch, "opt-elsewhere")
    shutil.copytree(folder, elsewhere)
    for name, again in (("installed again", folder), ("from another folder", elsewhere)):
        control("ext-install", folder + " +scripting")
        got = state()
        control("ext-install", again)
        got = [got, state()]
        check(f"{name} with the switch off, an earlier yes is gone", got == [yes, no], got)

    # As a Trek from before the card asked kept it: among what the ordinary question allowed.
    control("ext-off", OID)
    time.sleep(2)
    path = os.path.join(DATA, "browser-extensions", "extensions.json")
    with open(path) as f:
        kept = json.load(f)
    for e in kept:
        if e["id"] == OID:
            e["allowed"] = ["scripting"]
    with open(path, "w") as f:
        json.dump(kept, f)
    control("ext-on", OID)
    got = state()
    check("a yes from before the card asked is asked for again", got == no, got)


def main():
    # A free port of the system's choosing (other checks may hold fixed ones).
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
    port = server.server_address[1]
    threading.Thread(target=server.serve_forever, daemon=True).start()

    # The host, in the test profile's own folder (Trek looks nowhere else in a test profile).
    scratch = tempfile.mkdtemp(prefix="trek-ext-fixture-")
    program = os.path.join(scratch, "echo_host.py")
    shutil.copy(os.path.join(HERE, "api", "echo_host.py"), program)
    os.chmod(program, os.stat(program).st_mode | stat.S_IXUSR)
    hosts = os.path.join(DATA, "NativeMessagingHosts")
    os.makedirs(hosts, exist_ok=True)
    with open(os.path.join(hosts, f"{HOST}.json"), "w") as f:
        json.dump({"name": HOST, "description": "Trek fixture echo", "path": program, "type": "stdio",
                   "allowed_origins": [f"chrome-extension://{ID}/"]}, f)

    package = pack("api", scratch)
    control("ext-install", package + " +scripting")
    time.sleep(3)

    shim = run("shim")
    check("APIs WebKit lacks are there", shim.get("notifications") == "object" and shim.get("offscreen") == "object"
          and shim.get("identity") == "object" and shim.get("idle") == "object" and shim.get("downloads") == "object"
          and shim.get("managed") == "object" and shim.get("world") == "MAIN" and shim.get("history") == "object", shim)

    answer = reply("idle")
    check("a message's sender has an origin", answer.get("origin") == f"chrome-extension://{ID}", answer)

    got = run("permissions")
    check("permissions WebKit doesn't know are answered as Chrome does",
          got == {"optional": False, "called": False, "held": True, "asked": False, "all": True}, got)

    # WebKit's tracking prevention clears what unvisited sites keep, an extension's background
    # among it unless Trek says it's in use.
    before = run("run")
    control("ext-tidy")
    time.sleep(2)
    start("run")
    got = finish("run", 8)
    check("its background runs on through WebKit's tracking prevention", got == before + 1, got)

    start("socket", f"ws://127.0.0.1:{port}/socket")
    got = finish("socket", 10)
    check("a WebSocket opened by its background works",
          got == ["open echo", "hello", [1, 2, 255], "closed 3001 done"], got)

    check("notifications.create answers its id", run("notify") == "n1")
    shown = notifications()["notifications"]
    mine = [n for n in shown if n["extension"] == ID]
    check("Trek shows it, named for the extension, with its buttons",
          len(mine) == 1 and mine[0]["title"] == "Trek API Fixture: Fixture says hi"
          and mine[0]["buttons"] == ["Yes", "No"], mine)
    check("getAll lists it", run("all") == {"n1": True})
    control("ext-notify", "click", ID, "n1", "1")
    control("ext-notify", "click", ID, "n1")
    time.sleep(1)
    events = run("events")
    check("a button's click reaches onButtonClicked", {"event": "button", "id": "n1", "button": 1} in events, events)
    check("the banner's click reaches onClicked", {"event": "clicked", "id": "n1"} in events, events)
    check("clear takes it down", run("clear") is True and not [n for n in notifications()["notifications"] if n["extension"] == ID])

    check("an offscreen page parses HTML for the background", run("offscreen") == "parsed")
    check("idle.queryState answers", run("idle") in ("active", "idle", "locked"))

    start("native")
    time.sleep(1)
    control("ext-allow")
    got = finish("native")
    check("sendNativeMessage reaches the host once allowed", got == {"echo": {"ping": 1}, "origin": f"chrome-extension://{ID}/"}, got)
    check("connectNative keeps a port to it (asked once)", run("port") == {"echo": {"port": 2}, "origin": f"chrome-extension://{ID}/"})

    downloaded = run("download")
    path = os.path.join(DATA, "downloads", "trek-fixture.txt")
    check("downloads.download saves to the profile's Downloads",
          isinstance(downloaded, int) and os.path.exists(path) and open(path).read() == "hello from the fixture", downloaded)

    marked = subprocess.run(["xattr", "-p", "com.apple.quarantine", path], capture_output=True, text=True)
    check("the download is marked as from the internet", marked.returncode == 0 and ";Trek;" in marked.stdout, marked.stdout)

    check("getRedirectURL names its chromiumapp.org address", run("redirect") == f"https://{ID}.chromiumapp.org/cb")
    start("auth", f"http://127.0.0.1:{port}/auth")
    got = finish("auth")
    check("launchWebAuthFlow ends at the redirect and hands it back", got == f"https://{ID}.chromiumapp.org/cb?code=42", got)

    tab = run("tab", f"http://127.0.0.1:{port}/tab")
    check("tabs.create answers the new tab", isinstance(tab, dict) and isinstance(tab.get("id"), int), tab)

    start("page")
    got = finish("page", 15)
    check("its own page opens as a tab it can find and close", got == {"found": True, "left": 0}, got)

    # WebKit holds no page's policy to a scheme registered for extensions: only their own is.
    for path in ("open", "strict"):
        control("go", f"http://127.0.0.1:{port}/{path}")
        page_says("socket", "ended")
    check("a page's policy still says where it may connect", Site.reached == ["/from-open"], Site.reached)
    # Never the value it has (the Browser keeps the last run's): that is no change.
    value = f"set{time.time_ns()}"
    page(f"(document.cookie = 'fixture={value}; path=/', '1')")
    # Asked only now: the background may have gone to sleep since, and the change wakes it.
    time.sleep(2)
    start("cookie")
    got = finish("cookie", 15)
    check("cookies.onChanged says which cookie changed", got == [value, "127.0.0.1", False, "explicit"], got)

    control("go", f"http://127.0.0.1:{port}/page")
    got = page_says("frame", f"chrome-extension://{ID}")
    check("its frame loads in a page, from Chrome's scheme", got == f"chrome-extension://{ID}", got)
    got = []
    for name in ("frame", "bg"):
        page("(() => { const s = document.createElement('script'), seen = document.documentElement.dataset;"
             f"s.onload = () => {{ seen.{name}file = 'loaded'; }}; s.onerror = () => {{ seen.{name}file = 'refused'; }};"
             f"s.src = 'chrome-extension://{ID}/{name}.js'; document.body.append(s); return '1'; }})()")
        got.append(page_says(f"{name}file", {"frame": "loaded", "bg": "refused"}[name]))
    check("a page loads the files it offers to pages, and no other", got == ["loaded", "refused"], got)
    apart(pack("other", scratch), f"http://127.0.0.1:{port}/page")
    # With a frame of its own still in a page, whose policy doesn't let that go just anywhere.
    control("go", f"http://127.0.0.1:{port}/framed")
    page_says("frame", f"chrome-extension://{ID}")
    control("ext-off", ID)
    time.sleep(3)
    control("ext-on", ID)
    got = runs_again()
    check("turned off and on, its background runs again", isinstance(got, int), got)
    # As an update does; then on a site it isn't in, with that page kept for going back.
    for at in ("page", "elsewhere"):
        control("go", f"http://{'127.0.0.1' if at == 'page' else 'localhost'}:{port}/{at}")
        time.sleep(2)
        control("ext-install", package + " +scripting")
        time.sleep(1)
        got = runs_again()
        check(f"installed again while it runs ({at}), its background runs again", isinstance(got, int), got)

    control("ext-list")
    with open(os.path.join(SHOT, "browser-extensions.json")) as f:
        buttons = [e["id"] for e in json.load(f) if e.get("enabled")]
    dev("control", "click", f"browser-extension-action#{buttons.index(ID)}")
    got = None
    for _ in range(20):
        got = popup("location.hash")
        if got == "#/next":
            break
        time.sleep(0.5)
    popup("window.close()")
    time.sleep(2)
    check("its popup shows, and closes itself", got == "#/next" and popup("1") is None, got)

    leaves_nothing(package)
    control("ext-remove", ID)
    withheld(package)
    optional_and_row(scratch)
    server.shutdown()
    shutil.rmtree(scratch, ignore_errors=True)
    failed = [r for r in results if not r[1]]
    if failed:
        print(f"Extension APIs: {len(failed)} of {len(results)} checks failed.")
        sys.exit(1)
    print(f"Extension APIs: all {len(results)} checks passed.")


if __name__ == "__main__":
    main()
