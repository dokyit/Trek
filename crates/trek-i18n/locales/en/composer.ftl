composer-stop = Stop

composer-dismiss = Dismiss
attachment-names = { $first }, { $second } and { $count } more

composer-dictate = Dictate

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
