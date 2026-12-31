//! App-wide behaviour driven by settings and workspace state: keeping the Mac awake while agents
//! run, the Dock badge and icon, the menu bar item, the UI font size, and the notification sound.

use crate::workspace::Workspace;
use gpui_kit::component::Theme;
use gpui_kit::*;
use trek_core::settings::{AppIcon, NotifyMode};

/// What has been applied to the system so far; the observer only acts on differences.
struct Applied {
    /// Holds off idle sleep while held: macOS's power assertion for the process, released when
    /// dropped (and by the system when Trek quits or dies).
    awake: Option<Task<Result<ActivityGuard>>>,
    /// Until when a command left running holds it, and what looks again then.
    awake_until: Option<(std::time::Instant, Task<()>)>,
    badge: usize,
    /// The window the badge is on, where it belongs to one (a taskbar button; the Dock tile is the app's).
    badge_window: Option<AnyWindowHandle>,
    /// A pending second try at the badge, when the first couldn't be made.
    badge_retry: Option<Task<()>>,
    menu_bar_icon: bool,
    ui_font_size: f32,
    /// The interface zoom every window was given, and the windows it was given to (one opened or
    /// busy since gets it at the next sync).
    zoom: f32,
    zoom_windows: Vec<AnyWindowHandle>,
    /// `None` until the first sync, so the chosen icon is put up at launch.
    app_icon: Option<AppIcon>,
    /// The windows the icon was last put on (Windows: it belongs to each window, so one opened
    /// later is given it too).
    icon_windows: Vec<AnyWindowHandle>,
    /// A pending second try at the icon, when a window couldn't take it yet.
    icon_retry: Option<Task<()>>,
    /// The language choice last followed (`None` until the first sync).
    language: Option<Option<String>>,
}

/// Watch the workspace and keep the system in step. The check is a few comparisons per notify,
/// so it runs on every workspace change rather than on a timer.
pub fn init(workspace: Entity<Workspace>, cx: &mut App) {
    let ws = workspace.read(cx);
    let mut applied = Applied {
        awake: None,
        awake_until: None,
        badge: 0,
        badge_window: None,
        badge_retry: None,
        menu_bar_icon: ws.settings.notifications.menu_bar_icon,
        ui_font_size: 0.,
        zoom: 1.0,
        zoom_windows: Vec::new(),
        app_icon: None,
        icon_windows: Vec::new(),
        icon_retry: None,
        language: None,
    };
    follow_reduce_motion(&workspace, cx);
    // The computers and phones connected hear of a sleep before the connection goes quiet.
    let sleeps = workspace.downgrade();
    cx.on_system_sleep(move |cx| {
        let _ = sleeps.update(cx, |ws, _| ws.system_sleeps());
    })
    .detach();
    let wakes = workspace.downgrade();
    cx.on_system_wake(move |cx| {
        let _ = wakes.update(cx, |ws, cx| ws.system_wakes(cx));
    })
    .detach();
    sync(&workspace, &mut applied, cx);
    cx.observe(&workspace, move |workspace, cx| {
        sync(&workspace, &mut applied, cx)
    })
    .detach();
}

/// The system's Reduce motion (macOS) or Animation effects off (Windows) is on, as last asked.
static SYSTEM_REDUCES_MOTION: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The system's Reduce motion (macOS: Accessibility › Display; Windows: Accessibility › Visual
/// effects › Animation effects, off) or Trek's own setting stills every animation:
/// `Workspace::motion` reads both, and gpui's and gpui-component's own (toasts coming and going,
/// dialogs sliding in) read the app's flag, which follows either. Nothing tells gpui when the
/// system's changes, so it's asked every couple of seconds; Trek's setting is followed in `sync`.
fn follow_reduce_motion(workspace: &Entity<Workspace>, cx: &mut App) {
    if cfg!(any(test, feature = "test-support")) {
        return;
    }
    SYSTEM_REDUCES_MOTION.store(reduce_motion(), std::sync::atomic::Ordering::Relaxed);
    let workspace = workspace.downgrade();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;
            SYSTEM_REDUCES_MOTION.store(reduce_motion(), std::sync::atomic::Ordering::Relaxed);
            let gone = cx.update(|cx| match workspace.upgrade() {
                Some(ws) => {
                    apply_reduce_motion(&ws, cx);
                    false
                }
                None => true,
            });
            if gone {
                break;
            }
        }
    })
    .detach();
}

/// The capture build's `motion on`: animations go whatever the system asks, as the render tests
/// turn them on (a CI runner's system has them off).
#[cfg(feature = "shots")]
pub static MOTION_FORCED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The app's reduce-motion flag: the system's preference or Trek's.
pub(crate) fn apply_reduce_motion(workspace: &Entity<Workspace>, cx: &mut App) {
    if cfg!(any(test, feature = "test-support")) {
        return;
    }
    let system = SYSTEM_REDUCES_MOTION.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(feature = "shots")]
    let system = system && !MOTION_FORCED.load(std::sync::atomic::Ordering::Relaxed);
    reduce_motion_as(system, workspace, cx);
}

/// Set the app's reduce-motion flag from what the system asks (`system`) and Trek's own setting:
/// either one stills every animation. Split from the read so that a test can say what the system
/// asked, as the clock is told in the motion tests.
pub fn reduce_motion_as(system: bool, workspace: &Entity<Workspace>, cx: &mut App) {
    // A motion scale of 0 (a "Still" theme) is the same ask: GPUI's and the components' own
    // fixed-time animations (a dropdown's, a dialog's) can't take a scale, but they do take this.
    let appearance = &workspace.read(cx).settings.appearance;
    let on = system || appearance.reduce_motion || crate::motion::stills(appearance.motion_scale);
    if crate::motion::reduced(cx) != on {
        cx.set_reduce_motion(on)
    }
}

