# Trek on the phone, with no computer

The iPhone and iPad app (`ios/`) is a remote for Trek on a computer ([MOBILE.md](MOBILE.md)), and it
also works by itself: threads can run on the phone, with Apple's on-device model, a model downloaded
to the phone, or a service the user has a key, a plan or an account with. This page says how that
part works. File names are the iPhone app's (`ios/Trek/Phone/`) unless said otherwise; the Android
app has the same design in `android/app/src/main/java/dev/trek/mobile/phone/`, without the models
that run on the device.

## The phone is a host

The app holds several machines at once. `AppModel.links` is one `HostLink` per machine, each with a
`Backend` (`TrekClient` for a real computer, `MockHost` for the demo), and every screen reads
threads, transcripts, projects and agents from those links. Thread ids are qualified by host
(`"host:thread"`), so machines never mix.

"This iPhone" is one more `Backend`: `PhoneHost`. It answers the same `ClientMessage`s with the same
`ServerMessage`s a computer sends, but calls the models itself and keeps the threads on the phone.
So:

- The list, transcript, composer, model picker and search are the same screens for phone threads.
- Its `welcome` lists only the features it serves (`PhoneHost.features`, `MacFeature`), so nothing
  it can't do is drawn.

What it serves: `subscribe`, `transcript_before`, `send`, `new_thread`, `interrupt`, `set_prefs`,
`thread_action` (rename, pin, settle, archive, delete, try again, continue on another account),
`turn_action` (undo, retry with another model, rewind or edit, fork), `queue_action`, `mark_seen`,
notes (`notes`, `note`, `create_note`, `save_note`, `delete_note`), `machine_info` and `ping`.
Anything else is refused as `not_found`.

- `AppModel.boot` always attaches the phone's link (not in the demo), so the app opens on Threads.
  Pairing is "Add a machine…" in Settings, and "Explore the demo" sits beside it while no computer
  is paired. Leaving the last computer leaves this phone, not the pairing screen.
- What only a computer has is shown only with one paired: Basecamp, Usage, the Settings header's
  connection line. The Access and Plan chips aren't drawn on phone threads, and the new-thread sheet
  shows only the model chip there (or "Set up a model on this iPhone" when there is none).

### Messages while an answer streams

- A steering message stops the answer and is answered with it in view.
- A queued one waits in the row's `queued`, on the card over the composer (`queue_action`,
  `queue_send`; Send now steers with it). It's saved with the thread (`waiting` in `thread.json`),
  its pictures in the thread's folder.
- After Stop, or when Trek was closed or ended meanwhile, a queued message never goes by itself. It's
  in the composer, ahead of what's typed there, once the thread is open (`unsent` until then).

### Where threads are kept

`PhoneStore.swift` keeps a folder per thread under Application Support/PhoneThreads: `thread.json`
(its row, its items and what the provider needs to carry on) and the pictures sent. Notes are in
`PhoneNotes.json`. They stay on that phone. Anthropic's content blocks (thinking and signatures
included) are kept per answer and sent back unchanged.

## Agents on the phone

The loop is written in Swift. The desktop's Direct harness (`crates/trek-agents/src/direct.rs` and
`direct/`) is its reference for request shapes. A turn (`PhoneHost.run`) is up to 12 rounds: each
round's tool calls run on the phone and go back with their results.

### Providers

`PhoneProvider` (`PhoneProviders.swift`) streams a turn (text, reasoning, tool calls) from a list of
messages and a list of tools.

| Provider | Wire | Notes |
|---|---|---|
| Anthropic | Messages API, SSE | Pictures, tools, adaptive thinking, effort, prompt caching (`AnthropicProvider`). |
| OpenAI, Google Gemini, DeepSeek, xAI, Mistral, Groq | Chat Completions, SSE | With a key (`OpenAIChatProvider.swift`). Gemini through its OpenAI-compatible endpoint. |
| OpenRouter | Chat Completions, SSE | A key, or OpenRouter's sign-in, which returns one. |
| Hugging Face Inference Providers | Chat Completions, SSE | Phone only. A token, or Sign in with Hugging Face. |
| Kimi Code, MiniMax, OpenCode Go, Ollama Cloud, Kilo, NanoGPT | Chat Completions, SSE | Plans and accounts, phone only ("Subscription sign-ins" below). |
| ChatGPT plan | Responses API, SSE | "ChatGPT plans" below. Apart from the OpenAI API: another bill, another consent, no key. |
| Any OpenAI-compatible URL | Chat Completions, SSE | Ollama, LM Studio, llama.cpp or a company's gateway. "Servers of the user's own" below. |
| Apple on-device | Foundation Models | Offline. The conversation is trimmed to its small window, and it gets no tools. Shown only when the device has it. |
| Downloaded models | MLX | "Models that run on the phone" below. |

