---
name: trekdesktop.com
description: "Trek desktop, shown through real, interactive Paper and Night captures."
colors:
  bg: "#F4F6FA"
  win: "#FFFFFF"
  surface: "#EDF0F6"
  raised: "#FFFFFF"
  bd: "#E1E6EE"
  bd-2: "#CDD5E1"
  ink: "#171B24"
  ink-2: "#566078"
  ember: "#EE5A24"
  ember-hover: "#F26A37"
  ember-ink: "#B73A0B"
  on-ember: "#1F1714"
  work: "#2563C9"
  done: "#177D4E"
  shade: "#171B24"
  bg-night: "#0E1522"
  win-night: "#0A101C"
  surface-night: "#172033"
  raised-night: "#1A2438"
  bd-night: "#223049"
  bd-2-night: "#33456A"
  ink-night: "#E3E8F2"
  ink-2-night: "#9AA6BD"
  ember-night: "#FF7A3D"
  ember-hover-night: "#FF8A52"
  ember-ink-night: "#FF8F5A"
  on-ember-night: "#1D1A2C"
  work-night: "#7DB3FF"
  done-night: "#45D394"
  shade-night: "#000000"
  app-muted: "#5F6880"
  app-muted-night: "#8A97B0"
typography:
  hero:
    fontSize: "clamp(24px, 7.8vw, 64px)"
    fontWeight: 600
    lineHeight: 1.1
  title:
    fontSize: "clamp(32px, 4vw, 48px)"
    fontWeight: 600
  manual-title:
    fontSize: "36px"
    fontWeight: 600
  section:
    fontSize: "24px"
    fontWeight: 600
  pick-title:
    fontSize: "20px"
    fontWeight: 600
  body:
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.55
  matrix-head:
    fontSize: "16px"
    fontWeight: 600
  figure:
    fontSize: "14px"
    fontWeight: 400
  code:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "14px"
    fontWeight: 400
rounded:
  stroke: "1px"
  tag: "5px"
  focus: "6px"
  bubble-tail: "6px"
  copy: "8px"
  key: "10px"
  crop: "12px"
  button: "14px"
  column: "12px"
  card: "16px"
  bubble: "18px 18px 6px 18px"
spacing:
  gutter: "clamp(20px, 4.4vw, 64px)"
  thread-pad: "clamp(24px, 5vw, 72px)"
  outline: "232px"
  wide: "1260px"
  thread: "1440px"
  card: "468px"
components:
  question:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.bubble}"
  waiting-card:
    backgroundColor: "{colors.win}"
    textColor: "{colors.ink}"
    rounded: "{rounded.card}"
    width: "468px"
  button-ember:
    backgroundColor: "{colors.ember}"
    textColor: "{colors.on-ember}"
    rounded: "{rounded.button}"
    height: "56px"
  button-done:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.win}"
    rounded: "{rounded.button}"
    height: "56px"
  sidebar-waiting:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    rounded: "{rounded.key}"
  matrix-trek-column:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    typography: "{typography.matrix-head}"
    rounded: "{rounded.column}"
  mark:
    textColor: "{colors.ink}"
    size: "16px"
  bar-trek:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.ink}"
    typography: "{typography.figure}"
    height: "14px"
  bar-other:
    backgroundColor: "{colors.ink-2}"
    textColor: "{colors.ink}"
    typography: "{typography.figure}"
    height: "14px"
  pick-card:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    typography: "{typography.pick-title}"
    rounded: "{rounded.card}"
    padding: "24px 26px 22px"
  pick-card-trek:
    backgroundColor: "{colors.win}"
    textColor: "{colors.ink}"
    typography: "{typography.pick-title}"
    rounded: "{rounded.card}"
    padding: "24px 26px 22px"
---

# Design System: trekdesktop.com

## Overview

Centre the two-line headline above the system selector, download and real desktop window. The three agent icons beside “side by side” link to the supported agents. Use the same icons and tile colours there. Keep one quiet ground in Paper or Night. Use the masthead and footer for the mark. Ask the owner before removing any Don't.

Use real 2x captures at their native logical size. Position keyboard-accessible controls over the matching pixels. Keep the capture visible without script and skip motion when requested. The four steps advance while the window is in view. Hover and keyboard focus pause it. With reduced motion the Inbox waits for a click.

The opening Inbox link jumps to the illustrated letter tray before the phone section.
Two paper slips lead to separate example threads. Keep the tray still while the reader
decides, show the outcome beside the project and leave the other two projects working.
Loop the paired computer, review and Inbox examples while visible. Pause on the result before
starting over. Leave decisions to the reader once they open a thread. With reduced motion
the first and last wait for input, and the review shows its three steps at once. Without script, show both requests and the link to the Inbox guide.

## Colors

Use the app’s Paper and Night tokens above. Keep text and links in ink. Use the quieter ink for secondary text. Ember belongs to the download and to requests waiting for an answer. Use blue to show focus and work in progress.

## Reading system

Use the system face for the wordmark, every heading and body text, on the home page as on every other, and JetBrains Mono
for code. Set text at 400. Use 600 for headings, row labels, current links and the few words a
reader needs to find a control. A supporting sentence should read in regular ink. Reserve secondary
ink for metadata, captions and navigation. Keep both inks at AA contrast on all three surfaces.

