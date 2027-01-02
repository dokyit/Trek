# Trek Mobile

How Trek on a phone reaches Trek on a computer, and what it can do there. The computer's side is
`crates/trek-remote` and `crates/trek-app/src/remote/`. The iPhone and iPad app is `ios/`, the Android
app `android/`, and the web remote for a phone's browser `site/remote`
(see [The web remote](#the-web-remote-siteremote)). Most of this page says "the Mac" for the computer;
Windows and Linux serve the same protocol. Threads that run on the phone itself are in
[PHONE_STANDALONE.md](PHONE_STANDALONE.md).

## What it's for

Keep working on your projects away from the computer. The agents keep running there; the phone is
an **inbox and a remote, not an IDE**:

1. See every thread and its status (the same Pinned · Needs you · Working · Recent model as the
   desktop sidebar), across all agents.
2. Read transcripts: user turns, the agent's Markdown, grouped tool rows, file changes.
3. Send follow-ups (steer the running turn, or queue for after it) and start new threads.
4. Answer approvals, questions and plans. **Trek never answers on the user's behalf**: a request
   waits, on the Mac and on the phone, until a human decides. No timeouts, no defaults.
5. Stop a running turn.

What it doesn't do: browse or edit a project's files, open a terminal, unlock Full access, change
API keys, or change who may connect.

## Architecture

```
 iPhone (SwiftUI)                           Mac (Trek.app)
┌──────────────────┐   WebSocket (JSON)    ┌──────────────────────────────────────────────┐
│ TrekClient       │ ◄──────────────────► │ trek-remote::RemoteServer (tokio)            │
│  pinned TLS      │   LAN / Tailscale     │   pairing + per-device tokens                │
│ AppModel         │   wss://, pinned cert │   fan-out of HostEvents to subscribed phones │
│ Views            │                       │        │ RemoteHost trait (or ChannelHost)    │
└──────────────────┘                       │        ▼                                     │
                                           │ trek-app Workspace / Store / sessions        │
                                           └──────────────────────────────────────────────┘
```

- Trek runs a WebSocket server (`trek-remote`) inside the app process, **off by default**, turned on
  in Settings › Phone & Machines. Threads run as long as Trek does.
- The phone reaches the Mac on the same Wi-Fi, or anywhere over Tailscale (the tailnet address goes
  in the pairing code when Tailscale is up). No port forwarding, no Trek servers.
- It listens on every interface, port 7420 unless changed, and judges each connection by where it
  comes from and the address it reached (`remote/link.rs`): on "Wi-Fi", the local network and the
  tailnet; on "Tailscale", the tailnet alone. Any other is closed before TLS.
- Connections are `wss://` with a self-signed certificate generated once per Mac
  (`trek-remote/src/tls.rs`; kept as `identity.der`/`identity.key` beside the devices file, the
  key mode 0600, or on a released macOS build in the Keychain, where only Trek reads it). Its SHA-256
  fingerprint is in the QR code and the phone pins it; no CA is involved. Details in
  [TLS and pinning](#tls-and-pinning-phone-side).
- Plain `ws://` is served only by the demo host with `TREK_REMOTE_PLAIN=1` and by older builds. The
  phone uses it only after an explicit "Unencrypted connection" warning.
- Notifications go through the user's own iCloud on an iPhone (`crates/trek-app/src/icloud.rs`,
  `ios/TrekCloud`, `ios/TrekNotify`), through ntfy, or for the web remote through the browser's push
  service ([Web Push](#notifications-web-push)). What each sends is in [PRIVACY.md](PRIVACY.md).

## Pairing

1. Settings › Phone & Machines › **Show pairing code** shows a QR code and the same details as text.
   ```
   trek://pair?host=192.168.1.20:7420&code=K7Q2-9XMV&name=Sam%E2%80%99s%20MacBook%20Pro&hid=7f3c…&fp=b1380087…
   ```
   A Mac that answers at more than one address (its Wi-Fi and its tailnet) names the others in
   `alt`, comma-separated: `…&alt=100.101.1.2:7420&fp=…`. The phone dials `host` and each of them
   at once and pairs over the first to open (see [Finding the Mac](#finding-the-mac-phone-side)).
   `code` is 8 Crockford base32 characters (40 bits) shown as `XXXX-XXXX`: one use, valid 10
   minutes. After a wrong code, that address (an IPv6 one by its /64) waits 1 s before its next
   try, doubling with each wrong one up to 5 minutes (forgotten after 15 quiet minutes), so one
   device can't lock others out; 100 wrong attempts from everyone together burn the code. `fp` is the SHA-256 of the Mac's
   certificate (DER), 64 lowercase hex characters; the Mac also shows its short form beside the
   code: the first 16 hex characters, uppercased, as `ABCD-1234-EF56-7890`. A link without `fp` comes from a
   Mac serving plain `ws://`.
2. The phone scans it (or opens it as a deep link, or the user types host:port, the code and the
   short fingerprint). A link never pairs by itself: the phone first shows **"Pair with
   <name>?"** with the address and the short fingerprint to compare against the Mac's screen.
   On confirmation it connects over pinned TLS and sends `pair` with the code, its device id (a
   UUID kept in the Keychain) and its name ("Sam's iPhone").
3. The Mac answers `paired` with a fresh **device token** (32 random bytes, base64url) and shows
   "Sam's iPhone paired" with an Undo. The Mac stores only `sha256(token)`, the device's id,
   name, pairing time and last-seen time (`devices.json` in Trek's support folder).
4. Every later connection starts with `hello {device_id, token}`, pinned to the same
   certificate. Tokens are compared in constant time. Settings › Phone & Machines lists devices with last
   seen and a **Revoke** button; revoking drops the device's live connections at once.
5. **Several machines can be paired at once.** The phone keeps one connection per paired host and
   merges their threads into one list. Every thread and project id that enters shared phone state
   is qualified `"<hostId>:<id>"` (stripped again on the way out), so two machines' ids never
   collide; notifications carry `trek://open?thread=<id>&host=<hostId>` so a tap opens the thread
   on the right machine. Each pairing is forgotten on its own (Settings › Machines › Unpair);
   a pairing that fails or a link that drops leaves the others running. The phone's stored
   pairings are a JSON array in the same Keychain item — a record written by an older phone as a
   single object still reads as one pairing.

### TLS and pinning (phone side)

What `ios/Trek/Net/TrekClient.swift` does:

- **Default is TLS.** The phone connects to `wss://<host:port>/` with a `URLSession` whose delegate
  answers the server-trust challenge itself: first certificate of `SecTrustCopyCertificateChain`
  → `SecCertificateCopyData` → CryptoKit SHA-256 → compare with the pin. Match: `.useCredential`
  with `URLCredential(trust:)`. Anything else: `.cancelAuthenticationChallenge`. There is no CA or
  host-name check; the fingerprint is the whole trust decision. `pair` and `hello` are only sent
  once the socket is open, i.e. after the pin was checked, so a wrong server never sees the code or
  the token.
- **What is pinned.** From a QR code or link, the full `fp`. From typed pairing, the 16 hex
  characters the user entered (`ABCD-1234-EF56-7890`, case, spaces and dashes ignored) match any
  certificate whose fingerprint starts with them; the full fingerprint seen during that handshake is
  what gets kept. Scan the code when you can; when you type it, compare every character with the
  Mac's screen.
- **Storage.** The pin is stored with the paired Mac (where it answered last, its routes and the
  addresses it answered at before, device token, host name and id) as one Keychain item (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`), and every later `hello`
  connection is pinned to it.
- **A changed certificate is never trusted silently.** If the Mac answers with another
  certificate, the phone stops (no retries, no fallback to plain) and shows **"This Mac's identity
  changed"** with the paired and the presented short fingerprints and a **Pair again** button.
  Pairing against a wrong fingerprint fails with "That Mac's fingerprint is X, not Y. Nothing was
  sent to it."
- **Plain `ws://` only by explicit choice.** A link without `fp`, or typed pairing with the
  fingerprint left empty, shows an **"Unencrypted connection"** warning first; only "Pair without
  encryption" / "Connect without encryption" pairs over `ws://`, and the choice is stored with the
  Mac. While pairing, a TLS connection that fails its handshake (e.g. the Mac only speaks plain) is
  reported and stopped; a paired Mac's failed handshake (one cut off as Trek restarts) is retried.
  The phone never downgrades by itself. Records paired before TLS existed have no pin and
  keep using `ws://`; Settings shows them as **Unencrypted** with an open lock, connected TLS Macs as
  **Encrypted · pinned** with a lock and the short fingerprint.
- **App Transport Security.** `NSAllowsLocalNetworking` covers
  LAN and tailnet IP addresses, `.local` and bare host names. One exception domain, `ts.net`
  (Tailscale MagicDNS) with `NSExceptionAllowsInsecureHTTPLoads`, because ATS rejects a
  self-signed certificate on a fully qualified name even after the delegate accepted it; the pin
  still decides. Any other DNS name for the Mac
  won't connect; use its IP address.

## Security model

Trek runs agents with Full access on the same machine; a remote endpoint is a remote shell with
extra steps. So:

- **Every connection authenticates cryptographically.** Nothing is trusted for being local. An
  unauthenticated socket may send only `pair` or `hello`; anything else closes it. A connection that
  hasn't authenticated within 10 seconds is closed. At most 16 connections may be unauthenticated
  at once, 4 from any one address; before authenticating a connection may send 4 KiB (an upgrade
  request of up to 8 KiB aside), and more closes it.
- **Browsers are refused**: an upgrade request carrying an `Origin` header is rejected (403), so a web
  page (or an agent's browser) can't drive the server through the user's network position.
- **Off by default**; an explicit toggle, with the listening address shown.
- **Pairing codes** are short-lived, single-use and attempt-limited; tokens are random, stored hashed,
  per device and revocable.
- **Capabilities, not a remote shell.** A phone can't reach Full access unless the Mac has unlocked
  it (`settings.permissions.full_access_unlocked`), whichever way it asks (`set_prefs`, `new_thread`,
  `/permissions full`, `/access`, the default for new threads). It changes only an allowlist of
  settings (never the unlock, API keys, or who may connect and how), reads only changed files' diffs (not
  arbitrary files), runs no shell commands, and git work that would lose something (uncommitted
  changes, unmerged commits) is refused until the phone says `force`. "Allow for
  session" sits behind the approval card's ••• menu and the app requires the device owner first
  (LocalAuthentication `.deviceOwnerAuthentication`: Face ID / Touch ID, falling back to the
  passcode; no passcode set means it can't be sent). The Mac refuses it unless its own
  Settings › Phone & Machines allows it (`session_approvals`, off by default).
- **A rule outlasts a request.** Reading the user's permission rules and trying them is open to a
  phone; writing one (adding or removing a rule, an approval's "Add rule and allow") is refused
  unless the Mac's Settings › Phone & Machines lets phones write rules (`phone_rules`, off by default, and
  only the Mac can turn it on). The phone asks for the device owner before it adds an allow rule.
- **Approvals are read before they're allowed.** The card shows the whole command, wrapped and
  monospaced (long ones fold at about seven lines with "Show all", then scroll). Commands that look
  destructive (`rm -rf`, `git push --force`, `git reset --hard`, `sudo`, `curl … | sh`, `dd of=/dev/…`,
  `DROP TABLE`… see `ios/Trek/Model/CommandRisk.swift`) get a red "Looks destructive: …" line and
  Allow loses its prominent style, so Allow and Deny carry equal weight. A heuristic for the eye,
  not a sandbox.
- **Links don't act.** A `trek://pair` link (deep link or scanned) only opens a confirmation sheet.
- **Never auto-answer.** The server has no timeouts on approvals; the desktop keeps its "requests
  wait indefinitely" rule. The phone and the Mac show the same request; whichever answers first
  wins and the other's card resolves (`item` update with `state != pending`).
- Messages from an authenticated phone are capped at 8 MiB (photos come base64 in `send`); one
  connection per device (a new one replaces the old).

## Wire protocol (v1)

JSON text frames over WebSocket, one message per frame, `snake_case` keys, timestamps in unix
**milliseconds**. Every message is an object with a `"type"`. Requests from the phone may carry an
`"id"` (any string); the reply to it carries `"re"` with the same value. Unknown fields must be
ignored; unknown `type`s from the server are ignored by the phone, and the server answers unknown
client types with `error {code: "bad_request"}`.

The protocol version is an integer; `hello` and `pair` carry the phone's, `welcome` and `paired` the
Mac's. Mismatched majors get `error {code: "unsupported_protocol"}` and a close. Fields are only added
within v1.

### Handshake

Phone → Mac, first message, either:

```json
{"type":"pair","id":"1","protocol":1,"code":"K7Q2-9XMV","device_id":"6F1C…","device_name":"Sam's iPhone","app_version":"0.1.0"}
{"type":"hello","id":"1","protocol":1,"device_id":"6F1C…","token":"q3t…","app_version":"0.1.0","platform":"ios"}
```

`app_version` and `platform` (`ios` from the iPhone app; a machine sends its OS, `macos` or
`windows`) are optional. The Mac keeps the last of each with the device in `devices.json`, with
`connected` while the device is connected; the phone updater (`ios/scripts/phone-update.sh`) reads
them to tell the iPhone's install apart and to wait while Trek is open on it.

`platform` also says what kind of device it is, and that is settled when it pairs: `macos`,
`windows` or `linux` is a computer, anything else or none a phone. A later `hello` can name another
platform of the same kind; one of the other kind is ignored until the device pairs again. A phone
is served the requests listed in `PHONES` (`crates/trek-remote/src/protocol/device_kind.rs`). Any
other is refused by its `type`, before the rest of it is read, and the features that are only for
computers aren't in a phone's `features`. A request added to the protocol goes into one of the two
lists there; a test fails until it does.

`can` (optional, a list) says what this app does that an older one couldn't, where the Mac has to
know. `allow_muse`: it shows one of Muse's requests whole and can allow it, so Muse tells the person
to say yes there as well as on the Mac ([muse.md](muse.md), "What Muse hears"). It's kept with the
device, and replaced each time one connects.

Mac → phone:

```json
{"type":"paired","re":"1","protocol":1,"token":"q3t…","host":{"id":"7f3c…","name":"Sam's MacBook Pro","version":"0.3.2"}}
{"type":"welcome","re":"1","protocol":1,"host":{"id":"7f3c…","name":"Sam's MacBook Pro","version":"0.3.2"}}
```

`paired` authenticates the connection too (no second `hello` needed). Right after `welcome` or
`paired` the Mac sends a `snapshot`.

Both may carry `routes`, every `host:port` the Mac answers on as it is now, the pairing code's
first: `"routes":["192.168.1.20:7420","100.101.1.2:7420"]`. The phone keeps them with the paired
Mac and dials them all together with the others it knows (see
[Finding the Mac](#finding-the-mac-phone-side)): paired on the Wi-Fi, it reaches the Mac over
Tailscale away from home without pairing again. A certificate that doesn't match the pin is never
trusted. "This Mac's identity changed" shows when every address answers like that, or one that is
surely the Mac's does (its tailnet address, or one its own Bonjour record led to); a wrong
certificate at another Wi-Fi address is taken for another machine that has it on this network.
Older Macs send no `routes`.

Both may carry `features`, the optional requests this Mac serves; a phone offers only what's
listed, so an older Mac (no list) simply doesn't show them. The protocol version stays 1:

```json
{"type":"welcome","re":"1","protocol":1,"host":{…},"features":["search","sub_agents","snooze","mark_unread","delete","regenerate_title","use_reset","queue_action","attachment","background","icon","basecamp_v2","note_images","machines","note_files","queue_send","long_pictures"]}
```

| Feature | What it adds |
|---|---|
| `search` | the `search` request |
| `sub_agents` | sub-agents' threads: `unlisted` rows, `sub_agents[].thread_id`, `needs_thread` |
| `snooze` | `thread_action` `snooze` and `wake` |
| `mark_unread` | `thread_action` `mark_unread` |
| `delete` | `thread_action` `delete` |
| `regenerate_title` | `thread_action` `regenerate_title` |
| `use_reset` | `use_reset`: spend a Codex rate-limit reset |
| `queue_action` | change or drop a queued follow-up (rows carry `queued`) |
| `queue_send` | `queue_action` `send`, and who sent a queued message (`queued[].from`) |
| `attachment` | `attachment`: a message's images |
| `long_pictures` | `long` on `attachment`, `note_asset` and `media`: the part of a long picture to send |
| `background` | `background_output` and `stop_background` (rows carry `background_tasks`) |
| `icon` | `icon`: an added agent's or a project's icon |
| `basecamp_v2` | `basecamp` carries `totals`, `chart`, `projects`, `models` and `review[].needs_you` |
| `note_images` | `note_asset` and `add_note_image`: a note's pictures, and adding one |
| `note_files` | `note_file`: any other file kept with the notes (a PDF, a video), as it is, in pieces |
| `card_actions` | `card_action`: a `card`'s Merge, Resolve conflicts and Re-run |
| `update_phone` | `update_phone`, `phone_update` pushes and the snapshot's `release` |
| `media` | `media`: the files a thread's items name (an answer's images and links, a message's videos, what `watch_video` saw) |
| `limit_actions` | `thread_action` `resume_at_reset`, `cancel_resume`, `try_again`, `snooze_until_reset` (rows carry `pause`) |
| `context_card` | `context_card`, and `thread_action` `compact` |
| `turn_preview` | `turn_preview`: the confirmation's file list before an undo, retry or rewind |
| `consult` | `send.consult`: a message sent with consultants |
| `resume_interrupted` | a row's `cut_short`, and `thread_action` `resume_interrupted`, `dismiss_interrupted` |
| `uploads` | `upload_part` (answered with `upload_progress`), and `send.files` / `new_thread.files`: videos and files sent with a message |
| `machine_files` | `upload_part.from` and `.image`, `upload_progress.path`, image uploads attached as images, user items' `image_paths`: another Trek's attachments (0.4.61) |
| `side_chat` | `side_chat`: a thread's side chat found, or one started beside it (the phone's `/side`) |
| `sub_agent_view` | tool items' `sub_agent`, at-work rows' `call_id`, and `sub_agent` / `sub_agent_action`: a sub-agent opened from its row, stopped and sent a message |
| `secret_answer` | a row's `secret` while its thread waits for a secret, and `answer` with a `secret` response: another computer's Trek gives it (0.4.68; see "A secret from another computer") |
| `typing` | `typing`: a thread's agent started while its next message is typed (0.4.84) |
| `server_answer` | a row's `server` while a remote server asks the person something, and `answer` with a `server` response (0.4.82; see "What a server asks") |
| `bots`, `connections` | the Mac's Bots and Connections (see "Bots and Connections" below) |
| `phone_sign_in` | `phone_sign_in`: a connection's sign-in finished on the phone (see "Signing in to a connection on the phone"). Announced only over TLS, and not to the web remote |
| `agent_threads` | `agent_thread` and `agent_send`: threads another Trek's agents start and message here (0.4.84; see "Threads another computer's agents start"). Not for phones |
| `turn_diff` | `turn_diff`: what a turn did to one of its files (0.4.84; see "The rest of a turn") |
| `tool_output` | `tool_output`: a call's output whole, when its row has only the end of it (0.4.84; see "The rest of a turn") |
| `wake` | `wake_info`, `wake_peers`, `wake`, `in_use`, `wake_card`, and the pushed `awake`: a computer that's asleep woken by another on its network (see "Waking a computer") |
| `carry` | `carry_ask`, `carry_take`, `carry_state`, `carry_back`, `carry_piece`, `carry_done`, `carry_stay`, `carry_apart`: a thread's work moved from another Trek to this one, and back (see "Carrying a thread"). Not for phones |
| `schedules` | `schedule`: a bot's schedule run by another Trek (see "A bot's schedule on another computer"). Not for phones |
| `agent_sign_in` | `agent_sign_in`: an agent's own sign-in opened on this computer, asked for from a phone (see "Signing in to an agent from the phone") |
| `approval_about` | an approval's `about`: what its agent says the command is for (0.4.84, as the six below; see "Caught up in 0.4.84") |
| `usage_accounts` | `accounts` on a provider of `usage`: each account's plan and limits |
| `stay_reachable` | `stay_reachable` in `settings` and `set_settings`: the computer's sleep held off for its devices while it's plugged in |
| `turn_sign_in` | a row's `sign_in`: its last turn failed because its agent's login is gone |
| `fast` | fast mode: a model's `fast`, a row's `fast`, and `fast` in `set_prefs` and `new_thread` |
| `basecamp_waits` | `basecamp` carries `waits`: how long agents waited on the user, and in which threads |
| `last_selected` | `last_selected` in `settings` and `set_settings`: new threads start with what was last selected |
| `bot_chats` | `bot_chat`, `bot_send`, `bot_seen`, `bot_page`, and what each bot of `bots` says beside its state: Bots as chats (0.4.84; see "Bots as chats") |
| `bot_setup` | `bot_kinds`, `bot_edit`, `edit` in a bot's page, and `bot_hire`'s `project_id`, `gives`, `people` and `about`: a bot set up from a phone (0.4.84; see "Setting up a bot") |
| `designs` | `designs`, `design`, `design_picture`: the boards of Designs, looked at (0.4.84; see "Designs") |
| `pull_requests` | `pull_requests`, `pull_requests_close` and the pushed `pull_requests_changed`: the projects' pull requests, looked at (see "Pull requests") |
| `study` | `new_thread.study` (`learn`, `practice`, `quiz`, `solve`…): a study session started as the Mac's Study screen starts one, in the learner's study folder (`project_id`, `worktree`, `access` and `plan` don't apply). Its question cards arrive in answers as `trek-html` pages (`<meta name="trek-bare">`) whose `trek.send` posts the answer as the user's next message; the phone hands each the replies sent after it (`trek.replies`) so an answered card shows its answer again |

`use_reset` to `icon`, and `card_actions` to `consult`, `uploads`, `side_chat` and `sub_agent_view`, are described under "Keeping up with the
Mac" below, `basecamp_v2` under
Basecamp, `note_images` and `note_files` under Notes.

Names are added as features are (`trek_remote::feature`, `MacFeature` on the phone); a phone
ignores names it doesn't know. Failures: `error` with code `unauthorized` (bad or revoked
token), `pairing_failed` (wrong, used or expired code), `rate_limited`, then the socket closes.

`host_error` with a message is a "not now": the device is in the Mac's list, and Trek doesn't know
it put it there (its sealed record), so its owner is asked first (**Review** on the Mac). The phone
and the web remote show the message whole where the connection is said, keep it there through every
retry rather than "Connecting…" or "didn't answer", keep the pairing, and connect by themselves
once the owner has said it's theirs.

### Snapshot and thread updates (Mac → phone)

```json
{"type":"snapshot",
 "threads":[{
   "id":"01J…","title":"Fix the flaky auth test",
   "project":{"id":"p1","name":"trek-api","hue":212,"monogram":"TA"},
   "agent":{"key":"claude-code","name":"Claude Code"},
   "model":"claude-opus-5-5","model_label":"Opus 5.5",
   "run_state":"needs-you",
   "needs":{"kind":"approval","text":"Run `cargo test -p auth`"},
   "section":"inbox","unseen":true,"pinned":false,
   "branch":"fix/auth-flake","worktree":true,
   "activity":"Running cargo test","working_since":null,
   "updated_at":1791020400000,"additions":42,"deletions":7}],
 "projects":[{"id":"p1","name":"trek-api","hue":212,"monogram":"TA","branch":"main","is_repo":true}],
 "agents":[{"key":"claude-code","name":"Claude Code","default_model":"claude-opus-5-5",
            "models":[{"id":"claude-opus-5-5","label":"Opus 5.5"},{"id":"claude-sonnet-5-5","label":"Sonnet 5.5"}]}]}
```

- `run_state`: `idle` · `working` · `needs-you` · `failed` (Trek's `RunState`, kebab-case).
- `section`: `pinned` · `inbox` · `working` · `snoozed` · `settled` (Trek's `Section`). The phone
  groups by it: **Pinned**, **Needs you** (inbox threads that `needs` you, or failed), **Working**,
  **Snoozed** (with `snoozed_until`), **Recent** (the rest of inbox, then settled, newest first).
  A snoozed thread that raises its hand is reported as `inbox`.
- `needs`: present when the thread waits on the user. `kind`: `approval` · `question` · `plan` ·
  `failed` · `limit`; `text` is a one-line summary for the row.
- `project.hue`: degrees 0–359 (the desktop's project colour, chosen or derived from the name);
  `monogram`: the two-letter badge.
- `agent.key`: Trek's `AgentId::key()` (`claude-code`, `codex`, `opencode`, `droid`, `acp:cursor`,
  `direct:openai`…). `agent.logo` (rows, `agents[]`, everywhere an agent is named): the Mac's logo
  key, its `assets/logos/{dark,light}/<logo>.png` (`claude-code`, `codex`, `opencode`, `droid`,
  `grok`, `gemini`, `openai`, `anthropic`…); absent: a neutral glyph.
- `activity`: what a working thread is doing now ("Editing src/auth.rs"), else null.
- `agents[].default_model`: the model the Mac's model menu starts on for that agent (Opus 5.5 for
  Claude Code, else the first). Switching a thread's agent (`set_prefs {agent}`) moves it to that
  model, and its effort to the nearest the model takes.

Thread details, each optional and left out when there's nothing to say (older Macs send none):

```json
{"effort":"xhigh","effort_label":"Extra high","access":"auto","plan":false,
 "context":{"used":171000,"window":200000,"percent":85},
 "cost":{"label":"≈ $1.84 at API prices","billing":"plan","plan":"Claude Max","detail":"Included in your Claude Max plan"},
 "sub_agents":[{"agent":{"key":"codex","name":"Codex","logo":"codex"},"model":"Sol","title":"Review the theme tokens","state":"running","since":1791020300000},
               {"agent":{"key":"claude-code","name":"Claude Code","logo":"claude-code"},"title":"Find hard-coded colours","state":"running","since":1791020355000}],
 "background":["pnpm dev"],
 "branch":"trek/dark-settings","worktree":true,"base":"main",
 "git":{"changed":5,"ahead":1,"behind":2,"default_branch":"main"}}
```

- `context` and `cost` are the composer's context ring and the cost line under it, as the
  thread's session last reported them: present once the thread has been opened (on the Mac or by
  a phone's `subscribe`). `cost.label` is worded exactly as the Mac's: `$1.24` (billed per token),
  `≈ $1.24 at API prices` (a plan covers it), `12.3K tokens · price unknown`, `202K tokens · free`;
  `billing` is `plan` · `metered` · `local`, `detail` the Mac's tooltip.
- `sub_agents`: what the sidebar card's pill and tooltip count: Trek's sub-agents (with their
  `model`) and the agent's own (no `model`), `state` `running` · `needs_you` · `done` · `failed` ·
  `stopped`, `since` when it started (ms, to the second). `background`: the rest of what the agent
  runs in the background, by title, and `background_tasks` the same in full (since when, its last
  line, Stop; see `background` below). Both ride on the row whether a turn runs or not: a thread
  whose turn is over while a command or a dev server it started still runs is idle, with
  `busy_in_background: false` (nothing waits on a report), and these non-empty. That's the Mac's
  still sky dot on its sidebar row and its strip above the composer; the phone draws the same dot,
  a "Running" line under the title, and the strip. A row goes out again as soon as a task starts,
  ends or is asked to stop; its last line and clock refresh every few seconds.
- `shares_folder: true`: another thread (not one of its own sub-agents or siblings) has a turn
  under way in the same checkout while this one does: the composer's "Another thread is also
  editing this folder". Left out when not.
- `pause`: the thread is paused at a usage limit, as the limit bar over its composer shows it:
  `{"resets_at":1791030000000,"resume":false,"wrapped":false}`. `resets_at` (ms, `null` when
  unknown), `resume` (it carries on by itself at the reset: "Resume at reset" was chosen), `wrapped`
  (the agent wrapped up ahead of the limit: "Wrapped up before the limit"), `cleared` (sent only when
  true: the limit reset ahead of time, and `try_again`, shown as "Resume", goes on). Left out when it isn't
  paused. Its buttons are `limit_actions`, below.
- `offline_wait`: the network failed the thread's turn and Trek is trying again by itself:
  `{"retries_at":1791030000000}` (ms, when it tries next). The offline bar, with "Try now" and
  "Stop": `try_again` and `cancel_resume` of `limit_actions`. Left out otherwise. It isn't a `pause`
  and sets no `needs`: a client that doesn't know the field shows the thread as idle.
- `step`: `activity` in plain words for a glance, as the iPhone's Live Activity shows it: "Running
  the trek-remote tests", "Editing PhoneHost.swift", "Waiting for CI". Commands are read for what
  they do (the last link of a chain that isn't `cd`, the first stage of a pipe), files go by name;
  never a command line, a folder, a home path or an id (a long hex string or a UUID). A package
  runner (`npx`, `bunx`, `pnpm dlx`, `uvx`, `pipx run`…) goes by the tool it runs: "Running jev". Between tool calls, the agent's latest reasoning
  headline or "Thinking". `step_progress` (`{"done","total"}`): how far through its plan a working
  thread is, from its latest plan row this turn. Both left out when not working.
- `ask` (`{"request_id","detail"}`): `needs` is an approval of this thread's own: the request, and
  all of the command or file (at most 2 KiB), so it can be judged and answered from outside the
  thread (the iPhone's Live Activity). Answered with `answer`, as from the thread.
- `cut_short` (`{"state","how","waiting","asked","why"}`): its last turn was cut off when Trek closed
  and that isn't dealt with yet, as the Mac's bar over its composer says it. `state` is `offered`,
  `resuming` or `failed`; `how` says how its agent comes back. Gone once the agent is back at it.
- `interrupted`: its last turn was stopped before it finished (the person pressed Stop) and it
  hasn't taken another; left out otherwise. Another Trek whose agent started the thread tells
  that agent it was interrupted, not that it finished.
- `cut_left`: its last turn was cut off when Trek closed, the person dismissed the offer to resume it
  (`cut_short` is gone), and it hasn't gone on since; left out otherwise. A row that leads to it
  says "Interrupted", not "Finished". `interrupted` comes with it, for a Trek that doesn't know it.
- `busy_in_background`: its turn is over but it still waits on what it started (its sub-agents,
  its agent's own in the background, their reports on the way), so the Mac's sidebar keeps it at
  work, "Waiting". The Mac always sends it, `false` too; a row without it is from an older Mac,
  and the phone takes an idle row with nothing asked and sub-agents running as waiting.
- `branch` and `git` are left out for a thread in no project that works in a chat folder of its
  own: git doesn't serve it (`git_status` there is a `bad_request`, "This thread has no folder of
  its own").
- `base`: for a worktree thread, the branch it merges into (`branch` is the worktree's own).
- `git`: the folder's state as the Mac last read it (it reads it again on `git_status`).
- `snoozed_until`: when a snoozed thread wakes (ms).
- `started_by` / `continued_from`: for a thread another thread's agent started (`start_thread`),
  or that took another's work over (`handoff`), that thread's id. The phone shows "Started by …"
  over the transcript while the `thread_link` that says so isn't loaded.
- Sub-agents (`sub_agents` feature): a Trek sub-agent's entry carries its `thread_id`, which opens
  like any thread (`subscribe`, `answer`, `send`, `interrupt`: stopping it is what its Stop on the
  Mac does, and its parent hears it was stopped). Sub-agents' threads aren't in `threads` (on the
  Mac they show only under their parent): they come in `unlisted`, with `parent_id`, every one
  under a listed thread, done ones too. A thread whose sub-agent (at any depth) waits on the user
  says so as the Mac's card does, `"needs":{"kind":"approval","text":"Sub-agent needs you"}`,
  `"needs_thread":"<the sub-agent's thread>"`, and is in the `inbox` for it. The phone answers it
  from the parent, as the Mac does (`ThreadView::live_footer`): while the parent's thread shows, it
  subscribes to the `needs_thread` thread too, pins that thread's open request over the composer
  under "Sub-agent “…” is asking" with Open it, and sends the `answer` with the sub-agent's
  `thread_id`. No message of its own: a Mac that lists `sub_agents` already serves all of it.

Live changes:

```json
{"type":"thread","thread":{…same shape as in snapshot…}}
{"type":"unlisted","thread":{…same shape, "parent_id":"01J…"…}}
{"type":"thread_removed","thread_id":"01J…"}
```

A `thread` message is an upsert. `unlisted` is an upsert of a row the list leaves out: a
sub-agent's, or a thread a phone has open that isn't listed (found by a search, settled long ago).
A listed thread that drops out of the list while a phone has it open gets `thread_removed`, then
`unlisted`. Older phones ignore `unlisted`. The Mac may send a fresh `snapshot` at any time (it replaces
everything: projects and agents included).

#### A computer that sleeps

`{"type":"going_to_sleep"}` goes to every connected device as the computer's system is about to
sleep: the connection goes quiet because of that. It carries `power` as the snapshot does (below), as
it is at that moment, and comes again if a computer held awake through its sleep is unplugged. A
computer whose sleep pauses Trek (Windows'
Modern Standby) also has `"power":{"pauses":true,"on_battery":true}` in its snapshot, sent again as
it's plugged in or unplugged; others leave it out. The phone keeps it with the pairing, and says
"Went to sleep at 8:54 PM. Windows pauses Trek while it sleeps on battery. Press a key on it to go
on." where it would say it can't reach the computer, without "on battery" for one that's plugged in
([MULTI-MACHINE.md](MULTI-MACHINE.md), "Asleep, or paused"). Older phones ignore both.

`{"type":"awake"}` (feature `wake`) goes to those same connections once the system is fully awake, or
has stayed up after all. It isn't sent from the short spells in which a sleeping Mac answers the
network, unless somebody uses it there just after it said that it's going to sleep. A phone that
hears `going_to_sleep` from a computer with `wake` (and without `power.pauses`) leaves it alone: no
pings and no dials, only the open connection listened to for this message, which ends that
([MULTI-MACHINE.md](MULTI-MACHINE.md), "Waking a computer").

#### The Mac's look

The snapshot's `look` is how the Mac looks, for a phone whose Settings › Appearance says "Match
your Mac": the Trek theme in use, whole (a built-in, or the user's or an agent's own file from
`<data>/themes`), and the background art and where it shows. A new snapshot goes whenever it
changes. An older Mac has no `look` (the phone draws Trek's own look), and older phones ignore it.

With several computers paired the phone follows one of them, always the same: the one picked in
Settings › Appearance ("Match your Mac follows"), else the first paired (`AppModel.lookComputer`,
`LookStore.follow`). Which of them is connected, or shown on another screen, doesn't change it. Its
last look is kept with its host id, and the app opens in it. Another computer's look is never kept;
it's shown only on a phone that has kept none, until the followed one first answers.

```json
"look":{"theme":{"id":"journal","name":"Journal","description":"Warm paper, the conversation set in a serif, olive-ink accents.",
                 "mode":"light","ui_font":"sans","conversation_font":"serif","ui_size":15.0,"conversation_size":16.0,
                 "corners":1.25,"density":"roomy","motion":"calm",
                 "dark":{"accent":"#B7C77EFF","window":"#14110EFF","text":"#ECE4D8FF"},
                 "light":{"accent":"#56692AFF","on_accent":"#FFFFFFFF","window":"#FBF8F2FF"}},
        "background":"builtin:paintings/matterhorn","placement":"chat","dim":0.5}
```

- `theme`: `trek_core::themes::Theme` with its defaults filled in. `mode` is `dark`, `light` or
  `any`; fonts are `sans` (Inter), `mono` (JetBrains Mono NL) or `serif` (Spectral); `ui_size`
  and `conversation_size` are the Mac's points (Trek's own: 14 and 14.5); `corners` scales every
  radius (0 square, 1 Trek's); `density` is `compact`, `regular` or `roomy`; `motion` is `still`,
  `brisk`, `standard` or `calm`. `dark` and `light` hold the colours the theme sets, each
  `#RRGGBBAA` (`accent`, `on_accent`, `window`, `sidebar`, `surface`, `raised`, `text`, `muted`,
  `border`); what's missing is Night's or Paper's, and Trek's own sends none. Enumerations are
  strings: a value the phone doesn't know reads as the nearest it does.
- `background`: the art, only when it's one of Trek's own (`builtin:dawn`,
  `builtin:paintings/oxbow`, …; `crates/trek-app/src/backgrounds.rs`): a picture of the user's
  own stays on the Mac. `placement` is where it shows (`chat`, `sidebar`, `new_thread`; ASCII
  art is always `sidebar`), and `dim` how much the user dims it beyond what the text needs.

### Transcripts

Phone → Mac:

```json
{"type":"subscribe","id":"7","thread_id":"01J…","after_seq":null}
{"type":"subscribe","id":"7","thread_id":"01J…","after_seq":null,"limit":200}
{"type":"unsubscribe","thread_id":"01J…"}
```

`limit` (optional) is for long threads: a full transcript (`reset: true`) then holds only the last
`limit` items (`i…`), each turn's changed files after its end (`c…`, not counted), and every open
request (`r…`, always), with `"more":true` when earlier items were left out. Replies to an
`after_seq` the Mac can serve have only what changed since (and no `more`), whatever the `limit`.

One answer carries at most 1,000 changed items (`MAX_CATCH_UP`) and about 2 MB of items
(`MAX_ANSWER`, `crates/trek-remote/src/protocol.rs`), far below the 16 MB a phone's socket takes in
one message: past it the connection would end. When more changed, the reply is the thread's end,
whole (`reset: true`, `more: true`). An end or a page that is larger is cut to its newest items, with
`more: true`; a single item is always sent.

Mac → phone, the reply (`reset: true` replaces the phone's copy; `false` appends to it; the Mac
answers with `reset: true` whenever it can't serve `after_seq`, e.g. after a rewind):

```json
{"type":"transcript","re":"7","thread_id":"01J…","reset":true,"seq":118,"items":[ …items… ]}
```

then, while subscribed, upserts by `id` (a new id appends; a known id replaces in place, e.g.
streaming text growing, a tool finishing, an approval resolving):

```json
{"type":"item","thread_id":"01J…","item":{ …item… }}
{"type":"transcript_reset","thread_id":"01J…"}
```

`transcript_reset` tells the phone to `subscribe` again. The Mac sends it for two reasons and
doesn't say which: the thread was rewound or rewritten (its transcript got shorter, or more than 1,000
of its items changed at once, as when a card moves down a long thread), or the phone fell behind on
events and missed some (a slow connection: every subscribed thread gets one, with a fresh
`snapshot`). The phone tells them apart from the page that comes back
(`ThreadStore.fit`, `ios/Trek/Model/ThreadStore.swift`): it compares the items that stand in order
on both sides (not requests, which the Mac puts at a page's end, nor `changes`), and where they
overlap each pair must be the same item, not only the same id, since ids are positions and a
rewind hands the old ids to new items (a message's text and time, a tool's `call_id`, a turn end's
time, how an answer starts). A page that lines up and reaches at least as far as what the phone
holds continues it: the earlier pages the reader scrolled back to stay, and so does their place.
Anything else is a rewrite: everything is replaced and the list is drawn at the latest. The same
goes for a `transcript` reply with `reset: true` to a `subscribe` with `after_seq`.

Earlier items come in pages, oldest last-asked first; a read, so it never waits behind an action:

```json
{"type":"transcript_before","id":"8","thread_id":"01J…","before":"i340","limit":200}
{"type":"transcript_page","re":"8","thread_id":"01J…","items":[ …i140…i339, with their c… items… ],"more":true}
```

`before` is an item id (`i<n>`, or `c<n>`: up to and with `i<n>`); the page holds the `limit` (at
most 500, and about 2 MB) items just before it, in order, with their turns' changed files, and `more` says whether
still earlier ones exist. Unknown ids answer `not_found`. Items in a page are as they are now, with
the seq they were last sent with. A page that arrives after the transcript was rewritten is for a
transcript that no longer is: the phone drops it and asks afresh at the next scroll to the top. The Mac only follows items some phone was sent: an `item` may
still arrive for an id earlier than the phone's first (another phone paged further back); a phone
that doesn't hold it can drop it (paging it in brings it as it is).

`seq`s carry on across subscriptions, also after the last phone let go of the thread: re-subscribe
with `after_seq` to get only what changed since. A phone or a Trek whose connection ends before that
is answered asks for the thread's end (`after_seq: null`) on the next one. And a connection that keeps ending within ten seconds of its
`welcome` is made again less and less often. They start at the time the Mac first served the
thread (in µs), so a seq from before Trek restarted gets the transcript whole.

Every item has `id` (stable, Trek's item id), `seq` (per-thread, increasing; an update gets a new,
higher seq), `at` (ms or null) and `kind`:

```json
{"id":"a1","seq":1,"at":1791020000000,"kind":"user","text":"The auth test is flaky, find out why","images":0}
{"id":"a2","seq":2,"at":null,"kind":"reasoning","text":"Let me look at the test first…"}
{"id":"a3","seq":3,"at":null,"kind":"tool","call_id":"toolu_1","tool":"read","title":"Read","detail":"src/auth/session.rs","status":"done","output":"","added":null,"removed":null}
{"id":"a4","seq":4,"at":null,"kind":"tool","call_id":"toolu_2","tool":"edit","title":"Edit","detail":"src/auth/session.rs","status":"done","output":"","added":12,"removed":3}
{"id":"a5","seq":5,"at":null,"kind":"tool","call_id":"toolu_3","tool":"command","title":"Run","detail":"cargo test -p auth","status":"running","output":"   Compiling auth v0.1.0…","added":null,"removed":null}
{"id":"a6","seq":6,"at":null,"kind":"assistant","text":"The race is in **`refresh()`**…","streaming":false}
{"id":"a7","seq":7,"at":null,"kind":"approval","request_id":"r1","title":"Run command","detail":"rm -rf target/","state":"pending"}
{"id":"a8","seq":8,"at":null,"kind":"question","request_id":"r2","questions":[{"header":"Scope","question":"Fix only the test, or the session code too?","options":[{"label":"Test only","description":"Smallest change"},{"label":"Both","description":"Fix the race"}],"multi":false,"secret":false}],"state":"pending","answers":null}
{"id":"a9","seq":9,"at":null,"kind":"plan","request_id":"r3","markdown":"1. …","state":"pending"}
{"id":"b1","seq":10,"at":1791020400000,"kind":"turn_end","took_secs":95}
{"id":"b2","seq":11,"at":null,"kind":"notice","text":"Switched to Full access"}
{"id":"b3","seq":12,"at":null,"kind":"error","text":"Interrupted"}
{"id":"b4","seq":13,"at":null,"kind":"limit","text":"5-hour limit reached","resets_at":1791030000000}
{"id":"b5","seq":14,"at":null,"kind":"handoff","from":"Claude Opus 5.5","to":"Codex GPT-6"}
{"id":"b6","seq":15,"at":null,"kind":"thread_link","link":"started","thread_id":"01K…","title":"Fix the cache","agent":{"key":"codex","name":"Codex","logo":"codex"},"state":"working","open":true}
{"id":"c10","seq":15,"at":1791020400000,"kind":"changes","files":[
   {"path":"README.md","status":"modified","added":31,"removed":54},
   {"path":"docs/quick-start.md","status":"renamed","from":"docs/getting-started.md","added":4,"removed":2},
   {"path":"docs/img/docker.png","status":"deleted","added":0,"removed":0,"binary":true}],"added":35,"removed":56}
```

- `changes`: the files a turn changed, right after its `turn_end` (`c<n>` follows `i<n>`), with
  totals. `status`: `added` · `modified` · `deleted` · `renamed` (with `from`); `binary` files have
  no line counts. It may arrive a moment after the turn end (worked out from the turn's
  checkpoints), and may be replaced as the Mac learns more.

- `tool`: `command` · `read` · `edit` · `search` · `web` · `agent` · `other` (from the row title,
  like the desktop's `tool_kind`). `status`: `running` · `done` · `failed` · `denied`. `output` is
  truncated by the Mac to its last 4 KiB; `output_len` is then the whole's length in bytes (0.4.84;
  left out when `output` is all of it). `added`/`removed`: line counts for file changes.
  `interrupted: true` goes with `failed` for a call that was cut off (0.4.84).
- `approval.state`: `pending` · `allowed` · `allowed_for_session` · `denied` · `resolved` (the agent
  moved on by itself). `question.state`: `pending` · `answered` · `resolved`, with `answers` once
  answered. `plan.state`: `pending` · `approved` · `rejected` · `resolved`. One answered, on the
  Mac or from a device, says how and stays where it was asked, in a transcript read again too
  (0.4.84), until Trek quits on the Mac (32 a thread at most); an answer to a secret question goes as
  dots. The phone keeps what it answered itself when a page comes without it.
- `user.images`: the number of attached images, fetched with `attachment`.
- `user.videos`: the videos the message attaches (`@clip.mov`, as the Mac's composer sends a
  file), absolute paths on the Mac that exist; the Mac plays them under the message. Fetched with
  `media`. Left out when none.
- `turn_end.verified`: the turn ran the project's verification CLI (the turn being the items after
  the previous turn's end): the Mac's "Verified" (`passed: true`) or "Verification failed" badge,
  with the `commands` that ran it, newest last, at most 5, each cut to about 200 characters.
  `{"kind":"turn_end","took_secs":95,"verified":{"passed":true,"commands":["verify-trek check"]}}`.
  Left out when the project has no verification skill or the turn didn't run it.
- `handoff.from_agent` / `to_agent`: the two agents as rows name them (`key`, `name`, `logo`,
  `icon`); `from`/`to` stay their names as the handoff said them.
- `tool.watch`: a finished `watch_video` call (whatever its prefix: `mcp__trek-video__watch_video`,
  `trek-video_watch_video`, `watch_video`) whose answer names its manifest: what it watched, as
  the Mac shows it under the row.
  `"watch":{"source":"clip.mov","video":"/Users/me/web/clip.mov","duration":12.5,"frames":[{"t":0.0,"path":"/…/videos/x/f0.jpg"}]}`.
  `video` (`null` once it's gone) and each frame's `path` are files on the Mac, fetched with
  `media`; frames that are gone are left out.
- `thread_link`: a row that opens another thread, as the Mac's lineage rows (`trek_core::lineage`).
  `link`: `started` (this thread's agent started it, `start_thread`) · `continued_in` (this
  thread's work went on there, `handoff`) · `started_by` · `continued_from` (where this thread
  came from; first in its transcript). `title` and `agent` are the thread's now (its title when
  it was made, once it's gone); `state` (`working` · `needs_approval` · `paused` · `finished` ·
  `failed`) only for `started` and `continued_in`, as it was when the item was sent: the phone
  reads the thread's own row when it has it, which is live. `interrupted: true` goes with
  `finished` for one a quit or a crash cut off that nobody has picked up since. `open: false`: it was archived or
  deleted. Macs before this sent these as a `handoff` or `notice` with the title quoted; older
  phones leave `thread_link` out, as any kind they don't know (that text couldn't open anything).
- `notice.said`, `error.said` (Trek 0.4.84): the message `text` is the English of, by its key in Trek's catalog
  and its arguments, which another Trek shows in its own language (docs/LOCALIZATION.md). Left out
  when the words aren't Trek's, or don't fit beside `text`.
- `notice.paper` (Trek 0.4.84): the notice stands for a Paper card, and this is the card: `file`,
  `file_id` and `page` (what "Open in Paper" opens), `frames` (`id`, `name`, `width`, `height`,
  `shot`: a picture on the Mac, fetched with `media`; at most 24), `loading`, `problem`,
  `created_ms`. A client that doesn't draw it shows the notice's `text`.
- `card`: a live card for work the agent pushed out, as the Mac's transcript draws it
  (`pr_card.rs`): a pull request it opened, watches or merges (`kind: "pr"`), a workflow run it
  watches (`run`), a release (`release`). It is sent again under the same id whenever it moves on
  (its `phase`, checks, jobs, conflicts, a merge in flight); each tick compares what the phone
  would read, so a card `gh` keeps rewriting unchanged sends nothing. `key` is stable for the card
  in its thread (a PR's url, `release-<version>`, a run's id) and is what `card_action` names.
  `phase`: `creating` · `open` · `checking` · `conflicted` · `ready` · `merging` · `merged` ·
  `closed` · `releasing` · `published` · `passed` · `failed`; checks' and jobs' `state`: `queued` ·
  `running` · `pass` · `fail` · `skipped`; a check that was cancelled is `skipped` with
  `cancelled: true` (another Trek reads it; the phone goes by `step`). Times are ms (0 or missing:
  not known yet): the phone
  keeps a running job's and run's clock going between updates. `actions` lists the buttons the
  card shows on the Mac right now (`merge` · `resolve` · `rerun`). Every field may be missing;
  unknown kinds, phases and states read as `other`/`skipped`. Macs before this sent a card as a
  `notice` with its one line ("Pull request #128 · Merged"); older phones leave `card` out, as any
  kind they don't know.

```json
{"id":"i40","seq":90,"at":null,"kind":"card","card":{"key":"https://github.com/o/r/pull/128","kind":"pr","phase":"conflicted","title":"Refresh sessions in the auth middleware","number":128,"url":"https://github.com/o/r/pull/128","head":"feat/session-refresh","base":"main","commits":3,"history":[{"title":"Add session refresh tests","oid":"d29f50a","author":"jordan","committed_ms":1791020000000}],"added":128,"removed":36,"checks":[{"name":"clippy","state":"pass"}],"conflicts":["src/middleware.ts","src/auth.ts"],"created_ms":1791019700000,"phase_at_ms":1791020000000,"actions":["resolve"]}}
{"id":"i41","seq":91,"at":null,"kind":"card","card":{"key":"run-1234567890","kind":"run","phase":"checking","title":"CI","number":1234567890,"url":"https://github.com/o/r/actions/runs/1234567890","head":"main","subject":"Side chat","event":"push","stages":[{"label":"Clippy","state":"pass","started_ms":1791020000000,"ended_ms":1791020250000},{"label":"Test (Windows)","state":"running","started_ms":1791020000000}],"started_ms":1791020000000}}
```

### Actions (phone → Mac)

All are acknowledged with `{"type":"ack","re":"<id>"}` or answered with an `error`.

```json
{"type":"send","id":"9","thread_id":"01J…","text":"Also add a regression test","mode":"steer"}
{"type":"new_thread","id":"10","project_id":"p1","agent":"codex","model":"gpt-6","text":"Add rate limiting to /login","worktree":true}
{"type":"answer","id":"11","thread_id":"01J…","request_id":"r1","response":{"kind":"approval","decision":"allow"}}
{"type":"answer","id":"12","thread_id":"01J…","request_id":"r2","response":{"kind":"questions","answers":[{"question":"Fix only the test, or the session code too?","answer":"Both"}]}}
{"type":"answer","id":"13","thread_id":"01J…","request_id":"r3","response":{"kind":"plan","approve":false,"feedback":"Skip step 3"}}
{"type":"interrupt","id":"14","thread_id":"01J…"}
{"type":"mark_seen","thread_id":"01J…"}
{"type":"typing","thread_id":"01J…"}
{"type":"ping","id":"15"}
```

- `answer` with `{"kind":"secret","value":"…"}` (feature `secret_answer`, Trek 0.4.68) gives a
  secret the thread's agent asked for; without `value` it declines. See "A secret from another
  computer" below.
- `answer` with `{"kind":"server","answer":{…}}` (feature `server_answer`, Trek 0.4.82) answers what
  a remote server asks; without `answer` the card is closed and nothing is done. See "What a server
  asks" below.
- `send.mode`: `steer` (inject into the running turn) · `queue` (deliver after it). On an idle thread
  both just start a turn. The Mac's own follow-up setting applies when omitted.
- Trek's own commands work in `send` as typed on the Mac (`/permissions edits`, `/usage`, `/context`,
  `/cost`, `/model`, `/consult sol high: …`, `/restate …`); the Mac's reply arrives as a `notice`
  item. Full access needs the Mac's unlock however it's asked for (the notice says so). `/new` and
  `/clear` don't move the Mac's window: the ack asks the phone to open its new-thread sheet,
  `{"type":"ack","re":"9","open":{"screen":"new_thread","project_id":"p1"}}`. A thread can start
  (`new_thread`) with `/consult` or `/restate`; the other commands are for a thread under way.
- `new_thread` acks with `{"type":"ack","re":"10","thread_id":"01J…"}`; the thread then arrives as a
  `thread` message. `model` null = the project's or agent's default. `worktree` is a request; a
  project that isn't a git repo runs locally.
- `decision`: `allow` · `allow_for_session` · `deny`. `"read": true` beside it says the whole request
  was there to read when it was answered (opened in full, or short enough to be). Allowing what
  Muse asks for needs it (docs/muse.md); from an app that doesn't send it, the Mac refuses with
  `bad_request`.
- `mark_seen` has no `id` and no answer worth waiting for. The Mac counts a thread unread when it
  changed after it was last seen, and a turn that ends is a change unless the thread is on the
  Mac's own screen, so once when the thread opens isn't enough: a thread being read on the phone
  turned unread as its turn ended. The phone sends it again while the thread's screen is the one in
  view and the app is in front: when its row arrives unread, when its turn ends, when items come in
  outside a running turn, and once when the app comes back to the front on it or a sheet over it
  closes. At most one every 2 s for a thread, with one more at the end of that gap for what
  happened meanwhile (`SeenPolicy`, `ios/Trek/Model/SeenPolicy.swift`). Never from the background,
  nor for a thread under another's screen.
- `typing` (feature `typing`) says a message for the thread is being written, so the Mac starts its
  agent, or makes ready what has gone cold, before the message comes. It holds the thread's id and
  nothing of what's typed, and starts no turn. No `id`, no answer worth waiting for; at most one
  every 20 s for a thread, none while a turn runs. Muse needs a tap for it, as for `mark_seen`.
- The phone waits for an answer to what it sends with an `id`, and not for ever
  (`ReplyTimeout`, `ios/Trek/Model/Protocol.swift`): 20 s for something read (`subscribe`,
  `transcript_before`, the lists and statuses), 60 s for an action's ack, 180 s where bytes move
  (`upload_part`, `media`, `attachment`, a note's files and pictures, a message with pictures or
  files) or the Mac may work for minutes (`git_push`, `git_commit`, `git_switch`, the worktree
  actions, `turn_action`, `new_thread`, `update_phone`). After that whoever asked hears an error
  made on the phone ("<Mac> didn't answer.", with "Check that it went through before trying
  again." for anything that isn't a read); the request isn't sent again by itself. A reply that
  arrives later finds no one waiting, except a `transcript`, which is applied whenever it comes.
  A reply the phone can't decode fails its request at once with the same kind of error. A
  `subscribe` that fails, or isn't answered, for a thread the phone has nothing of shows "Couldn't
  load this thread" with the reason and Try again, where it used to spin.
- `thread_action`: what the sidebar's thread menu does.

  ```json
  {"type":"thread_action","id":"20","thread_id":"01J…","action":{"kind":"pin"}}
  {"type":"thread_action","id":"21","thread_id":"01J…","action":{"kind":"rename","title":"Fix the parser"}}
  {"type":"thread_action","id":"22","thread_id":"01J…","action":{"kind":"snooze","preset":"tomorrow"}}
  {"type":"thread_action","id":"23","thread_id":"01J…","action":{"kind":"snooze","until":1791100800000}}
  {"type":"thread_action","id":"24","thread_id":"01J…","action":{"kind":"delete"}}
  {"type":"thread_action","id":"25","thread_id":"01J…","action":{"kind":"delete","confirmed":true}}
  ```

  Kinds: `pin` · `unpin` · `settle` · `unsettle` · `archive` · `rename {title}`, and where the Mac
  lists them, `snooze` · `wake` · `mark_unread` · `regenerate_title` · `delete`. `snooze` takes one
  of the Mac's presets, worked out on the Mac in its time zone (`hour` "For 1 hour", `three_hours`,
  `tomorrow` "Until tomorrow morning", 9:00, `next_week`), or `until` (ms; a time past is
  `bad_request`). `wake` brings a snoozed thread back now. `regenerate_title` writes a title as the
  Mac's menu does (the row brings it; `bad_request` for a thread with no message yet). `delete`
  asks first, as the Mac does: without `confirmed` nothing happens and the answer is `conflict`
  with the Mac's confirmation text ("The thread and its transcript are deleted from Trek. This
  can't be undone. Its sub-agent is deleted with it, and stopped.", for a worktree of its own
  what it would lose); sent again `confirmed`, it's deleted (a worktree of its own goes with it,
  no more uncommitted changes than were counted then; if the worktree can't go, the thread stays
  and the answer says why).
- `turn_action`: what a turn's footer and a message's actions do on the Mac, after its
  confirmation:

  ```json
  {"type":"turn_action","id":"16","thread_id":"01J…","item_id":"i412","action":"undo","restore_files":true}
  {"type":"turn_action","id":"17","thread_id":"01J…","item_id":"i412","action":"retry","model":"gpt-6"}
  {"type":"turn_action","id":"18","thread_id":"01J…","item_id":"i412","action":"fork"}
  {"type":"turn_action","id":"19","thread_id":"01J…","item_id":"i405","action":"rewind"}
  ```

  `undo` · `retry` (optionally with another of the agent's `model`s) · `fork` take the item that
  ends a turn (its `turn_end`; a turn that failed, hit a limit or was interrupted ends with that
  `error`/`limit`/`notice` instead). `rewind` takes one of the user's messages (`user`) and goes
  back to just before it; `fork` of a message forks from just before it, as the message's own fork
  button does. `restore_files` (default `true`) also puts the files back as they were when the
  message was sent, when Trek has a checkpoint for it. Acks: `undo` and `rewind` carry the message
  taken back, for the composer (that's "Edit"): `{"type":"ack","re":"16","text":"Fix the parser"}`;
  `fork` the new thread, `{"type":"ack","re":"18","thread_id":"01K…"}` (and `text`, from a
  message); `retry` a plain ack. The Mac's screen doesn't move. Refused, with the Mac's words, as
  `bad_request`: while a turn runs ("Stop the running turn to undo" / "…to retry" / "…to rewind"),
  a turn no message of the user's started ("This turn didn't start from a message of yours"), an
  item the action doesn't take; `not_found` for an unknown thread, item or model.
- `ping` → `{"type":"pong","re":"15"}`. The Mac also sends WebSocket pings every 20 s.

### Everything else the Mac has (phone → Mac, answered with a reply of its own)

Reads (`usage`, `basecamp`, `notes`, `note`, `git_status`, `git_diff`, `git_branches`, `commands`,
`settings`) may be answered out of order with what the phone sends after them; actions keep their
order. A Mac too old for one answers `bad_request` ("Unknown message type").

**Usage**, as the Mac's Usage card shows it: the providers it shows, in its order (three at most,
picked on the Mac; `picked` says whether by the user or by Trek). Asking refreshes it as opening
the card does: the agents at most every 30 s, Devin every 10 min; the Mac waits up to 15 s for
them, and `loading` says one hadn't answered yet. A provider whose
limits weren't read lately says when the oldest was (`as_of`); a limit read well before the others,
as the last answer left it out, says so itself (`as_of` in it), and a phone that shows that leaves out
the provider's. Numbers over an hour old that couldn't be read again come with an `error` that says
how old they are. One with no limits to show says what Trek recorded today (`today`); `no_limits` when it
said it has none; `resets` are Codex's granted rate-limit resets, which `use_reset` spends.

```json
{"type":"usage","id":"1"}
{"type":"usage","re":"1","providers":[{"agent":{"key":"claude-code","name":"Claude Code","logo":"claude-code"},"plan":"Claude Max",
  "limits":[{"label":"5-hour limit","percent":42.0,"resets_at":1791030000000,"window":"5h"},{"label":"Weekly · Opus","percent":64.0,"resets_at":1791370000000,"window":"7d"}]},
  {"agent":{"key":"codex","name":"Codex","logo":"codex"},"plan":"ChatGPT Pro","limits":[…],
   "resets":[{"id":"rc-1","title":"Full reset (Weekly + 5 hr)","expires_at":1791800000000}]}],"picked":false}
```

**Basecamp**, worked out off the main thread as the Mac's is, worded as it words it:

```json
{"type":"basecamp","id":"2","range":"today"}
{"type":"basecamp","re":"2","range":"today","greeting":"Good evening, Monday 5 October","title":"Today's trek","updated_at":1791020400000,
 "review":[{"thread_id":"t","title":"Fix the flaky test","status":"needs_you","label":"Approval","agent":{…},"project":{…},"additions":4,"deletions":1,"updated_at":…,"unseen":true}],
 "narrative":[{"kind":"text","text":"You sent "},{"kind":"strong","text":"18 prompts"},{"kind":"text","text":" across "},…,
              {"kind":"project","text":"trek-api","project":{…}},{"kind":"model","text":"Claude Opus 5.5","agent":{…}}],
 "summary":{"prompts":18,"threads":4,"turns":20,"agent_secs":3720,"agent_time":"1h 2m","tokens":182000,"failed":1,
            "top_project":{"project":{…},"prompts":12,"tokens":90000},"best_model":{"agent":{…},"label":"Claude Opus 5.5","tokens":140000,"turns":9,"share":77}},
 "profile":{"buckets":[{"value":12.5,"label":"2–3 PM","line":"2–3 PM · 4 prompts · 12m of agent time","prompts":4,"agent_secs":750,"tokens":3000},…],
            "summit":14,"now":20,"now_at":0.86,"line":"Peak at 2 PM","total":"18 prompts","ticks":[{"at":0.25,"label":"6 AM"},…]},
 "tiles":[{"kind":"best_model","label":"Your best model","figure":"Claude Opus 5.5","note":"77% of tokens · 9 turns","agent":{…}},
          {"kind":"tokens","label":"You used","figure":"182K tokens","note":"≈ $1.28 at API prices today","sparkline":[0.0,0.1,…,1.0]},
          {"kind":"plan_left","label":"Left on Claude Max","figure":"36%","note":"Weekly · Opus · resets in 4d","agent":{…},"percent":36.0,"resets_at":…}]}
```

`range`: `today` · `week` · `all`. `empty: true` with `invitation` when nothing happened in the
range. Bucket `value` is agent minutes when turns were timed, else prompts; `line` is what the Mac
shows over a hovered stretch. Tile kinds: `best_model` · `worked_most_on` · `tokens` (with
`sparkline`, tokens so far 0–1 a stretch) · `agent_time` (failed turns in its note) · `plan_left`
(one per agent reporting limits, `percent` left).

With `basecamp_v2`, the reply also carries Basecamp as the Mac draws it now, from the same
`Summary` its screen computes (`basecamp::summary`): the totals row, the chart of turns, and the
tables by project and by model, most tokens first (none of them when `empty`). Review rows say
which are listed under **Needs you** (`needs_you`: a request, a failure, a sub-agent waiting, a
pull request whose checks fail, as the inbox counts them); the
rest are **Needs review**, their `label` saying what holds a paused one ("Paused until 3 PM"). The
older fields stay for phones from before it; a phone that knows `basecamp_v2` draws the new ones
(the Mac's own Basecamp no longer shows the narrative, profile or tiles).

```json
{"type":"basecamp","re":"2","range":"today",…,
 "review":[{"thread_id":"t",…,"status":"needs_you","label":"Approval","needs_you":true},{"thread_id":"u",…,"status":"paused","label":"Paused until 3 PM"}],
 "totals":{"threads":4,"turns":20,"tokens":182000,"tokens_label":"182K","cost":"$1.28","failed":1,"agent_secs":3720,"agent_time":"1h 2m"},
 "chart":{"step":"hour","bars":[{"label":"2 PM–3 PM","turns":4,"tokens":12000,"line":"2 PM–3 PM · 4 turns · 12K tokens"},…],
          "ticks":[{"bar":0,"label":"12 AM"},{"bar":6,"label":"6 AM"},{"bar":12,"label":"Noon"},{"bar":18,"label":"6 PM"}],"turns":20,"total":"20 turns"},
 "projects":[{"label":"trek-api","project":{…},"threads":3,"turns":16,"tokens":150000,"tokens_label":"150K","cost":"$1.02","failed":1},
             {"label":"No project","threads":1,"turns":4,"tokens":32000,"tokens_label":"32K","cost":"—","failed":0}],
 "models":[{"label":"Claude Opus 5.5","agent":{…},"threads":4,"turns":20,"tokens":182000,"tokens_label":"182K","cost":"$1.28","failed":1}]}
```

`cost` is what the range cost at API prices, "—" when none of it has a price; `agent_time` "<1m",
"42m", "1h 2m". `chart.step` is what a bar covers (`hour` today, `day` this week, `day`, `week` or
`4 weeks` for all time: "Turns per hour"); `line` is what the Mac shows over a hovered bar, `ticks` the axis
labels under their bars, `total` the turns top right. A model row's threads count a thread under
each model it used, so they may add up to more than `totals.threads`.

**Notes**, the Mac's markdown files (`notes/` in Trek's data folder; deleting moves one to
`notes/Deleted/`). The Mac's Notes screen reads them again when a phone changes one.

```json
{"type":"notes","id":"3"}                         → {"type":"notes","re":"3","notes":[{"id":"0192…","title":"Groceries","preview":"milk bread","modified":1791020400000}]}
{"type":"note","id":"4","note_id":"0192…"}        → {"type":"note","re":"4","note":{"id":"0192…","title":"Groceries","body":"Groceries\n- milk","modified":1791020400000}}
{"type":"create_note","id":"5","body":"Groceries"} → note
{"type":"save_note","id":"6","note_id":"0192…","body":"…","modified":1791020400000} → note (conflict: it changed on the Mac since)
{"type":"delete_note","id":"7","note_id":"0192…"} → ack
```

A note's pictures are files in `notes/attachments/`, linked as `![alt](attachments/<name>)`
(`trek_core::notes::add_image`). With `note_images`, `note_asset` sends one as a JPEG fitting
`max_px` (2048 at most), as `attachment` does a message's (and, with `long`, a long one); only `attachments/<name>` (or
`./attachments/<name>`) is served: an absolute path, `..`, a subfolder or a symlink out of the
folder is `bad_request`. `add_note_image` keeps a photo (JPEG or PNG, base64, 10 MB at most) there
and answers with its link and the line to put in the note; the note itself is the phone's to save.

```json
{"type":"note_asset","id":"8","note_id":"0192…","path":"attachments/3f2a….png","max_px":1024}
  → {"type":"note_asset","re":"8","note_id":"0192…","path":"attachments/3f2a….png","mime":"image/jpeg","data":"/9j/…","width":1024,"height":640}
{"type":"add_note_image","id":"9","note_id":"0192…","data":"/9j/…","name":"Whiteboard"}
  → {"type":"note_image","re":"9","note_id":"0192…","path":"attachments/8c1e….jpg","markdown":"![Whiteboard](attachments/8c1e….jpg)"}
```

The phone draws a line that's only pictures as the pictures (a tap shows them full screen,
stepping through the note's others), fetches `https:` ones itself, and names a file elsewhere on
the Mac in a placeholder; Write's format bar has a photo button that puts the line at the cursor.

Any other file the Mac keeps there (a dropped PDF or video, linked `[name](attachments/<name>)`)
comes with `note_files` as it is on disk, a piece at a time: `note_file` asks for `length` bytes
from `offset` (a mebibyte at most, `trek_remote::MAX_NOTE_FILE_CHUNK`, and that when `length` is
missing), and `note_file_chunk` carries them as base64 with the file's whole length and its type
from the extension. The phone asks for the next piece at `offset` + what came until it has
`total`; an empty piece is the end, an `offset` past it `bad_request`. Paths are checked as for
`note_asset` (no `note_id`: the folder is the notes', whichever note links the file).

```json
{"type":"note_file","id":"10","path":"attachments/9c1e….pdf","offset":0,"length":1048576}
  → {"type":"note_file_chunk","re":"10","path":"attachments/9c1e….pdf","offset":0,"total":2500000,"bytes_b64":"JVBERi0x…","mime":"application/pdf"}
{"type":"note_file","id":"11","path":"attachments/9c1e….pdf","offset":1048576,"length":1048576} → the next piece
```

On the phone a line that's only such a link is a card (`NoteFileCard`): a PDF shows its first page
with its name and page count and opens full screen in PDFKit; an MP4, M4V or MOV shows its first
frame with a play badge and plays in a sheet; anything else (WebM too, which AVPlayer can't play)
is a chip that opens in Quick Look. The file is fetched into the app's caches (`NoteFileStore`:
one file per link, named by the SHA-256 of its path, so a link in two notes is one download;
trimmed to 200 MB, least recently opened first), with a progress ring; a PDF or video up to 24 MB
is fetched as the card appears, a bigger one on a tap (its first piece kept, so the tap carries
on). A file already there opens without the Mac; one that isn't, from a Mac without `note_files`
or with none connected, is a plain "On your Mac" card. Threads have no such hook: an agent's
files in a transcript are paths in its project, not files kept with the notes, and a message
carries only its images (`attachment`).

**Git** for a thread's folder (its worktree, for one in a worktree) or a project, as the Mac's Git
panel does it; git runs off the Mac's main thread.

```json
{"type":"git_status","id":"8","thread_id":"t"}    (or "project_id":"p1")
{"type":"git_status","re":"8","is_repo":true,"branch":"trek/fix","default_branch":"main","ahead":2,"behind":0,"has_upstream":false,
 "files":[{"path":"src/a.rs","status":"modified","added":12,"removed":3},{"path":"tests/new.rs","status":"untracked","added":18,"removed":0}],
 "worktree":{"branch":"trek/fix","base":"main","uncommitted":1,"merge_blocked":"1 file isn't committed yet. Commit or revert it first.","unmerged":2},
 "can_switch":false,"switch_blocked":"This thread works in a worktree: trek/fix stays checked out there. Merge it into main instead."}
{"type":"git_diff","id":"9","thread_id":"t","path":"src/a.rs"}   → {"type":"git_diff","re":"9","path":"src/a.rs","diff":"diff --git …","truncated":false}
{"type":"git_commit","id":"10","thread_id":"t","message":"Fix the race"}   → ack (commits everything, as the panel does)
{"type":"git_push","id":"11","thread_id":"t"}                               → ack
{"type":"git_branches","id":"12","project_id":"p1"}  → {"type":"git_branches","re":"12","current":"main","default_branch":"main","branches":["main","dev"]}
{"type":"git_switch","id":"13","project_id":"p1","branch":"dev"}            → ack
{"type":"worktree_merge","id":"14","thread_id":"t"}                         → ack, or conflict saying why (the Mac's words)
{"type":"worktree_remove","id":"15","thread_id":"t","delete_branch":false,"force":false} → ack, or conflict saying what would be lost
```

- A diff is only served for one of the folder's changed files, cut at 256 KiB (`truncated`).
- `git_switch` takes a local branch only, and is refused (`conflict`) in a worktree thread or while
  a thread works in that folder (`can_switch`/`switch_blocked` say so beforehand).
- `worktree_remove` without `force` is refused when it would lose uncommitted changes, or (with
  `delete_branch`) commits the base doesn't have: the message is the Mac's confirmation text ("1
  uncommitted change in the worktree would be lost. trek/fix has 2 commits that main doesn't
  have."). Sending it again with `force` is the user agreeing; no more uncommitted changes go than
  were counted then. The thread carries on in the project folder, as on the Mac.
- `worktree_merge` merges into the base in the project folder (and settles the thread when the
  Mac's settings say so); blocked merges answer `conflict` with the reason.

**Slash commands**, as the composer's `/` picker lists them for the thread: Trek's own first
(`trek: true`), then the agent's commands, skills and agents in its folder.

```json
{"type":"commands","id":"16","thread_id":"t"}
{"type":"commands","re":"16","thread_id":"t","commands":[{"name":"permissions full","description":"No prompts and no sandbox","kind":"command","trek":true},
  {"name":"compact","description":"…","kind":"command"},{"name":"frontend-design","description":"…","kind":"skill"}]}
```

**Settings** the phone may see and change (an allowlist; one value the Mac won't take refuses the
whole change):

```json
{"type":"settings","id":"17"}
{"type":"settings","re":"17","default_agent":"claude-code","default_effort":"high","default_access":"auto-accept-edits","follow_up":"steer",
 "notifications":"banner_and_sound","push":{"enabled":true,"when":"away","server":"https://ntfy.sh","topic":"trek-…",
 "topic_url":"https://ntfy.sh/trek-…","subscribe_url":"ntfy://ntfy.sh/trek-…"},"auto_settle_days":3,"theme":"system","full_access":false,"session_approvals":false}
{"type":"set_settings","id":"18","default_agent":"codex","default_model":"gpt-6","default_effort":"high","default_access":"auto",
 "follow_up":"queue","notifications":"banner","push":true,"push_when":"always","push_server":"https://ntfy.example.com",
 "new_push_topic":true,"auto_settle_days":7,"theme":"paper"}       → settings, as they are now
```

- `default_model: ""` goes back to the agent's default; `default_access: "full-access"` needs the
  Mac's unlock. `full_access` and `session_approvals` are read-only: the Mac alone decides whether threads may run with Full access, and whether a phone may answer a request with `allow_for_session` (off by default; refused then with `bad_request`, and the phone hides the option). Anything that outlasts one request is the Mac's to grant. Turning `push` on makes a topic the first time.
- With the Mac's default agent on Last selected, `default_agent`, `default_model` and
  `default_effort` are what was last picked in its composer, or on a phone or another
  computer for one of its threads (`set_prefs`; a `new_thread` doesn't say whether what it names
  was picked); setting any of them fixes the default.
- `resume_interrupted` (resume by itself at launch the threads a quit or crash cut off) and
  `continue_on_other_account` (carry on by itself on another account of the agent at a usage
  limit) are booleans in both, missing from an older Mac (the phone then hides them).
- `push_server` must be an `https://` address (the Mac's own settings may still name an `http://`
  one).
- `push_test: true` sends a test notification once the rest is changed (refused while `push` is
  off): what the phone's "Send a test" does.
- ntfy: `topic_url` opens the topic in ntfy's web app. `subscribe_url` (`ntfy://<host>/<topic>`,
  `?secure=false` for an `http://` server) is ntfy's subscribe link, documented for its Android
  app only; the iOS app registers no
  URL scheme or universal links, so no link can subscribe it. On an iPhone: copy the topic, then
  in ntfy tap +, paste it (and pick "Use another server" for one that isn't ntfy.sh).

**Search**, as the Mac's sidebar search finds threads: titles as typed (a substring, and the
full-text index's word prefixes, accents folded), then messages (from three letters a word), the
best match in each thread. Every thread the sidebar's search lists can come back, settled long ago
or a sub-agent's, with its whole row, so the phone can open it (`subscribe`; its row then comes as
`unlisted` while it's open). `limit` defaults to 50, at most 200.

```json
{"type":"search","id":"19","query":"refresh race","limit":50}
{"type":"search_results","re":"19","query":"refresh race","results":[
  {"thread":{…a row…}},
  {"thread":{…a row, "parent_id":"01J…"…},"snippet":"…two concurrent refreshes race on the token…","ranges":[[19,28],[32,36]]}]}
```

A title match has no `snippet`; a message match has an excerpt on one line, `ranges` the matched
words in it as `[start, end)` in characters (Unicode scalar values).
### Keeping up with the Mac (optional requests, listed in `features`)

What the Mac's own screens added after the first phones. Each is additive: rows and items carry
new fields only when there's something in them, and a Mac that doesn't list a feature answers
its requests `bad_request`.

**`use_reset`**: Codex's "Use reset" on the Usage card (the phone asks first, with the Mac's
words: "Your rate limits reset right away. The credit is spent and can't be returned."). The
`ack` comes once it's spent; usage is read again then. `not_found` for a reset that's gone,
`host_error` with Codex's reason when it fails.

```json
{"type":"use_reset","id":"1","credit_id":"rc-1"}   → ack
```

**`queue_action`**: the follow-ups a thread holds ride in its row, in order: those sent while a
turn runs (they go one a finished turn), then those waiting for a usage limit to reset
(`reset: true`). Text is cut at 16 KiB. The phone drops one (`remove`: it comes back in
`ack.text`, for the composer, as the Mac's ✕ hands it back to its own) or changes its words in
place (`edit`; its photos stay). `index` counts among those with the same `reset`, and `text` is
the message as shown: if the queue moved on meanwhile, `conflict`. With `queue_send`, `send` sends
one now: into the running turn, or as a turn of its own (`conflict` with the reason when it can't
go yet, as for one that waits for a limit). A message another thread's agent sent carries that
thread's name in `from`: it can be sent or removed but not edited, and its text doesn't come back,
since it was never the user's draft.

```json
row: "queued":[{"text":"then write the docs"},{"text":"","images":1},{"text":"leave the release script","from":"Plan the release"},{"text":"carry on","reset":true}]
{"type":"queue_action","id":"1","thread_id":"t","index":2,"text":"leave the release script","action":{"kind":"send"}}   → ack
{"type":"queue_action","id":"2","thread_id":"t","index":0,"text":"then write the docs","action":{"kind":"remove"}}   → {"type":"ack","re":"2","text":"then write the docs"}
{"type":"queue_action","id":"3","thread_id":"t","index":0,"reset":true,"text":"carry on","action":{"kind":"edit","text":"carry on, then stop"}}  → ack
```

What was sent *into* a running turn rides in the row's `steers` until its agent has read it, and
only then is in the transcript; one its turn ended on unread goes in the transcript there. Sent in a
side chat, the editor's chat or a bot's, or by a peer whose `send` doesn't say `shows_steers: true`
(a phone, or an older Trek), it's in the transcript at once, and in `steers` from two seconds after. `says` is what to show, in words ("Waiting for gh run watch 4711 to
finish", "Read at its next step"); an older Trek also sends one just read, with `read: true`. With
`send_now`, `queue_action` `read_now` (by `text`; `index` says nothing) stops the step it waits
behind if that can't be left running, so that it's read now; `conflict` if it's been read already. A computer on an older Trek sends none.

```json
row: "steers":[{"text":"use the staging key instead","says":"Waiting for linear wait_for_issue to finish","send_now":true}]
{"type":"queue_action","id":"4","thread_id":"t","index":0,"text":"use the staging key instead","action":{"kind":"read_now"}}  → ack
```

**`attachment`**: a message's images (a `user` item's `images` is how many), one at a time, as a
JPEG that fits in `max_px` a side (2048 at most, the default) and ~3 MB (a bigger one is sent
smaller); transparency goes on white. The phone asks for thumbnails at 480 and for its full-screen
view at 2048, and keeps them in memory.

A **long picture** (over 2.6 times as tall as it's wide, and 240 pixels across or more: a page's
full-length screenshot, not a phone's screen) fitted in a square is too narrow to read. `long` beside
`max_px`, here and in `note_asset` and `media`, says which part of one to send, and `max_px` is then
the most it may be **wide**: `top` is its top, as tall as it's wide, with `cut: true` in the reply
(what a thread and a note show); `whole` is all of it, at most 16,000 pixels tall, 12 million in all
and ~3 MB (what the full-screen view scrolls through), compressed harder before it's made narrower.
Any other picture comes as without it. A Mac from before `long` ignores it and sends the picture
fitted, and a phone from before it doesn't ask. The web remote asks for it, and draws a long picture as
one, only where `long_pictures` is served.

```json
{"type":"attachment","id":"4","thread_id":"t","item_id":"i12","index":0,"max_px":480}
{"type":"attachment","re":"4","thread_id":"t","item_id":"i12","index":0,"mime":"image/jpeg","data":"/9j/…","width":480,"height":160}
{"type":"attachment","id":"5","thread_id":"t","item_id":"i12","index":1,"max_px":480,"long":"top"}
{"type":"attachment","re":"5","thread_id":"t","item_id":"i12","index":1,"mime":"image/jpeg","data":"/9j/…","width":480,"height":480,"cut":true}
```

**`background`**: what a thread's agent runs in the background, in full in its row
(`background` still lists their titles): kind (`shell` · `monitor` · `other`), the last line it
printed, since when, whether its output can be read and whether it can be stopped.
`background_output` asks the agent for the end of the output (the last 400 lines, 64 KiB at
most) and answers once that's in (or after 1.5 s, with what was read before); the phone asks
every 2 s while it shows it, as the Mac's popover does. `stop_background` is the strip's Stop
(the row says `stopping` until the agent has).

```json
row: "background_tasks":[{"id":"b1","kind":"shell","title":"pnpm dev","line":"ready on :5173","since":1791020000000,"readable":true,"stoppable":true}]
{"type":"background_output","id":"5","thread_id":"t","task_id":"b1"}  → {"type":"background_output","re":"5","thread_id":"t","task_id":"b1","output":"…"}
{"type":"stop_background","id":"6","thread_id":"t","task_id":"b1"}    → ack
```

**`icon`**: an agent added on the Mac (`acp:<id>`, no `logo`) carries `icon`, a hash of its
registry icon; a project with an icon chosen on the Mac (a Lucide one, or a picture) carries one
in its `project` refs and in the snapshot. `icon` sends it as a 96 px PNG; `template` means a
shape to draw in the phone's colour (the text colour for an agent, the project's ink on its fill),
otherwise a picture cropped to fill. The phone keeps them on disk by hash, so a new hash (another
icon, a changed file) fetches it again.

```json
{"type":"icon","id":"7","agent":"acp:mistral-vibe"}   (or "project_id":"p")
{"type":"icon","re":"7","agent":"acp:mistral-vibe","hash":"0f3a…","png":"iVBORw0K…","template":true}
```

**`card_actions`**: a `card`'s buttons, as the Mac's own: `merge` (`gh pr merge --merge
--delete-branch`, the card says `merging` meanwhile), `resolve` (the thread's agent is asked to
merge the base in, resolve and push; the card counts the files down), `rerun` (`gh run rerun
--failed` on a failed run or release workflow). Acked once started; the card's next update says
how it goes. `not_found` for a card that isn't in the thread, `conflict` for one that doesn't offer
that button any more (it moved on meanwhile). The phone asks before it merges.

```json
{"type":"card_action","id":"8","thread_id":"t","key":"https://github.com/o/r/pull/128","action":"merge"}   → ack
```

**`update_phone`** (Updating the iPhone app): only for an app built from source; one from the App
Store or TestFlight updates there and never asks. Signed with a free Apple ID, it can't update
itself; the Mac builds it and installs it over USB or Wi-Fi (`ios/scripts/phone-update.sh`). The
Mac's Settings offer that only where it's in use: the updater's LaunchAgent is installed, or a
build was put on an iPhone from that Mac.
The snapshot's `release` is the newest Trek the Mac knows of: a stable release its updater found
and hasn't installed yet (it does when Trek quits), else its own version, with the first line of
the release notes when the Mac has them (an older Mac has no `release`: the phone compares with
`host.version`). A phone older than that offers "Trek <version> is available" (Update now, Later).
`update_phone` asks the Mac to build and install it now, at `version` when that's a newer release
than the Mac's, and is answered with `ack` once it has started (a run already going counts).
`phone_update` pushes go to every phone, since installing closes the app that asked (iOS ends a
running app it replaces; the Mac opens it again when it can): `building`, `installing`, `installed`,
or `failed` with a `message` in plain words. A Mac that can't build it (no Xcode: Windows) doesn't
list the feature.

```json
snapshot: "release":{"version":"0.4.28","note":"Phone: an Update now button"}
{"type":"update_phone","id":"8","version":"0.4.28"}   → ack
{"type":"phone_update","state":"building","version":"0.4.28"}
{"type":"phone_update","state":"failed","message":"Your Mac couldn't reach the iPhone: plug it in or join the same Wi-Fi"}
```

**`media`**: a file one of the thread's items names, as the Mac's transcript shows it: an image
or file an answer links (`![…](target)`, `[…](target)`), a video a message attaches
(`user.videos`), what `watch_video` saw (`tool.watch`'s `video` and frames), a Paper card's
pictures (`notice.paper`), or a picture an answer names in code (`` `out/shot.png` ``, only with
`max_px`: made anew, never the file's bytes). `path` is absolute
or relative to the thread's folder, as the link writes it (`file://` and `%20` as the Mac reads
links). Any other file is refused, however it's spelled (`..`, a symlink, `/etc/hosts`): `not_found`
"That file isn't part of this thread". An image (png, jpeg, gif, webp, heic, tiff, bmp, by
extension or bytes) asked for with `max_px` comes back whole in one reply as a JPEG that fits in
`max_px` a side (64 to 2048; a long one's part with `long`, as `attachment`) and ~3 MB, with `width`/`height`, `offset` 0 and `total` the bytes
sent; one the Mac can't decode (HEIC) comes as it is, in pieces. Anything else comes in raw
pieces, as `note_file`: `length` from `offset` (1 MiB at most, and when missing), `total` the
file's size, `mime` from the extension (`video/mp4`, `video/quicktime`, `image/png`, …); the phone
asks for the next piece at `offset + length` until it has `total`. A read: it never waits behind an
action.

```json
{"type":"media","id":"1","thread_id":"t","path":"out/shot.png","max_px":1024}
{"type":"media","re":"1","thread_id":"t","path":"out/shot.png","mime":"image/jpeg","offset":0,"total":48213,"bytes_b64":"/9j/…","width":1024,"height":640}
{"type":"media","id":"2","thread_id":"t","path":"/Users/me/web/clip.mov","offset":1048576}
{"type":"media","re":"2","thread_id":"t","path":"/Users/me/web/clip.mov","mime":"video/quicktime","offset":1048576,"total":5242880,"bytes_b64":"AAAA…"}
```

**`limit_actions`**: the limit bar over a paused thread's composer (the row's `pause`), as
`thread_action` kinds: `resume_at_reset` (it carries on by itself once the limit resets; the row's
`pause.resume` turns `true`), `cancel_resume` (calls that off; what was queued for the reset goes
back to the Mac's composer), `try_again` (the pause ends and what was queued goes now), and
`snooze_until_reset` (out of the inbox until `resets_at`; `conflict` when that isn't known).
Acked; `conflict` "It isn't paused at a usage limit" for a thread that isn't. "Switch agent…" is
the phone's own agent picker (`set_prefs {agent}`). On a thread with `offline_wait`, `try_again`
goes at once and `cancel_resume` ends the wait.

```json
{"type":"thread_action","id":"6","thread_id":"t","action":{"kind":"resume_at_reset"}}   → ack
```

**`context_card`**: the card the composer's context ring opens, as the Mac would draw it now.
`parts` are the bar's segments in the Mac's order, with its legend labels and what each segment's
flyout says (`detail` rows, a label and its value where there is one, and a muted `note`):
`system`, `mcp`, `skills`, `messages` (each only when it has tokens), then `free` and `reserved`,
so they add up to `window`; `reserved` is also on its own (kept free so compacting has room; not
part of `used`). `compact` says what Compact now can do: `ready`, `running` (a `/compact` is the
turn running), `busy` (a turn runs, or the thread is paused at a limit), `none` (no message yet).
`not_found` while the thread hasn't reported its context. A read.

`thread_action {"kind":"compact"}` (same feature) is Compact now: it sends the agent's own
`/compact` (the transcript shows it, as on the Mac). `conflict` while a turn runs ("Stop the
running turn to compact."), while it's paused at a limit, or before any message.

```json
{"type":"context_card","id":"3","thread_id":"t"}
{"type":"context_card","re":"3","thread_id":"t","used":120000,"window":200000,"reserved":10000,
 "parts":[{"kind":"system","label":"System","tokens":14000,"detail":[{"label":"The agent's own prompt and its tools' definitions","value":null}],"note":"Estimated: what the agent counts that isn't a message, skill or server."},
          {"kind":"mcp","label":"MCP","tokens":9000,"detail":[{"label":"trek-browser, trek-orchestrate","value":"6K"},{"label":"Instructions","value":"3K"}],"note":"Estimated, about 3000 tokens a server."},
          {"kind":"messages","label":"Messages","tokens":97000,"detail":[{"label":"42 messages and tool results","value":null}],"note":"Estimated from their text (4 characters a token)."},
          {"kind":"free","label":"Free","tokens":70000,"detail":[{"label":"Room for the conversation, before the agent has to compact.","value":null}],"note":null},
          {"kind":"reserved","label":"Reserved","tokens":10000,"detail":[{"label":"Kept free so compacting has room to run","value":null}],"note":"Estimated: no agent reports its reserve."}],
 "compact":"ready"}
{"type":"thread_action","id":"4","thread_id":"t","action":{"kind":"compact"}}   → ack
```

**A secret from another computer** (feature `secret_answer`, Trek 0.4.68). An agent asks for a
secret through Trek's `request_secret`; the computer that runs the thread puts up a card, saves
the value in a private file for the thread and gives the agent the file's path. Until 0.4.67 the
card could be answered on that computer alone: phones and other machines got a notice ("Needs
GITHUB_TOKEN. Enter it on this Mac."). A paired Trek can now give it. While a thread waits for
one, its row carries `secret`:

```json
{"id":"01J…","title":"Open the PR","needs":{"kind":"question","text":"Needs GITHUB_TOKEN. Enter it on this Mac."},"secret":{"request_id":"trek-secret-ask-3","name":"GITHUB_TOKEN","why":"To open the pull request."}}
{"type":"answer","id":"21","thread_id":"01J…","request_id":"trek-secret-ask-3","response":{"kind":"secret","value":"…"}}
{"type":"answer","id":"22","thread_id":"01J…","request_id":"trek-secret-ask-3","response":{"kind":"secret"}}
```

The value travels once, over the device's own authenticated, certificate-pinned connection, and
goes where the card's value goes: `session_secrets` on the computer that asked. It is in no reply,
item, notice or log on either end (`SecretValue` prints as `…`; the host doesn't keep the response
with the card's answers as it does a question's), and what the agent prints of it is scrubbed as
before. No `value` declines: the agent is told to carry on without it. `bad_request` for an empty
value, or a request that isn't a secret's; `conflict` once it's answered. The transcript's item
for the request stays the notice it was (`r<request_id>`), so a client that doesn't know `secret`
shows what it always did; one that does shows its card in the notice's place.

Any paired device may send it, a phone as well as another computer's Trek: the host doesn't ask
what kind of client answers. That is meant. A device that holds a token can already allow the
thread's commands, which is more than handing it a value, and the value only ever travels
towards the computer that asked: nothing a device is sent holds it. (The two things a phone
can't do by default, allowing for a whole session and writing permission rules, widen what an
agent may do without asking; a secret doesn't.) A client of a machine that doesn't list
`secret_answer` says so by name: "Studio needs Trek 0.4.68 or later to take it from here."

On the iPhone and iPad (`Views/SecretCard.swift`, `Model/SecretEntry.swift`, `SecretAsk.swift`,
`AppModel+Secrets.swift`) the card is pinned over the composer, where the thread's other requests
are, and over its parent's when a sub-agent asks:

- **The field.** It hides what's typed (an eye shows it, off by default) and takes a paste or a
  password manager's AutoFill. A value of several lines, a private key say, is kept whole and shown
  as "12 lines".
- **The link.** The value goes only over an encrypted, pinned connection (`HostLink.takesSecrets`).
  Over one shown as Unencrypted the card says so and offers Pair again, and `HostLink.request`
  refuses the message whatever asked for it.
- **Sending.** It goes once. A send that doesn't get there leaves what was typed in the field:
  nothing is queued for later (`HostLink.waits`).
- **What's kept.** Nothing. It is in no draft, queue, default, log, widget, notification or Siri
  answer, and the accessibility tree says "hidden". It's cleared when it's sent, when the card goes
  (answered elsewhere, or the turn ended), and 25 seconds after the app is left, inside the half
  minute iOS lets an app run on (`SecretEntry.keptAway`). While the app isn't in front the field is
  covered, so the app switcher's picture has nothing. After a secret brought in with
  the Paste button is sent the clipboard is emptied, if nothing else was copied since. One pasted
  from the field's own menu stays there: looking at the clipboard then would bring up iOS's (or the
  browser's) question about it.
- **The composer.** A message waits in the box while the card is up, as on the Mac, and isn't
  written to the drafts, then or later, till the box is emptied: it may be the secret, typed in the
  wrong place. If it is, it goes from the box as the card's is sent. The thread a sub-agent works for
  is held the same way.
- **Not saved.** A computer that can't write the private file answers with an error, said as the card
  goes. Until 0.4.82 it said yes; the transcript's "not given" was all there was to tell.
- **The words.** "Enter it on this Mac" is wrong from another device, so rows, the Live Activity,
  Siri and the transcript say "Needs GITHUB_TOKEN", then "GITHUB_TOKEN given" or "not given"
  (`SecretWords`).

The web remote has the same card (`js/secret.js`, `js/secret-words.js`). Its connection is as well
protected: WebTransport over TLS, pinned to the computer's certificate, never unencrypted. A page
isn't stopped half a minute after it's left, so there what was typed is cleared after two minutes.

**What a server asks** (feature `server_answer`, Trek 0.4.82). A remote MCP server may ask the
person before it does what an agent called it for: Google's do, before they bin, send or share
([google-oauth.md](google-oauth.md#googles-own-question)). While one waits, the thread's row has
`server`: the request and the form as it came, read once by the computer (`trek_core::server_form`).

```json
{"id":"01J…","title":"Tidy the inbox","needs":{"kind":"question","text":"Gmail asks before “trash thread”. Answer it on this Mac."},"server":{"request_id":"trek-server-ask-5b0c…","lasting":false,"form":{"from":"Gmail","account":"maya@example.com","tool":"trash_thread","label":"trash thread","message":"Move “Hut newsletter” to the bin?","fields":[{"key":"approval_choice","title":"Allow Trek to use trash_thread?","required":true,"kind":"choice","choices":[{"value":"ALLOW_ONCE","title":"Allow once"},{"value":"DENY_ONCE","title":"Don't allow","no":true}]}]}}}
{"type":"answer","id":"23","thread_id":"01J…","request_id":"trek-server-ask-5b0c…","response":{"kind":"server","answer":{"approval_choice":"ALLOW_ONCE"}}}
{"type":"answer","id":"24","thread_id":"01J…","request_id":"trek-server-ask-5b0c…","response":{"kind":"server"}}
```

- A `request_id` is random and never used again, not even after the computer's Trek starts anew: a
  card that was left up can't answer another question.
- A field's `kind` is `text` (with a `format`: `email`, `uri`, `date`, `date-time`), `number`
  (`whole`), `yes_no`, `choice` or `several`; `choices` have `lasting` where the server would keep
  it for later and `no` where it says no. A form with one choice alone is a row of buttons.
- A `yes_no` with `lasting` is kept when it's yes ("Always allow this tool"). What lasts has no
  `default`: the person picks it, and where the server suggested it, they have to say which.
- A card that has been up for less than 0.4 s takes no tap: it may be meant for the one before.
- `message` is someone else's words: shown plain, never as Markdown, with nothing in it that acts.
- `lasting` on the request says whether an "always" may be picked from here: the same setting that
  lets a phone allow for a whole session (Settings › Phone & Machines). On the iPhone it also wants Face ID.
- The computer checks every answer against the form again: `bad_request` says which field is wrong,
  and the card stays; `conflict` once it's answered. No other kind of `answer` is taken for it.
- A client that doesn't know `server`, or one of its fields, has the request's notice, which says
  to answer on the computer. So does every client when the form is too big for a row (48 KB).
- An answer goes now or not at all; none is queued for when the computer is back.

On the iPhone: `Model/ServerAsk.swift`, `Model/AppModel+ServerAsks.swift`, `Views/ServerAskCard.swift`.
In the web remote: `js/server-ask.js`, `js/server-words.js`.

**`turn_preview`**: what the Mac's confirmation before an `undo`, `retry` or `rewind` says, for the
same `item_id` `turn_action` would take (a turn's end, or for `rewind` one of the user's
messages): `recap` (the agent can't take its own session back there, so it carries on in a new one
with a recap), and what "Also restore files" would do, file by file, worked out off the Mac's main
thread: `files` with `change` `revert` · `delete` · `bring_back` · `nested` (left as is) · `kept`
(left as is: newer, not in checkpoints); `[]` when the files are as they were. With no checkpoint
to restore to, `files` is `null` and `unavailable` says why in the Mac's words ("This folder isn't
a git repository, so Trek keeps no file checkpoints for it."), as it does when checking failed.
`conflict` while a turn runs; `bad_request` for an item the action doesn't take (and for `fork`,
which asks nothing); `not_found` for an unknown thread or item. A read.

```json
{"type":"turn_preview","id":"5","thread_id":"t","item_id":"i412","action":"undo"}
{"type":"turn_preview","re":"5","thread_id":"t","item_id":"i412","recap":false,"files":[{"path":"README.md","change":"revert"},{"path":"src/new.rs","change":"delete"}],"unavailable":null}
```

**`consult`**: `send` may carry the consultants picked in the phone's composer; the Mac sends the
message wrapped as its own composer does (the transcript shows the consult line as for a
Mac-composed message). `with` names them by key, `agent/model/effort` (`codex/gpt-5.6-sol/high`);
`style` `advise` (the default) · `discuss` · `arena`; `then` `implement` (the default) · `report`;
`judge` an arena's judge by key (missing: Trek picks one of another model). A key that doesn't
parse, an agent that isn't set up on the Mac, a model it doesn't have, an empty `with`, an arena
the Mac would refuse, or a thread whose agent can't consult: `bad_request` with why.

```json
{"type":"send","id":"9","thread_id":"t","text":"Which cache is better?","consult":{"with":["codex/gpt-5.6-sol/high","claude-code/claude-opus-5-5/max"],"style":"arena","then":"report"}}   → ack
```

**`uploads`**: a video from the photo library or any file from the Files app goes with a message.
Each goes up first, in order, in pieces of at most 4 MiB before base64 (`MAX_UPLOAD_PART`, so a
piece stays well under a message's 8 MiB): `upload_part` names a UUID the phone chose, the file's
name and whole size, the piece's `offset` and its `data`, and every piece waits for the one before
it to be answered with `upload_progress` (`received` of `total`, `done` on the last). The first
piece is at 0, each next one where the last ended; a gap, a piece past `total`, a file over 2 GiB
(`MAX_UPLOAD`), an id that isn't a UUID, a name with nothing usable left (the Mac keeps the last
path part without control characters or leading dots, its extension kept) or a piece of another
file is `bad_request`, and ends that upload (send it again under a new id; a piece at 0 for one
part-way up starts it again). A request needs an `id`; one connection has at most 4 files part-way
up (`MAX_UPLOADS_IN_FLIGHT`; one more is `rate_limited`). The Mac writes `<data dir>/uploads/<id>.part`
off its main thread and, once whole, keeps it as `iPhone <date> at <time> <name>` (` 2`, ` 3`… when
taken). `send` and `new_thread` then name finished uploads in `files`: the Mac adds an `@path`
mention of each after the words (`@"…"` when the path has spaces), as its composer mentions a file,
so the agent reads it there and a video plays under the message (`user.videos`, `media`). An id it
doesn't have whole is `bad_request` and nothing is sent. Ids stay good for a day (a message sent
again after a refusal finds them); `.part` files a day old go when the phone server starts.

```json
{"type":"upload_part","id":"20","upload_id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","name":"IMG_0042.MOV","total":10485760,"offset":0,"data":"AAAAIGZ0eXBx…"}
  → {"type":"upload_progress","re":"20","upload_id":"3f2504e0-4f89-11d3-9a0c-0305e82c3301","received":4194304,"total":10485760}
{"type":"upload_part","id":"22","upload_id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","name":"IMG_0042.MOV","total":10485760,"offset":8388608,"data":"…"}
  → {"type":"upload_progress","re":"22","upload_id":"3f2504e0-4f89-11d3-9a0c-0305e82c3301","received":10485760,"total":10485760,"done":true}
{"type":"send","id":"23","thread_id":"t","text":"What breaks at 0:03?","mode":null,"files":["3F2504E0-4F89-11D3-9A0C-0305E82C3301"]}   → ack
```

The message the agent gets: `What breaks at 0:03? @"/Users/me/Library/Application Support/dev.trek.Trek/uploads/iPhone 2026-11-08 at 10.15.30 IMG_0042.MOV"`.
The phone's bubble shows mentions of absolute paths at the end of a message as chips by name (a
video the row's `videos` lists plays instead).

**`machine_files`** (Trek 0.4.61): another Trek sends its composer's attachments the same way, all
of it optional so the phone's messages read as before. Each `upload_part` says who it's `from` (the
file is kept as `<from> <date> at <time> <name>`, `from` made safe as a name is and cut to 40 bytes;
none is `iPhone`) and, for a picture, `image: true`. The last piece's `upload_progress` carries
`path`, where the file was kept, as that machine writes paths: the sender mentions it in place in
what was typed (`@"C:\Users\…\uploads\Mac 2026-11-20 at 10.00.00 clip.mov"`) rather than naming it
in `files`. A picture sent as an `image` and named in `files` goes with the message as an image the
model sees (the composer's photos' way), not as a mention, when its bytes are a PNG, JPEG, GIF or
WebP (else it's mentioned). User items carry `image_paths`, the paths of the images they attach on
the Mac, so a Trek that sent them shows its own copies. One an agent in another thread wrote has
that thread's title as `from`; its `text` has a line saying so, then an empty one, ahead of the
words. A sender doesn't send files to a Trek that doesn't list `machine_files` (it says which Trek
is needed); pictures alone go to one inline in `images`, as before.

```json
{"type":"upload_part","id":"30","upload_id":"9b1c…","name":"724640981761510973.mov","total":2600000,"offset":0,"data":"AAAAFGZ0…","from":"Sam's MacBook Pro"}
  → {"type":"upload_progress","re":"30","upload_id":"9b1c…","received":2600000,"total":2600000,"done":true,"path":"/Users/t/Library/Application Support/dev.trek.Trek/uploads/Sam's MacBook Pro 2026-11-20 at 10.15.30 724640981761510973.mov"}
{"type":"upload_part","id":"31","upload_id":"4e0f…","name":"shot.png","total":48211,"offset":0,"data":"iVBORw0K…","from":"Sam's MacBook Pro","image":true}
  → {"type":"upload_progress","re":"31","upload_id":"4e0f…","received":48211,"total":48211,"done":true,"path":"…/uploads/Sam's MacBook Pro 2026-11-20 at 10.15.31 shot.png"}
{"type":"new_thread","id":"32","project_id":"p","agent":"claude-code","text":"what happens in this clip? @\"/Users/t/Library/Application Support/dev.trek.Trek/uploads/Sam's MacBook Pro 2026-11-20 at 10.15.30 724640981761510973.mov\"","files":["4e0f…"]}   → ack
```

**Threads another computer's agents start** (feature `agent_threads`, Trek 0.4.84). An agent on
another Trek paired as a machine starts a thread here with its `start_thread` tool, follows it as
that Trek follows any thread here (its row, `subscribe`) and sends it more with `send_to_thread`.
`agent_thread` is `new_thread`'s fields (its `images`, `files` and `study` don't apply), a `title`
for the sidebar and `from`: the asking agent's thread there, its title, the computer's name and
`depth`, how many levels down a chain of threads agents started the new one sits there (its chain
goes on here under the same cap; past it, `bad_request`), and `rules`: the asking computer's
permission rules that ask or refuse (`{"kind","pattern","action"}` as Settings › Permissions has
them, `kind` `command`, `edit`, `fetch` or `tool`, `action` `ask` or `deny`; left out when there are
none). They hold for the thread besides this Mac's own, and for whatever it starts, hands off to or
asks of sub-agents, so a command refused there is refused here too. The thread starts as one of
this Mac's own agents starts one, its first message under a "Started by “<title>” on <computer>" row,
kept from Muse; answered with `ack` and its `thread_id`. Refused (`conflict`, saying where to turn
it on) unless the person here turned on "Agents may start threads here" (Settings › Phone &
Machines, off until they do) and this Mac's agents have Trek's thread tools (Settings › Tools);
(`bad_request`) for Full access while it's locked here, a `worktree` in a project that isn't a git
repository, a rule it can't read, and an agent another agent may not drive (Google's on a personal
plan); `not_found` for an agent, model or project this Mac doesn't have. `agent_send` is a message from such an agent to a
thread here, `when` as its `send_to_thread` says (`now`, `after_turn`, `stop_first`): unlike `send`,
it never answers a card the person owes, so a thread waiting on an approval, a question, a plan or a
secret refuses it (`conflict`), as does this Mac while "Agents may start threads here" is off. Answered with `agent_sent`: what became of it (`delivery`:
`joined_turn`, `waits_for_turn_end`, `stopped_then_sent`, `started_turn`, `waits_for_user`,
`waits_for_limit_reset` or `waits_until_ready`) and the same in words (`note`). A Trek that doesn't
list `agent_threads` is sent neither: the agent is told which Trek is needed, and nothing goes.

```json
{"type":"agent_thread","id":"40","project_id":"p","agent":"claude-code","model":"claude-opus-5-5","text":"Build the Windows installer and say what fails.","worktree":false,"effort":"high","access":"auto","title":"Windows build","from":{"thread":"01J9…","title":"Ship the installer","computer":"Sam's MacBook Pro","depth":1},"rules":[{"kind":"command","pattern":"terraform apply","action":"deny"}]}
  → {"type":"ack","re":"40","thread_id":"01JA…"}
{"type":"agent_send","id":"41","thread_id":"01JA…","text":"Skip the docs for now.","from":{"thread":"01J9…","title":"Ship the installer","computer":"Sam's MacBook Pro"},"when":"after_turn"}
  → {"type":"agent_sent","re":"41","thread_id":"01JA…","delivery":"waits_for_turn_end","note":"It's working: your message waits for its turn to end."}
```

**`side_chat`**: the Mac's Side Chat from the phone, a quick question beside a thread in a session
of its own, which the thread's agent doesn't hear (the phone's `/side`, a sheet over the thread). A
side chat is a thread no list holds. Without `text`, the request finds the newest side chat beside
`thread_id`; the reply carries its row as `side`, or no `side` when the thread has none. With
`text`, a new one starts beside the thread with that as its first message (`images` as `send`'s):
on the thread's agent, model and effort, in its project and folder, asking before every edit and
command as a side chat started on the Mac does, and named for the message. The Mac's own window
and its Side Chat panel's tabs stay as they are; the chat is in the panel's history. From there
the side chat is a thread like any other, by the `side.id`: `subscribe`, `send`, `answer`,
`interrupt`, `set_prefs`. Its row comes as `unlisted` while a phone has it open, and stops when the
last one lets go. `not_found` for a thread that's gone, `bad_request` for a side chat (it has none
of its own) or a first message with nothing in it.

```json
{"type":"side_chat","id":"30","thread_id":"t"}
  → {"type":"side_chat","re":"30","thread_id":"t"}                                    (none yet)
{"type":"side_chat","id":"31","thread_id":"t","text":"What does retry() do?"}
  → {"type":"side_chat","re":"31","thread_id":"t","side":{"id":"s","title":"What does retry() do?","run_state":"working",…}}
{"type":"subscribe","id":"32","thread_id":"s","after_seq":null,"limit":60}            → transcript, then items and `unlisted` rows
{"type":"send","id":"33","thread_id":"s","text":"And backoff()?","mode":null}         → ack
```

**`sub_agent_view`**: a sub-agent opened from its row, as on the Mac. A `tool` item that stands
for one carries `sub_agent`: whose it is (`agent`), its `label` and `detail` as the Mac's row says
them, its `state`, `since` (while it works: when its clock started) or `took_secs`, and for one Trek
runs (`delegate_task`) its `thread_id`, which opens like any thread (`subscribe`, `send`,
`answer`, `interrupt`). One of the agent's own (Claude Code's Task, Codex's agents) lives in its
parent's session: `sub_agent` reads what it has done (`prompt`; `items` with ids `s0`, `s1`… that
stay put, `earlier` for those the Mac let go; `answer` once it's done), as often as the phone likes
while it works. `sub_agent_action` `stop` or `message` (with `text`) answers with the same reply,
as it stands after; `can_stop` and `can_message` say which work now, and `no_message` why there is
none (Claude Code takes no message for its sub-agents; Codex's are steered into their own
thread's turn). What one asks for waits on its parent's thread (`asking`), answered there. `gone`:
the Mac has none of its steps (it ran before the Mac kept them with its thread, or an older Mac
restarted since), and its row's `answer` is all there is. The Mac keeps the steps with the thread,
so a restart doesn't lose them.
An at-work row's `sub_agents` entry for one of the agent's own carries its `call_id`.
Since Trek 0.4.64 the link may also carry `activity` while it works: the calls its row lists opened
on the Mac (`summary`, `phrase`, the latest call's `kind`, `earlier`, and `steps` of `verb`, `text`,
`file`, `running`, `failed`), and `continued`, for an earlier run of one of the agent's own woken
again since: the call it works under now. Another Trek following the thread draws the row from them;
a phone may ignore both. The Mac also re-sends a sub-agent's item whenever where it stands changes
(a step, its status line) with nothing else in the transcript changing.

```json
{"type":"sub_agent","id":"40","thread_id":"t","call_id":"toolu_a"}
  → {"type":"sub_agent","re":"40","thread_id":"t","call_id":"toolu_a","link":{"agent":{"key":"claude-code","name":"Claude Code"},"label":"Survey the tests","detail":"Reading tests/a.rs · 2 steps","state":"running","since":1791000000000},"prompt":"Survey the tests…","items":[{"id":"s0","seq":0,"at":null,"kind":"tool","call_id":"toolu_k","tool":"read","title":"Read","detail":"tests/a.rs","status":"done","output":"…"}],"can_stop":true,"can_message":false,"no_message":"Claude Code doesn't take messages for its sub-agents while they run. Write to the thread, and its agent can pass it on."}
{"type":"sub_agent_action","id":"41","thread_id":"t","call_id":"toolu_a","action":"stop"}   → sub_agent
```

**`failed_checks`**: the Mac's failing-checks bar. While a pull request a thread opened has
failing checks nobody has dealt with, its row carries `checks`: the PR's `url` and `number`, the
`failing` checks by name (one that was cancelled, or only sums up a cancelled run, isn't among
them; the card says "5 checks were cancelled" in its `step` and has it as `skipped`), `bar` while the Mac shows the bar over the composer (the thread is idle or
its turn failed: at work or asking, it may be on it already), `stopped` once sending by itself has
used up its two tries ("CI still failing"), `sending` while the log is being read ("Reading the
log…"), and `auto` when the thread's project sends failing checks by itself. While the thread is
idle the row's `needs` is `failed` with the Mac's row words, so an older phone lists it under Needs
you with what failed. `thread_action` `send_failed_checks` is the bar's Send to agent (the checks'
names and the useful end of their logs go as a message, queued behind a turn under way; that
commit isn't asked about again, and no `checks` come while the thread is still at work on it) and
`dismiss_failed_checks` its Dismiss (quiet until a new commit fails); both are
`conflict` with nothing failing. Sending by itself is each project's, off unless turned on (each go
is a turn someone pays for): `settings.send_failed_checks` lists the projects it's on for, and
`set_settings.send_failed_checks` turns one on or off (`not_found` for a project that's gone).

```json
row: "needs":{"kind":"failed","text":"CI failed: clippy and 1 more"},"checks":{"url":"https://github.com/acme/web/pull/128","number":128,"failing":["clippy","test (macos)"],"bar":true}
{"type":"thread_action","id":"1","thread_id":"t","action":{"kind":"send_failed_checks"}}   → ack
{"type":"thread_action","id":"1","thread_id":"t","action":{"kind":"dismiss_failed_checks"}}   → ack
{"type":"set_settings","id":"2","send_failed_checks":{"project_id":"p","on":true}}   → settings, with "send_failed_checks":["p"]
```

**`rules`**: the user's permission rules, as Settings › Permissions has them. `rules` lists them in
order (`kind` `command` · `edit` · `fetch` · `tool`, `action` `allow` · `ask` · `deny`) and says
whether this phone may change them (`editable`). `rule_test` is the page's tester: which rule
decides a call and why, in the Mac's words, and what happens at each level, tried in the folder the
Mac's page tries it in. `rule_action` adds a rule (`bad_request` for a pattern the Mac wouldn't
take, with why) or removes one, naming it as shown (`conflict` if the list changed meanwhile); both
answer with the list. A pending `approval` carries `always_allow`, the rule its "Always allow…"
would add (none where a rule of the user's asks about it every time, or no allow could cover it).
`asked_by` names what asks every time, and `asked_by_trek` says that's Trek itself rather than a
rule ("Trek always asks about what Muse does here.");
`always_allow` takes the draft's pattern, maybe shortened, adds it as an allow rule and allows the
card, and is refused (`bad_request`, with why) when the rule wouldn't let the card's call through
with the rest of the list. Reading and trying the rules is always open. Writing one is not: a rule
lasts until it's removed, so `rule_action` and `always_allow` are refused unless the Mac's own
Settings › Phone & Machines lets phones write rules (`settings.phone_rules`, off unless turned on there and
never from a phone, as `session_approvals`). The phone also asks for Face ID before it adds an
allow rule.

```json
item: {"id":"r3","seq":9,"at":null,"kind":"approval","request_id":"perm-3","title":"Run command","detail":"cargo test --workspace","state":"pending","always_allow":{"kind":"command","pattern":"cargo test"}}
{"type":"rules","id":"3"}
  → {"type":"rules","re":"3","rules":[{"kind":"command","pattern":"rm","action":"deny"},{"kind":"fetch","pattern":"example.com","action":"allow"}],"editable":false}
{"type":"rule_action","id":"4","action":"add","rule":{"kind":"edit","pattern":"~/.ssh/**","action":"deny"}}   → rules
{"type":"rule_action","id":"5","action":"remove","index":0,"rule":{"kind":"command","pattern":"rm","action":"deny"}}   → rules
{"type":"rule_test","id":"6","kind":"command","text":"rm -rf build; echo done"}
  → {"type":"rule_test","re":"6","kind":"command","text":"rm -rf build; echo done","decided_by":"Deny command “rm” decides, because this line runs “rm -rf build”.","rule":0,"levels":[{"level":"supervised","outcome":"refused"},{"level":"auto-accept-edits","outcome":"refused"},{"level":"auto","outcome":"refused"},{"level":"full-access","outcome":"refused"}]}
{"type":"always_allow","id":"7","thread_id":"t","request_id":"perm-3","pattern":"cargo test"}   → ack
```

**`continue_on_account`**: the limit bar's "Continue on <account>". A paused thread's `pause`
carries `other_account` while another account of its agent has room (the one with most, as the
Mac's bar picks it): its `account` id (none: the user's normal login) and `label`. `thread_action`
`continue_on_account` with that `account` moves the thread there and carries on now, in a new
session from a recap, what waited for the reset going first. `conflict` when it isn't paused, or
that account isn't the one with room any more (the message names the one that is).

```json
row: "pause":{"resets_at":1791030000000,"resume":false,"wrapped":false,"other_account":{"account":"acct-2","label":"Work"}}
{"type":"thread_action","id":"8","thread_id":"t","action":{"kind":"continue_on_account","account":"acct-2"}}   → ack
{"type":"thread_action","id":"9","thread_id":"t","action":{"kind":"continue_on_account"}}   → ack  (the normal login)
```

**`compact_offer`**: the Mac's Compact chip. A provider's prompt cache lasts a set time after a
thread last did anything (about an hour on a subscription, five minutes on an API key); after that
the next message re-reads the whole context at full price. A large thread (40% of its window or
more), idle, waiting on nothing, on an agent that can compact, carries `compact_offer`: `used` and
`window`, `last_active`, `lapses_at` (when its cache goes) and `why` in the Mac's words. The phone
shows the chip from `lapses_at` on, until it's used (`thread_action` `compact`, as the context
card's Compact now) or dismissed, which is the phone's own until the thread is next active (a new
`last_active`).

```json
row: "compact_offer":{"used":90000,"window":200000,"last_active":1791000000000,"lapses_at":1791000300000,"why":"The prompt cache has expired: it lasts about 5 minutes on an API key.\nYour next message re-reads all 90k tokens at full price.\nCompact first to send less."}
```

**`switch_preview`**: picking another agent as the Mac's composer does. `set_prefs` with `hold`
and another `agent` (or another account of it) doesn't move the thread: the move waits for its
next message, and the old agent keeps its session, its running turn and its queue meanwhile. The
row says so with `pending_switch`: the agent, model and effort it moves to, and the bar's words for
where it goes (`to`: "Codex", "Codex · Work", "the Work account") and what it's on (`from`, for
"Stay on …"). `switch_preview` answers with what the next message carries, as the bar's preview
card shows it: the handover's `text` (secrets taken out), its `tokens` against its `budget`, and
what was `left_out`; `not_found` when no move waits. `thread_action` `stay_on_agent` drops the
move (`conflict` with none). The next `send` makes the move, as the Mac's composer does (not for a
command Trek answers itself, nor `/compact`, which compacts the session there is; nor an answer to
the old agent's question). A thread nothing has been said in has nothing to carry, and moves at
once. While a move waits, `set_prefs` with `hold` that names no agent, or the one waited for,
changes the waiting move and keeps the rest of it (its model, effort and account); going back is
`stay_on_agent`. Without `hold`, `set_prefs` moves the thread now, as it always has: older
phones, and other Treks driving this one, rely on that.

```json
{"type":"set_prefs","id":"10","thread_id":"t","agent":"codex","hold":true}   → ack
row: "pending_switch":{"agent":{"key":"codex","name":"Codex","logo":"codex"},"model":"gpt-5.6-sol","model_label":"GPT-5.6 Sol","effort":"high","to":"Codex","from":"Claude Code"}
{"type":"switch_preview","id":"11","thread_id":"t"}
  → {"type":"switch_preview","re":"11","thread_id":"t","text":"You're picking up a conversation from Claude Code.","tokens":3100,"budget":24000,"left_out":"Left out: 2 tool outputs."}
{"type":"thread_action","id":"12","thread_id":"t","action":{"kind":"stay_on_agent"}}   → ack
```

**`diff_viewed`**: files ticked viewed in review, the marks the Mac's Git panel keeps: a thread's
(for a `thread_id` target), or a project folder's. Each is kept with what its diff said when it was
ticked, so a file that changes again comes back unviewed. `git_status` lists in `viewed` the files
whose mark still holds (a mark that no longer does goes, on the Mac too; one the Mac's list made
before it read the diff learns it). `set_viewed` ticks one of the folder's changed files at its
diff now, or clears it, and answers with the folder's `git_status` as it is then; `not_found` for a
file with no change there.

```json
{"type":"set_viewed","id":"13","project_id":"p","path":"README.md","viewed":true}
  → {"type":"git_status","re":"13","is_repo":true,"branch":"main","ahead":0,"behind":0,"has_upstream":false,"files":[{"path":"README.md","status":"modified","added":1,"removed":0},{"path":"new.txt","status":"untracked","added":2,"removed":0}],"can_switch":true,"viewed":["README.md"]}
```

#### The rest of a turn

What an item leaves out, asked for when someone looks at it (0.4.84). Both only read, and answer
from what the Mac recorded.

**`turn_diff`**: what one turn did to one file, whatever happened to it since: the diff between the
turn's two checkpoints, cut as `git_diff`'s is. `item_id` is the turn's `changes` item, and `path`
one of the files it lists; any other is `not_found`. The answer is a `git_diff`. Without the
feature the phone shows the folder's `git_diff` as it is now.

**`tool_output`**: the output of the call `call_id` in the thread (or in one of the agent's own
sub-agents), its last 256 KiB at most. `total` is the whole's length in bytes.

```json
{"type":"turn_diff","id":"8","thread_id":"t","item_id":"c12","path":"src/a.rs"}
  → {"type":"git_diff","re":"8","path":"src/a.rs","diff":"diff --git …","truncated":false}
{"type":"tool_output","id":"9","thread_id":"t","call_id":"call_7"}
  → {"type":"tool_output","re":"9","thread_id":"t","call_id":"call_7","output":"…","total":7812}
```

#### Waking a computer

Feature `wake`; how it works is in docs/MULTI-MACHINE.md, "Waking a computer". A phone can't send
the packet, so it asks a computer that's connected to wake one that isn't.

```json
{"type":"wake_info","id":"1"}
  → {"type":"wake_info","re":"1","adapters":[{"mac":"a4:83:e7:00:11:22","ip":"192.168.1.20","prefix":24,"wired":true}],
     "can":"plugged_in","turn_on":"Keep it plugged in: on battery it doesn't wake."}
{"type":"wake_peers","id":"2","peers":[{"id":"<host id>","name":"Studio","fingerprint":"<64 hex>","routes":["192.168.1.20:7420"],"ticket":"<64 hex>"}]}
  → {"type":"wake_peers","re":"2","can":["<host id>"]}
{"type":"wake","id":"3","host_id":"<host id>"}
  → {"type":"ack","re":"3"}
{"type":"in_use","id":"4"}
  → {"type":"ack","re":"4"}
```

- `in_use` goes to the computer that was woken, once, as it connects after somebody here chose to
  wake it. It holds off that computer's own sleep; being connected doesn't. Don't send it for a
  connection that came by itself.
- A peer in `wake_peers` has `"asleep":true` when it said it was going to sleep and hasn't been heard
  from since. The computer asked then doesn't dial it (a dial can wake a Mac halfway, on Wi-Fi and on a cable) and answers
  from what it knew. Left out otherwise.
- `wake_peers` names the other computers the sender is paired with (16 at most, 8 routes each), in
  place of those it named before. `ticket` is SHA-256, in lowercase hex, of `trek-wake:` followed by
  the lowercase hex SHA-256 of the sender's token for **that** computer. The answer, which can take
  seconds, is the ids that could be woken from here now. Sent on connecting, and again whenever
  another computer connects, so that each meets the others while they're awake.
- `wake` answers `ack` once the packet went out. Whether the computer woke shows when it answers.
  Errors: `not_found` (never introduced, or never met), `conflict` (not on its network now),
  `rate_limited` (more than six a minute). The message is a clause: "Couldn't wake Studio: …".
- `can` is `yes`, `plugged_in`, `no` or `unsure`; read any other as `unsure`. A computer whose `power`
  says it `pauses` answers with no `adapters`: a packet doesn't bring it back, so don't offer to wake it.
- `wake_card {device_id, ticket}` comes in place of `hello`, only over TLS, from the computer that
  was asked. It's answered with `wake_card {host_id, adapters}` and the connection closes.

#### Carrying a thread

Feature `carry`, between two computers; how it works is in docs/MULTI-MACHINE.md, "Continuing a
thread on another computer".

```json
{"type":"carry_ask","id":"1","project_id":"p","commits":["<commit>"]}
  → {"type":"carry_ready","re":"1","known":["<commit>"]}
{"type":"carry_take","id":"2","move_id":"<uuid>","project_id":"p","work":{"head":"<commit>","files":"<commit>","branch":"main"},
 "bundle":"<upload>","transcript":"<upload>","title":"Fix the parser","agent":"claude","access":"supervised","plan":true,
 "handover":"…","message":"Carry on where you left off.","rules":[…],"computer":"Laptop"}
  → {"type":"ack","re":"2","thread_id":"t"}
{"type":"carry_state","id":"3","move_id":"<uuid>"} → {"type":"ack","re":"3","thread_id":"t"}
{"type":"carry_back","id":"4","move_id":"<uuid>"}
  → {"type":"carry_pack","re":"4","work":{…},"bundle":48213,"transcript":9120,"handover":"…","stays":["a.key"],
     "branches":["try"],"stashes":1,"queued":["then the docs"],"pictures":1,"muse":true}
{"type":"carry_piece","id":"5","move_id":"<uuid>","file":"bundle","offset":0}
  → {"type":"carry_bytes","re":"5","offset":0,"data":"<base64>"}
{"type":"carry_done","id":"6","move_id":"<uuid>"} → {"type":"ack","re":"6"}
```

- `move_id` is a lower-case UUID the sender makes up. `carry_take` again with the same one answers with
  the same thread. Every request but `carry_ask` is answered only for the device that sent that move.
- `commits` are 256 at most; `known` are those the project has with all their history.
- `files` is a commit of the working tree on top of `head`. `bundle` and `transcript` of a
  `carry_take` are uploads (`upload_part`); of a `carry_pack` they're lengths in bytes.
- For computers alone: from a device paired as a phone, or that never said what it is, each of these is
  `bad_request`.
- `stays` (of `carry_take` and `carry_pack`) names files that didn't come along. Of a `carry_pack`,
  `branches` and `stashes` were made there and stay too, `queued` are messages that waited there and go on
  here, `pictures` counts those that stay because they have pictures, and `muse` says Muse had a say in
  the thread there. Each is left out when it's empty.
- `carry_state`: `not_found` means it wasn't taken and never will be, `conflict` that it's being taken.
- `carry_stay` in place of `carry_done` says it couldn't be put in place, and the thread goes on.
  `carry_done` answers `conflict` when the person had it kept there meanwhile.
- `carry_apart` says the thread went on at the sender without this one, whose thread closes until the person
  has it go on there too. Told again, it's an ack and changes nothing.

#### A bot's schedule on another computer

Feature `schedules`, between two computers; how it works is in docs/MULTI-MACHINE.md, "A bot's schedule
on another computer". One request, `schedule`, whose `do` says what for, and one answer, whose `is` says
what it is.

```json
{"type":"schedule","id":"1","do":"ask","move_id":"<uuid>","computer":"Laptop","name":"Dead code",
 "bot":"<id>","schedule":"mondays 09:00","project_id":"p","agent":"claude-code","access":"supervised","now":1766700000000}
  → {"type":"schedule","re":"1","is":"leave","allowed":true}
{"type":"schedule","id":"2","do":"take",…as ask…,"zone":"Europe/Berlin","last_run":1766000000000,
 "routine":"Look for dead code","instructions":"…","memory":["…"],"worktree":true,"rules":[…]}
  → {"type":"schedule","re":"2","is":"held","move_id":"<uuid>","bot":"<id>","here":true,"last_run":1766000000000}
{"type":"schedule","id":"3","do":"list"} → {"type":"schedule","re":"3","is":"list","schedules":[{…as held…,"runs":["t"]}]}
{"type":"schedule","id":"4","do":"pause","move_id":"<uuid>","paused":true,"at":1766700000000} → …"is":"held"…
{"type":"schedule","id":"5","do":"back","move_id":"<uuid>"} → …"is":"held","here":false,"memory":["…"]…
{"type":"schedule","id":"6","do":"done","move_id":"<uuid>","notes":"<digest>"} → {"type":"schedule","re":"6","is":"done"}
```

- `leave` without `allowed` means the person hasn't said yet: ask again. `ask` changes nothing but that
  question.
- `bad_request` and `conflict` are refusals, with the reason as the message. `not_found` (of `pause`,
  `back`) means it isn't there and won't be. Any other error says nothing about the schedule.
- `take` again with the same `move_id` answers with the same schedule. Each request is answered only for
  the device that sent that schedule.
- `held` in the answer: the person there paused it, and `pause` can't resume it. `at` is when the person
  asking said so; one that isn't newer than the last changes nothing.
- `memory` is the bot's notes, newest first, once it's on its way back and learned something. `notes` in
  `done` is the digest of those that are in place (`memory::digest`, or empty for none). While a run goes
  on, or with notes that aren't in place, `done` is answered with `held`: ask again. Without `notes`
  it's `done` at once.
- From a device paired as a phone, or that never said what it is, it's `bad_request`.

**`bots`**: the Mac's sidebar › Bots. `bots` lists each bot with how it stands (`state`
`connected` · `working` · `needs_you` · `paused` · `needs_key` · `signed_out` · `error`, and the
Mac's `words`), where it lives (`platform`), its picture (`avatar`, an `icon` hash), and what can be
done to it; with the `platforms` Add offers, Trek's own `roles` with their character (`pal`, the
`pals` hashes), and the `agents` a Trek bot can run on. `bot_action` pauses, resumes, takes over,
removes, or `set_key`s a bot whose credential is missing. Add is two steps, so a key crosses the
link once: `bot_check` sends the platform's credential, which the Mac checks with the platform and
keeps in memory for ten minutes under a `check_id` (never in a file), answering with the account's
bots to import; MausBot answers with a `code` while its Allow waits, and `bot_check` with the
`check_id` alone asks how it stands. `bot_add` adds the picked `remote_ids` (or one named by hand)
from that check; `bot_hire` makes one of Trek's own. All but `bot_check` answer with `bots`.

Muse (docs/muse.md) isn't among `bots` or `platforms`: once it's been added on the Mac, it's the
reply's `muse`, so an app that doesn't know it lists and offers none. It has its `id`, `name` and
`avatar`; its `state` (`off` · `connecting` · `connected` · `cant_reach`) and the Mac's `words`;
while it's on, what it `may` do in the Mac's words and the `projects` it's let into (`always`: it
starts threads there without asking); and its last 20 lines of `activity` (`at` in milliseconds,
`text`, `failed`). The Worker's address and the keys are never sent, nor why the Worker can't be
reached, which may say the address. `bot_action` `turn_off` is the one thing a phone changes: every
other action on Muse is refused with `bad_request`. Its page opens Muse itself at
`https://muse.ai/chat`, which the Muse app takes where it's installed; Trek's app shows none of it.

```json
{"type":"bot_action","id":"14","action":"turn_off","bot_id":"m1"}
  → {"type":"bots","re":"14","bots":[],"platforms":[…],"muse":{"id":"m1","name":"Muse","state":"off","words":"Off","activity":[{"at":1765600000000,"text":"List threads: allowed"}]}}
```

#### Bots as chats

With `bot_chats` each bot of `bots` also says, where it's known: `last` (`text` on one line, `at`,
`mine`, or the `name` of someone else in the chat), `unread`, `thread_id` (Trek's own bots: the thread its chat opens on; never one that
answers someone in a chat app), `about_thread_id` (another thread of its that needs the user or is
at work), `look` (`character`, `dressed`, `wears`, and a `mood`: `idle` · `thinking` · `working` ·
`alert` · `happy` · `sad` · `resting`; missing when it has a picture of its own), `lead`,
`schedule` in words, `next_run`, `doing` (the step it's at, or what it needs) and `since`. An app
that doesn't know them reads the row as before; from an older Trek they're missing.

One of Trek's own bots talks in threads: `send` to its `thread_id`. `bot_send` writes its first
message (the `ack` has the new `thread_id`), and to every bot on another platform. `bot_chat` is a
page of a conversation with one of those: `before` a message's `id`, `limit` 50 and at most 100,
each text at most 16 KB (`cut` when there was more). `conversation` is a key the computer made for
the chat, good until Trek quits, since a platform's own id can be a person's: `not_found` means ask
again without one. A chat app's bot is written to only with a `conversation`, as it lands on
someone's phone.

An `error` to `bot_send` means nothing was sent and nothing was kept: the words stay in the box.
After an `ack`, a message that didn't go is in `unsent` of `bot_chat`, with why, until `bot_seen`
names it in `taken`; with eight of them in a chat, no more are sent there. `bot_seen` also marks the chat as
seen. `bot_page` is a bot's page to read: `threads`, what it `did`, its schedule and `routine`,
what it `may` do, and its `memory`. Nothing is pushed: an open screen asks again.

```json
{"type":"bot_chat","id":"2","bot_id":"b7"}
  → {"type":"bot_chat","re":"2","bot_id":"b7","conversation":"5f1c…","messages":[{"id":"1766400000000-0","from":"person","name":"Ana","text":"Thanks","at":1766400000000}]}
{"type":"bot_send","id":"3","bot_id":"b7","conversation":"5f1c…","text":"And yesterday?"}   → ack
{"type":"bot_seen","id":"4","bot_id":"b7","conversation":"5f1c…","taken":["u1"]}   → ack
{"type":"bot_page","id":"5","bot_id":"b1"}   → bot_page
```

#### Setting up a bot

With `bot_setup` a phone makes any kind of bot New bot offers on the computer, and changes one of
Trek's own. `crates/trek-remote/src/protocol/bot_setup.rs` writes an example of all of it to
`ios/TrekTests/Fixtures/bot-setup-wire.jsonl`, for the tests of both phone apps to read.

`bot_kinds` lists every kind, in New bot's order. `bots`' own `roles` still has only those that need
nothing, so an app that doesn't know `bot_kinds` offers none it can't make. A kind is a role with:

- `when`, the group it's listed in ("On a schedule"; missing for Your own, which comes last with
  nothing over it), and `runs`, the same about this one ("Mondays at 09:00").
- `pal`, its character, and `free`, the one a bot made now gets where another bot has that one
  already. A form shows it until another is picked; `bot_hire` then says `picked` with its `pal`, and
  the bot is that one whoever else has it.
- `schedule` and `routine`, what its form starts with. `bot_hire` takes the schedule as it's sent:
  left empty, the bot works when it's messaged. (A Study partner sent with neither gets its daily
  review, as apps from before this sent it: send its `routine` where the schedule was cleared.)
- `needs`: `project` (`bot_hire`'s `project_id`, a project of the snapshot that `is_repo`), `mail`
  (one of its `gives`, and optionally whose emails start it, `people`, or what they're `about`), or
  `career` (any of its `gives`). `missing` says why there's nothing to give it yet.
- `gives`: a switch each, `on` where it starts on. `bot_hire`'s `gives` has the keys of those left
  on: what isn't named isn't given, and a key its kind doesn't offer is a `bad_request`.
- `may`, what it may do from the start, and `ends`, what an upkeep job does with its work, in the
  computer's words. Show them before the bot is made.

`bot_edit` changes a bot's `name`, `role`, `instructions`, `agent`, `schedule`, `routine`, `pal`, or one
thing in its `memory` (`add` · `change` · `pin` · `forget`, by a note's `id`), and answers with its
`bot_page`. What isn't said stays. When one part is refused, nothing is changed. An empty `agent` is
the default agent, an empty `schedule` none. `pal` is a character: 1 to 8 as a kind's, 9 to 16 the
same ones plain. A picture of the user's own is picked on the computer, and a bot that has one has no
`pal` in its form. The page's `edit` is what a form starts with; `cut`
names the texts the page has only the start of, which are changed on the computer, and `fixed` says
why only its memory can be changed.

What a bot may do is read on its page and changed on the computer: `bot_edit` has nothing for its
level, its connections or its rules.

```json
{"type":"bot_kinds","id":"1"}   → bot_kinds
{"type":"bot_hire","id":"2","role_key":"flaky","name":"Cedar","schedule":"mondays 09:00","project_id":"p1"}   → bots
{"type":"bot_edit","id":"3","bot_id":"b1","schedule":"daily 09:00"}   → bot_page
{"type":"bot_edit","id":"4","bot_id":"b1","memory":{"kind":"pin","note_id":"n1","pinned":true}}   → bot_page
```

#### Pull requests

With `pull_requests` a phone can look at the pull requests of the projects it's shown, and open one:
its thread, or its page on GitHub. The apps list the rows that have `needs_you`, each for its own
state, and leave out the rest. Nothing acts on a pull request from here. A computer without the
feature has no such page, and its phones don't show the way to it.

`pull_requests` opens the page on this connection. The answer is the whole list as the computer last
read it, at once: empty, with `status.reading`, the first time. From then on only what changes comes,
as `pull_requests_changed`, until `pull_requests_close` or the end of the connection. `again` is a pull
to refresh: what hasn't been read for 30 seconds is read again.

`rev` counts the lists. A change goes on `from` one and makes it `rev`: `pulls` are rows that are new
or changed, whole, `gone` the keys of those that left, `order` every key in order (only when it isn't
what it was) and `status` how the reading goes (only when that changed). A phone whose list is at
another `rev` than `from` asks for the whole list again, unless it's at `rev` or past it. One that
fell behind is sent the whole list without asking (`pull_requests` with no `re`).

`pulls` are in the order to show them. `section` is `needs_you`, `open` or `closed` (those of the last
two weeks). The pull requests of a stack have the same `stack`, follow one another, the one to merge
first at the top, and are in one section: `needs_you` as soon as one of them is, so the number to show
beside it counts the rows that have `needs_you` themselves. `after` is the number of the one a row
stands on.

`state` is one word, decided by the computer so that every device says the same:

| `state` | |
|---|---|
| `ready` | GitHub says it can be merged now: no conflict, no check or review missing |
| `needs_review` | this user is asked to review it |
| `changes_requested` · `failing` | a reviewer wants changes · checks failed (`failed`, the first of them named in `failing`) |
| `running` | checks aren't over (`left`) |
| `conflicts` | it conflicts with `base` |
| `after` | its turn comes after the one it stands on |
| `base_merged` | the one it stood on (`after`) is merged, and it still goes into that one's branch |
| `waiting` · `approved` | someone else's review is waited for · it has one, and GitHub wants something else |
| `cancelled` | checks were cancelled, and none failed |
| `draft` · `merged` · `closed` | |
| `open` | none of these for certain. A word a phone doesn't know reads as this one |

`needs_you` is said of `needs_review`, and of `ready`, `failing` and `changes_requested` on the user's
own pull requests: those they opened, and those a thread here is on. Where GitHub doesn't say (it's
still working out whether it merges, this login may not read the checks, the one it stands on may be
among those not read) the state is `open`, never `ready`, and `status.problems` has the project under
`failed` when something about its open ones wasn't given, or one of the user's own may be ready and
GitHub doesn't say enough to tell: one that needs the user may not be marked. After each merge GitHub
works out anew whether the others can be merged, and says nothing of it until then. They're read again
ten seconds later. Until that second look, and for a minute at most, a pull request stands as it was
last known for the same commit and base; where that isn't enough to go by, there's no `read_at` yet.
Where GitHub says checks failed and not how many, the state is `failing` with no `failed`.

`status.problems` says what couldn't be read: `no_gh` (the GitHub CLI isn't on the computer), `offline`
and `limited` (GitHub wants fewer questions, `until` then) are about all of it, `signed_out` (the
GitHub CLI has no login) too unless it has `project_ids`: those on a server it has none for.
`no_access`, `failed` (not read, or not all of it) and `not_asked` (past the 40 repositories that are read) about `project_ids`. What
was read before stays listed, from `read_at`, except where there's no access any more. `left_out`
counts open pull requests that aren't listed: 50 are read of a repository, and a list has at most 200
open and 40 closed. `no_projects`: no project is on GitHub.

GitHub is asked by the computer alone, through the GitHub CLI, only while some device has the page
open, and never about a project that's hidden. Every device gets the one answer. A repository is read
each minute while checks run there and every five minutes otherwise, half or a quarter as often when
less than half of GitHub's limit is left, and not at all below a fifth of it. It counts with the looks
at the cards in threads.

Titles, branches and names are other people's words: plain text on one line, at most 200, 80 and 60
characters. `url` is made by the computer.

```json
{"type":"pull_requests","id":"1"}
  → {"type":"pull_requests","re":"1","rev":7,"pulls":[{"key":"acme/atlas-web#128","number":128,"title":"Refresh sessions in the auth middleware","url":"https://github.com/acme/atlas-web/pull/128","project_id":"p1","section":"needs_you","needs_you":true,"state":"ready","base":"main","passed":14,"approved":true,"author":"sample-dev","at":1798000000000,"thread_id":"t1"}],"status":{"read_at":1798000100000}}
  ← {"type":"pull_requests_changed","from":7,"rev":8,"gone":["acme/atlas-web#128"],"order":[]}
{"type":"pull_requests_close","id":"2"}   → ack
```

`ios/TrekTests/Fixtures/pull-requests-wire.jsonl` has a row in every state, written by `trek-remote`'s
own test, for the apps' tests to read.

#### Designs

With `designs` a phone can look at the boards of Designs: what's on them, what agents are doing
there now, and what isn't done and why. It gets **pictures only**. A page itself, its address, a
file's name and a folder are never sent: a site is only its name (`example.com`), and what an agent
wrote (a name, a plan, a reason) goes as plain words on one line, cut at 280 characters, with no
character that hides or turns text. An agent's own words for what went wrong are left out where
they name a file or an address. An id a phone sends is looked up among those there are; it's never
made into a path. Muse may ask for none of it. A phone can't ask for a design.

`designs` lists the boards, the last changed first: `screens`, a `cover`, `changed_at` in
milliseconds and `state`, the one thing to say about it: `needs_you` before `working`, then
`not_done`, then `ready` (new, and not looked at on the computer yet), and missing when there's
nothing to say. `agent` is who'd be asked now, with `not_ready` when they can't be: what's wrong and
what to do, to be shown as it is.

`design` is one board. A screen's `x`, `y`, `width` and `height` are points on the board, which has
no edges; `screens` are in reading order. One with no `picture` isn't drawn yet: its place is kept,
and `works` or `left` says how it's coming along. While it's drawn, `picture` is another each time
there's more to see. `works` is one thing, or changes to several parts at once: what was `asked`
(`new` · `change` · `part` · `improve` · `versions`), the person's `words`, the agent's `plan`,
`since` when, `needs_you`, `waits` (`connection` or `limit`, and it goes on by itself), and for
versions how many have `landed`, of how many. `left` is what was asked and isn't done: `why`, with
what happened, and `goes_on` when its agent can go on from there. `versions` are other ways the
screen could be, each there as it's finished; `kept` is the one that's shown. `thread_id` and
`chat_thread_id` open as any thread does (`subscribe`). Nobody reads the board's own chat, so `send`
to it is refused with `conflict`.

`rev` stands for the whole reply: sent back with the next `design`, it's answered with `same` and no
screens while nothing has changed. Nothing is pushed: an open screen asks again, every couple of
seconds while something is `working` and seldom otherwise.

`design_picture` is one picture by its name in `picture`, made as a message's are: a JPEG no wider or
taller than `max_px` (at most 2048), without what the file said about itself. A page can be many
screens long: `long: "top"` gives its first part, `cut`, at the width asked for. A picture never
changes under its name, so it can be kept for good.

```json
{"type":"designs","id":"1"}
  → {"type":"designs","re":"1","boards":[{"board_id":"a-booking-page","name":"A booking page","screens":6,"cover":{"picture":"p1","width":1440,"height":3120},"changed_at":1766880000000,"state":"working"}],"agent":{"agent":"claude-code","name":"Claude Code"}}
{"type":"design","id":"2","board_id":"a-booking-page","rev":"5b1f0a77c2d94e10"}
  → {"type":"design","re":"2","board_id":"a-booking-page","rev":"5b1f0a77c2d94e10","same":true,"name":"","screens":[]}
{"type":"design_picture","id":"3","board_id":"a-booking-page","picture":"p1","max_px":780,"long":"top"}
  → {"type":"design_picture","re":"3","board_id":"a-booking-page","picture":"p1","mime":"image/jpeg","data":"/9j/…","width":780,"height":780,"cut":true}
```

`ios/TrekTests/Fixtures/designs-wire.jsonl` has one of every state, written by `trek-remote`'s own
test, for the apps' tests to read.

**`connections`**: Settings › Connections, the MCP servers Trek's agents can use. `connections`
lists each with its `state` (`connected` · `off` · `checking` · `signing_in` · `needs_sign_in` ·
`needs_key` · `error`), the Mac's `words` and `detail`, what its row offers `next` (`sign_in`,
`cancel`, `sign_out`, `add_key` with where the key comes `from`, or `none`), and while it signs in
`sign_in`: the page and, for a device-code sign-in (Microsoft 365), the `code` to enter there, which
the phone shows and opens itself (the Mac doesn't open its browser for a sign-in a phone started).
A browser sign-in (Google, Slack…) comes back to a loopback port: the phone's own with
`phone_sign_in` (below), else the Mac's, whose browser has the page, and the phone says to finish
there.
`connection_catalog` is the catalog the Mac's Add sheet shows: `categories`, every `entry` with how
it lets Trek in (`access.kind` `sign_in` · `open` · `token` · `own_client` · `device_code` · `cli`),
(a server that works through a page in the computer's browser, Google Colab's, is a `cli` whose
`login` says so), what it `asks` for, whether it's `added`, and its `logo` (`icon` with `integration`). Search is the
phone's own, over the same words as the Mac's. `connection_action` adds an entry with its values in
order (secrets go to the Mac's Keychain, never settings.json), removes, turns on or off, signs in,
cancels a sign-in, signs out, checks again, `set_values` a key again, or `set_client` keeps the
user's own OAuth client for a vendor (Google) and adds the entry, its sign-in opened on the Mac;
each answers with `connections`.

A sign-in of Google's goes as Trek's client or as one the user made, and Google's page may let only
one of them in without ever coming back to say so. While one waits or once it failed, its account
(or its `adding` row) has `other_client`: what to call starting it over as the other, "Sign in as
Trek instead" or "Use your own client instead". The action `other_client` with that row's `key`
does it: the wait is given up and the Mac's browser opens again at once. Absent, there's only one.

**Signing in to a connection on the phone** (`phone_sign_in`). Every connection that signs in with
a browser does it the same way (OAuth with PKCE, back to `http://127.0.0.1:<port>/callback`, RFC
8252 §7.3), so the page can be opened on the device in the user's hand:

1. `begin` carries a `connection_action` (`ask`) that may lead to a sign-in: `add`, `sign_in`,
   `set_client`, `add_account`, `retry_account`, `other_client`, `account_sign_in`, and `set_on` /
   `app_on` turning something on. The Mac does it, and answers with the `connections` and, when a sign-in started,
   its `page`: an `attempt` number, the `url` to open, and the `redirect` it comes back to. No
   `page`: none was needed, or it gives a code to enter (in the connections, as ever), or the server
   is on the Mac itself, whose browser has it.
2. The phone checks the page (https, and back to 127.0.0.1 with the `redirect` named), listens on
   that port of its own, and opens the page in `ASWebAuthenticationSession`. The callback with this
   sign-in's `state` is answered with a redirect to the app's scheme, which closes the sheet;
   anything else gets a 404. A port that's taken there: `another_port`, answered as `begin` is, with
   the sign-in started over at another.
3. `finish` hands over the callback's query as it came. The Mac checks the `state` (and `iss`),
   trades the code with the verifier only it has, and answers when that's done: the `connections`,
   and `why` when it didn't go through, in the words its own page uses. Its sheet closed, or left for
   five minutes: `cancel`.

The verifier, the client's secret and the sign-in never leave the Mac; the phone keeps nothing, and
the page's address and what came back are `Secret`s, in no log on either end. Only a device paired
over TLS can ask (a plain link or the web remote isn't told of the feature, and is refused), Muse
never (`muse_policy`), and the page goes only to the phone that asked: everyone else sees "Signing
in on your iPhone or iPad". One sign-in at a time for a connection: one open in the Mac's browser is
a `conflict`, one left on a phone gives way. An answer with another's `state`, a second answer or an
attempt that's over is refused.

```json
{"type":"phone_sign_in","id":"6","step":"begin","ask":{"action":"add_account","group":"google"}}
  → {"type":"phone_sign_in","re":"6","connections":{…},"page":{"attempt":12,"url":"https://accounts.google.com/…","redirect":"http://127.0.0.1:50123/callback"}}
{"type":"phone_sign_in","id":"7","step":"finish","attempt":12,"answer":"code=…&state=…"}
  → {"type":"phone_sign_in","re":"7","connections":{…}}
{"type":"phone_sign_in","id":"8","step":"another_port","attempt":12}   → as begin
{"type":"phone_sign_in","id":"9","step":"cancel","attempt":12}         → connections, no page
```

**Signing in to an agent from the phone** (`agent_sign_in`). Some subscriptions work only in their
maker's own app, which runs here. The phone's Settings › This iPhone › Add a subscription lists them
and asks this computer to open that app's sign-in, as Settings › Agents › Sign in does: the agent's
own page in the browser, or its command in Trek's terminal. The person finishes it here.

```json
{"type":"agent_sign_in","id":"10","agent":"claude-code"}   → ack: it's open, or it's signed in already
```

`bad_request` when the agent isn't installed here, `conflict` when it's turned off, its sign-in is open
in a terminal already, or Trek's window couldn't be opened for that terminal, all in words to show. A
sign-in in the browser starts over when it's asked for again: its page may have been closed. Nothing about the sign-in is sent to the phone: once it's done the agent joins the snapshot's
`agents`. Never by Muse.

Secrets the user types (`bot_check`, `set_key`, `add`, `set_values`, `set_client`) are sent only
over an encrypted link, are never held to send later, and are stored on the Mac alone: the phone
keeps none of it, and the Mac's logs print `Secret` values as `<secret>`.

```json
{"type":"bots","id":"1"}
  → {"type":"bots","re":"1","bots":[{"id":"b1","name":"Lead","platform":"trek","detail":"Plans the week","state":"working","words":"Working","on":true,"can_pause":true,"busy":true}],"platforms":[...],"roles":[...],"agents":[{"key":"claude","name":"Claude Code"}],"pals":["…"]}
{"type":"bot_check","id":"2","platform":"telegram","secret":"…"}
  → {"type":"bot_check","re":"2","check_id":"c1","account":{"name":"@trek_bot","bots":[{"id":"7","name":"Trek bot","detail":"@trek_bot"}],"models":[]}}
{"type":"bot_add","id":"3","check_id":"c1","remote_ids":["7"],"name":""}   → bots
{"type":"connection_action","id":"4","action":"sign_in","name":"outlook"}
  → {"type":"connections","re":"4","servers":[{"name":"outlook","entry":"microsoft-365","title":"Microsoft 365","summary":"Outlook, Teams","remote":true,"on":true,"state":"signing_in","words":"Enter the code","next":{"kind":"cancel"},"sign_in":{"url":"https://microsoft.com/devicelogin","code":"K7QF2XMB"}}]}
{"type":"icon","id":"5","integration":"linear"}   → icon
```

`crates/trek-remote/src/protocol/integrations.rs` writes `ios/TrekTests/Fixtures/integrations-wire.jsonl`
from its own types and the phone's tests decode that file, so the two can't drift.

**Also**: a `user` item that isn't a prompt (a command Trek answered itself, a typed answer to a
question) says `"aside":true`: the Mac refuses to rewind to it or fork from it, so the phone
doesn't offer to. A thread's `cost` says how much of its prompts the prompt cache served, as the
Mac's status line does (`"cached":"92% cached"`, and `cached_detail` in words).

#### Caught up in 0.4.84

Fields beside what was there, each absent until there's something in it. A phone from before them
skips what it doesn't know, and one that knows them hides what its computer doesn't list.
`crates/trek-remote/src/protocol/catch_up.rs` writes an example of all of it to
`ios/TrekTests/Fixtures/catch-up-wire.jsonl`, there for the tests of both phone apps.

**`approval_about`**: the line under a card's command, as the computer's card has it (in English,
whatever language the computer's own is in). They're the agent's words, not Trek's and not the
command: draw them quieter than the command, below it.

```json
item: {"id":"r1","seq":7,"at":null,"kind":"approval","request_id":"r1","title":"Run command","detail":"cargo test -p auth","state":"pending","about":"Claude Code says: Run the auth tests"}
```

**`fast`**: the switch in the computer's model menu, only for a model with `"fast":true`. The
computer says nothing of what it costs or uses beyond its name, so a phone says "Fast" too. On a
model without it, turning it on is a `bad_request` and nothing of the change is made. A `new_thread`
that doesn't say `fast` starts without it, whatever the computer's own composer is on. A row says
`fast` while it's on for a model that has it. While `pending_switch` is there, a change of `fast` is
about its model, not the row's. Another agent or model keeps it on only when the one before had it,
the thread's own or the one it waits to switch to.

```json
{"type":"set_prefs","id":"1","thread_id":"t","fast":true}   → ack
```

**`turn_sign_in`**: the button the computer has under a failed turn's error (Claude Code's and
Codex's, on their normal login). It's on the row, not the error's item: it goes once the agent is
signed in, or the thread goes on. The phone shows `label` under the thread's last error, leaves out
the `hint` that error's text ends with, and asks for `agent_sign_in` with `agent`. No account is named.

```json
row: "sign_in":{"agent":"claude-code","label":"Sign in to Claude Code","hint":"Sign in to Claude Code again in Settings › Agents & Subscriptions."}
```

**`usage_accounts`**: an agent keeps its one row, its normal login's (`account` says what that's
called once there are others), and its other accounts are inside it, by the names the user gave them.
Who an account is signed in as isn't sent, nor an agent's own words for what went wrong: `error` is
"Not signed in" or "Couldn't read its usage". An account with nothing beside its `label` hasn't been
read yet (`loading` is true until it has): only `no_limits` says a plan has no limits.

```json
{"agent":{"key":"claude-code",…},"plan":"Claude Max","limits":[…],"account":"Default",
 "accounts":[{"label":"Work","plan":"Claude Team","limits":[{"label":"5-hour limit","percent":91.0,"window":"5h"}]},{"label":"Side projects","limits":[],"error":"Not signed in"}]}
```

**`basecamp_waits`**: "Waited on you", from an agent asking to the answer, and the threads behind it,
longest in all first (50 at most, `more` for the rest). Missing when nothing was asked.

```json
"waits":{"asks":14,"median":"40s","average":"4m","longest":"1h 5m",
 "threads":[{"thread_id":"t","title":"Fix the flaky auth test","agent":{…},"project":{…},"waited":"1h 12m","longest":"1h 5m"}],"more":2}
```

**`stay_reachable`** and **`last_selected`**, in `settings` and `set_settings`. The first holds the
computer's own sleep off on the terms its own switch has: only while it's plugged in and devices can
connect; choosing Sleep or closing the lid still works. `stay_refused` says its system wouldn't when
last asked. `last_selected: false` keeps the agent, model and effort as they are now; `true` with a
`default_agent`, `default_model` or `default_effort` beside it is a `bad_request`.

### Errors

```json
{"type":"error","re":"9","code":"not_found","message":"No thread 01J…"}
```

Codes: `bad_request` · `unauthorized` · `pairing_failed` · `rate_limited` · `unsupported_protocol` ·
`not_found` · `conflict` (e.g. the request was already answered) · `host_error`.

The Mac works on eight of a phone's reads at once; up to 64 more wait their turn (a list of bots asks
for every portrait together), and one past that is `rate_limited`.

## Mac side: `crates/trek-remote`

Independent of GPUI. The app implements one trait (or uses the channel adapter):

```rust
pub trait RemoteHost: Send + Sync + 'static {
    fn snapshot(&self) -> impl Future<Output = HostResult<Snapshot>> + Send;
    fn transcript(&self, thread_id: &str) -> impl Future<Output = HostResult<Transcript>> + Send;
    fn send(&self, req: SendRequest) -> impl Future<Output = HostResult<()>> + Send;
    fn new_thread(&self, req: NewThreadRequest) -> impl Future<Output = HostResult<String>> + Send;
    fn answer(&self, req: AnswerRequest) -> impl Future<Output = HostResult<()>> + Send;
    fn interrupt(&self, thread_id: &str) -> impl Future<Output = HostResult<()>> + Send;
    fn mark_seen(&self, thread_id: &str) -> impl Future<Output = HostResult<()>> + Send;
    // Defaults answer "This Mac can't …" (bad_request):
    fn set_prefs, thread_action, usage, basecamp, notes, note, create_note, save_note, delete_note,
       git_status, git_diff, git_commit, git_push, git_branches, git_switch, worktree_merge,
       worktree_remove, commands, settings, set_settings, turn_action, …, media, context_card,
       turn_preview, turn_diff, tool_output, upload_part, side_chat, wake_info, wake_peers, wake,
       carry_ask, carry_take, carry_state, carry_back, carry_piece, carry_done, carry_stay, carry_apart, schedule
    // Defaults built on `transcript`:
    fn transcript_for(&self, thread_id, after_seq, limit)   // what `subscribe` calls
    fn transcript_before(&self, thread_id, before, limit)   // a page, cut from the whole transcript
    // Called (not awaited) when a thread's last subscriber, across every phone, unsubscribes or
    // disconnects: the host can stop following it. In order with the calls after it.
    fn unwatch(&self, thread_id: &str) {}
}
```

`transcript_for` may serve just what the phone needs: items newer than `after_seq` when
`Transcript::base <= after_seq <= seq`, else the last `limit` items with `more` set. The server
cuts what it gets to the same shape either way, so a host can return everything.

(`send` returns `Option<Open>`: a screen the phone opens, for `/new`.) A new message type needs
its name in `server.rs`'s `CLIENT_TYPES` too: anything not listed there is refused as unknown
before it's parsed (`tests/server.rs` sends every one over the wire).

and pushes changes through `RemoteHandle::push(HostEvent::{Snapshot, Thread, ThreadRemoved, Item,
TranscriptReset})`. `ChannelHost` turns every trait call into a `HostRequest` with a oneshot reply on
an `async_channel`, which a GPUI app drains on its foreground executor. See the crate docs for the
integration checklist.

## The web remote: `site/remote`

Trek's remote for an Android phone: a web app at `https://trekdesktop.com/remote/` that pairs
with Trek from a QR code and then talks to it directly, as the iPhone app does. An
iPhone or iPad opening it gets "Get Trek for iPhone" instead
([Who it's for](#who-its-for)).

It speaks the same protocol (everything above), so it offers what the iPhone app offers, as far
as a browser can. It can be added to the home screen, where it opens full
screen like an app.

### How a page reaches Trek

A page can't pin a WebSocket's certificate, and the phone server's is self-signed, so a WebSocket
from a page would trust whatever answered. WebTransport can pin one: a page names the SHA-256 of
the certificate it expects (`serverCertificateHashes`), and the browser then takes a certificate
no authority vouches for. Browsers only allow this for an ECDSA P-256 certificate valid for 14 days
at most. So (`trek_remote::web`):

- **Transport.** The phone server also listens over UDP, at the same addresses and port, for
  WebTransport (HTTP/3 over QUIC, `wtransport`). A session is opened at `https://<address>:<port>/trek`.
- **Certificates, in a series.**
  - Each certificate is valid for 13 days. The next one starts 12 days later, so two overlap for
    a day. The newer one is served from the middle of that day, because a phone's clock may be
    hours out either way.
  - The series reaches six months ahead and grows as days pass. It's kept in
    `<data>/mobile/web-certs.json`, readable by the user alone, and on a released macOS build in
    the Keychain, where only Trek reads it.
  - The pairing link carries the hashes of the first two certificates. `paired` and `welcome`
    over WebTransport carry them all (`web_certs`, with when each is valid).
  - So a page that has connected once in six months knows the certificate it will meet. One that
    hasn't connected for longer pairs again.
- **Only Trek's page gets in.**
  - A session whose `Origin` isn't `https://trekdesktop.com` is refused with a 403 before anything
    is read. A session that names no origin is refused too: every browser names its page.
  - A session at another path gets a 404.
  - Then the phone server's own admission (which networks it serves) and its limit on
    unauthenticated connections apply, as for the iPhone.
- **The same protocol, read by the same code.** The page opens one bidirectional stream and speaks
  the WebSocket protocol on it: RFC 6455 framing, as a client, masked, with no HTTP upgrade first.
  The server wraps the stream as a WebSocket, so pairing codes, tokens, limits, pings and the
  session itself are the iPhone's code (`server.rs`: `connected`).
- **Pairing.** Settings › Phone & Machines › Show pairing code has a choice of Trek on iPhone or A
  phone's browser. A phone's browser comes first on Windows, where the iPhone app can't be built.
  - The browser's code is a link: `https://trekdesktop.com/remote/#p=<base64url JSON>`.
  - The JSON holds `{v, code, name, hid, routes, certs}`, about 300 characters in all, drawn as a
    QR code with low error correction.
  - Everything after `#` stays on the phone, because a browser never sends it to the site. The
    page takes the code out of the address as soon as it has read it.
- **Settings.**
  - `mobile.web` (on by default, "Let a phone's browser connect") turns the web remote off apart
    from the iPhone's.
  - Paired browsers are listed with the phones (platform `web`), and are unpaired the same way.
- **Chrome's Local Network Access.**
  - Chrome asks before a public page reaches a device on the local network, and it asks only after
    a tap. So the page's first connection comes from its Connect button. Once that's allowed, it
    connects by itself.
  - A browser that refused is told how to allow it in its site settings.
- **Windows Firewall.** Windows' question for Trek writes a rule for UDP as well as TCP, so
  answering Allow lets both in.
- **What's trusted.** The iPhone app trusts its own build. The web remote trusts what
  trekdesktop.com serves at `/remote/`.
  - The site is static and deployed from this repository's `main` branch. It loads no script
    from anywhere else, and its policy lets none run.
  - The page's token is kept in that origin's IndexedDB. It's good only on the user's own network,
    because Trek doesn't listen anywhere else.
  - A user who doesn't use the web remote turns it off ("Let a phone's browser connect") and keeps
    the iPhone's.

### Who it's for

Android phones, and a computer's browser. An iPhone or iPad has Trek's own app, so it's sent
there: opening the remote, it gets "Get Trek for iPhone" (`site/remote/iphone/`), whose one button
is the App Store's page for Trek. A nudge, not a lock: a browser may say it's anything.

- **At the site.** `site/_worker.js` (Cloudflare Pages' "advanced mode", one file, no build) runs
  for `/remote/` and `/remote/index.html` alone (`site/_routes.json`); every other address is a
  plain file as before. A User-Agent naming an iPhone, iPad or iPod (and not Android) gets the
  iPhone page at the remote's address. Both answers carry the remote's headers, set by the worker
  since Pages doesn't add `_headers` to a worker's answer, and `Vary: User-Agent`.
- **In the page.** `site/remote/js/platform.js` (`appleMobile`) asks again before `main.js`
  reads anything, and sends an iPhone or iPad on to `/remote/iphone/` (a pairing link's code is
  left behind). It also catches what the worker can't see: an iPad's Safari asks for desktop sites
  by default and says it's a Mac, so a Mac User-Agent with more than one touch point
  (`navigator.maxTouchPoints`) is an iPad. No Mac has a touch screen. Android's Firefox, asking
  for desktop sites, says it's a Mac with a touch screen too, so a Gecko browser isn't taken for
  one. The service worker keeps the iPhone page with the remote, so a Home Screen copy from before
  shows it offline too.
- **A computer's browser keeps the remote.** Nothing in it is for phones alone: it names a
  computer's browser when it pairs (`store.js` `deviceName`: "Chrome on Windows"), Chrome and Edge
  on a computer are supported (below), and the live check (`remote-e2e.mjs`) drives it in a
  computer's headless Chrome.
- `script/site/serve.mjs` runs the worker as Pages does, so a copy served here behaves the same.
  `script/site/test/iphone.test.mjs` checks both sides, and in headless Chrome as an iPhone, an
  iPad (a Mac with a touch screen), an Android phone and a computer.

### The page

- **How it's built.**
  - Plain ES modules with no build step, served with the rest of the site.
  - Preact and htm for the screens, marked and DOMPurify for answers, and KaTeX for math, all
    vendored in `site/remote/vendor/` with their licences.
  - `site/_headers` gives `/remote/*` a policy of its own: scripts are still the site's alone, but
    it may connect to any `https:` address (the user's computer), keep a service worker, and use
    the microphone (dictation).
- **The modules**, in `site/remote/js/`:

  | Layer | Modules |
  |---|---|
  | The wire | `frame.js` (WebSocket framing), `wire.js` (the WebTransport session), `link.js` (the pairing link) |
  | The connection | `client.js` (dial every address at once, hello or pair, requests and replies, reconnecting) |
  | Storage | `store.js` (IndexedDB: the paired machines and their tokens) |
  | State | `model.js` (the app's state and what the computer says) |
  | Screens | `screens.js`, `thread.js` and `items.js` (the screens), `secret.js` (a secret's card), `server-ask.js` (a server's question) |
  | Feature areas | `features/*.js`, each registered through `routes.js` |

- **The demo.** `?demo` (or "Explore the demo") plays a pretend computer in the page
  (`demo.js`), as the iPhone's demo mode does.
- **Working on it.**
  - `node script/site/serve.mjs` serves `site/` with its `_headers` at `http://localhost:8080/`
    (any port as its argument).
  - `TREK_WEB_REMOTE_PAGE=http://localhost:8080/remote/` makes a Trek offer links to that copy and
    let only it in.
- **Tests.**
  - `node script/site/test/run.mjs`, in both CIs, tests the page's plain code: the framing, the
    pairing link, the headers, and who it's for (`iphone.test.mjs`).
  - `cargo test -p trek-remote --test web` drives the server with a WebTransport client that does
    what the page does.
  - `node script/site/remote-e2e.mjs` runs it end to end on one machine. A capture build makes
    threads and a link, and headless Chrome or Edge pairs, allows a command, sends a follow-up
    and gives a secret the agent asks for.
- **Browsers.**
  - **Supported:** Chrome, Edge and Samsung Internet on Android (and on a computer).
  - **Not supported:** a browser without WebTransport, or without `serverCertificateHashes`.
    Firefox's support varies. The page says so instead of failing.
  - **iPhone and iPad:** sent to Trek for iPhone ([Who it's for](#who-its-for)).

### Notifications (Web Push)

The computer sends the web remote's notifications itself, through the phone browser's own push
service. There is no account, no key from anyone and no server of Trek's (`trek_remote::webpush`,
`crates/trek-app/src/push.rs`).

- **The key.** Each install makes a P-256 key pair (VAPID, RFC 8292) the first time it's needed.
  It's kept in `<data>/mobile/push-key.json`, readable by the user alone. A key file that doesn't
  read is replaced, and the phones then subscribe again.
- **Subscribing.** The page's Settings has "This phone's notifications" (`features/notify.js`).
  - `web_push` (feature `web_push`, over WebTransport alone) answers
    `{key, subscribed, enabled}`.
  - The switch asks for permission from its tap, as browsers require, and subscribes with
    `userVisibleOnly` and the computer's key.
  - Then it sends `web_push {subscribe: {endpoint, p256dh, auth}}`. `web_push {unsubscribe: true}`
    takes it back.
  - The server checks the subscription: an https endpoint, a 65-byte P-256 key and a 16-byte
    secret.
  - It's kept with that device in `devices.json` (`DeviceRecord.push`). Pairing the device again
    or unpairing it drops it.
  - The app hears `ServerNotice::PushChanged`, and turns phone notifications on when a phone asks
    for them.
- **Sending.** On each alert the phone would get (needs you, finished, failed, Continue on your
  phone, a test), the computer does the following for every subscribed device:
  - It encrypts the note (`aes128gcm`, RFC 8291) with a fresh key pair and salt.
  - It signs `Authorization: vapid t=<JWT>, k=<key>`, with `aud` set to the push service's origin,
    `exp` 12 hours ahead and `sub` set to `https://trekdesktop.com`.
  - It POSTs the note with `TTL: 86400`. `Urgency` is `high` for what needs the user and `normal`
    for the rest.
  - A 403 (made with a key this computer no longer has), 404 or 410 drops the subscription. A 429 or 5xx is tried again (4 s, 20 s). Anything else
    is logged.
  - The note is `{title, body, thread, host, tag}`, at most 3993 bytes. It holds the words the
    ntfy note would have, so with names off it doesn't say which thread.
  - The push service sees only the ciphertext, its size and when it was sent.
- **Showing.** `sw.js` shows every push, because a browser drops the permission of a page whose
  push showed nothing. The `tag` is `<host>:<thread>`, so a newer note replaces an older one.
  - Tapping a notification brings an open remote to the front and goes to the thread (a
    `postMessage`).
  - When no remote is open, it opens `/remote/#t=<thread>&h=<host>`.
- **One computer per browser.** A browser keeps one subscription, made with one key. Turning
  notifications on for one computer replaces another's, and the page says so when more than one
  is paired.
- **ntfy** is an optional second route (Settings › Notifications › Also through the ntfy app).

## iPhone app: `ios/`

SwiftUI, iOS 26 (Liquid Glass), bundle id `dev.trek.TrekMobile`. Its third-party packages are
MLX and `swift-transformers`, for models that run on the device. Building and running it:
[ios/README.md](../ios/README.md).

- **Threads** (home; the Mac app's word, used throughout the phone UI): large title, sections
  Pinned · Needs you · Working · Recent. Row: agent logo, title, status pill (Trek status colours:
  ember for anything waiting on you (approval, question, plan, interrupted), working in the
  secondary ink with a breathing dot, done-unseen emerald, failed red) or
  relative time; second line: project monogram in its hue, project name, branch, diff stat. Swipe
  to mark seen. Pull to refresh. One round "New thread" button over the foot of the Threads and
  Basecamp lists, above the glass tab bar: Threads · Basecamp (with a computer paired) · Notes · Settings ·
  Search. The list uses the hard scroll edge effect at the bottom, so rows pass cleanly under both
  bars instead of showing through.
- **Thread**: transcript with Markdown assistant text, collapsed tool groups ("Thought 2 times · ran
  4 commands · edited 1 file"), expandable rows with file chips coloured by file type, approval /
  question / plan cards pinned at the bottom while pending, a "Working… 1m 12s" line. Floating glass
  composer: text, photos, files, voice input, Steer/Queue toggle while working, send, stop.
- **New thread** sheet: "What are we building?", project chip, agent/model chip, worktree chip.
- **Pairing**: scan QR (camera) or type host:port + code + short fingerprint; links and scans go
  through the "Pair with <Mac>?" confirmation. **Demo mode** runs the whole app on realistic
  sample data with no Mac.
- **Settings**: paired Mac, connection state in words ("Connected over Wi-Fi", "This Wi-Fi may
  not let devices see each other. Trying Tailscale…") with Try now while it waits, its addresses
  (Wi-Fi, Tailscale), "Encrypted · pinned" / "Unencrypted", fingerprint, follow-up default, demo
  mode, unpair.

### Transcript components: Mac and phone

What the Mac's transcript and composer draw, and what the phone draws for the same thing. *same*: the phone draws it as the Mac does, in
its own layout; *reduced*: it shows less; *missing*: it shows nothing, or raw text.

| Component (Mac source) | Phone | Phone source | Note |
|---|---|---|---|
| PR card: creating, checks, conflicts, Resolve conflicts, ready, Merge, merging, merged, closed (`pr_card.rs`, Row::Pr) | same | `Views/Cards/PrCard.swift` | A `card` item, live. Checks and commits as a list where the Mac draws a branch graph; Merge asks first. |
| CI run card: jobs, elapsed, passed/failed, Re-run, View log (`pr_card.rs` Kind::Run) | same | `Views/Cards/RunCard.swift` | Jobs as rows (spinner, tick, cross, time) where the Mac draws lanes; the clocks tick on the phone. |
| Release card: version, channel, platforms, building, publishing, published, notes, failed (`pr_card.rs` Kind::Release) | same | `Views/Cards/ReleaseCard.swift` | "Assets" are the platforms the jobs build ("Mac and Windows downloads are up"), as on the Mac. |
| Composer status chip for the newest card (`composer.rs` chip_row, `pr_card::status_chip`) | same | `Views/Cards/CardChip.swift` | Lingers 4 s after a good finish; a failure stays until the next message. Tap shows the card in a sheet. |
| Composer chip: "Create PR" | same | `Cards/CardChip.swift` CreatePR | Offered on a branch with work and no PR card while idle; sends "Create PR" as the Mac does, "Creating PR" until the card comes. |
| Composer chip: last turn's changes "N files +a −r" | reduced | `Thread/GitSheet.swift` | The toolbar shows the working tree's count, not the last turn's. |
| User message bubble, long text (Row::User) | same | `Transcript.swift` UserBubble | "Show all" opens the whole message in a sheet. |
| User message images (Row::User) | same | `Thread/MessageImages.swift` | |
| User message actions: time, edit, rewind, fork, copy | same | `Thread/MessageActions.swift` | |
| Consult line under a message (`orch::split_consult`) | same | `Model/MessageParts.swift`, `Thread/MessageNotes.swift` | Parsed on the phone: the bubble shows what was written, the line "Consulting Sol · High · advice, then implement" with the logos. The editor side bar's context and Ask mode come off as chips. |
| "Asked to restate it first" line (`restate::split_restate`) | same | `Model/MessageParts.swift`, `Thread/MessageNotes.swift` | |
| Videos attached to a message (`video::AttachedVideos`) | same | `Thread/MediaViews.swift` AttachedVideos | `user.videos`; poster, then plays here, fetched with `media` (a Mac without it: "on your Mac"). |
| Wake row: folded "↳ summary" of sub-agent results (Row::Wake) | same | `Thread/MessageNotes.swift` WakeRow | Folded to the Mac's summary; tap for what came back. No edit, rewind or fork on it. |
| Assistant answer, long-answer parts (Row::Assistant) | same | `MarkdownText.swift`, `MarkdownParser.swift` | CommonMark's blocks as the Mac reads them: rules (the recap's `---`), ATX and setext headings (`#128` is text), lists that keep the number they start at across blank lines and what's under an item, nested by their indentation, task boxes (read-only), a quote as one block, hard line breaks. Not read: indented code, HTML blocks. Parsed in the background as a transcript arrives; a streaming answer is parsed from its last settled block on. |
| Code blocks (`md.rs`) | same | `CodeBlockView.swift` | Language over the code, Copy. A fence closes only on its own character and at least its own length, so Markdown shown inside Markdown survives. |
| Tables (`md.rs`) | same | MarkdownText | Scroll sideways. |
| Math, inline and display (`math`) | same | `Views/Math` | |
| `trek-viz` visualizations, all 11 kinds (`visualization/`) | same | `Views/Viz`, `Model/VizRead.swift` | Every kind draws, and so does every finished block: one the strict reader refuses goes through the web remote's forgiving reader (`Resources/viz-read.js`, run in JavaScriptCore), held to the Mac's by the cases in `crates/trek-core/fixtures/viz-broken.json`. |
| `trek-html` interactive artifacts (`artifact/`) | reduced | `LivePage.swift` | Run on a tap (the Mac runs it by itself). While its fence is open: a quiet "Building…" card (a `trek-study` block too), nothing to run. The Mac's rules for everything else: a line when a page fails or has nothing to see (`LivePageHealth.swift`, the same script), the question about a blocked site (`LivePageNet.swift`; its "Always allow" list is the phone's own, in Settings › Interactive pages), the 2 MB limit, a tutor's question that can't be asked as its words, and a page whose process ends run again three times before it says so. WebRTC and preconnects, which WebKit has no public switch for, are closed by `LivePageWall.swift`; a study card's maths is drawn by the app (`LivePageMath.swift`), as in an answer. WebKit doesn't give the phone an error's own words, so "Details" there has the addresses that didn't load. Of the page API only `send`, `copy` and a study card's own calls. |
| Local images in answers, `![](path)` (`md.rs` LocalImage) | reduced | `Thread/MediaViews.swift` AnswerImages | A line of pictures, on its own or straight after text, in a list item or a quote: drawn under the text; from the Mac (`media`, scaled) or the web; tap for full screen. A picture in the middle of a sentence still shows as its alt text. |
| Videos linked in answers (`video::AnswerVideos`) | same | `Thread/MediaViews.swift` AnswerVideo | A link to a video on a line of its own: a file on the Mac comes in pieces (`media`), an https one plays from the web. |
| File and path chips in answers (`md::link_path`) | reduced | `InlineMarkdown.swift` | Drawn, but a tap doesn't open the file. |
| Reasoning, "Thought" (Row::Reasoning) | same | Transcript ToolRow | Markdown, in the group. |
| Tool group summary (Row::ToolGroup) | same | Transcript ToolGroupView | |
| Tool row: chips, status, output (Row::Tool) | reduced | Transcript ToolRow | File chips with lines, and the Mac's status mark at the end (spinner, tick, red cross; grey when it was cut off). Output is the last 4 KiB, with a line that says so, and "Show all" fetches up to 256 KiB. |
| `watch_video` row with player and frames (`video::WatchedVideo`) | same | `Thread/MediaViews.swift` WatchedVideoView | `tool.watch`: the video card and the frames the model saw, each opening full screen. |
| Sub-agent row: live state, answer as markdown (Row::SubAgent) | reduced | ToolRow, `Thread/SubAgentsCard.swift` | In the transcript an "Agent" step with 4 KiB of raw output; live state in the footer card. |
| Notice row (Row::Notice) | same | ThreadView `.notice` | Its inline Markdown is drawn (bold, `code`), where the Mac drops the marks. |
| Error row (Row::Error) | same | ThreadView `.error` | |
| Limit row (Row::Limit) | same | ThreadView `.limit` | |
| Handoff row (Row::Handoff) | same | `Thread/TurnBadges.swift` HandoffRow | `from_agent`/`to_agent` glyphs. |
| Thread links (Row::Lineage) | same | `Thread/ThreadLinkRow.swift` | A `trek://thread/<id>` link in an answer opens that thread when this iPhone lists it (`Model/TrekLink.swift`), and says so when it doesn't. |
| Turn footer: copy, time, undo, retry, fork (Row::TurnEnd) | same | MessageActions TurnActions | |
| "Verified" badge on the turn footer | same | `Thread/TurnBadges.swift` VerifiedBadge | `turn_end.verified`; a tap says what ran. Just the seal on the latest turn, where the actions are out. |
| Restate check: "Is that what you meant?" | same | `Thread/RestateCheck.swift` | Go ahead sends the Mac's go-ahead (with the held-back consult); Not quite brings the keyboard up. |
| Changes card (`changes_card.rs`) | same | `Thread/ChangesCard.swift`, DiffSheet | |
| Rewind/undo/retry confirmation with its files (`confirm_card`) | same | `Thread/ConfirmSheet.swift` | `turn_preview`: "Also restore files" with each file and what happens to it, and the recap note. An older Mac: the two-button dialog. |
| Approval card (`live_footer`) | same | `RequestCards.swift` | |
| A sub-agent's approval, question or plan on its parent (`live_footer`, `sub_agent_asking`) | same | `Thread/SubAgents.swift` SubAgentAskLine, `Model/SubAgentAsk.swift` | The sub-agent's own card over the parent's composer, under "Sub-agent “…” is asking" and Open it; the answer goes to the sub-agent's thread. The same card as the thread's own: the destructive-command warning, Face ID before Allow for this session. A secret's card too. |
| A secret's card (`secret_card`) | same | `SecretCard.swift`, `Model/SecretEntry.swift` | In the notice's place, the thread's own or its sub-agent's. See "A secret from another computer". |
| What a remote server asks (`server_card.rs`) | same | `ServerAskCard.swift`, `Model/ServerAsk.swift` | Its words and its own choices, in the notice's place. See "What a server asks". |
| Question card (`question_card`) | same | RequestCards QuestionCard, `AnswerField.swift` | A secret answer is masked as it's typed (an eye to check it) and in the transcript after. |
| Plan card (`plan_card`) | same | RequestCards PlanCard | |
| Working bar and live group (`working_bar.rs`, `activity.rs`) | reduced | WorkingLine, WorkingFooter | One "doing now" line. |
| Background strip (`background_strip.rs`) | same | `Thread/BackgroundStrip.swift`, `Thread/BackgroundTaskView.swift` | A row at the message box's top, turn or no turn: the command, "Running" and for how long, its last line, Stop; tapped, its output. The "at work" chip lists them too. |
| Sidebar row's small icons (`sidebar/look.rs` `Icons`) | reduced | `ThreadsView.swift` ThreadRow | The agents helping in it, a message not sent, its computer when several are paired, a quiet thread's pin. Not on the row: its worktree, open pull request or missing folder, that it moved to another computer, and a pin while it's at work. |
| Sidebar row's background dot (`sidebar.rs` `live_line`) | same | `ThreadsView.swift` ThreadRow, BackgroundLine | The sky dot by the time and "Running <command> <time>" under the title; kept out under its project. Grouped by status: "In the background". |
| Context ring and popover (`context_popover.rs`) | same | `Thread/ThreadStatus.swift`, `Thread/ContextBreakdown.swift` | `context_card`: the segmented bar and its rows, Compact now (`thread_action compact`). Usage windows are in the Usage sheet. |
| Limit bar: Resume at reset, Try again, Snooze, Switch agent (`composer.rs`) | same | `Thread/ComposerNotes.swift` LimitBar | The row's `pause`; `limit_actions`. Switch agent opens the model picker. |
| Offline bar: Try now, Stop (`composer.rs` `offline_bar`) | same | `Thread/ComposerNotes.swift` OfflineBar | The row's `offline_wait`; `limit_actions`. |
| Queued follow-ups (composer) | same | `Thread/QueuedStrip.swift` | |
| Slash command picker (`composer/pickers.rs`) | same | `Thread/CommandPicker.swift` | `/side` is the phone's own row among Trek's (`SideCommand`), where the Mac serves `side_chat`. |
| Side Chat (`ide/ai/`, `Scope::Side`) | reduced | `Thread/SideChatSheet.swift`, `Model/SideChat.swift` | A sheet over the thread, from `/side` (what follows it is asked at once) or the thread's menu: the thread's newest side chat, or a draft whose first message starts one; New side chat in its bar. One at a time, no tabs or history, and the model is the thread's until it's changed in the sheet. |
| Pictures in a message and in an answer (`md.rs` LocalImage, the preview) | same | `Thread/MessageImages.swift`, `Thread/MediaViews.swift`, `Thread/PictureMenu.swift` | A long press on one (a thumbnail, an answer's picture, the full-screen viewer) offers Save to Photos, Copy and Share…; saving asks for add-only Photos access (`Model/PictureKeeper.swift`). |
| Model, effort and access chips (`composer.rs`) | same | `ThreadSettingsBar.swift` | |
| Consult pill (`composer.rs`) | same | `Thread/ConsultPicker.swift` | In the settings row; who, how (advise, discuss, arena), then implement or report; sent with `send.consult`. |
| Quote and Consult over words selected in an answer (`thread_view/selection.rs`) | same | `Thread/SelectionMenu.swift` | Ahead of Copy in the system's own menu, iOS 27 on (before it a `Text` is taken whole: Quote under the answer). One paragraph, list item, table cell or code block at a time. Consult quotes and opens the consult sheet; it's there only while the computer is connected and serves `consult` (the Mac also hides it for an agent that can't consult, which the phone isn't told). |
| Composer status lines ("Another thread is also editing this folder", …) | reduced | `Thread/ComposerNotes.swift` FolderSharedLine | The row's `shares_folder`. No "Use a worktree next time"; cost and cache are in what the ring under the title opens, and the cost is also a row in the thread's menu. |

The demo Mac plays the cards (`Demo/DemoCards.swift`; the thread "Ship the session refresh fix", `-TrekDemoCard <state>` to
hold one state).

The demo Mac plays the rest of the transcript in two threads (`Demo/DemoTranscript.swift`,
`MockHostTranscript.swift`): "Cache the session lookups" (`t-parity`: a consult, a restatement
and its check, sub-agents reporting back, a thought in Markdown, code, a verified turn, a picture
and a video in an answer, a video attached to a message, a watched video's frames, Create PR and
the folder-shared line) and "Port the docs search to Rust" (`t-limit`: a handoff, then the limit
bar). It sends pictures but no videos, so their cards say they couldn't be loaded.

### Voice input

The composer's microphone button speaks a message instead of typing it (`Speech.swift`,
`Composer.swift`). First use asks for the microphone and for Speech Recognition; the audio never
leaves the phone as a message — it becomes text in the composer, and the Mac only sees it when the
message is sent like any other. `SFSpeechRecognizer` runs on an `SFSpeechAudioBufferRecognitionRequest`
fed by an `AVAudioEngine` tap, on-device when `supportsOnDeviceRecognition` says it can.

While it listens the field swaps for a Text run — typed words plain, interim words italic grey,
revised as each partial result arrives — and the toolbar's place is taken by a waveform of the
tap's levels. ✓ keeps the words after whatever was typed, ✕ drops them. Listening doesn't stop on
silence: when the recognizer closes a round it gets a fresh request and keeps the round's words.
Only ✓, ✕, backgrounding (which keeps the words) or an error — shown as a toast — ends it. It works
with no Mac connected at all.

### Siri, Shortcuts and Spotlight

App Intents in the app itself (`ios/Trek/Intents/`: `Intents.swift` the intents and App
Shortcuts, `Voice.swift` and `VoiceThreads.swift` what they find and say, `Entities.swift`
projects, agents, models and threads). Each is
a spoken phrase with the app's name, a Shortcuts action, a Spotlight result and an Action button
choice:

| Intent | Says | Gives back to Shortcuts |
|---|---|---|
| What Needs Me | The threads waiting on you, newest first, three read out ("And 2 more") | The threads |
| Is My Agent Done | The latest thread (or one picked): still working and what it's doing, waiting on you, or finished and how much it changed | The thread (`done`, `needsYou`, `status`) |
| Allow Waiting Request | Reads the request back ("Claude Code in “Migrate the schema” asks: Run ./migrate. Allow it?") and allows it on a yes | — |
| Deny Waiting Request | Denies it | — |
| Start a Thread | Asks which project and what to do; starts it with the agent and model named (optional Agent and Model, from each machine's catalog; a model alone means its agent), else the machine's default agent, model and effort, in a worktree when the project is a repository (as the New thread sheet) | — |
| Answer the Agent | Reads the question out with its options ("Codex in “Rate limit the /login endpoint” asks: Where should the counters live? Options: Redis, Postgres or In memory."), takes the answer ("the second one" picks Postgres; other words go as typed), says it back and sends it on a yes. A secret question is left to the app | — |
| What Did My Agent Do | The latest thread's (or one picked) last turn: what it ran, read and changed, and the start of what it said; still working, or now waiting on you | The thread |
| Stop a Thread | Says which thread, for how long and what it's doing, and stops its turn on a yes (`interrupt`) | — |
| Read Me the Plan | Reads the plan waiting (whole when short, its steps when long), then Approve or Reject; a rejection asks what should change | — |
| What's Running | The threads at work on every paired machine (this phone's too), machine by machine, five read out | The threads |

Allow and Deny answer an approval the machine sent with its row (`ask`, as the Live Activity's
buttons do); with several waiting, voice asks which. Answer the Agent, Read Me the Plan and What
Did My Agent Do read the thread's transcript once (`subscribe` with a limit, every pending request
included) and let go of it again unless the app has the thread open; a sub-agent's question or plan
is answered in its own thread (`needs_thread`). A sub-agent's approval is named and left to the app. Every intent asks a locked phone to unlock first
(`requiresAuthentication`): threads are private, and an Allow runs a command on a computer.

iOS starts the app in the background for one when it isn't running: `Voice.current()` starts its
machines, then `reach` waits for each to connect and list its threads, for at most 10 s; whatever
answered is used and the rest is named in what's said (ios/docs/never-hangs.md). The sharing
question asked before a first message is never raised behind a voice: Start a Thread says to open
Trek once instead; an answer or a plan's feedback is the user's words too, and the same holds.
Project, agent and model names are kept from each machine's last list (`VoiceCatalog`), so one
can be named before its machine has connected, and voice relearns them when they change
(`updateAppShortcutParameters`). No Siri entitlement is needed for App Intents.

With no computer paired, This iPhone is the only machine and voice works with it alone: its
threads are what needs you and what "my agent" means, no machine is named (one is named only when
the threads live on more than one), and Start a Thread offers "This iPhone" as its place (no
project, as the New thread sheet starts one there) once the phone has a model. The project is
picked inside the intent rather than by the system: the only place there is, else a choice, else
"There's nowhere to start a thread yet…", never a silent stop. Bots and Connections stay hidden:
only a machine that lists `bots` or `connections` shows them, and This iPhone lists neither.

App Intent text (titles, descriptions, prompts, phrases, short titles) never names a product of
the phone's maker: App Store processing refuses it (ITMS-90626). `ios/scripts/intent-words.py`
reads the text the build extracted (`Metadata.appintents`) and `testflight.sh` runs it on every
archive; spoken answers use the machine's own name ("Studio") instead.

### Finding the Mac (phone side)

Where the phone was paired doesn't matter: it looks for the Mac afresh wherever it is
(`ios/Trek/Net/TrekClient.swift`, `MacFinder.swift`; the decisions are plain values in
`Reach.swift`).

- **Candidates, dialled at once.** Each search gathers every way to the Mac: what Bonjour finds on
  this network for the paired Mac's id (`_trek._tcp`, TXT `id=`), where it answered last, the
  `routes` from the last `welcome` (or the code's `alt`), addresses it answered at before (up to 6,
  kept with the pairing), and its tailnet address. Bonjour gives two kinds of candidate for each
  interface the record is seen on: the service itself (dialled as
  `NWConnection(to: .service(name:type:domain:interface:))` with the same pinned TLS, so
  Network.framework resolves it there and does the interface choice and link-local scoping), and
  the addresses it resolves to there (`DNSServiceResolve`/`DNSServiceGetAddrInfo`, IPv4 and IPv6).
  A link-local address keeps its interface scope (`[fe80::…%en5]:7420`, `169.254.x.y%en5`) and is
  dialled with Network.framework rather than as a URL (a URL can't carry the scope); one with no
  scope at all, and loopback, are dropped. On Wi-Fi the local ones are dialled at once and the
  tailnet 250 ms later (off Wi-Fi the other way round), so on the Mac's Wi-Fi the tailnet isn't
  dialled for nothing. Each dial has 8 s to open.
- **The cable to the Mac.** The Mac's mDNS responder also advertises on the USB link to an iPhone
  plugged into it, and Trek on the Mac listens on all interfaces (`[::]:7420`), so a phone on a
  network that keeps devices apart (a guest Wi-Fi) can still reach it over the cable. A record seen
  on an interface that isn't Wi-Fi is dialled first in the round: its service, then its addresses
  there, then the Wi-Fi's. An interface is the cable when its name says so (`anpi…`, `anri…`, `usb`),
  or it's wired with only self-assigned addresses; a wired one with an address of its own is
  Ethernet; `utun`/`ipsec` is Tailscale. What's tied to an interface (the service on it, a scoped
  address) isn't kept as where the Mac answers: the Wi-Fi address stays the one dialled first next
  time.
- **The first to open wins.** A socket counts as open once TLS accepted the pinned certificate and
  the WebSocket upgrade went through; it alone sends `hello` (or `pair`), and every other dial is
  closed. Only one authenticates: the Mac replaces a device's older connection with its newer one,
  and a code works once. Where it answered becomes the address dialled first next time (kept in the
  Keychain with the routes and the earlier addresses).
- **Triggers, not timers.** A new search starts at once when the network changes (`NWPathMonitor`:
  Wi-Fi joined, another interface such as Tailscale's coming up, back online), when the app comes
  to the front, when the user taps Try now, and 0.5 s after a working connection drops (where it
  answered first). While nothing answers, rounds go after 1, 2, 4, 8, then every 10 s, and the
  Bonjour browse stays open: a Mac that appears is dialled the moment it's seen.
- **Words that explain.** The Threads list and Settings say what is going on: "Looking for
  <Mac> on this Wi-Fi…", "Found on Wi-Fi, connecting…", "Found <Mac> over USB, connecting…". Once
  connected they name the path, from the interface the winning connection runs over (or the one
  Bonjour saw the Mac on, or the phone's own network for a plain address): "Connected over USB",
  "over Ethernet", "over Wi-Fi", "over Tailscale". After 3 s with nothing on the local network:
  "This Wi-Fi may not let devices see each other. Trying Tailscale…", or without a tailnet address
  "…Use the same Wi-Fi at home, a hotspot, or Tailscale on both." When the Mac's record is seen on
  the cable and the Wi-Fi dials fail, "This Wi-Fi keeps devices apart, but the USB cable should
  work. Connecting to <Mac> over USB…" while the cable is still being dialled (every round, first);
  when the cable fails too, it says so and asks whether Trek on the Mac is up to date. When the
  Mac's record is seen on the Wi-Fi but it doesn't answer, it says the network may keep devices
  apart; on the Wi-Fi where the Mac answered before (the phone's subnet holds that address), "isn't
  answering on this Wi-Fi. Is it awake, with Trek open?"; and it names Tailscale not answering,
  Local Network being off for Trek, and no network at all.
- **Local Network permission and the cable.** Bonjour always needs it (TN3179: "All Bonjour
  operations require local network access"), and the USB link is an Ethernet-like,
  broadcast-capable interface with link-local addresses, so an outgoing connection over it is
  local-network traffic too as far as the technote's definition goes (it doesn't mention USB). With
  Local Network off for Trek the cable doesn't help: the phone says so and tries Tailscale.
- **Heartbeat.** Once connected the phone pings every 10 s and drops a connection the Mac has been
  silent on for 25 s (the Mac pings every 20 s and drops a phone silent for 60 s). Coming to the
  front or changing network, it pings at once and drops the connection if nothing comes back in
  4 s. Every connection resyncs: the Mac sends a `snapshot` after `welcome`, and the phone
  subscribes again to the threads it has open and asks again for what its screens were waiting on.

### Implementation notes

- Before authentication, malformed JSON or any type other than `pair`/`hello` gets `unauthorized`
  and a close; a `pair`/`hello` with bad fields gets `bad_request` and a close. After it, bad input
  gets `bad_request` and the connection stays open.
- The protocol version is checked before the code, so a version mismatch doesn't count as a wrong
  attempt. `rate_limited` is reserved; burned or expired codes, and an address still backing off,
  answer `pairing_failed` (the message says how long to wait).
- Actions are always acked (without `re` when they carried no `id`); `unsubscribe` only with an `id`.
- Each connection runs its host calls one at a time in the order sent, off the socket loop, so a
  slow host never stalls pings or pushes and a `send` then `interrupt` can't be reordered.
- Items pushed while a `subscribe` is loading are held and sent right after the transcript (only
  those with a higher seq). A connection that falls behind on events gets a fresh `snapshot` and a
  `transcript_reset` for each subscribed thread. A phone silent for three ping intervals is dropped.
- `devices.json` is written with mode 0600; an unreadable one is moved aside and phones pair again.
- A device in it that this Trek didn't pair is held: it gets an error that says so when it connects,
  and nothing else, until the owner says it's theirs (docs/ground-worker.md, "What Trek checks its
  own files by").
- The Mac sets `advertise` (its LAN and tailnet addresses) for the QR code and the `routes` in
  `welcome`, and listens on every interface (`[::]:7420`, or `0.0.0.0:7420` without IPv6), judging
  each connection by the addresses it arrived on; an address change updates what is advertised
  without restarting the server, so a phone on another route stays connected.
- The phone reads lists element by element: a thread in a `snapshot`, an item in a `transcript`
  or a search result that doesn't decode is left out (and logged), not the whole message. Enums
  with a value it doesn't know (`send` modes, Basecamp ranges, states…) fall back to a default; an
  agent without `models` reads with none.
- The phone offers what the Mac's `features` list: an older Mac's phone sees no search on the Mac,
  no sub-agents to open, no `/side` and no Side chat in the thread menu, and the thread menu as
  it was.
- A transcript has more than one reader on the phone (`AppModel.subscribe(_:as:)`): the thread's
  own screen, and a parent showing its sub-agent's request. The Mac hears `unsubscribe` when the
  last of them lets go, and `mark_seen` only for the thread's own screen, while it's the one in
  view (see `mark_seen` under Actions).
- Drafts are the phone's own; nothing of them is on the wire. Each thread's composer belongs to
  the model (`AppModel.composer`), keyed by the thread's qualified id (`host:thread`), so its text,
  photos and files are there again when the thread is opened again in the same run. The text is
  also written to `Application Support/drafts.json` as it changes and when the app leaves the
  front (`DraftStore`, `ios/Trek/Model/Drafts.swift`), so it survives iOS ending the app; the
  new-thread sheet's text has a key of its own. Kept: the newest 50, 20,000 characters each, for 30
  days; a draft goes when its message is acked, when the Mac says `thread_removed`, and with its
  machine's pairing. A message is taken out of the composer as it's sent and put back if the Mac
  doesn't ack it, also when the thread's screen has gone by then (the toast then says "Not sent.
  Your message is back in the thread's draft."). Nothing is sent while the Mac is out of reach,
  and nothing is queued on the phone: the text stays in the composer.
- An item whose `kind` the phone doesn't know isn't left out without a word: a run of them is one
  muted row, "Update Trek on this iPhone to see this".
- The new-thread sheet starts from the machine's `settings` (`default_agent`, `default_model`,
  `default_effort`) as far as its agents offer them, else its first agent. An agent's icon is
  asked (`icon`) of a machine that lists the agent, not of whichever machine is picked.

## The Mac side: `crates/trek-app/src/remote.rs`

- **Settings › Phone & Machines** turns the server on (off by default; `[mobile]` in settings.toml:
  `enabled`, `port` 7420, `reach` wifi or tailscale). It advertises the Wi-Fi or Tailscale address in
  the pairing code; on Wi-Fi it names the tailnet address too when Tailscale is up, in `alt` and
  `routes`, while "Tailscale" is the tailnet alone. It asks `tailscale status --json` whether an iPhone is in the
  tailnet, and says so when none is (or none is online). TLS comes from `mobile/identity.{der,key}` in Trek's
  data folder (the key 0600; in the Keychain on a released macOS build), and keeps paired devices in `mobile/devices.json`. The Tailscale
  address is the one `tailscale ip -4` names, else a 100.64/10 address on a `utun` tunnel (that
  range alone is also carrier-grade NAT). The page
  shows the QR code, the code and the 16-character fingerprint, and the paired phones with Unpair.
- **Requests** (`crates/trek-app/src/remote.rs`) come through `ChannelHost` and are answered on the
  main thread from the workspace. Transcript items are numbered by index (`i<n>`), requests as
  `r<request id>`; each thread keeps its own `seq`, bumped for every new or changed item; a
  transcript shorter than what was sent (a rewind) sends `transcript_reset`. Answered requests are
  re-sent with state `resolved`.
- **Changes** go out every 250 ms while a phone is connected: thread rows that changed (and
  removals), and the items of transcripts a phone has open. A tick costs what changed, not how
  long the thread is: a thread whose transcript didn't move costs nothing, and one that did is
  looked at from the first item edited on (`Transcript::take_edited_from`, which every change goes
  through; plus the item streaming before and now, and everything if the thread's folder moved).
  Requests are compared when the revision moved or they differ; turns' changed files are counted
  for turns that just ended, when a count comes in (`WorkspaceEvent::TurnChanges`), or while one
  waits. Threads no phone has open are dropped from the tick (`unwatch`) and kept as last sent, so
  a phone opening one again carries on (seq, and a delta for its `after_seq`). Items no phone was
  sent (left out by a `limit`) aren't followed until a page asks for them.
- **Turn actions** (`turn_action`) call the same `Workspace` methods as the buttons:
  `undo_turn`, `retry`, `rewind` (files restored when asked and `restorable_checkpoint` has one),
  and `fork_quietly`, `fork_thread` without opening the fork.
- **Timing** (a 3000-item thread, test profile, `tests::remote::timing_of_a_long_thread`): a
  subscribe with `limit: 200` takes 0.2 ms (the whole transcript 13 ms), a page of 200 0.2 ms, a
  re-subscribe with nothing new 5 µs; a tick 2–8 µs idle and 4 µs while streaming.
- **Mock history**: `mock:history <n>` (with `TREK_MOCK_AGENT=1`) plays `n` rounds of five items at
  once (a thought, a read, a search, a command, an edit with its lines, an answer with code and a
  table): `mock:history 500` makes a 2500-item thread for trying all this end to end.
- **Trek's own slash commands** run from the phone as typed on the Mac (`remote/commands.rs`):
  `/permissions` and its aliases through `set_hand_holding`, which keeps Full access behind the
  unlock; `/consult` and `/restate` rewritten as the composer does; `/new` and `/clear` answered
  with `open` for the phone's sheet. A thread started from the phone doesn't move the Mac's screen
  or open a tab.
- **Rows** carry the composer's context ring and cost line (once the thread is loaded), the effort
  label, sub-agents and background work (as the sidebar card counts them), the worktree's base and
  the folder's git state. Times come from `Instant`s through a fixed anchor, so an unchanged row
  isn't sent again every tick.
- **Usage** (`remote/usage.rs`), **Basecamp** (`remote/basecamp.rs`, sharing `basecamp.rs`'s
  `Summary` and wording: `summary`, `cost`, `Bar::line`, and for older phones `greeting_line`,
  `tile_data`, `profile_line`…), **notes** (`remote/notes.rs`, bumping
  `Workspace::notes_epoch` so the Notes screen reloads), **git** (`remote/git.rs`, the Git panel's
  `snapshot`/`git` and `trek_core::worktree`'s review, merge and removal, the confirmations'
  wording from `worktree_ui::losses`), **settings** (`remote/settings.rs`).
- **Sub-agents, the thread menu and search** (`remote/sub_agents.rs`, `remote/thread_actions.rs`,
  `remote/search.rs`): unlisted rows are the listed threads' sub-agents (`Workspace::children`,
  every depth) and threads a phone has open that aren't listed, built and compared with the rows;
  a parent whose sub-agent waits takes its request as the sidebar card does. A side chat a phone
  has open is an unlisted row too (`remote/side_chat.rs`: `Workspace::side_chat_of` finds a
  thread's newest, `start_side_chat_beside` starts one without the main window's route). Snooze, wake, mark
  unread and regenerate title call the menu's own `Workspace` methods (`snooze`,
  `snooze_until_morning`, `snooze_until`, `unsnooze`, `mark_unread`, `regenerate_title`); delete
  words its confirmation as the sidebar and `worktree_ui::confirm_leave` do. Search runs
  `Store::search` off the main thread, as the sidebar's does.
- **Changed files per turn** go out as `changes` items from one function, `turn_changes`, which
  answers `None` until the Mac works them out (`Workspace::turn_changes`).
- `cargo run -p trek-remote --example probe -- '<trek://pair link>' [--thread <id> [--limit 200]
  [--before first] [--send "…"] [--answer allow|deny]]` is a phone in a terminal, for testing a
  running Trek (`--limit` and `--before` open a thread at its end and page back to its start,
  timing each). It sends only to a
  thread named explicitly: a message reaches a real agent in that thread's folder.
