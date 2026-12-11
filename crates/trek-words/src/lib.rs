//! The platform's own names for the things Trek mentions: the file manager, the taskbar or Dock,
//! the credential store, "this Mac", "this PC" or "this computer". Every visible string that names
//! one of them reads from here, so a Windows window never says Finder, a Mac never says File
//! Explorer, and Linux says neither.
//!
//! Fields are named for what they mean, not for the macOS word. A sentence that needs more than
//! a word swapped is held whole. The macOS table is today's wording, character for character.

/// One platform's wording. `words()` is the running platform's; `for_platform` is for tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words {
    /// The operating system, as a sentence names it: "macOS", "Windows".
    pub os_name: &'static str,

    /// The file manager: "Finder", "File Explorer".
    pub file_manager: &'static str,
    pub show_in_file_manager: &'static str,
    pub show_folder_in_file_manager: &'static str,
    pub reveal_in_file_manager: &'static str,

    /// The label of the theme that follows the system's: "Match macOS", "Match Windows".
    pub match_system_theme: &'static str,

    /// The system's own package manager, one of the places an agent CLI may have come from.
    pub package_manager: &'static str,

    /// The app icon on the Dock or taskbar: the row on Notifications, and what the icon picker says.
    pub badge_label: &'static str,
    pub badge_note: &'static str,
    pub app_icon_note: &'static str,
    /// The icon in the menu bar or system tray.
    pub tray_label: &'static str,

    /// The Liquid glass row on Appearance, when the background art isn't covering the window.
    pub glass_note: &'static str,

    /// Where Trek keeps API keys and locked values, as the end of "kept in ...": "your Keychain".
    pub your_credential_store: &'static str,
    /// The API Keys page's blurb: says where the keys live.
    pub api_keys_blurb: &'static str,
    /// What the system checks before a purchase is approved, as "Approve with ...": "Touch ID".
    pub presence_check: &'static str,

    /// The computer Trek runs on: "this Mac", "this PC", and the same with "the" and bare.
    pub this_computer: &'static str,
    pub the_computer: &'static str,
    pub computer: &'static str,
    /// "This Mac's fingerprint", for the start of a line.
    pub computer_fingerprint: &'static str,

    /// General › System: the row that holds off idle sleep.
    pub keep_awake_label: &'static str,
    /// General › System, where closing the window would end Trek (no Dock keeps it up): the row
    /// that keeps it running in the tray instead, as (label, note). `None` where it stays anyway.
    pub stay_in_tray: Option<(&'static str, &'static str)>,

    /// Settings › Phone, before the phone server is on: what the system will ask the first time it
    /// listens. `None` where it asks nothing Trek needs to explain.
    pub firewall_note: Option<&'static str>,

    /// Snapshots, where Trek runs the system's own capture tool (`screencapture`): the drop shadow
    /// around a window capture, and the permission to capture the screen as (label, note). `None`
    /// where Snipping Tool does the capturing, which has neither.
    pub window_shadow_note: Option<&'static str>,
    pub screen_recording: Option<(&'static str, &'static str)>,
    /// Settings › Snapshots, where Snipping Tool decides what is captured: the one sentence that
    /// stands in for the mode, Hide Trek, shadow, sound and format rows. `None` where Trek asks
    /// for them.
    pub snipping_tool_note: Option<&'static str>,

    /// Settings › Tools › Computer use, where the system asks for no permission: the one sentence
    /// that stands in for the Accessibility and Screen Recording rows. `None` where it asks.
    pub computer_use_note: Option<&'static str>,

    /// The place a removed file goes to be got back from, as it ends "to the ...": "Trash".
    pub trash: &'static str,

    /// The preview's button for a file's own app: Preview on a Mac (which also opens PDFs and
    /// photos), whatever the system opens that kind of file with on Windows.
    pub open_in_viewer: &'static str,

    /// The system's own dictation, for where Trek's can't work (a Windows PC whose processor
    /// can't run Trek's): a dimmed mic's tip, and the end of the sentence that says why. `None`
    /// where Trek's always can (a Mac build that can't ask hides the mic instead).
    pub dictate_fallback: Option<&'static str>,

    /// The Browser tool when the system's web view can't be made (WebView2 on Windows).
    pub browser_unavailable: &'static str,

    /// The command that ends the app, as the platform's own apps name it (the command palette's).
    pub quit_app: &'static str,

    /// The release a platform downloads, as "the ... build" names it: "Mac", "Windows".
    pub build_name: &'static str,

    /// Settings › Tools › Video watcher: what it does, and what its transcripts take. Without
    /// whisper, a Mac transcribes with its own speech recognition, and Windows with Trek's own
    /// speech model, once dictation has downloaded it; Linux has neither, so it says a transcript
    /// needs whisper.
    pub video_watcher_note: &'static str,

    /// The local model servers Trek finds, as a list in a sentence. MLX runs on Apple silicon
    /// alone: Windows names the others.
    pub local_servers: &'static str,

    /// Settings › Notifications, when the system has Trek's banners turned off: where they're
    /// turned back on.
    pub banners_off_note: &'static str,
}

