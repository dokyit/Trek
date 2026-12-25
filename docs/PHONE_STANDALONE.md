# Trek on the phone, with no Mac

Status: plan, 2026-12-07. Phases 1 and 2a are on main since 2026-12-11; phase 2b (ChatGPT plans,
the user's own servers, finding models on Hugging Face and its sign-in) was built on 2026-12-14.
Later phases wait for a go.

Today the iPhone and iPad app (`ios/`, TestFlight "Trek: Coding Agent Inbox") is a remote for Trek
on a computer: every thread, transcript and answer comes over `crates/trek-remote`'s protocol from
a paired Mac, or from the demo's pretend Mac (`ios/Trek/Demo/MockHost.swift`). With nothing paired
the first screen is pairing. The goal: the app is fully useful on its own, still connects to the
Mac and other machines, and a thread can move between them.

## The one design decision: the phone is a host

The app already holds several machines at once. `AppModel.links` is one `HostLink` per paired
machine, each with a `Backend` (`TrekClient` for a real Mac, `MockHost` for the demo), and every
screen reads threads, transcripts, projects and agents from those links. Thread ids are qualified
by host (`"host:thread"`), so machines never mix.

So "This iPhone" is one more `Backend`: `PhoneHost` (`ios/Trek/Phone/`). It answers the same
`ClientMessage`s with the same `ServerMessage`s a Mac sends, but runs the agents itself and keeps
the threads on the phone. Consequences:

- Every existing screen (list, transcript, composer, model picker, approvals, Live Activity,
  search, machine filter) works on phone threads with no second UI. The machine picker already
  exists; "This iPhone" is a row in it.
- The phone's `welcome` lists only the features it serves (`MacFeature`), so the app's existing
  gating hides what a phone can't do (git, worktrees, basecamp, background tasks) with no
  "coming soon" text anywhere.
- Moving a thread between machines is a protocol question, not a UI one (see Data and sync).
- The same split lets a future Android or web client reuse the design: a host is a host.

## Agents on the phone

### Trek's loop: port it, don't link it

Trek's own loop is the Direct harness, `crates/trek-agents/src/direct.rs` and `direct/*`
(~17,000 lines) on top of `trek-core` (~73,000 lines). Compiling it for iOS is possible in
principle but expensive in practice:

- Nothing in `ios/` builds Rust today (no Rust↔Swift bridge exists, no iOS Rust targets are
  installed, the app has no third-party dependencies). It would mean `aarch64-apple-ios` and
  `-ios-sim` targets, an xcframework step in the Xcode build, a C ABI or UniFFI layer, and CI for it.
- `trek-core` and `trek-agents` pull in desktop-only crates: `trash`, `keyring`,
  `portable-pty`, process groups, `rusqlite` with the Mac's paths, `detect` reading env vars and
  local ports. The loop's tools (`bash`, `exec_background`, `LocalExecutor`) are the part iOS
  can't have anyway. Splitting a `trek-loop` crate out (wire adapters, `repair`, `failure`,
  `LoopGuard`, permission rules) is a refactor of ~2 weeks that the desktop gains little from.
- The wire formats are small and stable. What makes Direct good is mostly its repair and
  failure handling, which the phone needs in a smaller form because it has fewer tools.

Recommendation: port the loop to Swift (`ios/Trek/Phone/Loop/`), keeping the Rust code as the
reference: same request shapes (`anthropic_turn`, `openai_turn`), same failure classes
(`direct/failure.rs`: auth, rate limit, overloaded, context, network), same tool-call repair for
the cases that occur on the wires the phone uses. Revisit linking Rust only if the two loops
start to drift in ways tests can't catch; `docs/parity/ledger.toml` gets rows for the loop so a
change on one side names the other.

### Providers

One protocol, `PhoneProvider`: stream a turn (text, reasoning, tool calls) from a message list
and tool list. Wires:

