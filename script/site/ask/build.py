#!/usr/bin/env python3
"""Builds trekdesktop.com's home page and its compare pages from one set of words.

    python3 script/site/ask/build.py        writes site/index.html and site/compare/<slug>/index.html
    python3 script/site/stamp.py site       then stamps the asset links (always, after a build)

The compare pages are written in content/*.md (front matter, then headings, paragraphs, lists and
one table) and checked against each product's own pages; their sources are listed on the page.
Nothing here runs on the live site: the output is plain HTML that needs no build step to serve.
"""
import html
import json
import re
import shutil
import urllib.request
from pathlib import Path

import viz
import tour

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
SITE = ROOT / "site"
IMG = SITE / "assets" / "img" / "ask"
DATA = json.loads((HERE / "data.json").read_text())
SPRITE = DATA["sprite"]
LATEST = "https://github.com/dokyit/Trek/releases/latest"
ORIGIN = "https://trekdesktop.com"

TITLE = "Trek ADE: run Claude Code, Codex and more side by side"
DESC = ("Trek ADE is a free, open-source desktop app for Mac, Windows and Linux that runs Claude Code, Codex "
        "and your other coding agents side by side, with one inbox.")
OG_DESC = "A free, open-source desktop app that runs Claude Code, Codex and your other coding agents side by side, in one window with one inbox."
OG_ALT = "Can I run Claude Code and Codex side by side? Yes. In one window, with one inbox. Beside it, Trek on a Mac with Claude Code and Codex threads."


# ---- who Trek is, on every page ----
# Every page carries the same Organization and SoftwareApplication, so search engines and AI
# assistants tie each page to this Trek (the app at trekdesktop.com, source at dokyit/Trek) and to
# no other product of the same name. The version is the latest GitHub release's, read when the
# site is built; offline, the version already in the built home page is kept.
ORG_ID = ORIGIN + "/#org"
APP_ID = ORIGIN + "/#app"
REPO = "https://github.com/dokyit/Trek"


def release_version():
    try:
        req = urllib.request.Request("https://api.github.com/repos/dokyit/Trek/releases/latest",
                                     headers={"Accept": "application/vnd.github+json", "User-Agent": "trekdesktop-site-build"})
        with urllib.request.urlopen(req, timeout=10) as r:
            return json.load(r)["tag_name"].lstrip("v")
    except Exception:
        m = re.search(r'"softwareVersion": "([^"]+)"', (SITE / "index.html").read_text()) if (SITE / "index.html").exists() else None
        return m.group(1) if m else None


VERSION = release_version()


def org_ld():
    return {"@context": "https://schema.org", "@type": "Organization", "@id": ORG_ID, "name": "Trek",
            "alternateName": ["Trek ADE", "Trek Desktop", "trekdesktop.com"], "url": ORIGIN + "/",
            "logo": {"@type": "ImageObject", "url": ORIGIN + "/assets/img/icon-512.png", "width": 512, "height": 512},
            "description": "Makers of Trek, a free, open-source desktop app that runs coding agents side by side.",
            "sameAs": [REPO, "https://x.com/trekdesktop"]}


def app_ld():
    d = {"@context": "https://schema.org", "@type": "SoftwareApplication", "@id": APP_ID, "name": "Trek",
         "alternateName": ["Trek ADE", "Trek Desktop", "Trek for coding agents"],
         "description": ("A free, open-source desktop app that runs coding agents side by side, from one inbox. It runs Claude Code, "
                         "Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents, and API and local models. Each thread "
                         "can run in its own git worktree."),
         "disambiguatingDescription": "The open-source desktop app for coding agents at trekdesktop.com, with its source at github.com/dokyit/Trek.",
         "applicationCategory": "DeveloperApplication",
         "operatingSystem": "macOS, Windows, Linux",
         "softwareRequirements": "macOS 13 or later (Apple silicon or Intel), Windows 11 (x64), or Linux (preview: Ubuntu 22.04, Debian 12, Fedora 36 or later)",
         "url": ORIGIN + "/", "image": ORIGIN + "/assets/img/icon-512.png", "screenshot": ORIGIN + "/assets/img/og.jpg",
         "downloadUrl": LATEST, "installUrl": ORIGIN + "/#install", "releaseNotes": REPO + "/releases",
         "license": {"@type": "CreativeWork", "name": "Apache-2.0", "url": "https://www.apache.org/licenses/LICENSE-2.0"},
         "isAccessibleForFree": True, "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
         "author": {"@type": "Person", "name": "Toby Dokyi", "url": "https://github.com/dokyit"},
         "publisher": {"@id": ORG_ID}, "sameAs": [REPO, "https://www.npmjs.com/package/trek-desktop"]}
    if VERSION:
        d["softwareVersion"] = VERSION
    return d

