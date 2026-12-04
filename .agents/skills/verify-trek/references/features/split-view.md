# Two threads side by side

## What it does

Shows two threads in the main window, each a whole thread: its own transcript, composer, model and scroll position. One pane has the focus (a thin line on its header, its title in full) and typing goes to it. The route is the focused pane's thread, so the sidebar's selection, the title bar, the tab strip, the tools panel, the terminal dock, the palette and the window's shortcuts follow the focus. A draft, Settings or Basecamp takes the whole main area while the split waits behind it; a new thread sent from a draft takes the pane that had the focus. A thread is never in both panes: picking one already open focuses it.

## Reach it as a user

Right-click a thread in the sidebar and choose **Open beside**, drag a row onto the right half of the main area (over a split, onto the pane it should replace), or press ⌘\ and pick a thread (Ctrl+\ on Windows). With a split open ⌘\ moves the focus across, ⌘W or the pane's × closes the pane, the divider drags and double-clicking it evens the panes. The palette has **Open a thread beside this one**, **Focus the other pane** and **Close this pane**.

Each pane needs 340 points. With less room the split won't open and a toast says why; a window narrowed after it opened shows the focused pane alone, and ⌘\ reaches the other.

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev control rclick live-line-<thread id>
./.agents/skills/verify-trek/scripts/trek-dev control click thread-open-beside
./.agents/skills/verify-trek/scripts/trek-dev screenshot split
./.agents/skills/verify-trek/scripts/trek-dev control click open-terminal in split-pane-right
./.agents/skills/verify-trek/scripts/trek-dev control drag split-divider 1090 400
```

Both panes draw the same controls, so a bare `click open-terminal` is refused as two elements: say which pane with `in split-pane-left` or `in split-pane-right` (`click`, `rclick`, `hover`). `drag split-divider <x> <y>` narrows a pane (to its 340 points and no further).

Ids: `split-view`, `split-pane-left`, `split-pane-right`, `split-divider`, `split-focus-left`, `split-focus-right`, `split-close-left`, `split-close-right`, `split-drop`, `split-drop-left`, `split-drop-right`, `thread-open-beside`.

## Code

`crates/trek-app/src/workspace/split.rs` (the model, `Scope::Beside`), `crates/trek-app/src/root/split.rs` (the panes as drawn), `command_palette.rs` (`toggle_beside`), `sidebar.rs` (`draggable`), `tests/split.rs`.

## Verify

One press on a button in the pane without the focus both focuses that pane and presses the button, even when the focus moving changes the layout under the pointer (the terminal dock and the tools panel follow the focus): the focus moves as the button is let go (`pane_press_ended`). Each pane keeps its own draft and attachments; streaming in one pane leaves the other's transcript undrawn; closing either pane gives the other the full width with its message; a thread that finishes in either pane stays read; the layout returns after a restart. A window that never opens a split looks and behaves as before. In a pane at its narrowest nothing is cut at the pane's edge or drawn under the other pane: the strip under the composer (`composer-status`) drops its cache note, then its cost, and keeps Terminal whole; the row of controls lets an empty Consult pill go, then the words of the pill that says what the turn waits for, before the model's name is cut; a pull request card keeps its lines changed (`pr-stats#<ix>`) whole, on a line that runs under the badge (`footer_fit` and `row_fit` in `composer.rs`, `header` in `pr_card.rs`).
