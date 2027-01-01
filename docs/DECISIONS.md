# Trek — Key Decisions (2026-10-01)

## 1. Stack: Rust + GPUI (via GPUI Kit)

**Decision:** Native Rust app. UI on GPUI through `gpui-kit = "=0.7.0"` (which pins `gpui-pre` 0.3.7).
All agent orchestration, storage, git, PTY and protocol code lives in UI-agnostic crates
(`trek-core`, `trek-agents`) so the UI layer could be swapped (Tauri / web) without touching the engine.

Why:
- Agent apps built on Electron run to several hundred MB on disk and often over 1 GB in memory while open.
- GPUI apps: ~60–150 MB idle, ~0 % idle CPU (redraws only on change), 120 fps GPU rendering, <300 ms startup.
- GPUI Kit ships what Trek needs: Input w/ IME, Textarea, markdown TextView with highlighting, VirtualList,
  Sidebar, Resizable, Dock, Select/Combobox/Command palette, Slider, Switch, Dialog/Sheet/Notification,
  Settings panel, Message/MessageScroller/Shimmer/Skeleton, plus a Motion layer (retargetable springs,
  `Presence` exit animations, keyframes, `MotionReveal`).
- GPUI already carries a large editor and its agent panel, so the use case is proven.

Accepted costs / risks:
- About 2× slower UI iteration than React, no devtools, and coding agents know older GPUI APIs, so the
  vendored GPUI Kit source is the reference for every API Trek calls.
- GPUI is pre-1.0 with weekly breaking changes → pin exact versions, upgrade deliberately.
- Web preview pane (wry) is an overlay with no clipping — keep it a fixed pane.
- Terminal: `portable-pty`, with `vt100` (vendored) for the screen. Do NOT copy Zed's `terminal`/`auto_update` crates (GPL).
- Tokio: GPUI executors aren't tokio. One shared tokio runtime (`trek_core::runtime()`) for I/O;
  results are sent back to the UI over channels and applied on the foreground thread. Stream tokens are
  batched per frame, never `cx.notify()` per token. Keep every `Task` handle (dropping cancels).

