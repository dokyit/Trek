# Trek on the App Store (iPhone and iPad)

What the store build needs, what App Review reads, and the steps only the account holder can take.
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
| Usable without a Mac | Threads on the device (Apple's on-device model, or the user's Anthropic key), and **Explore the demo** on the first, empty thread list: a Mac with 13 threads, played inside the app | `Phone/`, `Demo/MockHost.swift`, `Views/ThreadsView.swift` |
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

In App Store Connect, App Review Information › Notes (version 0.4.81, set through the API on
2026-12-10; App Store Connect allows 4,000 characters). No sign-in is needed, so the demo account
is empty. The contact is the one TestFlight's beta review uses.

> No sign-in is needed: leave the demo account empty.
>
> Trek is the companion app for Trek, a free desktop app (trekdesktop.com) that runs coding agents on the user's own Mac. This app shows those agents' threads and lets the user answer their approvals, questions and plans while the work keeps running on the computer. It can also run threads on the device itself.
>
> HOW TO REVIEW WITHOUT A MAC
> The app opens on an empty thread list with "Pair with your Mac" and "Explore the demo". Tap "Explore the demo" (also in Settings). It plays a Mac with sample threads, every Trek Plus feature on. Then try:
> 1. "Migrate the schema" (Needs you): it asks to run ./migrate. Tap Allow or Deny.
> 2. "Rate limit the /login endpoint": the agent asks a question. Pick an answer.
> 3. "Migrate settings to the v2 schema": a plan to approve or send back.
> 4. Send a message in any thread: the demo agent answers.
> 5. The Basecamp, Notes, Search and Settings tabs (on iPad, in the sidebar).
> 6. Shortcuts > Library > Trek lists What Needs Me, Is My Agent Done, Allow Request, Deny Request, Start a Thread, Answer the Agent, What Did My Agent Do, Stop a Thread, Read Me the Plan and What's Running; or say "What needs me in Trek". On a locked phone each asks to unlock first.
> To leave the demo: Settings > Pair with a Mac.
>
> TREK PLUS (in-app purchases, new in this version)
> Free: one paired computer, its threads, answering approvals, questions and plans, notifications, dictation. Trek Plus adds more paired computers, a Live Activity row per working thread, starting threads (on a computer or the device), models other than Apple's on the device, voice and Shortcuts, themes and icons. Products: Trek Plus Yearly and Monthly (auto-renewable, group "Trek Plus", one-week free trial as Apple's introductory offer) and Trek Plus Lifetime (non-consumable).
> Outside the demo, Settings > Trek Plus opens the paywall, as do New thread, Add a machine..., a key or model download when they need Plus. It shows each price and the trial's terms, Restore Purchases, Redeem Code (Apple's offer code sheet, also in Settings > Trek Plus), Terms of Use (Apple's standard EULA) and the privacy policy. A sandbox purchase turns Plus on at once. Purchases go only to Apple through StoreKit; the app sends nothing about them. People who got the app from the App Store at 0.4.80 or earlier keep everything free.
>
> THREADS ON THE DEVICE (no Mac needed, Trek Plus)
> New thread runs on the device (Settings > This iPhone > Models): Apple's on-device model (the default), open models from Hugging Face run on the device, or a cloud provider with the user's own key (Keychain) or OpenRouter sign-in, sent straight to its API.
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
> Free to use with one computer; Trek Plus (in-app subscription or one-time purchase) adds the rest. Explore the demo shows every feature without a purchase. No ads, no tracking. Source code: github.com/dokyit/Trek.

## Metadata (live in App Store Connect)

Copy rules (site/PRODUCT.md): few words, short plain sentences, claim only what the app does; the
desktop app is the story; "Trek" with a capital T. No other companies' names in the name, subtitle
or keywords (guideline 2.3.7); the description names the agents it works with, as facts.

- **Name** (30): `Trek: Coding Agent Inbox`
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
  > - A Live Activity, and Siri: "What needs me in Trek"
  > - Threads of its own on the device, with Apple's on-device model or your own Anthropic API key
  > - On iPad, the list and the thread side by side
  >
  > Trek works with the agents you already use, such as Claude Code, Codex, OpenCode, Cursor and GitHub Copilot, and with local models.
  >
  > Your phone connects straight to your Mac, on your Wi-Fi or your own Tailscale network. There are no Trek accounts and no Trek servers. What you send goes to your Mac and on to the agent you chose there.
  >
  > Pair it with Trek on a Mac, free from trekdesktop.com. No Mac yet? Start a thread on the device, or explore the demo.
  >
  > Trek Plus adds more than one computer, a Live Activity row for each working thread, new threads and voice from your phone, any model on the device itself, and themes: monthly or yearly with a free week, or once for good. One computer and answering your agents stay free.
  >
  > Terms of Use: https://www.apple.com/legal/internet-services/itunes/dev/stdeula/
  > Privacy Policy: https://trekdesktop.com/privacy/

- **Keywords** (100, no spaces after commas): `coding agent,ai agent,approval,remote control,developer,inbox,worktree,pull request,code review`
- **Support URL**: `https://trekdesktop.com/support/` · **Marketing URL**: `https://trekdesktop.com/`
- **Privacy policy URL**: `https://trekdesktop.com/privacy/` (its "The iPhone and iPad app" section)
- **Category**: Developer Tools (secondary: Productivity)
- **Copyright**: `2026 Toby Justice Dokyi` (the seller name)
- **Version**: the build's own: App Store Connect attaches only a build whose version matches. The
  store can be ahead of the desktop's releases (0.4.81 went to review while main still built
  0.4.80): `TREK_APP_VERSION=0.4.81 ios/scripts/testflight.sh` (ios/README.md, "Version and build").
