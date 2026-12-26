#!/usr/bin/env python3
"""Whether the Browser names the page that's on show, and only while it is (macOS, Windows), against
isolated Trek (browser.md, "Popups, sign-in and asks"). Run from the checkout after `trek-dev start`
and `trek-dev open tool:browser`:

    python3 crates/trek-app/src/panels/browser/fixtures/names_check.py [port] [part…]

The parts, all unless named: popups, typed, frames, questions, clicks.

names.html does each thing by itself as it loads: the driver's own `eval` counts as the user's
click to WebKit. The site is on 127.0.0.1, the other one on localhost. Ends "Browser names: all N
checks passed." or what failed (exit 1).
"""

import os
import subprocess
import sys
import time

import check as base
from check import HERE, check, control, dev, front, js, state, wait

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 47618
HOST, OTHER_HOST = f"127.0.0.1:{PORT}", f"localhost:{PORT}"
SITE, OTHER = f"http://{HOST}", f"http://{OTHER_HOST}"


def page(query):
    """names.html doing `query`, alone in a tab of its own; the tab's id."""
    control("ask", "clear")
    control("new-tab", f"{SITE}/no-frames")
    control("only")
    control("ask", "clear")
    tab = state()["active"]
    control("go", f"{SITE}/names.html?{query}")
    return tab


def popup(query):
    """The pop-up the page opens, once its opener has written into it, and the state."""
    opener = page(query)
    found = wait("popup", lambda: (lambda f: f if f[0] and f[0]["opener"] == opener and f[0]["label"] == "Written" else None)(front()))
    return found or (None, state())


def asked(timeout=20):
    return wait("a question", lambda: state()["asks"], timeout) or []


def popups():
    # 1. A pop-up before its own page comes: it's on its opener's site.
    for act, what in (("popup", "a pop-up's header"), ("popup-tab", "a pop-up tab's address")):
        tab, s = popup(f"do={act}")
        check(f"{what} names the page on show", tab and OTHER_HOST not in tab["url"], tab or s["all_tabs"])
        check("…which is its opener's until its own comes", tab and tab["url"].startswith(SITE), tab)
    for act, what in (("popup-app", "an app's question"), ("popup-app-blank", "…from a link of its own"),
                      ("popup-location", "a location question")):
        popup(f"do={act}")
        asks = asked()
        check(f"{what} in it names the opener's site", asks and asks[0]["site"] == HOST, asks)
    # WebKit has no camera for a pop-up without a page of its own: nothing is asked. WebView2 asks.
    popup("do=popup-camera")
    asks = asked(4)
    if asks:
        check("a camera question in it names the opener's site", all(a["site"] == HOST for a in asks), asks)
    else:
        print("skip a camera question in it: WebKit asks none")
    tab, s = popup("do=popup-odd")
    check("a pop-up at an address of no site's names none but its opener's", tab and tab["site"] in ("", HOST), tab or s["all_tabs"])
    # One its opener writes and leaves open stays as written.
    popup("do=popup-blank")
    time.sleep(4)
    tab, s = front()
    check("a pop-up its opener wrote stays as it was written", tab and tab["label"] == "Written" and not s["failed"] and tab["site"] in ("", HOST), (tab, s["failed"]))
    # One a frame opens is the frame's, not the page's around it.
    tab, s = popup("do=frame&go=popup")
    check("a frame's pop-up is named by the frame's site", tab and tab["site"] == OTHER_HOST and "/silent" not in tab["url"], tab or s["all_tabs"])
    # A pop-up whose site answers is on that site.
    opener = page("do=popup-there")
    there = wait("there", lambda: (lambda f: f if f[0] and f[0]["opener"] == opener and f[0]["url"].startswith(OTHER) else None)(front()))
    check("a pop-up whose site loads is named by it", there, state()["all_tabs"])


def typed():
    # 2. An address typed while the old page is still loading.
    page("do=busy")
    shown = wait("the page", lambda: state()["url"].startswith(SITE + "/names"), 4)
    control("go", f"{OTHER}/silent")
    time.sleep(6)
    s = state()
    check("the page on show keeps its name until a typed address's page comes", shown and s["url"].startswith(SITE), (shown, s["url"], s["label"]))