| Provider | Wire | Notes |
|---|---|---|
| Anthropic | Messages API, SSE | Phase 1. Images, tool use, extended thinking, server-side `web_search` and `web_fetch` tools (billed to the user's key). |
| OpenAI | Chat Completions, SSE (built) | The Responses API's built-in `web_search` later, if the phone gets search. |
| Google Gemini | OpenAI-compatible endpoint (as `catalog.rs` uses) | Grounding with Search via the native API later if needed. |
| OpenRouter | OpenAI Chat | Sign-in with OpenRouter's OAuth PKCE (made for apps: the user's key comes back without copying). |
| DeepSeek, xAI, Mistral, Groq | OpenAI Chat | Same table as `catalog::DIRECT_PROVIDERS`. |
| Hugging Face Inference Providers | OpenAI Chat (built) | Not one of the Mac's providers. A token, or Sign in with Hugging Face. |
| Kimi Code, MiniMax, OpenCode Go, Ollama Cloud, Kilo, NanoGPT | OpenAI Chat (built) | Plans and accounts, phone only ("Subscription sign-ins" below). |
| ChatGPT plan | Responses API, SSE (built) | "ChatGPT plans" below. Not the OpenAI row above: another bill, another consent, no key. |
| Any OpenAI-compatible URL | OpenAI Chat (built) | Ollama, LM Studio, llama.cpp on the LAN or over Tailscale, or a company's gateway. "Servers of the user's own" below. |
| Apple on-device | Foundation Models (iOS 26) | Phase 1. Free, offline, private; small context (4k tokens), so it gets a short system prompt and few tools. Shown only when `SystemLanguageModel.default.availability == .available`. |

The provider list (ids, names, URLs, wires) is `PhoneCatalog.desktop`, the cloud rows of
`trek_core::catalog::DIRECT_PROVIDERS` in the same order, then the phone's own: Hugging Face and
the plans above (`PhoneCatalog.plans`);
`PhoneModelsTests` reads `catalog.rs` and fails when the two disagree. The Mac has no
Anthropic-compatible custom address, so the phone has none either. Models come live from each provider's `/models`, as the Mac
lists them (`parse_direct_models`), cached between launches.

