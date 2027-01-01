## Taking back, forking, snoozing and deleting a machine's thread

machine-refused = Couldn't { $what } on { $name }: { $why }
machine-needs-version = { $name } needs Trek { $since } or later to { $what } from here.
machine-needs-newer = { $name } needs a newer Trek to { $what } from here.
machine-preview-needs-newer = { $name } needs a newer Trek to say which files it would put back, so they stay as they are.
machine-no-checkpoint = { $name } has no checkpoint of the files.
machine-preview-unexpected = Couldn't check the files on { $name }: unexpected reply ({ $reply })
machine-fork-no-turn = There's no finished turn to fork from yet. Open the thread and try again once it has answered.
machine-fork-unnamed = The fork was made, but its machine didn't say which thread it is.
machine-fork-not-seen = The fork was made, but hasn't shown up here yet. It's in the machine's list.
machine-delete-title = Delete “{ $title }” on { $name }?

## What a machine was asked: a verb inside machine-refused, machine-needs-version and machine-needs-newer

machine-do-check-files = check the files
machine-do-undo-turn = undo the turn
machine-do-rewind = rewind
machine-do-retry = retry
machine-do-resend = send the edited message
machine-do-fork = fork the thread
machine-do-snooze = snooze its threads
machine-do-delete-threads = delete its threads
machine-do-delete-thread = delete the thread
machine-do-send = send the message
machine-do-send-now = send it now
machine-do-stop = stop it
machine-do-answer = answer
machine-do-change = change it
machine-do-thread-action = do that
machine-do-merge = merge it
machine-do-resolve = have the conflicts resolved
machine-do-rerun = run it again
machine-do-send-failed-checks = send what failed
machine-do-dismiss-failed-checks = dismiss it
machine-do-stop-sub-agent = stop the sub-agent
machine-do-message-sub-agent = send the sub-agent a message
machine-do-show-rest = show the rest
machine-do-read-rest = read the rest
machine-do-show-turn = show what a turn changed

## Whether a machine can be reached

machine-this-computer = { -os.kind ->
    [mac] This Mac
    [windows] This PC
   *[other] This computer
}
# Where a thread runs, in the sidebar out of its machine's group: "trek on W-Desk".
machine-place = { $project } on { $machine }
machine-not-connected = { $name } isn't connected.
machine-offline = { $name } is offline. Try again when it's back.
machine-not-paired = That machine isn't paired any more.
machine-offline-since = Offline since { $when }
machine-connecting = Connecting…
machine-stopped = Not connecting: { $why }. Forget it and pair again.
machine-local-only-account = { $name } is only reachable on its local network. Install Tailscale on it, signed in as { $account } like { -this-computer }, to reach it from anywhere.
machine-local-only = { $name } is only reachable on its local network. Install Tailscale on it, signed in to the same account as { -this-computer }, to reach it from anywhere.
machine-local-only-both = { $name } is only reachable on its local network. Install Tailscale on it and on { -this-computer }, signed in to the same account, to reach it from anywhere.
machine-tailscale-off = { $name } is on your tailnet, but Tailscale isn't on on { -this-computer }. Turn it on to reach { $name } from here.
machine-tailnet-offline = { $name } is offline in your tailnet: it may be asleep or off, or Tailscale isn't on on it.

## Why a connection to a machine ended: { $why } inside other messages

machine-stop-unpaired = this machine isn't paired with it any more: { $why }
machine-stop-pairing = pairing failed: { $why }
machine-stop-certificate = the machine's certificate changed (expected { $expected }, got { $seen })
machine-stop-protocol = the machines speak different protocol versions: { $why }
machine-stop-protocol-versions = this Trek speaks protocol { $here }, that one { $there }
machine-stop-closed = closed

## Why a request to a machine failed: { $why } inside other messages

