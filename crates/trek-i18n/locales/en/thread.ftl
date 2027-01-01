server-continue = Continue
tool-agent = Agent
hub-pull-blocked = A thread is working in this folder: pull once it's done.
hub-git-done = { $command } done
hub-git-failed = { $command } failed
hub-publish = Publish branch
hub-changes = Changes
approval-messages-hour = Allow messages to this thread for an hour

## Comments on a diff

diff-comment-placeholder = Leave a comment
diff-comments-cleared = { $count ->
    [one] Cleared 1 comment
   *[other] Cleared { $count } comments
}
diff-comment = Comment
diff-comment-save = Comment
diff-lines = { $count ->
    [one] Line { $first }
   *[other] Lines { $first }-{ $last }
}
diff-lines-removed = { $count ->
    [one] Line { $first }
   *[other] Lines { $first }-{ $last }
}, removed
# These two go into the messages below them.
diff-on-lines = { $count ->
    [one] line { $first }
   *[other] lines { $first }-{ $last }
}
diff-on-lines-removed = { $count ->
    [one] line { $first }
   *[other] lines { $first }-{ $last }
}, removed
diff-comment-on = Comment on { $lines }
diff-comment-editing-on = Editing { $lines }
diff-comment-editing = Editing a comment
diff-comment-tip = Comment ({ $keys })
diff-send-tip = Send to agent ({ $keys })
diff-comments = { $count ->
    [one] 1 comment
   *[other] { $count } comments
}
diff-viewed = · { $viewed } of { $of } viewed

answer-image-missing = Image not found
answer-image-unreadable = Can't show this image here
server-yes = Yes
server-no = No

## Which computer something is on, or from

answer-on-machine = On { $machine }: { $path }
hub-source-on = On { $machine }
hub-source-image = Image { $number }
## What an agent asks

tool-question = Question

## The context card, from the ring under the composer

context-title = Context

## Archiving or deleting a thread

thread-archive-title = Archive “{ $title }”?
thread-archive-confirm = Archive
thread-delete-title = Delete “{ $title }”?
thread-delete-note = The thread and its transcript are deleted from Trek. This can't be undone.

## The files a turn changed, under its answer

changes-edited = { $count ->
    [one] Edited 1 file
   *[other] Edited { $count } files
}
changes-review = Review
changes-estimated = Counted from the agent's edits (no git checkpoints for this turn), so changes made by commands aren't in it.
changes-binary = binary
changes-renamed = { $path } · renamed from { $from }
changes-show-diff = Show the diff

## The overview: where a thread works and what it has to hand

hub-title = Overview
hub-hide = Hide overview
hub-show = Show overview
hub-source-attached = Attached
hub-source-mentioned = Mentioned
hub-source-edited = Edited
hub-source-read = Read
hub-lineage-gone = A thread no longer in Trek
hub-handed-over = Handed over
hub-where = Where
hub-open-in-file-manager = { -os.kind ->
    [mac] Open in Finder
    [windows] Open in File Explorer
   *[other] Open in File Manager
}
hub-open-more = Other ways to open
hub-run-add = Add a project action…
hub-run = Run { $action }
hub-run-more = Other actions to run
hub-run-edit = Edit actions…
hub-branch-elsewhere = in another worktree
hub-branch-default = default
hub-no-remote = No remote
hub-no-branch = Not on a branch
hub-no-remote-note = pull and push need one
hub-no-branch-note = switch to one to pull
hub-git-more = Other Git actions
hub-context = { $percent }% · { $used } of { $window }
hub-usage-resets = { $left }% left · resets { $when }
hub-agents = Sub-agents · { $count }
# The job's other agents, threads included; opens the Team tool.
hub-team = Team · { $count }
hub-agents-running = { $count } running
hub-agents-waiting = { $count } waiting
hub-agents-done = { $count } done
hub-agents-stopped = { $count } stopped
hub-this-thread = This thread
hub-sources = Sources
hub-source-fetched = Fetched
hub-sources-fewer = Show fewer
hub-sources-all = View all { $count }
hub-lineage = Lineage
hub-source-gone = { $path } isn't there any more

## Reading an answer aloud

speech-voice-mac = The Mac's voice
speech-voice-windows = Windows' voice
speech-failed = { $voice } couldn't read this aloud.
speech-failed-why = { $voice } couldn't read this aloud: { $why }
speech-nothing = There's nothing to read aloud.
speech-no-voice = This computer has no voice to read with.
## What came back from a sub-agent, a thread or a call

