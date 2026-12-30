//! Trek themes in the app (`trek_core::themes` has the format and what applying one sets): the
//! themes on offer, the one on screen, the switch between two, the gallery in Settings ›
//! Appearance, and the themes folder, read again whenever it changes.
//!
//! A theme's colours become the kit's theme for Night and Paper (the base file's with the theme's
//! nine colours and what follows from them), its accent Trek's own accents (`palette`), its fonts
//! the interface's and the conversation's, and its corners every corner GPUI paints
//! (`set_corner_scale`). The switch cross-fades. Between two darks or two lights with the same
//! layout the colours and corners move from one theme's to the other's. Otherwise (light for
//! dark, fonts, sizes, art) it dissolves through the new theme's window colour: the old look
//! washes into it, the change happens at the middle under it, and the new look comes up out of
//! it, rather than every colour passing through grey. Reduce motion, or a motion scale of 0,
//! switches at once.

use crate::workspace::{Workspace, WorkspaceEvent};
use gpui_kit::component::highlighter::HighlightTheme;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, Theme as KitTheme, ThemeConfig,
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use trek_core::themes::{self as core, Colour, Palette, Theme};
use trek_i18n::{said, t};
use trek_palette::{Accent, ThemeAccents};

/// How long a switch takes at the designed pace, before the motion scale.
const SWITCH: Duration = Duration::from_millis(560);
/// How often the folder is looked at.
const WATCH_EVERY: Duration = Duration::from_millis(1500);
/// The veil's most, at the middle of a switch that changes the layout: enough that text moving
/// to its new place isn't seen doing it, little enough that the window doesn't blink.
const VEIL: f32 = 0.88;

/// The app's themes: what's on offer, what's wrong in the folder, and the one on screen.
pub struct Themes {
    /// Trek's own first, then the folder's by name.
    pub list: Vec<Theme>,
    pub problems: Vec<core::Problem>,
    /// The theme the window shows: its colours, fonts and corners.
    shown: Theme,
    dir: PathBuf,
    fingerprint: Vec<(String, u64, Option<std::time::SystemTime>)>,
    switch: Option<Switch>,
    /// The theme files running plugins bring: (id, file).
    plugin_files: Vec<(String, PathBuf)>,
    /// A theme an agent asked for (`themes/apply`) that isn't known yet, and when it asked: the
    /// plugin that brings it may still be being read (the two folders are looked at on one tick),
    /// so it waits a little for it (`APPLY_WAIT`).
    pending: Option<(String, Instant)>,
}

/// How long an asked-for theme waits for the plugin that brings it.
const APPLY_WAIT: Duration = Duration::from_secs(15);

impl Global for Themes {}

/// The conversation's family, while a theme sets it in another than the interface's.
struct ConversationFont(Option<SharedString>);

impl Global for ConversationFont {}

/// A switch under way.
struct Switch {
    to: Theme,
    start: Instant,
    duration: Duration,
    /// The kit's colours at each end, for the mode each is shown in.
    from_colours: Map<String, Value>,
    to_colours: Map<String, Value>,
    from_dark: bool,
    to_dark: bool,
    from_font: SharedString,
    to_font: SharedString,
    from_corners: f32,
    to_corners: f32,
    from_accents: ThemeAccents,
    to_accents: ThemeAccents,
    /// The new theme's window colour, when the switch dissolves through it: it changes light for
    /// dark, fonts, text sizes or art, so the old look washes into it and the new one comes up
    /// from it, with the change itself at the middle, under it. `None`: the colours move from one
    /// theme's to the other's, as two darks or two lights with the same layout do.
    veil: Option<Hsla>,
    /// The settings and fonts have been put on (past the middle).
    swapped: bool,
    _ticker: Task<()>,
}

// ---------- the kit's theme from a Trek theme ----------

/// The kit's base themes, Night and Paper, as Trek ships them (radii as this platform has them).
fn base(dark: bool) -> Map<String, Value> {
    let name = if dark { "Trek Night" } else { "Trek Paper" };
    serde_json::from_str::<Value>(&crate::assets::theme_json())
        .ok()
        .and_then(|set| {
            set["themes"]
                .as_array()?
                .iter()
                .find(|t| t["name"] == name)?
                .as_object()
                .cloned()
        })
        .unwrap_or_default()
}

/// `0xRRGGBBAA` from the kit's `#RRGGBB` or `#RRGGBBAA`.
fn rgba(v: &Value) -> Option<u32> {
    Colour::parse(v.as_str()?).map(|c| c.0)
}

/// `a` mixed with `b`, `t` of the way, in sRGB (alpha too).
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
    let mut out = 0;
    for s in [24, 16, 8, 0] {
        let v = ch(a, s) + (ch(b, s) - ch(a, s)) * t.clamp(0., 1.);
        out |= (v.round().clamp(0., 255.) as u32) << s;
    }
    out
}

/// The kit's colours for `palette`, over the base's: each of the nine sets the keys it stands for,
/// and the shades between (hovered and pressed rows, the switch's track) follow from them.
fn colours(palette: &Palette, dark: bool) -> Map<String, Value> {
    let base = base(dark);
    let mut colours = base
        .get("colors")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let get = |colours: &Map<String, Value>, key: &str| colours.get(key).and_then(rgba);
    macro_rules! set {
        ($key:expr, $c:expr) => {
            colours.insert($key.to_string(), Value::String(format!("#{:08X}", $c)))
        };
    }
    let opaque = |c: Colour| (c.rgb() << 8) | 0xFF;
    if let Some(window) = palette.window.map(opaque) {
        set!("background", window);
    }
    if let Some(sidebar) = palette.sidebar.map(opaque) {
        for key in [
            "sidebar.background",
            "title_bar.background",
            "title_bar.border",
            "list.background",
            "tab_bar.background",
            "list.head.background",
            "table.head.background",
        ] {
            set!(key, sidebar);
        }
    }
    if let Some(text) = palette.text.map(opaque) {
        for key in [
            "foreground",
            "caret",
            "popover.foreground",
            "sidebar.foreground",
            "accent.foreground",
            "secondary.foreground",
            "sidebar.accent.foreground",
            "tab.active.foreground",
            "group_box.foreground",
            "slider.background",
        ] {
            set!(key, text);
        }
    }
    if let Some(muted) = palette.muted.map(opaque) {
        set!("muted.foreground", muted);
        set!("tab.foreground", muted);
    }
    if let Some(border) = palette.border.map(opaque) {
        for key in [
            "border",
            "input.border",
            "sidebar.border",
            "window.border",
            "table.row.border",
        ] {
            set!(key, border);
        }
    }
    if let Some(raised) = palette.raised.map(opaque) {
        set!("popover.background", raised);
        set!("group_box.background", raised);
        if !dark {
            set!("accordion.background", raised);
            set!("tab.active.background", raised);
        }
    }
    // The accent tints links, selection, what's chosen and the main button (`primary`, which a
    // switch that's on wears too). Ember is never the kit's: it's "needs you" and Send, drawn by
    // `palette` (docs/COLOUR.md).
    if let Some(accent) = palette.accent.map(opaque) {
        let rgb = accent >> 8;
        let toward = if dark { 0xFFFFFFFF } else { 0x000000FF };
        let pressed = mix(accent, toward, 0.12);
        let on = palette.on_accent.map(opaque).unwrap_or_else(|| {
            let (white, ink) = (0xFFFFFF, 0x111111);
            if core::contrast(rgb, white) >= core::contrast(rgb, ink) {
                0xFFFFFFFF
            } else {
                0x111111FF
            }
        });
        for key in ["primary.background", "sidebar.primary.background"] {
            set!(key, accent);
        }
        // Focus is told by the same colour: the edge of what has the keyboard.
        set!("ring", (rgb << 8) | 0xB3);
        for key in ["primary.foreground", "sidebar.primary.foreground"] {
            set!(key, on);
        }
        // Under the pointer the fill moves away from its ink, so the label reads at least as
        // well as at rest.
        let away = if core::contrast(on >> 8, 0xFFFFFF) < core::contrast(on >> 8, 0x000000) {
            0x000000FF
        } else {
            0xFFFFFFFF
        };
        set!("primary.hover.background", mix(accent, away, 0.10));
        set!("primary.active.background", mix(accent, away, 0.18));
        for key in ["progress.bar.background", "drag.border", "link"] {
            set!(key, accent);
        }
        for key in ["link.hover", "link.active"] {
            set!(key, pressed);
        }
        set!("selection.background", (rgb << 8) | 0x40);
        set!("drop_target.background", (rgb << 8) | 0x22);
    }
    // What follows from the surfaces: the base's own shades, moved with them.
    let window = get(&colours, "background").unwrap_or(0x000000FF);
    let text = get(&colours, "foreground").unwrap_or(0xFFFFFFFF);
    let sidebar = get(&colours, "sidebar.background").unwrap_or(window);
    // The veil behind a dialog darkens the page in the theme's own tone, as opaque as the base's.
    let moved = palette.window.is_some() || palette.text.is_some();
    if let Some(veil) = get(&colours, "overlay").filter(|_| moved) {
        let light = |c: u32| core::contrast(c >> 8, 0x000000);
        let tone = if light(text) < light(window) {
            text
        } else {
            mix(window, 0x000000FF, 0.6)
        };
        set!("overlay", (tone & !0xFF) | (veil & 0xFF));
    }
    if let Some(surface) = palette.surface.map(opaque) {
        let hover = mix(surface, text, 0.035);
        let pressed = mix(surface, text, 0.07);
        for key in [
            "muted.background",
            "secondary.background",
            "accent.background",
            "sidebar.accent.background",
            "tab_bar.segmented.background",
            "skeleton.background",
        ] {
            set!(key, surface);
        }
        if dark {
            set!("accordion.background", surface);
            set!("tab.active.background", surface);
        }
        for key in [
            "secondary.hover.background",
            "list.hover.background",
            "table.hover.background",
            "accordion.hover.background",
        ] {
            set!(key, hover);
        }
        set!("secondary.active.background", pressed);
        set!("list.active.background", pressed);
        set!(
            "switch.background",
            mix(surface, text, if dark { 0.13 } else { 0.16 })
        );
        set!("scrollbar.thumb.background", mix(surface, text, 0.1));
        set!("scrollbar.thumb.hover.background", mix(surface, text, 0.18));
    }
    if palette.window.is_some() || palette.sidebar.is_some() {
        set!("list.even.background", mix(window, sidebar, 0.5));
        set!("table.background", mix(window, sidebar, 0.5));
    }
    colours
}