/// The count on the app's icon (the Dock tile's, the taskbar button's overlay) as last put up, the
/// system having taken it: what the capture build's `badge` checks.
pub static SHOWN_BADGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn sync(workspace: &Entity<Workspace>, applied: &mut Applied, cx: &mut App) {
    apply_reduce_motion(workspace, cx);
    let ws = workspace.read(cx);
    // Settings' motion scale (a Trek theme sets it): how long Trek's springs take.
    let pace = ws.settings.appearance.motion_scale;
    if crate::motion::pace() != pace {
        crate::motion::set_pace(pace);
    }
    let keep_awake = ws.settings.general.prevent_sleep_while_running;
    let turn = keep_awake && ws.any_turn_running();
    // A build or a test run an agent left running holds it too, up to a limit.
    let until = (keep_awake && !turn)
        .then(|| ws.awake_for_commands())
        .flatten();
    // And a device it woke for, whatever that setting says (`remote::wake`).
    let awake = turn || until.is_some() || ws.stays_for_devices();
    let badge = if ws.settings.notifications.dock_badge {
        ws.needs_you_count()
    } else {
        0
    };
    let menu_bar_icon = ws.settings.notifications.menu_bar_icon;
    let ui_font_size = ws.settings.appearance.ui_font_size();
    let app_icon = ws.settings.appearance.app_icon;
    let main = ws.main_window;

    // Beside it, "Stay reachable while plugged in" (`power`): each lets go by itself.
    if ws.stays_reachable() != ws.staying.is_some() {
        workspace.update(cx, |ws, cx| ws.keep_reachable(false, cx));
    }
    if awake != applied.awake.is_some() {
        applied.awake = awake.then(|| cx.prevent_idle_sleep(&trek_i18n::t!("keep-awake-reason")));
        tracing::debug!("keep awake: {awake}");
    }
    // Nothing else may happen in Trek until then, so the limit is looked at again by itself.
    if until != applied.awake_until.as_ref().map(|(at, _)| *at) {
        applied.awake_until = until.map(|at| {
            let workspace = workspace.downgrade();
            let wait = at.saturating_duration_since(std::time::Instant::now());
            let task = cx.spawn(async move |cx| {
                cx.background_executor().timer(wait).await;
                let _ = workspace.update(cx, |_, cx| cx.notify());
            });
            (at, task)
        });
    }
    // A taskbar badge sits on a window's button, so a window opened after the count rose (or
    // reopened) needs it put up again; the Dock tile belongs to the app.
    let moved = cfg!(windows) && badge > 0 && main != applied.badge_window;
    if badge != applied.badge || moved {
        applied.badge_retry = None;
        // Not noted as applied until it was: the taskbar button may not exist yet (a window just
        // opened), or the window be busy. Ask again soon rather than wait for a change.
        if set_dock_badge(badge, main, cx) {
            applied.badge = badge;
            SHOWN_BADGE.store(badge, std::sync::atomic::Ordering::Relaxed);
            applied.badge_window = main;
        } else if main.is_some() {
            let workspace = workspace.downgrade();
            applied.badge_retry = Some(cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let _ = workspace.update(cx, |_, cx| cx.notify());
            }));
        }
    }
    if ui_font_size != applied.ui_font_size {
        applied.ui_font_size = ui_font_size;
        apply_ui_font_size(ui_font_size, cx);
    }
    // The interface's zoom, on every window (`zoom`); a window opened since opens at it already.
    let zoom = workspace.read(cx).settings.appearance.zoom();
    let all = cx.windows();
    if zoom != applied.zoom || all != applied.zoom_windows {
        applied.zoom = zoom;
        applied.zoom_windows = all;
        crate::zoom::apply(zoom, cx);
    }
    // The language Trek's words are in (Settings › General › Language): every window draws in it
    // from the next frame, and the menu bar is built again in it.
    // Asked only when the choice changes: the system's languages are read once per choice.
    let language = workspace.read(cx).settings.general.language.clone();
    if applied.language.as_ref() != Some(&language) {
        let changed = crate::i18n::apply(language.as_deref());
        applied.language = Some(language);
        if changed {
            workspace.update(cx, |ws, _| ws.name_agents_again());
            cx.set_menus(crate::menus());
            crate::tray::relabel(workspace, cx);
            cx.refresh_windows();
        }
    }
    // The user's shortcuts (Settings › Keyboard Shortcuts) in the keymap and the menus.
    if crate::keys::set_changes(&workspace.read(cx).settings.keys) {
        crate::keys::rebind(cx);
    }
    // The Dock tile is the app's, so the icon is put up once per choice; a Windows icon is each
    // window's, so a window that wasn't there when it was chosen needs it put on too.
    let windows = if cfg!(windows) {
        cx.windows()
    } else {
        Vec::new()
    };
    if applied.app_icon != Some(app_icon) || windows != applied.icon_windows {
        applied.app_icon = Some(app_icon);
        applied.icon_retry = None;
        // A window may be busy (it's the one being updated) or not made yet: ask again soon.
        if set_app_icon(app_icon, cx) {
            applied.icon_windows = windows;
        } else {
            applied.icon_windows.clear();
            let workspace = workspace.downgrade();
            applied.icon_retry = Some(cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let _ = workspace.update(cx, |_, cx| cx.notify());
            }));
        }
    }
    if menu_bar_icon != applied.menu_bar_icon {
        applied.menu_bar_icon = menu_bar_icon;
        crate::tray::set_enabled(workspace.clone(), menu_bar_icon, cx);
    }
}