Keys live in the iOS Keychain, one item per account, this device only
(`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, not in backups) unless the user turns on
"Sync with iCloud Keychain" for that key (`kSecAttrSynchronizable`, end-to-end encrypted). They
never go to a Mac, to CloudKit, to Trek or into logs.

### Subscription sign-ins: what the terms allow

Checked against each provider's own pages on 2026-12-21. A row is built only where the provider
lets any app use the plan, with nothing to apply for; Trek always says it's Trek (its own client,
its own User-Agent) and never uses another app's client. On the phone there is no vendor CLI to
drive, so a plan that works only in its maker's own app is used through a paired computer instead
("On a computer" below).

| Plan or account | On the phone | Why |
|---|---|---|
| ChatGPT | Yes: sign-in | OpenAI documents it for open-source apps: no application, no client secret, the first sign-in registers the app itself (`developers.openai.com/siwc`, "Token sharing for open source"). Free in Trek, always ("ChatGPT plans" below). Never Codex's client id. |
| Hugging Face | Yes: sign-in | A public OAuth app with PKCE; the `inference-api` scope is made for running models on the user's own account and credits. |
| OpenRouter | Yes: sign-in | PKCE for third-party apps; returns a normal key on the user's account. |
| Kilo | Yes: sign-in | "No client secret and no app review step" (kilo.ai/docs/gateway/oauth). |
| NanoGPT | Yes: sign-in | PKCE for local apps; returns a key of Trek's own (docs.nano-gpt.com, "OAuth PKCE"). |
| Mistral | Yes: key | Its plans have their own monthly API allowance, used by the account's API keys. |
| Kimi Code | Yes: key | The membership's key is for "third-party development tools"; a false User-Agent is a violation. |
| MiniMax | Yes: key | The plan's key works in any tool that takes an address and a key. |
| OpenCode Go | Yes: key | For OpenCode "and other coding agents"; asks for a session id with each request. |
| Ollama Cloud | Yes: key | The hosted API, with a key from the account. |
| Claude | On a computer | Claude Code's legal page: "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users." An API key works on the phone. |
| Google AI plans (Gemini, Antigravity) | On a computer | Only the apps Google lists; another can cost the user their access (docs/google-agents.md). An AI Studio key works on the phone. |
| Grok (SuperGrok, X Premium) | On a computer | The plan is for xAI's own apps. An API key works on the phone. |
| GitHub Copilot | On a computer | Its SDK drives the Copilot CLI, which iOS can't run. |
| Cursor | On a computer | Sign-in is for select partners. |

Plans that don't let any app in (Z.ai's, Alibaba's, Xiaomi's), or that no API draws on
(Perplexity's, Microsoft Copilot's), aren't in the app at all.

### ChatGPT plans

Why it's free: OpenAI's open-source route doesn't cover offering plan usage as a paid feature. So
everything on it is outside Trek Plus: signing in, starting a thread with it, every message, every
model, switching accounts. `PlusTests.theUsersChatGPTPlanIsNeverBehindPlus` holds that. Where a
thread is asked for without Plus, the paywall shows the plan first, as the free way.

What may come with Plus is what Trek itself adds around the plan, never the plan: no cap on
messages, threads, models or accounts, no delay, no other model. Today that's one thing, Trek's own
tools in a thread (`PlusFeature.webPages`; "Trek Plus" under Phase 2b). Attachments, dictation,
notes, search, approvals and notifications stay free. The app says the split in the same words
everywhere (`PlusFeature.chatGPTSplit`).

- **Sign-in** (`ChatGPT.swift`): the first one goes out as `client_id=dynamic_agent_client` with
  `agent_name_hint=Trek`; OpenAI answers with a client id issued to this device's Trek, kept and
  used from then on. `ext_agent_host_id` is made once per device and says nothing about the user.
  PKCE, `state` and `nonce` every time; the ID token's signature, issuer, audience, dates and nonce
  are checked (`IDToken.swift`) before anything is kept.
- **The callback** must be `http://127.0.0.1:<port>/auth/callback`. `LoopbackListener` listens on
  127.0.0.1 only, for one sign-in, while `ASWebAuthenticationSession` is up, and answers only a
  request carrying that sign-in's `state`. Proved in the iOS 27.2 simulator, after 50 seconds with
  the app in the background too.
- **Tokens** are in the Keychain, this device only: never synced, never in logs, CloudKit or on a
  paired computer. Renewed shortly before they end, once however many turns ask (a refresh token
  is good once). Signing out clears them here first, then revokes at OpenAI, and says so if OpenAI
  couldn't be told. A client id OpenAI no longer knows is dropped, so the next sign-in registers anew.
  A client id is one person's account in one workspace, and the answer doesn't say which: threads of
  an account that's gone wait for the user to pick one in them.
- **Accounts**: several can be kept. A thread runs on the one it was started on; when its session
  ends nothing else takes over, so one account's plan is never spent in place of another's
  ("Accounts" below).
- **The wire** (`ResponsesProvider.swift`): `store: false`, `stream: true`, the whole conversation
  each time with encrypted reasoning sent back to the account it came from, instructions in their
  own field, tools inside a namespace, none of the fields that route refuses.
- **The words** are OpenAI's: "Continue with ChatGPT", the one-time "You're using your ChatGPT
  plan", "Using ChatGPT plan" with Manage usage, "Usage limit reached".
- It is its own agent (`phone:chatgpt#<account>`) with its own consent, apart from an OpenAI API key's.

### Signing in to a service

`SignIns.swift`: a `SignInService` for each one signed in to with the browser (Hugging Face, Kilo,
NanoGPT; OpenRouter's and ChatGPT's are their own). PKCE and `state` every time, back to
`http://127.0.0.1:<port>/callback` (`LoopbackListener`), no secret. What it gives is kept in the
Keychain, this device only: the token where a key would be (`PhoneKeys`), and beside it whose it is
and what renews it (`SignInRecord`). Neither is ever on a paired computer.

- `SignInTokens` renews a token shortly before it ends, once however many turns ask. Kilo's last ten
  minutes and its renewal token is good once ("Never retry a /token request after a lost response":
  a second use ends the whole sign-in), so a renewal whose answer was lost isn't asked for again: the
  token there is used while it lasts, then the user signs in again. The renewal token is kept until
  then (`SignInRecord.spent`), only to end the sign-in at Kilo with.
- Signing in again, or pasting a key in a sign-in's place, ends the earlier one at the service. An
  earlier OpenRouter key can't be ended from here: the app says it stays until it's deleted there.
- A sign-in the service ended keeps its row, to sign in to again. One the user removes is revoked at
  the service too. Where that didn't work, or there's no way to ask (Hugging Face), the app says where to
  end it.
- Adding another account opens a browser with nobody signed in, so it isn't the first one again, and so
  does signing in again where there are several (`PhoneAccountBook.fresh`). When another account than
  the one asked for comes back, the one asked for stays as it is and the app says so. A service that
  doesn't say whose sign-in it is doesn't replace one whose owner is known.
- A turn asks nothing more with an account signed out or removed since it began.

### Accounts

More than one account of any service, in the computer's words (Settings › Agents): **Add another
account**, **Rename**, **Use for New Threads**, **Sign in again**, **Remove…**.

- An account is a name in the Keychain: `openrouter#<slot>` (`AccountKey`), or plain `openrouter` for
  one saved before there could be several. A new one always gets a slot nobody had, so it never takes
  over the threads of one that's gone, nor meets another device's synced key under the same name.
  Where an earlier plain name has both this device's key and a synced one, the synced one is shown as
  an account of its own, `openrouter#icloud` (`PhoneKeys.keepApart`); neither moves in the Keychain.
  Its agent is `direct:<name>`. A ChatGPT
  account's agent is `phone:chatgpt#<client id>`; a thread from before then is pinned to the account
  in use when the app opens (`PhoneAgents.pinned`).
- One the user didn't name, and whose service doesn't say who it is, is called by its service and
  number: "MiniMax 2".
- A thread stays on its account. When that's removed the thread says so and waits for the user to pick
  another. The model picker shows a service once, with its accounts in a menu;
  picking one moves that thread alone. The default only decides where new threads start. Adding an
  account doesn't change the default.
- Usage (`PhoneUsage.swift`) is what the service itself says, from its documented endpoint: windows
  with their resets, credits left. Where it says nothing the page links to the service's own, and
  every account shows what it answered on this device in the last seven days (`PhoneTally`).
- At a limit (`PhoneLimitReached`) the thread pauses with the computer's limit bar: **Continue on
  <account>** when another account of the same service has room, **Try again**, **Switch…**. For
  ChatGPT **Manage usage** comes first, as OpenAI asks. Nothing moves to another account, or spends
  on one, unless the user says so. The half answer goes along when they do.
- Consent is to the company, whichever account it goes to.

### On a computer

`ComputerPlans.swift`, in **Add a subscription** (Settings › This iPhone): Claude, Gemini, Grok,
GitHub Copilot and Cursor, each through its maker's own app on a paired computer. One signed in there
opens a new thread on it. Otherwise **Sign in** asks the computer (which one, where several can) to open that app's own sign-in
(`agent_sign_in`, docs/MOBILE.md), which the user finishes there; the row turns to ready by itself.
With no computer paired it opens the scanner,
and these come after the ones that run on the phone; with one, before them. No code, page or token of it comes to the phone.

### Servers of the user's own

`CustomServers.swift` and `CustomServerView.swift`, the phone's version of the desktop's custom
endpoint: a name, an address, an optional key. What's typed is completed (`192.168.1.20:11434` is
`http://192.168.1.20:11434/v1`, `llm.example.com` is `https://llm.example.com/v1`). The test reads
the server's model list and says what's wrong in words someone can act on; where there's no list, a
model id is typed. Plain http is only for this device, private networks, `.local` and similar
names, and Tailscale (100.64.0.0/10, its IPv6 range, `*.ts.net`); Info.plist has the matching ATS
exceptions, and nothing else may use it. A key goes only to the scheme, host and port it was given
for. Each address has its own consent, so a changed address asks again.

