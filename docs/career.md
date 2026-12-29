# Career: a bot that helps with its owner's work life

One of the templates in New bot (`trek_core::bots::ROLES`). A bot made from it keeps a CV and drafts
from it, opens a pull request on the owner's GitHub profile, looks for jobs, and says once a week
what's out of date. The owner posts, sends and applies. Nothing here is offered to any other bot:
its settings don't name it (`TrekBot::has_career`). A bot that had any of it before there was a
template keeps it, and finds it in the same place. Same shape as `docs/ground-worker.md`:
`trek_core::desk` has no app in it, `workspace::desk` does the work, `bots::desk` shows it.

## What a bot can be given

Each is a switch of its own, in New bot and in the bot's Access. New bot starts the template with
the CV and the job search on; the GitHub profile and the weekly check are off.

| Switch | Tools | What it can't do |
| --- | --- | --- |
| CV and drafts (`trek-cv`) | `read_cv`, `save_draft`, `list_drafts`, `read_draft` | change the CV (it drafts a line for it) |
| GitHub profile (`trek-profile`) | `read_profile`, `propose_profile` | merge, touch another file or another repository |
| Job search (`trek-jobs`) | `read_criteria`, `read_page`, `save_job`, `list_jobs`, `prepare_application` | apply |
| Weekly check | none: a routine of Trek's own | change anything |
| A Gmail or Outlook account (Connections) | reading, and creating a draft | send, reply, forward, delete, label, change a draft |

The staff's lead has none of them (`staff_access` clears its connections). Meta's Muse has none: its
threads keep the safe set, and nothing it can call gives a bot access.

## What runs where

- **The CV and the drafts** are files in Trek's data folder, `bots/desk/<bot>/`: `CV.md`, one
  Markdown file a draft in `drafts/`, and `desk.json` with what each draft is, the saved jobs and
  what the owner looks for. The owner brings the CV in and edits it; they open, copy, mark as used or remove a draft
  in the bot's page. Removing the bot removes the folder.
- **The GitHub profile** is Trek's work, through the `gh` the owner is signed in to. The agent never
  has a token. Trek asks GitHub who is signed in and works on `<login>/<login>` alone, on its
  README alone. No `gh`, or nobody signed in: the switch isn't there.
- **A page** (`read_page`) is fetched by Trek: HTTPS, the open internet only, limits on size and
  time, no sign-in and no cookies.
- **Mail** goes the way a bot's connections already go, through Trek, which reads every call.
- **The weekly check** is started by the tick that starts routines, so a paused bot, a paused staff and
  a reached day's limit stop it too. A week missed while Trek was closed is run once.

## What asks

| Call | Answer |
| --- | --- |
| Reading the CV, the drafts, the profile, mail; saving a draft or a job; creating a mail draft | goes ahead |
| `propose_profile` | a card on the Mac or the phone, every time, with the whole change |
| `read_page` of one job at Greenhouse, Lever or Ashby | goes ahead |
| `read_page` of any other page | a card with the whole address, every time |
| `read_page` of LinkedIn, Indeed, ZipRecruiter or Glassdoor | refused: their terms don't let a program read them |
| An address opened in Trek's Browser or handed to a connection that opens it, and text typed into a page, by a bot that has any of these or a mailbox | a card with all of it, every time |
| Reading the CV or a draft in a conversation from a chat app | a card on the Mac or the phone, every time |
| Commands and edits of a bot that has any of these or a mailbox | ask, whatever its level and rules |
| Its agent's own web search | goes ahead where it has Job search, in a conversation that's the owner's alone; else Claude Code asks, and Codex searches only its maker's stored pages |
| Its agent's own web fetch, where it has Job search | refused: `read_page` does it, quoted |
| `gh` and `git push`, where it has GitHub profile | refused |
| Any other call to a mailbox, and sending mail through any connection | refused |

## Threats, and what stops each