- **Release**: manual, so an approved version waits for the account holder to release it.
- **Price**: free. **Availability**: every country or region except China mainland, which needs an ICP
  filing and a generative-AI licence. Not on Apple silicon Macs or Apple Vision Pro (a Mac has the real
  Trek). The 27 EU countries also need the Digital Services Act trader declaration (Business ›
  Compliance), an account holder's step.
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
  so they are not "collected". Threads on the device with the user's own Anthropic key go straight to
  Anthropic under the user's account; the developer has no access, so they aren't either (the privacy
  page says so).
- Notifications through iCloud live in the user's own private iCloud database (Apple's, which
  the developer can't read), so they are not "collected" either.
- The app has no usage analytics and no crash reporter (Sentry and PostHog usage events are the
  desktop app's). If one is ever added, these answers and the manifest change with it.

## Age rating answers

Every content question "None"; messaging and chat, user-generated content, advertising, parental
controls, age assurance, health topics, gambling, loot boxes, social media and unrestricted web
access: No (the app shows pages the user's own agents make and opens links in Safari; it isn't a
browser). Result: 4+.

## One-time steps for the account holder

Done (2026-12-07/08): agreements, bundle ids, the app record, API key, signing, TestFlight, and
everything on the version page above through the API and the web. Left for the account holder:

1. **Digital Services Act** (App Store Connect › Business, or the app's App Compliance page):
   declare trader or non-trader status, or the app stays off the EU storefronts.
2. **Submit**: the version page › Add for Review, then Submit for Review. Release is manual.

## Trek Plus (in-app purchases)

The app's code is `Trek/Plus/` (`Entitlements.swift` is the free/Plus split, `PlusStore.swift`
StoreKit 2, `PaywallView.swift` the paywall); `ios/TrekPlus.storekit` is the same products for
Xcode and the unit tests (`TrekTests/PlusTests.swift`). Nothing about a purchase leaves the device:
no account, no server, no app account token, no analytics. Plus is an active subscription or
Lifetime, read from `Transaction.currentEntitlements` and `Transaction.updates`; a refund or
revocation takes it away. Users whose verified `AppTransaction.originalAppVersion` (in production)
is build 202612081712 (0.4.80 on the store) or earlier have it free.

The Paid Apps Agreement, the W-9 and the bank account are active (2026-12-09). The products, in
this order (App Store Connect's web pages, or its API with the key `testflight.sh` uses):

1. **Business › Agreements**: the Paid Apps Agreement, bank account and tax forms are active. Done.
2. **Trek › Monetization › Subscriptions › Subscription Groups › +**: reference name `Trek Plus`.
   Group localization (English (U.S.)): display name `Trek Plus`; app name `Trek` (use App Name).
3. In the group, **Create** a subscription:
   - Reference name `Trek Plus Monthly`, product id `dev.trek.plus.monthly`.
   - Duration 1 month. Level 2 (Yearly ranks first).
   - Price: United States $4.99; let it set the other storefronts.
   - Family Sharing: **off** (it can't be turned off again once on).
   - Localization (English (U.S.)): display name `Trek Plus Monthly`, description
     `Everything in Trek Plus, billed monthly.`
   - Review information: a screenshot of the paywall (`ios/docs/plus-paywall.png`) and the note
     below.
   - Introductory offer: **Free trial**, 1 week, every storefront, starting now, no end date. No
     app-side trial: the free week is only Apple's.
   - Availability: the storefronts the app is sold in: App Availability less the 27 EU ones while
     Trek is "not a trader" under the DSA (App Availability still lists them); new storefronts on.
4. Again: reference name `Trek Plus Annual`, product id `dev.trek.plus.annual`, duration 1 year,
   level 1 (first), United States $29.99, Family Sharing off, display name `Trek Plus Yearly`, description
   `Everything in Trek Plus, billed yearly.`, the same screenshot and note, introductory offer Free
   trial 1 week. (Yearly is level 1 and Monthly level 2: Monthly to Yearly is an upgrade, at once;
   Yearly to Monthly a downgrade, at the next renewal. Apple allows one
   introductory offer per Apple Account per group, so the free week is had once, whichever plan.)
5. **Trek › Monetization › In-App Purchases › +**: type **Non-Consumable**, reference name
   `Trek Plus Lifetime`, product id `dev.trek.plus.lifetime`. Price United States $79.99. Family
   Sharing off. Display name `Trek Plus Lifetime`, description `Everything in Trek Plus, bought
   once.` The same screenshot and note. The same availability. No offer.
6. Add all three and the group to the same review submission as a new version (a first purchase
   must go with one). The API refuses it (`FIRST_SUBSCRIPTION_MUST_BE_SUBMITTED_ON_VERSION`) and
   the version page no longer has an In-App Purchases section: put the version in a draft review
   submission (`POST /v1/reviewSubmissions`, then a `reviewSubmissionItems` for the version), then
   on the web each product's page, and the group's (Subscriptions › Trek Plus), **Add for Review ›
   Draft iOS Submission**, then submit the draft. Done for 0.4.81 on 2026-12-10.
7. **App Privacy**: no change. Purchases go to Apple; the app sends nothing about them, so "Purchases"
   isn't collected by the developer.
8. **App Information › License Agreement**: leave Apple's standard EULA (the paywall's Terms of Use
   link is it). The App Store description should end with the same links: Terms of Use (Apple's
   standard EULA) and the privacy policy.
9. The site’s terms and privacy pages describe optional Trek Plus purchases through Apple. Keep
   those pages aligned with the app when the paid features change.

`node ios/scripts/asc-plus-products.mjs` makes steps 2 to 5 through the API (`--check` only reads);
it was run on 2026-12-10, so the products exist. Step 6 went with 0.4.81, submitted for review on
2026-12-10. A subscription stays in Missing Metadata until every storefront has a price,
even those its availability leaves out, so the script prices all 175 and sells in 147.

Review note for the products: "Trek Plus unlocks more than one paired computer, a row for each
working thread in the Live Activity, starting threads and voice from the phone, models other than
Apple Intelligence on the phone itself, and themes.
Settings › Trek Plus opens the paywall; so does Add a machine… with one computer paired. Explore
the demo has every feature without a purchase."

The App Review notes above explain Plus from 0.4.81 on (its own section, and threads on the device
marked as Plus). The description ends with the Terms of Use (Apple's standard EULA) and privacy
policy links, which auto-renewable subscriptions need in the metadata.

### Offer codes

The paywall (under Restore Purchases) and Settings › Trek Plus have **Redeem Code**, which opens
Apple's own sheet (`offerCodeRedemption`); a redeemed code arrives as a transaction like a purchase,
so Plus comes on through `Transaction.updates`. Codes can also be redeemed in the App Store
(one-time codes) or from a redemption URL. In-app redemption needs iOS 16.3 or later (Trek needs 26).

- **Where**: a subscription's offers are on the subscription (Subscriptions › Trek Plus › Monthly
  or Annual › Subscription Prices › + › Create Offer Codes); Lifetime's on the In-App Purchase
  (In-App Purchases › Trek Plus Lifetime › Offer Codes › Create Offer). Lifetime supports offer
  codes too: a Free Offer gives it for nothing, a Paid Offer at a lower price.
- **The offer** (made once, never edited): a reference name; who may redeem (subscriptions: new,
  existing or expired subscribers of the group; Lifetime: never bought in the app, bought in the
  last 30 days, or earlier; all of them for everyone); countries; and for a subscription Free, Pay
  as you go or Pay up front, with its duration (and whether it renews at the full price after;
  "don't renew" allows only Free), and whether the free week comes first.
- **One-time codes**: random codes, each redeemed once. 500 to 25,000 a batch, more batches as
  needed; an expiry is required, at most 6 months. Download them as a CSV to hand out.
- **Custom codes**: a name of your own (`TREKFRIENDS`, up to 64 letters and digits), redeemed by
  many people up to a limit you set (up to 25,000 a batch; add a batch with the same code for
  more). Expiry optional, at most 6 months if set, or No End Date; it can't be edited later.
  Redeemed in the app or by URL, not typed in the App Store.
- **Limits**: 10 active offers per app, 1 million codes per app per quarter across all products,
  one redemption per customer per offer. Codes can take an hour to work. Deactivate ends unredeemed
  codes at once; those who redeemed keep what they got.
- **Before release**: one-time and custom codes need the app Ready for Distribution and the product
  approved. **Sandbox codes** (10 to 10,000, any app status) test it now: redeem them in Redeem Code
  with a sandbox account (Settings › Developer › Sandbox Apple Account on the phone).

To try them: run the Trek scheme from Xcode (it uses `TrekPlus.storekit`; Debug › StoreKit ›
Manage Transactions refunds or expires one), or a Debug build with `-TrekPlus free|annual|lifetime|grandfathered`
for the paywall's states without buying.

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
- **Minimum functionality and companion apps (4.2, 4.2.3)**: the app works on its own (threads on
  the device) and the demo shows approvals, plans, questions, sending and Basecamp without a Mac. The
  empty first screen offers the demo; keep it there.
- **The mark**: the icon is the signpost, kept for the phone on 2026-12-07 while the desktop's mark
  is open. Whatever ships on the store is what people see first.
