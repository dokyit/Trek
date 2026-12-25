---
name: verify-trek
description: Drive, debug, and verify Trek in a disposable mock-only profile. Use it to check any Trek change works before calling it done.
metadata:
  trek: verification
  cli: ./.agents/skills/verify-trek/scripts/trek-dev
---

# Verify Trek

Run the CLI from the checkout or worktree being verified. Its state is keyed to `git rev-parse --show-toplevel`, so it builds that checkout. JSON is the default output; add `--human` for readable text. On Windows the driver is `scripts/trek-dev.ps1` — run it with `pwsh` in place of `./scripts/trek-dev` (same subcommands and output).

The driver always launches with `TREK_SHOT_DIR`, a throwaway `TREK_DATA_DIR`, imports and notifications off, and `direct:mock` as the only agent; the app signs itself out of `gh` (an empty `GH_CONFIG_DIR` of its own, no GitHub token variables), so nothing it starts acts as the user on GitHub (`signed-out` checks it). Never replace those safeguards or point the driver at a normal Trek process: imported threads can resume real sessions.

Real agents, for recording only: `start --real-agents` launches the same isolated app with `TREK_REAL_AGENTS=1` in place of the mock, so it finds and runs the agents installed on this Mac (Claude Code, Codex, OpenCode, ACP agents, local model servers) and lists their models, and `start` and `status` say `real agents: on, turns will use your accounts`. Warning: every turn then runs on the owner's real logins and accounts, writes to those agents' own histories and costs what it costs; use it only when the owner asked for real agents on screen, and never for verification. The data folder stays throwaway, imports and notifications stay off and `gh` stays signed out; without the flag the driver strips `TREK_REAL_AGENTS` and `TREK_LIVE_AGENT` from what it passes on. `trek-dev.ps1` has no such flag and strips both too.

