bot-muse-connecting = Connecting…
bot-look-again = Look again
bot-study-folder-failed = Couldn't set up the study folder: { $error }

bot-cv-paste = Paste
bot-error-unreachable = Couldn't reach it: { $why }
bot-pause = Pause
bot-is-paused = { $bot } is paused.

## The platforms a bot can live on

bot-platform-trek = A role and standing instructions, on any agent or model Trek runs, on a schedule if you like.
bot-platform-telegram = Reach one of your Trek bots from Telegram: write to it on your phone, and it works on this computer and answers there.
bot-platform-openai = A model with instructions on your OpenAI API key; OpenAI keeps the conversation.
bot-platform-xai = A Grok model with instructions on your xAI API key; xAI keeps the conversation.
bot-platform-manus = Your Manus agents: message them and read what they say, by a Manus API key.
bot-platform-grok = Start a Grok Bot routine from Trek, by its webhook. With replies on, its answer comes back here.
bot-platform-mausbot = Your MausBot bots on this computer: message them and read what they say, once you allow Trek in MausBot.
bot-platform-muse = Your Muse, with its connectors, approvals and files. You sign in once, on its own page.
bot-platform-custom = Any bot behind an OpenAI-compatible endpoint: OpenClaw's gateway, Meta's Model API, a local server.
bot-credential-telegram = Bot token from @BotFather
bot-credential-openai = OpenAI API key
bot-credential-xai = xAI API key
bot-credential-manus = Manus API key
bot-credential-grok = The routine's webhook key
bot-credential-mausbot = A sign-in you allow in MausBot
bot-credential-custom = Bearer token (optional)
bot-endpoint-custom = Base URL (https://…/v1)
bot-endpoint-grok = The routine's “POST to” URL
bot-pause-trek = Pausing stops its schedule; you can still message it.
bot-pause-manus = Pausing stops its current run in Manus and Trek stops reading it; a message resumes it.
bot-pause-telegram = Pausing stops Trek reading it. Messages wait at Telegram until you resume.
bot-pause-mausbot = Pausing stops what it's doing in MausBot, and Trek stops reading it until you resume.
bot-pause-other = Pausing stops Trek sending to it or reading it.
bot-role-career = Career
bot-role-own = Your own
## What a platform refused, or what went wrong with it

bot-error-credential = The credential was refused: { $why }
bot-error-limited = The platform asked Trek to wait { $seconds } s before trying again.
bot-error-webhook = This bot's messages go to a webhook. Take over brings them to Trek.
bot-error-conflict = Another program is reading this bot's messages, so they go to it, not to Trek. Stop it where it runs, then press Take over.
bot-error-too-slow = it took too long to answer
bot-error-no-connection = couldn't connect (check the network)
bot-error-too-large = its answer was too large
bot-telegram-unknown-token = Telegram doesn't know this token. Copy it again from @BotFather.
bot-telegram-command-undescribed = “{ $line }” needs a description: write it as `command - what it does`.
bot-telegram-command-refused = “/{ $cmd }” isn't a command Telegram takes: 1–32 letters, digits or _.
bot-telegram-command-length = /{ $cmd } needs a description of up to 256 characters.
bot-telegram-token-shape = A bot token looks like 123456789:AA… — copy it whole from @BotFather.
bot-telegram-webhook = Its messages go to a webhook now. Once it's added, Take over moves them to Trek.
bot-telegram-no-chat = Pick the chat to write in.
bot-telegram-file-size = Telegram takes files of up to 50 MB from a bot.
bot-file-unread = Couldn't read the file: { $why }
bot-telegram-name-length = Telegram takes a name of up to 64 characters.
bot-pictures-only = This bot takes pictures (PNG, JPEG, GIF, WebP); other files aren't sent.
bot-picture-size = That picture is over 20 MB.
bot-picture-unread = Couldn't read the picture: { $why }
bot-account-key = { $platform } API key
bot-account-models = The key works ({ $count } models). { $platform } has no bots to import: make one with a model and instructions.
bot-no-such-model = This key has no model called “{ $model }”.
bot-manus-refused = Manus refused the key.
bot-account-manus = Manus account
bot-manus-no-agents = This account has no agents yet: make one in Manus.
bot-manus-no-files = Trek doesn't upload files to Manus yet.
bot-manus-no-task = Trek doesn't know this agent's main task: import it again.
bot-manus-held = Manus holds the message for the task's owner to review.
bot-mausbot-closed = MausBot isn't running. Open it, then try again.
bot-mausbot-missing = MausBot isn't on this computer. Install it from mausbot.com, open it, then try again.
bot-mausbot-old = This MausBot is too old to let Trek sign in: update it, then try again.
bot-mausbot-ended = MausBot ended the sign-in before it was allowed. Try again.
bot-mausbot-denied = It was denied in MausBot.
bot-mausbot-signed-out = MausBot ended Trek's sign-in. Connect MausBot again (New bot › Connect).
bot-mausbot-lost = Trek doesn't know where MausBot is: connect it again.
bot-mausbot-no-bot = MausBot no longer has this bot.
bot-account-mausbot = MausBot on this computer
bot-mausbot-no-bots = MausBot has no bots yet: make one in MausBot.
bot-mausbot-text-only = Trek sends MausBot text only.
bot-custom-url = The base URL starts with https:// (or http://localhost for a server on this computer).
bot-custom-no-list = That address answered, but not with a list of models ({ "{" }"data": […]{ "}" }): is it the API's base URL?
bot-custom-no-models = It lists no models: name the model yourself after adding it.
bot-custom-no-model = Set this bot's model first (Configure).
bot-custom-no-message = The bot answered without a message (no choices[0].message.content).
bot-grok-url = Paste the routine's “POST to” URL: it starts with https://.
bot-grok-key = Paste the routine's key as well.
bot-account-grok = Grok Bot routine
bot-grok-note = Saved without a test: checking it would start a run. The first Run now checks it. Turn on Replies in its settings so its answers come back here.
bot-grok-no-note = Write the note to run it with.
bot-grok-refused = Grok Bot refused the routine's key.
bot-grok-not-started = Grok Bot didn't start a run (HTTP { $status })
bot-relay-address = The relay is your own Worker's https address, like https://trek-replies.<you>.workers.dev.
bot-relay-https = A relay on another computer needs https, so the answers aren't sent in the clear.
bot-relay-status = The reply relay ({ $relay }) answered HTTP { $status }.
bot-relay-not-one = { $relay } isn't a Trek reply relay: set up the Worker in docs/bot-replies.md.
## Muse's line to Trek, after "Can't reach it: "

bot-line-dropped = the line dropped
bot-line-quiet = the line went quiet
bot-line-closed = the Worker closed the line
bot-muse-worker-refused = The Worker doesn't take Muse's key yet.
bot-muse-worker-status = The Worker answered HTTP { $status }.
bot-muse-worker-odd = The Worker's answer isn't what Trek's Worker says.
bot-muse-worker-silent = It didn't answer.
## A bot's settings: what it may do

bot-rule-empty = Type what the rule is about, e.g. tool mcp__github__* or command git push
bot-access = Access
bot-access-note = What { $bot } may do, whatever the composer is set to. Sending, submitting, deleting, spending, sharing and changing a calendar ask you every time, at any level. A tool Trek can't tell the purpose of is blocked.
bot-access-changed-ok = Got it
bot-level-held-career = A bot that can read your mail, CV or profile asks before every edit and command.
bot-level-held-mail = A bot that can read your mail asks before every edit and command.
bot-level-note = { $level } Full access isn't offered to bots.
bot-connection-had = It had this before. Give it back here.
bot-connection-trek = Trek's tool, with its own approvals
bot-connection-mail-account = { $account } · reads mail and writes drafts, never sends
bot-connection-mail = Reads mail and writes drafts, never sends
bot-connection-read = { $connection }: every call is read first
bot-connection-account = { $account } · through Trek: every call is read first
bot-connection-yours = Your connection, through Trek: every call is read first
bot-connection-every = Every { $kind } account
bot-connection-every-now = { $count ->
    [one] 1 account
   *[other] { $count } accounts
} now, and any you add later
bot-connection-every-later = None added now; any you add later
bot-connections-none = No tools or connections are on in Trek yet (Settings › { settings-page-connections }).
bot-connections-note = The agent's own connectors (claude.ai's, its MCP config) are never in a bot's threads, nor are sub-agents.
bot-rules = Rules for this bot only
bot-rules-note = Tried before your rules in Settings › { settings-page-permissions }, for its threads only. A deny holds at every level; an allow never gets past the always-ask list.
bot-secrets = Secrets it may use without asking
bot-secrets-note = In your chats with it and on its schedule. In groups, the staff's work, work Muse asked for, and chats where a chat app or a plugin wrote, Trek asks each time.
bot-phone-means = Your whole iPhone, without asking you first: it can open any app, read your messages and send texts
bot-tool-contacts = Contacts
bot-tool-calendar = Calendar
bot-tool-reminders = Reminders
bot-tool-feeds = Calendar feeds
bot-tool-cv = CV and drafts
## What changed for a bot from before access was its own

bot-access-moved = Access is now the bot's own: { $lost }. Give any of it back in its settings › { bot-access }.
bot-access-lost-level = its level is now { $level } (its threads had copied { $before } from the composer)
bot-access-lost-connections = it no longer has { $connections }
bot-access-lost-connectors = the agent's own connectors (claude.ai, its MCP config) are left out
bot-access-now-asks = sending, submitting, deleting, spending and sharing now ask you every time
## A bot's activity

bot-activity-looks = { $count } calls that changed nothing
bot-activity-undone = Undone
## A chat app a bot is reached from: who answers, who is paired

bot-new = New bot
bot-answers-you = You, from Trek
bot-pair-title = Pair your { $app }
bot-pair-note = Scan this with your phone, or open the link where { $app } is. Then press Start.
bot-pair-code = Or send this code to { $bot }. It works once, until { $time }.
bot-pair-open = Open { $app }
bot-hello-paired = Paired with { $person }. Write to { $bot } in { $app }, and { $answers } does the work here and answers there.
bot-hello-answered = Write to { $bot } from { $app }, and { $answers } does the work on this computer and answers there.
bot-hello-unanswered = Pick which of your bots answers { $bot }. Until then its messages show here, and you answer as the bot.
bot-answered-by = Answered by
bot-this-chat = this chat
bot-chat-answered = { $answers } answers { $title } here.
bot-chat-unpaired = Pair { $title } to let { $answers } answer them.
bot-pair = Pair
bot-answered-by-note = Who does the work when a paired person writes to it in { $app }.
bot-approve-chat = Approve from { $app }
bot-approve-chat-note = Approvals and questions come to the chat with buttons, and to Trek as always. Whichever answers first settles it.
bot-people = People · { $count }
bot-pair-another = Pair someone else
bot-chat-apps = Chat apps
bot-chat-apps-note = Write to { $bot } from your phone: it does the work on this computer and answers in the chat.
bot-reached-none = Nobody paired yet
bot-reached-people = { $count ->
    [one] 1 person paired
   *[other] { $count } people paired
}
bot-connect-telegram = Connect Telegram
## A bot and the user's career: the CV, drafts and jobs

