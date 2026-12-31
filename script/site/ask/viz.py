"""The compare pages' visual parts: a matrix of marks, small bar charts and the pick cards.

Every part is a real table or list, so a screen reader reads it as one, and the marks and bars are
drawn on top: a mark is an inline SVG beside its word (the word is hidden from sight, not from a
reader), and a bar is an SVG whose width is an attribute, since the site's CSP allows no inline
styles. The facts are in compare_data.json, each one restating a cell of a page's own table; the
measured figures are in performance.json (perf.py).
"""
import html
import json
from pathlib import Path

import perf

DATA = json.loads((Path(__file__).parent / "compare_data.json").read_text())
FEATURES = DATA["features"]
WORDS = {"y": "Yes", "p": "Partly", "n": "No", "u": "Not stated"}
GLYPH = {
    "y": '<circle cx="8" cy="8" r="6.25"/>',
    "p": '<circle cx="8" cy="8" r="5.5" class="o"/><path d="M8 2.5a5.5 5.5 0 0 0 0 11z"/>',
    "n": '<circle cx="8" cy="8" r="5.5" class="o"/>',
    "u": '<path d="M4.5 8h7" class="o"/>',
}


def glyph(k):
    return f'<svg class="mk mk-{k}" viewBox="0 0 16 16" aria-hidden="true" focusable="false">{GLYPH[k]}</svg>'


def split(v):
    k, _, note = v.partition("|")
    return k, note


def word(k, note):
    # "Up to the agent" says more than "Not stated", so it stands in for the word.
    return note if k == "u" and note.startswith("Up to") else WORDS[k]


def legend():
    items = "".join(f'<li>{glyph(k)}{w}</li>' for k, w in WORDS.items())
    return f'<ul class="mx-key" aria-label="What the marks mean">{items}</ul>'


def matrix(cols, caption, notes=True, links=None, cls="", features=None):
    """cols: [(name, {feature: "k|note"})], Trek first. One row per feature."""
    links = links or {}
    head = "".join(
        f'<th scope="col"{" class=mx-trek" if i == 0 else ""}>'
        + (f'<a href="{links[n]}">{html.escape(n)}</a>' if n in links else html.escape(n)) + "</th>"
        for i, (n, _) in enumerate(cols))
    rows = []
    for key, label in features or FEATURES:
        cells = []
        for i, (col, marks) in enumerate(cols):
            k, note = split(marks[key])
            w = word(k, note)
            extra = f'<span class="vh">.</span> <span class="mx-note">{html.escape(note)}</span>' if notes and note and note != w else (
                f'<span class="vh">. {html.escape(note)}</span>' if note and note != w else "")
            cells.append(f'<td class="mx-c mx-{k}{" mx-trek" if i == 0 else ""}" data-col="{html.escape(col)}">{glyph(k)}<span class="{"mx-w" if notes else "vh"}">{html.escape(w)}</span>{extra}</td>')
        rows.append(f'<tr><th scope="row">{html.escape(label)}</th>{"".join(cells)}</tr>')
    return aria(f'<div class="mx-wrap {cls}"><table class="mx mx-n{len(cols)}"><caption class="vh">{html.escape(caption)}</caption>'
            f'<thead><tr><td></td>{head}</tr></thead><tbody>{"".join(rows)}</tbody></table></div>')


def aria(t):
    """Roles on every part of a table, so it stays a table to a reader when a phone's layout
    changes how its rows are displayed (WebKit drops table semantics otherwise)."""
    import re
    t = t.replace("<table ", '<table role="table" ', 1).replace("<tr>", '<tr role="row">').replace("<td></td>", '<td role="cell"></td>')
    t = re.sub(r'<th scope="col"', '<th role="columnheader" scope="col"', t)
    t = re.sub(r'<th scope="row"', '<th role="rowheader" scope="row"', t)
    t = re.sub(r'<thead>', '<thead role="rowgroup">', t)
    t = re.sub(r'<tbody>', '<tbody role="rowgroup">', t)
    return re.sub(r'<td class=', '<td role="cell" class=', t)


def fmt(v):
    return f"{v:,}"


def sources(items):
    return " · ".join(f'<a class="text-link" href="{html.escape(u)}">{html.escape(t)}</a>' for t, u in items)


