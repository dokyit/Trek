//! Menu-bar icon: a glyph that shows idle / working / needs-you, plus a small menu. Idle is a
//! template (the menu bar tints it); working carries a blue dot and blinks, needs-you an ember dot,
//! as every other "needs you" in Trek does, so it's drawn for a light or a dark menu bar.

use crate::workspace::{Route, SettingsPage, Workspace, WorkspaceEvent};
use gpui_kit::*;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use trek_i18n::t;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Glyph {
    Idle,
    Working,
    Attention,
}

impl Glyph {
    /// What the item shows: a thread needing the user outranks agents working.
    fn for_state(needs: usize, working: usize) -> Self {
        if needs > 0 {
            Self::Attention
        } else if working > 0 {
            Self::Working
        } else {
            Self::Idle
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Attention => "attention",
        }
    }
}

/// Glyph sizes drawn for the Windows tray (`assets/brand/tray`), one per display scale: the tray
/// asks for 16 px at 100%, 20 at 125%, 24 at 150% and 32 at 200%.
const TRAY_SIZES: [u32; 4] = [16, 20, 24, 32];

/// The drawn size for a tray that wants `want` pixels: the smallest not under it, else the largest.
fn tray_size(want: u32) -> u32 {
    TRAY_SIZES
        .into_iter()
        .find(|&s| s >= want)
        .unwrap_or(TRAY_SIZES[TRAY_SIZES.len() - 1])
}

/// The embedded PNG for glyph `name`. macOS has one template for idle (the menu bar tints it)
/// and, for working and needs-you, a glyph per menu bar with its dot in blue or ember
/// ([`templated`]).
/// Windows doesn't tint, so there is a set per taskbar theme: `light` is a light taskbar, which
/// takes the dark glyph. Linux's tray doesn't tint either and takes Windows' set (`windows` true).
fn glyph_asset(name: &str, windows: bool, light: bool, px: u32) -> String {
    let theme = if light { "light" } else { "dark" };
    if windows {
        format!("brand/tray/{name}-{theme}-{px}.png")
    } else if templated(name) {
        format!("brand/menubar-{name}.png")
    } else {
        format!("brand/menubar-{name}-{theme}.png")
    }
}

/// Whether macOS tints glyph `name` itself: idle only. Working's dot is blue, needs-you's ember.
fn templated(name: &str) -> bool {
    name == Glyph::Idle.name()
}

/// While agents work the signpost blinks between its filled boards (the idle glyph) and their
/// outlines (working).
fn blink_name(lit: bool) -> &'static str {
    if lit {
        Glyph::Idle.name()
    } else {
        Glyph::Working.name()
    }
}

/// The taskbar's theme and the size its icons are drawn at, as the system has them now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Surface {
    light: bool,
    px: u32,
}

impl Surface {
    fn current() -> Self {
        Self {
            light: taskbar_is_light(),
            px: tray_size(tray_icon_px()),
        }
    }

    /// As [`current`](Self::current), and on macOS the menu bar `icon` sits in as its own
    /// button sees it: a light-mode menu bar over a dark wallpaper draws its items white.
    fn of(icon: &TrayIcon) -> Self {
        Self {
            light: menu_bar_is_light(icon).unwrap_or_else(taskbar_is_light),
            ..Self::current()
        }
    }
}

/// Whether the menu bar under `icon` is light, as its status item's button has it; `None` before
/// the item is up.
#[cfg(target_os = "macos")]
fn menu_bar_is_light(icon: &TrayIcon) -> Option<bool> {
    use objc2_app_kit::NSAppearanceCustomization as _;
    let mtm = objc2_foundation::MainThreadMarker::new()?;
    let button = icon.ns_status_item()?.button(mtm)?;
    Some(
        !button
            .effectiveAppearance()
            .name()
            .to_string()
            .contains("Dark"),
    )
}

#[cfg(not(target_os = "macos"))]
fn menu_bar_is_light(_icon: &TrayIcon) -> Option<bool> {
    None
}

/// Windows's taskbar (and tray) light theme: `SystemUsesLightTheme`, separate from the apps' own
/// (`AppsUseLightTheme`, which is what `observe_window_appearance` follows). Read only.
#[cfg(windows)]
fn taskbar_is_light() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let key: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        .encode_utf16()
        .chain([0])
        .collect();
    let name: Vec<u16> = "SystemUsesLightTheme".encode_utf16().chain([0]).collect();
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: both names end in a NUL; `value` is the 4 bytes `size` says.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    status == 0 && value != 0
}

