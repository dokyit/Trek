"""make_home.py PAINTINGS_DIR OUT_DIR  -- the site's paintings, cut to what each place shows and no more.

Each piece is one region of a public-domain painting (SOURCES.md), by day as it is and by night
graded dark, written as AVIF and WebP at the widths the page asks for. Run with Pillow 11.3 or
newer (it writes AVIF) and numpy:

    uv run --with pillow --with numpy python -I script/site/art/make_home.py PAINTINGS site/assets/img/art
"""
import os, sys
import numpy as np
from PIL import Image, ImageEnhance
Image.MAX_IMAGE_PIXELS = None
SRC, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)

# name: (painting, region as fractions x0 y0 x1 y1, widths, night grade)
# night grade: gamma, red, green, blue, saturation, knee start, knee slope
MERCED_NIGHT = (1.9, 0.46, 0.62, 0.95, 0.45, 0.42, 0.55)
LAKE_NIGHT = (1.6, 0.46, 0.62, 0.95, 0.45, 0.42, 0.55)
PIECES = {
    # First screen: the cliff, the sky and the far peak, down to the lake.
    "valley": ("merced", (0.02, 0.015, 0.80, 0.80), (1500, 2040, 2972), MERCED_NIGHT),
    # The same, for a phone: the peak over the water.
    "valley-phone": ("merced", (0.30, 0.015, 0.62, 0.80), (780, 1170), MERCED_NIGHT),
    # Closing: the lake and its shore.
    # It stops above the painter's signature, and its night is graded lighter so the pines at the right keep their shapes.
    "lake": ("merced", (0.015, 0.525, 0.985, 0.95), (1440, 2160, 2880), LAKE_NIGHT),
    "lake-phone": ("merced", (0.20, 0.56, 0.62, 0.985), (780, 1170), MERCED_NIGHT),
    # One picture in the middle stands on a painting of its own, so the valley is kept for the first
    # screen and the end. Handing off and checking: the gorge in its haze, the birch at the left.
    "gorge": ("kauterskill", (0.02, 0.27, 0.98, 0.675), (1120, 2240), MERCED_NIGHT),
    "gorge-phone": ("kauterskill", (0.02, 0.10, 0.60, 0.92), (700, 1050), MERCED_NIGHT),
}

def grade(im, g):
    gamma, mr, mg, mb, sat, k, sl = g
    im = ImageEnhance.Color(im).enhance(sat)
    a = (np.asarray(im).astype(np.float64) / 255) ** gamma * np.array([mr, mg, mb])
    a = np.where(a > k, k + (a - k) * sl, a)   # tones above the knee rise slowly, so a night sky keeps no glare
    return Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8))

only = sys.argv[3:]
for name, (painting, (x0, y0, x1, y1), widths, night) in PIECES.items():
    if only and name not in only: continue
    im = Image.open(f"{SRC}/{painting}.jpg").convert("RGB"); w, h = im.size
    cut = im.crop((int(w * x0), int(h * y0), int(w * x1), int(h * y1)))
    for tone, piece in (("day", cut), ("night", grade(cut, night))):
        for wd in widths:
            wd = min(wd, piece.width)
            small = piece.resize((wd, round(piece.height * wd / piece.width)), Image.LANCZOS)
            big = 8 if wd > 2500 else 0   # the largest cuts are shown at 2x, where a coarser file looks the same
            for ext, kw in (("avif", dict(quality=(48 if tone == "day" else 44) - big, speed=3)), ("webp", dict(quality=(70 if tone == "day" else 62) - 2 * big, method=6))):
                p = f"{OUT}/{name}-{tone}-{wd}.{ext}"
                small.save(p, **kw)
                print(f"{p}  {small.size[0]}x{small.size[1]}  {os.path.getsize(p) // 1024} KB")