/// The kit's theme config for `theme` in dark or light, with `font` for the interface.
fn config(
    colours: &Map<String, Value>,
    dark: bool,
    font: &str,
    name: &str,
) -> Option<Rc<ThemeConfig>> {
    let mut theme = base(dark);
    theme.insert("name".into(), Value::String(name.to_string()));
    theme.insert("font.family".into(), Value::String(font.to_string()));
    theme.insert("colors".into(), Value::Object(colours.clone()));
    match serde_json::from_value::<ThemeConfig>(Value::Object(theme)) {
        Ok(config) => Some(Rc::new(config)),
        Err(e) => {
            tracing::warn!("theme {name}: the kit couldn't read it: {e}");
            None
        }
    }
}

/// The kit's colours for `theme` in dark or light: its nine (`colours`), then any of the kit's own
/// it sets by key (`[dark.kit]`), which have the last word.
fn theme_colours(theme: &Theme, dark: bool) -> Map<String, Value> {
    let mut out = colours(theme.palette(dark), dark);
    for (key, c) in theme.kit(dark) {
        out.insert(key.clone(), Value::String(c.hex()));
    }
    // Trek's red words are for Trek's red: a theme with a red of its own has its words from it.
    let sets = |k: &str| theme.kit(dark).contains_key(k);
    if sets("danger.background") && !sets("button.danger.foreground") {
        out.remove("button.danger.foreground");
    }
    out
}

/// The kit's colour keys (the base theme's): what `[dark.kit]` may set.
fn kit_keys(dark: bool) -> Vec<String> {
    base(dark)
        .get("colors")
        .and_then(Value::as_object)
        .map(|c| c.keys().cloned().collect())
        .unwrap_or_default()
}

fn config_for(theme: &Theme, dark: bool) -> Option<Rc<ThemeConfig>> {
    let name = format!(
        "{} {}",
        if dark { "Trek Night" } else { "Trek Paper" },
        theme.id
    );
    config(
        &theme_colours(theme, dark),
        dark,
        theme.ui_font.family(),
        &name,
    )
}

/// The kit's themes for Night and Paper while a theme other than Trek's own is on screen
/// (`apply_theme` puts them up); `None` for Trek's, which are the shipped ones.
pub fn configs(cx: &App) -> Option<(Rc<ThemeConfig>, Rc<ThemeConfig>)> {
    let shown = &cx.try_global::<Themes>()?.shown;
    if shown.is_default() {
        return None;
    }
    Some((config_for(shown, true)?, config_for(shown, false)?))
}

fn accent(palette: &Palette) -> Option<Accent> {
    let accent = palette.accent?;
    let on = palette.on_accent.map(Colour::rgb).unwrap_or_else(|| {
        if core::contrast(accent.rgb(), 0xFFFFFF) >= 3. {
            0xFFFFFF
        } else {
            0x111111
        }
    });
    Some(Accent {
        accent: rgb(accent.rgb()).into(),
        on_accent: rgb(on).into(),
    })
}

fn accents(theme: &Theme) -> ThemeAccents {
    ThemeAccents {
        dark: accent(&theme.dark),
        light: accent(&theme.light),
    }
}

/// The conversation's family while `theme` sets it apart from the interface's.
fn conversation(theme: &Theme) -> Option<SharedString> {
    (theme.conversation_font != theme.ui_font)
        .then(|| SharedString::from(theme.conversation_font.family()))
}

/// The family the conversation is set in, when a theme sets it in another than the interface's
/// (answers, notes and the user's messages take it).
pub fn conversation_font(cx: &App) -> Option<SharedString> {
    cx.try_global::<ConversationFont>()?.0.clone()
}

/// What the theme on screen sets besides colours and type (`trek_core::themes::Look`): the
/// views that draw messages, the composer, the hiker and agents' marks read it.
struct ShownLook(Rc<core::Look>);

impl Global for ShownLook {}

/// The look of the theme on screen: Trek's own (`Look::default`) unless a theme sets one.
pub fn look(cx: &App) -> Rc<core::Look> {
    cx.try_global::<ShownLook>()
        .map(|l| l.0.clone())
        .unwrap_or_default()
}

/// Put `theme`'s look up: line weight and shadows (every quad GPUI paints), the hiker's, and the
/// rest for the views to read.
fn show_look(theme: &Theme, cx: &mut App) {
    set_border_scale(theme.look.borders);
    set_shadow_scale(theme.look.shadows);
    set_pills_follow(theme.look.pills_follow);
    trek_mascot::set_look(theme.look.hiker, theme.look.hiker_pack);
    cx.set_global(ShownLook(Rc::new(theme.look.clone())));
}

/// Put `theme`'s own parts up: Trek's accents, the corners, the conversation's font, its look.
/// The kit's theme is `apply_theme`'s (`configs`).
fn show(theme: &Theme, cx: &mut App) {
    trek_palette::set_theme_accents(accents(theme), cx);
    set_corner_scale(theme.corners);
    cx.set_global(ConversationFont(conversation(theme)));
    show_look(theme, cx);
}

// ---------- the list and the folder ----------

/// What Settings says of `theme`: Trek's own in the user's language, a file's as it's written.
fn description(theme: &Theme) -> String {
    match (&theme.origin, theme.id.as_str()) {
        (core::Origin::BuiltIn, core::DEFAULT) => t!("theme-about-trek"),
        (core::Origin::BuiltIn, "console") => t!("theme-about-console"),
        (core::Origin::BuiltIn, "journal") => t!("theme-about-journal"),
        (core::Origin::BuiltIn, "alpenglow") => t!("theme-about-alpenglow"),
        _ => theme.description.clone(),
    }
}