/// The menu bar's light or dark when its item can't be asked: the app's effective appearance.
#[cfg(target_os = "macos")]
fn taskbar_is_light() -> bool {
    use objc2_app_kit::NSApplication;
    let Some(mtm) = objc2_foundation::MainThreadMarker::new() else {
        return false;
    };
    let name = NSApplication::sharedApplication(mtm)
        .effectiveAppearance()
        .name()
        .to_string();
    !name.contains("Dark")
}

#[cfg(not(any(windows, target_os = "macos")))]
fn taskbar_is_light() -> bool {
    false
}

/// The width of a small icon at the taskbar's scale (`SM_CXSMICON` at its DPI): the taskbar's
/// own, which another display's scale or one changed since Trek started doesn't alter (the
/// plain `GetSystemMetrics` answers for the DPI the process started at).
#[cfg(windows)]
fn tray_icon_px() -> u32 {
    u32::try_from(crate::winsys::icon_edges(crate::winsys::taskbar_dpi()).0).unwrap_or(16)
}

/// Linux: an AppIndicator is drawn at 22 px in GNOME's top bar and KDE's panel (24 in some
/// themes): the 24 px glyph, scaled down a little where it's smaller.
#[cfg(target_os = "linux")]
fn tray_icon_px() -> u32 {
    22
}

#[cfg(not(any(windows, target_os = "linux")))]
fn tray_icon_px() -> u32 {
    TRAY_SIZES[0]
}

/// What the icon says when the pointer rests on it.
const TOOLTIP: &str = "Trek";

/// Whether the taskbar has `icon` now. Windows can refuse an icon (no taskbar yet, Explorer
/// restarting) without `tray-icon` saying so: it keeps the icon's window and adds it again once the
/// taskbar says it's back (`TaskbarCreated`). A change to an icon the taskbar doesn't have fails,
/// so setting the tooltip it has again asks. One in the taskbar's overflow (where Windows 11 puts
/// a new program's icon) counts: it's there behind the ^.
#[cfg(windows)]
fn on_taskbar(icon: &TrayIcon) -> bool {
    icon.set_tooltip(Some(TOOLTIP)).is_ok()
}

/// Linux: the icon is an AppIndicator (a StatusNotifierItem), which shows only where something
/// hosts them: KDE's panel, Ubuntu's GNOME (its AppIndicator extension), most other desktops.
/// GNOME as it comes elsewhere (Fedora Workstation) has none, and the icon goes nowhere. The host
/// is `org.kde.StatusNotifierWatcher` on the session bus.
#[cfg(target_os = "linux")]
fn on_taskbar(_: &TrayIcon) -> bool {
    use gtk::gio;
    use gtk::glib::ToVariant as _;
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("org.kde.StatusNotifierWatcher",).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        500,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|reply| reply.get::<(bool,)>())
    .is_some_and(|(owned,)| owned)
}

/// The menu bar takes its item when it's made.
#[cfg(not(any(windows, target_os = "linux")))]
fn on_taskbar(_: &TrayIcon) -> bool {
    true
}

/// The menu's items whose words change only with the language (`relabel`).
struct Named {
    open: MenuItem,
    new_thread: MenuItem,
    settings: MenuItem,
    quit: MenuItem,
}

pub struct Tray {
    icon: TrayIcon,
    status: MenuItem,
    named: Named,
    /// Brings back the picture-in-picture window of background computer use, or puts it away.
    behind: MenuItem,
    glyph: Glyph,
    /// The glyph on screen: the state's, or the other beat of the blink.
    shown: &'static str,
    surface: Surface,
    /// Whether the taskbar had the icon when last asked (`on_taskbar`): a change is logged.
    on_taskbar: bool,
    /// While agents work the signpost blinks between filled and outlined boards.
    blink: Option<Task<()>>,
    _subscription: Subscription,
    _behind: Subscription,
    _events: Task<()>,
    /// Windows: follows the taskbar's theme and scale (nothing tells us when they change).
    _surface: Option<Task<()>>,
}

fn load_icon(name: &str, surface: Surface) -> Option<Icon> {
    let untinted = !cfg!(target_os = "macos");
    let bytes =
        crate::assets::brand_bytes(&glyph_asset(name, untinted, surface.light, surface.px))?;
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Icon::from_rgba(buf, info.width, info.height).ok()
}

