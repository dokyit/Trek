## The Simulator tool's bars: the device and what it can do

simulator-choose = Choose a device
simulator-boot = Boot
simulator-open-app = Open in Simulator.app
simulator-lock = Lock (side button)
simulator-needs-axe = Needs AXe for touch input — install it from the banner
simulator-appearance-light = Switch to light appearance
simulator-appearance-dark = Switch to dark appearance
simulator-appearance-fixed = This runtime can't switch appearance
simulator-appearance-reading = Reading appearance…
simulator-screenshot-tip = Screenshot to chat
simulator-url-tip = Open URL or deep link
simulator-url-note = Open a web link or your app's URL scheme
simulator-url-example = https://example.com or myapp://path
simulator-install-tip = Install a .app and launch it
simulator-typing = Typing goes to the simulator · esc
simulator-typing-needs-axe = Typing needs AXe

## The banner that offers AXe, which sends the touches

simulator-axe-title = Touch input needs AXe
simulator-axe-note = Taps, swipes, typing and hardware buttons
simulator-axe-needs-brew = It installs with Homebrew, which isn't on this Mac yet
simulator-get-brew = Get Homebrew

## The devices, and the screen of the one on show

simulator-note = Boot a device to mirror it here. Click to tap, drag to swipe, and type straight into the app.
simulator-looking = Looking for simulators…
simulator-none-found = No iOS simulators found. Add an iOS runtime in Xcode ▸ Settings ▸ Components.
simulator-booted = Booted
# A device's state, beside its OS.
simulator-off = Shut down
# The device the tool shows now.
simulator-shown = On show
simulator-display-connecting = Connecting to the display…
simulator-display-failed = Can't mirror this device: { $e }
simulator-first-boot = The first boot of a device can take a minute.

## What a device is doing

simulator-booting = Booting…
simulator-shutting-down = Shutting down…
simulator-renaming = Renaming…
simulator-erasing = Erasing…
simulator-duplicating = Duplicating…
simulator-deleting = Deleting…
simulator-booting-device = Booting { $device }…
simulator-erasing-device = Erasing { $device }…
simulator-duplicating-device = Duplicating { $device }…

## What was done, and what went wrong

simulator-installed = Installed { $name }
simulator-installed-launched = Installed and launched { $name }
# $e can also be `simulator-app-quit`, where the app did install.
simulator-install-error = Install: { $e }
simulator-pick-app = Install: pick a built .app bundle (e.g. DerivedData/…/Debug-iphonesimulator/MyApp.app)
simulator-app-quit = { $name } quit right after it opened. Its crash report is in the Console app, under Crash Reports.
simulator-appearance-failed = Appearance: { $e }
simulator-url-failed = Open URL: { $e }
simulator-not-booted = Couldn't boot: { $e }
simulator-not-shut-down = Couldn't shut down: { $e }
simulator-app-not-opened = Couldn't open Simulator.app: { $e }
# `open` is the command that opens an app.
simulator-open-failed = open failed
simulator-link-error = Simulator: { $e }
simulator-no-xcode = The iOS Simulator comes with Xcode, which isn't set up here. Install Xcode from the App Store and open it once to finish setting it up, then come back here.
simulator-list-failed = Couldn't list simulators. { $e }
simulator-simctl-not-run = Couldn't run simctl (is Xcode installed?): { $e }
simulator-simctl-failed = simctl { $command } failed
simulator-simctl-unexpected = Unexpected simctl output: { $e }
simulator-program-not-run = Couldn't run { $program }: { $e }
simulator-no-frame = The simulator didn't return a frame
simulator-frame-undecoded = Couldn't decode the simulator frame: { $e }
simulator-axe-failed = AXe failed: { $e }
simulator-axe-command-failed = AXe { $command }: { $e }
# What follows "AXe tap: " when AXe gave no reason.
simulator-axe-no-reason = failed

## An agent's test run

simulator-tests = Tests · { $label }
simulator-test-running = Running { $test }
simulator-testing = Testing…
simulator-tests-passed = All tests passed
simulator-run-failed = The run failed
simulator-tests-hide = Hide the test run
# Beside a test that was still running when the run ended.
simulator-test-unfinished = Didn't finish

## Adding a device

simulator-add = Add device…
simulator-manage = Manage devices…
simulator-more-runtimes = Get more runtimes…
simulator-none = No simulators yet
simulator-none-note = Add an iPhone, an iPad or any device Xcode has a runtime for.
simulator-add-title = Add a simulator
simulator-add-note = Pick a device and the OS it runs. Trek creates it, boots it and shows it here.
# Above the choice of OS version ("iOS 27.0").
simulator-runs = Runs
simulator-device = Device
simulator-name = Device name
simulator-name-missing = Give the device a name.
simulator-creating = Creating…
simulator-created = Created { $name }
simulator-create-failed = Couldn't create the device: { $e }
simulator-create-unsaid = simctl didn't say which device it made.
simulator-catalog-reading = Reading Xcode's simulators…
simulator-catalog-failed = Couldn't read Xcode's simulators: { $e }
simulator-runtimes-looking = Looking for new runtimes…
# $platform is iOS, watchOS, tvOS or visionOS.
simulator-runtime-none = No { $platform } runtime installed
simulator-runtime-note = { $family } simulators run on the { $platform } simulator runtime, which Xcode downloads and installs: several gigabytes, so it can take a while. Its progress shows in Trek's terminal, and this list picks it up once it's in.
simulator-runtime-download = Download { $platform }
simulator-runtime-downloading = Downloading in the terminal. This list looks again every few seconds.
simulator-runtime-started = Downloading { $platform } in the terminal: Trek says when it's in
simulator-runtime-in = The { $platform } runtime is in: add a device from the device menu

## Managing the devices

simulator-manage-title = Simulators
simulator-manage-note = Every simulator Xcode has, including ones made outside Trek. Changes here act on the simulator itself, as Xcode's Devices window does.
simulator-list-none = No simulators yet.
simulator-duplicate = Duplicate
simulator-duplicate-booted = Duplicate (shuts it down while it's copied)
simulator-erase-more = Erase…
simulator-erase = Erase
simulator-erase-ask = Erase “{ $name }”? Its apps, data and settings are wiped, as on a new device.
simulator-erase-ask-booted = Erase “{ $name }”? Its apps, data and settings are wiped, as on a new device. It shuts down for it and starts again after.
simulator-delete-ask = Delete “{ $name }”? The simulator and everything on it go. This can't be undone.
simulator-delete-refused = Shut it down to delete it: it's the one on show
simulator-duplicated = Made { $name }
simulator-erased = Erased { $name }
simulator-deleted = Deleted { $name }
simulator-rename-failed = Couldn't rename it: { $e }
simulator-erase-failed = Couldn't erase it: { $e }
simulator-duplicate-failed = Couldn't duplicate it: { $e }
simulator-delete-failed = Couldn't delete it: { $e }
simulator-unavailable-delete = { $count ->
    [0] No unavailable devices
    [one] Delete 1 unavailable device
   *[other] Delete { $count } unavailable devices
}
simulator-unavailable-tip = Devices whose runtime is no longer installed
simulator-unavailable-deleted = { $count ->
    [one] Deleted { $count } unavailable device
   *[other] Deleted { $count } unavailable devices
}
simulator-unavailable-failed = Couldn't delete the unavailable devices: { $e }