wake-thread = Thread “{ $title }” { $how ->
    [failed] failed
    [approval] needs your approval
    [paused] paused at its usage limit
    [resumed] carries on
    [interrupted] was interrupted
    [lost] can't be followed any more
   *[finished] finished
}
wake-threads = { $count } threads and sub-agents reported back
wake-a-thread = a thread
wake-call = What came of { $tool } at { $server }
wake-call-more = What came of { $tool } at { $server }, and { $count } more
wake-a-server = A server
wake-sub-agent = { $model } { $how ->
    [failed] failed on
    [stopped] was stopped on
   *[done] reported back on
} “{ $title }”
wake-sub-agents = { $count } sub-agents reported back
wake-a-sub-agent = A sub-agent
wake-a-task = a task
# News other agents on the same job posted to the board they share, handed to this one while it worked.
# $post is the post itself: “Port the parser” found: the cache key drops the locale.
team-news-one = { $post }
team-news = { $count } posts from the team
## Where a thread came from, and where its work went

lineage-started = Started thread
lineage-continued-in = Continued in
lineage-started-by = Started by
lineage-continued-from = Continued from
lineage-continued-on = Continued on
carry-worked-on = Worked on { $machine }
carry-home-in = in { $branch }, as the folder here changed meanwhile
carry-stayed-there = Stayed there: { $left }
carry-home-key-left-out = A key in a waiting message was left out
lineage-tip-sent-here = Another computer paired with Trek sent this thread here
handoff-tip = The new agent picks the conversation up from a recap of it
handoff-title = Context handoff
lineage-tip-elsewhere = An agent on another computer paired with Trek started this one
lineage-tip-gone = That thread was archived or deleted
lineage-tip-started = A thread this one's agent started: open it
lineage-tip-continued-in = This work went on in a new thread: open it
lineage-tip-started-by = Another thread's agent started this one: open it
lineage-tip-continued-from = This thread took over another's work: open it
## The turn, for a screen reader

turn-needs-you = { $name } needs you. { $why }
turn-needs-you-more = { $name } needs you. { $why } { $more } more after it.
approval-spoken-cut = { $heading }. { $start }… There's more in the card.
## The bar over the composer while a turn runs

steps-earlier = +{ $count } earlier
background-use-waiting = Waiting: you're using { $app }
background-use-chip = { $app } in the background
## A thread's background work

background-strip = Background
background-strip-count = · { $count } running
background-strip-stopping = Stopping…
background-strip-stop-tip = Stop it
background-strip-hide = Put away
background-strip-full-output = Full output
background-strip-not-shared = { $agent } doesn't share this task's output while it runs.
background-strip-output-note = The end of its output, read every few seconds.
background-strip-no-output = Nothing printed yet.
background-strip-reading = Reading its output…
background-strip-running = running
background-strip-watching = Watching
background-strip-task = Task
## A group of calls, in one line

# "Ran 3 commands, read 2 files, and edited 1 file". $place is first for the one that opens the
# line, with a capital.
activity-commands = { $place ->
    [first] Ran
   *[later] ran
} { $count ->
    [one] 1 command
   *[other] { $count } commands
}
activity-edits = { $place ->
    [first] Edited
   *[later] edited
} { $count ->
    [one] 1 file
   *[other] { $count } files
}
activity-reads = { $place ->
    [first] Read
   *[later] read
} { $count ->
    [one] 1 file
   *[other] { $count } files
}
activity-searches = { $place ->
    [first] Ran
   *[later] ran
} { $count ->
    [one] 1 search
   *[other] { $count } searches
}
activity-web-searches = { $place ->
    [first] Searched
   *[later] searched
} the web{ $count ->
    [one] { "" }
   *[other] { " " }{ $count } times
}
activity-fetches = { $place ->
    [first] Fetched
   *[later] fetched
} { $count ->
    [one] 1 page
   *[other] { $count } pages
}
activity-tools = { $place ->
    [first] Used
   *[later] used
} { $count ->
    [one] 1 tool
   *[other] { $count } tools
}
activity-agents = { $place ->
    [first] Started
   *[later] started
} { $count ->
    [one] 1 agent
   *[other] { $count } agents
}
activity-list = { $some }, and { $last }
activity-thought = Thought it through
activity-denied = { $denied } denied
activity-failed-and-denied = { $failed } failed, { $denied } denied
# $when is done, or now while the call runs.
activity-tools-looked-for = { $when ->
    [now] Looking for tools
   *[done] Looked for tools
}
activity-tools-loaded = { $when ->
    [now] Loading tools
   *[done] Loaded tools
}
activity-tools-loaded-count = { $when ->
    [now] Loading
   *[done] Loaded
} { $count ->
    [one] 1 tool
   *[other] { $count } tools
}
activity-tools-loaded-of = { $when ->
    [now] Loading
   *[done] Loaded
} { $server }'s tools
# For a $server whose name ends in s.
activity-tools-loaded-of-s = { $when ->
    [now] Loading
   *[done] Loaded
} { $server }' tools
## A call's row: its kind, before what it acted on

