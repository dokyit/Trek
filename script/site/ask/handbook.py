"""Static docs. Page order drives the navigation, search results and next links."""
import html
import json
import re
from itertools import groupby

import build as b


def search_links(docs):
    links = []
    index = {}
    for doc in docs:
        for part in re.split(r'(?=<h2 id=")', doc["body"]):
            if not part.strip():
                continue
            sections = b.sections_of(part)
            if not sections:
                continue
            fragment, title = sections[0]
            text = html.unescape(re.sub(r"<[^>]*>", " ", part))
            href = doc["path"] + fragment
            index[href] = " ".join(text.lower().split())
            links.append(f'<a href="{href}"><span>{html.escape(doc["h1"])}</span>{html.escape(title)}</a>')
    # One cacheable index for all pages, loaded before the deferred search handler.
    b.write(b.SITE / "assets/ask/docs-search.js",
            "const trekDocsIndex = " + json.dumps(index, ensure_ascii=False, indent=2) + ";\n")
    return "\n".join(links)


def sidebar(docs, current):
    groups = []
    for group, items in groupby(docs, key=lambda d: d["group"]):
        links = []
        for doc in items:
            here = ' aria-current="page"' if doc == current else ''
            links.append(f'<a href="{doc["path"]}"{here}>{html.escape(doc.get("label", doc["h1"]))}</a>')
        groups.append(f'<div><strong>{group}</strong>{"".join(links)}</div>')
    return "".join(groups)


def adjacent(docs, index):
    links = []
    for i, rel, label in [(index - 1, "prev", "← Previous"), (index + 1, "next", "Next →")]:
        if 0 <= i < len(docs):
            doc = docs[i]
            links.append(f'<a rel="{rel}" href="{doc["path"]}"><span>{label}</span>{html.escape(doc.get("label", doc["h1"]))}</a>')
    return "".join(links)


def write(docs):
    results = search_links(docs)
    sponsor = (f'<a href="{b.tour.SPONSORS_URL}">Sponsor Trek</a>' if b.DATA["sponsorsEnabled"] else "")
    for index, doc in enumerate(docs):
        path, title, desc = doc["path"], doc["h1"], doc["description"]
        crumbs = b.crumbs3("Docs", "/docs/", title, path) if index else b.crumbs("Docs", path)
        extra = doc.get("extra", "") + '<script src="/assets/ask/docs-search.js" defer></script>\n'
        head = b.head(doc.get("title", title + " · Trek Docs"), desc, path, desc, doc.get("ld", [crumbs]),
                      "article" if doc["kind"] == "guides" else "website", extra)
        parts = doc.get("parts") or b.sections_of(doc["body"])
        page = f'''{head}<body class="manual">
<a href="#main" class="skip">Skip to the page</a>
<header class="manual-bar">
  <button class="pages-menu" popovertarget="pages" aria-label="Browse docs">☰</button>
  <a class="lockup" href="/" aria-label="Trek, home">{b.MARK}<span>trek</span></a>
  <a href="/docs/" class="manual-name">Docs</a>
  <button class="find" hidden><svg aria-hidden="true" width="16" height="16" viewBox="0 0 20 20" class="stroke"><circle cx="8" cy="8" r="6"/><path d="m13 13 5 5"/></svg>Search<span> docs</span><kbd>/</kbd></button>
  <a href="/#install">Download ↓</a>
</header>
<div class="manual-grid" id="top">
  <nav id="pages" aria-label="Documentation" popover>{sidebar(docs, doc)}
    <a href="/support/">Contact support ↗</a>
  </nav>
  {b.contents_nav(parts)}
  <main id="main">
    <h1 id="doc-h">{html.escape(title)}</h1>
    <p class="summary">{doc.get("lede", desc)}</p>
    <div class="prose">{doc["body"]}</div>{doc.get("after", "")}
    <nav class="adjacent" aria-label="More docs">{adjacent(docs, index)}</nav>
  </main>
</div>
<footer><a href="/compare/">Compare</a><a href="/support/">Support</a><a href="/privacy/">Privacy</a>{sponsor}</footer>
<dialog class="search" aria-label="Search docs">
  <div><input type="search" placeholder="Search docs" aria-label="Search docs" autofocus><button>Close</button></div>
  <nav aria-label="Search results">{results}</nav>
  <p hidden role="status">No matching sections. Try a shorter search.</p>
</dialog>
</body></html>
'''
        b.write(b.SITE / path.strip("/") / "index.html", page)