### Models that run on the phone

Open models from Hugging Face, run with MLX (`mlx-swift-lm`: `MLXLLM`, `MLXVLM`; tokenizers from
`swift-transformers`) on the device's GPU. MLX, not llama.cpp: mlx-community publishes quantised
builds of each new model within days, MLX's Swift package parses tool calls for each family and
runs vision models too. It doesn't run in the Simulator (no Metal features there); the app says
so there rather than fail.

- A curated catalogue (`LocalModels.catalogue`, 14 models) grouped by need: fast chat, coding,
  reasoning, pictures, tiny/offline. Each is pinned to a commit with its exact size and licence
  (Apache-2.0, MIT, Llama 3.2 Community, Gemma Terms). Weights are never bundled.
- Fit: a model needs its weights plus a fifth for its working memory plus 600 MB; the budget is
  what iOS says the app may still use (`os_proc_available_memory`) plus what it uses now. One that
  doesn't fit says how much it needs and can't be downloaded.
- Downloads: only the files MLX reads, at the pinned commit, Wi-Fi only unless the user allows
  cellular, resumable per file, out of iCloud Backup, with progress; delete gives the space back.
- Finding more (`HubSearch.swift`): a search of the Hub for MLX builds. Shown only when the
  architecture is one the bundled runtime knows and there's a chat template; with name, owner, size,
  licence and whether it fits. The ones that fit come first, the rest are folded away. Each is pinned
  to the commit seen in the search and follows the same download, storage and delete rules. The 14
  stay as the recommended ones.
- Gated models need a Hugging Face account whose owner was let in: the row says so and links to the
  model's page, and the account's token goes only to huggingface.co.
- Tools (with Plus, as everything a local model does): `web_fetch` for families whose tool-call format MLX parses (Qwen, Llama, SmolLM3);
  others chat without tools.
