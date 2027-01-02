//! What both composers share: the harness's `Composer` and the editor's AI input
//! (`ide::ai::input`). The model pill and its menu (agent › model › effort), the access pill and
//! its menu, the context ring, and the `/`, `@` and `$` picker over the text. Each composer keeps
//! a `Pickers` and implements `PickerHost`; the functions here draw and drive them for it.

use super::model_names;
use super::{fast_tier, hand_icon, look, model_name, same_model};
use crate::fluent;
use crate::mentions::{self, PickIcon, PickItem, PickKind, Trigger};
use crate::palette;
use crate::scale::{height, radius, space, text, to_rems};
use crate::ui::{self, Pill};
use crate::ui::{FieldList as _, Tip as _};
use crate::workspace::with_chosen;
use crate::workspace::{
    Prefs, Route, Scope, SettingsPage, SettingsPlace, SettingsSection, Workspace, WorkspaceEvent,
};
use gpui_kit::component::input::{InlineToken, Input, InputState, TextareaState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use trek_core::catalog::ModelInfo;
use trek_core::{AgentId, Effort, HandHolding};
use trek_i18n::t;

impl Pickers {
    /// ↑ or ↓ in the list of `n` the text before the caret opened; round from either end.
    fn step(&mut self, back: bool, n: usize) {
        self.picked = (self.picked + if back { n - 1 } else { 1 }) % n;
        self.stepped = true;
    }
}

/// The model menu's side panel.
#[derive(Clone, Copy, PartialEq)]
enum Sub {
    Effort,
    Model,
    Account,
}

/// The model panel's rail: favourites, or one agent's models.
#[derive(Clone, PartialEq)]
enum Rail {
    Favorites,
    Agent(AgentId),
    /// An agent that can't run now (signed out, not installed, its server not running): it has
    /// no models to list, and says why instead.
    Unready(AgentId),
}

/// A composer's menus and picker, as they stand.
pub struct Pickers {
    model_search: Entity<InputState>,
    pub model_open: bool,
    pub access_open: bool,
    sub: Option<Sub>,
    rail: Option<Rail>,
    /// The `/`, `@` or `$` token being completed, and the highlighted row.
    pub trigger: Option<Trigger>,
    pub picked: usize,
    /// The arrow keys put it there, since the last letter.
    stepped: bool,
    /// The row the keyboard is on in the model list (↑ ↓, ↩ picks it). `None`: wherever it starts
    /// (`Choices::start`).
    model_cursor: Option<usize>,
    /// Whether ↑ ↓ put it there since the list came up: then a row whose name is cut shows the
    /// whole name beside it, as hovering it does.
    model_keyed: bool,
    /// The model list's scroll, kept on the row the keyboard is on.
    model_scroll: ScrollHandle,
    /// "Older models" is open in the model list.
    older_open: bool,
    /// The last click on a row of the list was on "Older models": what follows at once in the same
    /// place (a double-click) is still meant for it, whatever row is there now.
    fold_clicked: bool,
    /// Claude Code's and Codex's models as the open menu first listed them, by agent: their own
    /// list may come in while it's open (just after Trek starts), and the rows would change places
    /// under the pointer. The next time the menu opens it has the new one.
    model_lists: HashMap<String, Vec<ModelInfo>>,
    /// Project files for `@`: indexed per folder, and again once they're `INDEX_TTL` old
    /// (the agent creates and deletes files while the app is open).
    file_index: Option<(PathBuf, Arc<Vec<String>>)>,
    indexed_at: Option<std::time::Instant>,
    indexing: Option<Task<()>>,
    picker_scroll: ScrollHandle,
    /// Set when Enter picked a row, so the same keypress doesn't also send.
    pub swallow_enter: Option<std::time::Instant>,
    /// Providers whose model list the open menu already asked for, so a render doesn't ask
    /// again after a fetch that came back empty. Forgotten when the menu closes.
    model_fetches: HashSet<String>,
    /// Where the model pill is in the window, as the open menu was last placed against it
    /// (`menu_fit` sizes the menu's panels to the room it leaves).
    pill_at: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
}

/// The gap the window keeps around a popup (the kit's own), and a little for the pill's.
const MENU_MARGIN: f32 = 12.;
/// The tallest a panel beside the model menu gets: the model list at its most, with its header.
const PANEL_MOST: f32 = PANEL_CHROME + FOLDED_LIST_MOST;
/// The tallest the model list gets.
const LIST_MOST: f32 = 360.;
/// The tallest it gets where older models fold: Claude Code's whole list, opened.
const FOLDED_LIST_MOST: f32 = 440.;
/// The tallest the rail beside it gets.
const RAIL_MOST: f32 = 440.;
/// The least room a panel is worth opening into: its header and a few rows.
const PANEL_LEAST: f32 = 220.;
/// A panel's header (where its models come from, the search box) and edges, around its list.
const PANEL_CHROME: f32 = 78.;
/// The model panel's width, the widest of the menu's.
const MODEL_PANEL_W: f32 = 360.;
/// The menu's own width, and its gap to the panel beside it.
const MENU_W: f32 = 260.;
const PANEL_GAP: f32 = 6.;
/// What a model row's name has beside it, across the panel: the rail (its 30 px buttons, padding
/// and hairline), the list's padding, the row's own, the star and the gaps between them.
const MODEL_ROW_CHROME: f32 = 39. + 8. + 18. + 8. + 12.;
/// The tick on the chosen row, and its gap.
const MODEL_ROW_TICK: f32 = 8. + 13.;
/// The star beside a row's name (shown on hover, or when it's a favourite), and its gap.
const MODEL_ROW_STAR: f32 = 8. + 12.;
/// What the model menu's "Model" row gives the model's name: its 260 px less the padding, the
/// agent's icon, "Model" (about 38), the chevron and the gaps (measured on screen).
const MODEL_VALUE_W: f32 = 144.;

/// How wide `text` is in a menu row's font (the theme's, at body size), as the text system
/// lays out each glyph: what a name is cut to fit by.
fn row_text_width(cx: &App) -> impl Fn(&str) -> f32 + use<> {
    let ts = cx.text_system().clone();
    let font_id = ts.resolve_font(&font(cx.theme().font_family.clone()));
    let size = px(text::BODY);
    move |t: &str| {
        t.chars()
            .map(|c| {
                ts.advance(font_id, size, c)
                    .map_or(0., |a| f32::from(a.width))
            })
            .sum()
    }
}

/// Which side of its pill the model menu opens on, and how tall its panels may be there.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MenuFit {
    above: bool,
    room: f32,
}

/// The model menu's side and room, from where its pill is (`top` and `bottom`, window px; `None`
/// before it has been placed once) in a window `viewport` tall. The kit moves a popup to the
/// pill's other side when it doesn't fit, and the menu grows and shrinks as the pointer crosses
/// its rows (Effort's panel is short, Model's is the list of every agent's models): sized by its
/// content alone, in a window without the room it went under the pill for Model and back over it
/// for Effort, out from under the pointer each time. So the side is chosen from the room alone,
/// and the panels are kept to it: above unless there's too little there and more below.
fn menu_fit(pill: Option<(f32, f32)>, viewport: f32) -> MenuFit {
    let Some((top, bottom)) = pill else {
        return MenuFit {
            above: true,
            room: PANEL_MOST,
        };
    };
    let over = top - MENU_MARGIN;
    let under = viewport - bottom - MENU_MARGIN;
    let above = over >= PANEL_LEAST || over >= under;
    MenuFit {
        above,
        room: (if above { over } else { under }).clamp(PANEL_CHROME + 60., PANEL_MOST),
    }
}

/// An effort as the menus name it: `Effort::label` is the English agents read.
pub fn effort_name(effort: Effort) -> String {
    match effort {
        Effort::Off => t!("effort-off"),
        Effort::Minimal => t!("effort-minimal"),
        Effort::Low => t!("effort-low"),
        Effort::Medium => t!("effort-medium"),
        Effort::High => t!("effort-high"),
        Effort::XHigh => t!("effort-xhigh"),
        Effort::Max => t!("effort-max"),
    }
}

/// What the model panel says for a local model server with nothing to list: one that's running
/// and has no model yet says how to get one; one that isn't running, to start it.
fn no_local_models(provider: &str, name: &str, running: bool) -> String {
    if !running {
        return t!("composer-models-none-running", name = name);
    }
    match provider {
        "ollama" => t!("composer-models-none-ollama"),
        "lmstudio" => t!("composer-models-none-lm-studio", name = name),
        _ => t!("composer-models-none-file", name = name),
    }
}

/// Whether the model menu should start fetching `provider`'s models now: it has none, no fetch
/// is out, and this menu hasn't asked yet. Records the ask.
fn should_fetch_models(
    asked: &mut HashSet<String>,
    provider: &str,
    empty: bool,
    inflight: bool,
) -> bool {
    empty && !inflight && asked.insert(provider.to_string())
}

impl Pickers {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            model_search: cx
                .new(|cx| InputState::new(window, cx).placeholder(t!("composer-model-search"))),
            model_open: false,
            access_open: false,
            sub: None,
            rail: None,
            trigger: None,
            picked: 0,
            stepped: false,
            model_cursor: None,
            model_keyed: false,
            model_scroll: ScrollHandle::new(),
            older_open: false,
            fold_clicked: false,
            model_lists: HashMap::new(),
            file_index: None,
            indexed_at: None,
            indexing: None,
            picker_scroll: ScrollHandle::new(),
            swallow_enter: None,
            model_fetches: HashSet::new(),
            pill_at: Default::default(),
        }
    }

    /// A menu or the picker is open (native views hide under them).
    pub fn open(&self) -> bool {
        self.model_open || self.access_open || self.trigger.is_some()
    }

    /// The model search field, so its host redraws as it's typed in.
    pub fn model_search(&self) -> &Entity<InputState> {
        &self.model_search
    }

    /// The model menu closed: it opens again as new.
    fn model_menu_closed(&mut self) {
        self.sub = None;
        self.model_cursor = None;
        self.model_keyed = false;
        self.older_open = false;
        self.fold_clicked = false;
        self.model_lists.clear();
        self.model_fetches.clear();
    }

    /// Enter just picked a row (so it doesn't also send).
    pub fn swallowed(&mut self) -> bool {
        self.swallow_enter
            .take()
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(250))
    }
}

/// A composer the pickers work for.
pub trait PickerHost: Sized + 'static {
    fn pickers(&mut self) -> &mut Pickers;
    fn pickers_ref(&self) -> &Pickers;
    fn workspace(&self) -> &Entity<Workspace>;
    fn scope(&self) -> &Scope;
    /// The text the picker completes in.
    fn input(&self) -> &Entity<TextareaState>;
    /// A menu or the picker opened or closed.
    fn overlay_changed(&mut self, cx: &mut Context<Self>);
    /// A pick of another agent waits for the next message, with a bar saying so
    /// (`workspace::switching`). Otherwise it applies at once.
    fn holds_switches(&self) -> bool {
        false
    }
}

