"""The guides, the feature pages, docs and comparisons, and the files search engines and AI assistants read.

Run by build.py after the home, compare and legal pages (python3 script/site/ask/build.py,
then python3 script/site/stamp.py site). It writes:

    site/guides/<slug>/index.html      from content/guides/<slug>.html
    site/features/<slug>/index.html    from content/features/<slug>.html
    site/<slug>/index.html             from content/pages/<slug>.html (a top-level page, such as /worktrees/)
    site/docs/, site/features/, site/compare/   the hubs
    site/sitemap.xml                   every page, with its lastmod
    site/llms.txt, site/llms-full.txt  the page list, and the text of every page

A guide or feature page is one file: its first line is JSON, the rest is the body as HTML (h2
sections with ids, paragraphs, lists, code). The JSON holds slug, title (the <title>), h1,
description, lede, date and modified, keywords, faq (pairs shown on
the page and also its FAQPage markup), sources (label and address of each outside fact) and related
(paths of other pages on the site). An optional `howto` (id, name, tools, steps as [name, words]
pairs) becomes HowTo markup and an ordered list at `<!--howto-->` in the body. `<!--pic:NAME-->` in a body places one of the site's real
captures (PICS). Facts about Trek come from the code; facts about other tools from their own docs.
"""
import html
import json
import re
from html.parser import HTMLParser
from pathlib import Path

import build as b
import perf
import tour
import viz

CONTENT = b.HERE / "content"
UPDATED = "2026-12-16"  # the home page and the hubs, when their words last changed

# The captures a body may place: width, height, class, alt.
PICS = {
    "approval": (1260, 212, "crop-wide", "Trek's Inbox with Migrate the schema on top, waiting to run ./scripts/migrate.sh --apply, beside Claude Code's approval card with Deny, Allow for session, Always allow and Allow."),
    "review": (930, 405, "crop-mid", b.ALT["changes"]),
    "subagents": (894, 302, "crop-sub", "A Codex thread in Trek. It has sent two sub-agents ahead, Map the HTTP routes and Audit error handling, and both show as running in the thread."),
    "worktree": (253, 134, "crop-menu", "Trek's menu for where a new thread runs: Local, the project folder, or New worktree, a branch of its own."),
    "pr": (611, 246, "crop-pr", "A pull request card in a Trek thread: Refresh sessions in the auth middleware, number 128, its branch feat/session-refresh drawn beside main, ready to merge with no conflicts and three checks passed, with a Merge button."),
    "w-a-split": (1360, 850, "crop-win", b.ALT["split"]),
    "detail-consult": (428, 194, "crop-detail", "Trek's message box in a Claude Code thread. It says Ask Codex to check the invoice query before editing, with Codex chosen as the model to consult."),
    "detail-advice": (359, 310, "crop-detail", "A Claude Code thread in Trek with Codex's advice in it: sum refunds by invoice before the join, otherwise two refunds can count the same invoice twice."),
    "terminal": (611, 240, "crop-term", "The terminal under a Trek thread after cargo test: 14 passed, 0 failed."),
    # The In Trek steps of the guides, taken from the app on its calmer look.
    "g-place": (640, 236, "crop-ui", "Trek's message box for a new thread in billing-api. Below it, Local is open: New thread runs in Local, the project folder, or New worktree, a branch of its own."),
    "g-split": (1360, 850, "crop-win", "A Trek window with two threads side by side. On the left Claude Code adds a CSV export, on the right Codex fixes a sign-up form, each in its own worktree. In the sidebar's Inbox a third thread waits for an answer."),
    "g-git": (1360, 850, "crop-win", "Trek's Git tool beside a thread. It draws the thread's branch against main and lists three changed files, one with its diff open. Below are a commit message, Commit all, Create pull request, Merge into main and Remove worktree."),
    "g-browser": (1360, 850, "crop-win", "A Claude Code thread in Trek with the Browser beside it, open on a sign-in page at localhost. The thread says the passkey button was under the fold, that it moved it, and that it checked the page again."),
    "g-inbox": (1000, 560, "crop-win", "Trek's Inbox with two threads that wait. The open one shows Claude Code's approval card for cargo run --bin migrate, with Deny, Allow for session, Always allow and Allow."),
    "g-account-add": (600, 216, "crop-ui", "Claude Code in Trek's settings with its default login, an account called Work, and a new row with the name Client in its field, not signed in yet, with a Sign in button."),
    "g-account-pick": (640, 206, "crop-ui", "The model menu in Trek's message box, open at Account. The choices are Default, Work and Client, which isn't signed in."),
    "g-conn": (600, 212, "crop-ui", "Connections in Trek's settings. The box to add one holds npx @playwright/mcp@latest, with the name playwright below it and an Add button."),
    "g-notify": (600, 274, "crop-ui", "Notifications in Trek's settings. Alerts is set to Banner and sound; the other choices are Banner, Sound and Off. Only when Trek is in the background is on."),
    "g-project": (600, 232, "crop-ui", "A project's settings in Trek. Runs in is set to New worktree, and Copy into new worktrees holds .env and .env.local."),
    "g-consult": (640, 392, "crop-ui", "Trek's Consult menu in a Claude Code thread. A Codex model is chosen, with Advise and Just report selected."),
    "g-advice": (640, 396, "crop-ui", "A Claude Code thread in Trek after a review. Codex read the changes and reports one bug and one missing test. Nothing was changed."),
    "g-undo-button": (640, 232, "crop-ui", "The end of an agent's turn in Trek, with three edited files. The pointer is on the arrow below them, Undo this turn."),
    "g-undo": (640, 292, "crop-ui", "Trek's question, Undo this turn? Also restore files is on, over three files: legacy-login.ts, bring back; login.test.ts, delete; login.ts, revert. Below are Cancel and Undo turn."),
    "g-discard": (820, 296, "crop-mid", "Source Control in Trek's Editor. Three files are under Changes and the pointer is on Discard Changes for login.ts, whose diff is open beside the list."),
}

