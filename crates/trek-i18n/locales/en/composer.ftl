composer-stop = Stop

composer-dismiss = Dismiss
attachment-names = { $first }, { $second } and { $count } more

composer-dictate = Dictate
composer-dictate-windows = Dictate with Windows' online speech recognition
composer-dictate-system = Press Win+H to dictate
composer-dictation-starting = Starting dictation…
composer-dictation-offer = Dictation needs a speech model on { -this-computer }
composer-dictation-download = Download { $size } MB
composer-dictation-download-tip = Download it, then listen
composer-dictation-not-now = Not now (esc)
composer-dictation-preparing = Getting dictation ready…
composer-dictation-downloading = Getting dictation ready: { $progress }
composer-dictation-getting-ready = Getting ready…
composer-listening = Listening…
composer-dictation-discard = Discard (esc)
composer-dictation-insert = Insert the text (↩)
composer-dictation-insert-send = Insert the text and send (↩)
composer-dictation-finishing = Finishing…
composer-dictation-sending = Sending…
composer-dictation-sending-in = Sending in { $seconds }…
composer-dictation-send-now = Send now (↩)
composer-dictation-keep = Keep editing
composer-dictation-keep-tip = Keep editing (esc)
composer-dictation-stopped = Dictation stopped: { $why }
composer-dictation-background = Dictation stopped when the window went to the background.
composer-dictation-nothing = Nothing heard.
composer-dictation-ended = Dictation ended.
artifact-no-dictation = Trek can't take dictation here.

## What it says while empty

composer-placeholder-session = Think out loud, ask a question, or say you're stuck
composer-study-learn = What do you want to learn? It starts from what you already know
composer-study-practice = What do you want to practise? Problems adapt to your working
composer-study-quiz = What should the quiz cover? Attach a past paper to match its style
composer-study-solve = What problem do you want to work through? Paste it or attach a photo
composer-study-research = What question should the research answer?
composer-study-read = Attach a document, then say what you want from it
composer-study-book = What should the book teach, and who is it for?
composer-study-lesson = What should the lesson explain?

## What each kind of study session does

composer-study-learn-tip = Finds what you already know and teaches the rest step by step
composer-study-practice-tip = Problems that adapt to your working, with hints when you're stuck
composer-study-quiz-tip = A set of questions on a topic, or like a past paper you attach
composer-study-solve-tip = Work through a problem with checked steps and sources
composer-study-research-tip = A cited report or new ideas on a question
composer-study-read-tip = Read your document with the tutor beside it, cited by page
composer-study-book-tip = A book of chapters with quizzes and demos to work through
composer-study-lesson-tip = A narrated video or audio lesson

# A question asked beside a study session, in a side chat.
composer-aside = Aside
composer-aside-tip = Ask this on the side: a side chat answers it without giving away the question you're on

composer-changes = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
composer-worktree = Worktree
# The branch a worktree's own branch starts from.
composer-worktree-base = off { $base }
composer-branch-changed = { $changed } changed
composer-worktree-missing = Worktree missing
composer-worktree-recreate = Recreate from branch
composer-worktree-run-local = Run in project folder

## Its buttons and pills

composer-awaiting-plan = Plan to review
composer-awaiting-question = Question for you
composer-awaiting-secret = Secret asked for
composer-consult-clear = Clear
attachment-bytes = { $count } bytes
composer-muse = Muse can message
composer-muse-end = Have Muse ask again

attachment-folder-not-made = { $folder } couldn't be created
attachment-not-written = { $path } couldn't be written
attachment-pasted-image = the pasted image
composer-snapshot-impossible = Trek can't take a snapshot in this session: no screenshot portal answers on the session bus (xdg-desktop-portal, as GNOME and KDE have), and there is no X server whose screen it could read.

## Where a new thread runs

composer-place-worktree = New worktree
composer-place-local = Local
composer-snapshot = Take a snapshot
composer-mention-file = Mention a file
composer-use-skill = Use a skill
composer-source-control = Source control

composer-ask-again = Ask again

## What a message or its box says

composer-message = Message
composer-images = { $count ->
    [one] { $count } image
   *[other] { $count } images
}
composer-restore-machine-away = Its machine isn't connected.

## Which computer a thread is on

composer-on-this-computer = On { -this-computer }
composer-machine-title = New thread runs on
composer-machine-add = Add to another machine…
composer-machine-reconnecting = reconnecting…
composer-machine-asleep = asleep

## Attachments on their way to another computer

composer-upload-packing = Packing a folder to send to { $machine }…
composer-upload-sending = Sending { $count ->
    [one] 1 file
   *[other] { $count } files
} to { $machine } · { $sent } of { $total }
composer-upload-too-big = { $name } is too big to send to { $machine }: files of up to { $limit } can go.
composer-upload-failed = Couldn't send { $name } to { $machine }: { $why }
composer-upload-dropped = Couldn't send { $name } to { $machine }: the connection dropped. Send again when it's back.
## No connection

