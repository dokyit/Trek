# Screen readers (VoiceOver, Narrator, NVDA, Orca)

## What it does

Trek's window is readable by assistive technology. Every control has a role and a name: hand-built clickable elements are buttons named by the words in them, icon-only buttons by their tooltip without the shortcut ("Settings (⌘,)" is read "Settings", with the tooltip as help), and the kit's switches, tabs, menus and dialogs keep their own roles. All visible text is readable. Text runs, labels and markdown paragraphs are labels with their words, and a truncated title is read in full.

A sidebar row is a button read as its state, title and time ("Needs you Fix the login 5m"); the state is only a colour on screen. In the transcript each message is a group named for who sent it ("You", or the agent's name) with its text inside. A tool row is a button with its summary. The composer is a text field named "Message" that a screen reader can read and edit. A field with the keyboard has the focus itself, not the window around it, and its text and caret can be walked: a reader says the letter an arrow key passed, what Backspace took, the word or the row the caret is on and what's selected. A password field gives none of its text; on Windows it has a value to ask for, always empty, as Windows' own has. A menu keeps the keyboard while the arrow keys go through it, and the row they're on has the reader's focus (`aria_active_descendant`). So has a row of a list beside a text field (the palette, the models, what "/", "@" and "$" offer) once an arrow key has moved in it, until something is typed again. Every enabled control is a Tab stop. Trek's hand-built controls are `keyboard_reachable`, and any other clickable element becomes one through `App::set_clickables_keyboard_reachable`, which Trek turns on with the theme's focus ring. A click on such an element doesn't take focus from the composer. Enter and Space press the focused control. Focus moves to the focused control's node, so VoiceOver says where focus went. The window's close, minimize and zoom buttons are named too. A labelled group with one unnamed control in it lends that control its label: a Settings row's switch is read by the row's title. A hidden live region in the thread says "<agent> is working" when a turn starts, "<agent> needs you. Waiting: run cargo test?" when it asks for something (with how many requests come after it, so the next one is announced even if it reads the same) and "<agent> finished" when it ends. A thread you only opened doesn't say it finished. Another one says "Plan mode on" or "Plan mode off" as it's switched, by Shift+Tab, its pill or the palette. An approval card is a group named for what it asks and the command or file ("Mock agent wants to: Run command. cargo test"), so a reader that lands on Deny or Allow says what would be allowed; a question's card is named for who asks, with each question a group of radio buttons or checkboxes, and a plan's card "<agent>'s plan".

macOS announces a live region's value, Windows and Linux its name, so a region's words are both. On X11 the window says where it is and how large, which Orca's flat review needs. A dialog is a node named by its title or first words, and has the focus as it opens. On Linux a part of the window that comes back (another view opened and left) is told as there again: Orca ignores what it was once told is gone.

Nothing is built until assistive technology asks for the tree (AccessKit's activation callback). With no screen reader, Trek does what it did before: no nodes, and cached views stay cached. While one reads, cached views draw afresh each frame, so their part of the tree is never missing.

## Reach it as a user

Turn on VoiceOver (⌘F5) with Trek in front. VO-arrow walks the window, VO-Space presses the control under the cursor, and Tab moves focus and is announced. On Windows use Narrator (Ctrl+Win+Enter) or NVDA; on Linux, Orca.

## Reach it with the CLI

The isolated app's tree is read through the system's accessibility API, as VoiceOver reads it, with the competitor benchmark's probe (`bench-report/scripts/axprobe.swift` on branch `bench/competitors-2026-11`; it counts nodes, controls, named controls and static texts). Never send VoiceOver keystrokes: they would go to the frontmost app.

```sh
./.agents/skills/verify-trek/scripts/trek-dev start
./.agents/skills/verify-trek/scripts/trek-dev project .
./.agents/skills/verify-trek/scripts/trek-dev send "Show a short streamed answer"
pid=$(./.agents/skills/verify-trek/scripts/trek-dev status | python3 -c 'import json,sys; print(json.load(sys.stdin)["pid"])')
swiftc -O axprobe.swift -o axprobe && ./axprobe "$pid"   # {"controls":…,"named_controls":…,"static_texts":…}
```

The terminal app running the probe needs the Accessibility permission. Reading the tree is what activates it, so the first read waits two seconds (`AX_WAIT`).

To find a control that has no name, `trek-dev control a11y-dump tree.json` writes GPUI's own tree into the shot folder (`status` → `runtime_dir`/shot), with the source location of the element that made each node. Run it twice: the first call turns the tree on. Focus is reported to macOS only while the window is key, and the isolated app's never is, so `AXFocusedUIElement` stays on the window. The dump's `gpui_focus` shows where Tab moved it (`control key tab`).

## Hear it on Windows and Linux

The tree can be right and a reader still silent, so a change to a field, a live region or focus is worth hearing. Each reader can write what it says, without a sound. They follow the focus and take the keyboard, so do it on a PC nobody is using, put Trek's window in front yourself, and turn the reader off afterwards.

- **NVDA:** a portable copy (`nvda.exe --config-path=<folder> --log-file=<file> --log-level=12`) with `synth = silence` under `[speech]` in its nvda.ini. Its log has a line `Speaking [...]` for everything said. NVDA+Shift+arrows (laptop layout) walk the objects: a thread's messages.
- **Narrator:** it keeps no log. Narrator+Alt+X opens Speech recap, its last 500 phrases. Other programs can't read, move or close that window, so open it last. Mute Narrator in the volume mixer.
- **Orca:** `orca --replace --debug --debug-file=<file>` in a desktop session, a virtual one included (Xvfb, openbox, `at-spi-bus-launcher --launch-immediately`, and speech-dispatcher with its `sd_dummy` module). Its log has a line `SPEECH OUTPUT: '...'`. Send keys to the virtual display with xdotool.

Windows Sandbox is such a PC, thrown away afterwards; its own WebView2 may need its registry entry put right.

Go through: type in the message box (each letter once), then Left, Backspace and Ctrl+A; a key's field; a menu, the palette and the models with the arrow keys; send `mock:long 6s` and wait for "is working" and "finished"; send `permission` and `question`, and Tab to the card's buttons; Tab to a sidebar row; walk a message; Shift+Tab for Plan mode; a dialog; Settings. Then leave a view, come back and do it once more: the second time is where a reader has gone silent.

## Code

- `vendor/gpui-pre/src/window/a11y.rs`: the tree builder. Anonymous ids for text, the tooltip as a fallback name, duplicate ids and a second focus logged instead of panicking, `Window::activate_a11y`, `last_a11y_tree` and `dispatch_a11y_action`.
- `vendor/gpui-pre/src/element.rs`: a node for an element with a role but no id.
- `vendor/gpui-pre/src/elements/div.rs`: `Interactivity::inferred_role`, `aria_tooltip` and `aria_live`.
- `vendor/gpui-pre/src/elements/text.rs`: strings and `StyledText` as labels.
- `vendor/gpui-pre/src/view.rs`: no cached prepaint while a screen reader reads.
- `vendor/gpui-base/src/input/base/spoken_text.rs`: a field's text in runs, a row on screen each, and its caret.
- `vendor/accesskit_windows/src/node.rs`: which process an element is in (NVDA says each typed letter twice without it), and a secret field's empty value.
- `vendor/gpui-component/src/menu/menu_item.rs`: the row a menu is on. `FieldList` in `crates/trek-app/src/ui.rs`: the row of a list beside a field.
- `vendor/gpui-pre-linux/src/linux/x11/window.rs`: `a11y_update_window_bounds`, the window's place for Orca.
- `vendor/accesskit_atspi_common/src/adapter.rs`: what Orca is told, and that a node is back.
- `vendor/gpui-base/src/focus_trap.rs`: a dialog's role, passed on by what keeps Tab in it.
- `vendor/gpui-base/src/text/inline.rs`: markdown paragraphs as labels.
- `vendor/gpui-base/src/selectable_text.rs`: selectable plain text, such as the user's own messages, as labels.
- `vendor/gpui-component/src/button/button.rs`: a Button's tooltip as its fallback name.
- `crates/trek-app/src/ui.rs`: `Tip::tip`, `spoken` and `icon_button`.
- `crates/trek-app/src/sidebar/look.rs`: `Mark::words`.
- `crates/trek-app/src/thread_view.rs`: message groups, `turn_announcer`, and the approval, question and plan cards.
- `crates/trek-app/src/composer.rs`: `plan_announcer`.

## Verify

`cargo test -p trek-app --test accessibility` reads the same tree through AccessKit's consumer, as the platform adapters do. It checks: no tree without assistive technology, at least 95% of controls named with the sidebar title, message text and composer readable, a turn's start, wait and end and Plan mode announced, the cards named for what they ask, the message box focused with its caret and its rows, the window's size, a dialog named and focused, the row a menu or a list beside a field is on, and a row pressed through the tree opening its thread. `cargo test -p accesskit_windows --lib -- tests::readers`, on Windows, asks a field what NVDA and Narrator ask. In the isolated app, axprobe must report at least 95% of controls named and a static text for each piece of visible text. Idle CPU and memory with no screen reader must match main (`./bin/agent-cli perf`).
