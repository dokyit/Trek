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
## Adding an agent

add-agent-search = Search the ACP Registry
add-agent-name-example = e.g. My agent
add-agent-program-example = e.g. my-agent or /usr/local/bin/my-agent
add-agent-id-made = Made from the name
add-agent-registry-refresh = Check the registry again
add-agent-registry-reading = Reading the ACP Registry…
add-agent-registry-unread = The ACP Registry hasn't been read yet.
add-agent-registry-none = No agent in the registry matches “{ $query }”.
add-agent-built-in = Built in
add-agent-added = Added
add-agent-unavailable = Not for { -this-computer }
add-agent-website = Open its website
add-agent-argument-example = e.g. --acp
add-agent-variable-example = NAME
add-agent-variable-secret = Secret: kept in { -credential-store }
add-agent-variable-make-secret = Keep it in { -credential-store } instead of settings
add-agent-id-note = Threads and settings know the agent by it. Lowercase letters, digits, dots, dashes and underscores.
add-agent-environment-note = A locked value is kept in { -credential-store }, never in settings.toml.
add-agent-program = Program
add-agent-program-note = Its name on your PATH, or its full path. Trek talks to it over the Agent Client Protocol, on stdin and stdout; it keeps its own login.
add-agent-arguments = Arguments
add-agent-add-argument = Add argument
add-agent-environment = Environment
add-agent-add-variable = Add variable
add-agent-done = Added { $name }
add-agent-failed = { $name } wasn't added. { $why }
add-agent-api-key = Paying per token instead? Add an API key
add-agent-add = Add agent
add-agent-title = Add an agent
add-agent-note = Any agent that speaks the Agent Client Protocol runs in Trek like the built-in ones, signed in with its own account.
add-agent-tab-command = Your own command
add-agent-source-runs = ACP Registry · runs with { $kind }
background-use-unfold = Show the picture
background-use-watching = Watching { $app }…
# After `sidebar-waiting`, as a part of its own.
background-use-you-use = you're using { $app }
# Before the app and its window, as a part of its own: "Safari · Docs".
background-use-working-in = Working in
background-use-next = Show the next thread using the computer
background-use-fold = Fold to a pill
background-use-stop-tip = Stop it using the computer. The thread carries on.
background-use-threads = { $thread } · { $count } threads
background-use-open = Open the thread in Trek
## Links and files opened from elsewhere

link-names-nothing = That trek:// link doesn't name anything Trek can open.
link-not-whole-path = That link names { $path }, not a full path, so Trek can't tell which file it means.
link-folder-title = Open a folder from another application?
link-folder-note =
    { $path }

    This isn't in one of your projects. Adding it lets Trek read the folder with git and open files and links there without asking again. It may start a language server. Only add folders you trust.
link-file-title = Open a file from a link?
link-file-note =
    { $path }

    This isn't in one of your projects. Opening it reads the folder with git and may start a language server there. Only open files from folders you trust.
link-folder-gone = There's no folder at { $path } any more.
link-file-gone = There's no file at { $path } any more.
## Send feedback

feedback-bug-placeholder = What happened, and what did you expect?
feedback-idea-placeholder = What would you like Trek to do?
feedback-other-placeholder = What's on your mind?
feedback-email = Email, if you'd like a reply (optional)
feedback-empty = Write what happened first.
feedback-email-wrong = That email address doesn't look right.
feedback-stopped = it stopped
feedback-copied = Report copied
feedback-sends-message = Sends { $email ->
    [yes] your message and email
   *[no] your message
}, and nothing else.
feedback-sends-reading = Sends { $email ->
    [yes] your message and email
   *[no] your message
} and diagnostics (reading the log…).
feedback-sends-all = Sends { $email ->
    [yes] your message and email
   *[no] your message
}, Trek { $version } on { $os } ({ $arch }), { $errors ->
    [0] no recent errors
    [one] 1 recent error
   *[other] { $errors } recent errors
} and the last { $lines } lines of its log.
feedback-went = It went to Trek's developer.
feedback-went-reply = It went to Trek's developer, who may write back to the email you gave.
feedback-thanks = Thanks, it's sent
feedback-goes-to = Goes to Trek's developer through PostHog ({ $host }).
feedback-title = Send feedback
feedback-note = A bug, an idea, or anything else about Trek.
feedback-bug = Bug
feedback-idea = Idea
feedback-other = Other
feedback-diagnostics = Include diagnostics
feedback-diagnostics-note = The version, OS and architecture, recent errors and the end of Trek's log, with paths, emails and keys taken out.
feedback-github = Report a bug on GitHub
feedback-copy = Copy report
## The window