composer-offline = Offline

## A thread's branch

composer-detached-head = detached HEAD
composer-branch-new = New branch…

## The checks of a thread's pull request

composer-checks-failed = CI failed
composer-checks-open = View on GitHub

## Counts of tokens

composer-switch-tokens = { $tokens } tokens
composer-switch-size = { $tokens } of { $budget } tokens

composer-no-agent-looking = Trek is still looking for your agents. Your message stays here.
composer-no-agent-send = Set up an agent first. Your message stays here until then.
composer-plan-heard-on = Plan mode on
composer-plan-heard-off = Plan mode off
composer-worktree-branch-tip = { $branch } off { $base }
composer-worktree-base-branch-tip = The worktree's branch starts from { $branch }, the branch the project folder is on
composer-source-control-changes = Source control: { $changes }
composer-no-agent-send-tip = Set up an agent above to send this
composer-agents-looking = Looking for agents…
composer-no-agent = No agent yet
composer-placeholder-no-agent = Write now, and send once an agent is ready
## Sending a message

composer-plan-off-to-send-this = { $why } Turn Plan off to send this.
composer-consult-refused = Can't consult: { $why }.
composer-edit-while-running = Stop the running turn to send the edited message.
composer-edit-too-late = That message can't be edited any more.
composer-arena-too-few = An arena needs two designs at least: pick another model to draft one.
composer-arena-too-many = An arena drafts { $most } designs at most, all at once: drop { $extra }.
composer-arena-no-judge = An arena needs a judge on another model than the thread's, and there's none on offer.
composer-consult-unknown = There's no model called “{ $query }” to consult.
composer-arena-name-up-to = An arena drafts { $most } designs at most, all at once: name up to { $most } models.
composer-consult-name-one = Name a model to consult: /consult sol high: your question
## A turn Trek's closing cut off

composer-was-waiting = Waiting for you when Trek closed
composer-question-gone = Its question went with Trek. Ask again to bring it back.
composer-edit-message = Edit message
composer-restore-files = Restore files
composer-restore-unchanged = The files are as they were when this message was first sent.
composer-restore-checking = Checking which files changed…
composer-restore-unchecked = Couldn't check the files: { $why }
composer-restore-tip = Put the files back as they were when this message was first sent:
# These follow `composer-restore-tip`, each on a line of its own.
composer-restore-deletes = delete { $path }
composer-restore-brings-back = bring back { $path }
composer-restore-reverts = revert { $path }
composer-restore-more = and { $count } more
composer-restore-count = { $n ->
    [one] Restore { $n } file
   *[other] Restore { $n } files
}
composer-editing = Editing message · Esc to cancel
composer-edit-cancel = Cancel editing
## The chips above it

composer-pr-creating = Creating PR
composer-pr-create = Create PR
## A usage limit

# $clock is when it resets, $countdown how long is left. It goes into the two below.
composer-limit-clock = { $clock } (in { $countdown })
composer-limit-reset = Usage limit reset
composer-limit-wrapped = Wrapped up before the limit
composer-limit-reached = Usage limit reached
composer-limit-resumes = Resumes at { $when }
composer-limit-resets = Resets { $when }
composer-limit-ready = Ready to go on
composer-limit-continue = Continue on { $account }
composer-limit-continue-tip = Goes on now in a new session there, from a recap of this thread
composer-limit-resume = Resume at reset
composer-snooze = Snooze
composer-snooze-until-reset = Snooze until reset
composer-switch = Switch…
composer-switch-agent = Switch agent…
composer-queued-for-reset = Sends when your limit resets
composer-queued-for-retry = Sends when you try again
composer-move-up = Move up
composer-move-down = Move down
composer-limit-unqueue = Don't send this at the reset
composer-offline-now = Trying again now
composer-offline-seconds = Trying again in { $seconds } s
composer-offline-minutes = Trying again in { $minutes } min
composer-offline-queued = { $count } waiting to send
composer-offline-tries = { $count } tries so far
composer-offline-try-now = Try now
composer-offline-stop-tip = Leaves the turn where it stopped
## The + menu and what it attaches

composer-attach = Attach
composer-attach-photos-videos = Photos & videos…
composer-attach-files = Files…
composer-attach-photos-files = Add photos & files
composer-attach-folder = Add folder
composer-from-paper = From Paper: { $selection }
composer-snapshot-failed = Couldn't attach the snapshot: { $why }.
composer-snipping-tool-failed = Couldn't open the snipping tool: { $why }.
composer-snapshot-timed-out = Nothing was picked in a minute, so no snapshot was attached. ⌘⇧S tries again.
composer-snapshot-pick = Pick a region… ⌘⇧S cancels
composer-snapshot-window = Snapshot a window
composer-snapshot-area = Snapshot an area
composer-snapshot-screen = Snapshot the screen
composer-paper-selection = Paper's selection
composer-run-command = Run a command
composer-restate = Restate first
composer-restate-note = The agent says back what you asked before it starts
## Consulting other models

