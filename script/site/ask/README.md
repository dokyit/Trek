# The site's pages

`build.py` writes every page: the home page, the compare pages, the blog, privacy, terms and the
missing page, then (through `pages.py`) the guides, the feature pages, the three hubs (`/compare/`,
`/guides/`, `/features/`), `sitemap.xml`, `llms.txt` and `llms-full.txt`. Then stamp the links:

```sh
python3 script/site/ask/build.py && python3 script/site/stamp.py site
```

- The home page's questions, answers and section layout are in `build.py` (`QA`, `sections()`);
  the FAQPage markup is made from the same `QA`, so it always says what the page says.
- Each compare page is `content/compare-<slug>.md`: front matter, an "At a glance" table, then
  sections. Facts about the other product come from its own pages, listed under "Sources";
  facts about Trek go no further than the README.
- Each compare page's front matter also feeds the `/compare/` table (`product`, `agents`,
  `platforms`, `licence`, `price`), the page's date (`checked`: the day its facts were last checked
  against the other product's pages, shown on the page and used as its `lastmod`), the Trek version it was checked with (`checked_version`, shown beside that date; change it only when the page is checked again) and its Article
  markup (`about`: `Name = https://…` pairs).
- Guides and feature pages are `content/guides/<slug>.html` and `content/features/<slug>.html`:
  a JSON first line, then the body as HTML (see `pages.py`). A guide shows the manual way first, then
  Trek. Their `faq` is shown on the page and is also its FAQPage markup; `sources` lists the outside
  docs each fact came from; `related` links other pages of the site.
- Every page carries the same Organization and SoftwareApplication markup (`org_ld`, `app_ld`). Its
  `softwareVersion` is the latest GitHub release's when the site is built.
- After a change is live, `python3 script/site/indexnow.py` sends the sitemap's addresses to Bing
  and the other IndexNow engines (the key is `site/<key>.txt`).
- `data.json` holds the full feature list ("Everything Trek does") and the system icons.
- `spots-b.json` is where the explorable window's rows are after Allow.

## Where the captures come from

All of `site/assets/img/ask/` are real captures of Trek's isolated test app, never drawn or edited:

- `w-a-*`, `w-b-*` (the explorable window, before and after Allow), `approval`, `review`,
  `subagents`, `pr`, `terminal`: masters from `script/site/masters.sh`, taken for the round-2 site directions (December 2026),
  cropped and saved at 2x with half-size `@1x` copies, Paper and Night.
  Two were cut tighter from the same files with `dwebp`/`cwebp`: `approval` to 2520x424 from x 0,
  y 34 (no line cut at the top or bottom edge, no empty right margin), `subagents` to 1788x604
  from the top (drops the bottom row).
- `worktree-paper.webp`, `worktree-night.webp` (and `@1x`): the "New thread runs in" menu, from the
  isolated app (`trek-dev start`, a demo Git project with three changed files, `control type x`,
  `control key "backspace shift-enter shift-enter shift-enter shift-enter shift-enter"` so the empty
  draft is tall enough that nothing sits under the menu, `control click env-place`, then
  `screenshot main` in each theme), cut 506x268 at (1014, 500); see `worktree-origin.json`.