bot-desk-cv = Reads the CV you keep here and drafts from it: LinkedIn, cover letters, replies. You send and post them.
bot-desk-profile = Reads the README on your GitHub profile and can open a pull request there. You see the whole change first, every time, and merge it yourself.
bot-desk-jobs = Searches the web for jobs that fit what you want, and gets applications ready. You submit them.
bot-desk-words = { $count ->
    [one] 1 word
   *[other] { $count } words
}
bot-cv-not-text = Trek keeps a CV as Markdown or plain text. Open that file, copy all of its text, then press { bot-cv-paste }.
bot-cv-too-long = That's too long for a CV.
bot-cv-unread = Trek couldn't read that file as text.
bot-desk-open = Open { bot-tool-cv }
bot-weekly-next = Compares your profiles with your CV and lists what's out of date. Next: { $next }.
bot-weekly-note = Every Monday at 09:00, compares your profiles with your CV and lists what's out of date. It changes nothing.
bot-weekly = Weekly check
bot-cv-pick = Use as CV
bot-cv-clipboard-empty = There's no text on the clipboard. Copy your CV's text first.
bot-cv-replace = Replace…
bot-cv-choose = Choose a file…
bot-cv = Your CV
bot-cv-none = Not added yet
bot-cv-none-note = Markdown or plain text. Every fact in a draft comes from it, or from what you tell the bot.
bot-criteria = The work you want
bot-drafts = Drafts · { $count }
bot-drafts-none = Ask { $bot } for one, and it's here.
bot-draft-unsaid = Not in your CV or your words: { $facts }
bot-draft-used = { $kind } · { $made } · used { $used }
bot-draft-check = Check before you use it
bot-open-linkedin = Open LinkedIn
bot-draft-unmark = Not used
bot-draft-mark = Mark as used
bot-jobs = Jobs · { $count }
bot-jobs-none = Ask { $bot } to look, and what it finds is here.
bot-job-applied = { $site } · applied { $when }
bot-job-open = Open the ad
bot-job-unmark = Not applied
bot-job-mark = I applied
bot-draft-headline = LinkedIn headline
bot-draft-about = LinkedIn About
bot-draft-experience = LinkedIn experience
bot-draft-readme = GitHub README
bot-draft-letter = Cover letter
bot-draft-email = Email reply
bot-draft-cv = For your CV
bot-draft-application = Application
bot-desk-empty-cv = There's nothing in it.
bot-desk-unread = Trek couldn't read the list of drafts ({ $why }).
bot-desk-not-saved = Trek couldn't save it ({ $why }).
bot-desk-bot-removed = This bot was removed.
bot-wears-plain = Plain
## A bot's memory

bot-memory = Memory · { $count }
bot-memory-note = What { $bot } has learned, kept on this computer only. { $bot } is given it at the start of each thread, pinned notes first, whatever agent or model it runs on.
bot-memory-none = Nothing yet. When { $bot } writes a line starting "Remember:" in an answer, it's kept here.
bot-memory-unpin = Unpin
bot-memory-pin = Pin: always given first
bot-memory-learned = Learned { $when }
bot-memory-added = Added { $when }
## Muse's use of Trek: the Worker between them

bot-muse-moved = It's at { $address } now. Turn off, then turn on there.
bot-muse-not-deployed = It didn't deploy. The terminal says why.
bot-muse-no-node = Trek couldn't install Node.js: { $error }
bot-muse-copy-command = Copy command
bot-muse-deploy = Deploy
bot-muse-node-first = Installing Node.js first…
bot-from-muse = From Muse
bot-muse-refused = The Worker has another key. Deploy it again.
bot-muse-locked = macOS needs your permission to read its keys.
bot-muse-not-there = Trek's Worker isn't at that address.
bot-muse-unreachable = Can't reach the Worker: { $why }.
bot-muse-replaced = Another Trek is connected with these keys.
bot-muse-control = Let Muse use Trek
bot-muse-step-deploy = 1. Deploy the Worker
bot-muse-step-deploy-note = It links Muse to Trek from your own Cloudflare account.
bot-muse-step-check = 2. Check the address
bot-muse-step-address = 2. The address it prints
bot-muse-worker = Worker address
bot-muse-turn-on = Turn on
bot-muse-turn-off = Turn off
bot-muse-message = Message for Muse
bot-muse-message-note = Send it in Muse's chat, again after { managers-key-replace }. It asks Muse to add Trek, in place of an older one.
bot-muse-key-note = Paste it only where Muse asks for it securely, never in the chat.
bot-muse-always = Always allow this site
bot-muse-always-note = Pick this when Muse asks to contact your address, or it asks every time. It covers only that address.
bot-muse-test = Test
bot-muse-test-note = Calls Trek as Muse would, with its key.
bot-muse-testing = Calling Trek…
bot-muse-test-took = It works: { $ms } ms there and back.
bot-muse-may = Muse may
bot-muse-may-read = It changes nothing in Trek.
bot-muse-may-ask = Whatever it wants done waits for your yes.
bot-muse-may-run = Everyday things happen at once, starting and stopping threads too. Most have an { toast-undo } in { managers-activity }. Anything riskier waits for your yes.
bot-muse-reads = Muse can read
bot-muse-reads-note = Threads and their changes, in the projects switched on. Also your usage, bots, connections and settings, without keys.
bot-muse-all-projects-note = Those you add later too. What Muse reads goes to Meta.
bot-muse-notes-note = What you keep in Trek's Notes.
## What a bot starts by itself

bot-event-error = An error happens too often
bot-event-email = An email you're waiting for
bot-event-deadline = Something is due within 48 hours
bot-event-clash = Two things are at the same time
bot-event-own-calendars = its calendars
bot-event-error-note = Trek counts the open errors of one Sentry project.
bot-event-email-note = Every 15 minutes Trek looks in one inbox by itself and reads who wrote, the subject and when. It doesn't open the emails, and changes nothing.
bot-event-deadline-note = Trek reads { $places }.
bot-event-clash-note = Trek reads the next 7 days in { $places }.
bot-event-which-named = from someone or about something I name
bot-event-which-bill = that looks like a bill
bot-event-which-invitation = that looks like an invitation
bot-event-which-recruiter = that looks like a recruiter's
bot-events = Starts by itself
bot-events-note = When one of these happens, { $bot } starts a thread of its own and does what you wrote here. There it asks you about every edit and command. What happened before you turn one on doesn't count.
bot-events-most = Starts at most
bot-events-a-day = a day, an hour apart.
bot-events-between = What comes in between is one piece of work.
bot-event-then = Then { $bot } does this:
bot-event-ask = What the bot does
bot-event-projects-unlisted = Your projects couldn't be listed: { $why }
bot-event-error-in = An error in
bot-event-more-than = has happened more than
bot-event-over = times.
bot-looking = Looking…
bot-event-no-project = No project found
bot-event-choose-project = Choose the project
bot-event-look-projects = Look for your projects
bot-event-an-email = An email
bot-event-names-empty = Fill in one of them, and the bot starts on those.
bot-event-from = From
bot-event-about = Or about
bot-event-choose-inbox = Choose the inbox
bot-event-inbox-of = The inbox of
bot-event-times = { $count ->
    [1] once
    [2] twice
   *[other] { $count } times
}
bot-event-last = Last: { $when }. { $what }.
bot-event-next-waits = The next one waits until that's done.
bot-event-next = It can start again { $when }.
bot-event-school-calendars = its calendar feeds
bot-event-apple-calendar = Apple's Calendar
## What started one

bot-event-or-more = { $count } or more
bot-event-error-came = An error has happened more than { $over } times
bot-event-errors-came = { $many } errors have happened more than { $over } times
bot-event-email-came = An email you're waiting for came in
bot-event-emails-came = { $many } emails you're waiting for came in
bot-event-bill-came = An email looks like a bill
bot-event-bills-came = { $many } emails look like bills
bot-event-invitation-came = An email looks like an invitation
bot-event-invitations-came = { $many } emails look like invitations
bot-event-recruiter-came = An email looks like a recruiter's
bot-event-recruiters-came = { $many } emails look like recruiters'
bot-event-deadlines-came = { $many } things are due within 48 hours
bot-event-clash-came = Two things in the calendar are at the same time
bot-event-clashes-came = { $many } pairs in the calendar are at the same time
## Why it stopped looking

bot-event-too-many-errors = So many errors pass that number that Trek can't tell which is new. Pick a higher one.
bot-event-too-many = There are so many that Trek can't tell which is new.
bot-event-other-account = This inbox was signed in to again or removed, so Trek stopped looking in it. Turn this on again for the inbox you want.
## A bot and the user's day: contacts, calendars, reminders, texts and school

bot-day-contacts = Finds someone by name, number or email. It can't change your contacts.
bot-day-calendar = Reads the calendars in Apple's Calendar, iCloud included. Each change asks you.
bot-day-reminders = Reads Apple's Reminders. Each change asks you.
bot-day-texts = Sends a text from Messages to one person. You see who it goes to and all of it first, every time. It can't read your messages.
bot-day-school = Reads calendars by their address, a class's or a club's say, and reminds you of what's due. It can't change them.
bot-day-page-contacts = Privacy & Security › Contacts
bot-day-page-calendars = Privacy & Security › Calendars
bot-day-page-reminders = Privacy & Security › Reminders
bot-day-messages = Messages
bot-day-page-automation = Privacy & Security › Automation
bot-day-ask-messages = macOS asks you once whether “{ $trek }” may control { bot-day-messages }.
bot-day-ask = macOS asks you once whether “{ $trek }” may use { $app }.
bot-day-denied-messages = macOS was told no before and won't ask again. In { $page }, turn on { bot-day-messages } under { $trek }.
bot-day-denied-calendar = macOS was told no before and won't ask again. In { $page }, give { $trek } full access.
bot-day-denied = macOS was told no before and won't ask again. In { $page }, turn on { $trek }.
bot-day-restricted = This Mac doesn't let any app use { $app }: a profile from a school or company stops it.
bot-day-routes = The accounts it reaches through { $connections } are left out here, so no event is there twice.
bot-day = Your day
bot-day-unsigned = This copy of Trek isn't signed, so macOS can't let it use Contacts, Calendar, Reminders or Messages. The Trek you download can.
bot-day-asking = Asking…
bot-day-open-settings = Open System Settings
bot-feed-deadlines = Things that are due
bot-feed-events = Events
bot-feed-remind = Remind me a week, two days and the evening before something is due
bot-feed-another = Add another calendar
bot-feed-note = Where the calendar is shown, look for “Calendar feed”, “Subscribe” or “iCal” and copy the address. It stays in { -credential-store } and the bot never sees it.
bot-feed-add = Add calendar
## The staff's digest: how the product is doing

bot-digest-every-day = Every day
bot-digest-weekdays = Weekdays
bot-digest-asked = Only when I ask
bot-post-open = Open the post on { $place }
bot-place-open = Open { $place }
bot-digest-your-bot = your bot
bot-digest-note = How your product is doing, for { $who } to work from. Trek reads it on this computer, and takes out the names, addresses and keys it recognises.
bot-digest-reads = What it reads
bot-digest-when = When
bot-digest-one = Make one
bot-digest-next = The next is { $when }.
bot-digest-no-news = It's skipped when there's nothing new.
bot-digest-unasked = Send without asking
bot-digest-unasked-note = { $who } runs outside Trek. Off, each digest waits for your OK.
bot-digest-make = Make one now
bot-digest-staff = Choose the staff
bot-digest-unlisted = It couldn't be listed: { $why }
bot-digest-vendor = Vendor number
bot-post-answer = { $bot } wrote an answer for { $place }
bot-post-new = { $bot } wrote a post for { $place }
bot-post-done = Take it off this list
bot-digest-said = { $when }: { $what }
bot-digest-connect = { -os.kind ->
    [mac] Connect Sentry, GitHub or App Store Connect, and turn it on here.
   *[other] Connect Sentry or GitHub, and turn it on here.
}
bot-digest-reads-sentry = New errors, and ones that are rising
bot-digest-reads-app-store = Reviews, TestFlight crashes and feedback, downloads and proceeds
bot-digest-reads-github = New issues, pull requests from others, stars, failed runs on the main branch
bot-digest-no-app = No app found
bot-digest-no-repo = No repository found
bot-digest-choose-app = Choose the app
bot-digest-choose-repo = Choose the repository
bot-digest-look-apps = Look for your apps
bot-digest-look-repos = Look for your repositories
bot-someone = A bot
bot-posts-full = { $bot } wrote more posts than there's room for. They're in its answer; { settings-setup-done } on the others makes room.
bot-posts-new = { $count ->
    [one] { $bot } wrote a post for you to look at
   *[other] { $bot } wrote { $count } posts for you to look at
}
## Why no digest is made

bot-staff-paused = Staff is paused.
bot-digest-no-reader = Give a bot on the staff the role { $role } to get it. The lead can't have it.
bot-digest-no-replies = Turn on { bot-replies } in { $bot }'s settings first.
bot-digest-reads-nothing = Turn on something for it to read.
bot-digest-waits-for-you = The last one waits for your OK, in { managers-activity-requests }.
bot-digest-still-read = { $bot } still has the last one.
## How the last digest went

bot-digest-put-back = The last one couldn't be sent. The next has what was in it.
bot-digest-unread = Nothing could be read.
bot-digest-retry = Trek tries again in half an hour.
bot-digest-nothing-new = Nothing new, so nothing was sent.
bot-digest-skipped = The last one was still with them, so none was made.
## What went wrong where it reads

