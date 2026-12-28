# Trek for Android

A native Android app (Kotlin, Jetpack Compose) for Trek: pair with Trek on a computer, see what needs
you, answer it, and keep threads going while the agents run on the computer. It speaks the same
protocol as Trek on iPhone (docs/MOBILE.md) and trusts the computer the same way: TLS pinned to the
certificate fingerprint in the pairing code.

Debug builds only.

## Build and run

Needs JDK 17 or later and the Android SDK (platform 35, build tools 35).

```sh
cd android
echo "sdk.dir=$ANDROID_HOME" > local.properties   # once, if ANDROID_HOME isn't set for Gradle
./gradlew testDebugUnitTest                         # unit tests
./gradlew recordRoborazziDebug                      # the same, and pictures of every screen
./gradlew assembleDebug                             # app/build/outputs/apk/debug/app-debug.apk
```

On a shared Mac, run Gradle under the build lock: `lockf -k /tmp/trek-gradle.lock ./gradlew …`.

Install the APK on an emulator or a phone (`adb install -r app/build/outputs/apk/debug/app-debug.apk`).
The debug app's id is `dev.trek.mobile.debug`.

## Pairing

On the computer: Trek › Settings › Phone & Machines › Show pairing code › Trek on iPhone. The same
`trek://pair` code pairs this app. Scan it with Scan the code inside Trek, not with the phone's camera
app (another app could answer a `trek://` link), or type the address, the code and the short
fingerprint. Nothing is sent until you confirm the fingerprint.

To try it without your own Trek, run the isolated Trek of the verify-trek skill and start its phone
server (`.agents/skills/verify-trek/references/features/phone-companion.md`). From the Android
emulator, the computer is also reachable at `10.0.2.2`.

## Layout

| Folder | What |
|---|---|
| `net/` | Fingerprints and pins, the pairing link, the pinned TLS client, the connection (dial every address, `pair`/`hello`, heartbeat) |
| `proto/` | Protocol v1 messages, read leniently: unknown fields and types are ignored, a list element that doesn't decode is left out |
| `store/` | Pairings and the device id, sealed with an Android Keystore key, left out of backups |
| `model/` | The app's state: every paired computer's threads, merged |
| `ui/` | Compose screens and Trek's colours (docs/COLOUR.md) |
| `demo/` | The demo: a pretend computer with made-up threads, answering as the real one does (`HostLink`) |

Use the iPhone app (`ios/Trek`) as the reference for screen layouts and behaviour.

## Shared parts

Use these rather than drawing your own, so every screen matches.

| iPhone (`ios/Trek/Design`) | Android (`ui/`) |
|---|---|
| `Theme.swift`: colours, type | `theme/Theme.kt`: `Trek.colors`, `TrekType` (Inter, JetBrains Mono) |
| `ScreenChrome.swift`: bars, fades, titles | `Chrome.kt`: `TopGround`, `LargeTitle`, `PushedScreen`; `BottomBars.kt`: `BottomFade` |
| The tab bar and its accessory | `BottomBars.kt`: `TabBar`, `NewThreadPill` |
| Glass, buttons | `Components.kt`: `Modifier.glass`, `pressable`, `EmberButton`, `InkButton`, `QuietButton`, `GlassCircle` |
| Inset-grouped sections and rows | `Components.kt`: `GroupSection`, `IconRow`, `Hairline`, `Card`, `SectionLabel` |
| `AgentGlyph`, `ProjectBadge`, `BeaconDot`, `DiffStat` | `Components.kt`: `AgentLogo`, `ProjectBadge`, `StatusDot`, `DiffStat` |
| `FileChip`, `FileBadge`, `FolderIcon`, `FileTint` | `Steps.kt`: `FileChip`; `FileIcons.kt`: `FileBadge`, `FolderIcon`, `FileTint` |
| Toasts, haptics | `Toasts.kt`: `Toasts`; `Chrome.kt`: `Haptics` |

Trek's own symbols (a place, a status, an agent's tool, a Git step) are `TrekSymbol`'s (`ui/Symbols.kt`),
by the same names as the iPhone's: the desktop app's Lucide icons, made into `res/drawable/lucide_*.xml`
by `tools/trek-symbols.py`. What the phone's system draws itself (share, close, back, delete, copy)
is `res/drawable/ic_*.xml`, drawn for Trek. `crates/trek-assets/tests/phone_symbols.rs` fails when the
desktop changes one of its icons and a phone doesn't. See `NOTICE` for credits.
File and folder icons are Catppuccin's, as on the iPhone (`res/drawable*/fi_*.xml`, Latte for light and
Mocha for dark): `script/file-icons.py` imports them for every platform at once.

## Adding a screen

A screen pushed over the tabs is a `Screen.Place`: give it a name in `ui/Places.kt`, a line in
`PlaceBody`, and draw it in its own file with `PushedScreen`. Screens move with the `Nav` they're
given (`nav.place(...)`, `nav.openThread(...)`, `nav.pop()`), so none needs a change in `Root.kt`.
Bots and Study open from Basecamp (`BasecampPlaceRows`), Connections from Settings, as on the
iPhone.

## The demo

"Try the demo" connects to a simulated computer (`demo/DemoHost.kt`) with sample data. Its threads
and transcripts are in `DemoData.kt`; what it reads back (usage, search, Basecamp, notes) is in
`DemoReads.kt`. A new request: answer it in `DemoHost.request`, with its content in its own file
beside these. The iPhone's demo (`ios/Trek/Demo`) is the source for the words.

## Screen pictures

`app/src/test/java/dev/trek/mobile/shots/ScreenShots.kt` draws every screen from the demo, light
and dark, on the JVM (Robolectric and Roborazzi): no emulator. `./gradlew recordRoborazziDebug`
writes them to `app/build/outputs/roborazzi/NAME-light.png` and `NAME-dark.png`; a plain test run
only checks each screen comes up. The Android job on GitHub uploads them as the `android-screens`
artifact. A new screen: one line in `screens`, with its tab and the screens pushed over it.

## Security

As on the iPhone (docs/MOBILE.md, "TLS and pinning"):

- The connection is `wss://`, and the SHA-256 of the computer's certificate is the whole trust
  decision. No CA, no host-name check. `pair` and `hello` are sent only once the pin was checked.
- A computer that answers with another certificate is never trusted silently: the app stops and says
  "This computer's identity changed".
- Plain `ws://` only after the "Unencrypted connection" warning, chosen by the user.
- The token is stored sealed with an Android Keystore key, never backed up or moved to another phone.
