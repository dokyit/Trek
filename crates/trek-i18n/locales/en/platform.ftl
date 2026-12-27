## The file manager

platform-file-manager = { -os.kind ->
    [mac] Finder
    [windows] File Explorer
   *[other] File Manager
}
platform-show-in-file-manager = { -os.kind ->
    [mac] Show in Finder
    [windows] Show in File Explorer
   *[other] Show in File Manager
}
platform-show-folder-in-file-manager = { -os.kind ->
    [mac] Show folder in Finder
    [windows] Show folder in File Explorer
   *[other] Show folder in File Manager
}
platform-reveal-in-file-manager = { -os.kind ->
    [mac] Reveal in Finder
    [windows] Reveal in File Explorer
   *[other] Reveal in File Manager
}
platform-trash = { -os.kind ->
    [mac] Trash
    [windows] Recycle Bin
   *[other] Trash can
}
platform-open-in-viewer = { -os.kind ->
    [mac] Open in Preview
    [windows] Open in default app
   *[other] Open in default app
}

## The app itself

platform-quit = { -os.kind ->
    [mac] Quit Trek
    [windows] Exit Trek
   *[other] Quit Trek
}
platform-badge = { -os.kind ->
    [mac] Dock badge
    [windows] Taskbar badge
   *[other] Launcher badge
}
platform-badge-note = { -os.kind ->
    [mac] Count of threads waiting on you, on Trek's Dock icon.
    [windows] Count of threads waiting on you, on Trek's taskbar button.
   *[other] Count of threads waiting on you, on Trek's launcher icon where the desktop shows one (Ubuntu's dock, KDE's task manager).
}
platform-app-icon-note = { -os.kind ->
    [mac] Shown in the Dock while Trek runs. Finder and the Dock keep Night when Trek is closed.
    [windows] Shown on the taskbar and in Alt+Tab while Trek runs. Trek's file and its shortcuts keep Night.
   *[other] Shown in the task switcher and the window list while Trek runs. The launcher keeps Night.
}
platform-tray = { -os.kind ->
    [mac] Menu bar icon
    [windows] System tray icon
   *[other] Tray icon
}
platform-banners-off = { -os.kind ->
    [mac] macOS has Trek's banners turned off, so none show; sounds still play. Turn them on in System Settings › Notifications.
    [windows] Windows has Trek's notifications turned off, so no banners show; sounds still play. Turn them on in Settings › System › Notifications.
   *[other] Your desktop has Trek's notifications turned off or no notification service runs, so no banners show; sounds still play. Turn them on in your desktop's notification settings.
}

## Appearance

platform-match-theme = { -os.kind ->
    [mac] Match macOS
    [windows] Match Windows
   *[other] Match system
}
platform-glass-note = { -os.kind ->
    [mac] Your desktop shows through the window, blurred, under translucent panels. Off while macOS reduces transparency.
    [windows] Your desktop and the windows behind show through the sidebars and title bar: blurred, and at Clear as they are. From the middle of Frost up, text reads over anything behind. Needs Windows 11 22H2 or later, and is off while Transparency effects are off or a contrast theme is on.
   *[other] Your desktop shows through the window, under translucent panels, where the desktop composites windows (KDE blurs it too). Leave it off on a desktop without a compositor, where what shows through is black.
}

## Keys and permissions

platform-api-keys-note = { -os.kind ->
    [mac] Kept in your Mac's Keychain. Keys from your shell are used too.
    [windows] Kept in Windows Credential Manager. Keys from your shell are used too.
   *[other] Kept in your desktop's keyring (GNOME Keyring or KWallet). Keys from your shell are used too.
}

## Tools

platform-package-manager = { -os.kind ->
    [mac] Homebrew
    [windows] WinGet
   *[other] your package manager
}
-local-servers = { -os.kind ->
    [mac] Ollama, LM Studio, and llama.cpp or MLX
    [windows] Ollama, LM Studio, and llama.cpp
   *[other] Ollama, LM Studio and llama.cpp
}
platform-browser-unavailable = { -os.kind ->
    [mac] The embedded browser isn't available on this system.
    [windows] The embedded browser needs Microsoft Edge WebView2, which couldn't be started on this PC.
   *[other] The embedded browser needs WebKitGTK and an X11 display (Xwayland in a Wayland session), which Trek couldn't start here.
}
platform-video-watcher-note = { -os.kind ->
    [mac] Agents can watch a video file or link: they get its frames and a transcript of its audio, and you get a player with the frames they saw. YouTube and X links use yt-dlp; Trek downloads ffmpeg and yt-dlp the first time they are needed if they are not installed. Transcripts use whisper when it's installed, else the Mac's speech recognition. Applies to new sessions.
    [windows] Agents can watch a video file or link: they get its frames and a transcript of its audio, and you get a player with the frames they saw. YouTube and X links use yt-dlp; Trek downloads ffmpeg and yt-dlp the first time they are needed if they are not installed. Transcripts use whisper when it's installed, else Trek's own speech model, which the composer's mic offers to download. Applies to new sessions.
   *[other] Agents can watch a video file or link: they get its frames and a transcript of its audio, and you get a player with the frames they saw. YouTube and X links use yt-dlp; Trek downloads ffmpeg and yt-dlp the first time they are needed if they are not installed. Transcripts use whisper if it is installed, else Trek's own speech model, which the composer's mic offers to download. Applies to new sessions.
}
platform-screen-recording = Screen Recording
platform-screen-recording-note = macOS asks once; snapshots of other apps need it.
platform-computer-use-note = { -os.kind ->
    [windows] Windows asks for no permission: once computer use is on, agents can see the screen, read apps' controls, click and type. They can't reach apps running as administrator.
   *[other] Linux asks for no permission: once computer use is on, agents can see the screen, read apps' controls, click and type. It works on X11 sessions.
}

## Snapshots

platform-window-shadow-note = Keep macOS's drop shadow around window snapshots.
platform-snipping-tool-note = Snipping Tool decides whether a snapshot takes a window, an area or the screen, and Trek saves it as a PNG. Windows asks for no permission to capture the screen.

platform-firewall-note = { -os.kind ->
    [windows] The first time this is on, Windows Firewall asks whether Trek may communicate on private networks. Allow it, or your iPhone can't reach this PC.
   *[other] If a firewall runs on this computer (ufw, firewalld), let it accept Trek's port on your private network, or your iPhone can't reach this computer.
}
