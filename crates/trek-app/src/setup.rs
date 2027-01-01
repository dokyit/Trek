//! Setup that waits for you. Trek's first screen goes straight to a thread with the best agent
//! that's signed in here; everything else is a checklist (Settings › Get Set Up, and a card
//! under the new-thread composer that can be put away), never a gate.
//!
//! - Where no agent is signed in yet, the new-thread screen offers the ways to start in plain
//!   words (`choices`): free (`FREE`: OpenCode on one of its free models, no account), a Claude
//!   plan or a ChatGPT plan, each set up in place without a terminal, a numbered step at a time
//!   (`Connect`, `connect_panel`), and API keys, OpenRouter's free models, local models and other
//!   agents under "Other ways".
//! - Each macOS permission is asked for when a feature first needs it, with a line on why
//!   (`Feature`, `ask_card`): computer use (Accessibility, Screen Recording), dictation
//!   (Microphone, Speech Recognition), banners for a thread that finished while you were away
//!   (Notifications), and an agent refused a protected folder (Full Disk Access). Local Network
//!   has no prompt Trek can raise or read: macOS shows its own, with Trek's reason
//!   (`NSLocalNetworkUsageDescription`), when a phone or another machine first connects.
//!   Nothing is asked at launch.

use crate::composer::look;
use crate::onboarding::Step;
use crate::permissions::{Grant, Permission, Status};
use crate::scale::{text, to_rems};
use crate::workspace::{FreeList, Route, SettingsPage, SettingsPlace, SettingsSection, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::Path;
use trek_agents::opencode_free::FreeModel;
use trek_core::catalog::DIRECT_PROVIDERS;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::{AgentId, HandHolding};
use trek_i18n::{Said, t};

/// A feature that needs macOS permissions, asked for when it's first used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feature {
    ComputerUse,
    Dictation,
    /// A banner when a thread finishes while you're in another app.
    Banners,
    /// An agent was refused a protected folder (its name as shown: "~/Documents", "iCloud Drive").
    ProtectedFolder(String),
}

impl Feature {
    /// Its name in settings (`onboarding.asked`) and in the verify driver (`ask <key>`).
    pub fn key(&self) -> &'static str {
        match self {
            Feature::ComputerUse => "computer-use",
            Feature::Dictation => "dictation",
            Feature::Banners => "banners",
            Feature::ProtectedFolder(_) => "protected-folder",
        }
    }

    pub fn from_key(key: &str) -> Option<Feature> {
        Some(match key.trim() {
            "computer-use" => Feature::ComputerUse,
            "dictation" => Feature::Dictation,
            "banners" => Feature::Banners,
            "protected-folder" => Feature::ProtectedFolder("~/Documents".into()),
            _ => return None,
        })
    }

    /// The permissions it needs.
    pub fn needs(&self) -> &'static [Permission] {
        match self {
            Feature::ComputerUse => &[Permission::Accessibility, Permission::ScreenRecording],
            Feature::Dictation => &[Permission::Microphone, Permission::SpeechRecognition],
            Feature::Banners => &[Permission::Notifications],
            Feature::ProtectedFolder(_) => &[Permission::FullDiskAccess],
        }
    }

    /// The card's title.
    pub fn title(&self) -> String {
        match self {
            Feature::ComputerUse => t!("feature-computer-use"),
            Feature::Dictation => t!("feature-dictation"),
            Feature::Banners => t!("feature-banners"),
            Feature::ProtectedFolder(folder) => t!("feature-protected-folder", folder = folder),
        }
    }

    /// Why the feature needs them, in one line.
    pub fn why(&self) -> String {
        match self {
            Feature::ComputerUse => t!("feature-computer-use-why"),
            Feature::Dictation => t!("feature-dictation-why"),
            Feature::Banners => t!("feature-banners-why"),
            Feature::ProtectedFolder(_) => t!("feature-protected-folder-why"),
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Feature::ComputerUse => Icon::new(crate::assets::Lucide::Monitor),
            Feature::Dictation => Icon::new(crate::assets::Lucide::Mic),
            Feature::Banners => Icon::new(IconName::Bell),
            Feature::ProtectedFolder(_) => Icon::new(crate::assets::Lucide::Lock),
        }
    }
}

/// Whether permission `p` at `status` still has to be granted for its feature: not granted and
/// something Trek can do about it (a bare `cargo run` can't ask at all; an unreadable Full Disk
/// Access counts as missing, since an agent was just refused).
pub fn still_needed(p: Permission, status: Status) -> bool {
    match status {
        Status::Granted | Status::NeedsApp => false,
        Status::Unknown => p == Permission::FullDiskAccess,
        Status::NotYet | Status::Denied | Status::Replaced => true,
    }
}

/// `feature`'s permissions that aren't granted, with where each stands (`status` reads one).
pub fn missing(
    feature: &Feature,
    status: impl Fn(Permission) -> Status,
) -> Vec<(Permission, Status)> {
    feature
        .needs()
        .iter()
        .map(|p| (*p, status(*p)))
        .filter(|(p, s)| still_needed(*p, *s))
        .collect()
}

/// The protected folder a tool's `output` says macOS refused, if it says one: "Operation not
/// permitted" on a path in Documents, Desktop, Downloads or iCloud Drive under `home`.
pub fn protected_refusal(output: &str, home: &Path) -> Option<String> {
    const FOLDERS: [(&str, &str); 4] = [
        ("Library/Mobile Documents", "iCloud Drive"),
        ("Documents", "~/Documents"),
        ("Desktop", "~/Desktop"),
        ("Downloads", "~/Downloads"),
    ];
    let home = home.to_string_lossy();
    output
        .lines()
        .filter(|l| l.contains("Operation not permitted"))
        .find_map(|line| {
            FOLDERS.iter().find_map(|(rel, name)| {
                let full = format!("{}/{rel}", home.trim_end_matches('/'));
                let tilde = format!("~/{rel}");
                let at = |p: &str| {
                    line.match_indices(p).any(|(i, _)| {
                        // The folder itself or something in it, not "Documents-old".
                        matches!(
                            line[i + p.len()..].chars().next(),
                            None | Some('/' | ':' | '\'' | '"' | ' ')
                        )
                    })
                };
                (at(&full) || at(&tilde)).then(|| name.to_string())
            })
        })
}

/// How good a ready agent is to start with: a vendor's own agent on your login first (Claude
/// Code, then Codex, then the rest), then a model on an API key, then a local model, the mock
/// last.
fn rank(agent: &AgentId) -> u8 {
    match agent {
        AgentId::ClaudeCode => 0,
        AgentId::Codex => 1,
        AgentId::Direct(p)
            if p == trek_core::catalog::MOCK_PROVIDER
                || p == trek_core::catalog::MOCK_RELAY_PROVIDER =>
        {
            6
        }
        AgentId::Direct(p) => {
            if DIRECT_PROVIDERS.iter().any(|d| d.id == p && d.local) {
                4
            } else {
                3
            }
        }
        _ => 2,
    }
}

/// The best agent of `ready` to start with (`rank`; the first of equals).
pub fn best_agent(ready: &[AgentId]) -> Option<AgentId> {
    ready.iter().min_by_key(|a| rank(a)).cloned()
}

/// The first web address in `line` (a sign-in page a CLI printed).
pub fn first_url(line: &str) -> Option<String> {
    let at = line.find("https://")?;
    let url: String = line[at..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>' | ')'))
        .collect();
    (url.len() > "https://".len()).then_some(url)
}

