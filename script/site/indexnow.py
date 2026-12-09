"""Tell Bing, Yandex and the other IndexNow engines which pages on trekdesktop.com changed.

indexnow.py [--dry-run] [URL ...]

Run it once a change is live on trekdesktop.com (after the deploy, never before: the engines fetch
the pages at once). With no URLs it sends every page in site/sitemap.xml. The key is the name of
the one 32-character .txt file in site/, which holds the key itself; the engines fetch it to check
that the request comes from the site's owner. One request covers up to 10,000 addresses.
"""
import json
import re
import sys
import urllib.request
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent.parent / "site"
HOST = "trekdesktop.com"

keys = [f for f in SITE.glob("*.txt") if re.fullmatch(r"[0-9a-f]{32}", f.stem) and f.read_text().strip() == f.stem]
if len(keys) != 1:
    sys.exit(f"expected one IndexNow key file in {SITE}, found {len(keys)}")
key = keys[0].stem
args = [a for a in sys.argv[1:] if not a.startswith("--")]
urls = args or re.findall(r"<loc>([^<]+)</loc>", (SITE / "sitemap.xml").read_text())
body = {"host": HOST, "key": key, "keyLocation": f"https://{HOST}/{key}.txt", "urlList": urls}
if "--dry-run" in sys.argv:
    print(json.dumps(body, indent=2))
    sys.exit(0)
req = urllib.request.Request("https://api.indexnow.org/indexnow", data=json.dumps(body).encode(),
                             headers={"Content-Type": "application/json; charset=utf-8"}, method="POST")
with urllib.request.urlopen(req, timeout=30) as r:
    # 200: received. 202: received, the key is still being checked.
    print(r.status, f"{len(urls)} addresses sent")
