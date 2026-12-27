## An Android device's panel

android-screen-undecoded = Couldn't decode the screen: { $e }
android-stopping = Stopping
android-screenshot = Screenshot
device-screenshot-attached = Screenshot attached to your next message
android-screenshot-failed = Screenshot: { $e }
android-drop-apk = Drop a built .apk to install it.
android-installing = Installing
android-installed = Installed
android-install-failed = Install: { $e }
android-all-devices = All devices
android-home = Home
android-recent-apps = Recent apps
device-screenshot-tip = Screenshot into the message
android-shut-down = Shut down
android-screen-failed = Can't show this device's screen: { $e }
phone-screen-connecting = Connecting to the screen…
android-virtual = Virtual device
android-usb = Phone over USB
android-note = Start a virtual device, or plug in a phone with USB debugging on. Click to tap, drag to swipe, type straight into the app, and drop an .apk to install it.
android-looking = Looking for Android devices…
android-starting-device = Starting { $device }…
android-slow-start = Without the hypervisor this can take several minutes.
android-first-start = The first start of a device takes about a minute.

## Setting up Android's emulator

android-make-device = Make a virtual device
android-install-emulator = Install Android's emulator
android-setup-emulator-note = Trek downloads the emulator and an Android system image from Google into your Android SDK, and makes a phone-sized virtual device.
android-setup-sdk-note = Trek downloads Google's Android SDK (adb, the emulator and an Android system image) into its own folder, and makes a phone-sized virtual device. Android Studio isn't needed.
android-set-up = Set up…
android-setup-plan = { $parts } ({ $size }), from dl.google.com. Downloading them means you accept the Android SDK License.
android-accept-install = Accept and install
android-read-license = Read the license
android-setup-reading = Reading Google's repository…
android-setup-downloading = Downloading { $what } · { $percent }%
android-setup-downloading-size = Downloading { $what } · { $megabytes } MB
android-setup-unpacking = Unpacking { $what }…
android-setup-making = Making the virtual device…
android-size-gigabytes = about { $size } GB
android-size-megabytes = about { $size } MB
android-repository-unreachable = Couldn't reach Google's Android repository. Check your internet connection, then try again.
android-download-unreachable = Couldn't reach the download. Check your internet connection, then try again.
android-download-missing = The download isn't there
android-download-cut = The download was cut off
android-download-checksum = { $what } doesn't match its published checksum, so it wasn't installed
android-download-no-archive = The download isn't an archive Trek can open
android-unpack-failed = Couldn't unpack it: { $error }
android-no-package = Google's repository has no { $package } for this computer
android-no-image = Google's repository has no system image for this computer's processor
android-image-no-download = The system image has no download

## A device's state and errors

android-state-off = off
android-state-booting = starting
android-state-ready = ready
android-state-unauthorized = waiting for USB debugging to be allowed on the phone
android-state-offline = offline
android-no-emulator = This Android SDK has no emulator. Install it in Settings › { settings-page-tools } › Android.
android-emulator-not-started = Couldn't start the emulator
android-emulator-stopped = it stopped at once
android-emulator-failed = The emulator didn't start ({ $reason }; exit { $status }). Its log: { $log }
android-screenshot-no-picture = The device's screenshot isn't a picture (is the screen locked or the device starting?)
android-no-hypervisor = The emulator can't use this computer's hypervisor, so it would be very slow. { $fix }
android-no-hypervisor-said = The emulator can't use this computer's hypervisor ({ $said }), so it would be very slow. { $fix }
android-hypervisor-windows = Turn on Windows Hypervisor Platform (Settings › System › Optional features › More Windows features, or `Enable-WindowsOptionalFeature -Online -FeatureName HypervisorPlatform` in an administrator PowerShell) and restart the PC.
android-hypervisor-linux = Turn on virtualization in the firmware and let your user use /dev/kvm (add it to the kvm group).
android-hypervisor-mac = This Mac's hypervisor isn't usable by the emulator.

## The iPhone's strip: its screen and how taps reach it

