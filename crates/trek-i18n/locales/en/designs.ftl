# Designs: boards of screens an agent draws, changes and builds. A board holds screens; a screen is
# a page or a picture. A page can have versions, of which one is kept, and parts.

## What can be done with a screen: its buttons, its menu and their tooltips

designs-run-again = Run it again
designs-close = Back to the board
designs-five = Five versions
designs-its-versions = Its versions
designs-improve = Improve a copy
designs-point = Point at a part
designs-build-this = Build this
designs-its-thread = Its thread
designs-answer = Answer
designs-look = Look
designs-keep = Keep
designs-keep-none = None of these
designs-go-on = Go on
designs-pick-model = Pick a model
designs-let-go = Never mind
designs-remove-page = Remove page
designs-as-it-is = The page as it is
# $action is "The page as it is".
designs-held = { $action }, held to compare
designs-more = More
designs-more-of = What can be done with { $screen }

## What a screen is, and how it stands: beside its name

designs-kind-web = Web
designs-kind-tablet = Tablet
designs-kind-phone = Phone
designs-kind-part = Part
designs-kind-picture = Picture
designs-still-to-come = Still to come
designs-unreadable = Its picture can’t be read
designs-asks-you = Asks you
designs-offline = Offline
designs-at-limit = At the plan’s limit
designs-improving = Improving
designs-looking-over = Looking it over
designs-looking-over-all = Looking them over
designs-drawing = Drawing
designs-changing = Changing
designs-pages-of = { $here } of { $all } pages
designs-versions-of = { $here } of { $all } versions
# $time is a length of time: "2 min 5 s".
designs-drawn-in = drawn in { $time }
designs-not-done = Not done

## What a screen reader is told as the keyboard walks the board

# $stands is empty, or a comma and how it stands: ", Ready". $kind is "web".
designs-spoken = { $screen }{ $stands }, { $kind }, { $width } by { $height }
# $screen is what designs-spoken says, $n which of the $all screens it is.
designs-spoken-place = { $screen }, { $n } of { $all }
designs-spoken-return = Return: { $action }.
designs-board-screens = { $board }, { $count } screens
designs-none-left = Nothing to the left.
designs-none-right = Nothing to the right.
designs-none-above = Nothing above.
designs-none-below = Nothing below.
designs-nothing-to-undo = Nothing to undo.
designs-nothing-to-redo = Nothing to redo.
designs-undone = Undone.
designs-redone = Done again.
designs-archived-one = { $screen } archived.
designs-archived = { $count } screens archived.
designs-on-board = { $screen } is on the board.
designs-stopped = Stopped.
designs-let-go-said = Let go.
designs-told-agent = Told the agent.
designs-versions-ready = The versions of { $screen } are ready.
designs-part-changed = { $part } is changed.
designs-pages-ready = { $screen } and the pages with it are ready.
designs-screen-ready = { $screen } is ready.
designs-choosing = The versions of { $screen }. Return keeps one.
designs-version-not-here = That one isn’t here yet.
designs-is-that-version = { $screen } is that version now.
designs-pointing = Pointing at the parts of { $screen }.
designs-nobody-on-part = Nobody is changing this part.
designs-where-to-build = Where should it be built? Return builds it.
designs-pick-to-build = Pick a screen to build.
designs-only-just-started = It’s only just being started on.
designs-nothing-asked = Nothing was asked about this screen yet.
# $job is what was asked ("Change Home"), $why what went wrong, a sentence.
designs-job-failed = { $job }: { $why }

## Names Trek gives until there's a better one. They're kept with the board

designs-unnamed-board = Untitled board
designs-another-board = Another
designs-new-page = New page
designs-another-way = Another way
designs-a-page = A page
designs-a-version = A version
designs-as-it-was = As it was
designs-pasted-picture = Pasted picture
# A copy of $screen, to be improved.
designs-improved = { $screen }, improved

## What was asked, as a title

designs-title-new = Design { $what }
designs-title-improve = Improve { $screen }
designs-title-change = Change { $screen }
designs-title-versions = Five versions of { $screen }
# $screens is one name, or two: "Home and Tickets".
designs-title-build = Build { $screens }
designs-title-build-more = Build { $screen } and { $more } more
designs-two-screens = { $first } and { $second }

## Things on a page that can be pointed at