bot-digest-error = It answered with an error.
bot-digest-answer-unread = Its answer couldn't be read.
bot-digest-no-list = Its answer had no list of { $list }.
bot-digest-no-summary = Its answer had no summary.
bot-digest-no-repository = The repository wasn't found. Choose it again.
bot-event-sentry-unread = Sentry's answer couldn't be read.
bot-mailbox-error = The mailbox answered with an error.
bot-mailbox-answered = The mailbox answered: { $why }
bot-mailbox-unread = The mailbox's answer couldn't be read.
bot-mailbox-not-given = The bot doesn't have that mailbox.
bot-mailbox-no-address = The connection has no address.
bot-digest-no-address = Its connection has no address.
bot-digest-not-called = Trek doesn't call { $tool } for a digest.
bot-digest-tool-off = { $tool } is off in Settings › { settings-page-connections }.
bot-digest-first-sentry = Choose a project first.
bot-digest-first-app-store = Choose an app first.
bot-digest-first-github = Choose a repository first.
bot-digest-no-sales = No sales: { $why }
bot-digest-no-runs = No runs: { $why }
bot-digest-connection-off = The { $source } connection is gone or off: see Settings › { settings-page-connections }.
bot-digest-connection-gone = The connection is gone.
## A bot's activity: what it starts by itself

bot-log-inbox-gone = Stopped looking for emails: the inbox was signed in to again or removed
bot-log-events-stopped = Stopped what it started by itself: { $why }
bot-log-event-error-on = Turned on starting work on errors that pass a number
bot-log-event-error-off = Turned off starting work on errors that pass a number
bot-log-event-email-on = Turned on starting work on emails
bot-log-event-email-off = Turned off starting work on emails
bot-log-event-deadline-on = Turned on starting work on deadlines
bot-log-event-deadline-off = Turned off starting work on deadlines
bot-log-event-clash-on = Turned on starting work on two things at the same time
bot-log-event-clash-off = Turned off starting work on two things at the same time
bot-log-mail-missed = Its inbox had more new mail than Trek reads at once: the oldest wasn't looked at
bot-log-started-itself = Started by itself: { $what }
bot-event-not-saved = { $what }, but Trek couldn't write that down, so it didn't start: { $why }
bot-feed-not-yet = It hasn't been read yet.
bot-feed-unread = “{ $feed }” couldn't be read: { $why }
bot-feed-earlier = What's here from it is from earlier.
## What went wrong with the user's day or a school calendar

bot-day-not-allowed = macOS doesn't let Trek Bots use { $app } yet. The owner allows it in this bot's settings › { bot-access }.
bot-day-allow-first = macOS doesn't let Trek Bots use { $app } yet. Allow it in { bot-day }.
bot-day-changed = It changed while the owner was being asked, so nothing was done. Read it again, then ask again.
bot-day-gone = It isn't there any more. List them again.
bot-day-not-trek = This copy of Trek isn't signed, so macOS can't give Trek Bots permission here.
bot-day-failed = It didn't work: { $why }
bot-day-other-answer = Trek Bots answered something else.
bot-feed-most = A bot has { $most } calendars at most.
bot-feed-not-address = That isn't a calendar address. It starts with https:// or webcal://.
bot-feed-http = That address isn't private on the way (http). Use the one that starts with https.
bot-feed-refused = Trek can't read a calendar from there.
bot-feed-not-started = Trek couldn't start the request.
bot-feed-too-slow = It took too long to answer.
bot-feed-unreachable = Trek couldn't reach it.
bot-feed-dead = The address doesn't work any more. Get a new one from your school's calendar page.
bot-feed-error = It answered with an error ({ $status }).
bot-feed-partway = It stopped partway.
bot-feed-too-big = It's too big to read.
bot-feed-no-calendar = That address doesn't give a calendar.
bot-feed-no-address = Its address isn't on this computer. Add it again.
bot-feed-not-kept = Trek couldn't keep the address in { -credential-store }.
## Reminders of what's due at school

bot-due = { $what } is due { $when }
bot-due-several = { $count } things are due: { $first }
bot-due-several-more = { $count } things are due: { $first } and { $more } more
bot-due-today = today
bot-due-tomorrow = tomorrow
bot-due-on = on { $day }
bot-due-at = { $day } at { $time }
bot-long-date = { $weekday } { $day } { $month }
bot-weekday = { $weekday ->
    [1] Monday
    [2] Tuesday
    [3] Wednesday
    [4] Thursday
    [5] Friday
    [6] Saturday
   *[7] Sunday
}
bot-month = { $month ->
    [1] January
    [2] February
    [3] March
    [4] April
    [5] May
    [6] June
    [7] July
    [8] August
    [9] September
    [10] October
    [11] November
   *[12] December
}
## The card a bot asks with

bot-wants-send-text = { $bot } wants to send a text
bot-wants-add-event = { $bot } wants to add to your calendar
bot-wants-change-event = { $bot } wants to change an event
bot-wants-delete-event = { $bot } wants to delete an event
bot-wants-add-reminder = { $bot } wants to add a reminder
bot-wants-change-reminder = { $bot } wants to change a reminder
bot-card-date = { $weekday } { $day } { $month } { $year }
bot-card-all-day = { $day }, all day
bot-card-all-days = { $from } to { $to }, all day
bot-card-at = { $day }, { $time }
bot-card-from-to = { $day }, { $from } to { $to }
bot-card-days-from-to = { $day }, { $from } to { $last }, { $to }
bot-card-no-date = No date
bot-card-to = To: { $to }
bot-card-known = In your { bot-tool-contacts } as { $names }
bot-card-or = { $some }, or { $last }
bot-card-unknown = Not in your { bot-tool-contacts }
bot-card-cant-say = Trek can't say whose it is: Trek Bots isn't allowed to look in { bot-tool-contacts }
bot-card-sent-as = Sent as: { $kind }
bot-card-whole-text = The whole text:
bot-card-title = Title: { $title }
bot-card-when = When: { $when }
bot-card-guests = Other people on it: { $guests }
bot-card-calendar = Calendar: { $calendar }
bot-card-where = Where: { $location }
bot-card-notes = Notes: { $notes }
bot-card-untitled = An event without a title
bot-card-others = { $count ->
    [one] 1 other person is on it and may be told of this.
   *[other] { $count } other people are on it and may be told of this.
}
bot-card-series = It repeats, and this is the whole series: every time of it.
bot-card-once = It repeats: this is about this one time of it only.
bot-card-nothing = (nothing)
bot-card-changes = What changes:
bot-card-event-now = The event now:
bot-card-event-whole = All of it:
bot-card-list = List: { $list }
bot-card-reminder = Reminder: { $title }
bot-card-due = Due: { $when }
bot-card-done = Marked as done
bot-card-not-done = Marked as not done
bot-card-reminder-now = The reminder now:
bot-card-cut-short = { $text }… (cut short here)
bot-card-unread = Trek can't tell who else is on this event, or whether it's one time of it or every time. Others may be told of this.
bot-log-did = Did { $tool }
bot-log-failed = { $tool } didn't work: { $why }
bot-log-feed = Given the calendar { $feed }
bot-log-reminded = Reminded you: { $what }
bot-open = Open bot
## How Muse may use Trek

bot-muse-mode-read = Look only
bot-muse-mode-ask = Ask me first
bot-muse-mode-run = Run Trek for me
## When a bot of Trek's runs

bot-schedule-not-a-time = “{ $text }” isn't a time: write it as 09:00.
bot-schedule-hours = Every 1 to 24 hours: write it as “every 4h”.
bot-schedule-shape = Write a schedule as “daily 09:00”, “weekdays 08:30”, “mondays 09:00” or “every 4h”.
## Which computer runs a bot's schedule

bot-runs-there = Runs { $when } on { $computer }
bot-runs-on-pick = Pick a computer
bot-runs-on-back-first = Bring it back first
bot-runs-on-unread = Trek can't read where this runs, so nothing runs it.
bot-there-telling = Telling { $computer }…
bot-there-will-pause = { $computer } isn't reachable. It pauses there once it's back.
bot-there-will-resume = { $computer } isn't reachable. It resumes there once it's back.
bot-there-held = Paused on { $computer }. Resume it there.
bot-there-paused = Paused on { $computer }.
bot-there-due = The run { $when } waits for { $computer }, and happens once when it's back.
bot-there-starting = Starting on { $computer }…
bot-there-next = Next run { $when }. If { $computer } is off, it waits and runs there later.
bot-there-runs = Runs { $when }.
bot-move-asking = Waiting for a yes on { $computer }. Until then it runs here.
bot-move-going = Moving to { $computer }…
bot-move-going-stuck = { $computer } hasn't answered yet. Nothing runs until it does.
bot-move-returning = Coming back from { $computer }…
bot-move-returning-stuck = It comes back once { $computer } answers. Nothing runs here until then.
bot-move-shut-out = This computer can't connect to { $computer } any more, which may still run it. Pick { machine-this-computer } to run it here.
bot-move-lost = { $computer } doesn't run it any more, so nothing does. Pick { machine-this-computer } to run it here.
bot-from-ending = It goes once its last run is over.
bot-from-going = Going back to { $computer }.
bot-from-next = From { $computer }. Next run { $when }.
bot-from-runs = From { $computer }. Runs { $when }.
bot-here-now = Run it here now
bot-here-title = Run it here now?
bot-here-note = { $computer } may still run it too, until it hears that it's here.
bot-here-note-unknown = Another computer may still run it too, until it hears that it's here.
bot-here-run = Run it here
bot-send-title = Run it on { $computer }?
bot-send-note = Its instructions, notes and permission rules go along, and its runs are threads on { $computer }. If { $computer } is off, a run waits and happens there later.
bot-send-run = Run on { $computer }
bot-forget-title = Forget { $computer }?
bot-forget-note = It runs the schedule of { $bots }, and goes on until this computer is removed there. Bring it back first to run it here.
bot-ask-title = Run schedules from { $computer } here?
bot-ask-note = “{ $bot }” would run { $when } in { $project } with { $agent }. Access: { $access }. A yes holds for every schedule { $computer } sends with that access or less.
bot-stays-no-schedule = Give it a schedule and something to do first.
bot-stays-no-project = Only a bot that works in a project can run on another computer.
bot-stays-staff = It only runs here: it's on the staff.
bot-stays-group = It only runs here: it's in a group.
bot-stays-chat = It only runs here: it answers people in a chat app.
bot-stays-connections = It only runs here: it uses connections.
bot-stays-events = It only runs here: it starts when something happens.
bot-stays-own = It only runs here: it looks after your own things.
bot-schedule-no-reach = Not reachable
bot-schedule-needs-newer = Needs a newer Trek
bot-schedule-no-agent = { $agent } isn't set up there
bot-schedule-not-on = { $project } isn't on { $computer }
bot-schedule-no-project = It has no project.
bot-schedule-missing = It has no schedule.
bot-schedule-no-zone = Trek can't tell this computer's time zone, so another one can't keep to it.
bot-schedule-on-its-way = Its schedule is on its way already.
bot-schedule-refused = { $computer } said no.
bot-schedule-not-gone = It didn't go.
bot-schedule-not-saved = Trek couldn't save it: { $error }
bot-schedule-learned-not-saved = Trek couldn't save what it learned on { $computer }: { $error }
bot-schedule-from = It's from { $computer }. Change it there.
bot-schedule-asking = { $computer } is being asked to run it.
bot-schedule-say-where = Say where it runs first.
bot-schedule-away = It runs on { $computer }. Bring it back to change it.
bot-schedule-held = It was paused on { $computer }. Resume it there.
bot-schedule-stops-there = { $computer } stops running it once it's back.
bot-schedule-shut-out = This computer can't connect to { $computer } any more, which ran its schedule. Say where it runs in its settings.
bot-schedule-dropped = { $computer } doesn't run its schedule any more. Say where it runs in its settings.
bot-schedule-still-here = Its schedule still runs here. { $computer }: { $why }
bot-schedule-stays-here = Its schedule stays here. { $computer }: { $why }
bot-schedules-unread = Trek can't read its schedules yet.
bot-schedule-bot-unread = Trek can't read its bot now.
bot-log-schedule-there = Its schedule runs on { $computer } now
bot-log-schedule-here = Its schedule runs here again
bot-log-schedule-came = Its schedule came from { $computer }
bot-log-schedule-ended = It has no schedule from { $computer } any more. What it learned here is in its memory.
## A group of bots

