## Notes: the editor and its toolbar

note-color-red = Red
note-color-orange = Orange
note-color-yellow = Yellow
note-color-purple = Purple
note-color-pink = Pink
note-bold-tip = Bold (⌘B)
note-italic-tip = Italic (⌘I)
note-underline-tip = Underline (⌘U)
note-strike-tip = Strikethrough (⌘⇧X)
note-heading-tip = Heading (⌘⌥1)
note-subheading-tip = Subheading (⌘⌥2)
note-bullets-tip = Bullet list (⌘⇧8)
note-numbers-tip = Numbered list (⌘⇧7)
note-checklist-tip = Checklist (⌘⇧9) · tick with ⌘↩
note-quote-tip = Quote (⌘⇧.)
note-code-tip = Code (⌘E)
note-placeholder = Jot something down… Markdown works
note-search = Search notes
note-not-saved-open = Couldn't save the note: { $error }. It stays open until it saves.
note-not-made = Couldn't make a note: { $error }
note-not-deleted = Couldn't delete the note: { $error }
note-deleted = Deleted “{ $title }”
note-not-saved-again = Couldn't save the note: { $error }. Trying again.
note-not-added = Couldn't add { $file }: { $error }
note-text-color = Text colour
note-highlight = Highlight
note-colors-tip = Colour and highlight
note-undo-tip = Undo (⌘Z)
note-redo-tip = Redo (⇧⌘Z)
note-more-tip = More formatting
note-attach-tip = Attach photos, videos or files… (or paste or drop them on the note)
note-delete-tip = Delete note
note-mode-write = Write
note-mode-split = Split
note-mode-preview = Preview
note-mode-split-tip = Split: writing beside how it reads
note-editor-label = Note
note-preview-empty = Nothing to show yet.

## Notes: the list

note-folder-tip = Show the notes folder
note-new-tip = New note (⌘N)
note-list-empty = No notes yet. Start typing, or press ⌘N.
note-search-none = No note has “{ $query }”.
note-untitled = Untitled

## Notes: images and files in the preview

note-image-loading = Loading image…
note-image-not-loaded = Couldn't load this image
note-file-missing = File not found

## Long pictures

long-picture-see-all = See all
long-picture-unnamed = Picture
long-picture-label = { $name }, long picture. Only its top shows here; open it to see all of it

## Paper: the card of the frames an agent drew

paper-card-open = Open in Paper
paper-card-frame = Frame
paper-card-loading = Getting the frames from Paper…
paper-card-not-said = Paper didn't say which frames changed. { $why }
paper-card-no-frame = What it changed isn't on a frame of its own.
paper-card-no-pictures = No pictures: { $why }

## Paper: why it couldn't be read

paper-not-reached = Paper isn't reached from this run.
paper-other-server = Something else answers where Paper's server lives.
paper-open-a-file = Open a file in Paper first.
paper-selection-summary = { $count ->
    [0] { $file }, nothing selected
    [one] 1 layer in { $file }
   *[other] { $count } layers in { $file }
}

## Photos from the Photos library

photos-not-copied = it couldn't be copied out of Photos
photos-no-free-name = { $folder } has no free name for it
photos-a-video = a video
photos-a-photo = a photo
photos-offered-as = Photos offered it as { $types }
photos-not-handed = Photos didn't hand it over

## Videos an agent watched

video-cleared = The video and its frames were cleared from the cache.
video-frame-at = Frame at { $time }
video-no-frames = (no frames: the video had no picture, or they were cleared)
video-frames-seen = { $count ->
    [one] The frame the agent saw
   *[other] The { $count } frames the agent saw
}

## Themes

theme-no-such-look = there's no such look
theme-look-built-in = a built-in look can't be deleted
theme-look-of-plugin = it's a plugin's look: delete the plugin
theme-look-not-deleted = couldn't delete { $file }: { $error }
theme-not-loaded-why = Theme { $name } wasn't loaded: { $why }
theme-not-loaded = { $name } wasn't loaded
theme-files-in = Your own themes, and ones your agents make, are files in
theme-about-trek = Night and Paper, as Trek comes.
theme-about-console = Every word in monospace, square corners, phosphor green on soft black.
theme-about-journal = Warm paper, the conversation set in a serif, olive-ink accents.
theme-about-alpenglow = Sunrise on the Matterhorn behind the chat, dusk-blue chrome, an alpenglow-pink accent.

