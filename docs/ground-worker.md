# The owner's day: Apple's apps, and calendars by their address

A role on the bot staff (`.agents/skills/verify-trek/references/features/bots.md`, "Staff"). A
bot can be given the owner's contacts, calendars, reminders, school deadlines, and a way to send a
text. Each is a switch of its own in the bot's settings, off until the owner turns it on.

## What a bot can be given

| Grant (server name) | What it can do | Where |
| --- | --- | --- |
| `trek-contacts` | Find someone by name, number or email. Never lists everyone, never changes anything. | Mac |
| `trek-calendar` | Read events from the calendars in Apple's Calendar. Adding, changing or deleting one asks. | Mac |
| `trek-reminders` | Read reminders. Adding or changing one asks. | Mac |
| `trek-messages` | Send one text to one person, which asks. It can't read messages. | Mac |
| `trek-school` | Read deadlines and classes from calendar addresses the owner pasted. | Everywhere |

Google and Outlook calendars come through the connections Trek already has (Settings ›
Connections), each account a connection of its own.

An ordinary thread has none of these. Neither does the staff's lead (it's given no
connection), nor a thread Meta's Muse holds (it has the safe set, docs/muse.md).

## What runs where

```
agent ── trek-mcp remote trek-calendar ──▶ Trek ──▶ Trek Bots.app (helper) ──▶ EventKit, Contacts,
        (MCP over stdio; knows nothing)    │        one request, then it exits    Messages
                                           └─ the owner's card (Mac or paired phone)
```

- **The agent** talks MCP to `trek-mcp remote <server>`, which passes every call to Trek. It has no
  path to the helper and no permission of its own.
- **Trek** checks the grant, raises the card, checks the grant again after the yes, and hands the
  helper the request it captured before the card went up. Nothing is re-read from the agent.
- **The helper**, `Trek.app/Contents/Helpers/Trek Bots.app`, holds the macOS permissions. Trek
  starts it for one request and it exits when it has answered, so it uses no memory between calls.
- **Calendar feeds** are fetched by Trek itself, on every system. No helper, no permission.

### Why a separate helper

macOS gives a permission to the app *responsible* for a process, and every child inherits it. If
Trek itself were allowed to use Contacts or to control Messages, so would the shell of every thread
in Trek: any agent could run `osascript` and send a text with no card. So the permissions belong to
another app, inside Trek's:

- It's a bundle of its own (`dev.trek.Trek.staff`, shown as **Trek Bots**), with its own usage words
  and entitlements. macOS's prompts say “Trek Bots” and System Settings lists it by that name.
- It starts itself again as its own responsible process (`responsibility_spawnattrs_setdisclaim`,
  as browsers and debuggers do), so what it's allowed isn't Trek's and what Trek is allowed isn't
  its.