bot-group-too-few = Pick at least two bots.
bot-group-too-many = A group has at most { $most } bots.
bot-group-lead-outside = The lead has to be one of the group's bots.
bot-group-nobody-named = No bot was named, and the group has no lead: write @ and a bot's name.
bot-group-held-report = Not passed to { $bot }: a report ends its round. Ask again to start another.
bot-group-held-loop = Not passed to { $bot }: it handed this work on, so it would go round in a loop.
bot-group-held-deep = Not passed to { $bot }: hand-offs go at most { $most } bots deep.
bot-group-held-often = Not passed to { $bot }: one request is handed on at most { $most } times.
bot-group-no-answer = (no answer)
bot-group-failed = { $bot } didn't answer: { $why }
bot-group-settings = Group settings
bot-group-hello-lead = Write @ and a bot's name to give it a task. Without @, { $lead } takes the request, splits it into parts for the others and reports back.
bot-group-hello = Write @ and a bot's name to give it a task. Mark a bot as lead in its settings to have it split bigger requests for the others.
bot-group-to = To { $names }
bot-group-gone-said = A bot no longer here said: { $text }
bot-group-handed = { $bot } handed parts to { $names }
bot-group-reported = { $bot } reported back
bot-group-answered = Answered { $names }
bot-group-open-thread = Open { $bot }'s thread
bot-group-stopped = { $bot } stopped before answering
bot-group-next = { $bot } is next: it's finishing what it was given before
bot-group-needs-you = { $bot } needs you: { $ask }
bot-group-approval = an approval
bot-group-doing = { $bot } is working: { $doing }
bot-group-working = { $bot } is working
bot-group-skip = Go on without it
bot-group-mention = Name { $bot }
bot-message-to = Message { $bot }
bot-group-new = New group
bot-group-note = Up to twelve of your bots in one chat. Write @ and a bot's name to give it a task; without @, the lead splits the request into parts for the others and reports back. Each bot works in a thread of its own.
bot-group-bots = Bots · { $picked } of { $most }
bot-group-needs-two = A group needs two of Trek's own bots. Make another with { bot-new }.
bot-lead = Lead
bot-group-make-lead = Make lead
bot-group-make = Make group
bot-group-remove-sure = Remove? Its bots' threads stay
bot-group-remove = Remove group
bot-group-many-work = { $bots } are working
bot-group-label = { $new ->
    [0] { $group }, a group of { $count } bots
   *[other] { $group }, a group of { $count } bots, { $new } new
}
bot-group-size = { $count } bots
bot-group-size-lead = { $count } bots · { $lead } leads
bot-group-composer = { $count } bots · @ and a name gives one the task
bot-group-picked = { $bot }, in the group
bot-group-said = { $who }: { $text }
## The staff: what it can't do now, and what Trek didn't carry between its bots

bot-staff-nothing-typed = Write what you want done.
bot-staff-not-set-up = Choose a lead and at least one other bot first.
bot-staff-paused-ask = Staff is paused. Resume it to ask.
bot-staff-too-many-open = { $count } requests are under way. Wait for one to end, or stop one.
bot-digest-still-out = The last digest is still with them.
bot-digest-nobody = Nobody on the staff has the role { $role }.
bot-refused-over = That request is over. The owner starts the next one.
bot-refused-self = A bot can't hand work to itself.
bot-refused-loop = That would go round in a loop: the work came from there. Answer, and your answer goes back to the lead.
bot-refused-not-lead = Only the lead hands out work. Answer, and say in it who else is needed.
bot-refused-unknown = No such bot on the staff. staff_status lists who is.
bot-refused-paused = The owner paused the staff. End your turn: you go on when they resume it.
bot-refused-empty = Write the task.
bot-refused-long = A task is at most { $count } characters, so the owner can read it whole. Shorten it.
bot-refused-many = This request has had its { $count } tasks. Report to the owner with what you have.
bot-refused-repeat = That bot was given the same task in the last ten minutes. Wait for its answer, or ask for something else.
bot-refused-quote = That task repeats another bot's answer (“{ $text }”). An answer is for you alone, since it may carry words from outside: say what you need in your own words, without its links.
bot-staff-not-sent = The owner didn't send it.
bot-staff-request-stopped = The request was stopped.
## The staff at work: why it waits, what its trail and its alerts say

bot-log-you-for-muse = You, asked by Muse
bot-staff-needs-replies = Turn on { bot-replies } in its settings first, so its answers come back.
bot-staff-not-this-kind = Trek's own bots and Grok Bot routines can be on the staff, not { $platform }'s.
bot-staff-lead-own = The lead is one of Trek's own bots.
bot-staff-lead-agent = { $bot } runs on { $agent }. The lead runs on Claude Code or Codex, which Trek can keep to reading. Change its agent in its settings, or pick another lead.
bot-staff-too-few = Choose a lead and at least one other bot.
bot-staff-one-gone = One of those bots is gone.
bot-staff-bot-cannot = { $bot }: { $why }
bot-staff-note-digest = For the product digest Trek made, which quotes other people.
bot-staff-note-lead = { $asker ->
    [muse] For Muse's request
   *[you] For your request
} “{ $request }”.
bot-staff-note-task = { $asker ->
    [muse] Asked by { $bot } for Muse's request
   *[you] Asked by { $bot } for your request
} “{ $request }”.
bot-staff-note-heard = Answers from other bots had come in by then.
bot-staff-paused-resume = Staff is paused. Resume it in Staff.
bot-staff-waits-locked = Your staff waits, as { -credential-store } is locked.
bot-starts-nothing-locked = It starts nothing by itself while { -credential-store } is locked.
bot-spent-all-today = Your bots spent { $spent } of { $limit } today. Events can start work again tomorrow.
bot-spent-today = { $bot } spent { $spent } of { $limit } today. Events can start work again tomorrow.
bot-starts-nothing-changed = It starts nothing by itself until you've looked at what was changed in it outside Trek.
bot-staff-some-wait = Some of your staff wait for you: say whether they're yours first.
bot-staff-spent-all = The staff spent { $spent } of { $limit } today. It goes on tomorrow, or when you allow more.
bot-staff-spent = { $bot } spent { $spent } of { $limit } today. It goes on tomorrow, or when you allow more.
bot-staff-reached-all = The staff reached { $limit } for today and stopped
bot-staff-reached = { $bot } reached { $limit } for today and stopped
bot-staff-near-all = The staff spent { $spent } of { $limit } today
bot-staff-near = { $bot } spent { $spent } of { $limit } today
bot-open-staff = Open Staff
bot-staff-you-stopped = You stopped it.
bot-staff-skipped = The owner went on without it.
bot-staff-bot-paused = { $bot } is paused. Resume it to go on.
bot-staff-leaves = Waits for your OK before it leaves Trek
bot-staff-grok-hour = { $count } Grok Bot runs started this hour. It goes in { $minutes } min.
bot-staff-digest-ready = A product digest is ready for you to look at
bot-staff-wants-to-send = { $lead } wants to send { $bot } a task
bot-staff-bot-gone = It isn't in Trek any more.
bot-staff-not-trek = It isn't one of Trek's bots.
bot-staff-over = That request is over.
bot-cannot-run = It can't run here.
bot-staff-no-thread = Its thread didn't start: { $error }
bot-log-staff-task = Was given a task by the staff
bot-staff-replies-off = Its { bot-replies } are off, so no answer could come back.
bot-staff-lead-stopped = { $bot } stopped: { $why }
bot-staff-was-stopped = It was stopped.
bot-staff-thread-failed = Its thread failed.
bot-staff-silent = It said nothing.
bot-staff-no-answer = It didn't answer within an hour.
bot-staff-not-finished = It didn't finish within an hour.
bot-refused-no-request = These tools work on a request the owner made in Staff. Say what you'd ask for, and they can ask there.
bot-refused-no-lead = Only the lead of the owner's bots has these tools.
bot-refused-not-waiting = This request isn't waiting on you: end your turn.
bot-refused-replies-off = { $bot } can't answer: its { bot-replies } are off.
bot-log-refused = Tried to hand work on: Trek refused it
bot-refused-only-lead = Only the lead has these tools.
bot-refused-no-name = Nobody on the staff is called “{ $name }”. staff_status lists who is.
bot-refused-two-names = Two on the staff have that name: the owner can rename one.
bot-elsewhere = Your bots run in the other Trek that's open. Write to them and change them there.
## The staff's page

bot-ask-bot = Ask { $bot }
bot-ask-staff = Ask the staff
bot-staff-pitch = Have your bots work together
bot-waiting-on-you = Waiting on you
bot-staff-nothing-asked = Nothing asked yet
bot-staff-nothing-yet = Nothing yet
bot-staff-row = Staff, { $words }
bot-staff = Staff
bot-staff-headline = Ask one bot. The rest help.
bot-staff-how = Choose a lead. It splits what you ask into parts for your other bots, reads their answers and reports back to you. Each keeps its own access, and you see every message between them.
bot-staff-hello = Ask { $lead } below. It gives { $bots } their parts and reports back to you.
bot-staff-leads = { $lead } leads { $count ->
    [one] one bot
   *[other] { $count } bots
}
bot-staff-no-lead = No lead
bot-staff-waiting = { $count } waiting on you
bot-trail = Trail
bot-digest = Digest
bot-staff-resume = Resume staff
bot-staff-pause = Pause staff
bot-staff-settings = Who's on it, and their limits
bot-staff-altered = The staff's file was changed outside Trek, so it's paused and no limit is raised. Check who is on it and what waits before you resume.
bot-staff-paused-note = Staff is paused. Every bot on it has stopped, and what they were doing waits for { bot-staff-resume }.
bot-staff-allow-more = Allow { $amount } more today
bot-request-fold = { $request }: fold
bot-request-unfold = { $request }: unfold
bot-staff-line = { $bot }: { $words }
bot-staff-go-on = Go on
bot-digest-made = Made by Trek.
bot-digest-made-hidden = Made by Trek. { $count ->
    [one] 1 private detail
   *[other] { $count } private details
} taken out.
bot-staff-answered-of = { $done } of { $all } answered
bot-staff-the-lead = The lead
bot-task-fold = Fold { $bot }'s task and answer
bot-task-show = Show { $bot }'s task and answer
bot-task-sent = What it was sent
bot-task-decline = Don't send
bot-task-send = Send it
bot-task-skip = Go on without { $bot }
bot-task-gets = What { $bot } gets
bot-task-got = What { $bot } got
bot-task-asks = { $bot } asks
bot-task-answered-outside = { $bot } answered, from outside Trek
bot-task-answered = { $bot } answered
bot-staff-today = { $spent } of { $limit } today
bot-staff-today-grok = { $spent } of { $limit } today · Grok Bot { $runs } of { $most } this hour
bot-trail-all-requests = All requests
bot-trail-everyone = Everyone
bot-trail-export = Export CSV
bot-trail-saved = Saved to { $path }
bot-trail-not-saved = It wasn't saved: { $error }
bot-trail-empty = Every message between your bots shows here, and what Trek refused.
bot-trail-no-match = Nothing in the trail for that.
bot-trail-earlier = Show earlier
bot-trail-route = { $from } to { $to }
bot-trail-line = { $kind } { $route }: { $words }
bot-trail-outside = From outside Trek
bot-trail-asked = Asked
bot-trail-task = Task
bot-trail-answer = Answer
bot-trail-report = Report
bot-trail-refused = Refused
bot-trail-allowed = Allowed
bot-trail-declined = Declined
bot-trail-failed = No answer
bot-trail-limit = Limit
bot-trail-resumed = Resumed
bot-trail-changed = Staff changed
bot-trail-changed-outside = Changed outside Trek
## Choosing the staff

