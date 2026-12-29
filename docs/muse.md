# Muse and Trek

[Muse](https://muse.ai) is Meta's AI agent. Trek's Bots section has two parts for it:

- **Muse in Bots**: muse.ai itself, in the bot's page, signed in to by the person in a browser
  profile of its own. Trek shows the page and does nothing in it. It's described in
  `.agents/skills/verify-trek/references/features/bots.md`, "Muse".
- **Muse using Trek**: a custom connector the person adds to their Muse, so it can see what's going
  on in Trek and, as far as they let it, run it. This page is about that.

Code: `crates/trek-core/src/bots/muse_worker/` (the Worker), `muse_link.rs` (Trek's line to it),
`muse_control.rs` (keys, levels, pace), `muse_tools.rs` (the tools, and how a call is read),
`muse_says.rs` (the answers about threads), `crates/trek-remote/src/muse_policy.rs` (what each request
needs), `crates/trek-app/src/workspace/muse_control.rs` (calls in, and what Muse is held to),
`muse_looks.rs` (what it reads), `muse_deeds.rs` (what it does, the cards, Undo),
`crates/trek-app/src/bots/muse_settings.rs` and `muse_deploy.rs` (its settings),
`crates/trek-app/src/remote/muse.rs` and `ios/Trek/Views/Integrations/MuseView.swift` (the iPhone's).

## The way through

```
Muse (Meta's cloud) ──HTTPS, Muse's key──▶ the person's Worker ◀──WebSocket, Trek's key── Trek
                        POST /mcp                                      GET /trek
```

Muse runs in Meta's cloud, so it can only call a public HTTPS address. Trek runs no server and
nothing listens on the person's computer, so they meet at a small Cloudflare Worker in the
person's own account, as a bot's replies do ([bot-replies.md](bot-replies.md)). Trek connects out
to it and holds the line open. Trek deploys nothing but when the person presses **Deploy**.

## Setting it up

In Bots, open Muse's settings, **Let Muse use Trek**:

1. **Deploy**. It runs `npx wrangler@4 deploy` on the folder Trek wrote (`bots/muse-worker` in
   Trek's data folder) in a terminal right there. The first time, wrangler opens Cloudflare's
   sign-in in the browser; with several accounts it asks which, and with no workers.dev name it
   asks for one, all answered in that terminal. **Stop** ends it. On a computer without Node.js,
   Trek installs its own first, as it does for agents. **Copy command** is the same for a terminal
   of the person's.
2. Check the address and press **Turn on**. It says Connected. After **Deploy** the address is
   filled in, from the report wrangler writes of the run (`WRANGLER_OUTPUT_FILE_PATH`), never read
   off the screen; after **Copy command** it's pasted. Nothing is on before Turn on.
3. Under **Muse may**, keep **Look only** or pick **Ask me first** or **Run Trek for me** (below), and
   switch on the projects it may see, or **All projects**, those added later too. **Notes** is a
   switch of its own. What Muse reads goes to Meta: in those projects that's what the agents say,
   their steps, and the files they changed.
4. **Copy** the message for Muse and send it in Muse's chat. It has Muse delete a connector called
   Trek it already has, whose address or key is old, and ask for the key afresh in its secure
   credentials prompt: **Copy** the key and paste it there, never in the chat. Send it again after
   **Replace**, or when the Worker's address changes.

   It also has Muse send a `User-Agent` of its own. Muse's connectors are Python, and Cloudflare
   refuses Python's default one on workers.dev before the Worker runs: a 403 with "error code:
   1010" is about the client's name, never the key, so a new key doesn't help. The Worker itself
   answers 401 for a wrong key, and 403 only for a request from another site (a foreign `Origin`).
5. Muse asks before each request it makes: "Allow Muse to share information with <address>?" Pick
   **Always allow this site**. **Allow once** lets through one request, and one question takes
   several. It covers only the person's own Worker at that address, and Trek still asks for its own
   yes. Muse keeps it, and the connector, with the account: they're there in Muse's apps too.
6. **Test** calls Trek as Muse would, with Muse's key, through the Worker and back.

**Turn off** stops every call at once and takes Muse's cards down. Whatever is running in a thread
Muse started stops too, in the background as well: the agent's session there ends. In a thread of
the person's, a turn one of its messages began stops, whatever the person has added to it since, and
so do the sub-agents and servers such a turn left running, whatever the thread has gone on to. One
paused at a usage limit doesn't go on when it resets, and one Trek's quitting cut off isn't offered
to resume.

**Replace** does the same, since whoever had the old key may have asked for it, makes both keys new
and connects again: the new one goes in Muse's secure prompt. When the Worker doesn't know the new
key (it was deployed with another), **Deploy** is there again, and Trek connects when it's done. Back to **Look only**, or with a
project switched off, its cards and unsent messages there go, and what's running goes on. Removing
Muse from Bots turns it off and deletes the keys and the folder. Trek doesn't delete the Worker:
`npx wrangler delete --name trek-muse` does.

## From the Muse app on the phone

Setting it up is done once, on the Mac, on muse.ai in Trek. The connection belongs to the person's
Muse account, so the Muse app on their phone has it too: they ask there, Muse calls Trek on the Mac,
and the answer comes back in that chat. The Mac has to be awake with Trek open.

Tried by hand on 2026-12-13, with the real Muse and a stand-in Trek behind a temporary address. On
muse.ai it made the connector from Trek's message the first time, took the key in its secure prompt
and listed the seven tools there were. It asked about the address three times before it had finished connecting,
and never again after **Always allow this site**. It started a thread, read its answer back, and told
of a no and of Trek being closed. It showed the new thread's id, which the tools have said not to
since. In the Muse app on an iPhone it answered questions, and the same approvals were in its Mac app.
**Not tried yet:** starting a thread or sending a message from the phone app, a Worker deployed to
Cloudflare, and the answers as they're worded now. [Meta's help
page](https://www.meta.com/help/superintelligence/1687253048996149/) says custom connectors are made
by asking Muse in its chat and kept in its Secure Credentials Store. It names no limit to the web,
and doesn't say the phone app has them either.

### What Muse hears

Every answer is a few plain sentences, as it ends up in a chat on a phone: names and not ids, what
needs the person first, "5 min ago" and not a date. "What are my agents doing?" is one call:

```
2 agents wait for an answer, and 1 is working.

Waiting for an answer in Trek on the iPhone or the Mac:
- “Fix the checkout form” in acorn asks for an approval to run “./scripts/migrate.sh --apply” (its agent's words). [id 01a3…]
- “Tidy the readme” in acorn needs a yes to start. [id 01a2…]

Working:
- “Update the docs” in acorn has been working for 12 min. Its agent's latest note: “Running the tests now.” [id 01a1…]

Lately:
- “Add dark mode” in birch finished 5 min ago. Its agent's answer begins: “Dark mode is in, and the tests pass.” [id 01a0…]
- “Delete old logs” in acorn wasn't started: the answer in Trek was no, 20 min ago.
```

An id in brackets is what Muse's next call takes, and the tools' descriptions say not to show it; the
person never handles one, nor a `request_id`.
A project goes by its name. Titles and agents' words are in quotes they can't close, and a whole
answer is under a line that says an agent wrote it.

**Where to say yes** is in every answer that waits for one, and is only where a yes can be given: on
the iPhone (or iPad) when one is paired, the Mac takes calls from it, and for a card of Muse's, its
Trek shows the whole request and can allow it. An iPhone app says it can when it connects (`can` in
[MOBILE.md](MOBILE.md), "Handshake"); one from before that can only say no to Muse, so then it's "in
Trek on the Mac".

**After the yes** it goes ahead by itself. Trek can't speak to Muse first: a yes within 20 seconds is
in the answer Muse is waiting for, and a later one is there when the person asks. "Did it start?" and
"What did it say?" are `read_thread` with the id from before, or `list_threads` in a new chat. A start
that was turned down, or that nobody answered, leaves no thread and is still told of for a day (a
week, by its id). When the Mac is asleep or Trek is closed, the answer is "Trek is closed, or its
computer is asleep or offline."; the Worker can't tell which.

### How many times the person is asked

| | Muse | Trek, on **Ask me first** | Trek, on **Run Trek for me** |
|---|---|---|---|
| A question | Before it reaches the Worker's address, until the person picks **Always allow this site**. **Allow once** is one network request, and a question takes several. | Nothing | Nothing |
| A change that can be undone | The same. It may also ask in the chat before it goes ahead. | Once | Nothing. It's in the Activity with **Undo**. |
| Starting a thread that asks before it acts, or messaging one | The same. | Once | Nothing |
| Starting one with more access | The same. | Once: the card has the whole prompt, the project, agent, model and access, and it runs at that | The same card |
| Messaging one with more access | The same. | Each time, or once an hour: **Allow messages to this thread for an hour** | The same card |
| Anything else (below, "What needs a yes") | The same. | Every time | Every time |

What Muse asks is Meta's: for connectors it lists, its guidelines have a sensitive write asked about on
every use. Trek counts none of that as a yes.

The hour is a chip over the thread's composer, with how long is left and a ✕ that ends it. It's for that thread as it was: it's over when
the thread's access, agent or account changes, when Muse is turned off or held to looking, when the
project isn't shared any more, and when Trek quits.

### Trying it by hand

Nothing on muse.ai or in the Muse app can be tested by a machine (its terms rule that out), so this is
the check, for a person with their own Muse. It takes about ten minutes.

On the Mac, once:

1. In Trek, open **Bots**, **Connect**, **Muse**, and sign in on its page.
2. In its settings, under **Let Muse use Trek**, press **Deploy** and sign in to Cloudflare if it asks.
   The address fills itself in. Press **Turn on**: it says **Connected**.
3. Under **Muse may**, pick **Ask me first**, and switch on one project.
4. **Copy** the message for Muse and send it in Muse's chat. If Muse has a Trek connector already, ask
   it to delete that one first. When Muse asks for the token in its private box, **Copy** the key in
   Trek and paste it there. When it asks to reach the address, pick **Always allow this site**.
5. Press **Test** in Trek: "It works". Leave the Mac awake with Trek open.

On the phone, type these in the Muse app, in any chat (put the project's name for *acorn*):

| Type | What should come back |
|---|---|
| **What are my agents doing in Trek?** | Who waits for you, who's working and what finished, by name, with no ids. Nothing to allow in Trek. |
| **Start a thread in acorn: say what this project is, and change nothing.** | It hasn't started, and needs a yes in Trek, on the Mac (or the iPhone, if its Trek is new enough to give one). The card there has your words, whole. Press **Allow**. |
| **Did it start, and what did it say?** | That it's working, or finished, and then what its agent said. |
| **Tell it to say that again in one sentence.** | It isn't sent yet, and needs a yes in Trek. This time press **Deny**. Ask **Did it go?**: the answer in Trek was no, and nothing was sent. |
| In Trek, pick **Run Trek for me**. Then: **Make Trek dark, and rename that thread to Tour.** | Both are done, with nothing to allow. They're in Muse's Activity, and **Undo** puts each back. |
| **Push acorn.** | A card in Trek, as for anything that leaves the computer. Press **Deny**. |
| Quit Trek on the Mac, then: **What are my agents doing now?** | Trek is closed, or its computer is asleep or offline. Open Trek again, and it answers again. |

Worth writing down: how often Muse itself asked, and whether it showed an id. If it says it can't
reach Trek at all, look at Muse's settings in Trek: it should say **Connected**.

## In Trek's iPhone app

The iPhone app's Bots lists Muse once it's been added on the computer, with how it stands: off,
connected, or that the Worker can't be reached (why stays on the computer: it can hold the
address). Its page has what Muse may do and where, its Activity, and two buttons:

- **Open Muse** leaves Trek for `https://muse.ai/chat`. The Muse app claims that address (Meta's
  [app link file](https://app-site-association.cdn-apple.com/a/v1/muse.ai)) and not the bare
  muse.ai, so iOS opens the app where it's installed; in a browser it leads to muse.ai. Trek's app
  shows none of Muse itself.
- **Turn off** is the one on the computer, done there at once.

Everything that gives Muse more stays on the computer: turning it on, its level, a project, the notes,
the keys. There's no request for any of them, so a phone that's been taken
over can't make one up. The page never gets the Worker's address or a key.

A card is on its thread on the phone as on the computer, with **Allow** and **Deny**. One longer than
fits is opened in full before Allow takes it. For a message to a thread that does more than ask, there's
**Allow messages for an hour** as well. It's news like any approval: with notifications on,
"Needs your approval: Muse wants to start “…”" comes when the app is closed, and tapping it opens the
thread with the card. Deny leads back to the threads, as a thread Muse asked to start goes with the
answer.

## What Muse can do

What the iPhone app can, near enough: Muse is a second caller of the phone link's own functions
(`HostRequest`, `crates/trek-remote/src/host.rs`), and none is written twice. The staff has no page on
the phone, so its two requests are only Muse's, and run what its page in Trek runs. Between the two is one
table, `muse_policy::ruling`, with a class for each request and each of its variants:

- **Look**: it only reads.
- **Everyday**: it can be put back, or (a stop, a message to what asks first) does nothing by itself.
- **Tap**: it needs a yes in Trek, every time, whatever the level.
- **Never**: not with a yes either. Muse itself (its level, projects, notes and keys have no request at
  all, and nor has the phone server), an agent's request for permission, a secret an agent asks for,
  files and pictures, and what would lose work.

The match has no arm for "anything else": a request added to the phone link doesn't compile until
it's in there. What the table can't see, a caller says in `Facts` (what the thread may do unasked, and
whose it is), which start out as the careful answer. Every request Muse makes goes through
`Workspace::muse_through`, which looks it up again as it's made.

The person picks one of three levels under **Muse may**: **Look only**, **Ask me first** (a card for
everyday things and for taps) and **Run Trek for me** (everyday things at once, a card for taps).

### The tools

Meta's connector guidelines ([platform.muse.ai/docs](https://platform.muse.ai/docs)) class each
tool as a read, a write or a sensitive write, so no tool here has two classes in it. The descriptions
start with the class and state what the tool does; none tells Muse when to use it. The MCP annotations
say the same.

| Tool | Class | Says or does |
|---|---|---|
| `list_threads` | Read | What the agents are doing: up to 10 waiting for the person, 10 working, and the latest 5 that finished, failed or are paused, with the start of their agents' words. In one `project`, or those with the words of `find` in the title |
| `read_thread` | Read | How one thread stands and what it runs on, and one part of it: its agent's latest answer, its transcript a page at a time, the files changed, one file's diff, its sub-agents, or its work in the background |
| `needs_you` | Read | The threads waiting for the person, for what kind of answer, and where it's given. Of an approval, here and in the other two, a few words of what it's for (below) |
| `list_projects` | Read | The shared projects, by name |
| `whats_new` | Read | What's changed since the last call, by the value that one ended with |
| `search` | Read | Threads with some words, and a line around them |
| `look_at` | Read | Usage, the recap, notes, bots, the staff or one of its requests, settings, models, connections, the catalogue of those that can be added, the computers Trek reaches, or Muse's own requests and what came of them |
| `change_thread` | Write | Rename, pin, settle, snooze, wake, archive, resume, compact, take a message out of the queue, or another agent, model, effort or plan mode |
| `stop_thread` | Write | Stops a thread's turn. On **Ask me first**, Muse's own words at work in a thread it started stop at once |
| `change_settings` | Write | The theme, notifications, and the model and effort new threads start with |
| `write_note` | Write | A new note, or one's whole text by the version it read |
| `turn_off` | Write | Pauses a bot or the whole staff, or turns a connection off |
| `start_thread` | Sensitive write | A new thread in a shared project |
| `send_message` | Sensitive write | A message to a thread, or to a bot |
| `answer_agent` | Sensitive write | An answer to an agent's questions, or its plan approved or sent back |
| `change_access` | Sensitive write | What a thread may do unasked, or what new ones get |
| `act_on_thread` | Sensitive write | Delete it, take back or repeat its last turn, copy it, stop a sub-agent or background work, send its failing checks, go on with the other account |
| `git_action` | Sensitive write | Commit, push, switch branch, merge or remove the worktree, merge the pull request, resolve its conflicts, run its checks again |
| `connect` | Sensitive write | Add a connection from the catalogue, sign in, turn on, fill in, sign out, remove |
| `manage_bot` | Sensitive write | Hire one, let a paused one go on, remove one |
| `manage_staff` | Sensitive write | Ask the staff for something, say who's on it and who leads, resume it, allow $5 more today, stop or go on with a request, send or decline a part that leaves the computer, or go on without one |
| `manage_trek` | Sensitive write | Clone a project, delete a note, a permission rule, spend a limit's reset, and the settings that decide what agents do by themselves or where notifications go |

A thread Muse starts is titled as any other: by its first line, then by a short title once its agent
has answered. **From Muse** in the thread says where it came from.

### What needs a yes

Everything the sensitive writes do, but for three things on **Run Trek for me**: starting a
thread that asks before it acts, messaging one, and messaging a bot that does. "Asks before it acts" is
**Supervised** on an agent Trek holds to the project. A start on Codex always has a card, since not
every Codex can be held to the project's files (not on Windows, nor an old version), and so has a message to a
thread or a bot there.
So has one to a thread of the person's where Trek's Browser, a connection or a rule of theirs acts
without asking, and one to a bot that's connected to something, or that a rule of its own or of the
person's lets act.

A start in a project Muse had cloned has a card until the person has started a thread there: what's in
it may run as soon as an agent starts, and somebody else wrote it.

A changed access has a card both ways. In a thread above asking first, so has plan mode off, and another
agent that would take over at once. Resume, try again, go on at the reset and compact don't, whatever
the thread's access: nothing in them is Muse's to word, and the agent goes on with what the person
gave it.

A thread that waits for an answer is the person's: nothing Muse sends, changes or sets going there is
done until it's answered, as any of it could be taken for the answer. `answer_agent` is the one way,
with its card.

### The staff

The bots that work together (`.agents/skills/verify-trek/references/features/bots.md`, "Staff").
Pausing them all is everyday, with an Undo. Everything else about them needs a yes each time, on any
level: who's on it, who leads and each one's role, resuming, $5 more for today, a request, and
what's done with one. There's no way to change the daily limits themselves, from here or in Trek.

- **A request Muse makes** goes to the lead, with the whole text on the card and, of each bot that may
  work on it, its agent and what it can use. The lead is told the person allowed it, and reads Muse's
  words between marks, as a thread's agent does. Every bot that works on it is at **Supervised** from the
  start, whatever its own access or the person's rules say, as one that has heard from outside is. On
  Claude Code that asks before each edit, command that isn't only reading, and web page. Codex's sandbox
  runs commands that change nothing, which on Windows can read any file on the computer, and its searches go to
  OpenAI's index and to no site. A bot's connections read and change what's the person's there, and ask
  before anything is sent, deleted or paid. The Staff page shows the request under **From Muse**, and
  **Turn off** and **Replace** stop it and end its bots' sessions there.
- **A role** is one the Staff page has, or the bot's own. The lead reads roles as Trek's words, in the
  person's requests too, so Muse words none. Nor does it give a bot a name of over 40 characters.
- **A part for a Grok Bot routine** leaves the computer, so it waits for a yes to its exact words, from
  Muse's card or on the Staff page. Muse asking for the request isn't one.
- **A staff Trek paused by itself**, because its file was changed outside Trek, is the person's to resume,
  on its page, however often Trek has been opened since. Muse can't, and nor can Undo. Undo lifts a pause
  of Muse's only.
- **The trail** says whose word it was: "Muse" for a pause made at once, "You, asked by Muse" after a yes.
- **What Muse reads of it** is who's on it, their roles, how each stands, what they spent today, and how
  each request stands. What it asked itself is there. What the person asked, the parts the lead handed
  out and what came back are there only with **All projects**.

### The card, and after

Nothing Muse worded is left out of a card, marks and all. It says which agent goes on and with what
access, wherever one does. Of a thread Muse renamed, it says what it was called before. A merge names
the pull request's latest commit, and is of that commit only; that its branch goes with it is said too.
A push says where to, and whether the branch is new there. A commit lists its files before its message,
so nothing in the message passes for one of them.

While it's up, the answer to Muse says what it waits for and gives a `trek://thread/…` link to it.
It goes ahead by itself after the yes, and `look_at` with `requests` says later what came of it.
Before it's done Trek works the whole thing out again: when what the card said isn't so any more, or
Muse may do less, nothing is done and Muse is told. Permission rules also need **Let a paired phone
change these rules**, and Full access needs to have been unlocked in Trek.

### Undo

Each everyday change is in Muse's Activity with what it was before, and **Undo** puts it back, once, all
of it: a settled thread gets its pin again. A stop, a message, a resume, a try again and a compact can't
be, and say what happened instead. What Undo couldn't bring back isn't done: a thread with messages
waiting or work in its background isn't archived by Muse, nor a message with pictures taken from the
queue. Keys the person gave a thread's agent for its session are forgotten when it's archived, by anyone,
and Undo doesn't bring those back. Muse has no tool that undoes.

In the Activity, two or more calls in a row that only looked are one line, "12 calls that changed
nothing", which opens.

### Connections and keys

Muse adds only what's in Trek's catalogue, by name, at the address it has there. Where the person's own
server has one, the card shows it, and where the key would go. The card of one that runs on the computer
says so, with its command. A value of more than one line is refused, and so is one that would name the
program to run (dbt's). One that signs in opens its sign-in in Trek's Browser after the yes. Looking at
the connections starts none of them: one Trek hasn't checked is "not checked yet".

A key is given as a reference to where it's kept (`op://vault/item/field`, `bw://`, `bws://`,
`doppler://`, `infisical://` or `keychain://NAME`), which the card shows. A password saved in Trek's
Browser isn't one Muse can give. After the yes Trek reads it through the layer that fills in
secrets for agents (`crates/trek-core/src/secrets`), which logs it (Settings, Passwords & Keys, Activity),
and puts it in the connection. Muse is told only that it was added, or that the key couldn't be read. A
value that isn't a reference is refused, with words that ask for one: it isn't in the answer, the
Activity, the log or any file. A connection's new address doesn't get the key it has: that has to be
given again.

### What isn't there

A file but for its diff, and no diff of one that's there to hold keys (`.env` and the like); where
anything is on the disk; an account's email or plan; a key; the names of the person's computers; why a
thread failed or a bot doesn't work, which can name any of those. Known secrets, text shaped like one and the home folder's path are cut from everything, and
something found only by what was cut isn't found. Threads of bots, side chats, Editor mode, other
computers, other apps (gone on with in Trek or not) and no project aren't there for Muse. Nor is what's
made from one of them: its forks, what it's handed off to, and the threads its agent starts. Trek kept
no record of that before, so the first time it opens its threads with this, every fork made until then
(a thread named "… (fork)") is hidden from Muse as well, and stays so. What a bot last said is there
with **All projects**.

A message to a thread that waits for an answer is refused, since it could be taken for one
(`answer_agent` gives those). So is one to a thread that's still working or paused at a usage limit,
since it would run later.

Every call is in the bot's Activity: when, which tool, what it was about, and what came of it. So is
being turned on or off, and each request that went unanswered because of it.
Reads, retries and refusals make room first, so a flood of them never pushes out what was done. A
request the Worker turns away (a wrong key, too many) never reaches Trek, and isn't there. A call
Trek can't read is noted without what was in it.

## Threat model

Muse reads the person's email, web pages and whatever else is connected to it. **Any call may be
the result of a prompt injection**, made with the right key and in perfect form. Starting a thread
runs code on the person's computer. So the key says only where a call came from, not that the
person wants it.

| What could go wrong | What holds |
|---|---|
| Muse is talked into running something here | Off until turned on, and then it only looks, at no project. Doing anything is another level. A start shows the whole prompt, the project, the agent, the model and its access on a card in Trek, or on the phone, and does nothing without a yes, but for one on **Run Trek for me** that asks before it acts. |
| It's talked into raising access first, then starting or messaging | Each is a tap of its own. A start that names no access gets **Supervised**, whatever new threads get. A message has a card by what the thread may do now, and when that changed by the yes it isn't sent. |
| It's talked into a way round: a bot, a rule, a connection, the settings, a thread it started | A bot that does more than ask, has rules or connections, or runs on an agent Trek doesn't hold is messaged with a card, and hired at asking first; the card says what it can use. Rules, connections and the settings that matter are taps. A thread it started has none of Trek's tools. Nothing of Muse's own is among the settings, the bots or the threads it can name, and it can't answer a card of its own. |
| The staff is talked into something, given more to spend, or made to send something out | Each is a tap of its own, with the whole text, the bots or the amount on the card. A request of Muse's has every bot on it at asking first, and a part for a routine waits for its own yes. A role is never in Muse's words. The lead only reads, as ever. The limits can't be changed, and $5 more is for today. Pausing is the one thing done at once, and it only stops work. |
| A connection is added with somebody else's address, or a key sent there | Only what's in the catalogue, at its own address. Where the address is the person's to give, the card says it, and "The key is sent to …". |
| A change lets through what an agent waits to do | Nothing is changed in, sent to or set going in a thread that waits for an answer, nor a bot whose chat does. In Trek itself, only a new level answers what it covers: another model or effort never does. |
| A thread is given a harmless name, then deleted or messaged | The card says what Muse renamed it from. A card that's up when the name changes is no longer good. |
| The pull request, the files or the start change between the card and the yes | What the card said is worked out again and has to be the same. GitHub is asked to merge the commit on the card and no other. |
| It has somebody's project cloned, then starts a thread there | A clone is a tap, with the address. The first start there is one as well, until the person has started a thread in it themselves. |
| Notifications are sent to somebody else's server | A tap, with both addresses on the card: they say what the agents are doing. |
| Muse runs Trek, and an injected start comes | It runs unasked only at asking first. A thread on Claude Code asks before every edit, command and web page, whatever the person's own rules in Trek or Claude Code's settings allow, and before it reads, searches or lists anything outside the project. That goes for Claude Code's own folder too, where old transcripts are, and its memory of the project is off. It has no connections and none of Trek's tools (its Browser, secrets, other threads' transcripts). Claude Code has only its tools for working in a folder there, by name: none that messages the person's other sessions, publishes a page, starts a cloud agent or a schedule, runs a skill, or starts sub-agents. Codex runs commands in its read-only sandbox without asking: they change nothing and reach no network, but they can read any file on the computer, and Trek hears of them only as they run. So a start on Codex always asks. At most 6 threads of its work, wait for the person or wait out a usage limit at once, and 12 start in an hour. |
| An injected start reads the project and reports it | A thread reads its own project without asking, and Muse can read its answer. **Letting Muse run Trek lets it learn whatever is in a shared project's folder**, `.env` files included but for what's cut out of every answer. |
| A thread of Muse's is given more access | It's held to asking first until the person picks another level for it, or says yes to a card that does, and that lets go of that thread only: its forks, side chats, sub-agents and the threads that carry on from it stay held. It's kept on the thread, so it holds with Muse turned off or removed. |
| A message steers a thread that has Full access | A message is asked about, each time or once an hour for that thread. The card says the thread's agent and access, and when either has changed by the yes, nothing is sent. Another agent the person has picked there waits for their own next message. One that waits for the agent's update to finish is held to the same, and dropped if either changed in the meantime. The same goes for a start, and a yes to a stop is for the turn that was running when Muse asked. |
| A message has a thread of the person's use a secret they allowed in that project | "Allow in this project" is for the person's own work. In a turn Muse's words began, or where it answered the agent's question, its sub-agents, and any thread started or carried on from one Muse has written in, each use of a secret asks, once at a time, and the card says why. The person's next message makes that thread's turns theirs again. Paying and opening a checkout ask every time anywhere. |
| The agent takes Muse's words for the person's | The message says it's from Muse and is outside text, between random marks made for it, and the thread shows it under **From Muse**. Put back in the composer to edit, it still begins "From Muse:" and picks no one to consult, and shortened for another agent to carry on from, it's still between its marks. An `@file` in it attaches nothing. |
| The card hides what it's asking | Over 6,000 characters or with control characters in it, a call is refused. Characters that draw nothing or turn text around are taken out (what picks an emoji's look or joins two stays only in an emoji), and long stretches of blanks and empty lines closed up, before it's shown: what's shown is what's sent. When it's more than fits, Allow waits until its end has been scrolled to, in a side pane too (on the phone, until it's opened in full). An Allow from a device that doesn't say the whole of it was there to read is refused, so an iPhone app from before this can only say no, and Muse isn't told to send the person there. |
| The person is asked until they give in | 3 cards at most at once and 20 an hour, whichever tool they're from. After 3 noes in an hour with no yes between, Muse asks for nothing more in that hour. The noes are counted in memory too. |
| Muse is used to read what's here | Only shared projects, and the notes by a switch of their own. An answer has Trek's known secrets, anything shaped like a secret, and the home folder's path cut out, from the whole of a text before a part of it is taken. A diff follows no link out of the project. But **sharing a project means Muse, and so Meta, may be told what its agents say and do there, and what's in the files they change.** |
| What an approval is for says too much, or is there to talk Muse or the person into a yes | It's there so the person can tell whether it's worth going to look. Of a command there are its first four plain words at most, up to the first option's value, quote, address or anything shaped like a key, with "…" where there's more: "run “git push --force …”". Of an edit there's the file's name, of a web page its site, of a tool its name, and of anything else only that it's an approval. It's in quotes it can't close, said to be the agent's words. No tool takes the yes: that's on the card, under all of it. A password written as a plain word right after a command would get through. |
| A retry starts a second thread | Each action has a `request_id`, kept a week as a hash. The same one gets what became of the first; the same one with other arguments is refused. |
| A call arrives while the computer sleeps, and is acted on hours later | Trek takes a call and begins only when the Worker still wants it, and says so within 10 seconds by the clock. One given up on is dropped. |
| A flood of calls | 60 a minute at the Worker and again in Trek, 64 KB each and sent within 10 seconds, 8 at once, 40 messages, 60 changes and 20 stops an hour. Trek keeps the hourly counts in memory, so they start again when Trek does and on **Turn off**; what asks first still asks. |
| Muse's key leaks | It reads what the person shared, and its actions still wait for their yes. **Replace** ends it at once. |
| Trek's key leaks | Whoever has it could stand in for Trek, and answer Muse's calls with anything. It never leaves the keychain but for the Worker; Trek says "Another Trek is connected" and **Replace** ends it. |
| The Worker, or the Cloudflare account, is taken over | It can read the calls and answers passing through, and make calls up. Trek checks everything itself, so it gains what Muse's key gives and no more. |
| A web page calls the Worker | It has no key, and gets no CORS header. A browser's request is refused unless it's from Meta's own sites. |

Not covered:

- The person saying yes to something harmful they read on the card.
- What an agent's own settings do that Trek can't turn off: Claude Code runs the hooks in
  `~/.claude/settings.json` and the project's `.claude/settings.json`; Codex runs what its own rules
  allow, and has its own sub-agents. (A `Read(…)` or `additionalDirectories` there doesn't let a
  thread of Muse's read outside the project: it still asks.)
- The instructions the person wrote for their agents, `~/.claude/CLAUDE.md` and the project's among
  them: they're in the prompt of every thread, so one of Muse's can say what's in them.
- What a thread of the person's can do once they've allowed a message into it: it has that thread's
  access, connections and tools. A thread it starts goes on after **Turn off**, as the person's own
  would, and so does a command it leaves running that its agent doesn't tell Trek of.
- Someone who can already run programs as the person on this computer.
- Use of the Worker's daily limit. Anyone can send it requests. One without a key of the right
  form is refused at the door; one with a made-up key is looked at by the Durable Object first.

## Keys

Two, each 64 random hex, made when the Worker's folder is. They're in the keychain under
`bot-muse:<bot id>`, never in `bots.json`, and registered with the session scrubber.

- **Muse's key** opens `POST /mcp`. It goes from Trek to Muse's secure prompt by the clipboard (on
  a Mac marked concealed and kept off other devices), and is cleared from it after a minute if it's
  still there.
- **Trek's key** opens `GET /trek`. Only its SHA-256 is in the folder that's deployed (`OWNER`).

The Worker keeps the two hashes and nothing else. Keys are compared by hash in constant time. Trek
checks Muse's again itself. On **Replace**, the next hello carries both new hashes, and the Worker
drops the old ones in the same write. A line opened with a key that has since been replaced has no
say.

## The Worker's protocol

`POST /mcp` is MCP over Streamable HTTP without sessions: one JSON-RPC message in, one JSON answer
out (`initialize`, `ping`, `tools/list`, `tools/call`; notifications get 202, `GET` gets 405). It
speaks 2025-11-25, 2025-06-18 and 2025-03-26; a newer `MCP-Protocol-Version` gets a plain 400, the
sign for such a client to fall back. A wrong key gets 401.

`GET /trek` is a WebSocket of JSON frames (`v` 1), with `ping` and `pong` as text:

| From | Frame | |
|---|---|---|
| Trek | `hello {v, trek, muse}` | The hashes of the keys to take from now on |
| Worker | `ready {v}` | They're taken, and this line is the one |
| Worker | `call {id, key, tool, args}` | Muse's call, with the hash of the key it came with |
| Trek | `take {id}` | Trek is awake and has it |
| Worker | `go {id}` or `gone {id}` | Begin, or it was given up on |
| Trek | `answer {id, text, error}` | |

Trek has 5 seconds to take a call and 28 to answer. One that needs a yes waits 20 seconds for the
person, then says it waits and where; `look_at` `requests`, `read_thread`, or the same `request_id`,
says later what became of it. The card stays up an hour at most. While a Mac sleeps that hour stops, so by the clock
it can be there longer; nothing is done with it without the person either way. A message of the
person's in that thread takes it down, as it does any other. With no line open, Muse hears that Trek
is closed or its computer asleep or offline, and for anything but a read that nothing was done.
The line closes with 4000 when another Trek takes over, 4001 when turned off.

`DELETE /trek` forgets Muse's key and closes the line.

The Worker logs nothing and stores no call, answer or text (observability is off, and nothing in
it writes a log). Cloudflare itself sees what passes, as it ends the TLS.

A thread of Muse's that Trek no longer has doesn't come back through an import: a session that begins
with Muse's words is passed over, whichever agent it was with.

## Testing

Claude Code's part (an `ask` rule holds over an `allow` in the person's or the project's settings,
and over its sandbox's leave to run commands unasked; `--tools` leaves the session only the tools
named; a read beyond the project asks, its own folder included, and its memory stays out) was
checked against Claude Code 2.1.346 on 2026-12-13, with a stand-in for the model and a home made for
the test. wrangler's was checked the same day with 4.173.1 and a stand-in for Cloudflare: the
sign-in, two accounts, a new workers.dev name, and a deploy that's refused.

- `node --test crates/trek-core/src/bots/muse_worker/worker.test.mjs`: the Worker.
- `cargo test -p trek-agents --test rules_live -- --ignored --test-threads=1 claude`: the real Claude
  Code, as above.
- `cargo test -p trek-core --lib bots::muse`: keys, calls, marks, the line.
- `cargo test -p trek-remote --lib muse_policy`: the class of every request and variant.
- `cargo test -p trek-app --test muse_control`: every call, against what it did here. `deeds` has what
  Muse does and its Undo, `hostile` what a planted call tries, `cards` what a card says and that a yes
  is to that alone.
- `crates/trek-app/src/panels/browser/fixtures/muse_control.py`: the whole way, with the Worker in
  `wrangler dev` on this computer, isolated Trek, and an MCP client in Muse's place. Deploy is
  pressed for real too: wrangler runs in Trek's terminal and deploys to a stand-in for Cloudflare.

Nothing is tested on muse.ai by a machine: Meta has no way to message Muse but by hand, and its terms
rule out automating it. "Trying it by hand", above, is that check.