## Visualizations: the card

viz-drawing = Drawing…
viz-copy-table-tip = Copy as Markdown table
viz-table-copied = Table copied
viz-copy-json-tip = Copy data as JSON
viz-json-copied = Visualization data copied
viz-copy-csv-tip = Copy as CSV
viz-csv-copied = CSV copied
viz-view-chart = Chart
viz-show-chart-tip = Show the chart
viz-show-data-tip = Show the values as a table

## Visualizations: what each kind is called

viz-kind-bar = Bar chart
viz-kind-line = Line chart
viz-kind-donut = Donut chart
viz-kind-stats = Figures
viz-kind-table = Table
viz-kind-heatmap = Heatmap
viz-kind-treemap = Treemap
viz-kind-timeline = Timeline
viz-kind-flow = Flow
viz-kind-layers = Layers
viz-kind-mockup = Mockup
viz-kind-text = Text

## Visualizations: the columns of their data

viz-column-label = Label
viz-column-value = Value
viz-column-part = Part
viz-column-share = Share
viz-column-figure = Figure
viz-column-change = Change
viz-column-item = Item
viz-column-weight = Weight
viz-column-event = Event
viz-column-lane = Lane
viz-column-start = Start
viz-column-end = End
viz-column-step = Step
viz-column-group = Group
viz-column-leads-to = Leads to
viz-column-detail = Detail
viz-column-layer = Layer
viz-column-contains = Contains

## Visualizations: what a screen reader says of one

viz-arriving = Visualization, being drawn
viz-arriving-titled = Visualization: { $title }, being drawn
viz-pending-titled = Visualization being drawn: { $title }
viz-pending = Visualization being drawn
viz-described = Visualization: { $what }
viz-device-phone = phone frame
viz-device-browser = browser frame
viz-device-window = window frame
viz-device-tablet = tablet frame
viz-arrow-labelled = { $from } to { $to } ({ $label })
viz-arrow = { $from } to { $to }

## Visualizations: words in the drawing

viz-total = Total
viz-no-value = no value
viz-lane-other = Other
viz-others = { $count } others
viz-and-more = and { $count } more
viz-mockup-app = app

## Themes: what's wrong with a theme's file, after its name

theme-unreadable = couldn't be read: { $error }
theme-file-unnamed = its name needs a letter or a digit
theme-name-built-in = "{ $id }" is a built-in theme's name; give the file another name
theme-name-taken = another file is already the theme "{ $id }"
theme-none-called = there's no theme called "{ $id }" to switch to (a plugin's look is there once the plugin is on)
theme-line = line { $line }: { $what }
theme-other-format = format = { $format } isn't one this Trek reads (it reads format = { $known })
theme-name-length = name has to be 1 to 32 characters
theme-description-length = description has to be 120 characters or fewer
theme-not-a-colour = { $setting } = "{ $value }" isn't a colour; write "#RRGGBB" or "#RRGGBBAA"
theme-pack-not-a-colour = [hiker] pack = "{ $value }" isn't a colour
theme-no-such-colour = [{ $table }.kit] "{ $key }" isn't one of the kit's colours (the trek-theme skill lists them)
theme-out-of-range = { $setting } is { $value }; it must be from { $low } to { $high }
theme-mark-too-long = { $setting } = "{ $mark }": a mark is 1 to 3 characters
theme-hard-to-read = { $setting } #{ $colour } on window #{ $window } is { $contrast }:1; it needs at least { $least }:1 to be read
theme-hard-to-read-on-accent = { $setting } #{ $colour } on accent #{ $accent } is { $contrast }:1; it needs at least 3:1
theme-no-such-art = [background] art = "{ $art }" isn't one of Trek's pieces (the trek-theme skill lists them)
theme-art-name = [background] art = "{ $art }": built-in art is "builtin:<name>" or "builtin:<collection>/<name>", in lower case letters, digits and dashes
theme-art-not-built-in = [background] art: a built-in theme names built-in art
theme-art-missing = [background] art: there's no image at { $path }

