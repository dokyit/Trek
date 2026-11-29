# Bots

## What it does

Bots is a screen under Study that holds bots from other platforms and Trek's own bots, in one place. From it you add, configure, control and message them.

The left column lists every bot, grouped by platform. Each row shows the bot's name, a detail line (its username, model or role) and its status:

- **Idle**: nothing under way.
- **Working**: a dot in the working colour.
- **Needs you**: a dot and the words in the needs-you colour (`palette::needs_you`, ember once the one-colour change lands).
- **Paused**.

The sidebar row shows a count of the bots that need you.

The right side shows the bot that's picked, in four tabs:

- **Chat**: conversations and messages, drawn as plain text.
- **Configure**: name, instructions, model, and Telegram's description, short description and commands.
- **Controls**: pause/resume, run now, schedule and routine, and remove.
- **Activity**: what happened, newest first, with failures in red.

Whatever a platform can't do is shown where its control would be, as "Unavailable" with the platform's reason (`trek_core::bots::Capabilities`). Nothing is hidden or faked.

### Platforms

The evidence for each verdict is in `docs/bots-research.md`.

- **Trek**: Trek's own bots. Each has a role, standing instructions, an agent and model (any Trek runs) and an optional schedule with a routine.
  - Each conversation and each run is an ordinary thread, whose first message says who the bot is and gives its standing instructions.
  - Because they're threads, approvals, questions and failures reach the Inbox and the phone, and the thread asks before acting, as any thread does.
- **Telegram**: a BotFather token is the bot.
  - Trek reads what people send it (`getUpdates`, every 20 s), but only after Resume. That way it never takes updates from another program that runs the bot.
  - It answers as the bot in plain text, and sends files as documents.
  - It sets the bot's name, descriptions and commands.
  - A person's message waits on the user until it's seen or answered, and raises Trek's alert: a banner, a sound and the phone. The alert says who wrote, never what.
  - Telegram has no API to list bots or read history, so Trek keeps the messages it reads.
- **Manus**: lists the account's agents to import, and sends to an agent's main task.
  - It reads the agent's messages every 20 s and shows Working while Manus says the agent is running.
  - Pause stops the agent's run.
- **OpenAI** and **xAI (Grok API)**: a model with instructions on the user's key, through the Responses API (`store`, `previous_response_id`). Pictures can be attached.
- **Grok Bot**: one routine per entry.
  - **Run now** posts to the routine's webhook. Grok Bot says only that a run started, not what it did.
  - The chat box opens the bot in Grok Bot with the text typed in, for the user to send there.
  - Adding a routine doesn't test it, because a test would start a run.
- **Custom**: any OpenAI-compatible endpoint, such as OpenClaw's gateway, Meta's Model API or a local server.
  - Its `/models` items import as bots, and it chats through `/chat/completions`.
  - The base URL must be https, or http only to this computer.

**Not available**, listed in Add bot with the reason: OpenAI dots, ChatGPT GPTs and tasks, Meta Muse and Hark Pro.

### Safety

- **Credentials** are saved only in the system keychain, under the account `bot:<id>`, and never in `bots/bots.json` or a log.
  - Each one is registered with `session_secrets`, so scrubbing takes it out of anything that leaves Trek.
  - `scrub::redact_secrets` also knows the shapes of Telegram tokens and xAI keys.
  - HTTP errors are reported without their URL, because a Telegram token is part of the URL.