/// An agent being installed and signed in from the new-thread screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Connect {
    pub agent: AgentId,
    pub stage: Stage,
    /// It's on this computer: found before, or installed here just now.
    pub installed: bool,
    /// The last line the install or sign-in printed.
    pub line: Said,
    /// The sign-in page, once the sign-in printed it.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Installing,
    /// Installed: the sign-in, which opens the browser, waits for the user's press.
    ToSignIn,
    /// Waiting for the user to finish in the browser.
    SigningIn,
    /// Start free: OpenCode is asked which models are free.
    Choosing,
    /// Start free: none of the free models is one Trek picks for people, so they choose.
    Choose(Vec<FreeModel>),
    Failed(Said),
}

/// One item of the setup checklist.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub step: Step,
    pub title: String,
    pub detail: String,
    /// It's set up, something was chosen on it, or the user settled it with Done or Continue.
    /// Opening it isn't enough.
    pub done: bool,
    /// It was opened: the card doesn't suggest it again.
    pub looked: bool,
}

impl Item {
    /// What the step gives, as the card says it after its name.
    fn gives(&self) -> String {
        match self.step {
            Step::Permissions => t!("setup-mac-permissions-gives"),
            _ => self.detail.trim_end_matches(['.', '。']).to_string(),
        }
    }
}

/// What the checklist needs to know, read from the workspace (kept apart for tests).
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// The best agent ready to use, by name.
    pub ready_agent: Option<String>,
    pub keys: bool,
    pub local_models: bool,
    pub phone: bool,
    /// The permissions every built-in feature needs are granted (macOS).
    pub permissions: bool,
    /// The look isn't the one Trek starts with.
    pub appearance: bool,
    /// Nor is how much an agent may do by itself.
    pub approvals: bool,
    /// The steps settled with Done or Continue, and those opened (their keys).
    pub kept: Vec<String>,
    pub looked: Vec<String>,
}

impl Facts {
    pub fn of(ws: &Workspace) -> Facts {
        let ready = ws.ready_agents_found();
        let best = best_agent(&ready);
        let s = &ws.settings;
        Facts {
            ready_agent: best.map(|a| a.display_name()),
            keys: !s.api_providers.is_empty() || !ws.keyed_providers().is_empty(),
            local_models: ready.iter().any(|a| rank(a) == 4),
            phone: s.mobile.enabled || !ws.machines.list.is_empty(),
            permissions: permissions_granted(),
            appearance: s.appearance.is_chosen(),
            approvals: s.general.hand_holding != HandHolding::default(),
            kept: s.onboarding.kept.clone(),
            looked: s.onboarding.looked.clone(),
        }
    }
}

/// Every permission a built-in feature needs is granted. Looked at no more than every two
/// seconds: the new-thread screen's card asks on every draw, and each look asks macOS (TCC, the
/// notification center) or opens a file (Full Disk Access).
fn permissions_granted() -> bool {
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    thread_local! {
        static LAST: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
    }
    if let Some((at, granted)) = LAST.get()
        && at.elapsed() < Duration::from_secs(2)
        && !cfg!(any(test, feature = "test-support"))
    {
        return granted;
    }
    let granted = crate::permissions::Permission::ALL
        .iter()
        .filter(|p| !p.optional())
        .all(|p| !still_needed(*p, crate::permissions::status(*p)));
    LAST.set(Some((Instant::now(), granted)));
    granted
}

/// The setup checklist, in the order it's most use: Settings › Get Set Up and the card under
/// the new-thread composer. `mac`: the permissions item is there.
pub fn checklist(f: &Facts, mac: bool) -> Vec<Item> {
    let item = |step: Step, title: String, detail: String, set_up: bool| {
        let has = |list: &[String]| list.iter().any(|k| k == step.key());
        Item {
            step,
            title,
            detail,
            // Done says "as it is" of what has a default to keep. Without an agent nothing works.
            done: set_up || (step != Step::Agents && has(&f.kept)),
            looked: has(&f.looked),
        }
    };
    let mut items = vec![
        item(
            Step::Agents,
            t!("onboarding-point-agents"),
            match &f.ready_agent {
                Some(name) => t!("setup-agents-ready", name = name),
                None => t!("setup-agents-none"),
            },
            f.ready_agent.is_some(),
        ),
        item(
            Step::Approvals,
            t!("onboarding-step-approvals"),
            t!("setup-approvals"),
            f.approvals,
        ),
        item(
            Step::Phone,
            t!("onboarding-step-phone"),
            t!("setup-phone"),
            f.phone,
        ),
    ];
    if mac {
        items.push(item(
            Step::Permissions,
            t!("setup-mac-permissions"),
            t!("setup-mac-permissions-note"),
            f.permissions,
        ));
    }
    items.extend([
        item(
            Step::Appearance,
            t!("settings-page-appearance"),
            t!("setup-appearance"),
            f.appearance,
        ),
        item(
            Step::LocalModels,
            t!("onboarding-step-local-models"),
            t!("setup-local-models"),
            f.local_models,
        ),
        item(
            Step::Providers,
            t!("settings-keys"),
            t!("setup-api-keys"),
            f.keys,
        ),
    ]);
    items
}

/// The step the card suggests: the first that's neither done nor looked at.
pub fn next_up(items: &[Item]) -> Option<&Item> {
    items.iter().find(|i| !i.done && !i.looked)
}

/// The checklist on this computer.
pub fn checklist_here(ws: &Workspace) -> Vec<Item> {
    checklist(&Facts::of(ws), cfg!(target_os = "macos"))
}

/// A card's surface: the composer card's fill and hairline, flat on the page.
pub(crate) fn surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .rounded(px(crate::fluent::surface(crate::scale::radius::CARD)))
        .bg(look::card_fill(cx))
        .border_1()
        .border_color(look::ring(cx))
}

/// The leading mark of a card: an icon on a soft square.
pub(crate) fn mark(icon: Icon, cx: &App) -> AnyElement {
    div()
        .flex_none()
        .size(px(28.))
        .rounded(px(crate::fluent::control(crate::scale::radius::CONTROL)))
        .flex()
        .items_center()
        .justify_center()
        .bg(look::chip_fill(cx))
        .child(icon.size(px(15.)).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

/// The card over the composer that asks for a feature's permissions, while any is missing.
pub fn ask_card(ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let w = ws.read(cx);
    let feature = w.permission_ask.clone()?;
    let missing = missing(&feature, crate::permissions::status);
    if missing.is_empty() {
        return None;
    }
    let theme = cx.theme().clone();
    let prompted = w.permission_prompted.clone();
    let buttons = missing.iter().map(|(p, status)| {
        let p = *p;
        let label = match (status, p.grant(*status, prompted.contains(&p))) {
            (Status::Replaced, _) => t!("settings-restart-trek"),
            (_, Grant::Prompt) => t!("permission-allow", permission = short_name(p)),
            (_, Grant::Pane) => t!("permission-open-settings", permission = short_name(p)),
        };
        let ws = ws.clone();
        Button::new(SharedString::from(format!("ask-grant-{}", p.key())))
            .small()
            // An agent's work waits on it: ember, as the approval card's Allow is.
            .map(|b| match p == missing[0].0 {
                true => crate::ui::ember_button(b, cx),
                false => b.outline(),
            })
            .label(label)
            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.grant_for_ask(p, cx)))
            .into_any_element()
    });
    let dismiss = ws.clone();
    Some(
        h_flex()
            .w_full()
            .justify_center()
            .px_6()
            .pb(px(8.))
            .child(
                surface(cx)
                    .id("permission-ask")
                    .test_support()
                    .max_w(w.column())
                    .child(
                        h_flex()
                            .items_start()
                            .gap(px(12.))
                            .px(px(12.))
                            .py(px(12.))
                            .child(mark(feature.icon(), cx))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(text::TITLE))
                                            .font_medium()
                                            .child(feature.title()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(text::BODY))
                                            .line_height(relative(1.45))
                                            .text_color(theme.muted_foreground)
                                            .child(feature.why()),
                                    )
                                    .child(
                                        h_flex()
                                            .pt(px(8.))
                                            .gap(px(8.))
                                            .flex_wrap()
                                            .children(buttons),
                                    ),
                            )
                            .child(
                                crate::ui::icon_button(
                                    "ask-dismiss",
                                    IconName::Close,
                                    t!("toast-not-now"),
                                )
                                .on_click(move |_, _, cx| {
                                    dismiss.update(cx, |ws, cx| ws.dismiss_permission_ask(cx))
                                }),
                            ),
                    ),
            )
            .into_any_element(),
    )
}