tool-run = Run command
tool-read = Read
tool-edit = Edit
tool-write = Write
tool-delete = Delete
tool-move = Move
tool-list = List files
tool-search = Search
tool-search-web = Search the web
tool-fetch = Fetch
tool-update-plan = Update plan
tool-plan = Plan
tool-think = Think
tool-other = Tool
tool-find = Find
## What the agent is doing, in a few words

doing-threads = Working with threads
doing-sub-agents = Working with sub-agents
doing-browser = Using the browser
doing-phone = Using your iPhone
doing-paper = Designing in Paper
doing-writing = Writing { $file }
doing-editing = Editing { $file }
doing-web-search = Searching the web
doing-reading-site = Reading { $site }
doing-reading-web = Reading the web
doing-agents = Sending agents out
doing-planning = Planning
doing-thinking = Thinking
doing-asking = Asking you
doing-tool = Using { $tool }
doing-exploring = Exploring the project
doing-commands = Running commands
doing-tests = Running tests
doing-building = Building
doing-checking = Checking the code
doing-formatting = Formatting
doing-installing = Installing dependencies
doing-app = Running the app
doing-committing = Committing
doing-pushing = Pushing
doing-pulling = Pulling
doing-git = Working with git
doing-reviewing = Reviewing changes
doing-github = Checking GitHub
doing-network = Calling the network
doing-containers = Working with containers
doing-script = Running a script
## Trek's tools for sub-agents and threads

threads-models = Listed the models
threads-task-status = Checked on a sub-agent
threads-task-result = Read a sub-agent's answer
threads-task-cancel = Stopped a sub-agent
threads-list = Listed its threads
team-tool-post = Posted to the team
team-tool-read = Read the team's board
threads-status = Checked on a thread
threads-read = Read a thread's answer
threads-send = Sent a thread a message
threads-search = Searched the transcript
threads-transcript = Read the transcript
threads-no-sub-agent = Couldn't start a sub-agent
threads-no-thread = Couldn't start a thread
threads-no-handoff = Couldn't hand off
## Trek's browser and iPhone tools

browser-open = Opened a page
browser-tabs = Listed the browser's tabs
browser-switch = Switched tabs
browser-close = Closed a tab
browser-back = Went back
browser-forward = Went forward
browser-reload = Reloaded the page
browser-snapshot = Read the page
browser-click = Clicked in the page
browser-type = Typed in the page
browser-fill-secret = Had Trek fill a sign-in
browser-press = Pressed a key in the page
browser-select = Chose an option
browser-hover = Hovered in the page
browser-scroll = Scrolled the page
browser-wait = Waited on the page
browser-screenshot = Took a screenshot of the page
browser-text = Read the page's text
browser-script = Ran a script in the page
phone-status = Checked the iPhone
phone-screenshot = Looked at the iPhone
phone-elements = Read the iPhone's screen
phone-wait = Waited on the iPhone
phone-tap = Tapped on the iPhone
phone-swipe = Swiped on the iPhone
phone-type = Typed on the iPhone
phone-key = Pressed a key on the iPhone
phone-home = Went to the iPhone's Home Screen
phone-open-app = Opened an app on the iPhone
phone-apps = Listed the iPhone's apps
phone-install = Installed an app on the iPhone
phone-files = Listed files on the iPhone
phone-push-file = Copied a file to the iPhone
phone-pull-file = Copied a file from the iPhone
phone-remove-file = Removed a file from the iPhone
phone-release = Let go of the iPhone
## Paper's tools