- **What Trek sends:** nothing reaches a bot unless the user typed it or pressed Run now, or a Trek bot's schedule that the user set comes due.
- **What a bot says** is untrusted text. It is drawn as text (no Markdown, links or cards), never handed to an agent, and starts nothing.
- **The isolated app** keeps credentials in memory only (`keychain`'s isolated store).

## Reach it as a user

- **Open it:** choose **Bots** in the sidebar under Study (`open-bots`), or "Bots" in ⌘K.
- **Add a bot:**
  1. Press **+** (`bot-add`), or **Add bot** on the empty page (`bots-empty-add`).
  2. Pick a platform (`add-platform-<trek|telegram|manus|openai|xai|grokbot|custom>`).
  3. Paste its credential into the masked field, and the endpoint for Custom or Grok Bot.
  4. Press **Check and list bots** (`add-check`).
  5. Tick the bots to import (`add-pick-<n>`), or name the new one, then press `add-import`.
- **Work with a bot:** pick it (`bot-row-<id>`) and switch tabs with `bot-tab` (Chat, Configure, Controls, Activity).
  - **Chat:** the conversation list (`bot-conversations`, `bot-conversation#<n>`, `bot-new-conversation`), the messages (`bot-messages`) and the composer (`bot-composer`, `bot-attach`, `bot-send`).
  - **Configure:** the fields, `bot-save` and `bot-reload`.
  - **Controls:** `bot-pause`, `bot-run-now`, `bot-save-schedule` and `bot-remove`.

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev open bots
./.agents/skills/verify-trek/scripts/trek-dev control bots demo        # one bot of every kind, no credentials
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 1      # the Telegram one
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-chat
./.agents/skills/verify-trek/scripts/trek-dev control click "bot-tab#1"
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-config
./.agents/skills/verify-trek/scripts/trek-dev control click bot-add
./.agents/skills/verify-trek/scripts/trek-dev control click add-platform-telegram
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-add
```

`bots demo` saves six sample bots with no credential: Scout (Trek, scheduled), Trek Helper (Telegram, with a waiting message), Cue (Manus, working), Writer (OpenAI), "Lead: morning brief" (Grok Bot) and OpenClaw main (Custom, paused). With no credential, nothing reaches a platform.

To check against a real platform, use only an account the owner provides, and enter its token in Add bot's masked field in the isolated app. Never paste a token into a command line or a log.

## Code

- **Core:** `crates/trek-core/src/bots/`
  - `mod.rs`: `Platform`, `Capabilities`, `Provider`, `UNAVAILABLE`, keychain helpers.
  - `http.rs`: the `Transport` trait, reqwest without URLs in errors, and the `Recorded` test transport.
  - `telegram.rs`, `manus.rs`, `responses.rs` (OpenAI and xAI), `grok_bot.rs`, `custom.rs`.
  - `schedule.rs`, `store.rs`.
- **App:**
  - `crates/trek-app/src/workspace/bots.rs`: state, sending, polling, schedules, alerts, and `bots_demo`.
  - `crates/trek-app/src/bots.rs`: the page.
  - `sidebar.rs` (the row and its count), `root.rs` (the route, and a bot alert's click opens Bots), `command_palette.rs`, `shots.rs` (`route bots`, `bots demo|pick`).

## Verify

- The Bots row sits under Study, with the bot icon, the name "Bots", and its count when a bot needs you.
- The page groups bots by platform. A Telegram bot with an unseen message from a person reads "Needs you" in the row and the header, and its chat dot is in the needs-you colour.
- Messages are plain text. The caption over them says nothing in them is run.
- In Configure:
  - A Telegram bot shows Instructions and Model as Unavailable, each with its reason.
  - A Trek bot shows Role, Standing instructions and Agent.
- Controls for a Trek bot show the schedule and its next run.
- Add bot lists the platforms and then the unavailable ones, each with its reason. A platform's page asks for its credential in a masked field.
- Unit tests:
  - `cargo test -p trek-core bots` runs every adapter against recorded responses, with no account or network.
  - `cargo test -p trek-app --lib bots` tests the page.
- Check both themes (`control theme paper`).

The iPhone app doesn't show bots yet; a bot's phone alert opens no thread there. This is a follow-up.

**Google's agents.** A Trek bot never runs on Gemini CLI or Antigravity on a personal Google plan: Google doesn't allow bots to drive them (docs/google-agents.md). The agent menus leave them out (`Workspace::bot_agents`), making or changing a bot to use one is refused, and a bot whose default agent is one doesn't start its conversation and shows why. Covered by `crates/trek-app/tests/google_agents.rs::no_trek_bot_runs_on_a_personal_plan_google_agent`.