MARK = ('<svg class="mark" viewBox="13 13 70 70" aria-hidden="true"><use href="/assets/img/mark.svg#post"/>'
        '<use href="/assets/img/mark.svg#board-a"/><use href="/assets/img/mark.svg#board-b"/></svg>')
DOWN = '<svg viewBox="0 0 24 24" aria-hidden="true"><g class="arr"><path d="M12 4v11"/><path d="m7 10 5 5 5-5"/></g><path class="tray" d="M5 20h14"/></svg>'
ARROW = '<svg class="go" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14"/><path d="m13 6 6 6-6 6"/></svg>'
COPY = ('<svg viewBox="0 0 24 24" aria-hidden="true"><rect class="c1" x="8.5" y="8.5" width="11" height="11" rx="2.5"/>'
        '<path class="c1" d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/><path class="c2" d="m6 12.5 4 4 8-9"/></svg>')
SHARE = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 15V4"/><path d="m7 9 5-5 5 5"/><path d="M5 14v4a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-4"/></svg>'
INBOX = '<svg viewBox="0 0 24 24" aria-hidden="true"><path class="stroke" d="M4 13h4l1.5 3h5L16 13h4M4 13l2.5-7h11L20 13v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z"/></svg>'

# slug, link name, the product as a question names it, one line: from each compare page's front
# matter (content/compare-<slug>.md: link, who, line, order).
def front(text):
    fm = {}
    if text.startswith("---"):
        for line in text.split("---", 2)[1].strip().splitlines():
            k, v = line.split(":", 1)
            fm[k.strip()] = v.strip().strip('"')
    return fm


COMPARE = [(f.stem.removeprefix("compare-"), fm["link"], fm["who"], fm["line"]) for f, fm in sorted(
    ((f, front(f.read_text())) for f in (HERE / "content").glob("compare-*.md")), key=lambda x: int(x[1].get("order", 99)))]
# ---- pictures ----
def has(name):
    return (IMG / f"{name}.webp").exists()


def pic(name, w, h, alt):
    """A capture at its real size: 2x pixels drawn at half their count. Paper by day, Night when
    the system is dark. A capture with no half-size file is offered at 2x only."""
    def srcset(theme):
        src = f"/assets/img/ask/{name}-{theme}"
        return f"{src}@1x.webp 1x, {src}.webp 2x" if has(f"{name}-{theme}@1x") else f"{src}.webp 2x"
    return (f'<picture><source media="(prefers-color-scheme: dark)" srcset="{srcset("night")}" width="{w}" height="{h}">'
            f'<img src="/assets/img/ask/{name}-paper.webp" srcset="{srcset("paper")}" width="{w}" height="{h}" alt="{html.escape(alt)}" loading="lazy" decoding="async"></picture>')


ALT = {
    "split": "Trek on a Mac, with Claude Code and Codex threads side by side. Claude Code has added a verbose flag, Codex is reviewing the change, and the Inbox shows a thread waiting for approval on top.",
    "migrate": "Trek with the thread Migrate the schema open. Claude Code wants to run ./scripts/migrate.sh --apply, with Deny, Allow for session, Always allow and Allow.",
    "changes": "A turn in Trek. Claude Code edited src/cli.rs and src/main.rs and ran cargo test, each edit with its line counts.",
    "working": "Trek with the thread Map the HTTP routes open. Codex is waiting on two sub-agents.",
    "tour": "Trek with the finished thread Tour the startup code open.",
}


# ---- the download card ----
OS = [("mac", "os-apple", "macOS"), ("win", "os-windows", "Windows"), ("linux", "os-linux", "Linux"), ("cli", "os-cli", "Terminal")]
CMDS = [("Homebrew (macOS)", "brew install --cask dokyit/trek/trek", "Homebrew"), ("npm", "npx trek-desktop", "npm"),
        ("Shell (macOS, Linux)", "curl -fsSL https://trekdesktop.com/install.sh | sh", "macOS and Linux shell"),
        ("PowerShell (Windows)", "irm https://trekdesktop.com/install.ps1 | iex", "Windows PowerShell")]


