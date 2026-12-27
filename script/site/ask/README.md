# The site's pages

`build.py` writes every page: the home page, the compare pages, privacy, terms and the
missing page, then (through `pages.py`) the docs, guides, features, comparisons,
`sitemap.xml`, `llms.txt` and `llms-full.txt`. Then stamp the links:

```sh
python3 script/site/ask/build.py && python3 script/site/stamp.py site
```

- `handbook.py` renders `content/docs/*.html` in order. Section headings supply the outline and local search links.
- `tour.py` renders the desktop and feature examples, agent marks from the iOS asset catalog
  and the visible FAQ used for structured data.
  Interactive examples use the shared `site/assets/ask/ask.js` and never call an agent.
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
- `data.json` holds the full feature list ("Everything Trek does") and the system icons.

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
- The home page's pictures (`job-*`, `side-job-*`, `phone-job-*` and `detail-job-*`) come from one
  scene. `script/site/scene.sh` stages it, plays it through and cuts the pictures (its header lists
  the commands). What the agents say and do there is written in `script/site/scenes/*.scene`, which
  the scripted agent plays line by line (`mock:scene <file>`), so new demo work needs no change to
  the app. A sub-agent's title carries its identity the same way a thread's does:
  `site:codex:<title>`, or `site:claude=claude-opus-5-5:<title>` to name the model (one the test
  app's list doesn't have is shown as written, so `site:claude=Haiku 5.5:<title>`). The page the
  agent opens in the Browser is `scenes/sign-in.html`.
- The first screen's window (`FIRST` in `tour.py`) is four states of that scene in order. A phone
  shows the sidebar first, then the chat at 576×1000, where it is 359 points wide. The ringed
  controls (`SPOTS`) are in points from each picture's top left.
- The home page examples in `examples.html` illustrate agent review, worktrees, picking a browser
  element and a paired computer. They run locally. The extra sentence about starting a remote
  thread from an agent stays behind the release check in `tour.py`. Study, Basecamp and Connections
  show details from captures and link to the full windows.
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
