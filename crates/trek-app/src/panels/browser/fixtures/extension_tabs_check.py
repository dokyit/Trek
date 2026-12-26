#!/usr/bin/env python3
"""Whether an extension is told a tab is on the page it shows (macOS), against isolated Trek
(browser.md, "Extensions"). Run from the checkout after `trek-dev start` and
`trek-dev open tool:browser`:

    python3 crates/trek-app/src/panels/browser/fixtures/extension_tabs_check.py [port]

tabs-ext/ is the extension: it asks for the tabs each way it can and has a made-up login for each of
two sites, one on 127.0.0.1 and one on localhost. Ends "Extension tabs: all N checks passed." or
what failed (exit 1).
"""

import json
import os
import subprocess
import sys
import time

import check as base
from check import HERE, SHOT, check, control, dev, front, js, state, wait

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 47619
HOST, OTHER_HOST = f"127.0.0.1:{PORT}", f"localhost:{PORT}"
SITE, OTHER = f"http://{HOST}", f"http://{OTHER_HOST}"
OURS, THEIRS = "ada@example.com", "grace@example.com"
NAME = "Trek tabs check"


def extension():
    control("ext-list")
    with open(os.path.join(SHOT, "browser-extensions.json")) as f:
        return next((e["id"] for e in json.load(f) if e["name"] == NAME), None)


def ext(expr):
    """`expr`'s answer in a page of the extension's own."""
    control("ext-eval", ID, expr)
    with open(os.path.join(SHOT, "browser-ext-eval.txt")) as f:
        got = json.load(f)
    if "error" in got:
        raise RuntimeError(got["error"])
    return got["ok"]


def heard():
    return ext("chrome.runtime.sendMessage('heard')")


def forget():
    ext("chrome.runtime.sendMessage('forget')")


def urls(query="{}"):
    return ext(f"chrome.tabs.query({query}).then(t => t.map(t => t.url || ''))")


def button():
    """What the extension's own popup is told, opened with its toolbar button."""
    dev("control", "--timeout", "240", "click", "browser-extension-action#0")

    def said():
        try:
            control("ext-popup", "JSON.stringify(window.said || null)")
        except RuntimeError:
            return None
        with open(os.path.join(SHOT, "browser-popup.txt")) as f:
            got = json.loads(f.read() or "null")
        return json.loads(got) if isinstance(got, str) else got

    found = wait("the popup", said, 15)
    try:
        control("ext-popup", "window.close()")
    except RuntimeError:
        pass
    return found or {}


def went():
    """The pages the extension's DevTools page has heard of (`network.onNavigated`)."""
    control("ext-devtools-eval", ID, "document.body.dataset.went || '[]'")
    with open(os.path.join(SHOT, "browser-ext-devtools.txt")) as f:
        got = json.loads(f.read() or "[]")
    return json.loads(got) if isinstance(got, str) else got


def fresh(path="/names.html"):
    control("ask", "clear")
    control("new-tab", SITE + path)
    control("only")
    control("ask", "clear")
    wait("the page", lambda: any(u.startswith(SITE) for u in urls()))