def frames():
    # 3. A frame of another site's asks to open an app only when the user clicked.
    ways = ("self", "top", "open", "top-link", "blank-link")
    page(f"do=frame&go={','.join(ways)}")
    time.sleep(4)
    asks = state()["asks"]
    for go in ways:
        mine = [a for a in asks if f" trek-test-{go}: " in a["headline"]]
        check(f"a frame asks to open no app by itself ({go})", not mine, mine)
    check("…nor any other", not asks, asks)
    tried = js("window.__check.tried") or {}
    check("…and each of them tried to", all(go in tried for go in ways), tried)

    page("do=frame&go=popup-app")
    time.sleep(4)
    s = state()
    check("…nor through a pop-up of its own", not s["asks"] and not s["failed"] and len(s["all_tabs"]) == 1, (s["asks"], s["failed"], len(s["all_tabs"])))
    tried = js("window.__check.tried") or {}
    check("…which did open", tried.get("popup-app") is True, tried)
    # …but the user's own click on a link in one does, in the frame's name.
    page("do=frame&go=wait")
    time.sleep(2)
    control("click-page", "100", "200")
    asks = asked()
    check("a frame's link the user clicks asks in the frame's name", asks and asks[0]["site"] == OTHER_HOST, asks)

    control("click-page", "100", "200")
    time.sleep(1)
    check("…once, however often it's clicked", len(state()["asks"]) == 1, state()["asks"])
    # It's in the frame's name, and ends as the page's own does: with the page's site.
    for to, stays in ((f"{SITE}/names.html?again", True), (f"{OTHER}/names.html", False)):
        js(f"setTimeout(() => {{ location.href = '{to}' }}, 0), 1")
        gone = wait("the next page", lambda: state()["url"] == to)
        time.sleep(0.5)
        left = state()["asks"]
        check("…and it stays while the page's site is on show" if stays else "…and goes with it", gone and bool(left) == stays, left)
    # A link to a new tab that ends at an app's address asks there, and that isn't a failed load.
    for query, what in (("do=redirect", "the page's"), ("do=frame&go=redirect", "a frame's")):
        page(query)
        time.sleep(2)
        if "frame" in query:
            control("click-page", "100", "200")
        asks = asked()
        time.sleep(3)
        s = state()
        check(f"{what} link that ends at an app asks, with no error page", asks and s["asks"] and not s["failed"], (asks, s["asks"], s["failed"]))


def questions():
    # 4. A question, and the page goes on.
    for ask in ("location", "camera", "app"):
        for to in ("other", "same"):
            page(f"do=leave&ask={ask}&to={to}")
            asks = asked()
            gone = wait("gone", lambda: (lambda s: s if "do=leave" not in s["url"] else None)(state()))
            time.sleep(0.5)
            left = state()["asks"]
            if ask == "app" and to == "same":
                # A site's page often goes on behind the question about its app.
                check("an app's question stays while its site is on show", asks and gone and left, (asks, left))
            else:
                check(f"the {ask} question goes with its page ({to} site)", asks and gone and not left, (asks, left))
    page("again")
    control("go", f"{SITE}/once?do=crash&at={time.time()}")
    asks = asked()
    control("crash")
    time.sleep(2)
    left = state()["asks"]
    check("a question goes when its page's process ends", asks and not left, (asks, left))
    control("ask", "clear")


def click(how, what):
    dev("control", "--timeout", "240", how, what)


def clicks():
    # 5. Two at once: each has its own click, and one that has just come waits a moment for it.
    page("do=two")
    wait("two questions", lambda: len(state()["asks"]) == 2)
    time.sleep(1)
    before = state()["asks"]
    click("dclick", "browser-ask-yes")
    time.sleep(1)
    left = state()["asks"]
    check("a double-click answers one question", len(before) == 2 and left == before[1:], (before, left))
    click("click", "browser-ask-yes")
    time.sleep(1)
    check("…and a click a moment later the next", not state()["asks"], state()["asks"])
    control("ask", "clear")


def main():
    server = subprocess.Popen([sys.executable, os.path.join(HERE, "serve.py"), str(PORT)],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(0.6)
        for part in sys.argv[2:] or ("popups", "typed", "frames", "questions", "clicks"):
            {"popups": popups, "typed": typed, "frames": frames, "questions": questions, "clicks": clicks}[part]()
    finally:
        server.terminate()
    failed = [r for r in base.results if not r[1]]
    if failed:
        print(f"Browser names: {len(failed)} of {len(base.results)} checks failed: "
              + "; ".join(r[0] for r in failed))
        sys.exit(1)
    print(f"Browser names: all {len(base.results)} checks passed.")


if __name__ == "__main__":
    main()
