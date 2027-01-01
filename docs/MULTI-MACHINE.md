# Running a thread on another machine

Trek on one Mac can start a thread on another of your machines running Trek, follow it live, send
follow-ups and answer approvals, the way the phone does today. The first time a repo is needed on the
other machine, Trek clones it there and copies the files git ignores (an `.env`), in one dialog.

Written 2026-10-20 from a read of what Trek already has.

## What exists

The phone link (`crates/trek-remote`) is a WebSocket over TLS on port 7420 with a self-signed
certificate the client pins by SHA-256 fingerprint, single-use 8-character pairing codes, a per-device
token whose hash lives in `devices.json`, pings both ways, and a JSON protocol (`protocol.rs`) that
lists threads, subscribes to transcripts, sends, interrupts, answers approvals, starts threads in a
project, and more. The Mac side (`crates/trek-app/src/remote.rs`) never asks what kind of client it is
talking to. The only client is Swift (`ios/Trek/Net/TrekClient.swift`). Bonjour (`_trek._tcp`) is
advertised on Wi-Fi with only an `id` in the TXT record.

## Shape of the feature

1. **Machines pair like phones.** Settings › Phone becomes Settings › Phone & Machines. "Pair another
   machine" on machine B shows the same code and QR as for a phone, plus the `trek://pair?…` link as
   text to copy. On machine A, "Add a machine…" takes that link (or host, code and fingerprint typed),
   pairs, and keeps the token, fingerprint, name and routes in `machines.json` beside `devices.json`.
   A machine on the same Wi-Fi is offered by name from Bonjour, so the TXT record gains `name`.
   Either side can revoke: B from its devices list (a machine is a device), A by forgetting it.

2. **"On this Mac ▾" in the composer**, next to the project and worktree chips. It lists this Mac and
   every paired machine with a dot for reachable, and "Add to another machine…" at the end. Picking a
   machine means the draft's thread starts there. The chip is remembered per project.

3. **"Add to another machine…"** is one dialog: source (this Mac, the project path) → `git clone` →
   target machine; clone over SSH or HTTPS (the origin URL from `git remote get-url origin`, rewritten
   to the chosen scheme); the folder on the target (default `~/<repo>`); and "Copy ignored files": the
   files in the checkout that git ignores and that are not inside a wholly ignored folder like
   `node_modules` or `target`, listed with sizes and ticked by default when under 1 MiB each and
   8 MiB together. "Clone to <machine>" runs the clone there, copies the ticked files after it
   finishes, registers the folder as a project on B, and starts the thread.

4. **A remote thread looks like any thread.** It appears in A's sidebar under the machine's name,
   opens in the normal thread view, and its composer sends to B. Its card reads its row as a card
   here reads the thread: the turn clock from `working_since`, the sub-agents from `sub_agents`
   and `background`, "Sub-agent needs you" from `needs_thread`, and "Waiting" while its
   turn is over and sub-agents are out. Like any row it shows
   the logos of the makers its sub-agents run on, and its card on hover names provider, model and each sub-agent. What's live on B (at work, or waiting
   on the user) is in A's Active section as "trek on Studio"; B's own group holds its quiet threads. A settled row
   with work still out stays listed. Approvals, questions, plan reviews,
   Stop, model and effort changes go through the protocol's `answer`, `interrupt` and `set_prefs`.
   A keeps nothing in its store: B owns the thread; A holds what the snapshot and subscription gave it
   and re-fetches on reconnect. The right panel's Git and Changes read B's repo through `git_*`.

