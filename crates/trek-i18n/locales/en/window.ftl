## A toast's button

toast-not-now = Not now
toast-maintain = Maintain
toast-move-trek = Move Trek
toast-remove-old-copy = Remove old copy
toast-open-thread = Open thread
toast-manage = Manage
toast-open-settings = Open Settings
toast-when-they-finish = When they finish
toast-undo = Undo

## The title bar

window-editor = Editor
window-agents-tip = Agents (⌥⌘E)
window-editor-tip = Editor (⌥⌘E)
# $keys is the shortcut.
window-editor-close-tip = Close ({ $keys })
window-go-to = Go to file, command…
window-primary-bar-tip = Primary side bar (⌘B)
window-panel-tip = Panel (⌘J)
window-ai-bar-tip = AI side bar (⌥⌘B)

## Closing it with files not saved

window-save-file = Do you want to save the changes you made to { $file }?
window-save-files = Do you want to save the changes you made to { $count } files?
window-save-not = Don't Save
window-save-all = Save All
window-save-note = Your changes will be lost if you don't save them.

## The editor beside the thread

window-format-nothing = Open a file to format it

window-quit = Quit
window-plugin-page = Page
window-settle-tip = Settle (⌘E)
window-sidebar-tip = Toggle sidebar (⌘B)
window-tools-tip = Tools panel (⌘J)
## A database that can't be opened

window-database-detail =
    { $error }

    Anything you do now won't be saved. Quit, close any other copy of Trek, and open it again. If it still can't open it, the file may be damaged: it's { $file }. Moving it somewhere else lets Trek start with a new, empty one, and keeps the old one for help getting your threads back.
window-database-title = Trek couldn't open its database
window-continue-unsaved = Continue Without Saving
## Closing it with work under way

window-keep-working = Keep Working
window-updating-title = An agent is being updated
window-updating = Trek is updating an agent.
window-working-title = { $count ->
    [one] An agent is still working
   *[other] Agents are still working
}
window-working-one = An agent is working on “{ $thread }”.
window-working-two = Agents are working on “{ $first }” and “{ $second }”.
window-working-more = Agents are working on “{ $first }”, “{ $second }” and { $count } more.
# $work is `window-updating` or one of the three above, $count how many are at work.
window-working-detail = { $work } Trek can keep { $count ->
    [one] it
   *[other] them
} going with its windows closed, and quit once { $count ->
    [one] it's
   *[other] they're
} done; opening Trek meanwhile brings the window back. Quitting now stops { $count ->
    [one] it
   *[other] them
}.
window-tray-title = Trek is still running
window-tray-note = It's in the tray, behind the ^ arrow if Windows tucked its icon away. Click the icon to bring Trek back, or right-click it to quit. Settings › { settings-page-general } changes this.
## Two threads side by side

window-split-narrow = Widen the window to see both
window-split-close-tip = Close pane (⌘W)
window-split-here = Open here
window-split-no-thread = Open a thread first, then another beside it