/// The base UI size is the theme's rem: every `text_sm()`-style size scales with it.
pub fn apply_ui_font_size(size: f32, cx: &mut App) {
    if Theme::global(cx).font_size != px(size) {
        Theme::update(cx, |theme| theme.font_size = px(size));
    }
}

/// Show `count` on the Dock tile (cleared at 0). Must run on the main thread. Whether it was
/// shown; `main` is the main window, which only the taskbar's badge belongs to.
#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
fn set_dock_badge(count: usize, _main: Option<AnyWindowHandle>, _cx: &mut App) -> bool {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;
    let Some(mtm) = MainThreadMarker::new() else {
        return true;
    };
    let tile = NSApplication::sharedApplication(mtm).dockTile();
    let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
    tile.setBadgeLabel(label.as_deref());
    true
}

/// The taskbar button's overlay badge, on the main window's button. With no main window there is
/// no button; the count is put up when one opens.
#[cfg(all(windows, not(any(test, feature = "test-support"))))]
fn set_dock_badge(count: usize, main: Option<AnyWindowHandle>, cx: &mut App) -> bool {
    let Some(main) = main else { return count == 0 };
    let hwnd = main
        .update(cx, |_, window, _| crate::winsys::hwnd_of(window))
        .ok()
        .flatten();
    hwnd.is_some_and(|hwnd| crate::winsys::set_overlay_badge(hwnd, count))
}

#[cfg(all(
    not(target_os = "macos"),
    not(target_os = "linux"),
    not(windows),
    not(any(test, feature = "test-support"))
))]
fn set_dock_badge(_: usize, _: Option<AnyWindowHandle>, _: &mut App) -> bool {
    true
}

/// The desktop entry Trek's launcher icon is (the packages install `dev.trek.Trek.desktop`, whose
/// `StartupWMClass` is the windows' app id).
#[cfg(target_os = "linux")]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
pub const DESKTOP_ENTRY: &str = "dev.trek.Trek.desktop";

/// Linux: the count on Trek's launcher icon, through Unity's LauncherEntry signal on the session
/// bus, which Ubuntu's dock, KDE's task manager, Plank and Dash to Dock show (GNOME's own dash
/// shows none). Said, not asked: nothing answers, so it counts as shown once sent.
#[cfg(all(target_os = "linux", not(any(test, feature = "test-support"))))]
fn set_dock_badge(count: usize, _main: Option<AnyWindowHandle>, _cx: &mut App) -> bool {
    use gtk::gio;
    use gtk::glib::{self, ToVariant as _};
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return true;
    };
    let props = glib::VariantDict::new(None);
    props.insert_value("count", &(count as i64).to_variant());
    props.insert_value("count-visible", &(count > 0).to_variant());
    let body = glib::Variant::tuple_from_iter([
        format!("application://{DESKTOP_ENTRY}").to_variant(),
        props.end(),
    ]);
    if let Err(e) = bus.emit_signal(
        None,
        "/dev/trek/Trek",
        "com.canonical.Unity.LauncherEntry",
        "Update",
        Some(&body),
    ) {
        tracing::debug!("launcher badge: {e}");
    }
    true
}

/// The rendered icon for `icon` (`assets/brand`).
pub fn app_icon_image(icon: AppIcon) -> &'static str {
    match icon {
        AppIcon::Night => "brand/icon.png",
        AppIcon::Paper => "brand/icon-paper.png",
        AppIcon::Glass => "brand/icon-glass.png",
    }
}

/// Show `icon` in the Dock while Trek runs. The bundle's own icon (Night) is what Finder and a
/// quit app's Dock tile show: macOS only lets a running app change its tile. Whether it was put
/// up (the Windows one, below, asks again when a window couldn't take it).
#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
fn set_app_icon(icon: AppIcon, _cx: &mut App) -> bool {
    use objc2::{AllocAnyThread as _, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;
    let Some(mtm) = MainThreadMarker::new() else {
        return true;
    };
    // Night is the bundle's own icon, which macOS 26 and later draw from its asset catalog in the
    // look the user picked (dark, clear, tinted): put that back rather than a flat picture of it.
    // A build run outside a bundle (cargo run) has no icon of its own, so it gets the picture.
    let in_bundle = std::env::current_exe()
        .is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"));
    let image = if icon == AppIcon::Night && in_bundle {
        None
    } else {
        let Some(bytes) = crate::assets::brand_bytes(app_icon_image(icon)) else {
            return true;
        };
        NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes))
    };
    // SAFETY: on the main thread (`mtm`), with an image AppKit retains; `None` puts the bundle's
    // icon back.
    unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(image.as_deref()) };
    true
}

/// On Windows the icon is each window's (`WM_SETICON`) and its class's, taken from the exe's icon
/// resources (`winsys::icon_resource`): the taskbar button and title bar show it while Trek runs,
/// and the exe's own icon (Explorer, a shortcut) stays Night.
#[cfg(all(windows, not(any(test, feature = "test-support"))))]
fn set_app_icon(icon: AppIcon, cx: &mut App) -> bool {
    let resource = crate::winsys::icon_resource(icon);
    let mut all = true;
    for handle in cx.windows() {
        let hwnd = handle
            .update(cx, |_, window, _| crate::winsys::hwnd_of(window))
            .ok()
            .flatten();
        all &= hwnd.is_some_and(|hwnd| crate::winsys::set_window_icon(hwnd, resource));
    }
    all
}

#[cfg(all(
    not(target_os = "macos"),
    not(windows),
    not(any(test, feature = "test-support"))
))]
fn set_app_icon(_: AppIcon, _: &mut App) -> bool {
    true
}