On a Mac the isolated app opens on an invisible display of its own, the [Trek Test Display](#test-display-macos): none of its windows is on the owner's screens, and nothing of theirs moves.

## Workflow

1. Read the relevant entry in the [Feature Map](references/features/README.md).
2. Check the machine, start the isolated app, and reach the feature.
3. Capture the result and inspect logs when behavior is wrong.
4. Run `check` before calling the change verified; stop or reset the profile afterward.

```sh
./.agents/skills/verify-trek/scripts/trek-dev preflight
./.agents/skills/verify-trek/scripts/trek-dev start
./.agents/skills/verify-trek/scripts/trek-dev status
./.agents/skills/verify-trek/scripts/trek-dev open settings:appearance
./.agents/skills/verify-trek/scripts/trek-dev project .
./.agents/skills/verify-trek/scripts/trek-dev send "Show a short streamed answer"
./.agents/skills/verify-trek/scripts/trek-dev control theme paper
./.agents/skills/verify-trek/scripts/trek-dev screenshot appearance --output /tmp/trek-appearance.png
./.agents/skills/verify-trek/scripts/trek-dev logs --lines 120 --grep error
./.agents/skills/verify-trek/scripts/trek-dev check
./.agents/skills/verify-trek/scripts/trek-dev stop
./.agents/skills/verify-trek/scripts/trek-dev reset --dry-run
./.agents/skills/verify-trek/scripts/trek-dev reset --yes
```

## Every feature at once

Each feature in `docs/parity/ledger.toml` says how to see it working here (`live`: these commands, ending in what must be on screen), or why an isolated run can't show it (`live_skip`). With the app started, `parity-live` runs them all, or the ones named, and writes a page of what passed:

```sh
cargo run -p trek-parity --bin parity-live -- --shot-dir <runtime_dir from status>/shot \
    [--feature dictation]... [--report docs/parity/live-<platform>.md]
```

It makes a small git project beside the command folder for steps to work in (`{project}` in a step; `{/}` is the path separator; `{repo-url}` is the checkout as a `file:` address, and `{web}` the Browser's hostile pages, `fixtures/hostile/*.html`, served on the loopback by `parity-live` for the run), and saves `live-<id>.png` for each feature. Commands written for it: `count <id>[*] <n>+` (n or more), `click <id>*` (the first element on screen whose id starts so, for a row whose index varies), `reveal <id>` (Settings scrolled until it's on screen; `reveal-in <scroller> <id>` for another), `pair-phone [name]|leave` (a stand-in iPhone paired over the real protocol, with a phone server on the loopback alone), and on Windows a real shell in the terminal when the app is started with `TREK_VERIFY_SHELL=1` (no profile, never a command). Checks that ask the system rather than the window: `tray off|on|<state>` (the tray or menu bar icon, as the system has it on screen), `programs <name> <n>` then `programs-ended` (a program under Trek, as `mock:hold` leaves one running through Trek's own executor, gone after Stop), `console-windows mark|new <n>` and `banners mark|new <n>` (Windows: the notification center's own list, the new ones taken away again), `second-launch <link>` (Windows: Trek started again hands it over and exits), `native` and `self-contained`, and `browser crash` (the page's own process ended) with `browser expect crashed|failed[:<address>]|loaded|why:<word>` (`why`: a word in the reason Trek's error page gives); the Browser's security checks add `asked:`, `nowhere:`, `text-lacks:`, `picking`, `heard:` and `picked:` (browser.md). Also `renders mark` then `renders <view> <n>+|<n>-|<=<view>` (how often views drew, as the render tests count; `motion on` first where the system has animations off), `within <id>[*] <id>` (drawn inside another), and on Windows `banner-permission off|restore` (Trek's switch in Windows' notification settings, put back as it was) `file-app <ext> on|off` (a default app of the check's own, which copies what it's given into the data folder) and `cloud-file <abs-path> <text>` (a file that lives only in the cloud, as OneDrive's online-only ones: a placeholder whose data a sync provider of the check's own hands over when Windows asks, after a moment; `cloud-file fetched <n>`, `away` as OneDrive not running, `off`), with `editor has <text>` and `editor note <text>` (the file in front shows it; the preview in front says it). On a Mac, `photos open|shown <0|1>|close`: the system's Photos picker as the + menu opens it, a sheet on Trek's window (as AppKit has it), closed as its Cancel does. On both, `bonjour on|found|off`: the phone server announced on the local network through the system's own responder, under a name of the check's own (`Trek live check`, never the computer's), and found as a phone finds it (resolved through the system's DNS-SD: the server's port, this Trek's id). A check that counts an element below the fold fails: reveal it first; a row's id often carries an index (`tool-group#2`), so count it as `tool-group*`.

`start --release` builds with Cargo's release profile instead (into the same controlled target folder, under `release/`, with the `.dSYM` beside it): for what only a release build does, such as Sentry's crash reports (`TREK_SENTRY_DEV=1`, `TREK_SENTRY_TEST=panic|abort`; docs/RELEASING.md, "Sentry").

Use `--help` after any command for its routes, arguments, dry-run behavior, and examples. `control` takes several commands in one batch with `//` between them (`control hover "user-msg#0" // click "rewind-user#0"`): the pointer `hover` leaves over a row is still there for the click on its hover-only button, which separate `control` calls lose. A control drawn more than once (each pane of a split has a composer of its own, so two `open-terminal`, two `model-pill`) is refused by its bare id, with the paths of all of them; name the one inside another element with `in`: `control click open-terminal in split-pane-right`, `control hover model-pill in split-pane-left` (any id on its path will do, `click`, `rclick` and `hover` alike, and `click tool-group* in split-pane-left` too). `check --quick` is for iteration only (no Rust tests). `check` parses shell scripts and runs `bin/agent-cli --selftest`, tests the crates this branch changed against `origin/main` (what's not committed too) and every crate depending on them, builds the `shots` feature, then launches isolated Trek and captures Basecamp and General Settings. Its `tests` field says which crates and why (`check --dry-run` says it without building). CI's own rule decides (`script/ci-plan.py`), so a change to the workspace's `Cargo.toml` or `Cargo.lock`, `vendor/`, a `build.rs`, `.github/` or the like tests every crate, as does a checkout with nothing changed; `check --all` always does. CI runs the whole suite on `main`, so `--all` is rarely worth this Mac's build slot. Windows' `trek-dev.ps1 check` still tests everything.

## Test display (macOS)

`start` sets `TREK_TEST_DISPLAY=1`: before it opens a window, the app makes a virtual display named "Trek Test Display" (`crates/trek-app/src/test_display.rs`, `shots` builds only) and every window of the run opens there: the main window, thread windows and the background-use picture, with sheets and popovers going where their window is. Nobody sees that display. macOS still counts a window on it as visible, so it draws it at the display's rate (a streaming thread: 55 frames a second with no help, none at all behind the owner's windows), and its real pixels can be captured without showing it to anyone.

```sh
./.agents/skills/verify-trek/scripts/trek-dev preflight                          # test_display.api: can this macOS make one
./.agents/skills/verify-trek/scripts/trek-dev status                             # test_display: id, size, bounds, where it sits
./.agents/skills/verify-trek/scripts/trek-dev windows                            # each window's id, frame and display; all_on_test_display
./.agents/skills/verify-trek/scripts/trek-dev screenshot glass --real            # the main window as macOS composites it
./.agents/skills/verify-trek/scripts/trek-dev screenshot glass --real --display  # the whole test display, every window on it
./.agents/skills/verify-trek/scripts/trek-dev start --no-test-display            # as before: on the owner's screen, behind their windows
```

- **Size.** 2x, like a Retina screen, so screenshots are as sharp as before: 1920x1200 points for the default window, larger for a larger `--size` (up to 3840x2160). A window larger than the owner's own screen now fits (`--size 2000x1300`).
- **Which screenshot.** `screenshot` is still Trek's own offscreen render: no permission, no native views, and glass over a stand-in. `screenshot --real` is `screencapture` of the window's rectangle on the test display: real Liquid Glass and vibrancy over that display's wallpaper, web views and other native views included, at the same pixel size. It uses the Screen Recording permission of the app the terminal runs in (the test binary asks for none), and macOS shows its capture indicator in the menu bar for a moment, as for any `screencapture`. `--display` takes the whole test display, for a sheet, a second window or the background-use picture.
- **Where it sits.** Diagonally off one corner of the desktop (bottom-left unless that's a hot corner), touching it at that one point, so a pointer can't wander onto it along an edge. macOS puts every new display beside the main one first: for the first third of a second of a `start` it is there, along the right edge, before it's at its corner. It's placed for the app only: the owner's displays keep their arrangement, mode and main display, nothing is mirrored, and Trek saves nothing to their display settings. It goes when the app exits, crashes or is killed; on `stop` the windows close first (`stop` reports `test_display.gone`).
- **Several at once.** Each checkout's app has its own display, in the first free slot: "Trek Test Display", "Trek Test Display 2", up to eight. A later one hangs off the far corner of an earlier one, off the real desktop altogether. When the earlier app quits, macOS puts the later display back beside the main one and the later app moves it to a corner within a quarter of a second.
- **Opting out.** `start --no-test-display`, or `TREK_TEST_DISPLAY=0` in the environment. If the display can't be made (`status` says why under `test_display.why`), the run carries on the old way by itself. `TREK_FORCE_ACTIVE` stays set either way: it's what keeps a window drawn when there is no display, and when one of the app's own windows covers another (a thread window opened behind the main one).
- **With "Displays have separate Spaces" off** (`preflight` says so), the test window should be in whatever Space was showing when it opened, and stop being drawn when the owner switches away. That hasn't been tried: the Mac this was built on has it on.
- Never place a display "for the session" or permanently (`kCGConfigureForSession`, `kCGConfigurePermanently`): macOS 27 writes both to `/Library/Preferences/com.apple.windowserver.displays.plist`.
- Windows has no test display and needs none; `trek-dev.ps1` refuses `--real`.

To check the display itself: `start`, then `windows` must say `all_on_test_display: true` and the main window `drawn: true`; `status` must show `test_display.live: true` and a `sits` that names one corner; `stop` must say `test_display.gone: true`. To see that nothing of the owner's moved, compare `CGGetActiveDisplayList` bounds and every window's bounds from `CGWindowListCopyWindowInfo` (all of them, other Spaces included) before `start`, while it runs, and after `stop`; the pointer's own window, at the topmost layer, follows the mouse.

## Development environment

Trek development runs on macOS 13+ (Apple silicon or Intel), Windows 11 (`scripts/trek-dev.ps1`) or Linux (CONTRIBUTING.md lists each toolchain). macOS needs stable Rust, full Xcode, and Xcode's Metal Toolchain. On Xcode 26+, install a missing Metal compiler once with:

```sh
xcodebuild -downloadComponent MetalToolchain
```

A fresh checkout needs no secrets, database seed, test account, or vendor-agent login for verification. Cargo fetches Rust dependencies. The CLI writes its disposable settings, SQLite data, logs, command files, and screenshots beneath the macOS temp directory shown by `status`; it never uses `~/Library/Application Support/dev.trek.Trek` or the Keychain.

For ordinary manual development, `cargo run -p trek-app` uses the normal profile and may discover real agents and imports. Do not use that mode for automated verification.