def run():
    # 1. The page on show, while the tab waits for another.
    fresh()
    forget()
    control("go", f"{OTHER}/silent")
    time.sleep(3)
    at = urls()
    check("tabs.query says the page on show", any(u.startswith(SITE) for u in at) and not any(OTHER_HOST in u for u in at), at)
    at = urls("{url: 'http://localhost/*'}")
    check("…and finds no tab on the other site", at == [], at)
    said = button()
    check("the extension's popup is told the page on show", said.get("url", "").startswith(SITE), said)
    check("…and offers that site's login", said.get("login") == OURS, said)
    got = heard()
    sent = [h for h in got if h["event"] == "page"]
    check("a page's message comes from the page on show", sent and all(h["login"] == OURS for h in sent), sent[-3:])
    updates = [h for h in got if h["event"] == "updated"]
    check("tabs.onUpdated says no other address", not any(OTHER_HOST in h["change"] + h["url"] for h in updates), updates)

    # 2. A pop-up before its own page comes.
    fresh("/names.html")
    forget()
    control("go", f"{SITE}/names.html?do=popup")
    wait("the pop-up", lambda: (lambda f: f[0] and f[0]["label"] == "Written")(front()))
    time.sleep(2)
    at = urls()
    check("a pop-up waiting for its own page is on no other site", at and not any(OTHER_HOST in u for u in at), at)
    got = [h for h in heard() if OTHER_HOST in h.get("change", "") + h["url"]]
    check("…and tabs.onUpdated says the same", not got, got)
    said = button()
    check("…and the extension's popup offers no login of its own site yet", said and said.get("login") != THEIRS, said)

    # 3. A site that answers.
    fresh()
    dev("control", "--timeout", "240", "browser", "ext-devtools", ID)
    time.sleep(2)
    forget()
    control("go", f"{OTHER}/no-frames")
    there = wait("the other site", lambda: any(u.startswith(OTHER) for u in urls()), 20)
    check("a page that loads is where its tab is", there, urls())
    time.sleep(1)
    updates = [h for h in heard() if h["event"] == "updated"]
    check("…tabs.onUpdated says so once", [h["change"] for h in updates if h["change"]] == [f"{OTHER}/no-frames"], updates)
    check("…and that it finished", updates and updates[-1]["status"] == "complete", updates)
    said = button()
    check("…and its login is offered", said.get("login") == THEIRS, said)
    got = went()
    check("…and a DevTools panel hears of it once", got == [f"{OTHER}/no-frames"], got)
    # An address the page gives itself, with no load.
    forget()
    js("history.pushState(0, '', '/no-frames?pushed'); 1")
    time.sleep(2)
    got = [h["url"] for h in heard() if h["event"] == "history"]
    check("an address the page gives itself is heard of once", got == [f"{OTHER}/no-frames?pushed"], got)
    # One it gives itself while it still loads is no new page; one it goes to is.
    forget()
    control("go", f"{SITE}/names.html?do=replace")
    time.sleep(6)
    # (WebKit gathers what changed for a moment, so a page that's there at once comes as complete.)
    updates = [h for h in heard() if h["event"] == "updated"]
    check("a page's address comes while it loads, as in Chrome",
          [h["status"] for h in updates if h["change"] == f"{SITE}/names.html?do=replace"] == ["loading"], updates)
    control("go", f"{SITE}/names.html?do=onward")
    wait("the next page", lambda: urls() == [f"{SITE}/no-frames"], 15)
    time.sleep(1)
    got = went()
    check("a DevTools panel hears of new pages only, each once",
          got[-3:] == [f"{SITE}/names.html?do=replace", f"{SITE}/names.html?do=onward", f"{SITE}/no-frames"], got)

    # 4. Two requests of the extension's at once: each has its own click.
    ext("(window.got = {}, ['cookies', 'storage'].forEach(p => chrome.permissions.request({ permissions: [p] }).then(r => { got[p] = r; })), 1)")
    strips = wait("two requests", lambda: (lambda s: s if len(s) == 2 else None)([n for n in range(1, 9) if strip(n)]), 20) or []
    time.sleep(1)
    for how, answered in (("dclick", ["cookies"]), ("click", ["cookies", "storage"])):
        if strips:
            dev("control", "--timeout", "240", how, f"browser-extension-allow#{strips.pop(0)}")
        time.sleep(1)
        got = json.loads(ext("JSON.stringify(got)"))
        check(f"a {how} on an extension's request answers that one", sorted(got) == answered and all(got.values()), got)


def strip(n):
    """Whether request `n` is above the page."""
    try:
        dev("control", "--timeout", "60", "count", f"browser-extension-allow#{n}", "1")
        return True
    except RuntimeError:
        return False


def main():
    global ID
    server = subprocess.Popen([sys.executable, os.path.join(HERE, "serve.py"), str(PORT)],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    ID = None
    try:
        time.sleep(0.6)
        control("ext-install", os.path.join(HERE, "tabs-ext"))
        ID = extension()
        run()
    finally:
        if ID:
            control("ext-remove", ID)
        server.terminate()
    failed = [r for r in base.results if not r[1]]
    if failed:
        print(f"Extension tabs: {len(failed)} of {len(base.results)} checks failed: "
              + "; ".join(r[0] for r in failed))
        sys.exit(1)
    print(f"Extension tabs: all {len(base.results)} checks passed.")


if __name__ == "__main__":
    main()
