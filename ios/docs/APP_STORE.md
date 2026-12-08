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

- One sidebar, as the Mac app has: no tab bar. At its top, Basecamp (⌘1), Notes (⌘2) and Search
  (⌘F) open beside it, then the threads (Needs you, Pinned, Active, projects). Its bar holds the
  one sidebar toggle, New thread (⌘N) and the filter menu (grouping, machine, project); its foot
  holds Settings (⌘,, a sheet over what's open) and Usage (a popover), as the Mac's footer does.
- What's picked fills the rest (`NavigationSplitView`, side by side in both orientations): a thread
  (one it opens, a sub-agent or a fork, is pushed over it in the same column), Basecamp, Notes
  (its list, pushing the note) or Search. At launch with nothing asked for, Basecamp; the sidebar
  can't be hidden with nothing open beside it.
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
> - Siri and Shortcuts work with the demo too: in the Shortcuts app, Library › Trek lists What Needs Me, Is My Agent Done, Allow Request, Deny Request and Start a Thread; or say "What needs me in Trek". Each asks to unlock a locked phone first, and Allow reads the request back before it allows it.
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
- Notifications through iCloud live in the user's own private iCloud database (Apple's, which
  the developer can't read), so they are not "collected" either.

## Age rating answers

All "None" / "No". Unrestricted web access: No (the app shows pages the user's own agents make,
not a browser). Result: 4+.

## One-time steps for the account holder

On the web, as the Account Holder (support@trekdesktop.com):

1. **Agreements** (App Store Connect › Business): accept the Free Apps agreement if it's waiting.
   No tax or banking forms are needed for a free app.
2. **Bundle ids**: done. `dev.trek.TrekMobile` and `dev.trek.TrekMobile.Activity` are registered on
   team JARVVQ2RK3 (by the API key, 2026-12-07), with no capabilities.
3. **The app record** (App Store Connect › Apps › + › New App):
   - Platforms: iOS only
   - Name: Trek: Coding Agent Inbox (if refused as taken: Trek Desktop Companion)
   - Primary language: English (U.K.), which matches the copy's spelling
   - Bundle ID: `dev.trek.TrekMobile` (pick "XC dev trek TrekMobile" in the menu)
   - SKU: `trek-ios`
   - User access: Full Access
4. **Availability**: under Pricing and Availability, turn off "Make this app available on Apple
   silicon Macs" (it would offer an iPad app on the Mac Trek itself runs on) and on Apple Vision
   Pro.
5. **API key**: done. Team key `4XFA2MCMZM` (role App Manager, issuer
   `faad455c-1d5f-4256-a109-d63a6acd023e`), file `~/.trek-signing/AuthKey_4XFA2MCMZM.p8`, mode 600.
   CI has it as `APPLE_NOTARY_KEY`, `APPLE_NOTARY_KEY_ID` and `APPLE_NOTARY_ISSUER_ID`.
6. **Upload**: `ios/scripts/testflight.sh` (the key, team and key path are its defaults).
   `UPLOAD=0` signs `/tmp/trek-testflight/export/Trek.ipa` without uploading. That passed on
   2026-12-07, before the app record existed.
7. **TestFlight**: once the build has processed, add yourself as an internal tester and install
   it from the TestFlight app on the iPhone and an iPad.
8. **The version page**: paste the metadata, notes and answers above, upload the screenshots,
   pick the build, then Add for Review. Submitting is the account holder's call.

## Signing

App Manager keys can't use Apple's cloud-managed distribution certificates, which Xcode's automatic
export asks for, so the export signs by hand:

- **Certificate:** "Apple Distribution: TOBY JUSTICE DOKYI (JARVVQ2RK3)", made through the API on
  2026-12-07 and valid until 2027-12-07. Its private key is in the login keychain and in
  `~/.trek-signing/appstore-dist.p12` (password beside it, both mode 600), ready to be a CI secret.
  A second Mac or CI imports that `.p12`; it doesn't make another certificate.
- **Profiles:** `scripts/asc-profiles.mjs` makes or reuses "Trek App Store <bundle id>" for the app,
  its Live Activity and its notification extension, and installs them (replacing one a capability
  change invalidated). `testflight.sh` runs it before every export.
- **Archive:** built unsigned, because signing in Xcode would need a development profile, and
  Apple makes those only for a team with a registered device. `testflight.sh` then signs it ad
  hoc with `ios/Trek.entitlements` (the app) and `ios/TrekNotify.entitlements` (the extension) so
  the export, which re-signs every bundle for distribution, keeps those entitlements.

## iCloud

Notes from a Mac reach the phone through the user's own iCloud (`TrekCloud/CloudNotes.swift`,
`crates/trek-app/src/icloud.rs`, `docs/PRIVACY.md`). Set up on 2026-12-07:

- **Container** `iCloud.dev.trek.Trek` (developer.apple.com › Identifiers › iCloud Containers),
  assigned to the App IDs `dev.trek.TrekMobile`, `dev.trek.TrekMobile.Notify` and the Mac's
  `dev.trek.Trek`. The API can turn iCloud on for an App ID but can't assign a container: that's
  Identifiers › the App ID › iCloud › Configure, on the web.
- **Capabilities**: iCloud (CloudKit) on all three, Push Notifications on `dev.trek.TrekMobile`
  and `dev.trek.Trek`.
- **Schema** (CloudKit Console, deployed to Production): `ios/cloudkit/schema.ckdb`. A change goes
  into Development first (Console, or `xcrun cktool import-schema`), then Deploy Schema Changes.
  Production refuses a record of a type it doesn't have, so deploy before shipping a build that
  writes one.
- **Subscriptions are schema too.** Production refuses a query subscription (`CKError` 12,
  "attempting to create a subscription in a production container") until one of that shape has
  been saved in **Development** and the schema deployed; the Console's deploy dialog lists no
  change for it, but it carries it. The first TestFlight build hit this on 2026-12-07: the phone
  said "On" while every `SubscriptionCreate` failed (Console › Logs, `BAD_REQUEST`). To add or
  change a subscription: save it once in Development with `ios/cloudkit/save-in-development.swift`
  (its header says how to sign it), then Deploy Schema Changes, then ship the build.
- **Builds**: only one with `TrekCloudPush` = YES in its Info.plist touches CloudKit (CloudKit stops
  an app that asks for a container it isn't entitled to); `testflight.sh` sets it. Simulator and
  development builds leave it alone and Settings doesn't show the row.
- **The Mac**: a Developer ID build embeds `script/lib/trek-developer-id.provisionprofile` and
  signs with `script/lib/icloud.entitlements` (`script/lib/sign.sh`); `script/mac-profile.mjs`
  makes the profile again.

When the certificate expires, make a new one (CSR to `POST /v1/certificates`, type
`DISTRIBUTION`) and run the script: it makes new profiles for the new certificate.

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
