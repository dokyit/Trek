## The window whose icon is dragged into a list of System Settings

onboarding-drag-title = Drag Trek into the list
onboarding-drag-how = Under { $permission }, drop the icon on the list (or click + and pick Trek), then turn it on.

## The steps' names

onboarding-step-welcome = Welcome
onboarding-step-local-models = Local models
onboarding-step-approvals = Approvals
onboarding-step-phone = Phone & machines
onboarding-step-finish = Finish

## Moving between the steps

onboarding-progress = { $step } · { $index } of { $count }
onboarding-skip = Skip setup
onboarding-skip-tip = Finish now; everything here is in Settings too
onboarding-start-thread = Start a thread

## The agents found here

onboarding-login-subscription = Subscription
onboarding-agent-version = Version { $version }
onboarding-models-count = { $count } models

## The local model servers

onboarding-local-no-models = Running, with no models yet. { $how }
onboarding-local-get-ollama = Pull one, e.g. ollama pull qwen3-coder
onboarding-local-get-lmstudio = Download one in { $server } and load it.
onboarding-local-get-other = Start { $server } with a model file.

## Node.js, for the agents that need it

onboarding-node-installing = Node.js isn't installed. Trek is installing it for its agents…
onboarding-node-missing = { $agent } needs Node.js, which isn't on { -this-computer }
onboarding-node-missing-note = npm wasn't found, so the install couldn't run. Trek can install Node.js for its agents (from nodejs.org, into its own folder, no password needed) and run the install again.
onboarding-node-install = Install Node.js
onboarding-node-failed = Trek couldn't install Node.js

## Appearance

onboarding-text-sample = Conversations read like this. Agents answer in the same size.
onboarding-motion-note = Fades instead of slides, and the working animations hold still. Trek also follows the system's setting.
onboarding-appearance-title = How Trek looks
onboarding-appearance-note = Pick a theme and how the window looks. It changes as you choose, and it's all in Settings › { settings-page-appearance } later.

## Permissions, on a Mac

onboarding-permission-installed-app = In the installed app
onboarding-permission-allow = Allow…
onboarding-permission-open = Open Settings…
onboarding-permission-denied = { $why } Turned off: turn Trek on in System Settings.
onboarding-permission-drop = Not in the list? Drag Trek into it, then turn it on.
onboarding-permissions-title = Allow what Trek uses
onboarding-permissions-note = macOS asks for each one once. All of them can wait: Trek works without them, minus the feature each is for. { $granted } of { $count } allowed.
onboarding-permissions-how = { onboarding-permission-allow } shows macOS's own prompt. { onboarding-permission-open } goes straight to the right list in System Settings, with Trek's icon beside it to drag in. This page updates the moment a permission changes. Screen Recording can ask you to reopen Trek once it's on.

## Agents

onboarding-agents-looking = Looking on { -this-computer } for the agents you already use…
onboarding-agents-none = None of the agents Trek runs is on { -this-computer } yet. Install one below, sign in to it, and it's ready: Trek uses each vendor's own CLI with your login.
onboarding-agents-found = { $connected } of { $found } found on { -this-computer } { $connected ->
    [one] is
   *[other] are
} ready. Trek runs each vendor's own CLI with the login you have, so subscriptions just work; your credentials never pass through Trek.
onboarding-agent-not-signed-in = Not signed in · { $detail }
onboarding-agents-title = Your agents and subscriptions
onboarding-agents-scanning = Scanning for agent CLIs and their logins…
onboarding-agents-not-installed = Not installed
onboarding-agents-add = Add another agent…
onboarding-agents-note = Install and Sign in run in the terminal below; Trek looks again when they finish.

## API keys

onboarding-key-saved-in-note = Saved in { -credential-store } · { $note }
onboarding-key-saved-in = Saved in { -credential-store }
onboarding-key-get = Get a key ↗
onboarding-keys-title = Bring your own API keys
onboarding-keys-note = Optional. Use models straight from a provider, billed to your key. Keys are kept in { -credential-store }, never in Trek's files. A subscription through an agent above needs none.
onboarding-keys-more = { $count } more providers

## Local models