/// The themes among `scan` whose built-in art Trek has; the rest become problems.
fn known_art(scan: core::Scan) -> core::Scan {
    let mut out = core::Scan {
        themes: Vec::new(),
        problems: scan.problems,
    };
    let (dark_keys, light_keys) = (kit_keys(true), kit_keys(false));
    for t in scan.themes {
        let file = match &t.origin {
            core::Origin::File(file) => file.clone(),
            core::Origin::BuiltIn => PathBuf::from(&t.id),
        };
        let unknown = [("dark", true, &dark_keys), ("light", false, &light_keys)]
            .into_iter()
            .find_map(|(table, dark, keys)| {
                t.kit(dark)
                    .keys()
                    .find(|k| !keys.contains(k))
                    .map(|k| (table, k.clone()))
            });
        if let Some((table, key)) = unknown {
            out.problems.push(core::Problem {
                file,
                message: said!("theme-no-such-colour", table = table, key = key),
            });
            continue;
        }
        match t.art.as_deref() {
            Some(art)
                if art.starts_with("builtin:") && crate::backgrounds::piece_for(art).is_none() =>
            {
                let file = match &t.origin {
                    core::Origin::File(file) => file.clone(),
                    core::Origin::BuiltIn => PathBuf::from(&t.id),
                };
                out.problems.push(core::Problem {
                    file,
                    message: said!("theme-no-such-art", art = art),
                });
            }
            _ => out.themes.push(t),
        }
    }
    out
}

/// The themes running plugins bring, read from their files: those Trek can use, and the
/// problems of the rest.
fn plugin_themes(files: &[(String, PathBuf)]) -> core::Scan {
    let mut out = core::Scan::default();
    for (id, file) in files {
        let text = match std::fs::read_to_string(file) {
            Ok(t) => t,
            Err(e) => {
                out.problems.push(core::Problem {
                    file: file.clone(),
                    message: said!("theme-unreadable", error = e.to_string()),
                });
                continue;
            }
        };
        match core::parse(id, &text, core::Origin::File(file.clone())) {
            Ok(t) => out.themes.push(t),
            Err(message) => out.problems.push(core::Problem {
                file: file.clone(),
                message,
            }),
        }
    }
    known_art(out)
}

fn full_list(found: Vec<Theme>) -> Vec<Theme> {
    let mut list = core::built_in();
    let mut found = found;
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list.extend(found);
    list
}

/// The theme called `id` among what's on offer.
pub fn find(id: &str, cx: &App) -> Option<Theme> {
    cx.try_global::<Themes>()?
        .list
        .iter()
        .find(|t| t.id == id)
        .cloned()
}

/// The themes on offer, Trek's own first.
pub fn list(cx: &App) -> Vec<Theme> {
    cx.try_global::<Themes>()
        .map(|t| t.list.clone())
        .unwrap_or_else(core::built_in)
}

/// The looks that are loose files in the themes folder (made before plugins carried them, or by
/// hand): Settings › Plugins lists them beside the plugins, as looks. A plugin's own are not here.
pub fn loose_looks(cx: &App) -> Vec<Theme> {
    let Some(t) = cx.try_global::<Themes>() else {
        return Vec::new();
    };
    t.list
        .iter()
        .filter(
            |l| matches!(&l.origin, core::Origin::File(f) if f.parent() == Some(t.dir.as_path())),
        )
        .cloned()
        .collect()
}

/// Delete the loose look `id`'s file. The theme folder is read again at once: a look that was on
/// screen gives way to Trek's own.
pub fn delete_look(id: &str, ws: &Entity<Workspace>, cx: &mut App) -> Result<(), String> {
    let theme = find(id, cx).ok_or_else(|| t!("theme-no-such-look"))?;
    let core::Origin::File(file) = &theme.origin else {
        return Err(t!("theme-look-built-in"));
    };
    if file.parent() != cx.try_global::<Themes>().map(|t| t.dir.as_path()) {
        return Err(t!("theme-look-of-plugin"));
    }
    std::fs::remove_file(file).map_err(|e| {
        t!(
            "theme-look-not-deleted",
            file = file.display().to_string(),
            error = e.to_string()
        )
    })?;
    reread(ws, cx);
    Ok(())
}

/// The theme files Trek couldn't use, and why (Settings lists them under the tiles).
pub fn problems(cx: &App) -> Vec<core::Problem> {
    cx.try_global::<Themes>()
        .map(|t| t.problems.clone())
        .unwrap_or_default()
}

/// Whether a switch is under way (the capture build's `look is` waits it out).
pub fn switching(cx: &App) -> bool {
    cx.try_global::<Themes>()
        .is_some_and(|t| t.switch.is_some())
}

/// The id of the theme on screen.
pub fn shown_id(cx: &App) -> String {
    cx.try_global::<Themes>()
        .map(|t| t.shown.id.clone())
        .unwrap_or_else(|| core::DEFAULT.into())
}

/// Read the folder, put up the theme the settings name (Trek's own if it's gone), and look at the
/// folder again every so often. Before `apply_theme` and before any window opens.
pub fn init(ws: &Entity<Workspace>, cx: &mut App) {
    let dir = core::dir();
    let fingerprint = core::fingerprint(&dir);
    let scan = known_art(core::scan(&dir));
    core::write_problems(&dir, &scan.problems);
    let list = full_list(scan.themes);
    let id = ws.read(cx).settings.appearance.trek_theme.clone();
    let shown = list
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .unwrap_or_else(Theme::trek);
    show(&shown, cx);
    cx.set_global(Themes {
        list,
        problems: scan.problems,
        shown,
        dir,
        fingerprint,
        switch: None,
        plugin_files: Vec::new(),
        pending: None,
    });
    watch(ws.downgrade(), cx);
}

fn watch(ws: WeakEntity<Workspace>, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(WATCH_EVERY).await;
            let Some(dir) = cx.update(|cx| cx.try_global::<Themes>().map(|t| t.dir.clone())) else {
                break;
            };
            // The plugins folder is looked at on the same tick: one timer for both.
            let plugins_dir = cx.update(|cx| crate::plugins::watched_dir(cx));
            let (now, plugins) = cx
                .background_spawn(async move {
                    (
                        core::fingerprint(&dir),
                        plugins_dir.map(|d| crate::plugins::look(&d)),
                    )
                })
                .await;
            let gone = cx.update(|cx| {
                let Some(ws) = ws.upgrade() else {
                    return true;
                };
                if let Some((print, asked)) = plugins {
                    crate::plugins::looked(print, asked, &ws, cx);
                }
                if cx
                    .try_global::<Themes>()
                    .is_some_and(|t| t.fingerprint != now)
                {
                    reread(&ws, cx);
                }
                false
            });
            if gone {
                break;
            }
        }
    })
    .detach();
}