# Captures too small to read on a phone: there, a close crop of the part the step is about (NAME-narrow).
NARROW = {"g-git": (440, 816), "g-browser": (440, 590), "g-consult": (356, 384), "g-undo": (356, 286), "g-undo-button": (360, 232),
          "g-place": (380, 144), "g-discard": (260, 250), "g-account-pick": (536, 176)}

# The iPhone screens, which the home page shows too (site/assets/img/home): NAME here, its file there.
PHONES = {
    "iphone-threads": ("iphone-list", "Trek on an iPhone. Ten threads sit under Needs you, each with its reason: a question, an approval such as Run ./migrate, a plan to read, or a failure."),
    "iphone-approval": ("iphone-approval", "The thread Migrate the schema in Trek on an iPhone, from its request down. A card says Claude Code wants to run a command, ./migrate, with Deny, Allow and a menu."),
}


def figure(name, caption=""):
    cap = f"<figcaption>{caption}</figcaption>" if caption else ""
    if name in PHONES:
        file, alt = PHONES[name]
        src = f"/assets/img/home/{file}"
        return (f'<figure class="crop fig crop-phone"><picture class="handset"><source media="(prefers-color-scheme: dark)" srcset="{src}-dark.webp" width="660" height="1434">'
                f'<img src="{src}-light.webp" width="660" height="1434" alt="{html.escape(alt)}" loading="lazy" decoding="async"></picture>{cap}</figure>')
    w, h, cls, alt = PICS[name]
    pic = b.pic(name, w, h, alt)
    if name in NARROW:
        nw, nh = NARROW[name]
        src = f"/assets/img/ask/{name}-narrow"
        near = "".join(f'<source media="(max-width: 720px){dark}" srcset="{src}-{theme}@1x.webp 1x, {src}-{theme}.webp 2x" width="{nw}" height="{nh}">'
                       for dark, theme in ((" and (prefers-color-scheme: dark)", "night"), ("", "paper")))
        pic = pic.replace("<picture>", f"<picture>{near}", 1)
    return f'<figure class="crop fig {cls}">{pic}{cap}</figure>'


def label_cells(body):
    """Give each <td> its column heading as data-h, which the phone layout prints above the value."""
    def table(m):
        heads = [html.unescape(re.sub(r"<[^>]+>", "", h)) for h in re.findall(r"<th scope=\"col\">(.*?)</th>", m.group(0), re.S)]
        def row(r):
            cells = iter(heads[1:])
            return re.sub(r"<td>", lambda _: f'<td data-h="{html.escape(next(cells, ""))}">', r.group(0))
        return re.sub(r"<tr>.*?</tr>", row, m.group(0), flags=re.S).replace('<div class="table">', '<div class="table table-even">', 1)
    return re.sub(r'<div class="table">.*?</div>', table, body, flags=re.S)