/// `host`'s prefs as its menus should show them: the switch waiting for the next message included,
/// where it has the bar that says so.
pub fn shown_prefs<H: PickerHost>(host: &H, cx: &App) -> Prefs {
    let ws = host.workspace().read(cx);
    if host.holds_switches() {
        ws.chosen_prefs_in(host.scope())
    } else {
        ws.prefs_in(host.scope())
    }
}

/// Change the prefs of `host`'s scope (agent, model, effort, access, plan).
pub fn update_prefs<H: PickerHost>(host: &H, cx: &mut App, f: impl FnOnce(&mut Prefs)) {
    let scope = host.scope().clone();
    let mut p = shown_prefs(host, cx);
    f(&mut p);
    let holds = host.holds_switches();
    host.workspace().update(cx, |ws, cx| {
        if holds {
            ws.pick_prefs_in(&scope, p, cx);
        } else {
            ws.pick_prefs_now_in(&scope, p, cx);
        }
    });
}

/// Below this share of the context window the ring stays out of the way.
const CONTEXT_QUIET: f32 = 0.2;

/// MonoCode-style context meter: a ring that fills as the context window does. Hidden below
/// `CONTEXT_QUIET`; the percentage beside it from `context_popover::NEAR`, on hover before that.
pub fn context_ring(used: u64, window: u64, cx: &App) -> AnyElement {
    let theme = cx.theme().clone();
    let frac = crate::context_popover::fraction(used, window);
    // Early in a thread there's nothing to watch, and a faint ring reads as a spinner.
    if frac < CONTEXT_QUIET {
        return div().into_any_element();
    }
    // Written as the context card, the ring's tooltip and the hub write it: one count, one way.
    let tip = t!(
        "composer-context",
        percent = format!("{:.0}", frac * 100.),
        used = crate::context_popover::fmt_tokens(used),
        window = crate::context_popover::fmt_tokens(window)
    );
    h_flex()
        .id("context-ring")
        .test_support()
        .h(px(height::REGULAR))
        .min_w(px(height::REGULAR))
        .px(px(8.))
        .gap(px(6.))
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(fluent::control(radius::BUTTON)))
        .hover(|s| s.bg(theme.foreground.opacity(0.065)))
        .tip(tip.clone())
        .child(crate::context_popover::dial(used, window, cx))
        .into_any_element()
}

// ---------- model ----------

/// The model pill (agent glyph, model, effort) and its menu. `narrow`: little room, the effort
/// left out and the name cut shorter; `compact`: a narrow window; `small`: a side bar's pill.
pub fn model_pill<H: PickerHost>(
    host: &H,
    narrow: bool,
    compact: bool,
    account_room: bool,
    small: bool,
    tip: SharedString,
    window: &Window,
    cx: &mut Context<H>,
) -> AnyElement {
    let ws = host.workspace().read(cx);
    let prefs = shown_prefs(host, cx);
    let models = ws.models_with_in(host.scope(), &prefs.agent, prefs.model.as_deref());
    let model_label = prefs
        .model
        .as_deref()
        .map(|m| model_name(&models, m))
        .or_else(|| {
            ws.default_model_in(host.scope(), &prefs.agent)
                .map(|m| m.name)
        })
        // As the model list has it: "Gemini 3.1 Pro", not "Google/Gemini 3.1 Pro".
        .map(|n| model_names::row_name(&n).to_string())
        .unwrap_or_else(|| prefs.agent.display_name());
    // An effort the model ignores isn't drawn (a model on this computer has none to give).
    let has_effort = {
        let shown = prefs
            .model
            .as_deref()
            .and_then(|m| models.iter().find(|i| same_model(m, &i.id)).cloned())
            .or_else(|| ws.default_model_in(host.scope(), &prefs.agent));
        trek_core::catalog::takes_effort(&prefs.agent, shown.as_ref())
    };
    let fast = prefs.fast && fast_tier(&models, prefs.model.as_deref()).is_some();
    // Which account it runs on, once the agent has more than one and there's room for it beside
    // the model's name (which would be cut short for it otherwise).
    let account = ws
        .account_label_for(host.scope(), &prefs)
        .filter(|_| account_room && !narrow)
        .map(|l| l.shown().into_owned());
    let theme = cx.theme().clone();
    let open = host.pickers_ref().model_open;
    let me = cx.entity();
    let pill_at = host.pickers_ref().pill_at.clone();
    let seen = pill_at.clone();
    Popover::new("model-menu")
        .anchor(if model_menu_fit(&pill_at, window).above {
            Anchor::BottomLeft
        } else {
            Anchor::TopLeft
        })
        .appearance(false)
        .open(open)
        .on_open_change(cx.listener(|this: &mut H, open: &bool, _, cx| {
            let p = this.pickers();
            p.model_open = *open;
            if !*open {
                p.rail = None;
                p.model_menu_closed();
            }
            this.overlay_changed(cx);
            cx.notify();
        }))
        .trigger(
            // The agent's glyph and the model, then the effort as a five-bar signal and its
            // name (blue at Max), as the design's effort chip draws it.
            Pill::new("model-pill")
                .tooltip(tip)
                .flexible()
                .small(small)
                .open(open)
                // Where the pill is, for the menu's side and room (`menu_fit`).
                .child(
                    canvas(move |bounds, _, _| seen.set(Some(bounds)), |_, _, _, _| {})
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                )
                .child(ui::agent_glyph(&prefs.agent, cx))
                .child(
                    div()
                        .id("model-pill-label")
                        .test_support()
                        .min_w_0()
                        .max_w(px(if narrow {
                            92.
                        } else if compact {
                            120.
                        } else {
                            240.
                        }))
                        .truncate()
                        .text_color(theme.foreground.opacity(0.82))
                        .child(model_label),
                )
                .when_some(account, |el, label| {
                    el.child(
                        div()
                            .id("model-pill-account")
                            .test_support()
                            .flex_none()
                            .max_w(px(if compact { 72. } else { 120. }))
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(label),
                    )
                })
                .when(!narrow && has_effort, |el| {
                    let max = prefs.effort == Effort::Max;
                    el.child(
                        h_flex()
                            .flex_none()
                            .gap(px(6.))
                            .pl(px(2.))
                            .child(look::effort_bars(prefs.effort, cx))
                            .child(
                                div()
                                    .text_color(theme.muted_foreground)
                                    .when(max, |el| {
                                        el.text_color(palette::accent(cx)).font_medium()
                                    })
                                    .child(effort_name(prefs.effort)),
                            ),
                    )
                })
                .when(fast, |el| {
                    el.child(
                        div()
                            .id("model-pill-fast")
                            .test_support()
                            .flex_none()
                            .child(
                                Icon::new(crate::assets::Lucide::Zap)
                                    .size(px(12.))
                                    .text_color(palette::caution(cx)),
                            ),
                    )
                }),
        )
        .content(move |_, window, cx| {
            let fit = model_menu_fit(&pill_at, window);
            let keeps_room = keeps_room_beside(&pill_at, window);
            me.update(cx, |h, cx| model_menu(h, fit, keeps_room, window, cx))
        })
        .into_any_element()
}

/// `menu_fit` for the pill as it was last placed in `window`.
fn model_menu_fit(pill_at: &std::cell::Cell<Option<Bounds<Pixels>>>, window: &Window) -> MenuFit {
    menu_fit(
        pill_at
            .get()
            .map(|b| (f32::from(b.top()), f32::from(b.bottom()))),
        f32::from(window.viewport_size().height),
    )
}

/// Whether the window ends before the menu's widest panel would, with the menu at its pill. The kit
/// moves a popup left to fit, so a menu sized by its content alone went aside as a panel opened,
/// and the panel came under the pointer: the click meant for Model picked a model. So it keeps the
/// room for that panel from the start, and nothing moves.
fn keeps_room_beside(pill_at: &std::cell::Cell<Option<Bounds<Pixels>>>, window: &Window) -> bool {
    pill_at.get().is_some_and(|pill| {
        f32::from(pill.left()) + MENU_W + PANEL_GAP + MODEL_PANEL_W + MENU_MARGIN
            > f32::from(window.viewport_size().width)
    })
}

/// Open the model menu (the usage-limit bar's "Switch agent…").
pub fn open_model_menu<H: PickerHost>(host: &mut H, cx: &mut Context<H>) {
    host.pickers().model_open = true;
    host.overlay_changed(cx);
    cx.notify();
}

fn close_model_menu<H: PickerHost>(this: &mut H, cx: &mut Context<H>) {
    let p = this.pickers();
    p.model_open = false;
    p.model_menu_closed();
    this.overlay_changed(cx);
    cx.notify();
}