Rejected: Electron (the problem we're solving), Tauri (WebKit performance; still a fallback),
SwiftUI (no Windows/Linux), Iced/Slint/Dioxus/Makepad (immature for this app class).

## 2. Model access: three backend kinds behind one trait

Legal constraint that drives the design: **Anthropic forbids third-party apps from using Claude.ai
subscription credentials**, but explicitly allows the user signing in to the *unmodified Claude Code binary*.
Google suspended accounts for Gemini-CLI OAuth reuse. OpenAI launched "Sign in with ChatGPT" for third-party
apps (2026-09-29) and documents `codex app-server` for product integration.

So Trek never touches subscription tokens. It drives the vendor's own CLI the user is logged into.

One exception, on the iPhone and iPad only, where there is no CLI to drive (2026-12-14): the user's
ChatGPT plan, through the sign-in OpenAI documents for open-source apps. The tokens are issued to
Trek itself, stay in that device's Keychain, and the feature is free in Trek, which those terms need
(docs/PHONE_STANDALONE.md, "ChatGPT plans").

| Kind | Used for | Transport |
|---|---|---|
| **Native CLI** | Claude Code, Codex | `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --permission-prompt-tool stdio`; `codex app-server` (JSON-RPC over stdio, types generated from `codex app-server generate-json-schema`) |
| **ACP** (Agent Client Protocol v1, crate `agent-client-protocol` 2.2) | OpenCode (`opencode acp`), Factory Droid (`droid exec --output-format acp`), Cursor (`cursor-agent acp`), Copilot (`copilot --acp`), Gemini (`gemini --acp`), Kimi, Qwen, Grok, Devin, Goose, Amp, Pi, + registry (~60 agents) | stdio JSON-RPC; registry at `cdn.agentclientprotocol.com/registry/v1/latest/registry.json` |
| **Direct** (Trek's own agent loop + tools) | API keys (Anthropic, OpenAI, Google, OpenRouter, DeepSeek, xAI, Mistral, Groq, any OpenAI-compatible), local models (Ollama :11434, LM Studio :1234, llama.cpp/MLX :8080), later Sign in with ChatGPT | 3 thin wire adapters: Anthropic Messages, OpenAI Responses/Chat, Gemini; Ollama native |

Model facts (context window, most output, tool support, reasoning levels, image input) come from
each provider's own model list where it says (`ModelCaps`, `direct::model_caps`, cached per provider),
else `catalog::context_window`'s guess by name. A model whose list says it takes no tools isn't offered.

### Effort mapping (one internal scale → every provider)
Internal: `Off · Minimal · Low · Medium · High · XHigh · Max`. On OpenRouter, the nearest level at or
above it that the model offers (`reasoning.supported_efforts`), `none` for Off where it can be turned
off, nothing for a model without reasoning. With no facts, Low, Medium or High.
- Anthropic (Opus/Sonnet 5.x, Fable): `thinking:{type:"adaptive"}` + `output_config.effort` low…max (no `budget_tokens`; 400s). Haiku 4.5: `budget_tokens`.
- OpenAI: `reasoning.effort`. Gemini 3+: `thinkingLevel`; Gemini 2.5: `thinkingBudget` (fraction of max). Ollama: `think`.
- CLIs: `claude --effort`, Codex `turn/start.effort`, ACP config option in the model category.

### The Direct harness

What it does because a benchmark or a real thread showed it mattered, most of it learned from
OpenCode, Codex, Pi, Goose and Roo (2026-11-05):

- **Failures are told apart** (`direct/failure.rs`): 429, 5xx, dropped streams and stalls are sent again
  (2, 4, 8, then 10 s, `Retry-After` as a floor, 8 tries); a context overflow goes on in a fresh context;
  anything else stops with its own message. A request is never sent again without its tools unless the
  provider says the model takes none: a model with no tools "answers" with nothing to act with.
- **Tool calls are made sense of** (`direct/repair.rs`): `{…}{}`, trailing commas, raw newlines, invalid
  escapes, names and field names from other harnesses, calls written as text in six house formats. A call
  cut off by the output limit never runs, and an unparsable one is never guessed at.
- **The model is told what happened**: `[exit code N]`, output's end kept (that's where the build error
  is) with the whole saved to a file, a timeout's remedy, the closest lines when an edit doesn't match.
- **The context fills slowly**: old tool output cut down at 60% of the window (only when that frees a
  tenth, since it costs the provider's cache), the model's own notes then a fresh context at 85%.
- **Runaway guards say why**: the same call with the same result is warned about at 4 and stopped at 8; a
  round limit of 200 (30 cut off five of six real sub-agents); either way the model reports where it got.

## 3. Hand-holding (permission) modes

Trek's four modes, mapped per backend:

| Trek mode | Meaning | Claude Code | Codex | ACP / Direct |
|---|---|---|---|---|
| **Supervised** | Ask before edits and commands | `default` | `read-only` + `on-request`, reviewer=user (a command that only reads the project, with no writes and no network, runs without a card: Codex asks for what its sandbox blocks, which on a Mac and Linux includes files outside the project, but for the system's and tools' folders and any the session is given to read, `codex_reads`; a Codex that doesn't take that profile starts without it, may read any file, and a notice says so; on Windows its sandbox reads any file) | ask every tool |
| **Auto-accept edits** | File edits auto-applied; commands ask | `acceptEdits` | `workspace-write` + Trek auto-approves file-change requests inside the project and outside its `.git` folders | ACP: edits inside the project (outside `.git`) allowed when the request names its files, the rest ask; exec asks |
| **Auto** | Runs freely; risky actions checked | `auto` | `workspace-write` + `approvals_reviewer=auto_review` | ACP: reads, searches and fetches allowed, edits as above, the rest ask (there is no deny-list or classifier of Trek's). Direct: runs a short allow-list of read-only commands unasked (never with `$`-expansions, a glob that could become a flag (one starting with `-`, or a leading one where a name in the folder starts with `-`), a path or glob into or above the places the user's keys live, or git in a folder that isn't a `.git` repository), asks for the rest |
| **Full access** | No prompts, no sandbox | `bypassPermissions` | `danger-full-access` + `never` | allow all |

A project's own Claude Code setup (hooks, MCP servers, variables, permission grants, helper commands,
plugins, and skills or commands that bring any) is loaded only once the user has allowed exactly that,
whatever the level. Trek asks once per project and again when a part changes; until then, and after a no,
sessions start without it and nothing waits (`trek_core::project_config`, `trek_agents::claude`
`ProjectParts`). Where all that waits is in `.claude/settings.local.json` (Claude Code adds a rule there
for each "don't ask again" in its own terminal), only that waits: Claude Code leaves the file out, and
Trek hands over what in it has a yes, checked value by value, since one that doesn't read would void all
the settings handed over. The folder's CLAUDE.md is read either way, and the project's `deny` and `ask`
rules hold. What Trek can't look at in full has no yes: it keeps the setup off, or in the local settings
only itself, and Trek offers Allow only where that turns something on.

At every level below Full access a Direct agent's read of the places keys and tokens live (`~/.ssh`,
`~/.aws`, `~/.config/gh`, the home folder itself…) asks, as does the Browser opening a `file:` page
and pulling a file off the iPhone onto this computer. A thread an agent starts in another project
starts Supervised. Claude's "allow for the session" suggestions are kept to the session (never
written to a settings file) and never change the mode past `acceptEdits`.

Plan mode is a separate toggle (⇧Tab), not a hand-holding level, matching Claude Code/Codex/Factory.
In plan mode Codex gets the read-only sandbox and no file change is approved by Trek, and an ACP
agent's edits go to the user at any level. In a read-only (Ask) session an ACP agent's requests
other than reads go to the user at any level.
Full access must be unlocked once in Settings → Permissions (Claude/Codex both gate it this way).

## 4. Thread import ("pull threads from the machine")

Prefer the tool's own API, fall back to read-only file parsing. Index metadata only; load transcripts lazily
(Claude Code JSONL files on this machine reach 130 MB).

Helper sessions (sub-agents, untouched forks, title generators, temp-folder and one-shot runs, empty
sessions, Trek's own) are left out by conservative rules, since a false positive hides a real conversation;
already-imported ones are archived unless they were pinned or continued in Trek, and "Show in sidebar"
(Settings › Import) marks a session kept so later imports leave it. Titles come from the source's own title when it's
meaningful, else the first real user message; the imported title is stored so a rename in Trek survives
re-import. Imported turns get the live response footer, timed wall-clock from the user's message.
Messages sent while the agent was working (Codex steers, Claude Code's queued messages, which it records
only as a `queued_command` attachment) are shown in the turn they joined, as asides: the footer still
times the turn from its first message. A thread is dated by its last message, not by the session file's
modified time (Claude Code appends bookkeeping long after). Deleting a Trek thread retires its agent
sessions, so no import brings the conversation back.

| Source | Where | Resume |
|---|---|---|
| Claude Code | `~/.claude/projects/<cwd-slug>/<id>.jsonl` | `claude -p --resume <id>` |
| Codex | `~/.codex/state_5.sqlite` `threads` + rollout JSONL; or app-server `thread/list` | app-server `thread/resume` |
| OpenCode | `~/.local/share/opencode/opencode.db` | ACP `session/load` |

Cursor, Copilot and Pi sessions aren't imported. From T3 Code (and Conductor and Orca), Trek brings in
worktrees; their sessions come through the importers above.

## 5. Updater

Built-in, no manual re-download. GitHub Releases feed: stable is the latest non-prerelease release
(`releases/latest/download/stable.json`), beta and nightly are prereleases under fixed, moving tags
(`releases/download/beta/beta.json`); higher channels also see the stable feed. The manifest has the
version, notes and per-platform archive URL, SHA-256 and minisign signature; the public key is compiled in
(`assets/update/minisign.pub`). Flow: check on launch and daily → download in the background → verify →
unpack and inspect the bundle → "Update" pill in the sidebar footer and **Restart to update** → install
only when no agent turn is running, or on quit (Conductor's pattern; Claude desktop's update-kills-sessions
bug is the anti-pattern). With chats running the updater says how many and offers to wait for them (the
default), install now (it says it stops them) or leave it for the quit; chats it stops are offered back at the
next launch, and nothing runs by itself after a restart unless the user turned that on. The swap is one atomic rename with one backup kept, and never replaces a version
that's already as new. Changing the channel drops whatever the old channel downloaded. A version rolled back
from (by the relaunch helper, or by hand) is never offered again. Only release bundles update themselves:
`cargo run` and bundles built locally with `script/bundle.sh` are development builds, and a copy in a folder
Trek can't write to says so instead of downloading an update it could never install. Bundles are signed with a
stable identity so macOS permissions survive updates. Swap in Sparkle (macOS) or Velopack later if delta
updates are needed. Details: docs/RELEASING.md.

## 6. Transcripts, search and ⌘K

**Append-only transcript rows with stable ids.** Each item is a row (`items`: uuid v7 `id`, `thread_id`,
`seq`, JSON `data`, `created_at`). The live transcript (`trek_core::transcript::Transcript`) carries the id of
every item and records what changed (appended, edited, removed), so a save writes only those rows, in one
transaction. Streaming text and tool status are edits to one row; empty thoughts dropped at turn end are
deletes, and because views and saves key on ids, the shifted positions don't matter. Ids are what later
features hang off: edit a message, retry or fork from a point (`Store::truncate_after(thread, id)`),
per-turn checkpoints. Databases from before ids are migrated on open (rows keep their order and timestamps).
`id` has a SQL default (a random uuid), so an older Trek build sharing the database still saves; SQLite
allows an expression default only in CREATE TABLE, so tables without it are rebuilt on open, ids and keys
unchanged. A message sent to an imported thread while its history is still being read waits ("1 queued")
and goes out after it, so stored rows never land ahead of the history.
Known downgrade limitation: an older build saves a thread with INSERT OR REPLACE over the columns it
knows, so each thread it saves loses what newer builds keep on the row (the worktree link, the import
flags, where its session stands) and each transcript it rewrites gets new ids, which orphans that thread's
rewind points. The files and the conversation survive; review → merge and rewind don't, for those threads.
Migrations run in one transaction that takes the write lock first: with another Trek holding it, opening
waits, then fails without changing anything, and Trek says so instead of carrying on with a database that
isn't saved.

**Full-text search is SQLite FTS5** (bundled SQLite has it compiled in), tokenizer `unicode61` with
diacritics folded, prefix indexes for as-you-type queries. Every word typed must match, each as a prefix.
- Titles and stored messages (yours and the agent's; not tool output or thinking) are indexed by triggers,
  so every write keeps the index current, older builds' writes included. Rows from before the index
  existed, and big appends (an imported thread's first save, megabytes of history), skip the triggers and
  are indexed in the background in transactions of about 256 KB of text; nothing blocks the window and
  the store is never held for long. Only a message's first 64K characters are indexed (pasted logs
  otherwise dominate the index).
- Titles are keyed through a table of thread ids, not `threads.rowid`: that table has no INTEGER PRIMARY
  KEY, so VACUUM may renumber its rowids, and an older build's INSERT OR REPLACE moves the row. Entries an
  older build orphaned are pruned when indexing starts.
- **Imported threads** keep their transcripts in the other agent's files until you continue them in Trek
  (copying them would freeze them at import time). Their messages go into a separate index keyed by position
  in `load_transcript`'s output: after each import, transcripts up to 16 MB are read in the background
  (on this machine that is most Claude Code and Codex sessions, ~300 MB, a few seconds, once); bigger ones
  are indexed the first time they are opened. A thread that changes outside Trek is re-indexed at the next
  import; one continued in Trek switches to its stored, id-keyed rows.
- `Store::search(query, limit)` returns title matches, then the best message match per thread (thread,
  title, position, item id when stored, one-line snippet with match ranges). The best match per thread is
  picked before the limit applies, so one thread with many matching messages can't crowd out the rest.
  Titles come back as written; message excerpts drop markdown emphasis and code ticks.
- Searches run on a second, read-only connection: WAL lets it read while the main one writes, so a search
  never holds up a save. Messages are searched once a word has three characters (one-letter words are
  dropped from the message query), and only each index's best 2,000 matches are grouped by thread: short
  prefixes match most of the history. Stored and imported matches come from two FTS tables whose bm25
  scores aren't comparable (each depends on its own table's statistics), so each list is scored relative
  to its own best match before they're merged.

**⌘K palette** (`command_palette.rs`): threads (title matches, then message matches with the snippet),
projects (new thread in it, its settings), commands (new thread, open folder, every settings page, tools
panel and each tool, theme, hand-holding for the thread on screen, settle, check for updates). Commands
rank by prefix, then word start, then all words, then substring, then keywords, then letters in order.
Opening a message match opens its thread scrolled to that message (a long message of yours is opened up),
tinted for a moment. The sidebar's search field matches titles as you type (substring at once, then the
same word-prefix rules as ⌘K) and adds threads whose messages match, with the matching line. Results on
screen refresh when the index takes in more (background indexing, a finished turn); Enter in ⌘K waits for
the results of what was typed.

**Checkpoints, rewind, edit, retry and fork** (`trek_core::checkpoint`, `trek_core::rewind`,
`Workspace::rewind` / `fork_thread`).
- **File checkpoints are commits under `refs/trek/checkpoints/<thread>/<message>`**, made through a
  temporary index seeded with a copy of the user's (its stat data means only changed files are read):
  `add -A`, `write-tree`, `commit-tree -p HEAD`, `update-ref`. The user's index, HEAD, branches and stash are
  never written; restoring reads the checkpoint into another temporary index and `checkout-index`es just the
  files that differ, after removing files created since (ignored files are never in either tree). git is
  run by its real path (`git --exec-path`), not macOS's `/usr/bin/git` shim, which costs ~100 ms a call. A
  snapshot takes ~75 ms on this repo and ~130 ms on a 30,000-file one. It runs off the main thread as a turn
  starts, and the message is held until it's done, so it always shows the files before the agent touched
  them (a message that steers a running turn gets none). The newest 200 per thread are kept (two a turn: as it starts and as it ends); refs go with
  the messages a rewind removes and with deleted threads (after any snapshot still running), and at launch
  with threads archived or settled more than 30 days ago, so they don't keep objects alive in the user's
  repo for good. Folders outside git get none.
- **A snapshot never holds a turn up for long, and never fails over one path.** Reading the files is
  stopped after 10 s (a clean filter that hangs, huge untracked files); the message then goes without a
  checkpoint, and the popover says why. Stop never waits behind git work: a message still held for its
  checkpoint simply never reaches the agent. `add -A --ignore-errors` leaves out what git can't take (a
  nested repository with no commit yet) the same way every time. Nested repositories (mode 160000: a
  clone the agent made) are left as they are by a restore, never deleted. A file that can't be put back
  doesn't stop the others; the toast names it, and the checkpoints a failed restore would have dropped are
  kept. Untracked files over 8 MB are left out (a dataset or a video missing from `.gitignore` would
  otherwise be copied into the user's `.git` on the next turn), and a restore leaves them as they are.
- **A turn's changes are counted without the commits it brought in.** When HEAD moved during a turn, the
  card, its diff and the phone's compare with `Repo::turn_base`: the checkpoint's files with the commits
  that aren't the turn's (older than it, or someone else's) merged in by `git merge-tree`, in no working
  tree. Git before 2.38 can't do that, and those turns show the edit tools' own count, marked as an
  estimate. Undo and rewind never use it: they restore the checkpoint.
- **Every restore can be undone.** Before it writes anything, a restore commits the files as they are to
  `refs/trek/undo/<thread>`; the "Restored N files" toast's Undo restores that. Edit & resend restores by
  default (as the popover does) and shows the count, with the files in its tooltip, before it's sent.
- **The agent forgets what was taken back.** Each message records where the agent's session stood when it
  was sent (`ResumePoint`: session id and the last message uuid / turn id before it, from
  `AgentEvent::Mark`; importers fill it in for Claude Code and Codex history). Claude Code resumes with
  `--resume <id> --resume-session-at <uuid>` (in place: the session file keeps the old branch, later
  resumes follow the new one) and forks with `--fork-session`; message uuids survive a fork. Codex reverts
  in place with `thread/revert` (the turn after the point is found with `thread/turns/list`) and forks with
  `thread/fork { lastTurnId }`; turn ids survive a fork too. Both verified live (haiku 4.5, gpt-5.6-luna).
  A point in a session other than the thread's own (the thread is a fork) is always forked, never cut in
  place: that session belongs to another thread. ACP and direct agents, messages without a point and
  cut-backs that fail (the session or message is gone) start a new session whose first message carries a
  compact recap of the conversation kept; the transcript says so.
- **A thread that doesn't know where its session stands finds out before it sends.** Imported threads,
  and ones an older Trek kept, have no latest point; their next message is held while the point is read
  from the agent's own files (`trek_agents::session_tail`: the last message uuid of the Claude Code
  session, the last ended turn of the Codex rollout), so it can still be cut back natively.
- **Commands Trek answers itself (`/model`, `/cost`) and typed answers to the agent's questions are
  asides** (`Item::User::aside`): they don't start turns and aren't rewind points (they keep only Copy).
  Undo, Retry and Fork sit on every turn's end: its footer, its error, or its "Interrupted" line; a turn the
  agent started itself (a sub-agent reporting back) has nothing to undo, and says so.
- Rewinding is refused while a turn runs. Sessions a thread leaves behind are recorded
  (`retired_sessions`), whether a rewind or fork planned it or the agent moved to a new session itself
  (a cut-back that failed, `/clear`), so imports don't bring them back as threads; an imported thread that
  moves to a new session becomes Trek's own.
- **In worktrees.** A worktree thread's checkpoints are of its worktree (its own index; the refs live in
  the repository it shares with the project folder). A fork of a worktree thread works in the same
  worktree, since its files and the agent's session are there (agents keep sessions per folder). The two
  share it: both are warned when both run, deleting or archiving one leaves the worktree to the other, and
  removing it moves every thread in it to the project folder. A thread that leaves its worktree drops its
  checkpoints and the points its old session could be cut back to; earlier messages rewind without files.

