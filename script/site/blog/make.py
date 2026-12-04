"""Write the blog's pages, site/blog/, from the posts in script/site/blog/posts/.

make.py SITE_DIR        (python3 script/site/blog/make.py site, then python3 script/site/stamp.py site)

A post is one file, posts/<slug>.html: its first line is JSON (slug, date, title, description,
lede, keywords, and "order" to sort posts of the same date, newest first), the rest is the body as
HTML, h2 sections and paragraphs, inside the page's .doc column. Each post becomes
site/blog/<slug>/index.html, in the reading pages' look (home.css and page.css), with its
description, canonical link, Open Graph tags and BlogPosting JSON-LD; site/blog/index.html lists
them all. No inline styles or scripts: the site's CSP forbids them (JSON-LD is data, not script).
Add each new post to site/sitemap.xml and site/llms.txt by hand. See site/blog/CADENCE.md.
"""
import html
import json
import sys
from pathlib import Path

here = Path(__file__).parent
site = Path(sys.argv[1])
BASE = "https://trekdesktop.com"
OG = "/assets/img/og.jpg?v=17d9dd23"
OG_ALT = "Can I run Claude Code and Codex side by side? Yes. In one window, with one inbox. Beside it, Trek on a Mac with Claude Code and Codex threads."
MONTHS = "January February March April May June July August September October November December".split()


def long_date(d):
    y, m, day = d.split("-")
    return f"{int(day)} {MONTHS[int(m) - 1]} {y}"


def e(s):
    return html.escape(s, quote=True)


MARK = '<svg class="mark" viewBox="13 13 70 70" aria-hidden="true"><use class="post" href="/assets/img/mark.svg#post"/><use class="board" href="/assets/img/mark.svg#board-a"/><use class="board" href="/assets/img/mark.svg#board-b"/></svg>'


def page(*, path, title, description, og_type, ld, head_html, body_html):
    url = BASE + path
    ld_json = json.dumps(ld, indent=2, ensure_ascii=False).replace("</", "<\\/")
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(title)}</title>
<meta name="description" content="{e(description)}">
<link rel="canonical" href="{url}">
<meta name="theme-color" content="#F2EFF6" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#17151F" media="(prefers-color-scheme: dark)">
<meta property="og:type" content="{og_type}">
<meta property="og:site_name" content="Trek">
<meta property="og:url" content="{url}">
<meta property="og:title" content="{e(title)}">
<meta property="og:description" content="{e(description)}">
<meta property="og:image" content="{BASE}{OG}">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="{e(OG_ALT)}">
{head_html}<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{e(title)}">
<meta name="twitter:description" content="{e(description)}">
<meta name="twitter:image" content="{BASE}{OG}">
<meta name="twitter:image:alt" content="{e(OG_ALT)}">
<link rel="icon" href="/favicon.ico" sizes="48x48">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
<link rel="manifest" href="/site.webmanifest">
<link rel="preload" href="/assets/fonts/BricolageGrotesque.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/assets/fonts/HankenGrotesk.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/home/home.css">
<link rel="stylesheet" href="/assets/home/page.css">
<script src="/assets/home/field.js" defer></script>
<script src="/assets/home/page.js" defer></script>
<script type="application/ld+json">
{ld_json}
</script>
</head>
<body>
<a class="skip" href="#main">Skip to the page</a>
<div class="page">
<header class="bar"><div class="bar-in">
  <a class="lockup" href="/" aria-label="Trek, home">{MARK}<span>trek</span></a>
  <nav class="bar-links" aria-label="Trek">
    <a href="/#features">Everything</a>
    <a href="/privacy/">Privacy</a>
    <a href="https://github.com/dokyit/Trek">GitHub</a>
  </nav>
  <a class="btn btn-ink btn-small" href="/#install">Download</a>
</div></header>

<main id="main">
{body_html}
</main>

<footer class="foot">
  <a class="lockup" href="/" aria-label="Trek, home">{MARK}<span>trek</span></a>
  <span class="who">© 2026</span>
  <a class="text-link" href="https://github.com/dokyit/Trek">GitHub</a>
  <a class="text-link" href="https://github.com/dokyit/Trek/releases">Releases</a>
  <a class="text-link" href="/blog/">Blog</a>
  <a class="text-link" href="/privacy/">Privacy</a>
  <a class="text-link" href="/terms/">Terms</a>
  <!--email_off--><a class="text-link" href="mailto:support@trekdesktop.com">support@trekdesktop.com</a><!--/email_off-->