fn model_menu<H: PickerHost>(
    host: &mut H,
    fit: MenuFit,
    keeps_room: bool,
    window: &Window,
    cx: &mut Context<H>,
) -> AnyElement {
    let prefs = shown_prefs(host, cx);
    let ws = host.workspace().read(cx);
    let models = ws.models_with_in(host.scope(), &prefs.agent, prefs.model.as_deref());
    let current = prefs.model.clone().or_else(|| {
        ws.default_model_in(host.scope(), &prefs.agent)
            .map(|m| m.id)
    });
    let current_info = current
        .as_ref()
        .and_then(|c| models.iter().find(|m| same_model(c, &m.id)))
        .cloned();
    let fast_ok = fast_tier(&models, prefs.model.as_deref()).is_some();
    let has_effort = trek_core::catalog::takes_effort(&prefs.agent, current_info.as_ref());
    // Not there at all for an agent with one account. The agent's accounts the menu shows: with a
    // switch waiting, the new agent's.
    let choices = ws.account_choices_for(host.scope(), &prefs.agent);
    let account_label = ws
        .account_label_for(host.scope(), &prefs)
        .map(|l| l.shown().into_owned())
        .unwrap_or_default();
    let on_thread = ws.thread_id_in(host.scope()).is_some();
    let theme = cx.theme().clone();
    let muted = theme.muted_foreground;
    let sub = host.pickers_ref().sub;

    // The model's name as its row in the list has it (no provider), fit to the slot by width:
    // "Deep Research Max…", not "Deep Rese…".
    let value = current
        .as_deref()
        .map(|c| model_names::row_name(&model_name(&models, c)).to_string())
        .unwrap_or_default();
    let value_cut = model_names::short_cut(&value, MODEL_VALUE_W, row_text_width(cx));
    let main = look::surface(cx)
        .w(px(MENU_W))
        .when(fast_ok, |el| {
            el.child(
                look::row("mm-fast", false, cx)
                    .test_support()
                    .child(look::row_icon(
                        Icon::new(crate::assets::Lucide::Zap)
                            .small()
                            .text_color(muted),
                    ))
                    .child(div().flex_1().child(t!("composer-model-fast")))
                    .child(
                        Switch::new("mm-fast-switch")
                            .small()
                            .checked(prefs.fast)
                            .on_click(cx.listener(|this: &mut H, v: &bool, _, cx| {
                                let v = *v;
                                update_prefs(this, cx, |p| p.fast = v);
                            })),
                    ),
            )
        })
        .when(has_effort, |el| {
            el.child(
                look::row("mm-effort", sub == Some(Sub::Effort), cx)
                    .test_support()
                    .child(
                        div()
                            .w(px(16.))
                            .flex()
                            .justify_center()
                            .child(look::effort_bars(prefs.effort, cx)),
                    )
                    .child(div().flex_1().child(t!("composer-model-effort")))
                    .child(div().text_color(muted).child(effort_name(prefs.effort)))
                    .child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted))
                    .on_hover(cx.listener(|this: &mut H, hovered: &bool, _, cx| {
                        if *hovered {
                            this.pickers().sub = Some(Sub::Effort);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(|this: &mut H, _, _, cx| {
                        this.pickers().sub = Some(Sub::Effort);
                        cx.notify();
                    })),
            )
        })
        .child(
            look::row("mm-model", sub == Some(Sub::Model), cx)
                .test_support()
                .child(look::row_icon(ui::agent_glyph(&prefs.agent, cx)))
                .child(div().flex_1().child(t!("settings-general-model")))
                // The whole name when the slot cuts it.
                .when(value_cut.is_some(), |el| el.tip(value.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_color(muted)
                        .max_w(px(MODEL_VALUE_W))
                        .truncate()
                        .child(value_cut.clone().unwrap_or(value.clone())),
                )
                .child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted))
                .on_hover(cx.listener(|this: &mut H, hovered: &bool, window, cx| {
                    if *hovered {
                        show_model_panel(this, window, cx);
                    }
                }))
                .on_click(cx.listener(|this: &mut H, _, window, cx| {
                    show_model_panel(this, window, cx);
                })),
        )
        .when(!choices.is_empty(), |el| {
            el.child(
                look::row("mm-account", sub == Some(Sub::Account), cx)
                    .test_support()
                    .child(look::row_icon(
                        Icon::new(crate::assets::Lucide::Users)
                            .small()
                            .text_color(muted),
                    ))
                    .child(div().flex_1().child(t!("composer-model-account")))
                    .child(
                        div()
                            .text_color(muted)
                            .max_w(px(120.))
                            .truncate()
                            .child(account_label),
                    )
                    .child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted))
                    .on_hover(cx.listener(|this: &mut H, hovered: &bool, _, cx| {
                        if *hovered {
                            this.pickers().sub = Some(Sub::Account);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(|this: &mut H, _, _, cx| {
                        this.pickers().sub = Some(Sub::Account);
                        cx.notify();
                    })),
            )
        });

    let panel = match sub {
        Some(Sub::Effort) => Some(effort_panel(&prefs, current_info.as_ref(), cx)),
        Some(Sub::Model) => Some(model_panel(host, &prefs, fit.room, window, cx)),
        Some(Sub::Account) if !choices.is_empty() => {
            Some(account_panel(&prefs, choices, on_thread, cx))
        }
        Some(Sub::Account) | None => None,
    };
    h_flex()
        .id("model-menu-body")
        .test_support()
        // The menu's own rows stay by the pill, whichever side it opened on.
        .map(|el| {
            if fit.above {
                el.items_end()
            } else {
                el.items_start()
            }
        })
        .gap(px(PANEL_GAP))
        .child(main)
        .children(panel)
        .when(keeps_room && sub != Some(Sub::Model), |el| {
            // What's kept is the popup's, so a click there closes it, as one beside it would.
            el.min_w(px(MENU_W + PANEL_GAP + MODEL_PANEL_W)).child(
                div().flex_1().self_stretch().on_any_mouse_down(cx.listener(
                    |this: &mut H, _, _, cx| {
                        close_model_menu(this, cx);
                    },
                )),
            )
        })
        .into_any_element()
}

fn effort_panel<H: PickerHost>(
    prefs: &Prefs,
    model: Option<&ModelInfo>,
    cx: &mut Context<H>,
) -> AnyElement {
    let efforts: Vec<Effort> = model
        .map(|m| m.efforts.clone())
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| {
            vec![
                Effort::Low,
                Effort::Medium,
                Effort::High,
                Effort::XHigh,
                Effort::Max,
            ]
        });
    let current = prefs.effort;
    look::surface(cx)
        .w(px(200.))
        .children(efforts.into_iter().map(|e| {
            look::picked_row(
                SharedString::from(format!("eff-{}", e.as_str())),
                e == current,
                cx,
            )
            .test_support()
            .child(look::effort_bars(e, cx))
            .child(
                div()
                    .flex_1()
                    .when(e == Effort::Max, |el| el.text_color(palette::accent(cx)))
                    .child(effort_name(e)),
            )
            .when(e == current, |el| {
                el.child(Icon::new(IconName::Check).size(px(13.)))
            })
            .on_click(cx.listener(move |this: &mut H, _, _, cx| {
                update_prefs(this, cx, |p| p.effort = e);
                close_model_menu(this, cx);
            }))
        }))
        .into_any_element()
}

/// The accounts the agent can run on. A thread under way goes on in a new session on the one
/// picked, from a recap: its session stays in the other's folder, and the panel says so first.
fn account_panel<H: PickerHost>(
    prefs: &Prefs,
    choices: Vec<crate::workspace::accounts::AccountChoice>,
    on_thread: bool,
    cx: &mut Context<H>,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let current = prefs.account.clone();
    look::surface(cx)
        .w(px(260.))
        .children(choices.into_iter().map(|c| {
            let selected = c.id == current;
            let key = c.id.clone().unwrap_or_else(|| "default".to_string());
            let id = c.id.clone();
            look::picked_row(SharedString::from(format!("account-{key}")), selected, cx)
                .test_support()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(c.label.shown().into_owned()))
                        .when_some(c.detail, |el, who| {
                            el.child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .truncate()
                                    .text_color(muted)
                                    .child(who.shown().into_owned()),
                            )
                        }),
                )
                .when(selected, |el| {
                    el.child(Icon::new(IconName::Check).size(px(13.)))
                })
                .on_click(cx.listener(move |this: &mut H, _, _, cx| {
                    let id = id.clone();
                    update_prefs(this, cx, |p| p.account = id);
                    close_model_menu(this, cx);
                }))
        }))
        .when(on_thread, |el| {
            el.child(
                div()
                    .id("account-recap-note")
                    .test_support()
                    .px(px(8.))
                    .py(px(6.))
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(t!("composer-account-note")),
            )
        })
        .into_any_element()
}

/// The model panel's rail and what it lists for the search typed: the models (of the agent on the
/// rail, or the favourites), the row the older ones fold under, and "Use <what was typed>" when no
/// model has that exact id (an agent takes models its list doesn't know).
struct Choices {
    rail: Rail,
    /// The models with a row of their own now, in the order the rows are in.
    list: Vec<(AgentId, ModelInfo)>,
    /// Where the model in use is among them.
    chosen: Option<usize>,
    fold: Option<Fold>,
    custom: Option<(AgentId, String)>,
    searching: bool,
}

/// The "Older models" row.
#[derive(Clone, Copy)]
struct Fold {
    /// How many of `Choices::list` come before it; the rest are in it, when it's open.
    at: usize,
    count: usize,
    open: bool,
}

/// A row of the model list.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Model(usize),
    Fold,
    Custom,
}

impl Choices {
    fn rows(&self) -> usize {
        self.list.len() + usize::from(self.fold.is_some()) + usize::from(self.custom.is_some())
    }

    /// What row `row` is.
    fn line(&self, row: usize) -> Line {
        let row = match self.fold {
            Some(f) if row == f.at => return Line::Fold,
            Some(f) if row > f.at => row - 1,
            _ => row,
        };
        if row < self.list.len() {
            Line::Model(row)
        } else {
            Line::Custom
        }
    }

    /// The row `list`'s model `i` is in.
    fn row_of(&self, i: usize) -> usize {
        i + usize::from(self.fold.is_some_and(|f| i >= f.at))
    }

    /// Where the keyboard starts: on the model in use, so that its row is the one lit, or on the
    /// first one found.
    fn start(&self) -> usize {
        (self.chosen.filter(|_| !self.searching)).map_or(0, |i| self.row_of(i))
    }

    /// The row the keyboard is on.
    fn cursor(&self, kept: Option<usize>) -> usize {
        kept.unwrap_or_else(|| self.start())
            .min(self.rows().saturating_sub(1))
    }

    /// Where row `row` is among the list's children, the providers' labels counted in.
    fn child(&self, row: usize) -> usize {
        let names: Vec<&str> = self.list.iter().map(|(_, m)| m.name.as_str()).collect();
        match self.line(row) {
            Line::Model(i) => model_names::child_index(&names, i) + (row - i),
            Line::Fold | Line::Custom => match self.list[..self.list.len().min(row)].len() {
                0 => row,
                before => model_names::child_index(&names, before - 1) + (row + 1 - before),
            },
        }
    }
}

/// `a` and `b` name one model, whichever of them has a snapshot's date.
fn one_model(a: &str, b: &str) -> bool {
    same_model(a, b) || same_model(b, a)
}

/// The models `agent` has in the menu, older ones and the one in use with them.
fn listed_models<H: PickerHost>(
    host: &H,
    agent: &AgentId,
    current: Option<&str>,
    cx: &App,
) -> Vec<ModelInfo> {
    let ws = host.workspace().read(cx);
    // A thread on another machine lists that machine's agents and models.
    if ws.machine_in(host.scope()).is_some() {
        return ws.models_for_in(host.scope(), agent);
    }
    let list = match host.pickers_ref().model_lists.get(&agent.key()) {
        Some(kept) => kept.clone(),
        None => menu_models(ws, agent),
    };
    with_chosen(agent, list, current)
}

/// This computer's models of `agent` for the menu: its own list, then the older ones it runs.
fn menu_models(ws: &Workspace, agent: &AgentId) -> Vec<ModelInfo> {
    let mut models = ws.models_for(agent);
    models.extend(ws.older_models_for(agent));
    models
}