/// Read the themes folder again: what's new is on offer, a bad file is said once, the theme on
/// screen takes what its file changed, and a theme an agent asked for (`themes/apply`) goes up.
pub fn reread(ws: &Entity<Workspace>, cx: &mut App) {
    let Some(dir) = cx.try_global::<Themes>().map(|t| t.dir.clone()) else {
        return;
    };
    let fingerprint = core::fingerprint(&dir);
    let mut scan = known_art(core::scan(&dir));
    let from_plugins = plugin_themes(&cx.global::<Themes>().plugin_files);
    for t in from_plugins.themes {
        if !scan.themes.iter().any(|f| f.id == t.id)
            && !core::built_in().iter().any(|b| b.id == t.id)
        {
            scan.themes.push(t);
        }
    }
    let asked = core::take_apply_request(&dir).map(|id| (id, Instant::now()));
    let waiting = asked.or_else(|| cx.global::<Themes>().pending.clone());
    let mut problems = scan.problems;
    problems.extend(from_plugins.problems);
    let (request, pending) = match waiting {
        Some((id, _))
            if core::built_in()
                .iter()
                .chain(&scan.themes)
                .any(|t| t.id == id) =>
        {
            (Some(id), None)
        }
        Some((id, at)) if at.elapsed() < APPLY_WAIT => (None, Some((id, at))),
        Some((id, _)) => {
            problems.push(core::Problem {
                file: dir.join(core::APPLY_FILE),
                message: said!("theme-none-called", id = id),
            });
            (None, None)
        }
        None => (None, None),
    };
    cx.global_mut::<Themes>().pending = pending;
    core::write_problems(&dir, &problems);
    let list = full_list(scan.themes);
    let themes = cx.global::<Themes>();
    let new_problems: Vec<core::Problem> = problems
        .iter()
        .filter(|p| !themes.problems.contains(p))
        .cloned()
        .collect();
    let shown = themes.shown.clone();
    // The theme on screen, as the folder (and the plugins) have it now. One that has gone bad
    // stays as it was until it's fixed; one that has gone is Trek's own again.
    let now_shown = if shown.is_default() || shown.origin == core::Origin::BuiltIn {
        Some(shown.clone())
    } else if let Some(t) = list.iter().find(|t| t.id == shown.id) {
        Some(t.clone())
    } else if problems
        .iter()
        .any(|p| core::slug(&stem(&p.file)) == shown.id)
    {
        Some(shown.clone())
    } else {
        None
    };
    {
        let themes = cx.global_mut::<Themes>();
        themes.list = list;
        themes.problems = problems;
        themes.fingerprint = fingerprint;
    }
    if let Some(p) = new_problems.first() {
        let name = p
            .file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ws.update(cx, |_, cx| {
            cx.emit(WorkspaceEvent::Toast {
                message: t!(
                    "theme-not-loaded-why",
                    name = name,
                    why = first_line(&p.message.shown())
                ),
                undo: None,
            })
        });
    }
    match now_shown {
        None => switch_to(core::DEFAULT, ws, cx),
        Some(now) if now != shown => {
            ws.update(cx, |ws, cx| {
                core::reapply_changes(&shown, &now, &mut ws.settings.appearance);
                ws.save_settings(cx);
            });
            cx.global_mut::<Themes>().shown = now.clone();
            show(&now, cx);
            let choice = ws.read(cx).settings.appearance.theme;
            crate::apply_theme(choice, None, cx);
        }
        Some(_) => {}
    }
    if let Some(id) = request
        && find(&id, cx).is_some()
    {
        switch_to(&id, ws, cx);
    }
    ws.update(cx, |_, cx| cx.notify());
}

/// The themes running plugins bring, (id, file) each, as the plugins folder was just read: the
/// list is read again (a plugin's theme file may have been edited, which the themes folder's
/// own watch doesn't see), the one on screen takes what its file changed, and a plugin's theme
/// on screen whose plugin went is Trek's own again. Nothing is read when no plugin brings a
/// theme, before or now.
pub fn set_plugin_themes(files: Vec<(String, PathBuf)>, ws: &Entity<Workspace>, cx: &mut App) {
    if !cx.has_global::<Themes>() {
        return;
    }
    let themes = cx.global_mut::<Themes>();
    if themes.plugin_files.is_empty() && files.is_empty() {
        return;
    }
    themes.plugin_files = files;
    reread(ws, cx);
    // The theme the settings name may be a plugin's, which wasn't there when the themes were
    // first read (plugins are read after them): it goes up now, with no switch to watch.
    let wanted = ws.read(cx).settings.appearance.trek_theme.clone();
    if wanted != shown_id(cx)
        && !switching(cx)
        && let Some(theme) = find(&wanted, cx)
    {
        cx.global_mut::<Themes>().shown = theme.clone();
        show(&theme, cx);
        let choice = ws.read(cx).settings.appearance.theme;
        crate::apply_theme(choice, None, cx);
    }
}

fn stem(path: &std::path::Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn first_line(message: &str) -> &str {
    message.lines().next().unwrap_or(message)
}

// ---------- switching ----------

/// Switch to theme `id`: its settings go on and its look comes up, cross-fading from the one
/// on screen (at once with Reduce motion or a motion scale of 0).
pub fn switch_to(id: &str, ws: &Entity<Workspace>, cx: &mut App) {
    let Some(to) = find(id, cx) else {
        return;
    };
    let themes = cx.global::<Themes>();
    let from = match &themes.switch {
        // Mid-switch: the new one starts from where this one was going.
        Some(s) => s.to.clone(),
        None => themes.shown.clone(),
    };
    // A switch cut short before its middle never put its look on: a plugin it was bringing up is
    // displaced all the same (on only while its look is the one on screen).
    let cut_short = themes
        .switch
        .as_ref()
        .filter(|s| !s.swapped && s.to.id != to.id)
        .map(|s| s.to.id.clone());
    let appearance = ws.read(cx).settings.appearance.clone();
    if from == to && appearance.trek_theme == to.id {
        return;
    }
    if let Some(cut) = cut_short {
        crate::plugins::look_changed(&cut, &to.id, ws, cx);
    }
    let pace = if appearance.motion_scale.is_finite() {
        appearance.motion_scale.clamp(0., 3.)
    } else {
        1.
    };
    let motion = ws.read(cx).motion(cx) && pace > 0.;
    if !motion {
        cx.global_mut::<Themes>().switch = None;
        finish(to, ws, cx);
        return;
    }
    let mut after = appearance.clone();
    core::apply(&to, &mut after);
    let from_dark = cx.theme().mode.is_dark();
    let to_dark = match after.theme {
        trek_core::settings::ThemeChoice::Night => true,
        trek_core::settings::ThemeChoice::Paper => false,
        trek_core::settings::ThemeChoice::System => matches!(
            cx.window_appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    let reflows = from_dark != to_dark
        || from.ui_font != to.ui_font
        || from.conversation_font != to.conversation_font
        || appearance.ui_font_size() != after.ui_font_size()
        || appearance.transcript_font_size() != after.transcript_font_size()
        || appearance.background != after.background
        || appearance.background_placement != after.background_placement
        || appearance.glass != after.glass;
    let ws_weak = ws.downgrade();
    let ticker = cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let done = cx.update(|cx| match ws_weak.upgrade() {
                Some(ws) => step(&ws, cx),
                None => true,
            });
            if done {
                break;
            }
        }
    });
    let to_colours = theme_colours(&to, to_dark);
    let veil = reflows.then(|| {
        let window = to_colours
            .get("background")
            .and_then(rgba)
            .unwrap_or(0x000000FF);
        Hsla::from(rgb(window >> 8))
    });
    let switch = Switch {
        from_colours: theme_colours(&from, from_dark),
        to_colours,
        from_dark,
        to_dark,
        from_font: from.ui_font.family().into(),
        to_font: to.ui_font.family().into(),
        from_corners: from.corners,
        to_corners: to.corners,
        from_accents: accents(&from),
        to_accents: accents(&to),
        veil,
        swapped: false,
        start: crate::motion::now(cx),
        duration: SWITCH.mul_f32(pace),
        to,
        _ticker: ticker,
    };
    cx.global_mut::<Themes>().switch = Some(switch);
    step(ws, cx);
}

/// The settings and the look of `to`, all at once.
fn finish(to: Theme, ws: &Entity<Workspace>, cx: &mut App) {
    let from = ws.read(cx).settings.appearance.trek_theme.clone();
    ws.update(cx, |ws, cx| {
        core::apply(&to, &mut ws.settings.appearance);
        ws.save_settings(cx);
    });
    cx.global_mut::<Themes>().shown = to.clone();
    show(&to, cx);
    let choice = ws.read(cx).settings.appearance.theme;
    crate::apply_theme(choice, None, cx);
    // A plugin's look that this one displaced is off in Settings › Plugins.
    crate::plugins::look_changed(&from, &to.id, ws, cx);
}

/// `t` (0 to 1) eased in and out.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn lerp_colours(a: &Map<String, Value>, b: &Map<String, Value>, t: f32) -> Map<String, Value> {
    let mut out = b.clone();
    for (key, to) in b {
        if let (Some(from), Some(to)) = (a.get(key).and_then(rgba), rgba(to)) {
            out.insert(
                key.clone(),
                Value::String(format!("#{:08X}", mix(from, to, t))),
            );
        }
    }
    out
}

fn lerp_accent(a: Option<Accent>, b: Option<Accent>, t: f32, past_middle: bool) -> Option<Accent> {
    match (a, b) {
        (Some(a), Some(b)) => Some(Accent {
            accent: lerp_hsla(a.accent, b.accent, t),
            on_accent: lerp_hsla(a.on_accent, b.on_accent, t),
        }),
        _ if past_middle => b,
        _ => a,
    }
}

