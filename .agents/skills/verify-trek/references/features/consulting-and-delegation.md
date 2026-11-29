# Consulting, delegation, started threads and handoffs

## What it does

One agent can delegate a scoped task to another through Trek’s MCP server. The composer’s Consult flow asks one or more models to advise or discuss toward agreement, then optionally implement. Child-agent status and answers appear inline and on their parent thread. A sub-agent's approval, question or plan shows on its parent's thread where the parent's own would (above the composer), under "Sub-agent “<title>” is asking" with **Open it**, and is answered there; the Inbox row "Sub-agent needs you" opens the parent (`ThreadView::live_footer`, `Workspace::sub_agent_asking`; element ids `sub-agent-asking`, `sub-agent-asking-open`, and the card's own `allow`/`deny`; test `a_sub_agent_s_request_is_answered_from_its_parent`).

An agent can also start a thread of the user's own (`start_thread`): a real top-level thread in the sidebar, in the same project, another project Trek knows, or a new git worktree, on any agent/model (default: the caller's). It runs with the caller's access level at most (plan mode carries over). The caller follows it with `list_threads`, `thread_status`, `read_thread` (optionally waiting) and steers it with `send_to_thread`, which reaches only threads that caller started, never imported ones, and never answers an approval the user owes. When a started thread finishes and the user isn't looking at it, a toast says "Thread completed · <title>" with an **Open thread** button. With `notify` (default true) the caller's agent is also woken, as by a sub-agent's report, when the thread finishes, fails or needs the user's approval, and again after each `send_to_thread`; not when the user stopped it, not when a `read_thread` wait already got the answer, never for a handoff's thread, and at most sixteen such wake-ups per user message.

`handoff` moves the work to a fresh thread for context-window relief: the agent writes a self-contained brief, Trek starts the new thread in the same folder (worktree and all) with the brief as its first message, and shows it if the user was looking at the old one, leaving the old one read (otherwise a toast with **Open thread**). The agent then ends its turn.

Both transcripts carry a **lineage** row: "Started thread · <title>" / "Continued in · <title>" (with the other thread's agent and live state) in the starter, "Started by · <title>" / "Continued from · <title>" across the top of the new thread. Each opens the other thread. Caps: three levels of agent-started threads, eight at work per thread, sixteen per user message, three handoffs in a row without a word from the user; sub-agents and side chats can do neither.

## Reach it as a user

Open the composer’s **Consult** control, choose agents/models and advise/discuss/implement behavior, enter the request, and send. Agents can also invoke `delegate_task`; `/consult …` is the typed shortcut. Started threads and handoffs come from the agent's own tool calls (`start_thread`, `handoff`); the user sees the new thread in the sidebar and the lineage rows in both transcripts.

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev send "mock:delegate Review this plan"
./.agents/skills/verify-trek/scripts/trek-dev screenshot delegation
# A thread of the user's own (append a prompt for it, e.g. `mock:long 5s`):
./.agents/skills/verify-trek/scripts/trek-dev send "mock:start-thread mock:long 5s"
# The same in a new worktree (the project must be a git repo), or waiting for its answer:
./.agents/skills/verify-trek/scripts/trek-dev send "mock:start-worktree-thread explain the startup"
./.agents/skills/verify-trek/scripts/trek-dev send "mock:start-thread-wait mock:long 2s"
# A handoff whose brief ends in "Next: <what follows>":
./.agents/skills/verify-trek/scripts/trek-dev send "mock:handoff Run the parser tests."
./.agents/skills/verify-trek/scripts/trek-dev screenshot lineage
```

A sub-agent's row stops it while it works (`subagent-stop#<ix>`: Trek's own, and the agent's own where its agent lets Trek), and one of the agent's own whose agent takes a message mid-run (Codex, the mock) has a message button (`subagent-message#<ix>`) that opens a field under the row (`subagent-message-field#<ix>`). Every sub-agent the sidebar counts has its row while the turn runs: Trek's own after its `delegate_task` call, or within `ROW_WAIT` when no such call shows in the transcript (a sub-agent of the agent's own made it, or the agent names the tool its own way) (`LiveThread::place_task_rows`). `mock:task 8s` is one of the agent's own in the foreground that reports its prompt, calls, their output and what it said (`AgentEvent::TaskLog`), answers a message and stops at its next step; `mock:agents` sends two into the background.

```sh
./.agents/skills/verify-trek/scripts/trek-dev send "mock:task 8s"
./.agents/skills/verify-trek/scripts/trek-dev screenshot sub-agents
```

The mock path exercises child-thread presentation without launching another vendor process. Full multi-agent selection is covered by headless UI tests rather than the shots command protocol. `mock:start-thread` leaves the started thread working in the background; the completion toast appears only while another thread is on screen (send from the starter and stay there).

## Code

`crates/trek-app/src/composer.rs`, `thread_view.rs` (`Row::SubAgent`, `Row::Lineage`), `workspace/orchestrate.rs`, `workspace/lineage.rs`, `ipc.rs`; tool schemas in `crates/trek-ipc/src/lib.rs`, served by `crates/trek-mcp/src/orchestrate.rs`; links and caps in `crates/trek-core/src/lineage.rs` (thread columns `started_by`, `continued_from` in `store.rs`); phone mapping in `remote.rs` (`item_body`); mock scripts in `crates/trek-agents/src/mock.rs`. Tests: `crates/trek-app/tests/orchestrate.rs`, `tests/lineage.rs`.

## Verify

The child appears once with agent identity and live state, its answer returns to the parent, stop propagates, and advisory work remains read-only. A started thread shows in the sidebar, both transcripts show their lineage rows and each opens the other, the completion toast appears when the user is elsewhere, and a handoff opens the new thread when the user was on the old one.

## Google's agents on a personal plan

Gemini CLI and Antigravity signed in with a Google account (Antigravity always; Gemini CLI unless every settings file that says how it signs in says `gemini-api-key` or `vertex-ai`) run only in threads the user drives (`trek_core::google`, docs/google-agents.md). These are refused with one line that says why, suggests the Gemini API key path or another agent, and links the doc:

- `delegate_task`, `start_thread`, `handoff` and `send_to_thread` aimed at one;
- `/consult` naming one (the Consult menu and the arena leave it out);
- a plugin's `threads:send`.
- a Trek bot on one: it isn't offered as a bot's agent, making or changing a bot to use it is refused, and a bot that would fall back to it as the default agent doesn't start its conversation and says why.

`list_models` lists it under `not_offered`. Its own thread gets no sub-agent tools (`consult_unavailable` says why), is never resumed by a schedule (Resume at reset, On usage limit › Resume, the wrap-up message) and is offered, not resumed, after a quit or crash. The model menu's panel (`google-note`) and its Settings › Agents row (`google-note-<key>`) carry the line "Personal Google plans: use these yourself, in a thread. …". On an API key none of this applies.

An isolated run has no Google agent signed in, and a check must never sign in to Google. `crates/trek-app/tests/google_agents.rs` drives each path with Antigravity and Gemini CLI marked signed in: one on a personal plan, one on an API key. If `agy` happens to be installed and signed in on the machine, the note shows live:

```sh
./.agents/skills/verify-trek/scripts/trek-dev route settings:agents
./.agents/skills/verify-trek/scripts/trek-dev count 'google-note-*' 1+
```
