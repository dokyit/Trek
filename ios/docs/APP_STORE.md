# Trek on the App Store (iPhone and iPad)

What the store build needs and what App Review reads.
The build itself: `ios/scripts/testflight.sh` (README, "For the App Store").

## Readiness, checked 2026-12-08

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
| Usable without a Mac | Threads on the device (Apple's on-device model, open models from Hugging Face, the user's ChatGPT plan, or a provider with the user's own key), and **Explore the demo** on the first, empty thread list: a Mac with 13 threads, played inside the app | `Phone/`, `Demo/MockHost.swift`, `Views/ThreadsView.swift` |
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

For App Store Connect, App Review Information › Notes (4,000 characters at most). Version 0.4.81
has the notes set on 2026-12-10; those below also cover ChatGPT plans, the user's own servers and
Hugging Face, for the next version. No sign-in is needed, so the demo account
is empty. The contact is the one TestFlight's beta review uses.

> No sign-in is needed: leave the demo account empty.
>
> Trek is the companion app for Trek, a free desktop app (trekdesktop.com) that runs coding agents on the user's own Mac. This app shows those agents' threads and lets the user answer their approvals, questions and plans while the work keeps running on the computer. It can also run threads on the device itself.
>
> HOW TO REVIEW WITHOUT A MAC
> The app opens on an empty thread list with "Pair with your Mac", "Set up this iPhone" and "Explore the demo". Tap "Explore the demo" (also in Settings). It plays a Mac with sample threads, Plus on. Try:
> 1. "Migrate the schema" (Needs you): it asks to run ./migrate. Tap Allow or Deny.
> 2. "Rate limit the /login endpoint": the agent asks a question. Pick an answer.
> 3. "Migrate settings to the v2 schema": a plan to approve or send back.
> 4. Send a message in any thread: the demo agent answers.
> 5. The Basecamp, Notes, Search and Settings tabs (on iPad, in the sidebar).
> 6. Shortcuts > Library > Trek lists its shortcuts; or say "What needs me in Trek". On a locked phone each asks to unlock first.
> To leave the demo: Settings > Pair with a Mac.
>
> TREK PLUS (in-app purchases)
> Free: one paired computer, its threads, answering approvals, questions and plans, notifications, dictation. Trek Plus adds more paired computers, a Live Activity row per working thread, starting threads (on a computer or the device), models on the device other than Apple's and the ChatGPT plan, opening links in threads on the device, voice and Shortcuts, themes and icons. Products: Trek Plus Yearly and Monthly (auto-renewable, group "Trek Plus", one-week free trial as Apple's introductory offer) and Trek Plus Lifetime (non-consumable).
> Outside the demo, Settings > Trek Plus opens the paywall, as do New thread, Add a machine..., a key or model download when they need Plus. It shows each price and the trial's terms, Restore Purchases, Redeem Code (Apple's offer code sheet, also in Settings > Trek Plus), Terms of Use (Apple's standard EULA) and the privacy policy. A sandbox purchase turns Plus on at once. People who got the app from the App Store at 0.4.80 or earlier keep everything free.
>
> THREADS ON THE DEVICE (no Mac needed)
> Settings > This iPhone. With Trek Plus: Apple's on-device model, open models from Hugging Face run on the device, a provider with the user's own key or sign-in, or the user's own server.
> Free, with no Plus and no limits of Trek's: the user's ChatGPT plan ("Continue with ChatGPT", OpenAI's documented sign-in for open-source apps, in the system browser). It needs the reviewer's own ChatGPT account and is optional. Trek takes no payment for it; Plus adds Trek's own link reader.
>
> PAIRING WITH A REAL MAC (optional for review)
> Trek on a Mac (Settings > Phone & Machines > Let your phone connect) shows a QR code. The phone connects straight to that Mac over the local network or the user's own Tailscale network. No Trek accounts, no Trek servers.
>
> CODE
> The app doesn't download or run executable code. Downloaded local models are data, weights for the MLX runtime built in. Some answers include a small web page the user's own agent wrote (a chart or a table), shown in a WKWebView limited by a Content-Security-Policy, with no native API beyond copying text and sending a message; links open in Safari.
>
> PERMISSIONS
> Each is asked only when its feature is used: camera (pairing code), local network (the Mac), microphone and speech recognition (dictation), Face ID (before "Allow for a session"), Photos add-only, notifications (once a Mac is paired).
>
> PRIVACY
> Before the first message to an agent off the device, the app says where it goes and asks first. The only data the developer receives is the optional feedback form (Settings > Send feedback).
>
> Agent logos show which coding tool a thread runs; the app isn't affiliated with those companies.
>
> Explore the demo shows every feature without a purchase. No ads, no tracking. Source code: github.com/dokyit/Trek.

## Metadata (live in App Store Connect)

Copy rules (site/PRODUCT.md): few words, short plain sentences, claim only what the app does; the
desktop app is the story; "Trek" with a capital T. No other companies' names in the name, subtitle
or keywords (guideline 2.3.7); the description names the agents it works with, as facts.

- **Name** (30): `Trek: Coding Agent Inbox`
- **Subtitle** (30): `Run AI coding from anywhere` (goes in with 0.4.82; live until then: `Your Mac's agents, in reach`).
  It has to stay true with no Mac paired: there, a new sign-in or model works on the device itself, and a
  thread writes, explains and reviews code in chat, but nothing on the device runs code or opens a project.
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
  > - A Live Activity, and Siri: "What needs me in Trek"
  > - Threads of its own on the device: with your ChatGPT plan, Apple's on-device model, open models that run offline, your own API key, or a server of your own
  > - On iPad, the list and the thread side by side
  >
  > Trek works with the agents you already use, such as Claude Code, Codex, OpenCode, Grok Build and GitHub Copilot, and with local models.
  >
  > Your phone connects straight to your Mac, on your Wi-Fi or your own Tailscale network. There are no Trek accounts and no Trek servers. What you send goes to your Mac and on to the agent you chose there.
  >
  > Pair it with Trek on a Mac, free from trekdesktop.com. No Mac yet? Start a thread on the device, or explore the demo.
  >
  > Trek Plus adds more than one computer, a Live Activity row for each working thread, new threads and voice from your phone, any model on the device itself, threads there that open links, and themes: monthly or yearly with a free week, or once for good. One computer, answering your agents and threads on your ChatGPT plan are free.
  >
  > Terms of Use: https://www.apple.com/legal/internet-services/itunes/dev/stdeula/
  > Privacy Policy: https://trekdesktop.com/privacy/

- **Keywords** (100, no spaces after commas): `vibe,code,developer,programming,remote,approval,review,git,diff,worktree,llm,local,offline,chat`
  (goes in with 0.4.82). Single words, and none from the name or the subtitle, which count already
  (coding, agent, inbox, AI). Each is something this app does: no `terminal`, as it has none.
- **Support URL**: `https://trekdesktop.com/support/` · **Marketing URL**: `https://trekdesktop.com/`
- **Privacy policy URL**: `https://trekdesktop.com/privacy/` (its "The iPhone and iPad app" section)
- **Category**: Developer Tools (secondary: Productivity)
- **Copyright**: `2026`, then the seller name as App Store Connect shows it
- **Version**: the build's own: App Store Connect attaches only a build whose version matches. The
  store can be ahead of the desktop's releases (0.4.81 went to review while main still built
  0.4.80): `TREK_APP_VERSION=0.4.81 ios/scripts/testflight.sh` (ios/README.md, "Version and build").
- **Release**: manual, so an approved version waits for the account holder to release it.
- **Price**: free. **Availability**: every country or region except China mainland, which needs an ICP
  filing and a generative-AI licence. Not on Apple silicon Macs or Apple Vision Pro (a Mac has the real
  Trek).
- **Content rights**: doesn't use third-party content.
- **Screenshots**: `ios/screenshots/appstore/iphone-6.9/` (1320 x 2868) and `ios/screenshots/appstore/ipad-13/`
  (2064 x 2752): captures of the demo from `ios/scripts/appstore-screenshots.sh`, captioned by
  `ios/scripts/appstore-captions.swift` (Spectral on Night navy; ember only as the "needs you" dot).
  App Store Connect scales them down for the smaller sizes.

## App Privacy answers (published 2026-12-08)

- Data collected: yes. Each for App Functionality, linked to the user, not used for tracking:
  - Contact Info › Email Address (only if given in the feedback form).
  - User Content › Customer Support (the feedback message).
  - Diagnostics › Other Diagnostic Data (app and iOS version and architecture in feedback, unless turned off).
- Messages, code and transcripts go from the device to the user's own computer, not to the developer,
  so they are not "collected". Threads on the device go straight to the service the user set up
  (OpenAI for a ChatGPT plan or a key, Anthropic, Hugging Face and the other providers, or the user's
  own server) under the user's account; the developer has no access, so they aren't either. The
  privacy page has to name each of them before a build with them is released.
- Notifications through iCloud live in the user's own private iCloud database (Apple's, which
  the developer can't read), so they are not "collected" either.
- The app has no usage analytics and no crash reporter (Sentry and PostHog usage events are the
  desktop app's). If one is ever added, these answers and the manifest change with it.

## Age rating answers

Every content question "None"; messaging and chat, user-generated content, advertising, parental
controls, age assurance, health topics, gambling, loot boxes, social media and unrestricted web
access: No (the app shows pages the user's own agents make and opens links in Safari; it isn't a
browser). Result: 4+.

## Trek Plus (in-app purchases)

The app's code is `Trek/Plus/` (`Entitlements.swift` is the free/Plus split, `PlusStore.swift`
StoreKit 2, `PaywallView.swift` the paywall); `ios/TrekPlus.storekit` is the same products for
Xcode and the unit tests (`TrekTests/PlusTests.swift`). Nothing about a purchase leaves the device:
no account, no server, no app account token, no analytics. Plus is an active subscription or
Lifetime, read from `Transaction.currentEntitlements` and `Transaction.updates`; a refund or
revocation takes it away. Users whose verified `AppTransaction.originalAppVersion` (in production)
is build 202612081712 (0.4.80 on the store) or earlier have it free.

The products themselves are set up in App Store Connect by the account holder
(`ios/scripts/asc-plus-products.mjs`).

The paywall (under Restore Purchases) and Settings › Trek Plus have **Redeem Code**, which opens
Apple's own sheet (`offerCodeRedemption`); a redeemed code arrives as a transaction like a purchase,
so Plus comes on through `Transaction.updates`.

To try them: run the Trek scheme from Xcode (it uses `TrekPlus.storekit`; Debug › StoreKit ›
Manage Transactions refunds or expires one), or a Debug build with `-TrekPlus free|annual|lifetime|grandfathered`
for the paywall's states without buying.

## Signing

App Manager keys can't use Apple's cloud-managed distribution certificates, which Xcode's automatic
export asks for, so the export signs by hand:

- **Certificate:** the team's Apple Distribution certificate, its private key in the keychain of
  the Mac that exports. A second Mac or CI imports that key; it doesn't make another certificate.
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
- **Minimum functionality and companion apps (4.2, 4.2.3)**: the app works on its own (threads on
  the device) and the demo shows approvals, plans, questions, sending and Basecamp without a Mac. The
  empty first screen offers the demo; keep it there.
- **The mark**: the icon is the signpost, kept for the phone on 2026-12-07 while the desktop's mark
  is open. Whatever ships on the store is what people see first.