/// `window` is on a display of another scale than it was (dragged there, or the display's scale
/// changed): on Windows its icons, cut for the old scale, are put on again at the new one's size.
/// Called from the window's own update, so it asks the window rather than updating it.
pub fn scale_changed(window: &Window, cx: &App) {
    #[cfg(any(test, feature = "test-support"))]
    SCALE_CHANGES.with(|n| n.set(n.get() + 1));
    #[cfg(all(windows, not(any(test, feature = "test-support"))))]
    if let (Some(workspace), Some(hwnd)) = (
        cx.try_global::<crate::workspace::GlobalWorkspace>(),
        crate::winsys::hwnd_of(window),
    ) {
        let icon = workspace.0.read(cx).settings.appearance.app_icon;
        crate::winsys::set_window_icon(hwnd, crate::winsys::icon_resource(icon));
    }
    #[cfg(not(all(windows, not(any(test, feature = "test-support")))))]
    let _ = (window, cx);
}

#[cfg(any(test, feature = "test-support"))]
fn set_app_icon(icon: AppIcon, _: &mut App) -> bool {
    APP_ICON.with(|i| i.set(Some(icon)));
    true
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// What tests would have shown on the Dock tile (each GPUI test runs on its own thread).
    pub static DOCK_BADGE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The window tests were last asked to put the badge on (or take it from).
    pub static BADGE_ON: std::cell::Cell<Option<AnyWindowHandle>> = const { std::cell::Cell::new(None) };
    /// Alert sounds tests would have played.
    pub static SOUNDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The Dock icon tests would have shown.
    pub static APP_ICON: std::cell::Cell<Option<AppIcon>> = const { std::cell::Cell::new(None) };
    /// How many times a window's icons would have been cut again for another display's scale.
    pub static SCALE_CHANGES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(any(test, feature = "test-support"))]
fn set_dock_badge(count: usize, main: Option<AnyWindowHandle>, _: &mut App) -> bool {
    DOCK_BADGE.with(|b| b.set(count));
    BADGE_ON.with(|w| w.set(main));
    true
}

/// macOS's Reduce Transparency is on (Accessibility › Display): liquid glass stays off. Asked at
/// most once a second, as it's read on every frame.
#[cfg(target_os = "macos")]
pub fn reduce_transparency() -> bool {
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    thread_local!(static ASKED: Cell<Option<(Instant, bool)>> = const { Cell::new(None) });
    ASKED.with(|a| match a.get() {
        Some((at, on)) if at.elapsed() < Duration::from_secs(1) => on,
        _ => {
            let on = objc2_app_kit::NSWorkspace::sharedWorkspace()
                .accessibilityDisplayShouldReduceTransparency();
            a.set(Some((Instant::now(), on)));
            on
        }
    })
}

/// Where the system won't have glass: on Windows, a Windows without the system backdrop (10, or 11 before 22H2),
/// with Transparency effects off, or with a contrast theme on (`winlook`), as macOS's Reduce
/// Transparency does. The window stays opaque.
#[cfg(not(target_os = "macos"))]
pub fn reduce_transparency() -> bool {
    #[cfg(windows)]
    return !crate::winlook::glass_now();
    #[cfg(not(windows))]
    false
}

/// macOS's Reduce motion is on (Accessibility › Display).
#[cfg(target_os = "macos")]
fn reduce_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Windows's Animation effects are off (Settings › Accessibility › Visual effects).
#[cfg(windows)]
fn reduce_motion() -> bool {
    crate::winlook::reduce_motion()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn reduce_motion() -> bool {
    false
}

/// What this Mac shows the app at `path` as, in the owner's language.
#[cfg(target_os = "macos")]
pub fn app_shown_name(path: &str) -> Option<String> {
    use objc2_foundation::{NSFileManager, NSString};
    let name = NSFileManager::defaultManager()
        .displayNameAtPath(&NSString::from_str(path))
        .to_string();
    Some(name).filter(|n| !n.is_empty())
}

#[cfg(not(target_os = "macos"))]
pub fn app_shown_name(_: &str) -> Option<String> {
    None
}

/// Move `path` to the Trash, where the user can still get it back.
#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
pub fn trash(path: &std::path::Path) -> anyhow::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| anyhow::anyhow!("{}", e.localizedDescription()))
}

/// Tests' folders are their own: gone for good, not into the user's Trash.
#[cfg(any(test, feature = "test-support"))]
pub fn trash(path: &std::path::Path) -> anyhow::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
    .map_err(Into::into)
}

/// The Recycle Bin (Windows) or the XDG trash (Linux).
#[cfg(all(not(target_os = "macos"), not(any(test, feature = "test-support"))))]
pub fn trash(path: &std::path::Path) -> anyhow::Result<()> {
    trek_core::paths::trash(path)
}