/// What a button calls a permission.
fn short_name(p: Permission) -> String {
    match p {
        Permission::ScreenRecording => t!("platform-screen-recording"),
        Permission::FullDiskAccess => t!("permission-full-disk"),
        other => other.title(),
    }
}

/// What a free way to start says of itself, in one place.
pub struct FreeStart {
    /// What people know it as.
    pub name: &'static str,
    /// What it takes to start.
    pub needs: fn() -> String,
    /// What to expect of it, and what becomes of what's sent: said before anything is pressed.
    pub limits: fn() -> String,
}

impl FreeStart {
    fn about(&self) -> String {
        format!("{} {}", (self.needs)(), (self.limits)())
    }
}

/// "Start free": OpenCode, whose free models answer without an account. The models Trek picks are
/// ones it has checked, whose providers keep nothing and train on nothing (`opencode_free`);
/// OpenCode's own terms still let it use what an unpaid user sends
/// (<https://opencode.ai/legal/terms-of-service>).
pub const FREE: FreeStart = FreeStart {
    name: "OpenCode",
    needs: || t!("setup-free-needs"),
    limits: || t!("setup-free-limits"),
};

/// OpenRouter's free models, under "Other ways": a free account, signed in to in the browser.
pub const FREE_OPENROUTER: FreeStart = FreeStart {
    name: "OpenRouter",
    needs: || t!("setup-openrouter-needs"),
    limits: || t!("setup-openrouter-limits"),
};

/// OpenRouter's key among Trek's providers.
pub const OPENROUTER: &str = "openrouter";

/// The agent "Start free" sets up.
pub fn free_agent() -> AgentId {
    AgentId::OpenCode
}

/// Trek's own agent on OpenRouter's models.
pub fn openrouter_agent() -> AgentId {
    AgentId::Direct(OPENROUTER.into())
}

/// What `agent` says of itself when it's one of the free ways to start.
fn free_way(agent: &AgentId) -> Option<&'static FreeStart> {
    if *agent == free_agent() {
        Some(&FREE)
    } else if *agent == openrouter_agent() {
        Some(&FREE_OPENROUTER)
    } else {
        None
    }
}

/// What the new-thread screen calls `agent`: the plan people pay for, and the app that uses it.
fn plan_and_app(agent: &AgentId) -> (String, String) {
    let app = agent.display_name();
    let plan = match agent {
        AgentId::ClaudeCode => "Claude".into(),
        AgentId::Codex => "ChatGPT".into(),
        _ => app.clone(),
    };
    (plan, app)
}

/// One way to start, on the new-thread screen when no agent is ready, in plain words: what the
/// person has, not what the software is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// Its cell's id (and the verify driver's handle for it).
    pub id: &'static str,
    /// Its button's id.
    pub go: &'static str,
    pub agent: AgentId,
    pub title: String,
    /// What it needs, a sentence or two.
    pub needs: String,
    /// What's here already, if its words don't say so.
    pub mark: Option<String>,
    /// Its button, when there's something to do.
    pub action: Option<String>,
}

/// The ways to start, as `agents` (what the last look found) and `free_ready` (its provider has a
/// key) have them: free first, then Claude's plan and ChatGPT's. `off`: the agents turned off in
/// Settings, by key.
pub fn choices(agents: &[DetectedAgent], free_ready: bool, off: &[String]) -> Vec<Choice> {
    let found = |agent: &AgentId| {
        agents
            .iter()
            .find(|a| a.agent == *agent)
            .map_or(Availability::NotInstalled, |a| a.availability.clone())
    };
    let plan = |id, go, agent: AgentId| {
        let (plan, app) = plan_and_app(&agent);
        let uses = t!("setup-plan-used", plan = &plan, app = &app);
        let (mark, action, needs) = match found(&agent) {
            Availability::Ready if off.contains(&agent.key()) => (
                Some(t!("setup-turned-off")),
                Some(t!("setup-turn-on", plan = &plan)),
                uses,
            ),
            Availability::Ready => (Some(t!("settings-signed-in")), None, uses),
            Availability::NeedsLogin => (
                None,
                Some(t!("setup-sign-in-to", name = &plan)),
                t!("setup-not-signed-in", app = &app),
            ),
            _ => (
                None,
                Some(t!("setup-plan-set-up", plan = &plan)),
                t!("setup-plan-install", app = &app),
            ),
        };
        Choice {
            id,
            go,
            agent,
            title: t!("setup-have-plan", plan = plan),
            needs,
            mark,
            action,
        }
    };
    vec![
        Choice {
            id: "connect-free",
            go: "connect-free-go",
            agent: free_agent(),
            title: t!("setup-no-plan"),
            needs: FREE.about(),
            mark: free_ready.then(|| t!("settings-ready")),
            action: (!free_ready).then(|| t!("setup-start-free")),
        },
        plan("connect-claude", "connect-claude-go", AgentId::ClaudeCode),
        plan("connect-chatgpt", "connect-chatgpt-go", AgentId::Codex),
    ]
}

/// The panel on the new-thread screen when no agent is ready to answer: the ways to start in
/// plain words (`choices`), then the steps of the one picked (`steps_card`), set up in place,
/// without a terminal. `None` once an agent is ready.
pub fn connect_panel(ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let w = ws.read(cx);
    match &w.connect {
        _ if !w.draft_starts_here() => None,
        Some(connect) => Some(steps_card(ws, connect, cx)),
        None if w.first_look() || !w.needs_an_agent() => None,
        None => Some(choices_card(ws, cx)),
    }
}

/// Room at the panel's sides, and the column a cell's mark or a step's badge stands in.
const PANEL_PAD: f32 = 20.;
const LEAD: f32 = 24.;
const LEAD_GAP: f32 = 12.;
/// The narrowest a plan's cell gets, in ems of the UI's text: two that don't fit side by side
/// stand one above the other.
const CELL_LEAST: f32 = 17.;
/// The narrowest a row's words get beside their button, which goes under them past it.
const WORDS_LEAST: f32 = 13.;

