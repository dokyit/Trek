# Settings: the navigation, each page's name and blurb, and the General page.

## Navigation

settings-title = Settings
settings-open-tooltip = Settings (⌘,)
settings-back = Back to threads
settings-palette-page = Settings: { $page }
settings-open-page = Open { $page }
settings-group-project = Project
settings-group-app = App
settings-group-agents = Agents
settings-group-your-data = Your Data
settings-group-trek = Trek

settings-page-project = Project
settings-page-get-set-up = Get Set Up
settings-page-general = General
settings-page-appearance = Appearance
settings-page-notifications = Notifications
settings-page-shortcuts = Keyboard Shortcuts
settings-page-snapshots = App Snapshots
settings-page-plugins = Plugins
settings-page-agents = Agents & Subscriptions
settings-page-models = Models
settings-page-permissions = Permissions
settings-page-skills = Skills
settings-page-connections = Connections
settings-page-tools = Tools
settings-page-passwords = Passwords & Keys
settings-page-mobile = Phone & Machines
settings-page-import = Import Threads
settings-page-updates = Updates
settings-page-privacy = Privacy
settings-page-about = About

## Each page's line under its name

settings-blurb-get-set-up = What's left of setting Trek up, in any order. None of it is needed to start a thread.
settings-blurb-general = What a new thread starts with, and how the composer behaves while an agent works.
settings-blurb-appearance = Theme, text size, background art and motion.
settings-blurb-notifications = How Trek tells you an agent finished or needs a decision.
settings-blurb-shortcuts = Every keyboard shortcut in Trek, each yours to change.
settings-blurb-snapshots = Screenshots you attach from the composer’s + menu or with ⌘⇧S.
settings-blurb-plugins = Looks, companions, sounds and screens of your own: Trek as you'd have it.
settings-blurb-agents = Trek runs each vendor's own agent with the login you already have, so your subscriptions just work. Trek never reads or stores those credentials.
settings-blurb-models = Models beyond the subscriptions in Agents: paid by the key, or running free on { -this-computer }.
settings-blurb-permissions = How much each agent may do without asking.
settings-blurb-skills = Instructions your agents can load on demand. Turn a skill off and every agent stops seeing it; turn it on to bring it back.
settings-blurb-connections = Other apps your agents can use. What's on here goes to every new thread.
settings-blurb-tools = { -os.kind ->
    [mac] Tools Trek gives your agents itself: computer use, the iOS Simulator, the browser, video and sub-agents.
    [windows] Tools Trek gives your agents itself: computer use, the browser, video and sub-agents.
   *[other] Tools Trek gives your agents itself: the browser, video and sub-agents.
}
settings-blurb-passwords = Where your passwords and keys are kept. Agents use them only with your yes.
settings-blurb-mobile = Keep your threads going from your phone: see what every agent is doing, answer approvals and questions, and steer or start work. The agents keep running on { -this-computer }.
settings-blurb-import = Trek reads, and never changes, the threads other agents keep on { -this-computer }, so you can browse and continue them here.
settings-blurb-updates = Trek checks for signed updates, gets them ready in the background, and installs them when you restart or quit.
settings-blurb-updates-by-hand = Trek says when a new version is out. You download and install it yourself.
settings-blurb-privacy = What Trek shares with its developer, if you let it, and what it never does.

## General

settings-general-language = Language
settings-general-language-note = The language of Trek's own words. Agents answer in whatever language you write to them.
settings-general-language-system = Same as system
settings-general-language-system-is = Same as system ({ $language })

settings-general-agent = Agent
settings-general-agent-note = New threads start with this agent. Any installed agent is one click away in the composer.
settings-general-agent-last = Last selected
settings-general-agent-last-note = New threads start with the agent, account, model and effort last selected in the composer.
settings-general-model = Model
settings-general-model-note = Leave on the agent's default to follow whatever it recommends.
settings-general-model-default = Agent's default
settings-general-effort = Reasoning effort
settings-general-effort-note = Higher effort thinks longer before answering and uses more of your plan.
settings-general-recap = Ask agents for a recap
settings-general-recap-note = An agent that changed things starts its last answer with what's done, what's still to do and what it found. Sessions that start from now on are asked.
settings-general-artifacts = Interactive artifacts
settings-general-artifacts-note = Agents may answer with live HTML (a 3D model, a simulation, a tabbed report), run in a sandboxed web view in the answer. A page loads libraries from cdnjs and Google Fonts; before it loads from any other site, its card asks you. Off, agents aren't told and such blocks show as code. Sessions that start from now on follow it.
settings-general-artifact-sites = Sites pages may load from
settings-general-artifact-sites-note = You chose Always allow for these on a page's card. Every page an agent writes may load from them without asking.
settings-remove = Remove

effort-off = Off
effort-minimal = Minimal
effort-low = Low
effort-medium = Medium
effort-high = High
effort-xhigh = Extra high
effort-max = Max

