# Bots

## What it does

Bots is a screen under Study: a message page for bots, Trek's own and other platforms', in one list. You give a bot a task in its chat and it does it. A Telegram bot is a way in to one of Trek's bots: you write to it on your phone, the Trek bot does the work on this computer, and the answer comes back in the chat.

**The list** (left, `bot-list`): every bot, newest activity first, with a search box (`bot-list` › Search).

- Each row (`bot-row-<id>`) shows the bot's character, its name and role, the time of its newest line, that line (or what it's doing), and a count of what's new (`bot-count`).
- The count is ember only when the bot needs you; otherwise it's the ink.
- What it's doing is said in words: **Working**, **Needs you** (ember), **Finished** (emerald), **On a timer** (the chip shows when, "weekdays 08:30"), and **Paused** only when the user paused it. An idle bot shows its role and newest line, no state word.
- The sidebar's Bots row shows a count of the bots that need you.

**Characters.** Trek ships eight characters, glazed ceramic figurines (`crates/trek-assets/assets/bots/pal-<n>-<64|128|256>.png`). A bot without one gets its own from its id. Any image of your own can be picked instead; it's copied into `bots/avatars/` in Trek's data folder.

**The chat** (right, `bot-chat`):

- The header (`bot-header`) has the character, name and role (and platform for others), the state chip (`bot-state-<word>`), **New thread** for Trek bots (`bot-new-chat`), and **⋯** for settings (`bot-settings-open`). Clicking the name opens settings too.
- Messages (`bot-messages`) are grouped by day. A chat opens at its newest message and follows new ones there; scrolled up, it stays where you are.
  - Your messages sit on the right, in the ink.
  - **A Trek bot's chat is its threads:** each task shows what you asked, the steps it took as a ticked list (a turning loader on the one at work), its answer, and a card for how it ended (`bot-result-<thread>`): "Publish the notes to the site · Needs you" with **Review**, "Finished in 1m 14s" with **Open**, "Failed", or paused at a usage limit. Review and Open open the thread.
  - A Trek bot's answer is drawn as any thread's answer (markdown), because it comes from Trek's own agent.
  - Another platform's bot's words are plain text, always. What a Telegram bot said is what Trek sent as it (a Trek bot's answer, or your own words), so it's drawn as an answer.
  - A Trek bot's thread that a chat app started says so over its first ask ("From Telegram · Trek Helper").
- **The composer** (`bot-composer`, text field `bot-message-input`) reads "Ask <name>" ("Write as <name>" for a Telegram bot, "Run <name> with a note" for a Grok Bot routine). A Telegram bot with no chat yet has no composer: its page shows how to pair.
  - A Trek bot's has the agent, model and effort picker (`bot-model`): agent › model submenus and an effort list, as the thread composer draws them. Picking changes the bot's next thread and moves its newest one.
  - Other bots show their platform and model (`bot-platform`).
  - Send is `bot-send`; attach is `bot-attach`.
  - A Trek bot's message goes on in its newest thread. With New thread on, it starts a new one. It never goes on in a chat app's thread: what you type in Trek isn't answered on someone's phone.
- An empty chat shows the bot, big, and what to do (`bot-hello`).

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

**Memory** (a Trek bot's settings, `bot-memory`): what the bot has learned, kept on this computer only, in `bots/memory/<id>.json` in Trek's data folder. It's never synced, sent or backed up anywhere by Trek, and it goes when the bot is removed.

- **How a bot learns:** a line in its answer that starts with `Remember:` (after any list mark or bold) is kept, the rest of the line, when the turn ends. Its threads' first message says so. A note said the same way again isn't kept twice. Each one learned is in the Activity ("Remembered: …").
- **How it's used:** each new thread of the bot's, its own or in a group, starts with its memory after its standing instructions: pinned notes first, then the newest, within 2,000 characters ("N older notes left out for room"). Because Trek keeps it, not the agent, it stays through restarts and switching the bot's agent or model.
- **The screen:** "Memory · N" lists notes pinned first, then newest. Each note has Pin (`memory-pin#<n>`, always given first and never dropped for room), Edit (`memory-edit#<n>`, then `memory-save#<n>` or `memory-cancel#<n>`), Forget (`memory-forget#<n>`), and "Learned" or "Added" with when. Add a note with `memory-add` and **Add** (`memory-add-go`).
- A bot keeps at most 200 notes, the oldest unpinned going first, each at most 400 characters, with secrets scrubbed.

**Browser profile** (a Trek bot's header, `bot-browser`): each of Trek's bots browses in a profile of its own, with its own sign-ins and cookies. The Browser button brings Trek's Browser forward on the bot's newest tab, or a new one, for the user to sign in for the bot or watch it work. **Stop** in the Browser's agent strip takes over, and **Hand back** returns it. Its tabs show its character. Its agent's browser tools stay in its profile, whatever thread of the bot's calls them. Removing the bot removes its profile. Details in browser.md, "Bots' profiles".

**Access** (a Trek bot's settings, `bot-level`, `bot-connections`, `bot-rules`): what the bot may do, its own and not the composer's (docs/bot-staff-plan.md, Phase 1).

- **Level** (`bot-level`, buttons `bot-level#<n>`): Supervised, Ask before edits or Auto. Full access isn't offered; a bot's thread runs at the bot's level, and the composer's level picker on it is refused ("This is <name>'s thread …").
- **Connections** (`bot-connections`, rows `bot-connection-row#<n>`, switches `bot-connection#<n>`): Trek's own tools that are on (Browser, Computer use, iPhone, Simulator, Video, App Store Connect) and the owner's connections (Settings › Connections). A new bot has none. Each account is its own connection (a second Gmail is its own sign-in in Settings › Connections). Where the owner has two or more of one kind (Gmail, Google Calendar, Outlook …), or the bot was given the kind, a row **Every <Kind> account** (`bot-kind-row#<n>`, switch `bot-kind#<n>`, counted from 0 among these rows) heads the kind's accounts: on, it gives every account of that kind, including ones added later, and the accounts below it show checked and locked. Link (paying) is never offered to a bot, and a bot's call to it is refused. A bot's thread never gets the agent's own connectors (Claude Code starts with `--strict-mcp-config` and `ENABLE_CLAUDEAI_MCP_SERVERS=false`; Codex with its own servers, apps and plugins off) nor sub-agents or other threads (`trek-orchestrate` reads its transcript only).
- **Every call is read first** (`trek_core::staff::classify`): reads and changes of the owner's own go ahead; sending, submitting, deleting, spending and sharing put a card in front of the owner every time, at any level ("<name> wants to send something another person gets", no "for this session"); a tool Trek can't tell the purpose of is blocked ("Trek can't tell what <tool> does …"), and handing in school work, submitting a job application (ZipRecruiter, Indeed, LinkedIn … `submit_application`; preparing one still goes ahead) and changing anything on LinkedIn are refused. A send in the owner's name (email, text, post) is answered in Trek on the Mac or phone only: a bot's chat (Telegram, MausBot) says "<name> needs your OK to send something in your name … sending can't be approved from this chat." with no buttons, and a typed yes doesn't answer it. Each block, allow and decline is in the Activity ("Blocked <tool> on <server>: …").
- **Rules for this bot only** (`bot-rules`, `bot-rule#<n>`, `bot-rule-remove#<n>`; type in `bot-rule-input`, then `bot-rule-deny` / `bot-rule-ask` / `bot-rule-allow`): `tool mcp__github__*`, `command git push`, `edit …`, `fetch …`; tried before the owner's rules, on Claude Code and Codex.
- **A bot from before** (no access of its own yet) moves to Supervised with no connections on first load; what it had is kept (`before`), each connection it had says "It had this before. Give it back here.", and a card (`bot-access-changed`, **Got it** `bot-access-changed-ok`) and its Activity say what changed.

**Columns** (`bot-board` in the list's header): the picked bot and the busiest others, up to four, as columns (`bot-column#<n>`). Each has its header and state chip (`bot-column-head#<n>`), its chat and its own composer. The list steps aside. A column's header opens that bot.

**Settings** (`bot-settings`, a sheet over the chat; picking another bot closes it, from the list or from elsewhere: an alert, the palette, `bots pick`):

- The character and picture picker (`bot-avatars`, `bot-avatar#<n>`, `bot-avatar-image`).
- Name, role and standing instructions, or the platform's own fields (Telegram's descriptions and commands, a model). Save is `bot-save`; read back is `bot-reload`.
- A Trek bot's schedule and what it does then.
- A Telegram bot's own section: how reading it goes (`bot-reading`), **Answered by** (`bot-answers`), **Approve from Telegram** (`bot-approve-chat`), the people paired (`bot-people`, `bot-person#<n>`, **Unpair** `bot-unpair#<n>`), and the pairing card (`bot-pair-card`; **Pair someone else** `bot-pair` opens it again).
- A Trek bot's **Chat apps**: the chat app bots it answers for (`bot-reached#<n>`, **Open** `bot-reached-open#<n>`) and **Connect Telegram** (`bot-connect-telegram`), which opens Connect on Telegram and makes this bot the one that answers.
- A Grok Bot routine's **Replies** (docs/bot-replies.md): the relay's address (`bot-replies-relay`), **Turn on replies** (`bot-replies-on`, with its error beside it, `bot-replies-error`), or once on, **Turn off** (`bot-replies-off`); and the instructions to paste into the routine (`bot-replies-instructions`, shown whole), with **Copy** (`bot-replies-copy`).
- Controls: Run now (`bot-run-now`), Take over (`bot-take-over`), Pause/Resume (`bot-pause`), Open in Grok Bot (`bot-open-grok`), Remove (`bot-remove`, asks once).
- The Activity (`bot-activity`).

**New bot** (`bot-add`, or `bots-empty-add` on the empty page; `bots-hire`):

1. Pick a role (`hire-role-<docs|researcher|reviewer|issues|release|brief|own>` (Docs and notes, Sources and facts, Code review, Issue triage, Release scout, Morning check, Your own)). It fills a name, a character and standing instructions to start from.
2. Change any of them, and pick the agent it runs on (`hire-agent`). Optionally give it a schedule (`hire-schedule`).
3. Press **Make <name>** (`hire-go`).

**Connect** (`hire-connect`, or `bots-empty-connect`; `bot-add-flow`) adds a bot from another platform: pick the platform, paste its credential, check it, pick what to add. MausBot takes no credential: **Connect to MausBot** (`add-check`), then the code MausBot shows beside Allow (`add-mausbot-allow`, `add-mausbot-code`) until the person presses Allow there, then its bots.

**No bots yet** (`bots-empty`): seven of the characters in a row, "A bot is a thread with a standing job.", New bot and Connect a bot.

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
- **Make one:** **+** (`bot-add`), a role, then **Make <name>** (`hire-go`).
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
./.agents/skills/verify-trek/scripts/trek-dev control bots pick 5      # the Telegram one: Quill answers it, Toby is paired, Ana wrote without pairing
./.agents/skills/verify-trek/scripts/trek-dev control bots tg say 'mock:say It was the **signing** step.'   # Toby writes from his phone; Quill answers in the chat
./.agents/skills/verify-trek/scripts/trek-dev control bots tg say mock:permission // wait 1500   # the approval reaches the chat with buttons
./.agents/skills/verify-trek/scripts/trek-dev control bots tg press Allow
./.agents/skills/verify-trek/scripts/trek-dev control bots tg file /path/to/a.png "What's in this?"   # a photo in
./.agents/skills/verify-trek/scripts/trek-dev control bots tg dump /tmp/chat.txt   # what Toby's chat shows, as text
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
./.agents/skills/verify-trek/scripts/trek-dev control click bot-add // click hire-role-docs
./.agents/skills/verify-trek/scripts/trek-dev screenshot bots-hire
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

Trek Helper lives on a Telegram kept in memory (`trek_core::bots::fake::Telegram`), with a token that was never a real one: Quill answers it, Toby is paired, and Ana Lima wrote without pairing. `bots tg …` is the people on that Telegram: `say <text>` and `press <label>` are Toby, `file <path> [caption]` sends his file, `stranger <text>` is someone unpaired, `pair <name>` is someone opening the pairing link, `fresh` empties it back to the pairing card, `down` / `up` take the network away and back, `other` is another program reading the bot (`other off` stops it), and `dump <path>` writes what Toby's chat shows. What Toby writes goes the whole way round: Trek reads it, Quill's thread runs on the mock agent, and the answer is sent back.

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
- **Characters:** `crates/trek-assets/assets/bots/pal-<1..8>-<64|128|256>.png`.
  - `schedule.rs`, `store.rs`.
- **App:**
  - `crates/trek-app/src/workspace/bots.rs`: state, sending, polling, schedules, alerts, and `bots_demo`.
  - `crates/trek-app/src/workspace/bot_gateway.rs`: reading a chat app's bot, pairing, a chat's thread, its answer when the turn ends (`gateway_turn_ended`, from the turn's end in `workspace.rs`), the typing and step line, approvals and questions in the chat, files, retries, and `gateway_demo`.
  - `crates/trek-app/src/bots.rs`: the page; `crates/trek-app/src/bots/group.rs`: group chats on it; `crates/trek-app/src/bots/chat_app.rs`: a chat app's bot on it (the pairing card, who answers, people, the line over a chat).
  - `crates/trek-app/src/workspace/bot_access.rs`: which thread is a bot's (`thread_bot`), moving old bots to their own access, the ruling on each call (`bot_ruled`: pass, the owner's card, or refuse) and `trek-mcp filter --guard`'s question (`bot_guard_call`); `bots/access.rs` draws the Access section. `crates/trek-core/src/staff.rs` classifies a tool; `crates/trek-core/src/bots/access.rs` is a bot's `Access`.
  - `crates/trek-app/src/workspace/bot_memory.rs`: memory read once, changed from the screen, learned when a bot's turn ends (`bot_memory_turn_ended`); `bots/memory.rs` draws it.
  - `crates/trek-app/src/workspace/bot_groups.rs`: groups' threads: sending each bot its part, its answer back when its turn ends (`group_turn_ended`, from the turn's end in `workspace.rs`), and the demo group.
  - `sidebar.rs` (the row and its count), `root.rs` (the route, and a bot alert's click opens Bots), `command_palette.rs`, `shots.rs` (`route bots`, `bots demo|pick|conflict|group|tg …`).

## Verify

- The Bots row sits under Study, with the bot icon, the name "Bots", and its count when a bot needs you.
- The list shows each bot's character, name, role, time, newest line and count. The count is ember only for a bot that needs you.
- Quill's chat (the demo's first pick) shows the ask on the right, three ticked steps, its answer with "Quill" and the model, and the "Publish the notes to the site · Needs you · Review" card. Review opens the thread.
- Sending to a Trek bot stays on the page: the answer arrives in the bot's chat, not in a thread view.
- A Telegram bot's chat:
  - Its people are chats above the messages. Toby's says "Quill answers Toby here." with **Open thread** once he has written (`bot-chat-answered`); Ana's says "Pair Ana Lima to let Quill answer them." with **Pair** (`bot-chat-pair`).
  - `bots tg say 'mock:say …'` shows Toby's message and then the bot's answer in his chat, and `bots tg dump` shows the same answer on the Telegram side.
  - `bots tg say mock:permission` puts "Quill needs your OK" with Allow and Deny in the dump; `bots tg press Allow` turns it into "Allowed: …" and the thread goes on. Answering in Trek instead turns it into "Answered in Trek: …".
  - `bots tg fresh` shows the pairing card (QR, code, Open Telegram, Copy link) and no composer; `bots tg pair Ada` pairs her and the card gives way to her chat.
  - `bots tg down` shows "Can't reach Telegram … Trying again in N s" in settings and, after the second miss, the Try now line over the chat; `bots tg up` and Try now clear it.
  - `bots conflict` shows the one-line Take over, and no pairing card.
  - Nothing on the page says what a platform can't do: no "Not available" list in Connect, no limits list, no notes about history.
  - Nothing says Paused unless the user paused it.
- MausBot (a real one from source, as above): with no server running, **Connect to MausBot** says "MausBot isn't running…" (or "isn't on this computer" with no `~/.openmausbot`). With it running, `add-mausbot-code` is the code `GET /api/auth/cli-login` lists; Allow there lists its bots; a message's answer shows in the bot's chat within seconds, the bot Working meanwhile; Pause stops a long answer.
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

iPhone/iPad list and manage the computer's bots. A Grok Bot routine's details show its latest verified answer as plain text, refreshed while open; its full chat and reply setup are on the computer.

**Google's agents.** A Trek bot never runs on Gemini CLI or Antigravity on a personal Google plan: Google doesn't allow bots to drive them (docs/google-agents.md). The agent menus leave them out (`Workspace::bot_agents`), making or changing a bot to use one is refused, and a bot whose default agent is one doesn't start its conversation and shows why. Covered by `crates/trek-app/tests/google_agents.rs::no_trek_bot_runs_on_a_personal_plan_google_agent`.