machine-error-dropped = the connection dropped before the reply came
machine-error-stopped = the client stopped: { $why }
machine-error-too-large = { $bytes } bytes is more than one message may carry
machine-error-unexpected = unexpected reply: { $reply }
machine-error-fingerprint = The fingerprint must be a SHA-256, 64 hex characters
machine-error-no-address = No address to dial
machine-error-unreadable = { $path } couldn't be read: { $why }
machine-error-changed = { $path } changed while it was being sent: { $why }
machine-error-kept-nowhere = the machine kept the file but didn't say where
machine-error-not-in = the machine has every byte but didn't say the file is in
machine-error-unwritten = Couldn't write it here: { $why }
machine-error-piece = a piece isn't base64: { $why }
machine-error-length = the machine sent another length than it said

## Starting a thread on a machine, and what's sent with a message

machine-lacks-project = { $project } isn't on { $machine } yet. Choose “Add to another machine…” to clone it there.
machine-start-unexpected = { $machine } didn't start the thread ({ $reply })
machine-start-failed = Couldn't start the thread on { $machine }: { $why }
machine-picture-not-sent = { $name } couldn't be sent to { $machine }.
machine-pictures-not-sent = { $count } pictures couldn't be sent to { $machine }.
machine-files-needs-version = { $name } needs Trek { $since } or later to receive files. Update Trek there, or start the thread on { -this-computer }.
machine-file-gone = { $file } isn't there any more. Take it off and attach it again.
machine-file-too-big = { $file } is { $size }: files of up to { $limit } can go to { $machine }.
machine-folder-empty = { $folder } has no files to send to { $machine } (what git ignores stays behind).
machine-folder-too-big = { $folder } is { $size }: folders of up to { $limit } can go to { $machine }.
machine-folder-too-many = { $folder } has more than { $count } files: too many to send to { $machine } at once.
machine-folder-unreadable = Nothing in { $folder } could be read, so it wasn't sent to { $machine }. Check the folder's permissions.
machine-folder-failed = Couldn't pack { $folder } to send to { $machine }: { $why }
machine-folder-skipped = { $count ->
    [one] { $count } file or folder in { $folder } couldn't be read and was left out.
   *[other] { $count } files or folders in { $folder } couldn't be read and were left out.
}

## A machine's pictures and files, shown here

# Stands in for a machine's name when Trek doesn't know it: "On the other computer: …".
machine-other = the other computer
machine-file-coming = { $name } · { $got } of { $total } from { $machine }
machine-file-getting = Getting { $name } from { $machine }…
machine-file-get = { $name } · { $size } · Get it from { $machine }
machine-file-held = It's too big to come by itself
machine-file-silent = It didn't come.
machine-file-disconnected = That computer isn't connected to this one any more.
machine-file-needs-newer = { $name } needs a newer Trek to show this here
machine-file-offline = { $name } is offline
machine-file-no-room = There's nowhere to keep it: { $why }
machine-file-no-answer = { $name } didn't answer
machine-file-lost = Lost the connection to { $name }
machine-file-not-found = Not found on { $name }
machine-file-unexpected = { $name } sent something else than what was asked
machine-file-over-limit = It's { $size }: files of up to { $limit } open from { $machine }
machine-file-changed = It changed while it was coming
machine-file-unwritten = Couldn't keep it here: { $why }
machine-image-from = From { $machine }…
# Stands for an image's name in machine-file-getting.
machine-image = the image
machine-images-not-kept = Not every image could be copied here, so attach it again
machine-images-not-come = { $count ->
    [one] An image hasn't come yet, so it isn't attached
   *[other] Some images haven't come yet, so they aren't attached
}
machine-link-elsewhere = That link opens in Trek on { $machine }

## Adding a machine

