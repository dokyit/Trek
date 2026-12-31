connections-cancel = Cancel
connections-saving = Saving…
connections-save = Save
passwords-no-user-name = no user name
passwords-error-no-key = { -os.kind ->
    [linux] Trek's saved passwords can't be opened: their key is no longer in the system's keyring.
   *[other] Trek's saved passwords can't be opened: their key is no longer in the system's keychain.
}
passwords-error-key-locked = { -os.kind ->
    [linux] Your desktop's keyring is locked, and it holds the key to Trek's saved passwords. Unlock it to use them.
   *[other] The system's keychain holds the key to Trek's saved passwords for another copy of Trek. Allow access to use them here.
}
passwords-error-changed = Trek's saved passwords can't be opened: the file was changed or cut short.
passwords-error-not-saved = Trek's saved passwords can't be saved: { $error }
# The next four end passwords-error-not-saved, as $error
passwords-error-keychain = { -os.kind ->
    [linux] the system's keyring didn't take the key ({ $error })
   *[other] the system's keychain didn't take the key ({ $error })
}
passwords-error-not-sealed = couldn't seal the list
passwords-error-not-a-page = not a web page
passwords-error-not-an-address = that isn't a web address
passwords-cannot-ask = Trek can't ask here.
passwords-not-confirmed = Trek can't confirm it's you: { $why }
passwords-off-here = Off here: { $why }
# These end passwords-not-confirmed or passwords-off-here, as $why
passwords-no-keyring = this computer has no keyring running (GNOME Keyring or KWallet), so Trek has no safe place to keep passwords.
passwords-no-polkit = this computer has no polkit, which Trek asks for your password through. Most desktops come with it.
passwords-never-asks = this computer is set up to say yes without asking, so Trek can't tell that it's you.
passwords-no-agent = your desktop has nothing running that can ask for your password (a polkit agent, which most desktops start by themselves).
passwords-may-not-ask = this computer doesn't let Trek ask for your password.
passwords-polkit-silent = polkit isn't answering.
passwords-keyring-note = Your computer's keyring keeps passwords and keys safe while it's locked; once it's unlocked, other programs you run can read what's in it.
passwords-copied = { -os.kind ->
    [linux] Password copied. It leaves the clipboard in a minute, but a clipboard manager may keep it in its history.
   *[other] Password copied. It leaves the clipboard in a minute.
}
passwords-none-saved = None saved yet. Trek offers when you sign in to a site.
passwords-none-saved-off = None saved, and Trek won't offer to save one.
passwords-saved-off = { $count } saved, and none filled while this is off.
passwords-saved = { -os.kind ->
    [linux] { $count } saved. Trek fills one only on the site it belongs to, after you give your computer's password. They stay on { -this-computer }.
   *[other] { $count } saved. Trek fills one only on the site it belongs to, after Touch ID or your password. They stay on { -this-computer }.
}
passwords-saved-admin = { $count } saved. Trek fills one only on the site it belongs to, after an administrator's password. They stay on { -this-computer }.
managers-key-place-keyring = Kept in your computer's keyring
connections-installing = Installing…
connections-install = Install
managers-or = { $first } or { $last }

## Shared by these pages: installing

connections-downloading = Downloading…
connections-try-again = Try again
asc-choose = Choose
rules-allow = Allow
plugins-reload = Reload

## Passwords & Keys: the passkey list on disk

passkeys-unreadable = Trek's passkey list can't be read: { $error }
passkeys-unsaved = Trek's passkey list can't be saved: { $error }

connections-starting = Starting…
connections-show = Show
connections-delete = Delete

## Shared by these pages: where a connection stands

connections-checking = Checking…
asc-building = Building…
plugins-delete-more = Delete…
connections-copy = Copy
connections-edit = Edit

connections-add = Add

## Connections: Paper, why it can't be used

paper-no-file = Paper has no file open.
paper-not-installed = Paper isn't installed
## Phone & Machines: letting a phone in

mobile-connect = Let your phone connect

## Phone & Machines: pairing a phone

mobile-pair = Pair a phone
mobile-pair-show = Show pairing code
mobile-pair-iphone = Trek on iPhone
mobile-pair-browser = A phone's browser
mobile-pair-web-scan = Scan this with your phone's camera
mobile-pair-scan = Scan this with Trek on your iPhone
mobile-machine-add = Add a machine…
connections-hide = Hide
connections-not-installed = Not installed
connections-connected = Connected
connections-set-up = Set up
managers-allow-access = Allow access
asc-step-key = API key

## Shared by these pages: signing in

connections-sign-in-more = Sign in…
plugins-remove-more = Remove…
plugins-author = by { $author }
market-ask-optional = Optional
rules-deny = Deny

## Shared by these pages

connections-copied = Copied
connections-check-again = Check again
connections-copy-link = Copy link
## Notifications: alerts on your phone

mobile-alerts = Alerts on your phone
mobile-alerts-on = Tell my phone when a thread needs me
mobile-alerts-on-note = Also when one finishes or fails: what { -this-computer } would alert you for. Tapping one opens the thread on the phone.
mobile-alerts-on-note-unreachable = Also when one finishes or fails: what { -this-computer } would alert you for. Tapping one opens the thread on the phone. A phone's browser gets them only while Let your phone connect is on, in Phone & Machines.
mobile-alerts-when = Send them
mobile-alerts-when-note = Away means no keyboard or mouse on { -this-computer } for two minutes, or the screen locked.
mobile-alerts-away = When I'm away
mobile-alerts-always = Always
mobile-alerts-names = Name the thread and its project
mobile-alerts-names-note = Off, a notification says only that a thread needs you, finished or failed. On, it says which thread and project, as { -this-computer }'s own alerts do.
mobile-icloud = Through iCloud
mobile-icloud-no-account = Sign in to iCloud on { -this-computer } to send them to Trek on your iPhone through your own iCloud.
mobile-icloud-no-phone = Open Trek on your iPhone, signed in to the same Apple Account as { -this-computer }, and allow its notifications.
mobile-icloud-ready = Going to Trek on your iPhone through your iCloud.
mobile-icloud-proving = Going to Trek on your iPhone through your iCloud, and through ntfy too until iCloud has delivered { $count } in a row.
mobile-icloud-note = Through your own iCloud, which Apple runs: no server of Trek's. Thread and project names, when they're on, are end-to-end encrypted.
mobile-browser = On your phone
mobile-browser-off = No phone gets them while Let your phone connect is off. Turn it on in Phone & Machines, then pair a phone's browser there.
mobile-browser-none = No phone gets them yet. In Phone & Machines, pair Trek's web remote on an Android phone with Show pairing code › A phone's browser. Add it to the phone's home screen, and in its Settings tap Turn on notifications.
mobile-browser-phones = Going to { $phones }.
mobile-browser-note = Sent by this computer through the phone's own push service, encrypted to the phone. No account, no other app.
mobile-alerts-test = Send a test
mobile-ntfy = Also through the ntfy app
mobile-ntfy-note = Optional, for anyone who uses ntfy: Trek sends the same notes to a private topic there. The ntfy server can read what's sent.
mobile-ntfy-subscribe = Subscribe in ntfy
mobile-ntfy-subscribe-how = In the ntfy app, tap + and subscribe to this topic:
mobile-ntfy-secret = Keep the topic to yourself: anyone who has it can read what's sent.
mobile-ntfy-copy = Copy topic
mobile-ntfy-new = New topic
mobile-ntfy-server = Through { $server }
mobile-connect-note = Trek listens for phones you've paired, on your network or tailnet: Trek on iPhone, or an Android phone's browser. Off, nothing listens.
mobile-web = Let a phone's browser connect
mobile-web-note = An Android phone pairs with its camera and uses Trek's web remote in its browser (an iPhone or iPad is pointed to Trek on iPhone). It connects straight to { -this-computer }, over UDP on the same port. Off, only Trek on iPhone can.
mobile-stay-reachable = Stay reachable while plugged in
mobile-stay-note = { -os.kind ->
    [mac] This Mac
    [windows] This PC
   *[other] This computer
} doesn't go to sleep by itself while it's plugged in. The screen still turns off, and choosing Sleep or closing the lid still works.
mobile-stay-refused = { -os.kind ->
    [mac] This Mac
    [windows] This PC
   *[other] This computer
} doesn't let Trek keep it awake. Trek asks again every few minutes.
mobile-session-approvals = Let it allow for a whole session
mobile-session-approvals-note = Off, the phone can allow or deny what an agent asks, one request at a time. On, it can also allow that kind of request for the rest of the session. Only { -this-computer } changes this: Trek can't check from here who is holding the phone.
mobile-phone-rules = Let it write permission rules
mobile-phone-rules-note = Off, the phone can read your rules in Settings › Permissions and try them out. On, it can also add and remove rules, and allow a request with a rule from its card. A rule lasts until it's removed. Only { -this-computer } changes this.
mobile-failed = Couldn't start: { $why }. Trying again every { $seconds } seconds.
mobile-app-note = An iPhone or iPad uses Trek from the App Store. An Android phone uses it in its browser. Turn this on, then pair it.
mobile-app-store = Trek on the App Store
mobile-reach = Reach { -this-computer } over
mobile-reach-both = Phones dial { $advertise } on this Wi-Fi, and { $tailnet } over Tailscale from anywhere: a phone paired here keeps both, and uses whichever answers.
mobile-reach-wifi = Phones dial { $advertise }. Wi-Fi works on the same network; Tailscale ({ $ts }) works anywhere your phone is on your tailnet.
mobile-reach-tailscale = Phones dial { $advertise }, from anywhere your phone is on your tailnet. Nothing listens on the Wi-Fi.
mobile-address = Reached at
mobile-address-note = Phones on this Wi-Fi network dial this address. With Tailscale on { -this-computer } and your phone, you can choose your tailnet address here to reach it from anywhere.
mobile-tailnet-no-phone = No iPhone is in your tailnet{ $account ->
    [none] { "" }
   *[other] { " " }({ $account })
} yet, so phones reach { -this-computer } only on this Wi-Fi. Install Tailscale on your iPhone and sign in with the same account, then pair again here (or just reconnect: a paired phone learns the tailnet address).
mobile-tailnet-phone-off = Your iPhone is in your tailnet{ $account ->
    [none] { "" }
   *[other] { " " }({ $account })
}, but Tailscale isn't on on it right now. Turn it on in the Tailscale app to reach { -this-computer } away from this Wi-Fi.
mobile-firewall = Windows Firewall
mobile-firewall-and = { $first } and { $second }
# $kind is Windows' kind of network: domain, private or public.
mobile-firewall-networks = { $count ->
    [0] this PC's { $kind } network
    [one] { $names } (a { $kind } network)
   *[other] { $names } ({ $kind } networks)
}
mobile-firewall-not-asked = Windows Firewall keeps phones out on { $networks } until its question is answered with Allow.
mobile-firewall-blocked = Windows Firewall keeps phones out on { $networks }, so one there can't reach this PC. Allow Trek on { $kind } networks in the firewall settings.
mobile-firewall-blocked-public = { $count ->
    [0] Windows Firewall keeps phones out on { $networks }, so one there can't reach this PC. Allow Trek on public networks in the firewall settings, or make it a private network in Windows' network settings.
   *[other] Windows Firewall keeps phones out on { $networks }, so one there can't reach this PC. Allow Trek on public networks in the firewall settings, or make { $name } a private network in Windows' network settings.
}
mobile-firewall-open = Open firewall settings
mobile-pair-note = Connections are encrypted, and each phone checks it's talking to { -this-computer } (its certificate is in the pairing code). A phone can answer and steer threads but can't change how much agents may do or run Trek's own commands, and nothing is ever answered for you.
mobile-pair-too-long = The pairing link is too long for a QR code.
mobile-pair-web-note = It opens Trek's web remote in an Android phone's browser, which pairs with { -this-computer } and connects straight to it. When the browser asks to look for devices on your network, allow it. Then add the page to the home screen to open it like an app.
mobile-pair-address = Address { $advertise } · works once, for about { $left } min
mobile-pair-web-link = No camera?
mobile-pair-web-link-note = Open this link on the phone (it holds the code, so send it only to yourself):
mobile-pair-new-code = New code
mobile-pair-type = No camera? Choose “Enter address and code” on the phone and type these:
mobile-pair-code = Code
mobile-pair-fingerprint = { -os.kind ->
    [mac] This Mac's fingerprint
    [windows] This PC's fingerprint
   *[other] This computer's fingerprint
}
mobile-pair-machine = Pair another machine
mobile-pair-machine-note = In Trek on the other machine, choose Add a machine… and paste this link:
## Phone & Machines: the paired phones