fn model_choices<H: PickerHost>(host: &H, prefs: &Prefs, cx: &App) -> Choices {
    let ws = host.workspace().read(cx);
    let pickers = host.pickers_ref();
    let rail = pickers
        .rail
        .clone()
        .unwrap_or_else(|| Rail::Agent(prefs.agent.clone()));
    let current = prefs.model.clone().or_else(|| {
        ws.default_model_in(host.scope(), &prefs.agent)
            .map(|m| m.id)
    });
    let in_use = |a: &AgentId| current.as_deref().filter(|_| *a == prefs.agent);
    let is_chosen = |(a, m): &(AgentId, ModelInfo)| in_use(a).is_some_and(|c| one_model(c, &m.id));
    let favorites = ws.favorite_models();
    let query_clean = pickers.model_search.read(cx).value().trim().to_string();
    let query = query_clean.to_lowercase();
    let searching = !query.is_empty();
    let list: Vec<(AgentId, ModelInfo)> = match &rail {
        Rail::Agent(a) => listed_models(host, a, in_use(a), cx)
            .into_iter()
            .map(|m| (a.clone(), m))
            .collect(),
        Rail::Favorites => ws
            .picker_agents_in(host.scope())
            .iter()
            .flat_map(|a| {
                let mut models = listed_models(host, a, None, cx);
                // A Claude model keeps its star where no list has it. Another machine's models are
                // the ones it lists.
                if ws.machine_in(host.scope()).is_none() {
                    let of_agent = format!("{}/", a.key());
                    for id in favorites.iter().filter_map(|f| f.strip_prefix(&of_agent)) {
                        models = with_chosen(a, models, Some(id));
                    }
                }
                models.into_iter().map(move |m| (a.clone(), m))
            })
            .filter(|(a, m)| favorites.contains(&format!("{}/{}", a.key(), m.id)))
            .collect(),
        Rail::Unready(_) => vec![],
    };
    let list: Vec<(AgentId, ModelInfo)> = list
        .into_iter()
        .filter(|(_, m)| model_names::search_matches(&query, &m.name, &m.id))
        .collect();
    // An agent that serves many providers' models ("Google/Gemini 3.1 Pro", OpenRouter's
    // "Google: …") has them under one label each; ↑ ↓ go through them in that order.
    let mut list = model_names::group_by_provider(list, |(_, m)| m.name.as_str());
    // The older ones go under a row of their own, but for the one in use, which stays in sight. A
    // search looks through them all, and the favourites are what the user put there.
    let mut fold = None;
    if matches!(rail, Rail::Agent(_)) && !searching {
        let (older, mut now): (Vec<_>, Vec<_>) = list.into_iter().partition(|(_, m)| m.older);
        let (in_use, older): (Vec<_>, Vec<_>) = older.into_iter().partition(&is_chosen);
        now.extend(in_use);
        if !older.is_empty() {
            let open = pickers.older_open;
            fold = Some(Fold {
                at: now.len(),
                count: older.len(),
                open,
            });
            if open {
                now.extend(older);
            }
        }
        list = now;
    }
    let has_exact_match = list
        .iter()
        .any(|(_, m)| m.id.eq_ignore_ascii_case(&query_clean));
    let custom = match &rail {
        Rail::Agent(a) if searching && !has_exact_match => Some((a.clone(), query_clean)),
        _ => None,
    };
    Choices {
        chosen: list.iter().position(is_chosen),
        rail,
        list,
        fold,
        custom,
        searching,
    }
}

/// Whether `ev`, on a model's row, is the rest of a double-click on "Older models": the rows moved
/// as it opened or closed, and this one came under the pointer.
fn meant_for_fold<H: PickerHost>(host: &mut H, ev: &ClickEvent) -> bool {
    let p = host.pickers();
    p.fold_clicked &= ev.click_count() > 1;
    p.fold_clicked
}

/// Open "Older models", or close it. The row itself comes to the top of a list too long for the
/// window, so that what it opened is in sight.
fn toggle_older<H: PickerHost>(host: &mut H, cx: &mut Context<H>) {
    let prefs = shown_prefs(host, cx);
    let choices = model_choices(host, &prefs, cx);
    let Some(fold) = choices.fold else { return };
    let child = choices.child(fold.at);
    let p = host.pickers();
    p.older_open = !fold.open;
    // A keyboard that was among the rows that go is on the row that took them.
    if p.model_cursor.is_some() {
        p.model_cursor = Some(fold.at);
    }
    if p.older_open {
        p.model_scroll.scroll_to_top_of_item(child);
    } else {
        p.model_scroll.scroll_to_item(child);
    }
    cx.notify();
}

/// The Model panel opens beside the menu, and the keyboard goes to its search field.
fn show_model_panel<H: PickerHost>(host: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if host.pickers_ref().sub != Some(Sub::Model) {
        let ws = host.workspace().read(cx);
        let lists = [AgentId::ClaudeCode, AgentId::Codex].map(|a| (a.key(), menu_models(ws, &a)));
        for (agent, models) in lists {
            host.pickers().model_lists.entry(agent).or_insert(models);
        }
        host.pickers().sub = Some(Sub::Model);
        // A long list opens on the model in use.
        let prefs = shown_prefs(host, cx);
        let choices = model_choices(host, &prefs, cx);
        if let Some(i) = choices.chosen {
            let child = choices.child(choices.row_of(i));
            host.pickers_ref().model_scroll.scroll_to_item(child);
        }
    }
    let search = host.pickers_ref().model_search.clone();
    crate::ui::keep_placeholder(&search, t!("composer-model-search"), window, cx);
    if !search.read(cx).focus_handle(cx).is_focused(window) {
        search.update(cx, |s, cx| s.focus(window, cx));
    }
    cx.notify();
}

/// Choose `agent`'s `model` and close the menu.
fn pick_model<H: PickerHost>(host: &mut H, agent: AgentId, model: String, cx: &mut Context<H>) {
    let here = host.scope().clone();
    host.workspace().update(cx, |ws, cx| {
        // Another machine's models are its own user's choice.
        if ws.machine_in(&here).is_none() {
            ws.chose_model(&agent, &model, cx);
        }
    });
    update_prefs(host, cx, |p| {
        p.agent = agent;
        p.model = Some(model);
    });
    close_model_menu(host, cx);
}

/// A key while the model menu is open: ↑ ↓ move through the models (opening the panel first),
/// ↩ chooses the one the keyboard is on, ⎋ closes the menu. Returns whether the key was taken.
fn model_key<H: PickerHost>(
    host: &mut H,
    key: &str,
    window: &mut Window,
    cx: &mut Context<H>,
) -> bool {
    if !matches!(key, "up" | "down" | "enter" | "escape") {
        return false;
    }
    if key == "escape" {
        close_model_menu(host, cx);
        let input = host.input().read(cx).focus_handle(cx);
        input.focus(window, cx);
        return true;
    }
    if host.pickers_ref().sub != Some(Sub::Model) {
        if key == "enter" {
            return false;
        }
        show_model_panel(host, window, cx);
        return true;
    }
    let prefs = shown_prefs(host, cx);
    let choices = model_choices(host, &prefs, cx);
    let n = choices.rows();
    if n == 0 {
        return key != "enter";
    }
    let at = choices.cursor(host.pickers_ref().model_cursor);
    let keep_in_view = |host: &mut H, to: usize| {
        let p = host.pickers();
        p.model_cursor = Some(to);
        p.model_keyed = true;
        p.model_scroll.scroll_to_item(choices.child(to));
    };
    match key {
        "up" => keep_in_view(host, (at + n - 1) % n),
        "down" => keep_in_view(host, (at + 1) % n),
        _ => {
            let chosen = match choices.line(at) {
                Line::Model(i) => {
                    let (agent, m) = &choices.list[i];
                    Some((agent.clone(), m.id.clone()))
                }
                Line::Fold => {
                    toggle_older(host, cx);
                    None
                }
                Line::Custom => choices.custom.clone(),
            };
            if let Some((agent, id)) = chosen {
                pick_model(host, agent, id, cx);
            }
        }
    }
    cx.notify();
    true
}

/// "Older models" and how many, over the ones it opens in place.
fn older_row<H: PickerHost>(
    fold: Fold,
    rows: usize,
    lit: bool,
    read: bool,
    cx: &mut Context<H>,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let label = t!("composer-models-older");
    look::picked_row("models-older", false, cx)
        .test_support()
        .flex_none()
        .text_color(muted)
        .row_beside_field(format!("{label}, {}", fold.count), fold.at, rows, read)
        .aria_expanded(fold.open)
        .when(lit, |el| el.bg(look::chip_fill(cx)))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .child(div().min_w_0().truncate().child(label))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(text::LABEL))
                        .child(fold.count.to_string()),
                ),
        )
        .child(
            Icon::new(if fold.open {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            })
            .size(px(13.))
            .text_color(muted),
        )
        .on_click(cx.listener(|this: &mut H, _, _, cx| {
            this.pickers().fold_clicked = true;
            toggle_older(this, cx);
        }))
        .into_any_element()
}