## 7. Usage limits: pause, resume at reset, handoff

**One event for every agent.** `AgentEvent::LimitReached { message, resets_at, scope }` comes just before
the `TurnComplete` of a turn that failed at a limit, and the transcript keeps one `Item::Limit` row in
place of the error. Where the reset comes from, best first: the agent's own report (Claude's
`rate_limit_event` with `status: rejected` and no overage, Codex's `account/rateLimits/updated` window at
100 % with `codexErrorInfo: usageLimitExceeded` (kept per `limitId`; a model's own quota first, then the
account's), a 429's `retry-after` / `anthropic-ratelimit-*-reset` /
`x-ratelimit-reset-*`), then the words of the message ("resets 7:40pm (America/New_York)", "try again at
Oct 3rd, 2026 2:10 AM", "try again in 6m0s"; named zones read from the system's zone database), then the
used-up window in the agent's status (`limits::reset_from_usage`). ACP has no word for a limit, so its
errors are classified by their text.

**The pause lives on the thread** (`threads.paused`, JSON `trek_core::limit::Pause`): the reset, whether
to resume, and the messages typed meanwhile. A paused thread is Idle, not Failed (nothing to fix); the
sidebar says "Paused until 2:10 AM". It survives quitting: at launch, overdue resumes go after a short
delay, with a toast. One timer serves every thread and sleeps at most 30 s, so a Mac asleep through a
reset still resumes on waking. The resume goes a minute after the reset (`RESUME_GRACE_MS`), after the
thread's history is read (an unopened thread's agent gets its recap). Claude Code and Codex are asked for
their usage first (the timer waits for the answer); only the windows that apply to the thread count
(`limits::limited_until`: the account's own, and a model's only for that model), and one still used up
moves the resume to its reset. A resume that meets the limit again puts the message it sent back at the
front of the queue and says nothing more (one alert when the limit is hit, one when the thread resumes).
A reset already past when reported (clock skew, a late reset) is tried again in 5 minutes, then 10, 20,
40, up to an hour. Without a reset time nothing waits for one: the next message (or Try again) sends
what was queued and itself. Retry and Edit on a paused turn are asked for now and end the pause. Side
chats aren't paused: their panel shows the limit row, and the next message tries again. Default is Ask
(a bar offers Resume at reset, Snooze until reset, Switch agent…); Settings → General can make it resume
on its own. A scheduled resume holds no keep-awake: only the turn it starts does.