designs-part-button = Button
designs-part-link = Link
designs-part-field = Field
designs-part-picture = Picture
designs-part-heading = Heading
designs-part-text = Text

## The board's own commands and menus

designs-in-folder = In its folder
designs-unlock-access = Unlock in Settings
designs-say-what = Say what to design
designs-whole-board = Whole board
designs-selection = Selection
designs-new-screen = New page
designs-find = Find a page
# Beside the board that's open: how it stands, not what a click does.
designs-board-open = Open
designs-new-board = New board
designs-rename-board = Rename this board…
designs-archived-screens = Archived screens…
# A menu's rows as a screen reader says them: $row and how it stands.
designs-row-open = { $row }, open
designs-row-picked = { $row }, picked
designs-row-unlock = { $row }, unlock in Settings
# The menus' names, for a screen reader.
designs-menu-screen = This screen
designs-menu-boards = Boards
designs-menu-archived = Archived screens
designs-add = Add
designs-none-by-name = No screen has that name
designs-name-board = Name this board
designs-name-screen = Name this screen
designs-from-browser = From the Browser
designs-click-part = Click a part of the page
designs-taking = Taking the page…
designs-in-view = In view
designs-whole-page = Whole page
designs-a-part = A part
designs-done = Done
designs-picked = { $count } screens picked
designs-build-these = Build these
designs-versions = Versions
# $zoom is a percentage: "75%".
designs-zoom-at = Zoom, { $zoom }
designs-shortcuts = Shortcuts

## The sheet of the board's shortcuts

designs-keys-walk = Walk the board
designs-keys-next = Next, and the one before
designs-keys-pick = Pick more than one
designs-keys-move = Move what’s picked
designs-keys-open = Open a screen
designs-keys-leave = Leave it
designs-keys-name = Name a screen
designs-keys-change = Say what to change
designs-keys-as-it-is = In a version’s place, the page as it is
designs-keys-all = All of these
designs-keys-follow = Follow the agent, or stop it
designs-keys-paste = Paste a picture
designs-keys-boards = Go to another board
designs-keys-undo = Undo, and redo
# What's pressed: $key is a modifier key.
designs-press-arrow = { $key } and an arrow
designs-press-hold = hold { $key }

## A board with nothing on it: what to begin with. The first three are sent to the agent as they are

designs-start-web = A home page for bulbs by post, with one tulip
designs-start-phone = The tide, on a phone
designs-start-three = What’s on at a museum, three ways
designs-start-three-kind = Phone, 3 pages
designs-start-lead = Start with one of these, or say your own

## The message box: what it's about, and why nothing can be sent

designs-box-pick-one = Pick one page to say what to change
designs-box-pick-one-first = Pick one page first, then say what to change on it.
designs-box-starting = { $screen } is only just being started on.
designs-box-more = Say more
designs-box-more-about = Say more about { $screen }
designs-box-more-version = Say more about this version
designs-box-more-page = Say more about this page
designs-box-change = Say what to change
designs-box-change-version = Say what to change in this version
designs-box-change-on = Say what to change on { $screen }
designs-box-change-on-page = Say what to change on this page
designs-box-version-waits = That version isn’t here yet.
designs-worked-on = { $screen } is being worked on already.
designs-worked-on-whole = { $screen } is being worked on as a whole.
designs-part-being-changed = { $part } is being changed already.
designs-page-being-read = The page is still being read. Send it again in a moment.
designs-no-parts = There’s nothing on this page to point at.
# $agent and why it can't work ("Codex is signed out."), then what to do about it.
designs-agent-sign-in = Sign in or pick another agent here.
designs-agent-start = Start it, or pick another agent here.
designs-agent-pick = Pick another agent here.

## New versions, to choose from

designs-count-versions = { $count ->
    [1] One version
    [2] Two versions
    [3] Three versions
    [4] Four versions
   *[other] Five versions
}
# $versions is the message above.
designs-versions-so-far = { $versions } so far, by { $agent }
designs-versions-by = { $versions }, by { $agent }

## Building a screen in a project

designs-build-what = Build { $what }
designs-count-screens = { $count } screens
designs-build-gets = A new thread gets its page and its picture.
designs-pick-project = Pick a project
designs-its-project = its project
designs-build = Build
designs-keep-one-first = Keep one of the versions first.
designs-add-project-first = Add a project first: what’s built goes in its folder.

## The board's chat in the side panel

