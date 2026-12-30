//! The integrations sheet: every well-known MCP server (`trek_core::mcp_catalog`), with its
//! logo, in a searchable grid by category, and a page of its own for each (what it does, how it
//! lets Trek in, its address and its maker's page). Adding one here is the same as from
//! Settings › Connections: the same sign-in, the same keychain, the same hand-off to agents.
//!
//! Keys: typing goes to the search; ↓ from the search moves into the grid, the arrows move
//! between cards, Return opens one (and on its page, adds it); Esc closes the sheet.

use super::mcp_family::{FamilyPage, client_words};
use super::mcp_servers::{NextStep, next_step, server_status};
use crate::palette;
use crate::scale::{radius, text};
use crate::ui;
use crate::ui::Tip as _;
use crate::workspace::{McpCheck, SettingsSection, Workspace};
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Enter, Input, InputEvent, InputState, MoveDown};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
    WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::sync::OnceLock;
use trek_core::mcp_accounts::Family;
use trek_core::mcp_catalog::{self, Access, Category, ENTRIES, Entry};
use trek_core::secrets::Provider;
use trek_core::settings::McpServerConfig;
use trek_i18n::t;

/// A category's name (`Category::name` is what phones are sent).
fn category_name(c: Category) -> String {
    match c {
        Category::Code => t!("market-category-code"),
        Category::Cloud => t!("market-category-cloud"),
        Category::Databases => t!("market-category-databases"),
        Category::Ai => t!("market-category-ai"),
        Category::Docs => t!("market-category-docs"),
        Category::Browsers => t!("market-category-browsers"),
        Category::Mobile => t!("market-category-mobile"),
        Category::Work => t!("market-category-work"),
        // Products' names.
        Category::Google | Category::Microsoft => c.name().to_string(),
        Category::Design => t!("market-category-design"),
        Category::Comms => t!("market-category-comms"),
        Category::Sales => t!("market-category-sales"),
        Category::Business => t!("market-category-business"),
        Category::Analytics => t!("market-category-analytics"),
        Category::Monitoring => t!("market-category-monitoring"),
        Category::Security => t!("market-category-security"),
        Category::Automation => t!("market-category-automation"),
        Category::Essentials => t!("market-category-essentials"),
    }
}

/// How a server lets Trek in, in a few words.
fn access_words(access: Access) -> String {
    match access {
        Access::SignIn => t!("market-access-sign-in"),
        Access::Open => t!("market-access-open"),
        Access::Token { .. } => t!("market-access-token"),
        Access::OwnClient { .. } => t!("market-access-client"),
        Access::DeviceCode => t!("market-access-code"),
        Access::Cli { .. } => t!("market-access-cli"),
        Access::Browser { .. } => t!("market-access-browser"),
    }
}

/// The sheet's size: filtering never resizes it.
const WIDTH: f32 = 920.;
const HEIGHT: f32 = 640.;
const PAD: f32 = crate::scale::space::XL;
const SIDEBAR: f32 = 196.;

/// The host of an `https://` address, as a person reads it.
fn host(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or(rest)
        .to_string()
}

// -------------------------------------------------------------------------------------------
// Logos

/// Each listed server's logo file (`integrations/<id>.svg` or `.png` in trek-assets), read once.
fn logo_paths() -> &'static HashMap<String, SharedString> {
    static PATHS: OnceLock<HashMap<String, SharedString>> = OnceLock::new();
    PATHS.get_or_init(|| {
        use gpui_kit::AssetSource as _;
        crate::assets::Assets
            .list("integrations/")
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.ends_with(".svg") || p.ends_with(".png"))
            .filter_map(|p| {
                let id = p
                    .strip_prefix("integrations/")?
                    .rsplit_once('.')?
                    .0
                    .to_string();
                Some((id, p))
            })
            .collect()
    })
}

/// The logo file of listed server `id`, if Trek has one.
pub(crate) fn logo_path(id: &str) -> Option<SharedString> {
    logo_paths().get(id).cloned()
}

/// The corners of an app icon's tile `size` square, and of the picture inside its border.
fn icon_corners(size: f32) -> (Pixels, Pixels) {
    // scale: ok, an app icon's squircle
    let corner = (size * 0.24).round();
    (px(corner), px(corner - 1.))
}

/// A listed server's logo, `size` square: its vendor's mark on its own tile, else its first
/// letter on a quiet one.
pub(crate) fn logo(entry: &Entry, size: f32, cx: &App) -> AnyElement {
    logo_shaded(entry, size, false, cx)
}

/// [`logo`], in grey for an app that's off.
pub(crate) fn logo_shaded(entry: &Entry, size: f32, grey: bool, cx: &App) -> AnyElement {
    logo_tile(entry.id, entry.name, size, grey, cx)
}

/// The logo kept as `id`, of what's called `name`.
pub(crate) fn logo_of(id: &str, name: &str, size: f32, cx: &App) -> AnyElement {
    logo_tile(id, name, size, false, cx)
}

fn logo_tile(id: &str, name: &str, size: f32, grey: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (corner, inside) = icon_corners(size);
    let tile = div()
        .flex_none()
        .size(px(size))
        .rounded(corner)
        .overflow_hidden()
        .border_1()
        .border_color(theme.foreground.opacity(0.08));
    match logo_path(id) {
        Some(path) => tile
            .child(img(path).size_full().rounded(inside).grayscale(grey))
            .into_any_element(),
        None => tile
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.foreground.opacity(0.06))
            // scale: ok, a server's initial, sized to its tile
            .text_size(px((size * 0.45).round()))
            .font_semibold()
            .text_color(theme.muted_foreground)
            .child(name.chars().take(1).collect::<String>())
            .into_any_element(),
    }
}

// -------------------------------------------------------------------------------------------
// Where a listed server stands

/// The user's server that is `entry`: one at its address, else one by its name.
pub(crate) fn server_of<'a>(
    entry: &Entry,
    servers: &'a [McpServerConfig],
) -> Option<&'a McpServerConfig> {
    servers.iter().find(|s| entry.is(s)).or_else(|| {
        servers
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(entry.id))
    })
}

/// Where a listed server stands, as its card shows it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Standing {
    /// Not among the user's servers: it can be added.
    Available,
    /// Added, and nothing's wrong: `words` says how it is (Connected, Checking…).
    Added { words: String },
    /// Added, and its sign-in is under way.
    SigningIn { words: String },
    /// Added, and it waits on the user (a sign-in, a token).
    NeedsYou { words: String },
    /// Added, and it failed: why.
    Failed { why: String },
}

/// Where `entry` stands in `ws`.
pub(crate) fn standing(entry: &Entry, ws: &Workspace) -> Standing {
    let Some(m) = server_of(entry, &ws.settings.tools.mcp_servers) else {
        return Standing::Available;
    };
    let (check, sign_in) = (ws.mcp_checks.get(&m.name), ws.mcp_sign_ins.get(&m.name));
    let (tone, words, _) = server_status(m, check, sign_in);
    let words = words.shown().into_owned();
    use super::connections::Tone;
    match (sign_in, tone) {
        (Some(s), _) if s.busy() => Standing::SigningIn { words },
        (_, Tone::Bad) => Standing::Failed { why: words },
        (_, Tone::NeedsYou) => Standing::NeedsYou { words },
        _ => Standing::Added { words },
    }
}

