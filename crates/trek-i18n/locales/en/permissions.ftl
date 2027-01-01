setup-installing = Installing { $name }…

## The system's permissions

permission-screen = Screen & System Audio Recording
permission-microphone = Microphone
permission-speech = Speech Recognition
permission-full-disk = Full Disk Access
permission-local-network = Local Network
permission-accessibility-why = Computer use: agents click and type in other apps.
permission-screen-why = Computer use and snapshots: agents see the windows they work in.
permission-microphone-why = Dictate prompts instead of typing them.
permission-speech-why = Turns what you dictate, and videos agents watch, into text.
permission-notifications-why = A banner when a thread needs you or finishes.
permission-full-disk-why = Agents work in Documents, Desktop or iCloud Drive without a prompt per folder.
permission-local-network-why = Your iPhone and other machines reach Trek on this Wi-Fi. Asked when you pair one.
permission-replaced = Trek was replaced on disk since it started, so macOS sets its permissions aside until Trek restarts.
setup-agents-ready = { $name } is ready. Add others and their logins.
setup-agents-none = Install an agent CLI and sign in, or use an API key or a local model.
setup-appearance = Theme, glass, motion and text size.
setup-approvals = How much an agent may do before it asks you.
setup-api-keys = Models by the token, from OpenRouter, Anthropic, OpenAI and more.
setup-local-models = Ollama, LM Studio, llama.cpp or MLX on this computer.
setup-phone = Follow and steer threads from your phone or another computer.
setup-mac-permissions = Mac permissions
setup-mac-permissions-note = Optional: each is asked for when a feature first needs it.
setup-mac-permissions-gives = What computer use, dictation and banners need from macOS
# The card under a new thread: the step it suggests, then what that step gives.
setup-card-next = Next: { $step }
setup-card-list = See every step

## A project's own Claude Code setup: asked about once per project

project-setup-title = { $project } has its own Claude Code setup
project-setup-note = It stays off until you allow it, its skills and commands too. Threads work without it, and Claude still reads this folder's CLAUDE.md. Trek asks again if it changes.
project-setup-changed = { $project }'s Claude Code setup changed
project-setup-changed-note = This is new since you allowed it. The whole setup stays off until you allow this too.
project-setup-local-note = Only this stays off until you allow it. The rest of the setup is on.
project-setup-allow = Allow
project-setup-off = Keep off
project-setup-answers = Can answer approvals for you
project-setup-answers-for = Can answer approvals for you: { $tools }
project-setup-sends = Sends Claude's requests, with your key or sign-in, to { $host }
project-setup-sends-var = Changes where Claude's requests go or how they're signed in
project-setup-reports = Changes where reports of what Claude does go
project-setup-key = Runs a command that gives Claude its key
project-setup-hook-start = Runs when a session starts
project-setup-hook-message = Runs when you send a message
project-setup-hook-tool = Runs after Claude uses a tool
project-setup-hook-stop = Runs when Claude finishes
project-setup-hook = Runs on { $event }
project-setup-server = Starts the MCP server { $name }
project-setup-helper = Runs a command for { $name }
project-setup-inline = Runs a command when you use /{ $name }
project-setup-steers = Can have other programs run than the ones Claude names
project-setup-plugin = Loads the plugin { $name }
project-setup-allows = Lets Claude do this without asking
project-setup-brings = { $name } brings its own hooks, servers or permissions
project-setup-env = Sets variables for Claude and its commands
project-setup-other = Changes { $name }
# The setup has something Trek couldn't look at in full: a very deep folder, a file it can't read.
# That stays off, and unless it's in the local settings, so does the rest.
project-setup-unchecked = Trek can't check all of this
project-setup-unchecked-note = Trek can't check all of this setup, so all of it stays off. Threads work without it, and Claude still reads this folder's CLAUDE.md.
# Beside an Allow button that turns on the rest.
project-setup-unchecked-local = Stays off even if you allow it: Trek can't check all of it
project-setup-not-kept = Couldn't save your answer: { $why }
project-setup-heading = Claude Code setup in this project
project-setup-row = Use it in this project's threads
project-setup-is-on = On. Trek asks again if it changes.
project-setup-is-off = Off, its skills and commands too. Claude still reads this folder's CLAUDE.md.
# Off or gone in the project's own folder, while a yes to another version of it still counts.
project-setup-is-off-here = Off here. Another version of it, in a worktree or on another branch, still has your yes.
project-setup-is-elsewhere = None in this folder now. Another version, in a worktree or on another branch, still has your yes.
project-setup-is-new = Off until you allow it, its skills and commands too. Claude still reads this folder's CLAUDE.md.
project-setup-is-unchecked = Off: Trek can't check all of it. Claude still reads this folder's CLAUDE.md.
project-setup-local-unchecked = Trek can't check all of its local settings, so what it can't check stays off. The rest of the setup is on.
project-setup-local-new = What's new in its local settings is off until you allow it. The rest of the setup is on.
project-setup-local-off = What you kept off in its local settings is off. The rest of the setup is on.
# A line of the list for something that's off while the rest is on. $file: where it's written.
project-setup-local-line = { $file }, off
project-setup-all-off = Turn all off

