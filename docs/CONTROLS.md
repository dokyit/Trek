# Controls

How Trek's desktop app draws its buttons, fields, rows and cards. Colours have a page of their own
([COLOUR.md](COLOUR.md)).

One idea: **a control shows a shape only when it has something to say.** At rest it is its words.
Under the pointer, or with its menu open, it has a soft fill; when it's on, a firmer one. So in a
row at rest, the filled one is the one that's on.

## Corners

| Size | Where |
| --- | --- |
| 4 | Tags, check boxes, the chosen part of a segmented control |
| 6 | Every control and every row: buttons, fields, segmented controls, menu rows, tabs |
| 10 | Cards, menus, dialogs, the composer |
| Round | Status dots, avatars, colour swatches, radio buttons, a switch, a progress bar. Never a button |

Windows keeps its own: 4 for controls, 8 for cards (`crates/trek-app/src/fluent.rs`).

## Buttons

| Kind | When | In code |
| --- | --- | --- |
| Main | The one thing this view is for, one per view. The theme's accent (blue in Trek's own); ember only for Send and for what needs you | `.primary()` |
| Plain | An ordinary action in a page or card. A thin line, no fill | `.outline()` |
| Quiet | In a toolbar or the composer, and Cancel beside a main button. No shape at rest | `.ghost()` |
| Danger | Deletes or stops something for good | `.danger()` |
| Red words | Starts what deletes something for good (data, a saved key, a pairing), over a Plain or Quiet button's own shape. Plain when it can be had back: from the Trash, from Trek's archive, or added again in seconds. Not an × or a trash can alone | `.destructive()` |
| Link | Goes somewhere, inside a sentence | `.link()` |

Two heights: 24 beside other things (a settings row, a card's or a dialog's foot, the title bar),
28 for the composer's row, a menu's rows, tabs, and the one step of a page with nothing else on
it (an empty page, the welcome's steps, a Study card). An icon alone inside a row or a field takes
20, and the welcome's "Get started" is 44. No gradient, no light edge, no shadow. Only what floats
over the page casts a shadow: a menu, a dialog, the composer.

## The rest of the family

- **Text field:** the height and corner of the button beside it, and a thin line. A blue ring when
  it has the keyboard.
- **Segmented control** (`ui::segmented`): one, 24 high. A thin line round it, the chosen part
  filled. For one of a few, never a row of buttons with a blue one. Parts that can't be chosen now
  are dim (`ui::segmented_held`).
- **Tabs** (`ui::tab`): threads, the Browser's pages, open files, chats, terminals. Words, and the
  chosen one filled.
- **Row in a list** (`ui::chosen_place`): a soft fill under the pointer, a firmer one when it's
  open. A group of rows has no fill of its own.
- **Switch:** a flat track with a white knob; the theme's accent when on, grey when off. A theme
  whose colours would hide the knob or the track gets a deeper one.
- **Check box and radio button** (`ui::check_mark`, `ui::pick_mark`): an empty outline when off,
  filled when on.
- **Menu** (the kit's `PopupMenu`, `ui::menu_row`): corner 10, 28 from one row to the next, their corners 6.
  An item that deletes something for good has its icon and words in red (`PopupMenuItem::danger`).
- **Keyboard:** a ring on whatever has it.
- An empty check box, radio button or switch and the keyboard's ring are 3:1 or more against the
  page: off has to be seen too. The line round a button or a field is softer, as its words say
  what it is.
- **Grey words** are the muted ink whole (`muted_foreground`), 4.5:1 or more on the page. Only an
  icon, a rule or the words of a control that's off may be fainter.
- **Grey words on a chosen row** (`ui::muted_in`) are a step firmer than on the page.
- **A file's name:** its type's badge and its name, with no box round it.
- **A key** ("⌘K") is its letters, with no cap drawn round them.
- **A card that waits on the user** (`ui::needs_you_card`), an approval, a question, a plan or a
  secret, in a thread or in the editor: ember's line and a breath of it as its ground.
- **The Browser's questions** (`browser::bar`): a site's, an extension's, a passkey's or a
  password's, and an agent at work there, all in one bar under the toolbar. A web page and an
  extension's own page are not Trek's to style.
- **A question that comes up by itself** takes no click in its first 0.4 s
  (`ui::QUESTION_SETTLES`): it may have been meant for what stood there before.
- **An address** too long for its place loses its start, never its end: the end says whose site it is.
- **A heading** is in sentence case, never in capitals. A Settings page's name is a name ("Keyboard
  Shortcuts") and keeps the capitals it has wherever a sentence points to it.

## Type

| Size | Where |
| --- | --- |
| 20 | A page's title |
| 16 semibold | A dialog's title |
| 14 semibold | A section's or a card's heading (`ui::card_heading`) |
| 13 | A row's title (medium), and in grey what the row does |
| 13 / 12 | Words on a 28 / 24 control; 12 in the composer's row, so the message leads |
| 11 | Times, counts, captions |

28 is for the welcome and a bot's page.

## Room

2, 4, 6, 8, 12, 16, 24, 32 (`scale::space`): 2 between quiet controls in a row, 8 between controls
that have a shape; 6 between an icon and its word, 8 at a control's sides; 12 inside a card, 16
inside a dialog; 24 between cards, 32 between a page's sections.

A number that isn't a step says why on its line, `// scale: ok, under the words, past the mark`.

## The composer

Every control is an icon and its words, with no shape at rest. When room runs out, Consult and
Plan lose their words first and the access level last. **How** a message runs is in the box (+,
model, consult, access, plan); **where** it runs is the line under it (project, computer, Local or
Worktree, branch, changes), in one place at every width. When that line runs out of room its notes
go first, then the words an icon can stand for, then the count of changes; the names are the last
to be cut short, and are whole under the pointer.

A box to write to a bot in is the same box: `composer::look::message_box`. The side chat's and the
editor's is that box a step smaller, its controls 24.

## Tests

- `crates/trek-palette/src/scale.rs`: text sizes, corners, paddings and gaps written out in the
  app's code all come from the scale, and so do the theme's corner and text size and the kit's two
  control heights.
- `vendor/gpui-component/src/face.rs`: every control takes its look from one `Face`, a fill, an
  edge and an ink. There is nowhere to put a gradient or a shadow.
- `crates/trek-app/src/themes.rs`: a switch's knob and track show, on and off, and a Danger
  button's words and the red words of what deletes for good are 4.5:1, in every built-in look.