mobile-paired = Paired phones
mobile-paired-none = None yet. A paired phone shows your threads and answers what they ask, from Trek on iPhone or a phone's browser, while the agents keep running on { -this-computer }. Show pairing code above, then scan it with the phone.
mobile-paired-none-off = None yet. A paired phone shows your threads and answers what they ask, from Trek on iPhone or a phone's browser, while the agents keep running on { -this-computer }. To pair one, turn on Let your phone connect above, then Show pairing code.
mobile-unpair = Unpair
# Under a device listed as a phone that says it's a computer. $seen: "Connected now".
mobile-pair-again = { $seen }. It says it's a computer, but it was paired with a very old Trek, so it's treated as a phone. If it's yours, pair it again: choose “{ mobile-pair-show }” here, then “{ mobile-pair-iphone }” if it's offered, and copy the link under “{ mobile-pair-machine }”. On that computer, choose “{ mobile-machine-add }” in Settings › Phone & Machines and paste it.
mobile-unpair-offline = Let your phone connect is off, so an unpaired phone or machine can't be told now. It's turned away the next time it tries to connect.
mobile-paired-machines = Machines paired with { -this-computer }
mobile-agent-threads = Agents may start threads here
mobile-agent-threads-note = Agents on these computers can start threads on { -this-computer } and send them messages. Each gets no more access than the agent that asks, and that computer's Ask and Deny rules hold here too.
## Phone & Machines: updating Trek on the phone

mobile-update-on = Trek { $version } on { $name }
mobile-update-on-iphone = Trek { $version } on your iPhone
mobile-update-iphone = Trek on your iPhone
mobile-update-from-store = Updates come from the App Store.
mobile-update-building = Building Trek{ $version ->
    [none] { "" }
   *[other] { " " }{ $version }
}…
mobile-update-installing = Installing Trek{ $version ->
    [none] { "" }
   *[other] { " " }{ $version }
} on the iPhone…
mobile-update-installed = Installed Trek{ $version ->
    [none] { "" }
   *[other] { " " }{ $version }
}.
mobile-update-auto = Kept current every half hour while it's in reach, by the phone updater (ios/scripts/install-phone-update.sh).
mobile-update-now = Update phone now
## Phone & Machines: the machines this one reaches

mobile-machines = Machines
mobile-machine-connected = Connected now · { $route }
mobile-machines-none = Pair another computer running Trek to start threads on it from here: they run there, and show here in the sidebar under its name, as live as { -this-computer }'s own.
mobile-machine-forget = Forget
mobile-machines-note = A machine is paired like a phone: it lists this one among its paired devices, where it can be unpaired.
## Shared by these pages: a list's buttons

connections-reading = Reading…
## Passwords & Keys: website passwords

passwords-title = Website passwords
passwords-note = What Trek's Browser signs you in with.
passwords-save = Save and fill passwords
passwords-unreadable = Trek couldn't read them.
passwords-search = Search passwords
passwords-export = Export…
passwords-address = Address
passwords-user-name = User name
passwords-password = Password
passwords-field-note = Note
passwords-more = { $count } more: search to find them.
passwords-no-match = No saved password matches.
passwords-empty = A saved password can't be empty.
passwords-not-deleted = It wasn't deleted: { $error }
passwords-exported = Exported to { $path }. It is plain text: anyone who can open it can read every password in it. Import it where you need it, then delete it.
passwords-export-failed = The export failed: { $error }
passwords-delete-title = Delete the password for { $account } on { $site }?
passwords-delete-title-no-user-name = Delete the password for no user name on { $site }?
passwords-delete-note = Trek won't offer it on that site again. The account itself is not changed.
passwords-reason-show = show your password for { $account } on { $site }
passwords-reason-copy = copy your password for { $account } on { $site }
passwords-reason-edit = edit your password for { $account } on { $site }
passwords-reason-export = export { $count } saved passwords as plain text
connections-install-failed = Couldn't install
connections-details = Details
connections-stopped = Trek stopped first.
connections-connect = Connect
## Passwords & Keys: the password managers

managers-title = Your password manager
managers-note = Agents ask for what they need by name. You say yes, and Trek fills it in for them.
managers-more = More password managers
# Under Bitwarden Secrets Manager's name, which is easily taken for Bitwarden's vault.
managers-line-bitwarden-secrets = For teams and servers. Not your password vault.
managers-choose = Choose…
managers-connect-title = Connect { $name }
managers-docs = Its CLI's docs
managers-get-cli = Get the CLI
managers-unlock-more = Unlock…
managers-from-releases = From { $brand }'s releases on GitHub
managers-with = With { $installer }
managers-install-size = Install · { $size } MB
managers-install-with = Install with { $installer }
managers-tip-download = Trek downloads version { $version } from { $brand }'s releases on GitHub
managers-tip-install = Trek installs it with { $installer } ({ $command })
## Passwords & Keys: what agents do with each manager