paper-guide = Read Paper's guide
paper-file-info = Looked at the file in Paper
paper-selection = Read what's selected in Paper
paper-layers = Read layers in Paper
paper-tree = Read the layer tree in Paper
paper-screenshot = Looked at a frame in Paper
paper-code = Read a frame's code from Paper
paper-styles = Read styles from Paper
paper-image = Read an image from Paper
paper-find = Searched the design in Paper
paper-font = Looked up a font in Paper
paper-tokens = Read Paper's design tokens
paper-files = Listed files in Paper
paper-comments = Read comments in Paper
paper-comment = Read a comment in Paper
paper-commenters = Read who commented in Paper
paper-artboard = Created an artboard in Paper
paper-draw = Drew in Paper
paper-restyle = Restyled in Paper
paper-text = Changed text in Paper
paper-rename-layers = Renamed layers in Paper
paper-duplicate = Duplicated in Paper
paper-move-layers = Moved layers in Paper
paper-delete = Deleted from Paper
paper-finish = Finished in Paper
paper-open-file = Opened a file in Paper
paper-create-file = Created a file in Paper
paper-create-folder = Created a folder in Paper
paper-rename-file = Renamed a file in Paper
paper-archive = Archived files in Paper
paper-restore = Restored files in Paper
paper-move-files = Moved files in Paper
paper-add-page = Added a page in Paper
paper-rename-pages = Renamed pages in Paper
paper-reorder-pages = Reordered pages in Paper
paper-resolve-comment = Resolved a comment in Paper
paper-create-tokens = Created design tokens in Paper
paper-change-tokens = Changed design tokens in Paper
paper-export = Exported from Paper
paper-export-pdf = Exported a PDF from Paper
paper-other = Used Paper: { $tool }
## What the thread cost, under the composer

cost-in-plan = ≈ { $cost } at API prices · included in plan
# The thread's own spend is billed per token, what follows ≈ is at API prices.
cost-with-consults = { $own } + ≈ { $consults } from consults
cost-with-sub-agents = { $own } + ≈ { $sub_agents } from sub-agents
cost-local = Runs on { -this-computer }, nothing is billed
cost-cached = { $percent }% cached
cost-cached-detail = { $read } of { $all } prompt tokens came from the prompt cache, cheaper and faster than sending them again.
cost-cached-written = { $written } were written to it for later turns.
context-used = { $used } of { $window }
context-system = System
context-skills = Skills
context-messages = Messages
context-free = Free
context-reserved = Reserved
context-system-detail = The agent's own prompt and its tools' definitions
context-system-note = Estimated: what the agent counts that isn't a message, skill or server.
context-instructions = Instructions
context-mcp-note = Estimated, about { $tokens } tokens a server.
context-skills-detail = { $count ->
    [one] 1 skill prompt
   *[other] { $count } skill prompts
} the agent can be asked for
context-skills-note = { $skills } · estimated, about { $tokens } tokens each.
context-messages-detail = { $count ->
    [one] 1 message and tool result
   *[other] { $count } messages and tool results
}
context-messages-summarized = The transcript holds more than the window: the agent has summarized it.
context-messages-note = Estimated from their text ({ $characters } characters a token).
context-free-detail = Room for the conversation, before the agent has to compact.
context-reserved-detail = Kept free so compacting has room to run
context-reserved-at = The agent compacts at { $tokens } tokens.
context-reserved-note = Estimated: this agent doesn't report its reserve.
context-summarizing = Summarizing messages
context-freed = Freed { $tokens } tokens
context-unchanged = The agent kept the context as it was
context-full = The window is full
context-left = { $tokens } until auto-compact
context-compact = Compact now
context-compacted = Compacted
context-cant-compact = { $agent } can't compact on request. It does so by itself when it needs to.
context-compact-running = Stop the running turn to compact.
context-compact-paused = The thread is paused at a usage limit.
context-compact-tip = Has { $agent } summarize the conversation so far and go on from that.
context-paused-until = Paused at a limit · resets { $time }
context-limit-was-reset = Paused · its limit has reset
context-paused = Paused at a limit
context-resets-in = Resets in { $time }
context-reset-unknown = Reset time unknown
limit-even-pace = Even pace: where you'd be if you used this limit steadily
# The limits' rows: name, share and reset fit one narrow line, so keep them short.
context-session = Session limit
context-weekly = Weekly limit
context-under-a-minute = <1 min
context-minutes = { $minutes } min
context-hours = { $hours } hr { $minutes } min
context-days = { $days } days
# $weekday is `time-weekday`, $time `time-clock`. It goes into `usage-resets`.
context-day-clock = { $weekday } { $time }
## A thread's menu