/// Whether `entry` signs in as a registered client and has none to sign in as: no client of
/// Trek's own with its vendor in this build, and none the user made. Its page asks for the
/// user's before anything else.
pub(crate) fn needs_client(entry: &Entry, ws: &Workspace) -> bool {
    match entry.access {
        Access::OwnClient { setup, .. } => ws.settings.tools.sign_in_client(setup).is_none(),
        _ => false,
    }
}

/// The runtime `entry`'s command needs that this computer lacks (Node.js for `npx`, uv for
/// `uvx`), looked for on the login PATH as a terminal has it.
pub(crate) fn missing_runtime(entry: &Entry) -> Option<&'static mcp_catalog::Runtime> {
    let runtime = entry.runtime()?;
    #[cfg(any(test, feature = "test-support"))]
    if let Some(missing) = MISSING_FOR_TESTS.lock().unwrap().as_ref() {
        return missing.contains(&runtime.program).then_some(runtime);
    }
    trek_core::detect::which(runtime.program)
        .is_none()
        .then_some(runtime)
}

/// The programs tests pretend aren't installed (none, when unset: the real PATH is asked).
#[cfg(any(test, feature = "test-support"))]
pub static MISSING_FOR_TESTS: std::sync::Mutex<Option<Vec<&'static str>>> =
    std::sync::Mutex::new(None);

/// Whether `entry`'s page comes before it can be added: it asks for something (a key, a folder,
/// an address, the user's own client), its command's runtime isn't installed, or one sign-in
/// covers it with others, which the page offers to tick.
pub(crate) fn needs_page(entry: &'static Entry, ws: &Workspace) -> bool {
    family_of(entry).is_some()
        || needs_client(entry, ws)
        || !entry.asks.is_empty()
        || missing_runtime(entry).is_some()
}

/// The family whose one sign-in covers `entry`: they share a page (`mcp_family`).
fn family_of(entry: &'static Entry) -> Option<Family> {
    Family::of_entry(entry).filter(|f| f.setup().is_some())
}

/// Add `entry` (as Settings › Connections' Add does).
fn add(workspace: &Entity<Workspace>, entry: &'static Entry, cx: &mut App) {
    workspace.update(cx, |ws, cx| ws.add_listed_mcp_server(entry, cx));
}

/// Try a failed one again: its sign-in where that's what failed or what it wants, else a check.
fn retry(workspace: &Entity<Workspace>, entry: &'static Entry, cx: &mut App) {
    workspace.update(cx, |ws, cx| {
        let Some(m) = server_of(entry, &ws.settings.tools.mcp_servers).cloned() else {
            return;
        };
        let step = next_step(&m, ws.mcp_checks.get(&m.name), ws.mcp_sign_ins.get(&m.name));
        if step == NextStep::SignIn {
            ws.sign_in_mcp_server(&m.name, cx);
        } else {
            ws.check_mcp_server(&m.name, cx);
        }
    });
}

// -------------------------------------------------------------------------------------------
// A card

/// What a listed server's card or tile has at its end: an add (+), a check once it's added, a
/// spinner while it signs in, or Try again once it failed. `quiet`: the + has no edge.
fn control(
    entry: &'static Entry,
    standing: &Standing,
    prefix: &'static str,
    quiet: bool,
    workspace: &Entity<Workspace>,
    on_open: std::rc::Rc<impl Fn(&mut Window, &mut App) + 'static>,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let id = entry.id;
    let named = |what: &str| SharedString::from(format!("{prefix}-{what}-{id}"));
    match standing {
        Standing::Available => {
            let (ws, entry, open) = (workspace.clone(), entry, on_open.clone());
            ui::icon_button(
                named("add"),
                IconName::Plus,
                t!("market-add", name = entry.name),
            )
            .when(!quiet, |b| b.outline())
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                // One that needs something first (a client, a key, a runtime) asks on its page.
                if needs_page(entry, ws.read(cx)) {
                    open(window, cx);
                } else {
                    add(&ws, entry, cx);
                }
            })
            .into_any_element()
        }
        Standing::SigningIn { .. } => div()
            .id(named("signing-in"))
            .test_support()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .child(Spinner::new().xsmall().color(muted))
            .into_any_element(),
        Standing::Failed { .. } => {
            let (ws, entry) = (workspace.clone(), entry);
            ui::icon_button(
                named("retry"),
                IconName::RefreshCw,
                t!("connections-try-again"),
            )
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                retry(&ws, entry, cx);
            })
            .into_any_element()
        }
        Standing::Added { .. } | Standing::NeedsYou { .. } => div()
            .id(named("added"))
            .test_support()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .tip(t!("market-added"))
            .child(
                Icon::new(IconName::Check)
                    .size(px(16.))
                    .text_color(palette::emerald(cx)),
            )
            .into_any_element(),
    }
}

/// A connection's tile in Settings › Connections: its logo, its name, and `end`. What it does
/// is in its tip. `id` is the tile's.
pub(crate) fn plain_tile(
    id: impl Into<SharedString>,
    logo: AnyElement,
    name: &'static str,
    about: impl Into<SharedString>,
    end: AnyElement,
    on_open: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    #[cfg(any(test, feature = "test-support"))]
    super::shown::text(name);
    let about: SharedString = about.into();
    let theme = cx.theme();
    tile_place()
        .child(
            h_flex()
                .id(id.into())
                .test_support()
                .w_full()
                .h(px(44.))
                .pl(px(12.))
                .pr(px(4.))
                .gap(px(8.))
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .hover(|el| el.bg(theme.foreground.opacity(0.04)))
                .cursor_pointer()
                .aria_label(SharedString::from(format!("{name}: {about}")))
                .tip(about)
                .on_click(move |_, window, cx| on_open(window, cx))
                .child(logo)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::BODY))
                        .line_height(relative(1.2))
                        .font_medium()
                        .line_clamp(2)
                        .child(name),
                )
                .child(div().flex_none().child(end)),
        )
        .into_any_element()
}

/// Where a tile sits: three to a row, two where the window is narrow.
fn tile_place() -> Div {
    div()
        .flex_grow_1()
        .flex_basis(relative(0.333))
        .min_w(px(156.))
        .max_w(relative(0.5))
        .p(px(4.))
}

/// What fills out the last row of tiles.
pub(crate) fn tile_spacer() -> AnyElement {
    tile_place().py(px(0.)).into_any_element()
}

/// A listed server's tile, with the same control as its card.
pub(crate) fn tile(
    entry: &'static Entry,
    standing: &Standing,
    prefix: &'static str,
    workspace: &Entity<Workspace>,
    on_open: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let on_open = std::rc::Rc::new(on_open);
    let end = control(
        entry,
        standing,
        prefix,
        true,
        workspace,
        on_open.clone(),
        cx,
    );
    plain_tile(
        format!("{prefix}-card-{}", entry.id),
        logo(entry, 24., cx),
        entry.name,
        entry.about().shown().into_owned(),
        end,
        move |window, cx| on_open(window, cx),
        cx,
    )
}

