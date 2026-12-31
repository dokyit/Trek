# Tools for the website's pictures

These make and check what `site/` shows. They were written while the site was built and moved here
so the pictures can be made again. Since the move only `shoot_site.sh` (with `shoot.sh` and
`shoot_phone.sh`) has been run from this folder; the others have been syntax-checked, not re-run.

Set `TREK_SITE_SCRATCH` to a scratch folder first. Masters, frames and stills all go there, never
into the repository. `TREK_SITE_PYTHON` names a Python with Pillow and numpy (default `python3`).

| Script | What it does |
|---|---|
| `masters.sh` | Stages the isolated test app in its demo dress on the invisible test display and takes the Mac window masters at 2x (`all`, `stage`, `shoot W H`, `loop` for the Simulator scene, `stop`). |
| `iphone_masters.sh` | Takes the iPhone app's demo frames from the simulator with `simctl` only. |
| `site_assets.sh` | Converts the masters into `site/assets/img` (the earlier home page's window pictures; the home page now redraws its window, so nothing on the site uses its output today). |
| `make_icons.py` | Draws the mark from `site/assets/img/mark.svg` into the site's favicons, touch and manifest icons (`uv run --with pillow python -I script/site/make_icons.py site SCRATCH_DIR`). |
| `feature_media.sh` | Cuts pictures and loops into `site/assets/img/features/` from the screenshot atlas and the launch footage, preferring any file of the same name in the newest launch captures. Of its output the home page uses only the iPhone pictures. |
| `make_og.mjs` | Draws the share picture, `og.jpg`, from the home page itself in headless Chrome. |
| `shoot_site.sh` | Serves `site/` for the length of the run and takes stills: desktop and phone, light and dark. |
| `rec.sh`, `record.mjs` | A real-time recording of a page from headless Chrome. |
| `check_links.py` | Checks every link in the site; `--online` asks outside addresses too. |
| `test/` | The site's tests, `node script/site/test/run.mjs`. `pictures.test.mjs` draws every page in headless Chrome at six widths and fails if an image is out of its own proportions or a page scrolls sideways; `SITE_TEST_PLAYWRIGHT=<a folder with playwright-webkit installed>` adds WebKit, `SITE_TEST_NO_BROWSER=1` keeps to the checks that need no browser. |
| `ask/build.py` | Writes every page but the web remote (`ask/README.md`). Run `stamp.py` after it. |
| `home.sh` | Takes the home page's captures from one scene in the isolated test app into `site/assets/img/home` (its header lists the commands); `home_looks.py` makes the closer cuts for phones. |
| `inner.sh` | Takes the app pictures of the features, guides and compare pages the same way, into `site/assets/img/ask`; its scenes and demo files are in `scenes/inner`. `web` cuts them again from the last captures, and the sizes then go in `ask/pages.py` (`PICS`, `NARROW`) and `ask/tour.py` (`DETAILS`). |
| `art/make_home.py` | Cuts the site's paintings from their public-domain originals into `site/assets/img/art` (`art/SOURCES.md`). |
| `load/` | Checks that a page can't be held up: `holdup.sh` serves the site with chosen requests left unanswered (`stall.py`) and says, in the Safari engine, whether the load event still fires; `isloading.swift` opens a page in a real WebKit view and reads its loading state for a while, after scrolling to the end and off screen. |
| `stamp.py` | Writes `?v=<hash of the file>` on every link to the site's own files (`SITE_DIR`), so a changed file is fetched at once and never served from an old copy. Run it after any change under `site/`; `--check` is what the pre-push hook runs. |

Nothing here opens a window: Chrome runs headless, the test app stays on its own display, and
Simulator.app is never started.