def place_pics(body):
    def one(m):
        name, _, cap = m.group(1).partition("|")
        return figure(name.strip(), cap.strip())
    body = label_cells(re.sub(r"<!--pic:([^>]+?)-->", one, body))
    # After label_cells, whose pattern would catch a matrix's own table.
    return re.sub(r"<!--viz:([a-z-]+)-->", lambda m: viz.worktrees(m.group(1)), body)


def load(kind):
    out = []
    for f in sorted((CONTENT / kind).glob("*.html")):
        top, body = perf.fill(f.read_text()).split("\n", 1)
        m = json.loads(top)
        m["body"], m["kind"] = body.strip(), kind
        # A top-level page (content/pages/<slug>.html) lives at /<slug>/, under no hub.
        m["path"] = f"/{m['slug']}/" if kind == "pages" else f"/{kind}/{m['slug']}/"
        out.append(m)
    return sorted(out, key=lambda m: m.get("order", 99))


GUIDES, FEATURES, TOP = load("guides"), load("features"), load("pages")
DOCS = load("docs")
DOCS[0]["path"] = "/docs/"
# Keep the existing article URLs while grouping them by what readers come to do.
ROUNDUPS = [m for m in GUIDES if m["slug"] in {
    "best-apps-to-run-coding-agents", "t3-code-alternatives", "conductor-alternatives",
}]
HOWTOS = [m for m in GUIDES if m not in ROUNDUPS]
GUIDE_LABELS = {
    "parallel-coding-agents-git-worktrees": "Parallel worktrees",
    "claude-code-and-codex-side-by-side": "Claude Code and Codex",
    "approve-coding-agent-from-phone": "Phone approvals",
    "claude-code-phone-notifications": "Notifications",
    "run-multiple-claude-code-sessions": "Multiple sessions",
    "codex-review-claude-code": "Codex reviews Claude",
    "undo-claude-code-changes": "Undo an agent’s changes",
    "two-claude-code-accounts": "Two accounts",
    "coding-agent-waiting-for-approval": "Waiting for approval",
    "agent-checks-its-change-in-a-browser": "Browser checks",
    "claude-code-desktop-app-linux": "Claude Code on Linux",
    "claude-code-desktop-app-windows": "Claude Code on Windows",
    "run-claude-code-and-codex-on-windows-and-linux": "Windows and Linux",
}


def registry():
    """Every page another page may link to: path, name, one line."""
    reg = {}
    for slug, name, _, line in b.COMPARE:
        reg[f"/compare/{slug}/"] = (name, line)
    for m in GUIDES + FEATURES + TOP:
        reg[m["path"]] = (m.get("link", m["h1"]), m["description"])
    for m in DOCS:
        reg[m["path"]] = (m["h1"], m["description"])
    reg["/compare/"] = ("Trek compared", "Trek beside the apps and terminals people run coding agents in, in one table.")
    reg["/features/"] = ("Features", "What Trek does, one page each.")
    return reg


def vs_items(paths, reg):
    return "".join(f'<li><a href="{p}"><span class="vs-name">{html.escape(reg[p][0])}</span>'
                   f'<span class="vs-line">{html.escape(reg[p][1])}</span>{b.ARROW}</a></li>' for p in paths)


def faq_html(pairs):
    qa = "".join(f'<details class="qa"><summary><h3>{q}</h3><span class="pm" aria-hidden="true"></span></summary><p>{a}</p></details>' for q, a in pairs)
    return f'<section class="doc-sec doc-faq" id="faq" aria-labelledby="faq-h"><h2 id="faq-h">Questions</h2>{qa}</section>'


def sources_html(items):
    lis = "".join(f'<li><a class="text-link" href="{html.escape(u)}">{html.escape(t)}</a></li>' for t, u in items)
    return f'<section class="doc-sec doc-sources" id="sources" aria-labelledby="sources-h"><h2 id="sources-h">Sources</h2><ul>{lis}</ul></section>'


def plain(s):
    return html.unescape(re.sub(r"<[^>]+>", "", s))


