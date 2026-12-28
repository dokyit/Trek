"""Tell Bing, Yandex and the other IndexNow engines which pages on trekdesktop.com changed.

indexnow.py [--dry-run] [--changed COMMIT] [--wait SECONDS] [URL ...]

With no URLs it sends every page in site/sitemap.xml. With --changed it sends only the pages of the
sitemap whose words or markup differ from that commit, with the pages that left the sitemap since,
and nothing if there are none (with URLs too, only those among them): a new version stamp on a stylesheet is not a change. The engines fetch
the pages at once, so a page must be live before it is sent: --wait looks at trekdesktop.com until it
serves these files, and leaves out the pages that it doesn't serve within that time. .github/workflows/indexnow.yml runs it after a push to main.

The key is the name of the one 32-character .txt file in site/, which holds the key itself; the
engines fetch it to check that the request comes from the site's owner. It is public, and needs no
account. One request covers up to 10,000 addresses.
"""
import argparse
import http.client
import json
import re
import subprocess
import sys
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
SITE = ROOT / "site"
HOST = "trekdesktop.com"
AT_ONCE = 8      # pages looked at together
LAST_LOOK = 5    # seconds a look gets, even with the wait nearly over


def page_file(url):
    """The file in the repository that is served at a sitemap address."""
    return "site/" + (url.split(HOST, 1)[1].strip("/") + "/index.html").lstrip("/")


def words(page):
    """A page without its asset stamps, or the comments Cloudflare takes out."""
    return re.sub(r"\s+", " ", re.sub(r"<!--.*?-->", "", re.sub(r"\?v=[0-9a-f]{8}", "", page), flags=re.S))


def sitemap(xml):
    return re.findall(r"<loc>([^<]+)</loc>", xml)


def at(commit, file):
    """A file as it was at a commit, or None."""
    old = subprocess.run(["git", "show", f"{commit}:{file}"], cwd=ROOT, capture_output=True, text=True)
    return None if old.returncode else old.stdout


def changed_since(commit, now):
    """The pages of the sitemap `now` that differ from a commit, and those that left it since."""
    before = at(commit, "site/sitemap.xml")
    if before is None:   # a first push, or a history that was rewritten
        print(f"no sitemap at {commit}, so every page counts as changed")
        return now
    changed = [u for u in now if words(at(commit, page_file(u)) or "") != words((ROOT / page_file(u)).read_text())]
    return changed + [u for u in sitemap(before) if u not in now]


def is_live(url, timeout):
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (compatible; site-deploy-check)", "Cache-Control": "no-cache"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            if not (ROOT / page_file(url)).exists():
                return r.url.split("#")[0] != url   # a page that went must lead elsewhere
            return words(r.read().decode()) == words((ROOT / page_file(url)).read_text())
    except urllib.request.HTTPError as e:
        return e.code in (404, 410) and not (ROOT / page_file(url)).exists()
    except (OSError, http.client.HTTPException):
        return False


def wait_until_live(urls, seconds):
    """The addresses still not live when the time is up.

    Each round looks at every page, a few at once, so a slow page doesn't use up the others' look. A
    look that starts with the time nearly up still gets LAST_LOOK seconds, so the last round can end
    a little late."""
    end = time.monotonic() + seconds

    def look(url):
        return is_live(url, max(LAST_LOOK, min(20, end - time.monotonic())))

    with ThreadPoolExecutor(AT_ONCE) as pool:
        while True:
            urls = [url for url, live in zip(urls, pool.map(look, urls)) if not live]
            left = end - time.monotonic()
            if not urls or left <= 0:
                return urls
            time.sleep(min(20, left))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("urls", nargs="*", metavar="URL")
    ap.add_argument("--dry-run", action="store_true", help="print the request, send nothing")
    ap.add_argument("--changed", metavar="COMMIT", help="only the pages that differ from this commit")
    ap.add_argument("--wait", type=int, metavar="SECONDS", help="first wait until the pages are live")
    args = ap.parse_args()

    keys = [f for f in SITE.glob("*.txt") if re.fullmatch(r"[0-9a-f]{32}", f.stem) and f.read_text().strip() == f.stem]
    if len(keys) != 1:
        sys.exit(f"expected one IndexNow key file in {SITE}, found {len(keys)}")
    key = keys[0].stem
    now = sitemap((SITE / "sitemap.xml").read_text())
    urls = args.urls or now
    if args.changed:
        urls = [u for u in changed_since(args.changed, now) if u in urls or not args.urls]
        if not urls:
            print("no page changed, nothing to send")
            return
    if args.wait is not None:
        late = wait_until_live(urls, args.wait)
        if late:
            # Often a later push already replaced them: that push sends its own.
            print("::warning::not live in time, so left out: " + " ".join(late))
            urls = [u for u in urls if u not in late]
        if not urls:
            sys.exit("no page went live, so nothing was sent")
    body = {"host": HOST, "key": key, "keyLocation": f"https://{HOST}/{key}.txt", "urlList": urls}
    if args.dry_run:
        print(json.dumps(body, indent=2))
        return
    req = urllib.request.Request("https://api.indexnow.org/indexnow", data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json; charset=utf-8"}, method="POST")
    with urllib.request.urlopen(req, timeout=30) as r:
        # 200: received. 202: received, the key is still being checked.
        print(r.status, f"{len(urls)} addresses sent")


if __name__ == "__main__":
    main()