const MACOS: Words = Words {
    os_name: "macOS",

    file_manager: "Finder",
    show_in_file_manager: "Show in Finder",
    show_folder_in_file_manager: "Show folder in Finder",
    reveal_in_file_manager: "Reveal in Finder",

    match_system_theme: "Match macOS",

    package_manager: "Homebrew",

    badge_label: "Dock badge",
    badge_note: "Count of threads waiting on you, on Trek's Dock icon.",
    app_icon_note: "Shown in the Dock while Trek runs. Finder and the Dock keep Night when Trek is closed.",
    tray_label: "Menu bar icon",

    glass_note: "Your desktop shows through the window, blurred, under translucent panels. Off while macOS reduces transparency.",

    your_credential_store: "your Keychain",
    api_keys_blurb: "Pay-as-you-go models outside your subscriptions. Keys live in the macOS Keychain; keys exported in your shell are used automatically.",
    presence_check: "Touch ID",

    this_computer: "this Mac",
    the_computer: "the Mac",
    computer: "Mac",
    computer_fingerprint: "This Mac's fingerprint",

    keep_awake_label: "Keep the Mac awake while agents work",
    stay_in_tray: None,

    firewall_note: None,

    window_shadow_note: Some("Keep macOS's drop shadow around window snapshots."),
    screen_recording: Some((
        "Screen Recording",
        "macOS asks once; snapshots of other apps need it.",
    )),
    snipping_tool_note: None,

    computer_use_note: None,

    trash: "Trash",

    open_in_viewer: "Open in Preview",

    dictate_fallback: None,

    browser_unavailable: "The embedded browser isn't available on this system.",

    quit_app: "Quit Trek",

    build_name: "Mac",

    video_watcher_note: "Agents can watch a video file or link: they get its frames and a transcript of its audio, and you get a player with the frames they saw. YouTube and X links use yt-dlp; Trek downloads ffmpeg and yt-dlp the first time they are needed if they are not installed. Transcripts use whisper when it's installed, else the Mac's speech recognition. Applies to new sessions.",

    local_servers: "Ollama, LM Studio, and llama.cpp or MLX",

    banners_off_note: "macOS has Trek's banners turned off, so none show; sounds still play. Turn them on in System Settings › Notifications.",
};