fn lerp_hsla(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba {
        r: l(a.r, b.r),
        g: l(a.g, b.g),
        b: l(a.b, b.b),
        a: l(a.a, b.a),
    }
    .into()
}

/// The middle of the switch: `to`'s settings go on and are saved, its fonts and look come up,
/// and a plugin's look it displaces is off. Once per switch, on whichever frame first finds it
/// past the middle, the last one included: a frame that comes late (a busy main thread, a slow
/// renderer) can find the switch already over, and the look left on screen must still be the
/// one the settings keep, or the next launch puts the old one back.
fn swap(ws: &Entity<Workspace>, cx: &mut App) {
    let Some(s) = cx.global_mut::<Themes>().switch.as_mut() else {
        return;
    };
    if s.swapped {
        return;
    }
    s.swapped = true;
    let to = s.to.clone();
    let from = ws.read(cx).settings.appearance.trek_theme.clone();
    ws.update(cx, |ws, cx| {
        core::apply(&to, &mut ws.settings.appearance);
        ws.save_settings(cx);
    });
    cx.global_mut::<Themes>().shown = to.clone();
    cx.set_global(ConversationFont(conversation(&to)));
    show_look(&to, cx);
    crate::plugins::look_changed(&from, &to.id, ws, cx);
}

/// Tests: the switch's next frame comes `late` after its start, as one does when the main thread
/// was held (a slow renderer, a busy turn), and runs. The test clock steps a timer at its own
/// deadline, so a late frame has to be made.
#[cfg(any(test, feature = "test-support"))]
pub fn frame_late(late: Duration, ws: &Entity<Workspace>, cx: &mut App) {
    if let Some(s) = cx.global_mut::<Themes>().switch.as_mut() {
        s.start = s
            .start
            .checked_sub(late)
            .expect("the clock is further along than that");
    }
    step(ws, cx);
}

/// One frame of the switch; whether it's over.
fn step(ws: &Entity<Workspace>, cx: &mut App) -> bool {
    let now = crate::motion::now(cx);
    let Some(s) = cx.global::<Themes>().switch.as_ref() else {
        return true;
    };
    let t = (now.saturating_duration_since(s.start).as_secs_f32() / s.duration.as_secs_f32())
        .clamp(0., 1.);
    let start = s.start;
    if t >= 0.5 && !s.swapped {
        swap(ws, cx);
    }
    // What `swap` set off (a plugin turned off, the folders read again) may have ended this
    // switch or begun another, which steps itself: this one's frames are over.
    let Some(s) = cx
        .global::<Themes>()
        .switch
        .as_ref()
        .filter(|s| s.start == start)
    else {
        return true;
    };
    if t >= 1. {
        let to = cx.global_mut::<Themes>().switch.take().map(|s| s.to);
        if let Some(to) = to {
            cx.global_mut::<Themes>().shown = to.clone();
            show(&to, cx);
            let choice = ws.read(cx).settings.appearance.theme;
            crate::apply_theme(choice, None, cx);
        }
        return true;
    }
    let e = ease(t);
    let past = t >= 0.5;
    let dark = if past { s.to_dark } else { s.from_dark };
    let font = if past { &s.to_font } else { &s.from_font };
    // Dissolving, each end's colours stand until the middle, under the veil; else they move.
    let colours = match (s.veil, past) {
        (Some(_), false) => s.from_colours.clone(),
        (Some(_), true) => s.to_colours.clone(),
        (None, _) => lerp_colours(&s.from_colours, &s.to_colours, e),
    };
    let accents = ThemeAccents {
        dark: lerp_accent(s.from_accents.dark, s.to_accents.dark, e, past),
        light: lerp_accent(s.from_accents.light, s.to_accents.light, e, past),
    };
    let corners = s.from_corners + (s.to_corners - s.from_corners) * e;
    let config = config(&colours, dark, font, "Trek switching");
    trek_palette::set_theme_accents(accents, cx);
    set_corner_scale(corners);
    if let Some(config) = config {
        let size = ws.read(cx).settings.appearance.ui_font_size();
        KitTheme::update(cx, |theme| {
            theme.apply_config(&config);
            theme.font_size = px(size);
            theme.highlight_theme = if dark {
                HighlightTheme::default_dark()
            } else {
                HighlightTheme::default_light()
            };
        });
    }
    false
}

/// What covers the window over the middle of a switch that dissolves: the new theme's window
/// colour, coming up and going again.
pub fn veil(cx: &App) -> Option<AnyElement> {
    let s = cx.try_global::<Themes>()?.switch.as_ref()?;
    let colour = s.veil?;
    let t = (crate::motion::now(cx)
        .saturating_duration_since(s.start)
        .as_secs_f32()
        / s.duration.as_secs_f32())
    .clamp(0., 1.);
    let alpha = VEIL * (std::f32::consts::PI * t).sin().powf(0.7);
    Some(
        div()
            .id("theme-veil")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(colour.opacity(alpha))
            .into_any_element(),
    )
}

// ---------- Settings › Appearance ----------

/// The colours a theme's tile is drawn in: its own, for the light or dark it puts the window in.
struct Swatch {
    window: Hsla,
    sidebar: Hsla,
    surface: Hsla,
    text: Hsla,
    muted: Hsla,
    border: Hsla,
    accent: Hsla,
}

fn swatch(theme: &Theme, dark: bool) -> Swatch {
    let c = theme_colours(theme, dark);
    let get = |key: &str| -> Hsla {
        let v = c.get(key).and_then(rgba).unwrap_or(0x808080FF);
        Rgba {
            r: ((v >> 24) & 0xFF) as f32 / 255.,
            g: ((v >> 16) & 0xFF) as f32 / 255.,
            b: ((v >> 8) & 0xFF) as f32 / 255.,
            a: (v & 0xFF) as f32 / 255.,
        }
        .into()
    };
    Swatch {
        window: get("background"),
        sidebar: get("sidebar.background"),
        surface: get("muted.background"),
        text: get("foreground"),
        muted: get("muted.foreground"),
        border: get("border"),
        accent: get("primary.background"),
    }
}

/// A theme tile's size in Settings: two to a row in the page's column.
const TILE_W: f32 = 272.;
const TILE_H: f32 = 148.;
/// Between a picture of a look and its frame, whose round corners don't clip it.
pub const MAT: f32 = crate::scale::space::XS;

