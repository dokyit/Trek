# Colour

Each colour has one meaning, everywhere: the Mac, Windows and Linux app, the iPhone app, and the
phone's web remote. The site keeps its own page (`site/DESIGN.md`) and shares ember with the app.

**Ember means "needs you".** A thread waiting on the user (an approval, a question, a plan to
review, a secret asked for, a turn a quit cut off) wears ember wherever it shows: its dot in the
sidebar and the Inbox, the composer's waiting pill, its tab's glyph, the cards that ask
(an approval, a question, a plan, a secret), the menu bar or tray icon's dot, the phone's Needs you block, badges and Live Activity.
Ember also fills **Send** and the actions on what needs you: Allow, "Approve and start", Keep all,
and the first button of the card over the composer that asks for a system permission a feature
needs ("Allow Screen Recording"): an agent's work waits on it. The rest of a first run's main
steps (Get started, Download) wear it too. Nothing else is ember, and nothing else is orange or
amber: the browser's own prompts (a site's permission, a passkey) are the browser asking, not an
agent waiting, and wear the accent. A button that starts something new (the phone's New thread)
is ink, so it never competes with a row that needs the user.

**Every other main button is the theme's accent, and so is a switch that's on.** Commit, Save,
Rename, Send feedback and the like, a switch, a ticked box and a picked radio wear the theme's
accent; Trek's own themes have none, so there they wear Harbour's blue, the working blue standing
still. On is told from off by more than colour: an on switch is a filled track with its knob at
the right, an off one a grey track with its knob at the left.

**Working is blue and moves.** A thread at work shows a turning loader in blue, its clock and its
"Working" or "Running…" words in blue, the menu bar and tray glyph blink with a blue dot, and the
phone's dot breathes in blue. Blue is far from ember and red for every reader, colour-blind ones
included (the tests check it), and the motion says it as well.

**Red is what broke, and it's a ring.** A failed turn or failing checks show a red ring where the
other states show a dot. Ember and red are close for blue-blind (tritan) readers, so the shape
tells them apart too. Emerald is for what's done and unseen. A button's or a menu item's words are
red as well when what it removes is gone for good, out of reach of Trek and of the system's Trash;
what can be undone stays plain. Those words say what goes, and are never a ring or a dot.

**There is no amber.** A warning that doesn't need the user yet (a context window three quarters
full, usage past 80%, a missing worktree folder, conflicts on a pull request, a paused turn at a
usage limit) is the ink, with its words or icon saying what it is.

**Each project has a colour of its own.** Its badge is a solid tile in that colour with its two
letters or icon on it, and its folders take the colour wherever they're named. The colour comes
from the project's name: one of five hues (teal 175°, green 145°, magenta 300°, rose 335°, violet
272°), all clear of ember, amber, red and the working blue. The user can choose another in the
project's settings (those five, plus sky 200° and blue 222°). The Mac and the phone pick the same
hue for the same name (`trek_remote::protocol::project_hue`).

**Night is navy, Paper is cool white.** Trek's own surfaces carry a little blue, so the window
isn't grey even when nothing is happening.

## Values

| Token | Paper (light) | Night (dark) |
| --- | --- | --- |
| ember | `#EE5A24` | `#FF7A3D` |
| ember under the pointer | `#F26A37` | `#FF8A52` |
| text on ember | `#1F1714` | `#1D1A2C` |
| **ember-ink**: ember as words and links | `#C23F0F` | `#FF7A3D` |
| **working** | `#2563C9` | `#7DB3FF` |
| main button, a switch that's on (Trek's own themes) | `#2563C9` | `#7DB3FF` |
| the same under the pointer | `#2F6FD6` | `#94C1FF` |
| text on it | `#FFFFFF` | `#0A101C` |
| failed (red) | `#CC343A` | `#FF5A5F` |
| done (emerald) | `#177D4E` | `#3FCF8E` |
| project badge | `hsl(h 50% 42%)`, `34%` for 90°–190° | `hsl(h 45% 60%)` |
| letters on a project badge | `#FFFFFF` | `#0E0F14` |
| window | `#FFFFFF` | `#0A101C` |
| sidebar | `#F4F6FA` | `#0E1524` |
| surface | `#EFF2F7` | `#131B2C` |
| raised | `#FFFFFF` | `#192336` |
| border | `#E1E6EE` | `#223049` |
| text | `#171B24` | `#E3E8F2` |
| muted text | `#5F6880` | `#8A97B0` |

