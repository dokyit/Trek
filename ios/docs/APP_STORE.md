# Trek on the App Store (iPhone and iPad)

What the store build needs, what App Review reads, and the steps only the account holder can take.
The build itself: `ios/scripts/testflight.sh` (README, "For the App Store").

## Readiness, checked 2026-12-07

| Requirement | State | Where |
| --- | --- | --- |
| Privacy manifest, app | No tracking. Collects only what the feedback form sends (support text, an email if given, diagnostics), linked, for app functionality. Required-reason APIs: UserDefaults `CA92.1`, file timestamps `C617.1` (own caches) and `3B52.1` (size of a file the user picked) | `Trek/PrivacyInfo.xcprivacy` |
| Privacy manifest, Live Activity | Nothing collected, no required-reason API | `TrekActivity/PrivacyInfo.xcprivacy` |
| Export compliance | `ITSAppUsesNonExemptEncryption` = NO: only the system's TLS and Keychain; CryptoKit for SHA-256 hashes alone | `Trek-Info.plist` |
| Usage descriptions | Camera (scan the pairing code), local network, microphone, speech recognition, Face ID, add to Photos. Each is asked only when its feature is used | `Trek-Info.plist`, build settings |
| App icon | One 1024 px universal icon with dark and tinted variants (iOS 18 and later make every size from it, iPad's included), and two alternates | `Trek/Assets.xcassets/AppIcon*.appiconset` |
| Launch screen | Generated (`UILaunchScreen`), the app's background | build settings |
| Minimum iOS | 26.0 | project |
| Devices | iPhone and iPad (`TARGETED_DEVICE_FAMILY` 1,2). iPad: all four orientations, so Split View, Slide Over and Stage Manager windows are allowed; iPhone stays upright | project |
| Private APIs | None found (no `NSClassFromString`, `dlopen`, underscore keys or `prefs:` URLs) | |
| Mac-installed updates | Compiled out of a store build (`TREK_APP_STORE` from `AppStore.xcconfig`), and a build without `embedded.mobileprovision` counts as a store build anyway | `Model/AppSigning.swift` |
| Trek Driver | Not in the archive (a project of its own) | |
| Live Activity in the store build | `testflight.sh` builds the extension and puts it inside the archived app; its version and build match the app's | `scripts/testflight.sh` |
| Usable without a Mac | **Explore the demo** on the first screen: a Mac with 13 threads, played inside the app | `Demo/MockHost.swift` |
| Says "iPad" on an iPad | Text that names the device says iPad there (`ThisDevice.noun`) | `Design/Readable.swift` |

## The iPad layout

Regular width (an iPad, full screen or a wide window) is laid out for the iPad, not a stretched
phone:

- The tabs sit at the top and turn into a sidebar in a wide enough window (`.sidebarAdaptable`).
- Threads and Notes are a list in a sidebar with the open thread or note beside it
  (`NavigationSplitView`). A thread that opens another (a sub-agent, the thread it was forked
  from) is pushed over it in the same column. With nothing open, the column says what waits and
  offers New thread. The sidebar has a compose button (⌘N) in place of the iPhone's "New thread"
  pill.
- The transcript and composer keep to a readable width (`Trek.readableWidth`, 760 pt), and
  Settings, Basecamp and Search to a centred column (`readableMargins`).
- Compact width (an iPad app narrowed in Split View or Stage Manager) is the iPhone layout, picked
  by size class, so every window size works.
- Live Activities: the app checks `ActivityAuthorizationInfo().areActivitiesEnabled` before it starts
  one, on any device.

## App Review notes

Paste into App Store Connect › the version › App Review Information › Notes. No sign-in is
needed, so leave the demo account empty.

> Trek is the companion app for Trek, a free desktop app (trekdesktop.com) that runs coding agents on the user's own Mac. The phone app shows those agents' threads and lets the user answer their approvals, questions and plans while the work keeps running on the computer.
>
> You can review the whole app without a Mac: on the first screen, tap "Explore the demo". It plays a Mac with 13 sample threads inside the app. Nothing leaves the device in the demo. Try these:
> - "Migrate the schema" asks to run a command: tap Allow or Deny.
> - "Set up the release pipeline" asks a question; "Migrate settings to the v2 schema" has a plan to approve.
> - Send a message in any thread: the demo answers.
> - The Basecamp, Notes, Settings and Search tabs all work in the demo.
> - Settings › Pair with a Mac leaves the demo.
>
> Pairing with a real Mac is optional for review. It needs Trek on a Mac (Settings › Phone & Machines › Let your phone connect), which shows a QR code; the phone connects straight to that Mac over the local network or the user's own Tailscale network. There are no Trek accounts and no Trek servers.
>
> Permissions are asked only when their feature is used: the camera to scan the pairing code, the local network to reach the Mac, the microphone and speech recognition for dictating a message, Face ID before "Allow for a session", and Photos (add only) for Save to Photos.
>
> Before the first message to a real agent, the app explains that what the user sends goes to their computer and on to the AI service that agent uses, and asks first (guideline 5.1.2). The demo never asks, since nothing leaves the device.
>
> The agent logos in the app (and in the screenshots) show which coding tool each thread runs, as the desktop app does.
>
> Free, no in-app purchases, no ads, no tracking. Source: github.com/dokyit/Trek.

## Metadata (draft)

Copy rules (site/PRODUCT.md): few words, short plain sentences, claim only what the app does; the
desktop app is the story; "Trek" with a capital T. No other companies' names in the name, subtitle
or keywords (guideline 2.3.7); the description names the agents it works with, as facts.

- **Name** (30): `Trek: Coding Agent Inbox`. If App Store Connect says it's taken: `Trek Desktop Companion`.
- **Subtitle** (30): `Your Mac's agents, in reach`
- **Promotional text** (170): `Trek runs your coding agents side by side on your Mac. This is its inbox: answer approvals, questions and plans while the agents keep working there.`
- **Description**:

  > Trek is a free desktop app that runs your coding agents side by side. This app is its inbox and remote, for when you're away from the desk.
  >
  > The agents keep running on your Mac. When one needs you, its thread goes to the top with the reason in words: a command to approve, a question to answer, a plan to start.
  >
  > - Every thread from every agent, in one list
  > - Allow or deny a command, answer a question, approve a plan
  > - Read the transcript, steer a running turn or queue the next message
  > - Start a thread in any project, with the agent and model you choose
  > - Basecamp: what needs you, what finished, and what it cost
  > - Notes, shared with Trek on your Mac
  > - On iPad, the list and the thread side by side
  >
  > Trek works with the agents you already use, such as Claude Code, Codex, OpenCode, Cursor and GitHub Copilot, and with local models.
  >
  > Your phone connects straight to your Mac, on your Wi-Fi or your own Tailscale network. There are no Trek accounts and no Trek servers. What you send goes to your Mac and on to the agent you chose there.
  >
  > Needs Trek on a Mac, free from trekdesktop.com. No Mac yet? Explore the demo on the first screen.

- **Keywords** (100, no spaces after commas): `coding agent,ai agent,approval,remote,developer,inbox,worktree,pull request,code review,terminal`
- **Support URL**: `https://trekdesktop.com` · **Marketing URL**: `https://trekdesktop.com`
- **Privacy policy URL**: `https://trekdesktop.com/privacy` (its "The iPhone app" section covers the iPad too; say "iPhone and iPad" there with the next site change)
- **Category**: Developer Tools (secondary: Productivity)
- **Copyright**: `2026 Toby Justice Dokyi`
- **Screenshots**: `ios/screenshots/appstore/iphone-6.9/` (1320 x 2868) and `ios/screenshots/appstore/ipad-13/` (2064 x 2752), from `ios/scripts/appstore-screenshots.sh`. App Store Connect scales them down for the smaller sizes.

## App Privacy answers

App Store Connect › App Privacy, matching the manifest:

- Data collected: yes.
  - Contact Info › Email Address: app functionality; linked to the user; not tracking. (Only if given in the feedback form.)
  - User Content › Customer Support: app functionality; linked; not tracking.
  - Diagnostics › Other Diagnostic Data: app functionality; linked; not tracking. (App and iOS version and architecture in feedback, unless turned off.)
- Messages, code and transcripts go from the device to the user's own computer, not to the developer, so they are not "collected".

## Age rating answers

All "None" / "No". Unrestricted web access: No (the app shows pages the user's own agents make,
not a browser). Result: 4+.

## One-time steps for the account holder

On the web, as the Account Holder (support@trekdesktop.com):

1. **Agreements** (App Store Connect › Business): accept the Free Apps agreement if it's waiting.
   No tax or banking forms are needed for a free app.
2. **Bundle ids** (developer.apple.com › Certificates, IDs & Profiles › Identifiers › +, App IDs,
   App): `dev.trek.TrekMobile` (description "Trek") and `dev.trek.TrekMobile.Activity` ("Trek Live
   Activity"), both explicit, no capabilities. If the first is taken, register
   `com.trekdesktop.trek` and `com.trekdesktop.trek.Activity` instead, and run the script with
   `BUNDLE=com.trekdesktop.trek`.
3. **The app record** (App Store Connect › Apps › + › New App): platforms iOS; the name above;
   primary language English (U.K.) or (U.S.); the bundle id from step 2 (`dev.trek.TrekMobile`, or
   the fallback); SKU `trek-ios`; user access Full Access.
4. **Availability**: under Pricing and Availability, turn off "Make this app available on Apple
   silicon Macs" (it would offer an iPad app on the Mac Trek itself runs on) and on Apple Vision
   Pro.
5. **API key** (Users and Access › Integrations › App Store Connect API › Team Keys › +): name
   "Trek CI", access Admin (it creates the signing certificates the first time; App Manager is
   enough after). Download the `.p8` once, keep it outside the repo (for example
   `~/.appstoreconnect/private_keys/`), and note the Key ID and Issuer ID.
6. **Upload**:

   ```sh
   TEAM=<team id> TREK_ASC_KEY_ID=<key id> TREK_ASC_ISSUER_ID=<issuer id> \
     TREK_ASC_KEY_PATH=~/.appstoreconnect/private_keys/AuthKey_<key id>.p8 \
     ios/scripts/testflight.sh
   ```

   `UPLOAD=0` signs an `.ipa` without uploading, to check signing first.
7. **TestFlight**: once the build has processed, add yourself as an internal tester and install
   it from the TestFlight app on the iPhone and an iPad.
8. **The version page**: paste the metadata, notes and answers above, upload the screenshots,
   pick the build, then Add for Review. Submitting is the account holder's call.

## Risks to know before submitting

- **Name**: "Trek" alone is almost certainly taken on the App Store; the name above leads with it.
- **Other companies' logos**: the app shows agent and provider logos (Anthropic, OpenAI, Google,
  …) to say which tool a thread runs. The review notes say why. If App Review objects under 5.2,
  the fallback is the agent's name in text.
- **Minimum functionality (4.2)**: a companion app is fine when it does real work; the demo shows
  approvals, plans, questions, sending and Basecamp without a Mac.
- **The mark**: the icon and the pairing screen show the signpost, the mark that was set aside on
  2026-11-18 with no replacement approved yet. Whatever ships on the store is what people see
  first: decide before submitting.