onboarding-local-running = Running · { $count ->
    [one] 1 model
   *[other] { $count } models
}
onboarding-local-use = Use in Trek
onboarding-local-installed = Installed, not running. Start it and Trek finds it on its usual port.
onboarding-local-not-installed = Not installed.
onboarding-local-title = Models on this machine
onboarding-local-found = Free, private, and offline. { $count } models found on { -this-computer }: pick them in the composer like any other.
onboarding-local-none = Free, private, and offline. Trek finds { -local-servers } on { -this-computer } on their usual ports; there's nothing to set up.

## Approvals

onboarding-approvals-locked = No prompts and no sandbox. Unlock it later in Settings › { settings-page-permissions }.
onboarding-approvals-title = How much should agents ask first?
onboarding-approvals-note = The default for new threads. Change it for any thread from the composer.

## Phone and other machines

onboarding-phone-starting = Starting the phone server…
onboarding-pair-web-how = It opens Trek's web remote in an Android phone's browser, which pairs with { -this-computer }. When the browser asks to look for devices on your network, allow it. No camera? Open this link on the phone (it holds the code, so send it only to yourself):
onboarding-pair-type = No camera? Choose “Enter address and code” on the phone and type:
onboarding-phones-paired = { $count } paired
onboarding-pair-note = A code to scan with a phone, in Trek on iPhone or in its browser; it works once, for a few minutes.
onboarding-connect-note = Follow every thread, answer approvals and questions, and start work from your phone. Off, nothing listens.
onboarding-machines-paired = Other machines · { $count } paired
onboarding-machine-another = Another machine
onboarding-machine-note = Start threads on another computer running Trek from { -this-computer }: they run there and show here.
onboarding-phone-title = Your phone and other machines
onboarding-phone-note = Optional. The agents keep running on { -this-computer }; these just reach them from elsewhere. Connections are encrypted, and each device checks it's talking to { -this-computer }.
onboarding-phone-where = An iPhone or iPad uses Trek from the App Store. An Android phone uses it in its browser. All of this is in Settings › { settings-page-mobile }.

## The summary at the end

onboarding-theme-system = Match the system
onboarding-agents-none-yet = None yet
onboarding-keys-none = None
onboarding-local-server = { $server } · { $count } models
onboarding-local-none-running = None running
onboarding-phone-on = On
onboarding-imported = { $count } threads from your other agents are in the sidebar.
onboarding-permissions-allowed = { $on } of { $count } allowed
onboarding-summary-phone = Phone
onboarding-change = Change
onboarding-finish-title = You're set
onboarding-finish-note = Here's what you chose. Everything can be changed in Settings.
onboarding-first-thread = Start your first thread in
onboarding-coming-from-note = In { $folder }. Nothing moves, and { $app } goes on working.
onboarding-choose-project = Choose Project

## Installing Node.js, step by step

onboarding-node-finding = Finding the current Node.js LTS release…
onboarding-node-downloading = Downloading Node.js { $version } from nodejs.org · { $percent }%
onboarding-node-downloading-size = Downloading Node.js { $version } from nodejs.org · { $size } MB
onboarding-node-unpacking = Unpacking Node.js { $version }…

## The intro

onboarding-welcome-title = Welcome to Trek
onboarding-welcome-note = Trek runs coding agents such as Claude Code and Codex in one place.
onboarding-welcome-plans = You can use an AI plan you already pay for, or start free.
onboarding-start = Get started
onboarding-setup-first = Set up first
onboarding-setup-first-tip = Theme, agents, keys, local models, approvals and phone, one step at a time

## The picture of Trek beside the welcome: a made-up shop's threads

onboarding-picture = A picture of Trek: three agents at work side by side, and one of them is waiting for you to choose a fix.
onboarding-picture-fix = Fix the checkout timeout
onboarding-picture-notes = Write the release notes
onboarding-picture-docs = Update the docs
onboarding-picture-asked = Checkout times out when someone has a lot in their cart. Can you fix it?
onboarding-picture-answered = Found it. Shipping prices load one item at a time, so a big cart runs past the 30-second limit.
onboarding-picture-which = Which fix do you want?
onboarding-picture-at-once = Load all the prices at once
onboarding-picture-at-once-note = Faster for every cart. Changes 2 files.
onboarding-picture-limit = Raise the limit to 60 seconds
onboarding-picture-limit-note = A quick change, but big carts stay slow.
onboarding-picture-own = Or type your own answer
onboarding-point-agents = Your agents
