//! Settings. A nav column replaces the thread sidebar (as in Codex). Pages are flat sections of
//! hairline-separated rows: a label and one-line explanation on the left, the control on the right.

mod accounts;
pub(crate) mod app_store_connect;
mod backgrounds;
mod coming_from;
pub(crate) mod connections;
mod keyboard;
pub(crate) mod link;
mod local_models;
pub(crate) mod marketplace;
pub(crate) mod password_managers;
#[cfg(any(test, feature = "test-support"))]
pub use marketplace::MISSING_FOR_TESTS;
pub(crate) mod mcp_servers;
pub(crate) mod mobile;
mod pages;
#[cfg(target_os = "macos")]
pub(crate) mod passwords;
mod plugins;
pub mod privacy;
pub(crate) mod rules;
mod setup;
pub(crate) use mobile::{qr, qr_low};
pub(crate) use pages::theme_tiles;

/// What the settings pages said, in words, since the last `take`: row titles and descriptions,
/// headings and notes. The test harness sees elements, not text, so a test asks this instead.
#[cfg(any(test, feature = "test-support"))]
pub mod shown {
    use std::cell::RefCell;

    thread_local! {
        static SAID: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn text(text: &str) {
        SAID.with(|s| s.borrow_mut().push(text.to_string()));
    }

    /// A row's title (when it is plain text) and description.
    pub(super) fn title_and(title: &dyn std::any::Any, description: &str) {
        if let Some(t) = title.downcast_ref::<&str>() {
            text(t);
        } else if let Some(t) = title.downcast_ref::<String>() {
            text(t);
        }
        text(description);
    }

    pub fn take() -> Vec<String> {
        SAID.with(|s| std::mem::take(&mut *s.borrow_mut()))
    }
}

use crate::fluent::{self, PillExt as _};
use crate::palette;
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::ui::KeyboardReachable as _;
use crate::workspace::{McpCheck, Route, SettingsPage, Workspace, WorkspaceEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
    StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use trek_core::AgentId;
use trek_core::catalog::DIRECT_PROVIDERS;
use trek_core::detect::Availability;
use trek_core::import::{ImportedThread, Skip};
use trek_core::settings::{Settings, secrets};

/// What the iOS Simulator section says where there's no Mac: Windows, Linux.
fn simulator_needs_a_mac() -> String {
    format!(
        "The iOS Simulator needs macOS, so Trek doesn't offer it on {}.",
        crate::words::words().os_name
    )
}

pub fn page_icon(p: SettingsPage) -> Icon {
    match p {
        SettingsPage::Project => Icon::new(crate::assets::Lucide::FolderCog),
        SettingsPage::GetSetUp => Icon::new(crate::assets::Lucide::ListChecks),
        SettingsPage::General => Icon::new(IconName::Settings2),
        SettingsPage::Appearance => Icon::new(IconName::Palette),
        SettingsPage::Plugins => Icon::new(crate::assets::Lucide::Puzzle),
        SettingsPage::Notifications => Icon::new(IconName::Bell),
        SettingsPage::Snapshots => Icon::new(crate::assets::Lucide::Camera),
        SettingsPage::Skills => Icon::new(crate::assets::Lucide::Sparkle),
        SettingsPage::Shortcuts => Icon::new(crate::assets::Lucide::Keyboard),
        SettingsPage::Agents => Icon::new(IconName::Bot),
        SettingsPage::Connections => Icon::new(crate::assets::Lucide::Plug),
        SettingsPage::Tools => Icon::new(crate::assets::Lucide::Wrench),
        SettingsPage::Passwords => Icon::new(crate::assets::Lucide::KeyRound),
        SettingsPage::Mobile => Icon::new(crate::assets::Lucide::Smartphone),
        SettingsPage::ApiKeys => Icon::new(crate::assets::Lucide::Lock),
        SettingsPage::LocalModels => Icon::new(IconName::Cpu),
        SettingsPage::Permissions => Icon::new(crate::assets::Lucide::ShieldCheck),
        SettingsPage::Import => Icon::new(IconName::ArrowDown),
        SettingsPage::Updates => Icon::new(IconName::RefreshCw),
        SettingsPage::Privacy => Icon::new(crate::assets::Lucide::Shield),
        SettingsPage::About => Icon::new(IconName::Info),
    }
}

const NAV_GROUPS: &[(&str, &[SettingsPage])] = &[
    ("Project", &[SettingsPage::Project]),
    (
        "App",
        &[
            SettingsPage::GetSetUp,
            SettingsPage::General,
            SettingsPage::Appearance,
            SettingsPage::Plugins,
            SettingsPage::Notifications,
            SettingsPage::Passwords,
            SettingsPage::Mobile,
            SettingsPage::Snapshots,
            SettingsPage::Shortcuts,
        ],
    ),
    (
        "Agents",
        &[
            SettingsPage::Agents,
            SettingsPage::Skills,
            SettingsPage::ApiKeys,
            SettingsPage::LocalModels,
            SettingsPage::Connections,
            SettingsPage::Tools,
        ],
    ),
    (
        "Workflow",
        &[SettingsPage::Permissions, SettingsPage::Import],
    ),
    (
        "Trek",
        &[
            SettingsPage::Updates,
            SettingsPage::Privacy,
            SettingsPage::About,
        ],
    ),
];

/// Every settings page, in the order the navigation lists them.
pub fn pages() -> impl Iterator<Item = SettingsPage> {
    NAV_GROUPS
        .iter()
        .flat_map(|(_, pages)| pages.iter().copied())
        .filter(|p| offered(*p))
}

/// Whether this computer has page `p`: no App Snapshots on a Linux session that can take none
/// (neither a screenshot portal nor an X server of its own; see `Composer::snapshots_offered`).
pub fn offered(p: SettingsPage) -> bool {
    match p {
        SettingsPage::Snapshots => crate::composer::Composer::snapshots_offered(),
        // The Browser's saved passwords and passkeys are macOS's for now.
        SettingsPage::Passwords => cfg!(target_os = "macos"),
        _ => true,
    }
}

/// A settings page by its label, case-insensitive with dashes for spaces ("updates", "api-keys").
/// A label with more than one part answers to its first too ("phone" for "Phone & Machines").
pub fn page_named(name: &str) -> Option<SettingsPage> {
    let name = name.trim().to_lowercase();
    // What the Tools page was called while it held the connections too: links to it still land.
    if name == "tools-&-mcp" {
        return Some(SettingsPage::Tools);
    }
    let slug = |label: &str| label.to_lowercase().replace(' ', "-");
    pages().find(|p| slug(p.label()) == name).or_else(|| {
        pages().find(|p| {
            p.label()
                .split_once(" & ")
                .is_some_and(|(first, _)| slug(first) == name)
        })
    })
}

pub fn page_blurb(p: SettingsPage) -> std::borrow::Cow<'static, str> {
    let w = crate::words::words();
    match p {
        SettingsPage::Snapshots => crate::keys::localize("Screenshots you attach from the composer’s + menu or with ⌘⇧S."),
        SettingsPage::Mobile => format!(
            "Keep your threads going from your phone: see what every agent is doing, answer approvals and questions, and steer or start work. The agents keep running on {}.",
            w.this_computer
        )
        .into(),
        SettingsPage::ApiKeys => w.api_keys_blurb.into(),
        SettingsPage::LocalModels => format!("Model servers running on {}: {}. Trek finds them on their usual ports.", w.this_computer, w.local_servers).into(),
        SettingsPage::Import => format!("Trek reads, and never changes, the threads other agents keep on {}, so you can browse and continue them here.", w.this_computer).into(),
        SettingsPage::Project | SettingsPage::About => "".into(),
        SettingsPage::GetSetUp => "What's left of setting Trek up, in any order and whenever you like. Nothing here is needed to start a thread.".into(),
        SettingsPage::General => "What a new thread starts with, and how the composer behaves while an agent works.".into(),
        SettingsPage::Appearance => "Theme, text size, background art and motion.".into(),
        SettingsPage::Plugins => "Looks, companions, sounds and screens of your own: Trek as you'd have it.".into(),
        SettingsPage::Notifications => "How Trek tells you an agent finished or needs a decision.".into(),
        SettingsPage::Skills => "Instructions your agents can load on demand. Turn a skill off and every agent stops seeing it; turn it on to bring it back.".into(),
        SettingsPage::Shortcuts => "Every keyboard shortcut in Trek, each yours to change.".into(),
        SettingsPage::Agents => "Trek runs each vendor's own agent with the login you already have, so your subscriptions just work. Trek never reads or stores those credentials.".into(),
        SettingsPage::Connections => "Other apps and MCP servers your agents can use. What's on here goes to every new session, whichever agent runs it.".into(),
        // Windows has no iOS Simulator, so its blurb doesn't promise one; Linux has neither it
        // nor computer use.
        SettingsPage::Tools if crate::words::is_linux() => "Tools Trek gives your agents itself: the browser, video and sub-agents.".into(),
        SettingsPage::Tools if crate::words::is_windows() => "Tools Trek gives your agents itself: computer use, the browser, video and sub-agents.".into(),
        SettingsPage::Tools => "Tools Trek gives your agents itself: computer use, the iOS Simulator, the browser, video and sub-agents.".into(),
        SettingsPage::Passwords => "The passwords and passkeys Trek's Browser signs in with: see, edit and export them. Agents never see them.".into(),
        SettingsPage::Permissions => "How much each agent may do without asking.".into(),
        SettingsPage::Updates => "Trek checks for signed updates, gets them ready in the background, and installs them when you restart or quit.".into(),
        SettingsPage::Privacy => "What Trek shares with its developer, if you let it, and what it never does.".into(),
    }
}

/// The settings navigation column, shown in place of the thread sidebar.
pub struct SettingsNav {
    workspace: Entity<Workspace>,
    /// The desktop's first look at what it can snapshot is out: redraw when it answers, so the
    /// App Snapshots page appears without waiting for another change.
    desktop_check: bool,
    _subscription: Subscription,
}

impl SettingsNav {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&workspace, |_, _, cx| cx.notify());
        Self {
            workspace,
            desktop_check: false,
            _subscription: sub,
        }
    }
}

impl Render for SettingsNav {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = match self.workspace.read(cx).route {
            Route::Settings(p) => p,
            _ => SettingsPage::General,
        };
        let theme = cx.theme().clone();
        let nav = v_flex()
            .w(px(self
                .workspace
                .read(cx)
                .sidebar_width(window.viewport_size().width.as_f32())))
            .h_full()
            .flex_none()
            .px(px(10.))
            .pt(px(4.))
            .gap(px(1.))
            .when(!self.workspace.read(cx).see_through(), |el| {
                el.bg(theme.sidebar)
            })
            .child(
                h_flex()
                    .id("settings-back")
                    .keyboard_reachable(cx)
                    .px(px(10.))
                    .h(px(30.))
                    .gap(px(10.))
                    .rounded(px(fluent::control(radius::BUTTON)))
                    .cursor_pointer()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .hover(|s| {
                        s.bg(theme.foreground.opacity(0.045))
                            .text_color(theme.foreground)
                    })
                    .child(Icon::new(IconName::ArrowLeft).size(px(15.)))
                    .child("Back to threads")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| ws.new_thread(cx))
                    })),
            )
            // The pages scroll under Back to threads: a short window (or a large text size) leaves
            // the last groups, Privacy and About among them, below the window's edge otherwise.
            .child(
                v_flex()
                    .id("settings-nav-scroll")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .pb(px(12.))
                    .overflow_y_scroll()
                    .children(NAV_GROUPS.iter().map(|(group, pages)| {
                        v_flex()
                            .pt(px(20.))
                            .gap(px(1.))
                            .child(
                                div()
                                    .px(px(10.))
                                    .pb(px(6.))
                                    .text_size(px(text::LABEL))
                                    .font_medium()
                                    .text_color(theme.muted_foreground.opacity(0.8))
                                    .child(*group),
                            )
                            .children(pages.iter().copied().filter(|p| offered(*p)).map(|p| {
                                let label: &'static str = p.label();
                                // Agents: how many CLI updates are out (while Trek keeps checking: with checks
                                // off, what the last check found isn't fresh enough to badge).
                                let badge = (p == SettingsPage::Agents)
                                    .then(|| self.workspace.read(cx))
                                    .filter(|ws| ws.settings.updates.check_agents)
                                    .map(|ws| ws.agent_updates.pending())
                                    .filter(|n| *n > 0);
                                ui::nav_row(label, page_icon(p), label, None, p == current, cx)
                                    .test_support()
                                    .when_some(badge, |el, n| {
                                        el.child(
                                            div()
                                                .id("agents-update-count")
                                                .test_support()
                                                .px(px(6.))
                                                .rounded_pill()
                                                .bg(theme.foreground.opacity(0.08))
                                                .text_size(px(text::META))
                                                .text_color(theme.muted_foreground)
                                                .child(n.to_string()),
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.workspace.update(cx, |ws, cx| {
                                            ws.navigate(Route::Settings(p), cx)
                                        })
                                    }))
                            }))
                    })),
            );
        // The page list was drawn while the desktop's look was still out: redraw when it lands.
        if !self.desktop_check && crate::screenclip::desktop::looking() {
            self.desktop_check = true;
            crate::screenclip::desktop::refresh_when_known(cx);
        }
        nav
    }
}

/// What Trek says before an Allow access button brings up macOS's password prompt.
pub(crate) const LOCKED_KEYS_NOTE: &str = "Some saved keys are locked: an earlier copy of Trek saved them, and macOS lets only that copy read them. Trek never asks for them on its own. Paste a key again, or click Allow access and enter your Mac's login password when macOS asks; Trek then keeps a copy of its own, so it won't ask again.";

/// What the Keychain holds for a provider, as the API Keys page shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SavedKey {
    None,
    Saved,
    /// Saved by an earlier copy of Trek: macOS wants the user's say before Trek reads it.
    Locked,
    /// Allow access was clicked: macOS's prompt is up.
    Unlocking,
}

impl SavedKey {
    fn of(found: &trek_core::keychain::Lookup) -> Self {
        match found {
            trek_core::keychain::Lookup::Found(_) => SavedKey::Saved,
            trek_core::keychain::Lookup::Locked => SavedKey::Locked,
            trek_core::keychain::Lookup::Missing => SavedKey::None,
        }
    }
}

