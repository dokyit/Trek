server-continue = Continue
tool-agent = Agent
hub-pull-blocked = A thread is working in this folder: pull once it's done.
hub-git-done = { $command } done
hub-git-failed = { $command } failed
hub-publish = Publish branch
hub-changes = Changes

## Comments on a diff

diff-comment-placeholder = Leave a comment
diff-comments-cleared = { $count ->
    [one] Cleared 1 comment
   *[other] Cleared { $count } comments
}
diff-comment = Comment
diff-comment-save = Comment
diff-lines = { $count ->
    [one] Line { $first }
   *[other] Lines { $first }-{ $last }
}
diff-lines-removed = { $count ->
    [one] Line { $first }
   *[other] Lines { $first }-{ $last }
}, removed
# These two go into the messages below them.
diff-on-lines = { $count ->
    [one] line { $first }
   *[other] lines { $first }-{ $last }
}
diff-on-lines-removed = { $count ->
    [one] line { $first }
   *[other] lines { $first }-{ $last }
}, removed
diff-comment-on = Comment on { $lines }
diff-comment-editing-on = Editing { $lines }
diff-comment-editing = Editing a comment
diff-comment-tip = Comment ({ $keys })
diff-send-tip = Send to agent ({ $keys })
diff-comments = { $count ->
    [one] 1 comment
   *[other] { $count } comments
}
diff-viewed = · { $viewed } of { $of } viewed

answer-image-missing = Image not found
answer-image-unreadable = Can't show this image here
server-yes = Yes
server-no = No

## Which computer something is on, or from

answer-on-machine = On { $machine }: { $path }
hub-source-on = On { $machine }
hub-source-image = Image { $number }

## What an agent asks

tool-question = Question

## The context card, from the ring under the composer

context-title = Context

## Archiving or deleting a thread

thread-archive-title = Archive “{ $title }”?
thread-archive-confirm = Archive
thread-delete-title = Delete “{ $title }”?
thread-delete-note = The thread and its transcript are deleted from Trek. This can't be undone.

## The files a turn changed, under its answer

changes-edited = { $count ->
    [one] Edited 1 file
   *[other] Edited { $count } files
}
changes-review = Review
changes-estimated = Counted from the agent's edits (no git checkpoints for this turn), so changes made by commands aren't in it.
changes-binary = binary
changes-renamed = { $path } · renamed from { $from }
changes-show-diff = Show the diff

## The overview: where a thread works and what it has to hand

hub-title = Overview
hub-hide = Hide overview
hub-show = Show overview
hub-source-attached = Attached
hub-source-mentioned = Mentioned
hub-source-edited = Edited
hub-source-read = Read
hub-lineage-gone = A thread no longer in Trek
hub-handed-over = Handed over
hub-where = Where
hub-open-in-file-manager = { -os.kind ->
    [mac] Open in Finder
    [windows] Open in File Explorer
   *[other] Open in File Manager
}
hub-open-more = Other ways to open
hub-run-add = Add a project action…
hub-run = Run { $action }
hub-run-more = Other actions to run
hub-run-edit = Edit actions…
hub-branch-elsewhere = in another worktree
hub-branch-default = default
hub-no-remote = No remote
hub-no-branch = Not on a branch
hub-no-remote-note = pull and push need one
hub-no-branch-note = switch to one to pull
hub-git-more = Other Git actions
hub-context = { $percent }% · { $used } of { $window }
hub-usage-resets = { $left }% left · resets { $when }
hub-agents = Sub-agents · { $count }
hub-agents-running = { $count } running
hub-agents-waiting = { $count } waiting
hub-agents-done = { $count } done
hub-agents-stopped = { $count } stopped
hub-this-thread = This thread
hub-sources = Sources
hub-source-fetched = Fetched
hub-sources-fewer = Show fewer
hub-sources-all = View all { $count }
hub-lineage = Lineage
hub-source-gone = { $path } isn't there any more
