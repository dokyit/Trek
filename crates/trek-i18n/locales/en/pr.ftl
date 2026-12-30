pr-commits = { $count ->
    [one] 1 commit
   *[other] { $count } commits
}
pr-conflicts-with = { $count ->
    [0] Conflicts
    [one] 1 conflict
   *[other] { $count } conflicts
} with { $base }

share-not-saved = Couldn't save it: { $why }

## Where a pull request, a workflow run or a release stands

pr-creating = Creating
pr-open = Open
pr-checking = Checking
pr-ready = Ready to merge
pr-merging = Merging
pr-merged = Merged
pr-closed = Closed
pr-releasing = Releasing
pr-published = Published
pr-passed = Passed
pr-failed = Failed
pr-cancelled = Cancelled
pr-starting = Starting
pr-publishing = Publishing
pr-building = Building { $number } of { $count }
# These two count jobs.
pr-jobs-passed-of = { $passed } of { $count } passed
pr-jobs-failed-count = { $count } failed
pr-conflicts = { $count ->
    [0] Conflicts
    [one] 1 conflict
   *[other] { $count } conflicts
}
pr-resolving = Resolving
# The conflicts, on a small pill, as pr-checks-cancelled-mark says of the checks.
pr-resolved = Resolved
pr-checks-failing = { $count ->
    [one] 1 check failing
   *[other] { $count } checks failing
}
# Beside a pull request's number: how many of its checks aren't over yet.
pr-checks-left = { $count } left
pr-checks-cancelled = Checks cancelled
pr-checks-cancelled-mark = Cancelled

## The card's head: what it stands for, and what's in it

pr-pull-request = Pull request
pr-release = Release
pr-workflow = Workflow
pr-dry-run = Dry run
pr-dry-run-of = Dry run of v{ $version }
pr-jobs = { $count ->
    [one] 1 job
   *[other] { $count } jobs
}
pr-event-push = Push
pr-event-manual = Manual
pr-event-scheduled = Scheduled
pr-open-on-github = Open on GitHub
pr-job-failed-mark = { $job } · failed
pr-job-skipped-mark = { $job } · skipped
pr-job-publish = Publish

## The card while its checks run

pr-checks-passed-of = { $passed } of { $count } passed
pr-checks-running-count = { $count } running
pr-checks-waiting-count = { $count } waiting
pr-checks-skipped-count = { $count } skipped
# $checks is a list of names, some with how many of their parts: "Test (macOS) 3, Live 3, iPhone app".
pr-still-running = Still running: { $checks }
pr-still-waiting = Waiting to start: { $checks }
pr-still-running-and-waiting = Still running: { $checks } · { $count } waiting
pr-check-skipped = Skipped

## The card's foot: how it went, and what to do next

pr-conflicts-resolved = Conflicts resolved
pr-conflicts-why = The same lines changed on { $base }
# The conflicting files that don't fit.
pr-files-more = +{ $count } more
pr-resolve = Resolve conflicts
pr-merge = Merge
pr-no-conflicts = No conflicts
pr-no-conflicts-passed = No conflicts · { $checks } passed
# After the branch's name. $ago is `time-when-now` or `time-ago`, here and below.
pr-branch-deleted = was deleted · { $ago }
pr-landed = { $count ->
    [one] 1 commit
   *[other] { $count } commits
} landed · { $ago }
pr-merged-into = Merged into { $base }
pr-closed-unmerged = Closed unmerged
pr-not-opened = Couldn't open the pull request
pr-not-created = Couldn't create the pull request
pr-lost-pull-request = Lost track of this pull request
pr-lost-run = Lost track of this run
pr-lost-release = Lost track of this release
# Shown with `: ` and why after it: what `gh` said, one of the two below or a `pr-gh` one.
pr-merge-failed = Merge failed
pr-merge-refused = couldn't merge
pr-merge-unsure = Trek couldn't ask GitHub where it stands. Try again in a minute.
pr-checks-failing-of = { $failing } of { $count } checks failing
pr-checks-cancelled-count = { $count ->
    [one] 1 check was cancelled
   *[other] { $count } checks were cancelled
}
pr-checks-passed = { $count ->
    [0] None passed
   *[other] { $count } passed
}
pr-all-checks-passed = All checks passed
pr-published-to = Published to { $channel }
pr-downloads-up = The downloads are up · { $ago }
pr-downloads-up-for = { $platforms } downloads are up · { $ago }
pr-release-notes = Release notes
pr-open-run = Open run
pr-rerun = Re-run
pr-run-again = Run again
# $why is what `gh` said, or `pr-gh-unavailable`.
pr-rerun-failed = Couldn't re-run: { $why }
pr-view-log = View log
pr-run-not-started = Couldn't start the workflow
pr-release-failed = Release failed
pr-something-failed = Something failed
pr-job-failed = { $job } failed
pr-jobs-failed = { $count } jobs failed
pr-other-jobs-passed = The other jobs passed
pr-no-job-passed = No job passed
pr-jobs-passed = { $passed } of { $count } jobs passed
pr-gh-signed-out = The GitHub CLI isn't signed in. Run gh auth login in a terminal.
pr-gh-missing = The GitHub CLI isn't installed (cli.github.com).
pr-gh-unavailable = gh isn't available

## A thread's worktree, and what goes with it