`OpenAIChatProvider` sends pictures, shows reasoning text, puts tool calls back together by index
(keeping Gemini's thought signatures), reads usage, and says each provider's errors in words.

The provider list (ids, names, URLs, wires) is in `PhoneCatalog.swift`: `PhoneCatalog.desktop` is the
cloud rows of `trek_core::catalog::DIRECT_PROVIDERS` in the same order, then come the phone's own,
Hugging Face and the plans (`PhoneCatalog.plans`). `PhoneModelsTests` reads `catalog.rs` and fails
when the two disagree. Models come live from each provider's `/models`, as on the desktop (chat
models only, newest first, efforts where the list says), cached between launches. The model picker
searches once a provider lists more than 12.

Keys live in the iOS Keychain (`PhoneKeys.swift`), one item per account, this device only
(`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, not in backups) unless the user turns on
"Sync with iCloud Keychain" for that key (`kSecAttrSynchronizable`, end-to-end encrypted). They
never go to a computer, to CloudKit, to Trek or into logs. On Android they're in a file sealed with
an Android Keystore key.

### Ready before Send

Two letters into a message, whatever will answer it gets ready (`PhoneProvider.getReady`), at most once every 20
seconds for an agent, and only for one the user has allowed the phone to send to:

- A hosted provider: the connection is opened with a `HEAD` that has no key, no body and no words. The message goes
  on it.
- Apple Intelligence: `prewarm()` on a session with the thread's instructions, as Apple asks for when someone begins
  typing. The message uses that session if its instructions are the same.
- A server the user added, and a model that runs on the phone: nothing. Whatever reaches a server may start a
  machine its owner pays for.

For a computer's thread the phone sends `typing` (docs/MOBILE.md), which has the thread's id and nothing else.

### Consent

`SharingRecipient.onPhone` keeps a separate yes per provider. The question comes before the first
message, and says it goes from this iPhone straight to that provider, under the user's own key or
account. Consent is to the company, whichever account it goes to. Models on the device never ask.

### Subscription sign-ins

A plan or account is offered on the phone only where its provider lets any app use it. Trek always
says it's Trek (its own client, its own User-Agent) and never uses another app's client. A plan that
works only in its maker's own app is used through a paired computer instead ("On a computer" below).

| Plan or account | On the phone | How |
|---|---|---|
| ChatGPT | Sign-in | OpenAI's sign-in for open-source apps ("ChatGPT plans" below). |
| Hugging Face | Sign-in | A public OAuth app with PKCE, with the `inference-api` scope. |
| OpenRouter | Sign-in | PKCE for third-party apps; returns a normal key on the user's account. |
| Kilo | Sign-in | OAuth with PKCE, no client secret. |
| NanoGPT | Sign-in | PKCE for local apps; returns a key of Trek's own. |
| Mistral | Key | Its plans have an API allowance, used by the account's API keys. |
| Kimi Code | Key | The membership's key, for third-party development tools. |
| MiniMax | Key | The plan's key works in any tool that takes an address and a key. |
| OpenCode Go | Key | For coding agents; takes a session id with each request. |
| Ollama Cloud | Key | The hosted API, with a key from the account. |
| Claude plans | On a computer | They work in Claude Code. An Anthropic API key works on the phone. |
| Google AI plans (Gemini, Antigravity) | On a computer | They work in Google's own apps ([google-agents.md](google-agents.md)). An AI Studio key works on the phone. |
| Grok Build | On a computer | The plan is for its maker's own apps. An xAI API key works on the phone. |
| GitHub Copilot | On a computer | It runs through the Copilot CLI, which iOS can't run. |

OpenRouter wants an https callback, so its sign-in (`PhoneSignIn.swift`) comes back to
`trekdesktop.com/auth/openrouter`, which `site/_worker.js` turns into `trek-openrouter://` (plain
values only, no-store, no-referrer). Hugging Face's client id is the address of a metadata file on
the site, `trekdesktop.com/.well-known/oauth-cimd`, so there's no registration and no secret.

### ChatGPT plans

OpenAI's sign-in for open-source apps doesn't cover offering plan usage as a paid feature, so using a
ChatGPT plan is free in Trek: signing in, starting a thread with it, every message, every
model and switching accounts are outside Trek Plus, with no cap and no delay
(`PlusTests.theUsersChatGPTPlanIsNeverBehindPlus`). Trek's own tools in a thread come with Plus on
any model ("Trek Plus" below). The app says the split in the same words everywhere
(`PlusFeature.chatGPTSplit`).

- **Sign-in** (`ChatGPT.swift`): the first one goes out as `client_id=dynamic_agent_client` with
  `agent_name_hint=Trek`; OpenAI answers with a client id issued to this device's Trek, kept and
  used from then on. `ext_agent_host_id` is made once per device and says nothing about the user.
  PKCE, `state` and `nonce` every time; the ID token's signature, issuer, audience, dates and nonce
  are checked (`IDToken.swift`) before anything is kept.