/// One listed server's card: its logo, name and line (why, once it failed), and its `control`.
/// `prefix` names its controls (`mkt` in the sheet, `mcp-listed` on the page).
pub(crate) fn card(
    entry: &'static Entry,
    standing: &Standing,
    selected: bool,
    prefix: &'static str,
    workspace: &Entity<Workspace>,
    on_open: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let id = entry.id;
    let named = |what: &str| SharedString::from(format!("{prefix}-{what}-{id}"));
    let (line, line_color): (SharedString, Hsla) = match standing {
        Standing::Available | Standing::Added { .. } => {
            (entry.about().shown().into_owned().into(), muted)
        }
        Standing::SigningIn { words } => (words.clone().into(), muted),
        Standing::NeedsYou { words } => (words.clone().into(), palette::needs_you_text(cx)),
        Standing::Failed { why } => (why.clone().into(), palette::red(cx)),
    };
    #[cfg(any(test, feature = "test-support"))]
    {
        super::shown::text(entry.name);
        super::shown::text(&line);
    }
    let on_open = std::rc::Rc::new(on_open);
    let control = control(
        entry,
        standing,
        prefix,
        false,
        workspace,
        on_open.clone(),
        cx,
    );
    let border = if selected {
        palette::accent(cx)
    } else {
        theme.foreground.opacity(0.08)
    };
    h_flex()
        .id(named("card"))
        .test_support()
        .flex_1()
        .min_w_0()
        .h(px(78.))
        .px(px(12.))
        .gap(px(12.))
        .rounded(px(crate::fluent::surface(radius::CARD)))
        .border_1()
        .border_color(border)
        .when(selected, |el| el.bg(theme.foreground.opacity(0.03)))
        .hover(|el| el.bg(theme.foreground.opacity(0.04)))
        .cursor_pointer()
        .aria_label(SharedString::from(format!(
            "{}: {}",
            entry.name,
            entry.about().shown()
        )))
        .on_click(move |_, window, cx| on_open(window, cx))
        .child(logo(entry, 40., cx))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_medium()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(entry.name),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .line_height(relative(1.4))
                        .text_color(line_color)
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(line),
                ),
        )
        .child(div().flex_none().child(control))
        .into_any_element()
}

/// What fills the second half of a row with one card: as wide as a card is, padding and all.
pub(crate) fn card_spacer() -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .px(px(12.))
        .border_1()
        .border_color(transparent_black())
        .into_any_element()
}

// -------------------------------------------------------------------------------------------
// The sheet

/// What the sheet's list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    All,
    Added,
    Category(Category),
}

/// One line of the grid: a section's heading, or a row of up to two cards: listed servers, or,
/// for a search that names one, password managers (Settings › Passwords & Keys, set up there,
/// not added as a server: agents get references through Trek, never a vault).
enum Line {
    Heading(SharedString),
    Row(Vec<&'static Entry>),
    Managers(Vec<Provider>),
}

/// The password managers a search names: by name or by CLI. None for nothing typed, nor for
/// Trek's own keys, which no one looks for among apps.
pub(crate) fn managers_named(query: &str) -> Vec<Provider> {
    let q = query.trim().to_lowercase();
    if q.chars().count() < 2 {
        return vec![];
    }
    Provider::ALL
        .into_iter()
        .filter(|p| *p != Provider::Trek)
        .filter(|p| p.name().to_lowercase().contains(&q) || p.program().is_some_and(|c| c == q))
        .collect()
}

/// A password manager's card: its logo, name and line, and an arrow to its sheet.
fn manager_card(
    provider: Provider,
    on_open: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let key = provider.key();
    // What sets it apart from its namesake, else what agents do with it.
    let line = match super::password_managers::line(provider) {
        line if line.is_empty() => super::password_managers::about(provider),
        line => line,
    };
    #[cfg(any(test, feature = "test-support"))]
    {
        super::shown::text(provider.name());
        super::shown::text(&line);
    }
    let size: f32 = 40.;
    let (corner, inside) = icon_corners(size);
    let tile = div()
        .flex_none()
        .size(px(size))
        .rounded(corner)
        .overflow_hidden()
        .border_1()
        .border_color(theme.foreground.opacity(0.08));
    let logo = tile.child(
        img(super::password_managers::logo_file(provider))
            .size_full()
            .rounded(inside),
    );
    h_flex()
        .id(SharedString::from(format!("mkt-manager-{key}")))
        .test_support()
        .flex_1()
        .min_w_0()
        .h(px(78.))
        .px(px(12.))
        .gap(px(12.))
        .rounded(px(crate::fluent::surface(radius::CARD)))
        .border_1()
        .border_color(theme.foreground.opacity(0.08))
        .hover(|el| el.bg(theme.foreground.opacity(0.04)))
        .cursor_pointer()
        .aria_label(SharedString::from(format!("{}: {line}", provider.name())))
        .on_click(move |_, window, cx| on_open(window, cx))
        .child(logo)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_medium()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(provider.name()),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .line_height(relative(1.4))
                        .text_color(muted)
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(line),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("mkt-manager-open-{key}")))
                .flex_none()
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .tip(t!("market-set-up-in-passwords"))
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(px(16.))
                        .text_color(muted),
                ),
        )
        .into_any_element()
}

pub struct IntegrationsSheet {
    workspace: Entity<Workspace>,
    /// The page that opened it, whose sheets set up a password manager.
    settings: WeakEntity<super::SettingsView>,
    search: Entity<InputState>,
    /// The OAuth client a server that takes one of the user's own (Google's) signs in as.
    client_id: Entity<InputState>,
    client_secret: Entity<InputState>,
    /// The open page, for an app whose sign-in covers others too.
    family: Option<Entity<FamilyPage>>,
    /// What the open page's server asks for (`Entry::asks`), in order, and whose they are.
    asks: Vec<Entity<InputState>>,
    asks_for: Option<&'static str>,
    _ask_subs: Vec<Subscription>,
    focus: FocusHandle,
    scope: Scope,
    /// The card the arrows are on, by its place in the list shown.
    selected: Option<usize>,
    /// The server whose page is open.
    detail: Option<&'static Entry>,
    scroll: ScrollHandle,
    bounds: crate::motion::SheetBounds,
    _subscriptions: Vec<Subscription>,
}

/// Open the sheet, on `entry`'s page when one is given.
pub fn open(
    workspace: Entity<Workspace>,
    settings: WeakEntity<super::SettingsView>,
    entry: Option<&'static Entry>,
    window: &mut Window,
    cx: &mut App,
) {
    let sheet = cx.new(|cx| IntegrationsSheet::new(workspace, settings, entry, window, cx));
    let focus = sheet.clone();
    window.defer(cx, move |window, cx| {
        focus.update(cx, |s, cx| s.focus_first(window, cx))
    });
    window.open_dialog(cx, move |dialog, _, _| {
        let leaving = sheet.clone();
        dialog
            .w(px(WIDTH))
            .p(px(0.))
            .child(sheet.clone())
            .on_close(move |_, window, cx| left(&leaving, window, cx))
    });
}

/// The sheet went: let it leave (`motion::sheet_left`).
fn left(sheet: &Entity<IntegrationsSheet>, window: &mut Window, cx: &mut App) {
    let (bounds, motion) = {
        let s = sheet.read(cx);
        (s.bounds.clone(), s.workspace.read(cx).motion(cx))
    };
    crate::motion::sheet_left(sheet.clone().into(), &bounds, motion, window, cx);
}