/// The glyph is a template on macOS (the menu bar tints it); the other platforms draw the PNG as it is.
#[cfg(target_os = "macos")]
fn with_glyph(builder: TrayIconBuilder, icon: Icon) -> TrayIconBuilder {
    builder.with_icon_templated(icon)
}

#[cfg(not(target_os = "macos"))]
fn with_glyph(builder: TrayIconBuilder, icon: Icon) -> TrayIconBuilder {
    builder.with_icon(icon)
}

#[cfg(target_os = "macos")]
fn set_glyph(tray: &TrayIcon, name: &str, icon: Option<Icon>) -> tray_icon::Result<()> {
    if templated(name) {
        tray.set_icon_templated(icon)
    } else {
        tray.set_icon(icon)
    }
}

#[cfg(not(target_os = "macos"))]
fn set_glyph(tray: &TrayIcon, _name: &str, icon: Option<Icon>) -> tray_icon::Result<()> {
    tray.set_icon(icon)
}

struct Parts {
    icon: TrayIcon,
    status: MenuItem,
    behind: MenuItem,
    named: Named,
    rx: async_channel::Receiver<tray_icon::menu::MenuId>,
}

fn build() -> anyhow::Result<Parts> {
    let status = MenuItem::new(t!("tray-idle"), false, None);
    let behind = MenuItem::new(t!("tray-show-background"), false, None);
    let named = Named {
        open: MenuItem::new(t!("tray-open"), true, None),
        new_thread: MenuItem::new(t!("menu-new-thread"), true, None),
        settings: MenuItem::new(t!("menu-settings"), true, None),
        quit: MenuItem::new(t!("platform-quit"), true, None),
    };
    let menu = Menu::new();
    // Background use is a Mac thing: Windows' computer use works in front, and Linux has none, so
    // there is never a picture to show or hide.
    let (first, second) = (
        PredefinedMenuItem::separator(),
        PredefinedMenuItem::separator(),
    );
    let mut items: Vec<&dyn tray_icon::menu::IsMenuItem> = vec![&status];
    if crate::words::is_mac() {
        items.push(&behind);
    }
    items.extend([
        &first as &dyn tray_icon::menu::IsMenuItem,
        &named.open,
        &named.new_thread,
        &second,
        &named.settings,
        &named.quit,
    ]);
    menu.append_items(&items)?;
    let icon = with_glyph(
        TrayIconBuilder::new(),
        load_icon(Glyph::Idle.name(), Surface::current())
            .ok_or_else(|| anyhow::anyhow!("tray icon glyph"))?,
    )
    .with_tooltip(TOOLTIP)
    .with_menu(Box::new(menu))
    // On Windows a left click opens the app, as taskbar programs do there; the menu is on
    // the right button. On macOS either button opens the menu, as menu bar items do.
    .with_menu_on_left_click(!cfg!(windows))
    .build()?;
    // Menu clicks arrive on the main thread; forward them into GPUI without polling.
    let (tx, rx) = async_channel::unbounded::<tray_icon::menu::MenuId>();
    if cfg!(windows) {
        // A left click is "Open Trek".
        let (tx, open) = (tx.clone(), named.open.id().clone());
        tray_icon::TrayIconEvent::set_event_handler(Some(move |e: tray_icon::TrayIconEvent| {
            if let tray_icon::TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = e
            {
                let _ = tx.try_send(open.clone());
            }
        }));
    }
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = tx.try_send(e.id);
    }));
    Ok(Parts {
        icon,
        status,
        behind,
        named,
        rx,
    })
}