/// `std::fs::canonicalize`, but without the `\\?\` prefix Windows puts on a drive path: git, the
/// agents and the user all write that path as `C:\dir`, and the two spellings aren't prefixes of
/// each other.
pub fn canonical(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    if cfg!(windows) {
        let plain = real
            .to_str()
            .and_then(|p| p.strip_prefix(r"\\?\"))
            .filter(|p| p.as_bytes().get(1) == Some(&b':'));
        if let Some(plain) = plain {
            return Some(std::path::PathBuf::from(plain));
        }
    }
    Some(real)
}

/// Whether Trek is the frontmost app (a relaunch after an update comes back to the front only then).
#[cfg(target_os = "macos")]
pub fn app_is_active() -> bool {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    MainThreadMarker::new().is_some_and(|mtm| NSApplication::sharedApplication(mtm).isActive())
}

/// Windows: the window in front is one of Trek's.
#[cfg(windows)]
pub fn app_is_active() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    // SAFETY: plain calls; a null window (none in front) is passed over, and `pid` is writable.
    unsafe {
        let front = GetForegroundWindow();
        let mut pid = 0u32;
        !front.is_null()
            && GetWindowThreadProcessId(front, &mut pid) != 0
            && pid == GetCurrentProcessId()
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn app_is_active() -> bool {
    true
}

/// Put `window` on screen behind every other app's windows, without making it key.
#[cfg(target_os = "macos")]
pub fn order_back(window: &Window) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: `ns_view` is the live NSView GPUI created for this window; both messages are
    // plain AppKit calls made on the main thread.
    unsafe {
        let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
        let ns_window: *mut AnyObject = msg_send![view, window];
        if !ns_window.is_null() {
            let _: () = msg_send![ns_window, orderBack: std::ptr::null_mut::<AnyObject>()];
        }
    }
}

/// Whether a window that isn't to take focus (`focus: false`, a launch in the background) is
/// still opened shown. On macOS it's opened hidden and `order_back` shows it; GPUI on Windows
/// keeps a window opened with `show: false` hidden until it's activated, and shows one opened
/// with `show: true, focus: false` without activating it.
pub const SHOW_BEHIND: bool = cfg!(windows);

/// Send `window` to the bottom of the stack without activating it, behind every other app's
/// windows (it's been opened shown, see `SHOW_BEHIND`).
#[cfg(windows)]
pub fn order_back(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    // SAFETY: `hwnd` is the live window GPUI created for this `window`, and this is its thread;
    // the call changes only the z-order, and doesn't activate it.
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn order_back(_: &Window) {}

/// Bring `window` to the front and give it focus, restoring it if it's minimized. On Windows
/// without GPUI's `activate_window`, which presses and releases Alt through `SendInput` to win
/// the foreground: a keystroke that lands in whatever app the user is in. Plain
/// `SetForegroundWindow` works when Trek may take the foreground (the user just clicked Trek's
/// tray icon or a banner, or a second launch passed its right on, see `single_instance`); when
/// it may not, Windows flashes Trek's taskbar button instead, which is the polite outcome.
///
/// Done once the update that asked is over (`after_update`), as GPUI's own `activate_window` is
/// (it spawns): restoring and activating a window send it `WM_SIZE`, `WM_MOVE`, `WM_ACTIVATE` and
/// the like at once, and its callbacks can't reach the app (or this window) while they're being
/// updated, so they'd be dropped: a restored window that didn't hear its new size, a press of
/// the keys held as it came forward.
#[cfg(windows)]
pub fn activate_window(window: &mut Window, cx: &mut App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    let hwnd = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(win32)) => {
            win32.hwnd.get() as windows_sys::Win32::Foundation::HWND
        }
        // GPUI's test platform: no system window behind it. (Never GPUI's own activation on a
        // real one: that is the one that sends the Alt key.)
        #[cfg(any(test, feature = "test-support"))]
        _ => return window.activate_window(),
        #[cfg(not(any(test, feature = "test-support")))]
        _ => return,
    };
    after_update(cx, move |_| {
        // SAFETY: `hwnd` is the window GPUI created for the `window` above, and this is its thread;
        // if it has closed since, both calls fail harmlessly.
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    });
}

#[cfg(not(windows))]
pub fn activate_window(window: &mut Window, _: &mut App) {
    window.activate_window();
}

/// Run `f` once the update in progress is over, outside any update: for a Win32 call that sends
/// a window messages there and then (`ShowWindow`, `SetForegroundWindow`, `WindowFromPoint`),
/// which GPUI hears by updating the window, and can't while the app is being updated (the
/// callback is dropped, and GPUI logs "RefCell already borrowed"). Not `cx.defer`, which runs at
/// the end of the update, still inside it, nor a window's `on_next_frame`, inside the next frame's.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn after_update(cx: &App, f: impl FnOnce(&mut AsyncApp) + 'static) {
    cx.spawn(async move |cx| f(cx)).detach();
}

/// Liquid glass from the system (macOS 26 and later): an `NSGlassEffectView` under the window's
/// content, which frosts whatever is behind the window. `on` adds it (once), off removes it.
/// Returns false where the system has no Liquid Glass; GPUI's blurred background stands in.
#[cfg(target_os = "macos")]
pub fn native_glass(window: &Window, on: bool) -> bool {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSRect;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Some(glass) = AnyClass::get(c"NSGlassEffectView") else {
        return false;
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return false;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return false;
    };
    // SAFETY: plain AppKit messages on this window's live content view, on the main thread. The
    // glass view is retained by its superview once added; `alloc`/`init` hand over the one
    // reference that `addSubview:` then takes (released below).
    unsafe {
        let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
        let ns_window: *mut AnyObject = msg_send![view, window];
        if ns_window.is_null() {
            return true;
        }
        let content: *mut AnyObject = msg_send![ns_window, contentView];
        if content.is_null() {
            return true;
        }
        let subviews: *mut AnyObject = msg_send![content, subviews];
        let count: usize = msg_send![subviews, count];
        let mut existing = vec![];
        for i in 0..count {
            let sub: *mut AnyObject = msg_send![subviews, objectAtIndex: i];
            let is_glass: bool = msg_send![sub, isKindOfClass: glass];
            if is_glass {
                existing.push(sub);
            }
        }
        match (on, existing.is_empty()) {
            (true, true) => {
                let frame: NSRect = msg_send![content, bounds];
                let g: *mut AnyObject = msg_send![glass, alloc];
                let g: *mut AnyObject = msg_send![g, initWithFrame: frame];
                // Width and height follow the window.
                let _: () = msg_send![g, setAutoresizingMask: 18u64];
                // Below everything GPUI draws (NSWindowBelow).
                let _: () = msg_send![content, addSubview: g, positioned: -1i64, relativeTo: std::ptr::null_mut::<AnyObject>()];
                let _: () = msg_send![g, release];
            }
            (false, false) => {
                for g in existing {
                    let _: () = msg_send![g, removeFromSuperview];
                }
            }
            _ => {}
        }
        true
    }
}