/// The panel's card: a title over a sentence, then `parts`, a hairline over each. In a window too
/// short for all of it, it scrolls inside its own edges, fading at the lower one while there's more
/// below, and the message box under it stays.
fn panel_card(
    title: String,
    about: String,
    parts: impl IntoIterator<Item = AnyElement>,
    scroll: &ScrollHandle,
    cx: &App,
) -> AnyElement {
    let line = look::hairline(cx);
    let round = px(crate::fluent::surface(crate::scale::radius::CARD));
    surface(cx)
        .id("connect-agent")
        .test_support()
        .relative()
        .min_h_0()
        .overflow_hidden()
        .child(
            v_flex()
                .id("connect-scroll")
                .test_support()
                .w_full()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(
                    v_flex()
                        .relative()
                        .flex_none()
                        .child(
                            v_flex()
                                .flex_none()
                                .px(px(PANEL_PAD))
                                .py(px(16.))
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(to_rems(text::DISPLAY_S))
                                        .line_height(relative(1.3))
                                        .font_semibold()
                                        .child(title),
                                )
                                .child(said(about, cx)),
                        )
                        .children(parts.into_iter().map(|part| {
                            div()
                                .flex_none()
                                .border_t_1()
                                .border_color(line)
                                .child(part)
                        }))
                        // Last, so it's drawn over the rest.
                        .child(crate::privacy::more_below(look::card_fill(cx), round)),
                ),
        )
        .vertical_scrollbar(scroll)
        .into_any_element()
}

/// A muted sentence on the panel.
fn said(words: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(to_rems(text::BODY))
        .line_height(relative(1.45))
        .text_color(cx.theme().muted_foreground)
        .child(words.into())
}

/// A row's or a step's title.
fn titled(words: impl Into<SharedString>) -> Div {
    div()
        .text_size(to_rems(text::TITLE))
        .line_height(relative(1.4))
        .font_medium()
        .child(words.into())
}

/// The ways to start (`choices`): free across the whole width, the two plans side by side (one
/// above the other without the room), and the other ways one click further.
fn choices_card(ws: &Entity<Workspace>, cx: &App) -> AnyElement {
    // Counted once a run, with a yes to usage totals: how many first sessions get this far. A
    // first session draws it behind the card asking, so it's counted once it can be.
    static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SHOWN.load(std::sync::atomic::Ordering::Relaxed)
        && crate::privacy::count_setup_step("shown")
    {
        SHOWN.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let w = ws.read(cx);
    let theme = cx.theme().clone();
    let free_ready = w.ready_agents_found().contains(&free_agent());
    let agents = w.agents_to_start_with();
    let mut free = None;
    let mut plans = vec![];
    for c in choices(&agents, free_ready, &w.settings.disabled_agents) {
        let is_free = c.agent == free_agent();
        let lead = div()
            .flex_none()
            .w(px(LEAD))
            .flex()
            .justify_center()
            .child(if is_free {
                Icon::new(crate::assets::Lucide::Gift)
                    .size(px(20.))
                    .text_color(theme.foreground)
                    .into_any_element()
            } else {
                crate::ui::agent_logo(&c.agent, px(22.), cx)
            });
        let words = v_flex()
            .gap(px(2.))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x(px(8.))
                    .items_baseline()
                    .child(titled(c.title))
                    .children(c.mark.map(|mark| {
                        div()
                            .text_size(to_rems(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(mark)
                    })),
            )
            .child(said(c.needs, cx));
        let button = c.action.map(|label| {
            let (ws, agent) = (ws.clone(), c.agent.clone());
            Button::new(c.go)
                .small()
                // One main button: the way that needs nothing.
                .map(|b| if is_free { b.primary() } else { b.outline() })
                .label(label)
                .on_click(move |_, _, cx| {
                    ws.update(cx, |ws, cx| ws.connect_agent(agent.clone(), cx))
                })
        });
        let cell = h_flex()
            .id(c.id)
            .test_support()
            .items_start()
            .gap(px(LEAD_GAP))
            .px(px(PANEL_PAD))
            .py(px(16.))
            .child(lead);
        if is_free {
            free = Some(cell.child(beside(words, button)).into_any_element());
        } else {
            plans.push(
                cell.flex_1()
                    .min_w(rems(CELL_LEAST))
                    .border_t_1()
                    .border_l_1()
                    .border_color(look::hairline(cx))
                    .child(
                        // The buttons stand in one line, however the words over them wrap.
                        words
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .children(button.map(|b| h_flex().mt_auto().pt(px(8.)).child(b))),
                    ),
            );
        }
    }
    // Each plan has a rule over it and one at its left; the first ones lie under the card's own
    // edges, so what's left is the rule between the two, whichever way they stand.
    let plans = div()
        .overflow_hidden()
        .child(
            h_flex()
                .items_stretch()
                .flex_wrap()
                .mt(px(-1.)) // scale: ok, the first rules lie under the edge
                .ml(px(-1.)) // scale: ok, the first rules lie under the edge
                .children(plans),
        )
        .into_any_element();
    panel_card(
        t!("setup-how"),
        t!("setup-how-note"),
        free.into_iter()
            .chain([plans, footer(ws, true, None, None, cx)]),
        &w.connect_scroll,
        cx,
    )
}

/// `words` with `button` at their right, or under them where that would squeeze them.
fn beside(words: Div, button: Option<impl IntoElement>) -> Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .flex_wrap()
        .gap_x(px(16.))
        .gap_y(px(8.))
        .child(words.flex_1().min_w(rems(WORDS_LEAST)))
        .children(button)
}

/// The panel's last row: "Other ways" with what it opens (`others`), `more` beside it, and
/// `way_out` at the right.
fn footer(
    ws: &Entity<Workspace>,
    others: bool,
    more: Option<AnyElement>,
    way_out: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let open = others && ws.read(cx).connect_others;
    let link = |id: &'static str, label: String, place: SettingsPlace| {
        let ws = ws.clone();
        Button::new(id)
            .ghost()
            .small()
            .label(label)
            .on_click(move |_, _, cx| {
                crate::privacy::count_setup_step(match id {
                    "connect-keys" => "link:keys",
                    "connect-local" => "link:local",
                    _ => "link:agent",
                });
                ws.update(cx, |ws, cx| {
                    // Another way was taken: this one isn't waiting when they come back.
                    ws.cancel_connect(cx);
                    ws.open_settings(place, cx)
                })
            })
    };
    let toggle = {
        let ws = ws.clone();
        Button::new("connect-others")
            .ghost()
            .small()
            .child(
                h_flex()
                    .gap(px(4.))
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("setup-other-ways"))
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall(),
                    ),
            )
            .on_click(move |_, _, cx| {
                ws.update(cx, |ws, cx| {
                    ws.connect_others = !ws.connect_others;
                    if ws.connect_others {
                        crate::privacy::count_setup_step("other-ways");
                    }
                    cx.notify();
                })
            })
    };
    h_flex()
        .flex_wrap()
        // The buttons' own padding makes up the rest: their words start where the title does.
        .px(px(PANEL_PAD - 8.))
        .py(px(8.))
        .gap(px(2.))
        .when(others, |el| el.child(toggle))
        .when(open, |el| {
            el.child(link(
                "connect-keys",
                t!("setup-way-key"),
                SettingsSection::ApiKeys.into(),
            ))
            .child({
                let ws = ws.clone();
                Button::new("connect-openrouter")
                    .ghost()
                    .small()
                    .label(t!("setup-way-openrouter"))
                    .on_click(move |_, _, cx| {
                        ws.update(cx, |ws, cx| {
                            ws.cancel_connect(cx);
                            ws.start_openrouter(cx)
                        })
                    })
            })
            .child(link(
                "connect-local",
                t!("setup-way-local"),
                SettingsSection::LocalModels.into(),
            ))
            .child(link(
                "connect-other",
                t!("setup-way-agent"),
                SettingsPage::Agents.into(),
            ))
        })
        .children(more)
        .children(way_out.map(|b| h_flex().flex_1().justify_end().child(b)))
        .into_any_element()
}

/// Where a step of the setup stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Done,
    /// Waiting for the user to press its button.
    Now,
    /// Trek, or the browser, is at it.
    Busy,
    Failed,
    Later,
}