managers-about-trek = Agents use it as keychain://NAME, after your yes each time.
managers-about-1password = Agents use your logins and keys as op://vault/item/field. 1Password asks you to unlock it itself.
managers-about-bitwarden = Agents use your vault as bw://item/field while it's unlocked.
managers-about-bitwarden-secrets = Agents use your machine account's secrets as bws://<secret id>.
managers-about-doppler = Agents use the configs you choose as doppler://project/config/NAME.
managers-about-infisical = Agents use your machine identity's secrets as infisical://project/environment/NAME.
managers-about-vault = Trek fills the logins you saved into pages for agents.
## Passwords & Keys: where each manager stands

managers-1password-cli = Trek uses 1Password's CLI (op)
managers-1password-locked = Another build of Trek saved the service account's token
managers-1password-refused = Service account refused
managers-1password-account = Service account on { $url }
managers-1password-integration = Turn on CLI integration
managers-1password-integration-how = In the 1Password app: Settings › Developer › Integrate with 1Password CLI
managers-bitwarden-cli = Trek uses Bitwarden's CLI (bw)
managers-log-in = Log in
managers-bitwarden-log-in-how = Log in to Bitwarden's CLI on this computer
managers-locked = Locked
managers-bitwarden-locked = { $email } · unlock it for agents until Trek quits
managers-bitwarden-unlocked = { $email } · unlocked until Trek quits
managers-unlocked = Unlocked
managers-bitwarden-until = { $email } · until Trek quits
managers-bitwarden-unreadable = Can't read Bitwarden
managers-bws-cli = Trek uses Bitwarden's Secrets Manager CLI (bws)
managers-bws-needs-token = Needs an access token
managers-bws-needs-token-how = A machine account's access token, from Bitwarden Secrets Manager
managers-bws-locked = Another build of Trek saved the access token
managers-token-refused = Token refused
managers-projects = { $count ->
    [one] 1 project
   *[other] { $count } projects
}
managers-doppler-cli = Trek uses Doppler's CLI (doppler)
managers-doppler-needs-token = Needs a service token
managers-doppler-needs-token-how = One for each config agents may use
managers-doppler-locked = Another build of Trek saved the service tokens
managers-infisical-cli = Trek uses Infisical's CLI (infisical)
managers-infisical-needs-identity = Needs a machine identity
managers-infisical-needs-identity-how = Its client ID and secret, from Infisical
managers-infisical-locked = Another build of Trek saved the machine identity
managers-infisical-refused = Identity refused
## Passwords & Keys: a manager's steps

managers-step-1password = Install 1Password's CLI
managers-step-bitwarden = Install Bitwarden's CLI
managers-step-doppler = Install Doppler's CLI
managers-step-infisical = Install Infisical's CLI
managers-step-bws = Install Bitwarden's Secrets Manager CLI
managers-on-this-computer = It's on this computer.
managers-installing-from = Installing { $program } from { $brand }'s releases on GitHub…
managers-installing-with = Installing { $program } with { $installer }…
managers-installing = Installing { $program } with its package manager…
managers-install-failed = Couldn't install it: { $why }
managers-runs-download = Trek runs { $program } itself; agents never do. To install it, Trek downloads version { $version } from { $brand }'s releases on GitHub.
managers-runs-install = Trek runs { $program } itself; agents never do. To install it, Trek installs it with { $installer } ({ $command }).
managers-runs = Trek runs { $program } itself; agents never do. Install it, then check again.
managers-how-to-install = How to install
managers-give = Give it to your agents
managers-give-note = Every use still asks on the thread's card, unless you allow it in a project.
managers-1password-kept = A service account on { $url }, its token in { -credential-store }. It reaches only the vaults it was given.
managers-1password-refused-why = 1Password refused the service account: { $why }
managers-1password-app = Through the 1Password app: { $accounts }. It asks you to unlock it ({ -os.kind ->
    [mac] Touch ID or your password
    [windows] Windows Hello or your password
   *[other] your password or your system's unlock
}) the first time a use you allowed reaches it.
managers-1password-connect = In the 1Password app, open Settings › Developer and turn on Integrate with 1Password CLI. Or use a service account below, for vaults you share with agents.
managers-1password-use-account = Use service account
managers-1password-remove = Remove the service account
managers-bitwarden-logged-in = Logged in as { $email }.
managers-bitwarden-log-in-note = Log in to Bitwarden's CLI in Trek's terminal, with your own email and two-step login. This comes back once you're logged in.
managers-log-in-more = Log in…
managers-bitwarden-unlock = Unlock for this run of Trek
managers-bitwarden-unlocked-note = Unlocked until Trek quits or you lock it. Trek keeps the session in memory only.
managers-bitwarden-unlock-note = Your master password goes to Bitwarden's CLI and isn't kept. Its session stays in Trek's memory until Trek quits.
managers-unlock = Unlock
managers-lock = Lock
managers-bws-token = Access token
managers-bws-kept = Kept in { -credential-store }, for { $server }. It reaches { $count ->
    [one] 1 project
   *[other] { $count } projects
}.
managers-bws-kept-us = Kept in { -credential-store }, for Bitwarden's US cloud. It reaches { $count ->
    [one] 1 project
   *[other] { $count } projects
}.
managers-bws-refused = Bitwarden refused it: { $why }
managers-bws-connect = Make a machine account in Bitwarden Secrets Manager, give it the projects agents may use, and paste its access token. Trek keeps it in { -credential-store }.
managers-bws-save = Save token
managers-bws-remove = Remove the token
managers-doppler-refused = Refused: { $why }
managers-doppler-tokens = Service tokens
managers-doppler-connect = In Doppler, open a config agents may use, then Access › Service Tokens, and make one that can read. Add one for each config. Trek keeps them in { -credential-store }. Your own token is refused: it reaches every project you can.
managers-doppler-remove = Remove the saved tokens
managers-infisical-identity = Machine identity
managers-infisical-kept = Signed in to { $server }. Its client ID and secret are in { -credential-store }, and it reaches only the projects it was given.
managers-infisical-refused-why = Infisical refused it: { $why }
managers-infisical-connect = In Infisical, make a machine identity with Universal Auth, give it the projects agents may read, and paste its client ID and client secret. Trek keeps them in { -credential-store }.
managers-infisical-remove = Remove the machine identity
managers-field-1password = Service account token (ops_…)
managers-field-bitwarden = Master password
managers-field-doppler = Service token (dp.st.…)
managers-field-client-id = Client ID
managers-field-client-secret = Client secret
managers-server-us = US cloud
managers-server-eu = EU cloud
managers-server-own = Your server
managers-how = An agent names a secret by reference. Trek shows you the reference, the whole command and the agent's reason on the thread's card (and your phone), and fetches the value only after you allow it, once or in that project for an hour, until Trek quits, or always. Trek runs the command itself and takes the value out of what comes back. Every request and answer is in Activity.
## Passwords & Keys: the keys saved in Trek

managers-keys = Saved in Trek
managers-keys-note = Keys you gave Trek for your agents, such as a GitHub token. Handy if you don't use a password manager.
managers-key-add = Add a key
managers-key-add-note = Kept in { -credential-store }, for Trek only
managers-add-more = Add…
managers-key-missing = Missing from { -credential-store }. Replace it, or remove it here.
managers-key-locked = Another build of Trek saved it. Replace it to use it here.
managers-key-asks = Asks you before each use
managers-key-projects = Allowed in { $projects ->
    [one] 1 project
   *[other] { $projects } projects
}
managers-key-bots = Allowed for { $bots ->
    [one] 1 bot
   *[other] { $bots } bots
}
managers-key-projects-bots = Allowed in { $projects ->
    [one] 1 project
   *[other] { $projects } projects
} and for { $bots ->
    [one] 1 bot
   *[other] { $bots } bots
}
managers-key-replace = Replace
managers-key-replace-title = Replace { $name }
managers-key-name = Name
managers-key-value = Value
managers-key-paste = Paste it here
managers-key-name-empty = Letters, digits and _ only, like GITHUB_TOKEN.
managers-key-name-good = Agents ask for it as keychain://{ $name }, and you say yes each time.
managers-key-name-bad = A name has letters, digits and _ only, and doesn't start with a digit.
managers-key-remove-title = Remove { $name }?
managers-key-remove-note = Your agents can't use it again, and its value is deleted from { -credential-store }.
## Passwords & Keys: the activity

