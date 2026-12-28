# Designs

## What it does

A board of screens in the main pane, walked with the arrow keys. Screens come in from the Browser (what's in view, the whole page, or one part) and as pictures pasted, dropped or picked. It's a row in the sidebar, and in the command palette.

A frame is a picture, or a page. A page brought in from the Browser is a picture: kept as it looked. An `.html` file dropped or pasted is a page: it's kept with the files it names by their path from it, on the board it's a picture Trek made of it, and it runs only while its frame is open.

A page is someone else's code, so it runs alone: it's given nothing but the files kept with it, reaches no network, camera or microphone, keeps nothing afterwards, and has no way to talk to Trek (tried with a page that tries to, on a Mac, Windows 11 and Ubuntu 24.04). One that asks for its files without end is stopped (`trek_core::designs::page`, `NativeSurface::page`). A file with a name an agent reads as its own settings (`opencode.json`, `mcp.json`) isn’t taken in, and a board’s threads of OpenCode start without the config of the folder they’re in.

An agent works on a page in a thread of its own, in a folder with only that page, its picture and the board's style. The folder is one of the folders for threads in no project. The thread isn't in the sidebar or among what's waiting, unless it asks you something: then it's shown and counted as any other that does. The board's chat leads to each, and search finds them. What it writes is pictured as soon as it's there and goes on the board by itself, and again as it's written on. Trek then measures it: text too faint to read, words drawn over other words, or more of the page in strong colour than before, is sent back once, in the same thread. After a change you asked for, only what the change brought is, and never its colour. Stopped in its thread, the work ends; paused there (the plan's limit, no connection), it waits and goes on with the thread.

The board's style is measured by Trek from a page on it, without an agent: colours, type, spacing, corners. It's learned by itself from the first page that's brought in or drawn. Every change and every version is given the style.

## Reach it as a user

Choose **Designs** in the sidebar.