impl StepState {
    /// Its name in the step's id (`start-step-2-busy`).
    fn key(self) -> &'static str {
        match self {
            StepState::Done => "done",
            StepState::Now => "now",
            StepState::Busy => "busy",
            StepState::Failed => "failed",
            StepState::Later => "later",
        }
    }
}

/// The steps from a choice to a first message, as `c` stands: what each says, and where it is.
/// An agent is installed, signed in to and written to. The free start chooses a model where the
/// others sign in, and OpenRouter has nothing to install.
pub fn start_steps(c: &Connect) -> Vec<(StepState, String)> {
    let (plan, app) = plan_and_app(&c.agent);
    let second = match &c.stage {
        Stage::ToSignIn | Stage::Choose(_) => StepState::Now,
        Stage::SigningIn | Stage::Choosing => StepState::Busy,
        Stage::Failed(_) if c.installed => StepState::Failed,
        _ => StepState::Later,
    };
    let mut steps = vec![];
    if c.agent != openrouter_agent() {
        steps.push(match &c.stage {
            _ if c.installed => (StepState::Done, t!("setup-installed", app = app)),
            Stage::Failed(_) => (StepState::Failed, t!("setup-install", app = app)),
            _ => (StepState::Busy, t!("setup-installing", name = app)),
        });
    }
    let site = free_way(&c.agent).map_or(plan, |way| way.name.to_string());
    let title = match (c.agent == free_agent(), second) {
        (true, StepState::Busy) => t!("setup-choosing-model"),
        (true, _) => t!("setup-choose-model"),
        (_, StepState::Busy) => t!("setup-signing-in", name = site),
        _ => t!("setup-sign-in-to", name = site),
    };
    steps.push((second, title));
    steps.push((StepState::Later, t!("setup-first-message")));
    steps
}

/// How setting one agent up is going, a numbered step at a time, with what to press in the step
/// that waits on the user.
fn steps_card(ws: &Entity<Workspace>, c: &Connect, cx: &App) -> AnyElement {
    let free = free_way(&c.agent);
    let (plan, app) = plan_and_app(&c.agent);
    let (title, about) = if let Some(way) = free {
        let title = match c.agent == free_agent() {
            true => t!("setup-start-free"),
            false => t!("setup-start-with", name = way.name),
        };
        (title, way.about())
    } else {
        let about = match c.installed {
            true => t!("setup-plan-sign-in", plan = &plan),
            false => t!("setup-plan-install", app = app),
        };
        (t!("setup-plan-set-up", plan = &plan), about)
    };
    let steps = start_steps(c);
    let last = steps.len();
    let steps = steps.into_iter().enumerate().map(|(i, (state, title))| {
        let (detail, press) = match state {
            StepState::Done | StepState::Later => (None, None),
            _ => step_body(ws, c, state, &plan, cx),
        };
        step_row(i + 1, state, title, detail, press, i + 1 == last, cx)
    });
    let failed = matches!(c.stage, Stage::Failed(_));
    let waits = failed || matches!(c.stage, Stage::ToSignIn | Stage::Choose(_));
    // What failed can be typed by hand: an install or a CLI's sign-in, not what Trek does itself.
    let by_hand = free.is_none() || !c.installed;
    let terminal = (failed && by_hand).then(|| {
        let (ws, agent) = (ws.clone(), c.agent.clone());
        Button::new("connect-terminal")
            .ghost()
            .small()
            .text_color(cx.theme().muted_foreground)
            .label(t!("setup-use-terminal"))
            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.connect_in_terminal(&agent, cx)))
            .into_any_element()
    });
    let out = Button::new("connect-cancel")
        .ghost()
        .small()
        .label(match waits {
            true => t!("browser-nav-back"),
            false => t!("connections-cancel"),
        })
        .on_click({
            let ws = ws.clone();
            move |_, _, cx| ws.update(cx, |ws, cx| ws.cancel_connect(cx))
        })
        .into_any_element();
    panel_card(
        title,
        about,
        [
            v_flex()
                .px(px(PANEL_PAD))
                .py(px(16.))
                .children(steps)
                .into_any_element(),
            // While something runs the one way out is Cancel.
            footer(ws, waits, terminal, Some(out), cx),
        ],
        &ws.read(cx).connect_scroll,
        cx,
    )
}

/// What the step under way says under its title, and its buttons.
fn step_body(
    ws: &Entity<Workspace>,
    c: &Connect,
    state: StepState,
    plan: &str,
    cx: &App,
) -> (Option<AnyElement>, Option<AnyElement>) {
    let free = free_way(&c.agent).is_some();
    match (&c.stage, state) {
        (Stage::Choosing, _) => (
            (!c.line.is_empty()).then(|| said(c.line.shown().into_owned(), cx).into_any_element()),
            None,
        ),
        (Stage::Choose(models), _) => (Some(choose_body(ws, models, cx)), None),
        (Stage::Installing, _) => (
            (!c.line.is_empty()).then(|| {
                said(c.line.shown().into_owned(), cx)
                    .truncate()
                    .into_any_element()
            }),
            None,
        ),
        (Stage::ToSignIn, _) => {
            let ws = ws.clone();
            (
                Some(said(t!("setup-opens-browser", plan = plan), cx).into_any_element()),
                Some(
                    Button::new("connect-sign-in")
                        .small()
                        .primary()
                        .label(t!("setup-sign-in-to", name = plan))
                        .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.connect_sign_in(cx)))
                        .into_any_element(),
                ),
            )
        }
        (Stage::SigningIn, _) => (
            Some(
                said(
                    // The free start says how it's going in Trek's words; a CLI's own lines (its
                    // prompt for a pasted code) mean nothing here.
                    match (free, c.line.is_empty()) {
                        (true, false) => c.line.shown().into_owned(),
                        (true, true) => t!("setup-signing-in-free"),
                        _ => t!("setup-signing-in-plan", plan = plan),
                    },
                    cx,
                )
                .into_any_element(),
            ),
            c.url.clone().map(|url| {
                Button::new("connect-open-page")
                    .small()
                    .outline()
                    .label(t!("setup-open-sign-in"))
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .into_any_element()
            }),
        ),
        (Stage::Failed(why), _) => (Some(failed_body(ws, c, why, plan, cx)), None),
    }
}

/// The free models there are when none is one Trek picks for people: each a button, with what
/// becomes of what's sent to it.
fn choose_body(ws: &Entity<Workspace>, models: &[FreeModel], cx: &App) -> AnyElement {
    v_flex()
        .gap(px(6.))
        .child(said(t!("setup-choose-note"), cx))
        .children(models.iter().enumerate().map(|(i, m)| {
            let (ws, id) = (ws.clone(), m.id.clone());
            h_flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(8.))
                .gap_y(px(2.))
                .child(
                    Button::new(("connect-free-model", i))
                        .outline()
                        .small()
                        .label(m.name.clone())
                        .on_click(move |_, _, cx| {
                            ws.update(cx, |ws, cx| ws.choose_free_model(&id, cx))
                        }),
                )
                .child(said(capitalized(&m.data.words().shown()), cx))
        }))
        .into_any_element()
}

