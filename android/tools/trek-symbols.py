#!/usr/bin/env python3
"""Make Android's drawings of Trek's own symbols from the icons the desktop app draws.

  python3 android/tools/trek-symbols.py [icons folder]

Draws each `lucide_…` and `trek_…` drawable that `TrekSymbol` (ui/Symbols.kt) names, from the
`gpui-kit-assets` crate the desktop app is built with (Cargo.toml), in Cargo's registry, or from
Trek's own drawings in crates/trek-assets. A name ending in `_semibold` is the same icon at the
iPhone's semibold. The iPhone's come from ios/scripts/lucide-symbols.swift, and
crates/trek-assets/tests/phone_symbols.rs fails while either is behind the desktop's.

The icon keeps its 24-unit grid inside a margin: the iPhone's symbols draw it 1.08 times as wide as
the text's points, and the app gives every symbol a box of 1.2 times (`sym`).
"""
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SYMBOLS = ROOT / "android/app/src/main/java/dev/trek/mobile/ui/Symbols.kt"
OUT = ROOT / "android/app/src/main/res/drawable"
OWN = ROOT / "crates/trek-assets/assets/icons"
SHAPE = re.compile(r"<(path|rect|circle|ellipse|line|polyline|polygon)\b[^>]*>")
BOX = 24 * 1.2 / 1.08


def lucide_folder():
    if len(sys.argv) > 1:
        return Path(sys.argv[1])
    version = re.search(r'gpui-kit = \{ version = "=([0-9.]+)"', (ROOT / "Cargo.toml").read_text())[1]
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    for icons in home.glob(f"registry/src/*/gpui-kit-assets-{version}/assets/icons"):
        return icons
    sys.exit(f"gpui-kit-assets {version} isn't in Cargo's registry: run `cargo fetch`, or name the icons folder")


def num(v):
    return f"{v:.4f}".rstrip("0").rstrip(".")


def flags_apart(d):
    """Path data with a space after each flag of an arc: SVG may write `0 00-2.474`, where Compose
    reads one number for the two flags and leaves the arc out."""
    number = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")

    def arc(m):
        out, at, n = m[1], 0, 0
        body = m[2]
        while at < len(body):
            if body[at] in " ,\t\n":
                out, at = out + body[at], at + 1
                continue
            flag = n % 7 in (3, 4)
            word = body[at] if flag else number.match(body, at)[0]
            out, at, n = out + word, at + len(word), n + 1
            if flag and re.match(r"[\d.]", body[at:]):
                out += " "
        return out
    return re.sub(r"([aA])([^a-zA-Z]*)", arc, d)


def path(kind, a):
    """A shape as path data: Lucide's paths as they are, the rest drawn out."""
    def n(key, default=0.0):
        return float(a.get(key, default))
    if kind == "path":
        return flags_apart(a["d"])
    if kind in ("circle", "ellipse"):
        rx, ry = (n("r"), n("r")) if kind == "circle" else (n("rx"), n("ry"))
        rx_, ry_, across = num(rx), num(ry), num(2 * rx)
        return f"M{num(n('cx') - rx)} {num(n('cy'))}a{rx_} {ry_} 0 1 0 {across} 0a{rx_} {ry_} 0 1 0 -{across} 0"
    if kind == "line":
        return f"M{a['x1']} {a['y1']}L{a['x2']} {a['y2']}"
    if kind == "rect":
        x, y, w, h = n("x"), n("y"), n("width"), n("height")
        r = min(n("rx", n("ry")), w / 2, h / 2)
        if not r:
            return f"M{num(x)} {num(y)}h{num(w)}v{num(h)}h-{num(w)}z"
        s, across, down = num(r), num(w - 2 * r), num(h - 2 * r)
        return (f"M{num(x + r)} {num(y)}h{across}a{s} {s} 0 0 1 {s} {s}v{down}a{s} {s} 0 0 1 -{s} {s}"
                f"h-{across}a{s} {s} 0 0 1 -{s} -{s}v-{down}a{s} {s} 0 0 1 {s} -{s}z")
    points = a["points"].replace(",", " ").split()
    pairs = [" ".join(points[i:i + 2]) for i in range(0, len(points), 2)]
    return "M" + "L".join(pairs) + ("z" if kind == "polygon" else "")


def drawable(svg, credit, width):
    tags = [(m[1], " ".join(m[0].split())) for m in SHAPE.finditer(svg)]
    margin = num((BOX - 24) / 2)
    lines = [
        '<?xml version="1.0" encoding="utf-8"?>',
        f"<!-- {credit}, as the desktop app draws it; made by android/tools/trek-symbols.py. -->",
        # What it was made from, so the check can tell when the desktop's drawing has changed since.
        f"<!-- From: {''.join(tag for _, tag in tags)} -->",
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
        '    android:width="24dp" android:height="24dp"',
        f'    android:viewportWidth="{num(BOX)}" android:viewportHeight="{num(BOX)}">',
        f'    <group android:translateX="{margin}" android:translateY="{margin}">',
    ]
    for kind, tag in tags:
        data = path(kind, dict(re.findall(r'([a-zA-Z0-9-]+)="([^"]*)"', tag)))
        lines.append(f'        <path android:pathData="{data}" android:strokeColor="#FFFFFFFF" android:strokeWidth="{width}" '
                     'android:strokeLineCap="round" android:strokeLineJoin="round" />')
    return "\n".join(lines + ["    </group>", "</vector>", ""])


def main():
    lucide = lucide_folder()
    named = SYMBOLS.read_text().split("object TrekSymbol")[1]
    for name in sorted(set(re.findall(r"R\.drawable\.((?:lucide|trek)_\w+)", named))):
        source, icon = name.removesuffix("_semibold").split("_", 1)
        icon = icon.replace("_", "-")
        folder, credit = (lucide, f'Lucide "{icon}" (ISC License, lucide.dev)') if source == "lucide" else (OWN, f'Trek\'s own "{icon}"')
        svg = (folder / f"{icon}.svg").read_text()
        (OUT / f"{name}.xml").write_text(drawable(svg, credit, "2.62" if name.endswith("_semibold") else "2"))
        print(f"{name}.xml")


main()