iphone-screen = Screen
iphone-taps = Taps
iphone-fix-check = Check again
iphone-fix-install = Install driver
iphone-fix-renew = Renew
iphone-fix-update = Update driver
iphone-fix-reinstall = Reinstall driver
iphone-fix-get-xcode = Get Xcode
iphone-fix-open-xcode = Open Xcode
iphone-fix-get-source = Get the source
iphone-fix-open-mirroring = Open iPhone Mirroring
iphone-none = No iPhone
iphone-screen-untrusted = Not trusted
iphone-screen-mirrored = Live in iPhone Mirroring
iphone-screen-reconnecting = Reconnecting…
iphone-screen-live-wifi = Live · Wi-Fi
iphone-screen-live = Live
iphone-screen-locked = Locked
iphone-screen-none-wifi = None over Wi-Fi
iphone-camera-allow = Allow the camera
iphone-camera-denied = Camera not allowed
iphone-screen-none-cable = None over this cable
iphone-screen-locked-idle = Locked or idle
iphone-taps-unlock = Unlock the iPhone to tap
iphone-setup-checking = Checking what this Mac has to build the driver with…
iphone-taps-installing = Installing the driver…
iphone-setup-building = Building Trek's iPhone app with its driver. This takes a few minutes.
iphone-setup-installing = Installing on the iPhone. Keep it unlocked and nearby.
iphone-taps-install-failed = The driver didn't install
iphone-driver-not-built = Trek's iPhone app is installed, but its driver didn't build. Try again, or lock the iPhone to tap through iPhone Mirroring.
iphone-assistive-on = On
iphone-assistive-waiting = Off until a tap
iphone-ask-failed = Couldn't ask macOS which iPhones are connected: { $e }
iphone-plug-in = Plug the iPhone in with a data cable, unlock it and tap Trust.
iphone-camera-settings = Allow Trek in System Settings › Privacy & Security › Camera to see the screen.
iphone-taps-starting = Starting the driver…
iphone-taps-not-started = The driver didn't start
iphone-taps-ready = Ready · { $link }
iphone-taps-ready-mirroring = Ready · iPhone Mirroring
iphone-driver-expiring = Trek Driver's free signing runs out { $left }. Renew it to keep tapping.
iphone-taps-not-set-up = Not set up
iphone-choose-allow = Same Apple Account as this Mac? Allow Trek in Privacy & Security › Accessibility so it can tap through iPhone Mirroring. Another account? On the iPhone, open Settings › Bluetooth and tap "Trek".
iphone-taps-pair = Pair once in Bluetooth
iphone-bluetooth-off = Bluetooth is off
iphone-bluetooth-on = Turn Bluetooth on to let Trek tap the iPhone.
iphone-bluetooth-denied = Bluetooth not allowed
iphone-bluetooth-allow = Allow Trek in System Settings › Privacy & Security › Bluetooth.
iphone-bluetooth-missing = Bluetooth unavailable
iphone-taps-lock = Lock the iPhone to tap
iphone-taps-need-mirroring = Needs iPhone Mirroring
iphone-accessibility = Allow Accessibility
iphone-accessibility-allow = Allow Trek in System Settings › Privacy & Security › Accessibility.
iphone-mirroring-unlock = Unlock iPhone Mirroring
iphone-mirroring-password = iPhone Mirroring wants Touch ID or your password.
iphone-mirroring-unreachable = iPhone Mirroring can't reach it
iphone-mirroring-check = Check iPhone Mirroring
iphone-mirroring-says = iPhone Mirroring says "{ $said }". Finish there, then try again.
iphone-expires-now = now
iphone-expires-hour = within the hour
iphone-expires-one-hour = in an hour
iphone-expires-hours = in { $h } hours
iphone-taps-expired = Driver expired
iphone-driver-expired = Trek Driver's free signing ran out after 7 days. Renew it to tap the iPhone while it's unlocked.
iphone-taps-outdated = Driver needs an update
iphone-driver-cable-only = The driver on the iPhone works over the cable only. Update it to tap over Wi-Fi.
iphone-taps-not-installed = Driver not installed
iphone-driver-install = Install Trek Driver to tap the iPhone over { $link } while it's unlocked.
iphone-or-lock = Or lock the iPhone to tap through iPhone Mirroring.
iphone-lock = Lock the iPhone to let Trek tap it.
iphone-view-only = View only while the iPhone is unlocked. Lock it to tap it here through iPhone Mirroring.
iphone-choose = Same Apple Account as this Mac? Lock the iPhone and open iPhone Mirroring. Another account? On the iPhone, open Settings › Bluetooth and tap "Trek".
iphone-untrusted = Unlock the iPhone and tap Trust when it asks about this Mac.
iphone-unreachable = Turn Wi-Fi and Bluetooth on for both, on the same network, with the iPhone nearby.
iphone-pair = On the iPhone, open Settings › Bluetooth and tap "Trek" under Other Devices.
iphone-unlock-wifi = Unlock the iPhone to let Trek tap it over Wi-Fi.