fn model_panel<H: PickerHost>(
    host: &mut H,
    prefs: &Prefs,
    room: f32,
    window: &Window,
    cx: &mut Context<H>,
) -> AnyElement {
    let choices = model_choices(host, prefs, cx);
    let cursor = choices.cursor(host.pickers_ref().model_cursor);
    let rows_in_all = choices.rows();
    let on_line = choices.line(cursor);
    let row_of: Vec<usize> = (0..choices.list.len()).map(|i| choices.row_of(i)).collect();
    let Choices {
        rail,
        list,
        chosen,
        fold,
        custom,
        searching,
    } = choices;
    // On another machine: its list is what it sent; nothing is fetched from here.
    let on_machine = host.workspace().read(cx).machine_in(host.scope()).is_some();
    if let Rail::Agent(AgentId::Direct(ref p)) = rail
        && !on_machine
    {
        let (empty, inflight) = {
            let ws = host.workspace().read(cx);
            (
                ws.models_for(&AgentId::Direct(p.clone())).is_empty(),
                ws.direct_inflight.contains(p),
            )
        };
        // A local server is asked each time the menu opens, though it listed some: a model pulled
        // since shows without restarting Trek.
        let should_fetch = should_fetch_models(
            &mut host.pickers().model_fetches,
            p,
            empty || trek_core::catalog::is_local_provider(p),
            inflight,
        );
        if should_fetch {
            let pid = p.clone();
            host.workspace().update(cx, |ws, cx| {
                ws.fetch_direct_models(&pid, cx);
            });
        }
    }

    let is_inflight = if let Rail::Agent(AgentId::Direct(ref p)) = rail {
        let ws = host.workspace().read(cx);
        ws.direct_inflight.contains(p)
    } else {
        false
    };

    let ws = host.workspace().read(cx);
    let agents = ws.picker_agents_in(host.scope());
    // What isn't set up on another machine is set up there: only this computer's are listed.
    let unready = if on_machine {
        vec![]
    } else {
        ws.unready_agents()
    };
    let favorites = ws.favorite_models();
    let theme = cx.theme().clone();
    // The rail names the agent that runs a model, not necessarily its maker. GitHub Copilot,
    // Devin and routed Codex setups can each offer models from several providers, so say
    // "through" rather than making the rail look like a provider taxonomy.
    let source = match &rail {
        Rail::Favorites => t!("composer-models-favorite"),
        Rail::Agent(agent) => t!("composer-models-through", agent = agent.display_name()),
        Rail::Unready(agent) => agent.display_name(),
    };
    let google_note = match &rail {
        Rail::Agent(a) | Rail::Unready(a) => trek_core::google::kind(a).is_some(),
        Rail::Favorites => false,
    };
    // What an agent that can't run says, and where to put that right.
    let unready_note = match &rail {
        Rail::Unready(agent) => unready
            .iter()
            .find(|(a, ..)| a == agent)
            .map(|(_, name, why)| why.says(name)),
        _ => None,
    };

    let keyed = host.pickers_ref().model_keyed;
    let on_row = keyed && has_keyboard(host, window, cx);
    let custom_row = custom.map(|(agent, custom_id)| {
        let lit = on_line == Line::Custom;
        let agent2 = agent.clone();
        let id2 = custom_id.clone();
        look::picked_row(
            SharedString::from(format!("m-custom-{}", custom_id)),
            false,
            cx,
        )
        .test_support()
        .flex_none()
        .group("model-row")
        .row_beside_field(
            t!("composer-model-use", model = &custom_id),
            rows_in_all - 1,
            rows_in_all,
            on_row && lit,
        )
        .when(lit, |el| el.bg(look::chip_fill(cx)))
        .child(
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(
                    Icon::new(IconName::Plus)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(t!("composer-model-use", model = custom_id)),
                ),
        )
        .on_click(cx.listener(move |this: &mut H, _, _, cx| {
            pick_model(this, agent2.clone(), id2.clone(), cx);
        }))
    });

    let empty = list.is_empty() && custom_row.is_none();

    let rail_button = |id: SharedString,
                       active: bool,
                       icon: AnyElement,
                       tip: SharedString,
                       target: Rail,
                       cx: &mut Context<H>| {
        div()
            .id(id)
            .test_support()
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(fluent::control(radius::BUTTON)))
            .cursor_pointer()
            .when(active, |el| el.bg(look::pressed(cx)))
            .hover(|s| s.bg(look::chip_fill(cx)))
            .tip(tip.clone())
            .child(icon)
            .on_click(cx.listener(move |this: &mut H, _, window, cx| {
                let p = this.pickers();
                p.rail = Some(target.clone());
                p.model_cursor = None;
                p.model_keyed = false;
                p.older_open = false;
                // The search keeps the keyboard when another agent's list comes up.
                if !matches!(target, Rail::Unready(_)) {
                    show_model_panel(this, window, cx);
                }
                cx.notify();
            }))
    };
    // The rail scrolls within the room too: with many agents set up it is the tallest thing here.
    let mut rail_col = v_flex()
        .id("model-rail")
        .flex_none()
        .max_h(px(room.min(RAIL_MOST)))
        .overflow_y_scroll()
        .gap(px(2.))
        .p(px(4.))
        .border_r_1()
        .border_color(look::hairline(cx))
        .child(rail_button(
            "rail-fav".into(),
            rail == Rail::Favorites,
            Icon::new(IconName::Star)
                .small()
                .text_color(theme.muted_foreground)
                .into_any_element(),
            t!("composer-model-favorites").into(),
            Rail::Favorites,
            cx,
        ));
    for a in &agents {
        rail_col = rail_col.child(rail_button(
            SharedString::from(format!("rail-{}", a.key())),
            rail == Rail::Agent(a.clone()),
            ui::agent_glyph(a, cx).into_any_element(),
            a.display_name().into(),
            Rail::Agent(a.clone()),
            cx,
        ));
    }
    // Agents that can't run now: dimmed, and the panel says why.
    for (a, name, why) in &unready {
        rail_col = rail_col.child(rail_button(
            SharedString::from(format!("rail-{}", a.key())),
            rail == Rail::Unready(a.clone()),
            div()
                .opacity(0.45)
                .child(ui::agent_glyph(a, cx))
                .into_any_element(),
            why.says(name).into(),
            Rail::Unready(a.clone()),
            cx,
        ));
    }

    // What each row shows: its name without the provider its group's label says, cut in the
    // middle where it's still too long for the row, as the row's font measures it.
    let names: Vec<&str> = list.iter().map(|(_, m)| m.name.as_str()).collect();
    let labels: Vec<Option<String>> = (0..names.len())
        .map(|i| model_names::group_label_before(&names, i).map(String::from))
        .collect();
    let shown: Vec<(&str, f32)> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let tick = if chosen == Some(i) {
                MODEL_ROW_TICK
            } else {
                0.
            };
            let windows = look::PICKED_ROW_START - space::M;
            (
                model_names::row_name(name),
                MODEL_PANEL_W - MODEL_ROW_CHROME - tick - windows,
            )
        })
        .collect();
    let measure = row_text_width(cx);
    let cuts = model_names::middle_cuts(&shown, &measure);
    let shown_w: Vec<f32> = shown.iter().map(|(_, w)| *w).collect();
    let shown: Vec<String> = shown.into_iter().map(|(n, _)| n.to_string()).collect();
    let model_scroll = host.pickers_ref().model_scroll.clone();
    let mut rows: Vec<AnyElement> = Vec::with_capacity(list.len() + 8);
    let mut fold_row = fold.map(|f| {
        let lit = on_line == Line::Fold;
        (f.at, older_row(f, rows_in_all, lit, on_row && lit, cx))
    });
    for (i, (agent, m)) in list.into_iter().enumerate() {
        if let Some((_, row)) = fold_row.take_if(|(at, _)| *at == i) {
            rows.push(row);
        }
        // A quiet label over each provider's rows, as "Models through …" over the panel.
        if let Some(label) = &labels[i] {
            rows.push(
                div()
                    .id(SharedString::from(format!("model-group-{label}")))
                    .test_support()
                    // In the scrolling list, or the list shrinks it away.
                    .flex_none()
                    .px(px(8.))
                    .pt(px(if i == 0 { 6. } else { 12. }))
                    .pb(px(2.))
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .aria_label(label.clone())
                    .child(label.clone())
                    .into_any_element(),
            );
        }
        let selected = chosen == Some(i);
        let lit = on_line == Line::Model(i);
        // What its maker says it's for. An older one's is about the one that took its place
        // ("Previous generation…"), which the row it's under says already.
        let about = m.about.clone().filter(|_| !m.older);
        let fav_key = format!("{}/{}", agent.key(), m.id);
        let is_fav = favorites.contains(&fav_key);
        let id = m.id.clone();
        let agent2 = agent.clone();
        let whole = shown[i].clone();
        let cut = cuts[i].clone();
        // The whole name over a row the keyboard is on, in place of the cut one (as a Mac's
        // table shows a cell's whole text): the rows around it stay in view.
        // Where the whole name fits before the tick (over the star's room, the star not shown),
        // it's simply the row's own text, on the row's own fill; past the row, a box.
        let fits_row = !is_fav && measure(&whole) <= shown_w[i] + MODEL_ROW_STAR;
        let key_tip = (keyed && lit && cut.is_some()).then(|| {
            let windows = look::PICKED_ROW_START - space::M;
            let full = h_flex()
                .id("model-full-name")
                .test_support()
                .font_family(theme.font_family.clone())
                .rounded(px(fluent::control(radius::BUTTON)))
                .text_size(px(text::BODY))
                .whitespace_nowrap()
                .child(whole.clone());
            let full = if fits_row {
                full.h(px(28.))
                    .px(px(8.))
                    .bg(look::card_fill(cx).blend(look::chip_fill(cx)))
            } else {
                full.h(px(28.))
                    .px(px(8.))
                    .bg(theme.popover)
                    .text_color(theme.popover_foreground)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
            };
            let offset = if fits_row {
                point(px(windows), px(0.))
            } else {
                point(px(windows), px(1.))
            };
            div().absolute().top_0().left_0().child(
                deferred(
                    anchored()
                        .offset(offset)
                        .snap_to_window_with_margin(px(8.))
                        .child(full),
                )
                .with_priority(gpui_kit::base::POPUP_PRIORITY + 1),
            )
        });
        rows.push(
            look::picked_row(
                SharedString::from(format!("m-{}-{}", agent.key(), m.id)),
                selected,
                cx,
            )
            .test_support()
            // The list scrolls where there's no room for them all, rather than press them together.
            .flex_none()
            .group("model-row")
            // The whole name, provider and all, as a screen reader says it.
            .row_beside_field(
                model_names::spoken_name(&m.name),
                row_of[i],
                rows_in_all,
                on_row && lit,
            )
            .aria_selected(selected)
            .when_some(about.clone(), |el, about| {
                el.py(px(4.)).aria_description(about)
            })
            .when(lit, |el| el.bg(look::chip_fill(cx)))
            .when(cut.is_some(), |el| el.tip(whole.clone()))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            // Should the measure be off by a hair, the middle goes here too, not
                            // the end.
                            .text_ellipsis_middle()
                            .child(cut.unwrap_or(whole)),
                    )
                    .when_some(about, |el, about| {
                        el.child(
                            div()
                                .id(SharedString::from(format!(
                                    "about-{}-{}",
                                    agent.key(),
                                    m.id
                                )))
                                .test_support()
                                .text_size(px(text::LABEL))
                                .line_height(px(16.))
                                .text_color(theme.muted_foreground)
                                .line_clamp(2)
                                .child(about),
                        )
                    }),
            )
            .children(key_tip)
            .child(
                div()
                    .id(SharedString::from(format!("fav-{fav_key}")))
                    .when(!is_fav, |el| {
                        el.invisible().group_hover("model-row", |s| s.visible())
                    })
                    .child(
                        Icon::new(if is_fav {
                            IconName::StarFill
                        } else {
                            IconName::Star
                        })
                        .xsmall()
                        .text_color(theme.muted_foreground),
                    )
                    .on_click(cx.listener(move |this: &mut H, ev: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        if meant_for_fold(this, ev) {
                            return;
                        }
                        let key = fav_key.clone();
                        this.workspace().update(cx, |ws, cx| {
                            ws.star_model(key);
                            ws.save_settings(cx);
                        });
                    })),
            )
            .when(selected, |el| {
                el.child(Icon::new(IconName::Check).size(px(13.)))
            })
            .on_click(cx.listener(move |this: &mut H, ev: &ClickEvent, _, cx| {
                if meant_for_fold(this, ev) {
                    return;
                }
                pick_model(this, agent2.clone(), id.clone(), cx);
            }))
            .into_any_element(),
        );
    }
    rows.extend(fold_row.map(|(_, row)| row));

    let search = host.pickers_ref().model_search.clone();
    // What an empty list says, and where to put it right: a provider that gave no models (not
    // running, no key) isn't "no match".
    let (empty_text, fix): (String, Option<SettingsPlace>) = {
        if is_inflight {
            (t!("composer-models-loading"), None)
        } else {
            match &rail {
                Rail::Favorites => (t!("composer-models-no-favorites"), None),
                Rail::Unready(_) => (
                    unready_note.clone().unwrap_or_default(),
                    Some(SettingsPlace::from(SettingsPage::Agents)),
                ),
                Rail::Agent(_) if searching => (t!("composer-models-no-match"), None),
                Rail::Agent(AgentId::Direct(provider)) => {
                    let name = AgentId::Direct(provider.clone()).display_name();
                    if trek_core::catalog::is_local_provider(provider) {
                        let running = host.workspace().read(cx).local_server_running(provider);
                        (
                            no_local_models(provider, &name, running),
                            Some(SettingsSection::LocalModels.into()),
                        )
                    } else {
                        (
                            t!("composer-models-none-key", name = name),
                            Some(SettingsSection::ApiKeys.into()),
                        )
                    }
                }
                Rail::Agent(agent) => (
                    t!("composer-models-unlisted", agent = agent.display_name()),
                    None,
                ),
            }
        }
    };
    let unready_panel = matches!(rail, Rail::Unready(_));
    look::surface(cx)
        .p_0()
        .w(px(MODEL_PANEL_W))
        .child(
            h_flex().items_start().child(rail_col).child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        v_flex()
                            .px(px(8.))
                            .pt(px(8.))
                            .pb(px(if unready_panel { 8. } else { 4. }))
                            .gap(px(4.))
                            .border_b_1()
                            .border_color(look::hairline(cx))
                            .child(
                                div()
                                    .id("model-source")
                                    .test_support()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(source),
                            )
                            // Gemini and Antigravity: who may drive them (`trek_core::google`).
                            .when(google_note, |el| {
                                el.child(
                                    div()
                                        .id("google-note")
                                        .test_support()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(t!("settings-agents-google-note")),
                                )
                            })
                            .when(!unready_panel, |el| {
                                el.child(
                                    Input::new(&search).small().appearance(false).prefix(
                                        Icon::new(IconName::Search)
                                            .small()
                                            .text_color(theme.muted_foreground),
                                    ),
                                )
                            }),
                    )
                    .child(
                        v_flex()
                            .id("model-list")
                            .test_support()
                            .role(Role::ListBox)
                            .aria_label(t!("settings-page-models"))
                            .track_scroll(&model_scroll)
                            .p(px(4.))
                            .max_h(px((room - PANEL_CHROME).min(if fold.is_some() {
                                FOLDED_LIST_MOST
                            } else {
                                LIST_MOST
                            })))
                            .overflow_y_scroll()
                            .children(rows)
                            .when_some(custom_row, |el, row| el.child(row))
                            .when(empty, |el| {
                                el.child(
                                    v_flex()
                                        .id("model-empty")
                                        .test_support()
                                        .p_3()
                                        .gap(px(8.))
                                        .text_size(to_rems(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(empty_text)
                                        .when_some(fix, |el, place| {
                                            el.child(
                                                div()
                                                    .id("model-fix")
                                                    .test_support()
                                                    .cursor_pointer()
                                                    .text_color(theme.foreground)
                                                    .hover(|s| s.underline())
                                                    .child(trek_i18n::t!(
                                                        "settings-open-page",
                                                        page = place.page.title()
                                                    ))
                                                    .on_click(cx.listener(
                                                        move |this: &mut H, _, _, cx| {
                                                            let main =
                                                                this.scope().in_main_window();
                                                            this.workspace().update(
                                                                cx,
                                                                |ws, cx| {
                                                                    ws.open_settings(place, cx);
                                                                    if !main {
                                                                        cx.emit(WorkspaceEvent::ActivateMain);
                                                                    }
                                                                },
                                                            );
                                                            close_model_menu(this, cx);
                                                        },
                                                    )),
                                            )
                                        }),
                                )
                            }),
                    ),
            ),
        )
        .into_any_element()
}