**Wrapping up ahead of the limit.** A limit cuts an agent off wherever it is, mid-edit as likely as
not. Where the agent says how full its plan's windows are, Trek gets in first: at 95 % of a 5-hour window
or 98 % of a longer one (`limit::wrap_up_due`), a running turn is sent one message, as a steer
(`limit::wrap_up_prompt`: finish the edit in hand, leave the code consistent, start nothing new, say
what's done and what's left), and a note in the transcript says it went. The percentages come as
`AgentEvent::LimitUsed`, from Claude Code's `rate_limit_event` (`unifiedWindows`) and Codex's
`account/rateLimits/updated`, and from the usage Trek reads anyway (`wrap_up_where_due`): every two
minutes instead of five while a turn runs on an agent with a window past 85 %, and Devin's quota (which
only its terminal UI shows) while a Devin turn runs and it's filling up or unknown. A turn that then ends
by itself pauses the thread until the reset, like one the limit stopped (`Pause::wrapped`; the bar says
"Wrapped up before the limit"), so what's queued waits and the resume carries on from the agent's own
note. One the user stops, or that fails, or that meets the limit anyway, goes the usual way. Sub-agents
are told too, and their answer goes to the parent as it is. Agents that report no usage before the limit
(OpenCode, Copilot, Grok, API keys) can't be told in time: they stop at the limit as before. Claude Code
does its own wrap-up at the limit itself on a subscription; Trek's message goes before that and costs
nothing extra. Settings → General turns it off (`wrap_up_near_limit`).