The ember values come from the site's page (`site/DESIGN.md`). The surfaces are the theme file's
(`crates/trek-assets/assets/themes/trek.json`); every grey in it leans navy in Night and cool in
Paper.

**ember-ink.** Paper's ember is about 3:1 on Paper's surfaces, short of WCAG AA for body text. So
ember as words ("Interrupted", "Keep file") and links take a deeper shade of the same hue,
`#C23F0F`: 4.7:1 on the darkest Paper surface. Night's ember reads as it is (6:1 and up). Dots,
marks and icons take plain ember. Text on an ember fill is dark in both modes (5.1:1 on Paper,
6.6:1 on Night). White on ember is under AA in both modes and is never used.

**Working** is 5:1 and up as words on every Paper surface and 7:1 and up on Night's. The closest
it comes to ember, red or emerald for any reader is about 18 ΔE (CIELAB distance), against
emerald; ember and red are 60 ΔE or more away.

**Project badges** carry their letters at 4.5:1 or better and stand 3:1 or better against the
sidebar, in both modes. The hues a name picks stay at least 23 ΔE from ember and 13 ΔE from red
for any reader.

## Themes

Every theme, built-in or the user's, keeps the values above for "needs you", Send, working and
failed. A theme's `accent` tints links, selection, what's chosen (a picked answer, the active
tab's line), the main button and a switch that's on; without one, Trek's own themes draw the main
button and what's switched on in Harbour's blue and the rest in the ink. A built-in
theme never picks an orange or amber accent, which would read as ember (Journal's is olive,
Alpenglow's is alpenglow pink); one that wants warmth takes ember's own values. Chart series and
project colours leave out orange and amber.

## Where it lives

- Desktop (Mac, Windows, Linux): `crates/trek-palette` (`needs_you`, `needs_you_text`, `send`,
  `working`, `failed`, `PROJECT_HUES`, `project_rgb`, `caution`, `accent`) and the theme file
  `crates/trek-assets/assets/themes/trek.json`. The menu bar and tray glyphs come from
  `assets/brand/menubar-*.svg` (run `script/windows-icons.py --glyphs` to regenerate them): idle
  is a template the menu bar tints, while working (blue dot) and needs-you (ember dot) are drawn
  for each bar.
- iPhone: `ios/Trek/Design/Looks.swift` and `Theme.swift` (`Trek.needsYou`, `Trek.working`,
  `Trek.failed`, `ProjectColor`, `FailedRing`).
- Web remote: `site/remote/remote.css` (`--ember`, `--ember-ink`, `--needs-you`, `--working`,
  `--failed`, `--caution`) and `js/ui.js` (`hueColor`).
- Site: `site/DESIGN.md`.

## Tests

- `trek-palette` checks:
  - its values against `site/DESIGN.md` and the theme file;
  - that Night's greys are navy and Paper's cool;
  - the contrast of ember, working and status text;
  - the project badges' letters and edges;
  - the colour-blind distance of working and of the project hues from ember and red;
  - that no chart series is ember.
- trek-app's `ui` tests check that the Mac and the phone protocol pick from one list of hues.
- `trek-core`'s themes test refuses a built-in orange accent that isn't ember.
- `LookTests` checks that no look changes ember, and Trek's own surfaces.
- `ThreadsHomeTests` checks that a failed thread is a ring.

State is never colour alone: each mark is named for screen readers ("Needs you", "Working",
"Failed", "Plan to review").