pub struct SettingsView {
    workspace: Entity<Workspace>,
    key_inputs: HashMap<&'static str, Entity<InputState>>,
    saved_keys: HashMap<&'static str, SavedKey>,
    /// Anthropic organization keys need a workspace id (`wrkspc_…`) with the key.
    anthropic_workspace: Entity<InputState>,
    mcp_name: Entity<InputState>,
    mcp_command: Entity<InputState>,
    /// A header for a remote MCP server being added (shown once the command is a URL); the
    /// value goes to the Keychain.
    mcp_header_name: Entity<InputState>,
    mcp_header_value: Entity<InputState>,
    /// The MCP server loaded into the add row to be edited (its name before the edit).
    mcp_editing: Option<String>,
    /// The MCP server whose tools (and their switches) are shown under its row.
    mcp_tools_open: Option<String>,
    /// Skills page: the last scan, filter, and new-skill fields.
    skills: Probe<Vec<trek_core::skills::Skill>>,
    skill_filter: Entity<InputState>,
    /// Settings › Passwords & Passkeys.
    #[cfg(target_os = "macos")]
    passwords: passwords::Page,
    skill_name: Entity<InputState>,
    skill_desc: Entity<InputState>,
    skill_home: trek_core::skills::SkillHome,
    /// General page: what a resumed chat is sent.
    resume_message: Entity<InputState>,
    /// Project page: the name field (and which project it currently shows), and the new-action fields.
    project_name: Entity<InputState>,
    project_name_for: Option<String>,
    /// What new worktrees get a copy of, comma-separated (follows the project like the name).
    worktree_copy: Entity<InputState>,
    action_name: Entity<InputState>,
    action_command: Entity<InputState>,
    /// Import page: rules whose left-out sessions are listed.
    left_out_open: HashSet<Skip>,
    /// Permissions page: adding a rule, and trying one out.
    rules: rules::RulesForm,
    /// Appearance › Material: how frosted liquid glass is, 0 (clear) to 100 (frosted).
    pub(super) glass_slider: Entity<gpui_kit::component::slider::SliderState>,
    /// Appearance › Text size: the Custom sizes' fields.
    sizes: keyboard::Sizes,
    /// Keyboard Shortcuts: its search and the shortcut being recorded.
    keys: keyboard::KeysPage,
    /// What the Tools and Snapshots pages show from the Mac's setup, and whether the project's
    /// image icon is still there, each read off the main thread.
    tools: Probe<ToolsProbe>,
    /// How many downloads of the video watcher's tools Trek had finished when `tools` was last
    /// invalidated for one.
    media_revision: u32,
    /// The quiet read of the MCP servers' and added agents' saved values (which are locked).
    secret_scan: Probe<()>,
    /// An Allow access for them is waiting on macOS's prompts.
    unlocking_secrets: bool,
    /// Whether the Figma desktop app's MCP server answers (Settings › Connections).
    figma_desktop: Probe<bool>,
    /// Paper Desktop on this computer, with what its server says (`connections.rs`).
    pub(super) paper: Probe<crate::paper::Status>,
    /// Paper's state is being read again every few seconds while its page or sheet shows.
    paper_watch: Option<Task<()>>,
    /// Paper's connect sheet is open (its state keeps being read while it is).
    paper_sheet: bool,
    /// App Store Connect's row and sheet: asc-mcp, the key, an install under way.
    pub(crate) asc: app_store_connect::AscRow,
    /// Settings › Connections › Password managers: where each stands, and a step under way.
    pub(crate) managers: password_managers::ManagersRow,
    /// Settings › Connections › Payments › Link: where it stands, and a download or sign-in under way.
    pub(crate) link: link::LinkRow,
    /// The sheet's "set it up by hand" part is open.
    paper_by_hand: bool,
    snapshots: Probe<SnapshotsProbe>,
    /// Local Models: which servers' tools are installed, and where Ollama answers.
    local: Probe<local_models::LocalProbe>,
    /// iPhone page, on Windows: what the firewall does to a phone dialing in on each network this
    /// PC is on (`remote::firewall`; `None` inside when it couldn't be read).
    pub(super) firewall: Probe<Option<crate::remote::firewall::Firewall>>,
    /// Phone page: the pairing code shown for a phone's browser (the web remote) rather than for
    /// Trek on iPhone. First on Windows, where the iPhone app can't be built.
    pub(super) pair_in_browser: bool,
    icon_file: Probe<(String, bool)>,
    /// Trek's data folder, found once (finding it makes sure it exists).
    pub(super) data_dir: std::path::PathBuf,
    installing_agents: Started,
    signing_in_agents: Started,
    /// The account whose name is being edited (Settings › Agents & Subscriptions).
    renaming: Option<accounts::Renaming>,
    /// The pages' scroll, and the page it was last on: another page opens at its top, not where
    /// the last one was left.
    scroll: ScrollHandle,
    scrolled_page: Option<SettingsPage>,
    _subscriptions: Vec<Subscription>,
}

/// Agents whose Install or Sign in was handed to a terminal, and when. Trek can't see that command
/// end, so the button reads "Installing…" or "Signing in…" until the agent's state changes, Scan
/// again is pressed, or `STARTED_FOR` has passed; then it can be tried again.
type Started = std::rc::Rc<std::cell::RefCell<HashMap<String, std::time::Instant>>>;

/// Tools › Browser › Keep tabs between launches: what it keeps on this platform
/// (`trek_core::browser_tabs`).
const KEEP_TABS_ABOUT: &str = if cfg!(target_os = "macos") {
    "After Trek quits, crashes or restarts to update, the Browser opens again with its tabs, each with its Back and Forward history. Only the tab in front loads; the others load when you open them. Not kept: local files, what you typed into forms, and pages an agent opened that you haven't looked at. Turning this off deletes the tabs it kept. Sign-ins stay either way: ⋯ › Clear cookies and site data signs you out."
} else {
    "After Trek quits, crashes or restarts to update, the Browser opens again with its tabs, each on the page it showed (Back and Forward start over). Only the tab in front loads; the others load when you open them. Not kept: local files, what you typed into forms, and pages an agent opened that you haven't looked at. Turning this off deletes the tabs it kept. Sign-ins stay either way: ⋯ › Clear cookies and site data signs you out."
};

const STARTED_FOR: std::time::Duration = std::time::Duration::from_secs(120);

/// Whether `key`'s `command` is still going: started a moment ago, and not seen to end since
/// (`Workspace::setup_ended`), however it ended.
fn is_running(
    set: &Started,
    key: &str,
    command: &str,
    ended: &HashMap<String, std::time::Instant>,
) -> bool {
    set.borrow().get(key).is_some_and(|at| {
        at.elapsed() < STARTED_FOR && ended.get(command.trim()).is_none_or(|end| end < at)
    })
}

fn is_started(set: &Started, key: &str) -> bool {
    set.borrow()
        .get(key)
        .is_some_and(|at| at.elapsed() < STARTED_FOR)
}

/// Something a page shows that takes the disk, a process or a system call to learn. It's read on a
/// background thread when the page opens (and again when it may have changed); the page draws what
/// was last read, or a loading state before the first read. Never read from `render`.
pub(super) struct Probe<T> {
    pub(super) value: Option<T>,
    fresh: bool,
    task: Option<Task<()>>,
}

impl<T> Default for Probe<T> {
    fn default() -> Self {
        Self {
            value: None,
            fresh: false,
            task: None,
        }
    }
}

impl<T> Probe<T> {
    /// Read again next time the page is drawn; a read in flight is dropped (it may be out of date).
    pub(super) fn invalidate(&mut self) {
        self.fresh = false;
        self.task = None;
    }

    pub(super) fn loading(&self) -> bool {
        self.task.is_some()
    }
}