managers-activity = Activity
managers-activity-who = Who used what
managers-activity-note = Every time an agent or bot asked, and what you've allowed
managers-activity-export = Export CSV…
managers-activity-exported = Exported to { $path }.
managers-activity-revoke = Revoke
managers-activity-grants = Grants
managers-activity-no-grants = None. A card's "Allow in this project…" makes one, or "Allow for this bot…" in a bot's thread.
managers-activity-requests = Requests
managers-activity-none = Nothing yet.
managers-log-broken = The log was changed outside Trek: a line doesn't follow from the one before it.
managers-log-cut = The log was cut short or replaced outside Trek: its last lines aren't the ones Trek wrote.
managers-log-unchecked = Another build of Trek wrote the log last, so its end couldn't be checked.
managers-event-time = { $date }, { $time }
managers-event-requested = Asked
managers-event-allowed = Allowed
managers-event-denied = Denied
managers-event-unanswered = Not answered
managers-event-used = Used
managers-event-failed = Failed
managers-event-refused = Refused
managers-event-granted = Granted
managers-event-revoked = Revoked
managers-event-purchase-requested = Purchase asked
managers-event-purchase-approved = Purchase approved
managers-event-provider-approved = Approved in Link
managers-event-checkout-opened = Checkout opened
managers-event-card-issued = Card issued
managers-event-filled = Filled
managers-event-purchase-ended = Purchase ended
managers-event-altered = Log changed
managers-event-other = Event
## Connections: App Store Connect

asc-downloading = asc-mcp { $version }, checked against its SHA-256
asc-building-note = Swift takes a few minutes to build it
asc-builds = Trek builds asc-mcp { $version } from its source (needs Xcode)
asc-found = Found AuthKey_{ $key }.p8 ({ $source })
asc-needs-key = Needs an API key
asc-needs-key-how = Add an App Store Connect API key
asc-locked = Another build of Trek saved the key: allow this one to read it
asc-key-kept = Key { $key_id } in the Keychain
asc-key = Key { $key_id }
asc-not-saved = The Keychain didn't take it: { $error }
asc-not-removed = The Keychain didn't let go of it: { $error }
asc-saved = App Store Connect key saved in the Keychain.
asc-title = Connect App Store Connect
asc-make-key = Make a key
asc-about = About asc-mcp
asc-issuer-field = Issuer ID (57246542-96fe-1a63-e053-…)
asc-key-field = Key ID (10 characters)
asc-step-downloading = Downloading its source…
asc-step-building = Building with Xcode's Swift: a few minutes.
asc-step-installed = zelentsov-dev/asc-mcp { $version } (MIT), built from its source, checked against its SHA-256.
asc-step-install-note = Trek downloads zelentsov-dev/asc-mcp { $version } (MIT), checks it against its SHA-256, and builds it with Xcode. Nothing else is installed.
asc-step-install = Install asc-mcp
asc-step-locked = Another build of Trek saved a key. Allow this one to read it, and macOS asks you first.
asc-step-kept = Key { $key_id }, issuer { $issuer }, saved in { -credential-store }. Agents never see it.
asc-found-with-issuer = AuthKey_{ $key }.p8, from { $source }, with its issuer
asc-found-no-issuer = AuthKey_{ $key }.p8, from { $source }: type the issuer ID below
asc-use-found = Use this key
asc-step-key-note = Make one in App Store Connect › Users and Access › Integrations (App Manager is enough), then choose its .p8 file. Trek keeps it in the Keychain; agents never see it.
asc-step-key-found = Trek found a key on this Mac. Use it, or choose another. Trek copies it into the Keychain; agents never see it.
asc-choose-file = Choose .p8…
asc-save-key = Save key
asc-areas = What agents get
asc-areas-note = Each part adds tools to every session. New sessions get what's on now.
asc-asked = Trek asks you on the thread's approval card (and on your phone) before each call that submits for review, releases, changes a phased release, prices, offers or where the app is sold, deletes, expires a build, turns on Family Sharing, emails testers, gives a build to testers, or replies publicly to a review. Full access doesn't skip it.
asc-area-releases = Releases and review
asc-area-releases-note = Apps, versions, builds, metadata, export compliance, review submissions
asc-area-testflight = TestFlight
asc-area-testflight-note = Beta groups, testers, beta review, what to test, feedback
asc-area-reviews = Customer reviews
asc-area-reviews-note = Ratings and reviews, and your public replies
asc-area-pricing = Pricing and availability
asc-area-pricing-note = The app's price and the countries it's sold in
asc-area-purchases = In-app purchases and subscriptions
asc-area-purchases-note = Products, prices, offers, Family Sharing (some 180 tools)
asc-area-store-page = Screenshots and product page
asc-area-store-page-note = Screenshots, previews, custom product pages, page tests, in-app events
asc-area-reports = Reports
asc-area-reports-note = Sales, finance, analytics and performance metrics
## Connections: Payments, Link

link-payments = Payments
link-payments-note = You pay on the shop's own page: agents can't buy anything.
link-payments-note-link = Every purchase needs your yes, with { -os.kind ->
    [mac] Touch ID
    [windows] Windows Hello
   *[other] your password
}. Trek never keeps card details.
link-note = Agents pay with your Link wallet, within limits you set.
link-waiting = Waiting for you in Link
link-not-installed-note = Connect downloads Stripe's link-cli ({ $size })
link-locked = Another build of Trek signed in to Link
link-signed-out = Signed out by Link
link-not-signed-in = Not signed in
link-connected = Connected · { $email }
link-verify = Link needs you to verify
link-no-card = No card in Link
link-no-card-note = Add one in Link's wallet; Trek has no card form
link-limits-first = { $connected } · Set limits first
link-spent-trek = Trek: { $spent } of { $limit } today
link-spent-link = Link: { $spent } of { $limit } today
link-downloading = Downloading Link…
link-downloading-percent = Downloading Link · { $percent }%
link-downloading-size = Downloading Link · { $size } MB
link-setting-up = Setting up Link…
link-connect = Connect · { $size }
link-show-phrase = Show phrase
link-open-wallet = Open Link wallet
link-open = Open Link
link-limits = Limits…
link-set-limits = Set limits…
link-docs = Link's docs
link-disconnect = Disconnect
link-title = Connect Link
link-how = Trek runs Stripe's link-cli itself; agents never get it, your sign-in or a card number. Each purchase shows you Link's own merchant and amount on the thread's card, checks Trek's limits, and needs your OK there, then in the Link app. The one-time card goes straight from Link into the checkout in Trek's Browser. Trek never asks for card details: you add cards in Link's own wallet.
link-step-download = Download Link's CLI
link-step-installed = link-cli { $version } is installed, checked against its SHA-256.
link-step-download-note = Stripe's link-cli { $version }, checked against the SHA-256 Trek pins. Nothing is downloaded until you press it.
link-step-download-button = Download · { $size }
link-step-sign-in = Sign in to Link
link-step-sign-in-note = Link shows Trek by name in its app when you approve the phrase.
link-step-phrase-asked = Asking Link for a phrase…
link-step-phrase = Open Link, check the phrase matches, and approve Trek.
link-step-signed-in-as = Signed in as { $email }. Trek keeps the sign-in in { -credential-store } and writes it out only while one Link call runs.
link-step-signed-in = Signed in. Trek keeps the sign-in in { -credential-store } and writes it out only while one Link call runs.
link-step-limits = Set Trek's spending limits
link-step-limits-note = In { $currency }. Checked before Link is asked; no purchase can be made until they're set, and only you can raise them, here.
link-each-purchase = Each purchase
link-each-day = Each day
link-each-month = Each 30 days
link-purchase-hint = A purchase, like 50
link-day-hint = A day, like 100
link-month-hint = 30 days, like 300
link-limits-missing = Type an amount for each limit.
link-saved = Saved
link-save-limits = Save limits
## Connections: Payments, Shop

shop-ready = Ready
shop-ready-note = No sign-in needed
shop-unreachable = Can't reach Shop
shop-note = Agents find products and fill a cart. You pay on the shop's own page.
## Permissions: the rules

