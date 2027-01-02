## What a thread's mark says

mark-working = Working
mark-needs-you = Needs you
mark-failed = Failed
mark-unread = Unread
mark-background = Running in the background
mark-study = Study
mark-pinned = Pinned
mark-snoozed = Snoozed
mark-unsent = Not sent

## The list

sidebar-inbox = Inbox
sidebar-phone-connected = Connected
sidebar-phone-paired = Paired { $when }

## A thread's sub-agents and background work, on hover

workers-model-on = { $m } on { $agent }
workers-spoken-asks = needs you: { $asks }
workers-spoken-needs-you = needs you
workers-spoken-working = working for { $time }
workers-count = { $count ->
    [one] 1 sub-agent
   *[other] { $count } sub-agents
}
workers-need-you = { $count ->
    [one] { $who } needs you
   *[other] { $who } need you
}
workers-working = { $who } working
workers-more = { $count } more
workers-failed = { $failed } failed
workers-finished = { $finished } finished
workers-and-more = { $line } and { $more }
workers-spoken-background = In the background: { $b }
workers-one = Sub-agent
workers-under-a-minute = less than a minute
workers-minutes = { $count ->
    [one] 1 minute
   *[other] { $count } minutes
}
workers-hours = { $count ->
    [one] 1 hour
   *[other] { $count } hours
}
workers-list = { $some } and { $last }
job-more = { $count } more
job-checks = CI checks
job-dev-server = { $count ->
    [one] dev server
   *[other] { $count } dev servers
}
job-test-watcher = { $count ->
    [one] test watcher
   *[other] { $count } test watchers
}
job-tests = { $count ->
    [one] test run
   *[other] { $count } test runs
}
job-build = { $count ->
    [one] build
   *[other] { $count } builds
}
job-log = { $count ->
    [one] log
   *[other] { $count } logs
}
job-timer = { $count ->
    [one] timer
   *[other] { $count } timers
}
job-watcher = { $count ->
    [one] watcher
   *[other] { $count } watchers
}
job-command = { $count ->
    [one] 1 command
   *[other] { $count } commands
}
job-task = { $count ->
    [one] 1 task
   *[other] { $count } tasks
}
workers-open-to-answer = Open to answer
workers-label = Sub-agents and background work
workers-background = In the background
workers-runs-on = Runs on { $what }

## Searching and filtering

sidebar-search = Search
sidebar-search-projects = Search projects…
sidebar-chats-without-project = chats without a project
sidebar-only = Only { $name }
sidebar-show-every-project = Show every project
sidebar-filter = Filter threads by project
sidebar-all-projects = All projects
sidebar-no-project = No project
sidebar-filter-by = Filter by { $name }
sidebar-nothing-matches = Nothing matches “{ $q }”
sidebar-search-covers = Titles and messages are both searched.

## Its buttons

sidebar-add-project = Add project
sidebar-open-folder = Open folder…
sidebar-clone = Clone from GitHub…
sidebar-new-without-project = New thread without a project
sidebar-basecamp = Basecamp
sidebar-basecamp-tip = Basecamp (⌘⇧H)
sidebar-notes = Notes
sidebar-notes-tip = Things to jot down (⌘⇧J)
sidebar-study-tip = Learn anything with a tutor (⌘⇧U)
sidebar-bots = Bots
sidebar-bots-waiting = Bots, { $bots_waiting } need you
sidebar-bots-tip = Bots from Telegram, Manus, OpenAI and more, and Trek's own
sidebar-new-thread-tip = New thread (⌘N)
sidebar-new-here = New thread here
sidebar-keep-writing = Keep writing
sidebar-project-settings = Project settings

## A thread's row

sidebar-interrupted = Interrupted
sidebar-resume = Resume
sidebar-waiting-for-you = Waiting for you
sidebar-resuming = Resuming…
sidebar-not-resumed = Couldn't resume
sidebar-retry = Retry
sidebar-send-to-agent = Send to agent
sidebar-waiting-on-sub-agents = Waiting on its sub-agents
sidebar-waiting = Waiting
sidebar-paused = Paused
sidebar-auto-settle = Auto-settle behavior
sidebar-auto-settle-default = Follow Trek's setting
sidebar-auto-settle-never = Never settle this thread

# On hover, a line each under the row's own icon.
row-working-for = Working for { $time }
row-unsent = Message not sent
row-pull-request = Pull request
row-pull-request-number = Pull request { $number }
# After the branch's name.
row-branch-from = worktree from { $base }
row-on-computer = On { $machine }

## What a waiting thread's row says

# $what is one of the messages below it, an asks- one or the agent's own words.
waiting-for = Waiting: { $what }
waiting-approval = { $what }?
waiting-question = a question for you
waiting-plan = a plan to review
waiting-sub-agent = Sub-agent needs you
waiting-failed = Failed: { $error }
waiting-cut-short = Cut short when Trek closed
thread-finished = Finished