impl Tray {
    fn new(parts: Parts, workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        let Parts {
            icon,
            status,
            behind,
            named,
            rx,
        } = parts;
        let ids = (
            named.open.id().clone(),
            named.new_thread.id().clone(),
            named.settings.id().clone(),
            named.quit.id().clone(),
            behind.id().clone(),
        );
        // Weak: the menu's events can come for as long as the app lives.
        let ws = workspace.downgrade();
        let events = cx.spawn(async move |_, cx| {
            while let Ok(id) = rx.recv().await {
                let _ = cx.update(|cx| {
                    let Some(ws) = ws.upgrade() else { return };
                    if id == ids.0 {
                        open_trek(&ws, cx);
                    } else if id == ids.1 {
                        crate::system::activate(cx);
                        ws.update(cx, |ws, cx| {
                            ws.new_thread(cx);
                            cx.emit(WorkspaceEvent::ActivateMain);
                        });
                    } else if id == ids.2 {
                        crate::system::activate(cx);
                        ws.update(cx, |ws, cx| {
                            ws.show_in_main(Route::Settings(SettingsPage::General), cx)
                        });
                    } else if id == ids.3 {
                        crate::root::quit(cx);
                    } else if id == ids.4 {
                        let b = ws.read(cx).background_use.clone();
                        b.update(cx, |b, cx| b.toggle(cx));
                    }
                });
            }
        });
        let subscription = cx.observe(&workspace, |this, ws, cx| {
            let state = Self::read_state(ws.read(cx), cx);
            this.sync(state, cx)
        });
        let background_use = workspace.read(cx).background_use.clone();
        let behind_changed =
            cx.observe(&background_use, |this, b, cx| this.sync_behind(b.read(cx)));
        let surface = Surface::of(&icon);
        // Windows: the taskbar's theme and scale; macOS: the menu bar's light or dark, for the
        // needs-you glyph's ember dot.
        let follow = (cfg!(windows) || cfg!(target_os = "macos")).then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    let ok = this.update(cx, |this, _| {
                        let now = Surface::of(&this.icon);
                        if this.surface != now {
                            this.surface = now;
                            this.show(this.shown);
                        }
                        // Lost with Explorer, say, and added again once it's back: in the log, so
                        // a Trek nobody could find in the tray says why.
                        let up = on_taskbar(&this.icon);
                        if up != this.on_taskbar {
                            this.on_taskbar = up;
                            if up {
                                tracing::info!("tray icon: on the taskbar again");
                            } else {
                                tracing::warn!("tray icon: the taskbar no longer has it");
                            }
                        }
                    });
                    if ok.is_err() {
                        break;
                    }
                }
            })
        });
        let up = on_taskbar(&icon);
        if !up {
            tracing::warn!(
                "tray icon: made, but the taskbar didn't take it (it's added once the taskbar says it's there)"
            );
        } else if cfg!(windows) {
            tracing::info!("tray icon: on the taskbar");
        }
        let mut this = Self {
            icon,
            on_taskbar: up,
            status,
            named,
            behind,
            glyph: Glyph::Idle,
            shown: Glyph::Idle.name(),
            surface,
            blink: None,
            _subscription: subscription,
            _behind: behind_changed,
            _events: events,
            _surface: follow,
        };
        let state = Self::read_state(workspace.read(cx), cx);
        this.sync(state, cx);
        // The icon can come (the setting turned on) while an agent is using the computer.
        this.sync_behind(background_use.read(cx));
        this
    }

    /// (threads needing you, threads with a live turn, reduce motion)
    fn read_state(ws: &Workspace, cx: &App) -> (usize, usize, bool) {
        // The same count as the Dock badge: archived threads don't call for the user.
        let needs = ws.needs_you_count();
        let working = if ws.any_turn_running() {
            ws.threads
                .iter()
                .filter(|t| {
                    t.run_state == trek_core::RunState::Working
                        && ws.live.get(&t.id).is_some_and(|l| l.turn_started.is_some())
                })
                .count()
                .max(1)
        } else {
            0
        };
        (needs, working, !ws.motion(cx))
    }

    /// "Show Background Use" while an agent uses the computer in the background and its picture
    /// is away; "Hide" while it shows; greyed out otherwise.
    fn sync_behind(&mut self, b: &crate::background_use::BackgroundUse) {
        self.behind.set_text(if b.showing() {
            t!("tray-hide-background")
        } else {
            t!("tray-show-background")
        });
        self.behind.set_enabled(!b.sessions.is_empty());
    }

    /// Draw glyph `name` for the taskbar as it is.
    fn show(&mut self, name: &'static str) {
        self.shown = name;
        let _ = set_glyph(&self.icon, name, load_icon(name, self.surface));
    }

    fn sync(&mut self, (needs, working, reduce): (usize, usize, bool), cx: &mut Context<Self>) {
        let glyph = Glyph::for_state(needs, working);
        let text = match (needs, working) {
            (0, 0) => t!("tray-idle"),
            (0, w) => t!("tray-working", count = w),
            (n, _) => t!("app-needs-you", count = n),
        };
        self.status.set_text(text);
        if glyph != self.glyph {
            self.glyph = glyph;
            self.show(glyph.name());
            self.blink = (glyph == Glyph::Working && !reduce).then(|| {
                cx.spawn(async move |this, cx| {
                    let mut lit = false;
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(700))
                            .await;
                        lit = !lit;
                        let ok = this.update(cx, |this, _| this.show(blink_name(lit)));
                        if ok.is_err() {
                            break;
                        }
                    }
                })
            });
        }
    }
}

