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