- **Walk:** ← → ↑ ↓ go to the next screen that way, and the opposite arrow goes back the way you came. Tab and ⇧Tab read the board in rows. ⌘F finds by name. The screens one arrow away have the arrow before their name.
- **Look:** ↩ opens one, Esc leaves it. Z is the zoom menu, 0 actual size, 1 the whole board, 2 what's picked, + and − closer and further. The wheel pans, ⌘ and the wheel or a pinch zooms.
- **Change:** ⇧ and an arrow picks more, ⌥ and an arrow (or a drag) moves what's picked, F2 names it, Backspace archives it, ⌘Z and ⇧⌘Z undo and redo. What's archived comes back from the boards' menu.
- **An empty board** is one blank page with three things to ask for on it, and *From the Browser* and *Pictures* at its label. ↑ ↓ walk the three, ↩ asks for one just as it's written. The box has the keyboard, so what's typed is what to design, also when the only page there was is stopped. The board takes its name from the first thing that's asked for.
- **Ask for a design:** say what you want in the box and press ↩. On a board with something on it, N and its first row (or a click beside the frames) lets go of what's picked, and the box says *Say what to design*. The page's place is there at once with what you asked on it, and the agent draws one page, or up to five if the words ask for them ("as three designs"), in the board's style if it has one. It looks at its own picture once before it's done. The label then says *Ready · drawn in …* until you go on from the page or open it.
- **Bring in:** N, then *A page from the Browser* (V in view, W the whole page, P a part) or *Pictures…*. ⌘V and dropping work too, and take `.html` files: each becomes a page.
- **Use a page:** ↩ opens its frame and the page runs in place of its picture. Click in it to type there. Esc leaves it, also while the page has the keys. A link in it goes only to a page that came with it. It steps aside while anything of Trek's lies over it. A page that uses more than 1 GB of memory is stopped (`artifact/weight.rs` weighs its process five times a second); its picture is there again, with why and *Run it again*.
- **Ask for a change:** with a page picked, type in the box at the board's foot and press ↩ (`/` goes to the box, Esc back to the board). The page changes in place; ⌘Z puts back what was. O, held, shows it as it was. The box is one line until something is in it, and what's in it stays whichever frame is picked.
- **What else can be done with a page** stands at its label, as words, as icons or in the "…" menu by the room there is ("." or a right click opens the menu).
- **Improve a copy:** I. A better copy goes beside the page; the page itself isn't touched.
- **Five versions:** T. Five ideas are named first, then drawn one by one. Done, they stand small under their page, which says *Ready*: ↩ looks at them, ← → walk them, ↩ keeps one, Esc leaves them for later: they wait on the page until T is pressed again.
- **Point at a part:** P, then the arrows or the mouse, and ↩. The part's name is in the box, and what's written next changes only that.
- **What isn't done:** a request whose agent failed, or that Trek was closed on, stays on its page (or in the place kept for one) as *Not done*. Under it stands what happened and what to do, and the first button does that: *Go on* in the same thread where the agent had begun, *Try again* from the start with the same words and pictures, *Pick a model* where none is picked or another is needed, *Sign in* where the agent is signed out. ↩ is that button. X takes the request away. With *resume interrupted threads* on in Settings, one that Trek was closed on goes on when the board is opened.
- **Build this:** B. Asks which project, then hands the picked screens and the board's style to a new thread there. The box shows what the agent there may do without asking: what a new thread may, whatever is picked for the board, until it’s changed for this one.
- **While an agent works:** X stops it, F shows its thread in the panel. The label says when it needs you. Of several new pages one can be archived as the others are drawn: they still come. A letter or Backspace typed on just after ↩ does nothing on the board.
- **The board's thread:** ⌘J (the tools panel) has it as its first tool, only on a board. What was asked and what came of it are there, with Undo under the last change and the versions small under theirs. The message box is there instead of at the board's foot, with all that's in it: there's never a second one. The other tools are beside it as anywhere. Whether the panel is open is remembered for boards apart from everywhere else.
- **When it can't:** an agent that's signed out or not installed is said before anything is sent, and the words stay in the box. One that stops says why in its own words.
- **With a screen reader:** arriving on a screen says its name, how it stands (*Drawing*, *Ready*, *Not done*), its size and its place among the others, then why it isn't done and what ↩ does, or a version's idea. It says it once: the board keeps the keyboard, and the screen it's on has the reader's focus. While words are written (Find), the board tells it instead. The actions at a label aren't Tab stops, as Tab goes from screen to screen: "." has them all as a menu.
- **On a phone** (`designs` in the protocol, docs/MOBILE.md): the computer serves the boards as pictures, with what's under way and what isn't done. No page, address or path goes out. The phone apps don't show it yet.
- G is the boards' menu, ? the shortcuts. A reader says the row a menu opens on and each one the arrows go to, with how it stands ("open", "picked").
- **Without the system's web view** (WebView2 on Windows, WebKitGTK on Linux) no page can be pictured or run. What isn't done says so in words, with how to mend it; the system's own error is in the log. Its agent isn't told, as it can't help.

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev start
./.agents/skills/verify-trek/scripts/trek-dev open designs
./.agents/skills/verify-trek/scripts/trek-dev control designs add /tmp/screen.png       # as dropped
./.agents/skills/verify-trek/scripts/trek-dev control key right // designs rest // designs expect at Home
./.agents/skills/verify-trek/scripts/trek-dev control designs add /tmp/page.html // designs rest
./.agents/skills/verify-trek/scripts/trek-dev control designs expect frames 3           # also zoom 60-70, live true
./.agents/skills/verify-trek/scripts/trek-dev screenshot designs
```

`designs rest` waits until nothing moves and every picture is as sharp as it gets: use it before a screenshot.

Speed, with `TREK_PERF=1 TREK_FORCE_ACTIVE=1` and a `--release` build (`logs` has the `perf: board` lines): `designs fill 200 <folder of PNGs>` makes a board of 200, then `perf board pan 600 pan`, `perf board zoom 200 zoom`, `perf board walk 60 walk`.

Pages: `designs pages 50 <folder of .html>` makes a board of 50 page frames and logs where the time went (`perf: board pages`), `designs hold 10 <folder>` keeps 10 running out of sight to be weighed (0 lets them go), and `designs try 10 held <file.html>` runs a page and logs what it says in `globalThis.report`; `loose` instead of `held` takes the policy away, to see that a way out which is stopped is one that works. `designs scale 200` (Windows) pictures pages as on a display of that scale, whatever this one is; `designs scale 0` is this one again. With a page open, `designs click 200 80` clicks in it (points from its corner), `designs keys page` (or `trek`) says who has the keyboard, and `designs escape` is Esc as macOS sends it. `crates/trek-app/src/artifact/fixtures/listen.py` hears what gets out.

Pictures with a conversation: `designs chat <file.json>` puts one on the board (see `act_chat`), `tools design` opens the board's thread, `tools off` closes the panel.

## Code

`crates/trek-app/src/designs.rs` (the view, the camera, keys and pointer), `designs/draw.rs` (painting), `designs/pics.rs` (each frame's small and sharp copy), `designs/chrome.rs` (the strip, menus, title bar), `designs/bring.rs` and `panels/browser/bring.rs` (bringing in), `designs/live.rs` (a page's picture, and the page while it runs), `designs/work.rs` (agents at work), `designs/first.rs` (an empty board, and the place of a page that's to come), `designs/why.rs` (what went wrong and what to do about it), `designs/say.rs` (the box at the board's foot, and what stands under a frame), `designs/label.rs` (the line over it), `designs/moment.rs` (what can be done now), `designs/part.rs` (pointing), `designs/hand_over.rs` (handing over), `designs/chat.rs` and `designs/pane.rs` (the board's thread in the panel), `composer/slim.rs` (the box's two looks), `remote/designs.rs` (what a phone is shown), `designs/style.rs` (learning the style). Files and the arrow rule: `crates/trek-core/src/designs.rs`, `designs/walk.rs`, `designs/work.rs` (what an agent is asked, its folder, the versions), `designs/chat.rs` (which request each message was), `designs/faults.rs` (what's measured of its page), `designs/style.rs` (what's learned), `designs/tidy.rs` (clears the steps a page was drawn in, an hour later: when the board is opened, and when a request ends). Boards are folders in Trek's data folder: `designs/<board>/board.json` and `frames/<id>/base.png`, with a page in `frames/<id>/page.html` and what it loads listed in `files.json` beside it; `chat.json` has what the thread's messages were about. Those files are in the board's `files/`, once each, however many frames have them.

## Verify

Arrows never leave you somewhere you can't come back from. A change is undone with ⌘Z and is there after a restart. Archiving deletes no file. Tests: `crates/trek-app/tests/designs.rs`.