#[cfg(not(target_os = "macos"))]
pub fn native_glass(_: &Window, _: bool) -> bool {
    false
}

/// Put `window` above other apps' windows without activating Trek or taking the keyboard, for what
/// it costs to be on screen (`perf front`). Whether macOS then counts it as visible: on another
/// Space, or under a full-screen app, it doesn't.
#[cfg(all(target_os = "macos", feature = "shots"))]
pub fn order_front_quietly(window: &Window) -> bool {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    /// `NSWindowOcclusionStateVisible`.
    const VISIBLE: usize = 1 << 1;
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return false;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return false;
    };
    // SAFETY: `ns_view` is the live NSView GPUI created for this window; both messages are plain
    // AppKit calls made on the main thread.
    unsafe {
        let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
        let ns_window: *mut AnyObject = msg_send![view, window];
        if ns_window.is_null() {
            return false;
        }
        let _: () = msg_send![ns_window, orderFrontRegardless];
        let state: usize = msg_send![ns_window, occlusionState];
        state & VISIBLE != 0
    }
}

#[cfg(all(not(target_os = "macos"), feature = "shots"))]
pub fn order_front_quietly(_: &Window) -> bool {
    false
}

/// A test run that keeps out of the owner's way (`trek-dev`: `TREK_SHOT_DIR` with
/// `TREK_BACKGROUND=1`): its windows are on a display nobody sees (`test_display`), or behind
/// the owner's.
pub fn quiet_test_run() -> bool {
    std::env::var_os("TREK_SHOT_DIR").is_some()
        && std::env::var("TREK_BACKGROUND").is_ok_and(|v| v == "1")
}

/// Bring Trek forward, as a click on something of its own asks for. Not in a quiet test run:
/// there it would take the owner's keyboard to a window they can't see.
pub fn activate(cx: &mut App) {
    if !quiet_test_run() {
        cx.activate(true);
    }
}

/// With `TREK_FORCE_ACTIVE`, a display link's worth of frame requests (60 Hz) for `window` while
/// macOS hides it, so measurements and screenshots of a window kept behind others
/// (`TREK_BACKGROUND`) cover drawing too. Every Trek window keeps one for as long as it's open.
pub fn hidden_frames<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Option<Task<()>> {
    crate::mascot::force_active().then(|| {
        cx.spawn_in(window, async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_micros(16_667))
                    .await;
                if cx.update(|window, _| display_if_hidden(window)).is_err() {
                    break;
                }
            }
        })
    })
}