## How the iPhone tool works

iphone-how-screen = While the iPhone is unlocked, its screen comes over the USB cable; iOS then shows 9:41 in its status bar, on the iPhone too, and Trek draws the real time over it. While it's locked and Trek taps through iPhone Mirroring, the picture comes from iPhone Mirroring.
iphone-how-mirroring-title = Taps through iPhone Mirroring
iphone-how-mirroring = An iPhone on this Mac's own Apple Account can't take Trek as a Bluetooth keyboard, so Trek taps through iPhone Mirroring, in the background. It connects only while the iPhone is locked and nearby. Choose Authenticate Automatically in iPhone Mirroring's Settings so it doesn't ask for Touch ID each time.
iphone-how-bluetooth-title = Taps over Bluetooth
iphone-how-bluetooth = An iPhone on another Apple Account pairs once with Trek as a Bluetooth keyboard and mouse: Settings › Bluetooth, "Trek" under Other Devices. Trek turns AssistiveTouch on while it taps and off again after.
iphone-how-usb-title = Taps over USB
iphone-how-usb = While the iPhone is unlocked, Trek taps, swipes and types through Trek Driver, a small test runner inside Trek's iPhone app. It starts with the first tap (about 10 seconds) and stops when nobody needs it. Its free signing lasts 7 days; the tool says when to renew it.
iphone-how-others-title = Other ways
iphone-how-others-driver = While the iPhone is locked, taps go through iPhone Mirroring (an iPhone on this Mac's Apple Account) or Bluetooth (another account).
iphone-how-others-mirroring-driver = While the iPhone is unlocked, Trek Driver taps it. An iPhone on another Apple Account can pair with Trek over Bluetooth instead.
iphone-how-others-mirroring = An iPhone on another Apple Account can pair with Trek over Bluetooth instead, and then taps while it's unlocked too.
iphone-how-others-bluetooth-driver = An iPhone on this Mac's Apple Account taps through iPhone Mirroring instead, and through Trek Driver while it's unlocked.
iphone-how-others-bluetooth = An iPhone on this Mac's Apple Account taps through iPhone Mirroring instead, while it's locked.
iphone-how-files-title = Apps and files
iphone-how-files = Installing apps and copying files go over the cable (or Wi-Fi), with nothing to set up.
iphone-how-wifi-title = Over Wi-Fi
iphone-how-wifi = With no cable, Trek reaches an iPhone that was plugged in and trusted once, when Show this iPhone when on Wi-Fi is on for it in Finder and Xcode connects to it over the network. While it's unlocked, the picture and taps come through Trek Driver, a little slower than over the cable; while it's locked, taps go through iPhone Mirroring.
iphone-how-hands-title = Your mouse and keys
iphone-how-hands = Click the picture to tap, or hold to long-press. A drag goes to the iPhone as you made it, pauses included, when you let go (through iPhone Mirroring, as a straight swipe). Scroll with the trackpad or mouse wheel. After a click, typing goes to the iPhone; Esc or a click outside this tool gives the keys back.

## What keeps iPhone Mirroring from the iPhone

iphone-blocker-mac-region = iPhone Mirroring isn't offered in the Mac's country or region (it's off in the EU), so Trek can't tap through it here.
iphone-blocker-restricted = The Mac's management profile turns iPhone Mirroring off: ask whoever manages the Mac to allow it.
iphone-blocker-wifi-off = Turn the Mac's Wi-Fi on: iPhone Mirroring needs it.
iphone-blocker-bluetooth-off = Turn the Mac's Bluetooth on: iPhone Mirroring finds the iPhone over it.
iphone-blocker-handoff = Turn Handoff on in System Settings › General › AirDrop & Continuity: iPhone Mirroring needs it on the Mac and the iPhone.
iphone-blocker-sharing = Turn Internet Sharing off in System Settings › General › Sharing: iPhone Mirroring can't connect while the Mac shares its connection.
iphone-blocker-wifi-network = Join the Mac to the iPhone's Wi-Fi network.
iphone-blocker-unlocked = Lock the iPhone: iPhone Mirroring connects only while it's locked.
iphone-blocker-phone-wifi = Put the iPhone on the Mac's Wi-Fi network, with its Wi-Fi and Bluetooth on: it isn't on that network now.
iphone-blocker-firewall = Let the Mac's firewall take incoming connections: System Settings › Network › Firewall › Options, turn off Block all incoming connections.
iphone-blocker-vpn = iPhone Mirroring finds the iPhone but loses the connection: turn { $vpn } off on the Mac and the iPhone, then try again.
iphone-blocker-drops = iPhone Mirroring finds the iPhone but loses the connection: keep it close, on the Mac's Wi-Fi, then try again.
iphone-blocker-not-set-up = Set iPhone Mirroring up again: open it on the Mac with the iPhone locked and nearby, and follow its steps.
iphone-blocker-phone-region = The iPhone turns iPhone Mirroring down in its country or region (it's off in the EU), so Trek can't tap through it there.
iphone-blocker-not-offering = The iPhone is nearby but isn't offering iPhone Mirroring: on the iPhone, in Settings › General › AirPlay & Continuity, turn Handoff on and check the Mac is listed under iPhone Mirroring; then restart the iPhone and lock it.

## Setting up Trek Driver

iphone-driver-needs-mac = Trek Driver is built and installed with Xcode, on a Mac. On a PC the iPhone tool shows the apps and files, and the screen once its developer disk image is mounted.
iphone-driver-needs-xcode = Building Trek's iPhone app with its driver takes Xcode, which isn't on this Mac.
iphone-driver-needs-apple-id = Xcode needs your Apple ID to sign Trek's iPhone app: add it in Xcode › Settings › Accounts.
iphone-driver-needs-source = Trek builds its iPhone app from its source code, which isn't on this Mac yet.
iphone-driver-unlock = Unlock the iPhone: Trek Driver starts only while it's unlocked.
iphone-driver-developer-mode = Turn on Developer Mode on the iPhone (Settings › Privacy & Security › Developer Mode).
iphone-driver-ui-automation = Turn on Enable UI Automation on the iPhone (Settings › Developer), then try again.
iphone-driver-signing-ended = Trek Driver's free signing ran out after 7 days: reinstall the driver.
iphone-driver-trust = Trust the developer on the iPhone: Settings › General › VPN & Device Management.
iphone-driver-too-many-apps = The iPhone has as many apps from a free Apple ID as it takes (three).
iphone-driver-xcode-unreachable = Xcode can't reach the iPhone: plug it in once (Xcode then reaches it over Wi-Fi too), or put both on the same Wi-Fi.
iphone-driver-stopped-said = Trek Driver didn't start: { $l }
iphone-driver-stopped = Trek Driver didn't start (xcodebuild ended without saying why).
iphone-driver-over-cable = Trek Driver on the iPhone works over the cable only: reinstall the driver to tap over Wi-Fi.
iphone-driver-no-address = Couldn't tell this Mac's address on the iPhone's network ({ $ip }): put both on the same Wi-Fi.
iphone-driver-other-build = Trek's iPhone app is build { $app } but Trek Driver was built with { $driver }: reinstall the driver.
iphone-driver-no-folder = Couldn't make { $folder }: { $e }
iphone-driver-unreadable = Couldn't read { $file }: { $e }
iphone-driver-no-xcodebuild = Couldn't run xcodebuild (Xcode is needed for Trek Driver): { $e }
iphone-driver-late = Trek Driver didn't start within { $seconds } s; its log: { $log }
iphone-driver-only-mac = Starting Trek Driver needs Xcode, so for now it starts only from Trek on a Mac.
iphone-not-connected = No iPhone is connected: plug it in, unlock it and trust { $computer ->
    [mac] this Mac
   *[pc] this PC
}.
iphone-setup-stopped = The install stopped before it finished.

## The iPhone tool on a PC

iphone-service-start = Start Apple Mobile Device Service (in Services, or restart the PC): Trek reaches the iPhone through it.
iphone-service-install = Install Apple Devices from the Microsoft Store: Trek reaches the iPhone through the Apple Mobile Device Service it brings.
iphone-service-start-title = Start Apple Mobile Device Service
iphone-service-start-detail = It's installed but not running. Start it in Services (Win+R, services.msc), or restart the PC.
iphone-service-install-title = Install Apple Devices from the Microsoft Store
iphone-service-install-detail = Trek reaches an iPhone on this PC through the Apple Mobile Device Service that comes with it. Then plug the iPhone in.
iphone-cable-title = Plug your iPhone in with a cable and unlock it.
iphone-cable-detail = Use a cable that carries data, not one that only charges. The iPhone shows here a moment after.
iphone-trust-title = Tap Trust on the iPhone.
iphone-trust-detail = Unlock it to see the question, and enter its passcode if it asks. No question? Open Apple Devices with the iPhone plugged in: it asks the iPhone to trust this PC.
iphone-unlock-title = Unlock the iPhone.
iphone-unlock-detail = It hasn't been unlocked since it restarted: Trek reaches its apps and files once it has.
iphone-unreachable-title = Trek can't reach the iPhone
iphone-developer-mode-off = Developer Mode is off on the iPhone, and its screen needs it here: turn it on in Settings › Privacy & Security › Developer Mode (the iPhone restarts and asks you to confirm), then try again.
iphone-screen-needs-image = To show the iPhone's screen here and tap it, Trek mounts its developer disk image. Copy the iOS_DDI folder from a Mac with Xcode (/Library/Developer/DeveloperDiskImages/iOS_DDI) to this PC and choose it. It stays mounted until the iPhone restarts.
iphone-image-choose = Choose the folder…
iphone-image-mounting = Mounting the developer disk image, signed for this iPhone by Apple…
iphone-screen-looking = Looking for the iPhone's screen…
iphone-screen-hint = Click to tap, drag to swipe. Type in the box and press Enter to type on the iPhone (Shift+Enter presses Return after).
iphone-type-placeholder = Type on the iPhone…

## The iPhone's services: what went wrong, before ": " and the system's own words

iphone-usbmuxd-unreachable = Couldn't reach usbmuxd (Apple Mobile Device service)
iphone-not-connected-udid = No iPhone { $udid } is connected: plug it in, unlock it and trust { $computer ->
    [mac] this Mac
   *[pc] this PC
}.
iphone-runtime-failed = Couldn't start the device runtime
iphone-lockdown-unreachable = Couldn't open lockdown
iphone-lockdown-session = Couldn't start a lockdown session
iphone-not-paired = This { $computer ->
    [mac] Mac
   *[pc] PC
} isn't paired with the iPhone (unlock it and tap Trust)
iphone-assistive-unread = Couldn't read AssistiveTouch
iphone-assistive-not-set = Couldn't set AssistiveTouch
iphone-apps-unreachable = Couldn't open installation_proxy
iphone-apps-not-listed = Couldn't list the apps
iphone-clock-unread = Couldn't read the iPhone's time zone
iphone-clock-unsaid = The iPhone didn't say its time zone
iphone-package-missing = { $path } doesn't exist
iphone-install-failed = The install failed
iphone-install-late = The iPhone stopped answering during the install: unlock it, keep it plugged in or on the same Wi-Fi, and try again.
iphone-files-unreachable = Couldn't open the iPhone's files (AFC)
iphone-house-arrest-unreachable = Couldn't open house_arrest
iphone-documents-unreachable = { $app }'s Documents aren't reachable (only apps with file sharing)
iphone-file-not-created = Couldn't create the file on the iPhone
iphone-file-not-written = Couldn't write to the iPhone
iphone-file-not-finished = Couldn't finish the file
iphone-file-not-opened = Couldn't open the file on the iPhone
iphone-file-unread = Couldn't read from the iPhone
iphone-file-not-saved = Couldn't write { $file }
iphone-folder-not-listed = Couldn't list the folder
iphone-file-not-removed = Couldn't remove it

## The iPhone's screen on a PC: what went wrong

iphone-type-us-keyboard = Typing on this PC is a US keyboard's for now: { $character } isn't on one. Type the rest, or paste it on the iPhone.
iphone-image-no-chip = This developer disk image has nothing for this iPhone (chip { $chip }): copy the one from a Mac with a newer Xcode.
iphone-image-no-place = { $manifest } doesn't say where this iPhone's image is.
iphone-image-bad-manifest = { $manifest } isn't a developer disk image's manifest.
iphone-image-not-there = { $folder } has no developer disk image: choose the iOS_DDI folder copied from a Mac with Xcode (/Library/Developer/DeveloperDiskImages/iOS_DDI).
iphone-image-incomplete = { $folder } has no { $file }, which its manifest names: copy the whole iOS_DDI folder again.
iphone-screen-stopped = Trek's connection to the iPhone's screen stopped. Try again.
iphone-screen-late = The iPhone didn't answer in time.
iphone-mounter-unreachable = Couldn't reach the iPhone's image mounter
iphone-image-not-asked = Couldn't ask the iPhone for its developer disk image
iphone-cryptex-unread = Couldn't read the developer disk image's cryptex
iphone-chip-unread = Couldn't read the iPhone's chip id
iphone-chip-not-number = The iPhone's chip id isn't a number.
iphone-image-not-installed = Couldn't install the developer disk image ({ $e }). It must be from an Xcode that knows this iPhone's iOS.
iphone-image-not-mounted = Couldn't mount the developer disk image ({ $e }). It must be from an Xcode that knows this iPhone's iOS.
iphone-image-signing-unread = Couldn't read what the iPhone's image is signed for
iphone-chip-key-unsaid = The iPhone didn't say its { $key }.
iphone-tunnel-not-opened = Couldn't open the iPhone's CoreDevice tunnel (iOS 17 or later)
iphone-tunnel-not-started = Couldn't start the tunnel
iphone-services-unreachable = Couldn't reach the iPhone's services
iphone-services-silent = The iPhone's services didn't answer
iphone-service-missing = The iPhone didn't offer its { $service ->
    [screenshot] screenshot
    [touch] touch
    [keyboard] keyboard
    [app] app
   *[display] display
} service ({ $e }). Its developer disk image may not be mounted, or its iOS may not have it.
iphone-screenshot-missing = The screenshot didn't come
iphone-screenshot-not-png = The screenshot isn't a PNG.
iphone-touch-failed = The touch didn't go
iphone-typing-failed = The typing didn't go
iphone-home-failed = Home didn't go
iphone-stream-port = A UDP port for the stream
iphone-stream-audio-offer = The stream's audio offer
iphone-stream-audio = The stream's audio
iphone-stream-video-offer = The stream's video offer
iphone-stream-video = The stream's video

## The iPhone tool: finding the iPhone, and who has it

iphone-look-again = Look for the iPhone again
iphone-looking = Looking for the iPhone…
iphone-open-store = Open the Microsoft Store
iphone-agent-using = Agent is using your iPhone
iphone-agent-has = Agent has your iPhone
iphone-agent-stop-tip = Take the iPhone back: the agent's iPhone tools stop for this turn
iphone-agent-taken = You have the iPhone. The agent can use it again in its next turn.
iphone-agent-looking = Looking at the screen…
iphone-agent-reading = Reading the screen…
iphone-agent-tapping = Tapping…
iphone-agent-swiping = Swiping…
iphone-agent-home = Going home…
iphone-agent-opening = Opening an app…
iphone-agent-installing = Installing an app…
iphone-agent-copying = Copying a file…
iphone-agent-removing = Removing a file…
iphone-agent-files = Looking at its files…
iphone-agent-apps = Listing its apps…
iphone-agent-releasing = Letting go…
iphone-agent-checking = Checking the iPhone…

## An agent's request to install an app or change files, on the thread's card

iphone-ask-install = Install { $file } on your iPhone
iphone-ask-remove = Remove { $file } from your iPhone
iphone-ask-copy-from = Copy { $file } from your iPhone to this computer
iphone-ask-copy-to = Copy { $file } to your iPhone
iphone-ask-place = { $path } in { $app }

## The iPhone tool: its screen

iphone-picture-unread = The screen's picture didn't read: { $e }
iphone-assistive-on-failed = Couldn't turn AssistiveTouch on: { $e }
iphone-assistive-off-failed = Couldn't turn AssistiveTouch off: { $e }

## The iPhone tool: its apps

iphone-apps = Apps
iphone-apps-count = Apps · { $count }
iphone-install-app = Install an app…
iphone-not-an-app = { -os.kind ->
    [mac] { $name } isn't an app: pick a .ipa signed for this iPhone.
   *[other] { $name } isn't an app: pick a .ipa, signed for this iPhone.
}
iphone-installed = Installed { $name }. If it's development-signed, it opens once its developer is trusted on the iPhone (Settings › General › VPN & Device Management).
iphone-not-installed = Couldn't install { $name }: { $e }
iphone-apps-failed = { iphone-apps-not-listed }: { $e }
iphone-apps-none = { -os.kind ->
    [mac] No apps of yours on this iPhone yet. Install one signed for it with { iphone-install-app }, or drop a .ipa here.
   *[other] No apps of yours on this iPhone yet. Install one signed for it with { iphone-install-app }
}
iphone-app-files-tip = This app takes files: open its Documents

## The iPhone tool: its files

iphone-add-file = Add a file…
iphone-add-file-tip = Copy a file from { -this-computer } into this folder
iphone-open-folder-first = Open a folder to copy into first (Downloads, say; not the Camera Roll)
iphone-media-folder = iPhone (its media folder)
iphone-app-documents = { $name }'s Documents
iphone-up-folder = Up a folder
iphone-folder-failed = Couldn't list { $path }: { $e }
iphone-folder-empty = Nothing here yet.
iphone-copy-to = Copy to iPhone
iphone-copying = Copying { $name } to the iPhone…
iphone-copied = Copied { $name } ({ $size }) to the iPhone.
iphone-not-copied = Couldn't copy { $name }: { $e }
iphone-save-file = Save to { -this-computer }…
iphone-saving = Saving { $name }…
iphone-saved = Saved { $name } to { $path }.
iphone-not-saved = Couldn't save { $name }: { $e }
iphone-remove = Remove from the iPhone
iphone-remove-ask = Remove?
iphone-remove-again = Click again to remove it from the iPhone
iphone-removing = Removing { $name }…
iphone-removed = Removed { $name } from the iPhone.
iphone-not-removed = Couldn't remove { $name }: { $e }
iphone-open-folder-first-notice = { iphone-open-folder-first }.

## The iPhone tool on a Mac: its header, and what stands in for the picture

iphone-home-screen = Home Screen
iphone-home-bar-tip = Home Screen (or drag up for the App Switcher)
iphone-how = How this works
iphone-typing-keys = Typing goes to the iPhone · esc
iphone-none-yet = Waiting for an iPhone on the cable. Plug it in with a data cable, unlock it, and tap Trust if it asks.
iphone-picture-locked = Locked. Its screen shows here once it's unlocked, or while Trek taps it.
iphone-picture-wifi-starting = Over Wi-Fi the screen comes through Trek Driver: starting it…
iphone-picture-wifi-plug = Plug the iPhone in to see its screen: over Wi-Fi it comes through Trek Driver.
iphone-picture-unlock = Unlock the iPhone to see its screen.
iphone-helper-not-started = Couldn't start the iPhone helper: { $e }
iphone-helper-not-built = Couldn't build the iPhone helper: { $e }
iphone-helper-no-compiler = Couldn't run the Swift compiler: { $e }
iphone-helper-no-tools = swiftc failed (install the Command Line Tools: xcode-select --install)
