# Machines (threads on another computer)

## What it does

Pairs Trek with another computer running Trek ("machine B") the way a phone pairs, then starts and follows threads there from this one. The composer's **On this Mac ▾** chip picks, per project, where a new thread runs; **Add to another machine…** clones the project there (SSH or HTTPS), copies the files git ignores that are ticked (an `.env`), and starts the draft's thread. B is in the sidebar's Devices from the moment it's paired, with no threads yet too. Its threads show there under its name and open in the normal thread view: follow-ups (with the files and pictures attached here, sent to B first), Stop, approval/question/plan cards and model or effort changes go to B. Nothing of B's threads is written to this Mac's store; `machines.json` in the data folder keeps the pairing (token, pinned certificate, routes, last seen, which projects were cloned where).

## Reach it as a user

Settings → **Phone & Machines**. On B: turn on "Let your phone connect", choose **Show pairing code**, copy the link under **Pair another machine**. On A: **Machines → Add a machine…**, paste the link (or type address, code and the whole fingerprint), **Pair**. Then in a project's new thread, **On this Mac ▾** → B (or **Add to another machine…**), type, send.

## Reach it with the CLI (the isolated app as its own machine B)

The isolated app can pair with itself: its phone server is B, and the same window is A. Its seeded settings put the phone server on port 7431, clear of the user's own Trek on 7420.

```sh
T=./.agents/skills/verify-trek/scripts/trek-dev
$T start
$T project .                                   # a git project with an origin, for cloning
$T open settings:phone
$T control click mobile-on                     # B: the phone server (wait a moment for it to listen)
$T control pair                                # B: a pairing code; its link is written to <runtime_dir>/shot/pair.txt
LINK="$(cat "$($T status | python3 -c 'import json,sys; print(json.load(sys.stdin)["runtime_dir"])')/shot/pair.txt")"
$T control scroll settings-content 3000
$T control click machine-add                   # A: "Add a machine…" (the link field has the keys)
$T control type "$LINK"
$T control click pair-submit
$T control elements                            # machine-row-<host id>, machine-dot-<host id>, machine-forget-<host id>
$T screenshot machines-settings
$T project .
$T control click machine-chip                  # "On this Mac ▾"
$T control click machine-pick-<host id>        # or machine-pick-here, machine-add-to
$T control type "Show a short streamed answer" # the composer's (not `send`, which always runs here)
$T control key enter                           # starts on B; the thread opens here under B's name
$T control elements                            # machine-head-<host id>, live-line-machine:<host id>:<thread id>, env-machine
$T screenshot machines-thread
```

(`status` prints `runtime_dir`; reading `shot/pair.txt` under it by hand works as well.) The pairing sheet's ids: `pair-sheet`, `pair-mode#0` (link) / `pair-mode#1` (typed), `pair-link-input`, `pair-host-input`, `pair-code-input`, `pair-fp-input`, `pair-submit`, `pair-cancel`, `pair-busy`, `pair-error`. Settings shows this Mac's own link as `pair-link` with `pair-link-copy`.