bot-staff-current = The staff
bot-staff-choose-note = You ask the lead, a bot of Trek's own. It only reads: it can't edit files or run commands, and only it can ask the others. Each of them keeps the access it has.
bot-staff-needs-two = A staff is at least two bots. Make another with { bot-new }.
bot-staff-routine = A Grok Bot routine: its tasks leave Trek
bot-staff-on-it = { $bot }, on the staff
bot-staff-limits = Limits
bot-staff-limits-note = { $each } a day for each bot and { $all } for all of them, then they stop until tomorrow or until you allow more. Grok Bot routines start at most { $runs } runs an hour.
bot-staff-limits-today = Today: { $spent } of { $limit }.
bot-staff-start = Start the staff
bot-staff-role = Its role on the staff
bot-role-lead = Chief of staff
bot-role-digest = Product digest
bot-role-writing = Writing
bot-role-research = Research
bot-role-everyday = Everyday tasks
bot-staff-role-own = Name it yourself…
bot-staff-role-use = Use
bot-staff-lead-left = Its lead left the staff.
bot-staff-left = It left the staff.
## How a request stands

bot-staff-nobody-answered = Nobody answered
bot-staff-reported-back = Reported back
bot-staff-cut-off = Trek quit while this was under way
bot-staff-at-limit = At today's limit
bot-some-bot = a bot
bot-staff-waiting-on = Waiting on { $bots }
bot-staff-reading = Reading the answers
bot-staff-planning = Working out who does what
bot-staff-handing-out = Handing out the parts
bot-needs-you = Needs you: { $ask }
bot-task-done-outside = Answered, from outside Trek
bot-task-done = Answered
bot-task-failed = No answer: { $why }
bot-task-unfinished = Not finished
bot-task-cut-off = Stopped when Trek quit
bot-task-next = Next, after what it's doing now
bot-task-on-grok = Running on Grok Bot
bot-task-doing = Working: { $doing }
## The bots page: its fields

bot-field-instructions = What it should always do
bot-field-description = What people see before they start the bot
bot-field-short = A line for its profile
bot-field-commands =
    start - Start the bot
    help - What it can do
bot-field-role = Its job, e.g. Weekly summary
bot-field-staff-role = e.g. Support
bot-field-schedule = daily 09:00, weekdays 08:30 or every 4h (empty: none)
bot-field-routine = What it does when it runs on its own
bot-field-group = Launch notes
bot-field-memory = Add a note, e.g. Release notes stay under 200 words
bot-field-rule = tool mcp__github__* or command git push
bot-field-vendor = For downloads and proceeds
bot-field-feed-name = What to call it, e.g. Football club
bot-field-feed = Paste the calendar's address (https or webcal)
bot-field-criteria = What work, where, how much it should pay, and what to leave out
bot-field-people = Names, addresses or domains, with commas between
bot-field-about = Words in the subject, e.g. rent, school trip
bot-picture-use = Use picture
bot-paste-first = Paste the { $credential } first.
bot-credential = credential
bot-inbox-unread = Trek can't look in that inbox yet: open it in Settings › { settings-page-connections } first, or leave out whose emails start it.
bot-inbox-pick = Pick the inbox it looks in, or leave out whose emails start it.
bot-saved = Saved.
## The list of bots

bot-row = { $bot }, { $status }
bot-row-new = { $bot }, { $status }, { $count } new
bot-board = Columns
bot-list-empty = Your bots show here.
bot-list-no-match = No bot by that name.
bot-platform-answered-by = { $platform } · { $bot } answers
bot-row-settings = { $bot }: settings
bot-browser-tip = { $bot }'s browser: sign in for it, or watch it work
## A bot's chat

bot-asked-from = From { $chat }
bot-attached = Attached: { $files }
bot-run-started = Run started { $when }.
bot-run-replies-off = Run started { $when }. Its answer is in Grok Bot: turn on { bot-replies } in settings to see answers here.
bot-run-elsewhere = Run started { $when }. Its answer is in Grok Bot.
bot-run-awaited = Run started { $when }. Its answer comes back here.
bot-run-unanswered = Run started { $when }. No answer came back: check the routine has Trek's reply instructions (settings › { bot-replies }).
bot-chat = Chat
bot-take-over = Take over
bot-hello-trek = Ask it something, and the answer comes back here.
bot-hello-trek-scheduled = { $bot } runs by itself, { $when }. Ask it something now, too.
bot-hello-telegram = When someone writes to { $bot }, it shows here, and you answer as the bot.
bot-hello-grok-replies = Send to run { $bot }'s routine in Grok Bot. What you type goes with the run as a note, and its answer comes back here.
bot-hello-grok = Send to run { $bot }'s routine in Grok Bot. What you type goes with the run as a note. Turn on { bot-replies } in its settings to see its answers here.
bot-hello-mausbot = Ask { $bot } something. It works in MausBot on this computer, and its answer shows here.
bot-hello-other = Nothing with { $bot } yet.
bot-next-new-thread = Your next message starts a new thread.
bot-attach-files = Attach files
bot-default-model = Its default model
bot-send-to = Send to { $bot }
bot-board-back = Back to the list
bot-board-note = The bot you picked and the ones busiest lately
## A routine's replies

bot-replies = Replies
bot-replies-on = Answers come back here
bot-replies-on-note = Through { $relay }. Each run carries where to answer and this bot's own reply token; Trek takes only answers signed with it, as plain text.
bot-replies-why = Grok Bot has no way for Trek to read a run's answer, so the bot sends it back to a relay of your own, which Trek reads. Trek runs no server of its own.
bot-relay = Relay
bot-relay-note = The relay is a small Cloudflare Worker in your own account (docs/bot-replies.md): its address goes here. It keeps answers for Trek to read, and can't fake one.
bot-replies-turn-on = Turn on replies
bot-replies-paste = Paste this into the routine's instruction (in Grok Bot, ask it to edit the routine). It holds no secret: where to answer comes with each run.
## A bot's settings

bot-of-trek = One of Trek's bots
bot-on-platform = On { $platform }
bot-role = Role
bot-instructions = Standing instructions
bot-description = Description
bot-short = Short description
bot-schedule-none = No schedule: it runs when you ask it something.
bot-schedule-paused = Paused: its schedule waits until you resume it.
bot-schedule-next = Next run { $when }.
bot-schedule = Schedule
bot-routine = Routine
bot-routine-each-time = What it does each time
bot-routine-when = When it runs
bot-save-to = Save to { $platform }
bot-read-from = Read from { $platform }
bot-controls = Controls
bot-lead-note = In a group chat, what you say without @ goes to it, and it splits bigger requests into parts for the others.
bot-run-now = Run now
bot-run-now-replies = Starts the routine in Grok Bot. Its answer comes back to the chat.
bot-run-now-grok = Starts the routine in Grok Bot. Its answer shows there.
bot-run-now-trek = Does what it does on its schedule, now.
bot-take-over-webhook = Removes the bot's webhook so its messages come to Trek.
bot-take-over-other = Stop the other program first. Then Trek reads the bot's messages.
bot-open-grok = Open in Grok Bot
bot-open-grok-note = Its chat, its schedule and what the routine does.
bot-remove-trek = Trek forgets this bot. Its threads stay, as any thread.
bot-remove-told = Trek forgets this bot. { $what }
bot-remove-muse = Trek forgets this bot and signs it out here. Muse itself stays as it is.
bot-remove-other = Trek forgets this bot and deletes its credential from the keychain. The bot itself stays on its platform.
bot-remove-sure = Remove, sure?
bot-shuffle = Shuffle
bot-picture-yours = Your picture
## A new bot

bot-mail-none = It needs a Gmail account you've added to Trek.
bot-mail-add = Add Gmail
bot-mail-inbox = Inbox
bot-can-use = It can use
bot-starts-on-mail = Starts on an email
bot-role-line = { $role }: { $note }
bot-works-in = Works in
bot-study-folder = { $folder } (your study folder: its conversations are study sessions)
bot-agent-default = { $agent } (your default)
bot-runs-on = Runs on
bot-make = Make { $bot }
bot-make-scheduled = Run it on a schedule
bot-have-one = Have a bot already?
bot-connect-it = Connect it
bot-connect-one = Connect one from Telegram, MausBot, Manus, OpenAI, xAI, Grok Bot or your own endpoint
bot-kinds = Kinds of bots
bot-kinds-note = Pick a kind to start from.
bot-kinds-all = All kinds
bot-all-kinds = All kinds of bots
bot-pick-kind = Pick another kind
bot-kind-first = Good first bot
bot-kind-first-row = { $role }: { $what }. Good first bot
bot-kind-does = What it does
bot-kind-make = Make this bot
bot-kind-change = You can change everything about it.
bot-kind-preview = { $role }, preview
bot-kind-said = { $role }. { $what } Runs: { $when }.
bot-hire-project-first = Choose the project it works in.
## A bot that looks after a project's code each week

bot-upkeep-study-folder = That's your study folder. Choose a code project.
bot-upkeep-choose = Choose project
bot-upkeep-choose-one = Choose a project
bot-upkeep-folder = Another folder…
bot-upkeep-may-do = What it may do
bot-upkeep-every = { $weekday ->
    [1] Every Monday
    [2] Every Tuesday
    [3] Every Wednesday
    [4] Every Thursday
    [5] Every Friday
    [6] Every Saturday
   *[7] Every Sunday
}
bot-upkeep-at = At { $time }
bot-upkeep-ends = Has its own copy of the project, and opens one draft pull request at most. Never merges, releases or comments.
bot-upkeep-may = { $access } { bot-upkeep-ends }
bot-not-a-repository = { $folder } isn't a git repository. Choose a project that is one.
## Connecting a bot from elsewhere

bot-mausbot-get = Get MausBot
bot-mausbot-kept = Chat only. Kept in your system keychain, never in a file or a log.
bot-mausbot-connect = Connect to MausBot
bot-mausbot-allow = Press Allow in MausBot
bot-mausbot-code = MausBot shows a card asking to let Trek in, with this code. Check it matches, then press Allow.
bot-mausbot-waiting = Waiting for Allow
bot-back-to-new = Back to { bot-new }
bot-connect = Connect a bot
bot-connect-note = Pick where it lives. Its key goes in your system keychain, nowhere else.
bot-back-to-platforms = Back to platforms
bot-connect-platform = Connect a { $platform } bot
bot-credential-label = Credential
bot-credential-note = Kept in your system keychain only. Never in a file or a log.
bot-credential-page = Where to get it
bot-check = Check
bot-check-list = Check and list bots
bot-models = It can use: { $models }
bot-grok-id-label = Bot ID (for { bot-open-grok })
bot-grok-id = Bot ID
bot-add = Add bot
bot-add-count = { $count ->
    [one] Add 1 bot
   *[other] Add { $count } bots
}
bot-empty-title = Give a bot a job, and it keeps doing it.
bot-empty-note = It remembers what you tell it, works when you ask or on a schedule, and says when it needs you.
## A bot's state

bot-group-placeholder = Message the group · @ names a bot
bot-runs = Runs { $when }
bot-scheduled = Scheduled
bot-muse-role = Meta's assistant
bot-steps-before = { $count ->
    [one] and 1 earlier step
   *[other] and { $count } earlier steps
}
bot-steps = { $count ->
    [one] 1 step
   *[other] { $count } steps
}
bot-steps-failed = { $steps }, { $failed } failed
bot-steps-said = What it said before
bot-steps-hide = { $steps }: hide
bot-steps-show = { $steps }: show
bot-interrupted = Interrupted when Trek closed
bot-thinking = Thinking…
bot-working = Working…
bot-status-idle = Idle
bot-status-timer = On a timer
bot-finished-in = Finished in { $took }
bot-ask-run = Run { $bot } with a note
bot-ask-as = Write as { $bot }
bot-list-more = { $items } and { $count } more
bot-next-today = today at { $time }
bot-next-day = { $weekday } { $day } { $month } at { $time }
bot-next-soon = soon
bot-clock-day = { $day } { $month }
bot-when-daily = every day at { $time }
bot-when-weekdays = weekdays at { $time }
bot-when-weekly = { $weekday ->
    [1] Mondays
    [2] Tuesdays
    [3] Wednesdays
    [4] Thursdays
    [5] Fridays
    [6] Saturdays
   *[7] Sundays
} at { $time }
bot-when-hours = { $hours ->
    [1] every hour
   *[other] every { $hours } hours
}
bot-when-scheduled = On a schedule
bot-when-email = When an email comes in
bot-when-email-awaited = When an email you're waiting for comes in
bot-when-asked = When you ask
bot-when-asked-and-review = When you ask, and { $when } to review
bot-when-asked-or-set = When you ask, or on a schedule you set
## What a bot is doing now