## Visualizations: what a drawing left out or had to change

viz-note-showing = Showing { $shown } of { $total } { $what }
viz-note-showing-in = Showing { $shown } of { $total } items in “{ $name }”
viz-note-not-a-number = “{ $name }” isn’t a number: “{ $text }”
viz-note-no-value = “{ $name }” had no value
viz-note-no-values = “{ $name }” had no values
viz-note-unusable-bars = { $count ->
    [one] 1 bar had no usable value
   *[other] { $count } bars had no usable value
}
viz-note-unusable-parts = { $count ->
    [one] 1 part had no usable value
   *[other] { $count } parts had no usable value
}
viz-note-unusable-items = { $count ->
    [one] 1 item had no usable value
   *[other] { $count } items had no usable value
}
viz-note-figures-no-value = { $count ->
    [one] 1 figure had no value
   *[other] { $count } figures had no value
}
viz-note-cells-no-value = { $count ->
    [one] 1 cell had no value
   *[other] { $count } cells had no value
}
viz-note-points-no-value = { $count ->
    [one] 1 point had no value
   *[other] { $count } points had no value
}
viz-note-lines-no-values = { $count ->
    [one] 1 line had no values
   *[other] { $count } lines had no values
}
viz-note-points-no-label = { $count ->
    [one] 1 point had no x label
   *[other] { $count } points had no x label
}
viz-note-points-share-place = { $count ->
    [one] 1 point shares its place with another and isn’t shown
   *[other] { $count } points share their place with others and aren’t shown
}
viz-note-short-rows = { $count ->
    [one] 1 row had fewer cells than there are columns
   *[other] { $count } rows had fewer cells than there are columns
}
viz-note-zero = “{ $name }” is 0, so it has no tile
viz-note-zeros = { $count } items are 0, so they have no tile
viz-note-listed-units = Listed, because the values are in different units
viz-note-listed-times = Listed, because the times are in different units
viz-note-no-such-kind = Listed, because there’s no “{ $name }” picture
viz-note-values = Values: { $what }
viz-note-trend-not-drawn = The trend of “{ $name }” couldn’t be drawn
viz-note-trend-last = The trend of “{ $name }” shows its last { $count } values
viz-note-event-no-start = “{ $name }” had no start, so it isn’t shown
viz-note-events-no-start = { $count ->
    [one] 1 event had no start
   *[other] { $count } events had no start
}
viz-note-lanes = Its { $count } lanes aren’t shown
viz-note-event-off-axis = “{ $name }” isn’t shown: “{ $time }” isn’t on its axis
viz-note-events-off-axis = { $count } events aren’t on the axis
viz-note-end-first = “{ $name }” was written end first
viz-note-same-name = Two boxes are called “{ $name }”; its arrows are drawn to “{ $label }”
viz-note-arrow-one-end = An arrow names only one end: “{ $name }”
viz-note-arrows-one-end = { $count ->
    [one] 1 arrow didn’t name both ends
   *[other] { $count } arrows didn’t name both ends
}
viz-note-to-itself = “{ $name }” also leads to itself
viz-note-flat = Boxes nested too deep are drawn flat
viz-note-no-such-tab = “{ $name }” isn’t one of its tabs
viz-note-toggle = “{ $name }” is neither on nor off: “{ $text }”
viz-note-progress = A progress bar had no percentage
viz-note-placeholders = Pictures in a mockup are placeholders
viz-note-beginning = Only the beginning is shown
viz-note-cut-off = Cut off partway, so the end is missing
viz-note-too-deep = What was nested too deep isn’t shown
viz-note-more-text = There was more text around it
viz-note-not-shown = Not shown: { $names }
viz-note-name = “{ $name }”
viz-note-more = { $count } more
viz-note-left-out = { $count } other things were left out
viz-note-empty = This block is empty
viz-note-no-data = This block has no data