/// A miniature of the window in `theme`: the sidebar, a message and an answer in its fonts, the
/// composer with its send button, over its art when it has art everywhere.
fn miniature(theme: &Theme, dark: bool, corner_scale_now: f32) -> Div {
    use crate::scale::radius;
    let s = swatch(theme, dark);
    // GPUI scales every corner by the theme on screen's; undo that, so the tile shows its own.
    let own = |r: f32| {
        if corner_scale_now > 0.05 {
            r * theme.corners / corner_scale_now
        } else {
            r * theme.corners
        }
    };
    // Its art where it puts it: behind the sidebar (and ASCII art always there), or across the
    // chat under the scrim the chat itself would lay (`backgrounds::chat_layer`). Art for the
    // new-thread screen alone isn't in the miniature.
    use trek_core::settings::BackgroundPlacement as Place;
    let place = theme.art.as_deref().map(|art| {
        if crate::backgrounds::collection_of(art).sidebar_only() {
            Place::Everywhere
        } else {
            theme.placement
        }
    });
    let art = (place == Some(Place::Everywhere))
        .then(|| theme.art.clone())
        .flatten();
    let chat_art = (place == Some(Place::Chat))
        .then(|| theme.art.clone())
        .flatten();
    let line = |w: f32, c: Hsla| div().h(px(4.)).w(px(w)).rounded_full().bg(c);
    let conversation: SharedString = theme.conversation_font.family().into();
    div()
        .w(px(TILE_W))
        .h(px(TILE_H))
        .relative()
        .bg(s.window)
        .overflow_hidden()
        .when_some(art.clone(), |el, art| {
            el.child(
                img(crate::backgrounds::thumbnail(&art, dark))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
        })
        .child(
            h_flex()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(
                    v_flex()
                        .w(px(68.))
                        .h_full()
                        .bg(if art.is_some() {
                            s.sidebar.opacity((0.5 + theme.dim * 0.6).min(0.92))
                        } else {
                            s.sidebar
                        })
                        .border_r_1()
                        .border_color(s.border)
                        .pt(px(16.))
                        .px(px(12.))
                        .gap(px(8.))
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .child(div().size(px(5.)).rounded_full().bg(s.accent))
                                .child(line(30., s.text.opacity(0.75))),
                        )
                        .child(line(42., s.muted.opacity(0.55)))
                        .child(line(34., s.muted.opacity(0.55)))
                        .child(line(38., s.muted.opacity(0.55)))
                        .child(line(26., s.muted.opacity(0.55))),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .h_full()
                        .relative()
                        .bg(s.window)
                        .when_some(chat_art, |el, art| {
                            el.child(crate::backgrounds::chat_layer(
                                &art,
                                theme.dim,
                                s.window,
                                &[(s.text, crate::backgrounds::TEXT_RATIO)],
                                dark,
                            ))
                        })
                        .pt(px(12.))
                        .px(px(16.))
                        .pb(px(12.))
                        .gap(px(6.))
                        .child(
                            h_flex().justify_end().child(
                                div()
                                    .h(px(14.))
                                    .w(px(78.))
                                    // scale: ok, a message bubble in a theme's miniature
                                    .rounded(px(own(radius::TAG)))
                                    .bg(s.surface),
                            ),
                        )
                        .child(
                            div()
                                .font_family(conversation)
                                // scale: ok, a sample of the theme's type in its miniature
                                .text_size(px(20.))
                                .line_height(px(22.))
                                .text_color(s.text)
                                .child("Ag"),
                        )
                        .child(line(150., s.text.opacity(0.5)))
                        .child(line(170., s.text.opacity(0.5)))
                        .child(line(112., s.text.opacity(0.5)))
                        .child(
                            h_flex()
                                .mt_auto()
                                .h(px(24.))
                                .w_full()
                                .px(px(8.))
                                // scale: ok, the composer in a theme's miniature
                                .rounded(px(own(radius::TAG)))
                                .border_1()
                                .border_color(s.border)
                                .bg(s.surface)
                                .child(line(54., s.muted.opacity(0.5)))
                                .child(
                                    div()
                                        .ml_auto()
                                        .size(px(12.))
                                        // scale: ok, Send in a theme's miniature
                                        .rounded(px(own(3.)))
                                        .bg(s.accent),
                                ),
                        ),
                ),
        )
}

/// The colours the Light or dark tiles draw Night (`dark`) or Paper in while a theme is on
/// screen: its own window, sidebar, a line and its accent, as `0xRRGGBB`. `None` for Trek's own.
pub fn mode_tile(dark: bool, cx: &App) -> Option<(u32, u32, u32, u32)> {
    let shown = &cx.try_global::<Themes>()?.shown;
    if shown.is_default() {
        return None;
    }
    let c = theme_colours(shown, dark);
    let get = |key: &str| c.get(key).and_then(rgba).unwrap_or(0x808080FF);
    Some((
        get("background") >> 8,
        get("sidebar.background") >> 8,
        mix(get("border"), get("muted.foreground"), 0.35) >> 8,
        get("primary.background") >> 8,
    ))
}