def panes():
    def main(build, label):
        href = LATEST + "/download/Trek-Setup-x86_64.exe" if build == "win-setup" else LATEST
        return f'<a class="btn-get" data-build="{build}" data-primary href="{href}">{DOWN}<span>{label}</span></a>'
    cmds = "".join(f'<li><span class="k">{k}</span><code>{html.escape(c)}</code><button type="button" class="copy" data-copy="{html.escape(c)}" aria-label="Copy the {a} command">{COPY}</button></li>' for k, c, a in CMDS)
    return f"""<div class="get-panes">
      <div class="get-pane" data-os="mac">
        <div class="get-main">{main("mac-arm", "Download for macOS")}
          <p class="get-meta"><span><span class="get-chip" data-chip data-a="Apple silicon" data-b="Intel">Apple silicon</span> · macOS 13 or later <span data-size></span></span><span>Other chip: <a class="text-link" data-build="mac-intel" data-alt data-label-a="Intel" data-label-b="Apple silicon" href="{LATEST}"><span data-alt-label>Intel</span></a></span></p></div>
        <p class="get-note">Signed and notarized by Apple: open it from Applications.</p>
      </div>
      <div class="get-pane" data-os="win">
        <div class="get-main">{main("win-setup", "Download for Windows")}
          <p class="get-meta"><span><span class="get-chip"><span class="get-extra">Installer, </span>x64</span> · Windows 11 <span data-size></span></span><span><span class="get-extra">Other file: </span><a class="text-link" data-build="win-zip" href="{LATEST}">Zip<span class="get-extra">, no installer</span></a></span></p></div>
        <p class="get-note">The first time, SmartScreen asks. Click More info, then Run anyway.</p>
      </div>
      <div class="get-pane" data-os="linux">
        <div class="get-main">{main("linux-appimage", "Download for Linux")}
          <p class="get-meta"><span><span class="get-chip" data-chip data-a="x86_64 AppImage" data-b="Arm AppImage">x86_64 AppImage</span> · Preview <span data-size></span></span><span class="get-files"><span class="get-extra">Other files: </span><a class="text-link" data-build="linux-deb" href="{LATEST}">.deb</a><a class="text-link" data-optional hidden data-build="linux-rpm" href="{LATEST}">.rpm</a><a class="text-link" data-build="linux-arm" data-alt data-label-a="Arm AppImage" data-label-b="x86_64 AppImage" href="{LATEST}"><span data-alt-label>Arm AppImage</span></a><a class="text-link" data-build="linux-deb-arm" href="{LATEST}">Arm .deb</a></span></p></div>
        <p class="get-note">Runs on Ubuntu 22.04, Debian 12, Fedora 36 or later. Make the AppImage executable, then run it.</p>
      </div>
      <div class="get-pane" data-os="cli">
        <ul class="get-cmds" aria-label="Install from a terminal">{cmds}</ul>
      </div>
    </div>"""


def card(n, cid=None):
    """The download, as the Inbox item that waits on you. n names its radio group."""
    keys = "".join(
        f'<label class="os-k"><input type="radio" name="os-{n}" value="{v}"{" checked" if v == "mac" else ""}><svg class="os" aria-hidden="true"><use href="#{icon}"/></svg><span>{name}</span></label>'
        for v, icon, name in OS)
    idattr = f' id="{cid}"' if cid else ""
    if n == "hero":
        return f"""<div class="get" data-get{idattr}>
          <fieldset class="get-os"><legend class="vh">Your system</legend>{keys}</fieldset>
          {panes()}<p class="vh" aria-live="polite" data-copied></p>
        </div>"""
    return f"""<div class="ask-card"{idattr}>
    <p class="ask-card-h"><b>Download Trek</b><span data-wait>Choose your system</span></p>
    <div class="get" data-get>
    <fieldset class="get-os"><legend class="vh">Your system</legend>{keys}</fieldset>
    {panes()}
    <p class="get-rel"><a class="text-link" href="https://github.com/dokyit/Trek/releases">Every release, on GitHub</a></p>
    <p class="get-phone">Open this page on your computer to download Trek for desktop.</p>
    <button type="button" class="btn-get get-share" data-share hidden>{SHARE}<span>Send this page to your computer</span></button>
    <p class="vh" aria-live="polite" data-copied></p>
    </div>
  </div>"""


def mast(need="#download"):
    links = "".join(f'<a href="/{name.lower()}/">{name}</a>' for name in ("Features", "Compare", "Guides", "Blog", "Support"))
    return f"""<header class="mast">
  <a class="lockup" href="/" aria-label="Trek, home">{MARK}<span>trek</span></a>
  <nav aria-label="Main">{links}</nav>
  <a class="primary" href="{need}">Download ↓</a>
</header>"""