def howto_ld(m):
    """HowTo markup from a page's `howto`: its name, and each step's name and words (as on the page)."""
    h = m["howto"]
    return {"@context": "https://schema.org", "@type": "HowTo", "name": plain(h["name"]),
            "description": plain(h.get("description", m["description"])), "url": b.ORIGIN + m["path"] + "#" + h["id"],
            "tool": [{"@type": "HowToTool", "name": t} for t in h.get("tools", [])],
            "step": [{"@type": "HowToStep", "position": i + 1, "name": plain(n), "text": plain(t),
                      "url": f"{b.ORIGIN}{m['path']}#{h['id']}-{i + 1}"} for i, (n, t) in enumerate(h["steps"])]}


def howto_html(h):
    """The steps a page's HowTo markup describes, as an ordered list (placed at <!--howto--> in the body)."""
    lis = "".join(f'<li id="{h["id"]}-{i + 1}">{t}</li>' for i, (n, t) in enumerate(h["steps"]))
    return f'<ol class="steps">{lis}</ol>'


def article_content(m, reg):
    """A guide, a feature page or a top-level page."""
    top = m["kind"] == "pages"
    if m["kind"] == "guides":
        hub, hub_path = ("Compare", "/compare/") if m in ROUNDUPS else ("Docs", "/docs/")
    else:
        hub, hub_path = "Features", "/features/"
    modified = m.get("modified", m["date"])
    kind = "TechArticle" if m["kind"] == "guides" else "WebPage"
    main = {"@context": "https://schema.org", "@type": kind, "headline" if kind == "TechArticle" else "name": m["h1"],
            "description": m["description"], "url": b.ORIGIN + m["path"], "inLanguage": "en",
            "datePublished": m["date"], "dateModified": modified, "image": b.ORIGIN + "/assets/img/og.jpg",
            "author": b.AUTHOR, "publisher": {"@id": b.ORG_ID}, "keywords": m.get("keywords", [])}
    if not top:
        main["isPartOf"] = {"@type": "CollectionPage", "name": f"Trek {hub.lower()}", "url": b.ORIGIN + hub_path}
    if kind == "TechArticle":
        main["mainEntityOfPage"] = {"@type": "WebPage", "@id": b.ORIGIN + m["path"]}
        main["mentions"] = [{"@id": b.APP_ID}]
    else:
        main["about"] = {"@id": b.APP_ID}
    ld = [b.crumbs(m.get("link", m["h1"]), m["path"]) if top else b.crumbs3(hub, hub_path, m["h1"], m["path"]), main]
    if m.get("howto"):
        ld.append(howto_ld(m))
    faq = m.get("faq", [])
    if faq:
        ld.append(b.faq_ld([(plain(q), plain(a)) for q, a in faq]))
    prose = place_pics(m["body"].replace("<!--howto-->", howto_html(m["howto"]) if m.get("howto") else ""))
    after = ""
    if faq:
        after += faq_html(faq)
    if m.get("sources"):
        after += sources_html(m["sources"])
    after = f'<div class="read-after">{after}</div>' if after else ""
    rel = [p for p in m.get("related", []) if p in reg]
    if rel:
        after += (f'<nav class="doc-also vs" aria-labelledby="rel-h"><h2 id="rel-h" data-rise>Read next</h2>'
                  f'<ul class="vs-list">{vs_items(rel, reg)}</ul></nav>')
    extra = (f'<meta property="article:published_time" content="{m["date"]}">\n'
             f'<meta property="article:modified_time" content="{modified}">\n')
    parts = b.sections_of(prose) + ([("#faq", "Questions")] if faq else []) + ([("#sources", "Sources")] if m.get("sources") else [])
    return dict(m, body=prose, after=after, parts=parts, ld=ld, extra=extra)


def article(m, reg):
    content = article_content(m, reg)
    modified = m.get("modified", m["date"])
    page = b.read(path=m["path"], title=m["title"], desc=m["description"], og_desc=m["description"], ld=content["ld"],
                  h1=html.escape(m["h1"]), lede=m["lede"], prose=content["body"], after=content["after"],
                  date=modified, extra=content["extra"], parts=content["parts"],
                  current="/compare/" if m in ROUNDUPS else None)
    return page.replace(f'<time class="read-date" datetime="{modified}">', f'<time class="read-date" datetime="{modified}">Updated ', 1)


