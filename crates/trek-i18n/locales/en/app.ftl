## Agent updates

agent-update-via-installer = Via its own installer
agent-update-via-registry = Via the ACP Registry
agent-update-via = Via { $source }
agent-update-via-admin = { $via } · Windows will ask to allow it
agent-update-installing = Installing { $new } beside { $old }, then starting it once to check it
agent-update-new-version = the new version
agent-update-version-in-use = the one in use
agent-update-checks-first = Checks what's installed first
agent-update-waits-turn = Waits for { $agent }'s turn to end
agent-update-waits-background = Waits for { $agent }'s background tasks to end
agent-update-next = Next, after the update under way
agent-update-running-admin = Running { $command } as an administrator
agent-update-running = Running { $command }
agent-update-new-sessions = New sessions use it
agent-updates-why = New models often need the latest version.
agent-update-registry-tip = Downloads it from the ACP Registry, checks its SHA-256, and keeps the version in use until the new one starts
agent-update-admin-tip = Runs { $command } as an administrator
agent-update-tip = Runs { $command }
agent-update-install = Update
agent-update-updating = Updating
agent-update-updated = Updated
agent-update-hide-output = Hide output
agent-update-show-output = Show output
agent-updates-all = Update all
agent-updates-available = Agent updates available

## Why the ACP Registry couldn't be read, or an agent installed from it

registry-unreachable = Couldn't reach the ACP Registry

## Why an agent's newest version isn't known: after "Couldn't check Codex:", its first letter made small

agent-feed-limited = The release feed is rate-limited, so Trek asks again later
agent-feed-nothing = Nothing to ask
agent-feed-no-version = No version in { $url }
agent-feed-offline = Offline, or the release feed didn't answer
agent-feed-unreachable = Couldn't reach { $url }: { $error }
agent-feed-none = Its vendor publishes no release feed Trek can read
agent-feed-unlisted = It's no longer listed in the ACP Registry, so it stays as it is
agent-feed-no-build = The ACP Registry's { $version } has no build for { $pc ->
    [yes] this PC
   *[no] this Mac
}

## How an agent's update failed. { $command } is a command line, or one of the first two

agent-update-devin-steps = { $agent }'s installer steps, without its setup wizard
agent-update-registry-download = Trek's download of { $version } from the ACP Registry
agent-update-put-back = Couldn't install { $new }, so { $old } was put back.
agent-update-not-put-back = Couldn't install { $new }, nor put { $old } back: { $agent } isn't installed now. Run { $command } to install it.
agent-update-left-registry = { $agent } isn't installed from the ACP Registry anymore.
agent-update-not-listed = { $agent } isn't in the copy of the ACP Registry Trek has. Check again, then update.
agent-update-install-too-long = Installing { $agent } { $version } took longer than 15 minutes, so Trek stopped.
agent-update-unknown-how = Trek doesn't know how to update { $agent }.
agent-update-too-long = { $command } took longer than 15 minutes, so Trek stopped it.
agent-update-stopped-code = { $command } stopped with code { $code }.
agent-update-stopped-signal = { $command } stopped with a signal.
agent-update-it-said = It said: { $words }
agent-update-declined = Windows didn't allow it (the prompt was cancelled).
agent-update-unanswered = Windows's prompt went unanswered for two minutes. Try Update again when you're at the computer.
agent-update-script-unwritten = Couldn't write the script that runs { $command } as an administrator: { $error }
agent-update-script-failed = Trek couldn't write the script for it: { $error }
agent-update-admin-not-run = Couldn't run { $command } as an administrator: { $error }
agent-update-admin-too-long = { $command } took longer than 15 minutes. Trek stopped waiting, but Windows doesn't let it end what runs as an administrator: it may still be running.
agent-update-admin-silent = { $command } didn't say how it went: the administrator's script stopped before it was done.
agent-update-not-treks = Trek didn't run the update of { $agent }: its command isn't the one Trek works out for how it's installed. Check again, and then update.
agent-update-files-open = npm couldn't replace { $agent }'s files because something has them open: { $agent } running in a terminal or an editor, or an antivirus scan. Close it and try again.
agent-update-still-at = { $agent } is still at { $version } after the update.
agent-update-no-version = { $agent } didn't say its version after the update.

## What WinGet's exit codes mean