- App Review 2.5.2: weights are data read by the runtime compiled into the app; nothing
  downloaded is executed (APP_STORE.md's review notes say so).

## Tools without a shell

App Review 2.5.2: no downloading or running code that changes the app's behaviour. So no
interpreter, no JavaScriptCore running model-written code, no WebAssembly runtime for tools.
Code runs only on other machines (next section). Tools that are fine, by phase:

| Tool | How | Phase |
|---|---|---|
| Web search | The provider's own server tool (Anthropic `web_search`, OpenAI `web_search`); no Trek-hosted search key, so no cost to Trek. For providers without one, an optional Brave/Exa/Jina key in Settings. | 2 |
| Web fetch | `URLSession`, text extracted from HTML on the phone, the same size caps as `direct/web.rs`; Anthropic's server `web_fetch` where available. | 2 (built: `PhoneTools.webFetch`; comes with Plus) |
| Files | A per-thread workspace folder in the app container (`read`, `write`, `edit`, `list`, `grep`, `glob` over it, ports of `direct/edit.rs` and `search.rs`); folders the user picks in Files (security-scoped bookmarks, so iCloud Drive, On My iPhone and third-party providers work); results visible in Files (`UIFileSharingEnabled`). | 2 |
| Notes | The app's own notes become phone notes (same `notes`/`note` messages, served by `PhoneHost`). Apple Notes has no API; a "Share to Notes" export only. | 2 |
| Remote MCP servers | Streamable HTTP client in Swift. The catalog comes from `trek_core::mcp_catalog` (exported to JSON at build, like providers). Sign-ins: OAuth PKCE via `ASWebAuthenticationSession` with a `trek://` callback (the Mac's `mcp_oauth` flow, dynamic client registration), device code where the catalog says so, tokens where it says so. Servers that only run locally (stdio: Softeria's Microsoft 365, the Google Workspace own-client flow's local helpers) are filtered out by the catalog's own fields, not hidden with a note. | 3 |
| GitHub | REST/GraphQL with a GitHub App or OAuth app of Trek's own, device flow or web flow: browse repos, read and edit files, branches, commits via the Git Data API, open and review PRs, read Actions runs and logs, re-run jobs. That is real coding work without a Mac: the agent edits on a branch, CI is the test runner. GitHub's remote MCP server (`api.githubcopilot.com/mcp/`, already in the catalog) covers much of it; native tools are still worth it for diffs and PR cards the app already draws. | 3 |
| Images, camera, dictation | The composer already attaches photos and files and dictates (`Speech.swift`); phase 1 sends images to Anthropic as image blocks. Camera capture is a picker option. | 1–2 |

Approvals: phone tools use the same HandHolding levels and the existing approval cards (writes
to a picked folder, a push to GitHub, an MCP tool marked destructive ask first under Supervised).

## Other devices

| Host | Realistic? | How |
|---|---|---|
| Trek on a Mac | Yes, today | Unchanged. |
| Trek on Windows or Linux | Yes | The same `trek-remote` server and protocol; the demo already shows a Windows machine (`-TrekDemoPC`). Needs a real pairing pass on each and a row in the release checks, nothing new in the app. |
| Any machine over SSH | Yes, phase 4 | The phone's loop with its `bash`/file tools run over SSH (`swift-nio-ssh`, Apple's, the app's first dependency): the Direct loop's `ToolExecutor` split already models "tools run elsewhere". Keys made on the phone (Secure Enclave or Keychain), public key shown to copy. Code runs on the user's machine, so 2.5.2 is satisfied (Blink, Termius ship this). |
| Cloud sandboxes | Yes for one, phase 4 | E2B or Daytona with the user's own key: REST to create a sandbox, run commands, read files. GitHub Codespaces is possible but its exec path is not a public REST API, so it's the worse first pick. Pick one, measure, add a second only if asked for. |
| A Mac without Trek | No | Remote Login over SSH covers it. |

## Data and sync

Phase 1 keeps phone threads on the phone: a folder per thread under Application
Support/PhoneThreads (`thread.json`: summary + items; plus the pictures sent), written after each change, read at launch. Not in iCloud
Backup's way: it's small and the user's.

Sync has two different jobs, and they want different tools:

1. Phone ↔ iPad ↔ another iPhone (same Apple Account): CloudKit private database, container
   `iCloud.dev.trek.Trek`, a zone of its own (`PhoneThreads`), records `Thread` and `Item`,
   change tokens for incremental fetch. The CloudKit push thread
   (`push-via-icloud-cloudkit-no-serv`) owns the container, the entitlement and the
   subscription/push plumbing; this work adds a zone and record types beside it and reuses its
   subscription handling. Nothing is built here until that lands, to avoid two entitlement edits.
2. Phone → Mac (and Windows, Linux): a thread started on the phone continues on a computer. The
   computer is Rust and may be Windows, where CloudKit isn't, so this goes over the remote
   protocol: a new `adopt_thread` request carries the transcript (and the workspace files) to the
   chosen machine, which starts a thread there with that history (the Mac already has `handoff`
   items and transcript import for this), and the phone's copy gets a `threadLink` to it. The
   other way, "Continue on this iPhone" on a Mac thread copies its transcript into a phone
   thread. CloudKit Web Services could let the Mac read the phone's zone later; not needed for
   the first cut.

Notes follow the same split (CloudKit between Apple devices, the protocol to computers).

## UX

- First launch opens the thread list with a composer, not pairing. "This iPhone" (or "This
  iPad") is always a machine; "Add a machine…" in Settings pairs a computer, as today.
- New thread: the machine picker leads with This iPhone, then each paired machine. On the phone
  the agents are the providers set up (on-device first when available, then each provider with a
  key), and the model picker lists that provider's models.
- With no key and no on-device model (older iPhones, Apple Intelligence off), the new-thread
  sheet shows the way to add a key (Settings › This iPhone › Models) as its content, not as a
  disabled control with an explanation.
- Settings gets a "This iPhone" section: models and keys, later tools, connections, GitHub.
- iPad: the existing regular-width layout (sidebar + detail) applies as is. Later: a workspace
  file browser as a third column on wide iPads.
- No excuse text: anything a host doesn't serve is not drawn (features), and nothing says
  "coming soon".

## App Review

| Guideline | Risk | Answer |
|---|---|---|
| 4.2 Minimum functionality | Lower than today: the app works with no other device. | Review notes describe on-device chat first (no key needed on a supported device), then keys, then pairing. Keep the demo for reviewers without Apple Intelligence. |
| 2.5.2 Executable code | Only if the phone runs code. | It never does: no interpreter, no model-written JS. Code runs on paired computers, SSH hosts or cloud sandboxes the user owns. Rendering model-written HTML in a sandboxed `WKWebView` with JavaScript off is the safe line for artifacts. |
| 5.1.2(i) Sharing with AI providers | Real: words, photos and files go to Anthropic, OpenAI, etc. | The existing `SharingConsent` sheet (one yes per company) runs before the first message to each provider, worded for "from this iPhone to Anthropic" instead of "to your computer". On-device and the user's own servers need none. Privacy policy names each provider. |
| 5.1.1 / App Privacy labels | Moderate. | Trek's servers receive nothing; data goes from the device straight to the provider the user chose with their own key. Label as not collected by the developer, and say so in the policy. Confirm wording with Apple's App Privacy guidance before submission. |
| 3.1.1 Payments | Low. | Bring-your-own-key unlocks no app feature and Trek sells nothing; the user pays the provider. Many BYO-key clients ship on this basis. No links to buy credits inside the app. |
| 1.2 / generated content | Low–moderate for a general chat app. | A report button on answers (mailto support) and the providers' own safety layers; on-device model guardrails are Apple's. |
| 4.7 / 2.5.6 | None: no mini-apps, WebKit only for rendering. | |

## Costs

- To Trek: none per use. Inference, search and sandboxes are on the user's keys; CloudKit's
  private database counts against the user's iCloud storage; no Trek server is added. The
  Apple Developer Program is already paid.
- To the user: their provider's API prices (shown per thread with the existing Cost line, from
  the same pricing table as the Mac, `trek_core::pricing`, exported with the catalog).
- Engineering: sizes below.

## Phases

| Phase | What | Size |
|---|---|---|
| 1 | `PhoneHost` behind the `Backend` protocol, local thread store, "This iPhone" in the machine list from first launch, standalone composer, Anthropic (key in Keychain, streaming, images), Apple on-device model, consent wording for direct providers, tests. | M (~3 days) — built |
| 2a | Every cloud provider of the Mac's (key, optional iCloud Keychain sync), OpenRouter sign-in, the Swift tool loop with web fetch, Hugging Face models on the device with MLX, the model picker's search. | built (below) |
| 2b | ChatGPT plans, the user's own servers, search on Hugging Face, Sign in with Hugging Face and its Inference Providers. | built (below) |
| 2 | The rest: web search, workspace files + Files/iCloud folders, phone notes as tools, pricing JSON, approvals for phone tools. | L (~1 week) |
| 3 | Remote MCP over HTTP with the Mac's catalog and sign-ins; GitHub (sign-in, repos, files, branches, PRs, CI) as tools and cards. | L (~2 weeks) |
| 4 | Handoff phone → Mac/Windows/Linux (`adopt_thread`) and back; CloudKit sync between Apple devices (after the push thread lands); SSH host; one cloud sandbox. | L (~2 weeks), SSH/sandbox M each |
| 5 | iPad workspace column, Shortcuts/Siri intents for phone threads, Live Activity for phone turns. | M |

Phase 1 is the base of every option: whichever tools, hosts or sync come next, they all need a
phone host, a thread store, a provider path and the first screen not requiring a Mac.

## Phase 1 as built

- `ios/Trek/Phone/PhoneHost.swift`: the `Backend`. Serves `subscribe`, `transcript_before`,
  `send`, `new_thread`, `interrupt`, `set_prefs`, `thread_action` (rename, pin, settle, archive,
  delete), `turn_action` (undo, retry with another model, rewind/edit, fork), `mark_seen`, notes
  (`notes`, `note`, `create_note`, `save_note`, `delete_note`), `machine_info`, `ping`. Anything
  else is refused as `not_found`; its `welcome` lists only the optional features it serves
  (`PhoneHost.features`), so nothing else is drawn. A message sent while an answer streams stops
  that answer and is answered with it in view (the phone's "steer": there are no tools to steer
  between yet). One queued for after it waits in the row's `queued`, on the card over the composer
  (`queue_action`, `queue_send`; Send now steers with it). It's saved with the thread
  (`waiting` in `thread.json`), its pictures in the thread's folder. After Stop, or when Trek was
  closed or ended meanwhile, it never goes by itself: it's in the composer, ahead of what's typed
  there, once the thread is open (`unsent` until then).
- `ios/Trek/Phone/PhoneStore.swift`: a folder per thread under Application Support/PhoneThreads
  (`thread.json` plus the pictures sent), notes in `PhoneNotes.json`. Anthropic's content blocks
  (thinking and signatures included) are kept per answer and sent back unchanged.
- `ios/Trek/Phone/PhoneProviders.swift`: `PhoneProvider`; `AnthropicProvider` (Messages API over
  SSE, the body `direct.rs` builds without tools: adaptive thinking summarized, effort, server-side
  fallbacks, prompt caching) and `OnDeviceProvider` (Foundation Models, conversation trimmed to
  its window).
- `ios/Trek/Phone/PhoneKeys.swift`: one Keychain item per provider, this device only.
- `ios/Trek/Phone/PhoneModelsView.swift`: Settings › This iPhone: Apple Intelligence's state, the
  Anthropic key.
- `AppModel.boot` always attaches the phone's link (not in the demo), so the app opens on Threads;
  pairing is "Add a machine…" in Settings, and "Explore the demo" sits beside it while no computer
  is paired. Leaving the last computer leaves this phone, not the pairing screen.
- What only a computer has is shown only with one paired: Basecamp, Usage, the Settings header's
  connection line; Access and Plan chips aren't drawn on phone threads, and the new-thread sheet
  shows only the model chip there (or "Set up a model on this iPhone" when there is none).
- Consent: `SharingRecipient.onPhone` keeps a separate yes per provider (`phone:anthropic`), with
  words saying it goes from this iPhone straight to the provider under the user's own key; the
  on-device model never asks.
- Tests: `ios/TrekTests/PhoneHostTests.swift` (host, store, turn actions, steering, Anthropic wire,
  consent). Checked in the simulator: on-device answer streamed; a deliberately invalid Anthropic
  key reached Anthropic and came back as "Anthropic refused the API key".

Before App Store submission: `ios/docs/APP_STORE.md`'s description and review notes still call
the app a companion; they need the standalone story (on-device first, then keys, then pairing).

## Phase 2a as built

- `ios/Trek/Phone/PhoneCatalog.swift`: the eight cloud providers (Anthropic, OpenAI, Google,
  OpenRouter, DeepSeek, xAI, Mistral, Groq), each provider's live model list read as the Mac
  reads it (chat models only, newest first, efforts where the list says), cached per provider.
- `ios/Trek/Phone/OpenAIChatProvider.swift`: Chat Completions over SSE for the seven
  OpenAI-compatible providers: pictures, reasoning text, tool calls put back together by index
  (Gemini's thought signatures kept), usage, each provider's errors in words.
- `ios/Trek/Phone/PhoneTools.swift` and `PhoneHost.run`: a turn is up to 12 rounds; each round's
  tool calls run on the phone and go back with their results. `web_fetch` reads public http(s)
  pages only (no private or local addresses, before or after redirects; 3 MB, text types).
  Anthropic gets `tool_use`/`tool_result` blocks; Apple's on-device model gets no tools.
- `ios/Trek/Phone/PhoneSignIn.swift`: OpenRouter's PKCE sign-in through
  `ASWebAuthenticationSession`. OpenRouter wants an https callback, so it is
  `trekdesktop.com/auth/openrouter`, which `site/_worker.js` turns into `trek-openrouter://`
  (plain values only, no-store, no-referrer); no associated-domains entitlement needed. Also each
  key's check (`/models`, and OpenRouter's `/auth/key`).
- `ios/Trek/Phone/LocalModels.swift`, `LocalModelStore.swift`, `LocalModelProvider.swift`,
  `LocalModelsView.swift`: the catalogue, downloads and runtime above.
- Settings › This iPhone: Apple Intelligence and Local models, then a page per provider (key,
  sync, check, remove; OpenRouter's sign-in). The model picker searches once a provider lists
  more than 12 models.
- Trek Plus (owner's decision, 2026-12-11): Apple Intelligence stays free; every other model on
  the device, a provider (key or OpenRouter sign-in) or a local one, is `PlusFeature.deviceModels`
  ("Any model on this iPhone"). All of them stay visible in the picker and in Settings; choosing
  one to run a thread (a new thread, a message, a retry, a model change), adding a key, signing in
  or downloading a model opens the paywall without Plus. `AppModel.request` holds every way in
  (before the sharing question), and the picker, composer and Settings ask first. Starting a
  thread is still `PlusFeature.newThreads` on its own.
- Tests: `ios/TrekTests/PhoneModelsTests.swift` (catalogue parity with `catalog.rs`, model
  lists, both wires with tools, Keychain sync, PKCE, `web_fetch`'s address rules, the local
  catalogue and downloader rules, the picker's search) and new cases in `PhoneHostTests.swift`
  (a tool round trip, the round cap, old threads still read). `script/site/test/openrouter.test.mjs`
  for the callback.

## Phase 2b as built

- Settings › This iPhone, in this order: the subscriptions (ChatGPT first, those set up, Add a
  subscription); on this iPhone (Apple Intelligence, models from Hugging Face); API keys and servers. The
  empty Threads screen opens the same page with "Set up this iPhone".
- ChatGPT: `ChatGPT.swift` (accounts, sign-in, tokens, sign out), `ChatGPTAccounts.swift` (what the
  screens show), `ChatGPTView.swift`, `ResponsesProvider.swift`, `IDToken.swift`,
  `LoopbackListener.swift`, `LoopbackSignIn.swift`, `KeychainBox.swift`, `BackgroundWork.swift`.
- Hugging Face: `HuggingFace.swift` (sign-in, or a pasted token; Inference Providers is the ninth
  row of `PhoneCatalog.providers`), `HubSearch.swift`. Its client id is the address of a metadata
  file on the site, `trekdesktop.com/.well-known/oauth-cimd`, so there's no registration and no
  secret. **The sign-in works only once that file is live**; a pasted token works without it.
- Trek Plus: as in 2a for everything but ChatGPT. Own servers and Hugging Face are `deviceModels`.
  Trek's own tools in a thread are `webPages` (owner's decision, 2026-12-15): `PhoneHost.tools` is
  asked as each turn starts (`AppModel.phoneTools`), so Plus bought mid-thread counts from the next
  message. A turn without them is told, in the system text, that it can't open links and mustn't
  guess at a page; it's told nothing about Plus. A tool the turn wasn't given is never run.
- Where Plus shows on the phone: one mark (`PlusMark`) on a model, a computer, a theme or a setting
  that needs it, and a tap opens the paywall at that feature (`AppModel.plusFor`, `plusOffers`). In
  the picker the ChatGPT plan's models come first, then what Plus adds; the new-thread sheet shows a
  paired computer the same way. Nothing waits until a message is typed to say it needs Plus.
- A message with a public link in it, answered without Plus, gets one quiet row under the answer
  (`LinkNote`), once in a thread. Never a pop-up, never over the composer.
- Trying it without an account: `ios/scripts/chatgpt-standin.py` stands in for OpenAI's sign-in and
  Responses API, and for a model server of the user's own (ios/README.md);
  `ios/scripts/providers-standin.py` for the other services.
- Tests: `ChatGPTTests.swift` (sign-in, ID tokens, renewal, sign out, accounts, the wire, limits),
  `OwnModelsTests.swift` (addresses, the server test, the Hub search, Hugging Face's sign-in) and new
  cases in `PhoneModelsTests.swift`, `PlusTests.swift` and `SharingConsentTests.swift`.
- Only a real iPhone or iPad can show: a downloaded model answering (MLX doesn't run in the
  Simulator), the 127.0.0.1 callback outside the Simulator, the local-network question, and a server
  over Wi-Fi or Tailscale.