machine-pair-address-hint = 192.168.1.20 or studio.local
machine-pair-fingerprint-hint = 64 hex characters
machine-pair-address = Address
machine-pair-code = Code
machine-pair-fingerprint = Fingerprint (the whole one, as the link carries it)
machine-pair-link = Pairing link
machine-pair-title = Add a machine
machine-pair-how = On the other machine, open Settings › Phone & Machines, let phones connect, and choose “{ mobile-pair-show }”. If it offers “{ mobile-pair-iphone }”, pick that. Copy the link under “{ mobile-pair-machine }” and paste it here. Threads you start there then show here, in the sidebar under its name. Pairing { -this-computer } with itself works too.
machine-pair-typed = Address and code
machine-pair-submit = Pair
machine-pairing = Pairing…
machine-pair-done = Paired with { $name }
machine-pair-closed = the connection closed
machine-pair-no-answer = No answer from { $address }. Is Trek's phone server on there, and { -this-computer } on the same network or tailnet?
# The two were paired before Trek told computers from phones. Shown on the computer that asks.
machine-pair-again = { $machine } takes { -this-computer } for a phone, because the two were paired with a very old Trek. Pair them again; you lose nothing. On { $machine }, open Settings › Phone & Machines and choose “{ mobile-pair-show }”. If it offers “{ mobile-pair-iphone }”, pick that. Copy the link under “{ mobile-pair-machine }”, then choose “{ mobile-machine-add }” in the same place here and paste it.
machine-link-not-one = That isn't a pairing link: it starts with trek://pair?
machine-link-no-address = The link names no address (host=)
machine-link-no-code = The link has no pairing code (code=)
machine-link-no-fingerprint = The link has no fingerprint (fp=): the other machine's server runs without TLS
machine-pair-type-address = Type the other machine's address
machine-pair-type-code = Type the pairing code the other machine shows
machine-pair-fingerprint-short = That's the short fingerprint a phone takes. A machine needs the whole one: copy the pairing link instead, which carries it
machine-pair-fingerprint-wrong = The fingerprint is 64 hex characters (the pairing link carries it)

## Cloning a project to another machine

machine-clone-ignored-looking = Looking for ignored files…
machine-clone-ignored-failed = Couldn't list the ignored files: { $why }
machine-clone-ignored-none = Nothing git ignores needs copying.
machine-clone-ignored-ticked = { $ticked } of { $count } ticked, { $size }. Folders ignored whole (node_modules, target) stay behind.
machine-clone-title = Add to another machine
machine-clone-none-paired = No machine is paired with Trek here yet. Pair one in Settings › Phone & Machines, then come back.
machine-clone-open-page = Open Phone & Machines
machine-clone-origin-reading = Reading the origin…
machine-clone-no-origin = This project has no origin remote to clone from. Push it somewhere the other machine can reach first.
machine-clone-cloning = Cloning…
machine-clone-copying = { $files ->
    [one] Copying { $files } ignored file…
   *[other] Copying { $files } ignored files…
}
machine-clone-failed = Didn't clone
machine-clone-note = Trek clones the project there with git, copies the files git ignores that you tick (an .env), and starts your thread there.
machine-clone-from = From
machine-clone-over = Over
machine-clone-to = To
machine-clone-folder = Folder on { $machine }
machine-clone-folder-unnamed = Folder on it
machine-clone-ignored = Copy ignored files
machine-clone-submit = Clone to { $machine }
machine-clone-submit-unnamed = Clone to it
machine-clone-offline = { $name } (offline)
machine-clone-url-refused = Clone from an https://, ssh://, git:// or user@host:path URL
machine-clone-folder-refused = The folder must be absolute or under ~/, without ..
machine-clone-unnamed = The project needs a name
machine-clone-not-a-file = { $path } isn't a file
machine-clone-unread = Cloned, but the ignored files couldn't be read: { $why }
machine-clone-not-copied = Cloned, but copying the ignored files failed: { $why }
machine-clone-forgotten = That machine was forgotten here before the clone finished.

## Asleep, or paused by it