- Use 14px for notes, code and navigation, 16px for paragraphs and tables, 20px for subheads
  and 24px for section heads. Keep reading columns within 68ch.
- Docs titles and product headings reach 36px, page titles 48px and the centred opening 64px.
- Space reading content in multiples of 4px. Use 8px within groups, 12–16px between a heading
  and its text, 16px between paragraphs, 24–32px around groups and 40–64px between sections.
- Draw each divider once, with a 1px `bd` rule. When a list follows a page header, the
  header supplies the first rule. Keep the stronger outline for controls and focus.

## Navigation

The wordmark goes home. The header and phone menu list Features, Compare, Docs and Support in that order.
Keep Download visible beside them. Underline the current page and give it a heavier label.
Compare includes the app rankings and alternatives. Docs covers Trek and the step-by-step
Guides group at the end of the sidebar. Contact support follows the guides. Keep the original
article URLs so existing links open the same instructions.

On reading pages the outline sits beside the text. Wide comparisons put the links in a row above
the table. On narrow screens the current section opens the list. Keep native fragment links and
leave room for sticky bars. An inset line and a heavier label identify the current section.

Docs use a 216px page list, a reading column and a 208px outline. Below 1000px the page list
opens from the masthead. Search matches section text locally. Keep code selectable, put Copy next
to it when script is available and end with the neighbouring pages in reading order.

### The compare pages
Start with the title and introduction, then the feature matrix, measurements and two pick cards.
Follow the desktop example with similarities and differences, questions, sources and links to
the other comparisons.
Their words live in `script/site/ask/content/*.md`, their facts and numbers in
`script/site/ask/compare_data.json`, drawn by `script/site/ask/viz.py`.

The /compare/ hub has one matrix of eleven apps (dots only, each column's name a link to its page),
memory and agent-count charts across the apps, and "Trek's own" charts: launch time, and memory
with 10 Claude Code threads at rest. /worktrees/ has its own matrix and three pick cards. Every
number comes from a cited source (the benchmark branch, `docs/PERFORMANCE.md`, a pull request, a
README). None is invented.

### The matrix
A real table, one row per question and one column per app, Trek's first. Each cell is a mark, its
word for a reader ("Yes", "Partly", "No", "Not stated") and a short note. Heads in the text face
(`matrix-head`) over a `bd` rule. Give both products 16px of inset from the left edge of
their column. The compact hub centres each mark. Trek's column sits on `bg`, its top
and bottom corners 12 px. The full table of facts with sources is folded beneath it in a `details`,
"Every fact in words, with its source". On a phone a row becomes its label across the width with
one cell per app under it. The hub's matrix scrolls sideways instead, its row names sticky.

### The mark
A 16 px shape, so it reads without colour: a filled dot for yes, a half dot for partly, a ring for
no, a dash for not stated or up to the agent. Yes and partly in `ink`, no and not stated in
`ink-2`. A key under the matrix names all four.

### The bar chart
A small chart that is a real table: the row's name, then its bar with the value at its end. The bar
is an SVG whose width attribute is a share of the cell, since the CSP allows no inline style. 14 px
tall, corners 3. Trek's row is `ink` and its name bold; the others `ink-2` at 42%. Values in
tabular figures. A title (`chart-title`) and what the number means over a `bd` rule, then a note
under it with its sources. Charts sit side by side, at least 340 px each.

### The pick cards
Two cards side by side: "Pick <other> if you want" on `bg` with a `bd-2` edge, then "Pick Trek if
you want" on `win` with a 1.5 px `ink` edge. Corners 16 px. Each is a short list with check marks
drawn in `ink` (its stroke's end rounded 1 px, as the plus's are), and the reasons with their
sources folded in "Why, with sources" at its foot. Cards in a reading page's row, as on
/worktrees/, take the smaller `pick-title-row`.

### Buttons
The ember button (56 px, corners 14) is the one main action, and after a yes it turns `ink`.
Keys are 38 to 40 px with corners 10; copy buttons 30 px with corners 8. Hover only where there
is a hover. A link in focus has a 2 px `ink` ring with corners 6, as a row of the explorable window has.

## Motion

The selected system slides into place and threads crossfade. The demo uses four clickable dots
and a caption. Advance every 2.8 seconds and hold the last frame for 4.4 seconds. On hover the
icons spread apart and the phone captures straighten for reading. Skip motion for reduced motion.
Keep every install route available with script off.

### Don't
- Don't draw anything outdoors (hills, trails, mountains), and don't use the mark as scenery: it
  is in the sidebar and the footer only.
- Don't put a pill or label above a headline, or a second colour inside one.
- Don't use a decorative face for reading text or headings.
- Don't repeat a title as a question above it.
- Don't colour a mark or a bar ember or green, or tell a mark only by its colour.
- Don't show a picture of the app that isn't a real capture.
- Don't load type, script or pictures from another domain; the only request elsewhere is the
  release API, for the download.
- Don't add trackers, analytics or cookies.