/// "Open Trek", and on Windows a left click on the icon: Trek comes forward, its main window
/// reopened if it was closed. macOS activates the app, which brings its windows; Windows has no
/// app to activate (GPUI's `activate` does nothing there), so the main window is brought forward
/// itself.
pub fn open_trek(ws: &Entity<Workspace>, cx: &mut App) {
    crate::system::activate(cx);
    if !cfg!(target_os = "macos") || ws.read(cx).main_window.is_none() {
        crate::root::show_main(ws.clone(), cx);
    }
}

struct TrayGlobal(Entity<Tray>);
impl Global for TrayGlobal {}

/// Whether the icon is there to bring Trek back: made (`notifications.menu_bar_icon`, and not
/// refused at the start, which `set_enabled` logs) and on the taskbar now (`on_taskbar`).
pub fn reachable(cx: &App) -> bool {
    // A test's app makes no icon (it has no taskbar to put one on): there the setting stands
    // for it, as it did before the taskbar was asked.
    #[cfg(any(test, feature = "test-support"))]
    if !cx.has_global::<TrayGlobal>() {
        return true;
    }
    cx.try_global::<TrayGlobal>()
        .is_some_and(|tray| on_taskbar(&tray.0.read(cx).icon))
}

/// The icon as it is, for the capture build's live checks: the state it shows (`idle`, `working`,
/// `attention`), whether the system has it on screen (`TrayIcon::rect`, the system's own answer:
/// `Shell_NotifyIconGetRect` on Windows, the status item's frame on a Mac) and its menu's first
/// line. None while it's off.
#[cfg(feature = "shots")]
pub fn shown(cx: &App) -> Option<(&'static str, bool, String)> {
    let tray = cx.try_global::<TrayGlobal>()?.0.read(cx);
    Some((
        tray.glyph.name(),
        tray.icon.rect().is_some(),
        tray.status.text(),
    ))
}

pub fn init(workspace: Entity<Workspace>, cx: &mut App) {
    let on = workspace.read(cx).settings.notifications.menu_bar_icon;
    set_enabled(workspace, on, cx);
}

/// Put the menu's words in the language Trek is in now.
pub fn relabel(workspace: &Entity<Workspace>, cx: &mut App) {
    let Some(tray) = cx.try_global::<TrayGlobal>().map(|g| g.0.clone()) else {
        return;
    };
    tray.update(cx, |this, cx| {
        this.named.open.set_text(t!("tray-open"));
        this.named.new_thread.set_text(t!("menu-new-thread"));
        this.named.settings.set_text(t!("menu-settings"));
        this.named.quit.set_text(t!("platform-quit"));
        let background_use = workspace.read(cx).background_use.clone();
        this.sync_behind(background_use.read(cx));
        let state = Tray::read_state(workspace.read(cx), cx);
        this.sync(state, cx);
    });
}