designs-chat = Design chat, { $board }
designs-chat-title = Chat
designs-chat-back = Back to the chat
designs-chat-empty = What you ask for on this board will be here.
designs-chat-about = About { $screen }
designs-chat-follow = What its agent does
designs-chat-go-to = Go to { $screen }
designs-chat-screen-gone = That screen isn’t on the board any more.
designs-chat-undo-change = Undo this change
designs-chat-undone = Undone
designs-chat-built = Open the thread it’s built in
designs-chat-open-thread = Open its thread
designs-chat-versions-ready = Ready for you to choose
designs-chat-choosing = You are choosing.
designs-chat-choosing-picked = You are choosing. { $version } is picked.
designs-chat-none-chosen = None is chosen yet
designs-chat-kept = You kept { $version }.
designs-chat-look = Look at the versions

## What's being done, in the board's chat

designs-works-answer = { $screen } waits for your answer
designs-works-connection = { $screen } waits for the connection
designs-works-limit = { $screen } waits for the plan’s limit
designs-works-improving = Improving { $screen }
designs-works-looking = Looking over { $screen }
designs-works-page = Drawing a page
designs-works-changing = Changing { $screen }
designs-works-looking-versions = Looking over the versions of { $screen }
designs-works-versions = Drawing five versions of { $screen }

## What's written in the board's chat: what was asked with a button, in the person's words, and what came of it

designs-asked-improve = Improve a copy of { $screen }
designs-asked-more-versions = Five more versions of { $screen }
designs-asked-build = Build { $what } in { $project }
designs-said-done = It’s done.
designs-said-nothing = Nothing came of it.
designs-said-building = It’s being built in { $project }, in a thread of its own.

## What went wrong with the board or a screen. $why is a sentence with its full stop, or a system's words

designs-not-opened-named = The board “{ $board }” couldn’t be opened: { $why }
designs-not-opened = That board couldn’t be opened: { $why }
designs-not-made = Trek couldn’t make a board: { $why }
designs-not-saved = This board couldn’t be saved: { $why }
designs-not-added = That screen wasn’t added: another board was opened meanwhile.
designs-not-brought = That couldn’t be brought in: { $why }
designs-not-handed = That couldn’t be handed over: { $why }
designs-parts-unread = Its parts can’t be read: { $why }
designs-page-not-run = This page couldn’t be run: { $why }
designs-page-stopped-memory = This page was stopped: it used more than { $gigabytes } GB of memory.
designs-page-stopped = This page stopped by itself.
designs-open-page-first = Open a page in the Browser first.

## Why, after a colon: "That couldn’t be brought in: the picture is too large."

designs-cause-file-large = the file is too large.
designs-cause-picture-large = the picture is too large.
designs-cause-not-picture = it isn’t a picture Trek can read.
designs-cause-picture-cut = its picture is cut short.
designs-cause-window = Trek’s window was closed.
designs-cause-memory = the page used more than { $gigabytes } GB of memory.
designs-cause-page-stopped = the page stopped.
designs-cause-loading = the page didn’t finish loading.
designs-cause-silent = the page didn’t answer.
designs-cause-no-pictures = pages can’t be pictured here.
designs-cause-not-pictured = the page couldn’t be pictured.
designs-cause-stopped = it was stopped.
designs-cause-off-board = it’s gone from the board.
designs-cause-trek-closed = Trek closed.
designs-cause-page-files = the page has too many files.
designs-cause-page-list = its list of files can’t be read.
designs-cause-page-missing = { $file } is missing.
designs-cause-page-elsewhere = it has a file whose name leads elsewhere.
designs-cause-not-page = it isn’t a page.
designs-cause-page-large = the page and its files are too large.
designs-cause-none-picked = no screen is picked.
designs-cause-moved = Another page came to the front meanwhile.
designs-cause-no-answer = The page didn’t answer. It may still be loading.
designs-cause-not-on-screen = The page has to be on screen to be brought in.
designs-cause-picture-unread = The page’s picture couldn’t be read: { $error }
designs-cause-still-taken = The page is still being taken.
designs-cause-part-out-of-view = That part isn’t in view.

## Why what was asked for isn't done. $agent is a name, or "The agent"; $why ends as a sentence does

