unready-not-installed = { $name } isn't installed.
old-copy-in-use = { $folder } is where Trek runs from now, so Trek left it alone.
old-copy-not-trek = { $folder } isn't a folder of Trek's any more, so Trek left it alone.
agent-update-lost = Trek lost track of this update.
agent-updated = { $agent } updated to { $version }.
agent-update-failed = Couldn't update { $agent }: { $why }
## Trek's own updates: the updater's line and its buttons, in the sidebar and in Settings › Updates

updater-restart-update = Restart to update
updater-restart-now = Restart now
updater-install-now = Install now
updater-later = Later
updater-download = Download
updater-move = Move Trek to its own folder
updater-move-now = Move now
updater-open-page = Open the download page
updater-every-15 = Trek checks for updates every 15 minutes.
updater-checks-off = Automatic checks are off.
updater-checking = Checking for updates…
updater-current = Trek { $version } is up to date.
updater-current-beta = There's no newer beta or stable release.
updater-current-nightly = There's no newer nightly, beta or stable release.
updater-other-channel = It's { $kind ->
    [nightly] a nightly
   *[beta] a beta
} build: on { $channel ->
    [stable] Stable, its next update is the next stable release.
   *[beta] Beta, its next update is the next beta or stable release.
}
updater-coming = Trek { $version } is out; the { -os.kind ->
    [mac] Mac
    [windows] Windows
   *[other] Linux
} build is on its way. Check again in a while.
updater-version-available = Trek { $version } is available.
updater-steadier = It's { $kind ->
    [stable] a stable release
   *[beta] a beta
}: there's no newer { $channel ->
    [beta] beta
   *[nightly] nightly
}.
updater-downloading-percent = Downloading Trek { $version } · { $percent }%
updater-ready-restart = Trek { $version } is ready. Restart now, or it installs when you quit.
updater-restarts-when-done = Trek restarts into { $version } when your agents finish their turns. Restart now stops them.
updater-check-failed = Couldn't check for updates: { $error }
updater-update-failed = Couldn't update to Trek { $version }: { $error }
## An update that waits for running work. { $work } is one of the updater-work messages; { $many } says whether it's plural

updater-work-threads = { $count ->
    [one] 1 thread
   *[other] { $count } threads
}
updater-work-phone = the iPhone update
updater-work-both = { $threads } and { updater-work-phone }
updater-work-trek = Trek's work
updater-installs-when = Installs when { $work } { $many ->
    [yes] finish
   *[no] finishes
}
updater-version-installs-when = Trek { $version } installs when { $work } { $many ->
    [yes] finish
   *[no] finishes
}.
updater-threads-running = { $count ->
    [one] 1 thread is running.
   *[other] { $count } threads are running.
}
updater-both-running = { $threads } and { updater-work-phone } are running.
updater-phone-running = The iPhone update is running.
updater-trek-running = Trek's work is running.
updater-now-stops = Install now stops { $work } first.
updater-now-stops-edits = Install now stops { $work } first, and unsaved edits in { $files ->
    [one] 1 file are
   *[other] { $files } files are
} lost.
updater-now-edits = With Install now, unsaved edits in { $files ->
    [one] 1 file are
   *[other] { $files } files are
} lost.
updater-on-quit-whenever = Trek { $version } installs when you quit. Restart whenever suits.
updater-on-quit = Trek { $version } installs when you quit.
updater-is-ready = Trek { $version } is ready.
updater-once-saved = Installs once your edits are saved
updater-version-once-saved = Trek { $version } installs once your edits are saved.
updater-once-typed = Installs once you've stopped typing
updater-version-once-typed = Trek { $version } installs once you've stopped typing.
updater-in-a-moment = Installs in a moment
updater-version-in-a-moment = Trek { $version } installs in a moment.
## Why this copy of Trek can't update itself, and what to do