settings-general-composer = Composer
settings-general-send-with = Send with
settings-general-send-with-return = ↩ sends; ⇧↩ adds a new line.
settings-general-send-with-command = ↩ adds a new line; ⌘↩ sends.
settings-general-send-return = ↩ Return
settings-general-send-command = ⌘↩ Command-Return
settings-general-send-enter = Enter
settings-general-send-ctrl-enter = Ctrl+Enter
settings-general-follow-up = Messages sent while an agent works
settings-general-follow-up-note = Steer slips your message in at the agent's next step. Queue holds it until the turn ends. ⌥↩ sends a message the other way.
settings-general-steer = Steer
settings-general-queue = Queue
settings-general-voice-send = Send by voice
settings-general-voice-send-note = Ending a dictated message with "send it" sends it. Off, those words stay in the message and you send it yourself.
settings-general-predict = Predict what I'm typing
settings-general-predict-what = Grey text in the prompt finishes the word you're typing, and shows only when it's likely right. Tab or { $word } takes it, Esc puts it away.
settings-general-predict-on-device = Apple's on-device model writes it, so nothing leaves { -this-computer } and it costs nothing.
settings-general-predict-local = { $model } writes it, served by { $server } on { -this-computer }, so nothing leaves it.
settings-general-predict-remote = { $model } writes it, served by { $server } at { $at }. That isn't { -this-computer }: with this on, the thread's last few messages and what you type are sent to { $at }.
settings-general-predict-none = Only a model on { -this-computer } writes it, and none can yet. { $why }
settings-general-compact = Compact Claude's context at
settings-general-compact-note = Claude models summarize the conversation when it nears this many tokens, on 1M-context models too. Off leaves it to the agent, and a window you set in Claude Code yourself wins. New sessions use it.
settings-off = Off
settings-general-usage-limit = When a usage limit is reached
settings-general-usage-limit-ask = The thread pauses, and a bar above the prompt offers to resume it when the limit resets.
settings-general-usage-limit-resume = The thread pauses, then carries on by itself a minute after the limit resets.
settings-general-usage-limit-ask-option = Ask
settings-general-usage-limit-resume-option = Resume automatically at reset
settings-general-wrap-up = Wrap up before a usage limit
settings-general-wrap-up-note = When a working agent's limit is nearly used up, Trek asks it to finish the edit in hand and say what's left, so it isn't cut off mid-edit. The thread then pauses until the reset. For agents that report their usage: Claude Code, Codex and Devin.
settings-general-resume = Resume interrupted threads at launch
settings-general-resume-note = When Trek closes or crashes mid-turn, the next launch offers those threads back. On, they resume by themselves. A thread waiting on your answer stays waiting, and a thread you stopped stays stopped.
settings-general-resume-message = Message when resuming
settings-general-resume-message-note = What a resumed thread is sent. Resume on a thread also lets you edit it first.
settings-general-usage-card = Usage card shows
settings-general-usage-card-note = The providers the sidebar's Usage card shows, up to three at a time. Automatic shows the first three with usage to show. The card's … button picks them too.
settings-general-usage-automatic = Automatic
settings-general-usage-automatic-with = Automatic · { $names }
settings-general-usage-none = None
settings-general-usage-up-to-three = Up to 3 at a time
settings-general-usage-up-to-three-full = Up to 3 at a time — uncheck one first
settings-general-dictation-language = Dictation language
settings-general-dictation-language-note = The language you speak. Detect works it out from your first words; choosing one is surer.
settings-general-dictation-language-note-apple = The language you speak. Apple's recognizer listens for one language at a time.
settings-general-dictation-language-note-windows = The language you speak. Windows' recognizer listens for one language at a time.
settings-general-dictation-detect = Detect
settings-general-dictation = Dictation
settings-general-dictation-downloading-note = Speech turns into text on { -this-computer } with { $model }. Its speech model is downloading: { $progress }.
settings-general-dictation-on-disk-note = Speech turns into text on { -this-computer } with { $model }, so what you say stays on it. Its speech model takes { $size }; removed, the mic asks before it downloads it again.
settings-general-dictation-not-downloaded-note = Speech turns into text on { -this-computer } with { $model }, so what you say stays on it. The first click of the mic asks before it downloads the speech model ({ $size }).
settings-general-dictation-downloading = Downloading
settings-general-dictation-not-downloaded = Not downloaded

settings-general-inbox = Inbox
settings-general-auto-title = Name threads automatically
settings-general-auto-title-note = After the first answer, a small fast model writes a short title through your Claude Code login. Off, the title is the start of your first message.
settings-general-settle = Settle finished threads
settings-general-settle-note = Read threads leave the inbox after this long. Threads waiting on you never settle on their own.
settings-general-settle-never = Never
settings-general-settle-days = { $days ->
    [one] 1 day
   *[other] { $days } days
}
settings-general-settle-week = 1 week
settings-general-settle-on-merge = Settle threads when their work is merged
settings-general-settle-on-merge-note = A thread that committed on a branch settles once that branch is merged into the default branch, here or on origin, or when you merge its worktree from the Git tool.

settings-general-terminal = Terminal
settings-general-open-links = Open links in
settings-general-open-links-ask = ⌘-click a link in a terminal to open it. The first one asks where.
settings-general-open-links-built-in = ⌘-click a link in a terminal to open it in the Browser tool beside the chat.
settings-general-open-links-default = ⌘-click a link in a terminal to open it in your default browser.
settings-general-open-links-ask-option = Ask
settings-general-open-links-built-in-option = Built-in browser
settings-general-open-links-default-option = Default browser

settings-general-system = System
settings-general-keep-awake = Keep { -the-computer } awake while agents work
settings-general-keep-awake-note = Stops idle sleep until every running turn has finished, and for up to 4 hours for a build or test an agent left running. The display can still sleep.
settings-general-stay-in-tray = Keep Trek in the tray when its window closes
settings-general-stay-in-tray-note = { -os.kind ->
    [linux] Agents keep working and banners still come. The tray icon, or opening Trek, brings the window back. Off, or with no tray on the desktop, closing quits once nothing is at work.
   *[other] Agents keep working and banners still come. The tray icon, or opening Trek, brings the window back. Off, closing quits once nothing is at work.
}
settings-general-stay-in-tray-needs-icon = It needs the { -tray-icon } on, in Notifications.
settings-general-setup = Setup
settings-general-setup-note = Your agents, keys, permissions and phone, in any order. Nothing is reset.
settings-general-setup-again = Go through setup again
settings-general-delete-all = Delete all Trek data
settings-general-delete-all-note = Threads, settings, notes, keys, pairings, logs and everything else Trek keeps on this computer, then Trek quits. Your projects and their files stay. It lists what goes and what stays before anything is deleted.
settings-general-delete-all-button = Delete all Trek data…

## Why the prediction is off (General › Predict what I'm typing)

predict-why-looking = Looking for Apple's on-device model.
predict-why-off = Apple Intelligence is off: turn it on in System Settings › Apple Intelligence & Siri.
predict-why-downloading = Apple's on-device model is still downloading, and predictions start when it's done.
predict-why-ineligible = This Mac can't run Apple's on-device model.
predict-why-old = Apple's on-device model needs macOS 26 or later.
predict-why-unavailable = Apple's on-device model isn't available.
predict-why-or-a-server = { $why } A model server works too: start Ollama, LM Studio or llama.cpp, then turn this on.
predict-why-a-server = To have one, start Ollama, LM Studio or llama.cpp, then turn this on.

settings-scan-again = Scan again
settings-shortcuts-refused-ok = OK
settings-browser-keep-tabs = Keep tabs between launches
settings-adblock-import = Import uBlock Origin…
settings-extensions-open = Extensions…
settings-extensions = Extensions
settings-keys-removing = Removing…

settings-accounts-rename = Rename
settings-local-models-start = Start

## Get Set Up

settings-setup-done = Done

## Tools: the iOS Simulator, Android and the iPhone

settings-simulator = iOS Simulator
settings-simulator-install-axe = Install AXe
settings-project-name = Name