const WINDOWS: Words = Words {
    os_name: "Windows",

    file_manager: "File Explorer",
    show_in_file_manager: "Show in File Explorer",
    show_folder_in_file_manager: "Show folder in File Explorer",
    reveal_in_file_manager: "Reveal in File Explorer",

    match_system_theme: "Match Windows",

    package_manager: "WinGet",

    badge_label: "Taskbar badge",
    badge_note: "Count of threads waiting on you, on Trek's taskbar button.",
    // Windows lets an app change its windows' icons while it runs, but not the exe's own: that
    // stays Night until an installer makes a shortcut with another.
    app_icon_note: "Shown on the taskbar and in Alt+Tab while Trek runs. Trek's file and its shortcuts keep Night.",
    tray_label: "System tray icon",

    glass_note: "Your desktop and the windows behind show through the sidebars and title bar: blurred, and at Clear as they are. From the middle of Frost up, text reads over anything behind. Needs Windows 11 22H2 or later, and is off while Transparency effects are off or a contrast theme is on.",

    your_credential_store: "Windows Credential Manager",
    api_keys_blurb: "Pay-as-you-go models outside your subscriptions. Keys live in Windows Credential Manager; keys exported in your shell are used automatically.",
    presence_check: "Windows Hello",

    this_computer: "this PC",
    the_computer: "the PC",
    computer: "PC",
    computer_fingerprint: "This PC's fingerprint",

    keep_awake_label: "Keep the PC awake while agents work",
    stay_in_tray: Some((
        "Keep Trek in the tray when its window closes",
        "Agents keep working and banners still come. The tray icon, or opening Trek, brings the window back. Off, closing quits once nothing is at work.",
    )),

    firewall_note: Some(
        "The first time this is on, Windows Firewall asks whether Trek may communicate on private networks. Allow it, or your iPhone can't reach this PC.",
    ),

    window_shadow_note: None,
    screen_recording: None,
    snipping_tool_note: Some(
        "Snipping Tool decides whether a snapshot takes a window, an area or the screen, and Trek saves it as a PNG. Windows asks for no permission to capture the screen.",
    ),

    computer_use_note: Some(
        "Windows asks for no permission: once computer use is on, agents can see the screen, read apps' controls, click and type. They can't reach apps running as administrator.",
    ),

    trash: "Recycle Bin",

    open_in_viewer: "Open in default app",

    dictate_fallback: Some("Press Win+H to dictate"),

    browser_unavailable: "The embedded browser needs Microsoft Edge WebView2, which couldn't be started on this PC.",

    quit_app: "Exit Trek",

    build_name: "Windows",

    video_watcher_note: "Agents can watch a video file or link: they get its frames and a transcript of its audio, and you get a player with the frames they saw. YouTube and X links use yt-dlp; Trek downloads ffmpeg and yt-dlp the first time they are needed if they are not installed. Transcripts use whisper when it's installed, else Trek's own speech model, which the composer's mic downloads the first time it's clicked. Applies to new sessions.",

    local_servers: "Ollama, LM Studio, and llama.cpp",

    banners_off_note: "Windows has Trek's notifications turned off, so no banners show; sounds still play. Turn them on in Settings › System › Notifications.",
};

// Linux: the desktop varies (GNOME, KDE, Xfce...), so the words are the ones every desktop
// shares: the file manager, the keyring, the tray. No Dock badge, no Preview, no Win+H.
const LINUX: Words = Words {
    os_name: "Linux",

    file_manager: "File Manager",
    show_in_file_manager: "Show in File Manager",
    show_folder_in_file_manager: "Show folder in File Manager",
    reveal_in_file_manager: "Reveal in File Manager",

    match_system_theme: "Match system",

    package_manager: "your package manager",

    badge_label: "Launcher badge",
    badge_note: "Count of threads waiting on you, on Trek's launcher icon where the desktop shows one (Ubuntu's dock, KDE's task manager).",
    app_icon_note: "Shown in the task switcher and the window list while Trek runs. The launcher keeps Night.",
    tray_label: "Tray icon",

    glass_note: "Your desktop shows through the window, under translucent panels, where the desktop composites windows (KDE blurs it too). Leave it off on a desktop without a compositor, where what shows through is black.",

    your_credential_store: "your keyring",
    api_keys_blurb: "Pay-as-you-go models outside your subscriptions. Keys live in your desktop's keyring (GNOME Keyring or KWallet, through the Secret Service); keys exported in your shell are used automatically.",
    presence_check: "your password",

    this_computer: "this computer",
    the_computer: "the computer",
    computer: "Computer",
    computer_fingerprint: "This computer's fingerprint",

    keep_awake_label: "Keep the computer awake while agents work",
    stay_in_tray: Some((
        "Keep Trek in the tray when its window closes",
        "Agents keep working and banners still come. The tray icon, or opening Trek, brings the window back. Off, or with no tray on the desktop, closing quits once nothing is at work.",
    )),

    firewall_note: Some(
        "If a firewall runs on this computer (ufw, firewalld), let it accept Trek's port on your private network, or your iPhone can't reach this computer.",
    ),

    window_shadow_note: None,
    screen_recording: None,
    snipping_tool_note: None,

    computer_use_note: Some(
        "Linux asks for no permission: once computer use is on, agents can see the screen, read apps' controls, click and type. It works on X11 sessions.",
    ),

    trash: "Trash can",

    open_in_viewer: "Open in default app",

    dictate_fallback: None,

    browser_unavailable: "The embedded browser needs WebKitGTK and an X11 display (Xwayland in a Wayland session), which Trek couldn't start here.",

    quit_app: "Quit Trek",

    build_name: "Linux",

    video_watcher_note: "Agents can watch a video file or link: they get its frames and a transcript of its audio, and you get a player with the frames they saw. YouTube and X links use yt-dlp; Trek downloads ffmpeg and yt-dlp the first time they are needed if they are not installed. Transcripts need whisper installed (pipx install openai-whisper): without it agents get the frames alone. Applies to new sessions.",

    local_servers: "Ollama, LM Studio and llama.cpp",

    banners_off_note: "Your desktop has Trek's notifications turned off or no notification service runs, so no banners show; sounds still play. Turn them on in your desktop's notification settings.",
};