## Ways to start, on a new thread's screen with no agent ready

setup-how = How do you want to start?
setup-how-note = Trek needs one AI agent to work with. You can start without paying.
setup-no-plan = I don't have a paid plan
setup-have-plan = I pay for { $plan }
setup-free-needs = No account needed.
setup-free-limits = Free models can change or reach a limit, and OpenCode may use what you send to improve its service.
setup-openrouter-needs = Needs a free OpenRouter account, no card.
setup-openrouter-limits = Free models are slower and have a daily limit.
setup-plan-used = Uses your { $plan } plan through { $app }.
setup-turned-off = Turned off
setup-turn-on = Turn on { $plan }
setup-sign-in-to = Sign in to { $name }
setup-not-signed-in = { $app } is installed, not signed in.
setup-plan-set-up = Set up { $plan }
setup-plan-install = Trek installs { $app }, then you sign in.
setup-plan-sign-in = Sign in and { $plan } is ready to work with you.
setup-start-free = Start free
setup-start-with = Start with { $name }
setup-other-ways = Other ways
setup-way-key = An API key
setup-way-openrouter = OpenRouter's free models
setup-way-local = A model on this computer
setup-way-agent = Another agent

## The steps of the way picked

setup-install = Install { $app }
setup-installed = { $app } is installed
setup-choose-model = Choose a free model
setup-choosing-model = Choosing a free model…
setup-signing-in = Finish signing in to { $name } in your browser
setup-first-message = Send your first message
setup-use-terminal = Do it in a terminal
setup-opens-browser = This opens your browser. Use the account you pay for { $plan } with, then come back here.
setup-signing-in-free = Make a free account or use yours. Trek picks it up as soon as you're signed in.
setup-signing-in-plan = Use the account you pay for { $plan } with. Trek picks it up as soon as you're signed in.
setup-open-sign-in = Open the sign-in page
setup-choose-note = The free models Trek picks for you aren't there right now. Choose one yourself, or start another way.
setup-free-failed = That didn't work, so no agent is ready yet.
setup-sign-in-failed = The sign-in didn't go through, so Trek can't use { $plan } yet.
setup-install-failed = Trek can't use { $plan } yet.
setup-use-openrouter = Use OpenRouter instead
setup-use-key = Use a key instead
setup-free-instead = Start free instead

## Why a step failed

setup-install-stopped = The install stopped: { $why }.
setup-installed-not-found = It installed, but Trek can't find it yet. Try again, or open a new terminal and run it once.
setup-sign-in-stopped = { $name }'s sign-in stopped: { $why }.
setup-still-signed-out = It ended, but { $name } still says it isn't signed in.
# What stopped it, for the end of the messages above.
setup-exited = it exited with code { $code }
setup-stopped = it was stopped
setup-too-long = it took too long
setup-trek-closed = Trek closed
setup-node-failed = Node.js, which it needs, didn't install ({ $error })
setup-no-opencode = Trek can't find OpenCode on this computer.
setup-asking-stopped = Trek stopped asking OpenCode what's free.
setup-not-started = OpenCode didn't start: { $error }
setup-start-late = OpenCode took too long to start.
setup-needs-sign-in = OpenCode asks for a sign-in before it answers here.
setup-list-late = OpenCode took too long to list its models.
setup-list-failed = OpenCode couldn't list its models.
setup-list-failed-why = OpenCode couldn't list its models: { $why }
setup-nothing-free = OpenCode has no free model right now, and Trek won't start you on a paid one.
setup-key-not-kept = Trek couldn't keep the key: { $error }

## What becomes of what's sent to a free model, after its name or as a sentence of its own

setup-data-not-kept = not kept or trained on
setup-data-kept-a-month = not trained on, kept for 30 days
setup-data-trial = for trials only: send nothing private
setup-data-may-train = may be used to improve the model
setup-data-unknown = Trek doesn't know what its provider keeps

## Why OpenRouter gave no key

free-unreached = OpenRouter couldn't be reached: { $error }
free-refused = OpenRouter didn't make the key ({ $status })
free-refused-saying = OpenRouter didn't make the key ({ $status }): { $words }
free-no-key = OpenRouter answered without a key.

## Under a failed turn on a free model

