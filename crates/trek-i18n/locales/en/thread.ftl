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