def features_hub(reg):
    name, path, items = "Features", "/features/", FEATURES
    h1 = "What Trek does"
    lede = ("Trek ADE runs Claude Code, Codex and other coding agents side by side in one desktop window. Threads that need you rise into one "
            "Inbox. Each can work in its own git worktree, use a browser beside the chat or ask another agent for a review.")
    desc = ("Trek runs Claude Code, Codex and other agents side by side, with one inbox, a worktree for any thread, a browser and computer "
            "use for agents, and delegation.")
    ld = [b.crumbs(name, path),
          {"@context": "https://schema.org", "@type": "CollectionPage", "name": h1, "url": b.ORIGIN + path,
           "description": desc, "publisher": {"@id": b.ORG_ID}, "dateModified": max(m.get("modified", m["date"]) for m in items),
           "hasPart": [{"@type": "WebPage", "name": m["h1"], "url": b.ORIGIN + m["path"]} for m in items]}]
    listing = f'<nav class="vs read-list" aria-label="{name}"><ul class="vs-list">{vs_items([m["path"] for m in items], reg)}</ul></nav>'
    listing += ('<p class="doc-hub"><a class="text-link" href="/compare/">Compare</a> · '
                '<a class="text-link" href="/docs/">Docs</a></p>')
    updated = max(m.get("modified", m["date"]) for m in items)
    title = "What Trek does for Claude Code, Codex and other agents"
    page = b.read(path=path, title=title, desc=desc, og_desc=desc, ld=ld, og_type="website",
                  h1=h1, lede=lede, after=listing, date=updated, parts=[(m["path"], m.get("link", m["h1"])) for m in items], top="window")
    stamp = f'<time class="read-date" datetime="{updated}">{b.long_date(updated)}</time>'
    return page.replace(stamp, f'<time class="read-date" datetime="{updated}">Updated {b.long_date(updated)}'
                               f'{", for Trek " + b.VERSION if b.VERSION else ""}</time>', 1)


