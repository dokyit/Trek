## The Browser's tabs and toolbar

browser-tab-new = New Tab
browser-new-tab = New tab
browser-tab-keep-awake = Keep awake
browser-tab-close = Close tab
browser-tab-bot = { $name }'s browser profile
browser-address-hint = Search or enter address
browser-empty = Search or enter an address
browser-nav-back = Back
browser-nav-forward = Forward
browser-nav-stop = Stop
browser-more = More
browser-pick = Pick an element for the chat
browser-pick-hint = Click an element on the page to add it to the chat
browser-pick-cancel = Esc to cancel
browser-pick-unchecked = Trek couldn't check what was picked on this page.
browser-get-webview2 = Get WebView2

## The Browser's ⋯ menu

browser-scheme = Pages
browser-scheme-auto = Auto
browser-scheme-light = Light
browser-scheme-dark = Dark
browser-scheme-auto-tip = Pages: Auto, as Trek's theme (click for Light)
browser-scheme-light-tip = Pages: Light (click for Dark)
browser-scheme-dark-tip = Pages: Dark (click for Auto)
browser-force-dark = Darken pages with no dark theme
browser-block-networks = Block ad and tracker networks
browser-block-trackers = Block trackers
browser-copy-url = Copy URL
browser-hard-reload = Hard reload
browser-open-default = Open in default browser
browser-open-safari = Open in Safari
browser-passwords = Passwords…
browser-devtools = Developer tools
browser-devtools-extension = { $name } panels
browser-clear-data = Clear cookies and site data
browser-data-cleared = Cleared browsing data

## The ad blocker

