# Capture manifests

Deterministic marketing-media capture. One command — or an agent — runs a suite; no real
agents, credentials, data or clicking are involved (a shots build is isolated and only the
mock agent runs).

```sh
script/capture.sh list                    # suites
script/capture.sh check                   # lint manifests without launching
script/capture.sh mac/readme              # macOS suite → dist/media/readme/
script/capture.sh ios/store               # iOS suite   → dist/media/store/
```

On Windows the same driver is `script/capture.ps1` (`pwsh script/capture.ps1 mac/readme` and
`mac/parity` run there too); iOS suites stay macOS-only.

Knobs (env): `BUILD=0` skip the build · `SIZE=1280x820` window points · `FPS=15` video frame
rate · `OUT=dist/media` · `KEEP=1` keep the scratch dir · `TREK_SHOT_UNDER=<png>` backdrop under
glass · `SIM="iPhone 17 Pro Max"` for App Store-sized iOS shots (the default iPhone 18 Pro is
docs-size, not a store size).

## mac/`*.cmds`

Literally the `shots.rs` command file (`crates/trek-app/src/shots.rs` documents every verb);
`#` lines are comments. Highlights:

- `send <prompt>` drives the mock agent; pick scripts by keyword (`tools`, `permission`,
  `plan`, `mock:stream 8s`, `mock:consult`, `error` …).
- `wait idle [cap]` waits for turns to end; `wait permission|question|plan [cap]` waits for a
  card to appear — use it *before* shooting a card, and remember such turns stay open, so they
  break a later `wait idle`.
- `record <name> <ms> [fps]` starts frame capture; the `send`/`route` lines after it are what
  gets filmed; `record wait` finishes it (`<name>.ffconcat` + `<name>.frames/`).
- `pace 0` plays scripts instantly (still shots), `pace 1` is demo speed (clips).
- `shot <name>` writes a PNG; `quit` exits cleanly.

## windows/`*.cmds`

Windows-only suites (`pwsh script/capture.ps1 windows/hittest`; `capture.sh` doesn't know them).
`readme.cmds` makes the README's Platforms frames (Windows here; Linux and macOS too in the
`readme-shots.yml` workflow, through `script/site/run_manifest.py`): the website's scene (`script/site/masters.sh`) with
the scripted agent in its demo dress (`dress Claude Code|Sonnet 5.5|Opus 5.5`, the names only), so
nothing in them says "Mock"; the README captions them as an example. Its header says how to make
the two demo projects it opens.
`hittest.cmds` asks the real window what Windows' `WM_NCHITTEST` gets as an answer where the
title bar's controls, its empty strip and its caption buttons are, and sends the window the
move, press and release of a real click (to its own handle, never the desktop), so a control
that takes a press for a window move fails the run. The answers go to `hittest.txt`.
`hittest-beta1.cmds` turns the title bar into 0.4.1-beta.1's (`legacy-pointer on`) and expects
that failure, to show the first suite would catch it.

## ios/`*.list`

One artifact per line: `NAME [record=SECS] [wait=N] [demo=0|1|live] -- <launch args>`.

Stills go through `ios/scripts/shoot.sh`, `record=` through `ios/scripts/record.sh`
(`xcrun simctl io recordVideo`). Launch args are the app's own (`-TrekDemo YES`, `-TrekOpen`,
`-TrekAppearance light|dark`, `-TrekTab`, `-TrekSheet`, `-TrekLink`, `-TrekPair`).

Output lands in `OUT/<suite>/` (gitignored `dist/` by default); copy keepers into
`ios/screenshots/` or `docs/assets/screenshots/` to commit them (the README uses
`mac/readme` and the iPhone demo shots, resized, in `docs/assets/screenshots/`).