composer-consult-others = Consult other models
composer-consult-pinned = Kept for every message: click to clear after sending
composer-consult-pin = Keep for the next messages too
composer-consult-advise-note = They review and suggest; { $agent } decides.
composer-consult-discuss-note = { $agent } and they go back and forth until they agree ({ $rounds } rounds at most).
composer-consult-arena-note = { $agent } grounds the problem; each drafts a design on its own; a model of another family judges them blind; { $agent } synthesises the best.
composer-consult-arena-note-any = { $agent } grounds the problem; each drafts a design on its own; another model judges them blind; { $agent } synthesises the best.
# $note is one of the notes above.
composer-consult-arena-full = { $note } { $most } designs at most.
composer-consult-no-judge = No other model on offer
composer-consult-judge = Judged by
composer-consult-advise = Advise
composer-consult-discuss = Discuss
composer-consult-arena = Arena
composer-consult-implement = Then implement
composer-consult-report = Just report
composer-consult-no-judges = There's no other model on offer to judge.
composer-consult-tip = Consult other models before answering
composer-consulting = Consulting { $models }
composer-consulting-pinned = Consulting { $models } · kept for every message
composer-consult-refused-tip = Can't consult: { $why }
composer-consult = Consult
composer-place-title = New thread runs in
composer-place-local-option = Local: the project folder
composer-place-worktree-option = New worktree: a branch of its own
composer-place-no-branch = The project folder isn't on a branch to start from.
composer-place-no-commits = The repository has no commits to start from.
composer-worktree-tip = Runs in a worktree of its own: { $path }
composer-place-local-tip = Runs on { -this-computer }, in the project folder
# Followed by the name of that branch.
composer-worktree-from = off
composer-worktree-base-tip = The worktree's branch starts from the branch the project folder is on
composer-branch-changed-ahead = { $changed } changed · ↑{ $ahead }
composer-branch-switch = Switch branch
composer-branch-taken = { $branch }  (in another worktree)
composer-branch-default = { $branch }  (default)
composer-not-git = Not a git repo
composer-worktree-missing-note = The folder for { $branch } is gone. Messages wait until the thread has a folder again.
composer-worktree-creating = Creating the worktree…
composer-folder-shared = Another thread is also editing this folder
composer-folder-use-worktree = Use a worktree next time
composer-awaiting-plan-note = Waiting for you to approve the plan
composer-awaiting-question-note = Waiting for your answer
composer-awaiting-secret-note = Waiting for a secret
composer-awaiting-approval = Needs your yes
composer-awaiting-approval-note = Waiting for your approval
# $waiting is one of the notes above.
composer-awaiting-tip = { $waiting } · ⌘. stops the turn
composer-stop-which = Stop which?
composer-stop-all = Stop all { $count }
# $hint is what sending does: a message of the last group.
composer-stop-tip = Stop ⌘. · { $hint }
composer-agent-updating = Updating { $name }. Messages go when it's done.
composer-restate-tip = The agent says back what you asked, in its own words, before it does anything. Click to turn off.
composer-plan-off-to-send = { $why } Turn Plan off to send.
composer-plan-on-tip = Plan mode is on: the agent plans before it changes anything (⇧⇥)
composer-plan-tip = Plan mode: the agent plans before it changes anything (⇧⇥)
composer-plan = Plan
composer-terminal-hide-tip = Hide the terminal (⌃`)
composer-terminal-show-tip = A terminal under the chat (⌃`)
composer-placeholder = Ask or build · / commands · @ files
composer-placeholder-steer = Steer the running turn · ⌥↩ queues for after it
composer-placeholder-queue = Queue a follow-up · ⌥↩ steers the running turn
composer-placeholder-declines = Reply to decline this and say why
composer-placeholder-keeps-planning = Reply to keep planning and say what to change
composer-placeholder-secret = The secret goes in the card above, not here
composer-placeholder-answers = Type your own answer to the first question
## What sending does: the send button's tooltip

# $send and $line are keys.
composer-send-tip = Send { $send } · New line { $line }
composer-steers = { $send } steers the running turn · ⌥↩ queues for after it
composer-queues = { $send } queues for after the turn · ⌥↩ steers it now
composer-reply-secret = The secret goes in the card above
composer-reply-answers = { $send } answers the first question
composer-reply-declines-or-queues = { $send } declines the card and sends this · ⌥↩ queues for after the turn
composer-reply-declines = { $send } declines the card and sends this
## A pull request's failing checks