thread-copy-text = Copy as plain text
thread-copy-answer = Copy last answer
thread-copy-folder = Copy working directory
thread-copy-resume = Copy resume command
thread-copy-id = Copy thread ID
thread-copy-title = Copy title
thread-copied-link = Copied the thread's link
thread-copied-markdown = Copied the thread as Markdown
thread-copied-text = Copied the thread as plain text
thread-copied-answer = Copied the last answer
thread-copied-folder = Copied the working directory
thread-copied-resume = Copied the resume command
thread-copied-id = Copied the thread ID
thread-copied-title = Copied the title
thread-copy-no-answer = There's no answer to copy yet
thread-copy-no-folder = This thread has no working directory
thread-copy-no-resume = This thread's agent has no command to resume it with
thread-copy-nothing = Nothing to copy
thread-open-window = Open in new window
thread-open-beside = Open beside
thread-archive-ask = Archive thread…
thread-archive = Archive thread
thread-unsettle = Move to inbox
thread-snooze-hour = For 1 hour
thread-snooze-hours = For 3 hours
thread-snooze-tomorrow = Until tomorrow morning
thread-snooze-week = Until next week
thread-wake = Wake now
thread-regenerate-title = Regenerate title
thread-mark-unread = Mark unread
thread-delete = Delete…
thread-delete-imported = It leaves Trek for good. The original stays in the agent's own history.
thread-open-in = Open in
thread-title = Thread title
thread-to-phone = Continue on your phone
## What an MCP server asks the user

server-asks = { $server } asks before “{ $tool }”
server-optional = { $field } (optional)
server-kept = An “always” choice is kept at { $server }, not in Trek.
server-kept-elsewhere = An “always” choice is kept at { $server }, not in Trek. It's made on the computer this thread runs on.
server-answer = Answer
server-more = There's more: scroll to read it all
server-asks-again = { $server } asks again: what it asked before ran out, or it has more to ask.
server-more-fields = There's more to fill in: scroll to see it all
ask-count = 1 of { $waiting }
server-close = Close: nothing is done
## Where a sub-agent or a thread an agent started stands

task-running = Running
task-needs-you = Needs your approval
task-done = Done
thread-paused-at-limit = Paused at a usage limit
## A turn, and what can be done with it from its end

turn-working = { $name } is working
turn-finished = { $name } finished
turn-undo = Undo this turn
turn-undo-running = Stop the running turn to undo
turn-retry-running = Stop the running turn to retry
turn-not-yours = This turn didn't start from a message of yours
turn-retry-model = Retry with another model
turn-retry-with = Retry with
turn-fork = Fork from here: a new thread with the conversation up to this point
verify-passed = Checked with the project's verification skill ({ $count ->
    [one] 1 run
   *[other] { $count } runs
}):
verify-failed = The last check with the project's verification skill failed:
verify-passed-label = Verified
verify-failed-label = Verification failed
limit-row-resets = { $limit } resets { $at }
limit-row-reset = { $limit } reset { $at }
thread-jump-latest = Jump to latest
## Messages, answers and thoughts

message-edit-running = Stop the running turn to edit
message-edit = Edit and send again
message-rewind-running = Stop the running turn to rewind
message-rewind = Rewind to here
message-fork = Fork from here: a new thread with the conversation before this message
message-copy = Copy message
message-from-you = You
message-restate = Asked to restate it first
restate-ask = Is that what you meant?
restate-yes = That's right — go ahead
restate-no = Not quite…
answer-read-stop = Stop reading
answer-read-aloud = Read aloud
answer-copy = Copy response
thought-title = Thought
error-sign-in-to = Sign in to { $agent }
error-copy = Copy error
files-not-git = files aren't restored: not a git repository
files-steered = files aren't restored: sent mid-turn
files-checkpoint-failed = files aren't restored: the checkpoint failed
files-no-checkpoint = files aren't restored: no checkpoint
files-worktree-missing = files aren't restored: the worktree is missing
## Who a message consults, under it

