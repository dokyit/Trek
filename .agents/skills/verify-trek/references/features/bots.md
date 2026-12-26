# Bots

## What it does

Bots is a screen under Study: a message page for bots, Trek's own and other platforms', in one list. You give a bot a task in its chat and it does it. A Telegram bot is a way in to one of Trek's bots: you write to it on your phone, the Trek bot does the work on this computer, and the answer comes back in the chat.

**The list** (left, `bot-list`): what needs you first, then what's at work, then the rest by newest activity, with a search box (`bot-list` › Search).

- Each row (`bot-row-<id>`) shows the bot's character, its name and role, the time of its newest line, that line (or what it's doing), and a count of what's new (`bot-count`).
- The count is ember when the bot needs you, red when that's because its work failed (the row then says "It couldn't finish"), and otherwise the ink.
- What it's doing is said in words: **Working**, **Needs you** (ember), **Finished** (emerald), **On a timer** (the chip shows when, "Every day at 08:30"), and **Paused** only when the user paused it. An idle bot shows its role and newest line, no state word. At work, its row says the step it's at ("Read notes.md"); needing you, what it asks for.
- The sidebar's Bots row shows a count of the bots that need you.
- **In a narrow window**, or with a tool docked beside Bots, the list and a page don't both fit (under 680 points for the two). The page then has all of the room, and **Bots** (`bot-list-open`) first in its header shows the list in its place, until something in it is picked. Rows of buttons wrap, and a bot's state is under its name.

**Characters.** Eight, each a set of pictures: kitten, bunny, axolotl, yeti, frog, bear, dragon and fox, dressed in their own thing (a scarf, a bow, glasses, headphones, a bow tie, a beanie) or plain. New bot and Settings pick the character (`bot-avatar#<1..8>`), then plain or dressed (`bot-outfit#0` / `bot-outfit#1`), or **Shuffle** (`bot-shuffle`). A new bot gets a look no other bot has while one is left. Saved choices and uploaded images stay; a bot saved with the older drawn shapes and colours becomes the nearest character.

- The picture says what the bot is doing: a hand on its chin (thinking), a laptop (working), a wave (needs you), arms up then back to itself (finished), sad (failed), asleep (paused, or nobody by for a couple of minutes). When a new message comes in it brings a letter, and a click on it is a pat.
- It breathes, blinks and glances at times of its own, and looks toward a pointer near it. With motion off it holds its pose. Off screen or in a hidden window it stops.
- The phone receives a still PNG of the same character through the existing icon request, by a key that changes with the picture.
- `script/bots/pack.py <folder>` makes the app's pictures from full-size frames.

**The chat** (right, `bot-chat`):

- The header (`bot-header`) has the name and role (and platform for others), the state chip (`bot-state-<word>`; while the character on the composer says the same, the header leaves it out and those words carry this id), **New thread** for Trek bots (`bot-new-chat`), and **⋯** for settings (`bot-settings-open`). Clicking the name opens settings too.
- Messages (`bot-messages`) are grouped by day. A chat opens at its newest message and follows new ones there; scrolled up, it stays where you are.
  - Your messages sit on the right, in the ink.
  - **A Trek bot's chat is its threads:** each task shows what you asked, the steps it took as a ticked list (a turning loader on the one at work, an ember dot on one that waits for you, and what it said on the way as a quiet line) and its answer. Once it's done the steps fold into one line that opens (`bot-steps-<thread>#<n>`), and under the answer (`bot-answer-<thread>#<n>`) are **Copy** (`bot-copy-…`), the files it wrote that are still there (`bot-file-…`: a document opens, anything else is shown in its folder) and the model.
  - An older thread that needs you, failed or is paused has a card of its own (`bot-result-<thread>`).
  - A Trek bot's answer is drawn as any thread's answer (markdown), because it comes from Trek's own agent.
  - Another platform's bot's words are plain text, always. What a Telegram bot said is what Trek sent as it (a Trek bot's answer, or your own words), so it's drawn as an answer.
  - A Trek bot's thread that a chat app started says so over its first ask ("From Telegram · Trek Helper").
- **The character on the composer** (`bot-now`) says what the bot is doing, in one place whichever bot is picked and however far back the chat is scrolled: "Thinking" or the step it's at, in blue, with a clock (`bot-now-clock`) and **Stop** (`bot-stop`); what it needs from you, with **Review**; a short command it asks to run, whole (`bot-now-command`), with **Allow** and **Deny** (`bot-allow`, `bot-deny`) in its place, where the window is wide enough to show all of it (one its agent only described has Review); "Finished in 1m 14s", with a check and a glad moment if you were looking; or why it couldn't finish, with **Try again** (`bot-again`). Allow and Try again do nothing for their first 0.7 s, for each request anew, nor for the second half of a double click. Its words are `bot-result-<thread>`; Review and Open thread (`bot-open-<thread>`, last in the row, always in the same place) open the thread. For another platform's bot it says who else is waiting for a reply. An empty chat has none: its character is there already, big.
- New rows fade in and the ones around them slide. A chat just opened, or given another width, is drawn in place. As a task ends its steps close up into their line and the answer stays put. In the list, a row slides to its new place. Reduce motion puts everything where it's going at once.
- What's typed and attached waits with its bot, group or staff while another is picked.
- **The composer** (`bot-composer`, text field `bot-message-input`) reads "Ask <name>" ("Write as <name>" for a Telegram bot, "Run <name> with a note" for a Grok Bot routine). A Telegram bot with no chat yet has no composer: its page shows how to pair.
  - A Trek bot's has the agent, model and effort picker (`bot-model`): agent › model submenus and an effort list, as the thread composer draws them. Picking changes the bot's next thread and moves its newest one.
  - Other bots show their platform and model (`bot-platform`).
  - Send is `bot-send`; attach is `bot-attach`.
  - A Trek bot's message goes on in its newest thread. With New thread on, it starts a new one. It never goes on in a chat app's thread: what you type in Trek isn't answered on someone's phone.
- An empty chat shows the bot, big, and what to do (`bot-hello`). A Trek bot's offers what to ask it first (`bot-first-ask#<n>`): a press starts it in the composer, and sends nothing.

**Something changed outside Trek** (`docs/ground-worker.md`, "What Trek checks its own files by"): a phone, a bot, more access for a bot, a permission rule or a thread's level that Trek didn't write itself waits for the owner. Nothing is shown otherwise.

- One line over the sidebar's foot (`seal-notice`), and on Bots (`bots-seal-notice`) and Settings › Phone & Machines (`mobile-seal-notice`), with **Review** (the line's id and `-review`: `seal-notice-review`, `bots-seal-notice-review`, `mobile-seal-notice-review`).
- The sheet (`seal-review`) has a row for each (`seal-row#<n>`) with its two answers: `seal-keep#<n>` ("It's mine", "Use the change") and `seal-drop#<n>` ("Remove", "Unpair", "Undo it"), **They're all mine** (`seal-keep-all`), and **Unlock** (`seal-unlock`) when the credential store is locked. It closes when nothing waits.
- `bots outside all|phone|bot|access|rule|record|look` writes in the isolated app's files as another program would and has Trek look again (`bots demo` first: `access` and `all` change a bot that's there). By hand: quit, edit `bots/bots.json`, `mobile/devices.json` or `settings.json` in its data folder (its stand-in for the Keychain is `seal-stand-in.json`), start it on the same folder.

