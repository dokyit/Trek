# Privacy: usage data, crash reports and feedback

Trek asks once, on the first launch after onboarding (and once for anyone who used an earlier version), whether it may share anonymous usage data. The answer can be changed any time in **Settings › Privacy**, which also shows exactly what was sent last.

- **Shared, with a yes:** anonymous usage counts (how often Trek opens, which agents and tools are used), crash and error reports, the app version, OS and architecture.
- **Usage totals, with a yes of their own (from 0.4.58):** each day's token counts and their cost at API prices, by agent and model; which of Trek's features are used; how many projects, threads and agents there are, and the theme. The first card's yes covers them, since it lists them. Someone who said yes before 0.4.58 is asked about them once, in a card of its own ("Share usage totals too?"), and shares what they shared before whatever they answer. **Settings › Privacy › Share usage totals** changes it. Nothing counted before the yes is sent.
- **Never shared:** prompts, code, file names, paths, transcripts, keys or account emails.
- **With a no:** nothing is sent, ever, except feedback the user sends themselves.

Everything goes to [PostHog](https://posthog.com) (US cloud, `us.i.posthog.com`), through its capture API, from `crates/trek-telemetry`, except crash and error reports, which also go to [Sentry](https://sentry.io) under the same answer (see "Crash and error reports: Sentry"). There is no PostHog SDK in the app, the iPhone app or the site, so there is no autocapture, session replay, page view or heatmap: only the events listed below are sent. Every request Trek itself makes names the app and its version in its User-Agent (`Trek/<version>`).

Dictation is apart from all of this. On a Mac the mic uses Apple's speech recognition (`SFSpeechRecognizer`): on the Mac itself where the system can, and on Apple's servers where it can't; `watch_video`'s audio on a Mac goes the same way. On Windows the composer's mic turns speech into text on the PC itself, with Whisper (whisper.cpp running OpenAI's multilingual base model): what the mic hears never leaves the PC, and Trek sends it nowhere. The first time the mic is clicked, the speech model (141 MB) downloads from Hugging Face (`huggingface.co`, a fixed revision of `ggerganov/whisper.cpp`, checked against its SHA-256 before it's used). That download is the only request dictation makes, and nothing downloads before that click. The model is kept in `%LOCALAPPDATA%\trek\Trek\data\dictation` (the local data folder, which a roaming profile doesn't copy between PCs), and **Settings › General › Dictation** removes it. Agents' `watch_video` uses the same model to transcribe a video's audio on the PC when whisper isn't installed; it never downloads the model itself, and the audio stays on the PC too. A Trek installed as a Windows package would use Windows' online speech recognition instead, and then what the mic hears goes to Microsoft's speech service, as it does for Windows' own voice typing.

## When nothing is sent

- The user said no, or hasn't answered yet.
- `DO_NOT_TRACK` is set (to anything but empty, `0` or `false`). Trek doesn't ask, and the Privacy page says why.
- The build has no PostHog key. The card still asks, so the answer is ready once a build has one.
- A test, or the isolated verify profile (`TREK_SHOT_DIR`): a process whose data folder is isolated sends nothing at all, feedback included, and never puts the card up by itself.

## The key

The key is a PostHog **project** API key (`phc_…`). It can only add events, never read them, so it's safe in a build anyone downloads. It's compiled in from `TREK_POSTHOG_KEY` (and `TREK_POSTHOG_HOST`, default `https://us.i.posthog.com`) at build time. The release workflow passes the repository variables of the same names (Settings › Secrets and variables › Actions › Variables); unset, the build has no key.

To try a build out, put a key in the data folder instead: `telemetry/posthog.toml` with `key = "phc_…"` and optionally `host = "https://…"`. It wins over the build's. A personal key (`phx_…`) is refused.

## What's kept on this computer

In `telemetry/` in Trek's data folder:

| File | What |
| --- | --- |
| `state.json` | The answer, the answer about usage totals, the install id, the days `app_opened` and `setup` last went, the version that last ran, and today's counts and token totals. |
| `queue.json` | Events waiting to be sent (at most 500; each is dropped after 5 failed tries or a week). |
| `last-sent.json` | The last request, exactly as it was sent, for Settings › Privacy. |
| `posthog.toml` | Only if you put one there (see above). |
| `internal` | Only on the maintainer's own installs (see "Events"): an empty file whose presence marks every event `internal`. |