/// The platforms whose words differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    /// The platform this was built for.
    pub const fn here() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else {
            Os::Mac
        }
    }
}

/// The wording for a platform: Windows, or macOS.
pub const fn for_platform(windows: bool) -> Words {
    if windows { WINDOWS } else { MACOS }
}

/// The wording for `os`.
pub const fn for_os(os: Os) -> Words {
    match os {
        Os::Mac => MACOS,
        Os::Windows => WINDOWS,
        Os::Linux => LINUX,
    }
}

static MAC: Words = for_os(Os::Mac);
static WIN: Words = for_os(Os::Windows);
static LIN: Words = for_os(Os::Linux);

/// The platform whose wording `words()` gives: this one, or the one a test pretends to be on.
pub fn os() -> Os {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(os) = PRETEND.with(std::cell::Cell::get) {
        return os;
    }
    Os::here()
}

/// The wording of the platform running.
pub fn words() -> &'static Words {
    match os() {
        Os::Mac => &MAC,
        Os::Windows => &WIN,
        Os::Linux => &LIN,
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// The platform a test is pretending to be on, so one run sees every table (each GPUI test
    /// runs on its own thread).
    static PRETEND: std::cell::Cell<Option<Os>> = const { std::cell::Cell::new(None) };
}

/// Whether the platform whose words `words()` gives is Windows: for what a Mac has and Windows
/// hasn't (the iOS Simulator), which the table can't hold as a word.
pub fn is_windows() -> bool {
    os() == Os::Windows
}

/// Whether it's Linux: for what neither Apple's tools nor Windows' reach there (the iPhone tool,
/// computer use).
pub fn is_linux() -> bool {
    os() == Os::Linux
}

/// Whether it's a Mac: for what only Apple's tools do (the iOS Simulator, Xcode).
pub fn is_mac() -> bool {
    os() == Os::Mac
}

/// Until the guard drops, `words()` answers for Windows (`true`) or the Mac (`false`).
#[cfg(any(test, feature = "test-support"))]
pub fn pretend(windows: bool) -> impl Drop {
    pretend_os(if windows { Os::Windows } else { Os::Mac })
}