rules-title = Rules
rules-note = Rules sit on top of a thread's level. Deny wins, then Ask, then Allow, wherever they are in the list. If no rule matches, the level decides. Full access still obeys a deny rule: that's what a deny rule is for.
rules-none = No rules yet.
rules-ask = Ask
rules-kind-command = Command
rules-kind-edit = File edit
rules-kind-fetch = Web fetch
rules-kind-tool = Tool
rules-add = Add rule
rules-command-hint = A command, like rm or git push
rules-edit-hint = A file or folder, like ~/.ssh/** or *.lock
rules-fetch-hint = An address, like example.com
rules-tool-hint = A tool's name, like WebSearch or mcp__github__*
rules-problem-empty = Type what the rule is for.
rules-problem-option = Start with the program's name.
rules-problem-several = One command at a time. Make a rule for each.
rules-reading = A command rule reads a line the way a shell would, so “rm” also catches “echo y; rm x”, “FOO=1 rm x”, “/bin/rm x” and “sh -c 'rm x'”. A line Trek can't read counts as matching a deny. An allow has to cover every command on the line, exactly as written.
## Permissions: testing a rule

rules-test = Test a rule
rules-command-try = A command to try, like rm -rf build; echo done
rules-edit-try = A path to try, like src/main.rs
rules-fetch-try = An address to try, like https://example.com/x
rules-tool-try = A tool's name to try, like mcp__github__create_issue
rules-test-empty = Type something above to see which rule decides it, and what happens at each level.
rules-test-no-rule = No rule decides this, so the level does.
rules-decides = { $rule } decides.
rules-decides-part = { $rule } decides, because this line runs “{ $part }”.
rules-decides-unreadable = { $rule } decides. { $why } That counts as matching.
rules-quoted = “{ $part }”
rules-read-as = Read as { $parts }.
rules-opaque = { $why } A deny rule would catch it, and no allow rule can cover it.
rules-refused = Refused
rules-asks = Asks
rules-runs = Runs
rules-test-direct = With no rule, this is what Direct does. Other agents apply their own checks at each level.
rules-test-first = This is what happens where Trek sees the request first. Codex inside its sandbox doesn't ask: see below.
## Permissions: where rules reach

rules-reach = Where rules reach
rules-reach-direct = Every command, edit, fetch and MCP tool call, at every level. Reading files and searching don't ask, so rules don't reach them.
rules-reach-claude = Every tool call, at every level including Full access, through a hook Trek adds to its sessions.
rules-reach-codex = At Full access, every command and file change, once you have a deny or ask rule. At the other levels, only what asks to leave its sandbox reaches Trek first. Inside the sandbox Codex runs it without asking: Trek hears afterward, says so, and for a deny stops the turn, but it can't undo it. Tool rules don't reach its MCP tools.
rules-reach-acp-agents = ACP agents
rules-reach-acp = Only what the agent asks about. Trek answers for it at each level and rules come first, but an agent set up to run without asking never comes to Trek.
rules-limits = Rules read what an agent is about to do, not what a program does once it runs. “python x.py” or “make clean” can still delete files, another program can do what a denied one does, and a file rule doesn't see a command that writes a file. A thread on another computer follows that computer's rules.
## Plugins

plugins-installed = Installed
plugins-none = No plugins yet. Ask an agent for one (above), or install an example below and change it.
plugins-problems = Couldn't be loaded
plugins-remove-title = Remove “{ $id }”?
plugins-remove-note = Its folder and what it kept are deleted.
plugins-surfaces = In place of Trek's own
plugins-surface-note = Trek's own, or a plugin's in its place. A plugin that stops gives it back.
plugins-surface-own = Trek's own
plugins-surface-thread-list = Thread list
plugins-surface-new-thread = New-thread screen
plugins-examples = Examples
plugins-install-folder = Install from folder…
plugins-folder = Plugins are folders in
plugins-folder-agent = · an agent can install one from a folder or a git URL
plugins-waiting = { $name } asks to be turned on
plugins-waiting-may = It may then:
plugins-may-see-threads = See your threads' titles, states, agents and times (not what's in them)
plugins-may-see-usage = See tokens and cost, per thread and per day
plugins-may-read-git = Read the open project's branch and commit history
plugins-may-read-notes = Read your notes
plugins-may-open-threads = Open threads and start new ones
plugins-may-send = Send messages to your threads' agents
plugins-may-reach = Reach { $host } over the internet
plugins-allow = Allow and turn on
plugins-linked = Linked
plugins-themes = { $count ->
    [one] a theme
   *[other] { $count } themes
}
plugins-slots = { $count ->
    [one] a slot
   *[other] { $count } slots
}
plugins-pages = { $count ->
    [one] a page
   *[other] { $count } pages
}
plugins-panels = { $count ->
    [one] a panel
   *[other] { $count } panels
}
plugins-replacements = { $count ->
    [one] a replacement
   *[other] { $count } replacements
}
plugins-commands = { $count ->
    [one] a command
   *[other] { $count } commands
}
plugins-effects = { $count ->
    [one] a text effect
   *[other] { $count } text effects
}
plugins-logic = logic
plugins-look-used = Its look is in use.
plugins-look-unused = Its look isn't in use: another look is chosen.
plugins-look-off = Its look is off: { $look } is in use. Turn it on to bring it back.
plugins-look-use = Use it
plugins-stopped = Stopped: { $why }
plugins-log-empty = Nothing logged yet.
plugins-log-hide = Hide log
plugins-log-show = Show log
plugins-delete-title = Delete “{ $name }”?
plugins-delete-linked = Trek stops reading it and forgets what it kept. Its folder stays where it is.
plugins-delete-note = Its folder and what it kept are deleted, and everything it added goes from Trek.
plugins-look-delete-note = Its file is deleted. If it's the look on screen, Trek's own comes back.
plugins-look = Look
plugins-look-in-use = A look · in use
plugins-look-not-in-use = A look · not in use
plugins-ask = Make Trek yours: ask an agent
plugins-ask-note = Say what you'd like in one sentence: a look, a pet in the sidebar, sounds, a screen of your own. The agent writes the plugin, Trek loads it while you watch, and it shows up below. Click one to start from it:
# What to ask an agent for a plugin with, sent as it is: each is how an example was made, as its README says.
plugins-ask-campfire = Make Trek feel like a campfire: warm ember colours, answers in a serif, soft round corners, a little tent as my prompt, and give the hiker a canvas pack.
plugins-ask-marmot = Put a little marmot at the bottom of my sidebar that naps when nothing's running, keeps watch while agents work, and whistles when one needs me.
plugins-ask-chime = Play a soft chime when an agent finishes and a gentle knock when one needs me, and let me pick other sounds.
plugins-made-from = Made from “{ $sentence }”
## Connections: shared by its rows

connections-not-open = Not open
connections-learn-more = Learn more
asc-app-about = Agents check builds, TestFlight and review status, and draft versions and metadata.
## Connections: Paper

connect-paper-about = Agents design on Paper's canvas: they read what's open, draw frames, and edit text and styles.
connect-paper-replaced = Replaced by your own server
connect-paper-replaced-note = A server of yours is named paper, so sessions get that one
connect-paper-open-file = Open a file in Paper to connect
connect-paper-port-taken = Another program is using Paper's port
connect-paper-foreign = { $url } answers, and it isn't Paper
connect-paper-is-open = Paper is open
connect-paper-not-opened = Couldn't open Paper: { $error }
connect-paper-get = Get Paper
connect-paper-open = Open Paper
connect-paper-server = Paper's own MCP server, from its desktop app. No account or key: it runs on this computer.
connect-paper-step-install = Install Paper Desktop
connect-paper-step-installed = It's on this computer.
connect-paper-step-download = Free to download from paper.design.
connect-paper-step-file = Open a file in Paper
connect-paper-file-open = { $file } is open.
connect-paper-step-open = Paper is open.
connect-paper-step-start = Its server starts with the app; agents work in the file in front.
connect-paper-step-give = Give it to your agents
connect-paper-step-give-note = Every new session gets it, whichever agent runs: Claude Code, Codex, and any other agent or model in Trek.
connect-paper-step-try = Try a prompt
connect-paper-try = Try it
connect-paper-try-tip = Starts a new thread with this prompt, ready to send
connect-paper-can-do = What agents can do: { $count } tools
connect-paper-reads = Read
connect-paper-changes = Draw and change
connect-paper-by-hand = Or, set it up by hand
connect-paper-by-hand-note = For an agent outside Trek, add an HTTP MCP server named paper at this address. In Trek there's nothing to add: the switch above does it.
## Connections: Figma

connect-figma-about = Agents read your designs: frames, variables and components.
connect-figma-in = In { $one }
connect-figma-in-both = In { $one } and { $two }
connect-figma-app-and = Its desktop app · { $through }
connect-figma-app = Its desktop app
connect-figma-open-file = Open a design file in Figma to connect
connect-figma-server = Sessions get it as { $server }
connect-figma-running = Figma's server is running
connect-figma-turn-on = In Figma, open a design file, press Shift-D, and turn on Enable desktop MCP server
connect-figma-desktop = Figma's desktop app
connect-figma-desktop-note = Every agent reads the design you have open. Needs a Dev or Full seat.
connect-figma-claude-note = After connecting, type /mcp in Claude Code, choose figma, and Authenticate.
connect-figma-codex-note = Connecting opens Figma's sign-in in your browser.
connect-figma-set-up = Set up in { $name }
connect-figma-not-connected = Not connected
connect-figma-no-agent = { $name } isn't installed
connect-figma-then = Then, in Claude Code, type /mcp, choose figma, and Authenticate.
connect-figma-plugin = Use the plugin
connect-figma-plugin-tip = Figma's plugin for Claude Code: the same server plus Figma's skills
connect-figma-from-app = From its desktop app
connect-figma-from-account = Or with your Figma account, in each agent
connect-figma-seat = On a View or Collab seat, Figma allows 20 calls a month.
## Connections: MCP servers

mcp-not-signed-in = Not signed in yet
mcp-not-signed-in-note = Agents get it once you sign in.
mcp-needs-sign-in = Needs sign-in
mcp-ended = Your sign-in ended
mcp-ended-note = Your sign-in ended.
mcp-needs-token = Needs a token
mcp-needs-token-note = Make one in your account, then add it here.
mcp-waiting = Waiting for your browser
mcp-waiting-note = Approve Trek there, then come back.
mcp-on-phone = Signing in on your iPhone or iPad
mcp-code = Enter the code { $code }
mcp-code-page = At { $page }, open in your browser. Then come back.
mcp-as = as { $who }
mcp-tools = { $count ->
    [one] 1 tool
   *[other] { $count } tools
}
mcp-tools-none = no tools
mcp-tools-off = { $tools }, { $off } off
mcp-tools-some = { $on } of { $count } tools
mcp-own-servers = { $count ->
    [one] 1 server
   *[other] { $count } servers
} in { $agent }
mcp-own-more = { $count } in { $agent }
mcp-own-plugins = { $count ->
    [one] 1 plugin
   *[other] { $count } plugins
} in Claude Code
mcp-get-token = Get a token
mcp-add-token = Add token
mcp-details-of = { $name }'s details
mcp-check = Check it works
mcp-add-account = Add account
mcp-sign-out = Sign out
mcp-tools-empty = It has no tools.
mcp-tools-reading = Reading its tools…
mcp-tools-locked = Its tools show once it lets Trek in.
mcp-tools-unknown = It didn't answer, so its tools aren't known.
mcp-tools-on = { $on } of { $count } on. Agents are offered only the ones that are on.
mcp-tools-on-next = { $on } of { $count } on. Agents are offered only the ones that are on, from their next session.
mcp-tools-all-on = All on
mcp-tools-all-off = All off
mcp-sends = Sends { $headers }.
mcp-runs-with = Runs with { $names }.
mcp-value-kept = A value shown as … stays as saved unless you type over it.
## Connections: adding one

mcp-add-connection = Add a connection
mcp-add-connection-note = { $all } apps, or your own server.
mcp-browse-all = Browse all { $all }
mcp-in-passwords = { $names } { $count ->
    [one] is in Passwords & Keys: agents use what's in it by name.
   *[other] are in Passwords & Keys: agents use what's in them by name.
}
mcp-no-app = No app by that name. Add runs “{ $text }” as a server of your own.
mcp-found-more = { $shown } of the { $count } that match.
## Connections: what agents have already

mcp-own = Already in your agents
mcp-own-note = Trek leaves these alone.
mcp-own-claude-plugins = Claude Code's plugins
## Connections: the accounts of an app or a family of them

mcp-unticked-app = Left unticked
mcp-unticked = { $count ->
    [one] { $last } was left unticked
   *[other] { $some } and { $last } were left unticked
}
mcp-use-own-client = Use your own client instead
mcp-use-trek = Sign in as Trek instead
mcp-blocked-trek = Blocked on { $name }'s page? An organisation may let in only its own client.
mcp-blocked-own = Blocked on { $name }'s page? Your own client may let in only the account that made it.
mcp-opening = Opening your browser…
mcp-waiting-you = Waiting for you in the browser
mcp-code-note = On the page that opened in your browser.
mcp-app-needs-sign-in = { $app } needs you to sign in
mcp-sign-in-to-name = Sign in again to name it
mcp-accounts = { $count } accounts
mcp-add-account-of = Add a { $name } account
mcp-finding = Finding out whose these are…
mcp-for-agents = { $name }, for agents
mcp-turn-on = Turn on { $name }
mcp-is-on = { $name } is on
mcp-open-again = Open it again
mcp-choose-apps = Choose apps
mcp-new-account = New account
mcp-leave-off = Leave off
mcp-tools-of = { $name }'s tools
mcp-remove-account = Remove account
mcp-edit-client = Edit client
mcp-new-as = New accounts sign in as
mcp-new-as-own = New accounts sign in as your own client
## Connections: one sign-in for several apps

mcp-own-client-note = A client made with Google's personal setup lets in only the Google account that made it. Accounts already here keep the sign-in they have.
mcp-own-client = Your own client
mcp-client-id = Client ID (…apps.googleusercontent.com)
mcp-client-id-of = { $name } client ID
mcp-client-secret-kept = Client secret (stays as saved)
mcp-open-cloud = Open { $name } Cloud
mcp-use-client = Use this client
mcp-forget-client = Forget this client
mcp-make-client = Make a client in your own { $name } Cloud project, then paste it here.
mcp-as-client = Trek signs in to { $name } as a client you make. It takes a few minutes, once.
mcp-family-note = One sign-in for the apps you tick. You can change them later.
mcp-sign-in-as = Sign in as
mcp-sign-in-with = Sign in with { $name }
mcp-google-step-setup = Open Google Cloud's personal setup, and pick a project or create one. A client made there lets in only the Google account that made it.
mcp-google-step-name = Name the client and keep “Use this client for an AI-powered agent” ticked. Agree to the policy and continue: Google turns on the Workspace APIs and their MCP servers, and makes a Desktop app client.
mcp-google-step-copy = Copy the client's ID and secret into the fields below.
mcp-google-otherwise = For a Workspace organisation's account: make a Desktop app client at console.cloud.google.com/auth/clients/create, tick “Use this client for an AI-powered agent”, and turn on each server's two APIs (gmailmcp.googleapis.com and gmail.googleapis.com, and so on for Drive, Docs, Sheets, Slides and Calendar).
mcp-cloud-step-client = In the Google Cloud project you work in, make an OAuth client of type Desktop app (the one you made for Google Workspace will do, if it's in that project).
mcp-cloud-step-api = Turn on the product's API in that project, which turns on its MCP server too: gcloud services enable bigquery.googleapis.com --project=PROJECT_ID (or run, logging, container, sqladmin, firestore).
mcp-cloud-otherwise = Your Google account needs the MCP Tool User role (roles/mcp.toolUser) in the project, as well as a role for the product itself (BigQuery User, Cloud Run Viewer, and so on).
mcp-search-step-client = In a Google Cloud project of yours, make an OAuth client of type Desktop app (the one you made for Google Workspace or Google Cloud will do).
mcp-search-step-api = Turn on the Search Console API in that project: console.cloud.google.com/apis/library/searchconsole.googleapis.com.
mcp-search-step-copy = Copy the client's ID and secret into the fields below, then sign in with the Google account that has your site in Search Console. On Google's page, tick “View Search Console data”: it starts unticked.
mcp-search-otherwise = While the project's consent screen is in testing, add your account as a test user; Google then ends the sign-in after 7 days. Published, it lasts. In a Workspace organisation, choose Internal.
## Connections: the integrations sheet

market-title = Integrations
market-note = MCP servers your agents can use, each at the address its maker documents. Add one and Trek signs in to it, keeps the sign-in in { -credential-store }, and hands it to every agent.
market-search = Search { $count } integrations
market-found = { $count ->
    [one] 1 integration
   *[other] { $count } integrations
}
market-in-passwords = In Passwords & Keys
market-set-up-in-passwords = Set up in Passwords & Keys
market-all = All
market-scope-added = Added
market-categories = Categories
market-no-match = No integration matches “{ $query }”.
market-no-match-note = Any other server can be added by its address, under Add a connection.
market-back = All integrations
market-add = Add { $name }
market-added = Added
market-ask-paste = Paste it here
market-ask-optional-of = { $label } (optional)
market-client-kept = Trek signs in to { $name }'s servers as your client { $id }. To use another, paste it below.
market-client-needed = { $name } needs a client of your own before Trek can sign in:
market-client-save-again = Save and sign in again
market-client-save = Save and sign in
market-runtime-here = { $name }, which is installed.
market-runtime-missing = { $name }, which isn't on { -this-computer } yet. Install it, then come back to add this.
market-runtime-get = Get { $name }
market-get-from = Get it from { $name }
market-own-address = At your own address
market-runs-here = It runs on { -this-computer }, started with { $program } ({ $runtime }).
market-how-nothing = There's nothing to sign in to.
market-how-key = It takes a key from your { $name } account, which Trek keeps in { -credential-store } and hands to the server alone; no agent is given it.
market-how-token = It takes a token from your { $name } account, which Trek keeps in { -credential-store } and sends with each request; no agent is given it.
market-how-cli = It acts as you, with the sign-in of { $name }'s own command line: run { $login } once in a terminal.
market-how-browser = It works through a page in your browser, as the { $account } account you're signed in to there. Trek never has that sign-in.
market-how-sign-in = Trek opens { $name }'s sign-in in your browser, registers itself there, and keeps the sign-in in { -credential-store }. Agents reach the server through Trek, so none of them is handed the token.
market-how-local = It's on { -this-computer } and answers any program here: there's nothing to sign in to.
market-how-open = It answers anyone: there's nothing to sign in to.
market-how-own-token = Make a token in your { $name } account and add it to the server here. Trek keeps it in { -credential-store } and sends it as Authorization: Bearer.
market-how-own-client = { $name } lets in only apps registered with it, so Trek signs in as an OAuth client you make in { $name } Cloud (once, for all of { $name }'s servers). Trek keeps its secret and the sign-in in { -credential-store }; agents reach the server through Trek, so none of them is handed the token.
market-how-code = It runs on { -this-computer } (through npx, which comes with Node.js) and keeps its own sign-in. Sign in gives you a code to enter at Microsoft's page, in your browser, with a personal Microsoft account or a work or school one.
market-docs-page = { $name }'s page on { $docs_host }
market-fact-signs-in = Signs in
market-fact-command = Command
market-fact-docs = Documentation
market-fact-category = Category
market-fact-accounts = Accounts
market-fact-regions = Other regions
market-fact-good-to-know = Good to know
market-fact-client = Your client
market-fact-needs = Needs
market-fact-before = Before adding
market-fact-status = Status
market-access-sign-in = Signs in in your browser
market-access-open = No sign-in needed
market-access-token = Takes a token from your account
market-access-client = Signs in with a client you make
market-access-code = Signs in with a code in your browser
market-access-cli = Uses your command line's sign-in
market-access-browser = Uses your browser's sign-in
market-category-code = Code & CI
market-category-cloud = Cloud & infra
market-category-databases = Databases
market-category-ai = AI & search
market-category-docs = Docs & knowledge
market-category-browsers = Browsers & testing
market-category-mobile = Mobile
market-category-work = Work & projects
market-category-design = Design & content
market-category-comms = Comms & meetings
market-category-sales = CRM & support
market-category-business = Payments & finance
market-category-analytics = Analytics & marketing
market-category-monitoring = Monitoring
market-category-security = Security & identity
market-category-automation = Automation
market-category-essentials = Essentials
## Connections: why a server's check, call or sign-in failed

mcp-why-not-on-path = { $command } isn't installed, or isn't on your PATH.
mcp-why-not-on-path-node = { $command } isn't installed, or isn't on your PATH (it comes with Node.js).
mcp-why-denied = { $command } can't be run (permission denied).
mcp-why-not-started = { $command } couldn't start: { $error }
mcp-why-stopped-saying = It stopped: { $line }
mcp-why-stopped-code = It stopped before answering (exit code { $code }).
mcp-why-stopped = It stopped before answering.
mcp-why-silent = No answer within { $seconds } seconds.
mcp-why-silent-after = No answer within { $seconds } seconds. Last it said: { $line }
mcp-why-unanswered = It didn't answer { $method }.
mcp-why-unreached-running = Couldn't reach it. Is it running, and is the address right?
mcp-why-unreached-online = Couldn't reach it. Is the address right, and are you online?
mcp-why-needs-sign-in = Needs sign-in or a token (401).
mcp-why-not-found = Nothing at that address (404).
mcp-why-turned-away = Turned away (403).
mcp-why-turned-away-token = Turned away (403). Check its token.
mcp-why-not-mcp = That address doesn't take MCP requests (405).
mcp-why-status = The server answered { $status }.
mcp-why-cut-off = Its answer was cut off: { $error }
mcp-why-not-json = Its answer isn't MCP (not JSON).
mcp-why-answered-else = It answered something else.
mcp-why-stream-closed = It closed the stream without answering.
mcp-why-sign-in-again = { $server } needs you to sign in again: Settings › Connections in Trek.
mcp-why-not-renewed = { $server }'s sign-in couldn't be renewed just now ({ $why }). Try again in a moment.
mcp-why-unknown-way = It answered in a way Trek doesn't know.
mcp-why-asks-nothing = It wants an answer and doesn't say to what.
mcp-why-asks-too-much = It asks more at once than a person can be expected to read.
mcp-why-asks-else = It asks Trek for something Trek doesn't do ({ $method }).
mcp-why-again-forever = It kept asking to be called again.
mcp-why-wants-yes = It wants a person to say yes first.
mcp-why-not-address = { $url } isn't an address.
mcp-why-not-https = { $host } isn't reached over https, so Trek won't sign in there.
mcp-why-no-hello = The server answered { $status } to a first hello, not a request to sign in.
mcp-why-nowhere = { $host } wants a sign-in but doesn't say where (no OAuth metadata). If it takes a token, edit the server and add it as a header.
mcp-why-elsewhere = { $host }'s sign-in is for another address ({ $address }), so Trek won't use it.
mcp-why-undescribed = { $host }'s sign-in ({ $issuer }) doesn't describe itself, so Trek can't use it.
mcp-why-lacks = { $host }'s sign-in has no { $field }.
mcp-why-no-pkce = { $host }'s sign-in doesn't offer PKCE (S256), which Trek requires.
mcp-why-no-random = No random numbers from the system: { $error }
mcp-why-no-registering = { $host } doesn't let apps register themselves to sign in. If it takes a token from your account, edit the server and add it as a header (Authorization: Bearer …).
mcp-why-not-registered = { $host } didn't register Trek ({ $why }).
mcp-why-no-port = Couldn't open a port for the browser to come back to: { $error }
mcp-why-port-closed = The port for the browser closed: { $error }
mcp-why-browser-late = The browser didn't come back within five minutes.
mcp-why-other-answered = Another sign-in answered than the one Trek asked.
mcp-why-nameless = The sign-in came back without saying who it was.
mcp-why-no-token = The sign-in didn't give a token: { $why }.
# After "The sign-in didn't give a token:"
mcp-why-token-status = it answered { $status }
mcp-why-declined = It was declined in the browser.
mcp-why-sign-in-said = The sign-in said: { $words }.
mcp-why-browser-empty = The browser came back with nothing.
mcp-why-no-code = It finished without giving a code to sign in with.
mcp-why-unfinished-saying = The sign-in didn't finish: { $line }
mcp-why-unfinished = The sign-in didn't finish.
mcp-why-code-late = The code wasn't entered within fifteen minutes.
## The page the browser shows after a sign-in

mcp-back-signed-in-note = You can close this tab and go back to Trek.
mcp-back-not-signed-in-note = Trek says why. You can close this tab.
rules-named = { $action } { $kind ->
    [edit] file edit
    [fetch] web fetch
   *[other] { $kind }
} “{ $pattern }”
rules-unread-words = Some of its words are only known when it runs.
rules-unread-address = Trek can't read this address.
## Models: your own endpoint

endpoint-title = Your own endpoint
endpoint-note = Any server that speaks the OpenAI Chat Completions API: a company's gateway, LiteLLM, vLLM, or Ollama on another computer. Its models show up in the model menu.
endpoint-none = No endpoint added
endpoint-another = Another endpoint
endpoint-add = Add endpoint…
endpoint-added = Endpoint added
endpoint-check = Check
endpoint-close = Close
endpoint-works = { $count ->
    [one] Works · 1 model
   *[other] Works · { $count } models
}
endpoint-no-list = Answers, but lists no models. Type the ids you want to use.
endpoint-name-example = Name, e.g. Work gateway
endpoint-name-note = What the model menu calls it. Empty: its address.
endpoint-address-example = Address, e.g. https://llm.example.com/v1
endpoint-address-note = https, or http for this computer and your own network. Where the API starts, usually ending in /v1.
endpoint-address-fixed = To use another address, add another endpoint.
endpoint-key = Key
endpoint-key-hint = Key, if it wants one
endpoint-key-note = Optional. Kept in { -credential-store }, never in a file.
endpoint-key-note-saved = Optional. Kept in { -credential-store }, never in a file. Empty: the saved key stays.
endpoint-models = Models
endpoint-models-example = Model ids, if it lists none: a, b
endpoint-models-note = Only for a server that lists none, or fewer than you use: their ids, separated by commas.
endpoint-remove-key = Remove key
endpoint-remove = Remove endpoint
endpoint-remove-title = Remove “{ $name }”?
endpoint-remove-note = Its key is deleted from { -credential-store }, and threads running on it end. Its threads stay in the sidebar; pick another model to go on with them.
endpoint-removed = Endpoint removed
endpoint-removed-key-left = Endpoint removed, but its key is still in { -credential-store }: { $error }
endpoint-key-removed = Key removed
endpoint-key-still-there = it is still there after the delete
endpoint-key-locked = The saved key is locked: an earlier copy of Trek saved it, and macOS only lets that copy read it. Paste the key again.
endpoint-web-page = { $place } answered with a web page, not with models. Check the address: it usually ends in /v1.
endpoint-wants-key = { $place } wants a key. Add the one it was set up with.
endpoint-key-refused = { $place } refused this key.
endpoint-own-error = { $place } answered with an error of its own ({ $status }). Is it still starting up?
endpoint-odd-answer = { $place } answered { $status }. Check the address: it usually ends in /v1.
endpoint-address-missing = Type the server's address.
endpoint-address-spaces = An address has no spaces in it.
endpoint-address-unread = That isn't an address Trek can read.
endpoint-address-unread-example = That isn't an address Trek can read. It looks like http://192.168.1.20:11434 or https://llm.example.com/v1.
endpoint-address-scheme = The address starts with https://, or http:// for a server on your own network.
endpoint-address-password = Leave the name and password out of the address. A key goes in its own field.
endpoint-address-public = { $host } isn't on your own network, so it needs https://. Over http:// anyone on the way could read your messages.

## Password managers: what went wrong

managers-service-account = a service account
managers-account-on = { $email } on { $server }
managers-err-no-install = Trek can't install { $name }'s CLI here: get it from { $name }'s page.
managers-err-no-installer = { $installer } isn't on this computer.
managers-err-not-on-path = { $installer } finished, but { $program } isn't on the PATH yet. Restart Trek, then check again.
managers-err-folder = Trek couldn't make a private folder ({ $error }).
managers-err-copy-changed = Trek's copy of it was changed, so Trek removed it: the user installs it again in Settings › Passwords & Keys.
managers-err-not-started = Trek couldn't start { $program }: { $error }
managers-err-silent = { $program } didn't answer within { $seconds } seconds.
managers-err-stopped = { $program } stopped with code { $code }.
managers-err-stopped-signal = { $program } stopped with a signal.
managers-err-key-name = A name is a variable's: letters, digits and _, not starting with a digit.
managers-err-key-empty = There's no value to save.
managers-err-not-json = { $name }'s answer wasn't JSON.
managers-err-no-cli = { $name }'s CLI isn't installed.
managers-err-no-program = { $name }'s CLI ({ $program }) isn't installed.
managers-err-no-bws = Bitwarden's Secrets Manager CLI (bws) isn't installed.
managers-err-not-taken = { $name } didn't take it: { $why }
managers-err-unchecked = Trek couldn't check it.
managers-err-server = A server's address looks like https://secrets.example.com.
managers-err-1password-token = A service account's token starts with ops_.
managers-err-bitwarden-status = Bitwarden's status wasn't JSON.
managers-err-bitwarden-unclear = Bitwarden didn't say where it stands.
managers-err-bitwarden-empty = Type your master password.
managers-err-bitwarden-password = Trek couldn't hand Bitwarden the password ({ $error }).
managers-err-bitwarden-locked = Bitwarden didn't unlock: { $why }
managers-err-bitwarden-session = Bitwarden didn't hand over a session.
managers-err-bws-token = Paste the machine account's access token.
managers-err-doppler-token = Paste a service token (dp.st.…).
managers-err-doppler-own = That's your own token: it reaches every project you can. Make a service token for the one config agents may use (the config's Access tab).
managers-err-doppler-other = A service token starts with dp.st., and a service account's with dp.sa.
managers-err-doppler-unclear = Doppler didn't say which project and config it's for.
managers-err-doppler-most = Trek keeps tokens for at most { $most } configs: remove one first.
managers-err-infisical-unknown = it doesn't know that client ID and secret
managers-err-infisical-no-token = it didn't hand over an access token
managers-err-infisical-not-taken = Infisical didn't take it: { $why }.
managers-err-infisical-copy = Trek's copy of the machine identity can't be read: the user adds it again in Settings › Passwords & Keys.
managers-err-infisical-empty = Paste the machine identity's client ID and client secret.
managers-err-infisical-spaces = A client ID or secret has no spaces in it.
managers-err-no-download = { $name } has no download for this computer.
managers-err-unreachable = Couldn't reach GitHub to download { $name }'s CLI. Check your connection, then try again.
managers-err-checksum = The download isn't the { $name } CLI { $version } Trek expects (its checksum differs), so Trek didn't keep it.
managers-err-other-program = The download has another { $program } in it than Trek expects.
download-missing = The download isn't there ({ $error }).
download-cut-off = The download was cut off.
download-larger-than-its = The download is larger than { $name }'s.

## Why Link or Shop didn't answer (Settings › Connections › Payments)

link-err-no-build = Stripe has no link-cli for this computer.
link-err-unreachable = Couldn't reach GitHub to download Link. Check your connection, then try again.
link-err-checksum = The download isn't the link-cli { $version } Trek expects (its checksum differs), so Trek didn't keep it.
link-err-node = Trek couldn't set up its Node for Link: { $error }
link-err-npm = Trek couldn't run npm: { $error }
link-err-npm-install = npm couldn't install Link.
link-err-npm-lockfile = npm left no lockfile to check Link against.
link-err-npm-other = npm installed a link-cli other than the { $version } Trek pinned, so Trek removed it.
link-err-tampered = Trek's copy of link-cli isn't the one it downloaded (its checksum differs), so Trek removed it without running it. The user connects Link again in Settings › Connections › Link to download it afresh.
link-err-not-installed = Link isn't installed in Trek. The user connects it in Settings › Connections › Link.
link-err-locked = Trek can't read its Link sign-in until the user allows it (Settings › Connections › Link, Allow access).
link-err-start = Trek couldn't start link-cli: { $error }
link-err-timeout = Link didn't answer within { $seconds } seconds.
link-err-silent = link-cli failed without saying why.
link-err-refused = Link refused.
link-err-sign-in = The sign-in didn't finish in Link. Try again.
link-limits-no-key = Trek couldn't read its key in the Keychain, so it can't keep limits safe from edits.
link-limits-zero = Each limit needs an amount above zero.
link-limits-order = A purchase's limit can't be more than a day's, nor a day's more than 30 days'.
shop-err-wait = Shop asked Trek to slow down: try again in { $seconds } seconds.
shop-err-timeout = Shop didn't answer in time.
shop-err-unreachable = Trek can't reach Shop: { $error }
shop-err-too-long = Shop's answer was too long.
shop-err-refused = Shop didn't take it: { $why }
shop-err-no-reason = no reason given
shop-err-http = Can't reach Shop (HTTP { $code }).

## Why what was typed or pasted isn't an MCP server (Settings › Connections)

mcp-read-empty = Type a command or a URL, or paste a server's JSON config.
mcp-read-name = Give the server a name.
mcp-read-quote = A quote isn't closed.
mcp-read-json = That JSON doesn't read: { $error }.
mcp-read-not-config = That JSON isn't an MCP server config.
mcp-read-no-servers = That JSON has no MCP servers in it: no command or url.
mcp-read-not-server = { $name } isn't a server config.
mcp-read-none-listed = That config lists no servers.
mcp-read-the-server = The server
mcp-read-url = { $server }'s url isn't an http(s) address.
mcp-read-no-command = { $server } has no command or url.
mcp-read-line-no-name = That { $line } line has no server name.
mcp-read-claude-no-command = That claude mcp add line gives { $name } no command or URL.
mcp-read-codex-no-command = That codex mcp add line gives { $name } no command.
mcp-read-add-json = That claude mcp add-json line needs a name and the JSON.

## Why App Store Connect's key or program wasn't taken (Settings › Connections)

asc-err-issuer = The issuer ID is a UUID, like 57246542-96fe-1a63-e053-0824d011072a. It's above the keys in App Store Connect › Users and Access › Integrations.
asc-err-key-id = The key ID is 10 letters and digits, as in the key's file name (AuthKey_<key ID>.p8).
asc-err-key = That isn't an App Store Connect key: the .p8 file holds a private key (-----BEGIN PRIVATE KEY-----).
asc-err-no-issuer = Type the issuer ID: no script names it.
asc-err-unread = { $path } can't be read: { $error }
asc-err-too-big = { $path } is too big to be a key.
asc-err-checksum = The download doesn't match asc-mcp { $version }'s checksum (expected { $expected }, got { $got }), so nothing was installed.
asc-err-unsafe-path = The archive has an unsafe path: { $path }
asc-err-no-xcode = Building asc-mcp needs Xcode (Swift 6.2 or later). Install Xcode from the App Store, open it once, then try again.
asc-err-download = Couldn't download asc-mcp { $version }: { $error }
asc-err-too-large = it's far bigger than the release
asc-err-swift = Couldn't run swift build: { $error }
asc-err-build = swift build failed. asc-mcp needs Xcode 26 or later (Swift 6.2).
asc-err-build-said = swift build failed: { $why }
asc-err-copy = Couldn't copy the program: { $error }
asc-err-copy-resources = Couldn't copy its resources: { $error }

## Connections: Paper's first prompts

connect-paper-prompt-frame = Create a basic Hello World frame in Paper
connect-paper-prompt-tokens = Create 3 color tokens and make a swatch in Paper
connect-paper-prompt-card = Design a pricing card in Paper, then show me the frame