- **The callback** must be `http://127.0.0.1:<port>/auth/callback`. `LoopbackListener` listens on
  127.0.0.1 only, for one sign-in, while `ASWebAuthenticationSession` is up, and answers only a
  request carrying that sign-in's `state`.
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

### On a computer

`ComputerPlans.swift`, in **Add a subscription** (Settings › This iPhone): Claude, Gemini, Grok Build
and GitHub Copilot, each through its maker's own app on a paired computer. One signed in there
opens a new thread on it. Otherwise **Sign in** asks the computer (which one, where several can) to open that app's own sign-in
(`agent_sign_in`, docs/MOBILE.md), which the user finishes there; the row turns to ready by itself.
With no computer paired it opens the scanner, and these come after the ones that run on the phone;
with one, before them. No code, page or token of it comes to the phone.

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
`swift-transformers`) on the device's GPU (`LocalModels.swift`, `LocalModelStore.swift`,
`LocalModelProvider.swift`, `LocalModelsView.swift`). MLX's Swift package parses each family's tool
calls and runs vision models too. It doesn't run in the Simulator (no Metal features there), and the
app says so.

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
  to the commit seen in the search and follows the same download, storage and delete rules. The
  catalogue's stay as the recommended ones.
- Gated models need a Hugging Face account whose owner was let in: the row says so and links to the
  model's page, and the account's token goes only to huggingface.co.
- Tools: `web_fetch` for families whose tool-call format MLX parses (Qwen, Llama, SmolLM3); others
  chat without tools.
- Weights are data, read by the runtime compiled into the app. Nothing downloaded is executed.

## Tools without a shell

No tool runs code: there's no shell and no interpreter. A tool reads something and answers in text
(`PhoneTools.swift`).

There is one, `web_fetch`. It reads public http(s) pages only: no private or local addresses, before
or after redirects; text types, at most 3 MB, within 30 seconds. Anthropic gets `tool_use` and
`tool_result` blocks, the other wires their own shape. A tool the turn wasn't given is never run.

## Settings

Settings › This iPhone (This iPad on an iPad), in this order: the subscriptions (ChatGPT first, then
those set up, then Add a subscription); on this iPhone (Apple Intelligence, models from Hugging
Face); API keys and servers. Each service has a page with its key or sign-in, sync, check and remove.
The empty Threads screen opens the same page with "Set up this iPhone".

## Trek Plus

Running a thread on Apple Intelligence or on the user's ChatGPT plan needs no Plus. These need it:

- **Any other model on the phone** (`PlusFeature.deviceModels`): a provider by key or sign-in, a
  server of the user's own, or a downloaded model. All of them stay visible in the picker and in
  Settings. Choosing one to run a thread, adding a key, signing in or downloading a model opens the
  paywall without Plus.
- **Starting a thread** (`PlusFeature.newThreads`), except on the ChatGPT plan.
- **Trek's own tools in a thread** (`PlusFeature.webPages`). `PhoneHost.tools` is asked as each turn
  starts (`AppModel.phoneTools`), so Plus bought mid-thread counts from the next message. A turn
  without them is told, in the system text, that it can't open links and mustn't guess at a page.

`AppModel.request` holds every way in, before the sharing question. One mark (`PlusMark`) stands on
what needs Plus, and a tap opens the paywall at that feature (`AppModel.plusFor`, `plusOffers`). A
message with a public link in it, answered without Plus, gets one quiet row under the answer
(`LinkNote`), once in a thread.

## Trying and testing it

- With no account: `ios/scripts/chatgpt-standin.py` stands in for OpenAI's sign-in and Responses API,
  and for a model server of the user's own; `ios/scripts/providers-standin.py` for the other services
  ([ios/README.md](../ios/README.md)).
- Tests, in `ios/TrekTests/`:
  - `PhoneHostTests.swift`: the host, the store, turn actions, steering, the Anthropic wire, tool
    round trips and the round cap, consent.
  - `PhoneModelsTests.swift`: the catalogue against `catalog.rs`, model lists, both wires with tools,
    Keychain sync, PKCE, `web_fetch`'s address rules, the local catalogue and its downloads.
  - `ChatGPTTests.swift`: sign-in, ID tokens, renewal, sign out, accounts, the wire, limits.
  - `PhoneAccountsTests.swift`: the other sign-ins and several accounts of one service.
  - `OwnModelsTests.swift`: servers' addresses and their test, the Hub search, Hugging Face's sign-in.
  - `PlusTests.swift` and `SharingTests.swift`: what needs Plus, and what's asked first.
  - `script/site/test/openrouter.test.mjs`: OpenRouter's callback on the site.
- Only a real iPhone or iPad can show a downloaded model answering, the 127.0.0.1 callback outside
  the Simulator, the local-network question, and a server over Wi-Fi or Tailscale.