/// The Tools page's view of the Mac: privacy permissions, AXe, Trek's MCP server, and what each
/// agent already loads.
#[derive(Clone, Default)]
pub(super) struct ToolsProbe {
    accessibility: crate::permissions::Status,
    screen_recording: crate::permissions::Status,
    axe: bool,
    ffmpeg: bool,
    ytdlp: bool,
    /// The package manager that's here (Homebrew, winget, a Linux distribution's own): what a
    /// failed download falls back to.
    package_manager: Option<trek_core::media_tools::PackageManager>,
    mcp_bundled: bool,
    agent_mcp: Vec<(&'static str, Vec<String>)>,
    plugins: Vec<String>,
    /// Claude Code's and Codex's link to Figma's remote server.
    figma: Vec<(AgentId, connections::FigmaLink)>,
}

impl ToolsProbe {
    fn read() -> Self {
        let agent_mcp = crate::integrations::agent_mcp_servers();
        let plugins = crate::integrations::claude_plugins();
        let figma = connections::figma_links(&agent_mcp, &plugins, |a| {
            trek_core::detect::which(if *a == AgentId::Codex {
                "codex"
            } else {
                "claude"
            })
            .is_some()
        });
        Self {
            accessibility: crate::permissions::status(
                crate::permissions::Permission::Accessibility,
            ),
            screen_recording: crate::permissions::status(
                crate::permissions::Permission::ScreenRecording,
            ),
            axe: crate::integrations::axe_path().is_some(),
            ffmpeg: crate::integrations::ffmpeg_installed(),
            ytdlp: crate::integrations::ytdlp_installed(),
            package_manager: crate::integrations::package_manager(),
            mcp_bundled: crate::workspace::trek_mcp_binary().is_some(),
            agent_mcp,
            plugins,
            figma,
        }
    }
}

/// The Snapshots page: how many are kept and their size, and the Screen Recording permission.
#[derive(Clone, Default)]
pub(super) struct SnapshotsProbe {
    pub(super) count: usize,
    pub(super) bytes: u64,
    pub(super) screen_recording: crate::permissions::Status,
}

impl SnapshotsProbe {
    fn read() -> Self {
        let (count, bytes) = crate::mentions::snapshot_usage();
        Self {
            count,
            bytes,
            screen_recording: crate::permissions::status(
                crate::permissions::Permission::ScreenRecording,
            ),
        }
    }
}

/// Liquid glass's tint at frost `percent` (the slider), and back.
pub fn tint_at(percent: f32) -> f32 {
    0.2 + percent.clamp(0., 100.) / 100. * 0.75
}

pub fn frost_of(tint: f32) -> f32 {
    crate::ui::frost(tint) * 100.
}

impl SettingsView {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut key_inputs = HashMap::new();
        let mut saved_keys = HashMap::new();
        for p in DIRECT_PROVIDERS.iter().filter(|p| !p.local) {
            key_inputs.insert(
                p.id,
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .masked(true)
                        .placeholder("Paste key")
                }),
            );
            // What the Keychain holds, not a shell variable: Remove can only remove the former.
            // A quiet read: a key an earlier copy of Trek saved shows as locked, no prompt.
            saved_keys.insert(p.id, SavedKey::of(&secrets::stored_api_key_lookup(p.id)));
        }
        let anthropic_workspace = cx.new(|cx| InputState::new(window, cx).placeholder("wrkspc_…"));
        if let Some(id) = secrets::anthropic_workspace() {
            anthropic_workspace.update(cx, |s, cx| s.set_value(id, window, cx));
        }
        let subs = vec![cx.observe(&workspace, |_, _, cx| cx.notify())];
        let mut subs = subs;
        // Return in a key's field saves it, as Save does.
        for (&id, input) in &key_inputs {
            subs.push(cx.subscribe_in(
                input,
                window,
                move |this: &mut Self,
                      _,
                      event: &gpui_kit::component::input::InputEvent,
                      window,
                      cx| {
                    if matches!(
                        event,
                        gpui_kit::component::input::InputEvent::PressEnter { .. }
                    ) {
                        this.save_key(id, window, cx);
                    }
                },
            ));
        }
        let mcp_name = cx.new(|cx| InputState::new(window, cx).placeholder("Name, e.g. github"));
        let mcp_command = cx.new(|cx| {
            InputState::new(window, cx).placeholder("A command, a URL, or a server's JSON config")
        });
        let mcp_header_name = cx.new(|cx| InputState::new(window, cx).placeholder("Header name"));
        let mcp_header_value = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(format!(
                    "Value, kept in {} (optional)",
                    crate::words::words().your_credential_store
                ))
        });
        let skill_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter skills"));
        let skill_name =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name, e.g. Review pull requests"));
        let skill_desc =
            cx.new(|cx| InputState::new(window, cx).placeholder("When should an agent use it?"));
        subs.push(cx.observe(&skill_filter, |_, _, cx| cx.notify()));
        #[cfg(target_os = "macos")]
        let passwords = passwords::Page::new(window, cx);
        #[cfg(target_os = "macos")]
        subs.push(cx.observe(passwords.search(), |_, _, cx| cx.notify()));
        // The Browser's ad blocker: an import or a compile under way, done, or failed.
        let adblock = crate::panels::browser_adblock::AdBlocker::get(cx);
        subs.push(cx.observe(&adblock, |_, _, cx| cx.notify()));
        // A URL shows the header fields.
        subs.push(cx.observe(&mcp_command, |_, _, cx| cx.notify()));
        // Return in the add row adds (or saves) the server.
        for input in [&mcp_name, &mcp_command, &mcp_header_value] {
            subs.push(cx.subscribe_in(
                input,
                window,
                |this: &mut Self, _, event: &gpui_kit::component::input::InputEvent, window, cx| {
                    if matches!(
                        event,
                        gpui_kit::component::input::InputEvent::PressEnter { .. }
                    ) {
                        this.add_mcp_server(window, cx);
                    }
                },
            ));
        }
        // Each page reads the Mac again whenever it's opened.
        subs.push(cx.observe(&workspace, |this: &mut Self, ws, cx| {
            let route = ws.read(cx).route.clone();
            // A tool Trek finished downloading (ffmpeg, yt-dlp) shows as installed at once.
            let downloaded = ws.read(cx).media_revision;
            if downloaded != this.media_revision {
                this.media_revision = downloaded;
                this.tools.invalidate();
            }
            if route != Route::Settings(SettingsPage::Skills) {
                this.skills.invalidate();
            }
            if !matches!(
                route,
                Route::Settings(SettingsPage::Tools | SettingsPage::Connections)
            ) {
                this.tools.invalidate();
                this.figma_desktop.invalidate();
                this.paper.invalidate();
            }
            if route != Route::Settings(SettingsPage::Snapshots) {
                this.snapshots.invalidate();
            }
            if route != Route::Settings(SettingsPage::LocalModels) {
                this.local.invalidate();
            }
            if route != Route::Settings(SettingsPage::Project) {
                this.icon_file.invalidate();
            }
            // Leaving the page hides a shown password and drops an edit under way.
            #[cfg(target_os = "macos")]
            if route != Route::Settings(SettingsPage::Passwords) {
                this.passwords.leave();
            }
            // Registry agents' rows offer the registry's newer versions: its index is read once.
            if route == Route::Settings(SettingsPage::Agents) {
                ws.update(cx, |ws, cx| {
                    let listed = ws
                        .settings
                        .added_agents
                        .iter()
                        .any(|a| a.source == trek_core::registry::AgentSource::Registry);
                    if listed
                        && ws.added_agents.registry.is_none()
                        && ws.added_agents.error.is_none()
                    {
                        ws.load_registry(false, cx);
                    }
                });
            }
        }));
        // Permissions are granted in System Settings: coming back from there reads them again.
        subs.push(
            cx.observe_window_activation(window, |this: &mut Self, window, cx| {
                if window.is_window_active() {
                    this.tools.invalidate();
                    this.figma_desktop.invalidate();
                    this.paper.invalidate();
                    this.snapshots.invalidate();
                    cx.notify();
                }
            }),
        );
        let resume_message = {
            let (said, fallback) = {
                let ws = workspace.read(cx);
                (
                    ws.settings.general.resume_message.clone(),
                    trek_core::interrupted::RESUME_MESSAGE,
                )
            };
            cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(fallback);
                s.set_value(said, window, cx);
                s
            })
        };
        subs.push(cx.subscribe_in(
            &resume_message,
            window,
            |this: &mut Self, input, event: &gpui_kit::component::input::InputEvent, _, cx| {
                if matches!(
                    event,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                        | gpui_kit::component::input::InputEvent::Blur
                ) {
                    let text = input.read(cx).value().trim().to_string();
                    this.workspace.update(cx, |ws, cx| {
                        if ws.settings.general.resume_message != text {
                            ws.settings.general.resume_message = text;
                            ws.save_settings(cx);
                        }
                    });
                }
            },
        ));
        let project_name = cx.new(|cx| InputState::new(window, cx).placeholder("Project name"));
        let action_name = cx.new(|cx| InputState::new(window, cx).placeholder("Name, e.g. Test"));
        let worktree_copy =
            cx.new(|cx| InputState::new(window, cx).placeholder("Nothing is copied"));
        subs.push(cx.subscribe_in(
            &worktree_copy,
            window,
            |this: &mut Self, input, event: &gpui_kit::component::input::InputEvent, _, cx| {
                if matches!(
                    event,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                        | gpui_kit::component::input::InputEvent::Blur
                ) {
                    let list: Vec<String> = input
                        .read(cx)
                        .value()
                        .split(',')
                        .map(|e| e.trim().to_string())
                        .filter(|e| !e.is_empty())
                        .collect();
                    let Some(id) = this.project_name_for.clone() else {
                        return;
                    };
                    this.workspace.update(cx, |ws, cx| {
                        let Some(path) = ws.project(&id).map(|p| p.path.clone()) else {
                            return;
                        };
                        if ws.project_prefs(&path).worktree_copy != list {
                            ws.update_project_prefs(&path, |pr| pr.worktree_copy = list, cx);
                        }
                    });
                }
            },
        ));
        let action_command =
            cx.new(|cx| InputState::new(window, cx).placeholder("Command, e.g. cargo test"));
        let frost = frost_of(workspace.read(cx).settings.appearance.glass_tint);
        let (sizes, size_subs) = keyboard::Sizes::new(window, cx);
        subs.extend(size_subs);
        let (keys, keys_sub) = keyboard::KeysPage::new(window, cx);
        subs.push(keys_sub);
        let glass_slider = cx.new(|_| {
            gpui_kit::component::slider::SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(frost)
        });
        // The glass follows the slider as it moves; the setting is saved when it's let go.
        subs.push(cx.subscribe(
            &glass_slider,
            |this: &mut Self, _, event: &gpui_kit::component::slider::SliderEvent, cx| {
                let (gpui_kit::component::slider::SliderEvent::Change(v)
                | gpui_kit::component::slider::SliderEvent::Release(v)) = event;
                let gpui_kit::component::slider::SliderValue::Single(percent) = *v else {
                    return;
                };
                let release = matches!(event, gpui_kit::component::slider::SliderEvent::Release(_));
                this.workspace.update(cx, |ws, cx| {
                    ws.settings.appearance.glass_tint = tint_at(percent);
                    if release {
                        ws.save_settings(cx);
                    } else {
                        cx.notify();
                    }
                });
            },
        ));
        subs.push(cx.subscribe_in(
            &project_name,
            window,
            |this: &mut Self, input, event: &gpui_kit::component::input::InputEvent, window, cx| {
                if matches!(
                    event,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                        | gpui_kit::component::input::InputEvent::Blur
                ) {
                    let name = input.read(cx).value().to_string();
                    if let Some(id) = this.project_name_for.clone() {
                        let current = this.workspace.update(cx, |ws, cx| {
                            if ws.project(&id).is_some_and(|p| p.name != name.trim()) {
                                ws.rename_project(&id, &name, cx);
                            }
                            ws.project(&id).map(|p| p.name.clone())
                        });
                        // An empty name is refused: the field shows the name the project has.
                        if let Some(current) = current.filter(|c| *c != name) {
                            input.update(cx, |s, cx| s.set_value(current, window, cx));
                        }
                    }
                }
            },
        ));
        Self {
            workspace,
            key_inputs,
            saved_keys,
            anthropic_workspace,
            mcp_name,
            mcp_command,
            mcp_header_name,
            mcp_header_value,
            mcp_editing: None,
            mcp_tools_open: None,
            resume_message,
            project_name,
            project_name_for: None,
            worktree_copy,
            action_name,
            action_command,
            skills: Probe::default(),
            skill_filter,
            #[cfg(target_os = "macos")]
            passwords,
            skill_name,
            skill_desc,
            skill_home: trek_core::skills::SkillHome::ClaudeCode,
            left_out_open: HashSet::new(),
            rules: rules::RulesForm::new(window, cx),
            glass_slider,
            sizes,
            keys,
            tools: Probe::default(),
            media_revision: 0,
            secret_scan: Probe::default(),
            unlocking_secrets: false,
            figma_desktop: Probe::default(),
            paper_watch: None,
            paper_sheet: false,
            asc: Default::default(),
            managers: Default::default(),
            link: Default::default(),
            paper_by_hand: false,
            paper: Probe::default(),
            snapshots: Probe::default(),
            local: Probe::default(),
            icon_file: Probe::default(),
            firewall: Probe::default(),
            pair_in_browser: !crate::words::is_mac(),
            data_dir: trek_core::paths::data_dir(),
            installing_agents: Started::default(),
            signing_in_agents: Started::default(),
            renaming: None,
            scroll: ScrollHandle::new(),
            scrolled_page: None,
            _subscriptions: subs,
        }
    }

    /// Read `slot` on a background thread unless it's fresh or already being read; the page
    /// redraws when it's in.
    fn probe<T: Send + 'static>(
        &mut self,
        slot: fn(&mut Self) -> &mut Probe<T>,
        read: impl FnOnce() -> T + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let p = slot(self);
        if p.fresh || p.task.is_some() {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            let value = cx.background_executor().spawn(async move { read() }).await;
            let _ = this.update(cx, |this, cx| {
                let p = slot(this);
                p.value = Some(value);
                p.fresh = true;
                p.task = None;
                cx.notify();
            });
        });
        slot(self).task = Some(task);
    }

    /// Start reading what `page` shows from the Mac, if it isn't fresh.
    fn probe_page(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        match page {
            SettingsPage::Tools => self.probe(|this| &mut this.tools, ToolsProbe::read, cx),
            SettingsPage::Connections => {
                // What each agent already loads (and Figma through them) is in the same read.
                self.probe(|this| &mut this.tools, ToolsProbe::read, cx);
                self.probe_figma_desktop(cx);
                self.probe_paper(cx);
                self.probe_password_managers(cx);
                self.scan_locked_secrets(cx);
            }
            SettingsPage::Agents => self.scan_locked_secrets(cx),
            SettingsPage::LocalModels => {
                self.probe(|this| &mut this.local, local_models::LocalProbe::read, cx)
            }
            SettingsPage::Snapshots => {
                self.probe(|this| &mut this.snapshots, SnapshotsProbe::read, cx)
            }
            SettingsPage::Mobile if cfg!(windows) => {
                let port = self.workspace.read(cx).settings.mobile.port;
                self.probe(
                    |this| &mut this.firewall,
                    move || {
                        let exe = std::env::current_exe().ok()?;
                        crate::remote::firewall::read(&exe, port)
                    },
                    cx,
                )
            }
            SettingsPage::Skills => {
                let project = self.workspace.read(cx).current_cwd();
                self.probe(
                    |this| &mut this.skills,
                    move || trek_core::skills::discover(project.as_deref()),
                    cx,
                )
            }
            _ => {}
        }
    }

    /// Read the MCP servers' and added agents' saved values quietly (nothing prompts; the
    /// values are dropped), so their pages can say which are locked.
    fn scan_locked_secrets(&mut self, cx: &mut Context<Self>) {
        let s = &self.workspace.read(cx).settings;
        let (servers, agents) = (s.tools.mcp_servers.clone(), s.added_agents.clone());
        self.probe(
            |this| &mut this.secret_scan,
            move || {
                for m in &servers {
                    let _ = (m.resolved_env(), m.resolved_headers());
                }
                for a in &agents {
                    let _ = a.launch_env();
                }
            },
            cx,
        );
    }

    /// Trek's word before macOS asks anything: which saved values (`locked`, "server: NAME") are
    /// locked, and an Allow access that runs `unlock` on a thread of its own (it waits for the
    /// user to answer macOS's prompts). `None` when nothing is locked.
    fn locked_banner(
        &self,
        id: &'static str,
        locked: Vec<String>,
        unlock: impl Fn() + Clone + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if locked.is_empty() {
            return None;
        }
        let waiting = self.unlocking_secrets;
        let text = format!("{LOCKED_KEYS_NOTE} Locked: {}.", locked.join(", "));
        Some(
            v_flex()
                .id(id)
                .test_support()
                .pb(px(16.))
                .gap(px(8.))
                .items_start()
                .child(Self::note(&text, cx))
                .child(
                    Button::new(SharedString::from(format!("{id}-allow")))
                        .small()
                        .outline()
                        .label(if waiting {
                            "Waiting for macOS…"
                        } else {
                            "Allow access"
                        })
                        .loading(waiting)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.unlocking_secrets = true;
                            cx.notify();
                            let (tx, rx) = async_channel::bounded(1);
                            let unlock = unlock.clone();
                            std::thread::spawn(move || {
                                unlock();
                                let _ = tx.send_blocking(());
                            });
                            cx.spawn(async move |this, cx| {
                                let _ = rx.recv().await;
                                let _ = this.update(cx, |this, cx| {
                                    this.unlocking_secrets = false;
                                    cx.notify();
                                });
                            })
                            .detach();
                        })),
                )
                .into_any_element(),
        )
    }

    /// Whether the project's image icon (`file:` spec) is still on disk; `None` until it's known.
    pub(super) fn icon_file_exists(&mut self, spec: &str, cx: &mut Context<Self>) -> Option<bool> {
        let file = spec.strip_prefix("file:")?.to_string();
        if self
            .icon_file
            .value
            .as_ref()
            .is_some_and(|(s, _)| s != spec)
        {
            self.icon_file = Probe::default();
        }
        let spec = spec.to_string();
        self.probe(
            |this| &mut this.icon_file,
            move || (spec, std::path::Path::new(&file).exists()),
            cx,
        );
        self.icon_file.value.as_ref().map(|(_, exists)| *exists)
    }

    fn page(&self, cx: &App) -> SettingsPage {
        match self.workspace.read(cx).route {
            Route::Settings(p) => p,
            _ => SettingsPage::General,
        }
    }

    /// Closure that edits settings and saves.
    fn setter<T: 'static>(
        &self,
        f: fn(&mut Settings, T),
    ) -> impl Fn(T, &mut Window, &mut App) + Clone + 'static {
        let ws = self.workspace.clone();
        move |v: T, _: &mut Window, cx: &mut App| {
            ws.update(cx, |ws, cx| {
                f(&mut ws.settings, v);
                ws.save_settings(cx);
            })
        }
    }

    fn row(
        title: impl IntoElement + 'static,
        description: impl Into<SharedString>,
        control: impl IntoElement,
        cx: &App,
    ) -> AnyElement {
        Self::row_with(title, description, None, control, cx)
    }

    /// `row`, with a line of its own under the description (a server's status).
    fn row_with(
        title: impl IntoElement + 'static,
        description: impl Into<SharedString>,
        extra: Option<AnyElement>,
        control: impl IntoElement,
        cx: &App,
    ) -> AnyElement {
        let description: SharedString = description.into();
        #[cfg(any(test, feature = "test-support"))]
        shown::title_and(&title, &description);
        // A group named by its title for a screen reader, which names the row's switch or
        // slider by it too (it has no words of its own).
        let any: &dyn std::any::Any = &title;
        let name = any
            .downcast_ref::<&str>()
            .map(|t| t.to_string())
            .or_else(|| any.downcast_ref::<String>().cloned())
            .or_else(|| any.downcast_ref::<SharedString>().map(|t| t.to_string()));
        let row = h_flex()
            .w_full()
            .min_h(px(52.))
            .gap(px(32.))
            .py(px(13.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(div().text_size(px(text::TITLE)).font_medium().child(title))
                    .when(!description.is_empty(), |el| {
                        el.child(
                            div()
                                .max_w(px(460.))
                                .text_size(px(text::BODY))
                                .line_height(relative(1.5))
                                .text_color(cx.theme().muted_foreground)
                                .child(description),
                        )
                    })
                    .children(extra),
            )
            .child(div().flex_none().child(control));
        match name {
            Some(name) => row
                .id(SharedString::from(format!("setting-row-{name}")))
                .role(Role::Group)
                .aria_label(name)
                .into_any_element(),
            None => row.into_any_element(),
        }
    }

    /// Settings › Browser's ad blocker: import the user's uBlock Origin, then its result, on/off,
    /// Re-import and Remove (`panels::browser_adblock`).
    fn adblock_rows(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::panels::browser_adblock::{self, AdBlocker};
        use gpui_kit::component::Disableable as _;
        // Linux's WebKitGTK takes neither the content rules macOS compiles uBlock Origin's lists
        // into nor WebView2's extensions: nothing to import them into.
        if crate::words::is_linux() {
            return vec![];
        }
        let blocker = AdBlocker::get(cx);
        let blocker = blocker.read(cx);
        let (imported, busy, error) = (
            blocker.imported.clone(),
            blocker.busy,
            blocker.error.clone(),
        );
        let theme = cx.theme().clone();
        let status = |text: String, danger: bool| {
            div()
                .pt(px(4.))
                .text_size(px(text::BODY))
                .text_color(if danger {
                    theme.red
                } else {
                    theme.muted_foreground
                })
                .child(text)
                .into_any_element()
        };
        let what = if crate::words::is_windows() {
            "Block ads with your own uBlock Origin: pick its folder and Trek installs it as a \
             browser extension (WebView2 still runs Manifest V2 ones; Edge plans to stop in 2027). \
             Nothing of uBlock Origin ships with Trek."
        } else {
            "Block ads with your own uBlock Origin: pick its folder (or a .zip or .crx of it) and \
             Trek turns its declarativeNetRequest rules, and its lists' site-specific element \
             hiding, into WebKit content rules, compiled once into Trek's data folder. WebKit can't \
             redirect, so redirects block. Nothing of uBlock Origin ships with Trek."
        };
        let extra = match (busy, &error) {
            (Some(busy), _) => Some(status(busy.to_string(), false)),
            (None, Some(e)) => Some(status(e.clone(), true)),
            (None, None) => None,
        };
        let ws = self.workspace.clone();
        let Some(imported) = imported else {
            let import = Button::new("adblock-import")
                .small()
                .outline()
                .label("Import uBlock Origin…")
                .disabled(busy.is_some())
                .on_click(move |_, _, cx| browser_adblock::pick_and_import(ws.clone(), cx));
            return vec![Self::row_with("Ad blocker", what, extra, import, cx)];
        };
        // An extension (Windows) is turned on and off on the Browser's Extensions page.
        let control = if imported.extension {
            Self::status_dot(palette::emerald(cx), "Installed")
        } else {
            Switch::new("adblock-on")
                .checked(s.browser.ad_blocker)
                .on_click(move |v: &bool, _, cx| browser_adblock::set_enabled(&ws, *v, cx))
                .into_any_element()
        };
        let mut detail = imported.summary();
        if !imported.skipped_by.is_empty() {
            let why: Vec<String> = imported
                .skipped_by
                .iter()
                .map(|(why, n)| format!("{} {why}", browser_adblock::thousands(*n)))
                .collect();
            detail.push_str(&format!(". Skipped: {}", why.join(", ")));
        }
        if !s.browser.ad_allow.is_empty() {
            detail.push_str(&format!(
                ". Ads allowed on {}",
                s.browser.ad_allow.join(", ")
            ));
        }
        let (ws, again) = (self.workspace.clone(), imported.source.clone());
        let actions = h_flex()
            .gap(px(6.))
            .child(
                Button::new("adblock-reimport")
                    .small()
                    .outline()
                    .label("Re-import")
                    .disabled(busy.is_some())
                    .on_click(move |_, _, cx| browser_adblock::import(&ws, again.clone(), cx)),
            )
            .child(
                Button::new("adblock-remove")
                    .small()
                    .outline()
                    .label("Remove")
                    .disabled(busy.is_some())
                    .on_click(|_, _, cx| {
                        AdBlocker::get(cx).update(cx, |a, cx| a.remove(cx));
                    }),
            );
        vec![
            Self::row_with("Ad blocker", what, extra, control, cx),
            Self::row(imported.title(), detail, actions, cx),
        ]
    }

    /// Settings › Browser's extensions: what's installed, and the Browser's Extensions page
    /// (`panels::browser_extensions`), where they're found, installed and managed.
    fn extensions_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::panels::browser_extensions as ext;
        if !ext::AVAILABLE {
            return None;
        }
        let ws = self.workspace.clone();
        let open = Button::new("browser-extensions-manage")
            .small()
            .outline()
            .label("Extensions…")
            .on_click(move |_, _, cx| {
                // Back to the threads, where the Browser is beside the chat.
                ws.update(cx, |ws, cx| {
                    let back = ws
                        .focused_thread()
                        .map(|id| Route::Thread(id.to_string()))
                        .unwrap_or(Route::Draft { project: None });
                    ws.navigate(back, cx);
                    cx.emit(WorkspaceEvent::OpenInBrowser(ext::PAGE_URL.to_string()))
                })
            });
        Some(Self::row("Extensions", ext::settings_summary(), open, cx))
    }

    /// Tools › Browser › Passkeys (macOS): Trek's own authenticator on or off, and the
    /// passkeys it keeps, each with where its key is and a Delete.
    #[cfg(target_os = "macos")]
    fn passkeys_section(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let store = trek_passkeys::Store::default();
        let kept = store.list();
        let theme = cx.theme().clone();
        let mut rows = vec![Self::row_with(
            "Passkeys in the Browser",
            format!(
                "Sign in to sites in Trek's Browser with passkeys Trek keeps on {}, in its Secure Enclave. Touch ID or your password confirms each use. Applies to new tabs.",
                crate::words::words().this_computer,
            ),
            kept.as_ref().err().map(|e| {
                div()
                    .id("passkeys-error")
                    .pt(px(4.))
                    .text_size(px(text::BODY))
                    .text_color(theme.red)
                    .child(e.clone())
                    .into_any_element()
            }),
            self.switch("browser-passkeys", !s.browser.passkeys_off, |s, v| {
                s.browser.passkeys_off = !v;
                crate::panels::browser::set_passkeys(v);
            }),
            cx,
        )];
        for (ix, passkey) in kept.unwrap_or_default().into_iter().enumerate() {
            let mut about = vec![format!(
                "{} · added {}",
                passkey.account(),
                relative_ago(passkey.created as i64 * 1000)
            )];
            if let Some(used) = passkey.last_used {
                about.push(format!("last used {}", relative_ago(used as i64 * 1000)));
            }
            about.push(format!("kept in the {}", trek_passkeys::kept_in(&passkey)));
            let (view, site) = (cx.entity().downgrade(), passkey.rp_id.clone());
            let delete = Button::new(("passkey-delete", ix))
                .small()
                .outline()
                .label("Delete")
                .on_click(move |_, window, cx| {
                    confirm_delete_passkey(view.clone(), &passkey, window, cx)
                });
            rows.push(Self::row(site, about.join(" · "), delete, cx));
        }
        vec![Self::heading("Passkeys", cx), ui::group(rows, cx)]
    }

    fn switch(&self, id: &'static str, on: bool, f: fn(&mut Settings, bool)) -> Switch {
        let set = self.setter(f);
        Switch::new(id)
            .checked(on)
            .on_click(move |v: &bool, window, cx| set(*v, window, cx))
    }

    /// Section heading: more space above than below (rhythm), real weight instead of an eyebrow.
    fn heading(text: &str, cx: &App) -> AnyElement {
        #[cfg(any(test, feature = "test-support"))]
        shown::text(text);
        div()
            .pt(px(36.))
            .pb(px(10.))
            .text_size(px(text::BODY))
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(text.to_string())
            .into_any_element()
    }

    /// A page's first section heading: no room above it for a section before.
    fn first_heading(text: &str, cx: &App) -> AnyElement {
        #[cfg(any(test, feature = "test-support"))]
        shown::text(text);
        div()
            .pb(px(10.))
            .text_size(px(text::BODY))
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(text.to_string())
            .into_any_element()
    }

    fn note(text: &str, cx: &App) -> AnyElement {
        #[cfg(any(test, feature = "test-support"))]
        shown::text(text);
        div()
            .pb(px(16.))
            .max_w(px(560.))
            .text_size(px(text::BODY))
            .line_height(relative(1.55))
            .text_color(cx.theme().muted_foreground)
            .child(text.to_string())
            .into_any_element()
    }

    fn status_dot(color: Hsla, label: &'static str) -> AnyElement {
        h_flex()
            .gap(px(7.))
            .text_size(px(text::BODY))
            .child(div().size(px(6.)).rounded_full().bg(color))
            .child(label)
            .into_any_element()
    }

    /// Note that `key`'s command went to a terminal, and redraw once it stops counting.
    fn start(set: &Started, key: String, cx: &mut Context<Self>) {
        set.borrow_mut().insert(key, std::time::Instant::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STARTED_FOR).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// An agent row's title: its logo, then its name and the lines under it (account, notes),
    /// which wrap within the row's text column, left of its buttons and switch, at any width.
    fn agent_title(
        agent: &AgentId,
        name: impl Into<SharedString>,
        lines: impl IntoIterator<Item = AnyElement>,
        cx: &App,
    ) -> Div {
        h_flex()
            .w_full()
            .min_w_0()
            .gap(px(10.))
            .child(div().flex_none().child(ui::agent_logo(agent, px(22.), cx)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_medium()
                            .child(name.into()),
                    )
                    .children(lines),
            )
    }

    /// One row per agent: logo, account and plan, enable switch, and Sign in or Install.
    fn agents_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let added = self.workspace.read(cx).settings.added_agents.clone();
        let locked: Vec<String> = added
            .iter()
            .flat_map(|a| {
                a.locked_secrets()
                    .into_iter()
                    .map(move |n| format!("{}: {n}", a.name))
            })
            .collect();
        let banner = self.locked_banner(
            "agents-locked",
            locked,
            move || {
                for a in &added {
                    a.unlock_secrets();
                }
            },
            cx,
        );
        let ws = self.workspace.read(cx);
        let detecting = ws.detecting;
        let muted = cx.theme().muted_foreground;
        let disabled = ws.settings.disabled_agents.clone();
        let agents: Vec<_> = ws
            .agents
            .iter()
            .filter(|a| !matches!(a.agent, AgentId::Direct(_)))
            // One row per agent: the registry's Google Antigravity goes under Antigravity CLI.
            .filter(|a| !ws.shadowed_by_cli(&a.agent))
            .cloned()
            .collect();
        let (installed, missing): (Vec<_>, Vec<_>) = agents
            .into_iter()
            .partition(|a| a.availability != Availability::NotInstalled);
        self.installing_agents
            .borrow_mut()
            .retain(|k, _| missing.iter().any(|m| m.agent.key() == *k));
        let mut out: Vec<AnyElement> = banner.into_iter().collect();
        let setup_key = |a: &AgentId| match a {
            AgentId::Acp(id) => id.clone(),
            other => other.key(),
        };
        let mut rows = vec![];
        for a in installed {
            let key = a.agent.key();
            let status = ws.agent_status.get(&key);
            let acp = ws.acp_info.get(&key);
            let on = !disabled.contains(&key);
            let setup = trek_core::catalog::agent_setup(&setup_key(&a.agent));
            // Account line: who is signed in and on which plan.
            let (account, needs_login): (String, bool) = match (&a.agent, status, acp) {
                (_, Some(st), _) if st.logged_in || st.account.is_some() => {
                    let parts: Vec<String> = [st.account.clone(), st.plan.clone()]
                        .into_iter()
                        .flatten()
                        .collect();
                    (
                        if parts.is_empty() {
                            "Signed in".into()
                        } else {
                            parts.join(" · ")
                        },
                        false,
                    )
                }
                (_, Some(_), _) => ("Not signed in".into(), true),
                (_, _, Some(Ok(info))) if info.needs_auth => {
                    ("Sign in to use this agent".into(), true)
                }
                (_, _, Some(Ok(info))) => {
                    let n = info.models.len();
                    (
                        if n > 0 {
                            format!("Signed in · {n} models")
                        } else {
                            "Signed in".into()
                        },
                        false,
                    )
                }
                (_, _, Some(Err(e))) => (
                    e.lines().next().unwrap_or("Couldn't start").to_string(),
                    true,
                ),
                // Agents that are off aren't asked (asking starts them).
                (_, None, None) if !on => ("Off".into(), false),
                // One the user added says where it came from until it's been asked.
                (agent, None, None) if crate::workspace::is_added(agent) => (
                    crate::add_agent::source_line(agent).unwrap_or_default(),
                    false,
                ),
                (AgentId::ClaudeCode | AgentId::Codex, None, None) if ws.usage_loading => {
                    ("Checking account…".into(), false)
                }
                (_, None, None) if a.availability == Availability::NeedsLogin => {
                    ("Not signed in".into(), true)
                }
                _ => ("Checking account…".into(), false),
            };
            // "2.1.287 (Claude Code)", "grok 1.0.46 (…) [stable]" → "2.1.287", "1.0.46".
            let version = a.version.as_deref().and_then(|v| {
                v.split(|c: char| c.is_whitespace() || c == '(' || c == ',')
                    .find(|t| {
                        t.chars().next().is_some_and(|c| c.is_ascii_digit()) && t.contains('.')
                    })
            });
            let account = match version {
                Some(v) => format!("{account} · v{}", v.trim_end_matches('.')),
                None => account,
            };
            // With other accounts beside it, this row is the normal login's.
            let account = match ws.has_accounts(&a.agent) {
                true => format!("{} · {account}", crate::workspace::accounts::DEFAULT_LABEL),
                false => account,
            };
            // A sign-in Trek saw take, from the terminal it opened: said in plain words, with what's
            // left to do (the agent's own screen may stay open after it has signed in).
            let just_signed_in = ws
                .signed_in_now(&key)
                .filter(|_| !needs_login)
                .map(|done| done.ended);
            let account = match just_signed_in {
                Some(false) => format!("{account} · It worked: you can close the terminal"),
                Some(true) => format!("{account} · It worked"),
                None => account,
            };
            let account_line = div()
                .id(SharedString::from(format!("account-{key}")))
                .test_support()
                .text_size(px(text::BODY))
                .text_color(if needs_login {
                    palette::caution(cx)
                } else if just_signed_in.is_some() {
                    palette::emerald(cx)
                } else {
                    muted
                })
                .child(account)
                .into_any_element();
            // Gemini and Antigravity: who may drive them (`trek_core::google`).
            let google_note = trek_core::google::kind(&a.agent).is_some().then(|| {
                div()
                    .id(SharedString::from(format!("google-note-{key}")))
                    .test_support()
                    .text_size(px(text::BODY))
                    .text_color(muted)
                    .child(trek_core::google::NOTE)
                    .into_any_element()
            });
            let title = Self::agent_title(
                &a.agent,
                a.name.clone(),
                std::iter::once(account_line).chain(google_note),
                cx,
            );
            // A login that took stops being waited on once the agent is signed in.
            if !needs_login {
                self.signing_in_agents.borrow_mut().remove(&key);
            }
            let is_signing = self.workspace.read(cx).authenticating_agents.contains(&key)
                || setup.is_some_and(|s| {
                    is_running(
                        &self.signing_in_agents,
                        &key,
                        s.login,
                        &self.workspace.read(cx).setup_ended,
                    )
                });
            let signing_ref = self.signing_in_agents.clone();
            let k_sign = key.clone();
            let is_acp = matches!(a.agent, AgentId::Acp(_));
            let sign_in = if needs_login {
                if is_acp {
                    Some(
                        Button::new(SharedString::from(format!("login-{key}")))
                            .small()
                            .outline()
                            .loading(is_signing)
                            .label(if is_signing {
                                "Signing in…"
                            } else {
                                "Sign in"
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let k = k_sign.clone();
                                this.workspace
                                    .update(cx, |ws, cx| ws.authenticate_acp_agent(&k, None, cx));
                            })),
                    )
                } else if let Some(s) = setup {
                    let cmd = s.login.to_string();
                    let signing_ref = signing_ref.clone();
                    let k_sign = k_sign.clone();
                    Some(
                        Button::new(SharedString::from(format!("login-{key}")))
                            .small()
                            .outline()
                            .loading(is_signing)
                            .label(if is_signing {
                                "Signing in…"
                            } else {
                                "Sign in"
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                Self::start(&signing_ref, k_sign.clone(), cx);
                                let cmd = cmd.clone();
                                this.workspace.update(cx, |_, cx| {
                                    cx.emit(WorkspaceEvent::RunInTerminal {
                                        command: cmd,
                                        cwd: None,
                                    })
                                });
                            })),
                    )
                } else {
                    None
                }
            } else {
                None
            };
            // The registry's Google Antigravity, added beside Antigravity CLI: not a row of its
            // own (`Workspace::shadowed_by_cli`), so the CLI's menu removes it.
            let shadowed = self
                .workspace
                .read(cx)
                .settings
                .added_agents
                .iter()
                .find(|r| trek_core::registry::same_maker_cli(&r.id).as_ref() == Some(&a.agent))
                .cloned();
            let more = setup.map(|s| {
                let (login, url) = (s.login.to_string(), s.account_url);
                let ws = self.workspace.clone();
                let shadowed = shadowed.clone();
                Button::new(SharedString::from(format!("more-{key}")))
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Ellipsis).text_color(muted))
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        let (login, ws) = (login.clone(), ws.clone());
                        let remove = shadowed.clone().map(|r| {
                            let ws = ws.clone();
                            PopupMenuItem::new(format!("Remove {}…", r.name)).on_click(
                                move |_, window, cx| confirm_remove(ws.clone(), &r, window, cx),
                            )
                        });
                        let menu = menu
                            .min_w(px(180.))
                            .item(PopupMenuItem::new("Switch account…").on_click(
                                move |_, _, cx| {
                                    let cmd = login.clone();
                                    ws.update(cx, |_, cx| {
                                        cx.emit(WorkspaceEvent::RunInTerminal {
                                            command: cmd,
                                            cwd: None,
                                        })
                                    })
                                },
                            ))
                            .item(
                                PopupMenuItem::new("Manage plan")
                                    .icon(IconName::ExternalLink)
                                    .on_click(move |_, _, cx| cx.open_url(url)),
                            );
                        match remove {
                            Some(item) => menu.item(item),
                            None => menu,
                        }
                    })
            });
            // One the user added has its own menu (its update, Remove), even when Trek knows its
            // sign-in line too (the registry's Antigravity shares the CLI's).
            let more = match (self.added_menu(&a.agent, cx), more) {
                (Some(added), _) => Some(added),
                (None, Some(b)) => Some(b.into_any_element()),
                (None, None) => None,
            };
            let k2 = key.clone();
            let toggle = Switch::new(SharedString::from(format!("enable-{key}")))
                .checked(on)
                .on_click(cx.listener(move |this, v: &bool, _, cx| {
                    let (k, v) = (k2.clone(), *v);
                    this.workspace.update(cx, |ws, cx| {
                        ws.settings.disabled_agents.retain(|d| *d != k);
                        if !v {
                            ws.settings.disabled_agents.push(k.clone());
                        }
                        ws.save_settings(cx);
                        // Disabled agents aren't probed; find out what one offers once it's back on.
                        if v {
                            ws.probe_acp_agent(&k, cx);
                        }
                    });
                }));
            let add_account = self.add_account_button(&a.agent, cx);
            let controls = h_flex()
                .gap(px(6.))
                .children(sign_in)
                .children(add_account)
                .children(more)
                .child(div().pl(px(4.)).child(toggle));
            rows.push(Self::row(title, "", controls, cx));
            rows.extend(self.account_rows(&a.agent, cx));
        }
        // Beside the accounts, for those who have some.
        if !self.workspace.read(cx).settings.accounts.is_empty() {
            rows.push(Self::row(
                "Continue on another account at a limit",
                "When a limit stops a thread and another account of its agent has room, the thread carries on there by itself, in a new session from a recap. Off, the bar above the prompt offers it and the choice stays yours.",
                self.switch(
                    "continue-on-other-account",
                    self.workspace
                        .read(cx)
                        .settings
                        .general
                        .continue_on_other_account,
                    |s, v| s.general.continue_on_other_account = v,
                ),
                cx,
            ));
        }
        // Updates to install come first; otherwise the setting waits under the agents.
        let first = self.workspace.read(cx).agent_updates.pending() > 0
            && self.workspace.read(cx).settings.updates.check_agents;
        let updates = self.agent_updates_section(first, cx);
        // Nothing installed: the guidance still shows, under it the CLIs a scan can install.
        let none = rows.is_empty();
        let empty = Self::note(
            &if detecting {
                format!(
                    "Looking for agents on {}…",
                    crate::words::words().this_computer
                )
            } else {
                "No agents found. Install an agent's CLI — Claude Code, Codex or another — and press Scan again; it joins with the login it already has. Or add one from the ACP Registry.".to_string()
            },
            cx,
        );
        if first {
            out.extend(updates);
            if none {
                out.push(empty);
            } else {
                out.push(Self::heading("Installed", cx));
                out.push(ui::group(rows, cx));
            }
        } else {
            if none {
                out.push(empty);
            } else {
                out.push(ui::group(rows, cx));
            }
            out.extend(updates);
        }
        // Node.js being set up for an install, or missing for one that stopped.
        if let Some(card) = crate::onboarding::node_setup_card(&self.workspace, cx) {
            out.push(div().pt_4().child(card).into_any_element());
        }
        if !missing.is_empty() {
            out.push(Self::heading("Not installed", cx));
            let rows = missing
                .into_iter()
                .map(|a| {
                    let key = a.agent.key();
                    let install = trek_core::catalog::agent_setup(&setup_key(&a.agent))
                        .map(|s| s.install.to_string())
                        .or(a.install_hint.clone())
                        .unwrap_or_default();
                    let title = Self::agent_title(&a.agent, a.name.clone(), [], cx);
                    // One the user added: what's missing, and its menu (update, remove).
                    if let Some(menu) = self.added_menu(&a.agent, cx) {
                        return Self::row(title, install, menu, cx);
                    }
                    let cmd = install.clone();
                    let is_installing = is_running(
                        &self.installing_agents,
                        &key,
                        &install,
                        &self.workspace.read(cx).setup_ended,
                    );
                    let install_ref = self.installing_agents.clone();
                    let k_inst = key.clone();
                    let button = Button::new(SharedString::from(format!("install-{key}")))
                        .small()
                        .outline()
                        .loading(is_installing)
                        .icon(if is_installing {
                            IconName::RefreshCw
                        } else {
                            IconName::ArrowDown
                        })
                        .label(if is_installing {
                            "Installing…"
                        } else {
                            "Install"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            Self::start(&install_ref, k_inst.clone(), cx);
                            // Node.js first, when the line runs npm and there's none.
                            this.workspace
                                .update(cx, |ws, cx| ws.install_agent(&cmd, cx))
                        }));
                    Self::row(title, install, button, cx)
                })
                .collect();
            out.push(ui::group(rows, cx));
        }
        out.push(
            h_flex()
                .pt_3()
                .gap_2()
                .child(
                    Button::new("add-agent")
                        .small()
                        .outline()
                        .icon(IconName::Plus)
                        .label("Add agent…")
                        .on_click(cx.listener(|this, _, window, cx| {
                            crate::add_agent::open(
                                this.workspace.clone(),
                                crate::add_agent::Tab::Registry,
                                window,
                                cx,
                            )
                        })),
                )
                .child(
                    Button::new("rescan")
                        .small()
                        .outline()
                        .loading(detecting)
                        .icon(IconName::RefreshCw)
                        .label("Scan again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.installing_agents.borrow_mut().clear();
                            this.signing_in_agents.borrow_mut().clear();
                            this.workspace.update(cx, |ws, cx| ws.detect_agents(cx))
                        })),
                )
                .into_any_element(),
        );
        out
    }

    /// The ⋯ menu of an agent the user added: the registry's newer version, its website, and
    /// Remove (which asks first). `None` for built-in agents.
    fn added_menu(&self, agent: &AgentId, cx: &App) -> Option<AnyElement> {
        let AgentId::Acp(id) = agent else { return None };
        let added = self
            .workspace
            .read(cx)
            .settings
            .added_agents
            .iter()
            .find(|a| a.id == *id)
            .cloned()?;
        let update = self.workspace.read(cx).registry_update(id);
        let key = agent.key();
        let acp = self
            .workspace
            .read(cx)
            .acp_info
            .get(&key)
            .and_then(|r| r.as_ref().ok())
            .cloned();
        let auth_methods = acp
            .as_ref()
            .map(|i| i.auth_methods.clone())
            .unwrap_or_default();
        let muted = cx.theme().muted_foreground;
        let ws = self.workspace.clone();
        let menu = Button::new(SharedString::from(format!("more-{}", agent.key())))
            .ghost()
            .small()
            .icon(Icon::new(IconName::Ellipsis).text_color(muted))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let mut menu = menu.min_w(px(180.));
                if !auth_methods.is_empty() {
                    for (method_id, method_name) in auth_methods.clone() {
                        let (ws, key, mid) = (ws.clone(), key.clone(), method_id.clone());
                        menu = menu.item(
                            PopupMenuItem::new(format!("Sign in ({method_name})")).on_click(
                                move |_, _, cx| {
                                    ws.update(cx, |ws, cx| {
                                        ws.authenticate_acp_agent(&key, Some(mid.clone()), cx)
                                    });
                                },
                            ),
                        );
                    }
                } else {
                    let (ws, key) = (ws.clone(), key.clone());
                    menu = menu.item(PopupMenuItem::new("Sign in…").on_click(move |_, _, cx| {
                        ws.update(cx, |ws, cx| ws.authenticate_acp_agent(&key, None, cx));
                    }));
                }
                if let Some(v) = update.clone() {
                    let (ws, id) = (ws.clone(), added.id.clone());
                    menu = menu.item(PopupMenuItem::new(format!("Update to {v}")).on_click(
                        move |_, _, cx| ws.update(cx, |ws, cx| ws.install_registry_agent(&id, cx)),
                    ));
                }
                if let Some(url) = added.website.clone() {
                    menu = menu.item(
                        PopupMenuItem::new("Website")
                            .icon(IconName::ExternalLink)
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    );
                }
                let (ws, added) = (ws.clone(), added.clone());
                menu.item(
                    PopupMenuItem::new("Remove…").on_click(move |_, window, cx| {
                        confirm_remove(ws.clone(), &added, window, cx)
                    }),
                )
            });
        Some(menu.into_any_element())
    }

    /// Agent CLI updates: the setting, when Trek last looked, and each update out.
    /// `first`: it opens the page, right under the blurb's own space.
    fn agent_updates_section(&mut self, first: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.read(cx);
        let (on, u) = (ws.settings.updates.check_agents, &ws.agent_updates);
        let (checking, listed) = (u.checking, !u.listed().is_empty());
        // "Up to date" only about agents that were compared: an offline check proves nothing,
        // and an agent of the user's own command, or one Trek can't place, isn't checked at all.
        let last = crate::agent_updates::summary(
            u,
            &crate::agent_updates::not_checked(ws),
            &relative_ago(u.checked_at),
        );
        let description = format!(
            "At launch and every 12 hours, Trek checks each agent CLI against where it came from (npm, {} or its maker) and each agent added from the ACP Registry against the registry. Updates wait for running turns to end. {last}",
            crate::words::words().package_manager
        );
        let controls = h_flex()
            .gap(px(10.))
            .child(
                Button::new("check-agent-updates")
                    .small()
                    .outline()
                    .loading(checking)
                    .label("Check now")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.check_agent_updates(true, cx))
                    })),
            )
            .child(self.switch("agent-updates-auto", on, |s, v| s.updates.check_agents = v));
        let mut rows = vec![Self::row(
            "Check for agent updates",
            description,
            controls,
            cx,
        )];
        rows.extend(crate::agent_updates::rows(&self.workspace, cx));
        let heading = if first {
            div()
                .pb(px(10.))
                .text_size(px(text::BODY))
                .font_semibold()
                .child("Updates")
                .into_any_element()
        } else {
            Self::heading("Updates", cx)
        };
        let mut out = vec![heading, ui::group(rows, cx)];
        if listed {
            out.push(
                h_flex()
                    .pt_3()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(text::BODY))
                            .text_color(cx.theme().muted_foreground)
                            .child(crate::agent_updates::WHY),
                    )
                    .children(crate::agent_updates::update_all(&self.workspace, cx))
                    .into_any_element(),
            );
        }
        out
    }

    /// Add what's in the add row: a command line (with any `KEY=value` before it), a remote
    /// server's URL with an optional header, or a pasted JSON config or `claude mcp add` line,
    /// which may hold several servers. Tokens go to the Keychain, and each new server is checked.
    /// While a server is being edited, it's replaced instead.
    fn add_mcp_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use trek_core::settings::McpHeader;
        let name = self.mcp_name.read(cx).value().trim().to_string();
        let text = self.mcp_command.read(cx).value().to_string();
        let mut servers = match trek_core::mcp::read_servers(&name, &text) {
            Ok(servers) => servers,
            Err(e) => return crate::toast::push(window, SharedString::from(e), cx),
        };
        let header = self
            .mcp_header_name
            .read(cx)
            .value()
            .trim()
            .trim_end_matches(':')
            .to_string();
        let value = self.mcp_header_value.read(cx).value().trim().to_string();
        if let [server] = &mut servers[..]
            && server.is_http()
            && !header.is_empty()
            && !value.is_empty()
        {
            if header.contains(char::is_whitespace) {
                return crate::toast::push(
                    window,
                    "A header name has no spaces, e.g. Authorization.",
                    cx,
                );
            }
            server
                .headers
                .retain(|h| !h.name.eq_ignore_ascii_case(&header));
            server.headers.push(McpHeader {
                name: header,
                value,
                secret: false,
            });
        }
        let existing = self.workspace.read(cx).settings.tools.mcp_servers.clone();
        let mut notes: Vec<String> = vec![];
        for s in &servers {
            let stand_ins = trek_core::mcp::placeholders(s);
            if !stand_ins.is_empty() {
                notes.push(format!("{}: {} still holds the README's stand-in, not a real value. Edit the server to put yours in.", s.name, stand_ins.join(", ")));
            }
        }
        let mut added = vec![];
        if let Some(was) = self.mcp_editing.clone() {
            let Some(at) = existing.iter().position(|m| m.name == was) else {
                self.mcp_editing = None;
                return crate::toast::push(
                    window,
                    SharedString::from(format!("{was} was removed meanwhile; nothing was saved.")),
                    cx,
                );
            };
            if servers.len() != 1 {
                return crate::toast::push(
                    window,
                    SharedString::from(format!(
                        "That's {} servers. Edit one at a time, or cancel and add them.",
                        servers.len()
                    )),
                    cx,
                );
            }
            let mut server = servers.remove(0);
            let old = &existing[at];
            if server.name != was && existing.iter().any(|m| m.name == server.name) {
                return crate::toast::push(
                    window,
                    SharedString::from(format!("There's already a server named {}.", server.name)),
                    cx,
                );
            }
            server.enabled = old.enabled;
            // Still the same server at the same address: its sign-in and its tools' switches
            // stay.
            if server.url == old.url && server.command == old.command {
                server.off_tools = old.off_tools.clone();
                (server.signed_in, server.signed_in_as) = (old.signed_in, old.signed_in_as.clone());
            }
            // A header not typed again stays as it was (its token in the Keychain).
            if server.is_http() && old.is_http() {
                for h in &old.headers {
                    if !server
                        .headers
                        .iter()
                        .any(|n| n.name.eq_ignore_ascii_case(&h.name))
                    {
                        server.headers.push(h.clone());
                    }
                }
            }
            if let Err(e) = server.stash_secrets(Some(&was)) {
                return crate::toast::push(
                    window,
                    SharedString::from(format!("Not saved: {e}.")),
                    cx,
                );
            }
            old.forget_secrets(Some(&server));
            let checked = server.name.clone();
            self.workspace.update(cx, |ws, cx| {
                ws.mcp_checks.remove(&was);
                ws.cancel_mcp_sign_in(&was, cx);
                trek_agents::mcp_remote::forget(&was);
                // Renamed: no bot keeps its grant of the old name, which is free again.
                if server.name != was {
                    ws.bots_forget_connection(&was);
                }
                if let Some(slot) = ws.settings.tools.mcp_servers.get_mut(at) {
                    *slot = server;
                }
                ws.save_settings(cx);
            });
            added.push(checked);
        } else {
            let mut taken: HashSet<String> = existing.iter().map(|m| m.name.clone()).collect();
            let mut skipped = vec![];
            for mut server in servers {
                if !taken.insert(server.name.clone()) {
                    skipped.push(server.name);
                    continue;
                }
                if let Err(e) = server.stash_secrets(None) {
                    notes.push(format!(
                        "{} wasn't added: its tokens couldn't be saved to {} ({e}).",
                        server.name,
                        crate::words::words().your_credential_store
                    ));
                    continue;
                }
                added.push(server.name.clone());
                self.workspace
                    .update(cx, |ws, _| ws.settings.tools.mcp_servers.push(server));
            }
            if !skipped.is_empty() {
                let why = if skipped.len() == 1 {
                    "there's already a server by that name"
                } else {
                    "there are already servers by those names"
                };
                notes.insert(
                    0,
                    format!(
                        "Skipped {}: {why}. Edit or remove it to change it.",
                        skipped.join(", ")
                    ),
                );
            }
            if added.len() > 1 {
                notes.insert(
                    0,
                    format!("Added {} servers: {}.", added.len(), added.join(", ")),
                );
            }
            self.workspace.update(cx, |ws, cx| ws.save_settings(cx));
        }
        for note in notes {
            crate::toast::push(window, SharedString::from(note), cx);
        }
        if added.is_empty() {
            return;
        }
        self.mcp_editing = None;
        for input in [
            &self.mcp_name,
            &self.mcp_command,
            &self.mcp_header_name,
            &self.mcp_header_value,
        ] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        // Each one is tried straight away, so a missing token or a typo shows now, not mid-task.
        self.workspace.update(cx, |ws, cx| {
            for name in &added {
                ws.check_mcp_server(name, cx);
            }
        });
    }

    /// Load server `name` into the add row to be edited: its command line with its environment
    /// in front (saved values shown as …, kept unless typed over), or its URL.
    fn edit_mcp_server(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(server) = self
            .workspace
            .read(cx)
            .settings
            .tools
            .mcp_servers
            .iter()
            .find(|m| m.name == name)
            .cloned()
        else {
            return;
        };
        self.mcp_editing = Some(server.name.clone());
        self.mcp_name
            .update(cx, |s, cx| s.set_value(server.name.clone(), window, cx));
        self.mcp_command
            .update(cx, |s, cx| s.set_value(server.command_line(), window, cx));
        for input in [&self.mcp_header_name, &self.mcp_header_value] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    fn cancel_mcp_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mcp_editing = None;
        for input in [
            &self.mcp_name,
            &self.mcp_command,
            &self.mcp_header_name,
            &self.mcp_header_value,
        ] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    /// A row of Settings › Tools › Video for a tool the watcher needs: its words, and whether
    /// it's installed (`probe`: that, and the package manager that's here: Homebrew, winget, a
    /// Linux distribution's own), or the button that has Trek download it (no package manager
    /// needed), with how far it's got or why it couldn't, and the package manager as the other way
    /// where it's here.
    fn media_tool_row(
        &self,
        tool: trek_core::media_tools::Tool,
        probe: Option<(bool, Option<trek_core::media_tools::PackageManager>)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use trek_core::media_tools::Tool;
        let name = tool.name();
        let plan = trek_core::media_tools::plan(tool);
        let setup = self
            .workspace
            .read(cx)
            .media_setup
            .clone()
            .filter(|m| m.tool() == tool);
        let busy = self
            .workspace
            .read(cx)
            .media_setup
            .as_ref()
            .is_some_and(|m| matches!(m, crate::workspace::MediaSetup::Downloading { .. }));
        let (what, when) = match tool {
            Tool::Ffmpeg => (
                "Reads the video, takes its frames and its audio.",
                "watches a video",
            ),
            Tool::YtDlp => (
                "Gets the video out of a YouTube or X link.",
                "is given such a link",
            ),
        };
        // The package manager's line for it: the one this computer has, or the one a Mac or a
        // Windows PC is given; none on a Linux whose package manager Trek doesn't know.
        let manager = probe.and_then(|(_, manager)| manager);
        let package_line =
            trek_core::media_tools::install_line(tool, std::env::consts::OS, manager);
        let description = match &plan {
            Some(plan) => format!(
                "{what} Trek downloads {name} ({}) the first time an agent {when}, or now with the button.",
                plan.size_text()
            ),
            None => format!(
                "{what} Trek has no download of {name} for this computer: install it with {}.",
                package_line.unwrap_or(crate::words::words().package_manager)
            ),
        };
        let (caution, quiet) = (palette::caution(cx), cx.theme().muted_foreground);
        let line = |text: String, failed: bool| {
            let color = if failed { caution } else { quiet };
            div()
                .id(SharedString::from(format!("{name}-media-status")))
                .test_support()
                .text_size(px(text::BODY))
                .text_color(color)
                .child(text)
                .into_any_element()
        };
        let download = |label: &'static str, cx: &mut Context<Self>| {
            Button::new(SharedString::from(format!("install-{name}")))
                .small()
                .outline()
                .icon(IconName::ArrowDown)
                .label(label)
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if trek_core::media_tools::plan(tool).is_some() {
                        this.workspace
                            .update(cx, |ws, cx| ws.install_media_tool(tool, cx));
                    } else if let Some(line) = package_line {
                        this.workspace.update(cx, |_, cx| {
                            cx.emit(WorkspaceEvent::RunInTerminal {
                                command: line.into(),
                                cwd: None,
                            })
                        });
                    }
                }))
                .into_any_element()
        };
        let (extra, control) = match (&setup, probe) {
            (Some(crate::workspace::MediaSetup::Downloading { .. }), _) => (
                setup
                    .as_ref()
                    .and_then(|s| s.label())
                    .map(|l| line(l, false)),
                Spinner::new().small().into_any_element(),
            ),
            (Some(crate::workspace::MediaSetup::Failed { error, .. }), probe) => {
                let manager = probe.and_then(|(_, manager)| manager);
                let mut controls = h_flex().gap(px(6.)).child(download("Try again", cx));
                if let Some(manager) = manager {
                    let line = manager.install_line(tool);
                    controls = controls.child(
                        Button::new(SharedString::from(format!("install-{name}-manager")))
                            .small()
                            .outline()
                            .label(format!("Use {}", manager.name))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace.update(cx, |_, cx| {
                                    cx.emit(WorkspaceEvent::RunInTerminal {
                                        command: line.into(),
                                        cwd: None,
                                    })
                                })
                            })),
                    );
                }
                (
                    Some(line(
                        format!("Trek couldn't download {name}: {error}"),
                        true,
                    )),
                    controls.into_any_element(),
                )
            }
            (None, None) => (
                None,
                div()
                    .id(SharedString::from(format!("install-{name}-checking")))
                    .test_support()
                    .text_size(px(text::BODY))
                    .text_color(cx.theme().muted_foreground)
                    .child("Checking…")
                    .into_any_element(),
            ),
            (None, Some((true, _))) => (None, Self::status_dot(palette::emerald(cx), "Installed")),
            // Nothing a button could do: no download for this computer, and no package manager
            // Trek knows a line for (a Linux on a rare processor and distribution).
            (None, Some((false, _))) if plan.is_none() && package_line.is_none() => {
                (None, Self::status_dot(caution, "Not installed"))
            }
            (None, Some((false, _))) => (
                None,
                download(
                    match tool {
                        Tool::Ffmpeg => "Install ffmpeg",
                        Tool::YtDlp => "Install yt-dlp",
                    },
                    cx,
                ),
            ),
        };
        Self::row_with(name, description, extra, control, cx)
    }

    fn tools_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.workspace.read(cx).settings.clone();
        let muted = cx.theme().muted_foreground;
        let mut out = vec![];
        // Read off the main thread when the page opens; until then each check says so.
        let probe = self.tools.value.clone();
        let checking = |id: &str| {
            div()
                .id(SharedString::from(format!("{id}-checking")))
                .test_support()
                .text_size(px(text::BODY))
                .text_color(muted)
                .child("Checking…")
                .into_any_element()
        };
        let bundled = probe.as_ref().is_none_or(|p| p.mcp_bundled);
        let workspace = self.workspace.clone();
        let permission = |id: &'static str,
                          label: &'static str,
                          status: Option<crate::permissions::Status>,
                          pane: &'static str,
                          cx: &mut Context<Self>|
         -> AnyElement {
            use crate::permissions::Status;
            match status {
                None => checking(id),
                Some(Status::Granted) => Self::status_dot(palette::emerald(cx), "Allowed"),
                // Replaced under a running Trek: only a restart brings the permission back.
                Some(Status::Replaced) => {
                    let workspace = workspace.clone();
                    Button::new(SharedString::from(format!("{id}-restart")))
                        .small()
                        .outline()
                        .label("Restart Trek")
                        .on_click(move |_, _, cx| workspace.update(cx, |w, cx| w.restart_trek(cx)))
                        .into_any_element()
                }
                Some(_) => Button::new(id)
                    .small()
                    .outline()
                    .label(format!("Allow {label}"))
                    .on_click(move |_, _, cx| cx.open_url(pane))
                    .into_any_element(),
            }
        };
        // A replaced bundle's rows say why the button is a restart.
        let with_note = |text: &str, status: Option<crate::permissions::Status>| -> String {
            match status {
                Some(crate::permissions::Status::Replaced) => {
                    format!("{text} {}", crate::permissions::REPLACED_NOTE)
                }
                _ => text.to_string(),
            }
        };
        let ax = probe.as_ref().map(|p| p.accessibility);
        let sr = probe.as_ref().map(|p| p.screen_recording);
        out.push(Self::first_heading("Computer use", cx));
        let mut computer_use = vec![Self::row(
            "Computer use tools",
            "Off until you turn it on. Agents can then see the screen, click, type and switch apps through Trek's MCP tools, following your hand-holding level.",
            self.switch("computer-use", s.tools.computer_use, |s, v| {
                s.tools.computer_use = v
            }),
            cx,
        )];
        let permissions_note = crate::words::words().computer_use_note;
        // Where the system asks for no permission, a sentence says so instead of two rows that could only say Allowed.
        if permissions_note.is_none() {
            computer_use.push(Self::row(
                "Accessibility",
                with_note("Lets Trek click and type for the agent.", ax),
                permission(
                    "ax-perm",
                    "Accessibility",
                    ax,
                    crate::integrations::ACCESSIBILITY_PANE,
                    cx,
                ),
                cx,
            ));
            computer_use.push(Self::row(
                "Screen Recording",
                with_note("Lets Trek take screenshots of other apps.", sr),
                permission(
                    "sr-perm",
                    "Screen Recording",
                    sr,
                    crate::integrations::SCREEN_RECORDING_PANE,
                    cx,
                ),
                cx,
            ));
        }
        // Only the Mac's agents can work behind the user's windows; Windows' and Linux' work in front.
        if crate::words::is_mac() {
            computer_use.push(Self::row(
            "Work in the background",
            "Agents click and type in an app's window behind yours, so you keep the pointer and keyboard, and what they open stays behind. The app in front is yours while you're at the Mac, even if you're only reading: if they need it, they wait and ask you instead of taking it over. They use an app that's already open rather than open a second copy. Off: they use the real pointer and keyboard, in front. Applies to new sessions.",
            self.switch("computer-background", s.tools.computer_background, |s, v| s.tools.computer_background = v),
            cx,
        ));
            if s.tools.computer_background {
                computer_use.push(Self::row(
                "Show what they're doing",
                &format!("A small floating picture of the window an agent works in, live, with Stop. Fold it to a pill or put it away; bring it back from the {}.", crate::words::words().tray_label.to_lowercase()),
                self.switch("background-pip", s.tools.background_pip, |s, v| s.tools.background_pip = v),
                cx,
            ));
            }
        }
        out.push(ui::group(computer_use, cx));
        if let Some(note) = permissions_note {
            out.push(div().pt_3().child(Self::note(note, cx)).into_any_element());
        }
        out.push(Self::heading("iOS Simulator", cx));
        if !crate::words::is_mac() {
            // Xcode's tools are all it has to run on: nothing to switch, install or allow.
            out.push(Self::note(&simulator_needs_a_mac(), cx));
        } else {
            let axe_control: AnyElement = match probe.as_ref().map(|p| p.axe) {
                None => checking("install-axe"),
                Some(true) => Self::status_dot(palette::emerald(cx), "Installed"),
                Some(false) => Button::new("install-axe")
                    .small()
                    .outline()
                    .icon(IconName::ArrowDown)
                    .label("Install AXe")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace.update(cx, |_, cx| {
                            cx.emit(WorkspaceEvent::RunInTerminal {
                                command: crate::integrations::AXE_INSTALL.into(),
                                cwd: None,
                            })
                        })
                    }))
                    .into_any_element(),
            };
            out.push(ui::group(
                vec![
                    Self::row(
                        "Simulator tools",
                        "Agents can boot simulators, install and launch your app, take screenshots and tap through it.",
                        self.switch("sim-tools", s.tools.simulator, |s, v| s.tools.simulator = v),
                        cx,
                    ),
                    Self::row("Touch input (AXe)", "Taps, swipes and typing in the simulator, for you and for agents.", axe_control, cx),
                    Self::row(
                        "Show the simulator live",
                        "When the agent of the thread you're on starts driving a simulator or running its tests, the Simulator tool opens beside the chat with the device's screen streaming and each test's result.",
                        self.switch("sim-follow", s.tools.simulator_follow, |s, v| {
                            s.tools.simulator_follow = v
                        }),
                        cx,
                    ),
                ],
                cx,
            ));
        }
        out.push(Self::heading("Android", cx));
        out.push(ui::group(
            vec![Self::row(
                "Android tools",
                "Agents can start Android emulators, read and tap through their screens, type, and install and launch your app. The Android tool beside the chat installs the emulator if it isn't on this computer yet.",
                self.switch("android-tools", s.tools.android, |s, v| s.tools.android = v),
                cx,
            )],
            cx,
        ));
        out.push(Self::heading("Browser", cx));
        out.push(ui::group(
            vec![
                Self::row(
                    "Browser tools",
                    "Agents use Trek's Browser as you would: open pages, read them, click, type and take screenshots, while you watch. Typing a password, sending a form to another site, downloads and running scripts follow the thread's access level. Applies to new sessions.",
                    self.switch("browser-tools", s.tools.browser, |s, v| s.tools.browser = v),
                    cx,
                ),
                Self::row(
                    "Keep tabs between launches",
                    KEEP_TABS_ABOUT,
                    self.switch("browser-keep-tabs", !s.browser.keep_tabs_off, |s, v| {
                        s.browser.keep_tabs_off = !v;
                        if !v {
                            crate::panels::browser::forget_kept_tabs();
                        }
                    }),
                    cx,
                ),
                Self::row(
                    "Suspend idle tabs",
                    "A tab you haven't had in front for 10 minutes lets its page go to free memory, and loads it again when you go back to it, showing the page as you left it until then. When memory runs low, all but the last few do at once. Tabs playing sound, holding text you typed, downloading, waiting on you, used by an agent or set to Keep awake (right-click a tab) stay as they are.",
                    self.switch("browser-suspend-tabs", !s.browser.suspend_tabs_off, |s, v| {
                        s.browser.suspend_tabs_off = !v;
                    }),
                    cx,
                ),
                Self::row(
                    "Show the browser live",
                    "When the agent of the thread you're on starts using the browser, the Browser tool opens beside the chat, with each element it acts on outlined and a Stop button to take the browser back.",
                    self.switch("browser-follow", s.tools.browser_follow, |s, v| {
                        s.tools.browser_follow = v
                    }),
                    cx,
                ),
            ]
            .into_iter()
            .chain(self.adblock_rows(&s, cx))
            .chain(self.extensions_row(cx))
            .collect(),
            cx,
        ));
        #[cfg(target_os = "macos")]
        out.push(ui::group(vec![self.passwords_link_row(cx)], cx));
        #[cfg(any(target_os = "macos", windows))]
        {
            // On Windows the words are the PC's (`trek_phone::pc`): the same tools, reached through
            // CoreDevice's services and Apple Mobile Device Service, not Bluetooth or Trek Driver.
            let pc = crate::words::is_windows();
            out.push(Self::heading("iPhone", cx));
            out.push(ui::group(
                vec![
                    Self::row(
                        "iPhone tools",
                        if pc {
                            trek_phone::pc::SETTINGS_TOOLS
                        } else {
                            "Agents use your real iPhone on the cable: its screen over USB, taps and typing as a Bluetooth keyboard and mouse you pair once, and apps and files over the cable. No Xcode, no Developer Mode. One agent at a time; installing and changing files follow the thread's access level. Applies to new sessions."
                        },
                        self.switch("phone-tools", s.tools.phone, |s, v| s.tools.phone = v),
                        cx,
                    ),
                    Self::row(
                        if pc {
                            trek_phone::pc::SETTINGS_FOLLOW_LABEL
                        } else {
                            "Show the iPhone live"
                        },
                        if pc {
                            trek_phone::pc::SETTINGS_FOLLOW
                        } else {
                            "When the agent of the thread you're on starts using the iPhone, the iPhone tool opens beside the chat with its screen live and a Stop button to take the phone back."
                        },
                        self.switch("phone-follow", s.tools.phone_follow, |s, v| {
                            s.tools.phone_follow = v
                        }),
                        cx,
                    ),
                ],
                cx,
            ));
        }
        out.push(Self::heading("Video", cx));
        let ffmpeg_row = self.media_tool_row(
            trek_core::media_tools::Tool::Ffmpeg,
            probe.as_ref().map(|p| (p.ffmpeg, p.package_manager)),
            cx,
        );
        let ytdlp_row = self.media_tool_row(
            trek_core::media_tools::Tool::YtDlp,
            probe.as_ref().map(|p| (p.ytdlp, p.package_manager)),
            cx,
        );
        out.push(ui::group(
            vec![
                Self::row(
                    "Video watcher",
                    crate::words::words().video_watcher_note,
                    self.switch("video-tools", s.tools.video, |s, v| s.tools.video = v),
                    cx,
                ),
                ffmpeg_row,
                ytdlp_row,
            ],
            cx,
        ));
        out.push(Self::heading("Sub-agents", cx));
        out.push(ui::group(
            vec![
                Self::row(
                    "Sub-agent tools",
                    "Agents can hand work to other agents and models you have in Trek, to review or to build, and get their answers back. Each shows inline in its thread with its logo; open it to follow along.",
                    self.switch("orchestration", s.tools.orchestration, |s, v| s.tools.orchestration = v),
                    cx,
                ),
                Self::row(
                    "Claude Code's workflows and wake-ups",
                    "Gives Claude Code its own Workflow scripts, /loop wake-ups, worktree switching and code-review findings card. Off, Trek's sub-agents, threads and worktrees do that work, and each request is about 3,700 tokens lighter.",
                    self.switch("claude-extra-tools", s.tools.claude_extra_tools, |s, v| {
                        s.tools.claude_extra_tools = v
                    }),
                    cx,
                ),
            ],
            cx,
        ));
        if !bundled {
            out.push(Self::note("Trek's MCP server (trek-mcp) isn't next to this build. Run cargo build -p trek-mcp, or use the bundled app.", cx));
        }

        out
    }

    /// Settings › Connections, below its apps: the user's own MCP servers, and what each agent
    /// already loads by itself.
    pub(super) fn mcp_sections(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.workspace.read(cx).settings.clone();
        let muted = cx.theme().muted_foreground;
        let mono = cx.theme().mono_font_family.clone();
        let probe = self.tools.value.clone();
        let mut out = vec![];
        out.push(Self::heading("MCP servers", cx));
        out.push(Self::note(
            "Servers of your own, passed to every new session on top of what each agent already loads. Type a command Trek starts or a remote server's URL, or paste the JSON config or claude mcp add line from a server's README. A remote server that asks for a sign-in gets one here, in your browser.",
            cx,
        ));
        let servers = s.tools.mcp_servers.clone();
        let locked: Vec<String> = servers
            .iter()
            .flat_map(|m| {
                m.locked_secrets()
                    .into_iter()
                    .map(move |n| format!("{}: {n}", m.name))
            })
            .collect();
        out.extend(self.locked_banner(
            "mcp-locked",
            locked,
            move || {
                for m in &servers {
                    m.unlock_secrets();
                }
            },
            cx,
        ));
        self.check_unchecked_mcp_servers(cx);
        let checks = self.workspace.read(cx).mcp_checks.clone();
        let sign_ins = self.workspace.read(cx).mcp_sign_ins.clone();
        let editing = self.mcp_editing.clone();
        let tools_open = self.mcp_tools_open.clone();
        let mut rows: Vec<AnyElement> = s
            .tools
            .mcp_servers
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let name = m.name.clone();
                let (check, sign_in) = (checks.get(&m.name), sign_ins.get(&m.name));
                let showing_tools = tools_open.as_deref() == Some(m.name.as_str());
                let listed = trek_core::mcp_catalog::of(m);
                // The last account of a kind that signs in, working, offers another.
                let another = listed.filter(|e| {
                    e.takes_accounts()
                        && matches!(check, Some(McpCheck::Works(_)))
                        && sign_in.is_none()
                        && e.accounts(&s.tools.mcp_servers)
                            .last()
                            .is_some_and(|last| last.name == m.name)
                });
                let controls = h_flex()
                    .gap_1()
                    .children(another.map(|entry| {
                        div().pr_1().child(
                            Button::new(SharedString::from(format!("mcp-another-{i}")))
                                .small()
                                .ghost()
                                .icon(IconName::Plus)
                                .label("Add account")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.workspace
                                        .update(cx, |ws, cx| ws.add_mcp_account(entry, cx))
                                })),
                        )
                    }))
                    .children(
                        self.mcp_next_step(i, m, check, sign_in, cx)
                            .map(|step| div().pr_1().child(step)),
                    )
                    .child(
                        ui::icon_button(
                            SharedString::from(format!("mcp-tools-{i}")),
                            crate::assets::Lucide::ListChecks,
                            if showing_tools {
                                "Hide its tools"
                            } else {
                                "Choose its tools"
                            },
                        )
                        .selected(showing_tools)
                        .on_click(cx.listener({
                            let name = name.clone();
                            move |this, _, _, cx| this.toggle_mcp_tools(&name, cx)
                        })),
                    )
                    .child(
                        ui::icon_button(
                            SharedString::from(format!("mcp-check-{i}")),
                            IconName::RefreshCw,
                            "Check it works",
                        )
                        .on_click(cx.listener({
                            let name = name.clone();
                            move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.check_mcp_server(&name, cx))
                            }
                        })),
                    )
                    .child(
                        ui::icon_button(
                            SharedString::from(format!("mcp-edit-{i}")),
                            crate::assets::Lucide::Pencil,
                            "Edit",
                        )
                        .on_click(cx.listener({
                            let name = name.clone();
                            move |this, _, window, cx| this.edit_mcp_server(&name, window, cx)
                        })),
                    )
                    .child(
                        ui::icon_button(
                            SharedString::from(format!("mcp-del-{i}")),
                            IconName::Delete,
                            "Remove",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.mcp_editing.as_deref() == Some(name.as_str()) {
                                this.mcp_editing = None;
                            }
                            if this.mcp_tools_open.as_deref() == Some(name.as_str()) {
                                this.mcp_tools_open = None;
                            }
                            // Its tokens go with it; another account of its kind stays.
                            this.workspace
                                .update(cx, |ws, cx| ws.remove_mcp_server(&name, cx))
                        })),
                    )
                    .child(
                        div().pl_2().child(
                            Switch::new(SharedString::from(format!("mcp-on-{i}")))
                                .checked(m.enabled)
                                .on_click(cx.listener(move |this, v: &bool, _, cx| {
                                    let v = *v;
                                    this.workspace.update(cx, |ws, cx| {
                                        if let Some(m) = ws.settings.tools.mcp_servers.get_mut(i) {
                                            m.enabled = v;
                                        }
                                        ws.save_settings(cx);
                                    })
                                })),
                        ),
                    );
                let transport = if m.is_http() { "Remote" } else { "Command" };
                // An account of a listed kind is named by who signed in (its kind is its logo
                // and its line); before that, by its kind.
                let who = m.signed_in_as.trim();
                let shown = match listed {
                    Some(entry) if entry.takes_accounts() && !who.is_empty() => who.to_string(),
                    Some(entry) if entry.takes_accounts() => entry.name.to_string(),
                    _ => m.name.clone(),
                };
                let title = h_flex()
                    .gap(px(8.))
                    .child(shown)
                    .child(
                        div()
                            .id(SharedString::from(format!("mcp-transport-{i}")))
                            .test_support()
                            .px(px(6.))
                            .rounded_pill()
                            .bg(cx.theme().foreground.opacity(0.07))
                            .text_size(px(text::META))
                            .font_normal()
                            .text_color(muted)
                            .child(transport),
                    )
                    .when(editing.as_deref() == Some(m.name.as_str()), |el| {
                        el.child(
                            div()
                                .text_size(px(text::META))
                                .font_normal()
                                .text_color(muted)
                                .child("Editing below"),
                        )
                    });
                let mut line = match listed {
                    Some(entry) if entry.takes_accounts() && !who.is_empty() => {
                        format!("{} · {}", entry.name, m.summary())
                    }
                    _ => m.summary(),
                };
                let headers: Vec<&str> = m.headers.iter().map(|h| h.name.as_str()).collect();
                if !headers.is_empty() {
                    line = format!("{line} · sends {}", headers.join(", "));
                }
                let env: Vec<&str> = m.env.iter().map(|e| e.name.as_str()).collect();
                if !env.is_empty() {
                    line = format!("{line} · with {}", env.join(", "));
                }
                let status = Self::mcp_server_status(i, m, check, sign_in, cx);
                let mark = Self::mcp_mark(m, cx);
                let row = Self::integration(mark, title, line, status, controls, cx);
                if showing_tools {
                    v_flex()
                        .w_full()
                        .child(row)
                        .child(self.mcp_tools_panel(i, m, check, cx))
                        .into_any_element()
                } else {
                    row
                }
            })
            .collect();
        let remote = trek_core::settings::is_mcp_url(&self.mcp_command.read(cx).value());
        let add_label = if editing.is_some() { "Save" } else { "Add" };
        rows.push(
            v_flex()
                .w_full()
                .py(px(12.))
                .gap_2()
                .when_some(editing.clone(), |el, name| {
                    el.child(
                        div()
                            .id("mcp-editing")
                            .test_support()
                            .text_size(px(text::BODY))
                            .text_color(muted)
                            .child(format!("Editing {name}. A value shown as … stays as saved unless you type over it.")),
                    )
                })
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(div().w(px(150.)).child(Input::new(&self.mcp_name).id("mcp-name").small()))
                        .child(div().flex_1().min_w_0().child(Input::new(&self.mcp_command).id("mcp-command").small()))
                        .when(editing.is_some(), |el| {
                            el.child(Button::new("mcp-cancel").small().ghost().label("Cancel").on_click(cx.listener(|this, _, window, cx| this.cancel_mcp_edit(window, cx))))
                        })
                        .child(
                            Button::new("mcp-add")
                                .small()
                                .outline()
                                .when(editing.is_none(), |b| b.icon(IconName::Plus))
                                .label(add_label)
                                .on_click(cx.listener(|this, _, window, cx| this.add_mcp_server(window, cx))),
                        ),
                )
                // A remote server may want a token: its header goes along, its value to the Keychain.
                .when(remote, |el| {
                    el.child(
                        h_flex()
                            .id("mcp-header-row")
                            .test_support()
                            .w_full()
                            .gap_2()
                            .child(div().w(px(150.)).child(Input::new(&self.mcp_header_name).small()))
                            .child(div().flex_1().min_w_0().child(Input::new(&self.mcp_header_value).small()))
                            // Lines the fields up with the ones above.
                            .when(editing.is_some(), |el| el.child(div().invisible().child(Button::new("mcp-cancel-spacer").small().ghost().label("Cancel"))))
                            .child(div().invisible().child(Button::new("mcp-add-spacer").small().outline().when(editing.is_none(), |b| b.icon(IconName::Plus)).label(add_label))),
                    )
                })
                .into_any_element(),
        );
        out.push(ui::group(rows, cx));
        out.extend(self.mcp_catalog_section(cx));

        out.push(Self::heading("In your agents", cx));
        out.push(Self::note(
            "What each agent already loads by itself. Trek reads it and leaves it as it is.",
            cx,
        ));
        let ws = self.workspace.read(cx);
        let mut rows = vec![];
        if probe.is_none() {
            rows.push(
                div()
                    .id("tools-reading")
                    .test_support()
                    .py(px(16.))
                    .text_size(px(text::BODY))
                    .text_color(muted)
                    .child("Reading your agents' setup…")
                    .into_any_element(),
            );
        }
        for (agent, names) in probe
            .as_ref()
            .map(|p| p.agent_mcp.clone())
            .unwrap_or_default()
        {
            rows.push(Self::row(
                format!("{agent} MCP servers"),
                if names.is_empty() {
                    "None".to_string()
                } else {
                    names.join(", ")
                },
                div()
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(names.len().to_string()),
                cx,
            ));
        }
        for agent in [AgentId::ClaudeCode, AgentId::Codex] {
            if let Some(st) = ws.agent_status.get(&agent.key()) {
                let skills: Vec<String> = st
                    .commands
                    .iter()
                    .filter(|c| c.kind == trek_agents::CommandKind::Skill)
                    .map(|c| c.name.clone())
                    .collect();
                if !skills.is_empty() {
                    rows.push(Self::row(
                        format!("{} skills", agent.display_name()),
                        format!(
                            "Type $ in the composer to use one. {}",
                            skills
                                .iter()
                                .take(12)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(muted)
                            .child(skills.len().to_string()),
                        cx,
                    ));
                }
            }
        }
        if let Some(plugins) = probe.map(|p| p.plugins) {
            rows.push(Self::row(
                "Claude Code plugins",
                if plugins.is_empty() {
                    "None installed".to_string()
                } else {
                    plugins.join(", ")
                },
                div()
                    .font_family(mono)
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(plugins.len().to_string()),
                cx,
            ));
        }
        out.push(ui::group(rows, cx));
        out.push(
            h_flex()
                .pt_3()
                .child(
                    Button::new("tools-refresh")
                        .small()
                        .outline()
                        .loading(self.tools.loading())
                        .icon(IconName::RefreshCw)
                        .label("Check again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tools.invalidate();
                            cx.notify();
                        })),
                )
                .into_any_element(),
        );
        out
    }

    fn content(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let page = self.page(cx);
        self.probe_page(page, cx);
        let s = self.workspace.read(cx).settings.clone();
        let muted = cx.theme().muted_foreground;
        let mut out: Vec<AnyElement> = vec![];
        match page {
            SettingsPage::Project => out.extend(self.project_page(cx)),
            SettingsPage::GetSetUp => out.extend(self.get_set_up_page(cx)),
            SettingsPage::General => out.extend(self.general_page(&s, cx)),
            SettingsPage::Appearance => out.extend(self.appearance_page(&s, cx)),
            SettingsPage::Plugins => out.extend(self.plugins_page(cx)),
            SettingsPage::Notifications => out.extend(self.notifications_page(&s, cx)),
            SettingsPage::Shortcuts => out.extend(self.shortcuts_page(cx)),
            SettingsPage::Agents => out.extend(self.agents_page(cx)),
            SettingsPage::Connections => out.extend(self.connections_page(cx)),
            SettingsPage::Tools => out.extend(self.tools_page(cx)),
            #[cfg(target_os = "macos")]
            SettingsPage::Passwords => out.extend(self.passwords_page(&s, cx)),
            #[cfg(not(target_os = "macos"))]
            SettingsPage::Passwords => {}
            SettingsPage::Mobile => out.extend(self.mobile_page(&s, cx)),
            SettingsPage::Skills => out.extend(self.skills_page(cx)),
            SettingsPage::Snapshots => out.extend(self.snapshots_page(&s, cx)),
            SettingsPage::ApiKeys => out.extend(self.api_keys_page(cx)),
            SettingsPage::LocalModels => out.extend(self.local_models_page(cx)),
            SettingsPage::Permissions => out.extend(self.permissions_page(&s, cx)),
            SettingsPage::Import => {
                let ws = self.workspace.read(cx);
                let importing = ws.importing;
                let summary = ws.import_summary.clone();
                out.push(ui::group(
                    vec![
                        Self::row(
                            h_flex()
                                .gap(px(10.))
                                .child(ui::agent_logo(&AgentId::ClaudeCode, px(18.), cx))
                                .child(
                                    div()
                                        .text_size(px(text::TITLE))
                                        .font_medium()
                                        .child("Claude Code"),
                                ),
                            "~/.claude/projects",
                            self.switch("imp-claude", s.import.claude_code, |s, v| {
                                s.import.claude_code = v
                            }),
                            cx,
                        ),
                        Self::row(
                            h_flex()
                                .gap(px(10.))
                                .child(ui::agent_logo(&AgentId::Codex, px(18.), cx))
                                .child(
                                    div()
                                        .text_size(px(text::TITLE))
                                        .font_medium()
                                        .child("Codex"),
                                ),
                            "~/.codex",
                            self.switch("imp-codex", s.import.codex, |s, v| s.import.codex = v),
                            cx,
                        ),
                        Self::row(
                            h_flex()
                                .gap(px(10.))
                                .child(ui::agent_logo(&AgentId::OpenCode, px(18.), cx))
                                .child(
                                    div()
                                        .text_size(px(text::TITLE))
                                        .font_medium()
                                        .child("OpenCode"),
                                ),
                            "~/.local/share/opencode",
                            self.switch("imp-opencode", s.import.opencode, |s, v| {
                                s.import.opencode = v
                            }),
                            cx,
                        ),
                        Self::row(
                            "How far back",
                            "",
                            ui::segmented(
                                "max-age",
                                vec![
                                    (30, "30 days"),
                                    (90, "90 days"),
                                    (365, "1 year"),
                                    (0, "All"),
                                ],
                                s.import.max_age_days,
                                self.setter(|s, v| s.import.max_age_days = v),
                                cx,
                            ),
                            cx,
                        ),
                    ],
                    cx,
                ));
                out.push(
                    h_flex()
                        .pt_3()
                        .gap_3()
                        .child(
                            Button::new("import-now")
                                .small()
                                .outline()
                                .loading(importing)
                                .label("Import now")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workspace.update(cx, |ws, cx| ws.import_threads(cx))
                                })),
                        )
                        .when_some(summary, |el, s| {
                            let mut line = format!(
                                "{} Claude Code · {} Codex · {} OpenCode",
                                s.claude_code, s.codex, s.opencode
                            );
                            // Title generators, test runs and sub-agents never become threads.
                            match s.left_out.len() {
                                0 => {}
                                1 => line.push_str(" · 1 helper session left out"),
                                n => line.push_str(&format!(" · {n} helper sessions left out")),
                            }
                            el.child(
                                div()
                                    .text_size(to_rems(text::LABEL))
                                    .text_color(muted)
                                    .child(line),
                            )
                        })
                        .into_any_element(),
                );
                out.extend(self.coming_from_section(cx));
                out.extend(self.left_out_section(cx));
            }
            SettingsPage::Updates => out.extend(self.updates_page(&s, cx)),
            SettingsPage::Privacy => out.extend(self.privacy_page(cx)),
            SettingsPage::About => out.extend(self.about_page(&s, cx)),
        }
        out
    }
}