**Add to another machine…** (`machine-add-to` in the chip's menu) opens `clone-sheet`: `clone-source`, `clone-url` (or `clone-no-origin`), `clone-scheme#0` SSH / `clone-scheme#1` HTTPS, `clone-target#<n>`, `clone-folder-input`, `clone-files` with `clone-file#<n>` (click to tick), `clone-progress`, `clone-error`, `clone-cancel`, `clone-submit`. Cloning to the isolated app itself really runs `git clone` into the folder shown (default `<home>/<repo>`, the isolated home): pick a throwaway folder, and it needs an origin the machine can fetch (an SSH origin needs a key; HTTPS works for public repos).

### A computer that Windows pauses while it sleeps

`power standby-battery` makes this app one (`power standby`: plugged in; `mains` and `battery`: one with ordinary sleep), `pair-self sleep` lets it say it's going to sleep and stop answering, `pair-self wake` brings it back:

```sh
$T control power standby-battery
$T control pair-self
$T control wait 3000
$T control pair-self sleep                     # its row and its threads: "Went to sleep at …  Press a key on it to go on."
$T control pair-self wake                      # reachable again only once it has held for 8 s and answered
$T control pair-self leave
```

**Stay reachable while plugged in** is `mobile-stay-reachable` in Settings › Phone & Machines, shown while "Let your phone connect" is on. The log says `stay reachable: true` as it takes hold and `false` as it lets go.

### Files and pictures to a thread on B

What's attached here (the + menu, a drop, a paste, a screenshot or photo, and files of this computer typed as `@/path` or `@~/path`) goes to B ahead of the message, in a new thread's first message and in a follow-up alike (B on Trek 0.4.61 or later, feature `machine_files`). Send leaves the draft as it is while they go: each tile or thumbnail fills along its foot (`attachment-sending#<n>`, `attachment-file-sending#<n>`), `machine-upload` under the strip says "Sending 2 files to <B> · 1.2 MB of 2.6 MB", and `machine-upload-cancel` stops them (so do taking a file off and moving to another thread). Once all are in, the message goes: B's copy of each file mentioned in place of this computer's path, each picture attached there as an image. B keeps them in its data folder's `uploads/` as `<this computer's name> <date> at <time> <name>`, at most 2 GB a file. Here the transcript shows this computer's own files again (the file chip, a video that plays, the picture).

A folder goes as one zip of its files (0.4.68: what git ignores and `.git` stay behind; "Packing a folder to send to <B>…" while it's made), named `<folder> folder.zip`. What in it can't be read is left out and said in a toast ("2 files or folders in assets couldn't be read and were left out."); a folder with nothing readable isn't sent.

What can't go says why in a toast and leaves the draft: B on an older Trek ("<B> needs Trek 0.4.61 or later to receive files…"; pictures alone still go to it inline, as before), a file or folder over 2 GB, a folder with nothing to send, a file gone, B offline, or what B refused (no room, say) as "Couldn't send <file> to <B>: …".

With the isolated app as its own machine B, in one go:

```sh
$T start
$T open no-project                              # a new thread in no project
$T control pair-self                           # pairs with its own phone server (wait for it)
$T control wait 3000
$T control machine-draft                       # the draft starts on B (`machine-draft off`: here)
$T control attach "$PWD/README.md|$PWD/docs/screenshot.png"   # a file and a picture, as a drop
$T control type "What do these say?"
$T control key enter
$T control wait 3000
$T control elements                            # machine-head-<host>, user-file#<n> under the message
$T control file "uploads/*README.md"           # B's copy, in the data folder's uploads/
$T control pair-self leave                     # forget B, revoke the pairing, archive what it started
```

While the app is paired with itself, Devices lists it as a machine with every thread of the app's own (they're all B's too), which pushes a phone's row down: `pair-self leave` puts it back as it was. A project with no threads yet isn't one B lists, so a new thread in it can't start there ("<project> isn't on <B> yet…", said before anything is sent); `$T open no-project` starts one in no project instead.

### Sub-agents and background work of a thread on B

A thread on B shows what it has out beyond its turn as the same thread does at home (Trek 0.4.64; until then only the sidebar's badge did): a row per sub-agent in the turn that started it (`subagent#<n>`, its label, status line and steps, running/done/failed, its clock; opened, its latest calls), with Stop (`subagent-stop#<n>`) and, where its agent takes one, a message (`subagent-message#<n>`), both going to B; Trek's own (`delegate_task`) opens its thread on B (`subagent-open#<n>`; the thread comes as B's `unlisted` row and is never in the sidebar's list), whose own sub-agents show the same way. The working bar says "Waiting on 2 sub-agents" (`waiting-on`, its list `sub-agents-at-work`), the hub has "Sub-agents · 2" (`hub-subagents`), and the strip above the composer lists B's background commands (`background-strip`, `bg-task#<n>`; output read from B, Stop goes to B; no "Full output", B's file can't open here). The sidebar's badge, the working bar and the rows read one list, so they agree.

```sh
$T open no-project
$T control pair-self
$T control wait 3000
$T control machine-draft
$T control type "Scout the code with subagents 240s"   # the mock's two background scouts (`mock:delegate subagents 60s` for Trek's own with its own)
$T control key enter
$T control wait 4000
$T control elements                                     # subagent#2, subagent#3, waiting-on, hub-subagents
$T control click "subagent#2"                           # after the first step (a third of the time): its calls
$T screenshot machine-sub-agents
$T control pair-self leave
```

A B before 0.4.64 sends no `activity` (an opened row lists no calls) and no `continued` (no onward arrow for a sub-agent woken again); a B before `sub_agent_view` sends no links (rows read from the call alone, no Stop for the agent's own).

### Everything else from here (0.4.68)

What a thread of this computer offers, a thread on B offers too, with B doing the work: the
message's **Edit and send again** (`edit-user#<n>`), **Rewind to here** (`rewind-user#<n>`, its
confirmation `confirm-card` listing the files B would put back, `restore-files`), **Fork**
(`fork-user#<n>`, `fork-turn#<n>`), the turn footer's Undo and Retry, the thread menu's
**Snooze**, **Wake now** and **Delete…** (B words the confirmation), and a **secret** B's agent
asks for (its card here, `secret-value`; B on Trek 0.4.68 or later, feature `secret_answer`).
A **folder** attached here goes as one zip (`<folder> folder.zip` in B's `uploads/`). A long
thread reads its start from B in pages after it opens. The model menu lists B's agents and
models, and the access menu shows B's own Full access lock ("Locked on <B>…"). B's threads that
start waiting on you, finish unread or fail raise this computer's banner and sound.

Until 0.4.67 each of the first seven said "Do that in Trek on <B>", a folder said "Folders can't
go to <B> yet", and a secret was a notice ("Needs GITHUB_TOKEN. Enter it on <B>.").

```sh
$T open no-project
$T control pair-self
$T control wait 3000
$T control machine-draft
$T control type "hello there"
$T control key enter
$T control wait 4000
$T control hover "user-msg#0" // click "rewind-user#0"   # one batch (`//`): the message's actions show only while the pointer is over it. confirm-card: what B says it would put back
$T control click "confirm-go"                  # B rewinds; "hello there" is back in the composer
$T control key enter                            # sent again
$T control wait 4000
$T control secret-demo                          # B's agent asks for GITHUB_TOKEN (pair-self: B is this app)
$T control wait 1500
$T control click secret-value                   # the card here (secret-value, secret-save, secret-decline)
$T control type not-a-real-secret
$T control click secret-save                    # it goes to B, which saves it for the thread
$T control attach "$PWD/docs"                   # a folder, as a drop
$T control type "what's in here?"
$T control key enter                            # "Packing a folder to send to <B>…", then it goes
$T control wait 5000
$T control file "uploads/*docs folder.zip"      # B's copy
$T control pair-self leave
```

With the app paired with itself the same thread is in the sidebar twice (its own, and as B's
under Devices), and each of B's alerts comes twice (this app is both computers).

**Show more** on a long message of yours (`user-more#<n>`, the text `user-text#<n>`): closed, ten
lines, every one wrapped; open, the whole message, wrapped. `type` a paragraph, `key shift-enter`,
another, six times, `key enter`, then `click "user-more#0"`. (0.4.67: "Show less" over the same cut
text, the paragraphs past the tenth line each one line running off the bubble; local threads too.)

### Threads an agent starts there (0.4.84)

An agent here starts a thread on B with `start_thread` and `machine` (B's name or id), and follows it as one it starts here: `list_threads` (its `machines`, each online one's `projects`), `thread_status`, `read_thread` with `wait`, `send_to_thread` (consulting-and-delegation.md, "On another computer"). The thread is in the sidebar under B's name, its first message under a "Started by “<the agent's thread>” on <this computer>" row; its approvals are the user's, here or on B, and this computer's Ask and Deny rules hold there too. B starts and messages it through routes of its own (`agent_thread`, `agent_send`, feature `agent_threads`), only once the user on B has turned on "Agents may start threads here" (Settings › Phone & Machines, under "Machines paired with …"; off by default, refused saying so); a B on an older Trek is named ("Update Trek on <B>: it needs Trek 0.4.84 or later…") and nothing is started; an offline B, or one without a copy of the project, likewise. Which threads an agent started there is kept in `machines.json` (`started`, by B's thread id); B's transcript is followed quietly, so B isn't told the user saw it until they open it here.

```sh
$T start
$T project .
$T control pair-self                           # B is this app: its projects are B's too
$T control wait 3000
$T open settings:phone                         # "Machines paired with …": the switch below it
$T control click agent-threads-here            # Agents may start threads here: on
$T screenshot agent-threads-switch
$T project .
$T send "mock:start-machine-thread mock:long 20s"   # list_threads, then start_thread with machine
$T control wait 4000
$T control elements                            # machine-head-<host>, live-line-machine:<host>:<thread id>
$T screenshot machine-agent-thread
$T send "mock:thread-status"                   # “Speed up the slow tests” on <B> is working: …
$T send "mock:tell after_turn Skip the docs for now."   # agent_send; the result's note says it waits
$T send "mock:start-machine-thread-wait mock:long 2s"   # read_thread with wait: its answer comes back
$T control pair-self leave
```

### Waking a computer that's asleep

A paired computer that doesn't answer and could be woken shows **Wake** (Wake-on-LAN): beside Forget in Settings (`machine-wake-<host>`; "Waking…" while it's tried, for 90 seconds) and beside its offline note in the sidebar (`machine-side-wake-<host>`). A message to it stays in the composer under a line, `machine-wake`: "<B> isn't answering. Wake it and send?", with `machine-wake-go` and `machine-wake-cancel`; once B is awake the message goes by itself, unless the draft changed. The note says "Went to sleep at 3:19 PM" only when B's last word was that it was going to sleep, else "Offline since…". Not woken in time, it says so, with what to turn on there. While B is connected and says it's set not to be woken, its row in Settings says what to turn on. Wake shows only when this computer is on B's network, or another connected one is and has met B there; the packet is sent by whichever is. A computer that Windows pauses as it sleeps (`power standby`, above) has no Wake anywhere: its line says to press a key on it.

`pair-self sleep` has the machine `pair-self` made say it's going to sleep and stop answering, `pair-self wake` has it answer again (its phone server starts: nothing really slept), `pair-self wont-wake` has it say it's set not to be woken. Set the theme before `sleep`: any saved setting starts the phone server again. On a Mac shared with other agents, another isolated Trek may listen on 7431 too, and the sleeping one then answers with the wrong certificate ("Not connecting").

```sh
$T open no-project
$T control pair-self
$T control wait 3000
$T control machine-draft
$T control pair-self wont-wake
$T open settings:phone                         # "Connected now · …. On <B>, turn on Wake for network access…"
$T open no-project
$T control pair-self sleep
$T control wait 7000                           # Wake is offered 5 seconds after it stops answering
$T control type "Show a short streamed answer"
$T control key enter                           # nothing goes: machine-wake asks
$T control click machine-wake-go               # "Waking <B>…"; the packet really goes out, for this computer's own adapter
$T control pair-self wake
$T control wait 10000                          # dialled every 8 seconds: B answers and the message goes
$T control elements                            # machine-head-<host>, user-msg#0; no machine-wake
$T control pair-self leave
```

The packet is 102 bytes to UDP port 9 (six 0xFF, then the hardware address 16 times); a listener on that port on any computer of the network sees it.

### Continuing a thread on another computer

A thread's menu has "Continue on <B>…" (`thread-to-machine-<host>`) for each paired computer. It opens a sheet, `carry-sheet`: what goes along (`carry-goes`: the conversation, the branch, changed files, and commits no remote has with files in them that hold keys), what stays (`carry-stays`), the access level there (`carry-access`, and why if it's lower), "<Agent> stops here and goes on there." while a turn runs (`carry-stops`), the message it starts with there (`carry-message`: what was queued, else "Carry on where you left off."), and `carry-go`. What's wrong shows as `carry-error`; without the project on B, the button is "Add it to <B>…" (`carry-add-project`). A B with an older Trek gets the conversation alone, with no sheet.