**Handoff.** Switching a thread to another agent clears its session (and any rewind's way back into the
old one) so the next session starts from `rewind::recap`, and puts an `Item::Handoff` divider in the
transcript, naming each side's agent and model ("Claude Opus 5.5 → Codex Sol"; the default model is
written down as it was). Switching back before sending removes it; another model of the same agent is no handoff. A
usage-limit pause ends with the switch (its queued messages go back to the composer); a model-only switch
ends it only for a limit on that model.

## 8. Sub-agents (consult and delegate)

**Trek runs the sub-agents, not the agent.** An agent asks for one through Trek's orchestration tools
(`trek-mcp orchestrate`: `list_models`, `delegate_task`, `task_status`, `task_result`, `cancel_task`), so it
can reach any agent and model the user has in Trek, not just its own provider's. Each sub-agent is an
ordinary thread with `parent_id` set: it runs in its parent's folder (worktree and all), stays out of the
inbox (search finds it), and shows inline in its parent with its logo, live status and answer. It sees only
the prompt it's given; for another round with the same model the agent delegates again with the findings
so far, which keeps every round's brief explicit.
- **Advise** runs it Supervised, read-only, and declines every request it makes before anyone sees it (a
  plan it offers is kept as its advice). Read-only is enforced per agent, not just asked for: Claude Code
  starts without its editing tools (`--disallowedTools`, which no allow rule overrides), Codex keeps its
  read-only sandbox, ACP agents work in plan mode (one without a plan mode can't advise) and can't write
  through Trek. Claude Code's plan mode wasn't used: it wouldn't stop allow-listed commands either, and its
  ExitPlanMode adds a refusal to every answer. What's left open is a Bash command the user allow-listed in
  Claude Code, which it runs without asking. An advising sub-agent's own sub-agents advise too.
  **Implement** gives it its parent's access level, so it asks the user like any thread. Trek's own tools
  are approved without asking: what a sub-agent does is approved in its own thread.
- Its answer is its last message in its last turn (capped). A sub-agent that started sub-agents of its own
  isn't done until they've reported and it has had its say after the last of them. A caller still waiting
  (`wait`, up to 10 min by default, 30 at most) gets it as the tool's result; otherwise Trek wakes the
  parent with a short "[Trek] Sub-agent … finished" message once it's free (the transcript draws that as a
  note). A sub-agent stopped on its parent's behalf wakes nobody. Claude Code and Codex are told the
  orchestration server's calls may take that long; ACP gives Trek no way to say so, so an ACP agent's wait
  returns "running" after 50 s and the answer comes as a wake-up.