designs-the-agent = The agent
designs-why-closed = Trek was closed before this was done.
designs-why-no-model = No model is picked for this agent.
designs-why-no-model-was = No model was picked for this agent.
designs-why-signed-out = { $agent } is signed out.
designs-why-refused = { $agent } couldn’t do this with that model.
designs-why-refused-as = { $agent } couldn’t do this: { $why }
designs-why-offline = The connection was gone for too long.
designs-why-busy = { $agent }’s service was too busy, or down.
designs-why-limit = { $agent } is at its limit for now.
designs-why-crashed = { $agent } quit before this was done.
designs-why-too-long = { $agent } wrote more than its model can at once.
designs-why-disk-full = This computer’s disk is full.
designs-why-unsaved = What was made couldn’t be saved.
designs-why-unsaved-as = What was made couldn’t be saved: { $why }
designs-why-never-began = { $agent } didn’t start.
designs-why-agent = { $agent } stopped and didn’t say why.
designs-why-agent-as = { $agent } stopped: { $why }
designs-why-stopped = This was stopped in its thread.
designs-why-thread-gone = The thread this was done in is gone.
designs-why-no-page = { $agent } finished and made no page.
designs-why-unshown = The page it made couldn’t be shown.
designs-why-unshown-as = The page it made couldn’t be shown: { $why }
designs-why-no-fit = The new part didn’t fit where the old one was.
designs-why-part-gone = That part isn’t on the page any more.
designs-why-part-large = That part is too large to be changed alone.
designs-why-other = That didn’t work.
designs-why-other-as = That didn’t work: { $why }

## What to do about it: a sentence after one of those above

designs-do-go-on = Its agent can go on from where it was.
designs-do-again = Try again to start it over.
# $other is another agent or model than the one it was asked of.
designs-do-other-picked = { $other } is picked now, so try again.
designs-do-pick-model = Pick one, then try again.
designs-do-signed-in-go-on = { $agent } was signed out. It’s signed in now, so its agent can go on.
designs-do-signed-in-again = { $agent } was signed out. It’s signed in now, so try again.
designs-do-sign-in = Sign in, then try again.
designs-do-sign-in-or-pick = Sign in or pick another agent in the model menu, then try again.
designs-do-refused = Pick another model, or put that right and try again.
designs-do-limit = Pick another agent, or try again later.
designs-do-never-began = Try again, or pick another agent.
designs-do-busy-go-on = Let its agent go on in a while, or pick another one.
designs-do-busy-again = Try again in a while, or pick another agent.
designs-do-agent-go-on = Let its agent go on, or pick another one.
designs-do-offline-go-on = Once it’s back, its agent can go on.
designs-do-offline-again = Once it’s back, try again.
designs-do-room-go-on = Make some room, then its agent can go on.
designs-do-room-again = Make some room, then try again.
designs-do-no-page-go-on = Its agent can go on, and its thread has what it said.
designs-do-no-page-again = Its thread has what it said. Try again to start it over.
designs-do-unshown = Its agent can put that right.
designs-do-no-fit = Try again, or point at a larger part with this one in it.
designs-do-part-gone = Point at the one you mean, and say it again.
designs-do-part-large = Point at a smaller one, or say what to change on the whole page.

# The message box, about a part of a page.
designs-only-part = Only this part: { $part }
designs-not-only-part = Not only this part

# G is the key.
designs-boards-tip = Boards (G)

## Designs: taking screens off the board

designs-export = Export…
designs-export-board = Export this board…
designs-export-of = Export { $what }. Pick what it becomes.
designs-export-web =
    { $count ->
        [one] As a web page
       *[other] As { $count } web pages
    }
designs-export-picture =
    { $count ->
        [one] As a picture
       *[other] As { $count } pictures
    }
designs-export-pdf =
    { $count ->
        [one] As a PDF
       *[other] As one PDF, { $count } pages
    }
designs-export-whole = The whole board instead…
designs-export-here = Save here
designs-export-nothing = There’s no screen to export yet.
designs-export-saved = Saved { $file }
designs-export-failed = That couldn’t be exported: { $why }
designs-copy-picture = Copy the picture
designs-copy-html = Copy the HTML
designs-copy-one = Pick one screen to copy it.
designs-copy-no-html = { $name } is a picture: it has no HTML to copy.
designs-copied-picture = Copied the picture of { $name }
designs-copied-html = Copied the HTML of { $name }
designs-copied-html-bare = Copied the HTML of { $name } without its pictures: they’re too large to paste. Export it as a web page to have them.
designs-copy-failed = That couldn’t be copied: { $why }
designs-keys-export = Export
designs-keys-copy = Copy its picture, or its HTML

