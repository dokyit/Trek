#!/usr/bin/env python3
"""Render Trek's Windows icons from the brand SVGs (the Windows twin of the icon steps in bundle.sh).

Writes:
  assets/brand/trek.ico                                 the app icon (night, as the Mac bundle's
                                                        .icns, but its tile fills the box:
                                                        trek-icon-night-full.svg), 16 20 24 32 48 64 128 256 px,
                                                        embedded in trek.exe by crates/trek-app/build.rs;
                                                        16 and 32 px from the art drawn for those sizes
                                                        (trek-icon-night-16.svg, -32.svg)
  assets/brand/trek-paper.ico, trek-glass.ico           the other two Appearance › App icon choices,
                                                        same sizes, embedded as resources 2 and 3
                                                        (winsys::icon_resource has the ids)
  crates/trek-assets/assets/brand/tray/{state}-{theme}-{px}.png
                                                        the system tray glyphs, state is idle |
                                                        working | attention, px is 16 20 24 32 (the
                                                        tray's size at 100% 125% 150% 200% display
                                                        scale). `light` is for a light taskbar
                                                        (black glyph), `dark` for a dark one (white).
                                                        The attention glyph's dot is ember, the one
                                                        colour for "needs you" (docs/COLOUR.md).
  crates/trek-assets/assets/brand/menubar-{working,attention}-{theme}.png
                                                        the Mac's needs-you glyph, 44 px, per menu
                                                        bar: not a template, so its dot stays ember.

Needs `resvg` on PATH (cargo install resvg; the same renderer bundle.sh uses) and nothing else:
Python's standard library packs the .ico. Run from anywhere: python script/windows-icons.py
(`--glyphs` writes only the tray and menu bar glyphs).
"""
import os
import shutil
import struct
import subprocess
import sys
import tempfile

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
BRAND = os.path.join(ROOT, "assets", "brand")
TRAY_OUT = os.path.join(ROOT, "crates", "trek-assets", "assets", "brand", "tray")
ICO_SIZES = [16, 20, 24, 32, 48, 64, 128, 256]
# Sizes with art of their own (assets/brand/trek_icon.py's small sizes: the signpost drawn pixel
# by pixel), where the full art blurs. The rest scale the full art.
SMALL_ART = [16, 32]
TRAY_SIZES = [16, 20, 24, 32]
STATES = ["idle", "working", "attention"]
# The dots, on a light bar and on a dark one: ember for needs-you (site/DESIGN.md), blue for
# working (crates/trek-palette's WORKING).
DOTS = {
    "needs-you": {"light": "#EE5A24", "dark": "#FF7A3D"},
    "working": {"light": "#2563C9", "dark": "#7DB3FF"},
}
MENUBAR_OUT = os.path.join(ROOT, "crates", "trek-assets", "assets", "brand")
# Night is the Mac bundle's icon (script/bundle.sh: the signpost on navy) and the exe's own;
# paper and glass are the other two Appearance can put on the windows while Trek runs.
APP_ICONS = [("trek.ico", "trek-icon-night"), ("trek-paper.ico", "trek-icon-paper"), ("trek-glass.ico", "trek-icon-glass")]


def resvg(svg, out, px):
    subprocess.run([RESVG, "-w", str(px), "-h", str(px), svg, out], check=True)


def whitened(svg_text):
    """The glyph SVGs draw black; a dark taskbar wants white. A filter on a wrapping group turns
    everything white and keeps the alpha (recolouring the fills would break the attention
    glyph's mask, which cuts its hole with black)."""
    head, rest = svg_text.split(">", 1)
    body, tail = rest.rsplit("</svg>", 1)
    return f'{head}><g filter="brightness(0) invert(1)">{body}</g></svg>{tail}'


def ico(frames):
    """A .ico of PNG frames (Vista and later read PNG at every size). `frames` is [(px, bytes)]."""
    out = struct.pack("<HHH", 0, 1, len(frames))
    offset = 6 + 16 * len(frames)
    for px, data in frames:
        # Width and height 0 mean 256; 0 colours and planes/bit count as for 32-bit colour.
        out += struct.pack("<BBBBHHII", px % 256, px % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    return out + b"".join(data for _, data in frames)


def themed(svg_text, theme):
    """The glyph for a light bar (black) or a dark one (white), its dot (the circle with
    id="needs-you" or id="working") in that bar's colour for it, kept out of the whitening."""
    head, rest = svg_text.split(">", 1)
    body, tail = rest.rsplit("</svg>", 1)
    dot = ""
    for name, colours in DOTS.items():
        start = body.find(f'<circle id="{name}"')
        if start >= 0:
            end = body.index("/>", start) + 2
            dot += body[start:end].replace('fill="#000"', f'fill="{colours[theme]}"')
            body = body[:start] + body[end:]
    if theme == "dark":
        body = f'<g filter="brightness(0) invert(1)">{body}</g>'
    return f"{head}>{body}{dot}</svg>{tail}"


def glyphs(tmp):
    os.makedirs(TRAY_OUT, exist_ok=True)
    for state in STATES:
        with open(os.path.join(BRAND, f"menubar-{state}.svg")) as f:
            black = f.read()
        for theme in ("light", "dark"):
            svg = os.path.join(tmp, f"{state}-{theme}.svg")
            with open(svg, "w") as f:
                f.write(themed(black, theme))
            for px in TRAY_SIZES:
                resvg(svg, os.path.join(TRAY_OUT, f"{state}-{theme}-{px}.png"), px)
            if state != "idle":
                resvg(svg, os.path.join(MENUBAR_OUT, f"menubar-{state}-{theme}.png"), 44)


def main():
    global RESVG
    RESVG = shutil.which("resvg")
    if not RESVG:
        sys.exit("resvg isn't on PATH: cargo install resvg --locked")
    tmp = tempfile.mkdtemp()
    try:
        if "--glyphs" in sys.argv:
            glyphs(tmp)
            print("wrote", os.path.relpath(TRAY_OUT, ROOT), "and the menu bar's working and needs-you glyphs")
            return
        for name, icon in APP_ICONS:
            frames = []
            for px in ICO_SIZES:
                png = os.path.join(tmp, f"app-{px}.png")
                art = f"{icon}-{px if px in SMALL_ART else 'full'}.svg"
                resvg(os.path.join(BRAND, art), png, px)
                with open(png, "rb") as f:
                    frames.append((px, f.read()))
            with open(os.path.join(BRAND, name), "wb") as f:
                f.write(ico(frames))

        glyphs(tmp)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    print("wrote assets/brand/trek.ico, trek-paper.ico, trek-glass.ico and", os.path.relpath(TRAY_OUT, ROOT))


if __name__ == "__main__":
    main()