def closing(who="© 2026 Trek. Apache-2.0."):
    """The closing line, the download beside it, and the footer, across the whole width: no empty
    column beside it."""
    sponsor_link = (f'<a class="text-link" href="{tour.SPONSORS_URL}">Sponsor Trek</a>'
                    if DATA["sponsorsEnabled"] else "")
    return f"""<section class="close" id="install" aria-labelledby="install-h">
  <div class="close-in">
    <div class="close-say">
      <h2 class="close-h" id="install-h"><span class="w">Every agent.</span> <span class="w">One trail.</span></h2>
      <p class="close-lede">Free and open source for macOS, Windows and Linux (preview).</p>
    </div>
    <div id="download">{card("c")}
      <a class="mobile-download" href="{tour.APP_STORE}">Trek for iPhone and iPad on the App Store ↗</a>
    </div>
  </div>
  <footer class="foot"><div class="foot-in">
    <a class="lockup" href="/" aria-label="Trek, home">{MARK}<span>trek</span></a>
    <nav aria-label="Footer">
      <a class="text-link" href="https://github.com/dokyit/Trek">GitHub</a>
      <a class="text-link" href="https://github.com/dokyit/Trek/releases">Releases</a>
      <a class="text-link" href="/features/">Features</a>
      <a class="text-link" href="/compare/">Compare</a>
      <a class="text-link" href="/guides/">Guides</a>
      <a class="text-link" href="/blog/">Blog</a>
      <a class="text-link" href="/privacy/">Privacy</a>
      <a class="text-link" href="/terms/">Terms</a>
      <a class="text-link" href="/support/">Support</a>{sponsor_link}
      <!--email_off--><a class="text-link" href="mailto:support@trekdesktop.com">support@trekdesktop.com</a><!--/email_off-->
    </nav>
    <span class="who">{who}</span>
  </div>
  <p class="apple-credit">Apple, the Apple logo, iPhone, iPad, Mac and macOS are trademarks of Apple Inc., registered in the U.S. and other countries. App Store is a service mark of Apple Inc.</p></footer>
</section>"""


def head(title, desc, canon, og_desc, ld, og_type="website", extra="", index=True):
    lds = "\n".join(f'<script type="application/ld+json">\n{json.dumps(x, indent=2, ensure_ascii=False)}\n</script>' for x in [org_ld(), app_ld(), *ld])
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(title)}</title>
<meta name="description" content="{html.escape(desc)}">
{f'<link rel="canonical" href="{ORIGIN}{canon}">' if index else '<meta name="robots" content="noindex">'}
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#F4F6FA" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#0E1522" media="(prefers-color-scheme: dark)">

<meta property="og:type" content="{og_type}">
<meta property="og:site_name" content="Trek">
<meta property="og:url" content="{ORIGIN}{canon}">
<meta property="og:title" content="{html.escape(title)}">
<meta property="og:description" content="{html.escape(og_desc)}">
<meta property="og:image" content="{ORIGIN}/assets/img/og.jpg">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="{html.escape(OG_ALT)}">
{extra}<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{html.escape(title)}">
<meta name="twitter:description" content="{html.escape(og_desc)}">
<meta name="twitter:image" content="{ORIGIN}/assets/img/og.jpg">
<meta name="twitter:image:alt" content="{html.escape(OG_ALT)}">