- It answers only Trek. Its standard input has to be a socket whose other end was last written by
  its own parent process, and that process (by audit token, so a reused process id doesn't pass)
  has to be `dev.trek.Trek` signed by the same team as the helper. An agent that runs the helper
  from a shell is refused.

The helper is Rust, in `crates/trek-apple`, so CI compiles, lints and tests it like the rest.

A copy of Trek that isn't signed with a team's certificate (a local build) can't prove who it is,
so the helper refuses it, and the settings say so in place of the switches.

### Signing and notarising

`script/bundle.sh` builds the helper and lays out its bundle; `script/lib/sign.sh` signs it before
Trek, with the hardened runtime and only the entitlements it needs (address book, calendars, which
covers reminders, and Apple events). Notarisation covers the whole app as before. Trek's own
entitlements don't change.

## Permissions

| macOS asks | When |
| --- | --- |
| “Trek Bots” would like to access your contacts | The owner presses Allow on that row |
| … full access to your calendar, … your reminders | the same |
| … wants access to control “Messages” | the same |

A bot's call never raises a macOS prompt: without the permission it's told the owner has to allow
it in the bot's settings. If the owner said no before, macOS won't ask again, so the row opens the
right page of System Settings and says what to turn on. Trek never asks for Full Disk Access, and
nothing here reads messages.

## What asks

Every text, invitation and calendar or reminder change waits on a card, **each time**, at every
level, with no “for the session”. It's answered on the Mac or the paired phone, never in a chat
app.

- **A text** shows the number or address it goes to, the name Contacts has for it (looked up by
  Trek, never the bot's word), whether it goes as iMessage or SMS, and the whole text. One person
  at a time. Too long to show whole: refused.
- **A calendar change** shows the event as it is now, read by Trek, and every field that changes.
  If the event is different by the time the owner says yes, nothing happens. When the event has
  other people on it, the card says they may be told.
- **Google and Outlook** go by the same rules: adding, changing, answering or deleting an event is
  asked about, with the event read first where the call only names its id. EventKit can't invite
  people, so invitations only go through these.

## One route per calendar

A Google account is often in Apple's Calendar too. When a bot has both, that account is left out of
`trek-calendar`, and the bot is told which connection to use, so an event isn't read or added
twice. When Trek can't tell whose account a Google or Outlook calendar in Apple's Calendar is, it's
left out.

## Calendar feeds

**Calendar feeds** in a bot's Access (`trek-school`): a class's, a club's, any calendar with an
address. The rules below were written for a school's, which has the most to lose.

The owner pastes the calendar address their school's system gives out. It usually has a token in
it, so it's kept in the Keychain, never shown to the bot. Trek fetches it over HTTPS, read-only,
and reminds the owner of what's due a week, two days and the evening before.

No bot hands in, completes or answers graded work. `trek_core::staff` refuses it by name and by
place (schools' systems, and mail addressed to them); it's never a card.

## Threats, and what stops each

| Threat | What stops it |
| --- | --- |
| An event, contact or feed tells the bot to text someone | Everything read is quoted as from outside, line by line, with nothing in it able to close the quote. Whatever the bot does next, a text is still a card with the real recipient and text. |
| The recipient or text changes after the yes | Trek sends what it captured before the card. The helper gets it from Trek, never from the agent. |
| A contact renamed to look like someone else | The card always shows the number or address as well as the name. |
| Hidden or reversed characters on the card | Shown as visible marks (`trek_core::approval_text`). |
| A bot without the grant | It isn't given the server, and Trek refuses the call by the thread's own bot if one comes. |
| The grant is taken away while the card is up | Checked again after the yes. |
| The lead asks for it, or Muse does | The lead has no connection and can't be given one; a bot it asks needs its own grant and its own card. A thread Muse holds has the safe set. |
| An agent runs the helper itself | The helper checks who's on the other end (above). |
| An agent starts a second Trek on a folder it made up, with a bot and a paired phone of its own to say yes | That Trek is as signed as the owner's, so the helper would answer it. `apple::ask` goes no further unless Trek's data is in the one place it has in the account's home folder, by the system's record of the account and not by `HOME` or `TREK_DATA_DIR` (`paths::owners_own`). A bot's commands that start Trek's executable, open it again, point it at another folder or touch its record of bots or paired phones are refused too, and so is editing those files. That guard reads commands, not what a script in a file does, so what such a script writes doesn't count either: see the next line. |
| A script, or any other program, writes in Trek's own files: a phone of its own, more access for a bot, a rule that allows everything | Trek goes by what it wrote itself ([below](#what-trek-checks-its-own-files-by)). The rest waits until the owner says it's theirs. |
| An old copy of those files is put back, so that a phone the owner unpaired returns | The same: the old copy isn't what Trek last wrote. |
| Trek's own list, or the proof of it, is deleted, or another folder is put in its place | Not taken for a first start: the bots and phones wait for the owner. |
| An older Trek, which doesn't check its files, is started on the owner's folder | Trek Bots doesn't answer it: it looks for a mark in Trek's signed Info.plist, and has another name than the helper the betas before had, so what macOS allowed that one isn't this one's. Whoever allowed the Trek Bots of 0.4.82-beta.2 takes that one out in System Settings › Privacy & Security: the older helper still has it. |
| A program listens in Trek's place for the phone | It can keep the phone from connecting, and can't pass for Trek: on a released macOS build the phone server's private keys are where no other program can read them. |
| An agent scripts Messages from a shell, or clicks in it | A bot's commands that script Messages, Contacts, Calendar or Reminders, read their files or start the helper are refused (`permission_rules::own_apps`); any other `osascript`, Shortcut or Automator workflow of a bot's is asked about. A bot's Computer use can't open, see or list those four apps, the iPhone on the Mac's screen (iPhone Mirroring), FaceTime and Phone, the usual terminals and script runners, Spotlight, or macOS's own questions (`bot_access::KEPT_OFF`), and on a Mac it always works in one window behind, so it never has a picture of the whole screen. A terminal inside another app (an editor's) isn't on that list. Trek itself never holds the Messages permission, so macOS would ask too, naming Trek rather than Trek Bots. The iPhone tool is a grant of its own, for the whole of a phone: a bot given it can do there what the owner can, texts included. |
| A yes from Telegram | These cards are answered on the Mac or phone only. |
| A feed address that points inside the network, or is huge | HTTPS only, no redirect to anything else, no private addresses (by name, and by what the name leads to), a size and time limit. A site it redirects to isn't told the address. |
| A calendar file made to crash or hang Trek | Years from 1900 to 2200 only, checked sums, short lists, one budget of work for the whole file, and every name, note and list of dates cut to a length. |
| A card that shows only an id | A calendar's event is read and shown, or the call is refused. Which event it is, whether other people hear of it and whether it's one time or the whole series come first, where nothing a bot or an event says can push them out of sight. A draft can't be sent by its id, and a send that names nobody says so on its card's first line. |

## What Trek checks its own files by

The bots, the paired phones, the settings and the threads are files in Trek's data folder, and any
program the owner runs can write there, so also a script of a bot allowed to run commands unasked.
`trek_core::seal` keeps a list of the facts in them that decide who may say yes or what a bot may
do, and the hash of that list in the Keychain. What a file says counts only where the list says the
same.

| On the list | Why |
| --- | --- |
| Each paired phone or computer, by its id and its token's hash | It can answer any card |
| Each bot: its access, level, connections, folders, who may write to it and from where, its instructions, jobs and agent, what it starts on by itself, its threads | What it may do and who it listens to. Muse's switch and what it may do are here too |
| Group chats: their bots, lead and threads | Which bot a thread belongs to |
| The permission rules, the default level, Full access unlocked, rules and “Allow for session” from a phone, chats going on by themselves after a quit, which other threads agents reach | What runs unasked, and what an agent reads and writes outside its own thread |
| The threads at Auto or Full access, and those held for Muse | The same, thread by thread |

The staff's file (tasks, limits, what may leave, the product digest) has a hash of its own, as have the activity logs,
saved secret grants, plugin permissions and spending limits.

**Not on it**, as none of it can say yes: the machines this Trek connects to, school feeds (their
addresses are in the Keychain), memory, notes, transcripts and messages waiting to be sent; and the
MCP servers, of which a bot's access holds the names (below). Trek's local socket has no call that
answers a card, pairing needs the code on the Mac's screen, and `trek://` links can't approve.

**Where the hash is.** A released macOS build keeps it, and the hashes and keys of the other seals,
in the data protection keychain, which macOS opens only to a program signed as Trek: nothing else can
read, change or delete them, and nothing ever asks. Other builds of Trek (ad hoc, from source) use
the login keychain, and an isolated one a file in its throwaway folder. Windows' Credential
Manager and Linux's secret service let any program of the same user write: there it catches a file
that was edited, restored or lost, not a program written to change both. Where there is no such
service at all, Trek goes by the files, as before. A Trek built from source on a Mac is another
program to the Keychain after each build, and asks then.

Each save writes a copy of the list, the hash, then the list: cut off anywhere, one of the two
matches, and an older list never does. If the list can't be written at all, the hash changes anyway:
the next start asks, rather than going by what the owner has changed since. Two Treks on one folder
each write only what changed in them, phone by phone and thread by thread; the one that came second
neither runs the bots nor saves them or the settings.

**The first time.** Trek 0.4.82 starts the list from what the files say: phones and bots carry on,
and nothing is asked. Whatever was planted before that is taken as the owner's, so look once at
Settings › Phone & Machines and at Bots. The phone server's private keys move out of the data folder
then and stay the same, so a copy taken earlier stays good. On a Mac a
data folder kept somewhere else (`TREK_DATA_DIR`) asks once, as any program could have made it. If
the database or the settings can't be read on that first start, nothing is kept until one when it can.

**While Trek starts** and looks at the list, off the main thread, no bot runs, no phone gets in,
threads ask before commands and no setting lets anything through. Sessions of other apps come in
after it.

**When something doesn't match**, the owner's threads carry on and nothing is deleted:

- A phone that isn't on the list can't connect. A bot that isn't doesn't run, and its threads may
  only read.
- A bot, a rule or a thread that says something else than the list runs as the list has it.
- A bot that's gone from its file is put back.
- If the list itself can't be believed, or the Keychain is locked, all bots and phones wait, and
  threads ask first. A locked Keychain is looked at again by itself, asking nothing, and once it's
  open everything is as it was. (A Linux keyring may ask for its password when it's read, so there
  Trek looks again only when the owner says so.)
- Permission rules in the settings file that ask for more hold at once, whoever put them there.

One line in the sidebar says so, with Review: what's the owner's is kept, the rest removed or undone.
Until they answer, the files keep what they say.

**What's still possible.**

- On Windows, Linux and unsigned macOS builds: see above.
- A program with macOS's Accessibility permission can click in Trek as the owner would. A command a
  bot runs is Trek's child and may have Trek's, if the owner gave it for Computer use.
- A script can ask for things through another running thread's own tools, as that thread, or put a
  message in the database for one to be sent when a usage limit is over. Cards come up as ever; what
  a thread at Full access does unasked, it does.
- The text of a group chat, a transcript or a bot's memory can be forged. None of it says yes.
- An MCP server's command or address is in the settings. Another program can put its own there, and
  would then get what Trek hands that server, its sign-in too. It could read most of those anyway:
  connections' sign-ins are kept where every build of Trek, and so any shell, reads them.
- An older Trek can still be started on the owner's folder, by a program that brings one. It goes by
  the files alone and can do what it could: not what Trek Bots does (above), but it has the owner's
  other connections.
- A program that ends Trek in the instant the owner unpairs a phone, before the hash is changed,
  undoes it. The phone is in the list as before, and Trek was seen to quit.
- Files put in the place of Trek's that never end (a pipe) can keep it from starting.
- A thread set to accept edits isn't on the list: it edits files unasked and asks for commands.
- A program allowed to change apps can replace Trek itself.

## Tests

Nothing in the tests or the isolated app touches a real calendar, contact, reminder or message:
they run against a stand-in store (`trek_apple::stand_in`), which a release build doesn't have.
