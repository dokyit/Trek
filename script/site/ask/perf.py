"""The site's performance figures, from performance.json: the one place they are written.
The home page, Compare's charts and the guide that quotes a figure all ask here."""
import json
import math
import re
from pathlib import Path

P = json.loads((Path(__file__).resolve().parent / "performance.json").read_text())
TREK = P["trek"]


def n(value):
    """1490 as 1,490."""
    return f"{value:,}"


def note(text, **more):
    return text.format(**TREK, **more)


def memory():
    """What viz.bars draws: Trek's label and megabytes, each other app's by its key, the note, the sources."""
    m = P["memory"]
    return {"title": m["title"], "unit": m["unit"], "trek": [f'Trek {TREK["version"]}', m["trek"]],
            "apps": {k: [f'{a["name"]} {a["version"]}', a["mb"]] for k, a in m["apps"].items()},
            "note": note(m["note"]), "sources": m["sources"]}


def own(key):
    o = dict(P[key])
    o["note"] = note(o["note"])
    return o


def launch_ms():
    """The figure the home page shows: the launch with the most threads in the list."""
    return P["launch"]["rows"][-1][1]


def squares():
    """The home page's drawing: (class, name, megabytes, side), smallest first. A square's area is the
    app's memory, so its side is the root of its megabytes."""
    m = P["memory"]
    rows = [("Trek", m["trek"])] + [(a["name"], a["mb"]) for a in m["apps"].values()]
    rows.sort(key=lambda r: r[1])
    return [("a-" + re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-"), name, mb, math.sqrt(mb)) for name, mb in rows]


def figures_css():
    """The squares' sizes as a stylesheet: the page allows no inline styles. On a phone the squares
    take two rows, the two largest in the second, which sets the scale there."""
    sq = squares()
    sides = [s for *_, s in sq]
    small, large = sum(sides[:-2]), sum(sides[-2:])
    if small > large:
        raise SystemExit("performance.json: on a phone the small squares no longer fit over the two largest; home.css needs another split")
    trek = next(s for c, name, mb, s in sq if name == "Trek")
    rules = "".join(f".{c} {{ --side: {s:.3f}; }}\n" for c, _, _, s in sq)
    return ("/* Written by script/site/ask/build.py from performance.json: change the figures there, not here. */\n"
            f".draw {{ --sum: {sum(sides):.3f}; --sum-phone: {large:.3f}; --gaps: {len(sq) - 1}; --trek: {trek:.3f}; }}\n{rules}")


def fill(text):
    """{{perf:idle_before}} and the like, in a page's words."""
    idle = P["idle_agents"]["rows"]
    words = {"idle_before": n(idle[0][1]), "idle_after": n(idle[-1][1]), "memory": n(P["memory"]["trek"]),
             "launch": n(launch_ms()), "version": TREK["version"]}
    return re.sub(r"\{\{perf:(\w+)\}\}", lambda m: words[m.group(1)], text)