// ---------- access ----------

/// The access (hand-holding) pill and its menu. `compact`: the icon alone, its name a tooltip;
/// `small`: a side bar's pill.
pub fn access_pill<H: PickerHost>(
    host: &H,
    compact: bool,
    small: bool,
    cx: &mut Context<H>,
) -> AnyElement {
    let hh = host
        .workspace()
        .read(cx)
        .prefs_in(host.scope())
        .hand_holding;
    let theme = cx.theme().clone();
    let open = host.pickers_ref().access_open;
    let tint = if hh == HandHolding::FullAccess {
        palette::caution(cx)
    } else {
        theme.muted_foreground
    };
    let me = cx.entity();
    Popover::new("access-menu")
        .anchor(Anchor::BottomLeft)
        .appearance(false)
        .open(open)
        .on_open_change(cx.listener(|this: &mut H, open: &bool, _, cx| {
            this.pickers().access_open = *open;
            this.overlay_changed(cx);
            cx.notify();
        }))
        .trigger(
            Pill::new("access-pill")
                .small(small)
                .open(open)
                .when(compact, |p| p.tooltip(crate::settings_view::level_name(hh)))
                .child(hand_icon(hh).size(px(look::ICON)).text_color(tint))
                // What it may touch stays easy to read: the ink of the model's name, and the full
                // ink for full access.
                .when(!compact, |p| {
                    let full = hh == HandHolding::FullAccess;
                    p.child(
                        div()
                            .text_color(theme.foreground.opacity(if full { 1. } else { 0.82 }))
                            .when(full, |el| el.font_medium())
                            .child(crate::settings_view::level_name(hh)),
                    )
                }),
        )
        .content(move |_, _, cx| me.update(cx, |h, cx| access_menu(h, cx)))
        .into_any_element()
}

fn access_menu<H: PickerHost>(host: &mut H, cx: &mut Context<H>) -> AnyElement {
    let ws = host.workspace().read(cx);
    let current = ws.prefs_in(host.scope()).hand_holding;
    // The lock of the computer that runs the thread: another machine's is its own to lift.
    let access = ws.full_access_in(host.scope());
    let unlocked = access == Ok(true);
    let locked_there = access.err();
    let on_machine = locked_there.is_some();
    let theme = cx.theme().clone();
    look::surface(cx)
        .w(px(340.))
        .children(HandHolding::ALL.into_iter().map(|level| {
            let locked = level == HandHolding::FullAccess && !unlocked;
            let tint = if level == HandHolding::FullAccess {
                palette::caution(cx)
            } else {
                theme.muted_foreground
            };
            look::picked_row(
                SharedString::from(format!("hh-{level:?}")),
                level == current,
                cx,
            )
            .items_start()
            .py(px(8.))
            .rounded(px(fluent::control(radius::BUTTON)))
            .child(
                div()
                    .pt(px(2.))
                    .when(locked, |el| el.opacity(0.55))
                    .child(hand_icon(level).size(px(look::ICON)).text_color(tint)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_medium()
                            // The line under it says how to turn it on, so that stays readable.
                            .when(locked, |el| el.opacity(0.55))
                            .child(crate::settings_view::level_name(level)),
                    )
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .whitespace_normal()
                            .line_height(relative(1.4))
                            .text_color(theme.muted_foreground)
                            .child(match (&locked_there, locked) {
                                (Some(name), true) => {
                                    t!("composer-full-access-locked", name = name)
                                }
                                (None, true) => {
                                    t!("composer-full-access-off")
                                }
                                _ => crate::settings_view::level_note(level),
                            }),
                    ),
            )
            .on_click(cx.listener(move |this: &mut H, _, _, cx| {
                // Another machine's lock isn't in this computer's settings.
                if locked && on_machine {
                    return;
                }
                if locked {
                    let route = Route::Settings(crate::workspace::SettingsPage::Permissions);
                    let main = this.scope().in_main_window();
                    this.workspace().update(cx, |ws, cx| {
                        if main {
                            ws.navigate(route, cx)
                        } else {
                            ws.show_in_main(route, cx)
                        }
                    });
                } else {
                    update_prefs(this, cx, |p| p.hand_holding = level);
                }
                this.pickers().access_open = false;
                this.overlay_changed(cx);
                cx.notify();
            }))
        }))
        .id("access-menu-body")
        .test_support()
        .into_any_element()
}

// ---------- `/`, `@` and `$` ----------

/// Type `ch` (`/`, `@` or `$`) to open its picker: `/` goes at the start of the message, the
/// others at the cursor (after a space).
pub fn insert_trigger<H: PickerHost>(
    host: &mut H,
    ch: &str,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    host.input().update(cx, |s, cx| {
        let v = s.value().to_string();
        let cursor = s.cursor();
        let needs_space = ch != "/" && cursor > 0 && !v[..cursor].ends_with(char::is_whitespace);
        if ch == "/" {
            // Commands only open at the start of a message: a draft keeps its text and gets the
            // slash in front (one undo takes it away again).
            if v.is_empty() || v == "/" {
                s.set_value("/", window, cx);
                s.set_selected_range(1..1, cx);
            } else if v.starts_with('/') {
                let end = v.find(char::is_whitespace).unwrap_or(v.len());
                s.set_selected_range(end..end, cx);
            } else {
                s.set_selected_range(0..0, cx);
                s.insert("/", window, cx);
            }
        } else {
            s.insert(
                if needs_space {
                    format!(" {ch}")
                } else {
                    ch.to_string()
                },
                window,
                cx,
            );
        }
    });
    let handle = host.input().read(cx).focus_handle(cx);
    handle.focus(window, cx);
    update_trigger(host, cx);
}

/// The token before the cursor opens a picker, or doesn't any more.
pub fn update_trigger<H: PickerHost>(host: &mut H, cx: &mut Context<H>) {
    let state = host.input().read(cx);
    let next = mentions::trigger_at(&state.value(), state.cursor());
    let p = host.pickers();
    if next.as_ref().map(|t| (&t.kind, &t.query)) != p.trigger.as_ref().map(|t| (&t.kind, &t.query))
    {
        p.picked = 0;
        p.stepped = false;
    }
    let mention = next.as_ref().is_some_and(|t| t.kind == PickKind::Mention);
    p.trigger = next;
    if mention {
        ensure_file_index(host, cx);
    }
    host.overlay_changed(cx);
}