def bars(fid, title, rows, unit, note, srcs, top=None, lower_better=False):
    """rows: [(label, value, is_trek, suffix)]. A table whose value cells carry a bar."""
    top = top or max(v for _, v, *_ in rows)
    trs = []
    for label, v, trek, *rest in rows:
        suffix = rest[0] if rest else ""
        # The bar's length is the <svg>'s width attribute, a share of the cell that leaves room for
        # the value at its end.
        w = max(0.8, round(v / top * 64, 2))
        bar = (f'<svg class="bar" width="{w}%" height="14" aria-hidden="true" focusable="false">'
               f'<rect width="100%" height="100%" rx="3"/></svg>')
        val = f'{fmt(v)} {unit}' if unit else fmt(v)
        trs.append(f'<tr{" class=is-trek" if trek else ""}><th scope="row">{html.escape(label)}</th>'
                   f'<td><div class="bar-cell">{bar}<span class="bar-v">{val}{suffix}</span></div></td></tr>')
    sub = '<span class="viz-sub">Lower is lighter</span>' if lower_better else ""
    return (f'<figure class="viz" aria-labelledby="{fid}-t">'
            f'<figcaption><span class="viz-t" id="{fid}-t">{html.escape(title)}</span>{sub}</figcaption>'
            f'<table class="bars"><thead class="vh"><tr><th scope="col">App</th><th scope="col">{html.escape(unit or "Count")}</th></tr></thead>'
            f'<tbody>{"".join(trs)}</tbody></table>'
            f'<p class="viz-note">{html.escape(note)} {sources(srcs)}</p></figure>')


def memory_chart(fid, keys):
    m = perf.memory()
    rows = [(m["trek"][0], m["trek"][1], True)] + [(m["apps"][k][0], m["apps"][k][1], False) for k in keys]
    rows = [rows[0]] + sorted(rows[1:], key=lambda r: r[1])
    return bars(fid, m["title"], rows, m["unit"], m["note"], m["sources"], lower_better=True)


def agents_chart(fid, others):
    """others: [(name, count, acp)]."""
    a = DATA["agents"]
    acp = '<span class="bar-acp"> + ACP</span>'
    rows = [(a["trek"][0], a["trek"][1], True, acp if a["trek"][2] else "")] + [
        (n, c, False, acp if x else "") for n, c, x in sorted(others, key=lambda o: -o[1])]
    return bars(fid, a["title"], rows, "", a["note"], a["sources"])


def own_chart(fid, key):
    o = perf.own(key)
    rows = [(l, v, i == len(o["rows"]) - 1 if key == "idle_agents" else True) for i, (l, v) in enumerate(o["rows"])]
    return bars(fid, o["title"], rows, o["unit"], o["note"], o["sources"], top=o.get("max"), lower_better=key == "idle_agents")


def pick_card(sid, name, items, why_html, trek=False):
    lis = "".join(f"<li>{html.escape(x)}</li>" for x in items)
    why = f'<details class="pick-why"><summary>Why, with sources<span class="pm" aria-hidden="true"></span></summary>{why_html}</details>' if why_html else ""
    return (f'<section class="pick{" pick-trek" if trek else ""}" id="{sid}" aria-labelledby="{sid}-h">'
            f'<h2 id="{sid}-h"><span class="pick-pre">Pick</span> {html.escape(name)} <span class="pick-pre">if you want</span></h2>'
            f'<ul class="pick-list">{lis}</ul>{why}</section>')


def product(slug):
    return DATA["products"][slug]


def compare_cols(slug):
    p = product(slug)
    return [("Trek", DATA["trek"])] + list(p["cols"].items())


def numbers(slug):
    """The charts a compare page has data for, or ''."""
    p = product(slug)
    figs = []
    if p.get("memory"):
        figs.append(memory_chart(f"mem-{slug}", [p["memory"]]))
    if p.get("agents_named"):
        n, acp = p["agents_named"]
        figs.append(agents_chart(f"agents-{slug}", [(p["short"], n, acp)]))
    return "".join(figs)


def worktrees(part):
    """The worktrees page's matrix or its pick cards, placed at <!--viz:wt-matrix--> and <!--viz:wt-picks-->."""
    w = DATA["worktrees"]
    if part == "wt-matrix":
        names = [n for n, _ in w["cols"]]
        return matrix(w["cols"], "What " + ", ".join(names[:-1]) + " and " + names[-1] + " do with worktrees", features=w["features"]) + legend()
    cards = "".join(
        f'<section class="pick{" pick-trek" if n == "Trek" else ""}" aria-label="Pick {html.escape(n)}">'
        f'<p class="pick-h"><span class="pick-pre">Pick</span> {html.escape(n)} <span class="pick-pre">if you want</span></p>'
        f'<ul class="pick-list">{"".join(f"<li>{html.escape(x)}</li>" for x in items)}</ul></section>' for n, items in w["picks"])
    return f'<div class="pick-row">{cards}</div>'