zoom-shown = Zoom { $zoom }
zoom-fits = Zoom { $zoom } · { $here } fits this window
## The system around Trek

keep-awake-reason = Agents are working in Trek
app-needs-you = { $count ->
    [one] 1 thread needs you
   *[other] { $count } threads need you
}
## The tray icon's menu

tray-idle = No agents running
tray-working = { $count ->
    [one] 1 agent
   *[other] { $count } agents
} working
tray-show-background = Show Background Use
tray-hide-background = Hide Background Use
tray-open = Open Trek
## Release notes

release-installed = · Installed
## Opening Trek while it's already open and can't answer

launch-refused = { $process ->
    [none] Trek is already running with this data folder,
   *[other] Trek is already running with this data folder (process { $process }),
} but { $why }.
launch-unanswered = { $process ->
    [none] Trek is already running with this data folder ({ $folder }),
   *[other] Trek is already running with this data folder ({ $folder }) (process { $process }),
} but it isn't answering: { $why }.
launch-not-listening = it hasn't said where it listens
launch-quitting = Trek is quitting
launch-close-it = Close it (from Task Manager if need be: it's “Trek”, under Background processes while it has no window, and trek.exe on the Details tab) and open Trek again.
launch-no-window = { -os.kind ->
    [windows] Trek couldn’t open its window: neither this PC’s graphics card nor Windows’ own software drawing gave it what it needs.
   *[other] Trek couldn’t open its window.
}
launch-no-window-do = { -os.kind ->
    [windows] Close other apps or restart the PC, update the graphics driver, then open Trek again.
   *[other] Update this computer’s graphics driver, then open Trek again.
}
## Deleting all of Trek's data

wipe-title = Delete all Trek data?
wipe-intro = Trek deletes everything it keeps for you on { -this-computer }, then quits. The next time you open it, it starts as new. This can't be undone.
wipe-intro-running = { $count ->
    [one] The thread that's running is stopped first.
   *[other] The { $count } threads that are running are stopped first.
}
wipe-goes = Deleted
wipe-stays = Kept
wipe-type = Type { $word } to confirm
wipe-confirm = Delete and quit
wipe-phone-schedule = The iPhone updater's schedule ({ $label })
wipe-update-task = The task that updates Trek while it's closed (Task Scheduler › { $name })
wipe-logs-browser = Logs, and the Browser's cookies, site data and extensions
wipe-logs = Logs, freeze and crash notes
wipe-caches = Caches: videos' frames, pictures' previews, web pages
wipe-site-data = The Browser's site data and extensions
wipe-cookies = The Browser's cookies
wipe-windows = Where Trek's windows were
wipe-preferences = The system's preferences file for Trek
wipe-phone-folder = The iPhone updater's folder: its copy of the script, and what it last installed
wipe-phone-agent = The iPhone updater's schedule
wipe-phone-log = The iPhone updater's log
wipe-secrets = API keys and tokens Trek saved in { -credential-store }
wipe-paired = Paired phones and machines: a phone connected now is told it's unpaired; any other is turned away when it next connects
wipe-keep-projects = Your projects and every file in them
wipe-keep-agents = Claude Code's, Codex's and the other agents' own history and sign-ins
wipe-keep-trek = Trek itself
wipe-keep-worktrees = Worktrees Trek made for threads: your work, on their trek/… branches. Remove one in the Git tool, or with git worktree remove
wipe-keep-accounts = Second sign-ins to Claude Code or Codex added in Trek: the agents' own logins and history
wipe-keep-skills = Skills of yours switched off in Trek
wipe-keep-chats = Folders of threads without a project, with what the agents made in them
wipe-keep-study = Your study folder
wipe-keep-setup = The agents' own setup, for this profile
wipe-keep-secrets = Its keys stay: this profile's data folder is elsewhere, and it shares the secret store with Trek's usual one.
wipe-refused = { $path }: not deleted, as { $why }
wipe-left-title = Some of Trek's data is still there
wipe-left-note = Everything else is deleted. These were in use or not Trek's to delete; Trek tries them again as it quits, and you can delete what's left yourself:
wipe-left-secrets = { $count } keys another build of Trek saved in { -credential-store }, which this one may not delete: remove them there (search for dev.trek.Trek)
wipe-quit = Quit Trek
wipe-launchctl-failed = launchctl didn't run: { $why }
wipe-launchd-kept = launchd still has it: { $why }
## Why feedback or usage totals didn't go. The ones without a capital go in "Couldn't send it (…)"

feedback-no-key = This build of Trek has nowhere to send reports yet. Copy the report and email it, or report it on GitHub.
feedback-test-profile = This is a test profile, so nothing is sent. Copy the report instead.
feedback-not-sent = Couldn't send it ({ $why }). Try again, or copy the report.
posthog-answered = PostHog answered { $status }
posthog-refused = PostHog turned it down ({ $status })
posthog-late = it timed out
posthog-offline = no connection
## What was changed outside Trek: the line in the sidebar

seal-locked = Trek couldn't check your bots and phones, as { -credential-store } is locked: they wait for you.
seal-changed = Trek's own record of what you allow was changed outside Trek: your bots and phones wait for you.
seal-elsewhere = These bots and phones weren't set up in this Trek: they wait for you.
seal-put-back = { $names } { $count ->
    [one] was missing from Trek's files, and Trek put it back.
   *[other] were missing from Trek's files, and Trek put them back.
}
seal-phone-added = A phone, “{ $phone }”, was added outside Trek: it can't connect until you say it's yours.
seal-something = Something was changed outside Trek: it isn't used until you've looked.
seal-review = Review

## What was changed outside Trek: the sheet asking whose each thing is

seal-title = Are these yours?
seal-intro-locked = Trek keeps its record of them in { -credential-store }, which it can't read just now. Unlock it, or say here which are yours. Nothing is deleted meanwhile.
seal-intro-elsewhere = They came with this data folder. Keep the ones you know: the others can't do anything until you do.
seal-intro-changed = Trek can't tell which of them you set up, as its record was changed or removed by something else. After moving to a new computer this is normal. Keep the ones you know: the others can't do anything until you do.
seal-intro-program = Another program changed Trek's files, so Trek went by what you last set in it. If that was you, keep the change.
# Of a phone, a computer, a bot or a group chat.
seal-mine = It's mine
seal-all-mine = They're all mine
seal-bot-on = A bot on { $platform }.
seal-bot-changes = Changes to { $bot }
seal-bot-meanwhile = Until you choose, it runs as you left it.
seal-use = Use them
seal-undo = Undo them
seal-group = The group chat “{ $group }”
seal-group-bots = { $count ->
    [one] { $count } bot.
   *[other] { $count } bots.
}
seal-permissions = Your permission settings
seal-threads = { $count ->
    [one] 1 thread that runs commands without asking
   *[other] { $count } threads that run commands without asking
}
seal-thread = “{ $thread }”
# $more is how many threads $names leaves out.
seal-threads-named = { $names }{ $more ->
    [0] { "" }
   *[other] { " " }and { $more } more
}. They ask first meanwhile.
seal-threads-let = Let them
seal-threads-ask = Ask first
seal-back = Missing from Trek's files, and put back as you left it.
seal-waiting = Waiting…

## What was changed outside Trek: what a bot may do, a line each

seal-bot-asks = It asks before edits and commands
seal-bot-edits = It edits files without asking
seal-bot-runs = It runs commands without asking
seal-bot-uses = It uses { $connection }
seal-bot-uses-phone = It uses your whole iPhone without asking, its texts too
# $kind is a service: "gmail".
seal-bot-uses-every = It uses every { $kind } account
seal-bot-uses-accounts = It uses { $connection }: { $accounts }
seal-bot-rule = A rule of its own: { $rule }
seal-bot-agent = It runs on { $agent }
seal-bot-folder = It works in { $folder }
seal-bot-schedule = On its schedule it's asked: “{ $ask }”
seal-bot-most = It starts by itself at most { $count ->
    [one] 1 time
   *[other] { $count } times
} a day
seal-bot-person = { $person } may write to it
seal-bot-person-approves = { $person } may write to it and approve from there
seal-bot-muse = Muse may use Trek
seal-bot-on-error = When an error in { $project } has happened more than { $over } times, it's asked: “{ $ask }”
seal-bot-on-errors = When an error happens too often, it's asked: “{ $ask }”
# $which is one of the `email-which-` or `bot-event-which-` messages.
seal-bot-on-email = When an email { $which } comes to { $inbox }, it's asked: “{ $ask }”
seal-bot-on-any-email = When an email { $which } comes in, it's asked: “{ $ask }”
seal-bot-on-deadline = When something is due, it's asked: “{ $ask }”
seal-bot-on-clash = When two things are at the same time, it's asked: “{ $ask }”

## What was changed outside Trek: how a bot differs from the one Trek knows

# $what is one of the lines above.
seal-bot-no-longer = No longer: { $what }
seal-bot-instructions = Its instructions are different
seal-bot-called = It's called { $name }
seal-bot-other = Other settings of it are different

## What was changed outside Trek: the permission settings

seal-full-access = Full access in the composer: { $on ->
    [yes] on
   *[no] off
}
seal-phone-rules = The phone may write rules: { $on ->
    [yes] on
   *[no] off
}
seal-phone-sessions = The phone may allow for a whole session: { $on ->
    [yes] on
   *[no] off
}
seal-other-threads = The other threads agents can list, read and message: { $to ->
    [off] none
    [project] those of the same project
   *[all] those of all projects
}
seal-new-threads = New threads start at { $level }
seal-new-threads-in = New threads in { $project } start at { $level }
seal-chats-go-on = Chats cut off by a quit go on by themselves, with “{ $message }”
seal-chats-wait = Chats cut off by a quit wait for you
seal-rule-removed = { $rule }: removed
seal-rules-order = The order of your permission rules

## Why the Trek already open didn't take a launch: after "but"

launch-said-no = the running Trek said no: { $why }
launch-late = the running Trek didn't answer in time
launch-hung-up = it closed the connection without answering
launch-not-json = it answered something that isn't JSON
launch-unexpected = it answered something unexpected
background-use-hide = Put away (bring it back from the { -tray-icon })
wipe-data = { -os.kind ->
    [mac] Threads and their transcripts, settings, notes, pictures, uploads from phones, pairings, the Browser's saved passwords, passkeys and kept tabs, plugins and themes, and what Trek downloaded (its Node.js, agents, the browser's extensions)
    [linux] Threads and their transcripts, settings, notes, pictures, uploads from phones, pairings, the Browser's saved passwords, kept tabs, cookies and site data, plugins and themes, and what Trek downloaded (its Node.js, agents, the browser's extensions)
   *[other] Threads and their transcripts, settings, notes, pictures, uploads from phones, pairings, the Browser's kept tabs, plugins and themes, and what Trek downloaded (its Node.js, agents, the browser's extensions)
}
wipe-downloads = Downloads kept on this computer only (the video tools, the speech model)