A panic also leaves `crash-reports/panic-*.json` in the data folder (the newest five). Until the user answers they wait; with a yes the next launch sends them, with a no it deletes them. A release build is stripped, so its backtrace is the frames' addresses under one line naming the build (`Trek 0.4.64 (aarch64), trek <the binary's UUID> at <its load address>`): numbers that name nothing until they're matched with the symbols the release kept on GitHub (docs/RELEASING.md, "Symbols"), which happens on the maintainer's machine, never in Trek.

A freeze (the main thread making no progress for 5 seconds, `trek_logging::freeze`) is WARN lines in the log, and on a Mac `freeze-<time>.txt` beside it: every thread's stacks from `/usr/bin/sample`, three a run at most, the newest ten kept, ending with the same line naming the build. Those files are never sent, with a yes or without; the WARN lines are log lines like any other, so feedback sent with diagnostics can carry them, scrubbed.

## Deleting everything Trek keeps

From version 0.4.64, **Settings › General › Delete all Trek data…** deletes everything Trek keeps for you on the computer, then quits; the next launch is a first run. The confirmation lists what goes and what stays, each with its folder, and asks for the word `delete` before its button does anything (Cancel comes first, Escape closes it, Return in the field does nothing). Running turns are stopped first; a phone connected right then is told it's unpaired, as Unpair tells it, and one that isn't is turned away the next time it connects (its token and Trek's certificate are both gone). Only that page starts it: no MCP tool, request from a phone or machine, `trek://` link or palette command reaches it (`crates/trek-app/tests/wipe.rs` checks every caller).

What goes, each folder as Trek itself resolves it (`trek_app::wipe::request`; the plan is `trek_core::wipe::plan`, which changes nothing, and `execute` does it):