/// Ask before removing an added agent: its download goes, and its threads can't continue.
fn confirm_remove(
    ws: Entity<Workspace>,
    agent: &trek_core::registry::AddedAgent,
    window: &mut Window,
    cx: &mut App,
) {
    let (id, name) = (agent.id.clone(), agent.name.clone());
    let what = match agent.source {
        trek_core::registry::AgentSource::Registry
            if agent.distribution.as_deref() == Some("binary") =>
        {
            "Its download is deleted. "
        }
        _ => "",
    };
    let body =
        format!("{what}Its threads stay in the sidebar, and continue once it's added again.");
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (ws, id) = (ws.clone(), id.clone());
        use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
        alert
            .title(format!("Remove {name}?"))
            .description(body.clone())
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new()
                            .child(Button::new("remove-agent-cancel").outline().label("Cancel")),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("remove-agent-ok")
                                .with_variant(gpui_kit::component::button::ButtonVariant::Danger)
                                .label("Remove")
                                .on_click(move |_, _, cx| {
                                    ws.update(cx, |ws, cx| ws.remove_added_agent(&id, cx))
                                }),
                        ),
                    ),
            )
    });
}

/// Ask before deleting one of Trek's passkeys: its key goes for good, and the site still lists
/// it until it's removed there.
#[cfg(target_os = "macos")]
fn confirm_delete_passkey(
    view: WeakEntity<SettingsView>,
    passkey: &trek_passkeys::Passkey,
    window: &mut Window,
    cx: &mut App,
) {
    let (id, site, account) = (
        passkey.id.clone(),
        passkey.rp_id.clone(),
        passkey.account().to_string(),
    );
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (view, id) = (view.clone(), id.clone());
        use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
        alert
            .title(format!("Delete the passkey for {account} on {site}?"))
            .description(format!(
                "Trek can't sign you in to {site} with it again: its key is deleted from {} and can't be brought back. The account still lists the passkey until you remove it in the site's security settings.",
                crate::words::words().this_computer
            ))
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new()
                            .child(Button::new("passkey-delete-cancel").outline().label("Cancel")),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("passkey-delete-ok")
                                .with_variant(gpui_kit::component::button::ButtonVariant::Danger)
                                .label("Delete")
                                .on_click(move |_, _, cx| {
                                    let store = trek_passkeys::Store::default();
                                    if let Err(e) = trek_passkeys::delete(&store, &id) {
                                        tracing::warn!("passkeys: couldn't delete: {e}");
                                    }
                                    let _ = view.update(cx, |_, cx| cx.notify());
                                }),
                        ),
                    ),
            )
    });
}

