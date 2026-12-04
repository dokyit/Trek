# Bots: what each platform lets Trek do (research, 2026-11-29)

The Bots section (sidebar › Bots, under Study) holds bots from other platforms and Trek's own. This page records what was found for each platform the owner named, before any code was written, and the verdict that decided what Trek builds.

Each platform has one of three verdicts:

- **Real API.** Trek has an adapter for it.
- **Partial.** Trek does what the API allows and leaves the rest out.
- **No API.** Trek leaves the platform out. (Until December 2026 the page listed these as unavailable, with the reason; the owner asked for it to show only what works, so the reasons live here.)

Screen-scraping and browser automation don't count as an API, and Trek uses neither.

Several names were dictated, so this page records the most likely reading of each. Facts marked *(secondary)* come only from third-party coverage. Where a fact comes from official docs, the link is given. Everything here is as of late November 2026 and changes fast.

## The pattern

The late-2026 "always-on agent" products all give each agent its own cloud computer:

- xAI's Grok Bot
- OpenAI's dots
- Meta's Muse
- Manus Cue
- Hark Pro

Almost none of them has an API to message the agent. Each offers at most one way in: a webhook, an MCP event push, or (for Manus) a developer API. The real APIs are found in three other kinds of service:

- **Developer platforms:** the xAI and OpenAI APIs, and Meta's Model API.
- **Self-hosted agents:** OpenClaw and MausBot (OpenMausBot).
- **Chat-bot platforms:** Telegram, Discord and Slack.

## Summary