impl Pickers {
    /// The files and folders of `cwd` (folders end with `/`), as last read.
    pub fn files(&self, cwd: Option<&Path>) -> Arc<Vec<String>> {
        self.file_index
            .as_ref()
            .filter(|(root, _)| Some(root.as_path()) == cwd)
            .map(|(_, files)| files.clone())
            .unwrap_or_default()
    }

    /// The folder's files are being read.
    pub fn reading_files(&self) -> bool {
        self.indexing.is_some()
    }
}

/// How long an `@` file index is served before the next `@` looks at the folder again.
const INDEX_TTL: std::time::Duration = std::time::Duration::from_secs(2);

/// Index the folder's files for `@` in the background: once per folder, and again when the
/// last pass is `INDEX_TTL` old. The old list is served until the new one lands.
pub fn ensure_file_index<H: PickerHost>(host: &mut H, cx: &mut Context<H>) {
    let Some(root) = host.workspace().read(cx).cwd_in(host.scope()) else {
        return;
    };
    let p = host.pickers_ref();
    let fresh = p.file_index.as_ref().is_some_and(|(r, _)| *r == root)
        && p.indexed_at.is_some_and(|at| at.elapsed() < INDEX_TTL);
    if fresh || p.indexing.is_some() {
        return;
    }
    let r = root.clone();
    let task = cx.spawn(async move |this, cx| {
        let files = cx
            .background_executor()
            .spawn(async move { mentions::index_files(&r) })
            .await;
        let _ = this.update(cx, |this: &mut H, cx| {
            let p = this.pickers();
            p.file_index = Some((root, Arc::new(files)));
            p.indexed_at = Some(std::time::Instant::now());
            p.indexing = None;
            // The folder on screen changed meanwhile: index that one too.
            if p.trigger
                .as_ref()
                .is_some_and(|t| t.kind == PickKind::Mention)
            {
                ensure_file_index(this, cx);
            }
            cx.notify();
        });
    });
    host.pickers().indexing = Some(task);
}

/// The open picker's rows.
pub fn picker_items<H: PickerHost>(host: &H, cx: &App) -> Vec<PickItem> {
    let p = host.pickers_ref();
    let Some(t) = &p.trigger else { return vec![] };
    let ws = host.workspace().read(cx);
    let scope = host.scope();
    let agent = shown_prefs(host, cx).agent;
    let q = t.query.to_lowercase();
    let commands = ws.slash_commands(scope, &agent);
    let matches = |name: &str, desc: &str| {
        q.is_empty() || name.to_lowercase().contains(&q) || desc.to_lowercase().contains(&q)
    };
    let rank = |name: &str| {
        if name.to_lowercase().starts_with(&q) {
            0
        } else {
            1
        }
    };
    let mut items: Vec<PickItem> = match t.kind {
        PickKind::Slash => {
            let mut v: Vec<_> = commands
                .iter()
                .filter(|c| {
                    c.kind != trek_agents::CommandKind::Agent
                        // `permissions full`, `consult arena`: arguments of a command listed once
                        // (the phone's list keeps them), not rows of their own.
                        && !(c.kind == trek_agents::CommandKind::Command && c.name.contains(' '))
                        && matches(&c.name, &c.description)
                })
                .collect();
            v.sort_by_key(|c| rank(&c.name));
            v.into_iter()
                .map(|c| PickItem {
                    label: format!("/{}", c.name),
                    detail: c.description.clone(),
                    insert: format!("/{}", c.name),
                    icon: if c.kind == trek_agents::CommandKind::Skill {
                        PickIcon::Skill
                    } else {
                        PickIcon::Command
                    },
                })
                .collect()
        }
        PickKind::Skill => {
            let codex = agent == AgentId::Codex;
            let mut v: Vec<_> = commands
                .iter()
                // By name only: `$HOME` or `$5` in a sentence mustn't find a skill whose
                // description has the word, and take ↩ from sending.
                .filter(|c| {
                    c.kind == trek_agents::CommandKind::Skill
                        && (q.is_empty() || c.name.to_lowercase().contains(&q))
                })
                .collect();
            v.sort_by_key(|c| rank(&c.name));
            v.into_iter()
                .map(|c| PickItem {
                    label: c.name.clone(),
                    detail: c.description.clone(),
                    // Codex invokes skills as $name; Claude Code as /name.
                    insert: if codex {
                        format!("${}", c.name)
                    } else {
                        format!("/{}", c.name)
                    },
                    icon: PickIcon::Skill,
                })
                .collect()
        }
        PickKind::Mention => {
            let mut v: Vec<PickItem> = commands
                .iter()
                .filter(|c| {
                    c.kind == trek_agents::CommandKind::Agent && matches(&c.name, &c.description)
                })
                .take(6)
                .map(|c| PickItem {
                    label: format!("agent-{}", c.name),
                    detail: c.description.clone(),
                    insert: format!("@agent-{}", c.name),
                    icon: PickIcon::Agent,
                })
                .collect();
            // Another folder's files (the window moved to a thread elsewhere) aren't offered.
            if let Some((_, files)) = p
                .file_index
                .as_ref()
                .filter(|(root, _)| ws.cwd_in(scope).as_ref() == Some(root))
            {
                v.extend(
                    mentions::match_files(files, &t.query, 40)
                        .into_iter()
                        .map(|f| {
                            let dir = f.ends_with('/');
                            let trimmed = f.trim_end_matches('/');
                            let (parent, name) = trimmed.rsplit_once('/').unwrap_or(("", trimmed));
                            PickItem {
                                label: if dir {
                                    format!("{name}/")
                                } else {
                                    name.to_string()
                                },
                                detail: parent.to_string(),
                                insert: if dir {
                                    // Drilling into a folder keeps typing its path.
                                    format!("@{f}")
                                } else {
                                    trek_core::media::mention_of(&f)
                                },
                                icon: if dir {
                                    PickIcon::Folder
                                } else {
                                    PickIcon::File
                                },
                            }
                        }),
                );
            }
            v
        }
    };
    items.truncate(60);
    items
}

/// The first prefix match supplies display-only text, never document content. A substring
/// match can still be picked with Enter, but cannot be appended as a ghost suffix.
pub fn slash_ghost<H: PickerHost>(host: &H, cx: &App) -> Option<String> {
    let t = host.pickers_ref().trigger.as_ref()?;
    let state = host.input().read(cx);
    if t.kind != PickKind::Slash
        || t.query.is_empty()
        || !state.selected_range().is_empty()
        || state.cursor() != state.value().len()
        || mentions::trigger_at(&state.value(), state.cursor()).as_ref() != Some(t)
    {
        return None;
    }
    let first = picker_items(host, cx).into_iter().next()?;
    let typed_len = 1 + t.query.len();
    let suffix = first.insert.get(typed_len..)?;
    (first.insert[..typed_len].eq_ignore_ascii_case(&format!("/{}", t.query)) && !suffix.is_empty())
        .then(|| suffix.to_string())
}

/// Paint after the textarea, using its current caret geometry (including wrapping and scroll).
/// The canvas owns no text, selection or hitbox, so drafts, copy and send cannot include it.
pub fn slash_ghost_overlay<H: PickerHost>(host: &H, cx: &App) -> Option<AnyElement> {
    let ghost = slash_ghost(host, cx)?;
    let input = host.input().clone();
    // The accepted token's blue, faded: what Tab or ↩ would put in.
    let color = palette::token(cx).opacity(0.5);
    let family = cx.theme().font_family.clone();
    Some(
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                let s = input.read(cx);
                if !s.focus_handle(cx).is_focused(window) {
                    return;
                }
                let Some((caret, height)) = s.cursor_layout() else {
                    return;
                };
                let bounds = s.input_bounds();
                let origin = point(
                    // Against the typed text: past the caret's width the two read as separate
                    // words, where the design draws one.
                    caret.left(),
                    caret.top() - (height - caret.size.height) / 2. + s.scroll_offset().y,
                );
                let run = TextRun {
                    len: ghost.len(),
                    font: font(family.clone()),
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                // The composer's textarea is set to `look::TEXT` rems.
                let line = window.text_system().shape_line(
                    ghost.clone().into(),
                    window.rem_size() * look::TEXT,
                    &[run],
                    None,
                );
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let _ = line.paint(origin, height, TextAlign::Left, None, window, cx);
                });
            },
        )
        .absolute()
        .size_full()
        .into_any_element(),
    )
}

/// Put row `ix` in place of the token being completed.
pub fn accept_pick<H: PickerHost>(
    host: &mut H,
    ix: usize,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let Some(t) = host.pickers_ref().trigger.clone() else {
        return;
    };
    // The caret moved since the picker opened (a click, ←, Home) and no longer sits in the token
    // the rows are for: the picker catches up, and nothing is replaced.
    let stale = {
        let live = host.input().read(cx);
        mentions::trigger_at(&live.value(), live.cursor()).as_ref() != Some(&t)
    };
    if stale {
        update_trigger(host, cx);
        cx.notify();
        return;
    }
    let Some(item) = picker_items(host, cx).into_iter().nth(ix) else {
        return;
    };
    let folder = item.icon == PickIcon::Folder;
    host.input().update(cx, |s, cx| {
        let cursor = s.cursor();
        if t.kind == PickKind::Slash {
            let token = InlineToken::new(item.insert.clone(), item.insert.clone());
            if s.replace_range_with_token(t.start..cursor, token, window, cx)
                .is_ok()
            {
                s.insert(" ", window, cx);
            }
        } else {
            s.set_selected_range(t.start..cursor, cx);
            // Folders keep the picker open so you can keep drilling down.
            s.replace(
                if folder {
                    item.insert.clone()
                } else {
                    format!("{} ", item.insert)
                },
                window,
                cx,
            );
        }
    });
    host.pickers().picked = 0;
    host.pickers().stepped = false;
    update_trigger(host, cx);
    cx.notify();
}

/// A key the textarea turns into an action (↑ ↓ ⎋ ⇥ ↩) while the picker is open: it moves,
/// closes or picks, and stops there. Otherwise it goes on to the textarea.
pub fn picker_action<H: PickerHost>(
    host: &mut H,
    key: &str,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    if host.pickers_ref().model_open && model_key(host, key, window, cx) {
        cx.stop_propagation();
        cx.notify();
        return;
    }
    let n = picker_items(host, cx).len();
    if host.pickers_ref().trigger.is_none() || (n == 0 && key != "escape") {
        cx.propagate();
        return;
    }
    let p = host.pickers();
    match key {
        "escape" => {
            p.trigger = None;
            host.overlay_changed(cx);
        }
        "up" => p.step(true, n),
        "down" => p.step(false, n),
        _ => {
            let at = p.picked.min(n - 1);
            let at = if key == "tab" && slash_ghost(host, cx).is_some() {
                0
            } else {
                at
            };
            accept_pick(host, at, window, cx)
        }
    }
    let p = host.pickers_ref();
    p.picker_scroll.scroll_to_item(p.picked);
    cx.stop_propagation();
    cx.notify();
}