machine-asleep = Went to sleep at { $when }. Windows pauses Trek while it sleeps. Press a key on it to go on.
machine-asleep-battery = Went to sleep at { $when }. Windows pauses Trek while it sleeps on battery. Press a key on it to go on.
machine-maybe-asleep = Offline since { $when }. If it's asleep, press a key on it: Windows pauses Trek while it sleeps.
machine-maybe-asleep-battery = Offline since { $when }. If it's asleep, press a key on it: Windows pauses Trek while it sleeps on battery.

## Waking one that's asleep

wake-button = Wake
wake-button-waking = Waking…
wake-cancel = Cancel
wake-waking = Waking { $computer }…
wake-slept-at = Went to sleep at { $time }
# Over a message that waits to be sent to it.
wake-asleep-and-send = { $computer } is asleep. Wake it and send?
wake-and-send = { $computer } isn't answering. Wake it and send?
wake-not-answering = { $computer } isn't answering.
wake-no-answer = { $computer } didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there.
# $why is one of the reasons below, or that of the computer asked to do it.
wake-not-sent = Couldn't wake { $computer }: { $why }.
wake-why-not-here = not on its network now
wake-why-local-network = macOS didn't let Trek send. Allow Trek in System Settings › Privacy & Security › Local Network
wake-why-error = it couldn't be sent ({ $error })
wake-why-no-word = the computer that could didn't answer
wake-why-nobody = nobody could send to it
# $line is what that computer says to turn on, in English: "turn on Wake for network access in …".
wake-advice = On { $computer }, { $line }
wake-advice-first = { $advice } to wake it from here.

## What a machine's thread left out of its transcript, asked for as it's looked at

machine-output-end = The last { $size }.
machine-output-end-of = The last { $size } of { $total }.
machine-output-so-far = The last { $size } of { $total } so far.
machine-output-getting = Getting the rest from { $name }…
machine-turn-unread = Couldn't read it from { $name }: { $why }
machine-turn-none = No such turn.

## Continuing a thread on another machine: the sheet

carry-menu = Continue on { $machine }…
carry-title = Continue on { $machine }
# Stands in for the machine's name in carry-title when Trek doesn't know it.
carry-another = another computer
carry-reading = Reading the files…
# The three labels stand in a narrow column.
carry-goes-label = Goes along
carry-stays-label = Stays here
carry-access-label = Access
carry-goes = The conversation, and { $branch }
# { $what } is carry-goes-changed or carry-goes-unpushed.
carry-goes-with = The conversation, and { $branch } with { $what }
carry-goes-with-both = The conversation, and { $branch } with { $files } and { $commits }
# { $goes } is one of the three above, { $keys } files that look like they hold keys.
carry-goes-keys = { $goes } ({ $keys } in them)
carry-goes-changed = { $count ->
    [one] { $count } changed file
   *[other] { $count } changed files
}
carry-goes-unpushed = { $count ->
    [one] { $count } commit that isn't pushed
   *[other] { $count } commits that aren't pushed
}
carry-current-commit = the current commit
# Ends a list of names: "a, b, c, 2 more".
carry-more = { $count } more
carry-stays = { $files } and files git ignores
carry-stays-ignored = Files git ignores
carry-access-lowered = { $level } ({ palette-full } is off on { $machine })
carry-access-plan = { $level }, planning first
carry-stops = { $agent } stops here and goes on there.
carry-message-hint = What to do next
# What the thread is told to do there, unless the person writes something else.
carry-on = Carry on where you left off.
carry-go = Continue there
carry-add-project = Add it to { $machine }…

## Why a thread can't go to another machine

