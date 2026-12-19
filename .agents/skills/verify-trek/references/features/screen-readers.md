# Screen readers (VoiceOver, Narrator, Orca)

## What it does

Trek's window is readable by assistive technology. Every control has a role and a name: hand-built clickable elements are buttons named by the words in them, icon-only buttons by their tooltip without the shortcut ("Settings (⌘,)" is read "Settings", with the tooltip as help), and the kit's switches, tabs, menus and dialogs keep their own roles. All visible text is readable. Text runs, labels and markdown paragraphs are labels with their words, and a truncated title is read in full.

A sidebar row is a button read as its state, title and time ("Needs you Fix the login 5m"); the state is only a colour on screen. In the transcript each message is a group named for who sent it ("You", or the agent's name) with its text inside. A tool row is a button with its summary. The composer is a text field named "Message" that VoiceOver can read and edit. Every enabled control is a Tab stop. Trek's hand-built controls are `keyboard_reachable`, and any other clickable element becomes one through `App::set_clickables_keyboard_reachable`, which Trek turns on with the theme's focus ring. A click on such an element doesn't take focus from the composer. Enter and Space press the focused control. Focus moves to the focused control's node, so VoiceOver says where focus went. The window's close, minimize and zoom buttons are named too. A labelled group with one unnamed control in it lends that control its label: a Settings row's switch is read by the row's title. A hidden live region in the thread says "<agent> is working" when a turn starts and "<agent> finished" when it ends. A thread you only opened announces nothing.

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

## Code

- `vendor/gpui-pre/src/window/a11y.rs`: the tree builder. Anonymous ids for text, the tooltip as a fallback name, duplicate ids and a second focus logged instead of panicking, `Window::activate_a11y`, `last_a11y_tree` and `dispatch_a11y_action`.
- `vendor/gpui-pre/src/element.rs`: a node for an element with a role but no id.
- `vendor/gpui-pre/src/elements/div.rs`: `Interactivity::inferred_role`, `aria_tooltip` and `aria_live`.
- `vendor/gpui-pre/src/elements/text.rs`: strings and `StyledText` as labels.
- `vendor/gpui-pre/src/view.rs`: no cached prepaint while a screen reader reads.
- `vendor/gpui-base/src/text/inline.rs`: markdown paragraphs as labels.
- `vendor/gpui-base/src/selectable_text.rs`: selectable plain text, such as the user's own messages, as labels.
- `vendor/gpui-component/src/button/button.rs`: a Button's tooltip as its fallback name.
- `crates/trek-app/src/ui.rs`: `Tip::tip`, `spoken` and `icon_button`.
- `crates/trek-app/src/sidebar/look.rs`: `Mark::words`.
- `crates/trek-app/src/thread_view.rs`: message groups and `turn_announcer`.

## Verify

`cargo test -p trek-app --test accessibility` reads the same tree through AccessKit's consumer, as the platform adapters do. It checks four things: no tree without assistive technology, at least 95% of controls named with the sidebar title, message text and composer readable, turn start and end announced, and a row pressed through the tree opening its thread. In the isolated app, axprobe must report at least 95% of controls named and a static text for each piece of visible text. Idle CPU and memory with no screen reader must match main (`./bin/agent-cli perf`).