<link rel="icon" href="/favicon.ico" sizes="48x48">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
<link rel="manifest" href="/site.webmanifest">
<link rel="preload" href="/assets/fonts/BricolageGrotesque.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/ask/ask.css">
<script src="/assets/ask/pre.js"></script>
<script src="/assets/ask/ask.js" defer></script>
{lds}
</head>
"""


def page(top, mast_html, main_html, who="© 2026 Trek. Apache-2.0."):
    return (top + '<body class="d-ask">\n<a class="skip" href="#main">Skip to the page</a>\n' + SPRITE
            + '\n<div class="page-ask">\n' + mast_html + '\n<div class="thread">\n<main id="main">\n' + main_html
            + "\n</main>\n</div>\n</div>\n" + closing(who) + "\n</body>\n</html>\n")


def faq_ld(pairs):
    return {"@context": "https://schema.org", "@type": "FAQPage",
            "mainEntity": [{"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}} for q, a in pairs]}


def capture():
    return tour.window()


def phone_ld():
    """Trek for iPhone and iPad, with the prices the Pricing section shows."""
    plus = [("Trek Plus, one year", "year"), ("Trek Plus, one month", "month"), ("Trek Plus, once", "once")]
    return {"@context": "https://schema.org", "@type": "MobileApplication", "@id": ORIGIN + "/#phone", "name": "Trek for iPhone and iPad",
            "applicationCategory": "DeveloperApplication", "operatingSystem": "iOS 26, iPadOS 26", "url": ORIGIN + "/#mobile",
            "installUrl": tour.APP_STORE, "publisher": {"@id": ORG_ID},
            "offers": [{"@type": "Offer", "name": name, "price": price, "priceCurrency": "USD"}
                       for name, price in [("One paired computer", "0"), *((n, tour.PLUS[k]) for n, k in plus)]]}


def home():
    ld = [
        {"@context": "https://schema.org", "@type": "WebSite", "@id": ORIGIN + "/#website", "name": "Trek",
         "alternateName": ["Trek ADE", "Trek for coding agents", "Trek Desktop"], "url": f"{ORIGIN}/", "publisher": {"@id": ORG_ID}},
        {"@context": "https://schema.org", "@type": "SoftwareSourceCode", "name": "Trek", "codeRepository": REPO,
         "programmingLanguage": "Rust", "license": "https://www.apache.org/licenses/LICENSE-2.0", "targetProduct": {"@id": APP_ID}},
        phone_ld(),
        faq_ld(tour.FAQ),
    ]
    return page(head(TITLE, DESC, "/", OG_DESC, ld), mast("#get"), tour.home(capture(), DATA["rows"], card("hero", "get"), DATA["sponsorsEnabled"]))


# ---- the compare pages, from content/*.md ----
def inline(s):
    s = html.escape(s.replace("{{version}}", VERSION or "0.4"), quote=False)
    s = re.sub(r"`([^`]+)`", r"<code>\1</code>", s)
    s = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r'<a class="text-link" href="\2">\1</a>', s)
    # A source line, "Label: https://…", links its label, so a phone never breaks a long address.
    s = re.sub(r"^([^:<]{1,60}): (https://[^\s<]+)", r'<a class="text-link" href="\2">\1</a>', s)
    s = re.sub(r"(?<![\"=>])(https://[^\s<]+)", r'<a class="text-link" href="\1">\1</a>', s)
    return s


def md(text):
    """Front matter, the intro, then sections of headings, paragraphs, lists and tables."""
    fm, rest = front(text), text
    if text.startswith("---"):
        rest = text.split("---", 2)[2]
    intro, secs, faq = [], [], []
    cur = intro
    lines, i = rest.strip().splitlines(), 0
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
        elif line.startswith("# "):
            fm["h1"] = line[2:].strip(); i += 1
        elif line.startswith("## "):
            title = line[3:].strip()
            secs.append({"id": re.sub("[^a-z0-9]+", "-", title.lower()).strip("-"), "title": title, "html": []})
            cur = secs[-1]["html"]; i += 1
        elif line.startswith("### "):
            q = line[4:].strip(); i += 1
            if secs and secs[-1]["title"] == "FAQ":
                while i < len(lines) and not lines[i].strip():
                    i += 1
                a = lines[i].strip(); i += 1
                # The markup carries what a reader sees: link text without its address, code without backticks.
                faq.append(tuple(re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", x).replace("`", "") for x in (q, a)))
                cur.append(f'<details class="qa"><summary><h3>{inline(q)}</h3><span class="pm" aria-hidden="true"></span></summary><p>{inline(a)}</p></details>')
            else:
                cur.append(f"<h3>{inline(q)}</h3>")
        elif line.startswith("|"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append([c.strip() for c in lines[i].strip().strip("|").split("|")]); i += 1
            th = "".join(f'<th scope="col">{inline(c)}</th>' for c in rows[0])
            trs = "".join("<tr>" + f'<th scope="row">{inline(r[0])}</th>' + "".join(f'<td data-h="{html.escape(h)}">{inline(c)}</td>' for h, c in zip(rows[0][1:], r[1:])) + "</tr>" for r in rows[2:])
            cur.append(f'<div class="table"><table><thead><tr>{th}</tr></thead><tbody>{trs}</tbody></table></div>')
        elif line.startswith("- "):
            items = []
            while i < len(lines) and lines[i].startswith("- "):
                items.append(f"<li>{inline(lines[i][2:])}</li>"); i += 1
            cur.append("<ul>" + "".join(items) + "</ul>")
        else:
            cur.append(f"<p>{inline(line)}</p>"); i += 1
    return fm, "".join(intro), secs, faq


def doc(path, slug, name, who):
    fm, intro, secs, faq = md(path.read_text())
    checked = fm["checked"]
    ld = [crumbs3("Compare", "/compare/", fm["h1"], fm["slug"]),
          {"@context": "https://schema.org", "@type": "Article", "headline": fm["h1"], "description": fm["description"],
           "datePublished": fm.get("date", checked), "dateModified": checked, "url": ORIGIN + fm["slug"],
           "mainEntityOfPage": {"@type": "WebPage", "@id": ORIGIN + fm["slug"]}, "image": ORIGIN + "/assets/img/og.jpg",
           "inLanguage": "en", "author": AUTHOR, "publisher": {"@id": ORG_ID},
           "about": [{"@id": APP_ID}] + [{"@type": "SoftwareApplication", "name": n.strip(), "url": u.strip()}
                                        for n, u in (x.split(" = ") for x in fm["about"].split(" | "))]}]
    if faq:
        ld.append(faq_ld(faq))
    by = {s["id"]: s for s in secs}

    def sec(s, cls=""):
        return f'<section class="doc-sec {cls}" id="{s["id"]}" aria-labelledby="{s["id"]}-h"><h2 id="{s["id"]}-h" data-rise>{inline(s["title"])}</h2>{"".join(s["html"])}</section>'
    # Above the window: the matrix of marks (the full table with its sources folded under it), the
    # charts there are numbers for, and a card each saying when to pick which. Below it: the words.
    top, out, done = [], [], set()
    picks = [x for x in secs if x["id"].endswith("-does-better") or x["id"].startswith("pick-")]
    p = viz.product(slug)
    names = [n for n, _ in viz.compare_cols(slug)]
    if "at-a-glance" in by:
        g = by["at-a-glance"]
        top.append(f'<section class="doc-sec doc-glance" id="{g["id"]}" aria-labelledby="{g["id"]}-h"><h2 id="{g["id"]}-h" data-rise>At a glance</h2>'
                   f'{viz.matrix(viz.compare_cols(slug), "What " + " and ".join(names) + " do, row by row")}{viz.legend()}'
                   f'<details class="facts-all"><summary><h3>Every fact in words, with its source</h3><span class="pm" aria-hidden="true"></span></summary>{"".join(g["html"])}</details></section>')
        done.add(g["id"])
    figs = viz.numbers(slug)
    if figs:
        top.append(f'<section class="doc-sec doc-numbers" id="in-numbers" aria-labelledby="in-numbers-h"><h2 id="in-numbers-h" data-rise>In numbers</h2><div class="viz-row">{figs}</div></section>')
    if len(picks) == 2:
        other, mine = picks if "trek" not in picks[0]["id"] else picks[::-1]
        top.append('<div class="doc-pair doc-picks">'
                   + viz.pick_card(other["id"], p["pick_name"], p["pick_other"], "".join(other["html"]))
                   + viz.pick_card(mine["id"], "Trek", p["pick_trek"], "".join(mine["html"]), trek=True) + "</div>")
        done |= {other["id"], mine["id"]}
    for s in secs:
        if s["id"] in done:
            continue
        if s["id"] == "where-they-are-alike" and "where-they-differ" in by:
            out.append(f'<div class="doc-pair">{sec(s)}{sec(by["where-they-differ"])}</div>'); done |= {s["id"], "where-they-differ"}
        else:
            out.append(sec(s, "doc-" + s["id"]))
            done.add(s["id"])
    also = "".join(f'<li><a href="/compare/{o[0]}/"><span class="vs-name">{o[1]}</span><span class="vs-line">{o[3]}</span>{ARROW}</a></li>' for o in COMPARE if o[0] != slug)
    question = f"How is Trek different from {who}?"
    main_html = f"""<article class="doc" id="top" aria-labelledby="doc-h">
  <p class="q q-first">{html.escape(question)}</p>
  <header class="doc-head">
    <h1 id="doc-h">{html.escape(fm["h1"])}</h1>
    <div class="doc-intro">{intro}<time class="read-date" datetime="{checked}">Checked against each product’s own pages on {long_date(checked)}, with Trek {fm.get("checked_version") or VERSION or "0.4"}</time></div>
  </header>
  <div class="doc-body">{"".join(top)}</div>
  <div class="doc-window">{capture()}</div>
  <div class="doc-body">{"".join(out)}</div>
  <nav class="doc-also vs" aria-labelledby="also-h"><h2 id="also-h" data-rise>More comparisons</h2><ul class="vs-list">{also}</ul>
    <p class="doc-hub"><a class="text-link" href="/compare/">All comparisons in one table</a> · <a class="text-link" href="/guides/best-apps-to-run-coding-agents/">The best apps to run several coding agents at once</a></p></nav>
