# trekdesktop.com

Trek's website: the home page, nine compare pages, a blog, a privacy page, a short terms page, a
support page and a not-found page. Plain HTML, CSS and a little JavaScript. There is no framework and nothing to build
before serving; the folder is served as it is.

```
site/
  index.html            the page, "Ask": the page is a Trek thread. The visitor's question
                        ("Can I run Claude Code and Codex side by side?") is the prompt, the headline
                        is the answer, and the download card is the one Inbox item waiting on the
                        visitor; it turns to "You said yes" after a download or a copied command.
                        The sidebar lists the questions the page answers, each answered below with a
                        real capture. The questions and answers are also its FAQPage markup.
  compare/<slug>/       Trek beside Claude desktop, the Codex app, Conductor and six more, with the
                        sources each fact came from: a matrix of marks, small charts and a card for
                        when to pick which (script/site/ask/viz.py, from compare_data.json), with
                        every fact in words folded under the marks
  index.html and compare/ are written by script/site/ask/build.py from one set of words
                        (script/site/ask/content/*.md for the compare pages). Edit there, build,
                        then stamp; never edit the output by hand.
  blog/                 the weekly posts (script/site/blog makes them)
  privacy/index.html    docs/PRIVACY.md in plain words, and what this site itself does
  terms/index.html      the licence and terms of use in plain words (what Apache-2.0 already says)
  support/index.html    how to reach Trek, and help with Trek for iPhone and iPad (the App Store's support URL)
  remote/               the web remote: Trek's remote for an Android phone's browser, which pairs from
                        Trek's QR code and talks to Trek on the user's computer over WebTransport. A
                        web app of its own; docs/MOBILE.md, "The web remote"
  remote/iphone/        "Get Trek for iPhone": what an iPhone or iPad gets instead of the remote, its
                        one button the App Store's page for Trek (docs/MOBILE.md, "Who it's for")
  404.html
  assets/ask/           every page's files (home, compare, blog, privacy, terms, not found): ask.css (all their styles, Paper by day
                        and Night after dark), pre.js (before the first paint: script is on, the
                        visitor's system, a phone, and whether the opening plays), ask.js (the
                        download card, the explorable window, the sidebar's marker, the opening and
                        the motion, with the Web Animations API)
  assets/img/ask/       the real captures those pages show, Paper and Night, at 2x with half-size
                        copies (@1x); where each came from is in script/site/ask/README.md
  assets/fonts/         Spectral, Bricolage Grotesque (the wordmark) and JetBrains Mono, with their OFL licences
  assets/img/           mark.svg (the shipping mark, the only copy of its shape), icons, the share
                        image
  _headers  _redirects  Cloudflare Pages: security headers, caching, short addresses
  _worker.js  _routes.json  Cloudflare Pages: the one piece of code the site runs, for the web
                        remote's page alone (an iPhone or iPad gets remote/iphone/ there)
  robots.txt  sitemap.xml  site.webmanifest  favicon.ico  favicon.svg  apple-touch-icon.png  llms.txt
  DESIGN.md             the design record (the web remote has its own, remote/DESIGN.md: it looks as the app
                        does, not as the site)
  PRODUCT.md            who the site is for and what it has to say
  .impeccable/          the design tool's notes
```

## Preview it

```sh
cd site
python3 -m http.server 8731 --bind 127.0.0.1
# then open http://127.0.0.1:8731/
```

Or `node script/site/serve.mjs 8731`, which also sends each page the headers `_headers` gives it, as
Cloudflare does: the web remote (`/remote/`) needs its own security policy to connect to Trek. It
runs `_worker.js` for the addresses `_routes.json` names, too, so an iPhone's User-Agent gets "Get
Trek for iPhone" at `/remote/` here as on the site.

Any static server will do for the rest. Addresses in the pages start at `/`, so serve the `site` folder as the
root; opening `index.html` from the disk won't find its styles. `_headers` and `_redirects` only
take effect on Cloudflare.

Four views are worth a look before a change goes out:

- **The opening.** On a first visit to the home page in a session, the first exchange plays as a
  live Trek thread: the composer types the question and sends it, the agent works ("Breaking
  trail…"), the answer streams in, the download arrives in the Inbox, then "Show me." brings the
  window up (on a phone it ends on the card). The window is painted faintly behind it from the
  first frame (so it is the page's largest paint at once) and brightens and rises into place. Every
  box is laid out from the first paint and only opacity and transform move, so nothing shifts.
  Colour transitions sit on hover states only, so a change of system theme mid-play repaints at once. Any click, key, scroll or touch ends it. Reduce
  Motion, crawlers, a link to a section and a return in the same session get the page at once; so
  does a page whose script never arrives, after 2.6 s. To see it again, open a new tab or clear the
  `trek-opening` key from session storage.

- **Paper and Night.** The page follows the system's light or dark setting and has no switch of
  its own. Change the system setting, or the browser's emulation of it, to see the other theme.
- **Without the script, and with Reduce Motion on.** Nothing is hidden waiting for the script:
  every section is there, the window is one still capture, and the download card's systems still
  switch (they are radio buttons). Every download link leads to the latest release.
- **On a phone, under 720 px.** The sidebar becomes a bar with the waiting download in it, and the
  card's main action sends the page to a computer; the installers stay under it, quieter.
- **Pictures in their own proportions.** `ask.css` says `img { height: auto }`: an `img` with
  `width` and `height` attributes is otherwise drawn at the attribute's height whatever its width,
  and stretched. `script/site/test/pictures.test.mjs` checks every image on every page, in Node
  and in a browser at five widths.

## How it is deployed

Cloudflare Pages serves the `site` folder of this repository's `main` branch.

- Framework preset: **None**. Build command: **none** (leave it empty).
- Build output directory: `site`.
- Production branch: `main`. Custom domain: `trekdesktop.com`.

Every push to `main` that changes `site/` is live a minute or so later.

The site is static but for one file: `_worker.js`, Pages' "advanced mode", which Pages takes as it
is (one file, importing nothing; no build). `_routes.json` runs it for `/remote/` and
`/remote/index.html` alone, so every other address is served as a plain file, with `_headers` and
`_redirects`, and costs no Functions request. It looks at the User-Agent and sends an iPhone or
iPad "Get Trek for iPhone" (`remote/iphone/`) in place of the web remote, which is for Android
until Trek is on Google Play. Pages doesn't add `_headers` to a worker's answer, so it sets the
remote's own headers itself; `script/site/test/iphone.test.mjs` fails when the two differ. The
page checks again in the browser (`remote/js/platform.js`), as the worker can't tell an iPad's
Safari from a Mac. When Trek is on Google Play, or iPhones may use the remote again, change both
and this paragraph. `www` to the bare domain,
and HTTP to HTTPS, are Cloudflare settings (a redirect rule and "Always Use HTTPS"), not files here.

Before a push, run `python3 script/site/stamp.py site`. It writes `?v=<hash of the file>` on every
link to the site's own stylesheet, script, pictures and fonts. Without it Cloudflare and browsers
keep serving the copy they hold under the same name, and a new page arrives with the last
version's stylesheet: that happened on 12 November 2026. The pre-push hook refuses a push whose
stamps are out of date.

Two things to leave off in Cloudflare, because the pages promise it and the CSP would block them
anyway: **Web Analytics' JavaScript snippet** (and its automatic injection), and anything else
that adds a script, such as Rocket Loader or email obfuscation. Server-side request analytics are
fine. If one is ever wanted, change `_headers` and the privacy page in the same commit.

## What changes with a release

Nothing has to. The download button asks GitHub's API for the latest release in the visitor's
browser and points at its files; the version, the file sizes and the release date on the page come
from that answer. The Windows installer's address never changes; and with JavaScript off, or if
the API doesn't answer, every link leads to the latest release page.

These places say a state in words, and should be read again when it changes:

- `script/site/ask/build.py`, the download card (`panes()`): the first launch. Today the Mac build
  is signed and notarized, and the Windows build has no code signature. Change the words the day
  that changes, and not before.
- `build.py`, the card, the page's description and its structured data: the systems Trek needs
  (macOS 13 or later, Windows 11), and Linux as a preview, which the hero and the closing say too.
- Trek Plus's price and what it adds: `content/support.html` (`#trek-plus`), `privacy.html`,
  `terms.html` and the compare pages' Price row, and the README's Install. Go by the version live in
  the App Store, not by `ios/` on main.
- `assets/ask/ask.js`: the names of a release's files (`BUILDS`), which the card's buttons point at.

## Type

| Face | Use | File |
|---|---|---|
| Spectral | Display lines only, 28 px and up: the answers, page titles, section headings and "Every agent. One trail." At 700 (600 is there too) | `Spectral-Bold.woff2`, `Spectral-SemiBold.woff2`, Latin |
| The system's own face | Text, and every heading under 28 px: SF on a Mac, Segoe UI on Windows, Noto Sans, Ubuntu or Cantarell on Linux | none: nothing is downloaded |
| Bricolage Grotesque | The lowercase "trek" wordmark alone, at 700 | `BricolageGrotesque.woff2`, a variable file, Latin |
| JetBrains Mono | Commands and code | `JetBrainsMono-Regular.woff2`, a Latin subset of the app's own copy (`crates/trek-assets/assets/fonts`) |

Spectral is the serif Trek itself ships for reading (`crates/trek-assets/assets/fonts`), so the
site speaks in the app's own reading voice; the text is in the face of the system the app runs on,
as a native app's is. The Spectral files are the Latin files of the `@fontsource/spectral` package,
the Bricolage file the Latin file of `@fontsource-variable/bricolage-grotesque`, copied as they are.
All three are under the SIL Open Font License 1.1, each licence beside its file as `OFL-*.txt`.
Fonts are served from this domain and cached for a year, so give a changed font a new file name.

Two numbers in `ask.css` follow the display face and change with it: `--answer-w` and `--close-w`,
the width in ems of the widest line of the first answer and of the closing line, which their sizes
are worked out from, and `--track`, which scales every headline's letter-spacing.

There are no italics: no italic file is shipped, and the stylesheet stops the browser from
slanting or thickening a face itself.

## Pictures

Every picture of the app is a real capture. The Mac pictures are taken from the isolated test app
of the verify-trek skill (`.agents/skills/verify-trek`) in its demo dress: demo projects,
believable names, staged threads, and the scripted agent dressed as Claude Code, so no picture
names a mock agent. Check that again whenever a picture is replaced. Staged content is said to be
staged in a line beside each picture.

| File in `assets/img/` | What it is | How it is shown |
|---|---|---|
| `ask/*` | The app's real captures, Paper and Night, 2x with half-size `@1x` copies; where each came from is in `script/site/ask/README.md` | The home and compare pages |
| `og.jpg` | The share image, 1200 by 630 px: the headline over the character field, one line ending in the ember dot, drawn from the page itself by `script/site/make_og.mjs` | In link previews |
| `mark.svg`, the icons, `favicon.*`, `apple-touch-icon.png` | The shipping mark. `mark.svg` is the only copy of its shape; `script/site/make_icons.py` draws the icons from it | The bar, the footer, the browser and the web manifest |

**Trek's window on the home page** is real captures, one per state, with places in it that answer
a click (`tw()` in `build.py`). On a phone it shows one part of the window at the app's own size,
scrolled sideways, rather than the whole window shrunk. Keep a picture's name when replacing it and
run `script/site/stamp.py`, which gives its links a new address.

**The reading pages** (the blog, privacy, terms and the missing page) are the same thread as the
home page, drawn by `build.py`: the visitor's question as a bubble, the page's title and lede, one
reading column of at most 68 characters (`.prose` in `ask.css`), the page's sections in the
sidebar, and the closing band with the download. Privacy and terms are written in
`script/site/ask/content/privacy.html` and `terms.html` (a JSON line, then the body); blog posts in
`script/site/blog/posts/`. Every heading has an id to link to.

The earlier home page's photographs, illustrations and themes loop, and the scripts that made
them, are gone. `masters.sh`, `site_assets.sh` and `feature_media.sh` stay for captures of the
app.

## Rules for the look

`DESIGN.md` is the record. The ones most easily broken:

- Headlines at a weight of 500 to 700, never light. No italics, no bold lead-ins, no two-tone
  headlines, no pill or label above a heading.
- Ember is for what needs the visitor and nothing else: the waiting download card, its button and
  the sidebar's waiting row. Work in progress is blue, done is green.
- Every picture of the app is a real capture, never redrawn.
- The mark is never scenery: it is in the bar and the footer only.
- Nothing outdoors: no hills, trails or mountains anywhere on the page.
- The page reads whole without its script and with Reduce Motion on.
- No trackers, no analytics, no cookies, and no type or script from another domain.

## Rules for the words

Every claim on the home page is true today and stays within what this repository's `README.md`
says. The privacy page follows `docs/PRIVACY.md`. No testimonials, no logos of other companies on the home page (the web remote shows the agents'
own marks, as the app does, with the trademark note in `NOTICE`). Other apps are named only on
the compare pages and in the home page's links to them, with facts from their own pages and the
sources listed. Nothing that isn't shipped.