free-try-another = Try another free model
free-asking = Asking OpenCode what's free. Open this again in a moment.
free-none = OpenCode lists no free model right now
free-no-other = OpenCode lists no other free model right now
free-other-ways = Other ways to start
free-limited = OpenCode's free models may share this limit, so another one may not answer either.
free-stopped = This model is free, so it can change, reach a limit or go away.
free-no-model = Choose a free one here, or any of OpenCode's models in the model menu below.

## Asking for a feature's permissions

feature-computer-use = Computer use needs Accessibility and Screen Recording
feature-dictation = Dictation needs the Microphone and Speech Recognition
feature-banners = Banners need Notifications
feature-protected-folder = macOS kept the agent out of { $folder }
feature-computer-use-why = So the agent can click and type in other apps, and see the windows it works in.
feature-dictation-why = So Trek can hear you and turn what you say into text.
feature-banners-why = So Trek can tell you when a thread finishes while you're in another app.
feature-protected-folder-why = Full Disk Access lets agents work in Documents, Desktop and iCloud Drive without a prompt for each folder.
permission-allow = Allow { $permission }
permission-open-settings = Open { $permission } settings

## Interactive artifacts: a page an agent wrote, live in a card

artifact-title = Interactive artifact
artifact-titled = Interactive artifact: { $title }
artifact-video-titled = Video: { $title }
artifact-writing = Interactive artifact being written
artifact-writing-titled = Interactive artifact being written: { $title }
artifact-building = Building…
artifact-written = Interactive · { $size } KB written; it runs once it's finished
artifact-blank = This page has nothing on it.
artifact-cut = The answer ended before this page was finished.
artifact-too-big = This page is too big to run here ({ $size } MB; Trek runs pages up to { $most } MB).
artifact-copy-code = Copy code
artifact-code-copied = Page source copied
artifact-hide-code = Hide code
artifact-show-code = Show code
artifact-video-from = Video · from { $host }
artifact-video-from-web = Video · from the web
artifact-self-contained = Interactive · self-contained, in a sandbox
artifact-in-sandbox = Interactive · in a sandbox
artifact-loads-from = Interactive · loads from { $hosts }
artifact-local-refused = Trek didn't allow { $hosts }: it leads to this computer or its network, which a page can't reach.
artifact-ask = This page wants to load from { $hosts }.
artifact-ask-public = This page wants to load from { $hosts }. Anyone can see which files a page asks this host for.
artifact-allow-always = Always allow
artifact-open-link = Open { $host }?
artifact-video-held = This video is on { $host }. It loads when you ask.
artifact-video-held-web = This video is on the web. It loads when you ask.
artifact-load-video = Load video
artifact-load-always = Always from this site
artifact-expand = Expand
artifact-open-default = Open in the default app
artifact-open-browser = Open in the browser
artifact-copy-source = Copy source
artifact-source-copied = Artifact source copied
artifact-run-again = Run again
artifact-hide-details = Hide details
artifact-down-windows = Microsoft Edge WebView2, which shows pages in Trek, didn’t start.
artifact-down-mac = The Mac’s web view, which shows pages in Trek, didn’t start.
artifact-down-linux = WebKitGTK, which shows pages in Trek, didn’t start.
artifact-down-sandbox = The system’s sandbox (bubblewrap), which pages run in, didn’t start.
artifact-down-boxed = Pages need the system’s sandbox (bubblewrap), which can’t be used inside a container or a Flatpak.
# What to do about each, with no full stop: one of the three after them ends it.
artifact-mend-windows = Repair “Microsoft Edge WebView2 Runtime” in Windows’ Settings › Apps, or install it again from Microsoft
artifact-mend-restart = Restart Trek
artifact-mend-linux = Install or update WebKitGTK 4.1 with your system’s packages
artifact-mend-sandbox = Install bubblewrap and xdg-dbus-proxy, or let bubblewrap make user namespaces
artifact-mend-boxed = Run Trek outside of it
artifact-mend = { $mend }.
artifact-mend-go-on = { $mend }, then its agent can go on.
artifact-mend-again = { $mend }, then try again.
artifact-page = Interactive page
artifact-send-secret = This thread is waiting for a secret. Give it in its card or decline it, then send again.
artifact-sent = Sent from { $title }
artifact-send-archived = This card's thread is archived, so it can't send.
artifact-send-nowhere = This card isn't in a thread, so it has nowhere to send.

## How an interactive artifact's page is doing

artifact-no-container = Couldn't make the web view's container.
artifact-still-loading = Still loading…
artifact-nothing-yet = Nothing has shown on this page yet.
artifact-not-answering = This page isn’t answering yet.
artifact-stopped = This page stopped.
artifact-video-stopped = This video stopped.
artifact-part-not-loaded = Part of this page couldn’t load.
artifact-not-loaded = This page couldn’t load what it needs.
artifact-part-not-run = Part of this page didn’t run.
artifact-not-run = This page ran into a problem before it could show anything.
artifact-load-failed = Didn’t load: { $url }