/// Keys that reach the composer before the textarea while the picker is open.
pub fn picker_key<H: PickerHost>(
    host: &mut H,
    ev: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    // The model menu open: its keys first. Typing starts the search (the Model panel opens, the
    // field takes the letter), and moves the keyboard back to the top of the list.
    if host.pickers_ref().model_open {
        let ks = &ev.keystroke;
        if !ks.modifiers.modified() && model_key(host, ks.key.as_str(), window, cx) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !ks.modifiers.secondary() && !ks.modifiers.alt && !ks.modifiers.control {
            host.pickers().model_cursor = None;
            host.pickers().model_keyed = false;
            if let Some(typed) = ks
                .key_char
                .as_deref()
                .filter(|c| c.chars().all(|c| !c.is_control()))
                && host.pickers_ref().sub != Some(Sub::Model)
            {
                show_model_panel(host, window, cx);
                let search = host.pickers_ref().model_search.clone();
                let text = format!("{}{typed}", search.read(cx).value());
                search.update(cx, |s, cx| s.set_value(text, window, cx));
                cx.stop_propagation();
                cx.notify();
            }
        }
        return;
    }
    if host.pickers_ref().trigger.is_none() {
        return;
    }
    let n = picker_items(host, cx).len();
    let ks = &ev.keystroke;
    if ks.modifiers.modified() && !ks.modifiers.shift {
        return;
    }
    let p = host.pickers();
    match ks.key.as_str() {
        "escape" => {
            p.trigger = None;
            host.overlay_changed(cx);
        }
        "up" if n > 0 => p.step(true, n),
        "down" if n > 0 => p.step(false, n),
        "enter" | "tab" if n > 0 && !ks.modifiers.shift => {
            if ks.key == "enter" {
                p.swallow_enter = Some(std::time::Instant::now());
            }
            let at = p.picked.min(n - 1);
            let at = if ks.key == "tab" && slash_ghost(host, cx).is_some() {
                0
            } else {
                at
            };
            accept_pick(host, at, window, cx)
        }
        _ => return,
    }
    cx.stop_propagation();
    cx.notify();
}

/// Whether a field these lists are beside has the keyboard. Where another one has it, that one
/// is what a screen reader is at, not the row of a list still open here.
fn has_keyboard<H: PickerHost>(host: &H, window: &Window, cx: &App) -> bool {
    let search = &host.pickers_ref().model_search;
    host.input().read(cx).focus_handle(cx).is_focused(window)
        || search.read(cx).focus_handle(cx).is_focused(window)
}

/// The open picker: its rows over the composer.
pub fn picker<H: PickerHost>(host: &H, window: &Window, cx: &mut Context<H>) -> Option<AnyElement> {
    let p = host.pickers_ref();
    let t = p.trigger.as_ref()?;
    let items = picker_items(host, cx);
    let theme = cx.theme().clone();
    // A refresh of a list already on screen isn't "indexing": the rows are there.
    let indexed_here = {
        let ws = host.workspace().read(cx);
        p.file_index
            .as_ref()
            .is_some_and(|(root, _)| ws.cwd_in(host.scope()).as_ref() == Some(root))
    };
    let no_folder = host.workspace().read(cx).cwd_in(host.scope()).is_none();
    let empty = match t.kind {
        PickKind::Mention if no_folder => t!("composer-files-no-project"),
        PickKind::Mention if p.indexing.is_some() && !indexed_here => t!("composer-files-indexing"),
        PickKind::Mention => t!("composer-files-no-match"),
        PickKind::Skill => t!("composer-skills-no-match"),
        PickKind::Slash => t!("composer-commands-no-match"),
    };
    let of = items.len();
    let picked = p.picked.min(of.saturating_sub(1));
    let on_row = p.stepped && has_keyboard(host, window, cx);
    let list = match t.kind {
        PickKind::Mention => t!("palette-files"),
        PickKind::Skill => t!("settings-page-skills"),
        PickKind::Slash => t!("palette-commands"),
    };
    // Commands and skills are two-line rows (name over description) with no icon, as the
    // design's skill popover; files and agents keep the icon that tells them apart.
    let files = t.kind == PickKind::Mention;
    // `#F7F7F7` on Paper: lighter than a chip, it only says which row ↩ picks.
    let lit = theme
        .foreground
        .opacity(if theme.mode.is_dark() { 0.06 } else { 0.035 });
    Some(
        look::surface(cx)
            // It lies over the transcript (and on Study over the strip under the card): a click
            // on a row is the row's alone, never also a turn's copy, undo or retry under it.
            .occlude()
            .w(px(if files { 420. } else { 326. }))
            .max_w_full()
            .rounded(px(fluent::surface(radius::CARD)))
            .when(items.is_empty(), |el| {
                el.child(
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .text_size(px(text::BODY))
                        .text_color(theme.muted_foreground)
                        .child(empty),
                )
            })
            .child(
                v_flex()
                    .id("picker-list")
                    .test_support()
                    .role(Role::ListBox)
                    .aria_label(list)
                    .gap(px(if files { 2. } else { 8. }))
                    .max_h(px(if files { 300. } else { 290. }))
                    .overflow_y_scroll()
                    .track_scroll(&p.picker_scroll)
                    .children(items.into_iter().enumerate().map(|(i, item)| {
                        let icon = match item.icon {
                            PickIcon::Command => Icon::new(IconName::SquareTerminal),
                            PickIcon::Skill => Icon::new(crate::icons::Mark::Skills),
                            PickIcon::Agent => Icon::new(crate::icons::Mark::Agents),
                            PickIcon::File => Icon::new(IconName::File),
                            PickIcon::Folder => Icon::new(IconName::Folder),
                        };
                        let detail = item.detail.clone();
                        h_flex()
                            .id(("pick", i))
                            .test_support()
                            .row_beside_field(
                                match detail.is_empty() {
                                    true => item.label.to_string(),
                                    false => format!("{}, {detail}", item.label),
                                },
                                i,
                                of,
                                on_row && i == picked,
                            )
                            .px(px(12.))
                            .py(px(6.))
                            .min_h(px(if files { 30. } else { 47. }))
                            .gap(px(8.))
                            .relative()
                            .rounded(px(fluent::control(radius::CARD)))
                            .cursor_pointer()
                            .when(i == picked, |el| el.bg(lit))
                            .hover(move |s| s.bg(lit))
                            .children(fluent::selection_bar(i == picked, cx))
                            .when(files, |el| {
                                el.rounded(px(fluent::control(radius::BUTTON))).child(
                                    icon.size(px(look::ICON)).text_color(theme.muted_foreground),
                                )
                            })
                            .child({
                                let name = div()
                                    .truncate()
                                    .text_size(px(text::BODY))
                                    .text_color(theme.foreground)
                                    .child(item.label);
                                let detail = (!detail.is_empty()).then(|| {
                                    div()
                                        .truncate()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(detail)
                                });
                                if files {
                                    // A file's folder reads beside its name, so every row is one
                                    // line as tall as the next.
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(8.))
                                        .child(name.flex_none().max_w(relative(0.65)))
                                        .children(detail.map(|d| d.flex_1().min_w_0()))
                                } else {
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(2.))
                                        .child(name)
                                        .children(detail)
                                }
                            })
                            .on_click(cx.listener(move |this: &mut H, _, window, cx| {
                                accept_pick(this, i, window, cx)
                            }))
                    })),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings gpui's `test` attribute in over the built-in one.
    use super::{no_local_models, should_fetch_models};
    use std::collections::HashSet;

    #[test]
    fn the_model_menu_keeps_its_side_and_fits_the_room() {
        use super::{MenuFit, PANEL_MOST, menu_fit};
        // Not placed yet: above, as tall as it gets.
        assert_eq!(
            menu_fit(None, 800.),
            MenuFit {
                above: true,
                room: PANEL_MOST
            }
        );
        // A thread's composer, at the foot of a tall window: above, with all the room.
        let fit = menu_fit(Some((900., 928.)), 1000.);
        assert!(fit.above && fit.room == PANEL_MOST);
        // A new thread's, mid-window in a small one (his Windows laptop): still above, the
        // panels kept to the room there, so the Model panel no longer sends it under the pill.
        let fit = menu_fit(Some((330., 358.)), 620.);
        assert!(fit.above, "{fit:?}");
        assert!(fit.room <= 330. - 8. && fit.room >= 220., "{fit:?}");
        // The side depends on the pill and the window alone, never on which panel is open.
        assert_eq!(fit, menu_fit(Some((330., 358.)), 620.));
        // Next to nothing above (a pill near the top): below, where there's more.
        let fit = menu_fit(Some((120., 148.)), 700.);
        assert!(!fit.above && fit.room == PANEL_MOST, "{fit:?}");
        // Little either way: the bigger side, and never less than a header and two rows.
        let fit = menu_fit(Some((150., 178.)), 300.);
        assert!(fit.above && fit.room >= 130., "{fit:?}");
    }

    #[test]
    fn a_running_local_server_with_no_models_says_how_to_get_one() {
        assert_eq!(
            no_local_models("ollama", "Ollama", true),
            "No models yet. In a terminal: ollama pull qwen3-coder"
        );
        assert!(no_local_models("lmstudio", "LM Studio", true).starts_with("No models yet."));
        assert!(no_local_models("llamacpp", "llama.cpp", true).starts_with("No models yet."));
        // Not running: it's the server to start, not a model to get.
        assert_eq!(
            no_local_models("ollama", "Ollama", false),
            "No models came back from Ollama. Is it running?"
        );
    }

    #[test]
    fn a_menu_asks_for_a_providers_models_once() {
        let mut asked = HashSet::new();
        assert!(should_fetch_models(&mut asked, "ollama", true, false));
        // The ask came back empty and a render looks again: not twice.
        assert!(!should_fetch_models(&mut asked, "ollama", true, false));
        // Another provider is its own ask; one with models or a fetch out isn't asked at all.
        assert!(should_fetch_models(&mut asked, "other", true, false));
        assert!(!should_fetch_models(&mut asked, "third", false, false));
        assert!(!should_fetch_models(&mut asked, "fourth", true, true));
        // Closing the menu forgets what it asked.
        asked.clear();
        assert!(should_fetch_models(&mut asked, "ollama", true, false));
    }
}
