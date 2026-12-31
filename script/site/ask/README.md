# The site's pages

`build.py` writes every page: the home page, the compare pages, privacy, terms and the
missing page, then (through `pages.py`) the docs, guides, features, comparisons,
`sitemap.xml`, `llms.txt` and `llms-full.txt`. Then stamp the links:

```sh
python3 script/site/ask/build.py && python3 script/site/stamp.py site
```

- `home.py` is the home page: the first screen with its painting, download switcher and loop of
  four captures, the measured comparison, and the three sections on handing work over, the Inbox and
  a second computer. `build.py` holds what every page shares: the header (Features, Compare, Docs,
  Support, Download), the closing "Start free." section and the footer.
- `performance.json` is the one place for every measured figure on the site (memory, launch time,
  idle agents), with the version, machine and dates they were measured on. `perf.py` reads it for the
  home page's drawing (`site/assets/ask/figures.css`, written by the build), the compare pages' charts
  and the `{{perf:…}}` marks in a content file. After a new measurement, change that file and build.
- `handbook.py` renders `content/docs/*.html` in order. Section headings supply the outline and local search links.
- `tour.py` renders the window of the app a compare page opens with and the part of the app each
  feature page shows. They use the shared `site/assets/ask/ask.js` and never call an agent.
- Each compare page is `content/compare-<slug>.md`: front matter, an "At a glance" table, then
  sections. Facts about the other product come from its own pages, listed under "Sources";
  facts about Trek go no further than the README.
- Each compare page's front matter also feeds the `/compare/` table (`product`, `agents`,
  `platforms`, `licence`, `price`), the page's date (`checked`: the day its facts were last checked
  against the other product's pages, shown on the page and used as its `lastmod`), the Trek version it was checked with (`checked_version`, shown beside that date; change it only when the page is checked again) and its Article
  markup (`about`: `Name = https://…` pairs).
- `content/pages/docs.html` is the getting-started page. Its steps follow the README's Install and
  the app's own words: read it again when either changes.
- Guides and feature pages are `content/guides/<slug>.html` and `content/features/<slug>.html`:
  a JSON first line, then the body as HTML (see `pages.py`). A guide shows the manual way first, then
  Trek. Their `faq` is shown on the page and is also its FAQPage markup; `sources` lists the outside
  docs each fact came from; `related` links other pages of the site.
- Every page carries the same Organization and SoftwareApplication markup (`org_ld`, `app_ld`). Its
  `softwareVersion` is the latest GitHub release's when the site is built.
- After a push to main, `.github/workflows/indexnow.yml` waits until the pages it changed are live and
  sends their addresses to Bing and the other IndexNow engines (`script/site/indexnow.py`; the key is
  `site/<key>.txt`).
- `data.json` holds the one switch for the sponsor link in the footer.
- `agents.json` holds the agents the home page names, each with its mark. The common questions are in
  `home.py` (`QUESTIONS`); the build writes the same words as the page's FAQPage data, and a test
  compares the two.
- Stylesheets, in `site/assets/ask/`: `site.css` (every page: colours, header, paintings, the download
  button, closing section, footer), `home.css` and `figures.css` (the home page), `ask.css` (every
  other page, after `site.css`). Scripts, all deferred: `site.js` (every page: the visitor's system,
  the download switcher, the newest release's file sizes, copy buttons), `home.js` (the loops),
  `ask.js` (the other pages: explorable captures, the outline, docs search).
- A page must not be held up by what nobody sees yet. Only the first screen's pictures load at once;
  every other picture is `loading="lazy"`, a loop's later pictures keep their addresses in `data-src`
  until the page has loaded, and the release lookup runs after the load event with a time limit.

## Where the captures come from

The WebP files in `site/assets/img/ask/` are real captures of Trek's isolated test app, never drawn. One
thing in them is retouched: the test window is never in front, so macOS draws its three title-bar
buttons grey, and `script/site/lights.py` puts an active window's buttons there (`scene.sh web`
runs it; it needs Pillow, so set `TREK_SITE_PYTHON` if `python3` lacks it).

- For the explorable window, stage the mock replies in the isolated shots build using
  the projects from `script/site/make_repo.py`. Before capturing, give each mock thread
  a title such as `site:claude:Add a verbose flag` or `site:codex:Review the verbose flag`
  with `trek-dev control title`. Run `trek-dev control models-demo site` once after staging.
  It converts tagged fixtures to Claude Code and Codex for native logo and model rendering.
  Capture only after this step. Never send a turn under those identities.
- The displayed desktop states use a 1360×850 window in Paper and Night, with half-size
  `@1x` copies. Crop `approval` at (0,163) to 1260×212 and `subagents` at (364,84) to
  894×302 points. For `phone-*`, resize Trek to 576×1000 and capture the 359×487 chat at
  (209,35). The review, PR and terminal stills come from `script/site/masters.sh`.
- The home page's pictures are in `site/assets/img/home/` and come from one scene.
  `script/site/home.sh` stages it, plays it through and cuts the pictures (its header lists the
  commands); `script/site/home_looks.py` then makes the phone's closer cuts, and
  `build.py --prune` deletes the cuts no page names. What the agents say and do is written in
  `script/site/scenes/home/*.scene`, which the scripted agent plays line by line
  (`mock:scene <file>`), so new demo work needs no change to the app. A thread's or sub-agent's
  title carries its identity: `site:codex:<title>`, or `site:claude=claude-opus-5-6:<title>` to name
  the model (one the test app's list doesn't have is shown as written). The page the agent opens in
  the Browser is `scenes/sign-in.html`. Model names in the captures follow Trek's catalog
  (`crates/trek-core/src/catalog.rs`): check it before capturing again.
- The paintings are in `site/assets/img/art/`, cut by `script/site/art/make_home.py` from two
  public-domain paintings (`script/site/art/SOURCES.md`).
- `worktree-paper.webp`, `worktree-night.webp` (and `@1x`): the "New thread runs in" menu, from the
  isolated app (`trek-dev start`, a demo Git project with three changed files, `control type x`,
  `control key "backspace shift-enter shift-enter shift-enter shift-enter shift-enter"` so the empty
  draft is tall enough that nothing sits under the menu, `control click env-place`, then
  `screenshot main` in each theme), cut 506x268 at (1014, 500); see `worktree-origin.json`.

- `detail-*` are 2x crops of the isolated app in Paper and Night, lossless but for Connections. Use
  `trek-dev start --size 1180x760`, a billing-api fixture made with `script/site/make_repo.py`,
  and the demo dress from `masters.sh`. For Consult, select Claude Code and add Codex in Advise mode.
  Capture the unsent composer at 720×720 and the scripted Codex reply at 576×720. The browser shows the fixture's local invoice reference, picker and
  empty response, captured with `screenshot main --real` to include the native web view.
  The Local and New worktree menus use a 920×720 window, the migration before and after Allow
  uses 640×700 and Settings → Tools uses 646×720. Crop in points multiplied by two.
  `detail-connections-*` is cut 649×310 at (488,168) from `w-connections-*`, so each row keeps its buttons.
  The control coordinates in `tour.py` are in logical points from each crop's top left.