From the click on, the composer gives way to `carry-bar` (`carry-title`, `carry-detail`): "Getting it ready…", "Sending it… 40%" with Cancel (`carry-call-off`, also while it's "Bringing it back…"), then "On <B>" with `carry-open` and `carry-bring-back`. Out of reach, gone there, or a minute after asking <B> to start it, it offers "Go on here without it" (`carry-take-back`, which asks first). On B a thread on its way back says so, with "Keep it here" (`carry-keep`), then "Back on <A>". When A went on without it, B's thread says "<A> goes on without it", with "Go on here too" (`carry-keep`). B's thread has the row "Continued from “…” on <A>"; A's has "Continued on <B>" and, once back, "Worked on <B>" with the conversation there. Brought back, the thread's folder has B's commits and uncommitted files; if that folder changed meanwhile, the thread is in a new worktree and the folder is as it was.

With `pair-self` this app is both computers, so both threads are in one sidebar. Use a project that is a git repository.

```sh
$T control pair-self
$T control wait 3000
$T send "mock:write notes.txt"                 # something uncommitted
$T control click thread-menu
$T control click "thread-to-machine-*"         # the sheet
$T control click carry-go
$T control wait 4000
$T control elements                            # carry-bar, carry-open, carry-bring-back
$T control click carry-bring-back
```

### A bot's schedule on another computer

In a Trek bot's settings, under **Schedule**, once a computer is paired: **Runs on** (`bot-runs-on`) lists this computer and the paired ones, each that can't with why. A bot that only runs here says why instead (`bot-runs-on-stays`). Picking one asks first what goes along ("Run it on <B>?"). Then `bot-runs-on-note` says how it stands: waiting for a yes there, moving, "Next run … If <B> is off, it waits and runs there later.", a run that waits, coming back, or not there any more. Setup is fixed meanwhile (`bot-fixed`). While B can't be reached, or hasn't answered for a minute, `bot-runs-on-without` runs it here after a warning. Runs on B show in the bot's chat as "On <B>" with a card that opens the thread.

Bringing it back, or removing the bot on either side of the pairing, starts no new run on B and lets the one under way end there; it stays in the chat on A, and what the bot learned on B comes into its **Memory** on A. A pause holds through every step; one made on B is lifted only there ("Paused on <B>. Resume it there.").

B asks its person once for each computer (again for a bot with more access than was agreed to, and after they remove one of its bots there), naming the agent and the access level, in its main window when that's in front and nothing else is open: "Run schedules from <A> here?", **Allow** (`schedules-allow`) or **Not now** (`schedules-not-now`); Enter does nothing, and neither does a click in the first 0.4 s, as it comes up by itself. The isolated app is never in front, so `$T control bots "away ask"` brings it up there. B's bot for it says "From <A>".

Tests: `crates/trek-app/tests/machines/schedules.rs`, `crates/trek-core/src/bots/away/tests.rs`.

## Code

`crates/trek-app/src/machines.rs` (registry, `machines.json`, the client per machine, mapping B's rows and items to `Thread`/`Item`/`PendingPermission`, the actions), `machines/clone.rs` (origin URL, ignored files, uploads), `machines/files.rs` (what goes with a message, why it can't, the message shaped for B, B's copies shown as the files here), `machines/sheets.rs` (Add a machine…, Add to another machine…), `machines/turns.rs` (rewind, undo, retry, edit, fork, snooze, delete: `turn_action`, `turn_preview`, `thread_action`), `machines/earlier.rs` (the start of a long thread, in pages), `machines/wake.rs` (Wake, waiting for B, introducing the machines to each other; `remote/wake.rs` is B's and the helper's side, `wake.rs` the system's adapters and settings), `composer/machine_wake.rs` (the message that waits), `workspace/carry.rs` with `machines/carry_sheet.rs` and `composer/carry_bar.rs` (a thread carried to B and back; `workspace/carry/here.rs` is B's side, `trek-core/src/carry.rs` the git half; tests `tests/machines/carrying.rs`), `machines/prefs.rs` (B's agents, models and Full access lock for the composer), `machines/sub_agents.rs` (steering B's sub-agents and background commands; the rows are `SubAgentRow::of_machine` in `thread_view.rs`, the list `Workspace::machine_sub_agents` in `workspace/sub_agents.rs`), `composer/machine_chip.rs`, `composer/machine_upload.rs` (the attachments on their way, progress, Cancel), the Machines group in `settings_view/mobile.rs`, the machine groups in `sidebar.rs`, the `machines::is_remote` guards in `workspace.rs`. Client: `crates/trek-remote/src/client.rs` (`Client::upload_file`); host side: `remote.rs`, `remote/machines.rs`, `remote/uploads.rs`. Design: `docs/MULTI-MACHINE.md`; wire: `docs/MOBILE.md` (`uploads`, `machine_files`). Tests: `crates/trek-app/tests/machines.rs` (`cargo test -p trek-app --test machines`), `machines/files.rs`'s own, `crates/trek-remote/tests/client.rs` (`a_file_goes_up_in_pieces_and_comes_out_whole`), `crates/trek-app/tests/remote.rs` (`another_machines_files_…`); B's sub-agents and background work: `tests/machines.rs` (`a_thread_on_another_machine_shows_its_agents_sub_agents_at_work_as_it_does_at_home`, `trek_s_own_sub_agent_on_another_machine_opens_here_with_its_own_and_stops_from_here`, `background_work_of_a_thread_on_another_machine_shows_reads_and_stops_from_here`) and `crates/trek-remote/tests/protocol.rs` (`a_sub_agent_link_carries_its_steps_and_where_it_went_and_older_links_still_read`).

## Verify

Pairing needs the code B shows (one use, minutes); the token never appears in logs or the UI; `machines.json` is readable by its owner only. The dot is green while B answers and the row says when it was last seen when it doesn't. A thread started on B runs there (B's own sidebar has it) and streams here; while it works, its row here, under B's name in Devices (`machine-head-<host>`, its count `machine-count-<host>` on the same right-hand column as a project's), has the turn clock (`live-line-working-<id>`), the pill of its sub-agents (`live-line-kids-<id>`, `live-line-kids-count-<id>`, named on the card beside the row, `workers-card`) and, its turn over with them still out, `live-line-waiting-<id>`; the card ends with its provider and model; what waits on the user there is in the Inbox ("<project> on <machine>"); Stop, Allow/Deny, plan approval and effort changes take effect on B once. Forgetting B removes its row, its threads here and its entry in `machines.json`, and the project's chip goes back to this Mac. Nothing under `machine:` ids is in this Mac's database. A file attached here reaches B byte for byte under B's `uploads/` (never elsewhere there: its name is made safe and nothing is written over), B's agent is given B's path, and the message here still shows this computer's file.
