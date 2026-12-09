"""Write the blog's pages, site/blog/, from the posts in script/site/blog/posts/.

make.py SITE_DIR        (python3 script/site/blog/make.py site, then python3 script/site/stamp.py site)

A post is one file, posts/<slug>.html: its first line is JSON (slug, date, title, description,
lede, keywords, "question" for the visitor's bubble at its top, and "order" to sort posts of the
same date, newest first), the rest is the body as HTML, h2 sections with ids and paragraphs. The
pages are drawn by script/site/ask/build.py, in the site's one look (ask.css): the post is a thread,
its sections are listed in the sidebar, and it ends on the closing band with the download. Each
has its description, canonical link, Open Graph tags and BlogPosting JSON-LD; site/blog/index.html
lists them all. No inline styles or scripts: the site's CSP forbids them (JSON-LD is data, not
script). script/site/ask/build.py also writes these pages, and its pages.py adds each post to
site/sitemap.xml, site/llms.txt and site/llms-full.txt. See site/blog/CADENCE.md.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "ask"))
import build  # noqa: E402

site = Path(sys.argv[1]) if len(sys.argv) > 1 else build.SITE
for rel, text in build.blog_pages().items():
    build.write(site / rel, text)
    print("/" + rel.removesuffix("index.html"))
