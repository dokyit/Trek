# Consulting, delegation, started threads and handoffs

## What it does

One agent can delegate a scoped task to another through Trek’s MCP server. The composer’s Consult flow asks one or more models to advise or discuss toward agreement, then optionally implement. Child-agent status and answers appear inline and on their parent thread. A sub-agent's approval, question or plan shows on its parent's thread where the parent's own would (above the composer), under "Sub-agent “<title>” is asking" with **Open it**, and is answered there; the Inbox row "Sub-agent needs you" opens the parent (`ThreadView::live_footer`, `Workspace::sub_agent_asking`; element ids `sub-agent-asking`, `sub-agent-asking-open`, and the card's own `allow`/`deny`; test `a_sub_agent_s_request_is_answered_from_its_parent`).

An agent can also start a thread of the user's own (`start_thread`): a real top-level thread in the sidebar, in the same project, another project Trek knows, or a new git worktree, on any agent/model (default: the caller's). It runs with the caller's access level at most (plan mode carries over). The caller follows it with `list_threads`, `thread_status`, `read_thread` (optionally waiting) and steers it with `send_to_thread`, which never reaches imported threads and never answers an approval the user owes. Its message joins a running turn (an agent over ACP gets it once the turn ends); `when` `after_turn` makes it wait for the end, `stop_first` stops the turn and then sends it. The result says which happened (`delivery`, `note`), and `thread_status` how many messages wait (`messages_waiting`). One that waits is a row above that thread's prompt (threads-and-composer.md, "Queue"); the rules are written down in `workspace/follow_ups.rs`. When a started thread finishes and the user isn't looking at it, a toast says "Thread completed · <title>" with an **Open thread** button. With `notify` (default true) the caller's agent is also woken, as by a sub-agent's report, when the thread finishes, fails or needs the user's approval, and again after each `send_to_thread`; not when the user stopped it, not when a `read_thread` wait already got the answer, never for a handoff's thread, and at most sixteen such wake-ups per user message.

The same tools reach the user's other threads as far as "Access to other threads" allows (Settings › Permissions, `other-threads`): **Off** (the default), **Same project** or **All projects**. Off, `scope` and `archived` are refused, and transcripts are read in the caller's project only. `list_threads` with `scope` `project` or `all` lists the ones the sidebar has, latest first, and with `archived` the archived ones instead; bots' threads, and Muse's until the user lets them have more, are neither listed nor reached, and a design's aren't listed; `transcript_search` and `transcript_read` take any listed id, and `transcript_read` without `start` gives the end. What looks like a secret is taken out of another thread's transcript and of the answer `read_thread` gives, whatever the setting, never out of the caller's own. `send_to_thread` to a thread the caller didn't start is refused where that thread has more access than one the caller could start there (its own level at most, and in another project Supervised unless the caller has Full access), or doesn't plan while the caller does, or lacks rules the caller has from another computer; from or to a sub-agent, a side chat, an editor chat or a design's thread; from a thread Muse had a say in; with `stop_first`; to a thread the user stopped, until they write there; and after sixteen since the user's last message in the caller's thread, counted across a restart. The message says which thread it comes from ("[Trek: a message from the agent in the thread “<title>” (thread <id>)…]"), and the caller is woken once the turn that takes it finishes or fails, whoever else waits for that thread; not when the user stopped it. One that waits (for the turn's end, a limit's reset, the connection, a restart) is looked at again as it's about to go: where its sender may no longer write there, it stays a row the user sends (`queue-send`) or removes, and the rest of the queue goes on without it. In the chat it's drawn as its words under "From <title>" (`message-from#<ix>`), as the row in the queue is, and the paired iPhone says the same.

### On another computer