</footer>
</div>
</body>
</html>
"""


AUTHOR = {"@type": "Person", "name": "Toby Dokyi", "url": "https://github.com/dokyit"}
PUBLISHER = {"@type": "Organization", "name": "Trek", "url": BASE + "/", "logo": {"@type": "ImageObject", "url": BASE + "/assets/img/icon-512.png"}}

posts = []
for f in sorted((here / "posts").glob("*.html")):
    head, body = f.read_text().split("\n", 1)
    meta = json.loads(head)
    meta["body"] = body.strip()
    posts.append(meta)
posts.sort(key=lambda p: (p["date"], p.get("order", 0)), reverse=True)

for p in posts:
    path = f"/blog/{p['slug']}/"
    ld = {
        "@context": "https://schema.org",
        "@type": "BlogPosting",
        "headline": p["title"],
        "description": p["description"],
        "datePublished": p["date"],
        "dateModified": p.get("modified", p["date"]),
        "url": BASE + path,
        "mainEntityOfPage": {"@type": "WebPage", "@id": BASE + path},
        "image": BASE + OG,
        "inLanguage": "en",
        "keywords": p["keywords"],
        "author": AUTHOR,
        "publisher": PUBLISHER,
        "isPartOf": {"@type": "Blog", "name": "Trek blog", "url": BASE + "/blog/"},
    }
    head_html = (
        f'<meta property="article:published_time" content="{p["date"]}">\n'
        f'<meta property="article:modified_time" content="{p.get("modified", p["date"])}">\n'
    )
    body_html = f"""<article>
<section class="read-head">
  <div class="field field-top" data-field="top" aria-hidden="true"></div>
  <div class="read-in">
    <h1>{e(p['title'])}</h1>
    <p class="lede">{p['lede']}</p>
    <time class="post-date" datetime="{p['date']}">{long_date(p['date'])}</time>
  </div>
</section>
<div class="read" data-read>
  <div class="spine" aria-hidden="true"><span class="spine-ink"></span><span class="spine-dot"></span></div>
    <div class="doc">
{p['body']}
      <div class="post-end">
        <p>Trek is free and open source, for Mac and Windows, with a Linux preview.</p>
        <a class="btn btn-ember btn-big" href="/#install"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11"/><path d="m7 10 5 5 5-5"/><path d="M5 20h14"/></svg><span>Get Trek</span></a>
        <a class="text-link" href="/blog/">More posts</a>
      </div>
    </div>
</div>
</article>"""
    out = site / "blog" / p["slug"] / "index.html"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(page(path=path, title=p["title"] + " · Trek", description=p["description"], og_type="article", ld=ld, head_html=head_html, body_html=body_html))

items = "\n".join(
    f"""      <li>
        <h2><a href="/blog/{p['slug']}/">{e(p['title'])}</a></h2>
        <p>{e(p['description'])}</p>
        <time datetime="{p['date']}">{long_date(p['date'])}</time>
      </li>"""
    for p in posts
)
index_ld = {
    "@context": "https://schema.org",
    "@type": "Blog",
    "name": "Trek blog",
    "url": BASE + "/blog/",
    "description": "Short posts about running coding agents like Claude Code and Codex.",
    "publisher": PUBLISHER,
    "blogPost": [
        {"@type": "BlogPosting", "headline": p["title"], "url": f"{BASE}/blog/{p['slug']}/", "datePublished": p["date"], "author": AUTHOR}
        for p in posts
    ],
}
index_body = f"""<section class="read-head">
  <div class="field field-top" data-field="top" aria-hidden="true"></div>
  <div class="read-in">
    <h1>Blog</h1>
    <p class="lede">Short posts about running coding agents. You don’t need Trek for any of them.</p>
  </div>
</section>
<div class="read" data-read>
  <div class="spine" aria-hidden="true"><span class="spine-ink"></span><span class="spine-dot"></span></div>
    <ol class="posts">
{items}
    </ol>
</div>"""
(site / "blog" / "index.html").write_text(
    page(path="/blog/", title="Blog · Trek", description="Short posts about running coding agents like Claude Code and Codex. You don’t need Trek for any of them.", og_type="website", ld=index_ld, head_html="", body_html=index_body)
)
print("\n".join(f"/blog/{p['slug']}/" for p in posts))
