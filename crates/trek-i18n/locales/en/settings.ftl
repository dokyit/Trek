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
settings-general-language-note = Trek's menus and settings. Agents answer in whatever language you write to them.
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