bot-now-answered = Answered, and still at work
bot-now-writing = Writing it up
bot-now-next = Thinking about the next step
bot-now-offline = Waiting for the connection
bot-now-failed = It couldn't finish
bot-now-reply-wanted = { $who } is waiting for a reply
bot-allow-early = It has only just asked. Read it, then press Allow again.
bot-again-early = It has only just ended. Press Try again to send it again.
bot-file-show = Show { $file } in its folder
bot-files-more = and { $count } more
## Bots at work: what goes wrong, and what their Activity and alerts say

bot-key-not-saved = Its key couldn't be saved: { $error }
bot-file-kept = Trek couldn't read what it saved for your bots. Open Trek again, then try this again.
bot-agent-cant-run = Its agent, { $agent }, can't run now. Sign in to it or turn it on in Settings, or pick another agent for this bot.
bot-run-waits = Its run waits: { $why }
bot-run-not-written = Its run is due, but Trek couldn't write that down, so it waits: { $error }
bot-name-needed = Give the bot a name.
bot-no-credential-needed = Trek's own bots need no credential.
bot-not-here = That bot isn't here any more.
bot-key-needed = Paste its key first.
bot-log-connected-again = Connected again
bot-log-added = Added
bot-log-added-from = Added from { $platform }
bot-agent-refused = Bots can't run on { $agent }: it also uses the connections in its own settings, and Trek can't keep it to the ones the bot was given. Pick Claude Code or Codex for the bot.
bot-log-made = Made in Trek
bot-log-key-again = Credential given again
bot-log-task = Was given a task
bot-paused-send = This bot is paused: resume it to send.
bot-replies-no-token = Its reply token isn't available in the keychain. Unlock it, or turn Replies off and on again in settings.
bot-mausbot-sign-in-gone = Trek's MausBot sign-in isn't in the keychain any more. Connect MausBot again (New bot › Connect).
bot-credential-gone-again = Its credential isn't in the keychain any more: remove the bot and add it again.
bot-credential-gone = Its credential isn't in the keychain any more.
bot-platform-unreached = Trek can't reach its platform.
bot-gone = That bot is gone.
bot-picture-not-copied = Couldn't copy the picture: { $error }
bot-folder-gone = Couldn't start: its folder { $folder } isn't there any more. Put it back, or pick another in its settings.
bot-thread-not-started = Couldn't start its thread: { $error }
bot-log-routine = Ran its routine
bot-log-conversation = Started a conversation
bot-log-setup = Changed its setup
bot-no-adapter = No adapter for this platform.
bot-log-setup-failed = Couldn't change its setup: { $error }
bot-trek-closed = Trek closed.
bot-routine-needed = Give it a routine first (Configure): what to do when it runs.
bot-log-run = Started a run
bot-log-took-over = Took over reading it
bot-replies-only-grok = Only a Grok Bot routine answers this way.
bot-log-replies-on = Replies on, through { $relay }
bot-log-replies-off = Replies off
bot-log-replies-set-aside = Set aside { $count ->
    [one] 1 message
   *[other] { $count } messages
} on its reply relay: not its signed answer to a run from Trek
bot-alert-someone = Someone
bot-alert-wrote = { $who } wrote to { $bot }
## A bot in a chat app: how Trek reads it

bot-reading-paused = Paused. Messages wait at { $app } until you resume.
bot-reading-connected = Connected to { $app }.
bot-reading-retrying = Can't reach { $app }: { $why }. Trying again in { $seconds } s; messages wait there meanwhile.
bot-reading-connecting = Connecting to { $app }…
bot-conflict-still = Another program still reads this bot's messages, so { bot-take-over } didn't hold. Stop it where it runs (another computer or a server), then press { bot-take-over } again.
bot-unreached = Can't reach { $app }. Trying again in { $seconds } s; messages wait there meanwhile.
bot-log-answers = { $bot } answers for it
bot-log-you-answer = You answer for it, from Trek
bot-log-unpaired = Unpaired { $name }
bot-log-reached-again = Reached { $platform } again
bot-log-unreached = Can't reach { $platform }: { $why }
bot-log-paired = Paired with { $person }
bot-alert-paired = { $person } paired with { $bot } on { $platform }
bot-log-no-answer = Couldn't answer in the chat: { $error }
bot-log-chat-allowed = Allowed from the chat: { $what }
bot-log-chat-denied = Denied from the chat: { $what }
bot-log-remembered = Remembered: { $note }
## A group's chat: why it stopped

bot-group-only-trek = Only Trek's own bots can be in a group.
bot-group-gone = That group is gone.
bot-group-cannot-run = it can't run here.
bot-log-joined-group = Joined the group { $group }
bot-group-no-thread = its thread didn't start: { $error }
bot-group-skipped = it stopped before answering.
bot-group-was-stopped = it was stopped.
bot-group-thread-failed = its thread failed.
## The card for a bot's call to a connection, and what its Activity keeps of it

asks-always-bot = what a bot sends, submits, deletes, buys or shares
bot-card-who-unsaid = This call doesn't say who gets it.
bot-card-address-out = The address is sent out, so check that nothing of yours is in it.
bot-wants-open-address = { $bot } wants to open an address with { $server }
bot-wants-change-shared-event = { $bot } wants to change an event with other people on it
bot-wants-send = { $bot } wants to send something another person gets
bot-wants-submit = { $bot } wants to submit or make something final
bot-wants-delete = { $bot } wants to delete something
bot-wants-spend = { $bot } wants to spend money
bot-wants-share = { $bot } wants to change who can see or do things
bot-wants-calendar = { $bot } wants to change your calendar
bot-log-connection-removed = No longer has { $name }: it was removed from Connections
bot-log-access-changed = Changed its access
bot-log-changed-outside = Changes made outside Trek are in use now
bot-log-blocked = Blocked { $tool } on { $server }: { $why }
bot-log-you-allowed = You allowed { $tool }
bot-log-you-declined = You declined { $tool }
bot-log-you-silent = You didn't answer { $tool }
## The cards of a bot with the Career template

bot-wants-read-cv = { $bot } wants to read your CV and drafts
bot-card-cv-started = It started by itself, on someone else's words, and what it reads here can end up in what it writes. Allow it only if this work needs your CV.
bot-card-cv-chat = It's answering someone in a chat app, and what it reads here can end up there. Allow it only if that's you, or someone you'd show your CV to.
bot-wants-open-page = { $bot } wants to open a page
bot-card-page = Trek reads this page for it, without signing in. The address is sent to { $site }, so check that nothing of yours is in it.
bot-wants-profile-pr = { $bot } wants to open a pull request on your GitHub profile
bot-card-profile-pr = Opens a pull request on { $repository }. Anyone can see it, and nothing changes on your profile until you merge it.
bot-card-profile-file = { $file } (− goes, + comes):
bot-card-profile-endings = Its line endings become all the same, too.
bot-card-description = Description: { $description }
bot-log-read-page = Read a page at { $site }
bot-log-opened = Opened { $address }
bot-log-weekly-on = Turned its weekly check on
bot-log-weekly-off = Turned its weekly check off
bot-log-weekly = Its weekly check
## Muse using Trek: what goes wrong, and what its Activity keeps

asks-always-muse = what Muse does here
asks-always-muse-threads = what Muse's threads do
bot-muse-allow-first = macOS needs your permission for Trek to read its keys: press { managers-allow-access }.
bot-muse-add-first = Add Muse first.
bot-muse-no-worker = Couldn't make the Worker: { $error }
bot-muse-reading-keys = Trek is still reading Muse's keys. Try again in a moment.
bot-muse-bad-address = The address is the one wrangler printed, like { $example }.
bot-muse-keys-kept = Couldn't replace the keys: { $error }
bot-muse-trouble = Can't reach Trek
bot-log-muse-on = Turned on
bot-log-muse-off = Turned off
bot-log-muse-off-phone = Turned off on the phone
bot-log-muse-key = Replaced Muse's key
bot-log-muse-was-off = Muse was turned off.
bot-log-muse-key-replaced = Muse's key was replaced.
bot-log-muse-changed = Message “{ $title }”: not done. Its agent or access changed while Muse waited.
bot-log-muse-unanswered = { $what }: not answered
bot-log-muse-old-key = Refused a call with a key Trek doesn't take any more
bot-log-muse-too-many = Refused: too many calls in a minute
bot-log-muse-unreadable = Refused a call Trek couldn't read
bot-log-muse-again = { $what }: asked again
bot-log-muse-refused = { $what }: refused. { $why }
bot-log-muse-allowed = { $what }: allowed
bot-muse-in-project = { $what } in “{ $project }”
## What Muse did in Trek, in its Activity: before ": allowed", ": refused" and the like

bot-muse-list-projects = List projects
bot-muse-list-threads = List threads
bot-muse-read-thread = Read a thread
bot-muse-read-transcript = Read a transcript
bot-muse-look-files = Look at changed files
bot-muse-read-diff = Read a diff
bot-muse-look-sub-agents = Look at sub-agents
bot-muse-look-background = Look at background work
bot-muse-list-needs-you = List what needs you
bot-muse-see-new = See what's new
bot-muse-search = Search threads
bot-muse-look-usage = Look at usage
bot-muse-look-basecamp = Look at { sidebar-basecamp }
bot-muse-read-notes = Read notes
bot-muse-look-bots = Look at bots
bot-muse-look-staff = Look at staff
bot-muse-look-settings = Look at settings
bot-muse-list-models = List models
bot-muse-look-connections = Look at connections
bot-muse-search-catalog = Search the catalogue
bot-muse-list-computers = List computers
bot-muse-list-requests = List its requests
bot-muse-start-thread = Start a thread
bot-muse-send-message = Send a message
bot-muse-message-bot = Message a bot
bot-muse-stop-thread = Stop a thread
bot-muse-change-thread = Change a thread
bot-muse-change-setting = Change a setting
bot-muse-write-note = Write a note
bot-muse-change-note = Change a note
bot-muse-pause-bot = Pause a bot
bot-muse-pause-staff = Pause the staff
bot-muse-connection-off = Turn off a connection
bot-muse-answer-agent = Answer an agent
bot-muse-change-access = Change access
bot-muse-act-thread = Act on a thread
bot-muse-use-git = Use git
bot-muse-change-connection = Change a connection
bot-muse-hire-bot = Hire a bot
bot-muse-change-bot = Change a bot
bot-muse-ask-staff = Ask the staff
bot-muse-answer-for-bot = Answer for a bot
bot-muse-change-staff = Change the staff
bot-muse-change-trek = Change Trek
## What Muse has done in Trek