/// When something happened, in a sentence: "just now", "3h ago", "on Sep 12".
fn relative_ago(ms: i64) -> String {
    match crate::time::relative(ms) {
        r if r == "now" => "just now".into(),
        r if r.ends_with(|c: char| c.is_ascii_alphabetic())
            && r.starts_with(|c: char| c.is_ascii_digit()) =>
        {
            format!("{r} ago")
        }
        r => format!("on {r}"),
    }
}

/// How Settings names and explains each kind of session the import leaves out.
fn left_out_rule(rule: Skip) -> (&'static str, &'static str) {
    match rule {
        Skip::Trek => (
            "Started by Trek",
            "Already in the sidebar as Trek's own threads.",
        ),
        Skip::Subagent => ("Sub-agents", "Work a sub-agent did for another thread."),
        Skip::UntouchedFork => (
            "Untouched forks",
            "Copies of a session nothing was added to. The original is imported.",
        ),
        Skip::TitleGenerator => (
            "Title generators",
            "Other apps asking an agent to name one of their threads.",
        ),
        Skip::TempDir => (
            "Temp folder runs",
            "Started by a program, or a single prompt, in a system temp folder.",
        ),
        Skip::OneShotRun => (
            "One-shot runs",
            "A single prompt run from the command line, with codex exec or opencode run.",
        ),
        Skip::NoUserMessage => (
            "Empty sessions",
            "Nothing typed and nothing answered, or only commands like /clear.",
        ),
    }
}