carry-lacks-project-there = { $project } isn't on { $machine } yet.
carry-lacks-project = { $project } isn't on that computer yet.
carry-say-what = Say what to do next there.
carry-not-paired = That computer isn't paired any more.
carry-not-connected = That computer isn't connected.
carry-needs-newer = { $machine } needs a newer Trek for this.
carry-cannot = This thread can't go to another computer.
carry-came-from = It came from { $machine }. Bring it back there first.
carry-muse = Muse had a say in this thread, so it stays on this computer.
carry-worktree-coming = Its worktree is still being made.
carry-folder-busy = “{ $title }” is working in the same folder. Wait for it, or stop it.
carry-no-agent = { $agent } isn't set up on { $machine }.
carry-no-project = This thread has no project.
carry-no-folder = This thread has no folder.
carry-not-now = It can't go now: { $why }
carry-not-git = its folder isn't a git repository.
carry-no-commit = its repository has no commit yet. Commit once first.
carry-halfway = a merge or rebase is halfway in its folder. Finish it first.

## Where a thread that another machine has is, in place of its composer

carry-packing = Getting it ready for { $machine }…
carry-sending = Sending it to { $machine }… { $percent }%
carry-starting = Starting it on { $machine }…
carry-bringing = Bringing it back from { $machine }…
carry-bringing-percent = Bringing it back from { $machine }… { $percent }%
carry-opening = Opening it here…
carry-keep-on = Keep { -this-computer } on
carry-can-close = You can close { -this-computer }
carry-no-answer = { $machine } isn't answering
carry-waiting = Waiting for { $machine }
carry-waiting-why = It stopped answering before it said it has the thread
carry-going-back = Going back to { $machine }
carry-back-there = Back on { $machine }
carry-left = { $machine } goes on without it
carry-left-why = What was done here stays here
carry-elsewhere = On another computer
carry-open = Open it there
carry-bring-back = Bring it back
# In the menu of the thread there.
carry-bring-back-to = Bring back to { -this-computer }
carry-keep = Keep it here
carry-keep-too = Go on here too
carry-without = Go on here without it
carry-without-title = Go on here without { $machine }?
carry-without-title-unknown = Go on here without the other computer?
carry-without-note = What was done on { $machine } stays there, and Trek can't bring it into this thread later.
carry-without-note-unknown = What was done on the other computer stays there, and Trek can't bring it into this thread later.
carry-without-go = Go on here

## Why a thread that another machine has takes no messages here

carry-closed-coming = This thread is coming back from { $machine }.
carry-closed-opening = This thread is being opened here.
carry-closed-moving = This thread is moving to { $machine }.
carry-closed-there = This thread is on { $machine } now.
carry-closed-back = This thread is back on { $machine }.
carry-closed-left = { $machine } goes on with this thread, without what was done here.
carry-closed-going-back = This thread is going back to { $machine }.
carry-closed-elsewhere = This thread is on another computer.
carry-placing = “{ $title }” is being put in this worktree.
# Stands in for the title in carry-placing.
carry-another-thread = Another thread
# Follows the question whether to delete the thread.
carry-delete-note = Its latest work is on { $machine }, and can't be brought back here then.

## How going there and coming back went

carry-stayed = Stayed here: { $files }
carry-key-left-out = A key in your message was left out
carry-kept-too = It was kept on { $machine } too, so the two go on apart from here.
carry-goes-on-here = Goes on here. { $machine } can't bring it back any more.
carry-folder-changed = Its folder was changed since, so it stays as it is. The files as they left are in { $kept }.
carry-archived-unsaved = Trek couldn't save where the work from { $machine } is, so the thread stays archived. Try again
carry-failed = Couldn't continue on { $machine }: { $why }
carry-back-failed = Couldn't bring it back from { $machine }: { $why }
carry-open-failed = Couldn't open it here: { $why }

## Why that failed: { $why } in the three above, or beside where the thread is

carry-not-saved = Trek couldn't save.
carry-dropped = the connection dropped on the way. Try again.
carry-silent = it stopped answering.
carry-unread = its conversation couldn't be read
carry-no-common = its copy of this project shares no commit with the one here. Pull it on { $machine }, or push from here, then try again.
carry-too-large = It's more than { $size }, the most Trek sends at once
carry-gone = It isn't on { $machine } any more
carry-not-work = what it sent isn't a thread's work.