</article>"""
    order = ["at-a-glance"] + (["in-numbers"] if figs else []) + [x["id"] for x in picks]
    titles = {s["id"]: s["title"] for s in secs} | {"in-numbers": "In numbers"}
    titles |= {x["id"]: ("Pick Trek if…" if "trek" in x["id"] else f"Pick {p['pick_name']} if…") for x in picks}
    parts = [("#top", question)] + [(f"#{i}", titles[i]) for i in order if i in titles] + [
        (f"#{s['id']}", s["title"]) for s in secs if s["id"] not in order]
    jumps = "".join(f'<a href="{href}">{html.escape(label)}</a>' for href, label in parts[1:])
    main_html = main_html.replace("</header>", f'<nav class="jumps" aria-label="On this page">{jumps}</nav></header>', 1)
    return page(head(fm["title"], fm["description"], fm["slug"], fm["description"], ld, "article",
                     f'<meta property="article:modified_time" content="{checked}">\n'),
                mast("#install"), main_html)


# ---- the reading pages: the blog, privacy, terms and the missing page ----
# The same thread as the home page: the visitor's question as a bubble, the page's title as the
# answer, its words in one reading column, its sections in the sidebar, and the closing band.
PERSON = "© 2026 Toby Dokyi. Apache-2.0."
BLOG = HERE.parent / "blog" / "posts"
MONTHS = "January February March April May June July August September October November December".split()
AUTHOR = {"@type": "Person", "name": "Toby Dokyi", "url": "https://github.com/dokyit"}
PUBLISHER = {"@type": "Organization", "name": "Trek", "url": ORIGIN + "/",
             "logo": {"@type": "ImageObject", "url": ORIGIN + "/assets/img/icon-512.png"}}


def long_date(d):
    y, m, day = d.split("-")
    return f"{int(day)} {MONTHS[int(m) - 1]} {y}"


def sections_of(body_html):
    return [(f"#{i}", html.unescape(re.sub(r"<[^>]+>", "", t))) for i, t in re.findall(r'<h2 id="([^"]+)"[^>]*>(.*?)</h2>', body_html)]


def crumbs(name, path):
    return {"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": "Trek", "item": f"{ORIGIN}/"},
        {"@type": "ListItem", "position": 2, "name": name, "item": ORIGIN + path}]}


def crumbs3(hub, hub_path, name, path):
    return {"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": "Trek", "item": f"{ORIGIN}/"},
        {"@type": "ListItem", "position": 2, "name": hub, "item": ORIGIN + hub_path},
        {"@type": "ListItem", "position": 3, "name": name, "item": ORIGIN + path}]}


def read(*, path, title, desc, og_desc, ld, question, h1, lede, prose="", after="", date=None,
         og_type="article", extra="", index=True, who="© 2026 Trek. Apache-2.0.", parts=None):
    when = f'<time class="read-date" datetime="{date}">{long_date(date)}</time>' if date else ""
    sections = (parts or sections_of(prose)) if prose else []
    contents = ""
    if len(sections) >= 3:
        anchors = "".join(f'<a href="{href}">{html.escape(label)}</a>' for href, label in sections)
        contents = f'<nav class="contents" aria-label="On this page"><strong>On this page</strong>{anchors}</nav>'
    eyebrow = {"/features/": "Features", "/blog/": "Blog", "/guides/": "Guides", "/compare/": "Compare"}.get(path, question)
    visual = ""
    slug = path.rstrip("/").split("/")[-1]
    if path.startswith("/features/") and slug in tour.FEATURES:
        eyebrow = "Trek features"
        h1, lede = tour.FEATURES[slug]
        visual = tour.panel(slug)
    main_html = f"""<article class="doc read" id="top" aria-labelledby="doc-h">
  <p class="q q-first">{html.escape(eyebrow)}</p>
  <header class="doc-head">
    <h1 id="doc-h">{h1}</h1>
    <div class="doc-intro"><p>{lede}</p>{when}</div>{visual}
  </header>
  {f'<div class="reading">{contents}<div class="prose">{prose}</div></div>' if prose else ""}
  {after}