settings-iphone-tools = iPhone tools
settings-iphone-tools-note = { -os.kind ->
    [windows] Agents use your real iPhone on the cable: its screen (screenshots and what's on it read as elements, and taps, swipes, typing, keys and Home, once its developer disk image is mounted in the iPhone tool), its apps (opening one, and installing one signed for it) and its files, through the Apple Mobile Device Service that Apple Devices installs. One agent at a time; installing and changing files follow the thread's access level. Applies to new sessions.
   *[other] Agents use your real iPhone on the cable: its screen over USB, taps and typing as a Bluetooth keyboard and mouse you pair once, and apps and files over the cable. No Xcode, no Developer Mode. One agent at a time; installing and changing files follow the thread's access level. Applies to new sessions.
}
settings-iphone-follow = { -os.kind ->
    [windows] Show the iPhone tool
   *[other] Show the iPhone live
}
settings-iphone-follow-note = { -os.kind ->
    [windows] When the agent of the thread you're on starts using the iPhone, the iPhone tool opens beside the chat with what it's doing and a Stop button to take the phone back.
   *[other] When the agent of the thread you're on starts using the iPhone, the iPhone tool opens beside the chat with its screen live and a Stop button to take the phone back.
}

## Agent updates

settings-check-now = Check now
# $last is the agent-updates- messages below it.
settings-agent-updates-note = At launch and every 12 hours, Trek checks each agent CLI against where it came from (npm, { $manager } or its maker) and each agent added from the ACP Registry against the registry. Updates wait for running turns to end. { $last }
agent-updates-checking = Checking now…
agent-updates-never-checked = Not checked yet.
agent-updates-checked = Checked { $ago }.
agent-updates-checked-current = Checked { $ago }: every agent is up to date.
agent-updates-checked-current-some = Checked { $ago }: every agent Trek checks is up to date.
agent-updates-unchecked = Couldn't check { $names }.
agent-updates-unchecked-why = Couldn't check { $names }: { $why }.
agent-updates-unchecked-version = Couldn't check { $names }: { $count ->
    [one] it didn't say its version
   *[other] they didn't say their versions
}.
agent-updates-own-command = { $names } { $count ->
    [one] runs your own command, which Trek doesn't check.
   *[other] run your own commands, which Trek doesn't check.
}
agent-updates-not-yet = { $names } { $count ->
    [one] hasn't been checked yet: Check now compares it.
   *[other] haven't been checked yet: Check now compares them.
}
agent-updates-unknown = { $count ->
    [one] Trek can't tell how { $names } was installed, so it doesn't check it.
   *[other] Trek can't tell how { $names } were installed, so it doesn't check them.
}

## When something happened