/// Have Core Animation draw `window` now if macOS counts it as hidden (covered by other windows,
/// or on another Space), where GPUI's display link is stopped. GPUI draws and presents the frame
/// if anything changed. Only for `TREK_FORCE_ACTIVE` measurements.
#[cfg(target_os = "macos")]
pub fn display_if_hidden(window: &Window) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    /// `NSWindowOcclusionStateVisible`.
    const VISIBLE: usize = 1 << 1;
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: `ns_view` is the live NSView GPUI created for this window; these are plain AppKit
    // and Core Animation calls made on the main thread.
    unsafe {
        let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
        let ns_window: *mut AnyObject = msg_send![view, window];
        if ns_window.is_null() {
            return;
        }
        let occlusion: usize = msg_send![ns_window, occlusionState];
        let layer: *mut AnyObject = msg_send![view, layer];
        if occlusion & VISIBLE == 0 && !layer.is_null() {
            let _: () = msg_send![layer, setNeedsDisplay];
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn display_if_hidden(_: &Window) {}

/// What the disk said of a path a moment ago, for the views that ask each time they draw: a
/// worktree's folder, a project's `.git`, a path named in an answer. It's asked on a thread of its
/// own, as one on a disk that has gone away can take half a minute to answer: until it does, what's
/// drawn is what was last known (`None`: nothing yet), and the windows are drawn again if that was
/// wrong. Answers are kept for two seconds (not at all in tests, which change the disk and look
/// again at once, and so wait for each answer).
pub mod lately {
    use gpui_kit::App;
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
    use std::sync::{LazyLock, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    const KEPT: Duration = Duration::from_secs(if cfg!(any(test, feature = "test-support")) {
        0
    } else {
        2
    });
    /// How long the first answer about a path is waited for: a disk that's there takes far less.
    const WAIT: Duration = Duration::from_millis(25);
    #[cfg(any(test, feature = "test-support"))]
    const IN_TESTS: Duration = Duration::from_secs(10);
    /// How many threads ask at once.
    const THREADS: usize = 8;

    #[derive(Clone, Copy, PartialEq, Eq, Hash)]
    enum Asked {
        IsDir,
        InRepo,
    }

    type Question = (Asked, PathBuf);
    type Answer = Result<bool, std::io::ErrorKind>;
    type Job = Box<dyn FnOnce() + Send>;

    #[derive(Default)]
    struct Said {
        last: Option<Answer>,
        asked: Option<Instant>,
        coming: Option<Receiver<Answer>>,
    }

    thread_local! {
        static KEEP: Cell<Duration> = const { Cell::new(KEPT) };
        static SAID: RefCell<HashMap<Question, Said>> = RefCell::default();
        /// The places whose last answer didn't come in time: nothing there is waited for.
        static LATE: RefCell<HashSet<PathBuf>> = RefCell::default();
        static WAITS: Cell<usize> = const { Cell::new(0) };
    }

    /// What's to be asked, by where: a thread at each asks one thing after another, so a disk that
    /// has gone away holds up its own.
    static JOBS: LazyLock<Mutex<HashMap<PathBuf, VecDeque<Job>>>> = LazyLock::new(Default::default);

    fn jobs() -> MutexGuard<'static, HashMap<PathBuf, VecDeque<Job>>> {
        JOBS.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The disk `path` is on, as far as its name tells (`/Volumes/<disk>/<folder>`).
    fn place(path: &Path) -> PathBuf {
        path.components().take(4).collect()
    }

    fn in_background(path: &Path, job: Job) {
        let place = place(path);
        let mut all = jobs();
        if let Some(queue) = all.get_mut(&place) {
            return queue.push_back(job);
        }
        if all.len() >= THREADS {
            let shortest = all.values_mut().min_by_key(|queue| queue.len());
            return shortest.expect("there are some").push_back(job);
        }
        all.insert(place.clone(), [job].into());
        let at = place.clone();
        let work = move || loop {
            let mut all = jobs();
            let Some(job) = all.get_mut(&at).and_then(VecDeque::pop_front) else {
                all.remove(&at);
                return;
            };
            drop(all);
            job();
        };
        if std::thread::Builder::new().spawn(work).is_err() {
            all.remove(&place);
        }
    }

    /// Take in the answer to `q`, if it comes within `wait`: whether it's another than the last.
    fn came(q: &Question, wait: Duration) -> Option<bool> {
        SAID.with_borrow_mut(|all| {
            let Some(said) = all.get_mut(q) else {
                return Some(false);
            };
            let got = match said.coming.as_ref().map(|c| c.recv_timeout(wait)) {
                Some(Err(RecvTimeoutError::Timeout)) => {
                    if !wait.is_zero() {
                        WAITS.set(WAITS.get() + 1);
                        LATE.with_borrow_mut(|late| late.insert(place(&q.1)));
                    }
                    return None;
                }
                got => got.and_then(Result::ok),
            };
            said.coming = None;
            LATE.with_borrow_mut(|late| late.remove(&place(&q.1)));
            Some(got.is_some_and(|got| said.last.replace(got) != Some(got)))
        })
    }

    fn answer(asked: Asked, path: &Path, cx: &App) -> Option<Answer> {
        let q = (asked, path.to_path_buf());
        let (tx, rx) = channel();
        let (known, due) = SAID.with_borrow_mut(|all| {
            // Paths come and go with the threads on screen: start over rather than grow.
            if all.len() > 2000 {
                all.clear();
            }
            let said = all.entry(q.clone()).or_default();
            let fresh = said.asked.is_some_and(|at| at.elapsed() < KEEP.get());
            let due = said.coming.is_none() && !fresh;
            if due {
                (said.asked, said.coming) = (Some(Instant::now()), Some(rx));
            }
            (said.last.is_some(), due)
        });
        if due {
            let (bell, rung) = tokio::sync::oneshot::channel();
            let at = q.1.clone();
            let job = move || {
                let said = trek_caught::caught(|| look(asked, &at));
                let _ = tx.send(said.unwrap_or(Err(std::io::ErrorKind::Other)));
                let _ = bell.send(());
            };
            in_background(path, Box::new(job));
            let hurried = known || LATE.with_borrow(|late| late.contains(&place(path)));
            let wait = if hurried { Duration::ZERO } else { WAIT };
            // Tests wait for every answer, but one that's held back as long as the app does.
            #[cfg(any(test, feature = "test-support"))]
            let wait = match crate::picture_size::held::is(path) {
                true => wait.min(Duration::from_millis(25)),
                false => IN_TESTS,
            };
            if came(&q, wait).is_none() {
                let q = q.clone();
                cx.spawn(async move |cx| {
                    let _ = rung.await;
                    if came(&q, Duration::ZERO) == Some(true) {
                        cx.update(|cx| cx.refresh_windows());
                    }
                })
                .detach();
            }
        }
        SAID.with_borrow(|all| all.get(&q)?.last)
    }

    fn look(asked: Asked, path: &Path) -> Answer {
        #[cfg(any(test, feature = "test-support"))]
        crate::picture_size::held::wait(path);
        match asked {
            Asked::IsDir => path.metadata().map(|m| m.is_dir()).map_err(|e| e.kind()),
            Asked::InRepo => Ok(crate::workspace::in_repo(Some(path))),
        }
    }

    /// Ask again for whatever is drawn next: a file may have been written since.
    pub fn forget() {
        SAID.with_borrow_mut(|all| all.values_mut().for_each(|said| said.asked = None));
    }

    /// For a test of what is asked again, and when.
    #[cfg(any(test, feature = "test-support"))]
    pub fn keep_for(long: Duration) {
        KEEP.set(long);
    }

    /// For a test: how often drawing waited in vain, and how many questions are in line where
    /// `path` is.
    #[cfg(any(test, feature = "test-support"))]
    pub fn held_up(path: &Path) -> (usize, usize) {
        let in_line = jobs().get(&place(path)).map_or(0, VecDeque::len);
        (WAITS.get(), in_line)
    }

    pub fn exists(path: &Path, cx: &App) -> bool {
        is_dir(path, cx).is_some_and(|a| a.is_ok())
    }

    pub fn is_dir(path: &Path, cx: &App) -> Option<Answer> {
        answer(Asked::IsDir, path, cx)
    }

    /// `workspace::in_repo`, for a view: it is until the disk says it isn't.
    pub fn in_repo(cwd: Option<&Path>, cx: &App) -> bool {
        cwd.is_some_and(|c| answer(Asked::InRepo, c, cx) != Some(Ok(false)))
    }

    /// `Worktree::is_missing`, for a view: it isn't until the disk says so.
    pub fn worktree_missing(w: &trek_core::worktree::Worktree, cx: &App) -> bool {
        is_dir(&w.path.join(".git"), cx).is_some_and(|a| a.is_err())
    }
}

/// Play the alert sound off the main thread. One at a time: threads that finish together chime
/// once, rather than each start a player of its own (two hundred of them at once kept chiming
/// for minutes, and Trek crawled meanwhile).
#[cfg(not(any(test, feature = "test-support")))]
pub fn play_alert_sound() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static PLAYING: AtomicBool = AtomicBool::new(false);
    if PLAYING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        #[cfg(windows)]
        crate::winsys::play_notification_sound();
        #[cfg(not(windows))]
        {
            use std::process::{Command, Stdio};
            let _ = Command::new("/usr/bin/afplay")
                .arg("/System/Library/Sounds/Glass.aiff")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        PLAYING.store(false, Ordering::SeqCst);
    });
}

#[cfg(any(test, feature = "test-support"))]
pub fn play_alert_sound() {
    SOUNDS.with(|n| n.set(n.get() + 1));
}

/// Play a WAV file (a plugin's own sound, `plugins::play_sound`) off the main thread, at the
/// system's volume. One at a time, as the alert sound: a sound asked for while another plays is
/// let go, so a burst of events chimes once.
#[cfg(not(any(test, feature = "test-support", feature = "shots")))]
pub fn play_sound_file(path: std::path::PathBuf) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static PLAYING: AtomicBool = AtomicBool::new(false);
    if PLAYING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        #[cfg(windows)]
        crate::winsys::play_sound_file(&path);
        #[cfg(not(windows))]
        {
            use std::process::{Command, Stdio};
            let _ = Command::new("/usr/bin/afplay")
                .arg(&path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        PLAYING.store(false, Ordering::SeqCst);
    });
}