| Dictated | Most likely | Maker | Verdict | What Trek does |
|---|---|---|---|---|
| Grokbot | Grok Bot (the owner's Lead, Writer, Analyst, Scout, Designer) | xAI | **Partial** | Run now starts a routine by its webhook; what's typed in the chat starts a run with it as a note. Open in Grok Bot opens the bot's chat there. No API lists bots, reads replies or pauses. |
| (Grok, general) | xAI API (Responses) | xAI | **Real** | A bot Trek defines: model and instructions on the user's key; xAI keeps the conversation. |
| openai dots | OpenAI dots | OpenAI | **Partial, not built** | MCP Events needs a public HTTPS MCP server Trek doesn't run. Left out. |
| (OpenAI, general) | Responses API | OpenAI | **Real** | Same adapter as xAI. The Assistants API shut down on 2026-08-26. |
| muse version | Meta Muse (the agent) | Meta | **No API** | Left out. Its Muse Spark models are on Meta's Model API, which Trek reaches through Custom. |
| openbot | OpenClaw gateway | open source | **Real** | OpenClaw's OpenAI-compatible gateway works through Custom, which lists its agents as models. |
| open dot | OpenDots templates, or OpenClaw | open source | Depends on the deployment | Through Custom when it serves the OpenAI-compatible shape. |
| mause | MausBot (OpenMausBot), confirmed by the owner | Supamaus Software, open source | **Real** | MausBot adapter: finds MausBot on this computer, signs in chat only once the person allows it there, lists bots, sends messages, shows replies, stops runs. |
| (Cue) | Manus | Manus | **Real** | Manus adapter: lists agents, sends messages, reads replies, stops runs. |
| hark | Hark Pro | Hark | **No API** | Left out. No developer docs were found. |
| telegram configured bot | Telegram Bot API | Telegram | **Real** | Telegram adapter: a way in to one of Trek's bots (pair, write, it answers in the chat; approvals and files too), or read and answer chats as the bot by hand; name, descriptions and commands. |
| etc. | Custom HTTP | — | **Real** | Any OpenAI-compatible endpoint, with `/models` and `/chat/completions`. |
| (not built) | Discord, Slack | — | Real | Not in this change; each would be one more module. |

## Grok Bot (xAI) — "Grokbot"

Grok Bot is xAI's team of always-on agents. Each Bot has a persistent cloud computer, signs into your tools and runs routines.

- The beta opened on 2026-08-11; version 1.0 followed in November ([x.ai/news/introducing-grok-bot](https://x.ai/news/introducing-grok-bot), [grok-bot-1-0](https://x.ai/news/grok-bot-1-0)).
- It comes with X Premium, Super and Ultra ([FAQ](https://docs.x.ai/grok-bot/faq.md)).
- The owner's @trekdesktop team (Lead, Writer, Analyst, Scout, Designer) are Bots in this product.

### What Grok Bot exposes

- **No bots API.** The docs index ([llms.txt](https://docs.x.ai/llms.txt)) lists no endpoints for listing Bots, messaging them, reading replies or managing routines.
- **Routine webhook trigger** ([docs](https://docs.x.ai/grok-bot/skills-routines-and-automations.md)):
  - You ask a Bot to add a webhook to a routine. The routine then shows a "POST to" URL and a key.
  - A caller POSTs to that URL with `Authorization: Bearer <key>`. A JSON body is optional; the Bot gets it with the routine's instruction.
  - `200` means a run started, not that it finished, and no result comes back. Any other status means no run started.
  - The docs give no URL pattern and no body fields.
  - Limits: 300 runs an hour across all routines, 200 an hour per routine.
  - Pausing, editing and testing a routine are in the app only.
- **Deep link** ([docs](https://docs.x.ai/grok-bot/deep-links.md)):
  - `grokbot://app/v1/prompt?id=<bot-id>&text=<message>` opens a Bot's chat with up to 1,000 characters typed in.
  - The text goes in only if the box is empty, and it is **not** sent.
- **Grok Automations** (formerly Tasks): app only, no API.

### The general xAI API

- Base URL `https://api.x.ai/v1`, OpenAI-compatible, with an API key from console.x.ai sent as `Authorization: Bearer`.
- `POST /v1/responses` with `previous_response_id` carries a conversation on; stored responses are kept 30 days.
- `GET /v1/models` lists the models.
- Pricing: grok-4.6 and grok-4.7 cost $2 in and $6 out per 1M tokens ([pricing](https://docs.x.ai/developers/pricing)).
- Rate limits depend on the spend tier.

### Verdict and adapters

**Partial.** Two adapters:

- `GrokBot`:
  - One Trek entry per routine.
  - **Run now** posts to the routine's webhook.
  - Adding a routine starts no run, since checking the key would start one; the first Run now checks it.
  - The chat box starts a run with what's typed as its note (the webhook's JSON body, which the bot gets beside the routine's instruction). The chat says when each run started.
  - **Open in Grok Bot** opens the bot's chat there by its deep link, where a run's answer shows.
- `Responses::xai`: a Trek-defined bot on the Grok API.

## OpenAI — "openai dots"

**dots** are OpenAI's always-on agents, each with its own computer, running GPT-6 Astra. They launched on 2026-09-29 for Pro and Business Premium ([openai.com/index/introducing-dots](https://openai.com/index/introducing-dots/)).

- You message a dot in ChatGPT, by voice, or in Slack and Teams.
- Its schedules live in its "Scheduled" tab.
- No dots API has been announced.

### MCP Events

The only programmable way in is **MCP Events** (a draft spec, [docs](https://developers.openai.com/plugins/build/mcp-events)):

- Your MCP server advertises `events`. ChatGPT subscribes with a callback URL and a secret.
- The server then POSTs signed events to the dot. The dot answers only by calling your MCP tools.

Trek would have to host a public HTTPS MCP server for this to work, so it isn't built. dots show as unavailable, with that reason.

### The rest of OpenAI

| Piece | Status (Nov 2026) | Programmable? |
|---|---|---|
| Assistants API | Shut down 2026-08-26 ([deprecations](https://developers.openai.com/api/docs/deprecations)) | No |
| Responses + Conversations API | Current | Yes. Bearer key, `previous_response_id`, SSE, webhooks |
| Agent Builder (AgentKit) | Shuts down 2026-11-30 | Don't build on it |
| Reusable prompts (`/v1/prompts`) | Shuts down 2026-11-30 | No |
| Workspace Agents (Business/Enterprise) | Research preview | Trigger only (202); replies can't be read |
| ChatGPT scheduled tasks, custom GPTs | App only | No API ([help](https://help.openai.com/en/articles/10291617-scheduled-tasks-in-chatgpt)) |

### Verdict and adapters

- **dots:** partial, not built.
- **Responses API:** real. The adapter is `Responses::openai`:
  - Bearer key.
  - `GET /v1/models` checks the key, and `GET /v1/models/{id}` checks a model before it's saved.
  - Each turn is `POST /v1/responses` with `store: true`, `instructions` and `previous_response_id`.
  - Pictures go as `input_image` data URLs.
  - OpenAI's API has no bots to import, and the page says so.

## Meta Muse — "muse version"

Meta Muse is a consumer agent with its own sandboxed computer. It launched on 2026-09-08 on iOS, Android and the web, at $20 and $100 a month ([TechCrunch](https://techcrunch.com/2026/09/08/meta-debuts-its-muse-ai-agent-will-consumers-trust-it/)). "Muse version" most likely names the Muse Spark model line, or just the app.

Other "Muse" products were ruled out: Microsoft Muse is a game world model, and muse.ai is video hosting.

What exists:

- **The agent:** no API to message it.
- **Muse connectors:** inbound only, so Muse calls your tools; *(secondary)*.
- **Meta Model API:** `https://api.meta.ai/v1`, OpenAI-compatible with a Bearer key, serving the `muse-spark-1.x` models ([docs](https://ai.developer.meta.com/docs/)). In public preview, with prices *(secondary)*.

**Verdict: no API** for the agent, which shows as unavailable. The unavailable note points to Custom with `https://api.meta.ai/v1` for the models.

## OpenClaw, OpenMausBot, OpenDots — "openbot", "open dot"

### OpenClaw

Formerly Clawdbot, then Moltbot ([lore](https://docs.openclaw.ai/start/lore)). A self-hosted agent gateway on port 18789.

- Endpoints: `POST /v1/chat/completions` (off by default; turn on `gateway.http.endpoints.chatCompletions.enabled`), `/v1/responses` and `/v1/models` ([docs](https://docs.openclaw.ai/gateway/openai-http-api)).
- Auth: `Authorization: Bearer <gateway token>`.
- Agents: an agent is `model: "openclaw/<agentId>"`, and sessions are kept by `x-openclaw-session-key`.
- The token grants full operator access, so keep the gateway on loopback or a tailnet.
- Schedules are `openclaw automations` (CLI/RPC). Their RPC method names weren't confirmed, so Trek doesn't drive them.

**Real API.** It works through Custom:

- Its `/models` lists the agents, which import as bots.
- Each conversation sends `x-openclaw-session-key: trek-<conversation>`.

### OpenMausBot

This is MausBot, "mause": see [MausBot](#mausbot--mause) below.

### OpenDots

Self-hosted templates from CopilotKit and others, usually AG-UI or OpenAI-compatible. Trek reaches them through Custom when the deployment serves `/v1/chat/completions`.

### Ruled out

Intel's OpenBot is a smartphone robot.

## MausBot — "mause"

"mause" is **MausBot** ([mausbot.com](https://mausbot.com)): "Open Source Grok Bot — MausBot, your team of AI bots". The owner confirmed it on 2026-12-03 with a screenshot of mausbot.com.

It's open source as **OpenMausBot**, formerly OpenGrokBot ([GitHub](https://github.com/milind-soni/OpenMausBot)), under Apache-2.0 apart from its `enterprise/` folder. It's made by Supamaus Software (Milind Soni and Omkar Satpute).

- A free desktop app for macOS, Windows and Linux: a chat app where each bot is an agent.
- Each bot runs on the user's own `claude` or `codex` CLI login, Grok Build, or an API key (OpenRouter, DeepSeek, custom endpoints).
- One server on this computer owns every agent process. Transcripts, keys and events live in `~/.openmausbot`.

Everything below was read in the source at commit [8cb875b](https://github.com/milind-soni/OpenMausBot/tree/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3) (version 0.1.193, 2026-12-04), then tried against that server built from source.

### Ways in

| Way in | What it gives | Used? |
|---|---|---|
| The local server, `127.0.0.1:8799`, with a session | What MausBot's own `openmausbot` command does: list bots, send, read, see a turn at work, stop | **Yes** |
| Bot API: `POST /hooks/api/bots/<id>/messages` on the webhook receiver (`127.0.0.1:8800`) ([docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/bot-api.md#calling-it)) | One bot per key, and its reply or `working`. No list, no stop. The bot runs confined, with no tools ([docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/bot-api.md#what-a-call-may-do)) | No |
| The `openmausbot` command ([docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/headless-cli.md)) | The same server calls, from a shell. It needs Node or the CLI installed | No: Trek makes the calls itself |
| The local MCP server, `openmausbot mcp` on stdio ([docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/mcp-server.md)) | The same calls as MCP tools, for an agent | No |
| The remote MCP link `mcp.mausbot.com/mcp/move/<key>` | MausBot's Cloud plan, not in the open-source repo | No |

### The local server

**Finding it.**
- MausBot's own command looks on ports 8799, 18799 and 28799 ([client.ts:24](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/headless/client.ts#L24)).
- It accepts only a `GET /api/health` that answers `"app": "openmausbot"` ([mcp-server.ts:98](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/scripts/mcp-server.ts#L98)).
- The desktop app moves to the next port when 8799 is taken ([docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/mcp-server.md#connection-discovery)).

**Who may do what.**
- A program on the same computer may read without a session.
- The desktop app refuses any change from one ([request-auth.ts:787-789](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L787-L789), [docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/headless-cli.md#L70-L74)).
- A change needs a session, sent as `Authorization: Bearer omb_sess_…` ([request-auth.ts:728](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L728)).

**Getting a session**, the way `openmausbot login` does ([login.ts:78-110](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/headless/login.ts#L78-L110)):
1. `POST /api/auth/cli-login {label, scope: "client", verifierHash}` returns `201 {id, code, expiresAt, intervalMs}`. Asking needs no session: the route is served before the auth gate ([cli-login.ts:89-120](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/routes/cli-login.ts#L89-L120), [139-150](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/routes/cli-login.ts#L139-L150)).
2. MausBot shows the person a card with the same eight-character code. Nothing is granted until they press Allow.
3. `POST /api/auth/cli-login/<id> {verifier}` returns `202` while it waits, `200 {token, session}` once allowed, `403` when denied, and `404` once it has ended, after ten minutes ([cli-login.ts:122-137](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/routes/cli-login.ts#L122-L137)).

A `client` session can chat and stop runs, but can't change a bot or a setting ([cli-login.ts:109](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/routes/cli-login.ts#L109), [request-auth.ts:373-425](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L373-L425)). It lasts 30 days and renews while it's used, up to 180 days ([docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/headless-cli.md#L101)).

**Calls.** Each is in the `client` scope ([request-auth.ts:373](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L373), [384](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L384), [392](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L392), [394](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L394), [413](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/request-auth.ts#L413)).
- `GET /api/bots?messages=0` returns `{bots: [{id, name, title, threadId, modelSelection, tasks: [{threadId, busy, activity}]}]}`.
- `POST /api/bots/<id>/messages {text, threadId, sendId}` returns `202 {threadId, message}`. The same `sendId` never sends twice ([mcp-server.ts:839-842](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/scripts/mcp-server.ts#L839-L842)).
- `GET /api/threads/<id>/messages?limit=50` returns `{messages: [{id, at, role, kind, text, card, tool}]}`.
  - What the person and the bot said is `kind: "text"`.
  - `digest` and `activity` rows are MausBot's own bookkeeping.
  - A message with a `card` is a question or an approval.
- `GET /api/threads/<id>/job` returns `{state, conversation: {busy, activity, queued}}`. With `wait` and `version`, the server holds it until the job changes ([docs](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/docs/headless-cli.md#L290-L294)).
- `POST /api/bots/<id>/interrupt {threadId}` presses Stop ([run.ts:31-33](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/headless/run.ts#L31-L33)).
- Errors: `401` when the session ended or was revoked, `403` without the scope, `404` for no such bot or conversation, `409` when busy.

### Verdict and adapter

**Real API.** The `MausBot` adapter (`trek_core::bots::mausbot`):

- **Connect** finds MausBot on this computer and asks it to let Trek in, chat only. Trek shows the code MausBot shows, and the person presses Allow there. The session is kept in the keychain, like any bot's key. Connecting again gives the bots already added the new session.
- **Import** lists MausBot's bots, each with the conversation it has open.
- **Messages** go to that conversation. Trek reads it every 20 seconds, and every 1.5 seconds while the bot is at work, so the answer shows as it lands. It keeps what the person and the bot said, the bot's questions, and turns that failed.
- **Pause** presses Stop in MausBot.
- **When MausBot doesn't answer**, Trek says whether it isn't running or isn't installed (its app, or its data folder, [data-dir.ts:55](https://github.com/milind-soni/OpenMausBot/blob/8cb875b29d769a1f7b1af1f0b974ad07cfe046d3/server/data-dir.ts#L55)).
- **Left out:** changing a bot (a chat-only session can't), files, answering a bot's approvals from Trek, its other conversations, and routines.

Tried end to end on 2026-12-03: the server built from source and run with `openmausbot serve`, a bot made on the owner's `claude` login, and Trek's isolated app connected through the Allow card (the code matched). "Reply with the word pong" was sent from Trek and its "pong" showed within seconds, Working meanwhile. Pause stopped a long answer (MausBot logged "You stopped this" and wrote nothing more), connecting again kept the bots and their chats, and with the server stopped Trek said MausBot isn't on this computer. The stills are in iCloud, `Trek/bots-mausbot-2026-12-04/`.

## Manus (Cue)

Manus was the first reading of "mause". The owner has since confirmed MausBot (above), and the Manus adapter stays: it works. Manus's Cue personal agent launched on 2026-09-28 with Manus 2.0 ([blog](https://manus.im/en/blog/introducing-manus-2-0)).

### The Manus API v2

The Manus API v2 ([docs](https://open.manus.ai/docs/llms.txt)) was checked page by page:

- **Base and auth:** base URL `https://api.manus.ai/v2/<operation>`, with the key in an `x-manus-api-key` header.
- **Agents:**
  - `GET agent.list` returns `{data: [{id, task_id, nickname, about}]}`. The `task_id` is the agent's main task, its one conversation.
  - `GET agent.detail?agent_id=…` reads one agent.
- **Messages:**
  - `POST task.sendMessage {task_id, message: {content}}` returns a status of `delivered` or `pending_owner_review`, and no reply.
  - `GET task.listMessages?task_id=…&order=desc&limit=50` returns events `{id, type, timestamp (ms), <type>: {...}}`:
    - `user_message` and `assistant_message` carry `content` and `attachments`;
    - `status_update.agent_status` is `running`, `stopped`, `waiting` or `error`.
- **Stopping:** `POST task.stop {task_id}`. A later message resumes the task.
- **Errors:** `{ok: false, error: {code, message}}`, with codes such as `unauthenticated` and `rate_limited`.
- **Rate limits per user:**
  - `task.sendMessage`: 10 a minute;
  - `task.listMessages`: 100 a minute;
  - `task.stop`: 40 a minute.
- **Not available:** no endpoint for schedules, and none for changing an agent's instructions.

**Real API.** The `Manus` adapter:

- lists agents to import;
- sends to an agent's main task;
- reads its messages every 20 seconds, skipping ones already kept;
- shows Working while the newest status is `running`;
- maps Pause to `task.stop`.

Editing and schedules aren't offered.

## Hark Pro — "hark"

Hark Pro is a proactive personal assistant from Hark, Brett Adcock's AI lab. It launched on 2026-10-06 at $20 and $100 a month ([TechCrunch](https://techcrunch.com/2026/10/06/hark-releases-an-ai-personal-assistant-with-a-focus-on-privacy/)).

No developer API or docs were found, and a competitor's page says it has none.

Other products named Hark aren't bot platforms:

- hark.ryan.ceo sends iPhone notifications *for* agents.
- scupro/hark is an agent inbox.

**Verdict: no API.** Shown as unavailable. This is unverified on Hark's own site, which search didn't surface.

## Telegram — "telegram configured bot"

The Bot API ([docs](https://core.telegram.org/bots/api)) is reached at `https://api.telegram.org/bot<token>/<method>`, with a token from @BotFather. The current version is 10.5, from 2026-11-22.

### Methods Trek uses

- `getMe` checks the token.
- `getWebhookInfo` says whether the bot's updates go to a webhook.
- `getUpdates` (`offset`, `allowed_updates`) and `sendMessage` read and send messages.
- `sendDocument` (multipart) sends files.
- `getMy*` and `setMy*` read and change `Name`, `Description`, `ShortDescription` and `Commands`.

### Limits

- **Sending:** about 1 message a second per chat, 20 a minute per group, and 30 a second overall. Use is free.
- **Reading:** updates are kept for at most 24 hours. `getUpdates` doesn't work while a webhook is set (it returns 409), and two programs polling the same token take each other's updates.

### What the API can't do

- No method lists a user's bots, and BotFather has no API.
- No method fetches chat history.
- In privacy mode, a bot in a group sees only commands, mentions and replies.
- With its own token, Trek *is* the bot. To write *to* a bot as the user, Trek would need MTProto/TDLib, which isn't built.

### Verdict and adapter

**Real API.** The `Telegram` adapter, since December 2026 a way in to one of Trek's bots (`trek_core::bots::gateway`; how other products do this is in the pull request that added it):

- **Importing:** a token imports its one bot, and the page says whether a webhook blocks reading.
- **Who answers:** one of Trek's bots, or the user by hand from Trek.
- **Pairing:** a code Trek shows (a `t.me/<bot>?start=<code>` link as a QR, or eight characters to send), once, for an hour; five misses lock a person out for an hour. People are matched by their numeric id. Everyone else gets one "private" line an hour and never reaches an agent.
- **Reading:** a long poll (`getUpdates`, `timeout` 25), read again as it ends; retries at 2 to 60 s when Telegram can't be reached; `retry_after` honoured; a 409 stops it until Take over. Trek keeps what it reads, since Telegram has no history to fetch.
- **Messages:**
  - A paired person's message goes to their chat's thread of the answering bot (`/new` starts another; `/stop`, `/status`, `/help`). The answer goes back as HTML (`parse_mode`), plain if refused, cut under 4,096 UTF-16 units on paragraphs, or as a file when very long.
  - `sendChatAction` shows the bot typing; one quiet message says the step it's on, edited in place (`editMessageText`) and deleted when the answer lands.
  - Approvals and questions go with inline keyboards (`callback_query`, `answerCallbackQuery`); a typed yes or no works too; the first answer, in the chat or in Trek, settles it.
  - Photos and documents come in through `getFile` (20 MB); `Attach: /path` in an answer sends a file with `sendPhoto` or `sendDocument` (50 MB).
  - A message from someone unpaired, or to a bot answered by hand, waits on the user ("Needs you") until it's seen or answered, and raises Trek's usual alert. The alert names who wrote, never what they wrote.
- **Configure:** sets the name, descriptions and commands. Command lines are checked before anything is sent.

## Custom

The shape most self-hosted and third-party bots speak, documented on the page itself:

- `GET {base}/models` → `{"data": [{"id": "…"}]}`. Its items import as bots.
- `POST {base}/chat/completions` with `{"model", "messages": [{"role", "content"}]}` → `{"choices": [{"message": {"content": "…"}}]}`.
- Authorization is optional: `Authorization: Bearer <token>`.
- The base URL must be `https://`, or `http://localhost` / `127.0.0.1` for a server on this computer.
- The endpoint keeps no conversation, so Trek sends the last 40 messages with each turn, after the instructions as a `system` message.

This covers OpenClaw, Meta's Model API, Ollama, LM Studio and dots-bridge.

## Discord and Slack (not built)

- **Discord:**
  - `Authorization: Bot <token>`, REST v10, 50 requests a second. Receiving needs the Gateway WebSocket.
  - Message text needs the Message Content privileged intent ([docs](https://docs.discord.com/developers/topics/rate-limits)).
- **Slack:**
  - An `xoxb-` bot token and `chat.postMessage`, with the Events API or Socket Mode.
  - Commercially distributed non-Marketplace apps get `conversations.history` at 1 request a minute since 2025-05-29 ([changelog](https://docs.slack.dev/changelog/2025/05/29/rate-limit-changes-for-non-marketplace-apps)).

Both are real APIs. Each would be one more module behind `Provider`.

## Trek's own bots

A Trek bot is defined by:

- a name and a role;
- standing instructions;
- an agent and model (any Trek runs);
- an optional schedule (`daily 09:00`, `weekdays 08:30`, `every 4h`) with a routine.

Each conversation and each run is an ordinary Trek thread. Its first message says who the bot is and gives its standing instructions, shown in the thread as sent.

Because they're threads, approvals, questions and failures reach the Inbox, the Dock badge and the phone like any thread's, under the user's approval policy.

Trek had no scheduler to reuse, so `trek_core::bots::schedule` and a 20-second watch in the workspace run due routines. A run missed while Trek was closed happens once, when Trek next opens.