impl SettingsView {
    /// Sessions the last import left out, grouped by rule, each one can be brought back.
    fn left_out_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(summary) = self.workspace.read(cx).import_summary.clone() else {
            return vec![];
        };
        if summary.left_out.is_empty() {
            return vec![];
        }
        let muted = cx.theme().muted_foreground;
        let hover = cx.theme().list_active;
        let mut rows = vec![];
        for rule in Skip::ALL {
            let sessions: Vec<&ImportedThread> = summary
                .left_out
                .iter()
                .filter(|t| t.skip == Some(rule))
                .collect();
            if sessions.is_empty() {
                continue;
            }
            let open = self.left_out_open.contains(&rule);
            let (title, about) = left_out_rule(rule);
            let toggle = h_flex()
                .id(SharedString::from(format!("left-out-{}", rule.key())))
                .gap(px(6.))
                .h(px(26.))
                .px(px(8.))
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .text_size(px(text::BODY))
                .text_color(muted)
                .child(sessions.len().to_string())
                .child(
                    Icon::new(if open {
                        IconName::ChevronUp
                    } else {
                        IconName::ChevronDown
                    })
                    .xsmall(),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.left_out_open.remove(&rule) {
                        this.left_out_open.insert(rule);
                    }
                    cx.notify();
                }));
            rows.push(Self::row(title, about, toggle, cx));
            if open {
                rows.extend(sessions.into_iter().map(|t| self.left_out_row(t, cx)));
            }
        }
        vec![
            Self::heading("Left out", cx),
            Self::note(
                "Sessions that aren't your conversations don't become threads. If one was misjudged, bring it back; imports leave it in the sidebar from then on.",
                cx,
            ),
            ui::group(rows, cx),
        ]
    }

    fn left_out_row(&self, t: &ImportedThread, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let place = t
            .cwd
            .as_deref()
            .map(trek_core::paths::tildify)
            .unwrap_or_default();
        // Long temp-folder paths are cut; when it happened stays readable.
        let meta = h_flex()
            .gap(px(6.))
            .text_size(px(text::LABEL))
            .text_color(muted)
            .when(!place.is_empty(), |el| {
                el.child(div().min_w_0().truncate().child(place)).child("·")
            })
            .child(div().flex_none().child(crate::time::relative(t.updated_at)));
        let session = t.clone();
        h_flex()
            .w_full()
            .min_h(px(44.))
            .gap(px(12.))
            .py(px(8.))
            .pl(px(12.))
            .child(ui::agent_logo(
                &t.source.agent().unwrap_or(AgentId::ClaudeCode),
                px(14.),
                cx,
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .truncate()
                            .child(t.title.clone()),
                    )
                    .child(meta),
            )
            .child(
                Button::new(SharedString::from(format!(
                    "left-out-show-{}-{}",
                    t.source.key(),
                    t.native_id
                )))
                .small()
                .outline()
                .label("Show in sidebar")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.show_left_out(&session, cx))
                })),
            )
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.page(cx);
        if page == SettingsPage::Project {
            self.sync_project_name(window, cx);
        }
        if page == SettingsPage::Appearance {
            self.sync_sizes(window, cx);
        }
        // The firewall can have changed since the iPhone page was last open: read it again.
        if page == SettingsPage::Mobile && self.scrolled_page != Some(page) {
            self.firewall.invalidate();
        }
        let body = self.content(cx);
        if self
            .scrolled_page
            .replace(page)
            .is_some_and(|was| was != page)
        {
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        div()
            .id("settings-content")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                h_flex().w_full().justify_center().child(
                    v_flex()
                        .w_full()
                        .max_w(px(720.))
                        .px(px(48.))
                        .pt(px(44.))
                        .pb(px(80.))
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_semibold()
                                .child(page.label()),
                        )
                        .when(!page_blurb(page).is_empty(), |el| {
                            el.child(
                                div()
                                    .pt(px(6.))
                                    .max_w(px(560.))
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.5))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(page_blurb(page).into_owned()),
                            )
                        })
                        .child(div().h(px(28.)))
                        .children(body),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{STARTED_FOR, SettingsPage, Started, is_started, page_named};

    #[test]
    fn the_legal_note_reads_as_one_paragraph() {
        assert!(
            !super::pages::LEGAL.contains("  ") && !super::pages::LEGAL.contains('\n'),
            "{}",
            super::pages::LEGAL
        );
    }

    #[test]
    fn a_started_install_stops_counting_after_a_while() {
        let set = Started::default();
        assert!(!is_started(&set, "droid"));
        set.borrow_mut()
            .insert("droid".into(), std::time::Instant::now());
        assert!(is_started(&set, "droid"));
        let long_ago = std::time::Instant::now()
            .checked_sub(STARTED_FOR + std::time::Duration::from_secs(1))
            .expect("an hour has passed since boot");
        set.borrow_mut().insert("droid".into(), long_ago);
        assert!(!is_started(&set, "droid"));
    }

    #[test]
    fn an_install_that_ended_stops_counting_at_once() {
        use super::is_running;
        let set = Started::default();
        let mut ended = std::collections::HashMap::new();
        let before = std::time::Instant::now();
        set.borrow_mut().insert("droid".into(), before);
        assert!(is_running(&set, "droid", "curl x | sh", &ended));
        // Another command ending says nothing of this one.
        ended.insert("other".to_string(), std::time::Instant::now());
        assert!(is_running(&set, "droid", "curl x | sh", &ended));
        ended.insert("curl x | sh".to_string(), std::time::Instant::now());
        assert!(!is_running(&set, "droid", "curl x | sh", &ended));
        // Tried again after it ended: running again.
        set.borrow_mut().insert(
            "droid".into(),
            std::time::Instant::now() + std::time::Duration::from_millis(5),
        );
        assert!(is_running(&set, "droid", "curl x | sh", &ended));
    }

    #[test]
    fn pages_resolve_by_label() {
        assert_eq!(page_named("updates"), Some(SettingsPage::Updates));
        assert_eq!(page_named(" API-Keys "), Some(SettingsPage::ApiKeys));
        assert_eq!(
            page_named("agents-&-subscriptions"),
            Some(SettingsPage::Agents)
        );
        assert_eq!(page_named("nowhere"), None);
    }
}