## What an approval would do, after waiting-for: no capital, no full stop

asks-run = run { $command }
asks-file = { $action ->
    [read] read
    [edit] edit
   *[write] write
} { $files }
asks-files-more = { $file } and { $count } more
asks-search = search { $query }
asks-fetch = fetch { $url }
asks-list = list files { $pattern }
asks-web = search the web for { $query }
asks-network = network access to { $host }
asks-tool = use { $tool }
asks-unnamed = { $action ->
    [run] run command
    [permissions] grant permissions
    [read] read
    [edit] edit
   *[write] write
}

## A pull request's failing checks

ci-failed-named = CI failed: { $check }{ $more ->
    [0] {""}
   *[other] {" "}and { $more } more
}
ci-check-failed = { $check }{ $more ->
    [0] {""}
   *[other] {" "}and { $more } more
} failed
ci-still-failing = CI still failing

## A project's menu

sidebar-only-this-project = Show only this project
sidebar-copy-path = Copy path
sidebar-archive-finished = { $count ->
    [one] Archive 1 finished thread
   *[other] Archive { $count } finished threads
}
sidebar-remove-project-ask = Remove project…
sidebar-remove-project-title = Remove “{ $name }” from Trek?
sidebar-remove-project-note = Its threads are archived (the sidebar's Archived list brings them back) and it leaves the sidebar. Files on disk and your agents' own history are not touched.
sidebar-remove-project = Remove project
sidebar-settled = Settled
sidebar-archived = Archived
sidebar-restore = Restore
sidebar-resume-all = Resume all
sidebar-leave-interrupted = Leave them as they are
sidebar-projects = Projects
sidebar-mark-all-read = Mark all read
sidebar-show-less = Show less
sidebar-show-count-more = Show { $count } more
sidebar-show-more = Show more
sidebar-project-empty = Nothing here yet
sidebar-project-empty-note = Threads that start in this project will show up here.
sidebar-finding-threads = Finding your threads…
sidebar-inbox-zero = Inbox zero
sidebar-inbox-zero-note = Running agents and anything that needs you will show up here.
sidebar-devices-tip = Phone & Machines settings
sidebar-devices = Devices
sidebar-plugin-pages = Pages

## Usage card

usage-title = Usage
# The line under the title. $name is the agent, or a model with a limit of its own; $time is
# "49m", "3h 12m" or "2d 4h". An estimate: keep the "about".
usage-runs-out = At this pace, { $name } runs out in about { $time }.
usage-lasts = At this pace, { $name } lasts until it resets.
usage-out = { $name } is out.
usage-out-until = { $name } is out. It opens again in { $time }.
usage-most-room = { $name } has the most room: { $left }% left.
# An agent and which of its accounts: "Claude Code (Work)".
usage-name-account = { $name } ({ $account })
usage-tip = Usage · { $agent }: { $limit } { $left }% left
usage-left = { $left }% left
usage-left-until = { $left }% left · { $until }
usage-show = Show in Usage
usage-picked = Done
usage-choose = Choose providers
usage-none-picked = No providers picked. Choose some with the … button above.
usage-none-yet = No plan limits to show yet. Sign in to Claude Code or Codex and they appear here.
usage-no-limits = No usage limits on this plan.
usage-resets = Resets { $resets }
usage-today-cost = Today in Trek: { $tokens } tokens with cache · ≈ { $cost }
usage-today = Today in Trek: { $tokens } tokens with cache
usage-today-none = Nothing used today.
usage-as-of-now = As of just now
usage-as-of-ago = As of { $time } ago
usage-as-of = As of { $date }
usage-limit-resets = Usage limit resets
usage-resets-available = { $n } available
usage-reset-expires = Expires { $when }
usage-use-reset = Use reset
usage-use-reset-title = Use “{ $title }”?
usage-use-reset-note = Your rate limits reset right away. The credit is spent and can't be returned.
usage-full = Up to 3 at a time — uncheck one first.
usage-up-to-three = Up to 3 at a time.
usage-picked-by-you = Picked by you
usage-picked-automatically = Picked automatically
usage-pick-automatically = Pick automatically

## Trek's updates

updater-ready = Trek { $version } is ready
updater-restart = Restart
updater-options = Options
updater-available = Trek { $version } is out
updater-get = Get it
updater-downloading = Getting Trek { $version }…
updater-whats-new-in-trek = What's new in Trek { $version }
updater-updated = Updated to { $version }
agent-updates-title = Agent updates
agent-updates-count = { $n ->
    [one] 1 agent update
   *[other] { $n } agent updates
}
updater-whats-new-in = What's new in { $version }
updater-changes = What's changed · { $count } releases
updater-compare = Compare on GitHub
updater-release = Release on GitHub
updater-whats-new = What's new
