---
name: Trek's web remote
description: "Trek on an Android phone's browser (trekdesktop.com/remote/): the app's own look at phone size, Night or Paper. It is the app, not the website, so this file is its record and site/DESIGN.md is the site's."
colors:
  bg: "#0A101C"
  sidebar: "#0E1524"
  surface: "#131B2C"
  raised: "#192336"
  hover: "#1B273B"
  border: "#223049"
  border-soft: "#182234"
  fg: "#E3E8F2"
  fg-strong: "#EDF0F7"
  muted: "#8A97B0"
  ember: "#FF7A3D"
  ember-hover: "#FF8A52"
  on-ember: "#1D1A2C"
  working: "#7DB3FF"
  danger: "#D93A3F"
  plan: "#8B8CFF"
  done: "#3FCF8E"
  failed: "#FF5A5F"
  sky: "#5AA9FF"
  overlay: "#03060E"
  on-project: "#0E0F14"
  bg-paper: "#FFFFFF"
  sidebar-paper: "#F4F6FA"
  surface-paper: "#EFF2F7"
  hover-paper: "#E9EDF3"
  border-paper: "#E1E6EE"
  border-soft-paper: "#E6EAF1"
  fg-paper: "#171B24"
  muted-paper: "#5F6880"
  ember-paper: "#EE5A24"
  ember-hover-paper: "#F26A37"
  on-ember-paper: "#1F1714"
  ember-ink-paper: "#C23F0F"
  working-paper: "#2563C9"
  plan-paper: "#5B5BD6"
  done-paper: "#177D4E"
  failed-paper: "#CC343A"
  sky-paper: "#2B6CC4"
  knob: "#FFFFFF"
  shade: "#000000"
  series-pink: "#F472B6"
  series-teal: "#2DD4BF"
  series-violet: "#A78BFA"
  series-pink-paper: "#DB2777"
  series-teal-paper: "#0F766E"
  series-violet-paper: "#7C3AED"
  context-system: "#9A9AA2"
  context-mcp: "#A77BF0"
  context-skills: "#F472B6"
  context-messages: "#5B92F2"
  context-other: "#6BC4A6"
  note-red: "#EF4444"
  note-highlight: "#FACC15"
  media-ground: "#26262B"
  media-ground-deep: "#111113"
  media-control: "#28282C"
  window-close: "#FF5F57"
  window-minimise: "#FEBC2E"
  window-zoom: "#28C840"
typography:
  welcome:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "27px"
    fontWeight: 750
    lineHeight: 1.15
  figure:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "24px"
    fontWeight: 650
  screen-title:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "21px"
    fontWeight: 650
  tile-figure:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "19px"
    fontWeight: 650
  bar-title:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "17px"
    fontWeight: 650
  field:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.4
  conversation:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "15.5px"
    fontWeight: 400
    lineHeight: 1.45
  text:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.45
  detail:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "14px"
    fontWeight: 400
  small:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "13px"
    fontWeight: 400
  caption:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "12px"
    fontWeight: 400
  mark:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', sans-serif"
    fontSize: "11px"
    fontWeight: 650
  code:
    fontFamily: "'JetBrains Mono', ui-monospace, 'SF Mono', Menlo, Consolas, monospace"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.5
  formula:
    fontFamily: "KaTeX_Main, KaTeX_Math, KaTeX_AMS, KaTeX_Caligraphic, KaTeX_Fraktur, KaTeX_SansSerif, KaTeX_Script, KaTeX_Typewriter, KaTeX_Size1, KaTeX_Size2, KaTeX_Size3, KaTeX_Size4, serif"
    fontSize: "1.21em"
    fontWeight: 400
rounded:
  mark: "3px"
  cell: "4px"
  code: "5px"
  tile: "6px"
  small: "8px"
  control: "10px"
  card: "12px"
  panel: "14px"
  sheet: "18px"
  composer: "22px"
  tablet: "24px"
  phone-screen: "30px"
  phone: "38px"
  full: "999px"
spacing:
  row: "16px"
  touch: "44px"
components:
  button-primary:
    backgroundColor: "{colors.ember}"
    textColor: "{colors.on-ember}"
    rounded: "{rounded.card}"
    height: "44px"
  button:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.fg-strong}"
    rounded: "{rounded.card}"
    height: "44px"
  chip:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.fg}"
    typography: "{typography.small}"
    rounded: "{rounded.full}"
    height: "30px"
  badge:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.muted}"
    typography: "{typography.mark}"
    rounded: "{rounded.control}"
  composer:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.fg-strong}"
    typography: "{typography.field}"
    rounded: "{rounded.composer}"
---

# Design System: Trek's web remote

## Overview

The remote is Trek at phone size: the thread list, a thread and its composer, and the computer's
settings, notes and Git. It looks as the iPhone app does, which looks as the app on the computer
does. It isn't a page of the website, so none of "Ask" (`site/DESIGN.md`) applies here: no serif
headlines, no question bubbles as design, no capture frames.

Night when the phone is dark, Paper when it's light, or the one Settings picks. "Match my
computer" draws it in the theme the computer has on: the theme's colours, faces, text sizes and
corners take the place of the tokens here (`js/look-mac.js`), and nothing else changes.

## Colors

`docs/COLOUR.md` holds the meaning of each colour, in every Trek app, and its tests. In short:
ember is what needs the user, and Send; blue is work in progress, and it moves; a red ring is what
broke; green is done and unseen; a warning that can wait is ink. The tokens are the custom
properties at the top of `remote.css`; those without a suffix here are Night's, `-paper` Paper's.

A picture or a video sits on `media-ground`, dark in both modes as in any player, and the viewer's
round buttons are `media-control`. Four small sets are drawn data, not part of the interface, and
are the same as in the app:

- `series-*`: a chart's series after the status colours (`css/viz.css`).
- `context-*`: what fills the context window, by kind (`js/features/thread-extras.js`).
- `note-*`: the red and the highlighter a note's writer can pick (`crates/trek-app/src/notes.rs`).
- `window-*`: the three lights on a window an agent sketches, as macOS draws them.

## Typography

The phone's own face, JetBrains Mono for commands, paths and output, and KaTeX's own faces in a
formula (`vendor/katex`, kept as it ships). Text in an interface is
12 to 17 px; `conversation` is the thread, `field` is anything typed in (under 16 px a phone zooms
the page to it). `mark` is the floor: a badge, an axis, a count. Nothing that has to be read is
smaller. In-between sizes (12.5, 13.5, 14.5) are a step's own half size, for a denser row.

## Shape

Corners grow with the thing: 3 px for a swatch or a highlighted word, 4 for a chart's cell or bar,
5 for code in a line, 6 for a 20 to 26 px tile, 8 for a small button, 10 for a control or an icon
tile, 12 for a card, 14 for a panel, 18 for a sheet or a message, 22 for the composer. Whatever has
round ends (a chip, a meter, a switch) is `full`. A thing inside another takes the outer corner
less the gap between them. The phone and tablet an agent sketches have a device's own corners.

## Motion

Motion says something is happening now: `working` is a dot that breathes or a small ring that
turns, a dot pulses while it connects, a chart's placeholder has a soft light pass over it until the chart is drawn. Sheets rise
and fade in. Under Reduce Motion none of it moves.
