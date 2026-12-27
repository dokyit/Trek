#!/usr/bin/env python3
"""Whether a sign-in that ends at an app's address asks to open the app (macOS, Windows), against
isolated Trek (browser.md, "Popups, sign-in and asks"). Run from the checkout after
`trek-dev start` and `trek-dev open tool:browser`:

    python3 crates/trek-app/src/panels/browser/fixtures/app_links_check.py [port]

app_links.html is a page with one button; the check clicks it and waits for Trek's question. Ends
"App links: all N checks passed." or what failed (exit 1).
"""

import os
import subprocess
import sys
import time

import check as base
from check import HERE, check, control, state, wait

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 47620
HOST = f"127.0.0.1:{PORT}"
SITE = f"http://{HOST}"

CLICKED = {
    "link": "a link to the app",
    "redirect": "a link that redirects to the app",
    "form": "a form whose answer redirects to the app",
    "script": "a button whose script goes to the app",
    "fetch": "a button that asks its server first",
    "slow": "a button whose server takes a while",
    "hand-over": "a link to a page that opens the app by itself",
    "popup": "a sign-in window that redirects to the app",
    "popup-hand-over": "a sign-in window with a page that opens the app by itself",
}


def fresh(path):
    control("ask", "clear")
    control("new-tab", f"{SITE}/no-frames")
    control("only")
    control("ask", "clear")
    control("go", SITE + path)


def asked(timeout=12):
    return wait("a question", lambda: state()["asks"], timeout) or []


def right(asks, site):
    """One question, about the app, from `site` ("": no page has shown yet)."""
    return len(asks) == 1 and " trek-test-app: " in asks[0]["headline"] and asks[0]["site"] == site


def run():
    for do, what in CLICKED.items():
        fresh(f"/app_links.html?do={do}")
        wait("the page", lambda: (lambda s: s["url"].endswith(f"do={do}") and not s["loading"])(state()), 10)
        time.sleep(0.5)
        control("click-page", "100", "100")
        asks = asked()
        check(f"{what} asks to open it", right(asks, HOST), asks)
    for path, what, site in (("/to-app", "an address that redirects to the app", ""),
                             ("/hand-over", "an address whose page opens the app by itself", HOST)):
        # In a tab of its own, which shows nothing before.
        control("ask", "clear")
        control("new-tab", SITE + path)
        asks = asked()
        check(f"{what}, typed, asks to open it", right(asks, site), asks)


def main():
    server = subprocess.Popen([sys.executable, os.path.join(HERE, "serve.py"), str(PORT)],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(0.6)
        run()
        control("ask", "clear")
    finally:
        server.terminate()
    failed = [r for r in base.results if not r[1]]
    if failed:
        print(f"App links: {len(failed)} of {len(base.results)} checks failed: "
              + "; ".join(r[0] for r in failed))
        sys.exit(1)
    print(f"App links: all {len(base.results)} checks passed.")


if __name__ == "__main__":
    main()