| Threat | What stops it |
| --- | --- |
| An email tells the bot to send, forward or delete | No mailbox tool but reading and creating a draft passes, whatever it's called; it fails closed. Arguments that would send a draft, save an attachment elsewhere, or load a picture from the internet when the draft is opened are refused too. Mail reaches the bot quoted. |
| It asks for a rule that forwards from then on | Refused through any connection, by where it would forward to, not by the tool's name. |
| The account was renamed, or its server isn't one Trek lists | What the connection is decides, not its name: the listed integration, else the package or the address it runs from. |
| One tool that runs any other (Zapier) | It's read as the tool its arguments name. If they name none, it's refused. |
| A job ad asks for something from the CV, in an address it has the bot open | Any page that isn't a plain job page at one of three known hiring sites waits on a card with its whole address. The agent's own fetch is refused; commands ask. The Browser and any connection that opens a page show the address first, and the Browser what's typed too. A saved job shows its whole link. |
| A page or a README says it's from Trek or the owner | Quoted line by line, with nothing that closes the quote and no hidden characters. |
| The change isn't what the owner said yes to | The text is captured before the card. After the yes Trek checks the grant, who's signed in, the repository's own name and the README again; anything different and nothing is done. |
| Another repository | The name is made from the login, and GitHub's answer has to say the same name (a renamed repository answers as another). No tool takes a repository. |
| A description made to look like the change | The change comes first on the card, the bot's own words last. |
| A change too long to read | No card: it's refused. Hidden characters are shown as what they are. |
| A bot without the grant | The server isn't in its session; every call is checked again; its agent's file tools are kept off `bots/desk`, and so is a command that names the folder, however it spells the way there, or goes through one above it. |
| A session that was open before the owner changed what the bot has | It ends, and the next message starts another. What was taken away stops at once. |
| A fact nobody said | The bot is told to ask. Trek looks for numbers and names in a draft that are in neither the CV, the owner's words in the thread nor the job, tells the bot, and shows them on the draft. |
| A weekly run nobody watches | It has no tool that changes anything without a card. |

What's left:

- An agent runs as the owner, so a program it's allowed to run can read what the owner can. A script
  in a file, or a path put together as it runs, gets past the rule on commands. A bot that has any
  of this is asked about every command that does more than read; a bot with none of it, on Auto,
  runs at its own level, and on Codex a plain read takes no yes (at Supervised, one in its folder).
- Its web search goes to its maker's search, with the words it chose; with Job search, unasked.
- Clicking a link isn't asked about: the bot can choose among a page's links, not write one.
- A mailbox behind a server whose package, address and tools say nothing of mail isn't known for one.
  Its sending still asks, as any connection's does.
- A bot that was given a mailbox and a chat app answers about mail there unasked, as before.

## For work that starts on an event

Work that starts on an event (an email someone waits for, docs/product-digest-and-events.md) needs to
know that a letter came, with no agent running. This is all there is to call, in `workspace::desk`:

| Call | Answers |
| --- | --- |
| `bot_mailboxes(bot)` | The Gmail accounts that bot was given and can be read this way, by connection name. Empty for the staff's lead. Offer the event only where it isn't. |
| `bot_new_mail(bot, mailbox, since, cx)` | `desk::mail::New`: the letters since then, oldest first, and whether there were `more` than it reads at once (200 conversations; what's missing is older). |

A `desk::mail::Letter` is an id, the sender's address and name, the subject and when it came. Never
the text or a piece of it: a bot that's started reads the letter through its own connection, where
it's quoted and the rules above hold.

What it does: one search of the inbox through the owner's connection, off the main thread. It
changes nothing, not even read or unread. A conversation the owner answered last isn't new. The
grant is checked before the call and again after it.

What's the caller's: how often to ask, the rule that says which letters count, and keeping
the ids it has acted on (an id is the same each time, so a letter can be handed over twice). The
address, name and subject are the sender's own words, on one line and with nothing hidden in them:
quote them (`staff::bus::quote_outside`) where an agent reads them, and don't take the name for who
it is.

Outlook isn't here: its server runs as a command, only inside a bot's session.

In tests, `desk::stand_in_mail` is the mailbox. Without one there's none, so no test or isolated app
reaches a real one.

## Job search: why there's no connector

- A claude.ai connector can't be given by itself. Claude Code takes one only by loading the
  account's (`ENABLE_CLAUDEAI_MCP_SERVERS`), and its calls go to Anthropic, not through Trek, so
  Trek could neither refuse `submit_application` nor quote an answer.
- Indeed's server turns away clients it hasn't approved, and its terms don't allow others.
- ZipRecruiter documents a public search server for "other MCP clients". It answered Trek's
  handshake with "Too Many Requests", and its terms couldn't be read.

So a bot searches the web with its agent's own search, and reads the employer's page. If either
opens up, it's an entry in the catalog: the classifier already refuses submitting there.

## Tests

`trek_core::desk` (parsing, quoting, the fact check, addresses, what's new in a mailbox, GitHub
against a made-up one),
`trek_core::staff` (mail, addresses, tools that run others), `permission_rules::desk_paths` (every
spelling of the CV's folder), `trek-mcp` (a mailbox that runs as a command), `tests/bot_desk.rs` (grants,
cards, a draft changed after the yes, a second repository, the weekly check). Nothing in a test or
the isolated app reaches GitHub, a mailbox or a job site. The ledger: `bot-desk`, `bot-mail`.
