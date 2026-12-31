"""home_looks.py CAPS  -- the close looks' own cuts, from the captures script/site/home.sh made (2x, lossless).
Run it again after new captures:  python script/site/home_looks.py site/assets/img/home   (a Python with Pillow)

    look-inbox     the Inbox and its waiting threads alone, from detail-inbox (phones)
    look-browser-short  the Browser's pane down to its first button (phones)
It also writes NAME@1x.webp beside every crop that has none.
Edges are in points of the 1120 x 700 window (or of the crop) and follow the app's layout when the
captures were made; look at the two files after a new capture.
"""
import sys
from PIL import Image
CAPS = sys.argv[1]
CUTS = {  # name: (from, left, top, right, bottom) in points
    "look-inbox": ("detail-inbox", 0, 0, 272, 141),
    "look-browser-short": ("home-handed", 729, 35, 1112, 384),
}
for name, (src, l, t, r, b) in CUTS.items():
    for tone in ("paper", "night"):
        im = Image.open(f"{CAPS}/{src}-{tone}.webp").convert("RGB")
        im.crop((l * 2, t * 2, r * 2, min(b * 2, im.height))).save(f"{CAPS}/{name}-{tone}.webp", lossless=True, method=6)
    print(name, r - l, "x", b - t)

# Every crop also at 1x, as the windows have it: without one a screen that isn't high-density takes the
# 2x file for 1x and draws it twice as large wherever the page lets a picture size itself.
import glob, os
for f in sorted(glob.glob(f"{CAPS}/*-paper.webp") + glob.glob(f"{CAPS}/*-night.webp")):
    one = f[:-5] + "@1x.webp"
    if "@1x" in f or (os.path.exists(one) and os.path.getmtime(one) >= os.path.getmtime(f)): continue
    im = Image.open(f).convert("RGB")
    im.resize((round(im.width / 2), round(im.height / 2)), Image.LANCZOS).save(one, lossless=True, method=6)
