# Trek for iPhone and iPad

The companion app for Trek on the Mac: see every thread and its status, read transcripts, answer
approvals, questions and plans, steer or queue follow-ups, stop a turn and start new threads while
the agents keep running on your Mac. Design and wire protocol: [`docs/MOBILE.md`](../docs/MOBILE.md).

SwiftUI, iOS 26 (Liquid Glass), bundle id `dev.trek.TrekMobile`, one set of third-party packages: MLX (`mlx-swift-lm`) and `swift-transformers`, for models that run on the device (docs/PHONE_STANDALONE.md, "Models that run on the phone").
iPhone and iPad: in regular width (an iPad) one sidebar, as on the Mac, holds the threads with
Basecamp, Notes, Search and Settings, and what's picked opens beside it; compact width (an iPhone,
or a narrow iPad window) is the tabs, the list and a pushed screen. App Store readiness, review notes and metadata:
[`docs/APP_STORE.md`](docs/APP_STORE.md).

## Build and run

Needs Xcode 26 or later (built with Xcode 27).

```sh
open ios/Trek.xcodeproj            # then Run on an iPhone simulator
```

or from the command line:

```sh
cd ios
xcodebuild -project Trek.xcodeproj -scheme Trek \
  -destination 'platform=iOS Simulator,name=iPhone 18 Pro' -derivedDataPath /tmp/trek-ios-dd build
xcrun simctl boot "iPhone 18 Pro"; open -a Simulator
xcrun simctl install booted /tmp/trek-ios-dd/Build/Products/Debug-iphonesimulator/Trek.app
xcrun simctl launch booted dev.trek.TrekMobile -TrekDemo YES
```

The project uses a file-system-synchronized group: new files under `ios/Trek/` are part of the
target without touching `project.pbxproj` (and files under `ios/TrekTests/` are the unit tests':
`xcodebuild … test` with the same destination). CI runs them on every change to the app or its
protocol (docs/CI.md, "What a run tests"); `scripts/ci-test.sh build|test <simulator udid> <derived data>`
is what it runs, and lists the tests that failed by name at the end. For a device build, set your team in Signing &
Capabilities.

### Version and build

The app's version (`CFBundleShortVersionString`, what Settings › About and TestFlight show) is
the newest Trek release the checkout contains, as `x.y.z`: `scripts/app-version.sh` works it out
and the target's "Trek release version" phase stamps it, as `testflight.sh` does for the Live
Activity. Cargo.toml keeps the last stable version while `main` moves on, and a beta's tag
(`v0.4.79-beta.2`) sits on a release commit of its own whose parent is `main`'s head; so a tag
counts when it or its parent is in `HEAD`'s history, and a pre-release's suffix is dropped (App
Store Connect takes numbers only). A build of a beta's tag, or of `main` after it, is `0.4.79`; of
`main` after a stable `0.4.78` with no beta since, `0.4.78`; never older than Cargo.toml's. The
build (`CFBundleVersion`) is the number of commits, or for `testflight.sh` the date and time.
`TREK_APP_VERSION=x.y.z` overrides it, for an App Store version
ahead of the desktop's releases (`TREK_APP_VERSION=0.4.81 scripts/testflight.sh`).
`zsh scripts/tests/app-version.sh` tests each case.

## Trek Driver

