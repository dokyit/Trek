# Trek on the phone, with no Mac

Status: plan, 2026-12-07. Phase 1 is built on `trek/phone-stands-on-its-own-feet`; later phases
wait for a go.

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
| OpenAI | Responses API, SSE | Built-in `web_search`. |
| Google Gemini | OpenAI-compatible endpoint (as `catalog.rs` uses) | Grounding with Search via the native API later if needed. |
| OpenRouter | OpenAI Chat | Sign-in with OpenRouter's OAuth PKCE (made for apps: the user's key comes back without copying). |
| DeepSeek, xAI, Mistral, Groq | OpenAI Chat | Same table as `catalog::DIRECT_PROVIDERS`. |
| Any OpenAI-compatible URL | OpenAI Chat | Ollama, LM Studio, llama.cpp on the LAN or over Tailscale. Needs the Local Network permission the app already asks for; plain `http://` needs an ATS exception for local addresses only (`NSAllowsLocalNetworking`). |
| Apple on-device | Foundation Models (iOS 26) | Phase 1. Free, offline, private; small context (4k tokens), so it gets a short system prompt and few tools. Shown only when `SystemLanguageModel.default.availability == .available`. |

The provider list (ids, names, URLs, wires, default models) is generated from
`trek_core::catalog` into a JSON file the app bundles, the way the parity ledger is checked, so
the two never disagree.

Keys live in the iOS Keychain only (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, not
synced, not in backups), one item per provider. They never go to a Mac, to CloudKit, or into logs.

### Subscription sign-ins: what the terms allow

`docs/DECISIONS.md` §2 and `docs/google-agents.md` hold the sources. On the phone there is no
vendor CLI to drive, so every row below that depends on a CLI is out:

| Sign-in | On the phone | Why |
|---|---|---|
| Claude Pro/Max (Claude.ai OAuth) | No | Anthropic forbids third-party apps using subscription credentials; only the unmodified Claude Code binary may. API key only. |
| Gemini / Antigravity consumer plans | No | Google's terms make third-party use a breach that can suspend the account (google-agents.md). AI Studio key only. |
| ChatGPT ("Sign in with ChatGPT") | Later, only through OpenAI's documented third-party programme | OpenAI opened it to third-party apps on 2026-09-29 (DECISIONS.md). Reusing Codex CLI's client id is not that; Trek registers its own app or doesn't offer it. |
| GitHub Copilot | No | Its token exchange is for GitHub's own editors and approved extensions. |
| OpenRouter OAuth PKCE | Yes | Documented for third-party apps; returns a normal key. |
| Ollama / LM Studio / any self-hosted endpoint | Yes | The user's own server. |

## Tools without a shell

App Review 2.5.2: no downloading or running code that changes the app's behaviour. So no
interpreter, no JavaScriptCore running model-written code, no WebAssembly runtime for tools.
Code runs only on other machines (next section). Tools that are fine, by phase:

| Tool | How | Phase |
|---|---|---|
| Web search | The provider's own server tool (Anthropic `web_search`, OpenAI `web_search`); no Trek-hosted search key, so no cost to Trek. For providers without one, an optional Brave/Exa/Jina key in Settings. | 2 |
| Web fetch | `URLSession`, text extracted from HTML on the phone, the same size caps as `direct/web.rs`; Anthropic's server `web_fetch` where available. | 2 |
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

Phase 1 keeps phone threads on the phone: one JSON file per thread under Application
Support/PhoneThreads (summary + items), written after each change, read at launch. Not in iCloud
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
| 2 | Swift loop with tools: web fetch/search, workspace files + Files/iCloud folders, phone notes; OpenAI, Gemini, OpenRouter (PKCE), OpenAI-compatible URLs (LAN/Tailscale); generated provider catalog + pricing JSON; approvals for phone tools. | L (~1.5 weeks) |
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
  else is refused as `not_found`; its `welcome` lists only `delete` among the optional features,
  so nothing else is drawn. A message sent while an answer streams stops that answer and is
  answered with it in view (the phone's "steer": there are no tools to steer between yet).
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