bot-deed-rename = { $how ->
    [wants] Muse wants to rename { $name } to { $to }
    [did] Renamed { $name } to { $to }.
   *[does] Rename { $name } to { $to }
}
bot-deed-pin = { $how ->
    [wants] Muse wants to pin { $name }
    [did] Pinned { $name }.
   *[does] Pin { $name }
}
bot-deed-unpin = { $how ->
    [wants] Muse wants to unpin { $name }
    [did] Unpinned { $name }.
   *[does] Unpin { $name }
}
bot-deed-settle = { $how ->
    [wants] Muse wants to settle { $name }
    [did] Settled { $name }.
   *[does] Settle { $name }
}
bot-deed-unsettle = { $how ->
    [wants] Muse wants to bring { $name } back from Settled
    [did] Brought { $name } back from Settled.
   *[does] Bring { $name } back from Settled
}
bot-deed-archive = { $how ->
    [wants] Muse wants to archive { $name }
    [did] Archived { $name }.
   *[does] Archive { $name }
}
bot-deed-wake = { $how ->
    [wants] Muse wants to wake { $name }
    [did] Woke { $name }.
   *[does] Wake { $name }
}
bot-deed-at-reset = { $how ->
    [wants] Muse wants to have { $name } go on when its limit resets
    [did] { $name } goes on when its limit resets.
   *[does] Have { $name } go on when its limit resets
}
bot-deed-not-at-reset = { $how ->
    [wants] Muse wants to have { $name } wait when its limit resets
    [did] { $name } waits when its limit resets.
   *[does] Have { $name } wait when its limit resets
}
bot-deed-try-again = { $how ->
    [wants] Muse wants to have { $name } try again now
    [did] Had { $name } try again.
   *[does] Have { $name } try again now
}
bot-deed-resume = { $how ->
    [wants] Muse wants to resume { $name }
    [did] Resumed { $name }.
   *[does] Resume { $name }
}
bot-deed-compact = { $how ->
    [wants] Muse wants to compact { $name }
    [did] Asked the agent of { $name } to compact it.
   *[does] Compact { $name }
}
bot-deed-unqueue = { $how ->
    [wants] Muse wants to remove a message from { $name }'s queue
    [did] Removed a message from { $name }'s queue.
   *[does] Remove a message from { $name }'s queue
}
bot-deed-agent = { $how ->
    [wants] Muse wants to move { $name } to { $agent }
    [did] { $name } goes on with { $agent } from its next message.
   *[does] Move { $name } to { $agent }
}
bot-deed-model = { $how ->
    [wants] Muse wants to switch { $name } to { $model }
    [did] Switched { $name } to { $model }.
   *[does] Switch { $name } to { $model }
}
bot-deed-effort = { $how ->
    [wants] Muse wants to switch { $name } to { $effort } effort
    [did] Switched { $name } to { $effort } effort.
   *[does] Switch { $name } to { $effort } effort
}
bot-deed-plan-on = { $how ->
    [wants] Muse wants to switch { $name } to plan mode on
    [did] Switched { $name } to plan mode on.
   *[does] Switch { $name } to plan mode on
}
bot-deed-plan-off = { $how ->
    [wants] Muse wants to switch { $name } to plan mode off
    [did] Switched { $name } to plan mode off.
   *[does] Switch { $name } to plan mode off
}
bot-deed-delete = { $how ->
    [wants] Muse wants to delete { $name }
    [did] Deleted { $name }.
   *[does] Delete { $name }
}
bot-deed-undo-turn = { $how ->
    [wants] Muse wants to undo the last turn of { $name }
    [did] Undid the last turn of { $name }.
   *[does] Undo the last turn of { $name }
}
bot-deed-retry-turn = { $how ->
    [wants] Muse wants to retry the last turn of { $name }
    [did] Retried the last turn of { $name }.
   *[does] Retry the last turn of { $name }
}
bot-deed-fork = { $how ->
    [wants] Muse wants to fork { $name }
    [did] Forked { $name }.
   *[does] Fork { $name }
}
bot-deed-stop-background = { $how ->
    [wants] Muse wants to stop background work in { $name }
    [did] Stopped background work in { $name }.
   *[does] Stop background work in { $name }
}
bot-deed-stop-sub-agent = { $how ->
    [wants] Muse wants to stop a sub-agent of { $name }
    [did] Stopped a sub-agent of { $name }.
   *[does] Stop a sub-agent of { $name }
}
bot-deed-send-checks = { $how ->
    [wants] Muse wants to send the failing checks to { $name }
    [did] Sent the failing checks to { $name }.
   *[does] Send the failing checks to { $name }
}
bot-deed-other-account = { $how ->
    [wants] Muse wants to go on with { $name } on another account
    [did] { $name } goes on with another account.
   *[does] Go on with { $name } on another account
}
bot-deed-new-access = { $how ->
    [wants] Muse wants to start every new thread with “{ $level }”
    [did] New threads start with “{ $level }”.
   *[does] Start every new thread with “{ $level }”
}
bot-deed-access = { $how ->
    [wants] Muse wants to give { $name } “{ $level }”
    [did] Gave { $name } “{ $level }”.
   *[does] Give { $name } “{ $level }”
}
bot-deed-answer = { $how ->
    [wants] Muse wants to answer { $name }
    [did] Answered { $name }.
   *[does] Answer { $name }
}
bot-deed-plan-approve = { $how ->
    [wants] Muse wants to approve the plan of { $name }
    [did] Approved the plan of { $name }.
   *[does] Approve the plan of { $name }
}
bot-deed-plan-change = { $how ->
    [wants] Muse wants to ask for changes to the plan of { $name }
    [did] Asked for changes to the plan of { $name }.
   *[does] Ask for changes to the plan of { $name }
}
bot-deed-push = { $how ->
    [wants] Muse wants to push { $name }
    [did] Pushed { $name }.
   *[does] Push { $name }
}
bot-deed-switch-branch = { $how ->
    [wants] Muse wants to switch { $name } to another branch
    [did] Switched { $name } to another branch.
   *[does] Switch { $name } to another branch
}
bot-deed-merge-worktree = { $how ->
    [wants] Muse wants to merge the worktree of { $name }
    [did] Merged the worktree of { $name }.
   *[does] Merge the worktree of { $name }
}
bot-deed-remove-worktree = { $how ->
    [wants] Muse wants to remove the worktree of { $name }
    [did] Removed the worktree of { $name }.
   *[does] Remove the worktree of { $name }
}
bot-deed-new-model = { $how ->
    [wants] Muse wants to change the model of new { $agent } threads to { $model }
    [did] Changed the model of new { $agent } threads to { $model }.
   *[does] Change the model of new { $agent } threads to { $model }
}
bot-deed-own-model = { $how ->
    [wants] Muse wants to change the model of new { $agent } threads to its own
    [did] Changed the model of new { $agent } threads to its own.
   *[does] Change the model of new { $agent } threads to its own
}
bot-deed-new-effort = { $how ->
    [wants] Muse wants to change the effort of new threads to { $effort }
    [did] Changed the effort of new threads to { $effort }.
   *[does] Change the effort of new threads to { $effort }
}
bot-deed-write-note = { $how ->
    [wants] Muse wants to write a note
    [did] Wrote the note { $title }.
   *[does] Write a note
}
bot-deed-change-note = { $how ->
    [wants] Muse wants to write over the note { $title }
    [did] Changed the note { $title }.
   *[does] Write over the note { $title }
}
bot-deed-delete-note = { $how ->
    [wants] Muse wants to delete the note { $title }
    [did] Deleted the note { $title }.
   *[does] Delete the note { $title }
}
bot-deed-pause-bot = { $how ->
    [wants] Muse wants to pause the bot { $bot }
    [did] Paused the bot { $bot }.
   *[does] Pause the bot { $bot }
}
bot-deed-resume-bot = { $how ->
    [wants] Muse wants to resume the bot { $bot }
    [did] Resumed the bot { $bot }.
   *[does] Resume the bot { $bot }
}
bot-deed-remove-bot = { $how ->
    [wants] Muse wants to remove the bot { $bot }
    [did] Removed the bot { $bot }.
   *[does] Remove the bot { $bot }
}
bot-deed-hire-bot = { $how ->
    [wants] Muse wants to hire the bot { $bot }
    [did] Hired the bot { $bot }.
   *[does] Hire the bot { $bot }
}
bot-deed-tell-bot = { $how ->
    [wants] Muse wants to send a message to the bot { $bot }
    [did] Sent a message to the bot { $bot }.
   *[does] Send a message to the bot { $bot }
}
bot-deed-pause-staff = { $how ->
    [wants] Muse wants to pause the staff
    [did] Paused the staff.
   *[does] Pause the staff
}
bot-deed-resume-staff = { $how ->
    [wants] Muse wants to resume the staff
    [did] Resumed the staff.
   *[does] Resume the staff
}
bot-deed-ask-staff = { $how ->
    [wants] Muse wants to ask the staff for something
    [did] Asked the staff.
   *[does] Ask the staff for something
}
bot-deed-staff-more = { $how ->
    [wants] Muse wants to let the staff spend { $amount } more today
    [did] Let the staff spend { $amount } more today.
   *[does] Let the staff spend { $amount } more today
}
bot-deed-bot-more = { $how ->
    [wants] Muse wants to let { $bot } spend { $amount } more today
    [did] Let { $bot } spend { $amount } more today.
   *[does] Let { $bot } spend { $amount } more today
}
bot-deed-staff-stop = { $how ->
    [wants] Muse wants to stop a request the staff is working on
    [did] Stopped the staff's request.
   *[does] Stop a request the staff is working on
}
bot-deed-staff-go-on = { $how ->
    [wants] Muse wants to have the staff go on with a request that was cut off
    [did] The staff goes on with it.
   *[does] Have the staff go on with a request that was cut off
}
bot-deed-part-send = { $how ->
    [wants] Muse wants to send { $bot } its part
    [did] Sent { $bot } its part.
   *[does] Send { $bot } its part
}
bot-deed-part-refuse = { $how ->
    [wants] Muse wants to say no to a part for { $bot }
    [did] Said no to the part for { $bot }.
   *[does] Say no to a part for { $bot }
}
bot-deed-part-skip = { $how ->
    [wants] Muse wants to have the staff go on without { $bot }
    [did] The staff goes on without { $bot }.
   *[does] Have the staff go on without { $bot }
}
bot-deed-staff-set-up = { $how ->
    [wants] Muse wants to set up the staff
    [did] Set up the staff.
   *[does] Set up the staff
}
bot-deed-staff-change = { $how ->
    [wants] Muse wants to change who is on the staff
    [did] Changed who is on the staff.
   *[does] Change who is on the staff
}
bot-deed-connection-off = { $how ->
    [wants] Muse wants to turn off { $name }
    [did] Turned off { $name }.
   *[does] Turn off { $name }
}
bot-deed-connection-on = { $how ->
    [wants] Muse wants to turn on { $name }
    [did] Turned on { $name }.
   *[does] Turn on { $name }
}
bot-deed-connection-fill = { $how ->
    [wants] Muse wants to fill in { $name }
    [did] Filled in { $name }.
   *[does] Fill in { $name }
}
bot-deed-connection-sign-in = { $how ->
    [wants] Muse wants to sign in to { $name }
    [did] Opened the sign-in of { $name }.
   *[does] Sign in to { $name }
}
bot-deed-connection-sign-out = { $how ->
    [wants] Muse wants to sign out of { $name }
    [did] Signed out of { $name }.
   *[does] Sign out of { $name }
}
bot-deed-connection-remove = { $how ->
    [wants] Muse wants to remove { $name }
    [did] Removed { $name }.
   *[does] Remove { $name }
}
bot-deed-connection-add = { $how ->
    [wants] Muse wants to add the connection { $name }
    [did] Added { $name }. look_at connections says how it stands.
   *[does] Add the connection { $name }
}
bot-deed-rule-add = { $how ->
    [wants] Muse wants to add a rule: { $rule }
    [did] Added a rule: { $rule }.
   *[does] Add a rule: { $rule }
}
bot-deed-rule-remove = { $how ->
    [wants] Muse wants to remove a rule: { $rule }
    [did] Removed a rule: { $rule }.
   *[does] Remove a rule: { $rule }
}
bot-deed-reset = { $how ->
    [wants] Muse wants to spend a reset of { $agent }'s limit
    [did] Spent a reset of { $agent }'s limit.
   *[does] Spend a reset of { $agent }'s limit
}
bot-deed-default-agent = { $how ->
    [wants] Muse wants to start new threads on { $agent }
    [did] Done: start new threads on { $agent }.
   *[does] Start new threads on { $agent }
}
bot-deed-follow-steer = { $how ->
    [wants] Muse wants to have messages to a working thread steer it
    [did] Done: have messages to a working thread steer it.
   *[does] Have messages to a working thread steer it
}
bot-deed-follow-queue = { $how ->
    [wants] Muse wants to have messages to a working thread wait for it
    [did] Done: have messages to a working thread wait for it.
   *[does] Have messages to a working thread wait for it
}
bot-deed-push-on = { $how ->
    [wants] Muse wants to turn on notifications to your phone
    [did] Done: turn on notifications to your phone.
   *[does] Turn on notifications to your phone
}
bot-deed-push-off = { $how ->
    [wants] Muse wants to turn off notifications to your phone
    [did] Done: turn off notifications to your phone.
   *[does] Turn off notifications to your phone
}
bot-deed-push-away = { $how ->
    [wants] Muse wants to notify your phone only while you're away
    [did] Done: notify your phone only while you're away.
   *[does] Notify your phone only while you're away
}
bot-deed-push-always = { $how ->
    [wants] Muse wants to notify your phone always
    [did] Done: notify your phone always.
   *[does] Notify your phone always
}
bot-deed-push-server = { $how ->
    [wants] Muse wants to send your phone's notifications through another server
    [did] Done: send your phone's notifications through another server.
   *[does] Send your phone's notifications through another server
}
bot-deed-push-topic = { $how ->
    [wants] Muse wants to replace the address your phone's notifications go to
    [did] Done: replace the address your phone's notifications go to.
   *[does] Replace the address your phone's notifications go to
}
bot-deed-settle-never = { $how ->
    [wants] Muse wants to have Trek never settle threads by itself
    [did] Done: have Trek never settle threads by itself.
   *[does] Have Trek never settle threads by itself
}
bot-deed-interrupted-on = { $how ->
    [wants] Muse wants to have Trek resume threads it cut off by quitting
    [did] Done: have Trek resume threads it cut off by quitting.
   *[does] Have Trek resume threads it cut off by quitting
}
bot-deed-interrupted-off = { $how ->
    [wants] Muse wants to have Trek not resume threads it cut off by quitting
    [did] Done: have Trek not resume threads it cut off by quitting.
   *[does] Have Trek not resume threads it cut off by quitting
}
bot-deed-accounts-on = { $how ->
    [wants] Muse wants to have threads go on with another account at a limit
    [did] Done: have threads go on with another account at a limit.
   *[does] Have threads go on with another account at a limit
}
bot-deed-accounts-off = { $how ->
    [wants] Muse wants to have threads not go on with another account at a limit
    [did] Done: have threads not go on with another account at a limit.
   *[does] Have threads not go on with another account at a limit
}
bot-deed-snooze = { $how ->
    [wants] Muse wants to snooze
    [did] Snoozed
   *[does] Snooze
} { $name } { $until ->
    [hour] for an hour
    [hours] for three hours
    [tomorrow] until tomorrow morning
    [week] for a week
    [reset] until its limit resets
   *[time] until { $time }
}{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-merge = { $how ->
    [wants] Muse wants to merge
    [did] Began to merge
   *[does] Merge
} { $kind ->
    [pr] pull request
   *[run] run
}{ $number } { $title }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-conflicts = { $how ->
    [wants] Muse wants to have an agent fix the conflicts and push, for
    [did] An agent fixes the conflicts and pushes, for
   *[does] Have an agent fix the conflicts and push, for
} { $kind ->
    [pr] pull request
   *[run] run
}{ $number } { $title }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-rerun = { $how ->
    [wants] Muse wants to rerun the failed checks of
    [did] Reran the failed checks of
   *[does] Rerun the failed checks of
} { $kind ->
    [pr] pull request
   *[run] run
}{ $number } { $title }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-commit = { $how ->
    [wants] Muse wants to commit
    [did] Committed
   *[does] Commit
} { $count ->
    [one] 1 file
   *[other] { $count } files
} in { $name }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-theme = { $how ->
    [wants] Muse wants to change
    [did] Changed
   *[does] Change
} Trek's theme to { $theme }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-notifications = { $how ->
    [wants] Muse wants to change
    [did] Changed
   *[does] Change
} Trek's notifications to { $mode ->
    [banner_and_sound] banner and sound
   *[other] { $mode }
}{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-clone = { $how ->
    [wants] Muse wants to clone the project
    [did] Cloned
   *[does] Clone the project
} { $name }{ $how ->
    [did] .
   *[other] {""}
}{ $told ->
    [shared] {" "}It's shared with Muse, as all projects are.
    [not-shared] {" "}It isn't shared with Muse till the user does that.
   *[no] {""}
}
bot-deed-settle-after = { $how ->
    [wants] Muse wants to have Trek settle threads after
    [did] Done: have Trek settle threads after
   *[does] Have Trek settle threads after
} { $days ->
    [one] 1 day
   *[other] { $days } days
}{ $how ->
    [did] .
   *[other] {""}
}
bot-muse-thread = { $name } in { $project }
bot-muse-account = { $name } of { $account }
bot-muse-effort = { $effort }
bot-muse-when = { $weekday } { $day } { $month }, { $time }
bot-muse-rule = { $verdict ->
    [allow] always allow
    [ask] always ask about
   *[deny] always refuse
} { $kind ->
    [command] the command
    [edit] edits of
    [fetch] fetching
   *[tool] the tool
} { $pattern }
bot-muse-wants-start = Muse wants to start this thread
bot-muse-wants-send = Muse wants to send this message
bot-muse-wants-stop = Muse wants to stop this thread
bot-log-muse-yes = { $what }: you allowed it
bot-log-muse-yes-hour = { $what }: you allowed it, and more messages there for an hour
bot-log-muse-no = { $what }: you said no
bot-log-muse-not-done = { $what }: not done. { $why }
bot-log-muse-with-yes = You allowed it.
bot-log-muse-sent = Sent a message to { $name }.
bot-log-muse-hour = You allowed an hour of them.
bot-log-muse-stopped = Stopped { $name }.
## The lines of Muse's cards

bot-muse-card-project = Project: { $project }
bot-muse-card-agent = Agent: { $agent }
bot-muse-card-any-agent = Agent: the one you pick for new threads, { $agent } now
bot-muse-card-access = Access: { $level }
bot-muse-card-access-more = Access: { $level }, with your connections and Trek's tools
bot-muse-card-gets-more = It gets your connections and Trek's tools with it.
bot-muse-card-effort = Effort: { $effort }
bot-muse-card-plan = Plan mode: on
bot-muse-card-worktree = Works in: a new worktree
bot-muse-card-thread = Thread: { $name }
bot-muse-card-renamed = Muse renamed it from { $name }.
bot-muse-card-turn = The turn was asked: { $text }
bot-muse-card-files-back = Its files go back to how they were before it, where Trek kept them.
bot-muse-card-files-again = Its files go back to how they were before it, where Trek kept them, and the agent starts again.
bot-muse-card-failing = Failing: { $checks }
bot-muse-card-account = Account: { $account }
bot-muse-card-now = Now: { $now }
bot-muse-card-then = Then: { $then }
bot-muse-card-commit = Latest commit: { $commit }
bot-muse-card-into = { $head } into { $base }
bot-muse-card-merged = Its branch is deleted once it's merged.
bot-muse-card-branch = Branch: { $branch }
bot-muse-card-branch-stays = Branch: { $branch }, which stays
bot-muse-card-no-branch = no branch
bot-muse-card-branch-new = The branch is new there.
bot-muse-card-from = From: { $from }
bot-muse-card-goes-to = To: { $to }
bot-muse-card-into-line = Into: { $into }
bot-muse-card-commits = Commits: { $count }
bot-muse-card-file = - { $path }, { $is ->
    [new] new
    [changed] changed
    [deleted] deleted
   *[renamed] renamed
}, +{ $added } −{ $removed }
bot-muse-card-files-more = - and { $count } more
bot-muse-card-bot-goes = Its messages and what it keeps are deleted from Trek. This can't be undone.
bot-muse-card-bot-leaves = It leaves your staff, and stops what it does there.
bot-muse-card-role = Role: { $role }
bot-muse-card-runs = Runs: { $schedule }
bot-muse-card-routine = What it does each time:
bot-muse-card-instructions = Its instructions:
bot-muse-card-on = On: { $platform }
bot-muse-card-uses = It can use: { $connections }
bot-muse-card-staff-stops = Every bot on it stops, and starts nothing until you resume it.
bot-muse-card-its-request = Muse's request: { $request }
bot-muse-card-request = The request: { $request }
bot-muse-card-staff-to = Goes to: { $bot }, who leads it and can hand parts to:
bot-muse-card-bot-as = { $bot } as { $role }
bot-muse-card-bot-leads = { $bot } leads it
bot-muse-card-bot-new = { $bot }. New: { $can }
bot-muse-card-staff-gone = Off the staff, and stops what it does there: { $bots }
bot-muse-card-staff-resumes = Its bots go on with what was under way, and take messages and run their schedules again.
bot-muse-card-limit = Today's limit now: { $amount }
bot-muse-card-request-ends = Its bots stop, and it can't be gone on with.
bot-muse-card-leaves = { $agent }. It leaves this computer.
bot-muse-card-address = Address: { $address }
bot-muse-card-runs-here = Runs on this computer: { $command }
bot-muse-card-sign-in = The sign-in opens in Trek's Browser.
bot-muse-card-keys-go = Its keys and its sign-in go too.
bot-muse-card-next-session = Your agents can use it from their next session.
bot-muse-card-key-read = { $field }: { $reference }, read by Trek
bot-muse-card-key-sent = The key is sent to { $host }.
bot-muse-card-clone-runs = What's in it may run as soon as an agent starts there.
bot-muse-card-clone-shared = It's shared with Muse, as all projects are.
bot-muse-card-rule-holds = It holds for every agent, in every project.
bot-muse-card-rule-held = It held for every agent, in every project.
bot-muse-card-reset-spent = It's spent, and can't be had back.
bot-muse-card-push-says = They say what your agents are doing.
bot-muse-card-push-new = The ntfy app has to be given the new one.
## Why a change of Muse's can't be undone

bot-undo-no-muse = Muse isn't in Trek any more.
bot-undo-already = It has been undone already.
bot-undo-no-thread = That thread isn't there any more.
bot-undo-not-paused = It isn't paused any more.
bot-undo-failed = Trek couldn't put that back.
bot-undo-no-note = That note isn't there any more.
bot-undo-note-changed = The note was changed since, so it stays.
bot-undo-no-bot = That bot isn't there any more.
bot-undo-staff-look = Look at it in Staff first.
bot-undo-staff-resumed = The staff was resumed since, so it stays as it is.
bot-undo-no-connection = That connection isn't there any more.
## The roles a new bot can start from

bot-role-brief = Morning check
bot-role-brief-note = Each morning, lists what needs you across your projects.
bot-role-brief-short = Lists what needs you
bot-role-weekly = Weekly summary
bot-role-weekly-note = Every Friday, says what got done and what's still open.
bot-role-weekly-short = Says what got done and what's still open
bot-role-inbox = Inbox helper
bot-role-inbox-note = Starts when an email you're waiting for comes in, and drafts your reply.
bot-role-inbox-short = Drafts your reply
bot-role-researcher = Sources and facts
bot-role-researcher-note = Looks things up and answers with its sources.
bot-role-researcher-short = Looks things up, with its sources
bot-role-docs = Docs and notes
bot-role-docs-note = Keeps the README, changelog and release notes up to date.
bot-role-docs-short = Keeps the README and changelog current
bot-role-reviewer = Code review
bot-role-reviewer-note = Reads diffs and pull requests for real bugs.
bot-role-reviewer-short = Reads diffs and pull requests for real bugs
bot-role-issues = Issue triage
bot-role-issues-note = Reads new issues, reproduces them and drafts replies.
bot-role-issues-short = Reproduces new issues and drafts replies
bot-role-release = Release scout
bot-role-release-note = Checks merged work and failing runs, on a schedule.
bot-role-release-short = Checks merged work and failing runs
bot-role-flaky = Fix flaky tests
bot-role-flaky-note = Each week, finds a test that fails now and then, and fixes the cause.
bot-role-flaky-short = Fixes a test that fails now and then
bot-role-dead-code = Remove dead code
bot-role-dead-code-note = Each week, removes a little code that nothing uses.
bot-role-dead-code-short = Removes a little code that nothing uses
bot-role-stale-docs = Update docs
bot-role-stale-docs-note = Each week, corrects docs the code no longer matches.
bot-role-stale-docs-short = Corrects docs the code no longer matches
bot-role-study = Study partner
bot-role-study-note = Tutors you as Study does, from your phone too.
bot-role-study-short = Tutors you, from your phone too
bot-role-career-note = Drafts from your CV, keeps your profiles current and looks for jobs. You send and apply.
bot-role-career-short = Drafts from your CV and looks for jobs
bot-role-own-note = A role and instructions you write.
bot-role-own-short = A role and instructions you write
## What a bot can be given, by name

bot-tool-iphone = iPhone
bot-tool-app-store = App Store Connect
bot-tool-texts = Send texts
bot-tool-profile = GitHub profile
bot-tool-jobs = Job search
## The characters a bot can look like

bot-pal-kitten = Kitten
bot-pal-bunny = Bunny
bot-pal-axolotl = Axolotl
bot-pal-yeti = Yeti
bot-pal-frog = Frog
bot-pal-bear = Bear
bot-pal-dragon = Dragon
bot-pal-fox = Fox
bot-wears-scarf = Scarf
bot-wears-bow = Bow
bot-wears-headphones = Headphones
bot-wears-glasses = Glasses
bot-wears-bow-tie = Bow tie
bot-wears-beanie = Beanie