blocker-dev = This is a development build.
blocker-dev-do = It updates when you rebuild it.
blocker-translocated = macOS is running Trek from a read-only copy.
blocker-translocated-do = Move Trek to Applications to get updates.
blocker-read-only = Trek can't write to the folder it's in, so it can't update itself.
blocker-read-only-do = Move it to a folder you own to get updates.
blocker-protected = Trek is in Program Files, which only an administrator can change, so it can't update itself there.
blocker-protected-do = Move the Trek folder to one you own to get updates.
blocker-shared = Trek's folder has other files in it, and an update replaces the whole folder, so Trek can't update itself there.
blocker-shared-do = Put Trek's three files in a folder of their own to get updates.
blocker-linked = Trek is running from a link to its folder, so it can't update itself.
blocker-linked-do = Start Trek from the folder itself to get updates.
blocker-guarded = Trek is in { $guarded }, which Windows's ransomware protection (Controlled folder access) guards, so it can't update itself there.
blocker-guarded-do = Move the Trek folder to one of its own, such as { $folder }, to get updates.
blocker-package = Trek was installed from a .deb package, so it doesn't update itself.
blocker-package-do = It says here when a new version is out, for you to download and install.
blocker-package-out = Trek { $version } is out. This copy came from a .deb, so download the new .deb and install it to update.
blocker-tarball = This copy of Trek doesn't update itself.
blocker-tarball-do = It says here when a new version is out, for you to download; the AppImage updates itself.
blocker-tarball-out = Trek { $version } is out. This copy doesn't update itself: download the new version, or use the AppImage, which does.
## Windows' own folders, as File Explorer names them

folder-documents = Documents
folder-desktop = Desktop
folder-pictures = Pictures
folder-videos = Videos
folder-music = Music
folder-favorites = Favorites
## Why a check, a download or an install failed: after "Couldn't …:"

update-error-server = the update server
update-error-connect = couldn't connect to { $host }
update-error-slow = { $host } took too long to answer
update-error-answered = { $host } answered { $status }
update-error-no-release = no release has been published on this channel yet
update-error-gone = the downloaded update is gone; check again
update-error-cant-write = Trek can't write to { $folder }; move it to a folder you own
update-error-cant-write-appimage = Trek can't write to { $folder }; move the AppImage to a folder you own
update-error-app-aside = couldn't install the update ({ $error }) or put the current app back ({ $back }); it is at { $path }
update-error-unknown-folder = Trek can't tell which folder it runs from
update-error-cant-start = couldn't start { $program }
update-error-scheduler = Task Scheduler said no: { $error }
update-failed-last = { $version ->
    [none] the new version
   *[other] Trek { $version }
} didn't install: { $why }.
update-error-still-running = Trek was still running after a minute; nothing was changed
update-error-guarded = Windows's ransomware protection (Controlled folder access) wouldn't let Trek put the update next to { $install }. Move the Trek folder out of { $guarded } and update again; nothing was changed
# { $place } is a folder and Windows' error, in parentheses.
update-error-maybe-guarded = couldn't get the update next to { $place }. If Windows's ransomware protection (Controlled folder access) guards that folder, move the Trek folder to one of its own and update again; nothing was changed
## Trek's move to its own folder: what it says before and after, and why it failed

move-will = Trek will move itself to { $folder } and start from there.
move-runs-from = Trek now runs from { $folder }{ $shortcuts ->
    [0] .
    [one] , and 1 shortcut now points at the new copy.
   *[other] , and { $shortcuts } shortcuts now point at the new copy.
}
move-old-unneeded = The copy in { $folder } isn't needed any more{ $shortcuts ->
    [0] .
    [one] , and 1 shortcut now points at the new copy.
   *[other] , and { $shortcuts } shortcuts now point at the new copy.
}
move-old-refused = Windows wouldn't let Trek remove the copy in { $folder }; delete it yourself when convenient.
shortcut-start-menu = "{ $name }" in your Start menu
shortcut-taskbar = "{ $name }" pinned to your taskbar
shortcut-desktop = "{ $name }" on your Desktop
move-error-no-programs = Trek can't tell where your programs folder is
move-error-missing = { $file } isn't in { $folder }
move-error-there = Trek runs from { $folder } already
move-error-inside = { $one } and { $other } are one inside the other
move-error-make = couldn't make { $folder }
move-error-taken = every folder from { $name } to { $name }-{ $last } next to it is taken
move-error-copy = couldn't copy { $file } to { $folder }
move-error-copy-wrong = the copy of { $file } in { $folder } isn't right
move-error-place = couldn't put { $file } in place in { $folder }
move-error-note = couldn't leave a note for the copy
update-error-unknown-place = Trek can't tell where it runs from

