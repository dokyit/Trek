# Basecamp and Notes

## What it does

Basecamp is Trek's analytics page: what's running and what needs you (a live strip), "Needs you" and "Needs review", then the range's work (Today, Week, Month, All, or Custom days picked with steppers): totals; agent time, tokens, API cost or turns over time, stacked by agent; tables by agent, model and project (a share bar under each name), paired machines, the longest and costliest threads; how the work went (turns finished, failed and stopped, average and longest turn, sub-agents, files and lines changed, pull requests opened and merged from Trek's PR cards, tool calls by kind); you and your agents (how long agents waited on you, approvals allowed and denied, a weekday-by-hour map of your prompts, streaks, active days); and each signed-in plan's limits with resets, plus the cache-read share. A click on any figure, bar, row or heatmap cell opens a drawer of the threads behind it (Esc closes it). Colours: the chart series for agents and the heatmap, red for failed, ink for the rest; ember only for what needs you. Notes is a persistent Markdown scratchpad with editing history, links, pictures, videos and files.

What Basecamp's figures count (`trek_core::basecamp`, checked by hand in `tests/basecamp.rs` `every_figure_basecamp_shows_adds_up_from_the_store`): days are local calendar days, weeks run from Monday, all time from the day of the first prompt, turn or report. **Threads**: the user's threads (not sub-agents or editor chats) with a prompt, a finished turn or a token report in the range, archived ones included; sessions an import set aside are not. **Turns**: turns that ended (or failed or were stopped) in the range, sub-agents' included; a running turn counts once it ends. **Failures**: turns that failed in the range, with the share of turns under the figure ("1.7% of turns"); a turn Trek recovered (`workspace/recover.rs`) isn't one, nor is a stop ("Interrupted", work stopped as Trek closed), however an older Trek recorded it. Each stop keeps what it ended on (`turn_stops.reason`; ones from before it was kept get the nearest error or notice in their transcript once), and the drawer lists each thread's reasons in red, most frequent first, the whole of each in its tooltip. The tokens tile's line says how much of the work its figure covers, never the cost (the API cost tile beside it has that). **Agent time**: the part of those turns that ran inside the range (a turn from 23:30 to 00:30 gives today 30 minutes). **Tokens**: input, output, cache reads and cache writes as the agents reported them; an imported Claude Code session counts its sub-agents' files and not a fork's copy of its original. **API cost**: those tokens at API prices (the agent's own figure where it gave one), not what a plan charges. **Tool calls, lines, files, pull requests**: from Trek's stored transcripts only (an imported session not continued here has none), each call dated by the prompt that started its turn; lines from Trek's per-call line counts; a pull request counts when its card was opened and merged. **Waited on you / Approvals**: recorded as each question, approval, plan or secret is answered (`waits` table, from this release on). Every figure is a sum of per-thread `insights::ThreadStats`, and the drawer lists the threads whose part isn't zero. **Needs you**: what the sidebar's Inbox counts as needing you (a request, a failure not settled, a sub-agent waiting, shown once as its parent, and an idle thread whose pull request's checks fail, read or not). **Needs review**: unread, finished threads in the Inbox or Pinned (a thread paused at its limit shows with its reset time).

## Reach it as a user

Choose **Basecamp** or **Notes** at the top of the sidebar (⌘⇧H and ⌘⇧J). In Basecamp choose Today, Week, or All and mark items read. Type directly in Notes.