</article>"""
    return page(head(title, desc, path, og_desc, ld, og_type, extra, index), mast("#install"), main_html, who)


def posts():
    out = []
    for f in sorted(BLOG.glob("*.html")):
        top, body_html = f.read_text().split("\n", 1)
        m = json.loads(top)
        m["body"] = body_html.strip()
        out.append(m)
    return sorted(out, key=lambda p: (p["date"], p.get("order", 0)), reverse=True)


def post_href(p):
    return p.get("moved") or f"/blog/{p['slug']}/"


def post_list(items):
    return "".join(f'<li><a href="{post_href(p)}"><span class="vs-name">{html.escape(p["title"])}</span>'
                   f'<span class="vs-line">{html.escape(p["description"])}</span>{ARROW}</a></li>' for p in items)


def blog_pages():
    """Each post at /blog/<slug>/, with BlogPosting JSON-LD, and the list at /blog/."""
    all_posts, pages = posts(), {}
    for p in all_posts:
        if p.get("moved"):
            continue
        path = f"/blog/{p['slug']}/"
        ld = [crumbs3("Blog", "/blog/", p["title"], path),
              {"@context": "https://schema.org", "@type": "BlogPosting", "headline": p["title"],
               "description": p["description"], "datePublished": p["date"], "dateModified": p.get("modified", p["date"]),
               "url": ORIGIN + path, "mainEntityOfPage": {"@type": "WebPage", "@id": ORIGIN + path},
               "image": ORIGIN + "/assets/img/og.jpg", "inLanguage": "en", "keywords": p["keywords"],
               "author": AUTHOR, "publisher": PUBLISHER,
               "isPartOf": {"@type": "Blog", "name": "Trek blog", "url": ORIGIN + "/blog/"}}]
        extra = (f'<meta property="article:published_time" content="{p["date"]}">\n'
                 f'<meta property="article:modified_time" content="{p.get("modified", p["date"])}">\n')
        others = [o for o in all_posts if o is not p]
        after = (f'<nav class="doc-also vs" aria-labelledby="more-h"><h2 id="more-h" data-rise>More posts</h2>'
                 f'<ul class="vs-list">{post_list(others)}</ul></nav>') if others else ""
        pages[f"blog/{p['slug']}/index.html"] = read(
            path=path, title=p["title"] + " · Trek", desc=p["description"], og_desc=p["description"], ld=ld,
            question=p.get("question", p["title"]), h1=html.escape(p["title"]), lede=p["lede"], prose=p["body"],
            after=after, date=p["date"], extra=extra)
    ld = [crumbs("Blog", "/blog/"), {"@context": "https://schema.org", "@type": "Blog", "name": "Trek blog", "url": ORIGIN + "/blog/",
           "description": "Short posts about running coding agents like Claude Code and Codex.", "publisher": PUBLISHER,
           "blogPost": [{"@type": "BlogPosting", "headline": p["title"], "url": f"{ORIGIN}/blog/{p['slug']}/",
                         "datePublished": p["date"], "author": AUTHOR} for p in all_posts if not p.get("moved")]}]
    listing = f'<nav class="vs read-list" aria-label="Posts"><ul class="vs-list">{post_list(all_posts)}</ul></nav>'
    desc = "Short posts about running coding agents like Claude Code and Codex. You don’t need Trek for any of them."
    pages["blog/index.html"] = read(
        path="/blog/", title="Blog · Trek", desc=desc, og_desc=desc, ld=ld, og_type="website",
        question="Do you write about running agents?", h1="Blog",
        lede="Short posts about running coding agents. You don’t need Trek for any of them.", after=listing,
        parts=[(post_href(p), p["title"]) for p in all_posts])
    return pages


def legal(slug):
    top, body_html = (HERE / "content" / f"{slug}.html").read_text().split("\n", 1)
    m = json.loads(top)
    return read(path=m["slug"], title=m["title"], desc=m["description"], og_desc=m["og_description"],
                ld=[crumbs(m["h1"], m["slug"])], question=m["question"], h1=m["h1"], lede=m["lede"],
                prose=body_html.strip(), who=PERSON)


def lost():
    places = [("/", "Can I run Claude Code and Codex side by side?", "The home page: what Trek is, with real captures."),
              ("/#compare", "How is it different from what I use now?", "Trek beside the app you use now."),
              ("/guides/", "Guides", "How to run several coding agents at once, by hand and with Trek."),
              ("/blog/", "Blog", "Short posts about running coding agents.")]
    links = "".join(f'<li><a href="{h}"><span class="vs-name">{html.escape(n)}</span><span class="vs-line">{html.escape(l)}</span>{ARROW}</a></li>' for h, n, l in places)
    return read(path="/404.html", title="Page not found: Trek", desc="This page isn’t here.", og_desc="This page isn’t here.",
                ld=[], question="Where did this page go?", h1="This page isn’t here.",
                lede="The address may have changed, or it was never one of Trek’s.", og_type="website", index=False,
                after=f'<nav class="vs read-list" aria-label="Where to go"><ul class="vs-list">{links}</ul></nav>', parts=[])


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


if __name__ == "__main__":
    for screen in ("threads", "approval"):
        for theme in ("light", "dark"):
            name = f"{screen}-{theme}.png"
            shutil.copyfile(ROOT / "docs/assets/screenshots/iphone" / name, IMG / f"iphone-{name}")
    write(SITE / "index.html", home())
    for slug, name, who, _ in COMPARE:
        write(SITE / "compare" / slug / "index.html", doc(HERE / "content" / f"compare-{slug}.md", slug, name, who))
    for rel, text in blog_pages().items():
        write(SITE / rel, text)
    for slug in ("privacy", "terms", "support"):
        write(SITE / slug / "index.html", legal(slug))
    write(SITE / "404.html", lost())
    import pages  # guides, features, the hubs, sitemap.xml, llms.txt and llms-full.txt
    pages.main()
    print("index.html", (SITE / "index.html").stat().st_size // 1024, "KB")