browser-block-ads-lists = Block ads (uBlock Origin's lists)
browser-block-ads-with = Block ads ({ $name })
browser-block-ads-everywhere = Block ads on every site…
browser-allow-ads = Allow ads on { $site }
browser-block-element = Block an element…
browser-webview2-silent = WebView2 didn't answer.
browser-adblock-installed = Installed { $name }: it blocks ads in every tab
browser-adblock-install-failed = Couldn't install the ad blocker: { $error }

## Screenshots and downloads

browser-capture = Screenshot the page into the chat
browser-capture-permission = Screen capture failed — check Screen Recording permission for Trek.
browser-capture-too-large = image too large
browser-capture-nothing = Nothing to capture.
browser-capture-failed = Couldn't capture the page: { $error }
browser-capture-closed = The page closed before it was captured.
browser-capture-blank = Couldn't capture the page: it didn't draw.
browser-downloading = Downloading { $name }…
browser-downloaded = Downloaded { $name } to { $folder }
browser-downloaded-unnamed = Downloaded the file
browser-download-failed = Couldn’t download { $name }. Try the link again.
browser-download-failed-unnamed = Couldn’t download the file. Try the link again.
browser-downloads-folder = Downloads

## What a page asks of the user

browser-sheet-tab = Show as a tab
browser-site-outside = Open in your browser
browser-site-back = Back to { $site }
browser-ask-this-page = This page
browser-ask-its-app = its app
browser-ask-says = { $site } says
browser-ask-camera = { $site } wants to use your camera
browser-ask-microphone = { $site } wants to use your microphone
browser-ask-camera-microphone = { $site } wants to use your camera and microphone
browser-ask-location = { $site } wants to know your location
browser-ask-app = { $site } wants to open { $app }
browser-ask-no-app = { $site } tried to open a { $scheme }: link, which no app on { -this-computer } opens
browser-ask-file = { $site } wants to open { $file }, a file on { -this-computer }
browser-ask-deny = Don’t allow

## The page shown when a load fails: its heading, the heading on its tab, and why

browser-error-reach = Can’t reach this page
browser-error-reach-tab = Can’t reach page
browser-error-open = Can’t open this page
browser-error-open-tab = Can’t open page
browser-error-secure = Can’t connect securely
browser-error-crashed = This page stopped working
browser-error-check = Check the address, or make sure the server is running.
browser-error-port = Port { $port } is kept for another kind of service, so browsers don’t open pages on it. If it’s your own server, run it on another port.
browser-error-not-found = Trek can’t find the server at { $host }. Check the address for typos.
browser-error-refused = { $host } refused to connect. If it’s your own server, make sure it’s running.
browser-error-unreached = { $host } couldn’t be reached. If it’s your own server, make sure it’s running.
browser-error-slow = { $host } took too long to respond.
browser-error-lost = The network connection was lost while the page loaded.
browser-error-offline = { -os.kind ->
    [mac] This Mac
    [windows] This PC
   *[other] This computer
} isn’t connected to the internet.
browser-error-certificate = { $host }’s certificate isn’t valid, so the connection could be someone else’s. { $browser } would warn here too.
browser-error-certificate-date = { $host }’s certificate has expired or isn’t valid yet. Check { -this-computer }’s date and time.
browser-error-no-tls = A secure connection to { $host } couldn’t be made.
browser-error-unreadable = { $host } sent an answer the browser couldn’t read.
browser-error-redirects = { $host } redirected too many times. Clearing its cookies (⋯ menu) may help.
browser-error-sign-in = { $host } asks for a sign-in the browser can’t show here. Open it in your default browser from the ⋯ menu.
browser-error-plain = { $host } doesn’t offer a secure connection (https), and macOS blocks the plain one.
browser-error-no-file = There’s no file at this address.
browser-error-scheme = Trek’s browser can’t show { $scheme }: addresses.
browser-error-kind = The page sent a kind of file the browser can’t show.
browser-error-forbidden = The browser doesn’t allow this address, so it can’t be opened here.
browser-error-scripts = This tab collected more page scripts than the browser can hand to a new page. Close the tab and open the page in a new one.
browser-error-blocked = The ad and tracker blocker stopped this page. Allow ads on this site from the ⋯ menu to load it.
browser-error-other = The load stopped with an error ({ $error }).
browser-error-process = Its web content process ended, more than once. Try again, or open it in your default browser from the ⋯ menu.

## The page a new tab opens on

browser-start-search = Search Google or enter an address
browser-start-port = Type a port like { $port } to open { $address }
browser-start-servers = Local servers
browser-start-rescan = Rescan
browser-start-looking = Looking for dev servers…
browser-start-no-servers = No dev servers running on common ports.
browser-start-links = Quick links

## An agent using the Browser

browser-agent-using = Agent is using the browser
browser-agent-used = Agent used the browser
browser-agent-stop-tip = Take the browser back: the agent's browser tools stop for this turn
browser-agent-taken = You have the browser
browser-agent-taken-note = The agent can use it again in its next turn
browser-agent-hand-back = Hand back
browser-agent-waiting = Waiting for your approval…
browser-agent-opening = Opening a page…
browser-agent-reading = Reading the page…
browser-agent-clicking = Clicking…
browser-agent-typing = Typing…
browser-agent-signing-in = Filling a sign-in…
browser-agent-pressing = Pressing a key…
browser-agent-choosing = Choosing an option…
browser-agent-pointing = Pointing…
browser-agent-scrolling = Scrolling…
browser-agent-waiting-page = Waiting on the page…
browser-agent-screenshot = Taking a screenshot…
browser-agent-script = Running a script…
browser-agent-history = Moving through history…
browser-agent-tabs = Working with tabs…

## What an agent asks to do, on its thread's approval card (after "<Agent> wants to:")

browser-allow-page = the page
browser-allow-other-site = another site
browser-allow-this-computer = this computer
browser-allow-element = an element
browser-allow-the-element = the element
browser-allow-framed = It's in a frame from { $frame } inside the page at { $page }.
browser-allow-unchecked-click = click { $element } on { $site }
browser-allow-unchecked-type = type into { $element } on { $site }
browser-allow-unchecked-press = press a key at { $element } on { $site }
browser-allow-unchecked-click-note = Trek couldn't check this page in its own script world (the isolated world failed to start), so it can't be trusted to say what { $element } does. The agent wants to click it anyway.
browser-allow-unchecked-type-note = Trek couldn't check this page in its own script world (the isolated world failed to start), so it can't be trusted to say what { $element } does. The agent wants to type into it anyway.
browser-allow-unchecked-press-note = Trek couldn't check this page in its own script world (the isolated world failed to start), so it can't be trusted to say what { $element } does. The agent wants to press a key at it anyway.
browser-allow-untrusted = Trek's check of this page ran in the page's own world, so it can't be trusted to say what { $element } does.
browser-allow-untrusted-unnamed = Trek's check of this page ran in the page's own world, so it can't be trusted to say what it does.
browser-allow-outgoing-open = Open a page at { $site }
browser-allow-outgoing-open-note = The address is sent to { $site }, so check that nothing of yours is in it.
browser-allow-outgoing-type = Type into a page at { $site }
browser-allow-outgoing-type-note = { $site } can read what's typed there, sent or not.
browser-allow-file = Open a file from this computer
browser-allow-file-note = The agent wants to open { $file } in the Browser, and read it.
browser-allow-script = Run a script in { $site }
browser-allow-password = Type into a password field on { $site }
browser-allow-password-note = The agent wants to type into { $element } on { $page }.
browser-allow-download = Download a file from { $site }
browser-allow-download-note = The agent wants to click { $element }, which downloads { $file }.
browser-allow-form = Send a form from { $from } to { $to }
browser-allow-form-click = The agent's click on { $element } submits a form on { $page } to { $action } (another site).
browser-allow-form-space = The agent's Space on { $element } submits a form on { $page } to { $action } (another site).
browser-allow-form-enter = The agent's Enter in { $element } submits a form on { $page } to { $action } (another site).
browser-allow-script-buys = Something on this page buys or pays, and a script could press it, so Trek asks every time.
browser-allow-script-may-buy = Trek couldn't look through the whole page for something that buys or pays, which a script could press, so it asks.
browser-allow-purchase = Go on with a purchase on { $site }
browser-allow-purchase-click = The agent wants to click { $element } on { $site }. It may place an order or pay, so Trek asks every time.
browser-allow-purchase-enter = The agent wants to press Enter in { $element } on { $site }. It may place an order or pay, so Trek asks every time.
browser-allow-screenshot = Take a screenshot of { $site }
browser-allow-screenshot-note = If the page shows the password, the screenshot does too.
browser-allow-filled-page = This page holds a password Trek filled in for you, and a script can read it. Allow this only if you know what the script does.
browser-allow-filled-tab = Another tab of this site holds a password Trek filled in for you, and a script can read it. Allow this only if you know what the script does.

## A site's request for a passkey, on the bar above its page

browser-passkey-offer = Sign in to { $site } with a passkey Trek keeps
browser-not-now = Not now
browser-passkey-use-password = Use saved password
browser-passkey-sign-in = Sign in
browser-passkey-confirm-create = On { $site }: confirm it’s you to create the passkey
browser-passkey-confirm-use = On { $site }: confirm it’s you to use your passkey
browser-system-prompt = Touch ID or your Mac’s password, in the system’s own prompt.
browser-passkey-on-thread = On { $site }: an agent’s passkey request waits on its thread
browser-passkey-on-thread-note = Allow or deny it on the thread’s approval card.
browser-passkey-already = On { $site }: Trek already has a passkey for this account
browser-passkey-already-note = Nothing will be added. Sign in with it, or delete it in Settings › { settings-page-passwords } first.
browser-passkey-create = On { $site }: create a passkey for “{ $account }”?
browser-passkey-create-note = Trek keeps it on { -this-computer } and signs you in with it in this browser. It is not saved to iCloud Keychain or a password manager.
browser-passkey-replace-note = Trek keeps it on { -this-computer } and signs you in with it in this browser, in place of the passkey it has for this account now. It is not saved to iCloud Keychain or a password manager.
browser-passkey-none = On { $site }: Trek has no passkey for this site
browser-passkey-none-note = Sign in another way and add a passkey in the account’s security settings: Trek keeps it for next time.
browser-passkey-sign-in-as = On { $site }: sign in as “{ $account }”?
browser-passkey-sign-in-which = On { $site }: sign in with a passkey. Which account?
browser-passkey-kept-note = Touch ID or your password confirms it. The passkey is one Trek keeps on { -this-computer }.
# As $account, where an account has no name
browser-passkey-your-account = your account
browser-passkey-an-account = an account
browser-passkey-saved = Passkey for { $account } on { $site } saved in Trek on { -this-computer }
browser-passkey-saved-keychain = Passkey for { $account } on { $site } saved in Trek on { -this-computer } (in { -credential-store }: { -this-computer } has no Secure Enclave)
# The next two end macOS's own sentence, “Trek is trying to …”
browser-passkey-reason-create = create a passkey for { $account } on { $site }
browser-passkey-reason-sign-in = sign in to { $site } as { $account }
browser-passkey-not-verified = this Mac couldn't verify you: { $error } ({ $code })
browser-allow-passkey-create = Create a passkey on { $site } for “{ $account }”
browser-allow-passkey-create-note = A page in the Browser ({ $page }) asked for it while the agent was using the Browser. Allowing it adds a passkey to that account, kept in Trek on this Mac; Touch ID confirms it. It is asked each time.
browser-allow-passkey-use = Sign in to { $site } with your passkey for “{ $account }”
browser-allow-passkey-use-one = Sign in to { $site } with one of your passkeys
browser-allow-passkey-use-note = A page in the Browser ({ $page }) asked for it while the agent was using the Browser. Allowing it signs the Browser in to that account; Touch ID confirms it. It is asked each time.

## Filling and saving a password, on the bar above a page

browser-password-offer = Fill a password Trek keeps for { $site }
browser-password-unlock = Unlock your computer's keyring to use the passwords Trek keeps
browser-password-framed-site = { $site } in a frame on { $page }
browser-password-framed-note = This sign-in is a frame from { $site } on the page at { $page }.
browser-password-fill = Fill
browser-password-fill-saved-for = On { $site }: fill “{ $account }”, saved for { $saved }?
browser-password-fill-account = On { $site }: fill “{ $account }”?
browser-password-fill-which = On { $site }: fill which password?
# $confirms is `browser-password-fill-note`, `-admin` or `-lately`.
browser-password-fill-frame-note = Trek fills that frame alone, with a password saved for { $sites }. { $confirms }
browser-password-fill-other-note = It's a password saved for { $sites }. { $confirms }
browser-password-fill-note = { -os.kind ->
    [linux] Your computer's password confirms it.
   *[other] Touch ID or your password confirms it.
}
browser-password-fill-admin = Trek has your desktop ask for an administrator's password first.
browser-password-fill-lately = You gave your computer's password a moment ago, so it isn't asked for again.
browser-password-save-account = On { $site }: save “{ $account }”?
browser-password-update-account = On { $site }: update “{ $account }”?
browser-password-save-note = { -os.kind ->
    [linux] Trek keeps it on { -this-computer }, sealed under a key in your computer's keyring, and offers it only on this site. Settings › { settings-page-passwords } has everything it keeps.
   *[other] Trek keeps it on { -this-computer }, sealed under a key in your login keychain, and offers it only on this site. Settings › { settings-page-passwords } has everything it keeps.
}
browser-password-save-frame-note = { -os.kind ->
    [linux] Trek keeps it for { $site } on { -this-computer }, sealed under a key in your computer's keyring, and offers it only to that site. Settings › { settings-page-passwords } has everything it keeps.
   *[other] Trek keeps it for { $site } on { -this-computer }, sealed under a key in your login keychain, and offers it only to that site. Settings › { settings-page-passwords } has everything it keeps.
}
browser-password-update = Update
browser-password-windows = On { $site }: close its other windows first
browser-password-windows-note = An agent ran a script in this page or in a window it shares with another tab, and that could read a password Trek fills in. Close the other window, reload this page, and the key fills it.
browser-password-reload = On { $site }: reload the page, then fill
browser-password-reload-note = An agent ran a script on this page or another tab of this site, and it could read a password Trek fills in. Reloading starts them afresh; the key fills it then.
browser-password-reload-frame-note = An agent ran a script on this page, or in another tab at { $site }'s site, and it could read a password Trek fills in. Reloading starts them afresh; the key fills it then.
browser-password-confirm = On { $site }: confirm it’s you
browser-password-confirm-desktop = Your computer’s password, in your desktop’s own window, if it asks.
browser-password-confirm-admin = An administrator’s password, in your desktop’s own window, if it asks.
browser-password-saved = Password saved
browser-password-updated = Password updated
browser-password-reason = fill your password for { $account } on { $site }
browser-password-reason-saved-for = fill your password for { $account }, saved for { $saved }, on { $site }

## Why a rule of an imported uBlock Origin was skipped, after a count

browser-skip-redirects = URL-rewriting redirects
browser-skip-methods = request methods
browser-skip-conditions = other conditions
browser-skip-regexes = regexes
browser-skip-patterns = patterns
browser-skip-domains = domains
browser-skip-actions = unknown actions
browser-skip-unreadable = unreadable

## Importing uBlock Origin, and Trek's own blocker

browser-adblock-extension = Installed as a browser extension
browser-adblock-rules = { $total } rules → { $active } active, { $skipped } skipped
browser-adblock-rules-redirects = { $total } rules → { $active } active, { $skipped } skipped ({ $redirects } redirects as blocks)
browser-adblock-hiding = { $count } element-hiding rules
browser-adblock-no-manifest = That folder has no manifest.json: pick the extension's own folder.
browser-adblock-too-large = That file is too large to be an extension.
browser-adblock-archive = The archive has no manifest.json.
browser-adblock-unreadable = Couldn't read { $path }: { $error }
browser-adblock-not-json = { $path } isn't valid JSON: { $error }
browser-adblock-not-rules = { $path } isn't a list of rules.
browser-adblock-no-rules = { $name } lists no declarativeNetRequest rules, which is what Trek's blocker reads. Pick a uBlock Origin build with a rulesets folder (or uBlock Origin Lite).
browser-adblock-copy-failed = Couldn't copy the extension: { $error }
browser-adblock-damaged = The ad blocker's rules are damaged: import again.
browser-adblock-importing = Importing…
browser-adblock-import-failed = Couldn't import: { $error }
browser-adblock-compiling = Compiling…
browser-webkit-silent = WebKit didn't answer.
browser-adblock-compile-failed = The ad blocker's rules didn't compile: { $error }
browser-blocker-first-download = Downloads the lists first, about { $size } MB
browser-blocker-fetching = Fetching uBlock Origin's lists…
browser-blocker-stopped = The fetch stopped.
browser-blocker-scriptlets-reading = Reading uBlock Origin's scriptlets…
browser-blocker-building = Building the ad blocker…
browser-blocker-no-lists = No filter list could be fetched.
browser-blocker-compiling = Compiling the ad blocker's rules…
browser-blocker-rules = { $lists } lists · { $filters } network filters → { $rules } WebKit rules
browser-blocker-filters = { $lists } lists · { $filters } network filters
browser-blocker-scriptlets = { $count } scriptlets (uBlock Origin { $version })
browser-blocker-stale = { $count } lists not updated
browser-adblock-import-button = Import
browser-adblock-not-compiled = WebKit couldn't compile the rules.
browser-adblock-no-store = WebKit's rule store couldn't be opened.

## The Extensions page's starter list

browser-starter-ublock = Blocks ads and trackers with declarativeNetRequest rules.
browser-starter-dark = A dark theme for every website.
browser-starter-grammarly = Marks mistakes as you type. Its corrections need a Grammarly account.
browser-starter-passwords = Password manager.
browser-starter-vimium = Keyboard shortcuts for browsing, Vim style.
browser-starter-badger = Learns to block invisible trackers.
browser-starter-react = Inspect React components.
browser-starter-row = { $blurb } It { $why }.
browser-starter-verdict = { $verdict }: it { $why }.
browser-starter-ublock-webview2 = blocks ads and trackers, but its popup (a site's own setting) can't open: WebView2 shows no extension popups
browser-starter-dark-webview2 = darkens pages, but its popup (its settings) can't open: WebView2 shows no extension popups
browser-starter-grammarly-webview2 = needs a sign-in through its popup, which WebView2 doesn't show
browser-starter-bitwarden-webview2 = its vault opens in its popup, which WebView2 doesn't show
browser-starter-1password-webkit = signs in to your account on its setup page; unlocking it with the 1Password app may not work, as that app pairs only with browsers it knows
browser-starter-1password-webview2 = needs its popup and native messaging to the 1Password app, which WebView2 has neither of

## What an extension may do, listed under “It can:”, “It will be able to:” and “… wants to:”

browser-extension-no-manifest = There's no manifest.json in it: it isn't an unpacked extension.
browser-extension-bad-manifest = Its manifest.json doesn't parse ({ $error }).
browser-can-all-sites = Read and change everything on every website
browser-can-sites = Read and change your data on { $sites }
browser-can-sites-more = Read and change your data on { $sites } and { $count } more
browser-can-tabs = See your open tabs and their addresses
browser-can-history = Read and change your browsing history
browser-can-bookmarks = Read and change your bookmarks
browser-can-cookies = Read and change cookies
browser-can-read-clipboard = Read what you copy
browser-can-write-clipboard = Change what's on the clipboard
browser-can-downloads = Manage your downloads
browser-can-other-apps = Talk to other apps you have installed
browser-can-navigation = See where your pages go
browser-can-requests = See the requests pages make
browser-can-block = Block content on any page
browser-can-script = Run its scripts in pages
browser-can-notify = Show notifications
browser-can-privacy = Change privacy settings
browser-can-manage = Manage your other extensions
browser-can-identity = Know who you are signed in as
browser-can-location = Know your location
browser-can-start-program = Start { $program }, a program on { -this-computer } outside Trek, and exchange messages with it ({ $path })
browser-extension-unnamed = Extension { $id }

## Updating an extension

browser-extension-manifest-changes = its manifest changes: { $keys }
browser-extension-update-waits = Version { $version } is out, and asks for more: { $asks }. Install it again from the store to allow that.
browser-extension-folder-gone = Its folder is gone.
browser-extension-unreadable = WebKit couldn't read it.
browser-extension-translated-part = Its manifest has a translated text for “{ $part }”: only what's shown can be one.
browser-extension-background-outside = Its background script is outside its own folder.
browser-extension-background-unreadable = Its background can't be read ({ $error }).
browser-extension-background-odd = Its background doesn't start as Trek has it start. Remove it and install it again.
browser-extension-asks-other-pages = It asks to run inside other extensions' pages.
browser-extension-folder-unreadable = Its folder can't be read ({ $error }).
browser-extension-manifest-unreadable = WebKit couldn't read its manifest.
browser-extension-not-cleared = What was stored before it was removed couldn't be cleared. Turn it off and on to try again.
browser-extensions-need-macos = Extensions need macOS 15.4 or later.
browser-extension-sign-in = { $name }: sign in

## Why an extension's package was refused, after “The store's package was refused: ”

browser-package-header-cut = The package's header is cut short.
browser-package-header-damaged = The package's header is damaged.
browser-package-not-one = It isn't an extension package.
browser-package-cut = The package is cut short.
browser-package-not-crx3 = Only CRX3 packages are taken.
browser-package-proof = A key proof is incomplete.
browser-package-no-id = The package says no id.
browser-package-other = The package is for another extension ({ $id }).
browser-package-unsigned = The package isn't signed.
browser-package-signature = A signature on the package doesn't check out.
browser-package-own-key = The package isn't signed with the extension's own key.
browser-package-store-key = The package isn't signed by the Chrome Web Store.
browser-package-archive = The package's archive is damaged.

## The Extensions page, and installing an extension

browser-download-cut = The download is cut short.
browser-download-not-package = The download isn't an extension package.
browser-download-version = Extension packages of version { $version } aren't known.
browser-download-damaged = The extension package is damaged.
browser-download-no-manifest = The package has no manifest.json.
browser-store-not-sent = The store didn't send the extension ({ $error }).
browser-store-not-downloaded = The extension couldn't be downloaded: { $error }.
browser-store-too-large = it is too large
browser-store-refused = The store's package was refused: { $error }
browser-extensions-old-webview2 = This WebView2 can't run extensions: update the Microsoft Edge WebView2 Runtime.
browser-extensions-not-listed = WebView2 listed nothing.
browser-extension-not-added = WebView2 added nothing.
browser-extension-gone = That extension is gone.
browser-extension-from-store = { $name } is installed from an extension store. Remove it first to install it from here.
browser-extensions-no-view = Open a page in the Browser first.
browser-extensions-none-here = This Browser runs no extensions.
browser-extensions-summary = Chrome Web Store extensions in the Browser: find, install and manage them on its { settings-extensions } page (also in the Browser's ⋯ menu).
browser-extensions-count = { $count } installed, { $on } on.
browser-extensions-hidden = { $count } more extensions
browser-extension-wants = { $name } wants to:
browser-extension-deny = Don’t allow
browser-extensions-search = Search, or paste a Chrome Web Store link or extension id
browser-extensions-silent = The Browser didn't answer.
browser-extensions-loading = Loading…
browser-extensions-block-ads = Block ads on every site
browser-extensions-block-ads-note = uBlock Origin Lite blocks ads and trackers, YouTube's ads too, in its recommended mode on every site. It comes from the Chrome Web Store; you'll see what it may do before it installs.
browser-extensions-block-ads-button = Block ads
browser-extensions-ads-off = Ads aren't blocked
browser-extensions-ads-off-note = Your ad blocker is installed but off.
browser-extensions-ads-turn-on = Turn it on
browser-extensions-unpacking = Unpacking…
browser-extension-works = Works here
browser-extension-partly = Partly works
browser-extension-fails = Doesn't run here
browser-extension-problem = Doesn't run: { $problem }
browser-extension-can = It can:
browser-extension-problems = What went wrong running it:
browser-extension-installed = Installed
browser-extension-install-ask = Install { $name }?
browser-extension-asks-nothing = It asks for no permissions.
browser-extension-will = It will be able to:
browser-extension-apart = It can't read your other extensions. That's off so it can't see your password manager and the like; it still works on websites. Some of its features may need it.
browser-extension-let-read = Let it read other extensions
browser-extension-reads-others = It can read your other extensions, which you allowed. Stop it if you'd rather it couldn't see your password manager and the like.
browser-extension-stop-reading = Stop it reading other extensions
browser-extension-let-read-ask = Let it read your other extensions
browser-extension-let-read-note = It could read what you do on other extensions' pages, your password manager among them. Leave this off unless you trust it; it still works on websites.
browser-extension-ads-note = { -os.kind ->
    [windows] That reach is what lets it hide ads inside pages, not only stop them loading. It blocks in its recommended mode (Optimal) on every site from the next page you open.
   *[other] That reach is what lets it hide ads inside pages, not only stop them loading. It blocks in its recommended mode (Optimal) on every site from the next page you open; its button beside the address changes the mode for a site.
}
browser-extensions-about = { -os.kind ->
    [windows] Chromium extensions from the Chrome Web Store or Edge Add-ons, a .zip or .crx, or an unpacked folder. They run in every page; WebView2 shows no toolbar button or popup for them.
   *[other] Chrome extensions from the Chrome Web Store, a .zip or .crx, or an unpacked folder, run by WebKit: content scripts, blocking rules, toolbar buttons and popups. Some need Chrome APIs WebKit doesn't have; the list below says which.
}
browser-extensions-folder = Folder…
browser-extensions-file = File…
browser-extensions-installed = Installed
browser-extensions-empty = No extensions yet.
browser-extensions-from-store = From the Chrome Web Store
browser-extensions-search-store = Search the Chrome Web Store for “{ $query }”, then paste the extension's link here