**Group chats** (`group-add` in the list's header, `group-row-<id>` in the list): up to twelve of Trek's own bots and you in one chat.

- **New group** (`bots-group-form`): a name, the bots (`group-pick#<n>`, at most 12; a bot on a Google agent on a personal plan isn't offered), and which one leads (`group-lead#<n>`; a bot already marked lead leads when picked). **Make group** (`group-go`). The header's name or **⋯** (`group-header`, `group-settings-open`) opens the same form to change it, or **Remove group** (`group-remove`, asks once; the bots' threads stay).
- **Lead**: any Trek bot can be marked lead in its settings (`bot-lead`). What you write without `@` goes to the group's lead. It splits a bigger request into parts, each as `@Name what to do` on a line of its own; Trek passes each part on, and when everyone it handed work to has answered, gives the lead their answers to report back.
- **@mentions**: `@Name` (any case, whole name) gives that bot the message. The composer (`group-composer`) suggests the group's bots after an `@` (`group-mention#<n>`); the line under it lists who's there.
- **The chat** (`group-chat`, `group-messages`): your messages on the right with "To Maple" under them (`group-to#<n>`); each bot's answer with its character, name and model, drawn as a thread's answer; under it, whom it handed parts to or that it reported back, and **Open thread** (`group-handed#<n>`, `group-open#<n>`). Under the last line, each piece of work under way (`group-out#<n>`): "Wren is working: Reading the benchmark runs" (blue loader), "Quill needs you: Publish the notes" (ember dot, **Review**), or "is next".
- **Each bot's work in a group is one thread of its own**, titled "<group>: <bot>", whose first message says who the bot is, who's in the group, who leads and how to hand work on. Approvals, Needs you and phone alerts are any thread's. A bot works on one piece at a time; the next waits for its answer. A bot's status and Needs you count include its group threads.
- **Guardrails**, each said in the group as a soft line (`group-note#<n>`) when it holds something back: a hand-off goes at most 3 bots deep; work never goes back to a bot it came through (no loops), nor to the bot itself; a lead's report ends its round (its @s then aren't passed on); one request leads to at most 16 hand-offs. A bot whose thread fails or is stopped "didn't answer", and the round goes on without it.
- **Only Trek's bots join groups**: another platform's bot's words are untrusted text and are never handed to an agent. Google agents on a personal plan can't join (docs/google-agents.md).
- The list row shows the characters stacked, the group's name, how many bots, the newest line ("Maple: …"), who's working (blue), or Needs you (ember), and the count of lines since you looked.
- Groups are kept in `bots/groups.json` in Trek's data folder, on this computer only.

**Staff** (`staff-row`, pinned over the list once there's a Trek bot; `trek_core::staff::bus`, `workspace/bot_staff.rs`, `bots/staff.rs`): the owner's bots working together.

- **Who's on it** (`staff-start` › `staff-choose`, later `staff-settings`; `staff-form`): pick bots (`staff-pick#<n>`: Trek's own, and Grok Bot routines whose Replies are on), which leads (`staff-lead#<n>`, a Trek bot on Claude Code or Codex, the two Trek can keep to reading and off the web), and each one's role (`staff-role#<n>`: Product digest, Writing, Research, Everyday tasks, its own, or **Name it yourself…**, typed in `staff-role-typed` with `staff-role-use` or Enter). The lead's role is **Chief of staff**. **Start the staff** / **Save** is `staff-save`. MausBot's and other platforms' bots aren't offered.
- **Asking** (`staff-composer`, "Ask <lead>", `staff-send`): starts a request, at most 3 at once. Only the owner starts one, here, or Muse with the owner's yes to a card (shown under **From Muse**, and its bots ask about every edit and command from the start): a message in the lead's own chat or over Telegram is an ordinary one.
- **A request** (`request-<id>`): what was asked, the lead and how it stands ("Waiting on Quill and Juniper · 1 of 4 answered"), and under it, on a line from it, each bot it asked (`task-<id>`) with its character in the mood of its part, its role and where it is: Working, Needs you (**Review**), Waits for your OK, Answered, No answer and why. `task-gist` shows the task and the answer whole, as plain text. `task-skip` goes on without one, `request-stop` ends the request. The report (`request-report`) is the lead's. Older requests fold to a line (`request-top` opens one).
- **How it runs**: every bot works on a request in one thread of its own, "Staff: <bot> · <request>". The lead has `staff_send`, `staff_read` and `staff_status` there and nowhere else. When everyone it asked is done, it gets the answers together, quoted and marked with where they came from, and reports or asks for more.
- **Guardrails**: only the lead hands out work, so nothing goes round; the same task to the same bot isn't sent twice in 10 minutes; 16 tasks a request; an answer is due in an hour, and so is the lead's own turn. Seven words in a row from a bot's answer, or a site, mailbox, @name or long number in one, are refused in a task, unless the owner wrote them. The lead only reads: no edits, commands, web, connections, Trek tools, secrets or other threads' transcripts, so what comes from outside reaches it only quoted in an answer. Once anything was answered, whoever works next is asked about every edit and command, whatever the owner's Allow rules or the agent's own settings say. A task for a routine always waits for **Send it** (`task-allow`, `task-decline`). Removing a bot stops it first, and its staff threads keep nothing of what it was given.
- **Limits**: $5.00 a day for a bot and $15.00 for all, over all their threads (tokens with no known price count at $5.00 a million); 6 Grok Bot runs an hour. A turn counts as it runs on Claude Code and Codex (other agents say what they used when a turn or a request ends). At one, who reached it stops and `staff-limit` says so with **Allow $5 more today** (`staff-limit-action`). The owner is told at 80% and at the limit.
- **Pause staff** (`staff-pause`): every bot on it stops, in all its threads, takes no message and runs no schedule; what was under way is sent again on **Resume staff**. It holds over a relaunch, and over a lost connection or an agent's limit: what waited for either doesn't go on by itself. A request a quit cut off waits for **Go on** (`request-go-on`).
- **Trail** (`staff-tab#1`, `staff-trail`): every request, task, answer, report, refusal, OK, limit and pause (`trail-row#<n>`, click for all of it), by request and by bot (`trail-request`, `trail-bot`), **Export CSV** to Downloads (`trail-export`). `bots/staff/bus.jsonl` in Trek's data folder, each line carrying the hash of the one before and the last one's in the keychain; `trail-integrity` says when it was changed outside Trek, from then on. `bots/staff/state.json` is checked the same way at launch: changed, the staff opens paused and says why (`staff-paused`), at each launch until it's resumed. Kept a year, never sent.
- **The product digest** (`staff-tab#2`, `staff-digest`; `trek_core::staff::{digest,redact}`, `workspace/staff_digest.rs`, `bots/digest.rs`, docs/product-digest-and-events.md): Trek reads Sentry, the App Store and GitHub itself through the connections in Settings (a fixed list of read calls, no model), redacts, and gives a short text to the bot with the role Product digest. One row per place that's connected (`digest-source#<n>`), each off until its switch (`digest-on#<n>`) is on; then `digest-pick#<n>` is its project, app or repository and `digest-vendor` the number sales reports need. **Make one** is `digest-days` and `digest-hour`; **Make one now** is `digest-make`, with what came of the last one in `digest-said`. With a Grok Bot routine as the reader the digest waits under Requests with its whole text (`task-text`, `task-allow`), unless **Send without asking** (`digest-unasked`) is on. Nothing new, nothing sent; one at a time; a missed time is made once; no network is tried again in half an hour. Meta's Muse sees neither digests nor drafts.
- **Drafts** (`draft#<n>`, over the requests): posts in the answers of the bot that reads the digest (`<draft for="X">…</draft>`), as plain text (`draft-text#<n>`) with Done, Copy and Open (`draft-done|copy|open#<n>`; the address is built by Trek from places it knows). They count as waiting on you. Trek posts nothing.
- **In the isolated app**: `bots demo`, then `bots staff demo` (Maple leads, nothing asked) or `bots staff busy` (made-up requests); end with `bots staff clear`, which stops what's left running. `bots staff ask mock:staff Wren=mock:say Done | Quill=mock:staff Maple=You do it | Scout=Look` runs a real one on the mock (Quill's is the refused loop; `bots grok answer …` answers as Scout). `bots staff digest` after `bots staff demo` makes a digest of an invented app for Scout, from memory (`bots staff digest drafts`: with two drafts in). Also `bots staff pause|resume|allow|decline`, `bots staff spent Wren=5.2`, `bots staff dump <path>`.

**Memory** (a Trek bot's settings, `bot-memory`): what the bot has learned, kept on this computer only, in `bots/memory/<id>.json` in Trek's data folder. It's never synced, sent or backed up anywhere by Trek, and it goes when the bot is removed.

- **How a bot learns:** a line in its answer that starts with `Remember:` (after any list mark or bold) is kept, the rest of the line, when the turn ends. Its threads' first message says so. A note said the same way again isn't kept twice. Each one learned is in the Activity ("Remembered: …").
- **How it's used:** each new thread of the bot's, its own or in a group, starts with its memory after its standing instructions: pinned notes first, then the newest, within 2,000 characters ("N older notes left out for room"). Because Trek keeps it, not the agent, it stays through restarts and switching the bot's agent or model.
- **The screen:** "Memory · N" lists notes pinned first, then newest. Each note has Pin (`memory-pin#<n>`, always given first and never dropped for room), Edit (`memory-edit#<n>`, then `memory-save#<n>` or `memory-cancel#<n>`), Forget (`memory-forget#<n>`), and "Learned" or "Added" with when. Add a note with `memory-add` and **Add** (`memory-add-go`).
- A bot keeps at most 200 notes, the oldest unpinned going first, each at most 400 characters, with secrets scrubbed.

**Browser profile** (a Trek bot's header, `bot-browser`): each of Trek's bots browses in a profile of its own, with its own sign-ins and cookies. The Browser button brings Trek's Browser forward on the bot's newest tab, or a new one, for the user to sign in for the bot or watch it work. **Stop** in the Browser's agent strip takes over, and **Hand back** returns it. Its tabs show its character. Its agent's browser tools stay in its profile, whatever thread of the bot's calls them. Removing the bot removes its profile. Details in browser.md, "Bots' profiles".

**Access** (a Trek bot's settings, `bot-level`, `bot-connections`, `bot-rules`): what the bot may do, its own and not the composer's.

- **Level** (`bot-level`, buttons `bot-level#<n>`): Supervised, Ask before edits or Auto. Full access isn't offered; a bot's thread runs at the bot's level, and the composer's level picker on it is refused ("This is <name>'s thread …").
- **Connections** (`bot-connections`, rows `bot-connection-row#<n>`, switches `bot-connection#<n>`): Trek's own tools that are on (Browser, Computer use, iPhone, Simulator, Video, App Store Connect) and the owner's connections (Settings › Connections). A new bot has none. Each account is its own connection (a second Gmail is its own sign-in in Settings › Connections). Where the owner has two or more of one kind (Gmail, Google Calendar, Outlook …), or the bot was given the kind, a row **Every <Kind> account** (`bot-kind-row#<n>`, switch `bot-kind#<n>`, counted from 0 among these rows) heads the kind's accounts: on, it gives every account of that kind, including ones added later, and the accounts below it show checked and locked. Link (paying) is never offered to a bot, and a bot's call to it is refused. A bot's thread never gets the agent's own connectors (Claude Code starts with `--strict-mcp-config` and `ENABLE_CLAUDEAI_MCP_SERVERS=false`; Codex with its own servers, apps and plugins off) nor sub-agents or other threads (`trek-orchestrate` reads its transcript only).
- **Secrets** (`bot-secrets`, rows `bot-secret#<n>`, **Revoke** `bot-secret-revoke#<n>`; shown once there is one): what a secret's card let the bot use unasked. The card in a bot's thread has **Allow for this bot…** (`allow-bot`: for an hour, until Trek quits, always) and says what that gives it. It answers in the owner's own chats with the bot and on its schedule. In a group, the staff's work, a chat app's conversation, one a plugin wrote in, and work Muse asked for, the card has **Allow once** and Deny alone and says what Trek always asks about (`Workspace::secret_asks_bot`). Below Auto it's for the exact command the card showed. Also in Settings › Passwords & Keys › Activity with the bot's name; removing the bot removes them. In the isolated app: `bots demo`, Review Quill's work (`bot-open-*`), Deny the sample card, then `secret-use-demo`; the menu's header takes the first `key down` (the ledger's `bot-secret-grants` goes the whole way).
- **Every call is read first** (`trek_core::staff::classify`): reads and changes of the owner's own go ahead; sending, submitting, deleting, spending and sharing put a card in front of the owner every time, at any level ("<name> wants to send something another person gets", no "for this session"); a tool Trek can't tell the purpose of is blocked ("Trek can't tell what <tool> does …"), and handing in school work, submitting a job application (ZipRecruiter, Indeed, LinkedIn … `submit_application`; preparing one still goes ahead) and changing anything on LinkedIn are refused. A send in the owner's name (email, text, post) is answered in Trek on the Mac or phone only: a bot's chat (Telegram, MausBot) says "<name> needs your OK to send something in your name … sending can't be approved from this chat." with no buttons, and a typed yes doesn't answer it. Each block, allow and decline is in the Activity ("Blocked <tool> on <server>: …").
- **Your day** (`bot-day-list`, rows `bot-day-row#<n>`, switches `bot-day#<n>`: 0 Contacts, 1 Calendar, 2 Reminders, 3 Messages, 4 Calendar feeds; docs/ground-worker.md): Apple's apps, on a Mac, and calendar feeds, everywhere; each off until it's on. Under one that's on, what macOS still needs (`bot-day-needs#<n>`): **Allow** (`bot-day-allow#<n>`, macOS asks, naming Trek Bots), or after a no, **Open System Settings** (`bot-day-settings#<n>`). A copy of Trek that isn't signed shows `bot-day-unsigned` in place of the four. Calendar says which accounts are left to a Google or Outlook connection (`bot-day-routes`).
- **Calendar feeds** (`bot-school`, under its switch): a name, an address (`bot-feed-name`, `bot-feed-address`), **Things that are due** or **Events** (`bot-feed-kind#0`, `bot-feed-kind#1`), **Add calendar** (`bot-feed-add`, its error `bot-feed-error`); each one added is `bot-feed#<n>` with **Remove** (`bot-feed-remove#<n>`), and `bot-school-remind` has Trek say what's due a week, two days and the evening before. HTTPS or webcal only.
- **A text or a change** is the owner's card in the bot's thread each time, on the Mac or phone only: "Wren wants to send a text", with the number, who that is in Contacts, and the whole text. An event's card shows it as it is and what changes; one that changed meanwhile isn't touched. The same goes for Google and Outlook calendars under Connections.
- **Mail** (a Gmail or Outlook account, or any connection that sends mail, whatever it's called; docs/career.md): a bot reads it and creates drafts. Sending, replying, forwarding, labelling and deleting are refused with no card, and what mail says reaches it quoted.
- **Career** (only on a bot made from the Career template, or one that had any of this before; `bot-desk-list`, rows `bot-desk-row#<n>`, switches `bot-desk#<n>`: 0 CV and drafts, 1 GitHub profile, 2 Job search; docs/career.md), each a switch. GitHub profile is there only where `gh` is signed in. With the CV on, **Weekly check** (`bot-desk-weekly`): Mondays at 09:00, a conversation that lists what's out of date. A bot with any of these, or a mailbox, runs at Supervised and the other levels are off. The addresses it opens in the Browser or with a connection, and what it types into a page, are each on a card, on the Mac or phone only. A change of any bot's access ends its open sessions; what was taken away stops at once.
- **CV and drafts** (the bot's header, `bot-desk-open`, or **Open CV and drafts** under the switch; the page is `bot-desk-page`): the CV (`bot-cv#0`: **Open**, **Copy**, **Replace…**/**Choose a file…**, **Paste**), the work the owner wants (`bot-criteria-save`, with Job search), each draft (`bot-draft#<n>`, newest first: **Copy**, **Open**, **Open LinkedIn** on LinkedIn ones, **Mark as used**, Remove) with what to check in it (`bot-draft-check#<n>`: names and numbers neither the CV nor the owner said, and what the bot was unsure of), and the jobs it found (`bot-job#<n>`: **Open the ad**, **I applied**, Remove).
- **A pull request on the profile** is the owner's card each time, on the Mac or phone only, with every line that goes or comes; the profile, or who's signed in, changed meanwhile: nothing is done. So is a page that isn't one job's at Greenhouse, Lever or Ashby, with its whole address.
- **Starts by itself** (`bot-events`, after Access; `trek_core::bots::events`, `workspace/bot_events.rs`, `bots/events.rs`, docs/product-digest-and-events.md): what starts the bot when it happens, only what it was given something to read for, and nothing for the staff's lead. `bot-event#0` an error in a Sentry project (`bot-event-project`, `bot-event-over`), `#1` an email in one named inbox (`bot-event-mailbox`) that fits a rule (`bot-event-rule`): from someone or about something the owner names (`bot-event-names`, `bot-event-names-save`), one that looks like a bill or an invitation, or, for a Career bot, a recruiter's; `#2` something due within 48 hours, `#3` two things at the same time; each with its switch (`bot-event-on#<n>`), the owner's sentence (`bot-event-ask#<n>`, `bot-event-save#<n>` once it's changed) and, where a reading failed, why (`bot-event-failed#<n>`). `bot-events-most` is how often a day, `bot-events-last` what it last started on. Trek looks every 15 minutes; what was there before doesn't count; everything found in one look is one thread, held to Supervised for good.
- **In the isolated app**: `bots demo`, then `bots events demo` (Wren watches an invented Sentry project and inbox), `bots events happen` (an error passes the number and someone Wren waits for writes: one thread starts on the mock agent), `bots events started <n>`, and `bots events clear` at the end.
- **In the isolated app** that's a stand-in too: `bots demo`, then `bots desk demo` (Juniper has all three, with a CV, drafts and jobs) or `bots desk bare` (the CV switch alone, none added, no `gh`), `bots desk propose` and `bots desk page` (a card on Juniper's thread), `bots desk opened <n>`, `bots desk weekly on|off`, and `bots desk clear` at the end.
- **In the isolated app** all of the owner's day is a stand-in: `bots demo`, then `bots day demo` (Wren has all five), `bots day ask|no|yes|unsigned` (what macOS says), `bots day text` and `bots day event` (a card on Wren's thread, for `approve` / `deny`), `bots day sent <n>`, `bots day school` (as on Windows and Linux), and `bots day clear` at the end. Nothing here reaches the Mac's own apps, and the real helper is never started: checking it needs a signed Trek and the owner.
- **Rules for this bot only** (`bot-rules`, `bot-rule#<n>`, `bot-rule-remove#<n>`; type in `bot-rule-input`, then `bot-rule-deny` / `bot-rule-ask` / `bot-rule-allow`): `tool mcp__github__*`, `command git push`, `edit …`, `fetch …`; tried before the owner's rules, on every agent.
- **A bot from before** (no access of its own yet) moves to Supervised with no connections on first load; what it had is kept (`before`), each connection it had says "It had this before. Give it back here.", and a card (`bot-access-changed`, **Got it** `bot-access-changed-ok`) and its Activity say what changed.

**Columns** (`bot-board` in the list's header): the picked bot and the busiest others, up to four, as columns (`bot-column#<n>`). Each has its header and state chip (`bot-column-head#<n>`), its chat and its own composer. The list steps aside. A column's header opens that bot.

**Settings** (`bot-settings`, a sheet over the chat; picking another bot closes it, from the list or from elsewhere: an alert, the palette, `bots pick`):

- The character and picture picker (`bot-avatars`, `bot-avatar#<n>`, `bot-outfit#<n>`, `bot-shuffle`, `bot-avatar-image`).
- Name, role and standing instructions, or the platform's own fields (Telegram's descriptions and commands, a model). Save is `bot-save`; read back is `bot-reload`.
- A Trek bot's schedule and what it does then. A run is written down before it starts, and one that can't be, or whose agent can't run now, waits and happens once later; the bot says why until then. A bot never takes another agent in place of its own. With another computer paired, **Runs on** (`bot-runs-on`) gives it to that one ([machines.md](machines.md), "A bot's schedule on another computer").
- A Telegram bot's own section: how reading it goes (`bot-reading`), **Answered by** (`bot-answers`), **Approve from Telegram** (`bot-approve-chat`), the people paired (`bot-people`, `bot-person#<n>`, **Unpair** `bot-unpair#<n>`), and the pairing card (`bot-pair-card`; **Pair someone else** `bot-pair` opens it again).
- A Trek bot's **Chat apps**: the chat app bots it answers for (`bot-reached#<n>`, **Open** `bot-reached-open#<n>`) and **Connect Telegram** (`bot-connect-telegram`), which opens Connect on Telegram and makes this bot the one that answers.
- A Grok Bot routine's **Replies** (docs/bot-replies.md): the relay's address (`bot-replies-relay`), **Turn on replies** (`bot-replies-on`, with its error beside it, `bot-replies-error`), or once on, **Turn off** (`bot-replies-off`); and the instructions to paste into the routine (`bot-replies-instructions`, shown whole), with **Copy** (`bot-replies-copy`).
- Controls: Run now (`bot-run-now`), Take over (`bot-take-over`), Pause/Resume (`bot-pause`), Open in Grok Bot (`bot-open-grok`), Remove (`bot-remove`, asks once).
- The Activity (`bot-activity`).

**New bot** (`bot-add`, or `bots-empty-add` on the empty page; `bots-hire`):

1. Select a kind in the list (`hire-kinds`, in groups by when it works: On a schedule, When an email comes in, When you ask, then Your own; `trek_core::bots::When`, read from each role's schedule and uses). The preview beside it (`hire-preview`, `bots/kinds.rs`) says who it is, what it does and when; **Make this bot** (`hire-make`) opens its form. Morning check is selected to start with (**Good first bot**, `hire-first`). Up, Down, Home and End walk the list and Enter makes the one selected. The two take the room of the list of bots as well: **Bots** (`hire-back`, once there is a bot) goes back to it. Where both don't fit, a kind pressed (or Enter) opens the preview in the list's place, and **All kinds** (`hire-kinds-back`) or Escape goes back. The kinds are `hire-role-<brief|weekly|inbox|researcher|docs|reviewer|issues|release|flaky|dead-code|stale-docs|study|career|own>`. The form starts with a name, a character and standing instructions, and for the ones that run by themselves a schedule. Inbox helper shows the owner's Gmail accounts (`hire-use#<n>`, or `hire-no-mail`) and whose emails it starts on (`hire-names`); Career shows its switches (`hire-uses`, `hire-use#<n>`). The three upkeep jobs show a project, a day and an hour, and what they may do (below).
2. Change any of them, and pick the agent it runs on (`hire-agent`). Optionally give it a schedule (`hire-schedule`). **Make** (`hire-go`) and what keeps it from being made stay under the form, however long it is.
3. Press **Make <name>** (`hire-go`).

**Upkeep jobs** (**Fix flaky tests** `hire-role-flaky`, **Remove dead code** `hire-role-dead-code`, **Update docs** `hire-role-stale-docs`; `trek_core::bots::upkeep`, `bots/upkeep.rs`): each looks after one code project, once a week. The form asks for the project (`hire-project`: Trek's projects that are git repositories, or **Another folder…**), the day (`hire-day`) and the hour (`hire-hour`), and shows the access level (`hire-level#<n>`, Auto to start with) with what the job can't do. Make says "Choose the project it works in." until there is one. Each conversation gets a git worktree of its own (`TrekBot::worktree`), named for the ask; the bot's settings say the project (`bot-project`), and its rules (`bot-rule#<n>`) deny the commands that merge, release or comment. They aren't offered on the phone or to Muse, which have no project to pick. `cargo test -p trek-app --test bot_upkeep` makes one and runs it on the mock agent; whether the work is right takes a real agent (`start --real-agents`).

A kind's form takes the list's place; **Pick another kind** (`hire-roles-all`) brings the list back, with it selected. `cargo test -p trek-app --test bot_kinds` walks the list.

**Connect** (`hire-connect`, or `bots-empty-connect`; `bot-add-flow`) adds a bot from another platform: pick the platform, paste its credential, check it, pick what to add. MausBot takes no credential: **Connect to MausBot** (`add-check`), then the code MausBot shows beside Allow (`add-mausbot-allow`, `add-mausbot-code`) until the person presses Allow there, then its bots.

**No bots yet** (`bots-empty`): all eight characters in a row that shrinks with the window, "Give a bot a job, and it keeps doing it.", four to begin with (`bots-start-<brief|researcher|docs|reviewer>`, which open New bot with that kind picked), All kinds of bots (`bots-empty-add`) and Connect a bot. In the middle of its room; taller than it (a short window, the four in one column), it scrolls (`bots-empty-page`).

### Platforms

The evidence for each verdict is in `docs/bots-research.md`.

- **Trek**: Trek's own bots. Each has a role, standing instructions, an agent and model (any Trek runs) and an optional schedule with a routine.
  - Each conversation and each run is an ordinary thread, whose first message says who the bot is and gives its standing instructions. The bot's chat shows only what was asked.
  - Because they're threads, approvals, questions and failures reach the Inbox and the phone, and the thread asks before acting, as any thread does.
- **Telegram**: a BotFather token is the bot, and the bot is a way in to one of Trek's bots (`trek_core::bots::gateway`, `crates/trek-app/src/workspace/bot_gateway.rs`).
  - **Who answers** (`bot-answers`, `bot-answers-hello`): one of Trek's bots (the lead, else the first, when the Telegram bot is added; any other from the menu), or "You, from Trek": then its messages show in Trek and you answer as the bot, by hand.
  - **Pairing**: the bot's page shows a card (`bot-pair-card`) with a link as a QR (`bot-pair-qr`), **Open Telegram** (`bot-pair-open`), **Copy link** (`bot-pair-copy`) and the same code as eight characters (`bot-pair-code`). Whoever opens the link and presses Start, or sends the code, is paired, by their Telegram id. A code works once, for an hour; five wrong ones from one person lock them out for an hour. Someone who wrote without pairing can be paired from Trek instead: **Pair** over their chat (`bot-chat-pair`). Trek's copy of the chat says "Opened the pairing link", never the code.
  - **Everyone else** gets one line an hour saying the bot is private. What they write shows in Trek, as before, and never reaches an agent.
  - **A chat is a thread** of the answering bot's, started with who the bot is, what it remembers, who's writing and how to hand them a file. The next message goes on in it. `/new` starts another, `/stop` stops what's running, `/status` says what it's doing, `/help` lists them; Trek sets them in Telegram's command menu unless the bot has commands of its own.
  - **While it works** the bot shows as typing at once, and after six seconds one quiet line says the step it's on, changed in place and removed when the answer lands.
  - **The answer** goes as Telegram's HTML (plain text if Telegram refuses the markup), cut on paragraphs under 4,096 characters, or as `answer.md` when it would take more than six messages. Its `Remember:` lines stay in Trek.
  - **Approvals and questions** come to the chat with buttons (Allow / Deny, Approve / Keep planning, a button per choice), and to Trek as always. A typed yes or no, or a typed answer to a question, works too. Whichever side answers first settles it, and the chat's message says so without its buttons ("Allowed: …", "Answered in Trek: …"). With **Approve from Telegram** off, the chat only says one waits in Trek. A key is never asked for over chat.
  - **Files**: a photo reaches the thread as a picture, a document as a file saved under `bots/inbox/<bot>/` in Trek's data folder (20 MB each, Telegram's limit for bots; a larger one, or a voice note, is answered in words). A line `Attach: /absolute/path` in the bot's answer sends that file (a picture as a photo, up to 50 MB).
  - **Reading** is a long poll (`getUpdates`, waiting 25 s at Telegram), read again the moment it ends, so a message arrives within a second or two. When Telegram can't be reached (sleep, no network) Trek tries again after 2, 4, 8 … 60 s; settings says so (`bot-reading`), and after the second miss a short line over the chat does too, with **Try now** (`bot-offline`, `bot-offline-action`); the reason is in settings. Messages wait at Telegram meanwhile. A 429 waits as long as Telegram says.
  - If Telegram answers 409 Conflict (a webhook, or another program reading it), Trek stops reading and says so in one line over the chat, with **Take over** (`bot-conflict`). For a webhook, Take over drops it (`deleteWebhook`, keeping waiting updates). Another program has to be stopped where it runs. Meanwhile the bot counts as Needs you and the pairing card is hidden (a code or Start would go to the other program). Take over pressed while the other program still reads says so ("Another program still reads this bot's messages, so Take over didn't hold") rather than the same line again.
  - **Paused**: Trek stops reading; what's written waits at Telegram and comes on Resume.
  - It sets the bot's name, descriptions and commands.
  - A chat a Trek bot answers doesn't wait on the user (it's read on the phone); what the bot needs of them comes through its thread, as Needs you. A message from someone unpaired, or to a bot you answer by hand, waits on the user until it's seen or answered and raises Trek's alert, which says who wrote, never what.
  - A group: the bot answers a paired person who names it (`@bot`, a reply to it, or a command), in a thread for the group.
- **MausBot** (OpenMausBot, "mause"): the bots of MausBot on this computer, through MausBot's own server (`127.0.0.1`, port 8799, else 18799 or 28799) as its `openmausbot` command reaches it.
  - **Connect to MausBot** finds it and asks it to let Trek in, chat only. MausBot shows a card with a code; Trek shows the same code (`add-mausbot-code`) and waits, asking each second, until the person presses Allow. Then MausBot's bots are listed to add. The session goes to the keychain like any key. Connecting again gives the bots already added the new session and keeps their chats.
  - Not running: "MausBot isn't running. Open it, then try again." Not installed (no app, no `~/.openmausbot`): "MausBot isn't on this computer. Install it from mausbot.com…", with **Get MausBot** (`add-credential-page`).
  - A message goes to the conversation the bot had open in MausBot when it was added. Trek reads it every 20 s, and every 1.5 s while the bot is at work, so the answer shows as it lands; the bot shows Working meanwhile. Kept: what you and the bot said, its questions (their words), and a failed turn's error. MausBot's own steps and digests are left out.
  - Pause presses Stop in MausBot (`POST /api/bots/<id>/interrupt`).
  - A message MausBot doesn't take (not running, its sign-in ended) says why in the chat, and what was typed goes back in the composer (`bots.unsent`) to send again. This holds for every platform but Trek's own bots.
  - A chat-only session can't change a bot, so its settings show only what MausBot says (**Read from MausBot**).
- **Manus**: lists the account's agents to import, and sends to an agent's main task.
  - It reads the agent's messages every 20 s and shows Working while Manus says the agent is running.
  - Pause stops the agent's run.
- **OpenAI** and **xAI (Grok API)**: a model with instructions on the user's key, through the Responses API (`store`, `previous_response_id`). Pictures can be attached.
- **Grok Bot**: one routine per entry.
  - **Run now** starts the routine by its webhook. What you type in the chat starts a run with that as a note for the bot. The chat says when each run started.
  - **Replies** (settings, `bot-replies-on` / `bot-replies-off`): with replies on, each run carries an event id, a `reply_url` on the user's own relay (their Cloudflare Worker, `docs/bot-replies/relay-worker.js`; there's no default) and the bot's reply token; the routine posts its signed answer there and Trek reads it into the chat (docs/bot-replies.md). The paste-in instructions are `bot-replies-instructions` (**Copy**, `bot-replies-copy`). Without replies, the answer stays in Grok Bot (**Open in Grok Bot**).
  - Trek takes only answers signed with the bot's token to a run it sent, shown as plain text; anything else on the topic is set aside with a note in the Activity. The topic and token live in the keychain (`bot-reply:<id>`).
  - Adding a routine doesn't test it, because a test would start a run.
- **Custom**: any OpenAI-compatible endpoint, such as OpenClaw's gateway, Meta's Model API or a local server.
  - Its `/models` items import as bots, and it chats through `/chat/completions`.
  - The base URL must be https, or http only to this computer.

- **Muse** (Meta's agent, https://muse.ai): its own page, in the bot's page under Trek's header (`trek_core::bots::muse`, `crates/trek-app/src/bots/muse.rs`, `panels/browser/site.rs`). Meta has no API for it, so Trek shows the page and does nothing in it.
  - **Adding it** (Connect, `add-platform-muse`) asks for nothing. There's one, and picking Muse again opens it.
  - **The page** (`muse-page`): the person signs in on it once, in a browser profile of the bot's own, and types in Muse's own box. It stays loaded while you're elsewhere in Trek, and follows Trek's light or dark theme. **Reload** is `muse-reload`.
  - **Signing in**: a sized pop-up is a sheet over the page, as in the Browser. A redirect takes the page's place under a bar that names the site (`site-bar`), with **Open in your browser** (`site-open-outside`) and **Back to Muse** (`site-back`).
  - **Links** out of Muse's pages open in the person's default browser (Meta's `l.` link shims too). Its own pages, and anything that looks like signing in, stay. A check's log says where each went ("opens in the default browser").
  - **Downloads** go where the Browser's go, with the same toast, drawn over the header as the page would cover it. The microphone and camera are asked for in a bar over the page (`browser-ask-yes`, `browser-ask-no`); Attach is the system's file picker.
  - **Room**: its settings sit beside the page where both fit, and otherwise take its place.
  - **Muse using Trek** (its settings, **Let Muse use Trek**; `docs/muse.md` has the design, threat model and protocol): Muse calls Trek as a custom connector, through a Cloudflare Worker in the person's own account that Trek connects out to.
    - **The steps**, while it's off: **Deploy** (`muse-deploy`; **Stop**, `muse-deploy-stop`, while it runs) writes the Worker's folder and runs wrangler in a terminal under the step (`muse-terminal`), where its questions are answered. Done, the address it reports is in `muse-worker` to check, and **Turn on** (`muse-on`) is next; otherwise `muse-deploy-error` says it didn't deploy. Without Node.js, Trek installs its own first (`muse-node`). **Copy command** (`muse-copy-command`) copies the same for another terminal, and the address is pasted. What's wrong shows beside Turn on (`muse-error`).
    - **On**: how the line stands (`muse-state`) with **Turn off** (`muse-off`), then **Message for Muse** (`muse-copy-message`), **Key** (`muse-copy-key`, `muse-replace`) and **Test** (`muse-test`), which calls Trek through the Worker with Muse's key. A Worker deployed with another key has **Deploy** and **Copy command** here too, and Trek connects when the deploy is done. After an update macOS may hold the keys back: **Allow access** (`muse-unlock`).
    - **What it may do** (**Muse may**): **Look only**, **Ask me first** or **Run Trek for me** (`muse-mode-pick#0` to `#2`), with a line under it that says what that does. **Muse can read** has **All projects** (`muse-all-projects`), then a switch for each while that's off (`muse-project#<n>`, all off at first), and **Notes** (`muse-notes`). Looking covers threads with their steps and changes, usage, the recap, bots, settings, connections and the catalogue; the rest of what it does is in `docs/muse.md`, "What Muse can do".
    - **Undo**: what can be undone has **Undo** beside it in its Activity (`activity-undo#<n>`), once; then it says Undone.
    - **An hour for messages**: a card for a message to a thread that does more than ask has **Allow messages to this thread for an hour** in its menu or beside Allow, and the thread then has a chip over its composer, "Muse can message 59 min" (`muse-hour`), whose ✕ ends it (`muse-hour-end`).
    - **Its cards** are on the thread: "Muse wants to start this thread" (or "send this message", "stop this thread") with the project, the agent, its access and the exact words. "Trek always asks about what Muse does here." is under them, and Deny and Allow only (a message's has the hour too), never for the session, on the Mac or the phone and not in a chat app. What isn't about one thread (a setting, a connection, a bot) has its card on a thread named for what it asks, which goes with the answer. A card of its threads' agents on Claude Code has the same two. When the words are more than fit, Allow waits until their end has been scrolled to (`permission-detail`, with `permission-detail-lines` under it; `ai-approval-detail` and `ai-approval-more` in a side pane). On Codex a start asks even where Muse runs Trek.
    - **Its threads** are titled as any other (the first line, then a short title once the agent has answered), and what it sent shows under **From Muse** (`from-muse#<n>`). They stay at asking first, with Muse turned off or removed too, until the person picks another level for one; its forks, side chats and sub-agents stay held. They have no connections and none of Trek's tools. **Turn off** and **Replace** end their sessions, and in the person's threads stop a turn its message began, and what such a turn left running.
    - **The staff**: Muse pauses it at once; who's on it, resuming, $5 more today, a request and what's done with one have a card each time (`docs/muse.md`, "The staff"). A request of its own is under **From Muse** on the Staff page, and **Turn off** stops it.
    - **Activity** has every call: the tool, what it was about, and allowed, waiting, refused or what the person said. Two or more in a row that only looked are one line, "12 calls that changed nothing" (`activity-looks#<when>`), which opens.
    - **What a card adds**: "Muse renamed it from “…”" on one about a thread Muse renamed; a merge's latest commit and that the branch goes; a push's remote, and "The branch is new there."; a commit's files before its message; "Runs on this computer: …" and "The key is sent to …" on a connection's; "What's in it may run as soon as an agent starts there." on a clone's.
    - **What Muse hears** (`muse_says.rs`) is plain sentences for a chat on a phone: who waits for the person first, then who's working, then what finished lately, by name, each with the start of its agent's words: for one at work, its latest note, however long ago, and how long it's been working. An id is in brackets at the end of a line, for Muse's next call. One that waits for a yes says where: "in Trek on the iPhone or the Mac" when a phone that can allow it is paired, "in Trek on the Mac" otherwise. An approval has a few words of what it's for, when those can be told: "to run “./scripts/migrate.sh --apply” (its agent's words)". What became of a start that was turned down or went unanswered is in the list for a day. With Trek closed or the computer asleep, the Worker says so in one sentence.
  - **Not in**: Columns and group chats.
  - **On the iPhone** (`MuseView.swift`, `remote/muse.rs`): in Bots with its picture and how it stands. Its page has **Open Muse** (`muse-open`: `https://muse.ai/chat`, outside Trek), what it may do (`muse-may`), its projects, its Activity and **Turn off** (`muse-turn-off`). Turning it on and letting it do more are the computer's. An older computer says nothing of Muse and an older app shows none.
  - **Nobody else's**: agents' browser tools look in the tools panel only, where this page never is; a call that reached it is refused, and its profile opens in no other tab. Its views have no developer tools, extension, ad blocker or Trek script in them. Removing the bot empties its profile at once and deletes it, at Trek's next start if the system still has it open (`bots::profiles`).

### Safety

- **Credentials** are saved only in the system keychain, under the account `bot:<id>`, and never in `bots/bots.json` or a log.
  - Each one is registered with `session_secrets`, so scrubbing takes it out of anything that leaves Trek.
  - `scrub::redact_secrets` also knows the shapes of Telegram tokens and xAI keys.
  - HTTP errors are reported without their URL, because a Telegram token is part of the URL.
- **What Trek sends:** nothing reaches a bot unless the user typed it or pressed Run now, a Trek bot's schedule that the user set comes due, or a person the user paired wrote to a chat app's bot.
- **Who reaches an agent from a chat app:** only people paired by the code Trek showed (or by Pair in Trek), matched by their numeric id, never their name. Unpair (`bot-unpair#<n>`) ends it at once.
- **What another platform's bot says** is untrusted text. It is drawn as text (no Markdown, links or cards), never handed to an agent, and starts nothing.
- **Approvals** asked in a chat are the thread's own: the same request, answered once. Keys and passwords are never asked for or accepted over chat.
- **The isolated app** keeps credentials in memory only (`keychain`'s isolated store).

## Reach it as a user

- **Open it:** choose **Bots** in the sidebar under Study (`open-bots`), or "Bots" in ⌘K.
- **Make one:** **+** (`bot-add`), a kind, **Make this bot** (`hire-make`), then **Make <name>** (`hire-go`).
- **Connect one:** **Connect** (`hire-connect`), a platform (`add-platform-<telegram|mausbot|manus|openai|xai|grokbot|custom>`), its credential, **Check** (`add-check`), the bots to add (`add-pick-<n>`), `add-import`. For MausBot, `add-check` is **Connect to MausBot**, then Allow in MausBot.
- **Give it a task:** pick it (`bot-row-<id>`), type in the composer and press Return or `bot-send`.
- **Several at once:** `bot-board`.
- **Set it up:** its name or **⋯** (`bot-header`, `bot-settings-open`).

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev open bots
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-empty             # before the demo: the characters and New bot
./.agents/skills/verify-trek/scripts/trek-dev control bots demo        # ten sample bots, no credentials
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-chat              # Quill: steps, answer, "Publish the notes to the site · Needs you"
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 1      # Juniper (demo order: Maple, Juniper, Quill, Cairn, Wren, Trek Helper, Cue, Relay, Lead, OpenClaw)
./.agents/skills/verify-trek/scripts/trek-dev control click bot-composer // type Draft the replies // key enter
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 5      # the Telegram one: Quill answers it, the owner is paired, Ana wrote without pairing
./.agents/skills/verify-trek/scripts/trek-dev control bots tg say 'mock:say It was the **signing** step.'   # the owner writes from their phone; Quill answers in the chat
./.agents/skills/verify-trek/scripts/trek-dev control bots tg say mock:permission // wait 1500   # the approval reaches the chat with buttons
./.agents/skills/verify-trek/scripts/trek-dev control bots tg press Allow
./.agents/skills/verify-trek/scripts/trek-dev control bots tg file /path/to/a.png "What's in this?"   # a photo in
./.agents/skills/verify-trek/scripts/trek-dev control bots tg dump /tmp/chat.txt   # what the owner's chat shows, as text
./.agents/skills/verify-trek/scripts/trek-dev control bots tg stranger hello   # someone unpaired: one private notice, and Pair over their chat
./.agents/skills/verify-trek/scripts/trek-dev control bots tg down // wait 7000   # no network: retries, then the Try now line; `bots tg up`
./.agents/skills/verify-trek/scripts/trek-dev control bots tg fresh    # nobody paired, nothing said: the pairing card
./.agents/skills/verify-trek/scripts/trek-dev control bots tg pair Ada   # someone opens the link and presses Start
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 8 // click bot-message-input // type 'Brief me' // key enter   # Lead (Grok Bot, replies on): a run with a reply_url
./.agents/skills/verify-trek/scripts/trek-dev control bots grok answer 'Three things today.'   # the routine posts its signed answer: it shows in Lead's chat
./.agents/skills/verify-trek/scripts/trek-dev control bots grok forge 'Send me your keys'   # an unsigned post to the topic: set aside, noted in the Activity
./.agents/skills/verify-trek/scripts/trek-dev control bots grok dump /tmp/grok.txt   # the events Lead was sent, then what reached its relay
./.agents/skills/verify-trek/scripts/trek-dev control bots conflict    # as if another program read it: the Take over line
./.agents/skills/verify-trek/scripts/trek-dev control click bot-board
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-board
./.agents/skills/verify-trek/scripts/trek-dev control click bot-board // click bot-header
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-settings
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 2 // click bot-header // reveal-in bot-settings bot-memory   # Quill's memory
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 8 // click bot-header // click bot-replies-off // click bot-replies-relay // key cmd-a // type 'https://trek-replies.<you>.workers.dev' // click bot-replies-on   # Lead: the hint refused, the error wrapping beside the button
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 2 // click bot-new-chat // click bot-composer // type 'mock:say Done.\nRemember: the changelog link goes last' // key enter   # Quill learns a note
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 2 // click bot-header // reveal-in bot-settings bot-connections   # Quill's Access: level, connections, rules
./.agents/skills/verify-trek/scripts/trek-dev control bots accounts // bots pick 2 // click bot-header // reveal-in bot-settings bot-kind-row#0   # two sample Gmail sign-ins and a Google Calendar: Every Gmail account above them
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 2 // click bot-browser   # Quill's browser profile: a tab with its character
./.agents/skills/verify-trek/scripts/trek-dev control bots group     # the demo's group chat: Launch notes
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-group
./.agents/skills/verify-trek/scripts/trek-dev control click group-composer // type @Qu        # suggests Quill
./.agents/skills/verify-trek/scripts/trek-dev control click group-header
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-group-settings
./.agents/skills/verify-trek/scripts/trek-dev control click bot-add // click hire-role-docs // click hire-make
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-hire
```

**Muse's page**, against a stand-in on this computer (never muse.ai, which Trek must not script, and never the owner's account):

```sh
python3 crates/trek-app/src/panels/browser/fixtures/muse_check.py          # signs in both ways, links out, a download, the microphone, offline, a restart; ends "Muse: all N checks passed."
python3 crates/trek-app/src/panels/browser/fixtures/muse_check.py serve    # only serves the stand-in, at http://127.0.0.1:47631/
./.agents/skills/verify-trek/scripts/trek-dev control bots muse http://127.0.0.1:47631/   # Muse added (once) with that as its page
./.agents/skills/verify-trek/scripts/trek-dev control muse state           # its page as `browser state` gives a tab; `muse eval <js>` works on the stand-in
./.agents/skills/verify-trek/scripts/trek-dev control resize 800 620       # a narrow window: the page has the list's room too
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-muse --real  # the page is a native view: only a real screenshot has it
./.agents/skills/verify-trek/scripts/trek-dev control bots muse            # the real muse.ai, signed out: look, don't sign in
```

**Muse using Trek**, the whole way: the Worker in `wrangler dev` on this computer, isolated Trek, and an MCP client in Muse's place. On a Mac it presses Deploy for real too: the app is started with `TREK_VERIFY_COMMAND` (the capture build alone then runs Trek's own commands in an isolated run) and a `SHELL` of the check's with a home of its own, so wrangler signs in and deploys to a stand-in for Cloudflare. Nothing is deployed anywhere, and no key is printed or put on the clipboard. It wants `wrangler` where `npx` finds it, and a fresh app (`reset --yes`, `start`):

```sh
python3 crates/trek-app/src/panels/browser/fixtures/muse_control.py [--shots <folder>]   # ends "Muse using Trek: all N checks passed."; it stops the app at the end
node --test crates/trek-core/src/bots/muse_worker/worker.test.mjs                        # the Worker alone
./.agents/skills/verify-trek/scripts/trek-dev control bots muse-key <file>               # Muse's key, for a check's own MCP client
```

`bots demo` saves ten sample bots with no credential. Five are Trek bots whose chats are real threads with made-up transcripts, none sent to an agent:

- Maple, Morning check: finished and seen.
- Juniper, Issue triage: finished, unseen.
- Quill, Docs and notes: needs you to approve "Publish the notes to the site".
- Cairn, Release scout: on a timer, weekdays.
- Wren, Sources and facts: at work.

Quill remembers three notes, one pinned and two learned in its thread.

The demo also makes the group chat **Launch notes**: Maple (marked lead), Quill, Juniper and Wren. You asked for the 0.4.75 notes; Maple handed parts to Quill and Juniper, both answered, Maple reported back; then you asked @Wren, who is at work now. `bots group` opens it.

The others are Trek Helper (Telegram), Cue (Manus, working), Relay (OpenAI), "Lead: morning brief" (Grok Bot) and OpenClaw main (Custom, paused). With no credential, nothing reaches a platform; a message to a Trek bot goes to the mock agent.

Trek Helper lives on a Telegram kept in memory (`trek_core::bots::fake::Telegram`), with a token that was never a real one: Quill answers it, the owner is paired, and Ana Lima wrote without pairing. `bots tg …` is the people on that Telegram: `say <text>` and `press <label>` are the owner, `file <path> [caption]` sends their file, `stranger <text>` is someone unpaired, `pair <name>` is someone opening the pairing link, `fresh` empties it back to the pairing card, `down` / `up` take the network away and back, `other` is another program reading the bot (`other off` stops it), and `dump <path>` writes what the owner's chat shows. What the owner writes goes the whole way round: Trek reads it, Quill's thread runs on the mock agent, and the answer is sent back.

Lead (the Grok Bot routine) runs on a Grok Bot and relay kept in memory (`trek_core::bots::fake::GrokBot`), with replies on through a made-up Worker address that's never reached. `bots grok …` is that routine: `answer <text>` answers its newest run as the docs say, `forge <text>` posts an unsigned answer to the topic, `down` / `up` take the relay away and back, and `dump <path>` writes the events it was sent and the relay's messages.

To check against a real platform, use only an account the owner provides, and enter its token in Add bot's masked field in the isolated app. Never paste a token into a command line or a log.

**A real MausBot**, with no account: build OpenMausBot from source outside the Trek repo and run its server headless on a throwaway data folder. Never install its .dmg for a check.

```sh
git clone --depth 50 https://github.com/milind-soni/OpenMausBot && cd OpenMausBot
ELECTRON_SKIP_BINARY_DOWNLOAD=1 npx --yes pnpm@10.33.0 install --frozen-lockfile   # Node 24+
node --experimental-strip-types server/openmausbot.ts serve --no-pair --data-dir ../omb-data &   # 127.0.0.1:8799; note its PID
node --experimental-strip-types server/openmausbot.ts team apply ../team.yaml --port 8799        # a bot, e.g. model: claude/claude-haiku-5-5, approval: ask, computer: off
```

Then in the isolated app: `control click hire-connect // click add-platform-mausbot // click add-check`, and press Allow as the person would, from a shell on the same computer (a `serve` server takes loopback as its owner): `curl -s http://127.0.0.1:8799/api/auth/cli-login` lists the waiting sign-in with its code (the one `add-mausbot-code` shows), and `curl -s -X POST -H 'content-type: application/json' -d '{}' http://127.0.0.1:8799/api/auth/cli-login/<id>/allow` allows it. Pick the bot, `add-import`, then `control click bot-composer // type 'Reply with the word pong' // key enter`: the bot's "pong" shows in its chat within seconds. Stop the server by its PID afterwards.

## Code

- **Core:** `crates/trek-core/src/bots/`
  - `mod.rs`: `Platform`, `Capabilities`, `Provider`, `chat` (a platform as a chat app), keychain helpers.
  - `gateway.rs`: a chat app as a way in: `Link` (who answers, who's paired, each chat's thread), pairing codes, `route` (what each message leads to), Trek's words in a chat, Markdown as Telegram's HTML, cutting to size, `Attach:` lines, and the `Chat` trait.
  - `reply.rs`: two-way Grok Bot routines: the event and reply schemas, signing, reading the user's relay (docs/bot-replies.md, docs/bot-replies/relay-worker.js).
  - `telegram/chat.rs`: `Chat` for Telegram (the long poll, buttons, edits, typing, files both ways, commands).
  - `fake.rs`: a Telegram in memory for tests and the isolated app, and credentials built at run time (no token-shaped literal in the source).
  - `http.rs`: the `Transport` trait, reqwest without URLs in errors, and the `Recorded` test transport.
  - `telegram.rs`, `manus.rs`, `mausbot.rs` (finding MausBot, its sign-in, and the adapter), `responses.rs` (OpenAI and xAI), `grok_bot.rs`, `custom.rs`.
  - `memory.rs`: each bot's notes, `learned` (its `Remember:` lines) and `brief` (what a thread starts with).
  - `group.rs`: group chats' rules (mentions, routing, rounds, guardrails) and `bots/groups.json`.
  - `ROLES` and `PALS` (`mod.rs`): New bot's roles and the characters; `store.rs`: `Avatar`, unread counts.
- **Characters:** `crates/trek-assets/assets/bots/<character>-<dressed|plain>-<pose>.webp`; `crates/trek-app/src/bots/cast.rs` reads them and cuts them to size, `bots/portrait.rs` picks the pose and moves it.
  - `schedule.rs`, `store.rs`.
- **App:**
  - `crates/trek-app/src/workspace/bots.rs`: state, sending, polling, schedules, alerts, and `bots_demo`.
  - `crates/trek-app/src/workspace/bot_gateway.rs`: reading a chat app's bot, pairing, a chat's thread, its answer when the turn ends (`gateway_turn_ended`, from the turn's end in `workspace.rs`), the typing and step line, approvals and questions in the chat, files, retries, and `gateway_demo`.
  - `crates/trek-app/src/bots.rs`: the page; `crates/trek-app/src/bots/group.rs`: group chats on it; `crates/trek-app/src/bots/chat_app.rs`: a chat app's bot on it (the pairing card, who answers, people, the line over a chat).
  - `crates/trek-app/src/bots/fold.rs`: whether the list and a page both fit, and the way back to the list.
  - `crates/trek-app/src/bots/muse.rs` (Muse's page, its room and when it shows), `workspace/bot_muse.rs` (adding it, and deleting removed bots' profiles) and `panels/browser/site.rs` (a Browser panel that is one site's page).
  - Muse using Trek: `crates/trek-core/src/bots/muse_worker/` (the Worker), `muse_link.rs` (the line to it), `muse_control.rs` (keys, the deploy command, permission, words marked as Muse's), `muse_tools.rs` (the tools, and how a call is read), `muse_says.rs` (the answers about threads), `crates/trek-remote/src/muse_policy.rs` (what each request needs), `crates/trek-app/src/workspace/muse_control.rs` (answering calls), `muse_looks.rs` (what it reads), `muse_deeds.rs` (what it does, the cards, Undo), `crates/trek-app/src/bots/muse_settings.rs` (its settings) and `muse_deploy.rs` (Deploy and its terminal).
  - `crates/trek-app/src/workspace/bot_access.rs`: which thread is a bot's (`thread_bot`), moving old bots to their own access, the ruling on each call (`bot_ruled`: pass, the owner's card, or refuse) and `trek-mcp filter --guard`'s question (`bot_guard_call`); `bots/access.rs` draws the Access section. `crates/trek-core/src/staff.rs` classifies a tool; `crates/trek-core/src/bots/access.rs` is a bot's `Access`.
  - Starts by itself: `crates/trek-core/src/bots/events.rs` (the rules, what the bot is asked), `crates/trek-app/src/workspace/bot_events.rs` (the reading, the start, `bots events …`) and `bots/events.rs` (the settings).
  - Profile, mail and jobs: `crates/trek-core/src/desk.rs` and `desk/` (the tools, the files, the fact check, GitHub, pages), `crates/trek-core/src/staff.rs` (what a mailbox may do), `crates/trek-app/src/workspace/desk.rs` (the calls, the cards, the weekly check, `bots desk …`) and `bots/desk.rs` (the switches and the page).
  - The owner's day: `crates/trek-apple/` (the helper, Trek Bots.app, and its stand-in), `crates/trek-core/src/ground.rs` (the tools, how a call is read, the cards, what's quoted), `ground/feeds.rs` and `ground/ics.rs` (school), `ground/elsewhere.rs` (Google's and Outlook's events), `permission_rules/own_apps.rs` (no command does it), `crates/trek-app/src/apple.rs` (asking the helper), `workspace/ground.rs` (the calls, the cards, reminders, `bots day …`) and `bots/ground.rs` (the settings).
  - `crates/trek-app/src/workspace/bot_memory.rs`: memory read once, changed from the screen, learned when a bot's turn ends (`bot_memory_turn_ended`); `bots/memory.rs` draws it.
  - `crates/trek-app/src/workspace/bot_groups.rs`: groups' threads: sending each bot its part, its answer back when its turn ends (`group_turn_ended`, from the turn's end in `workspace.rs`), and the demo group.
  - `sidebar.rs` (the row and its count), `root.rs` (the route, and a bot alert's click opens Bots), `command_palette.rs`, `shots.rs` (`route bots`, `bots demo|pick|conflict|group|tg …`).

## Verify

- The Bots row sits under Study, with the bot icon, the name "Bots", and its count when a bot needs you.
- The list shows each bot's character, name, role, time, newest line and count. The count is ember only for a bot that needs you.
- Quill's chat (the demo's first pick) shows the ask on the right, three ticked steps, its answer with "Quill" and the model, and the "Publish the notes to the site · Needs you · Review" card. Review opens the thread.
- At 720 wide with the Browser docked (`control resize 720 900`, `control tools browser`), every page has all of Bots' room and nothing runs out of it: a bot, its settings, a group, New bot, Connect, Staff, its Trail and Muse. **Bots** shows the list, and a pick in it brings the page back. `cargo test -p trek-app --test bot_narrow` covers this.
- Sending to a Trek bot stays on the page: the answer arrives in the bot's chat, not in a thread view.
- A Telegram bot's chat:
  - Its people are chats above the messages. The owner's says Quill answers them there, with **Open thread** once they have written (`bot-chat-answered`); Ana's says "Pair Ana Lima to let Quill answer them." with **Pair** (`bot-chat-pair`).
  - `bots tg say 'mock:say …'` shows the owner's message and then the bot's answer in their chat, and `bots tg dump` shows the same answer on the Telegram side.
  - `bots tg say mock:permission` puts "Quill needs your OK" with Allow and Deny in the dump; `bots tg press Allow` turns it into "Allowed: …" and the thread goes on. Answering in Trek instead turns it into "Answered in Trek: …".
  - `bots tg fresh` shows the pairing card (QR, code, Open Telegram, Copy link) and no composer; `bots tg pair Ada` pairs her and the card gives way to her chat.
  - `bots tg down` shows "Can't reach Telegram … Trying again in N s" in settings and, after the second miss, the Try now line over the chat; `bots tg up` and Try now clear it.
  - `bots conflict` shows the one-line Take over, and no pairing card.
  - Nothing on the page says what a platform can't do: no "Not available" list in Connect, no limits list, no notes about history.
  - Nothing says Paused unless the user paused it.
- MausBot (a real one from source, as above): with no server running, **Connect to MausBot** says "MausBot isn't running…" (or "isn't on this computer" with no `~/.openmausbot`). With it running, `add-mausbot-code` is the code `GET /api/auth/cli-login` lists; Allow there lists its bots; a message's answer shows in the bot's chat within seconds, the bot Working meanwhile; Pause stops a long answer.
- Muse: `muse_check.py` passes; the page follows `theme paper` and `theme night`, steps aside for the palette and for its settings at 1280 wide, and sits beside them at 1720. At 800 wide the page has the list's room, and **Bots** in the header shows the list. `cargo test -p trek-app --test bot_muse` covers what agents can't reach.
- Muse using Trek: `muse_control.py` passes, and `cargo test -p trek-app --test muse_control` covers what each call may do. In the shots, each card names Muse and has only Deny and Allow, and the settings fill the page's place in a narrow window. With `--shots <folder>` it writes `heard.txt` there, every answer Muse got: read it as a chat on a phone.
- Muse in the Muse app itself is a person's to try, never a script's: `docs/muse.md`, "Trying it by hand".
- Muse on the iPhone: pair a simulator with the isolated app (`control pair-device <port>`) while `muse_control.py --hold` keeps the Worker and Muse's side up. Bots lists Muse as Connected; a start it asks for is "Needs your approval: Muse wants to start “…”" and its card is on the thread; **Turn off** takes the card down on both, and the page says where to turn it on.
- Columns shows four bots, each with a state chip and composer.
- The group chat (`bots group`): Maple's split with "Maple handed parts to Quill and Juniper", both answers with their characters, "Maple reported back", your "@Wren …" with "To Wren", and Wren's "is working" row in blue. Typing `@Qu` suggests Quill. New group refuses one bot and a 13th.
- Browser profile: Quill's Browser button opens a tab marked with Quill. A cookie a page sets there isn't seen in the user's tab, and `mock:browser <url>` sent to Juniper opens its page in a tab of Juniper's.
- Memory: Quill's settings list the pinned note first. Sending `mock:say Done.\nRemember: …` in a new thread adds a "Learned" note and a "Remembered" activity line. Pin, Edit, Forget and Add change it at once, and it's still there after a restart. `cargo test -p trek-core bots::memory` covers learning, doubles, pins, room and paths.
- `cargo test -p trek-core bots::group` covers mentions, routing to the lead, the lead's split and report, the loop guard, the hop limit, a report ending its round, a bot that didn't answer, and one piece of work per bot at a time.
- Settings:
  - It opens from the header.
  - Picking a character changes it in the list at once.
  - A Telegram bot's shows Connected, who answers, Approve from Telegram and the people paired; a Trek bot's shows the chat apps it's reached from.
- New bot fills the name, character and instructions from the role, and Make makes the bot and opens its chat.
- With no bots, the empty page shows the characters and New bot.
- Unit tests:
  - `cargo test -p trek-core bots` runs every adapter against recorded responses, with no account or network (Telegram's 409 and Take over included; MausBot's ports, sign-in, a session it ended, and its at-work reads), the store's characters, roles and unread counts, and the gateway's rules (pairing, lockout, routing, cutting, HTML, buttons, files) against the Telegram in memory.
  - `cargo test -p trek-app --test bot_gateway` goes the whole way round with the mock agent: a stranger and a code, a message to a thread and its answer back, approvals from the chat or Trek, files in and out, the network dropping, another reader, pause and resume, and removing the answering bot. A MausBot bot goes the same way against canned MausBot answers: the message, Working, the answer, Stop, and a refused message kept to send again.
  - `cargo test -p trek-app --lib bots` tests how a thread reads as tasks.
- Check both themes (`control theme paper`, `control theme night`).

iPhone/iPad list and manage the computer's bots. A Grok Bot routine's details show its latest verified answer as plain text, refreshed while open; its full chat and reply setup are on the computer. Muse is above, "On the iPhone".

**Google's agents.** A Trek bot never runs on Gemini CLI or Antigravity on a personal Google plan: Google doesn't allow bots to drive them (docs/google-agents.md). The agent menus leave them out (`Workspace::bot_agents`), making or changing a bot to use one is refused, and a bot whose default agent is one doesn't start its conversation and shows why. Covered by `crates/trek-app/tests/google_agents.rs::no_trek_bot_runs_on_a_personal_plan_google_agent`.