/// Add or remove the menu bar item (`notifications.menu_bar_icon`). Dropping the tray entity
/// drops its `TrayIcon`, which removes the status item.
pub fn set_enabled(workspace: Entity<Workspace>, on: bool, cx: &mut App) {
    // Linux: the icon is an AppIndicator, whose menu is GTK's.
    #[cfg(target_os = "linux")]
    if on && !crate::linux_gtk::ready(cx) {
        tracing::warn!("no tray icon: GTK couldn't start");
        return;
    }
    // ...and the AppIndicator library, which the system may not have (Fedora installs it only
    // with a desktop that shows indicators): tray-icon would end Trek without it.
    #[cfg(target_os = "linux")]
    if on && !crate::linux_gtk::indicator_library() {
        tracing::warn!("no tray icon: no libayatana-appindicator3 (or libappindicator3) here");
        return;
    }
    match (on, cx.has_global::<TrayGlobal>()) {
        (true, false) => match build() {
            Ok(parts) => {
                let tray = cx.new(|cx| Tray::new(parts, workspace, cx));
                cx.set_global(TrayGlobal(tray));
            }
            Err(e) => tracing::warn!("menu bar icon unavailable: {e}"),
        },
        (false, true) => {
            cx.remove_global::<TrayGlobal>();
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{Glyph, TRAY_SIZES, blink_name, glyph_asset, tray_size};

    fn decode(path: &str) -> (png::OutputInfo, Vec<u8>) {
        let bytes =
            crate::assets::brand_bytes(path).unwrap_or_else(|| panic!("{path} isn't embedded"));
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        (info, buf)
    }

    #[test]
    fn the_glyph_follows_what_needs_the_user_then_what_works() {
        assert_eq!(Glyph::for_state(0, 0), Glyph::Idle);
        assert_eq!(Glyph::for_state(0, 3), Glyph::Working);
        assert_eq!(Glyph::for_state(1, 0), Glyph::Attention);
        assert_eq!(
            Glyph::for_state(2, 5),
            Glyph::Attention,
            "a thread waiting outranks agents working"
        );
        assert_eq!(
            ["idle", "working", "attention"],
            [
                Glyph::Idle.name(),
                Glyph::Working.name(),
                Glyph::Attention.name()
            ]
        );
    }

    #[test]
    fn working_blinks_between_the_beacon_lit_and_its_ring() {
        assert_eq!(blink_name(true), "idle");
        assert_eq!(blink_name(false), "working");
    }

    #[test]
    fn the_tray_draws_the_nearest_size_not_under_what_it_asks() {
        assert_eq!(
            [16, 17, 20, 21, 24, 25, 32].map(tray_size),
            [16, 20, 20, 24, 24, 32, 32]
        );
        assert_eq!(tray_size(48), 32, "bigger than any: the largest");
        assert_eq!(tray_size(0), 16);
    }

    /// The glyph each display scale gets: Windows's own small-icon size at that DPI, taken up to
    /// the next one drawn (175 %'s 28 px is drawn at 32).
    #[cfg(windows)]
    #[test]
    fn the_glyph_is_cut_for_the_taskbar_s_scale() {
        let drawn = [96, 120, 144, 168, 192]
            .map(|dpi| tray_size(u32::try_from(crate::winsys::icon_edges(dpi).0).unwrap()));
        assert_eq!(drawn, [16, 20, 24, 32, 32]);
    }

    #[test]
    fn every_glyph_exists_for_each_platform_theme_and_size() {
        for glyph in [Glyph::Idle, Glyph::Working, Glyph::Attention] {
            // macOS: 44 px, a template whatever the menu bar for idle, but working and needs-you
            // per menu bar.
            for light in [false, true] {
                let (info, _) = decode(&glyph_asset(glyph.name(), false, light, 16));
                assert_eq!((info.width, info.height), (44, 44));
            }
            assert_eq!(
                glyph_asset(glyph.name(), false, true, 32)
                    == glyph_asset(glyph.name(), false, false, 16),
                glyph == Glyph::Idle
            );
            for light in [false, true] {
                for px in TRAY_SIZES {
                    let (info, pixels) = decode(&glyph_asset(glyph.name(), true, light, px));
                    assert_eq!((info.width, info.height), (px, px));
                    // A light taskbar takes the dark glyph, a dark one the white: every drawn pixel
                    // but the dot, ember for needs-you and blue for working.
                    let drawn: Vec<&[u8]> = pixels.chunks_exact(4).filter(|p| p[3] > 0).collect();
                    assert!(!drawn.is_empty());
                    let ink = |p: &&[u8]| {
                        p[..3]
                            .iter()
                            .all(|&c| if light { c == 0 } else { c == 255 })
                    };
                    let ember = |p: &&[u8]| p[0] > 200 && p[1] < 140 && p[2] < 90;
                    let blue = |p: &&[u8]| p[2] > 190 && p[0] < 140 && p[1] < 200;
                    assert!(
                        drawn.iter().all(|p| ink(p)
                            || p[3] < 255
                            || (glyph == Glyph::Attention && ember(p))
                            || (glyph == Glyph::Working && blue(p))),
                        "{} {light} {px}",
                        glyph.name()
                    );
                    assert_eq!(
                        drawn.iter().any(|p| p[3] == 255 && ember(p)),
                        glyph == Glyph::Attention,
                        "{} {light} {px}: its ember dot",
                        glyph.name()
                    );
                    assert_eq!(
                        drawn.iter().any(|p| p[3] == 255 && blue(p)),
                        glyph == Glyph::Working,
                        "{} {light} {px}: its blue dot",
                        glyph.name()
                    );
                }
            }
        }
    }

    #[test]
    fn the_states_look_different_on_windows() {
        let at = |g: Glyph| decode(&glyph_asset(g.name(), true, false, 32)).1;
        assert_ne!(at(Glyph::Idle), at(Glyph::Working));
        assert_ne!(at(Glyph::Idle), at(Glyph::Attention));
        assert_ne!(at(Glyph::Working), at(Glyph::Attention));
    }
}