/// Tests and the isolated app play nothing aloud: the sound is counted (`SOUNDS`), and the
/// plugin's log says it played.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn play_sound_file(_path: std::path::PathBuf) {
    #[cfg(any(test, feature = "test-support"))]
    SOUNDS.with(|n| n.set(n.get() + 1));
}

/// The Windows release as Settings › About shows it: "Windows 11 24H2 (26100)". Read from the
/// registry: `ProductName` there still says "Windows 10" on 11, so the build number (22000 and
/// up is 11) names the major version.
#[cfg(windows)]
pub fn windows_version() -> String {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    fn value(name: &str) -> Option<String> {
        let key: Vec<u16> = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"
            .encode_utf16()
            .chain([0])
            .collect();
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut buf = [0u16; 128];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: both names end in a NUL; `buf` is `size` bytes long, and `size` is how many are
        // written (the terminator included) on success.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 {
            return None;
        }
        let chars = (size as usize / 2).saturating_sub(1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..chars])).filter(|s| !s.is_empty())
    }
    let build = value("CurrentBuild");
    let major = if build
        .as_deref()
        .and_then(|b| b.parse::<u32>().ok())
        .is_some_and(|b| b >= 22000)
    {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let mut out = major.to_string();
    out.extend(value("DisplayVersion").map(|v| format!(" {v}")));
    out.extend(build.map(|b| format!(" ({b})")));
    out
}

/// How to tell the user a thread needs them or finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alert {
    /// In-app toast (only for threads that aren't on screen).
    pub toast: bool,
    /// System notification banner.
    pub banner: bool,
    pub sound: bool,
}

/// Decide from the notification settings whether the window is focused and the thread on screen.
/// A thread you're looking at in the focused window never alerts.
pub fn alert_for(n: &trek_core::settings::Notifications, focused: bool, viewing: bool) -> Alert {
    let wanted =
        n.mode != NotifyMode::Off && !(focused && viewing) && (!focused || !n.only_when_unfocused);
    Alert {
        toast: !viewing,
        banner: wanted && matches!(n.mode, NotifyMode::Banner | NotifyMode::BannerAndSound),
        sound: wanted && matches!(n.mode, NotifyMode::Sound | NotifyMode::BannerAndSound),
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{Alert, alert_for};
    use trek_core::settings::{Notifications, NotifyMode};

    #[test]
    fn alerts_follow_notification_settings() {
        let mut n = Notifications::default();
        // Default: banner + sound, only when unfocused.
        assert_eq!(
            alert_for(&n, false, false),
            Alert {
                toast: true,
                banner: true,
                sound: true
            }
        );
        assert_eq!(
            alert_for(&n, true, false),
            Alert {
                toast: true,
                banner: false,
                sound: false
            }
        );
        assert_eq!(
            alert_for(&n, false, true),
            Alert {
                toast: false,
                banner: true,
                sound: true
            }
        );
        assert_eq!(
            alert_for(&n, true, true),
            Alert {
                toast: false,
                banner: false,
                sound: false
            }
        );
        n.only_when_unfocused = false;
        assert_eq!(
            alert_for(&n, true, false),
            Alert {
                toast: true,
                banner: true,
                sound: true
            }
        );
        assert_eq!(
            alert_for(&n, true, true),
            Alert {
                toast: false,
                banner: false,
                sound: false
            }
        );
        n.mode = NotifyMode::Sound;
        assert_eq!(
            alert_for(&n, false, false),
            Alert {
                toast: true,
                banner: false,
                sound: true
            }
        );
        n.mode = NotifyMode::Banner;
        assert_eq!(
            alert_for(&n, false, false),
            Alert {
                toast: true,
                banner: true,
                sound: false
            }
        );
        n.mode = NotifyMode::Off;
        assert_eq!(
            alert_for(&n, false, false),
            Alert {
                toast: true,
                banner: false,
                sound: false
            }
        );
    }
}