winget-not-yet = WinGet's package list doesn't have this version of { $agent } yet. Trek tries again on its next check.
winget-needs-admin = WinGet needs an administrator to upgrade { $agent }.
winget-no-installer = WinGet has no installer of { $agent } for this computer.
winget-not-downloaded = WinGet couldn't download { $agent }'s update: offline, or the download was blocked.
winget-source = WinGet couldn't open its package source: offline, or it's busy. Try again in a minute.
winget-sources = WinGet couldn't open its package sources: offline, or they're busy. Try again in a minute.
winget-running = { $agent } is running somewhere else (a terminal?). Close it and try again.
winget-in-use = { $agent }'s files are in use by something else. Close it and try again.
winget-busy = Another installation is under way on this computer. Try again once it's done.
winget-changed = WinGet won't replace { $agent }: its files have changed since WinGet installed them (it may have updated itself), so WinGet no longer recognizes them.
winget-another-copy = WinGet found another copy of { $agent } where it installs its own, and won't overwrite it.
winget-pinned = { $agent } is pinned to its version in WinGet, so WinGet won't upgrade it.
winget-other-installer = WinGet can't upgrade { $agent } in place: its new version installs a different way from the one installed.
winget-not-its = WinGet doesn't find { $agent } among the packages it installed.
winget-too-old = This WinGet is older than the options Trek runs it with. Updating App Installer from the Microsoft Store brings a newer one.

## Why Trek couldn't install Devin's release

devin-other-folder = { $path } isn't in Devin's install folder.
devin-manifest-unread = Couldn't read Devin's release manifest: { $error }
devin-no-bundle = Devin's release manifest names no bundle for { $target } that Trek can check (a download from { $host } with its SHA-256), so Trek didn't install it.
devin-not-downloaded = Couldn't download { $url }: { $error }
devin-cut-off = The download of { $url } was cut off: { $error }
devin-too-large = { $url } is larger than 1 GB, so it wasn't installed.
devin-bad-checksum = { $url } doesn't match the SHA-256 in Devin's manifest, so it wasn't installed.
devin-not-unpacked = Couldn't unpack { $url }: { $error }
devin-no-program = { $url } has no { $file }.
devin-not-moved = Couldn't move Devin { $version } into { $folder }: { $error }
devin-not-a-file = { $path } isn't a file.
devin-old-not-moved = Couldn't move the old { $path } aside: { $error }
devin-not-copied = Couldn't copy the new version to { $path }: { $error }

## Why an agent of the user's own can't be added

agent-add-needs-name = Give the agent a name.
agent-add-bad-id = The id may use lowercase letters, digits, dots, dashes and underscores, starting with a letter or digit.
agent-add-built-in-id = { $id } is the id of an agent Trek has built in. Choose another.
agent-add-taken-id = You already have an agent with the id { $id }.
agent-add-needs-program = Say which program starts the agent: its name on your PATH, or its full path.
agent-add-bad-program = Give the program's full path, or just its name if it's on your PATH.
agent-add-bad-variable = { $name } isn't a valid environment variable name.
agent-add-variable-twice = { $name } is set twice.
agent-add-secret-not-kept = Couldn't keep { $name } in { -credential-store }: { $error }
registry-not-text = The ACP Registry sent something that isn't text
registry-not-index = The ACP Registry sent something that isn't its index
registry-no-build = { $agent } has no build for { $pc ->
    [yes] this PC
   *[no] this Mac
}.
registry-command-outside = The registry's command for { $agent } points outside its folder.
registry-needs-npx = { $agent } runs with npx, which isn't on your PATH. Install Node.js, then try again.
registry-needs-uvx = { $agent } runs with uvx, which isn't on your PATH. Install uv, then try again.
registry-not-started = { $agent } didn't start
registry-stopped-early = { $agent } stopped before it answered
registry-refused-start = { $agent } refused to start: { $why }
registry-no-reason = no reason given
registry-no-answer = { $agent } didn't answer in { $seconds }s
registry-not-newer = The ACP Registry lists { $agent } { $version }, which isn't newer than the { $installed } installed, so Trek left it as it is.
registry-kept = { $why }, so Trek kept { $version }.
registry-npx-cant-fetch = npx can't fetch { $package }: { $why }
registry-npx-too-long = npx was still fetching { $package } after 10 minutes
registry-npx-not-fetched = npx couldn't fetch { $package }: { $why }
registry-npx-failed = npx failed
download-not-started = Couldn't start the download
download-too-large = The download is larger than 1 GB
download-bad-checksum = The download doesn't match the registry's checksum, so it wasn't installed
download-lacks = The download has no { $file }
archive-outside = The archive has a file outside its folder ({ $name }), so it wasn't installed
archive-other-kind = Trek opens .tar.gz, .tgz, .tar and .zip downloads, and this one is compressed another way
archive-not-unpacked = Couldn't unpack the download: { $error }
## Background art