# $when is `time-when-now`, `time-ago` or `time-when-on`.
share-link-when = Shared { $when }. Update replaces it with the thread as it is now.
share-link-update = Update link
passwords-added = added { $when }
passwords-last-filled = last filled { $when }
settings-passkeys-used = last used { $when }
managers-key-used = { $allowed } · used { $when }
managers-key-unused = { $allowed } · not used yet
settings-privacy-last-sent-what = { $when }, { $count ->
    [one] 1 event
   *[other] { $count } events
}, as it went (Trek's project key shortened).
add-agent-registry-updated-now = Updated just now
add-agent-registry-updated-ago = Updated { $time } ago
add-agent-registry-updated-on = Updated { $date }

## Paired phones, machines and people

mobile-connected-now = Connected now
mobile-seen-now = Last seen now
mobile-seen-ago = Last seen { $time }
mobile-seen-on = Last seen { $date }
mobile-web-seen = Web remote · { $seen }
mobile-update-last = Last update: { $line } · { $when }
mobile-update-last-failed = Last update failed: { $line } · { $when }
bot-paired-ago = Paired { $when }
# $time is `time-minutes` and its like, or `time-short-date`.
seal-device = { $kind ->
    [phone] A phone
   *[computer] A computer
}, paired { $when ->
    [now] just now
    [ago] { $time } ago
   *[on] { $time }
}. It could read your threads and say yes for you.

## Liquid glass

settings-glass = Liquid glass
settings-glass-covered = Your desktop shows through the window, blurred. Hidden while the background art fills the window.
settings-glass-frost = Frost
settings-glass-frost-note = Clear lets more of your desktop through; frosted keeps more of the theme's colour.
settings-glass-clear = Clear
settings-glass-frosted = Frosted
settings-agent-updates-check = Check for agent updates

## Updates

settings-updates-old-copy = The old copy of Trek
settings-updates-channel = Channel
settings-updates-channel-note = Stable gets finished releases. Beta and Nightly get new things first, with the occasional rough edge, and every stable release too.
settings-updates-stable = Stable
settings-updates-beta = Beta
settings-updates-nightly = Nightly
settings-updates-check = Check automatically
settings-updates-check-note = Every 15 minutes, in the background.
settings-updates-download = Download automatically
settings-updates-download-note = Gets the update ready in the background. It installs when you restart or quit Trek, never while an agent is working.
settings-updates-closed = Update while Trek is closed
settings-updates-closed-note = Every half hour while you're signed in to Windows, a closed Trek is updated to the newest release on its channel (a task in Task Scheduler, under Trek).
settings-updates-history = Release history
settings-updates-all = All releases

settings-signed-in = Signed in
settings-skills-read-only = Read-only
settings-project-action-run = Run

## Tools: video and sub-agents

settings-video = Video
settings-color-green = Green
settings-color-teal = Teal
settings-color-blue = Blue
## Words several pages use

settings-not-signed-in = Not signed in
settings-signing-in = Signing in…
settings-sign-in = Sign in
settings-installed = Installed
settings-ready = Ready
settings-reset = Reset
settings-open = Open

## Agents & Subscriptions: an agent's further accounts

settings-accounts-add = Add another account
settings-accounts-checking = Checking account…
settings-accounts-sign-in-again = Sign in again
settings-accounts-remove-title = Remove “{ $label }”?
settings-accounts-remove-note = Trek signs it out and deletes its folder, with the agent's sessions in it. Its threads stay, and go on with your default login from a recap. Your default login isn't touched.

## Appearance: the background

settings-background = Background
settings-background-note = Off by default. Paintings and Light fill the chat; ASCII art stays in the sidebar, the classic Trek look; Classic goes where you put it.
settings-background-place = Show on
settings-background-place-ascii = ASCII art shows in the sidebar only: the chat stays plain.
settings-background-place-sidebar = Sidebar
settings-background-place-new-thread = New thread
settings-background-place-chat = Whole chat
settings-background-dim = Dim
settings-background-dim-note-classic = Darkens the art so text stays readable.
settings-background-dim-note = Text keeps its contrast at any setting; this darkens the art further.
settings-background-dim-none = None
settings-background-dim-light = Light
settings-background-dim-medium = Medium
settings-background-dim-strong = Strong
settings-background-none = None
settings-background-yours = Yours
settings-background-own = Your own
settings-background-own-note = A picture of yours, wherever you put it.
settings-choose-image = Choose image…

## Import Threads: coming from another app

settings-coming-from = Coming from { $app }
settings-coming-from-any = Coming from another app
# $counts is "2 projects, 3 worktrees".
settings-coming-from-found = { $counts } in { $folder }
settings-review-ask = Review…
settings-coming-from-note = Bring its worktrees in as projects and threads, with the agent sessions they ran. Nothing moves, and that app goes on working.

## Models: the servers on this computer

settings-local-models = On { -this-computer }
settings-local-models-note = Trek finds these by itself when they're running.
settings-local-models-none = No models yet
settings-local-models-count = { $count ->
    [one] 1 model
   *[other] { $count } models
}
settings-local-models-count-at = { $count ->
    [one] 1 model
   *[other] { $count } models
}, at { $address }
settings-local-models-not-running = Not running
settings-local-models-installed = Installed, not running
settings-get-ask = Get…
settings-local-models-get = Get { $name }

## Privacy

settings-privacy-share-do-not-track = Off: DO_NOT_TRACK is set, so nothing is shared.
settings-privacy-share-test-profile = This is a test profile, so nothing is sent whatever this says.
settings-privacy-share-nowhere = This build has nowhere to send it yet, so nothing is sent.
settings-privacy-share-note = Sent in the background, a few events a day.
settings-privacy-share = Share anonymous usage data
settings-privacy-shared = What's shared
settings-privacy-totals = Share usage totals
settings-privacy-never = What never is
settings-privacy-install = This install
settings-privacy-install-id-note = { $id }. Random, and nothing else is known of this install. Reset makes a new one.
settings-privacy-install-id-none = None yet: it's made when you say yes.
settings-privacy-destination = PostHog ({ $host }).
settings-privacy-destination-key = PostHog ({ $host }), with the key in { $path }.
settings-privacy-destination-none = Nowhere yet: this build has no PostHog key.
settings-privacy-install-id = Install ID
settings-privacy-destination-title = Where it goes
settings-privacy-crashes = Crash and error reports
settings-privacy-crashes-note = Sentry (ingest.us.sentry.io), under the same answer: errors scrubbed as the rest are, crashes as stack addresses only.
settings-privacy-waiting-count = { $count ->
    [one] 1 event, sent when Trek can reach PostHog.
   *[other] { $count } events, sent when Trek can reach PostHog.
}
settings-privacy-waiting-failed = The last try failed: { $why }.
settings-privacy-waiting = Waiting to send
settings-privacy-sent = What was sent
settings-privacy-last-sent-none = Nothing has been sent from here.
settings-privacy-last-sent = Last sent
settings-privacy-copied = Copied what was sent
settings-privacy-details = Every event and what it carries
settings-privacy-key-note = api_key is Trek's public project key: it's in every copy of Trek and can only add events to Trek's PostHog project, never read them.
settings-setup-all-done = All done
settings-setup-progress = { $done } of { $total } done
settings-setup-step-by-step = Go step by step
settings-setup-finish = Finish setup
settings-setup-finish-note = Put this page and its card away

## Appearance: text size

settings-size-interface = Interface
settings-size-small = Small
settings-size-default = Default
settings-size-large = Large
settings-size-larger = Larger
settings-size-custom = Custom…
settings-size-text = Conversation text
settings-size-text-note = Messages from you and your agents.
settings-size = Text size
settings-size-custom-interface = Custom interface size
settings-size-custom-interface-note = Any size from { $from } to { $to }.
settings-size-custom-text = Custom conversation text
settings-size-custom-text-note = Any size from { $lo } to { $hi } points.
settings-size-no-keys = no keys
settings-size-interface-note = Everything in Trek's windows: text, controls and the room between them. { $larger } and { $smaller } step through the sizes and on past them; { $reset } is the default again.

## Keyboard Shortcuts

settings-shortcuts-search = Search shortcuts
settings-shortcuts-note = Click a shortcut, then press the keys you want it on. Esc stops listening. Only what you change is kept, so Trek's other shortcuts stay its own, new ones included.
settings-shortcuts-reset-all = Reset all
settings-shortcuts-press = Press keys…
settings-shortcuts-none = None
settings-shortcuts-default-none = none
settings-shortcuts-taken-by-trek = One of Trek's shortcuts has these keys: it's in the palette without them.
settings-shortcuts-changed = Changed from { $default }
settings-shortcuts-clear = No shortcut
settings-shortcuts-reset = Back to the default
settings-shortcuts-refused = { $label } can't be a shortcut. { $why }
settings-shortcuts-taken = { $label } is already { $title }'s.
# The commands that have the keys, as $title in `settings-shortcuts-taken`.
settings-shortcuts-taken-and = { $titles }'s and { $title }
settings-shortcuts-take = Use it here

## Saved keys macOS keeps to another copy of Trek

settings-keys-locked = Some saved keys are locked: an earlier copy of Trek saved them, and macOS lets only that copy read them. Trek never asks for them on its own. Paste a key again, or click Allow access and enter your Mac's login password when macOS asks; Trek then keeps a copy of its own, so it won't ask again.
settings-keys-locked-names = Locked: { $names }.
settings-keys-waiting = Waiting for macOS…
settings-keys-paste = Paste key

## Connections: the fields of a server

settings-mcp-name = Name, e.g. github
settings-mcp-find = Search apps, or paste a server's address
settings-mcp-command = Its address, or the command to run
settings-mcp-header-name = Header name
settings-mcp-header-value = Value, kept in { -credential-store } (optional)
settings-mcp-header-has-spaces = A header name has no spaces, e.g. Authorization.
settings-mcp-stand-ins = { $server }: { $values } still holds the README's stand-in, not a real value. Edit the server to put yours in.
settings-mcp-gone = { $was } was removed meanwhile; nothing was saved.
settings-mcp-too-many = That's { $count } servers. Edit one at a time, or cancel and add them.
settings-mcp-not-saved = Not saved: { $error }.
settings-mcp-skipped = Skipped { $names }: { $count ->
    [one] there's already a server by that name
   *[other] there are already servers by those names
}. Edit or remove it to change it.
settings-mcp-not-added = { $name } wasn't added: { $error }.
settings-mcp-added = Added { $count } servers: { $names }.

## Skills: the fields

settings-skills-filter = Filter skills
settings-skills-name = Name, e.g. Review pull requests
settings-skills-when = When should an agent use it?

## Project: the fields

settings-project-name-placeholder = Project name
settings-project-action-name = Name, e.g. Test
settings-project-copied-none = Nothing is copied
settings-project-action-command = Command, e.g. cargo test

## Agents & Subscriptions

settings-agents-signed-in-models = Signed in · { $count } models
settings-agents-sign-in-first = Sign in to use this agent
settings-agents-start-failed = Couldn't start
settings-agents-google-note = Personal Google plans: for your own threads only, not bots or schedules.
settings-agents-default-account = Default · { $account }
settings-agents-just-signed-in-close = { $account } · It worked: you can close the terminal
settings-agents-just-signed-in = { $account } · It worked
settings-agents-remove-named = Remove { $name }…
settings-agents-switch-account = Switch account…
settings-agents-manage-plan = Manage plan
settings-agents-other-account = Continue on another account at a limit
settings-agents-other-account-note = When a limit stops a thread and another account of its agent has room, the thread carries on there by itself, in a new session from a recap. Off, the bar above the prompt offers it and the choice stays yours.
settings-agents-looking = Looking for agents on { -this-computer }…
settings-agents-none = No agents found. Install an agent's CLI — Claude Code, Codex or another — and press Scan again; it joins with the login it already has. Or add one from the ACP Registry.
settings-agents-add = Add agent…
settings-agents-sign-in-method = Sign in ({ $method })
settings-agents-update-to = Update to { $version }
settings-agents-website = Website
settings-agents-remove-title = Remove { $name }?
settings-agents-remove-download = Its download is deleted.
settings-agents-remove-note = Its threads stay in the sidebar, and continue once it's added again.

## Tools: computer use

settings-allowed = Allowed
settings-restart-trek = Restart Trek
settings-allow-accessibility = Allow Accessibility
settings-allow-screen-recording = Allow Screen Recording
settings-computer-use = Computer use
settings-computer-use-tools = Computer use tools
settings-computer-use-tools-note = Off until you turn it on. Agents can then see the screen, click, type and switch apps through Trek's MCP tools, following your hand-holding level.
settings-accessibility = Accessibility
settings-accessibility-note = Lets Trek click and type for the agent.
settings-screen-recording-note = Lets Trek take screenshots of other apps.
settings-computer-background = Work in the background
settings-computer-background-note = Agents click and type in an app's window behind yours, so you keep the pointer and keyboard, and what they open stays behind. The app in front is yours while you're at the Mac, even if you're only reading: if they need it, they wait and ask you instead of taking it over. They use an app that's already open rather than open a second copy. Off: they use the real pointer and keyboard, in front. Applies to new sessions.
settings-computer-pip = Show what they're doing
settings-computer-pip-note = A small floating picture of the window an agent works in, live, with Stop. Fold it to a pill or put it away; bring it back from the { -tray-icon }.
settings-simulator-needs-a-mac = The iOS Simulator needs macOS, so Trek doesn't offer it on { -os }.
settings-simulator-tools = Simulator tools
settings-simulator-tools-note = Agents can boot simulators, install and launch your app, take screenshots and tap through it.
settings-simulator-touch = Touch input (AXe)
settings-simulator-touch-note = Taps, swipes and typing in the simulator, for you and for agents.
settings-simulator-follow = Show the simulator live
settings-simulator-follow-note = When the agent of the thread you're on starts driving a simulator or running its tests, the Simulator tool opens beside the chat with the device's screen streaming and each test's result.
settings-android-tools = Android tools
settings-android-tools-note = Agents can start Android emulators, read and tap through their screens, type, and install and launch your app. The Android tool beside the chat installs the emulator if it isn't on this computer yet.

## Tools: the browser

settings-browser = Browser
settings-browser-tools = Browser tools
settings-browser-tools-note = Agents use Trek's Browser as you would: open pages, read them, click, type and take screenshots, while you watch. Typing a password, sending a form to another site, downloads and running scripts follow the thread's access level. Applies to new sessions.
settings-browser-keep-tabs-note = { -os.kind ->
    [mac] After Trek quits, crashes or restarts to update, the Browser opens again with its tabs, each with its Back and Forward history. Only the tab in front loads; the others load when you open them. Not kept: local files, what you typed into forms, and pages an agent opened that you haven't looked at. Turning this off deletes the tabs it kept. Sign-ins stay either way: ⋯ › Clear cookies and site data signs you out.
   *[other] After Trek quits, crashes or restarts to update, the Browser opens again with its tabs, each on the page it showed (Back and Forward start over). Only the tab in front loads; the others load when you open them. Not kept: local files, what you typed into forms, and pages an agent opened that you haven't looked at. Turning this off deletes the tabs it kept. Sign-ins stay either way: ⋯ › Clear cookies and site data signs you out.
}
settings-browser-suspend = Suspend idle tabs
settings-browser-suspend-note = A tab you haven't had in front for 10 minutes lets its page go to free memory, and loads it again when you go back to it, showing the page as you left it until then. When memory runs low, all but the last few do at once. Tabs playing sound, holding text you typed, downloading, waiting on you, used by an agent or set to Keep awake (right-click a tab) stay as they are.
settings-browser-follow = Show the browser live
settings-browser-follow-note = When the agent of the thread you're on starts using the browser, the Browser tool opens beside the chat, with each element it acts on outlined and a Stop button to take the browser back.
settings-adblock = Ad blocker
settings-adblock-skipped = Skipped: { $reasons }
settings-adblock-allowed = Ads allowed on { $sites }
settings-adblock-reimport = Re-import
settings-passkeys-made = Passkeys made in Trek
settings-passkeys-made-note = Sign in with passkeys you make in Trek's Browser, behind Touch ID. Apple lets only approved web browsers use the ones in Apple Passwords. Applies to new tabs.
settings-video-watcher = Video watcher
settings-video-ffmpeg-download = Reads the video, takes its frames and its audio. Trek downloads ffmpeg (about { $size } MB) the first time an agent watches a video, or now with the button.
settings-video-ffmpeg-install = Reads the video, takes its frames and its audio. Trek has no download of ffmpeg for this computer: install it with { $with }.
settings-video-ytdlp-download = Gets the video out of a YouTube or X link. Trek downloads yt-dlp (about { $size } MB) the first time an agent is given such a link, or now with the button.
settings-video-ytdlp-install = Gets the video out of a YouTube or X link. Trek has no download of yt-dlp for this computer: install it with { $with }.
settings-video-use-manager = Use { $manager }
settings-video-download-failed = Trek couldn't download { $name }: { $error }
settings-video-install = Install { $tool }
settings-subagents = Sub-agents
settings-subagents-tools = Sub-agent tools
settings-subagents-tools-note = Agents can hand work to other agents and models you have in Trek, to review or to build, and get their answers back. Each shows inline in its thread with its logo; open it to follow along.
settings-team-board = Team board
settings-team-board-note = Agents on one job tell each other what they found and which files they're changing, while they work. Each uses more tokens.
settings-claude-extras = Claude Code's workflows and wake-ups
settings-claude-extras-note = Gives Claude Code its own Workflow scripts, /loop wake-ups, worktree switching and code-review findings card. Off, Trek's sub-agents, threads and worktrees do that work, and each request is about 3,700 tokens lighter.
settings-tools-no-server = Trek's MCP server (trek-mcp) isn't next to this build. Run cargo build -p trek-mcp, or use the bundled app.

## Passwords & Keys: passkeys

settings-passkeys = Passkeys
settings-passkeys-note = Made in Trek's Browser, which signs you in with them.
settings-passkeys-kept = { $place ->
    [se] kept in the Secure Enclave
    [imported] kept in the Keychain (imported)
    [keychain] kept in the Keychain
    [plain] kept in the Test profile
   *[other] kept in the Unknown
}
settings-passkeys-delete-title = Delete the passkey for { $account } on { $site }?
settings-passkeys-delete-note = Trek can't sign you in to { $site } with it again: its key is deleted from { -this-computer } and can't be brought back. The account still lists the passkey until you remove it in the site's security settings.

## Import Threads

settings-import-since = How far back
settings-import-year = 1 year
settings-import-all = All
settings-import-now = Import now
settings-import-left-out-count = { $count ->
    [one] 1 helper session left out
   *[other] { $count } helper sessions left out
}
settings-left-out = Left out
settings-left-out-note = Sessions that aren't your conversations don't become threads. If one was misjudged, bring it back; imports leave it in the sidebar from then on.
settings-left-out-show = Show in sidebar
settings-left-out-trek = Started by Trek
settings-left-out-trek-note = Already in the sidebar as Trek's own threads.
settings-left-out-subagents = Sub-agents
settings-left-out-subagents-note = Work a sub-agent did for another thread.
settings-left-out-forks = Untouched forks
settings-left-out-forks-note = Copies of a session nothing was added to. The original is imported.
settings-left-out-titles = Title generators
settings-left-out-titles-note = Other apps asking an agent to name one of their threads.
settings-left-out-temp = Temp folder runs
settings-left-out-temp-note = Started by a program, or a single prompt, in a system temp folder.
settings-left-out-one-shot = One-shot runs
settings-left-out-one-shot-note = A single prompt run from the command line, with codex exec or opencode run.
settings-left-out-empty = Empty sessions
settings-left-out-empty-note = Nothing typed and nothing answered, or only commands like /clear.

## Appearance

settings-appearance-mode = Light or dark
settings-theme-night = Night
settings-theme-paper = Paper
settings-app-icon = App icon
settings-app-icon-night = Night
settings-app-icon-lavender = Lavender
settings-app-icon-glass = Glass
settings-motion = Motion
settings-motion-reduce = Reduce motion
settings-motion-reduce-note = Fades instead of slides, and the working animations hold still.

## Notifications

settings-notify-refused = Banners are turned off
settings-notify = Alerts
settings-notify-note = When a turn finishes or an agent is waiting for your approval.
settings-notify-banner-sound = Banner & sound
settings-notify-banner = Banner
settings-notify-sound = Sound
settings-notify-off = Off
settings-notify-unfocused = Only when Trek is in the background
settings-notify-unfocused-note = While you're in Trek, other threads show a note in the window instead of a banner or sound.
settings-notify-badges = Badges
settings-notify-tray-note = The trail fills in while agents work and shows a dot when one needs you.

## Models: API keys

settings-keys = API keys
# The tip on a saved key: $service and $id are what the system's own app lists it under.
settings-keys-kept-at = { -os.kind ->
    [mac] In your login Keychain (Keychain Access › login › { $service })
    [windows] In { -credential-store } (Windows Credentials › { $id }.{ $service })
   *[other] In { -credential-store } (service { $service }, account { $id })
}
settings-keys-saved = Saved
settings-keys-saved-locked = Saved key is locked: paste it again, or Allow access
settings-keys-unlocking = Waiting for macOS: enter your login password
settings-keys-from-shell = Using ${ $variable } from your shell
settings-keys-not-set = Not set
settings-keys-get = Get a key
settings-keys-workspace = Workspace ID
settings-keys-workspace-note = For an organization key. In the Claude Console, open Workspaces and copy the ID (wrkspc_…).
settings-keys-more = { $count } more
settings-keys-show-all = Show all
settings-keys-workspace-empty = Paste a workspace ID first
settings-keys-workspace-saved = Workspace saved
settings-keys-workspace-not-saved = Couldn't save the workspace: { $error }
settings-keys-workspace-not-removed = Couldn't remove the workspace: { $error }
settings-keys-copied = Key copied
settings-keys-copy-locked = This key is locked: click Allow access first
settings-keys-copy-none = No key is saved
settings-keys-not-removed = Couldn't remove the key: { $error }
settings-keys-empty = Paste a key first
settings-keys-saved-to = Saved to { -credential-store }
settings-keys-not-saved = Couldn't save the key: { $error }

## Permissions

settings-level-default = Default for new threads
settings-level-default-note = Change it for any thread from the composer.
settings-level-locked = Turn on “Allow Full access” below to choose it.
settings-full-access = Allow Full access
settings-full-access-note = Adds the no-prompts, no-sandbox level. Off by default.
settings-full-access-title = Allow Full access?
settings-full-access-warning = Agents will run commands and edit files anywhere on { -this-computer } without asking. Use it only for work you'd trust to run unattended.
settings-other-threads = Other threads
settings-other-threads-access = Access to other threads
settings-other-threads-access-note = The threads agents can list, read and message, besides those they start.
settings-other-threads-project = Same project
settings-other-threads-all = All projects
settings-level-table = What each level means
settings-level-table-note = Trek translates your choice into each agent's own permission settings.
settings-level-column = Level

## About

settings-about-version = Version { $version } · { $channel }
settings-about-motto = Every agent, one trail.
settings-about-data = Data folder
settings-about-settings = Settings file
settings-about-diagnostics = Diagnostics
settings-about-diagnostics-note = Version, { -os } and agent details, for a bug report.
settings-about-diagnostics-copied = Diagnostics copied
settings-about-links = Links
settings-about-source = Source code
settings-about-licenses = Licenses
settings-about-support = Support
settings-about-feedback = Feedback
settings-about-feedback-note = Report a bug or suggest an idea.

## App Snapshots

settings-snapshots-takes = ⌘⇧S takes
settings-snapshots-takes-both = The + menu in the composer offers both.
settings-snapshots-takes-all = The + menu in the composer offers all three.
settings-snapshots-pick = What you pick
settings-snapshots-area = An area
settings-snapshots-window = A window
settings-snapshots-screen = The screen
settings-snapshots-hide = Hide Trek while capturing
settings-snapshots-hide-desktop-note = Trek's windows are minimized so you can pick what is behind them, and come back after.
settings-snapshots-hide-note = Trek steps aside so you can pick the window behind it.
settings-snapshots-format = Format
settings-snapshots-format-note = PNG is sharp for UI; JPEG is smaller for photos and busy screens.
settings-snapshots-shadow = Window shadow
settings-snapshots-sound = Shutter sound
settings-snapshots-portal = Your desktop's own screenshot tool does the picking: a window, an area or the screen. It keeps a copy of its own where it saves screenshots (GNOME's in ~/Pictures, KDE's a temporary file in /tmp), which the portal has no way to ask it not to keep; Trek leaves it.
settings-snapshots-x11 = No screenshot portal answers in this session, so a snapshot takes the whole screen, as the X server has it. Picking a window or an area needs the desktop's portal (xdg-desktop-portal with a backend that takes screenshots, as GNOME and KDE have).
settings-snapshots-permission = Permission
settings-snapshots-storage = Storage
settings-snapshots-keep = Keep snapshots
settings-snapshots-keep-note = Older ones are deleted when Trek starts. Messages that used them keep their text.
settings-snapshots-keep-two-weeks = 2 weeks
settings-snapshots-keep-month = 1 month
settings-snapshots-keep-forever = Forever
settings-snapshots-folder = Snapshot folder
settings-snapshots-counting = Counting…
settings-snapshots-empty = Empty
settings-snapshots-count = { $count ->
    [one] 1 snapshot
   *[other] { $count } snapshots
} · { $size }
settings-snapshots-clear = Clear
settings-snapshots-cleared = Snapshots cleared
settings-snapshots-saved-note = Snapshots are saved inside Trek's data folder and attached as images to your next message.

## Skills

settings-skills-add = Add from folder
settings-skills-copy-into = Copy the skill into…
settings-skills-shared-folder = All agents (~/.agents)
settings-skills-new = New skill
settings-skills-isolated = Isolated profile: these skills live in { $folder }, not in your own home folder.
settings-skills-looking = Looking for skills…
settings-skills-count = { $count } skills
settings-skills-count-off = { $count } skills · { $off } off
settings-skills-shared = All agents
settings-skills-project = This project
settings-skills-synced = Synced from Claude
settings-skills-codex = Built into Codex
settings-skills-plugin = Plugin · { $plugin }
settings-skills-trek = Built into Trek
settings-skills-suggested = Suggested
settings-skills-anatomy = Name an idea and the agent draws the machine that explains it: interactive isometric wireframes to rotate, inspect and run, with WebGL fire, water and plasma.
settings-skills-none = No skills yet. Create one, or add a folder that contains a SKILL.md.
settings-skills-no-match = No skills match.
settings-skills-open = Open SKILL.md
settings-skills-move = Move to { $trash }
settings-skills-move-title = Move “{ $name }” to the { $trash }?
settings-skills-move-note = Every agent stops loading it. You can restore it from the { $trash }.
settings-skills-moved = Moved { $name } to the { $trash }
settings-skills-installs-with = Installs with { $command }.
settings-skills-prompt = Add Skill
settings-skills-save-to = Save to
settings-skills-create = Create and open

## Project

settings-project-none = No projects yet.
settings-project-add = Add project…
settings-project-for = Settings for
settings-project-name-note = Shown in the sidebar and thread lists. The folder isn't renamed.
settings-project-icon = Icon
settings-project-icon-automatic = Automatic: two letters from the name.
settings-project-icon-gone = Your image is gone, so the two letters stand in. Choose another.
settings-project-icon-yours = Your image.
settings-project-icon-trek = One of Trek's icons.
settings-project-icon-choose = Choose icon
settings-project-icon-prompt = Use as Icon
settings-project-icon-not-image = That isn't an image Trek can use as an icon.
settings-project-icon-unreadable = Couldn't read that image: { $error }
settings-project-icon-too-big = That image is too big for an icon (the limit is 20 MB).
settings-project-icon-not-saved = Couldn't save the icon: { $error }
settings-project-color = Color
settings-project-color-note = Its badge, and its folders in answers, the Explorer and the composer.
settings-project-color-automatic = Automatic: picked from its name
settings-color-sky = Sky
settings-color-violet = Violet
settings-color-magenta = Magenta
settings-color-rose = Rose
settings-project-folder = Folder
settings-verification = Verification
settings-verification-note = A skill that lets agents check their own work here: a small CLI to drive and debug the app, notes on setting up its dev environment, and a Feature Map of what it does and how to reach each part. Every agent working in this project is told to use it.
settings-verification-under-way = Being set up in “{ $title }”.
settings-verification-none = Not set up yet. Trek starts a thread with your default agent that builds one, following Trek's guide.
settings-verification-set-up = Set up verification
settings-verification-skill = Verification skill
# After "Ready ·".
settings-verification-maintained = { $days ->
    [0] last maintained today
    [1] last maintained yesterday
   *[other] last maintained { $days } days ago
}
settings-verification-never-maintained = not maintained yet
settings-verification-ready = Ready
settings-verification-maintaining = Maintaining…
settings-verification-where = “{ $name }” in { $folder }
settings-verification-copy = Copy the command
settings-verification-copied = Command copied
settings-verification-cli = Its CLI
settings-verification-cli-note = Agents run it from their working folder to drive and check the app. A turn that ran it is marked Verified.
settings-verification-no-cli-note = None named, so Trek can't tell when a turn checked its work. Maintain adds one, named as `cli:` in the skill's metadata.
settings-verification-no-cli = None
settings-verification-remind = Remind me weekly
settings-verification-remind-note = Once it's a week since it was last maintained, Trek reminds you, with a button that runs Maintain.
settings-project-new-threads = New threads
settings-project-new-threads-note = What a new thread in this project starts with. Anything left on “Trek default” follows Settings → General and Permissions.
settings-project-trek-default-is = Trek default ({ $value })
settings-project-trek-default = Trek default
settings-project-level = Hand-holding
settings-project-runs-in = Runs in
settings-project-runs-in-note = The project folder, or a worktree of its own on a new branch, so threads don't edit each other's files. The composer can change it per thread.
settings-project-copy = Copy into new worktrees
settings-project-copy-note = Files a fresh checkout lacks because git ignores them, separated by commas. Ones git doesn't ignore aren't copied.
settings-project-pull-requests = Pull requests
settings-project-checks = Send failed checks to the agent
settings-project-checks-note = Without asking, when a pull request a thread opened fails. At most two tries per pull request, as each one is a turn you pay for. Off, the thread offers it instead.
settings-project-actions = Actions
settings-project-actions-note = Commands you run often in this project: tests, a build, a dev server. They appear in the Run menu in the title bar and open in a terminal tab.
settings-project-action-empty = Give the action a name and a command.
settings-project-remove-note = Its threads are archived (the sidebar's Archived list brings them back) and the project leaves the sidebar. Files on disk and your agents' own history are not touched. Open the folder again to bring it back.
settings-project-remove-what = { $count ->
    [one] Archives its 1 thread and takes the project out of Trek. Nothing on disk is deleted.
   *[other] Archives its { $count } threads and takes the project out of Trek. Nothing on disk is deleted.
}

## Project: the icons to pick from

settings-icon-rocket = Rocket
settings-icon-star = Star
settings-icon-heart = Heart
settings-icon-flame = Flame
settings-icon-zap = Zap
settings-icon-leaf = Leaf
settings-icon-mountain = Mountain
settings-icon-tent = Tent
settings-icon-compass = Compass
settings-icon-map = Map
settings-icon-globe = Globe
settings-icon-cloud = Cloud
settings-icon-sun = Sun
settings-icon-moon = Moon
settings-icon-code = Code
settings-icon-terminal = Terminal
settings-icon-database = Database
settings-icon-server = Server
settings-icon-smartphone = Smartphone
settings-icon-gamepad = Gamepad
settings-icon-music = Music
settings-icon-camera = Camera
settings-icon-book = Book
settings-icon-box = Box
settings-icon-package = Package
settings-icon-bug = Bug
settings-icon-flask = Flask
settings-icon-brain = Brain
settings-icon-lightbulb = Lightbulb
settings-icon-hammer = Hammer
settings-icon-wrench = Wrench
settings-icon-shield = Shield
settings-icon-key = Key

## The usage data card

privacy-question = Share anonymous usage data and crash reports?
privacy-why = It shows what breaks and how Trek is used. Nothing is shared unless you say yes.
privacy-why-yes = The list of what Trek can share has grown, so everyone is asked again, once. Until you answer, only what you said yes to before is shared.
privacy-why-no = The list of what Trek can share has grown, so everyone is asked again, once. You said no before, and nothing is shared unless you say yes.
privacy-shared-label = Shared
privacy-shared = Anonymous usage counts (how often Trek opens, which agents and tools you use), crash and error reports, the app version, OS and architecture.
privacy-totals-label = And usage totals
privacy-totals = Each day's token counts and their cost at API prices, by agent and model; which of Trek's features you use, how far setting up an agent got, and why a turn failed, in a word; how many projects, threads and agents you have, and your theme.
privacy-totals-before = Each day's token counts and their cost at API prices, by agent and model; which of Trek's features you use; how many projects, threads and agents you have, and your theme.
privacy-totals-new = Trek can now also count how far setting up an agent got and why a turn failed, in a word: turn this off and on again to add them.
privacy-added-label = New in usage totals
privacy-added = How far setting up an agent got, step by step, and why a turn failed, in a word.
privacy-never-label = Never shared
privacy-never = Prompts, code, file names, paths, transcripts, keys or account emails.
privacy-details = Privacy: every event and what it carries
privacy-one-answer = Yes shares the usage data and crash reports listed here. No stops both and deletes anything not sent yet. You can change this in Settings › Privacy.
settings-adblock-note = { -os.kind ->
    [windows] Block ads with your own copy of uBlock Origin: pick its folder. It works until Edge drops Manifest V2 extensions, planned for 2027.
    [linux] Block ads with your own copy of uBlock Origin: pick its folder.
   *[other] Block ads with your own copy of uBlock Origin: pick its folder, or a .zip or .crx of it.
}
settings-material = Material
settings-about-legal = Trek isn't affiliated with or endorsed by the makers of the agents it runs. Agent and provider names and logos are trademarks of their respective owners, shown only to identify which agent a thread uses.

## Why a skill couldn't be added, moved or made (Settings › Skills)

skill-err-no-name = Give the skill a name
skill-err-name-taken = A skill named { $name } already exists
skill-err-name-there = A skill named { $name } is already there
skill-err-there = A skill already exists at { $path }
skill-err-exists = { $path } already exists
skill-err-no-md = That folder has no SKILL.md
skill-err-not-folder = Not a folder
skill-err-trash = Couldn't move { $path } to the Trash
skill-err-copy = Couldn't copy the skill: { $why }
skill-err-move = Couldn't move { $path }: { $why }
skill-err-move-link = Couldn't move { $path }: it { $why }
skill-err-link-unread = is a link that can't be read: { $error }
skill-err-link-folder = is a link to the folder { $target }, which can't be kept: { $why }
skill-err-link-file = is a link to the file { $target }, which can't be kept: it can't be copied in its place ({ $error }), and Windows makes links only in Developer Mode
skill-err-junction = this Windows goes through no junction made without an administrator (Redirection Guard), and makes links only in Developer Mode
mobile-no-avahi = When this computer's address changes, a paired phone can't find it again by itself: Avahi, which announces it on your network, isn't running. To have it, install Avahi (Ubuntu or Debian: sudo apt install avahi-daemon; Fedora: sudo dnf install avahi; Arch: sudo pacman -S avahi) and start it with sudo systemctl enable --now avahi-daemon. Until then the phone keeps the addresses it was paired with.
mobile-start-failed = Couldn't start the phone server: { $error }. Trying again.
mobile-unpair-failed = Couldn't unpair it: { $error }.
mobile-phone-not-saved = Couldn't save the phone: { $error }.
mobile-update-not-started = Couldn't start the update: { $error }
keyring-none = No keyring answered: Trek keeps keys in your desktop's keyring (GNOME Keyring or KWallet, through the Secret Service), and none is running in this session. Start one, or export the key in the shell Trek starts from ({ $error })
keychain-shut-save = { $account } can't be saved until this Mac is unlocked
keychain-shut-delete = { $account } can't be deleted until this Mac is unlocked