impl IntegrationsSheet {
    fn new(
        workspace: Entity<Workspace>,
        settings: WeakEntity<super::SettingsView>,
        detail: Option<&'static Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("market-search", count = ENTRIES.len()))
        });
        let client_id = cx.new(|cx| InputState::new(window, cx).placeholder(t!("mcp-client-id")));
        let client_secret = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("managers-field-client-secret"))
                .masked(true)
        });
        let subs = vec![
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            // What's typed starts the list over: from the top, on no card, off any page.
            cx.subscribe(&search, |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.selected = None;
                    this.detail = None;
                    this.scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }
            }),
        ];
        let mut sheet = Self {
            workspace,
            settings,
            search,
            client_id,
            client_secret,
            family: None,
            asks: vec![],
            asks_for: None,
            _ask_subs: vec![],
            focus: cx.focus_handle(),
            scope: Scope::All,
            selected: None,
            detail,
            scroll: ScrollHandle::new(),
            bounds: Default::default(),
            _subscriptions: subs,
        };
        if let Some(entry) = detail {
            sheet.make_asks(entry, window, cx);
        }
        sheet
    }

    /// The fields for what `entry` asks for, unless they're there.
    fn make_asks(&mut self, entry: &'static Entry, window: &mut Window, cx: &mut Context<Self>) {
        if self.asks_for == Some(entry.id) {
            return;
        }
        self.asks = entry
            .asks
            .iter()
            .map(|ask| {
                cx.new(|cx| {
                    let hint = match (ask.hint.is_empty(), ask.optional) {
                        (true, false) => t!("market-ask-paste"),
                        (true, true) => t!("market-ask-optional"),
                        (false, false) => ask.hint.to_string(),
                        (false, true) => t!("market-ask-optional-of", label = ask.hint),
                    };
                    InputState::new(window, cx)
                        .placeholder(hint)
                        .masked(ask.secret)
                })
            })
            .collect();
        // What's typed decides whether Add can be pressed.
        self._ask_subs = self
            .asks
            .iter()
            .map(|i| cx.subscribe(i, |_, _, _: &InputEvent, cx| cx.notify()))
            .collect();
        self.asks_for = Some(entry.id);
        self.family = family_of(entry).map(|family| {
            let ws = self.workspace.clone();
            cx.new(|cx| FamilyPage::new(ws, family, Some(entry), window, cx))
        });
    }

    /// What's typed for what the open page's server asks, in order.
    fn ask_values(&self, cx: &App) -> Vec<String> {
        self.asks
            .iter()
            .map(|i| i.read(cx).value().trim().to_string())
            .collect()
    }

    /// Whether everything `entry` must have is typed in.
    fn asks_filled(&self, entry: &Entry, cx: &App) -> bool {
        self.asks_for == Some(entry.id)
            && entry
                .asks
                .iter()
                .zip(self.ask_values(cx))
                .all(|(ask, v)| ask.optional || !v.is_empty())
    }

    /// Add `entry` with what's typed for it, once it's all there and its runtime is installed.
    fn add_with_asks(&mut self, entry: &'static Entry, cx: &mut Context<Self>) {
        if !self.asks_filled(entry, cx) || missing_runtime(entry).is_some() {
            return;
        }
        let values = self.ask_values(cx);
        self.workspace.update(cx, |ws, cx| {
            ws.add_listed_mcp_server_with(entry, values, cx, |_, _, _| {})
        });
    }

    /// The search, or (on a server's page) the sheet itself, so Return adds it.
    fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.detail.is_some() {
            window.focus(&self.focus, cx);
        } else {
            self.search.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    /// The listed servers shown, by section: what's searched for (all of them), else the scope.
    fn sections(&self, cx: &App) -> Vec<(SharedString, Vec<&'static Entry>)> {
        let query = self.query(cx);
        let servers = &self.workspace.read(cx).settings.tools.mcp_servers;
        let by_category = |found: Vec<&'static Entry>| {
            Category::ALL
                .iter()
                .filter_map(|c| {
                    let these: Vec<&'static Entry> =
                        found.iter().copied().filter(|e| e.category == *c).collect();
                    (!these.is_empty()).then(|| (SharedString::from(category_name(*c)), these))
                })
                .collect::<Vec<_>>()
        };
        if !query.is_empty() {
            let found = mcp_catalog::search(&query);
            if found.is_empty() {
                return vec![];
            }
            let heading = t!("market-found", count = found.len());
            return vec![(heading.into(), found)];
        }
        match self.scope {
            Scope::All => by_category(ENTRIES.iter().collect()),
            Scope::Added => {
                let added: Vec<&'static Entry> =
                    ENTRIES.iter().filter(|e| e.added(servers)).collect();
                by_category(added)
            }
            Scope::Category(c) => vec![(category_name(c).into(), c.entries().collect())],
        }
    }

    /// The grid's lines, and each card's line and column, in the list's order.
    fn lines(&self, cx: &App) -> (Vec<Line>, Vec<(usize, usize)>) {
        let mut lines = vec![];
        let mut places = vec![];
        let query = self.query(cx);
        for (heading, entries) in self.sections(cx) {
            lines.push(Line::Heading(heading));
            for pair in entries.chunks(2) {
                for col in 0..pair.len() {
                    places.push((lines.len(), col));
                }
                lines.push(Line::Row(pair.to_vec()));
            }
        }
        let managers = managers_named(&query);
        if !managers.is_empty() {
            lines.push(Line::Heading(t!("market-in-passwords").into()));
            for pair in managers.chunks(2) {
                lines.push(Line::Managers(pair.to_vec()));
            }
        }
        (lines, places)
    }

    fn shown(&self, cx: &App) -> Vec<&'static Entry> {
        self.sections(cx).into_iter().flat_map(|(_, e)| e).collect()
    }

    fn set_scope(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        self.scope = scope;
        self.detail = None;
        self.selected = None;
        if !self.query(cx).is_empty() {
            self.search.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    fn open_detail(&mut self, entry: &'static Entry, window: &mut Window, cx: &mut Context<Self>) {
        self.detail = Some(entry);
        self.make_asks(entry, window, cx);
        if let Some(ix) = self.shown(cx).iter().position(|e| e.id == entry.id) {
            self.selected = Some(ix);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn close_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.detail = None;
        window.focus(&self.focus, cx);
        if let Some(ix) = self.selected {
            let (_, places) = self.lines(cx);
            if let Some((line, _)) = places.get(ix) {
                self.scroll.scroll_to_item(*line);
            }
        }
        cx.notify();
    }

    /// The card an arrow key moves to from `from`: beside it, or the nearest in the row above
    /// or below. None above the first row (the search is there).
    fn step(places: &[(usize, usize)], from: usize, key: &str) -> Option<usize> {
        let (line, col) = *places.get(from)?;
        let row_of = |want: &dyn Fn(usize) -> bool, last: bool| {
            let mut lines: Vec<usize> = places.iter().map(|p| p.0).filter(|l| want(*l)).collect();
            lines.dedup();
            let target = if last {
                *lines.last()?
            } else {
                *lines.first()?
            };
            let in_row: Vec<usize> = (0..places.len())
                .filter(|i| places[*i].0 == target)
                .collect();
            in_row.get(col).or(in_row.last()).copied()
        };
        match key {
            "left" => from.checked_sub(1),
            "right" => (from + 1 < places.len()).then_some(from + 1),
            "up" => row_of(&|l| l < line, true),
            "down" => row_of(&|l| l > line, false),
            _ => None,
        }
    }

    fn select(
        &mut self,
        ix: usize,
        places: &[(usize, usize)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = Some(ix);
        if let Some((line, _)) = places.get(ix) {
            // The heading over the first row comes into view with it.
            self.scroll
                .scroll_to_item(if *line == 1 { 0 } else { *line });
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Whether a field has the keys: the search, or a client's ID or secret on a server's page.
    fn in_search(&self, window: &Window, cx: &App) -> bool {
        [&self.search, &self.client_id, &self.client_secret]
            .into_iter()
            .chain(&self.asks)
            .any(|i| i.read(cx).focus_handle(cx).is_focused(window))
            || (self.family.as_ref()).is_some_and(|p| p.read(cx).in_field(window, cx))
    }

    /// Keep the client typed in for `entry`'s vendor, and sign in with it.
    fn save_client(&mut self, entry: &'static Entry, cx: &mut Context<Self>) {
        let Access::OwnClient { setup, .. } = entry.access else {
            return;
        };
        let id = self.client_id.read(cx).value().trim().to_string();
        let secret = self.client_secret.read(cx).value().trim().to_string();
        if id.is_empty() {
            return;
        }
        self.workspace.update(cx, |ws, cx| {
            ws.save_oauth_client(setup.vendor, &id, &secret, entry, cx, |_, _, _| {})
        });
    }

    /// ↓ in the search (which binds it for itself) goes into the grid.
    fn search_down(&mut self, _: &MoveDown, window: &mut Window, cx: &mut Context<Self>) {
        if !self.in_search(window, cx) || self.detail.is_some() {
            return;
        }
        let (_, places) = self.lines(cx);
        if !places.is_empty() {
            cx.stop_propagation();
            let ix = self.selected.unwrap_or(0).min(places.len() - 1);
            self.select(ix, &places, window, cx);
        }
    }

    /// Return in the search opens the first card's page.
    fn search_enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        // Return in a client's fields keeps it and signs in.
        if let Some(entry) = self.detail {
            let wants = needs_client(entry, self.workspace.read(cx));
            if self.in_search(window, cx) && wants {
                cx.stop_propagation();
                self.save_client(entry, cx);
            } else if self.in_search(window, cx)
                && !entry.asks.is_empty()
                && !entry.added(&self.workspace.read(cx).settings.tools.mcp_servers)
            {
                cx.stop_propagation();
                self.add_with_asks(entry, cx);
            }
            return;
        }
        if !self.in_search(window, cx) {
            return;
        }
        if let Some(first) = self.shown(cx).first().copied() {
            cx.stop_propagation();
            self.open_detail(first, window, cx);
        }
    }

    /// Return elsewhere in the sheet (the dialog binds it as Confirm): on a card, open its
    /// page; on a page, add its server.
    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_search(window, cx) {
            return;
        }
        if let Some(entry) = self.detail {
            cx.stop_propagation();
            if let Some(page) = self.family.clone() {
                return page.update(cx, |page, cx| page.sign_in(window, cx));
            }
            let ws = self.workspace.read(cx);
            if needs_client(entry, ws) {
                self.save_client(entry, cx);
            } else if !entry.added(&ws.settings.tools.mcp_servers) {
                match needs_page(entry, ws) {
                    true => self.add_with_asks(entry, cx),
                    false => add(&self.workspace, entry, cx),
                }
            }
        } else if let Some(entry) = self.selected.and_then(|i| self.shown(cx).get(i).copied()) {
            cx.stop_propagation();
            self.open_detail(entry, window, cx);
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_search(window, cx) {
            return;
        }
        let keys = &event.keystroke;
        let key = keys.key.as_str();
        let plain = !keys.modifiers.platform
            && !keys.modifiers.control
            && !keys.modifiers.alt
            && !keys.modifiers.function;
        if self.detail.is_some() {
            match key {
                "backspace" | "left" if plain => {
                    cx.stop_propagation();
                    self.close_detail(window, cx);
                    return;
                }
                _ => {}
            }
        } else {
            let (_, places) = self.lines(cx);
            match key {
                "left" | "right" | "up" | "down" if plain => {
                    cx.stop_propagation();
                    match self.selected {
                        None if !places.is_empty() => self.select(0, &places, window, cx),
                        None => {}
                        Some(from) => match Self::step(&places, from, key) {
                            Some(to) => self.select(to, &places, window, cx),
                            // Above the first row is the search.
                            None if key == "up" => {
                                self.selected = None;
                                self.search.update(cx, |s, cx| s.focus(window, cx));
                                cx.notify();
                            }
                            None => {}
                        },
                    }
                    return;
                }
                "space" if plain => {
                    if let Some(entry) = self.selected.and_then(|i| self.shown(cx).get(i).copied())
                    {
                        cx.stop_propagation();
                        self.open_detail(entry, window, cx);
                        return;
                    }
                }
                _ => {}
            }
        }
        // Anything typed is a search.
        if plain
            && key != "space"
            && let Some(typed) = keys
                .key_char
                .as_deref()
                .filter(|c| !c.is_empty() && !c.chars().any(char::is_control))
        {
            cx.stop_propagation();
            let typed = typed.to_string();
            self.detail = None;
            self.search.update(cx, |s, cx| {
                s.focus(window, cx);
                s.insert(typed, window, cx);
            });
            cx.notify();
        }
    }

    // ---------------------------------------------------------------------------------------
    // Drawing

    fn header(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let about = t!("market-note");
        v_flex()
            .flex_none()
            .px(px(PAD))
            .pt(px(16.))
            .pb(px(12.))
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_semibold()
                    .child(t!("market-title")),
            )
            .child(
                div()
                    .max_w(px(620.))
                    .text_size(px(text::BODY))
                    .line_height(relative(1.5))
                    .text_color(muted)
                    .child(about),
            )
            .child(
                div().pt(px(12.)).child(
                    Input::new(&self.search)
                        .id("mkt-search")
                        .prefix(Icon::new(IconName::Search).size(px(14.)).text_color(muted)),
                ),
            )
            .into_any_element()
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let servers = self.workspace.read(cx).settings.tools.mcp_servers.clone();
        let searching = !self.query(cx).is_empty();
        let added = ENTRIES.iter().filter(|e| e.added(&servers)).count();
        let mut items: Vec<(Scope, SharedString, usize, SharedString)> = vec![(
            Scope::All,
            t!("market-all").into(),
            ENTRIES.len(),
            "mkt-scope-all".into(),
        )];
        if added > 0 {
            items.push((
                Scope::Added,
                t!("market-scope-added").into(),
                added,
                "mkt-scope-added".into(),
            ));
        }
        let categories: Vec<_> = Category::ALL
            .iter()
            .enumerate()
            .map(|(i, c)| {
                (
                    Scope::Category(*c),
                    SharedString::from(category_name(*c)),
                    c.entries().count(),
                    SharedString::from(format!("mkt-scope-{i}")),
                )
            })
            .collect();
        let item = |(scope, name, n, id): (Scope, SharedString, usize, SharedString),
                    cx: &mut Context<Self>| {
            let on = !searching && self.scope == scope;
            h_flex()
                .id(id)
                .test_support()
                .w_full()
                .h(px(28.))
                .px(px(8.))
                .gap_2()
                .rounded(px(crate::fluent::control(radius::CONTROL)))
                .text_size(px(text::BODY))
                .cursor_pointer()
                .when(on, |el| el.bg(crate::ui::chosen_place(cx)).font_medium())
                .when(!on, |el| {
                    el.hover(|el| el.bg(theme.foreground.opacity(0.05)))
                })
                .on_click(cx.listener(move |this, _, window, cx| this.set_scope(scope, window, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(name),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(text::LABEL))
                        .text_color(crate::ui::muted_in(on, cx))
                        .child(n.to_string()),
                )
                .into_any_element()
        };
        let top: Vec<AnyElement> = items.into_iter().map(|i| item(i, cx)).collect();
        let rest: Vec<AnyElement> = categories.into_iter().map(|i| item(i, cx)).collect();
        v_flex()
            .id("mkt-sidebar")
            .test_support()
            .flex_none()
            .w(px(SIDEBAR))
            .h_full()
            .px(px(12.))
            .py(px(12.))
            .gap(px(2.))
            .border_r_1()
            .border_color(theme.foreground.opacity(0.07))
            .overflow_y_scroll()
            .children(top)
            .child(
                div()
                    .px(px(8.))
                    .pt(px(12.))
                    .pb(px(6.))
                    .text_size(px(text::META))
                    .font_medium()
                    .text_color(theme.muted_foreground)
                    .child(t!("market-categories")),
            )
            .children(rest)
            .into_any_element()
    }

    fn grid(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (lines, places) = self.lines(cx);
        if lines.is_empty() {
            let query = self.query(cx);
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(&t!("market-no-match", query = &query));
            return v_flex()
                .id("mkt-empty")
                .test_support()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px(px(PAD * 2.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(
                    div()
                        .text_color(theme.foreground)
                        .child(t!("market-no-match", query = query)),
                )
                .child(t!("market-no-match-note"))
                .into_any_element();
        }
        let ws = self.workspace.read(cx);
        let standings: HashMap<&'static str, Standing> = lines
            .iter()
            .filter_map(|l| match l {
                Line::Row(r) => Some(r.iter().map(|e| (e.id, standing(e, ws)))),
                Line::Heading(_) | Line::Managers(_) => None,
            })
            .flatten()
            .collect();
        let view = cx.entity();
        let mut card_ix = 0;
        let children: Vec<AnyElement> = lines
            .into_iter()
            .enumerate()
            .map(|(i, line)| match line {
                Line::Heading(words) => {
                    #[cfg(any(test, feature = "test-support"))]
                    super::shown::text(&words);
                    div()
                        .pt(px(if i == 0 { 2. } else { 16. }))
                        .pb(px(8.))
                        .text_size(px(text::LABEL))
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .child(words)
                        .into_any_element()
                }
                Line::Managers(these) => {
                    let mut row = h_flex().w_full().gap(px(8.)).pb(px(8.));
                    let n = these.len();
                    for provider in these {
                        let settings = self.settings.clone();
                        row = row.child(manager_card(
                            provider,
                            move |window, cx| {
                                // This sheet gives way to the manager's own, on its page.
                                window.close_dialog(cx);
                                let settings = settings.clone();
                                window.defer(cx, move |window, cx| {
                                    let _ = settings.update(cx, |s, cx| {
                                        s.workspace.update(cx, |ws, cx| {
                                            ws.open_settings(SettingsSection::PasswordManagers, cx)
                                        });
                                        s.open_manager_sheet(provider, window, cx)
                                    });
                                });
                            },
                            cx,
                        ));
                    }
                    if n == 1 {
                        row = row.child(card_spacer());
                    }
                    row.into_any_element()
                }
                Line::Row(entries) => {
                    let mut row = h_flex().w_full().gap(px(8.)).pb(px(8.));
                    let n = entries.len();
                    for entry in entries {
                        let selected =
                            self.selected == Some(card_ix) && places.get(card_ix).is_some();
                        card_ix += 1;
                        let view = view.clone();
                        row = row.child(card(
                            entry,
                            &standings[entry.id],
                            selected,
                            "mkt",
                            &self.workspace,
                            move |window, cx| {
                                view.update(cx, |this, cx| this.open_detail(entry, window, cx))
                            },
                            cx,
                        ));
                    }
                    // A row of one keeps its card half wide.
                    if n == 1 {
                        row = row.child(card_spacer());
                    }
                    row.into_any_element()
                }
            })
            .collect();
        div()
            .id("mkt-grid")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(PAD))
            .pt(px(12.))
            .pb(px(8.))
            .children(children)
            .into_any_element()
    }

    /// The client a server that takes one of the user's own signs in as: the steps that make
    /// one, and its ID and secret to paste. One already kept is named, and can be replaced.
    fn client_form(
        &self,
        entry: &'static Entry,
        setup: &'static mcp_catalog::ClientSetup,
        saved: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let line = |s: String| div().line_height(relative(1.5)).child(s);
        let mut form = v_flex().id("mkt-client").test_support().gap(px(8.));
        if let Some(id) = &saved {
            form = form.child(line(t!("market-client-kept", name = setup.name, id = id)));
        } else {
            form = form.child(line(t!("market-client-needed", name = setup.name)));
        }
        let (steps, otherwise) = client_words(setup);
        for (i, step) in steps.into_iter().enumerate() {
            form = form.child(
                h_flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(16.))
                            .text_color(muted)
                            .child(format!("{}.", i + 1)),
                    )
                    .child(line(step).flex_1().min_w_0()),
            );
        }
        let console = setup.console;
        let entry_for_save = entry;
        form.child(
            h_flex().pt(px(2.)).child(
                Button::new("mkt-client-console")
                    .outline()
                    .small()
                    .icon(crate::assets::Lucide::SquareArrowOutUpRight)
                    .label(t!("mcp-open-cloud", name = setup.name))
                    .on_click(move |_, _, cx| cx.open_url(console)),
            ),
        )
        .child(Input::new(&self.client_id).id("mkt-client-id").small())
        .child(
            Input::new(&self.client_secret)
                .id("mkt-client-secret")
                .small()
                .mask_toggle(),
        )
        .child(
            h_flex().child(
                Button::new("mkt-client-save")
                    .primary()
                    .small()
                    .label(match saved {
                        Some(_) => t!("market-client-save-again"),
                        None => t!("market-client-save"),
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.save_client(entry_for_save, cx)),
                    ),
            ),
        )
        .child(
            div()
                .text_size(px(text::LABEL))
                .line_height(relative(1.5))
                .text_color(muted)
                .child(otherwise),
        )
        .into_any_element()
    }

    /// What a command needs installed, and where to get it when it's missing.
    fn runtime_fact(&self, runtime: &'static mcp_catalog::Runtime, cx: &App) -> AnyElement {
        let line = |s: String| div().line_height(relative(1.5)).child(s);
        let Some(missing) = self.detail.and_then(missing_runtime) else {
            return line(t!("market-runtime-here", name = runtime.name)).into_any_element();
        };
        let install = missing.install;
        let words = t!("market-runtime-missing", name = missing.name);
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&words);
        v_flex()
            .id("mkt-runtime")
            .test_support()
            .gap(px(8.))
            .child(line(words).text_color(palette::needs_you_text(cx)))
            .child(
                h_flex().child(
                    Button::new("mkt-runtime-get")
                        .outline()
                        .small()
                        .icon(crate::assets::Lucide::SquareArrowOutUpRight)
                        .label(t!("market-runtime-get", name = missing.name))
                        .on_click(move |_, _, cx| cx.open_url(install)),
                ),
            )
            .into_any_element()
    }

    /// The fields for what a server asks before it's added (its keys, a folder, the address
    /// of the user's own), and its Add.
    fn asks_form(&self, entry: &'static Entry, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut form = v_flex().id("mkt-asks").test_support().gap(px(8.));
        if let Access::Token { from } = entry.access {
            form = form.child(
                h_flex().child(
                    Button::new("mkt-asks-from")
                        .outline()
                        .small()
                        .icon(crate::assets::Lucide::SquareArrowOutUpRight)
                        .label(t!("market-get-from", name = entry.name))
                        .on_click(move |_, _, cx| cx.open_url(from)),
                ),
            );
        }
        for (i, (ask, input)) in entry.asks.iter().zip(&self.asks).enumerate() {
            let mut field = Input::new(input)
                .id(SharedString::from(format!("mkt-ask-{i}")))
                .small();
            if ask.secret {
                field = field.mask_toggle();
            }
            form = form.child(
                v_flex()
                    .gap(px(4.))
                    .child(div().text_size(px(text::LABEL)).text_color(muted).child(
                        match ask.optional {
                            true => t!("market-ask-optional-of", label = ask.label().shown()),
                            false => ask.label().shown().into_owned(),
                        },
                    ))
                    .child(field),
            );
        }
        let ready = self.asks_filled(entry, cx) && missing_runtime(entry).is_none();
        let saving = self.workspace.read(cx).mcp_server_saving(entry.id);
        form.child(
            h_flex().pt(px(2.)).child(
                Button::new("mkt-asks-add")
                    .primary()
                    .small()
                    .icon(IconName::Plus)
                    .label(match saving {
                        true => t!("connections-saving"),
                        false => t!("market-add", name = entry.name),
                    })
                    .loading(saving)
                    .disabled(!ready)
                    .on_click(cx.listener(move |this, _, _, cx| this.add_with_asks(entry, cx))),
            ),
        )
        .into_any_element()
    }

    /// The page of an app whose sign-in covers others too.
    fn family_detail(&self, page: Entity<FamilyPage>, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .id("mkt-detail")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(PAD))
            .pt(px(12.))
            .pb(px(16.))
            .gap(px(12.))
            .child(self.back_button(cx))
            .child(page)
            .into_any_element()
    }

    /// Back to the grid, from a page.
    fn back_button(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .child(
                Button::new("mkt-back")
                    .ghost()
                    .small()
                    .icon(IconName::ChevronLeft)
                    .label(t!("market-back"))
                    .on_click(cx.listener(|this, _, window, cx| this.close_detail(window, cx))),
            )
            .into_any_element()
    }

    /// A server's page: what it does, how it lets Trek in, where it is, and its maker's page.
    fn detail(&self, entry: &'static Entry, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let ws = self.workspace.read(cx);
        let standing = standing(entry, ws);
        let server = server_of(entry, &ws.settings.tools.mcp_servers).cloned();
        let (check, sign_in) = match &server {
            Some(m) => (
                ws.mcp_checks.get(&m.name).cloned(),
                ws.mcp_sign_ins.get(&m.name).cloned(),
            ),
            None => (None, None),
        };
        let address_host = match entry.runs_here() {
            true => t!("composer-on-this-computer"),
            false if entry.asks_address() => t!("market-own-address"),
            false => host(entry.url),
        };
        // What it runs with, where it runs here, comes before how it signs in.
        let running = |then: String| match entry.runtime() {
            Some(r) => format!(
                "{} {then}",
                t!("market-runs-here", program = r.program, runtime = r.name)
            ),
            None => then,
        };
        let how = match entry.access {
            Access::Open if entry.runs_here() => running(t!("market-how-nothing")),
            Access::Token { .. } if entry.runs_here() => {
                running(t!("market-how-key", name = entry.name))
            }
            Access::Token { .. } if entry.asks.iter().any(|a| a.secret) => {
                t!("market-how-token", name = entry.name)
            }
            Access::Cli { login } => {
                running(t!("market-how-cli", name = entry.name, login = login))
            }
            Access::Browser { account } => running(t!("market-how-browser", account = account)),
            Access::SignIn => t!("market-how-sign-in", name = entry.name),
            Access::Open if host(entry.url).starts_with("localhost:") => t!("market-how-local"),
            Access::Open => t!("market-how-open"),
            Access::Token { .. } => t!("market-how-own-token", name = entry.name),
            Access::OwnClient { setup, .. } => t!("market-how-own-client", name = setup.name),
            Access::DeviceCode => t!("market-how-code"),
        };
        let wants_client = needs_client(entry, ws);
        let access_words = access_words(entry.access);
        let action: AnyElement = match &standing {
            // Its client, or what it asks for, first: the form below.
            Standing::Available if wants_client || needs_page(entry, ws) => {
                div().into_any_element()
            }
            Standing::Available => {
                let ws = self.workspace.clone();
                Button::new("mkt-detail-add")
                    .small()
                    .primary()
                    .icon(IconName::Plus)
                    .label(t!("market-add", name = entry.name))
                    .on_click(move |_, _, cx| add(&ws, entry, cx))
                    .into_any_element()
            }
            Standing::Failed { .. } => {
                let ws = self.workspace.clone();
                Button::new("mkt-detail-retry")
                    .small()
                    .outline()
                    .icon(IconName::RefreshCw)
                    .label(t!("connections-try-again"))
                    .on_click(move |_, _, cx| retry(&ws, entry, cx))
                    .into_any_element()
            }
            _ => {
                let mut controls = h_flex().gap_2();
                if let Some(m) = &server {
                    let name = m.name.clone();
                    let ws = self.workspace.clone();
                    match next_step(m, check.as_ref(), sign_in.as_ref()) {
                        NextStep::SignIn => {
                            controls = controls.child(
                                Button::new("mkt-detail-sign-in")
                                    .small()
                                    .outline()
                                    .label(t!("settings-sign-in"))
                                    .on_click(move |_, _, cx| {
                                        ws.update(cx, |ws, cx| ws.sign_in_mcp_server(&name, cx))
                                    }),
                            )
                        }
                        NextStep::Cancel => {
                            controls = controls.child(
                                Button::new("mkt-detail-cancel")
                                    .small()
                                    .ghost()
                                    .label(t!("connections-cancel"))
                                    .on_click(move |_, _, cx| {
                                        ws.update(cx, |ws, cx| ws.cancel_mcp_sign_in(&name, cx))
                                    }),
                            )
                        }
                        NextStep::AddToken { from } => {
                            controls = controls.child(
                                Button::new("mkt-detail-token")
                                    .small()
                                    .outline()
                                    .label(t!("mcp-get-token"))
                                    .on_click(move |_, _, cx| cx.open_url(from)),
                            )
                        }
                        NextStep::SignOut | NextStep::Nothing => {}
                    }
                }
                controls
                    .child(
                        h_flex()
                            .id("mkt-detail-added")
                            .test_support()
                            .h(px(32.))
                            .px(px(12.))
                            .gap(px(6.))
                            .rounded(px(crate::fluent::control(radius::BUTTON)))
                            .bg(theme.foreground.opacity(0.06))
                            .text_size(px(text::BODY))
                            .child(
                                Icon::new(IconName::Check)
                                    .size(px(14.))
                                    .text_color(palette::emerald(cx)),
                            )
                            .child(t!("market-added")),
                    )
                    .into_any_element()
            }
        };
        let status = server.as_ref().map(|m| {
            let (tone, words, detail) = server_status(m, check.as_ref(), sign_in.as_ref());
            super::SettingsView::status_line(
                "mkt-detail-status",
                tone,
                words.shown().into_owned(),
                detail.map(|d| d.shown().into_owned()),
                cx,
            )
        });
        let tools: Option<Vec<String>> = match &check {
            Some(McpCheck::Works(tools)) if !tools.is_empty() => Some(tools.clone()),
            _ => None,
        };
        let fact = |label: String, value: AnyElement| {
            h_flex()
                .w_full()
                .items_start()
                .gap(px(16.))
                .py(px(8.))
                .border_t_1()
                .border_color(theme.foreground.opacity(0.07))
                .child(
                    div()
                        .flex_none()
                        .w(px(110.))
                        .text_size(px(text::BODY))
                        .text_color(muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::BODY))
                        .child(value),
                )
                .into_any_element()
        };
        let words = |s: String| div().line_height(relative(1.5)).child(s).into_any_element();
        let docs_host = host(entry.docs).trim_start_matches("www.").to_string();
        let docs = h_flex()
            .id("mkt-detail-docs")
            .test_support()
            .gap(px(6.))
            .cursor_pointer()
            .hover(|el| el.underline())
            .on_click(move |_, _, cx| cx.open_url(entry.docs))
            .child(t!(
                "market-docs-page",
                name = entry.name,
                docs_host = docs_host
            ))
            .child(
                Icon::new(crate::assets::Lucide::SquareArrowOutUpRight)
                    .size(px(12.))
                    .text_color(muted),
            )
            .into_any_element();
        let mono = theme.mono_font_family.clone();
        let mut facts = vec![
            fact(t!("market-fact-signs-in"), words(how)),
            fact(
                if entry.runs_here() {
                    t!("market-fact-command")
                } else {
                    t!("passwords-address")
                },
                div()
                    .font_family(mono.clone())
                    .text_size(px(text::LABEL))
                    .child(entry.url)
                    .into_any_element(),
            ),
            fact(t!("market-fact-docs"), docs),
            fact(
                t!("market-fact-category"),
                words(category_name(entry.category)),
            ),
        ];
        if let Some(note) = entry.note() {
            let label = match entry.category {
                Category::Microsoft => t!("market-fact-accounts"),
                _ if note.contains("region") => t!("market-fact-regions"),
                _ => t!("market-fact-good-to-know"),
            };
            facts.insert(2, fact(label, words(note.shown().into_owned())));
        }
        if let Access::OwnClient { setup, .. } = entry.access {
            let saved = ws
                .settings
                .tools
                .oauth_client(setup.vendor)
                .map(str::to_string);
            // Wanted before anything else can happen: first. Kept: after how it signs in.
            let at = if saved.is_none() { 0 } else { 1 };
            facts.insert(
                at,
                fact(
                    t!("market-fact-client"),
                    self.client_form(entry, setup, saved, cx),
                ),
            );
        }
        if let Some(runtime) = entry.runtime() {
            facts.insert(
                1,
                fact(t!("market-fact-needs"), self.runtime_fact(runtime, cx)),
            );
        }
        if !entry.asks.is_empty() && matches!(standing, Standing::Available) && !wants_client {
            facts.insert(0, fact(t!("market-fact-before"), self.asks_form(entry, cx)));
        }
        if let Some(status) = status {
            facts.insert(0, fact(t!("market-fact-status"), status));
        }
        if let Some(tools) = tools {
            facts.push(fact(
                t!("settings-page-tools"),
                div()
                    .font_family(mono)
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.6))
                    .child(tools.join(", "))
                    .into_any_element(),
            ));
        }
        #[cfg(any(test, feature = "test-support"))]
        {
            super::shown::text(entry.name);
            super::shown::text(&entry.about().shown());
        }
        v_flex()
            .id("mkt-detail")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(PAD))
            .pt(px(12.))
            .pb(px(16.))
            .child(self.back_button(cx))
            .child(
                h_flex()
                    .pt(px(12.))
                    .pb(px(16.))
                    .gap(px(16.))
                    .items_center()
                    .child(logo(entry, 64., cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(text::DISPLAY_S))
                                    .font_semibold()
                                    .child(entry.name),
                            )
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .text_color(muted)
                                    .child(format!("{} · {}", address_host, access_words)),
                            ),
                    )
                    .child(div().flex_none().child(action)),
            )
            .child(
                div()
                    .pb(px(16.))
                    .max_w(px(560.))
                    .text_size(px(text::TITLE))
                    .line_height(relative(1.5))
                    .child(entry.about().shown().into_owned()),
            )
            .children(facts)
            .into_any_element()
    }
}