- The data folder (`~/Library/Application Support/dev.trek.Trek`, `%APPDATA%\trek\Trek\data`, `~/.local/share/trek`): the database and transcripts, settings, drafts and tabs, notes and their pictures, pasted pictures and snapshots, files sent from phones, backgrounds and project icons, plugins, their data and themes, pairing (`mobile/`: the certificate and its key, the paired devices, the push key, and `icloud.json`: the names of the iCloud notes waiting for the phone's acknowledgement, and how many it acknowledged in a row; `machines.json`), the Browser's passkeys on a Mac (`passkeys/passkeys.json`: each one's site and account, its public key, and the Secure Enclave's wrapped blob for its private key, which only that Mac's enclave can use, with Touch ID or the password), `telemetry/` and the install id, crash reports, session secrets, Link's runs (`link/`: an empty home for link-cli, and for the length of one call a private folder holding the session it is handed and, while it is read, a one-time card, overwritten and deleted then), and what Trek downloaded (its Node.js and what was installed with it, link-cli (`tools/link-cli/`), registry agents, the Browser's extensions and ad-block lists, simulator and phone helpers, updates).
- The local data folder on Windows (`%LOCALAPPDATA%\trek\Trek\data`: the video tools, the speech model).
- The logs and freeze files (`~/Library/Logs/Trek`, `%LOCALAPPDATA%\Trek\logs`), and on Windows the web views' profiles beside them (`%LOCALAPPDATA%\Trek\WebView2*`: the Browser's cookies, site data and extensions).
- The cache folder (`~/Library/Caches/dev.trek.Trek`, `%LOCALAPPDATA%\trek\Trek\cache`, `~/.cache/trek`): videos' frames, pictures' previews, WebKit's cache.
- On a Mac, run as the app: WebKit's site data and extensions (`~/Library/WebKit/<bundle id>`), its cookies (`~/Library/HTTPStorages/<bundle id>` and `.binarycookies`), where the windows were (`~/Library/Saved Application State/<bundle id>.savedState`) and the preferences file (`~/Library/Preferences/<bundle id>.plist`), for any Trek bundle id (release, dev or nightly).
- On a Mac, the iPhone updater: its folder (`~/Library/Application Support/dev.trek.phone-update`: a copy of the script, and the iPhone's name and installed version), the LaunchAgent that runs it every half hour (`~/Library/LaunchAgents/dev.trek.phone-update.plist`), and its log (`~/Library/Logs/trek-phone-update.log`).
- API keys and tokens in the system's secret store under `dev.trek.Trek` (the Keychain, Credential Manager, the keyring): every one the Keychain lists, and on Windows and Linux, whose stores can't list, every one Trek's settings name (each provider's key, MCP servers' secret headers and variables, added agents' secret variables, the plugins' seal key). A key saved by another build of Trek, which macOS won't let this one delete, is named after, with how to remove it in Keychain Access.

What stays: your projects and every file in them; Trek's worktrees of them (`worktrees/` in the data folder: your work, on `trek/…` branches; remove one in the Git tool or with `git worktree remove`) and Trek's checkpoint refs in their repositories (`refs/trek/…`); threads' folders without a project and the study folder (`~/Trek`); the agents' own history, settings and sign-ins, an agent's second sign-in Trek keeps (`accounts/` in the data folder) included; your skills switched off in Trek (`disabled-skills/`); Trek itself; and gists Trek made for shared links (delete them on GitHub). A profile in another folder (`TREK_DATA_DIR`, the verify app) deletes its own folder and nothing of the system's: its keys stay, as it shares the secret store with Trek's usual profile. A folder that could be someone else's (the home folder or one above it, a link, one with no "trek" in its name) is never emptied, and nothing is followed out of Trek's folders: a link in one is deleted as a link. What was open when it ran (Windows doesn't delete a file in use) is named, and tried again as Trek quits.

What was sent is a separate matter: see [Having your data deleted](https://trekdesktop.com/privacy/) for what PostHog keeps.

## The install id

A random UUID, made at the first yes. It's the event's `distinct_id`; nothing else about the install or the person is known. Every event sets `$process_person_profile: false` (PostHog makes no person profile) and `$geoip_disable: true` (no country or city from the address it came from). The PostHog project Trek's releases send to has *Discard client IP data* on (checked in its settings on 21 November 2026) and a one-year retention, so no address is stored; a build that sends to another project depends on that project's own settings. **Reset** in Settings › Privacy makes a new id and drops what was waiting under the old one.

## Events

Every usage event carries these properties:

| Property | Example |
| --- | --- |
| `$app_version` | `0.4.41` |
| `channel` | `stable`, `beta`, `nightly` |
| `$os` | `macOS`, `Windows` |
| `$os_version` | `26.1`, `11 (26100)` |
| `arch` | `aarch64`, `x86_64` |
| `$lib` | `trek` |
| `$process_person_profile` | `false` |
| `$geoip_disable` | `true` |

One more, only on the maintainer's own installs: `internal: true`, so the project's dashboards can tell the maintainer's use from everyone else's (there are no person profiles to tag instead). Trek adds it to every event it sends, feedback included, when `telemetry/internal` exists in the data folder (`~/Library/Application Support/dev.trek.Trek/telemetry/internal`, `%APPDATA%\trek\Trek\data\telemetry\internal`, `~/.local/share/trek/telemetry/internal`) or `TREK_TELEMETRY_INTERNAL=1` is set. Nothing in Trek makes that file. Everyone else's events never carry the property, not even as `false`.

| Event | When | Its own properties |
| --- | --- | --- |
| `install` | The first launch with a yes (once per data folder). | `set_up_before`: Trek was already set up there (an existing user counted for the first time, not a new install). |
| `app_opened` | A launch, at most once a day (and once more if Trek is still open the next day). | none |
| `app_updated` | The first launch of a new version. | `from_version`, `to_version` |
| `feature_used` | The day after: one per thing used that day. | `kind` (`agent`, `tool`, or with usage totals `action`), `name`, `count`, `day` (`YYYY-MM-DD`) |
| `tokens_used` | With usage totals, the day after: one per agent and model used that day. | `agent`, `model`, `day`, `input_tokens`, `output_tokens`, `cache_read_tokens`, `cache_write_tokens`, `api_cost_usd`, `reports`, `unpriced_reports` |
| `setup` | With usage totals, at most once a day. | `projects`, `threads`, `agents` (counts), `theme` (`system`, `night`, `paper`), `glass`, `phone` (whether each is on) |
| `$exception` | The launch after a crash (a Rust panic). | `$exception_list` (`type: panic`, the message), `$exception_level: fatal`, `location` (Trek's source file and line), `thread`, `backtrace` (at most 16,000 characters), `crashed_version` |
| `feedback` | The user sends feedback (no yes needed: sending it is the consent). | See below. |

`feature_used` names are Trek's own words, never anything typed:

- agents: `claude-code`, `codex`, `opencode`, `droid`, `acp:<registry id>` (`acp:cursor`), `direct:<provider>` (`direct:anthropic`, `direct:ollama`). An agent the user added as their own command is `acp:other`; a custom endpoint is `direct:other`. One count per message sent to it.
- tools (the tools panel): `git`, `explorer`, `terminal`, `browser`, `side-chat`, `simulator`, `iphone`, `plugin`. One count per opening.
- actions (usage totals only): `thread-started`, `sub-agent`, `handoff`, `study-learn`, `study-practice`, `note-created`, `turn-failed`, `turn-stopped`. One count each time.

`tokens_used` adds up what agents report at the end of each turn, on this computer, and sends the day's sums: never a thread, a project, a prompt or an answer. `agent` is named as in `feature_used`. `model` is the provider's own id for a model Trek has a price for (`claude-opus-5-5`), and `other` for anything else: a model the user named, a custom endpoint's, or one running on their computer. `api_cost_usd` is what those tokens would cost at the provider's API prices (the agent's own figure where it gives one, else Trek's price table on that day); it is not what anyone paid, since most people run agents on a subscription. `reports` is how many reports were added up, and `unpriced_reports` how many of them had no price, so their tokens are in the sums and their cost isn't. History imported from an agent's own files, and anything from before the yes, is never counted.

## Scrubbing

A crash report, and the log lines in feedback, go through `trek_telemetry::Scrubber` first:

- Secrets agents were given this run (`trek_core::session_secrets`) become `[NAME hidden]`; a panic's report is scrubbed of them when it's written, too.
- Anything shaped like a key or token (Anthropic, OpenAI, GitHub, Slack, AWS, Google, GitLab, npm, JWTs, `API_KEY=…`, `https://user:pass@…`, private keys) becomes `[redacted]` (the same matcher as Share's "Hide file paths and secrets").
- Email addresses become `[email]`.
- Web addresses (from 0.4.64): any `scheme://…` (the browser's pages, a `file://` path, one with a login in it) becomes `[url]`. The exception is an `http(s)` address whose host is one Trek or its model providers contact (`KNOWN_HOSTS` in `scrub.rs`: GitHub, the npm and Homebrew feeds, the agent registry, PostHog, ntfy, Hugging Face, the providers' API hosts, `localhost`): it keeps its scheme and host, never its path or query. The host alone says which of Trek's own requests failed, and where someone's browser went is theirs. Before 0.4.64 addresses were left in.
- A project's folder, and whatever path follows it, becomes `[path]`. So does any other absolute path, except the system's (`/usr/…`, `/opt/homebrew/…`, `/Applications/…`, `C:\Windows\…`); one under the home folder is `~/[path]`.
- Trek's own data and log folders become `[Trek data]` and `[Trek logs]`; a crate in cargo's registry is named from the crate (`gpui-pre-0.3.7/src/window.rs`).
- The home folder anywhere else is `~`.
- IP addresses (from 0.4.81) become the kind they are: `[lan ip]` (private, link-local, unique-local), `[tailnet ip]` (Tailscale's `100.64.0.0/10` and `fd7a:115c:a1e0::/48`) or `[ip]` (any other, which can say where someone is); a port after an IPv4 address stays. This computer's own (`127.0.0.1`, `::1`, `0.0.0.0`, `::`) stays. Only what parses as an address goes, so versions, times, Rust paths and MAC addresses stay (`scrub::ip_addresses`). Before 0.4.81 they were left in, and the phone server logs the address each phone and paired computer connects from, a public IPv6 one among them.
- The user's names (from 0.4.81): the login's (the home folder's own name, three letters or more, unless it names no one: `runner`, `admin`, `root`, …) becomes `[user]` anywhere, as a word; the names of the paired phones and computers (`Toby's iPhone`, and `Toby` in it), which the phone server logs, become `[name]` (`Scrubber::with_names`, from `privacy::scrubber`). A name that is only a model's (`iPhone`, `MacBook Air`) stays.
- A crash's message loses the text the panic quoted (from 0.4.64): Rust's own messages quote what they were working on between backticks (``… is not a char boundary; … of `<the text>` ``, up to 256 characters of it), which may be something the user wrote. A quoted span with a space in it, or longer than a name, is sent as `` `[text]` ``; a name (`Option::unwrap()`, `None`) stays (`scrub::without_quoted_text`).

## Crash and error reports: Sentry

From 0.4.81 (0.4.79-beta.1 in the beta channel), a yes (the same answer, the same switch in Settings › Privacy) also sends crash and error reports to [Sentry](https://sentry.io), project `trek-desktop` of the `toby-dok` organization, on its US ingest (`o4509690453753856.ingest.us.sentry.io`), from `trek_telemetry::crashes`. PostHog's `$exception` events go on as before. Settings › Privacy says so under "Where it goes".

What is sent:

- **Panics**, as they happen (Sentry's panic integration, beside the log file and `crash-reports/`): the message, the thread, and the stack as addresses in Trek's binary, which Sentry names from the symbols the release uploaded (docs/RELEASING.md, "Sentry").
- **`tracing` errors** as events: each place in the code once a run, at most 20 a run; the rest, and warnings, as breadcrumbs (at most 40) that go with the next event. Each keeps its message, its level and where in Trek's source it was logged; its fields are dropped (an error's `Rust Tracing Fields` keep only their `log.*` place, from 0.4.81: before that an error's own fields, such as a peer's address, went too), and a breadcrumb's message is cut at 200 characters. What an agent says (an error it returns, for one) is logged below a warning, so it stays in the local log.
- **Native crashes** (a signal such as a segmentation fault, an `abort()`, a Windows access violation) as stack traces of bare addresses: a crash reporter process (Trek's own executable again, `TREK_CRASH_REPORTER` set, named "Trek Crash Reporter") waits beside Trek while reports are on and writes a minidump of it when Trek crashes. **The minidump never leaves the computer**, since its stacks can hold anything the app had in hand: the reporter walks each thread's stack there, with the unwind tables of the libraries on disk, and sends only what crashed (`EXC_BAD_ACCESS / KERN_INVALID_ADDRESS`, `SIGSEGV`), each thread's id, name and return addresses (at most 64 threads of 128 frames), and the name, address range and build id of each library those addresses are in. No memory, registers, environment or command line. It deletes the dump once read. Sentry names the frames from the symbols the release uploaded.
- **Sessions** (release health): one per run, ended as an orderly exit when Trek quits, or as crashed by a panic, which gives the crash-free rate per release.
- With each: the app version (the release), the environment (`stable`, `beta`, `nightly` for what the release workflow built, `dev` for any other build), the OS and its version, the Mac or PC model and the architecture, and the Rust version.

What is not: no user, IP address, place or host name from the app (`send_default_pii` off; the server name and the device's name are removed, and from 0.4.81 the event's user is only an empty `geo`, below), no install id, no request, no source lines or variables, no attachment and no memory of the app. Every text in a report (messages, breadcrumbs, fields, tags) goes through the same scrubbing as PostHog's (above), then the user's names become `[user]`, and each is cut at 1,000 characters. File paths in frames and in the list of loaded libraries keep their shape with the home folder as `~` and the names as `[user]`.

When nothing is sent: everything in "When nothing is sent" above, a debug build, and a capture run (`TREK_SHOT_DIR`). A no, or **Delete all Trek data**, stops it at once: nothing more is captured, a send under way is stopped (what had gone has gone), what was queued before the no is dropped even after a later yes, and the crash reporter is stopped. The crash reporter reads the answer from `telemetry/state.json` again before it reports a crash and before each send. A `dev` build started with `TREK_SENTRY_DEV=1` reports whatever the answer and in the verify profile too, for proving it works; `TREK_SENTRY_TEST=panic` (a warning, an error and a panic naming a file in the home folder) or `TREK_SENTRY_TEST=abort` (a native crash) makes something to report eight seconds after it starts. A build from the release workflow ignores both.

The request itself reaches Sentry from the user's IP address, as any request does. Sentry's ingest (Relay) stores no address for a `native` event without one, but it looks up where the connection came from (country, region, city) for any event whose user has no `geo`, whatever `send_default_pii` or the SDK's `infer_ip` say: an event from 0.4.80-beta.1 (TREK-DESKTOP-7) has no IP address but a city. So from 0.4.81 every event's user is `{"geo": {}}` (`crashes::no_place`): one with a place, even an empty one, is left as it is. Keep the project's **Prevent Storing of IP Addresses** on as well (Settings › Projects › trek-desktop › Security & Privacy), as PostHog's discarding of addresses is. Sessions carry no address or user agent. The DSN in the code is a public client key: it can only send events.

## Feedback

Help › Send Feedback…, the command palette's "Send feedback…", and Settings › About and › Privacy open the form: what happened, the kind (bug, idea, other), an optional email for a reply, and **Include diagnostics** (on by default). The form says in a line what it will send and shows all of it on request before anything goes.

The `feedback` event:

| Property | |
| --- | --- |
| `kind` | `bug`, `idea`, `other` |
| `message` | What the user wrote. |
| `email` | Only if they gave one. |
| `diagnostics` | Whether diagnostics are included. |
| `recent_errors` | With diagnostics: up to 20 warning and error lines from the last two days' logs, scrubbed. |
| `log_tail` | With diagnostics: the last 200 lines of Trek's log, scrubbed, each cut to 400 characters. |

With diagnostics it also carries the version, OS and architecture properties above; without, none of them. With a yes to telemetry the `distinct_id` is the install id; otherwise it's a new random id each time, so feedback can't be tied to anything.

Without a key (or in the verify profile) the form says so, and its button copies the report instead. **Report a bug on GitHub** opens a new issue on `dokyit/Trek` with the message and diagnostics filled in (never the email: an issue is public), the log cut from its start to fit a link.

### On the iPhone

The iPhone app has the same form in Settings › Send feedback…. It sends the `feedback` event straight to PostHog (`$lib: trek-ios`, a new random id each time) with the project key it was built with: the `TREK_POSTHOG_KEY` and `TREK_POSTHOG_HOST` build settings, which the build's environment sets, become `TrekPostHogKey` and `TrekPostHogHost` in its Info.plist. Its diagnostics are the app's version, the iOS version and the architecture; it has no log to send. Without a key, and in the demo (`-TrekDemo YES`), nothing is sent and the button copies the report. The iPhone app has no usage data or crash reports.

Notifications through iCloud: the iPhone app saves one subscription (`trek-notes`) and one zone (`TrekNotes`) in the user's private CloudKit database, so Apple's push service shows the notes the Mac writes there, and its notification extension (`ios/TrekNotify`) reads each note's record to show the thread's names when they were sent, then saves an acknowledgement record. It also keeps one record named `phone` there, rewritten each time notifications through iCloud are set up, saying the device's model, its iOS version, the iCloud user id CloudKit gives Trek in that container, and the time: it's how the Mac knows a phone listens (and what both show to compare when notes don't arrive). Nothing else is stored, and nothing goes anywhere but the user's own iCloud. It asks for notification permission once a Mac is paired; Settings › Notifications › Through iCloud says whether it's on.

Threads on the device itself (`ios/Trek/Phone`, Settings › This iPhone, This iPad on an iPad): with Apple's on-device model (Foundation Models) nothing leaves the device; with Claude models, `PhoneProviders.swift` posts the thread's messages and pictures straight to `api.anthropic.com` under the user's own API key, which `PhoneKeys.swift` keeps in the Keychain (this device only, not synced, never sent to Trek or to a paired computer). The threads stay in the app's own folder (`PhoneStore`). The developer receives none of it, so App Store Connect's App Privacy doesn't list it; the site's privacy page says it, and the app asks first (`Model/Sharing.swift`).

What's typed, dictated or attached on the iPhone goes to the paired computer and from there to the agent chosen on it, so to that agent's provider when it is a cloud one; Trek has no server in that path. The app asks before the first message, and again before the first to a provider it hasn't named (`ios/Trek/Model/Sharing.swift`; the yes is kept with the wording's version, and Settings › Privacy and feedback withdraws it). Its privacy manifest is `ios/Trek/PrivacyInfo.xcprivacy`; `ios/README.md` has the App Store notes.

## Other hosts the app talks to

Apart from PostHog, and apart from the agents' and model providers' own servers (which receive what the user sends them, as in a terminal), Trek makes these requests. The privacy page on the site lists them in plain words; keep the two in step.

| Host | When |
| --- | --- |
| `github.com/dokyit/Trek/releases` (the update feed, `stable.json` or the channel's) and `api.github.com` (What's new) | Update check, every 15 minutes, on by default (Settings › Updates › Check automatically); the update is fetched in the background (Download automatically, on by default). |
| `registry.npmjs.org`, `formulae.brew.sh`, `raw.githubusercontent.com`, `api.github.com`, `community.chocolatey.org`, `downloads.claude.ai`, `x.ai`, `static.devin.ai`, `cursor.com`, `app.factory.ai` | Version checks for the agents' CLIs, at launch and every 12 hours, on by default (Settings › Updates); the hosts asked follow from the agents found. |
| `cdn.agentclientprotocol.com` and the binary URLs it names | The registry's list when Add agent opens (cached); a download when an agent is installed from it. |
| `nodejs.org`, `ffmpeg.martin-riedl.de`, `github.com/GyanD`, GitHub releases for yt-dlp | When the user sets up Node.js, ffmpeg or yt-dlp. yt-dlp then reaches the video's own site when an agent watches a YouTube or X link. |
| `huggingface.co` | The Windows dictation model, on the first click of the mic. |
| `github.com/stripe/link-cli` releases (and the host GitHub sends its downloads from) or, on an Intel Mac, `registry.npmjs.org` | Stripe's link-cli, pinned by SHA-256 (npm: by integrity), only when the user presses Connect on Settings › Connections › Link. It then reaches Link's own servers (`*.link.com`, `api.stripe.com`) for the sign-in, the wallet's limits and payment methods, and each purchase the user approves. |
| `clients2.google.com`, `edge.microsoft.com`, `clients2.googleusercontent.com` | A browser extension's download, when the user installs one; on a Mac, once a day while extensions installed from the Chrome Web Store are there, the store's update check for them (each one's id and version, as Chrome sends) and a newer version's download. |
| `ublockorigin.github.io`, `cdn.jsdelivr.net`, `curbengh.github.io`, `pgl.yoyo.org`, `github.com` and the host GitHub sends its downloads from (`objects.githubusercontent.com`, `release-assets.githubusercontent.com`) | On a Mac, the Browser's ad blocker (on unless turned off): uBlock Origin's default filter lists when each is due (the quick fixes daily, most every four days), and once, the uBlock Origin release Trek pins (its scriptlets and redirect resources; refused unless its SHA-256 is the one Trek pins). Nothing about the user or the pages they visit is sent: the requests are for the same files every user fetches. |
| `www.google.com` | The built-in Browser's start page asks for six sites' icons (`/s2/favicons`) when it opens; its address bar searches Google for text that isn't an address. |
| `cdn.jsdelivr.net` | Before 0.4.64, study question cards loaded KaTeX from it every time one was drawn; since then it is bundled (`crates/trek-assets/assets/katex`, served by the card's own origin at `/_trek/katex/`) and the card asks no host. |
| `cdnjs.cloudflare.com`, `fonts.googleapis.com`, `fonts.gstatic.com`, `tiles.openfreemap.org`, `unpkg.com` (the map card's pinned Leaflet and MapLibre files only) | What a `trek-html` page an agent writes may load without asking (`trek_core::artifact::net::OPEN_SOURCES`): hosts where nobody but the operator can see what was asked for. |
| A host you allowed on a page's card | Anything else a `trek-html` page tries to load is stopped, and its card asks: Allow once, Always allow (kept under Settings › General › Sites pages may load from) or Don't allow. A video an answer links from the web loads when you click Load video. A link in a page opens in your browser only when you click it. |
| Any `https` host | A note's remote images (fetched by the Mac, and by the iPhone itself). |
| The user's own iCloud (CloudKit, Apple's `*.icloud.com` and `*.apple-cloudkit.com`; then Apple's push service to the phone) | Phone notifications, off by default, to Trek on iPhone signed in to the same Apple Account as the Mac (`crates/trek-app/src/icloud.rs`). The Mac writes one small record per note into the user's **private** database in Trek's container (`iCloud.dev.trek.Trek`), which only that account can read; Trek has no server and no access to it. Apple can read the record's plain fields: the kind of news, in the words a note has with names off, the thread's id and the computer's id. The thread's and project's names go only when `push_names` is on, and then in CloudKit's encrypted fields, whose keys are in the user's iCloud Keychain: Apple can't read them, and the phone's notification extension decrypts them on the phone. The phone writes an acknowledgement record back, and keeps one record saying it listens (its model, iOS version, the container's user id for the account and when it last set up); the Mac deletes each note and its acknowledgement once acknowledged, or after ten minutes. Only Trek's Developer ID build can use it; any other build, or a Mac signed out of iCloud, doesn't. |
| `ntfy.sh` or the user's own server | Phone notifications, off by default. With iCloud working, ntfy gets each note too until the phone has acknowledged three iCloud notes in a row, then only those iCloud couldn't take; when the Mac and the phone are on different Apple Accounts, ntfy gets every note. A note says the kind of news and carries a `trek://` link; it names the thread and project only when the `push_names` setting is on (off by default). ntfy reads whatever is sent through it. |
| The browser's push service (`fcm.googleapis.com`, `web.push.apple.com`, `updates.push.services.mozilla.com`) | Web Push to the web remote, when the user turns its notifications on. Encrypted. |
| `accounts.google.com`, `oauth2.googleapis.com` and Google's Workspace MCP servers (`gmailmcp`, `drivemcp`, `docsmcp`, `sheetsmcp`, `slidesmcp`, `calendarmcp`, each `.googleapis.com`) | Only once the user adds one of Google's integrations (Settings › Connections). The sign-in opens in the user's browser and comes back to a loopback port (PKCE); from 0.4.81 it is as Trek's own Desktop app client (`mcp_catalog::GOOGLE`, project `trek-desktop-app`) unless the user saved one of their own. Tokens stay in the credential store; requests go from the computer to Google, answers to the agent that asked. The privacy page states the Limited Use terms (Google API Services User Data Policy): no advertising, no selling, no human reading, no AI training. |
| Microsoft's sign-in and Microsoft Graph (through Softeria's `ms-365-mcp-server`, run on the computer) | Only once the user adds Outlook, OneDrive, Excel, Teams or SharePoint: a device-code sign-in the server keeps on the computer. |

The web remote (`site/remote`) loads nothing from another host. Its dictation uses the browser's own `SpeechRecognition`, which in Chrome and on Android is the browser maker's cloud service. The site picks the page it sends at `/remote/` by the browser's User-Agent (an iPhone or iPad gets "Get Trek for iPhone" instead, `site/_worker.js`) and keeps nothing of it.

## Known gaps

- Error text an agent printed can still appear in `log_tail` and `recent_errors`, whatever it says (a thread title, a host name without a scheme). The form shows everything before it goes, and the privacy page says so.
- The one-year retention and the discarding of client IPs are settings of the PostHog project, not of the code (see "The install id"); the privacy page states them as they were found on 21 November 2026. Session replay and autocapture are off in the code (there is no SDK), but that project's own toggles for them were not looked at.

## Download counts

`./bin/agent-cli downloads` adds up the release assets' download counts on GitHub, per version and platform. With a PostHog personal API key in `~/.trek-bench/posthog-personal.key` it also asks PostHog for unique and active installs (installs seen, and those that opened Trek in the last 7 and 30 days).