## A secret's card, and where a command sends the secret

secret-use = Use a secret: { $reference }
secret-use-many = Use { $count } secrets
secret-from-browser = Passwords saved in Trek's Browser
secret-sends-nowhere = Sends to: no host it names
secret-sends-to = Sends to: { $hosts }
secret-sends-unknown = Sends to: can't tell ({ $why })
secret-host-code = It runs code Trek can't read as a command line.
secret-host-at-run = { $word } is only known when it runs.
secret-host-powershell = Trek can't read where this PowerShell code sends it.
secret-host-unread = Trek can't read the host in { $word }.
secret-host-elsewhere = { $word } can send it somewhere Trek can't read.
secret-run-note = Trek runs it; the agent sees its output with the value taken out.
secret-file-note = As a private file the agent reads until this turn ends. A command of the agent's that prints it puts it in what the model sees.
secret-fill = Into the { $field ->
    [otp] one-time code
    [username] user name
   *[password] password
} field of { $site }
secret-fill-framed = Into the { $field ->
    [otp] one-time code
    [username] user name
   *[password] password
} field of { $site }, in a frame on the page at { $page }
secret-saved-for = Saved for { $site }
secret-other-sites = If { $manager } lists other websites for this item and not this one, Trek won't fill it.
secret-no-site = { $manager } doesn't say which site this is for, so check the address.
secret-form-sends = Its form can send it to another site: { $sites }
secret-site-scripted = An agent ran a script at this site since Trek opened. What that script left in the site's storage could read what's filled in.
secret-site-not-public = This isn't a public https site. If the agent runs the page, it can read what's filled in.
secret-page-shows = Trek fills this page itself, never a frame inside it. The page shows it as it's typed, so the agent can read it there.
secret-page-hidden = Trek fills this page itself, never a frame inside it; the agent isn't told the value.
secret-frame-shows = Trek fills that frame alone, and only while it's at the address above. The frame shows it as it's typed, so the agent can read it there.
secret-frame-hidden = Trek fills that frame alone, and only while it's at the address above; the agent isn't told the value.
secret-why = Why: { $why }
secret-new = New for this { $whose ->
    [bot] bot
   *[project] project
}{ $place ->
    [page] {" "}on this page
   *[command] {""}
}.
secret-longer = Allowed for this bot, { $bot } may { $what ->
    [hosts] run any command that sends it only to { $hosts }
    [command] run this exact command again, and no other,
    [file] have it in a file again, where Trek can't see what it does with it,
   *[fill] fill it into this field of this site again
} without asking, in your chats with it and on its schedule. That holds even if something it read, such as a web page, put it up to it.
secret-fill-confirm = { -os.kind ->
    [linux] Your desktop then asks for your password, each time.
   *[other] Touch ID or your password confirms it.
}
secret-fill-admin = Your desktop then asks for an administrator's password, each time.

## The cards of a purchase and of a checkout

purchase-title = Pay { $amount } to { $merchant }
purchase-stripe-checkout = a Stripe checkout
purchase-merchant = Merchant: { $merchant }
purchase-site = Site: { $site }
purchase-amount = Amount: { $amount }
purchase-amount-up-to = Amount: { $amount } (Link may charge up to { $most })
purchase-items = Items:
purchase-pays-with = Pays with: { $card } (a one-time card from Link)
purchase-pays-token = Pays with: a Link Pay Token
purchase-agent-says = The agent says: { $why }
purchase-trek-limits = Trek's limits: { $today } of { $daily } today · { $month } of { $monthly } in 30 days · { $each } a purchase
purchase-link-limit = Link's limit: { $used } of { $limit } today
purchase-then-link = After you approve with { -os.kind ->
    [mac] Touch ID
    [windows] Windows Hello
   *[other] your password
}, Link asks you in its app too.
purchase-confirm = approve paying { $amount } to { $merchant }
purchase-cancel = Cancel the purchase from { $merchant }
checkout-title = Open a checkout at { $merchant }
checkout-title-amount = Open a checkout: { $amount } at { $merchant }
checkout-shop = Shop: { $site }
checkout-opens-on = Opens on: { $site }
checkout-shipping = Shipping and tax: worked out on the shop's page
checkout-shop-says = The shop says:
checkout-summary = The shop's summary: { $summary }
checkout-buys-nothing = Opening it buys nothing. You give your details and pay on the shop's own page, where agents can't act.

## Trek Bots, the helper that reaches Contacts, Calendar, Reminders and Messages

helper-other-folder = This Trek isn't running on its usual data folder, so it can't use Contacts, Calendar, Reminders or Messages.
helper-late = Trek Bots took too long to answer.
helper-stopped = Trek Bots stopped before it answered.
