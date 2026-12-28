## Basecamp: the range and what runs now

basecamp-week = Week
basecamp-month = Month
basecamp-all = All
basecamp-days-to = to
basecamp-day-weekday = { $weekday } { $day } { $month }
basecamp-day-year = { $day } { $month } { $year }
basecamp-none-running = Nothing running
basecamp-running-now = { $count } running now
basecamp-needs-none = Nothing needs you
basecamp-needs-count = { $count } { $count ->
    [one] needs you
   *[other] need you
}
basecamp-needs-nothing = Nothing is waiting on you.
basecamp-review = Needs review

## Counts

basecamp-count-threads = { $count ->
    [one] 1 thread
   *[other] { $count } threads
}
basecamp-count-turns = { $count ->
    [one] 1 turn
   *[other] { $count } turns
}
basecamp-count-days = { $count ->
    [one] 1 day
   *[other] { $count } days
}
basecamp-count-prompts = { $count ->
    [one] 1 prompt
   *[other] { $count } prompts
}
basecamp-count-calls = { $count ->
    [one] 1 call
   *[other] { $count } calls
}

## The range, after a figure's name

basecamp-during-today = today
basecamp-during-week = this week
basecamp-during-month = this month
basecamp-during-all = so far
basecamp-during-custom = on these days
basecamp-figure-when = { $figure } { $when }

## The range's totals, and the same figures in the tables

basecamp-turns = Turns
basecamp-tokens = Tokens
basecamp-api-cost = API cost
basecamp-failures = Failures
basecamp-agent-time = Agent time
basecamp-failed-turns = Failed turns
basecamp-tokens-tip = Input, output and cache tokens, as your agents reported them. { $note }
basecamp-tokens-partial = From { $reported } of { $threads } threads
basecamp-tokens-from-cache = { $tokens } from cache
basecamp-tokens-read-from-cache = { $tokens } read from cache
basecamp-tokens-reported = As your agents reported them
basecamp-tokens-unpriced = { $tokens } tokens unpriced
basecamp-tokens-threads = { $reported } of { $threads } threads
basecamp-failure-rate = { $percent }% of turns
basecamp-failure-rate-under = Under 0.1% of turns

## The chart

basecamp-over-time = Over time
basecamp-others = Others
basecamp-per = { $metric } per { $step }
basecamp-step-hour = hour
basecamp-step-day = day
basecamp-step-week = week
basecamp-step-weeks = { $count } weeks
basecamp-week-of = Week of { $date }
basecamp-weekday-date = { $weekday }, { $date }
basecamp-month-year = { $month } { $year }
basecamp-hour = { $hour ->
    [0] 12 AM
    [1] 1 AM
    [2] 2 AM
    [3] 3 AM
    [4] 4 AM
    [5] 5 AM
    [6] 6 AM
    [7] 7 AM
    [8] 8 AM
    [9] 9 AM
    [10] 10 AM
    [11] 11 AM
    [12] 12 PM
    [13] 1 PM
    [14] 2 PM
    [15] 3 PM
    [16] 4 PM
    [17] 5 PM
    [18] 6 PM
    [19] 7 PM
    [20] 8 PM
    [21] 9 PM
    [22] 10 PM
   *[other] 11 PM
}
basecamp-noon = Noon

## The other machines

basecamp-machine-running = { $count } running
basecamp-machine-tip = Its numbers stay on that machine: open its Basecamp there

## The longest and costliest threads

basecamp-top-time = Longest running threads
basecamp-top-cost = Most expensive threads

## How the work went

basecamp-work = How the work went
basecamp-finished = Finished
basecamp-failed = Failed
basecamp-stopped = Stopped
basecamp-finished-turns = Finished turns
basecamp-stopped-turns = Stopped turns
basecamp-average-turn = Average turn
basecamp-longest-turn = Longest turn
basecamp-longest-turn-tip = Opens its thread
basecamp-files = Files changed
basecamp-lines = Lines changed
basecamp-files-tip = Files the agents' edits touched in Trek's threads, and the lines they added and removed
basecamp-prs-merged = { $count } merged
basecamp-prs-opened = Pull requests opened
basecamp-prs-tip = Opened from Trek's pull request cards, and how many of them merged
basecamp-tool-calls = Tool calls
basecamp-tool-calls-short = { $calls } · { $failed } failed · { $denied } denied
basecamp-tool-commands = Commands
basecamp-tool-edits = Edits
basecamp-tool-reads = Reads
basecamp-tool-searches = Searches
basecamp-tool-web = Web
basecamp-tool-other = Other tools

## The user and the agents

basecamp-together = You and your agents
basecamp-waited = Waited on you
basecamp-waited-median = median of { $count ->
    [one] 1 ask
   *[other] { $count } asks
}
basecamp-waited-tip = From an agent asking (an approval, a question, a plan, a secret) to your answer
basecamp-waited-average = Average wait
basecamp-longest = longest { $time }
basecamp-approvals-note = { $allowed } allowed · { $denied } denied
basecamp-streak = Streak
basecamp-streak-title = Your current streak
basecamp-streak-tip = Days in a row with a prompt or a turn
basecamp-active-days = Active days
basecamp-heat = When you work

## Plans and the cache

basecamp-plans = Plans and limits
basecamp-plan-used = { $percent }% used
basecamp-plan-used-resets = { $percent }% used · resets { $when }
basecamp-plans-none = No signed-in plan has reported its limits yet (Claude Code and Codex do once they've run).
basecamp-cache = Read from cache
basecamp-cache-reads = Cache reads
basecamp-cache-tip = Cache reads are billed at a fraction of fresh input: a high share is cheap work

## The threads behind a figure

basecamp-finding = Finding the threads…
basecamp-no-threads = No threads.
basecamp-no-reason = No reason was recorded

## Nothing to show

basecamp-not-read = Couldn't read your history: { $why }
basecamp-empty-today = No activity today.
basecamp-empty-week = No activity this week.
basecamp-empty-month = No activity this month.
basecamp-empty-all = No activity yet.
basecamp-empty-custom = No activity on these days.

## What a thread waits for

basecamp-waiting-approval = Approval
basecamp-waiting-secret = Secret
basecamp-paused-offline = Offline · retrying when the connection is back
basecamp-paused-until = Paused until { $time }
basecamp-paused-reset = Limit reset, ready to resume
basecamp-paused = Paused at its limit