## Designs: the real page first

designs-bring-browser = A page from the Browser
designs-bring-files = Pictures or an HTML page…
designs-plus-board = On the board
designs-plus-words = With what you say
designs-plus-photos = Photos…
designs-asked = You asked
designs-asked-label = { $name }. You asked: { $words }. { $plan }
designs-asked-label-files = { $name }. You asked: { $words }. With { $files }. { $plan }
designs-chat-first = Drawing the first of { $count } pages
designs-chat-drawn = { $here } of { $count } pages drawn
designs-chat-looking = Looking over the { $count } pages
designs-real-looking = Looking at { $what }
designs-real-nowhere = that address leads nowhere, or there’s no connection
designs-real-inside = that name leads to this computer’s own network
designs-real-silent = nobody answers there
designs-real-status = its server says { $status }
designs-which-one = Nothing is drawn yet: Trek doesn’t know which site this is about.
designs-which-one-of = Nothing is drawn yet: Trek found no site or running address for { $name }.
designs-which-one-do = Say its address below, or add a page or pictures of it.
designs-which-one-hint = Its address, such as lamps.example
designs-not-seen = { $at } couldn’t be seen, so nothing is drawn yet.
# $why ends as a sentence does.
designs-not-seen-why = { $at } couldn’t be seen: { $why } Nothing is drawn yet.
designs-not-seen-any = The real page couldn’t be seen, so nothing is drawn yet.
designs-not-seen-do = Try again, or add a page or pictures of it.
designs-behind = { $at } asks for a sign-in, so Trek hasn’t seen it. Nothing is drawn yet.
designs-behind-any = The real page asks for a sign-in, so Trek hasn’t seen it. Nothing is drawn yet.
designs-behind-do = Sign in to it in the Browser and add it from there, or add pictures of it.
designs-real-brought = There’s something to go by now, so try again.
designs-first = This is the first of { $count } pages. Still to come: { $names }.
designs-first-do = If it’s right, the others are drawn like it. If not, say below what to change.
designs-first-waits = Waits for your yes
designs-first-hint = Say what to change, or that it’s good
designs-more-pages = Not drawn yet: { $names }.
designs-more-do = They can be drawn next, to go with these.
designs-names-more = { $names } and { $count } more
designs-do-rest = Go on with the rest
designs-do-enough = That’s all
designs-do-add = Add a page or pictures
designs-do-unseen = Draw it without
designs-picture-hint = Say what to change, and a page is drawn from { $name }
designs-picture-hint-version = Say what to change, and a page is drawn from this version
designs-picture-hint-page = Say what to change, and a page is drawn from this page
designs-point-page = Point (needs a page)
designs-point-picture = { $name } is a picture, so it has no parts to point at. Improve it first: the copy is a page.

## Designs: the list of pages, the tools and the counts in the title bar

designs-start-others = Or drop a picture, paste an address, or bring a page from the Browser.
# The heading of the list of a board's pages, with their number after it.
designs-pages = Pages
designs-pages-show = Show the pages
designs-pages-fold = Fold the pages away
designs-group-open = { $group }, { $count ->
    [one] 1 page
   *[other] { $count } pages
}, unfolded
designs-group-folded = { $group }, { $count ->
    [one] 1 page
   *[other] { $count } pages
}, folded
designs-group-spoken = { $group }, { $count ->
    [one] 1 page
   *[other] { $count } pages
}
# Opens a field for the name of the group the picked pages go in.
designs-to-group = Group…
designs-name-group = A name for the group, or none to take them out
designs-tools = Tools
# The arrow, which picks pages, and the hand, which moves the view.
designs-select = Select
designs-hand = Move the view
# The space bar, in "hold Space".
designs-space = Space
designs-undo = Undo
designs-keys-list = The list of pages
# How a page stands: drawn, and not looked at yet.
designs-new = New
# How a page stands: it has versions to choose from.
designs-pick-one = Pick one
# Counts of pages in the title bar, each a button.
designs-n-working = { $count } working
designs-n-need-you = { $count ->
    [one] 1 needs you
   *[other] { $count } need you
}
designs-n-new = { $count } new
designs-to-next = Go to the next one