/// `words` as a sentence's start.
fn capitalized(words: &str) -> String {
    let mut letters = words.chars();
    letters
        .next()
        .map(|c| c.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// A step that failed: what that means, why, and the ways on.
fn failed_body(
    ws: &Entity<Workspace>,
    c: &Connect,
    why: &Said,
    plan: &str,
    cx: &App,
) -> AnyElement {
    let free = free_way(&c.agent).is_some();
    let means = if free {
        t!("setup-free-failed")
    } else if c.installed {
        t!("setup-sign-in-failed", plan = plan)
    } else {
        t!("setup-install-failed", plan = plan)
    };
    let again = {
        let (ws, agent) = (ws.clone(), c.agent.clone());
        Button::new("connect-retry")
            .small()
            .primary()
            .label(t!("connections-try-again"))
            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.connect_agent(agent.clone(), cx)))
    };
    let (instead, way) = if c.agent == free_agent() {
        let ws = ws.clone();
        let button = Button::new("connect-openrouter-instead")
            .small()
            .outline()
            .label(t!("setup-use-openrouter"))
            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.start_openrouter(cx)));
        (button, Some(&FREE_OPENROUTER))
    } else if free {
        // A key pasted in Settings is the other way to the provider.
        let ws = ws.clone();
        let button = Button::new("connect-key-instead")
            .small()
            .outline()
            .label(t!("setup-use-key"))
            .on_click(move |_, _, cx| {
                crate::privacy::count_setup_step("link:keys");
                ws.update(cx, |ws, cx| {
                    ws.cancel_connect(cx);
                    ws.open_settings(SettingsSection::ApiKeys, cx)
                })
            });
        (button, None)
    } else {
        let ws = ws.clone();
        let button = Button::new("connect-free-instead")
            .small()
            .outline()
            .label(t!("setup-free-instead"))
            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.start_free(cx)));
        (button, Some(&FREE))
    };
    v_flex()
        .gap(px(2.))
        .child(said(means, cx).text_color(cx.theme().foreground))
        .child(said(why.shown().into_owned(), cx))
        .child(
            h_flex()
                .flex_wrap()
                .items_center()
                .pt(px(8.))
                .gap(px(8.))
                .child(again)
                .child(instead)
                .children(way.map(|way| said((way.needs)(), cx))),
        )
        .into_any_element()
}

/// One numbered step: its badge, on a line down to the next step's, its title, and for the one
/// under way what it says and its button.
fn step_row(
    n: usize,
    state: StepState,
    title: String,
    detail: Option<AnyElement>,
    press: Option<AnyElement>,
    last: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let badge = div()
        .id(SharedString::from(format!(
            "start-step-{n}-{}",
            state.key()
        )))
        .test_support()
        .flex_none()
        .size(rems(20. / crate::scale::REM))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .text_size(to_rems(text::META))
        .map(|el| match state {
            StepState::Done => el.bg(crate::palette::emerald(cx)).child(
                Icon::new(IconName::Check)
                    .size(px(12.))
                    .text_color(theme.background),
            ),
            StepState::Now => el
                .bg(theme.foreground)
                .text_color(theme.background)
                .font_medium()
                .child(n.to_string()),
            StepState::Busy => el.child(Spinner::new().small().color(crate::palette::working(cx))),
            StepState::Failed => el.child(
                Icon::new(IconName::TriangleAlert)
                    .size(px(18.))
                    .text_color(crate::palette::caution(cx)),
            ),
            StepState::Later => el
                .border_1()
                .border_color(theme.foreground.opacity(0.22))
                .text_color(theme.muted_foreground)
                .child(n.to_string()),
        });
    let quiet = matches!(state, StepState::Done | StepState::Later);
    h_flex()
        .w_full()
        .items_stretch()
        .gap(px(LEAD_GAP))
        .child(
            v_flex()
                .flex_none()
                .min_w(px(LEAD))
                .items_center()
                .child(badge)
                .when(!last, |el| {
                    el.child(
                        div()
                            .flex_1()
                            .min_h(px(14.))
                            .w(px(1.))
                            .my(px(4.))
                            .bg(theme.foreground.opacity(0.12)),
                    )
                }),
        )
        .child(
            beside(
                v_flex()
                    .gap(px(2.))
                    .child(titled(title).when(quiet, |el| el.text_color(theme.muted_foreground)))
                    .children(detail),
                press,
            )
            .when(!last, |el| el.pb(px(16.))),
        )
        .into_any_element()
}

/// Why a turn on OpenCode didn't run, for what `free_help` offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeHelp {
    /// Its free model didn't answer.
    Stopped,
    /// The limit its free models share is reached.
    Limited,
    /// Nobody named a model, and there's none to start on (`opencode_free::start_on`).
    NoModel,
}