consult-advise = Consulting { $models } · { $then ->
    [implement] advice, then implement
   *[report] advice only
}
consult-discuss = Consulting { $models } · discuss, then { $then ->
    [implement] implement
   *[report] report
}
consult-arena = Design arena: { $models } · then { $then ->
    [implement] implement
   *[report] report
}
consult-arena-judged = Design arena: { $models } · judged by { $judge } · then { $then ->
    [implement] implement
   *[report] report
}
## A sub-agent's row

sub-agent-message-placeholder = Message the sub-agent
sub-agent-stop = Stop this sub-agent
sub-agent-message = Send the sub-agent a message
sub-agent-onward = Go to where it works now
sub-agent-open-window = Open the sub-agent's thread in a window
sub-agent-steps = { $count ->
    [one] 1 step
   *[other] { $count } steps
}
sub-agent-woken-working = Working again further down
sub-agent-woken = Woken again further down · { $state }
sub-agent-asking = Sub-agent “{ $name }” is asking
sub-agent-asking-open = Open it
## Confirming a rewind, an undo or a retry

confirm-rewind-title = Rewind to before this message?
confirm-rewind = Rewind
confirm-undo-title = Undo this turn?
confirm-undo = Undo turn
confirm-retry-title = Retry this turn?
confirm-retry-with-title = Retry with { $name }?
confirm-rewind-note = This message and everything after it leave the conversation, and { $agent } forgets them. Your message goes back in the composer.
confirm-undo-note = This turn and everything after it leave the conversation, and { $agent } forgets them. Your message goes back in the composer.
confirm-retry-note = This turn and everything after it leave the conversation, and { $agent } gets your message again.
confirm-recap = { $agent } can't take its own session back to this point, so it continues in a new one with a recap.
confirm-files-unchanged = Nothing to put back: the files these turns changed are as they were.
confirm-restore-files = Also restore files
confirm-file-revert = revert
confirm-file-delete = delete
confirm-file-bring-back = bring back
confirm-file-left = left as is
confirm-file-kept = left as is (newer, not in checkpoints)
## An agent's question or plan

question-secret-placeholder = Type it here
question-hint-several = Or type below to answer the first open question in your own words.
question-hint = Or type your own answer below and send it.
question-multi = Choose any that apply.
question-secret-note = Private: Trek sends it to the agent without showing or saving it.
question-title = { $agent } has a question
question-skip = Skip
plan-title = { $agent }'s plan
plan-untouched = Nothing has been changed yet.
plan-keep = Keep planning
plan-approve = Approve and start
## An approval

approval-wants = { $agent } wants to: { $title }
approval-lines = { $lines } lines: scroll to read them all
approval-for-this-bot = Allow for this bot…
approval-for-bot = Allow for { $bot }
approval-in-project-ask = Allow in this project…
approval-in-project = Allow in this project
approval-hour = For an hour
approval-until-quit = Until Trek quits
approval-always-reference =Always, for this reference
approval-with-presence = Approve with { -os.kind ->
    [mac] Touch ID
    [windows] Windows Hello
   *[other] your password
}
approval-checkout = Open checkout
approval-once = Allow once
approval-key-too-soon = That card has only just come up. Read it, then press the key again.
approval-key-unread = Scroll to the end of it first, then press the key again.
approval-rule-stopped = Another of your rules would still stop this.
approval-rule-not-covering = That wouldn't cover what's on this card.
approval-rule-allow = Allow { $kind ->
    [command] command
    [edit] file edit
    [fetch] web fetch
   *[tool] tool
}
approval-rule-note = It runs without asking from now on. Settings › { settings-page-permissions } lists it, and it can be removed there.
approval-rule-add = Add rule and allow
## An agent asks for a secret

secret-card-title = { $agent } needs a secret
secret-card-note = Trek keeps it in a private file until it quits and tells the agent where. It stays out of the conversation.
secret-card-decline = Decline
thread-to-machine = Continue on { $name }
answer-open-program-note =
    { $path }

    Opening it runs a program. Only open it if you know what it does.
answer-open-program = Open a file that runs a program?
answer-open-link-note =
    { $url }

    This link opens in the app that takes { $scheme }: links. Only open it if you know where it goes.
answer-open-link = Open a link in another app?
answer-link-refused = Trek doesn't open { $scheme }: links
answer-link-nowhere = No file or URL at { $url }
## Links, paths and images in an answer

answer-path-missing = Not found: { $shown }
answer-path-unavailable = Unavailable: { $shown }
answer-image-web = Web image not loaded