def compare_hub(reg):
    """Every compared product in one table, from the compare pages' front matter."""
    rows = []
    for slug, name, who, line in b.COMPARE:
        fm = b.front((CONTENT / f"compare-{slug}.md").read_text())
        rows.append((slug, fm))
    trek = ("Trek", "Claude Code, Codex, OpenCode, Droid, Grok Build, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models",
            "macOS 13 or later, Windows 11 x64, Linux (preview), with an iPhone and iPad app", "Apache-2.0")
    head_row = "".join(f'<th scope="col">{h}</th>' for h in ('<span class="vh">App</span>', "Agents", "Platforms", "Licence"))

    def tr(cells, href=None):
        name = f'<a class="text-link" href="{href}">{html.escape(cells[0])}</a>' if href else html.escape(cells[0])
        return ("<tr>" + f'<th scope="row">{name}</th>' + "".join(
            f'<td data-h="{h}">{html.escape(c)}</td>' for h, c in zip(("Agents", "Platforms", "Licence"), cells[1:])) + "</tr>")
    body = tr(trek, b.REPO) + "".join(tr((fm["product"], fm["agents"], fm["platforms"], fm["licence"]), f"/compare/{slug}/") for slug, fm in rows)
    checked, first = max(fm["checked"] for _, fm in rows), min(fm["checked"] for _, fm in rows)
    # The pages aren't all checked on one day: say from when to when, so no row claims a newer check than it had.
    when = f"Checked {b.long_date(first)}" if first == checked else f"Checked {b.long_date(first).removesuffix(b.long_date(checked).split(' ', 1)[1]).strip()} to {b.long_date(checked)}"
    # Every product's marks in one matrix: the dots alone, each with its word and note for a reader;
    # a column's name leads to its page, where the notes show.
    cols, links, agents, mem = [("Trek", viz.DATA["trek"])], {}, [], []
    for slug, _ in rows:
        p = viz.product(slug)
        for n, marks in p["cols"].items():
            cols.append((n, marks)); links[n] = f"/compare/{slug}/"
        if p.get("agents_named"):
            agents.append((p["short"], *p["agents_named"]))
        if p.get("memory"):
            mem.append(p["memory"])
    grid = (f'<section class="doc-sec hub-glance" id="table" aria-labelledby="table-h"><h2 id="table-h">Feature comparison</h2>'
            f'<p class="mx-hint">Scroll the table sideways to see all {len(cols)} apps.</p>'
            f'{viz.matrix(cols, "What each app does, row by row", notes=False, links=links, cls="mx-hub")}{viz.legend()}'
            f'<p class="hub-note">Each mark restates a line of that app’s comparison page, where the reason and its source are. '
            f'Trek’s column is for Trek {b.VERSION or ""}, made by one developer, Toby Dokyi.</p></section>')
    nums = (f'<section class="doc-sec hub-numbers" id="numbers" aria-labelledby="numbers-h"><h2 id="numbers-h">Measurements</h2>'
            f'<div class="viz-row">{viz.memory_chart("mem-all", mem)}{viz.agents_chart("agents-all", agents)}</div>'
            f'<h3 class="viz-h">Trek launch time and memory</h3>'
            f'<div class="viz-row">{viz.own_chart("own-launch", "launch")}{viz.own_chart("own-idle", "idle_agents")}</div></section>')
    table = (f'{grid}{nums}<section class="doc-sec hub-table" id="details" aria-labelledby="details-h"><h2 id="details-h">Agents, platforms and licences</h2>'
             f'<div class="table table-hub"><table><thead><tr>{head_row}</tr></thead><tbody>{body}</tbody></table></div></section>')
    roundups = (f'<section class="vs" id="rankings"><h2>Rankings and alternatives</h2>'
                f'<ul class="vs-list">{vs_items([m["path"] for m in ROUNDUPS], reg)}</ul></section>')
    listing = (f'<nav class="doc-also vs" aria-labelledby="each-h"><h2 id="each-h" data-rise>Compare Trek with each app</h2>'
               f'<ul class="vs-list">{vs_items([f"/compare/{s}/" for s, _ in rows], reg)}</ul></nav>')
    comparisons = [(m["path"], m["link"]) for m in ROUNDUPS] + [(f"/compare/{s}/", fm["link"]) for s, fm in rows]
    desc = ("Trek beside Claude Code’s apps, the Codex app, Conductor, Paradev, Nimbalyst, T3 Code, Orca, cmux and tmux, and Vibe Kanban. "
            f"{when}.")
    ld = [b.crumbs("Compare", "/compare/"),
          {"@context": "https://schema.org", "@type": "CollectionPage", "name": "Trek compared with other apps for coding agents", "url": b.ORIGIN + "/compare/",
           "description": desc, "dateModified": checked, "publisher": {"@id": b.ORG_ID},
           "mainEntity": {"@type": "ItemList", "itemListElement": [
               {"@type": "ListItem", "position": i + 1, "url": b.ORIGIN + path, "name": label} for i, (path, label) in enumerate(comparisons)]}}]
    return b.read(path="/compare/", title="Trek compared with other apps for coding agents", desc=desc, og_desc=desc, ld=ld,
                  og_type="website", h1="Trek compared with other apps for coding agents",
                  lede="Trek ADE is a free, open-source desktop app that runs Claude Code, Codex and other coding agents with one inbox. "
                       "See it beside ten other apps: the agents each one runs, where it works and how it shows a thread that needs you.",
                  after=f'<div class="read-after read-wide">{roundups}{table}</div>{listing}', date=checked,
                  parts=[("#rankings", "Rankings and alternatives"), ("#table", "Feature comparison"), ("#numbers", "Measurements"),
                         ("#details", "Agents, platforms and licences"), ("#each-h", "Individual comparisons")],
                  top="art").replace(f'<time class="read-date" datetime="{checked}">{b.long_date(checked)}</time>', f'<time class="read-date" datetime="{checked}">{when}</time>', 1)