/// Until the guard drops, `words()` answers for `os`.
#[cfg(any(test, feature = "test-support"))]
pub fn pretend_os(os: Os) -> impl Drop {
    struct Restore(Option<Os>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRETEND.with(|p| p.set(self.0));
        }
    }
    Restore(PRETEND.with(|p| p.replace(Some(os))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every field of a table, so a check covers a field added later without being told about it.
    fn strings(w: &Words) -> Vec<(&'static str, &'static str)> {
        let Words {
            os_name,
            file_manager,
            show_in_file_manager,
            show_folder_in_file_manager,
            reveal_in_file_manager,
            match_system_theme,
            package_manager,
            badge_label,
            badge_note,
            app_icon_note,
            tray_label,
            glass_note,
            your_credential_store,
            api_keys_blurb,
            presence_check,
            this_computer,
            the_computer,
            computer,
            computer_fingerprint,
            keep_awake_label,
            stay_in_tray,
            firewall_note,
            window_shadow_note,
            screen_recording,
            snipping_tool_note,
            computer_use_note,
            trash,
            open_in_viewer,
            dictate_fallback,
            browser_unavailable,
            quit_app,
            build_name,
            video_watcher_note,
            local_servers,
            banners_off_note,
        } = *w;
        // Said by one platform only: the other's blank is not a blank wording.
        let nothing = "(says nothing)";
        vec![
            ("os_name", os_name),
            ("file_manager", file_manager),
            ("show_in_file_manager", show_in_file_manager),
            ("show_folder_in_file_manager", show_folder_in_file_manager),
            ("reveal_in_file_manager", reveal_in_file_manager),
            ("match_system_theme", match_system_theme),
            ("package_manager", package_manager),
            ("badge_label", badge_label),
            ("badge_note", badge_note),
            ("app_icon_note", app_icon_note),
            ("tray_label", tray_label),
            ("glass_note", glass_note),
            ("your_credential_store", your_credential_store),
            ("api_keys_blurb", api_keys_blurb),
            ("presence_check", presence_check),
            ("this_computer", this_computer),
            ("the_computer", the_computer),
            ("computer", computer),
            ("computer_fingerprint", computer_fingerprint),
            ("keep_awake_label", keep_awake_label),
            (
                "stay_in_tray_label",
                stay_in_tray.map_or(nothing, |(label, _)| label),
            ),
            (
                "stay_in_tray_note",
                stay_in_tray.map_or(nothing, |(_, note)| note),
            ),
            ("firewall_note", firewall_note.unwrap_or(nothing)),
            ("window_shadow_note", window_shadow_note.unwrap_or(nothing)),
            (
                "screen_recording_label",
                screen_recording.map_or(nothing, |(label, _)| label),
            ),
            (
                "screen_recording_note",
                screen_recording.map_or(nothing, |(_, note)| note),
            ),
            ("snipping_tool_note", snipping_tool_note.unwrap_or(nothing)),
            ("computer_use_note", computer_use_note.unwrap_or(nothing)),
            ("trash", trash),
            ("open_in_viewer", open_in_viewer),
            ("dictate_fallback", dictate_fallback.unwrap_or(nothing)),
            ("browser_unavailable", browser_unavailable),
            ("quit_app", quit_app),
            ("build_name", build_name),
            ("video_watcher_note", video_watcher_note),
            ("local_servers", local_servers),
            ("banners_off_note", banners_off_note),
        ]
    }

    #[test]
    fn the_windows_table_names_nothing_from_the_mac() {
        for (field, text) in strings(&for_platform(true)) {
            for word in [
                "Finder",
                "Dock",
                "Keychain",
                "macOS",
                "Mac",
                "Spotlight",
                "menu bar",
                "Menu bar",
                "Homebrew",
                "Trash",
            ] {
                assert!(
                    !text.contains(word),
                    "Windows `{field}` still says {word}: {text}"
                );
            }
        }
    }

    #[test]
    fn the_macos_table_names_nothing_from_windows() {
        for (field, text) in strings(&for_platform(false)) {
            for word in [
                "File Explorer",
                "Taskbar",
                "taskbar",
                "Credential Manager",
                "Windows",
                "WinGet",
                "PC",
                "tray",
                "Recycle Bin",
                "Snipping Tool",
            ] {
                assert!(!text.contains(word), "macOS `{field}` says {word}: {text}");
            }
        }
    }

    #[test]
    fn no_field_is_left_blank_or_shared_where_the_platforms_differ() {
        let (mac, win) = (strings(&for_platform(false)), strings(&for_platform(true)));
        for ((field, m), (_, w)) in mac.into_iter().zip(win) {
            assert!(!m.is_empty() && !w.is_empty(), "`{field}` is blank");
            assert_ne!(
                m, w,
                "`{field}` reads the same on both: it needn't be in the table"
            );
        }
    }

    #[test]
    fn macos_reads_as_it_always_has() {
        let w = for_platform(false);
        assert_eq!(w.show_in_file_manager, "Show in Finder");
        assert_eq!(w.show_folder_in_file_manager, "Show folder in Finder");
        assert_eq!(w.reveal_in_file_manager, "Reveal in Finder");
        assert_eq!(w.match_system_theme, "Match macOS");
        assert_eq!(w.badge_label, "Dock badge");
        assert_eq!(
            w.badge_note,
            "Count of threads waiting on you, on Trek's Dock icon."
        );
        assert_eq!(w.tray_label, "Menu bar icon");
        assert_eq!(
            w.app_icon_note,
            "Shown in the Dock while Trek runs. Finder and the Dock keep Night when Trek is closed."
        );
        assert_eq!(w.your_credential_store, "your Keychain");
        assert_eq!(
            format!("Approve with {}", w.presence_check),
            "Approve with Touch ID"
        );
        assert_eq!(w.this_computer, "this Mac");
        assert_eq!(w.the_computer, "the Mac");
        assert_eq!(w.keep_awake_label, "Keep the Mac awake while agents work");
        assert_eq!(
            w.firewall_note, None,
            "the Mac's Phone page says nothing of a firewall"
        );
        assert_eq!(w.open_in_viewer, "Open in Preview");
        assert_eq!(
            w.dictate_fallback, None,
            "a Mac build that can't dictate hides the mic"
        );
        assert_eq!(
            w.browser_unavailable,
            "The embedded browser isn't available on this system."
        );
        assert_eq!(w.quit_app, "Quit Trek");
        assert_eq!(format!("the {} build", w.build_name), "the Mac build");
        assert_eq!(
            w.window_shadow_note,
            Some("Keep macOS's drop shadow around window snapshots.")
        );
        assert_eq!(
            w.screen_recording,
            Some((
                "Screen Recording",
                "macOS asks once; snapshots of other apps need it."
            ))
        );
        assert_eq!(
            w.snipping_tool_note, None,
            "the Mac's Snapshots page has every row"
        );
        assert_eq!(
            w.computer_use_note, None,
            "the Mac's Tools page has the two permissions"
        );
        assert_eq!(format!("Move to the {}", w.trash), "Move to the Trash");
        assert_eq!(
            w.api_keys_blurb,
            "Pay-as-you-go models outside your subscriptions. Keys live in the macOS Keychain; keys exported in your shell are used automatically."
        );
        assert_eq!(
            format!("Saved in {}", w.your_credential_store),
            "Saved in your Keychain"
        );
        assert_eq!(
            format!("Runs on {}, nothing is billed", w.this_computer),
            "Runs on this Mac, nothing is billed"
        );
    }

    #[test]
    fn windows_names_its_own_things() {
        let w = for_platform(true);
        assert_eq!(w.show_in_file_manager, "Show in File Explorer");
        assert_eq!(w.match_system_theme, "Match Windows");
        assert_eq!(w.badge_label, "Taskbar badge");
        assert_eq!(w.tray_label, "System tray icon");
        assert!(
            w.firewall_note
                .is_some_and(|n| n.contains("Windows Firewall") && n.contains("private networks"))
        );
        assert_eq!(
            w.open_in_viewer, "Open in default app",
            "Windows has no Preview, or Quick Look"
        );
        assert_eq!(w.dictate_fallback, Some("Press Win+H to dictate"));
        assert_eq!(w.quit_app, "Exit Trek", "Windows apps exit; a Mac's quit");
        assert_eq!(format!("the {} build", w.build_name), "the Windows build");
        assert_eq!(
            w.window_shadow_note, None,
            "Snipping Tool has no shadow to keep"
        );
        assert_eq!(
            w.screen_recording, None,
            "Windows has no permission to capture the screen"
        );
        assert!(
            w.snipping_tool_note
                .is_some_and(|n| n.contains("Snipping Tool decides") && n.contains("PNG"))
        );
        assert!(
            w.computer_use_note
                .is_some_and(|n| n.contains("asks for no permission"))
        );
        assert_eq!(
            format!("Move to the {}", w.trash),
            "Move to the Recycle Bin"
        );
        assert_eq!(
            format!("Saved in {}", w.your_credential_store),
            "Saved in Windows Credential Manager"
        );
        assert_eq!(
            format!("Runs on {}, nothing is billed", w.this_computer),
            "Runs on this PC, nothing is billed"
        );
    }

    #[test]
    fn this_platform_gets_its_own_table() {
        assert_eq!(*words(), for_os(Os::here()));
        assert_eq!(is_windows(), cfg!(windows));
        assert_eq!(is_linux(), cfg!(target_os = "linux"));
        assert_eq!(is_mac(), cfg!(target_os = "macos"));
    }

    #[test]
    fn a_test_can_pretend_to_be_any_platform() {
        for windows in [true, false] {
            let _guard = pretend(windows);
            assert_eq!(is_windows(), windows);
            assert_eq!(*words(), for_platform(windows));
        }
        for pretended in [Os::Mac, Os::Windows, Os::Linux] {
            let _guard = pretend_os(pretended);
            assert_eq!(os(), pretended);
            assert_eq!(*words(), for_os(pretended));
        }
    }

    #[test]
    fn the_linux_table_names_nothing_from_the_mac_or_windows() {
        for (field, text) in strings(&for_os(Os::Linux)) {
            for word in [
                "Finder",
                "Dock",
                "Keychain",
                "macOS",
                "Mac",
                "Spotlight",
                "menu bar",
                "Menu bar",
                "Homebrew",
                "File Explorer",
                "Taskbar",
                "taskbar",
                "Credential Manager",
                "Windows",
                "WinGet",
                "PC",
                "Recycle Bin",
                "Snipping Tool",
                "Win+H",
                "WebView2",
            ] {
                assert!(!text.contains(word), "Linux `{field}` says {word}: {text}");
            }
        }
    }

    #[test]
    fn linux_names_its_own_things() {
        let w = for_os(Os::Linux);
        assert_eq!(w.os_name, "Linux");
        assert_eq!(
            format!("Runs on {}", w.this_computer),
            "Runs on this computer"
        );
        assert_eq!(
            format!("Saved in {}", w.your_credential_store),
            "Saved in your keyring"
        );
        assert_eq!(format!("the {} build", w.build_name), "the Linux build");
        assert_eq!(w.dictate_fallback, None, "no system dictation to point at");
        assert!(w.stay_in_tray.is_some(), "no Dock keeps Trek up");
        assert!(w.browser_unavailable.contains("WebKitGTK"));
        assert_eq!(w.screen_recording, None);
        assert_eq!(w.snipping_tool_note, None);
        for (field, text) in strings(&w) {
            assert!(!text.is_empty(), "`{field}` is blank");
        }
    }

    /// The video watcher downloads its tools on every platform; what differs is who writes a
    /// transcript when whisper isn't installed, and each says its own.
    #[test]
    fn the_video_watcher_says_what_its_transcripts_take_on_each_platform() {
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            let note = for_os(os).video_watcher_note;
            assert!(
                note.contains("Trek downloads ffmpeg and yt-dlp the first time they are needed"),
                "{os:?}: {note}"
            );
            assert!(note.ends_with("Applies to new sessions."), "{os:?}: {note}");
        }
        assert!(
            for_os(Os::Mac)
                .video_watcher_note
                .contains("else the Mac's speech recognition")
        );
        assert!(
            for_os(Os::Windows)
                .video_watcher_note
                .contains("else Trek's own speech model")
        );
        let linux = for_os(Os::Linux).video_watcher_note;
        assert!(
            linux.contains("Transcripts need whisper installed")
                && linux.contains("without it agents get the frames alone"),
            "{linux}"
        );
        assert!(!linux.contains("package manager"), "{linux}");
    }

    /// What no visible string may spell out: each has a field in the table, so a hard-coded one is
    /// a Finder on a Windows window.
    const MAC_ONLY: [&str; 7] = [
        "Finder",
        "Dock badge",
        "menu bar icon",
        "Menu bar icon",
        "Keychain",
        "this Mac",
        "Match macOS",
    ];

    /// No wording of the Mac reaches the screen without passing the table: no line of the app's own
    /// code (outside comments, logs, tests and this file) spells one of `MAC_ONLY`. A line that
    /// names the thing on purpose (an app's own name, handed to `open -a`) says `words: ok` in a
    /// comment on it.
    #[test]
    fn no_visible_string_names_a_mac_thing_outside_the_table() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|n| n != "tests") {
                        walk(&path, out);
                    }
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "words.rs")
                {
                    out.push(path);
                }
            }
        }
        let mut files = vec![];
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../trek-app/src"),
            &mut files,
        );
        assert!(files.len() > 50, "found {} files", files.len());
        let mut found = vec![];
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("#[cfg(test)]")
                    && text
                        .lines()
                        .nth(n + 1)
                        .is_some_and(|next| next.trim_start().starts_with("mod "))
                {
                    break; // the test module closes the file
                }
                let code = match line.find("//") {
                    // A `//` inside a string (a URL) isn't a comment.
                    Some(at) if line[..at].matches('"').count() % 2 == 0 => &line[..at],
                    _ => line,
                };
                if line.contains("words: ok")
                    || code.contains("tracing::")
                    || code.trim().is_empty()
                {
                    continue;
                }
                if let Some(word) = MAC_ONLY.iter().find(|w| code.contains(**w)) {
                    found.push(format!(
                        "{}:{}: {word}: {}",
                        path.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                            .unwrap()
                            .display(),
                        n + 1,
                        line.trim()
                    ));
                }
            }
        }
        assert!(
            found.is_empty(),
            "Mac wording shown as it is (use crate::words()):\n{}",
            found.join("\n")
        );
    }
}