impl Focusable for IntegrationsSheet {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for IntegrationsSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let body = match self.detail {
            Some(_) if let Some(page) = &self.family => self.family_detail(page.clone(), cx),
            Some(entry) => self.detail(entry, cx),
            None => self.grid(cx),
        };
        v_flex()
            .id("integrations-sheet")
            .test_support()
            .key_context("IntegrationsSheet")
            .track_focus(&self.focus)
            // The search binds ↓ and Return for itself, and the dialog Return: take them first.
            .capture_action(cx.listener(Self::search_down))
            .capture_action(cx.listener(Self::search_enter))
            .capture_action(cx.listener(Self::confirm))
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .child(self.header(cx))
            .child(
                div()
                    .h(px(1.))
                    .flex_none()
                    .bg(theme.foreground.opacity(0.07)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(self.sidebar(cx))
                    .child(v_flex().flex_1().min_w_0().h_full().child(body)),
            )
            .child(crate::motion::sheet_marker(&self.bounds))
    }
}

#[cfg(test)]
mod tests {
    use super::IntegrationsSheet;

    #[test]
    fn the_arrows_move_between_cards_by_row_and_column() {
        // Two sections: three cards (a row of two, then one), then two.
        // Lines: 0 heading, 1 row [0,1], 2 row [2], 3 heading, 4 row [3,4].
        let places = [(1, 0), (1, 1), (2, 0), (4, 0), (4, 1)];
        let step = |from, key| IntegrationsSheet::step(&places, from, key);
        assert_eq!(step(0, "right"), Some(1));
        assert_eq!(step(1, "right"), Some(2), "on to the next row");
        assert_eq!(step(0, "left"), None);
        assert_eq!(step(1, "down"), Some(2), "the row below has one card");
        assert_eq!(step(2, "down"), Some(3), "across the next heading");
        assert_eq!(step(4, "up"), Some(2));
        assert_eq!(step(3, "up"), Some(2));
        assert_eq!(step(0, "up"), None, "the search is above");
        assert_eq!(step(4, "down"), None);
    }
}