`ios/TrekDriver` is a small XCUITest (generated with `xcodegen` from its `project.yml`) that the
Mac's iPhone tool taps, swipes and types through over the USB cable while the phone is unlocked.
`scripts/install-device.sh` builds it into the installed `Trek.app` (`scripts/build-driver.sh`:
a free Apple ID installs only three apps on a phone, so it isn't an app of its own) and leaves the
`.xctestrun` Trek starts it with in `~/Library/Application Support/dev.trek.phone-update/driver`.
Its HTTP parsing tests run on a simulator: `xcodebuild test -project TrekDriver/TrekDriver.xcodeproj
-scheme TrekDriver -destination 'platform=iOS Simulator,name=iPhone 17'`.

Version 3 also pushes the screen (`GET /stream`, an MJPEG answer the Mac's iPhone tool shows as it
arrives: `Driver/Stream.swift`, `Driver/Capture.swift`) and lists what's on it for agents (`GET
/elements`: `Driver/Elements.swift`). Both run in a simulator too, where the driver serves on the
Mac's loopback: start it with `TEST_RUNNER_TREK_DRIVER=1 TEST_RUNNER_TREK_DRIVER_TOKEN=<token>
xcodebuild test … -only-testing:TrekDriver/Drive` and reach it with curl, `cargo run -p trek-phone
--example driver_bench` (frames a second, input to picture) or trek-mcp's
`a_simulators_driver_reads_and_taps_by_ref` test. The wire formats and the measurements are in
`.agents/skills/verify-trek/references/features/iphone-tool.md`.

## Live Activity

`ios/TrekActivity` is a WidgetKit extension that draws the thread at work and what waits on you, on
the Lock Screen and in the Dynamic Island, with Allow and Deny for an approval (`TurnActivities` keeps
it up to date; `ios/TrekShared` is compiled into both). It has no push: while iOS has the app stopped
the card can't change, and past its stale date it says when it last heard from the Mac.

With several threads at work it's a row each, up to three (what needs you first, in ember), with
its name, what it's at (the hiker's trail word where the Mac only says "Thinking"), its agent and
its own clock, then "+N more". The compact island shows the count; the expanded one the rows under
"5 threads · 1 needs you". The state stays under ActivityKit's 4 KB (`TurnActivityPick.fitted`).
Debug builds: `-TrekActivitySample threads1|threads2|threads3|threads3ask|threads5` on the Lock
Screen, and the same names for `-TrekActivityState` in the gallery (`-TrekGallery YES
-TrekGalleryPage activity`).

An extension needs an app id and a profile of its own, and a free Apple ID counts it as one of its
three apps. So the `Trek` scheme doesn't depend on it: `scripts/embed-activity.sh` builds it and adds
it to a built `Trek.app`, and `install-device.sh` and `phone-update.sh` install without it if it won't
build or the phone refuses (`ACTIVITY=0` leaves it out). In a simulator:

```sh
sh ios/scripts/embed-activity.sh /tmp/trek-ios-dd/Build/Products/Debug-iphonesimulator/Trek.app /tmp/trek-ios-dd \
  -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO
```

`-TrekDemoAsk YES` makes the demo Mac ask for something harmless, for Allow and Deny;
`-TrekDemoCutShort YES` (`waiting`, `failed`, `failing`) gives it a turn cut off when Trek closed, on
`t-worktree`.

## Demo mode

Tap **Explore the demo** on the pairing screen (or launch with `-TrekDemo YES`). `MockHost` plays a
Mac with 14 realistic threads across five projects and five agents: pending approval, question,
plan and secret, a failed build, threads that keep working, and replies to whatever you send. It answers the
same protocol messages a Mac does, so everything in the app works without one. Like a Mac, it
leaves a thread unread when its turn ends, and the app says it's seen while you're reading it.
What you type and don't send is kept per thread, across launches too (`Application
Support/drafts.json`), in the demo as with a Mac.

Launch arguments for screenshots: `-TrekOpen <thread id>` (e.g. `t-flaky`, `t-inbox`,
`t-ratelimit`, `t-settings`; `t-background` is done with its turn while its dev server still runs,
with `-TrekSheet background-output` its output open from the strip; `t-markdown` is an answer
written as agents write on the Mac: the recap under its rule, a loose numbered list starting at 3
with nested bullets and a code block in an item, a task list, a quote over three lines, a
four-backtick fence holding a three-backtick one, a picture on the line after text, a
`trek://thread/…` link to `t-parity` and a notice with bold marks), `-TrekTab basecamp|usage|notes|settings|appearance|search`
(and the pages under Settings › This iPhone: `models|chatgpt|local-models|providers|server`, with
`-TrekHub "<words>"` a search of Hugging Face, `-TrekDeviceMemory <GB>` another device's memory), `-TrekSheet new` (or `model`, with
`-TrekOpen`: the model picker; `side`: the thread's side chat, e.g. `-TrekOpen t-tailscale` which
has one from earlier, or `-TrekOpen t-worktree -TrekSideAsk "What does the job prune?"` to ask
one as `/side …` does; `image`: a message's first picture full screen, e.g. `-TrekOpen t-offline`),
`t-weather` (its agent asks for a secret, under an invented name; with `-TrekDemoWithout secret_answer` its
Mac is too old to take one from here, and with `-TrekDemoPC YES` the one on the demo PC is over an unencrypted link),
`t-huts` (a connection asks before it sends a mail; `-TrekDemoServerAsk always|form|off` for choices it keeps,
a general form, or a Mac that takes no "always" from a phone), `-TrekDemoSubAsk risky|question|plan|secret` (what the sub-agent of `t-profile` asks, pinned in its
parent's thread: an approval unless said), `-TrekAppearance light|dark`, `-TrekTextSize small|large|xxLarge`,
`-TrekDemoOldMac YES` (the demo Mac is one from before rows carried `busy_in_background` and left
out a chat folder's branch: `t-chat`, `t-waiting`; `t-quiz` asks five questions at once),
`-TrekDemoPC YES` (a second demo machine, a Windows PC),
`-TrekDemoComputer YES` (debug builds: the demo Mac beside this device outside the demo, so what needs
Trek Plus still does; with `-TrekPlus free|annual`),
the notices in the message box (`-TrekOpen t-tailscale`: a failing pull request, and with `-TrekSheet diff`
its files, one ticked viewed; `t-limit`: Continue on Work; `t-worktree`: the Compact chip;
`-TrekOpen t-release -TrekDemoSwitch YES`: a switch held for the next message, with
`-TrekSheet switch-preview` what goes with it; `-TrekOpen t-flaky -TrekSheet always-allow`: an
approval's Always allow; `-TrekTab settings -TrekSheet rules`: the permission rules), `-TrekDemoRelease newer` (the update card),
`-TrekDemoPC YES -TrekDemoOffline demo-pc` (debug builds: that machine can't be reached, its banner over the threads;
with `-TrekDemoSilent YES` it hasn't answered since the app started, with `-TrekDemoAsleep YES` it went to
sleep on battery and Windows pauses Trek there),
`-TrekDemoConnection identity|refused|connecting|local-network|offline` (debug builds: the demo Mac's own banner),
`-TrekCanvas 1376x1032` (debug builds: an iPad laid out on its side, scaled to fit; the simulator can't be turned from a script), `-TrekNarrow YES` (debug builds: the window in compact width, as a narrow Split View), `-TrekSidebar hidden` (debug builds: an iPad's sidebar starts hidden),
`-TrekDemoNoAnswer <thread id>` (debug builds, with `-TrekOpen` of the same thread: the demo Mac doesn't send that
thread's transcript the first time it's asked, so after the 20 s a reply may take the thread says "Couldn't load
this thread"; Try again gets it),
`-TrekDemoEmpty none|quiet` (a Mac with no threads and no notes, or with everything settled),
`-TrekGallery YES` (debug builds: chips, tables, status pills, the hiker and the effort picker on
one page), `-TrekSheet sharing` (the question asked before the first message goes to an agent, for
`-TrekOpen`'s thread's agent; the demo never asks by itself), `-TrekExpand YES` (open all tool groups), `-TrekReset YES` (forget
the paired Mac), `-TrekLink '<trek://pair… link>'` (open the pairing confirmation for it).
`ios/scripts/chatgpt-standin.py` stands in for OpenAI's sign-in and Responses API, and for a model
server of the user's own, so ChatGPT and "Add your own server" can be driven with no account and
nobody's usage (its header has the three commands; debug builds take `-TrekChatGPTServer`).
`ios/scripts/providers-standin.py` does the same for the other services signed in to or used with a
plan's key (`-TrekProviderServer`), limits and usage included. `-TrekTab subscriptions` opens Add a
subscription; with `-TrekDemoComputer YES` a pretend computer is paired beside the phone, and
`-TrekDemoWithout agent_sign_in` makes it an older Trek. Build
signed (the default), or the Simulator's Keychain refuses the sign-in.

`ios/scripts/screenshots.sh` rebuilds and captures the demo set in `ios/screenshots/`;
`ios/scripts/live-screenshots.sh '<pairing URL>'` pairs with a running demo host (debug-only
`-TrekPair`) and captures the live threads list and the "Encrypted · pinned" settings.

Measuring the transcript's scrolling: `-TrekBigThread 5000` adds a long thread (`t-big`), as uneven
as a real one with `-TrekBigRich YES`; `-TrekFixture <path>` serves a real thread's items as
`t-fixture` (exported read-only by `ios/scripts/export-thread.py`; a relative path is in the app's
own folder); `-TrekDemoStream YES` writes long answers into the opened thread, one after another
(`ios/scripts/stream-run.sh` measures the list while it does, through Trek Driver);
`-TrekScrollProbe YES` logs each frame to `Library/Caches/scroll-probe.tsv`, and
`-TrekAutoScroll <n>` (debug builds) scrolls up by itself, for an iPhone where swipes can't be
scripted. `ios/scripts/scroll-run.sh` swipes up a simulator with AXe, recording it, and
`ios/scripts/scroll-probe.py` reads the probe for jumps and blank frames.

## Against a real server

To try the app without a running Trek, use the fake host from `crates/trek-remote`. It serves
`wss://` with a self-signed certificate (kept beside its devices file, so the fingerprint survives
restarts) and prints the fingerprint and a pairing URL for the simulator:

```sh
cargo run -p trek-remote --example demo_host        # listens on 0.0.0.0:7420, code K7Q2-9XMV
#   Simulator     trek://pair?host=127.0.0.1:7420&code=K7Q2-9XMV&name=…&hid=…&fp=<64 hex>
#   TLS           wss://, fingerprint B138-0087-… (<64 hex>)
xcrun simctl openurl booted '<the Simulator URL it printed>'
```

The app asks **"Pair with Trek Demo Mac?"** with the short fingerprint first; links never pair on
their own. Or tap **Enter address and code** and type `127.0.0.1:7420`, `K7Q2-9XMV` and the short
fingerprint it printed (16 characters). On a phone, use the Mac's LAN IP, tailnet
IP or MagicDNS (`*.ts.net`) name. The device token and the full certificate fingerprint are kept in the Keychain, so the app
reconnects on its own, pinned, after that (Settings › Unpair to forget it).

How the pinning works, and what happens when the certificate changes or a Mac has none:
[`docs/MOBILE.md` › TLS and pinning](../docs/MOBILE.md#tls-and-pinning-phone-side). To try those
paths:

- **Wrong fingerprint:** change a character of `fp` in the URL. Pairing fails with "That Mac's
  fingerprint is …, not …" and the host logs only a failed TLS handshake (the code isn't sent).
- **Identity changed:** pair, stop the host, move `identity.der`/`identity.key` out of the devices
  file's folder, start it again and relaunch the app: "This Mac's identity changed" and no
  reconnects until you pair again.
- **Unencrypted Mac:** `TREK_REMOTE_PLAIN=1 cargo run -p trek-remote --example demo_host` prints a
  URL without `fp`; the app shows the "Unencrypted connection" warning and pairs over `ws://` only
  if you choose to. Settings then says **Unencrypted** with an open lock instead of **Encrypted · pinned**.
- **Allow for session:** needs Face ID or the passcode. In the simulator, enrol Face ID with
  Features › Face ID › Enrolled (or `xcrun simctl spawn booted notifyutil -s
  com.apple.BiometricKit.enrollmentChanged 1 && xcrun simctl spawn booted notifyutil -p
  com.apple.BiometricKit.enrollmentChanged`), then answer the prompt with `notifyutil -p
  com.apple.BiometricKit_Sim.pearl.match` (or `.nomatch`).

## Privacy and the App Store

- **Before the first message** (`Model/Sharing.swift`, `Views/SharingSheet.swift`): what's typed,
  dictated or attached goes to the paired computer and on to the thread's agent, usually a cloud AI
  service. The phone says so and asks first (App Store guideline 5.1.2(i)): Allow, or Not now, which
  sends nothing and leaves the draft. It asks once, naming the provider when the agent's key says
  which (Anthropic for Claude Code, OpenAI for Codex, …; "runs on that computer" for Ollama, LM
  Studio and llama.cpp; general words otherwise), and again the first time a thread's agent is a
  provider it hasn't named. The yes is kept in UserDefaults with `SharingConsent.currentVersion`:
  raise that when the sheet's words change in substance and everyone is asked again. Settings ›
  Privacy and feedback shows the choice and withdraws it. `AppModel.request` holds every message
  that carries the user's words (`ClientMessage.sharedWith`), so a new way to send is covered
  unless it bypasses `request`. The demo's Mac runs in the app and is never asked about.
- **Privacy manifest:** `Trek/PrivacyInfo.xcprivacy` (in the synchronized group, so it's copied
  into `Trek.app`). No tracking. Required-reason APIs: UserDefaults (`CA92.1`) and file timestamps
  of the app's own cache files (`C617.1`), free storage for downloaded models (`85F4.1`,
  `E174.1`) and time since start for the characters' timers (`35F9.1`); nothing reads the active
  keyboards. Collected data: the feedback form alone (message, optional email, versions), to
  PostHog. A new use of a required-reason API needs its reason there, checked against
  [Apple's list](https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api).
  The size of a file the user picked to send is read too (`3B52.1`). The TrekActivity extension
  uses none of those APIs and sends nothing; its own manifest (`TrekActivity/PrivacyInfo.xcprivacy`)
  says so, as App Store Connect expects of every bundle.
- **Privacy policy:** Settings and the sheet link to <https://trekdesktop.com/privacy/>.
- **Export compliance:** `ITSAppUsesNonExemptEncryption` is false in `Trek-Info.plist`: the app's
  only encryption is the system's (TLS, the Keychain); CryptoKit is used for SHA-256 hashes alone.
- **A store build has no update-from-the-Mac flow.** "Update now", its card and the "your Mac will
  install it" lines are for builds a Mac signs and installs (below). `AppStore.xcconfig` sets the
  `TREK_APP_STORE` compilation condition, which compiles the request out and makes
  `Distribution.channel` `.store`, so nothing of the flow is offered or heard;
  `scripts/testflight.sh` builds with it (by hand: `xcodebuild archive … -xcconfig
  AppStore.xcconfig`). As a backstop, a build on a phone with no `embedded.mobileprovision` in it
  (the store strips it) counts as a store build even without the flag. Development and simulator
  builds are unchanged.
- **Trek Driver is never part of a store archive.** It's a UI-test bundle in a project of its own,
  which `install-device.sh` builds into the installed development app; archive the `Trek` scheme
  alone (as `testflight.sh` does), and don't run `build-driver.sh` on an app that goes to the store.

## Layout

```
Trek/App        TrekApp, RootView, tabs, an iPhone's round "New thread" button, the pairing-link sheet, launch arguments
Trek/Model      Protocol.swift (wire types, mirrors trek-remote/src/protocol.rs), AppModel (state + actions,
                paired Mac in the Keychain), CommandRisk (destructive-command warnings), DeviceOwner (Face ID)
Trek/Net        TrekClient: URLSessionWebSocketTask over pinned TLS (PinningDelegate), pair/hello,
                reconnect with backoff, pings; PairingLink
Trek/Demo       MockHost: the in-process demo Mac
Trek/Design     Trek palette (the Mac's trek.json and palette.rs), Inter, JetBrains Mono NL and Spectral
                (Resources/Fonts, OFL), status colours, project hues, file-type chips, agent logos; the
                Mac's Trek themes drawn natively, or the paired Mac's own (Looks.swift: Console, Journal,
                Alpenglow, "Match your Mac"), and its background art with the contrast scrim
                (Backgrounds.swift; Backgrounds.xcassets, cut to phone shape by scripts/backgrounds.py,
                with the whole piece for an iPad)
Trek/Assets     App icons: Night (with iOS 18 dark and tinted variants), Paper and Glass, rendered from
                assets/brand/trek-icon-*-ios.svg by scripts/app-icons.sh
                Assets.xcassets/Lucide: the Mac's icons as symbols (places, statuses, tools, Git, …), made
                by scripts/lucide-symbols.swift; `TrekSymbol` says what each stands for, and
                crates/trek-assets/tests/phone_symbols.rs fails when the Mac's have changed since
                Sharing (the yes asked for before a message goes to an agent), Distribution (store or
                development build, in AppSigning.swift)
Trek/Views      Threads, Thread (transcript grouping, tool rows, request cards, composer, the side
                chat's sheet, a picture's long-press menu), New thread sheet, Pairing (QR scanner,
                typed pairing, confirmation sheet), Settings, Search
```

## Scanning, notifications and approvals

- **Scanning a pairing code** (VisionKit) works on a device only. In the simulator open the pairing
  link, or type the address, the code and the short fingerprint.
- **Notifications** come from the Mac through the user's own iCloud in App Store builds
  (`TrekCloud/CloudNotes.swift`, the `TrekNotify` extension, `docs/APP_STORE.md` › "iCloud"), or
  through ntfy.
- **Allow for session** asks for Face ID or the passcode first, and is offered only where the Mac's
  Settings › Phone & Machines allows it.
- **Pairing:** scan the code when you can, since it carries the whole fingerprint. When you type it,
  compare every character with the Mac's screen. See
  [`docs/MOBILE.md`](../docs/MOBILE.md#tls-and-pinning-phone-side).

## On your iPhone

- **TestFlight, the way to install:** Trek goes to your iPhone and iPad through TestFlight
  internal testing. `ios/scripts/testflight.sh` uploads a build, and only from a commit that contains
  origin/main with nothing uncommitted (it refuses otherwise, so a newer build never drops a merged
  feature; `TREK_ALLOW_BEHIND_MAIN=1` overrides). Once Apple has processed it
  (about 5 to 15 minutes), the TestFlight app installs it, updates it by itself, and nothing
  lapses after 7 days. Set up once in App Store Connect: in the app's TestFlight tab, make an
  internal group (for example "Trek team") with automatic distribution on and yourself in it, then
  accept the invite in the TestFlight app. Internal builds need no Beta App Review and stay
  installable for 90 days. Each new build arrives as TestFlight's own update.
  A TestFlight build is a store build (`TREK_APP_STORE`, `Distribution.channel == .store`): it has
  no "Trek <version> is available" prompt and doesn't ask the Mac to install it, and the Mac's
  updater leaves it alone (below).
- **Development builds, over USB or Wi-Fi:** for working on the app itself.
  `ios/scripts/install-device.sh` builds with a Personal Team and
  installs on the plugged-in iPhone (or one on the same Wi-Fi, once Xcode has paired it). It runs
  for 7 days from when Xcode made its provisioning profile; installing again with the same profile
  doesn't extend that, so the script sets a profile with 2 days or less left aside first and Xcode
  makes a fresh one (`FRESH=1 ios/scripts/install-device.sh` does that whatever is left: the way
  to renew the 7 days early; `LAUNCH=0` installs without opening Trek on the phone). It replaces a
  TestFlight install. Reinstall from TestFlight to go back.
- **Kept up to date by the Mac:** `ios/scripts/install-phone-update.sh` installs a LaunchAgent
  that runs `ios/scripts/phone-update.sh` every 30 minutes: when the iPhone is in reach and Trek on
  the Mac is newer than the app, or the signing has 2 days or less left, it builds the app at the
  Mac's version tag (in a worktree of its own) and installs it, without opening it. It waits while
  a build runs and while Trek is open on the iPhone. Log: `~/Library/Logs/trek-phone-update.log`;
  pause: `touch "~/Library/Application Support/dev.trek.phone-update/off"`; remove:
  `install-phone-update.sh --uninstall`. The same run keeps the Mac's own Trek current while it's
  closed (`trek-mcp mac-update`, Trek's own updater: the release checked against the key Trek
  ships, then swapped into /Applications; while Trek is open it's left to Trek, which installs on
  quit), so the iPhone follows a release even on a day Trek stayed closed. When Trek on the iPhone
  came from TestFlight or the App Store (devicectl reports `builtByDeveloper` false), it leaves the
  iPhone alone: installing would put a 7-day development build over it. So with TestFlight, the
  agent only keeps the Mac current. A file named `store` in its folder says the same for a phone
  devicectl can't read.
- **Update now:** when the Mac has a newer Trek (or has found a newer release), the iPhone shows
  "Trek <version> is available" with Update now and Later (Later hides it until the next launch or
  for a day). Update now asks the Mac to run the same build and install at once
  (`phone-update.sh --asked`), with its progress on the phone; the install closes Trek there and
  the Mac opens it again. Settings › Phone & Machines on the Mac shows the iPhone's version, how
  the last update went and an "Update phone now" button, where this updater is in use (its
  LaunchAgent is there, or it put a build on an iPhone); elsewhere it links to the App Store.
- **Installing without Xcode:** building still needs Xcode (the iOS SDK, and its free signing),
  but putting the built app on the phone doesn't. Both scripts install with
  `trek-mcp phone-device install` when they find a trek-mcp that has it
  (`ios/scripts/trek-mcp-path.sh`: the installed Trek, then this repo's builds): the app goes over
  usbmuxd as Finder's installs do, and `devicectl` is only the fallback (and still what reaches a
  phone paired over Wi-Fi only). `trek-mcp phone-device` also lists apps, copies files to and from
  the phone, and switches AssistiveTouch; Trek's iPhone tool uses the same path for agents.
- **Uploading to TestFlight and the App Store:** `ios/scripts/testflight.sh`
  archives the app with its Live Activity, signs it with the team's Apple Distribution certificate
  and App Store profiles (`scripts/asc-profiles.mjs`), and uploads it with Trek's App Store Connect
  API key (its defaults; `TEAM`, `TREK_ASC_KEY_ID`, `TREK_ASC_ISSUER_ID`, `TREK_ASC_KEY_PATH`
  override them); `UPLOAD=0` signs an `.ipa` without uploading. The one-time steps on the web (agreements,
  bundle ids, the app record, the key) are the account holder's; what the store build needs is in
  [`docs/APP_STORE.md`](docs/APP_STORE.md).
  `ios/scripts/appstore-screenshots.sh` captures the store screenshots (iPhone 6.9", iPad 13")
  from the demo into `ios/screenshots/appstore/`.