5. **Work out beyond the turn shows inside the thread too** (0.4.64). Until 0.4.63 the sidebar's
   badge counted B's sub-agents but the thread view showed none of them: A dropped the `sub_agent`
   link on each tool item, so the agent's own sub-agents (Claude Code's Agent tool) folded into
   "Used 2 tools", Trek's own (`delegate_task`) read as gone, the working bar never said "Waiting
   on 2 sub-agents" (it asked for a local session), the hub had no sub-agents line, and the
   `background_tasks` on the row were never drawn. Now A draws each sub-agent's row from its link
   as B words it (label, status line, steps, running/done/failed, its clock), its row opened lists
   its latest calls (`activity`, new in 0.4.64), the working bar and hub read B's row `sub_agents`
   (the list the badge reads, so they agree), and the strip above the composer lists B's background
   commands with their last line. Opening Trek's own sub-agent opens its thread on B (its row comes
   `unlisted`, as phones get it; never in A's sidebar list), where its own sub-agents show the same
   way. Stop on a sub-agent goes to B (`interrupt` its thread for Trek's own, `sub_agent_action`
   for the agent's own; message too, where the agent takes one), and Stop and the output of a
   background command go as `stop_background` and `background_output`. B also re-sends a
   sub-agent's row whenever where it stands changed with nothing else in the transcript changing
   (Trek's own works in a thread of its own), which phones gain from as well.
   Mixed versions: a 0.4.63 B already sends the links, unlisted rows and background tasks, so a
   newer A shows the rows, the bar, the strip and opening; the opened row's call list and the
   onward arrow of a sub-agent woken again need B on 0.4.64. A B before `sub_agent_view` (no links)
   gives rows read from the call alone. An older A ignores the new fields. Stop and message on the
   agent's own need B to list `sub_agent_view`; without it the buttons don't show.

## Files and pictures attached here (0.4.61)

Until 0.4.60 a message to a thread on B with a file attached was refused ("Files can't go to B
yet"): the message would have named a path on A that B can't open. Now what's attached on A (the +
menu, a drop, a paste, a screenshot or photo, and A's files typed as `@/path` or `@~/path`) goes to
B ahead of the message, over B's own authenticated connection and the route the phone already uses
for its videos (`upload_part` in pieces of 4 MiB, `MAX_UPLOAD` 2 GiB a file, `docs/MOBILE.md`
`uploads` and `machine_files`). B keeps each in its data folder's `uploads/` as `<A's name> <date>
at <time> <name>` (name made safe, never over another file, free space checked, a quiet upload
dropped after an hour) and says where in the last piece's reply. The message then goes as a local
send would be shaped on B: each mention of A's file becomes a mention of B's copy, in place (B's
path as B writes it, a Windows B's with backslashes), and each picture goes by its upload id in
`files`, which B attaches as an image the model sees. A remembers which copy on B is which file on
A (`machines.json`, the last 500 a machine), so its transcript shows A's own files: a video plays
from A's copy, a picture shows.

The composer sends them when send is pressed and holds the draft meanwhile: a bar fills along each
tile, a line says how far ("Sending 2 files to Studio · 1.2 MB of 2.6 MB") with Cancel. A failure
(B refused it, the connection dropped, a file changed while it went), Cancel, taking a file off or
moving to another thread stops them and leaves the draft and its attachments as they were, the
failure said in a toast. Still refused, with why: a file over 2 GB, and a B on a Trek before
0.4.61, which doesn't list `machine_files` ("Studio needs Trek 0.4.61 or later to receive
files"; pictures alone still go to it inline, as before). A folder goes as a zip since 0.4.68
(below).

## Everything from here (0.4.68)

Until 0.4.67 a thread on B could be followed, sent to, stopped and answered from A, and anything
else said "Do that in Trek on Studio". B already did those things for a phone; A never asked.
Now A asks, B does the work on its own thread, and A shows what B answers:

- **Rewind, undo, retry, edit and send again, fork** go as `turn_action`. The confirmation lists
  the files B would put back, as B says (`turn_preview`); the message taken back comes into A's
  composer once B has done it (A's own copy of it, with A's files); an edited message is B's
  rewind followed by a send; a fork is B's new thread, opened on A when its row arrives.
- **Snooze, Wake now, Delete…** go as `thread_action`. Delete asks B first, unconfirmed: B deletes
  nothing and answers with its own confirmation's words (a worktree's uncommitted work,
  sub-agents that go too), which A's dialog shows before asking again, confirmed.
- **A secret** B's agent asks for is given in A's card (`secret_answer`, new in 0.4.68: see
  `docs/MOBILE.md`). It goes to B's private file for the thread over the paired, pinned
  connection, and nowhere on A.
- **What a remote server asks** in B's thread (`server_answer`, new in 0.4.82: see
  `docs/MOBILE.md`) is answered in A's card, and B makes the call. An "always" that the server
  would keep can be picked on A only if B lets paired devices allow for a whole session.
- **A folder** attached on A goes as one zip of its files (what git ignores, and `.git`, stay
  behind), named `<folder> folder.zip`, over the same route as any file; A's transcript still
  shows the folder. B needs nothing new (0.4.61 takes files). What in it can't be read is left
  out, and a toast says how much.
- **The start of a long thread**: a thread opens with its last 300 items, and A now reads the
  ones before them in pages (`transcript_before`) until the whole conversation is there.
- **The composer reads B**: the model menu lists the agents and models set up on B (its
  snapshot's `agents`), and Full access is offered when B has it unlocked (`full_access`).
- **B's threads call for you on A**: a banner and sound when one starts waiting on you, finishes
  unread or fails, as for a thread of A's own. A's phone isn't pushed for it: B pushes its own.
- **`/new` and `/clear`** typed in a thread on B open a new draft on A, set to start on B (B
  answers them with "open a new thread", which A used to drop).

**B's item ids are positions.** `i200` is the 200th item, so after a rewind on B it can be
another message. When B says a thread was rewritten (`transcript_reset`), or sends a transcript
again whose items aren't the ones their ids named (`machines::rewritten`), A lets go of what it
kept by id: messages opened with "Show more", a rewind confirmation left waiting, an edit begun
in the composer ("That message can't be edited any more."). A page of earlier items asked for
before the transcript came again is dropped and asked for anew. An edited message is B's rewind
and then a send: if B rewinds and then doesn't take the message, the words and pictures go back
into A's composer.

**Where the line is.** B keeps its own locks. A can't lift B's Full access lock (it's a setting of
B's Trek that nothing arriving over a network may change: a paired device that could would make
pairing equal to full control of B), can't add B's permission rules unless B allows it, and B
still checks every request against its own access level and rules. A says what it is ("Locked on
Studio. Only Studio can unlock it…") and offers the most that can be chosen from here (Auto).

**Mixed versions.** Everything above but the secret uses requests B has served since 0.4.8, so a
0.4.68 A does them with a 0.4.67 B. The secret needs B on 0.4.68: until then B's notice stays,
with "Studio needs Trek 0.4.68 or later to take it from here." A request B doesn't know at all is
answered `bad_request` "Unknown message type", which A words as "Studio needs a newer Trek to …
from here", never "do it there". A 0.4.67 A paired with a 0.4.68 B ignores the row's `secret`. A server's
question needs both on 0.4.82: with an older A, B's notice says to answer it there.

**Still on B only.** A doesn't draw these yet: B's git panel and changes diffs, its terminal,
file explorer and editor, the side chat, B's queue of follow-ups, the limit bar's buttons,
`@` mentions of B's files and B's own slash-command list (the composer lists
A's), B's usage, and search across B's threads. The requests for
most exist and phones use them (`git_*`, `queue_action`, `side_chat`,
`commands`, `usage`, `search`); a terminal, a file listing and reading or writing B's files need
new ones. "Auto-settle behavior" isn't offered for B's threads (there's no request for it; it
used to be offered and change nothing).

## Protocol additions (v1, additive)

- `machine_info` → `{name, platform, trek_version, home}`: so A can name B and default the folder.
  A phone gets it with an empty `home`.
- `clone_project {url, folder, name}` → `ack {project_id}` after `git clone`, with
  `clone_progress {folder, line}` events while it runs and `error {code: clone_failed, detail}` on
  failure. Refuses a folder that exists and is not empty.
- `put_files {project_id, files: [{path, bytes_b64, mode}]}` → `ack`: writes under the project
  folder only (no `..`, no absolute paths, no symlink targets), total under the 8 MiB frame limit;
  A sends several messages for more.
- `wake_info`, `wake_peers`, `wake`, `in_use`, `wake_card` and the pushed `awake` (feature `wake`): see "Waking a computer".
- `welcome.features` has `pair_again` when A says it's a computer and paired before devices said
  what they are (before Trek 0.4.21, and not connected since): B serves it as a phone. Both say so
  in Settings › Phone & Machines, and what to do: pair again, which replaces the old pairing.
- Bonjour TXT gains `name`. `welcome.features` gains `machines` so an old B is recognised.

## Rust client (`crates/trek-remote/src/client.rs`)

Mirrors `TrekClient.swift`: dial every route at once (the one that answered last 300 ms ahead of
the next, and so on) and keep the first that answers, pin the fingerprint, `pair` or `hello`,
request/reply matched by `id`, an event stream for pushes, app-level `ping` every 25 s, reconnect
with exponential backoff capped at 30 s, stop on `unauthorized`, certificate mismatch on every route
of its own, or protocol mismatch, and resubscribe after `welcome` (not before: the phone's bug). A
thread is opened with `subscribe()`, whose `transcript` comes out of the event stream, ahead of the
items B sends after it: taken as the request's reply it reached the app by another way than they
do, and one put in after them replaced what B had said since. The
routes `welcome` names lead, the ones it named before follow (up to 8), so a tailnet address B left
out while its Tailscale was down still reaches it later. `network_changed()` dials at once (or pings a
connection that's up and drops it after 5 s of silence); `also_try()` adds guesses that are kept only
once they answer with the pinned certificate. Each route's dial result is logged at info when it
changes. The protocol types already derive `Deserialize`, so the client reuses them. Tested against
the in-process server the existing tests use.

## Away from B's network

A watches its own network every 5 s while machines are paired. A change (another Wi-Fi, Tailscale up)
has every client dial again at once. When A is on Tailscale, it looks B up among its tailnet's peers
by name (`tailscale status --json`, again each minute while B can't be reached) and has the client
try that address too, so B is reached over the tailnet with no re-pairing even if A never saw B's
tailnet address. While B can't be reached, its threads stay in the sidebar as they last were, none of
them running (no spinner, phrase or clock), under "Offline since 3:19 PM", and the sidebar and
Settings › Machines say why when Trek can tell: every route known for B is on a local network
("install Tailscale on it and on this Mac, signed in to the same account"), Tailscale is off here, or B
is offline in the tailnet.

## Waking a computer

A paired computer that's asleep can be woken over its local network (Wake-on-LAN), feature `wake`.
A is this computer (or a phone), B the sleeping one, and C another paired computer that's awake on
B's network.

**While B is awake** it says what its network adapters are (`wake_info`: hardware address, address
and network of each, whether it's set to be woken, and one line on what to turn on). A keeps that in
`machines.json`. A also introduces its computers to each other (`wake_peers`), and C then asks B
itself, once, on the local network: a connection pinned to B's certificate whose first message is
`wake_card`, with a ticket that only a device B has paired can make (`trek_remote::wake::ticket`).
B answers with its adapters and closes. C keeps them in `mobile/wake.json` for the device that
introduced B, until that device is unpaired, and never takes an address to send to from anyone. It
dials only addresses on networks it's on itself.

**To wake B**, A sends the packet itself when it's on B's network, and asks every connected
computer that said it can (`wake`). The packet goes to the network's broadcast address,
255.255.255.255 and B's last address, UDP port 9, three times, and again after 10 and 20 seconds.
A dials B every 8 seconds for 90 seconds. A phone never sends the packet, it asks.

**What's said.** Asleep, off and unreachable look the same from outside, so B is "Offline since
3:19 PM" unless its last word was that its system was going to sleep (`going_to_sleep`): then it
"Went to sleep at 3:19 PM". Wake shows in Settings › Phone & Machines and in the sidebar only while
somebody can send the packet. A message to a computer that doesn't answer stays in the composer,
which offers to wake it, and goes once it's awake. A computer that doesn't answer in time may be
off, not set to wake, or have Trek closed, and that's what is said, with what to turn on there.

**What each system needs.** Trek reads the setting and never changes it. From macOS 27
an app isn't told the hardware address in use, so Trek takes the one built into the adapter from
`networksetup`. On a cable they're the same. On Wi-Fi with Private Wi-Fi Address on they aren't, and
the packet then wakes nothing.

| | Read from | Says |
|---|---|---|
| macOS | `pmset -g custom` (`womp`) | Wake for network access, in System Settings › Energy, or › Battery › Options on a laptop |
| Windows | `powercfg /devicequery wake_armed` | The network adapter allowed to wake the PC in Device Manager, and Wake on LAN in the firmware (which can't be read) |
| Linux | `/sys/class/net/<adapter>/device/power/wakeup` | Wake-on-LAN turned on with `ethtool` (which takes an administrator to read, so it's never sure) |

A PC with Modern Standby is never offered Wake: Windows pauses Trek there until somebody is at it, and a
packet doesn't change that ("Asleep, or paused", below). It says it has no adapters to be woken by.

On Wi-Fi a computer often can't be woken, and a laptop often only while it's plugged in. A computer
that's shut down usually can't be. Only IPv4 networks are used. Two networks with the same private
addresses can't be told apart, so Wake may show on the wrong one and do nothing.

**Left alone while it sleeps.** The packet isn't all that wakes a Mac. On Wi-Fi anything sent to it can wake it
halfway, and on a cable so does a plain connection to a port it announces, Trek's among them (a push from Apple does too): it answers
with its screen off, for ten seconds to three minutes, and sleeps again. So once B said it's going to sleep, A
sends it nothing: no pings and no dials, also when A's network changes. A keeps the old connection open
only to listen on (`Client::rest`), shows B as asleep and offers Wake, whatever B says from a half-wake.
That ends when B says it's `awake`, when somebody asks for B (Wake, or opening one of its threads:
`Client::rouse` dials, and rests again if nothing answers), or when A itself wakes, which has it look
for 20 seconds. C leaves B alone too when it's introduced as `asleep`. A Trek without `wake` never says it's awake, so
it's still dialled.

B's `awake` can't arrive once the old connection is gone. So A looks for B once, for 20 seconds, when
that connection ends, and when Trek's window comes to the front with the connection ended or silent
for five minutes (`Client::look`; one such look in five minutes at most). The same look comes when an agent here
asks for B (starts a thread there, or reads or writes to one it started) and when a bot's schedule that runs on B
comes due: with Trek in the background nothing else would find B up. A B that's only half awake
answers, says that it's going to sleep, and is left alone again.

**The phones** do the same (`TrekClient.rest`, `TrekConnection.rest`): two seconds after `going_to_sleep` a phone
stops dialling and pinging B, also on a network change or when its list is pulled down, shows that B went to sleep,
and offers Wake where a connected computer can send the packet. Coming to the front it takes the same one look,
20 seconds and at most one in five minutes. Opening one of B's threads, or Try now, dials for 20 seconds. Wake
asks for the packet first and dials only once it went out, or may have. A phone that was in the background as B fell
asleep didn't hear it, so in front it dials B as before until it answers; a B that's half awake does, says that it's
going to sleep, and is left alone from then on. A B that Windows pauses, or whose Trek has no `wake`, is dialled as before.

**Tried on real computers:** the desktop app waking a Mac on a cable from full sleep (its kernel log named
the packet), the hold after it, and the look. Not yet: a phone leaving a sleeping computer alone, a phone's Wake,
waking through a third computer, Windows and Linux.

**Staying awake.** A computer the network woke goes back to sleep within seconds. When it's used
after a sleep, however short, Trek holds that off for two minutes after the last use (`remote/wake.rs`). A
turn that runs then is held for to its end, also once the device that started it has left, if "Keep the Mac awake
while agents work" (the PC, on one) is on there; with it off, only the two minutes count. Use is what
somebody did: a message, an answer, a change, a thread opened, or `in_use`, which a device sends once
when it connects to a computer that somebody there chose to wake (`ClientMessage::is_use` is the list). Being connected isn't use, nor are pings,
introductions, or a computer following again the threads it had open, so a Mac that wakes for upkeep
goes back to sleep as it would. The hold only stops the sleep a system chooses for being idle, not a
closed lid or somebody choosing Sleep. A half-wake can last for minutes, and use late in one counts as well.

Used just after it said from a half-wake that it's going to sleep, B says `awake` to take that back, and
`going_to_sleep` again as it lets go.

A sleep that was announced can still be called off, so a B that's awake 90 seconds after
`going_to_sleep` says `awake`. Not sooner: a busy Mac can take a minute to fall asleep.

A system may not say that it woke halfway, so Trek notices by its clocks (`wake::Naps`): the
system's own count of time asleep on macOS and Linux, which a change of the time of day doesn't move;
on Windows, its own tick having stopped for more than 20 seconds. Windows' own word that it woke isn't
enough: it also comes as a standby begins. None of this goes for a PC that Windows pauses, which no
packet wakes.

## Asleep, or paused

Many Windows laptops have no sleep in which only the memory stays powered: they use Modern Standby,
and Windows pauses Trek there until somebody is at the computer: on battery at once, with the network
down too; plugged in, after somebody picks Sleep, at once or not at all, while Windows itself still
takes connections. No other computer can end that, so Trek says what helps instead.

**Said beforehand.** Such a computer has `power` in its snapshot: `{"pauses":true,"on_battery":…}`,
sent again as it's plugged in or unplugged. A Mac, a PC with ordinary sleep and an older Trek have
none, and nothing changes for them. As the system goes to sleep, every connected device gets
`going_to_sleep`. Both are kept with the pairing's record (`power`) or in memory (when it slept).

**Shown** (`machines/asleep.rs`, and on the phones `Asleep.swift` and `Asleep.kt`), for one that
`pauses`; "on battery" is left out where it's plugged in:

- It said it was going to sleep: "Went to sleep at 8:54 PM. Windows pauses Trek while it sleeps on
  battery. Press a key on it to go on." One that's plugged in may go on answering, so it stays
  reachable until it doesn't: it's asked after 8 seconds and again within a minute.
- It only went quiet: "Offline since 8:54 PM. If it's asleep, press a key on it: …". Off, asleep and
  out of reach look the same from outside.

**Awake for a moment.** Windows may run Trek for some seconds in the middle of a sleep. A computer
that said it was going to sleep counts as reachable again once its connection has held for 8 seconds
and it then answers; until then nothing is started on it, and what waits for it goes on waiting. A
phone keeps the connection it has, asks after the same 8 seconds, and says the line again if it
drops.

**Stay reachable while plugged in** (Settings › Phone & Machines, off by default; `power.rs`). While
devices can connect and the computer is plugged in, Trek asks the system not to sleep, beside what
"Keep awake while agents work" asks: each lets go by itself. The screen still turns off. It's let go
within 5 seconds of being unplugged, when it's switched off, when no device can connect any more,
and when Trek quits.

| | What it holds off |
|---|---|
| Windows with Modern Standby | The sleep that comes by itself. Once somebody picks Sleep, Windows drops the request and may pause Trek, plugged in too |
| macOS, Windows with ordinary sleep, Linux | The sleep that comes by itself. Choosing Sleep or closing the lid still works |

A system may not let it (on Linux the desktop's portal decides). The row then says so, and Trek asks
again every 3 minutes for as long as it should hold. It also asks anew when the computer wakes and
when it's plugged in again.

## Continuing a thread on another computer

"Continue on Studio…" in a thread's menu moves the work itself, so this computer can be closed. A is
the computer the thread is on, B the other. It's always the person's click: no agent, bot or Muse can
start it, B refuses the requests from a phone, and nothing moves by itself.

**What goes.** The branch's commits that B lacks and the files as they are, changed and new ones still
uncommitted, as a git bundle over the paired connection; nothing is pushed anywhere. Commits go whole:
the sheet says how many no remote has, and names files in them that look made to hold keys. In a
project that shows only some of its folders (a sparse checkout), changed files outside those go too. A new
file git doesn't track yet gets the line ends git writes on the computer it arrives on.
The conversation, as a written hand-over and as a file B's agent can read: everything said, without
the output of commands, secrets taken out. The
agent, model, effort, plan mode and access level (Full access becomes Auto-accept edits when B keeps
it locked), and A's rules that ask or refuse. Messages queued on A wait there until B has the thread, so
they're back in the composer if it doesn't go. A key in a message is taken out before it leaves, either
way, and the toast or the "Worked on B" row says so.

**What stays.** What git ignores (`.env`, installed packages, build output); sign-ins, connections,
and running processes: a turn at work here ends, and the agent starts a new session on B. These stay
too, and the sheet names them: new files over 8 MB or that look made to hold keys; repositories inside
the project (submodules too) with commits or changes that are only here; changed files git was told
not to look at (`assume-unchanged`, `skip-worktree`); and a staged version that's unlike the file. One
that came to be after the sheet was read is named in a toast. B's agent is told all of them. On the way
back the thread's "Worked on B" row names what stayed on B, with branches and stashes made there and
messages with pictures that weren't sent, and the agent on A is told. A new file that went along, and
that B ignores or that grew over 8 MB there, comes back as it went.

**Which threads.** The person's own, in a git repository, with the project and the agent on B too.
Not a bot's, a sub-agent, a study session, or one Muse had a say in. One that came from another
computer goes back there first. A B whose Trek is older than
this gets the conversation alone, as before.

**One computer has it.** Both keep a record on disk (`carried` in the store), and the one that
doesn't have the thread takes no message for it, whoever sends it.

- Going: A packs and uploads, saves that B may have it, then asks B once to take it
  (`carry_take`). B says yes only when the files are checked out in a worktree of its own and the thread
  is saved. If the answer is lost, A's copy stays closed until B says which it was (`carry_state`); a
  move B says it hasn't got is one it will never take later.
- Back: "Bring it back" stops B's thread, which closes there. A fetches what it did, puts it in place,
  saves, and tells B. The work lands in the folder and on the branch it left, uncommitted files still
  uncommitted. If the files, the last commit, the branch or what's staged there changed meanwhile, or
  something that comes would go over a file that never left, that folder isn't touched: the thread goes
  on in a worktree of its own. Messages that waited on B are in the composer here. The agent here is told
  what happened with the next message.
- It comes back whole or not at all. Before the first file is written, A keeps what's there (the files
  that would change, the branch and the index, in `.git/trek-carry/<move>`), until the thread is saved as
  back. If a file can't be written, Trek can't save, or it stops halfway, the folder is put back as it was,
  what's staged included, and the thread goes on on B. A file somebody changed in between is kept beside
  it, as `<name>.kept`.
- Fetching can be called off (Cancel): B goes on with it. When B can't be reached, the way back failed, or
  B hasn't said for a minute whether it took it, "Go on here without it" opens the thread with its folder
  as it left. If the folder can't be put back as it was, the thread stays closed and says which file is in
  the way. Once somebody has committed on work that was being put in place, or put it on another branch,
  the folder is theirs as it is: the thread opens, and says where the files as they left are kept. When A
  never comes for it, "Keep it here" opens it on B, and the two go on apart from then on.
- Gone on without: B hears it (`carry_apart`) at once, or when the two connect again. Its agent stops and its
  thread closes with "<A> goes on without it". What was done there stays there, and "Go on here too" opens
  it again.
- If the records can't be read as Trek starts, no thread opens by itself until they can, on a computer a
  thread was ever moved from or to.

B reads the bundle into refs of its own (`refs/trek/carry/…`) and refuses one that would write into
`.git`. The repository's hooks don't run for any of this, as for no other bookkeeping of Trek's in git
(checkpoints, reviews); the person's and the agents' own commits and pushes run them as ever. Only the
device that sent a thread can ask for it back.

Both computers must be on for the move and for the way back. Files kept in Git LFS that were never
pushed make B refuse. A phone follows the thread on B only if it's paired with B.

Code: `trek-core/src/carry.rs` (git; `carry/before.rs`: the folder as it was, `carry/stays.rs`: what
doesn't go), `trek-app/src/workspace/carry.rs` (A) and `carry/here.rs` (B),
`machines/carry_sheet.rs`, `composer/carry_bar.rs`; wire: docs/MOBILE.md, "Carrying a thread".

## A bot's schedule on another computer

"Runs on" in a bot's schedule gives its runs to a paired computer that stays on. A is the computer the
bot is on, B the one that runs its schedule. Only the person moves one, from the bot's settings on A;
B refuses the requests from a phone, and Muse can't make them.

**The yes on B.** B asks its person the first time a computer sends one ("Run schedules from Laptop
here?"), naming the agent and the access level its runs would have. A yes holds for that computer's
later schedules with that access or less: one with more asks again. It ends when B's person removes a
bot that came from there, or unpairs A. Until the yes the schedule runs on A as before. A no leaves it
there until the person at A sends it again. One question at a time for each computer.

**What goes.** The bot's name, role, instructions, notes and look, what it does each time, its agent,
model, effort and access level, and its rules with A's that ask or refuse. B makes a bot of its own for
it ("From Laptop" in its settings), whose runs are threads on B; A lists the newest in the bot's chat.
While it's away, the bot's setup on A is fixed: bring it back to change it.

**What it learned comes home.** The bot's notes go along, and come back with the schedule (`memory` in
B's answer), 200 at most, each cut and cleaned as any note of a bot's. If A's didn't change meanwhile,
B's take their place; if they did, both are kept, B's below. B's bot goes only once A says it has them
(`notes` in `done`). An A that takes none, or that's unpaired: B's bot stays, with its notes and no
schedule, and says so in its log. So it does when not all of its notes can be read, or their file is
lost, and then A keeps its own. One that learned nothing goes.

**Pausing.** Either person can pause it, and the last word at A goes along through every step: on its
way, out of reach, back home. What B's person paused, only they resume on B. Each word from A has its
time, so an older one that comes late changes nothing.

**Which bots.** One of Trek's own that works in a project B has too, with an agent that's set up there.
Not one on the staff, in a group, in a chat app, with connections, or that starts when something
happens: those use what's only on A.

**One computer decides each run.** Both keep a record on disk (`schedules` in the store), saved before
anything is asked or run on the strength of it. A run's time is saved before the run starts, too, so
one that can't be saved waits.

- Going: A runs it until B's person has said yes. Then A saves that B may have it, stops, and asks B to
  take it. If the answer is lost, neither runs it until B says which it was; a move B says it hasn't got
  is one it will never take later.
- When B is off, a run waits and happens there once it's back: once, however many were missed. A never
  runs it instead. "Run now" on B counts as the run that was due.
- Back: B starts no new run, and says when it last ran; A goes on from there. A run under way ends on B
  as it would, and B's bot goes after it; the run stays in the bot's chat on A. When B can't be reached, A waits for
  it. "Run it here now", offered then or after a minute without an answer, doesn't wait, and says that B
  may still run it too until it hears.
- The time zone goes along: "Mondays at 09:00" stays 09:00 where the schedule was made. Clocks more than
  ten minutes apart are refused. Within that a last run may lie a little ahead of the other's clock, and
  is kept so: cut to now, the same run would be due again.
- Removed on B, or not there any more: it runs nowhere, and A asks where it should.
- Removed on A: B starts no new run, and its bot goes once the one under way is over. Unpaired on B: the
  same, and the yes goes.
  Forgotten on A: A says first which schedules go on there. Once the two can't connect any more, A
  can't tell whether B runs it, and says so before it runs it itself.
- If the records can't be read, no schedule runs until they can. If one can't, its bot waits: it's made
  again from what B says it has, or the person says it runs on A. A bot's own file keeps when it ran
  (`away`) for that.
- Nothing is decided before A has read its bots and B's snapshot is in.

## The same components (0.4.84)

Until 0.4.82 a thread on B read as text on A: a pull request, workflow run or release was one
line, the files a turn changed weren't listed, and a picture or video was a count, "Image not
found", or whatever A had at the same path. B sent most of it already, for phones; A dropped it.
Now each item becomes the row the same thing has at home (`machines::map_items`), and the thread
view draws it with the code it draws A's own with. What a row needs beside its item (a card's
buttons, a turn's files and its "Verified" badge, an edit's line counts, what a message carries)
is in `machines::parts::Parts`. A new kind of item is mapped there once.

- **Cards** (pull request, workflow run, release). A draws them; B follows them with its own `gh`,
  and Merge, Resolve and Re-run go to B as `card_action`. A shows the buttons B's card offers, while
  B can be reached. The failing-checks bar over the composer sends and dismisses on B
  (`failed_checks`).
- **Pictures, videos and files** are asked of B as they come on screen (`attachment`, `media`) and
  kept in a folder of this launch's in A's cache (`machines::media`): pictures up to 2048 px a
  side, files to 24 MB by themselves, bigger ones (to 512 MB) at a click, 1 GB kept in all. Until
  one is here its place says so, or why it isn't, and a click tries again. A picture opens whole.
  A link to a file of B's fetches it, then opens it as one of A's would (what runs a program asks
  first); a link to a thread opens B's thread.
- **A path from B is never looked for on A's disk** (`there::Place`). Text of a remote thread is
  drawn with `Place::There`, which has no way to read a file but to ask B; the card's folder on B
  isn't kept, and of its addresses only web ones are.
- **B sends only what the thread's items name** (`remote/media.rs`). New in 0.4.84: a Paper card's
  frames, the PDF a link names a page of, and a picture an answer names in code. That last goes only
  as a picture made anew, not the file's bytes, unless the thread also links or attaches the file.
- **An older B** (or A) leaves out quietly what it doesn't know. Before `attachment` a message's
  pictures are counted in words; before 0.4.84 a Paper card is its one line; a kind of card A
  doesn't know is the line B words for it.

- **Asked for when it's looked at** (0.4.84, `machines/truth.rs` and `remote/thread_truth.rs`). A
  row carries the last 4 KiB of its output and how long the whole is: opening it fetches up to the
  last 256 KiB, and a line says so when even that isn't all. A turn's Review reads each file's diff
  on B, between the two snapshots B took, and only for the files in that turn's own list. An older B
  sends neither: the row says its output is only the end, and both say B needs an update.
- **A call that was interrupted** says so in `interrupted`, beside the `failed` an older A reads.

## Rendering a remote thread

The protocol's `Item` is a lossy copy of `trek_core::store::Item` (positional ids, output cut to
4 KiB, images as counts, requests as separate cards). A mapper turns protocol items back into store
items for display, good enough for the thread view; what it cannot carry (full tool output, images)
it marks so the view can fetch on demand (`attachment`, `background_output`, `tool_output`). A `RemoteSession`
implements the session hooks `LiveThread` uses (send, interrupt, answer, set_prefs) by sending
protocol messages, and feeds pushed `item`s into the same update path a local agent's events take.

## Order of work

1. trek-remote: client, protocol additions, Bonjour name, tests. (No UI.)
2. trek-app host side: handle `machine_info`, `clone_project`, `put_files`; machines registry;
   Settings › Phone & Machines; "Add a machine…" pairing from a link.
3. trek-app client side: "On this Mac ▾" chip, "Add to another machine…" dialog, remote threads in
   the sidebar and thread view, RemoteSession.
4. Verify with one Mac playing both parts: the isolated app's own server as "machine B".

## Out of scope for the first cut

Relaying through the internet (needs Tailscale or a relay; the phone link's Tailscale path applies
as is), keeping two copies of a project in step (a thread's own work can move: "Continuing a thread on
another computer"), Windows as the target machine (should work, untested).