`start_thread` with `machine` (a paired machine's name or id, machines.md) starts the thread on that computer instead, in a project it knows: `project` is named as that machine lists it (or one of this computer's projects, by its copy there); without one, the machine's copy of the caller's project (refused, with the machine's projects, when it has none; a caller in no project gets a thread in no project there). The same caps count threads on both computers, and starts not answered yet. The same rules hold: the caller's access level at most (Supervised in another of the machine's projects than the copy of its own, unless the caller has Full access; Auto where the machine keeps Full access locked, said in the result's `note`), plan mode carries over, and `worktree: true` makes the worktree on that machine (refused when its project there isn't a git repository). Same-named projects aren't taken for the same one: only a copy Trek made there ("Add to another machine…") keeps the caller's level, any other runs Supervised (said in `note`). This computer's permission rules that ask or refuse go with the start and hold there too, for the thread and whatever it starts; what agents here were given in secret is taken out of the prompt, title and messages. The thread shows in the sidebar under the machine's name, its first message under a "Started by “<the caller's title>” on <this computer>" row, and every approval, question or plan it raises is the user's to answer, on either computer. Refused, with nothing started, when the machine is offline ("<name> is offline, so nothing was started there…"), too old ("Update Trek on <name>: it needs Trek 0.4.84 or later to start threads for agents here. Nothing was started."), doesn't know the project, or hasn't let agents in: the user there turns on "Agents may start threads here" (Settings › Phone & Machines, off by default) and keeps Sub-agent tools on (Settings › Tools).

`list_threads` lists those threads with `machine` and `machine_online`, its `projects` include each online machine's projects with `machine` (and `git`), and `machines` lists every paired computer: `online`, and `starts_threads` (online and new enough). `thread_status`, `read_thread` (with `wait`) and `send_to_thread` work on them through the routes the thread view uses: the machine's thread rows and its transcript, followed quietly (the machine isn't told the user saw it). While the machine is offline they answer with the thread as last heard of (`machine_online: false`, and a note that it may be working still); a `read_thread` wait in progress ends with that when the machine goes. `send_to_thread` goes through the machine's own `agent_send`, which never answers a card the user owes: refused while one is up (on either side) and while the machine is offline or too old, with nothing sent. With `notify` the caller is woken when such a thread finishes, fails or needs the user, as for one here (`workspace/lineage/on_machines.rs`, `from_machines.rs`). A turn cut off there because Trek closed reads `interrupted` (its wake-up says so, never "finished"); one the user stopped there reads `interrupted` and wakes nobody, as a stop here doesn't. A thread one of them hands off to there is followed in its place, and if the machine is unpaired the caller is told the thread can't be followed any more.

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
# On another computer paired with Trek (pair the isolated app with itself and turn on
# "Agents may start threads here" first, machines.md), then how it stands:
./.agents/skills/verify-trek/scripts/trek-dev send "mock:start-machine-thread mock:long 20s"
./.agents/skills/verify-trek/scripts/trek-dev send "mock:thread-status"
./.agents/skills/verify-trek/scripts/trek-dev send "mock:start-machine-thread-wait mock:long 2s"
# A message to the thread it started last: into its turn, after it, or in its place:
./.agents/skills/verify-trek/scripts/trek-dev send "mock:start-thread mock:long 60s"
./.agents/skills/verify-trek/scripts/trek-dev send "mock:tell after_turn Skip the docs for now."
./.agents/skills/verify-trek/scripts/trek-dev control click "lineage*"
./.agents/skills/verify-trek/scripts/trek-dev control hover "queue-row#0"
```

With the agent's own sub-agents at work and no turn running (`trek-dev send "send subagents 30s"`), the composer's Stop opens **Stop which?** (`stop-one#<ix>`, `stop-all`); in a turn it ends the turn and they work on. A sub-agent's row stops it while it works (`subagent-stop#<ix>`: Trek's own, and the agent's own where its agent lets Trek), and one of the agent's own whose agent takes a message mid-run (Codex, the mock) has a message button (`subagent-message#<ix>`) that opens a field under the row (`subagent-message-field#<ix>`). Every sub-agent the sidebar counts has its row while the turn runs: Trek's own after its `delegate_task` call, or within `ROW_WAIT` when no such call shows in the transcript (a sub-agent of the agent's own made it, or the agent names the tool its own way) (`LiveThread::place_task_rows`). `mock:task 8s` is one of the agent's own in the foreground that reports its prompt, calls, their output and what it said (`AgentEvent::TaskLog`), answers a message and stops at its next step; `mock:agents` sends two into the background.

```sh
./.agents/skills/verify-trek/scripts/trek-dev send "mock:task 8s"
./.agents/skills/verify-trek/scripts/trek-dev screenshot sub-agents
```

The mock path exercises child-thread presentation without launching another vendor process. Full multi-agent selection is covered by headless UI tests rather than the shots command protocol. `mock:start-thread` leaves the started thread working in the background; the completion toast appears only while another thread is on screen (send from the starter and stay there).

## The team on one job

A job is the thread the user wrote in (its lead) and every thread and sub-agent given work on it, however deep, here and on other computers. It begins as the lead's first worker starts, and a new one once the user has written there again and nobody is at work. Who is on it is kept (`team_members`): a thread of an earlier job is on this one only once it's given work here, and one the user goes on with alone after its job is over leaves it. Two places show it, with one component (`TeamPanel`):

- **Closed**, at the end of the bar above the lead's composer (`team-glance`): the agents' logos, squares and one total. It stays while anyone works for the lead, also once the lead's own turn is over.
- **Open**, in that bar's place over the composer on a click on it (`sub-agents-list-card`; "· 2 sub-agents" opens it too, for an agent's own sub-agents), or as the **Team** tool in the side panel (the + menu, or the hub's "Team" row). On top is the lead, with the job's time and cost (each thread once; "on this computer" where others worked on another, and then no time once it's over), how much is done (`team-count`), **Stop all** (`team-stop`), which stops everyone on this job as each thread's own Stop would, and after which nobody on it wakes by itself: no answer from a thread off the job, no limit that lifts, here or on another computer (one started there within 30 s is stopped as it comes, and so is one asked for before the stop that only then starts), nor after a restart of Trek, until somebody writes to it, and over the composer the button that folds it back (`team-fold`). The hiker and its trail rest meanwhile. Over the composer the rows scroll (`team-rows`) under the lead, which stays. A row (`team-row#<ix>`) opens its thread; in the side panel the tool stays on the same job, and what was posted on the board is under it (`team-board`) while the board is on; turned off, what was posted is kept and not shown.

One row has the eye, on a tint: whoever needs the user, with what it asks (`team-asks`) and **Answer** (`team-answer`, the one ember button, which opens it where it's answered); with nobody waiting, whoever was told something last, with those words (`team-said`). Where it's a question for one that has finished, was stopped or failed, a line above it says so (`team-unanswered#<ix>`: "Decoder has finished"), until that one is at work again. Every other worker at work has its name and what it does now, with the icon of its step; one that's done has its name in grey and the first line of its answer beside it. Two at the same files are named once, in place of what the first one does (`team-shared`). Who needs the user comes first, then those at work in the order they started, then those that are done.

It folds by number. Up to six workers have two lines each, and a square is a step. With more, a square is an agent (none past sixty), a worker is one line (its tooltip has all of it, and for how long), and those that are done fold into one line (`team-folded`). A square's colour is how an agent stands, as anywhere in Trek: ink for done, blue for working, ember for needs you, a red ring for failed. Steps come from an agent's own to-do list, or from the step it says it's on in `team_post` ("2 of 5"); an agent with neither has no squares, and the total then counts agents.

The cost counts each thread on this computer once, those archived since too, from when the job began, and only for the time it was on the job (one that left and came back has both times); with workers on other computers it says "on this computer", as what they used isn't known here.

The hub says it once: with threads on the job its **Team** row stands for everyone on it, and the threads this one started and its sub-agents aren't listed again under it; where a thread came from stays under Lineage. A job of sub-agents alone has the **Sub-agents** row. A thread the user stopped says "Stopped" in the hub, in the starter's transcript and here, never "Finished".

Settings › Tools › **Team board** (off unless turned on; for sessions that begin after) gives agents `team_post` and `team_read` (`crates/trek-ipc/src/team.rs`): what each is doing, the files it's about to change, what it found, what it needs. The answer to a claim says who else changes those files. A post is put into the running turn of the agents it matters to, during a step of it (one it's addressed to, or whoever changes the same files, within seconds; what's found or asked for everyone gathers for 30 s), and into no other: it never starts a turn, answers a request or goes past a stop, and only where the writer might send that thread a message: one it started, or others as Settings › Permissions › **Access to other threads** has it (off: none), never where it has less access, plans while the other doesn't, or has another computer's rules the other lacks. Otherwise the post waits on the board, and its writer is told so and why in a few words (`Kept`: their agent takes no messages while it works, is on another computer, has had as many posts as it's handed, waits on the user). One that waits on the user is handed what came meanwhile once the user has answered. An agent that asked one which then finishes, is stopped or fails is told once, by the same route and under the same rules, that nobody will answer; if it isn't at work, nothing starts it. Caps: 600 characters, 20 files (1,000 characters of paths), 40 posts and 40 interruptions per agent per job, and the board keeps the last 300 posts (what its agent has posted anew since goes first). It's read from the store once someone looks at it. A row says what its agent posted only until it takes a step, and not in its next turn or with the board off; a question on it goes once whoever was asked (anyone, if nobody was named) posts what it found. Keys are taken out, of names and steps in `team_read` too, and threads Muse had a say in stay off the board. Agents on other computers show in the tool, and aren't on the board.

With the switch on, a team at work on its board (`mock:scene` plays a file; each worker's prompt may be a scene of its own; steps `post <kind> | <text> | <files> | <for whom> | 2 of 5`, `todo 1 | <step> | <step>` and `team`):

```sh
./.agents/skills/verify-trek/scripts/trek-dev send "mock:start-thread mock:long 60s"
./.agents/skills/verify-trek/scripts/trek-dev control tools team
./.agents/skills/verify-trek/scripts/trek-dev screenshot team
./.agents/skills/verify-trek/scripts/trek-dev control click team-stop
```

Code: `crates/trek-app/src/workspace/team.rs` (who is on a job) and `panels/team.rs`, `crates/trek-core/src/team.rs` (steps) and `store/team.rs`; the board in `team/board.rs` of both crates (who may be told; what a post may say, whom it reaches, the caps) and `store/team_posts.rs`. Finding a thread without going through them all: `workspace/find.rs`. What a job took: `workspace/team/took.rs`. Tests: `crates/trek-app/tests/team.rs`, `tests/team/*.rs` and, for other computers, `tests/machines/team.rs`.

## Code

`crates/trek-app/src/composer.rs`, `thread_view.rs` (`Row::SubAgent`, `Row::Lineage`), `workspace/orchestrate.rs`, `workspace/lineage.rs` (and `lineage/on_machines.rs`, `lineage/from_machines.rs` for threads on other computers), `crates/trek-ipc-ui/src/lib.rs`; tool schemas in `crates/trek-ipc/src/lib.rs`, served by `crates/trek-mcp/src/orchestrate.rs`; links and caps in `crates/trek-core/src/lineage.rs` (thread columns `started_by`, `continued_from` in `store.rs`); phone mapping in `remote.rs` (`item_body`); mock scripts in `crates/trek-agents/src/mock.rs`. Tests: `crates/trek-app/tests/orchestrate.rs`, `tests/lineage.rs`, `tests/agent_messages.rs`, `tests/machines.rs` (`agent_threads_*`).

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
./.agents/skills/verify-trek/scripts/trek-dev open settings:agents
./.agents/skills/verify-trek/scripts/trek-dev control count 'google-note-*' 1+
```
