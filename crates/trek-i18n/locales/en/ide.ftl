git-branch-create = Create

ide-chat-queued = Queued

## The tools panel

tool-terminal-note = A shell in the project's folder
tool-browser-note = Preview the app or any page
tool-simulator-note = Run and drive an iOS simulator
tool-android-note = Run and drive an Android emulator or phone
tool-phone-note = Your real iPhone, live, for you and agents
tool-explorer-note = Browse the project's files
tool-side-chat-note = Ask on the side, off the thread
tool-git-note = Changes, commits and branches
tool-plugin-note = A plugin's panel
tool-design = Design thread
tool-design-note = What was asked on this board, and what came of it
tool-team = Team
tool-team-note = Everyone on this job
# The agents working on one job, and how each stands.
team-none = Nobody else works on this.
team-stop = Stop all
team-needs-you = Needs you
team-paused = Paused
team-failed = Failed
team-stopped = Stopped
team-finished = Finished
# Those that are done, on one line that opens.
team-folded = { $count } finished
# How much of a job is done: steps of its agents' to-do lists, or agents.
team-steps = { $done } of { $all } steps
team-done = { $done } of { $all } done
# Beside what one of them asks the user: opens it where it's answered.
team-answer = Answer
# Two agents said they're changing the same files. $who: the other, or others, by title.
team-shared = { $files }, also changed by { $who }
# What the job has used, where no price is known: "1.2M tokens".
team-used = { $tokens } tokens
# The same, where others worked on the job on other computers, whose part isn't known here:
# "$1.24 at API prices on this computer".
team-used-here = { $used } on this computer
# What the agents told each other, newest first.
team-board = Board
# After an agent's name, above its question: to everyone, or to one of them.
team-asks = asks
team-asks-one = asks { $who }
team-tells-one = to { $who }
# Above what one agent asked another ($who, by title) who is at work no more, so that nobody
# answers: how that one's work ended.
team-over-finished = { $who } has finished
team-over-stopped = { $who } was stopped
team-over-failed = { $who } has failed
tools-open = Open a tool
tools-all-tabs = All tabs
tools-to-side = Back to the side
tools-fill-window = Fill the window
tools-hide = Hide panel (⌘J)

## A link clicked in a terminal, the first time

terminal-links-title = Open terminal links in…
terminal-links-note = Trek remembers your choice. You can change it in Settings › General › Terminal.

## A worktree's branch, drawn beside its base

branch-ready = Ready to merge
branch-working = Working…
branch-blocked = Not ready to merge into { $base }
branch-merged = Merged into { $base }

## The Git tool

git-failure-more = { $line } Click for what git said.
git-answer = What git said
git-branch-name = Branch name
git-branch-new = New branch
git-branch-name-first = Give the branch a name first
git-branch-made = On a new branch, { $name }
git-branch-failed = Couldn't make the branch
git-pr-leaves-out = { $count ->
    [one] 1 change is
   *[other] { $count } changes are
} not committed, so not in the pull request.
git-push-no-remote = No remote yet. Add one with git remote add origin <url> to push.
git-push-no-branch = Not on a branch: switch to one to push.
git-message = Commit message
git-diff-cut = Showing the first { $shown } of { $total } lines.
git-diff-failed = Couldn't read the diff: { $error }
git-gone = not a git repository any more
git-pr-done = Pull request done
git-pr-failed = Pull request failed
git-revert-done = Revert done
git-revert-failed = Revert failed
git-init-done = Initialize done
git-init-failed = Initialize failed
git-message-first = Write a commit message first
git-message-failed = Couldn't write a message: { $error }
git-revert-added = The thread added it; reverting deletes it. This can't be undone.
git-revert-deleted = The thread deleted it; reverting brings back the version on { $base }. This can't be undone.
git-revert-changed = Its changes since { $base } are undone, committed ones included. This can't be undone.
git-revert-title = Revert { $path }?
git-revert = Revert
git-detached-head = Detached HEAD
git-base-ahead = { $base } has { $count ->
    [one] 1 commit
   *[other] { $count } commits
} this branch doesn't
git-refresh = Refresh
git-viewed = Viewed
git-mark-viewed = Mark viewed ({ $keys })
git-revert-tip = Revert to the base version
git-all-viewed = { $count ->
    [one] All 1 file viewed.
   *[other] All { $count } files viewed.
}
git-pick-file = Select a file to view its diff.
git-turn-title = Changes in this turn
git-turn-close = Working tree
git-turn-files = { $count ->
    [one] 1 file changed
   *[other] { $count } files changed
}
git-turn-none = This turn changed no files.
# Shown while a file's diff comes from the computer the thread runs on.
git-turn-reading = Reading it from { $name }…
git-turn-cut = The rest is too long to show here. It's on { $name }.
git-worktree-gone = The folder for { $branch } is gone. Bring it back from its branch, or move the thread to the project folder.
git-worktree-making = Making the worktree for { $branch }…
git-uncommitted = { $count } uncommitted
git-message-write = Write a message from the changes
git-commit-all = Commit all
git-pr-create = Create pull request
git-merge-into = Merge into { $base }
git-merging = Merging into { $base }…
git-pr-creating = Creating pull request…
git-generating = Generate…
git-reverting = Revert…
git-worktree-remove = Remove worktree…
git-no-changes = No changes
git-no-changes-base = No changes yet against the base branch.
git-elsewhere = This thread's files are on { $name }. To see what a turn changed, press Review under its answer.
git-no-project = Open a project to see its changes.
git-no-repository = This folder isn't a Git repository.
git-init = Initialize repository
git-clean = No changes. The working tree is clean.