worktree-folder-gone = { $branch }: its folder is gone
worktree-off = { $branch }, in a worktree off { $base }
worktree-already-gone = Its worktree folder is already gone.
worktree-loses-changes = { $count ->
    [one] 1 uncommitted change
   *[other] { $count } uncommitted changes
} in the worktree would be lost.
worktree-branch-goes = { $branch } has nothing { $base } doesn't, so it goes too.
worktree-branch-stays = { $branch } keeps its { $count ->
    [one] 1 commit
   *[other] { $count } commits
} that { $base } doesn't have.
worktree-branch-has = { $branch } has { $count ->
    [one] 1 commit
   *[other] { $count } commits
} that { $base } doesn't have.
# $title is another thread's, $more how many others work there besides it.
worktree-stays = Its worktree stays: “{ $title }”{ $more ->
    [0] { "" }
   *[other] { " " }and { $more } more
} works in it too.
worktree-moves-too = “{ $title }”{ $more ->
    [0] { "" }
   *[other] { " " }and { $more } more
} works in it too, and moves to the project folder as well.
worktree-archive-note = Its worktree can go with it, or stay for later.
worktree-archive-keep = Archive, keep worktree
worktree-archive-remove = Archive and remove it
worktree-delete-note = The thread and its transcript are deleted from Trek, and its worktree with them. This can't be undone.
worktree-removes = Removes { $path }. The thread runs in the project folder afterwards.
worktree-remove-keep-branch = Remove, keep branch
worktree-remove-with-branch = Remove with branch
worktree-remove = Remove worktree
worktree-remove-title = Remove this thread's worktree?

## Bringing over what another worktree app left

worktree-app-counts = { $projects ->
    [one] 1 project
   *[other] { $projects } projects
}, { $worktrees ->
    [one] 1 worktree
   *[other] { $worktrees } worktrees
}, { $sessions ->
    [one] 1 agent session
   *[other] { $sessions } agent sessions
}
worktree-app-sessions = { $count ->
    [0] new thread
    [one] 1 session
   *[other] { $count } sessions
}
worktree-app-note = Each worktree stays where it is, on its branch. Trek only reads { $app }'s folders, and { $app } goes on working as before. Trek never removes them.
worktree-app-moving = { $count ->
    [one] 1 thread already in Trek moves under its project.
   *[other] { $count } threads already in Trek move under their projects.
}
worktree-app-left-out = Not coming: { $list }.
# The next five go into `worktree-app-left-out`, as its $list.
worktree-app-archived = { $count ->
    [one] 1 archived workspace
   *[other] { $count } archived workspaces
}
worktree-app-cloud = { $count ->
    [one] 1 cloud workspace
   *[other] { $count } cloud workspaces
}
worktree-app-no-repo = { $count ->
    [one] 1 worktree
   *[other] { $count } worktrees
} whose repository is gone
worktree-app-detached = { $count ->
    [one] 1 worktree
   *[other] { $count } worktrees
} not on a branch
worktree-app-other-agents = { $count ->
    [one] 1 session from an agent
   *[other] { $count } sessions from agents
} Trek can't import
worktree-app-title = Bring over from { $app }?
worktree-app-bring = Bring over
## Sharing a thread: a link, a file, another app or computer

share-title = Share “{ $title }”
share-note = A read-only copy of this thread. The thread itself stays on your { -os.kind ->
    [mac] Mac
    [windows] PC
   *[other] computer
}.
share-tab-link = Link
share-tab-export = Export
share-tab-send = Send to
share-tools = Include tool calls and diffs
share-thinking = Include thinking
share-hide = Hide file paths and secrets
share-hide-note = Your home folder shows as ~, files outside the project by name only, and keys and tokens are taken out.
share-anyone = Anyone with the link can view
share-anyone-on = A secret GitHub gist: not listed anywhere, but anyone who has the link can open it.
share-anyone-off = Off: no link is made.
share-link-creating = Creating link…
share-link-updating = Updating link…
share-link-deleting = Deleting link…
share-link-copied = Copied the link
share-markdown = Markdown (.md)
share-markdown-note = Text with its formatting, for notes and repositories.
share-html = HTML page
share-html-note = One file that opens in any browser, light or dark.
share-json = Transcript (JSON)
share-json-note = Every item as Trek stores it, for scripts and tools.
share-saved = Saved { $file }
share-phone-note = A notification on your phone that opens the thread in Trek there.
share-phone-off = Turn on phone notifications in Settings › { settings-page-mobile } first.
share-machine-note = A new thread on { $name } that starts from this conversation.
share-machine-off = { $name } can't be reached right now.
share-more = More…
share-more-note = { -os.kind ->
    [windows] Nearby Sharing, Outlook, Teams and the other apps in Windows' share window.
   *[other] AirDrop, Messages, Mail, Notes and the rest of the share menu.
}
share-windows-failed = Windows' share window couldn't open
## What went wrong with a thread's link

share-gh-signed-out = GitHub CLI isn't signed in. Run `gh auth login` in a terminal, then try again.
share-gh-no-scope = Your GitHub CLI login can't make gists. Run `gh auth refresh -s gist`, then try again.
share-gist-gone = GitHub doesn't have that gist any more.
share-gh-failed = GitHub CLI couldn't do it.
share-gh-said = GitHub CLI said: { $line }
share-gh-missing = GitHub CLI (gh) isn't installed. Install it from cli.github.com, then run `gh auth login`.
share-gh-not-run = Couldn't run GitHub CLI: { $why }
share-gh-not-given = Couldn't hand the thread to GitHub CLI: { $why }
share-gh-not-finished = GitHub CLI didn't finish: { $why }
share-gh-no-link = GitHub CLI made no link.
share-link-create = Create link
share-link-delete = Delete link
share-save = Save…