/// Settings › Appearance › Theme: a tile for each theme, the one in use ringed; then what's wrong
/// in the folder, if anything, and where the folder is.
pub fn gallery(ws: &Entity<Workspace>, cx: &App) -> AnyElement {
    use crate::scale::{radius, text};
    let theme = cx.theme().clone();
    let dark_now = theme.mode.is_dark();
    let current = shown_id(cx);
    let corner_now = corner_scale();
    let problems = cx
        .try_global::<Themes>()
        .map(|t| t.problems.clone())
        .unwrap_or_default();
    let tiles = list(cx).into_iter().map(|t| {
        let selected = t.id == current;
        let dark = match t.mode {
            core::Mode::Dark => true,
            core::Mode::Light => false,
            core::Mode::Any => dark_now,
        };
        let id = t.id.clone();
        let ws = ws.clone();
        let preview = if t.is_default() {
            // Trek's own is Night and Paper: half of each.
            h_flex()
                .size_full()
                .child(
                    div()
                        .w(relative(0.5))
                        .h_full()
                        .overflow_hidden()
                        .child(miniature(&t, false, corner_now)),
                )
                .child(
                    div()
                        .w(relative(0.5))
                        .h_full()
                        .overflow_hidden()
                        .child(miniature(&t, true, corner_now).ml(px(-TILE_W / 2.))),
                )
        } else {
            div().size_full().child(miniature(&t, dark, corner_now))
        };
        v_flex()
            .id(SharedString::from(format!("trek-theme-{}", t.id)))
            .test_support()
            .w(px(TILE_W + 2. * (MAT + 1.)))
            .gap(px(crate::scale::space::M))
            .cursor_pointer()
            .child(
                div()
                    .w(px(TILE_W + 2. * (MAT + 1.)))
                    .h(px(TILE_H + 2. * (MAT + 1.)))
                    .p(px(MAT))
                    .rounded(px(crate::fluent::control(radius::BUTTON)))
                    .overflow_hidden()
                    .border_1()
                    .border_color(if selected {
                        theme.foreground.opacity(0.9)
                    } else {
                        theme.foreground.opacity(0.1)
                    })
                    // Inside the edge: an outer one fills the whole frame, mat and all.
                    .when(selected, |el| {
                        el.shadow(vec![BoxShadow {
                            color: theme.foreground.opacity(0.9),
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(0.),
                            spread_radius: px(2.),
                            inset: true,
                        }])
                    })
                    .child(preview),
            )
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_medium()
                            .text_color(if selected {
                                theme.foreground
                            } else {
                                theme.foreground.opacity(0.85)
                            })
                            .child(t.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(text::META))
                            .line_height(relative(1.4))
                            .text_color(theme.muted_foreground)
                            .child(description(&t)),
                    ),
            )
            .on_click(move |_, _, cx| switch_to(&id, &ws, cx))
    });
    let problem_rows = problems.into_iter().map(|p| {
        let name = p
            .file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        h_flex()
            .id(SharedString::from(format!("trek-theme-problem-{name}")))
            .test_support()
            .items_start()
            .gap(px(8.))
            .py(px(8.))
            .child(
                div().pt(px(2.)).child(
                    Icon::new(IconName::TriangleAlert)
                        .small()
                        .text_color(crate::palette::red(cx)),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .text_color(theme.foreground)
                            .child(t!("theme-not-loaded", name = name)),
                    )
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .font_family(theme.mono_font_family.clone())
                            .text_color(theme.muted_foreground)
                            .child(p.message.shown().into_owned()),
                    ),
            )
            .into_any_element()
    });
    let dir = cx
        .try_global::<Themes>()
        .map(|t| t.dir.clone())
        .unwrap_or_else(core::dir);
    v_flex()
        .gap(px(12.))
        .child(
            h_flex()
                .items_start()
                .flex_wrap()
                .gap(px(16.))
                .children(tiles),
        )
        .children(
            (!cx.try_global::<Themes>()
                .is_none_or(|t| t.problems.is_empty()))
            .then(|| crate::ui::group(problem_rows.collect(), cx)),
        )
        .child(
            h_flex()
                .gap(px(6.))
                .text_size(px(text::LABEL))
                .text_color(theme.muted_foreground)
                .child(t!("theme-files-in"))
                .child(
                    div()
                        .id("trek-themes-folder")
                        .test_support()
                        .cursor_pointer()
                        .text_color(theme.foreground.opacity(0.85))
                        .hover(|el| el.text_color(theme.foreground))
                        .child(SharedString::from(format!(
                            "{}{}",
                            core::DIR_NAME,
                            std::path::MAIN_SEPARATOR
                        )))
                        .on_click(move |_, _, cx| {
                            let _ = std::fs::create_dir_all(&dir);
                            cx.open_with_system(&dir);
                        }),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{Theme, base, colours, config_for, core, ease, mix, rgba};

    #[test]
    fn a_theme_s_colours_make_a_theme_the_kit_reads_with_its_fonts() {
        for t in core::built_in() {
            for dark in [true, false] {
                let config = config_for(&t, dark).expect("the kit reads it");
                assert_eq!(config.mode.is_dark(), dark, "{}", t.id);
                assert_eq!(
                    config.font_family.as_ref().map(|f| f.as_ref()),
                    Some(t.ui_font.family()),
                    "{}",
                    t.id
                );
                assert_eq!(
                    config.mono_font_family.as_ref().map(|f| f.as_ref()),
                    Some("JetBrains Mono NL")
                );
            }
        }
        // Trek's own changes nothing of the shipped colours.
        let trek = Theme::trek();
        for dark in [true, false] {
            assert_eq!(
                colours(trek.palette(dark), dark),
                base(dark)["colors"].as_object().unwrap().clone()
            );
        }
        // A theme's nine colours reach the keys they stand for.
        let console = core::built_in()
            .into_iter()
            .find(|t| t.id == "console")
            .unwrap();
        let c = colours(&console.dark, true);
        assert_eq!(c["background"], "#0B0D0CFF");
        // The accent takes the main button, links and selection; ember is never the kit's.
        assert_eq!(c["primary.background"], "#6BDB9AFF");
        assert_eq!(c["primary.foreground"], "#06140CFF");
        assert_eq!(c["ring"], "#6BDB9AB3");
        assert_eq!(c["link"], "#6BDB9AFF");
        assert_eq!(c["sidebar.background"], "#0E1110FF");
        assert_eq!(c["popover.background"], "#121615FF");
        assert_eq!(c["selection.background"], "#6BDB9A40");
    }

    /// `trek_core::themes::NIGHT` and `PAPER` are what text is checked against: the shipped file's.
    #[test]
    fn the_core_s_base_colours_are_the_shipped_ones() {
        for (dark, b) in [(true, core::NIGHT), (false, core::PAPER)] {
            let c = base(dark)["colors"].as_object().unwrap().clone();
            let rgb = |k: &str| rgba(&c[k]).unwrap() >> 8;
            assert_eq!(
                (
                    rgb("background"),
                    rgb("foreground"),
                    rgb("muted.foreground")
                ),
                (b.window, b.text, b.muted)
            );
        }
    }

    #[test]
    fn the_skill_names_every_piece_of_art_trek_has_and_built_ins_use_real_ones() {
        let (_, skill) = trek_core::skills::SHIPPED
            .iter()
            .find(|(n, _)| *n == core::SKILL)
            .unwrap();
        let named: Vec<&str> = skill
            .match_indices("`builtin:")
            .map(|(at, _)| {
                let rest = &skill[at + 1..];
                &rest[..rest.find('`').unwrap()]
            })
            .collect();
        for spec in &named {
            assert!(
                crate::backgrounds::piece_for(spec).is_some(),
                "the skill names {spec}, which Trek doesn't have"
            );
        }
        for piece in crate::backgrounds::PIECES {
            assert!(
                named.contains(&piece.spec().as_str()),
                "the skill leaves out {}",
                piece.spec()
            );
        }
        for t in core::built_in() {
            if let Some(art) = &t.art {
                assert!(
                    crate::backgrounds::piece_for(art).is_some(),
                    "{}: {art}",
                    t.id
                );
            }
        }
        let bad = core::Scan {
            themes: vec![
                core::parse(
                    "x",
                    "name = \"X\"\n[background]\nart = \"builtin:paintings/nowhere\"\n",
                    core::Origin::BuiltIn,
                )
                .unwrap(),
            ],
            problems: vec![],
        };
        let checked = super::known_art(bad);
        assert!(checked.themes.is_empty());
        assert!(checked.problems[0].message.contains("nowhere"));
    }

    /// Every example plugin's theme is one Trek takes whole: its kit colours name real keys.
    #[test]
    fn the_example_plugins_themes_read_and_name_real_kit_colours() {
        let mut seen = 0;
        for (name, files) in trek_core::plugins::examples::ALL {
            let manifest =
                std::str::from_utf8(files.iter().find(|(p, _)| *p == "plugin.toml").unwrap().1)
                    .unwrap();
            for (path, text) in files.iter().filter(|(p, _)| {
                p.ends_with(".toml") && *p != "plugin.toml" && manifest.contains(p)
            }) {
                let text = std::str::from_utf8(text).unwrap();
                let t = core::parse(name, text, core::Origin::BuiltIn)
                    .unwrap_or_else(|e| panic!("{name}/{path}: {e}"));
                let checked = super::known_art(core::Scan {
                    themes: vec![t],
                    problems: vec![],
                });
                assert!(
                    checked.problems.is_empty(),
                    "{name}/{path}: {:?}",
                    checked.problems
                );
                seen += 1;
            }
        }
        assert!(seen >= 1, "the terminal look at least");
        // A misspelt kit key is a problem, not a silent no-op.
        let t = core::parse(
            "x",
            "name = \"X\"\n[dark.kit]\n\"titlebar.background\" = \"#000000\"\n",
            core::Origin::BuiltIn,
        )
        .unwrap();
        let checked = super::known_art(core::Scan {
            themes: vec![t],
            problems: vec![],
        });
        assert!(checked.problems[0].message.contains("titlebar.background"));
    }

    /// Every kit colour the theme skill names for `[dark.kit]` is one the kit has.
    #[test]
    fn the_theme_skill_names_real_kit_colours() {
        let (_, skill) = trek_core::skills::SHIPPED
            .iter()
            .find(|(n, _)| *n == core::SKILL)
            .unwrap();
        let section = skill
            .split("### The kit's colours")
            .nth(1)
            .and_then(|s| s.split("\n## ").next())
            .expect("the section");
        let keys = super::kit_keys(true);
        let named: Vec<&str> = section
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|k| !k.starts_with('['))
            .collect();
        assert!(named.len() > 40, "{}", named.len());
        for k in named {
            assert!(keys.iter().any(|have| have == k), "the skill names {k}");
        }
    }

    /// The veil behind a dialog and a slider's bar are the theme's, not Trek's navy, dark and light.
    #[test]
    fn the_veil_and_the_slider_follow_the_theme() {
        for t in core::built_in().into_iter().filter(|t| t.id != "trek") {
            for dark in [true, false] {
                let c = colours(t.palette(dark), dark);
                let get = |k: &str| rgba(&c[k]).unwrap();
                let who = format!("{} dark={dark}", t.id);
                assert_eq!(c["slider.background"], c["foreground"], "{who}");
                let shipped = rgba(&base(dark)["colors"]["overlay"]).unwrap();
                let tone = if dark {
                    mix(get("background"), 0x000000FF, 0.6)
                } else {
                    get("foreground")
                };
                assert_eq!(get("overlay") >> 8, tone >> 8, "{who}");
                assert_eq!(get("overlay") & 0xFF, shipped & 0xFF, "{who}");
            }
        }
    }

    #[test]
    fn colours_mix_in_srgb_with_their_alpha() {
        assert_eq!(mix(0x000000FF, 0xFFFFFFFF, 0.5), 0x808080FF);
        assert_eq!(mix(0x10203040, 0x10203040, 0.7), 0x10203040);
        assert_eq!(mix(0x00000000, 0xFF0000FF, 1.), 0xFF0000FF);
        assert_eq!(ease(0.), 0.);
        assert_eq!(ease(1.), 1.);
        assert_eq!(ease(0.5), 0.5);
    }

    /// WCAG contrast of `fg` over `bg` (0xRRGGBBAA; a translucent `fg` laid on `bg` first).
    fn contrast(fg: u32, bg: u32) -> f64 {
        let lum = |c: u32| {
            let ch = |s: u32| {
                let v = ((c >> s) & 0xFF) as f64 / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(24) + 0.7152 * ch(16) + 0.0722 * ch(8)
        };
        let fg = mix(bg | 0xFF, fg | 0xFF, (fg & 0xFF) as f32 / 255.0);
        let (a, b) = (lum(fg), lum(bg | 0xFF));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Every look Trek offers, in dark and light: its built-in themes and the example plugins'.
    fn every_look() -> Vec<Theme> {
        let mut out = core::built_in();
        for (name, files) in trek_core::plugins::examples::ALL {
            let manifest =
                std::str::from_utf8(files.iter().find(|(p, _)| *p == "plugin.toml").unwrap().1)
                    .unwrap();
            for (path, text) in files.iter().filter(|(p, _)| {
                p.ends_with(".toml") && *p != "plugin.toml" && manifest.contains(p)
            }) {
                let text = std::str::from_utf8(text).unwrap();
                out.push(
                    core::parse(name, text, core::Origin::BuiltIn)
                        .unwrap_or_else(|e| panic!("{name}/{path}: {e}")),
                );
            }
        }
        out
    }

    /// A switch's knob shows on its track, on and off, and the track on the page (3:1), in every
    /// look: Night's accent is pale and its knob white, so the track is the one to give.
    #[test]
    fn a_switch_shows_on_and_off_in_every_look() {
        use gpui_kit::component::face::{contrast, switch_tracks};
        for t in every_look() {
            for dark in [true, false] {
                let c = super::theme_colours(&t, dark);
                let get = |k: &str| -> gpui_kit::Hsla {
                    let over = c.get("background").and_then(rgba).unwrap() | 0xFF;
                    let v = c.get(k).and_then(rgba).unwrap_or_else(|| panic!("{k}"));
                    gpui_kit::rgba(mix(over, v | 0xFF, (v & 0xFF) as f32 / 255.)).into()
                };
                let (page, knob) = (get("background"), get("switch.thumb.background"));
                let (off, on) =
                    switch_tracks(page, get("foreground"), get("primary.background"), knob);
                let who = format!("{} {}", t.id, if dark { "dark" } else { "light" });
                assert!(contrast(knob, off) >= 3., "{who}: the knob, off");
                assert!(contrast(knob, on) >= 3., "{who}: the knob, on");
                assert!(contrast(page, off) >= 3., "{who}: the track, off");
                assert!(contrast(page, on) >= 3., "{who}: the track, on");
            }
        }
    }

    /// A theme of the user's own may pick an accent its page swallows, or one as light as the
    /// knob: the switch still shows, on and off.
    #[test]
    fn a_switch_shows_whatever_a_theme_s_accent_is() {
        use gpui_kit::component::face::{contrast, switch_tracks};
        let c = |hex: u32| -> gpui_kit::Hsla { gpui_kit::rgb(hex).into() };
        let knob = gpui_kit::white();
        for (page, ink) in [
            (0x0A101C, 0xE3E8F2),
            (0xFFFFFF, 0x171B24),
            (0xFAF6EA, 0x2A2A20),
        ] {
            for accent in [0x10182A, 0xFAFAFA, 0xFFE94D, 0x000000, 0x3B82F6, 0x7F7F7F] {
                let (off, on) = switch_tracks(c(page), c(ink), c(accent), knob);
                for (name, track) in [("off", off), ("on", on)] {
                    let who = format!("{name}, accent {accent:06X} on {page:06X}");
                    assert!(contrast(track, knob) >= 3., "the knob: {who}");
                    assert!(contrast(track, c(page)) >= 3., "the track: {who}");
                }
            }
        }
    }

    /// A Danger button's words read on its own tint (the kit mixes a fifth of the red into what's
    /// under it), on the page and in a dialog.
    #[test]
    fn a_danger_button_s_words_read_in_every_look() {
        for t in every_look() {
            for dark in [true, false] {
                let c = super::theme_colours(&t, dark);
                let get = |k: &str| c.get(k).and_then(rgba).unwrap_or_else(|| panic!("{k}"));
                for under in ["background", "popover.background"] {
                    let tint = mix(get(under) | 0xFF, get("danger.background") | 0xFF, 0.2);
                    let ratio = contrast(get("button.danger.foreground"), tint);
                    assert!(ratio >= 4.5, "{} dark {dark}, {under}: {ratio:.2}", t.id);
                }
            }
        }
    }

    /// The red words of what deletes for good read on a page, in a menu or a dialog and on a diff's
    /// comment, at rest, under the pointer and held down.
    #[test]
    fn the_red_words_of_what_deletes_read_in_every_look() {
        use gpui_kit::component::face::{HELD, HOVERED};
        for t in every_look() {
            for dark in [true, false] {
                let c = super::theme_colours(&t, dark);
                let get = |k: &str| c.get(k).and_then(rgba).unwrap_or_else(|| panic!("{k}"));
                // The kit's own fallback, for a theme with a red of its own.
                let red = c
                    .get("button.danger.foreground")
                    .and_then(rgba)
                    .unwrap_or_else(|| get("danger.background"));
                let over =
                    |under: u32, top: u32| mix(under, top | 0xFF, (top & 0xFF) as f32 / 255.);
                let (page, menu) = (get("background") | 0xFF, get("popover.background") | 0xFF);
                let ink = get("foreground") | 0xFF;
                let step = |s: (f32, f32)| if dark { s.1 } else { s.0 };
                let (hovered, held) = (step(HOVERED), step(HELD));
                for (place, under) in [
                    ("the page", page),
                    ("a menu", menu),
                    ("a button under the pointer", mix(page, ink, hovered)),
                    (
                        "a dialog's button under the pointer",
                        mix(menu, ink, hovered),
                    ),
                    ("a button held down", mix(page, ink, held)),
                    // `diff_review`: the card's fill, and its small control's over it.
                    (
                        "a comment's button under the pointer",
                        mix(mix(page, ink, 0.045), ink, 0.08),
                    ),
                    ("a dialog's button held down", mix(menu, ink, held)),
                    (
                        "a menu's item under the pointer",
                        over(menu, get("accent.background")),
                    ),
                ] {
                    let ratio = contrast(red, under);
                    assert!(ratio >= 4.5, "{} dark {dark}, {place}: {ratio:.2}", t.id);
                }
            }
        }
    }

    /// A row's name and what's beside it (a time, a count) read on the fill of the chosen row.
    #[test]
    fn a_chosen_row_s_words_read_in_every_look() {
        use gpui_kit::component::face::CHOSEN;
        for t in every_look() {
            for dark in [true, false] {
                let c = super::theme_colours(&t, dark);
                let get = |k: &str| c.get(k).and_then(rgba).unwrap_or_else(|| panic!("{k}"));
                let (page, ink) = (get("background") | 0xFF, get("foreground") | 0xFF);
                let row = mix(page, ink, if dark { CHOSEN.1 } else { CHOSEN.0 });
                let quiet = mix(row, ink, crate::ui::MUTED_ON_CHOSEN);
                let ratio = contrast(quiet, row);
                assert!(ratio >= 4.5, "{} dark {dark}: {ratio:.2}", t.id);
            }
        }
    }

    /// The text every theme sets on its fills and surfaces reads as small text (4.5:1): a
    /// button's label at rest and under the pointer, body text on the window and in menus, a
    /// red button's label, a link. Buttons' labels are 12-13 px.
    #[test]
    fn every_theme_s_buttons_and_text_read_as_small_text() {
        let (mut checked, mut under) = (0, Vec::new());
        for t in every_look() {
            for dark in [true, false] {
                let c = super::theme_colours(&t, dark);
                let get = |k: &str| c.get(k).and_then(rgba).unwrap_or_else(|| panic!("{k}"));
                let mode = if dark { "dark" } else { "light" };
                for (fg, bg) in [
                    ("primary.foreground", "primary.background"),
                    ("primary.foreground", "primary.hover.background"),
                    ("primary.foreground", "primary.active.background"),
                    ("sidebar.primary.foreground", "sidebar.primary.background"),
                    ("danger.foreground", "danger.background"),
                    ("danger.foreground", "danger.hover.background"),
                    ("foreground", "background"),
                    ("popover.foreground", "popover.background"),
                    ("muted.foreground", "background"),
                    ("link", "background"),
                ] {
                    let ratio = contrast(get(fg), get(bg));
                    if ratio < 4.5 {
                        under.push(format!("{} {mode}: {fg} on {bg} is {ratio:.2}:1", t.id));
                    }
                    checked += 1;
                }
            }
        }
        assert!(under.is_empty(), "{}", under.join("\n"));
        assert!(checked >= 10 * 2 * 5, "{checked}");
    }
}