/// Under a failed turn on one of OpenCode's free models (`on_free_model`), or on none
/// (`on_no_model`), its error said above: what's up, the free models to retry on, and the other
/// ways to start; those first when the free models' limit is reached, which they share.
/// `retry` is given the model picked.
pub fn free_help(
    ws: &Entity<Workspace>,
    ix: usize,
    current: Option<&str>,
    why: FreeHelp,
    retry: impl Fn(String, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let limited = why == FreeHelp::Limited;
    let (current, asks) = (current.map(str::to_string), ws.clone());
    let another = Button::new(("free-another", ix))
        .small()
        .map(|b| if limited { b.outline() } else { b.primary() })
        .label(match why {
            FreeHelp::NoModel => t!("setup-choose-model"),
            _ => t!("free-try-another"),
        })
        .dropdown_menu(move |mut menu, _, cx| {
            // Read as it opens: the list may have come since the row was drawn.
            let listed = asks.read(cx).free_models.clone();
            let others: Vec<_> = match &listed {
                FreeList::Listed(free) => (free.iter())
                    .filter(|m| Some(&m.id) != current.as_ref())
                    .collect(),
                FreeList::Unknown | FreeList::Asking => {
                    asks.update(cx, |ws, cx| ws.list_free_models(cx));
                    return menu.label(t!("free-asking"));
                }
            };
            if others.is_empty() {
                return menu.label(match why {
                    FreeHelp::NoModel => t!("free-none"),
                    _ => t!("free-no-other"),
                });
            }
            menu = menu.max_h(px(320.)).scrollable(true);
            for m in others {
                let (retry, id) = (retry.clone(), m.id.clone());
                let label = format!("{} · {}", m.name, m.data.words().shown());
                menu = menu.item(
                    PopupMenuItem::new(label).on_click(move |_, _, cx| retry(id.clone(), cx)),
                );
            }
            menu
        });
    let ways = {
        let ws = ws.clone();
        Button::new(("free-other-ways", ix))
            .small()
            .map(|b| if limited { b.primary() } else { b.outline() })
            .label(t!("free-other-ways"))
            .on_click(move |_, _, cx| {
                ws.update(cx, |ws, cx| ws.open_settings(SettingsPage::Agents, cx))
            })
    };
    let (another, ways) = (another.into_any_element(), ways.into_any_element());
    let buttons = match limited {
        true => [ways, another],
        false => [another, ways],
    };
    v_flex()
        .id(("free-help", ix))
        .test_support()
        .gap(px(6.))
        .py(px(4.))
        .child(said(
            match why {
                FreeHelp::Limited => t!("free-limited"),
                FreeHelp::Stopped => t!("free-stopped"),
                FreeHelp::NoModel => t!("free-no-model"),
            },
            cx,
        ))
        .child(h_flex().flex_wrap().gap(px(8.)).children(buttons))
        .into_any_element()
}

/// The small card under the new-thread composer while setup has a step to suggest (`next_up`):
/// its name and what it gives, how far setup has got (which opens the whole list), and a way to
/// put the card and that list away for good. Every step looked at, and the card has said what it
/// had to: the list is still in Settings.
pub fn setup_card(ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let w = ws.read(cx);
    if !w.setup_left() || w.connect.is_some() || w.needs_an_agent() {
        return None;
    }
    let items = checklist_here(w);
    let next = next_up(&items)?;
    let step = next.step;
    let done = items.iter().filter(|i| i.done).count();
    let muted = cx.theme().muted_foreground;
    let (list, open, dismiss) = (ws.clone(), ws.clone(), ws.clone());
    Some(
        // The composer card's own surface: background art can be behind it, in any colour.
        surface(cx)
            .id("setup-card")
            .test_support()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(6.))
            .py(px(6.))
            .child(
                Icon::new(crate::icons::Mark::Setup)
                    .size(px(15.))
                    .text_color(muted),
            )
            .child(
                // What the step gives shortens; with room for only a word of it, it wraps out of
                // sight, and the name has the line.
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h(px(20.))
                    .line_height(px(20.))
                    .flex_wrap()
                    .items_start()
                    .overflow_hidden()
                    .gap_x(px(8.))
                    .text_size(px(text::BODY))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_medium()
                            .child(t!("setup-card-next", step = &next.title)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(96.))
                            .truncate()
                            .text_color(muted)
                            .child(next.gives()),
                    ),
            )
            .child(
                Button::new("setup-card-list")
                    .ghost()
                    .xsmall()
                    .text_color(muted)
                    .label(t!(
                        "settings-setup-progress",
                        done = done,
                        total = items.len()
                    ))
                    .tooltip(t!("setup-card-list"))
                    .on_click(move |_, _, cx| {
                        list.update(cx, |ws, cx| {
                            ws.navigate(Route::Settings(SettingsPage::GetSetUp), cx)
                        })
                    }),
            )
            .child(
                Button::new("setup-card-open")
                    .ghost()
                    .xsmall()
                    .label(t!("connections-set-up"))
                    .on_click(move |_, _, cx| {
                        open.update(cx, |ws, cx| ws.open_setup_step(step, cx))
                    }),
            )
            .child(
                crate::ui::icon_button(
                    "setup-card-dismiss",
                    IconName::Close,
                    t!("settings-setup-finish"),
                )
                .xsmall()
                .on_click(move |_, _, cx| dismiss.update(cx, |ws, cx| ws.hide_setup(cx))),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Choice, Connect, FREE, Facts, Feature, Item, Stage, StepState, best_agent, checklist,
        choices, first_url, free_agent, missing, next_up, openrouter_agent, protected_refusal,
        start_steps, still_needed,
    };
    use crate::onboarding::Step;
    use crate::permissions::{Permission, Status};
    use std::path::Path;
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};

    #[test]
    fn each_feature_asks_only_for_what_it_needs_and_says_why_in_a_line() {
        for f in [
            Feature::ComputerUse,
            Feature::Dictation,
            Feature::Banners,
            Feature::ProtectedFolder("~/Documents".into()),
        ] {
            assert!(!f.needs().is_empty());
            assert!(!f.why().contains('\n') && f.why().len() < 120, "{f:?}");
            assert_eq!(Feature::from_key(f.key()).map(|g| g.key()), Some(f.key()));
        }
        assert_eq!(
            Feature::ComputerUse.needs(),
            [Permission::Accessibility, Permission::ScreenRecording]
        );
        assert_eq!(
            Feature::Dictation.needs(),
            [Permission::Microphone, Permission::SpeechRecognition]
        );
        assert_eq!(Feature::Banners.needs(), [Permission::Notifications]);
        // Granted ones aren't asked for again; one that can't be asked in this build isn't either.
        let half = |p| match p {
            Permission::Accessibility => Status::Granted,
            _ => Status::NotYet,
        };
        assert_eq!(
            missing(&Feature::ComputerUse, half),
            [(Permission::ScreenRecording, Status::NotYet)]
        );
        assert!(missing(&Feature::Dictation, |_| Status::NeedsApp).is_empty());
        assert!(missing(&Feature::Dictation, |_| Status::Granted).is_empty());
        // Full Disk Access can't be read on every Mac: a refusal says it's missing.
        assert!(still_needed(Permission::FullDiskAccess, Status::Unknown));
        assert!(!still_needed(Permission::Notifications, Status::Unknown));
        assert!(still_needed(Permission::Microphone, Status::Denied));
    }

    #[test]
    fn a_refused_protected_folder_is_named() {
        let home = Path::new("/Users/ada");
        let ls = "ls: /Users/ada/Documents/taxes: Operation not permitted";
        assert_eq!(protected_refusal(ls, home).as_deref(), Some("~/Documents"));
        assert_eq!(
            protected_refusal("cat: ~/Desktop/a.txt: Operation not permitted", home).as_deref(),
            Some("~/Desktop")
        );
        let icloud = "open '/Users/ada/Library/Mobile Documents/com~apple~CloudDocs/x': Operation not permitted";
        assert_eq!(
            protected_refusal(icloud, home).as_deref(),
            Some("iCloud Drive")
        );
        // Not a refusal, another folder, or a folder that only starts the same.
        assert_eq!(
            protected_refusal("/Users/ada/Documents: No such file", home),
            None
        );
        assert_eq!(
            protected_refusal("/Users/ada/code: Operation not permitted", home),
            None
        );
        assert_eq!(
            protected_refusal("/Users/ada/Documents-old/x: Operation not permitted", home),
            None
        );
    }

    #[test]
    fn the_best_signed_in_agent_comes_first() {
        let mock = AgentId::Direct(trek_core::catalog::MOCK_PROVIDER.into());
        let ollama = AgentId::Direct("ollama".into());
        let openrouter = AgentId::Direct("openrouter".into());
        let cursor = AgentId::Acp("cursor".into());
        assert_eq!(
            best_agent(&[mock.clone(), ollama.clone(), openrouter.clone()]),
            Some(openrouter.clone())
        );
        assert_eq!(best_agent(&[ollama.clone(), mock.clone()]), Some(ollama));
        assert_eq!(
            best_agent(&[cursor.clone(), openrouter, AgentId::Codex]),
            Some(AgentId::Codex)
        );
        assert_eq!(
            best_agent(&[AgentId::Codex, AgentId::ClaudeCode]),
            Some(AgentId::ClaudeCode)
        );
        assert_eq!(best_agent(&[mock.clone()]), Some(mock));
        assert_eq!(best_agent(&[]), None);
    }

    /// With no agent ready, the ways to start are what the person has, in plain words: no paid
    /// plan, a Claude plan, or a ChatGPT plan. Each says what it needs and what's here.
    #[test]
    fn the_ways_to_start_say_what_they_need_and_what_is_here() {
        let found = |agent, availability| DetectedAgent {
            name: String::new(),
            agent,
            path: None,
            version: None,
            availability,
            models: vec![],
            install_hint: None,
        };
        let fresh = choices(&[], false, &[]);
        let titles: Vec<&str> = fresh.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "I don't have a paid plan",
                "I pay for Claude",
                "I pay for ChatGPT"
            ],
            "the way that needs nothing first"
        );
        assert_eq!(
            fresh.iter().map(|c| c.agent.clone()).collect::<Vec<_>>(),
            [free_agent(), AgentId::ClaudeCode, AgentId::Codex]
        );
        // What becomes of what's sent is said before the button is pressed.
        assert!(fresh[0].needs.contains("OpenCode may use what you send"));
        for c in &fresh {
            assert_eq!(c.mark, None, "{c:?}");
            // Short, with none of the words people don't know yet.
            assert!(!c.needs.contains('\n') && c.needs.len() < 140, "{c:?}");
            for jargon in ["API key", "CLI", "ACP", "local model"] {
                assert!(
                    !c.needs.contains(jargon) && !c.title.contains(jargon),
                    "{c:?}"
                );
            }
        }
        let action = |c: &Choice| c.action.clone();
        let mark = |c: &Choice| c.mark.clone();
        assert_eq!(action(&fresh[0]).as_deref(), Some("Start free"));
        assert!(fresh[0].needs.starts_with(&(FREE.needs)()));
        assert_eq!(action(&fresh[1]).as_deref(), Some("Set up Claude"));
        assert_eq!(
            fresh[1].needs,
            "Trek installs Claude Code, then you sign in."
        );
        assert_eq!(action(&fresh[2]).as_deref(), Some("Set up ChatGPT"));
        // Claude Code installed but signed out, Codex signed in, a free key kept.
        let here = choices(
            &[
                found(AgentId::ClaudeCode, Availability::NeedsLogin),
                found(AgentId::Codex, Availability::Ready),
            ],
            true,
            &[],
        );
        assert_eq!(mark(&here[0]).as_deref(), Some("Ready"));
        assert_eq!(action(&here[0]), None);
        assert_eq!(here[1].needs, "Claude Code is installed, not signed in.");
        assert_eq!(action(&here[1]).as_deref(), Some("Sign in to Claude"));
        assert_eq!(mark(&here[2]).as_deref(), Some("Signed in"));
        assert_eq!(action(&here[2]), None);
        // Signed in but turned off in Settings: there's something to press.
        let off = choices(
            &[found(AgentId::Codex, Availability::Ready)],
            false,
            &[AgentId::Codex.key()],
        );
        assert_eq!(mark(&off[2]).as_deref(), Some("Turned off"));
        assert_eq!(action(&off[2]).as_deref(), Some("Turn on ChatGPT"));
        assert_eq!(
            first_url("Opening browser… If it didn't open, visit: https://claude.ai/oauth/authorize?code=true&x=1 ").as_deref(),
            Some("https://claude.ai/oauth/authorize?code=true&x=1")
        );
        assert_eq!(first_url("no address here"), None);
    }

    /// The way through, a numbered step at a time: which step is under way, done or failed, in
    /// every state a setup can be in.
    #[test]
    fn the_steps_say_where_a_setup_stands() {
        use StepState::*;
        let at = |agent: AgentId, stage, installed| {
            start_steps(&Connect {
                agent,
                stage,
                installed,
                line: Default::default(),
                url: None,
            })
        };
        let states = |steps: &[(StepState, String)]| steps.iter().map(|s| s.0).collect::<Vec<_>>();
        let failed = || Stage::Failed("it exited with code 1".into());
        let claude = || AgentId::ClaudeCode;
        let installing = at(claude(), Stage::Installing, false);
        assert_eq!(states(&installing), [Busy, Later, Later]);
        assert_eq!(installing[1].1, "Sign in to Claude");
        assert_eq!(installing[2].1, "Send your first message");
        assert_eq!(
            states(&at(claude(), failed(), false)),
            [Failed, Later, Later]
        );
        let to_sign_in = at(claude(), Stage::ToSignIn, true);
        assert_eq!(states(&to_sign_in), [Done, Now, Later]);
        assert_eq!(to_sign_in[0].1, "Claude Code is installed");
        assert_eq!(
            states(&at(claude(), Stage::SigningIn, true)),
            [Done, Busy, Later]
        );
        assert_eq!(states(&at(claude(), failed(), true)), [Done, Failed, Later]);
        // The free start chooses a model where the others sign in.
        let free = at(free_agent(), Stage::Installing, false);
        assert_eq!(states(&free), [Busy, Later, Later]);
        assert_eq!(free[1].1, "Choose a free model");
        let choosing = at(free_agent(), Stage::Choosing, true);
        assert_eq!(states(&choosing), [Done, Busy, Later]);
        assert_eq!(choosing[0].1, "OpenCode is installed");
        let choose = at(free_agent(), Stage::Choose(vec![]), true);
        assert_eq!(states(&choose), [Done, Now, Later]);
        assert_eq!(
            states(&at(free_agent(), failed(), true)),
            [Done, Failed, Later]
        );
        // OpenRouter has nothing to install.
        let router = at(openrouter_agent(), Stage::SigningIn, true);
        assert_eq!(states(&router), [Busy, Later]);
        assert_eq!(
            router[0].1,
            "Finish signing in to OpenRouter in your browser"
        );
        assert_eq!(
            states(&at(openrouter_agent(), failed(), true)),
            [Failed, Later]
        );
    }

    #[test]
    fn the_checklist_ticks_off_what_is_set_up_or_settled_not_what_was_opened() {
        let steps = |items: &[Item]| items.iter().map(|i| i.step).collect::<Vec<_>>();
        let done = |f: &Facts| {
            let items = checklist(f, true).into_iter().filter(|i| i.done);
            steps(&items.collect::<Vec<_>>())
        };
        let all = steps(&checklist(&Facts::default(), true));
        assert_eq!(
            all,
            [
                Step::Agents,
                Step::Approvals,
                Step::Phone,
                Step::Permissions,
                Step::Appearance,
                Step::LocalModels,
                Step::Providers,
            ]
        );
        assert!(
            !steps(&checklist(&Facts::default(), false)).contains(&Step::Permissions),
            "only a Mac asks for permissions"
        );
        assert!(done(&Facts::default()).is_empty());
        let keys = || all.iter().map(|s| s.key().to_string()).collect::<Vec<_>>();

        // Every step opened and left: none of them counts.
        let looked = Facts {
            looked: keys(),
            ..Default::default()
        };
        assert!(done(&looked).is_empty());
        // Every step settled as it is: all of them, but for an agent there isn't.
        let kept = Facts {
            kept: keys(),
            ..Default::default()
        };
        assert_eq!(done(&kept), all[1..]);
        let with_agent = Facts {
            ready_agent: Some("Claude Code".into()),
            ..kept
        };
        assert_eq!(done(&with_agent), all, "the count reaches the end");

        // What's set up counts by itself, each its own step.
        let set_up = Facts {
            ready_agent: Some("Claude Code".into()),
            keys: true,
            local_models: true,
            phone: true,
            permissions: true,
            appearance: true,
            approvals: true,
            ..Default::default()
        };
        assert_eq!(done(&set_up), all);
        let some = Facts {
            ready_agent: Some("Claude Code".into()),
            keys: true,
            kept: vec!["appearance".into()],
            ..Default::default()
        };
        assert_eq!(
            done(&some),
            [Step::Agents, Step::Appearance, Step::Providers]
        );
        let agents = &checklist(&some, true)[0];
        assert!(agents.detail.starts_with("Claude Code is ready"));
    }

    #[test]
    fn the_card_suggests_the_next_step_once() {
        let next = |f: &Facts| next_up(&checklist(f, true)).map(|i| i.step);
        let mut f = Facts {
            ready_agent: Some("Claude Code".into()),
            ..Default::default()
        };
        assert_eq!(next(&f), Some(Step::Approvals));
        // Opened and left: not counted, and not asked about again.
        f.looked = vec!["approvals".into()];
        assert_eq!(next(&f), Some(Step::Phone));
        f.phone = true;
        f.kept = vec!["permissions".into()];
        assert_eq!(next(&f), Some(Step::Appearance));
        f.looked
            .extend(["appearance", "local-models", "providers"].map(String::from));
        assert_eq!(next(&f), None, "nothing it hasn't said");
        // What a step gives is part of a line, not a sentence.
        for i in checklist(&f, true) {
            assert!(!i.gives().is_empty() && !i.gives().ends_with('.'), "{i:?}");
        }
    }
}