## Trek's move to its own folder

move-copying = Copying Trek to { $folder }…
move-waiting = Trek moves to { $folder } when your agents finish their turns. Moving now stops them.
move-failed = Trek couldn't move itself to its own folder: { $error }. Nothing was changed.
move-copied = Trek is copied to { $folder }. It moves there when your agents finish their turns.
move-countdown = Trek moves to { $folder } in { $seconds } seconds.
move-start-failed = Trek couldn't start from { $folder }: { $error }. It's still running here, and nothing was changed.
old-copy-removed = Removed the old copy of Trek in { $folder }.
old-copy-gone = The old copy in { $folder } is gone already.
old-copy-refused = Windows wouldn't let Trek remove it; delete { $folder } yourself when convenient.
old-copy-unknown-here = Trek can't tell which folder it runs from, so it left the old copy alone.
move-guarded = Trek is in { $guarded }, which Windows's ransomware protection guards, so it can't update itself there. It can move itself to { $folder } and start from there.
## Agents and tools Trek installs

install-downloading = Downloading { $percent }%
install-downloading-size = Downloading { $size } MB
install-fetching = Fetching with npx…
agent-up-to-date = { $agent } is up to date
agent-added = { $agent } is ready in Trek
agent-removed = Removed { $agent }
shortcuts-left = { $refused ->
    [yes] Windows wouldn't let Trek change
   *[no] Trek couldn't change
} the { $count ->
    [one] shortcut { $shortcuts }, so it still starts
   *[other] shortcuts { $shortcuts }, so they still start
} the old copy.

launch-updated = Trek updated to { $version } (from { $from }). See what changed under What's new, at the bottom of the sidebar.
update-closed-not-set-up = Couldn't set up the update while Trek is closed: { $error }
update-closed-not-stopped = Couldn't stop the update while Trek is closed: { $error }
update-ready = Trek { $version } is ready. It's installed when Trek quits.
update-not-installed = Couldn't install the update: { $error }
update-installed = The update is installed. Quit and reopen Trek to start it.
restart-later = Trek will restart when your agents finish.
restart-failed = Couldn't restart Trek: { $error }
restart-in = { $why ->
    [update] Trek restarts to update
   *[plain] Trek restarts
} in { $seconds } seconds.
restart-stops-one = { $why ->
    [update] Trek restarts to update
   *[plain] Trek restarts
} in { $seconds } seconds, stopping { $task }.
restart-stops = { $why ->
    [update] Trek restarts to update
   *[plain] Trek restarts
} in { $seconds } seconds, stopping { $count } background tasks.

open-file = Open File

## Branches

branch-switching = Switching branches…
branch-folder-busy = A thread is working in this folder: switch once it's done.
git-named-files = { $what } { $files }{ $more ->
    [0] {""}
   *[other] {" "}and { $more } more
}.
git-commit-first = Commit or stash them first.
comments-wait-secret = The agent is waiting for a secret. Give it in its card or decline it, then send the comments.
comments-wait-question = The agent is waiting on its question. Answer it first, then send the comments.
worktree-merged = Merged { $branch } into { $base }
worktree-merged-settled = Merged { $branch } into { $base } and settled the thread
worktree-removed-branch = Removed the worktree and { $branch }
worktree-removed-only = Removed the worktree; { $branch } is kept
worktree-remove-failed = Couldn't remove the worktree: { $error }