background-classic = Classic
background-paintings = Paintings
background-light = Light
background-classic-note = Dithered ridges, wherever you put them.
background-paintings-note = Public-domain landscapes in Trek's colours, across the whole chat.
background-ascii-note = Mountains drawn in text. Sidebar only: the chat stays plain.
background-light-note = Long-exposure light made of glyphs, across the whole chat.
background-dawn = Dawn
background-ramp = Ramp
background-halftone = Halftone
background-dense = Dense
background-streaks = Streaks
background-window = Window
background-switchbacks = Switchbacks

## The focus timer, a walk round the composer

focus-walk-done = Back at the trailhead: { $minutes ->
    [one] 1 minute
   *[other] { $minutes } minutes
} focused. Take a break?
focus-break-done = Break's over: ready for the next walk
focus-minutes = { $minutes ->
    [one] 1 minute
   *[other] { $minutes } minutes
}
focus-done = Done
focus-break = Break
focus-focus = Focus
focus-change-length = Change the length
focus-start = Start the walk
focus-stop = Stop and reset
focus-resume = Carry on
focus-take-break = Take a break
focus-again = Walk again
## A plugin's page that isn't showing

plugin-page-not-running = This page's plugin isn't running.
plugin-page-not-loaded = This page's plugin couldn't be loaded: { $why }
plugin-page-gone = This page's plugin isn't installed any more.
plugin-page-stopped = { $name } was stopped: { $why }
plugin-page-waiting = { $name } is waiting for you to allow what it asks for.
plugin-page-off = { $name } is off.
plugin-page-no-webview = Pages show in Microsoft Edge WebView2, which couldn't be started on this PC.
plugin-page-not-shown = This page couldn't be shown.
plugin-page-open-settings = Open Settings › Plugins
## Plugins that come, wait or stop

plugin-not-loaded = Plugin { $id } wasn't loaded: { $why }
plugin-asks = { $name } asks for permissions: allow it in Settings › Plugins
plugin-added-date = { $day } { $month } { $year }
plugin-added = Added { $date }
plugin-added-by = Added by { $agent }
plugin-added-both = Added { $date } by { $agent }
plugin-added-thread = Added { $date } by { $agent } (“{ $title }”)
plugin-new-asks = { $known ->
    [yes] { $name } was added by { $agent }
   *[no] { $name } was added
} and asks for permissions. Allow it in Settings › Plugins.
plugin-new-on = { $known ->
    [yes] { $name } was added by { $agent }
   *[no] { $name } was added
} and is on. Manage it in Settings › Plugins.
plugin-new-off = { $known ->
    [yes] { $name } was added by { $agent };
   *[no] { $name } was added;
} it's off. Turn it on in Settings › Plugins.
plugin-new-several = { $known ->
    [yes] { $count } plugins were added by { $agent }:
   *[no] { $count } plugins were added:
} { $names }. Manage them in Settings › Plugins.
plugin-too-many-files = { $name } can't be allowed: it has more than { $count } files, or one Trek can't read
plugin-no-key = { $name } can't be allowed: Trek couldn't read its key in { -credential-store }
plugin-turn-on-title = Turn on “{ $name }”?
plugin-stopped = { $name } stopped: { $why }. It's off until you turn it on in Settings › Plugins.
## A project's year of commits, drawn as a climb

trail-commits = { $count ->
    [one] { $number } commit
   *[other] { $number } commits
}
trail-own-commits = { $count ->
    [one] { $number } of your commits
   *[other] { $number } of your commits
}
trail-year = in the last year
trail-busiest = highest week { $day } · { $count }
## Clone from GitHub

clone-title = Clone from GitHub
clone-repository = owner/repo or URL
clone-wants = Type the repository as owner/repo, or paste its URL.
clone-into = Clone into
clone-login-note = Uses the GitHub CLI's login when it's installed.
clone-submit = Clone

email-which-unnamed = you name
email-which-from = from { $people }
email-which-about = about { $topics }
email-which-either = from { $people } or about { $topics }