composer-checks-still-failing = CI still failing
composer-checks-reading = Reading the log…
## The chip that compacts a thread

composer-compact-spoken = Compact the conversation
composer-compact = Compact
## The model menu

composer-model-fast = Fast
composer-model-effort = Effort
composer-model-account = Account
composer-account-note = Another account goes on in a new session, from a recap of this thread.
composer-model-search = Search models
composer-models-favorite = Favorite models
composer-models-through = Models through { $agent }
composer-models-older = Older models
composer-model-use = Use "{ $model }"
composer-model-favorites = Favorites
composer-models-loading = Loading models…
composer-models-no-favorites = Hover a model and press the star to keep it here.
composer-models-no-match = No models match.
composer-models-none-key = No models came back from { $name }. Check its key.
composer-models-unlisted = { $agent } hasn't listed its models yet.
composer-models-none-running = No models came back from { $name }. Is it running?
composer-models-none-ollama = No models yet. In a terminal: ollama pull qwen3-coder
composer-models-none-lm-studio = No models yet. In { $name }, download one and keep its server on.
composer-models-none-file = No models yet. Start { $name } with a model file.
## How much of the context is used

composer-context = Context { $percent }% · { $used } of { $window }
## How much the agent may do without asking

composer-full-access-locked = Locked on { $name }. Only { $name } can unlock it, in its own Settings → { settings-page-permissions }: nothing that reaches it over a network can. { palette-auto } is the most to choose from here.
composer-full-access-off = Turn on in Settings → { settings-page-permissions } to use it.
## The lists of files, skills and commands

composer-files-no-project = Open a project to mention its files
composer-files-indexing = Indexing project files…
composer-files-no-match = No matching files
composer-skills-no-match = No matching skills
composer-commands-no-match = No matching commands
## The suggested end of a message

composer-suggestion-accept = Press Tab to accept
composer-suggestion-spoken = Suggestion: { $text } Tab to accept.
## Messages waiting for the turn to end

composer-files = { $count } files
composer-queued-from = From { $name }
composer-send-now = Send now
composer-steer-now-tip = Stop what it's waiting for and read this
composer-queued-editing = Editing · Esc to cancel
## The agent's list of steps

# The step it's on now, by its place in the list.
composer-steps-on = Step { $step } of { $total }
composer-steps-part = { $total ->
    [one] { $done } of 1 step done
   *[other] { $done } of { $total } steps done
}
composer-steps-all = { $total ->
    [one] 1 step done
   *[other] All { $total } steps done
}
# Beside a step that joined the list while the agent was working through it.
composer-steps-added = added
# Above the rows of a very long list, where the first ones aren't drawn.
composer-steps-before = { $count ->
    [one] 1 earlier step
   *[other] { $count } earlier steps
}
# For a screen reader: the line's title with the step's words, the list, and a row of it.
composer-steps-spoken = { $title }: { $step }
composer-steps-list = Steps
composer-steps-row-done = Done: { $step }
composer-steps-row-on = Now: { $step }
composer-steps-row-left = To do: { $step }
## Moving a thread to another agent

composer-switch-next = Next message switches to { $agent }
composer-switch-next-stops = Next message stops this and switches to { $agent }
composer-switch-your-next = Your next message switches to { $agent }.
composer-switch-goes-along = The conversation so far goes with it.
composer-switch-stops-turn = It stops this turn, and the conversation so far goes with it.
composer-switch-stay = Stay
composer-switch-stay-on = Stay on { $from }
composer-switch-preview-tip = See what goes with your next message
composer-switch-preview = Goes with your next message
## Attaching files and pictures

attachment-failed = Couldn't attach { $label }: { $why }.
# $names is `notice-and` or `attachment-names`.
attachments-failed = Couldn't attach { $count } pictures ({ $names }): { $why }.
attachment-svg = SVG isn't supported, paste a PNG or JPEG instead
attachment-unreadable = its data couldn't be read
attachment-not-converted = it couldn't be converted to PNG
attachment-heif = Windows reads HEIC photos only with the HEIF Image Extensions from the Microsoft Store
attachment-too-big-to-read = it is { $size } and Trek can't read it to make it smaller
attachment-still-too-big = it is still over { $size } after making it smaller
attachment-not-reduced = it couldn't be made smaller
attachment-folder = Folder
attachment-not-found = Not found
## An image shown large

preview-copied = Image copied
preview-not-copied = Couldn't copy the image: { $why }
preview-position = { $index } of { $count }
preview-previous-tip = Previous (←)
preview-next-tip = Next (→)
preview-copy-tip = Copy image (⌘C)
preview-remove-tip = Remove from message (⌘⌫)
preview-close-tip = Close (Esc)