Photos, videos and files go into a note by pasting (⌘V with a screenshot or files copied in Finder), dropping files on the note, or the toolbar's **Attach** (paperclip icon, after the colour palette). Anything that isn't a picture (a video, a PDF) is kept in `attachments/` the same way, by content hash with its extension, and linked by its name as `[name](attachments/<hash>.<ext>)`: the preview shows a file chip, Write a tile with its icon, type and size, and a click opens Quick Look. A video (`.mp4`, `.m4v`, `.mov`, `.webm`) on a line of its own plays in place in the preview: a card (the interactive-artifacts web view, `artifact/`) with the engine's own player, still until played, as tall as the video (160–720 px), with Open (default app) and Expand; its file is served in pieces as the player asks (`ide::preview::serve`) under a policy that loads nothing else. With Settings › General › Interactive artifacts off it stays a chip. The card is a native view, so `screenshot` shows it without the picture: capture the window with `screencapture -R` as the interactive-artifacts page describes. PNG, JPEG, GIF, WebP and SVG are kept as they are; HEIC, TIFF and BMP become a PNG copy (macOS `sips`). Each is stored in the notes folder's `attachments/` under a content hash and linked as `![alt](attachments/<hash>.<ext>)` on a line of its own at the cursor. Split and Preview draw them fit to the preview's width (a 144-dpi retina screenshot at its on-screen size; SVGs at the window's scale); Write shows a strip of tiles under the text. A click opens Trek's image viewer (←/→ through the note's pictures). `https:` images (fetched by Trek for notes only; GPUI's desktop default has no HTTP client, and answers still don't load web images) and paths elsewhere on disk show too; a missing or unreadable one is a dashed placeholder saying so. Deleting a note moves it to `Deleted/` and its pictures to `Deleted/attachments/` (copied instead when another note still shows them).

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev open basecamp
./.agents/skills/verify-trek/scripts/trek-dev control basecamp-demo        # five weeks of made-up work, plan limits
./.agents/skills/verify-trek/scripts/trek-dev control range week          # today|week|month|all|custom:2026-11-01..2026-11-14
./.agents/skills/verify-trek/scripts/trek-dev control metric cost         # time|tokens|cost|turns
./.agents/skills/verify-trek/scripts/trek-dev control pick failed         # the drawer: all|failed|finished|stopped|waited|approvals|subagents|lines|prs|cached|none
./.agents/skills/verify-trek/scripts/trek-dev control scroll basecamp-totals 1000
./.agents/skills/verify-trek/scripts/trek-dev screenshot basecamp-week
./.agents/skills/verify-trek/scripts/trek-dev open notes
./.agents/skills/verify-trek/scripts/trek-dev screenshot notes
```

The CLI can route and change Basecamp’s range. Notes take raw shot-driver commands (`control` passes them through): `note text <markdown>` sets the note on screen (`\n` for new lines; starts a note when there is none), `note image <abs-path>…` (or `note attach …`; paths without spaces) attaches files at the cursor as a drop does, and `note mode write|split|preview` switches the view.

```sh
./.agents/skills/verify-trek/scripts/trek-dev control note text "# Trip\nThe whiteboard:\n"
./.agents/skills/verify-trek/scripts/trek-dev control note image /tmp/whiteboard.png
./.agents/skills/verify-trek/scripts/trek-dev control note mode preview
./.agents/skills/verify-trek/scripts/trek-dev screenshot notes-image-preview
```

## Code

`crates/trek-app/src/basecamp.rs`, `notes.rs` (attaching: paste, drop, picker), `note_images.rs` (drawing them: preview plugin, Write strip, placeholders), `md.rs` (`md::note`), `sidebar.rs`; aggregation in `crates/trek-core/src/basecamp.rs` and `basecamp/insights.rs` (per-thread stats, picks, streaks; bench: `crates/trek-core/examples/basecamp_bench.rs`), tool calls and waits read in `store/usage.rs`, notes storage and images (`add_image`, `images`, `delete`) in `crates/trek-core/src/notes.rs`, paths in `paths.rs`. The phone gets a note's markdown as is (image links show as text there; no image data is sent).

## Verify

Basecamp headings/counts respond to range changes and open the selected work. Notes renders, accepts Markdown, supports undo/redo, and persists in the active data profile. A note with a picture shows it in Split and Preview (fit to width, proportions kept) and as a tile in Write, in both themes; a link to a missing file shows the placeholder.