- Limits: two levels deep, four running per thread, twelve started between two messages from the user
  (four consultants over every round of a discussion); an agent that has used up a usage limit takes no
  more. Stop on the parent interrupts its sub-agents (and theirs) and ends any session that hasn't stopped
  five seconds later; a sub-agent's session also ends with its task, so none idle on (150–250 MB each). A
  sub-agent Trek quit on shows as failed ("Trek quit before it finished") when its parent is next opened.
- The agent's own background sub-agents (Claude Code's, Codex's) are another matter. Stop in a turn ends
  the turn alone, and they work on. Claude Code's interrupt ends them all unless the session said at its
  start that each can be stopped by itself (`perTaskStopAffordance`), so every session does. Between
  turns there is no turn to end: the composer's Stop asks which one to stop, or all of them.

**With usage limits, live activity and Basecamp.** A sub-agent that hits a usage limit pauses like any
thread and fails to its parent with the reset ("It hit its 5-hour limit, which resets 3:27 PM"), so the
agent can ask another model; until the reset `delegate_task` turns that agent (or that model, for a
model's own limit) down. A usage reading asked for after the pause outranks the reset the pause was
told: showing room in that same window, on the same login, it ends the refusal, resumes the threads set to
resume (after the usual check), and gives the others a Resume button. Resumed at the reset (from its thread, or on its own if Settings says so) it takes
its task back up: its row runs again and its answer wakes the parent. Stop or archiving the parent ends
such a pause. A parent paused at its limit hears its sub-agents once the limit lifts, since a wake-up sent
earlier would only meet the limit; a sub-agent's limit alerts nobody (its parent hears it). The working
bar's live group ends at a sub-agent's row, which stays in the transcript with its status ticking; its step
line is worded the way the bar words calls ("Read src/auth.rs"). Basecamp counts sub-agents' turns and
tokens under their own models, but not as the user's threads or prompts (wake-ups aren't prompts either),
and doesn't list them for review.

**The channel is a Unix socket per Trek process** (`trek-ipc`; on Windows a named pipe only its user
can open, and the folder, mode and `getpeereid` details here are Unix's), in `ipc/` in the data folder (or a private
folder under /tmp when that path is too long for a socket address), the folder 0700 and the socket 0600.
A connection must come from the same user (`getpeereid`), carry the process's random token and name a
session key Trek issued for one agent session; the key is how Trek knows which thread is asking, so a
session warmed up for a draft gets its thread when the draft is sent. Frames are JSON lines of at most
1 MiB. Calls run side by side in trek-mcp (an agent that consults two models waits on both at once); a call
the agent cancels drops its connection. Nothing that passes through is logged. A socket left by a process
that crashed is swept by the next launch.

**The consult control writes instructions, not plumbing.** Picking consultants in the composer (or
`/consult`) adds a `<trek-consult>` block to the message telling the agent to call `delegate_task` for each
of them and how to use what they say (advise or discuss, then implement or report). The block records the
picks, so the transcript shows the message as written with a "Consulting …" line, and editing it brings
the picks back. Any agent with MCP tools can follow it; nothing is agent-specific. Where the agent
wouldn't get the tools (a direct API model, the Sub-agent tools switch off), the control says why instead
of opening.