## What stands in the way of a git action

git-missing = Trek needs Git. { -os.kind ->
    [windows] Install Git for Windows (https://git-scm.com/download/win) or `winget install Git.Git`, then restart Trek.
    [mac] Install the Xcode command line tools (`xcode-select --install`) or `brew install git`, then restart Trek.
   *[other] Install it with your package manager, then restart Trek.
}
git-hook-refused = A hook turned it down.
git-gh-signed-out = The GitHub CLI isn't signed in. Run gh auth login in a terminal, then try again.
git-login-refused = The remote turned your login down. Sign in with a credential helper or an SSH key, then try again.
git-no-remote = This project has no remote to push to. Add one with git remote add origin <url>.
git-no-origin = This repository has no origin remote to push to.
git-remote-ahead = The remote has commits you don't have. Pull first, then push again.
git-diverged = Your branch and its upstream have both moved, so pulling needs a merge. Ask the agent to merge, or do it in a terminal.
git-not-tracking = This branch isn't tracking a remote branch yet. Push it first.
git-conflicts-first = There are merge conflicts. Resolve them first.
git-no-identity = Git doesn't know who you are. Set user.name and user.email, then commit again.
git-detached = The folder isn't on a branch (detached HEAD). Switch to a branch first.
git-locked = Another git command is running in this folder. Try again in a moment.
git-nothing-to-commit = There's nothing to commit.
git-message-needed = Write a commit message first.
git-base-gone = The base branch { $base } is gone, so there's nothing to compare with.
git-pr-needs-gh = Pull requests need the GitHub CLI (cli.github.com). Install it, then try again.
git-pr-needs-origin = Pull requests need a GitHub remote named origin.
git-merge-elsewhere = The project folder is on { $current }, not { $base }. Switch it to { $base } to merge here.
git-merge-no-branch = The project folder isn't on a branch. Switch it to { $base } to merge here.
git-merge-base-dirty = The project folder has uncommitted changes on { $base }. Commit or stash them first.
git-merge-uncommitted = { $count ->
    [one] 1 file isn't committed yet. Commit or revert it first.
   *[other] { $count } files aren't committed yet. Commit or revert them first.
}
git-merge-nothing = { $base } already has everything on this branch.
git-merge-conflicts = Merging conflicts with { $base } in { $files }. Nothing was changed; merge by hand or ask the agent to rebase onto { $base }.

## A file whose diff can't be shown

git-file-binary = Binary file
git-file-too-large = Too large to show
git-file-unreadable = Unreadable file

## The file tree

explorer-folder-gone = This folder isn't there any more.
explorer-folder-refused = Trek isn't allowed to read this folder.
explorer-folder-unreadable = Couldn't read this folder: { $error }
explorer-name-needed = A name is needed.
explorer-name-invalid = “{ $name }” isn't a valid name here.
explorer-name-taken = A file or folder “{ $name }” already exists here. Choose another name.
explorer-no-project = Open a project to browse its files.
explorer-no-folder = Open a folder, or a file, to start.
explorer-cut = Showing the first { $count } items. Close a folder to see the rest.
explorer-empty = This folder is empty.
explorer-empty-inside = Empty
explorer-file-name = File name
explorer-folder-name = Folder name
explorer-new-name = New name
explorer-not-made = Couldn't make “{ $name }”: { $error }
explorer-not-renamed = Couldn't rename to “{ $name }”: { $error }
explorer-trash-title = Move “{ $name }” to the Trash?
explorer-trash-note = The { $what ->
    [folder] folder
   *[file] file
} can be put back from the Trash.
explorer-trash = Move to Trash
explorer-trash-failed = Couldn't move “{ $name }” to the Trash: { $error }
ide-add-to-chat = Add to Chat
explorer-new-file = New File…
explorer-new-folder = New Folder…
explorer-rename = Rename…
explorer-copy-path = Copy Path
explorer-copy-relative = Copy Relative Path
explorer-elsewhere = This thread's files are on { $name }. Browsing { $name }'s files here isn't built yet.
explorer-collapse = Collapse folders

## Searching the folder's files

ide-search-invalid = That isn't a regular expression Trek can read.
ide-search-too-big = That regular expression is too big to search with.
ide-search-folder = Search in folder
ide-search-cut = Showing the first { $count } matches. Narrow the search to see the rest.
ide-search-left-out = { $count ->
    [one] 1 file was
   *[other] { $count } files were
} left out: too big, or not text.
ide-search-hint = Type to search every file in the folder.
ide-search-none = Nothing matches.
ide-search-case = Match Case
ide-search-word = Match Whole Word
ide-search-regex = Use Regular Expression

## The terminal

terminal-ended = finished with exit code { $code }
terminal-exited = The shell exited.
terminal-stopped = This terminal stopped because of an error in Trek.
# After either of the two above.
terminal-relaunch = Press { -os.kind ->
    [windows] Enter
   *[other] Return
} to start a new one.
terminal-not-started =
    Couldn't start a shell: { $error }
terminal-more-below = { $count } more below
terminal-signed-in = { $title } · Signed in
terminal-new = New terminal
terminal-kill = Kill terminal
terminal-hide = Hide terminal ({ $keys })
terminal-close = Close this terminal
terminal-none = No terminal. + starts one in this folder.

## A thread's tab

tab-awaiting-approval = Waiting for approval
tab-sub-agent-asking = A sub-agent is asking
tab-close-tip = Close tab (⌘W)
tab-close-others = Close other tabs
tab-new-here = New thread in this project

## The editor's side bar

ide-view-explorer = Explorer (⌘⇧E)
ide-view-search = Search (⌘⇧F)
ide-view-scm = Source Control (⌃⇧G)
ide-scm = Source Control
ide-explorer-of = Explorer · { $folder }
ide-open-folder = Open folder

## The editor's tabs

ide-tab-agent-tip = Changed by an agent: keep or undo it in the AI side bar
ide-tab-close-others = Close Others
ide-tab-close-right = Close to the Right
ide-tab-close-saved = Close Saved
ide-tab-keep = Keep Open
ide-open-default = Open in Default App

## The editor with nothing open: shortcuts and recent folders

ide-hint-file = Go to File
ide-new-chat = New Chat
ide-hint-change = Keep / Undo a Change
ide-hint-terminal = Show Terminal
ide-hint-ai-bar = Toggle AI Side Bar
ide-recent-folders = Recent folders
ide-recent-files = Recent files
ide-welcome-note = A folder, a file, and the agents already signed in.
ide-open-file = Open file

## The editor's bottom panel

ide-problems = Problems
ide-output = Output
ide-tasks = Agent Tasks
ide-terminal-to-chat = Add to Chat: the latest output
ide-problems-none = No problems in the open files.
ide-fix-with-agent = Fix with Agent
ide-language-servers = Language Servers
ide-no-servers = No language server is running. They start as files open.
ide-no-stderr = Nothing on stderr from this chat's agent in its current session.
ide-no-tasks = No agent is running anything in the background.

## The editor's status bar

ide-detached = detached
ide-caret = Ln { $line }, Col { $col }
ide-indent-tabs = Tab Size: 4
ide-indent-spaces = Spaces: 4
ide-server-install = Install { $program } to see completions and problems in { $language ->
    [these] these
   *[other] { $language }
} files.
ide-server-missing = { $program } not found

## Changes in the editor: a chat's to review, and git's

ide-git-failed = git { $command } failed
ide-diff-no-newline = No newline at end of file
ide-diff-more-files = { $count ->
    [one] 1 more file
   *[other] { $count } more files
} not shown
ide-diff-no-lines = No changes in its lines
ide-diff-gone = { $path } isn't a git repository any more
ide-review = Review
ide-review-of = Review · { $title }
ide-diff-index = { $name } (Index)
ide-diff-working-tree = { $name } (Working Tree)
ide-undo-unsaved = Save or drop your edits to { $file } first: the undo works on the file as saved.
ide-patch-title = { $title } · Patch
ide-diff-inline = Inline
ide-diff-side-by-side = Side by side
ide-diff-as-patch = Open as patch
ide-undo-all = Undo all
ide-keep-all = Keep all
ide-mark-viewed = Mark viewed
ide-undo-file = Undo file
ide-keep-file = Keep file
ide-unstage = Unstage
ide-stage = Stage
ide-keep = Keep
ide-diff-fold = { $count ->
    [one] 1 unchanged line
   *[other] { $count } unchanged lines
}
ide-diff-failed = Couldn't read the changes: { $error }
ide-review-done = Nothing left to review: every change was kept or undone.
ide-diff-none = No changes.

## Source control in the editor

scm-message = Message (⌘↩ to commit)
scm-failed = { $action ->
    [stage] Stage
    [unstage] Unstage
    [discard] Discard
    [commit] Commit
    [push] Push
   *[init] Initialize
} failed.
scm-trash-title = Move { $file } to the Trash?
scm-discard-title = Discard your changes to { $file }?
scm-discard-files-title = Discard the changes to { $count } files?
scm-discard-note = They go back to how they are in the index. This can't be undone.
scm-discard-new-note = They're new to git, so there's nothing to go back to: they go to the Trash.
scm-discard-mixed-note = Changed files go back to how they are in the index (this can't be undone); new ones go to the Trash.
scm-discard = Discard
scm-discard-changes = Discard Changes
scm-unstage-changes = Unstage Changes
scm-stage-changes = Stage Changes
scm-open-changes = Open Changes
scm-staged = Staged Changes
scm-discard-all = Discard All Changes
scm-stage-all = Stage All Changes
scm-unstage-all = Unstage All Changes
scm-no-folder = Open a folder to see its changes.
scm-init = Initialize Repository
scm-commit-all = Commit all

## A file that isn't text, in the editor

ide-kind-audio = { $type } Audio
ide-kind-binary = Binary
ide-preview-pdf-too-big = A PDF this big is left to its own app.
ide-preview-no-webview2 = PDFs, video and audio show in Microsoft Edge WebView2, which couldn't be started on this PC.
ide-preview-no-web-view = PDFs, video and audio show in the system's web view, which isn't available.
ide-preview-binary-file = binary file
ide-kind-image = { $type } Image
ide-kind-video = { $type } Video
ide-kind-file = { $type } File
ide-preview-file = { $type } file
ide-preview-cannot-show = Trek can't show { $name } ({ $what }, { $size }).
ide-preview-cannot-show-unsized = Trek can't show { $name } ({ $what }).
ide-preview-open-in = Open in { $app }
ide-preview-unreadable = Can't read { $name }: { $error }
ide-preview-cloud-app-stopped = This file is kept online by { $app } and { $app } isn't running. Start { $app }, or right-click the file in Explorer and choose 'Always keep on this device'.
ide-preview-cloud-stopped = This file is kept online by a cloud storage app that isn't running. Start it, or right-click the file in Explorer and choose 'Always keep on this device'.
ide-preview-fetching = Fetching { $name } from { $app }…
ide-preview-fetching-cloud = Fetching { $name } from the cloud…
ide-preview-fetching-slow = { $app } is still fetching { $name }. It opens here once it's on this device.
ide-preview-fetching-cloud-slow = the cloud is still fetching { $name }. It opens here once it's on this device.

## A file open for editing

editor-read-only = This file is read-only, so there's nothing to format
editor-no-formatter = No formatter for { $kind } on this computer
editor-formatter-missing = Format Document needs { $program } for { $kind } files, and it isn't on this computer
editor-changed-while-formatting = The file changed while it was being formatted, so nothing was replaced
editor-already-formatted = Already formatted
editor-changed-on-disk = { $name } changed on disk since you opened it (another branch, a rewind or an agent). Save again to write your version over it.
editor-removed-from-disk = { $name } was removed from disk since you opened it (another branch, a rewind or an agent). Save again to write your version over it.
editor-not-saved = Couldn't save { $path }: { $error }
editor-too-big = Too big to edit — open it in your editor.
editor-not-text = Not text — open it in another app.
editor-not-a-file = Not a file (a device, a pipe or a folder) — Trek edits files only.
editor-unreadable = Can't read it: { $error }
editor-undo-unsaved = Save or drop your edits to this file first: the undo works on the file as saved.
editor-inline-placeholder = Edit { $count ->
    [one] line { $first }
   *[other] lines { $first }–{ $last }
}: say what to change…
editor-hunk-removed =
    Taken out:
    { $lines }
editor-file-position = File { $position } of { $count }
editor-inline-lines = { $count ->
    [one] Edit line { $first }
   *[other] Edit lines { $first }–{ $last }
}
editor-inline-chat = · in { $chat }
editor-inline-note = The change comes back to keep or undo
editor-save-tip = Save (⌘S)
editor-open-default = Open in default app

## What a formatter answered

format-cannot-run = Can't run { $program }: { $why }
format-not-run = Couldn't run { $program }: { $error }
format-too-long = { $program } took too long, so the file was left as it is
format-refused = { $program } couldn't format it: { $line }
format-refused-code = { $program } couldn't format it (it stopped with code { $code })
format-refused-silent = { $program } couldn't format it
format-not-text = { $program } printed something that isn't text, so the file was left as it is
format-nothing = { $program } printed nothing, so the file was left as it is

## A language with no server to check its files

ide-files-unchecked = { $languages } files aren't checked: install { $programs } to see their problems.
ide-preview-not-a-file = not a file
## A chat in the editor: its cards

ide-question-hint = Or type an answer below.
ide-undo-file-tip = Put this file back as it was
## A chat in the editor: its changes over the input

ide-undo-all-tip = Undo all (⌘⇧⌫, twice)
ide-undo-all-confirm = Undo all? Again to confirm
## A chat in the editor: its input

ide-chat-placeholder = Ask, plan or build… @ for context, / for commands
ide-chat-placeholder-narrow = Ask, plan or build…
ide-chat-file-in-front =
    { $path }
    The file in front goes with your message
ide-chat-restate-tip = The agent says back what you asked before it starts (/restate)
ide-chat-consult = Consult { $models }
ide-chat-consult-tip = These models are consulted with the next message (/consult)
ide-chat-mode-tip = Mode (⇧Tab)
ide-chat-stop-tip = Stop (⌘.)
## A chat in the editor: its tabs and menus

ide-chat-name = Chat name
ide-chat-open-in-agents = Open in Agents
ide-chat-new-tip = New chat (⌘N)
ide-chats-all = All chats
ide-chats-open = Open chats
ide-side-chats-project = Side chats in this project
ide-chats-folder = Chats in this folder
ide-side-chats-none = No side chats here yet
ide-chats-none = No chats in this folder yet
ide-chats-older = Older
ide-chat-rename = Rename Chat…
ide-chat-fork = Fork Chat
ide-chat-copy-transcript = Copy Transcript
ide-chat-agent-settings = Agent Settings…
ide-side-chat-in = Side chat in { $folder }
ide-chat-new-in = New chat in { $folder }
ide-side-chat-note = A question on the side, in a session of its own: the main thread carries on undisturbed.
ide-chat-note = Ask about this code, or have the agent change it.
## A chat in the editor: its transcript

ide-chat-handed-off = Handed off to { $name }
ide-confirm-rewind-title = Restore to before this message?
ide-confirm-rewind-note = This message and everything after it leave the chat, and { $agent } forgets them. Your message comes back to the input.
ide-confirm-undo-note = This turn and everything after it leave the chat, and { $agent } forgets them. Your message comes back to the input.
ide-confirm-retry-note = This turn and everything after it leave the chat, and { $agent } gets your message again.
ide-confirm-files-same = The files are as they were then.
ide-chat-earlier = Show { $earlier } earlier
ide-chat-you-aside = You (aside)
ide-chat-edited = Edited
ide-chat-ran = Ran
ide-chat-open-terminal = Open in Terminal
ide-chat-sub-agent-open = Open its thread in a window
ide-chat-undo-running = Stop the running turn to undo this turn
ide-chat-thought-for = Thought for { $seconds }s
ide-chat-references = { $count ->
    [one] Used 1 reference
   *[other] Used { $count } references
}
# What looking around did, on one line: the names of the files read follow this one.
ide-explore-read = read
ide-explore-files = read { $count } files
ide-explore-searched = searched “{ $query }”
ide-explore-web = { $count ->
    [one] searched the web
   *[other] searched the web { $count } times
}
ide-explore-fetched = fetched { $page }
ide-chat-add-context = Add context (@)