# ---- what search engines and AI assistants read ----
class Text(HTMLParser):
    """A page's <main> as plain Markdown-like text: headings, paragraphs, lists, tables and code.
    The download card, the explorable window and anything hidden from screen readers are left out.
    A matrix cell's word and note stay, though they're hidden from sight: they are its facts."""
    SKIP = {"ask-card", "get", "explorer", "stage", "vh", "pm", "go", "agent-trio",
            "music", "cat-page", "try-pick", "dispatch", "try-inbox"}
    BLOCK = {"p", "li", "h1", "h2", "h3", "tr", "pre", "figcaption", "time", "summary"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.out, self.buf, self.depth, self.skip, self.inmain, self.pre, self.href = [], [], 0, 0, False, False, None
        self.stack = []
        self.mxcell = 0

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "main":
            self.inmain = True
        if not self.inmain:
            return
        if tag in ("img", "br", "source", "input", "meta", "link", "use"):
            return
        cls = set((a.get("class") or "").split())
        skip = self.SKIP - {"vh"} if self.mxcell else self.SKIP
        hide = self.skip or cls & skip or a.get("aria-hidden") == "true" or tag in ("script", "style", "svg", "nav")
        cell = tag == "td" and "mx-c" in cls
        self.mxcell += cell
        self.stack.append((tag, bool(hide), cell))
        if hide:
            self.skip += 1
            return
        if tag in self.BLOCK or tag in ("ul", "table", "section", "figure"):
            self.flush()
        if tag == "pre":
            self.pre = True
        if tag == "a" and a.get("href"):
            self.href = a["href"]
            self.buf.append("[")
        if tag == "code" and not self.pre:
            self.buf.append("`")
        if tag in ("td", "th") and self.buf:
            self.buf.append(" | ")

    def handle_endtag(self, tag):
        if tag == "main":
            self.flush(); self.inmain = False
            return
        if not self.inmain or not any(t == tag for t, *_ in self.stack):
            return  # a void or self-closed tag (<use/>, <img>) never went on the stack
        while self.stack:
            t, hid, cell = self.stack.pop()
            self.mxcell -= cell
            if hid:
                self.skip -= 1
            if t == tag:
                break
        if self.skip:
            return
        if tag == "code" and not self.pre:
            self.buf.append("`")
        if tag == "a" and self.href:
            href = self.href if self.href.startswith("http") or self.href.startswith("mailto") else b.ORIGIN + self.href
            self.buf.append(f"]({href})"); self.href = None
        if tag in self.BLOCK:
            prefix = {"h1": "# ", "h2": "## ", "h3": "### ", "li": "- ", "summary": "### "}.get(tag, "")
            if tag == "pre":
                self.flush(fence=True); self.pre = False
            else:
                self.flush(prefix)

    def handle_data(self, data):
        if self.inmain and not self.skip:
            self.buf.append(data if self.pre else re.sub(r"\s+", " ", data))

    def flush(self, prefix="", fence=False):
        text = "".join(self.buf)
        self.buf = []
        if fence:
            if text.strip():
                self.out.append("```\n" + text.strip("\n") + "\n```")
            return
        text = text.strip().replace("[]", "")
        if text:
            self.out.append(prefix + text)

    def text(self):
        return "\n\n".join(self.out)


def page_text(path):
    t = Text()
    t.feed(path.read_text())
    return t.text()


def all_pages():
    """(path, file, lastmod, title, one line), the order the sitemap and llms.txt list them."""
    reg = registry()
    out = [("/", b.SITE / "index.html", UPDATED, b.TITLE, b.DESC)]
    out += [(m["path"], b.SITE / m["path"].strip("/") / "index.html", m.get("modified", m["date"]), m["h1"], m["description"]) for m in TOP + DOCS + HOWTOS]
    out.append(("/features/", b.SITE / "features/index.html", max(m.get("modified", m["date"]) for m in FEATURES), "Features", reg["/features/"][1]))
    out += [(m["path"], b.SITE / m["path"].strip("/") / "index.html", m.get("modified", m["date"]), m["h1"], m["description"]) for m in FEATURES]
    checked = max(b.front((CONTENT / f"compare-{s}.md").read_text())["checked"] for s, *_ in b.COMPARE)
    out.append(("/compare/", b.SITE / "compare/index.html", checked, "Trek compared", reg["/compare/"][1]))
    for slug, name, _, line in b.COMPARE:
        fm = b.front((CONTENT / f"compare-{slug}.md").read_text())
        out.append((f"/compare/{slug}/", b.SITE / "compare" / slug / "index.html", fm["checked"], name, fm["description"]))
    out += [(m["path"], b.SITE / m["path"].strip("/") / "index.html", m.get("modified", m["date"]), m["h1"], m["description"]) for m in ROUNDUPS]
    for slug in ("privacy", "terms", "support"):
        m = json.loads((CONTENT / f"{slug}.html").read_text().split("\n", 1)[0])
        out.append((m["slug"], b.SITE / slug / "index.html", m.get("modified", "2026-11-22"), m["h1"], m["description"]))
    return out


def sitemap(pages):
    urls = "\n".join(f"  <url><loc>{b.ORIGIN}{p}</loc><lastmod>{d}</lastmod></url>" for p, _, d, _, _ in pages)
    return f'<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{urls}\n</urlset>\n'


LLMS_HEAD = """# Trek ADE

> Trek ADE (Trek for short; ADE means agentic development environment) is a free, open-source (Apache-2.0) desktop app for macOS, Windows and Linux (a preview) that runs your coding agents side by side, in one window with one inbox: Claude Code, Codex, OpenCode, Droid, Grok Build, GitHub Copilot and any agent from the ACP Registry, such as Gemini CLI, plus API keys and local models. Each thread can run in its own git worktree.

Trek is built in Rust on GPUI. Its site is trekdesktop.com and its source is github.com/dokyit/Trek. There is no Trek account. Threads, keys and settings stay on your computer, each agent uses its own login, and prompts and code never pass through a server of Trek's.

## Get Trek

- [Latest release (macOS, Windows, Linux)](https://github.com/dokyit/Trek/releases/latest)
- [Source code and README](https://github.com/dokyit/Trek)
- macOS: the .dmg, or `brew install --cask dokyit/trek/trek`
- Windows 11 x64: Trek-Setup-x86_64.exe, or `irm https://trekdesktop.com/install.ps1 | iex`
- macOS and Linux: `curl -fsSL https://trekdesktop.com/install.sh | sh`
- Any of them: `npx trek-desktop`

"""


def llms(pages):
    top = {"/"} | {m["path"] for m in TOP}
    roundups = {m["path"] for m in ROUNDUPS}
    groups = [("Pages", lambda p: p in top), ("Features", lambda p: p.startswith("/features/")),
              ("Comparisons", lambda p: p.startswith("/compare/") or p in roundups),
              ("Docs", lambda p: p.startswith("/docs/") or (p.startswith("/guides/") and p not in roundups)), ("About", lambda p: p in ("/privacy/", "/terms/", "/support/"))]
    out = [LLMS_HEAD]
    for name, test in groups:
        out.append(f"## {name}\n")
        out += [f"- [{t}]({b.ORIGIN}{p}): {d}" for p, _, _, t, d in pages if test(p)]
        out.append("")
    out.append("## Optional\n\n- [The text of every page, in one file](https://trekdesktop.com/llms-full.txt)\n")
    return "\n".join(out)


def llms_full(pages):
    head = ("# Trek ADE: the text of every page on trekdesktop.com\n\n"
            "> Trek ADE (Trek for short; ADE means agentic development environment) is a free, open-source (Apache-2.0) desktop app for macOS, Windows and Linux (a preview) that runs coding "
            "agents side by side, in one window with one inbox. Source: https://github.com/dokyit/Trek\n\n"
            f"Each page below starts with its address and the date it was last changed. Built {max(d for _, _, d, _, _ in pages)}.\n")
    parts = [head]
    for p, f, d, t, _ in pages:
        parts.append(f"\n---\n\nURL: {b.ORIGIN}{p}\nUpdated: {d}\n\n{page_text(f)}\n")
    return "".join(parts)


def main():
    # A guide or feature page whose source is gone goes too.
    for kind, items in (("guides", GUIDES), ("features", FEATURES)):
        keep = {m["slug"] for m in items}
        for d in (b.SITE / kind).glob("*/"):
            if d.is_dir() and d.name not in keep:
                for f in d.iterdir():
                    f.unlink()
                d.rmdir()
    import handbook
    reg = registry()
    guides = [dict(article_content(m, reg), group="Guides", label=GUIDE_LABELS.get(m["slug"], m["h1"])) for m in HOWTOS]
    handbook.write(DOCS + guides)
    for m in ROUNDUPS + FEATURES + TOP:
        b.write(b.SITE / m["path"].strip("/") / "index.html", article(m, reg))
    b.write(b.SITE / "features" / "index.html", features_hub(reg))
    b.write(b.SITE / "compare" / "index.html", compare_hub(reg))
    pages = all_pages()
    b.write(b.SITE / "sitemap.xml", sitemap(pages))
    b.write(b.SITE / "llms.txt", llms(pages))
    b.write(b.SITE / "llms-full.txt", llms_full(pages))
    print(f"{len(GUIDES)} guides, {len(FEATURES)} feature pages, {len(pages)} pages in the sitemap")
