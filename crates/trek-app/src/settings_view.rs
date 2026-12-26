//! Settings. A nav column replaces the thread sidebar (as in Codex). Pages are flat sections of
//! hairline-separated rows: a label and one-line explanation on the left, the control on the right.

mod accounts;
pub(crate) mod app_store_connect;
mod backgrounds;
mod coming_from;
pub(crate) mod connections;
mod custom_endpoints;
mod keyboard;
pub(crate) mod link;
mod local_models;
pub(crate) mod marketplace;
pub(crate) mod password_managers;
#[cfg(any(test, feature = "test-support"))]
pub use marketplace::MISSING_FOR_TESTS;
mod mcp_family;
pub(crate) mod mcp_groups;
pub(crate) mod mcp_servers;
pub(crate) mod mobile;
mod pages;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod passwords;
mod plugins;
pub mod privacy;
pub(crate) mod rules;
mod setup;
pub mod shop;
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

use crate::fluent::{self, ControlExt as _};
use crate::icons::Mark;
use crate::palette;
use crate::scale::{radius, text, to_rems};
use crate::time::in_a_sentence;
use crate::ui;
use crate::ui::KeyboardReachable as _;
use crate::workspace::{
    Route, SettingsPage, SettingsPlace, SettingsSection, Workspace, WorkspaceEvent,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
    WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use trek_core::AgentId;
use trek_core::catalog::DIRECT_PROVIDERS;
use trek_core::detect::Availability;
use trek_core::import::{ImportedThread, Skip};
use trek_core::settings::Settings;
use trek_i18n::t;

/// What the iOS Simulator section says where there's no Mac: Windows, Linux.
fn simulator_needs_a_mac() -> String {
    format!(
        "The iOS Simulator needs macOS, so Trek doesn't offer it on {}.",
        crate::words::words().os_name
    )
}

/// The page's mark, the same one wherever what it's about turns up.
pub fn page_mark(p: SettingsPage) -> Mark {
    match p {
        SettingsPage::Project => Mark::Project,
        SettingsPage::GetSetUp => Mark::Setup,
        SettingsPage::General => Mark::General,
        SettingsPage::Appearance => Mark::Appearance,
        SettingsPage::Notifications => Mark::Notifications,
        SettingsPage::Shortcuts => Mark::Shortcuts,
        SettingsPage::Snapshots => Mark::Snapshots,
        SettingsPage::Plugins => Mark::Plugins,
        SettingsPage::Agents => Mark::Agents,
        SettingsPage::Models => Mark::Models,
        SettingsPage::Permissions => Mark::Permissions,
        SettingsPage::Skills => Mark::Skills,
        SettingsPage::Connections => Mark::Connections,
        SettingsPage::Tools => Mark::Tools,
        SettingsPage::Passwords => Mark::Passwords,
        SettingsPage::Mobile => Mark::Phone,
        SettingsPage::Import => Mark::Import,
        SettingsPage::Updates => Mark::Updates,
        SettingsPage::Privacy => Mark::Privacy,
        SettingsPage::About => Mark::About,
    }
}

pub fn page_icon(p: SettingsPage) -> Icon {
    Icon::new(page_mark(p))
}

/// The navigation's groups, each by its catalog key (`group_title` shows it).
const NAV_GROUPS: &[(&str, &[SettingsPage])] = &[
    ("settings-group-project", &[SettingsPage::Project]),
    (
        "settings-group-app",
        &[
            SettingsPage::GetSetUp,
            SettingsPage::General,
            SettingsPage::Appearance,
            SettingsPage::Notifications,
            SettingsPage::Shortcuts,
            SettingsPage::Snapshots,
            SettingsPage::Plugins,
        ],
    ),
    (
        "settings-group-agents",
        &[
            SettingsPage::Agents,
            SettingsPage::Models,
            SettingsPage::Permissions,
            SettingsPage::Skills,
            SettingsPage::Connections,
            SettingsPage::Tools,
        ],
    ),
    (
        "settings-group-your-data",
        &[
            SettingsPage::Passwords,
            SettingsPage::Mobile,
            SettingsPage::Import,
        ],
    ),
    (
        "settings-group-trek",
        &[
            SettingsPage::Updates,
            SettingsPage::Privacy,
            SettingsPage::About,
        ],
    ),
];

/// A navigation group's name, in the user's language.
fn group_title(key: &str) -> String {
    crate::i18n::text(key)
}

/// Every settings page there is on this computer, in the order the navigation lists them, Get
/// Set Up included whether or not it's listed now.
pub fn all_pages() -> impl Iterator<Item = SettingsPage> {
    NAV_GROUPS
        .iter()
        .flat_map(|(_, pages)| pages.iter().copied())
        .filter(|p| exists(*p))
}

/// The settings pages listed now, in order: the navigation's, and the command palette's.
pub fn pages(ws: &Workspace) -> impl Iterator<Item = SettingsPage> {
    let setup = ws.setup_left();
    all_pages().filter(move |p| setup || *p != SettingsPage::GetSetUp)
}

/// Whether this computer has page `p`: no App Snapshots on a Linux session that can take none
/// (neither a screenshot portal nor an X server of its own; see `Composer::snapshots_offered`).
fn exists(p: SettingsPage) -> bool {
    match p {
        SettingsPage::Snapshots => crate::composer::Composer::snapshots_offered(),
        _ => true,
    }
}

/// The place in Settings called `name`, case-insensitive with dashes for spaces: a page by its
/// label ("updates", "keyboard-shortcuts"), by the first part of one with two ("phone" for "Phone
/// & Machines"), or by a name that links, docs and scripts knew it by before it moved, which
/// lands on the part of the page that holds it now.
pub fn place_named(name: &str) -> Option<SettingsPlace> {
    let name = name.trim().to_lowercase();
    let moved: Option<SettingsPlace> = match name.as_str() {
        "api-keys" => Some(SettingsSection::ApiKeys.into()),
        "local-models" => Some(SettingsSection::LocalModels.into()),
        "custom-endpoints" => Some(SettingsSection::CustomEndpoints.into()),
        "password-managers" => Some(SettingsSection::PasswordManagers.into()),
        "passwords-&-passkeys" => Some(SettingsPage::Passwords.into()),
        "passkeys" => Some(SettingsSection::Browser.into()),
        // What the Tools page was called while it held the connections too.
        "tools-&-mcp" => Some(SettingsPage::Tools.into()),
        _ => None,
    };
    let slug = |label: &str| label.to_lowercase().replace(' ', "-");
    moved.or_else(|| {
        all_pages()
            .find(|p| slug(p.label()) == name)
            .or_else(|| {
                all_pages().find(|p| {
                    p.label()
                        .split_once(" & ")
                        .is_some_and(|(first, _)| slug(first) == name)
                })
            })
            .map(SettingsPlace::from)
    })
}

pub fn page_blurb(p: SettingsPage) -> std::borrow::Cow<'static, str> {
    blurb_key(p).map_or("".into(), |key| {
        crate::keys::localize(&crate::i18n::text(key))
            .into_owned()
            .into()
    })
}

/// A page's description line in English, whatever the language shown: search finds a page by
/// either.
pub fn page_blurb_in_english(p: SettingsPage) -> String {
    blurb_key(p).map_or(String::new(), |key| {
        crate::keys::localize(&crate::i18n::english_text(key)).into_owned()
    })
}

/// The catalog key of a page's description line, if it has one. Its text goes through
/// `keys::localize` (App Snapshots names a shortcut).
fn blurb_key(p: SettingsPage) -> Option<&'static str> {
    Some(match p {
        SettingsPage::Project | SettingsPage::About => return None,
        SettingsPage::GetSetUp => "settings-blurb-get-set-up",
        SettingsPage::General => "settings-blurb-general",
        SettingsPage::Appearance => "settings-blurb-appearance",
        SettingsPage::Notifications => "settings-blurb-notifications",
        SettingsPage::Shortcuts => "settings-blurb-shortcuts",
        SettingsPage::Snapshots => "settings-blurb-snapshots",
        SettingsPage::Plugins => "settings-blurb-plugins",
        SettingsPage::Agents => "settings-blurb-agents",
        SettingsPage::Models => "settings-blurb-models",
        SettingsPage::Permissions => "settings-blurb-permissions",
        SettingsPage::Skills => "settings-blurb-skills",
        SettingsPage::Connections => "settings-blurb-connections",
        // Windows has no iOS Simulator, so its blurb doesn't promise one; Linux has neither it
        // nor computer use.
        SettingsPage::Tools => "settings-blurb-tools",
        SettingsPage::Passwords => "settings-blurb-passwords",
        SettingsPage::Mobile => "settings-blurb-mobile",
        SettingsPage::Import => "settings-blurb-import",
        SettingsPage::Updates => "settings-blurb-updates",
        SettingsPage::Privacy => "settings-blurb-privacy",
    })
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
        // The page in front keeps its row while it's in front: Get Set Up, whose last step was
        // just done, or opened again from General.
        let listed: Vec<SettingsPage> = pages(self.workspace.read(cx)).collect();
        let groups: Vec<(&'static str, Vec<SettingsPage>)> = NAV_GROUPS
            .iter()
            .map(|(group, pages)| {
                let shown = |p: &SettingsPage| listed.contains(p) || *p == current;
                (*group, pages.iter().copied().filter(shown).collect())
            })
            .collect();
        let nav = v_flex()
            .w(px(self
                .workspace
                .read(cx)
                .sidebar_width(window.viewport_size().width.as_f32())))
            .h_full()
            .flex_none()
            .px(px(12.))
            .pt(px(4.))
            .gap(px(2.))
            .when(!self.workspace.read(cx).see_through(), |el| {
                el.bg(theme.sidebar)
            })
            .child(
                h_flex()
                    .id("settings-back")
                    .keyboard_reachable(cx)
                    .px(px(8.))
                    .h(px(28.))
                    .gap(px(8.))
                    .rounded(px(fluent::control(radius::BUTTON)))
                    .cursor_pointer()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .hover(|s| {
                        s.bg(theme.foreground.opacity(0.045))
                            .text_color(theme.foreground)
                    })
                    .child(Icon::new(IconName::ArrowLeft).size(px(15.)))
                    .child(t!("settings-back"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| ws.leave_settings(cx))
                    }))
                    .test_support(),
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
                    .children(groups.into_iter().map(|(group, pages)| {
                        v_flex()
                            .pt(px(24.))
                            .gap(px(2.))
                            .child(
                                div()
                                    .px(px(12.))
                                    .pb(px(6.))
                                    .text_size(px(text::LABEL))
                                    .font_medium()
                                    .text_color(theme.muted_foreground.opacity(0.8))
                                    .child(group_title(group)),
                            )
                            .children(pages.into_iter().map(|p| {
                                let label: &'static str = p.label();
                                let title = p.title();
                                // Agents: how many CLI updates are out (while Trek keeps checking: with checks
                                // off, what the last check found isn't fresh enough to badge).
                                let badge = (p == SettingsPage::Agents)
                                    .then(|| self.workspace.read(cx))
                                    .filter(|ws| ws.settings.updates.check_agents)
                                    .map(|ws| ws.agent_updates.pending())
                                    .filter(|n| *n > 0);
                                ui::nav_row(label, page_icon(p), title, None, p == current, cx)
                                    .test_support()
                                    .when_some(badge, |el, n| {
                                        el.child(
                                            div()
                                                .id("agents-update-count")
                                                .test_support()
                                                .px(px(6.))
                                                .rounded_control()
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

/// What the Keychain holds for a provider, as its row on Models shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SavedKey {
    /// Not read yet: the Keychain is asked off the main thread.
    Reading,
    None,
    /// Save was clicked: the Keychain is writing it.
    Saving,
    /// Remove was clicked: the Keychain is deleting it.
    Removing,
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
    /// The providers with a key when Models was opened, which its list starts with.
    keys_first: Option<Vec<&'static str>>,
    /// Every provider's row shows, not just the ones in use and the best known.
    all_api_keys: bool,
    /// The form that adds a custom endpoint or changes one, while it's open, and its fields.
    endpoint_form: Option<custom_endpoints::EndpointForm>,
    endpoint_inputs: Option<custom_endpoints::EndpointInputs>,
    /// Anthropic organization keys need a workspace id (`wrkspc_…`) with the key.
    anthropic_workspace: Entity<InputState>,
    /// A workspace id is saved, as last read or written (never read while drawing).
    anthropic_workspace_saved: bool,
    /// Connections' one field: an app to look for, or a server of the user's own to add.
    mcp_find: Entity<InputState>,
    /// The server being edited, in its details: what it runs or its address.
    mcp_command: Entity<InputState>,
    mcp_name: Entity<InputState>,
    /// A header for a remote MCP server being added or edited (shown once it has a URL); the
    /// value goes to the Keychain.
    mcp_header_name: Entity<InputState>,
    mcp_header_value: Entity<InputState>,
    /// The MCP server being edited (its name before the edit).
    mcp_editing: Option<String>,
    /// The servers typed in the field are being added: their tokens are on their way to the
    /// Keychain.
    mcp_adding: bool,
    /// The MCP server whose details (its address, its tools and their switches) show under its
    /// row.
    mcp_open: Option<String>,
    /// The connection whose tools show, in its account's details.
    mcp_tools_open: Option<String>,
    /// The apps ticked for a sign-in to a new account that's being changed, by its key.
    mcp_choosing: Option<(String, HashSet<&'static str>)>,
    /// The apps listed as connected since the page was opened: one switched off stays in its
    /// place until the user leaves.
    apps_listed: HashSet<connections::OwnApp>,
    /// The servers agents load by themselves are shown.
    agents_own_open: bool,
    /// Skills page: the last scan, filter, and new-skill fields.
    skills: Probe<Vec<trek_core::skills::Skill>>,
    skill_filter: Entity<InputState>,
    /// Settings › Passwords & Keys: what the Browser signs in with.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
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
    /// Passwords & Keys was showing when the workspace last changed.
    on_passwords: bool,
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
    /// Settings › Passwords & Keys › Your password manager: where each stands, and a step under way.
    pub(crate) managers: password_managers::ManagersRow,
    /// Settings › Connections › Payments › Link: where it stands, and a download or sign-in under way.
    pub(crate) link: link::LinkRow,
    /// Whether Shop answers, while it's on.
    pub(crate) shop: shop::ShopProbe,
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
    /// The account whose name is being edited (Settings › Agents & Subscriptions).
    renaming: Option<accounts::Renaming>,
    /// The pages' scroll, and the page it was last on: another page opens at its top, not where
    /// the last one was left.
    scroll: ScrollHandle,
    scrolled_page: Option<SettingsPage>,
    /// The section a link asked for: its heading, once laid out, brings itself to the top.
    landing: std::rc::Rc<std::cell::Cell<Option<SettingsSection>>>,
    _subscriptions: Vec<Subscription>,
}

/// Agents whose Install was handed to a terminal, and when: the button reads "Installing…" until
/// its command ends, the agent's state changes, Scan again is pressed, or `STARTED_FOR` has passed;
/// then it can be tried again. (Sign-ins are the workspace's, as a phone opens them too:
/// `Workspace::login_opened`.)
type Started = std::rc::Rc<std::cell::RefCell<HashMap<String, std::time::Instant>>>;

/// Put `text`, a secret, on the clipboard, and clear it after a minute if it's still there. (A Mac's
/// is kept from clipboard history too: `passwords::copy_concealed`.)
#[cfg(not(target_os = "macos"))]
pub(crate) fn copy_for_a_minute(text: &str, cx: &mut App) {
    let text = zeroize::Zeroizing::new(text.to_string());
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(60))
            .await;
        let read = cx.update(|cx| cx.read_from_clipboard_async());
        let now = read.await.ok().flatten().and_then(|c| c.text());
        if now.as_deref() == Some(text.as_str()) {
            cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(String::new())));
        }
    })
    .detach();
}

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
            saved_keys.insert(p.id, SavedKey::Reading);
        }
        let anthropic_workspace = cx.new(|cx| InputState::new(window, cx).placeholder("wrkspc_…"));
        Self::read_saved_keys(window, cx);
        // Apple's on-device model may have been turned on since launch: Settings asks again, so
        // the row that says why predictions are off is true as it's read.
        let ws = workspace.downgrade();
        cx.defer(move |cx| {
            let _ = ws.update(cx, |ws, cx| ws.look_for_on_device_model(false, cx));
        });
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
        let mcp_find = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search apps, or paste a server's address")
        });
        let mcp_command = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Its address, or the command to run")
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
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let passwords = passwords::Page::new(window, cx);
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        subs.push(cx.observe(passwords.search(), |_, _, cx| cx.notify()));
        // The Browser's ad blocker: an import or a compile under way, done, or failed.
        let adblock = crate::panels::browser_adblock::AdBlocker::get(cx);
        subs.push(cx.observe(&adblock, |_, _, cx| cx.notify()));
        // What's typed finds apps, or shows the fields a server of the user's own needs.
        for input in [&mcp_find, &mcp_command] {
            subs.push(cx.observe(input, |_, _, cx| cx.notify()));
        }
        // Return adds (or saves) the server, or opens the app the field finds.
        for input in [&mcp_find, &mcp_name, &mcp_command, &mcp_header_value] {
            let finds = input == &mcp_find;
            subs.push(cx.subscribe_in(
                input,
                window,
                move |this: &mut Self,
                      _,
                      event: &gpui_kit::component::input::InputEvent,
                      window,
                      cx| {
                    if !matches!(
                        event,
                        gpui_kit::component::input::InputEvent::PressEnter { .. }
                    ) {
                    } else if finds {
                        this.find_entered(window, cx);
                    } else {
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
            if route != Route::Settings(SettingsPage::Connections) {
                this.apps_listed.clear();
            }
            if route != Route::Settings(SettingsPage::Snapshots) {
                this.snapshots.invalidate();
            }
            if route != Route::Settings(SettingsPage::Models) {
                this.local.invalidate();
                this.keys_first = None;
            }
            if route != Route::Settings(SettingsPage::Project) {
                this.icon_file.invalidate();
            }
            // Leaving the page hides a shown password and drops an edit under way.
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            if route != Route::Settings(SettingsPage::Passwords) {
                this.passwords.leave();
            }
            // Arriving there, its log is read afresh: once, not at each change while it shows.
            let passwords = route == Route::Settings(SettingsPage::Passwords);
            if passwords && !this.on_passwords {
                ws.update(cx, |ws, _| ws.logs_doubtful());
            }
            this.on_passwords = passwords;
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
            keys_first: None,
            all_api_keys: false,
            endpoint_form: None,
            endpoint_inputs: None,
            anthropic_workspace_saved: false,
            anthropic_workspace,
            mcp_find,
            mcp_command,
            mcp_name,
            mcp_header_name,
            mcp_header_value,
            mcp_editing: None,
            mcp_adding: false,
            mcp_open: None,
            mcp_tools_open: None,
            mcp_choosing: None,
            apps_listed: HashSet::new(),
            agents_own_open: false,
            resume_message,
            project_name,
            project_name_for: None,
            worktree_copy,
            action_name,
            action_command,
            skills: Probe::default(),
            skill_filter,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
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
            on_passwords: false,
            secret_scan: Probe::default(),
            unlocking_secrets: false,
            figma_desktop: Probe::default(),
            paper_watch: None,
            paper_sheet: false,
            asc: Default::default(),
            managers: Default::default(),
            link: Default::default(),
            shop: Default::default(),
            paper_by_hand: false,
            paper: Probe::default(),
            snapshots: Probe::default(),
            local: Probe::default(),
            icon_file: Probe::default(),
            firewall: Probe::default(),
            pair_in_browser: !crate::words::is_mac(),
            data_dir: trek_core::paths::data_dir(),
            installing_agents: Started::default(),
            renaming: None,
            scroll: ScrollHandle::new(),
            scrolled_page: None,
            landing: Default::default(),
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
                self.scan_locked_secrets(cx);
                self.workspace.update(cx, |ws, cx| ws.find_out_accounts(cx));
            }
            SettingsPage::Passwords => self.probe_password_managers(cx),
            SettingsPage::Agents => self.scan_locked_secrets(cx),
            SettingsPage::Models => {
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
            // A control that would leave its words less than a few to a line goes below them.
            .flex_wrap()
            .gap_x(px(32.))
            .gap_y(px(8.))
            .py(px(12.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(140.))
                    .gap(px(2.))
                    .child(div().text_size(px(text::BODY)).font_medium().child(title))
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
            .child(div().flex_none().max_w_full().child(control));
        match name {
            Some(name) => row
                .id(SharedString::from(format!("setting-row-{name}")))
                .test_support()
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
        let blocker = AdBlocker::get(cx);
        let blocker = blocker.read(cx);
        let (imported, busy, error) = (
            blocker.imported.clone(),
            blocker.busy.clone(),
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
            "Block ads with your own copy of uBlock Origin: pick its folder. It works until Edge \
             drops Manifest V2 extensions, planned for 2027."
        } else if crate::words::is_linux() {
            "Block ads with your own copy of uBlock Origin: pick its folder."
        } else {
            "Block ads with your own copy of uBlock Origin: pick its folder, or a .zip or .crx of it."
        };
        let extra = match (&busy, &error) {
            (Some(busy), _) => Some(status(busy.clone(), false)),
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
                    ws.leave_settings(cx);
                    cx.emit(WorkspaceEvent::OpenInBrowser(ext::PAGE_URL.to_string()))
                })
            });
        Some(Self::row("Extensions", ext::settings_summary(), open, cx))
    }

    /// Tools › Browser: whether Trek's Browser makes and uses passkeys of its own (macOS).
    fn passkeys_row(&self, s: &Settings, cx: &mut Context<Self>) -> Option<AnyElement> {
        #[cfg(target_os = "macos")]
        {
            Some(Self::row(
                "Passkeys made in Trek",
                "Sign in with passkeys you make in Trek's Browser, behind Touch ID. Apple lets only approved web browsers use the ones in Apple Passwords. Applies to new tabs.",
                self.switch("browser-passkeys", !s.browser.passkeys_off, |s, v| {
                    s.browser.passkeys_off = !v;
                    crate::panels::browser::set_passkeys(v);
                }),
                cx,
            ))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (s, cx);
            None
        }
    }

    /// Passwords & Keys › Passkeys (macOS): the ones made in Trek's Browser, each with where its
    /// key is and a Delete. No passkeys, no section.
    #[cfg(target_os = "macos")]
    fn passkeys_section(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let kept = match trek_passkeys::Store::default().list() {
            Ok(kept) if kept.is_empty() => return vec![],
            Ok(kept) => kept,
            Err(why) => {
                return vec![
                    self.section(None, "Passkeys", "", cx),
                    div()
                        .id("passkeys-error")
                        .text_size(px(text::BODY))
                        .text_color(cx.theme().red)
                        .child(why.shown().into_owned())
                        .into_any_element(),
                ];
            }
        };
        let rows = kept
            .into_iter()
            .enumerate()
            .map(|(ix, passkey)| {
                let mut about = vec![
                    passkey.account().to_string(),
                    t!(
                        "passwords-added",
                        when = in_a_sentence(passkey.created as i64 * 1000)
                    ),
                ];
                if let Some(used) = passkey.last_used {
                    about.push(t!(
                        "settings-passkeys-used",
                        when = in_a_sentence(used as i64 * 1000)
                    ));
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
                Self::row(site, about.join(" · "), delete, cx)
            })
            .collect();
        vec![
            self.section(
                None,
                "Passkeys",
                "Made in Trek's Browser, which signs you in with them.",
                cx,
            ),
            ui::group(rows, cx),
        ]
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
            .pt(px(32.))
            .pb(px(12.))
            .text_size(px(text::TITLE))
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
            .pb(px(12.))
            .text_size(px(text::TITLE))
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(text.to_string())
            .into_any_element()
    }

    /// A section's heading with a line on what it's for, if it needs one. `place`: what a link
    /// to it names (`SettingsSection`), which scrolls the page to here.
    fn section(
        &self,
        place: Option<SettingsSection>,
        title: &str,
        about: &str,
        cx: &App,
    ) -> AnyElement {
        self.section_below(px(36.), place, title, about, cx)
    }

    /// A page's first section: no room above it for a section before.
    fn first_section(
        &self,
        place: Option<SettingsSection>,
        title: &str,
        about: &str,
        cx: &App,
    ) -> AnyElement {
        self.section_below(px(0.), place, title, about, cx)
    }

    fn section_below(
        &self,
        above: Pixels,
        place: Option<SettingsSection>,
        title: &str,
        about: &str,
        cx: &App,
    ) -> AnyElement {
        #[cfg(any(test, feature = "test-support"))]
        {
            shown::text(title);
            shown::text(about);
        }
        let theme = cx.theme();
        let (landing, scroll) = (self.landing.clone(), self.scroll.clone());
        div()
            .relative()
            .pt(above)
            .pb(px(if about.is_empty() { 8. } else { 12. }))
            .text_size(px(text::BODY))
            .child(
                div()
                    .text_size(px(text::TITLE))
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(title.to_string()),
            )
            .when(!about.is_empty(), |el| {
                el.child(
                    div()
                        .pt(px(4.))
                        .max_w(px(560.))
                        .line_height(relative(1.5))
                        .text_color(theme.muted_foreground)
                        .child(about.to_string()),
                )
            })
            .when_some(place, |el, place| {
                el.child(
                    canvas(
                        move |bounds, window, _| {
                            if landing.get() != Some(place) {
                                return;
                            }
                            landing.set(None);
                            let down = bounds.top() - scroll.bounds().top() - scroll.offset().y;
                            // Already in the page's first screen: its top says where one is.
                            let to = if down < scroll.bounds().size.height * 0.4 {
                                px(0.)
                            } else {
                                down
                            };
                            scroll.set_offset(point(px(0.), -to));
                            window.request_animation_frame();
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
            })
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
            .gap(px(6.))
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
            .gap(px(8.))
            .child(div().flex_none().child(ui::agent_logo(agent, px(22.), cx)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(text::BODY))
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
            let is_signing = self.workspace.read(cx).authenticating_agents.contains(&key)
                || setup.is_some_and(|s| self.workspace.read(cx).login_open(&key, Some(s.login)));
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
                                let cmd = cmd.clone();
                                this.workspace.update(cx, |ws, cx| {
                                    ws.login_opened(&k_sign, cx);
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
        // Updates to install come first; otherwise the setting waits at the end, after the agents
        // and what adds one.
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
        let mut last = vec![];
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
            last = updates;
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
                            crate::assets::Lucide::RefreshCw
                        } else {
                            crate::assets::Lucide::Download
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
                            this.workspace.update(cx, |ws, cx| {
                                ws.login_over(None);
                                ws.detect_agents(cx)
                            })
                        })),
                )
                .into_any_element(),
        );
        out.extend(last);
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
            &in_a_sentence(u.checked_at),
        );
        let description = t!(
            "settings-agent-updates-note",
            manager = t!("platform-package-manager"),
            last = last
        );
        let controls = h_flex()
            .gap(px(8.))
            .child(
                Button::new("check-agent-updates")
                    .small()
                    .outline()
                    .loading(checking)
                    .label(t!("settings-check-now"))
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
                .pb(px(12.))
                .text_size(px(text::BODY))
                .font_semibold()
                .child("Agent updates")
                .into_any_element()
        } else {
            Self::heading("Agent updates", cx)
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

    /// Add the server in Connections' field: a command line (with any `KEY=value` before it), a
    /// remote server's URL with an optional header, or a pasted JSON config or `claude mcp add`
    /// line, which may hold several servers. Tokens go to the Keychain, and each new server is
    /// checked. While a server is being edited, it's replaced instead, by what's in its details.
    /// What's typed stays until it's saved.
    fn add_mcp_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use trek_core::settings::McpHeader;
        if self.mcp_is_saving(cx) {
            return;
        }
        let name = self.mcp_name.read(cx).value().trim().to_string();
        let text = match self.mcp_editing {
            Some(_) => self.mcp_command.read(cx).value().to_string(),
            None => self.mcp_find.read(cx).value().to_string(),
        };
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
            let name = server.name.clone();
            let workspace = self.workspace.clone();
            let saved = workspace.update(cx, |ws, cx| ws.change_mcp_server(&was, server, cx));
            cx.spawn_in(window, async move |this, cx| {
                let saved = saved.await;
                if let Err(e) = &saved {
                    notes = vec![format!("Not saved: {e}.")];
                }
                let _ = cx.update(|window, cx| {
                    for note in notes {
                        crate::toast::push(window, SharedString::from(note), cx);
                    }
                    if saved.is_ok() {
                        workspace.update(cx, |ws, cx| ws.check_mcp_server(&name, cx));
                    }
                });
                let _ = this.update_in(cx, |this, window, cx| {
                    cx.notify();
                    if saved.is_err() {
                        return;
                    }
                    // Saved under another name, its details stay open.
                    if this.mcp_open.as_ref() == Some(&was) {
                        this.mcp_open = Some(name);
                    }
                    if this.mcp_editing.as_ref() == Some(&was) {
                        this.cancel_mcp_edit(window, cx);
                    }
                });
            })
            .detach();
            return cx.notify();
        }
        let mut taken: HashSet<String> = (self.workspace.read(cx).mcp_servers_and_saving())
            .into_iter()
            .map(|m| m.name)
            .collect();
        let (servers, skipped): (Vec<_>, Vec<_>) = servers
            .into_iter()
            .partition(|s| taken.insert(s.name.clone()));
        if !skipped.is_empty() {
            let why = if skipped.len() == 1 {
                "there's already a server by that name"
            } else {
                "there are already servers by those names"
            };
            let names: Vec<String> = skipped.into_iter().map(|s| s.name).collect();
            notes.insert(
                0,
                format!(
                    "Skipped {}: {why}. Edit or remove it to change it.",
                    names.join(", ")
                ),
            );
        }
        let workspace = self.workspace.clone();
        let saving: Vec<_> = servers
            .into_iter()
            .map(|server| {
                let name = server.name.clone();
                let saved = workspace.update(cx, |ws, cx| ws.add_mcp_server(server, cx));
                (name, saved)
            })
            .collect();
        self.mcp_adding = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let mut added = vec![];
            for (name, saved) in saving {
                match saved.await {
                    Ok(()) => added.push(name),
                    Err(e) => notes.push(format!("{name} wasn't added: {e}.")),
                }
            }
            if added.len() > 1 {
                notes.insert(
                    0,
                    format!("Added {} servers: {}.", added.len(), added.join(", ")),
                );
            }
            let _ = cx.update(|window, cx| {
                for note in notes {
                    crate::toast::push(window, SharedString::from(note), cx);
                }
                // Each one is tried straight away, so a missing token or a typo shows now, not
                // mid-task.
                workspace.update(cx, |ws, cx| {
                    for name in &added {
                        ws.check_mcp_server(name, cx);
                    }
                });
            });
            let _ = this.update_in(cx, |this, window, cx| {
                this.mcp_adding = false;
                cx.notify();
                // Another typed meanwhile stays.
                if added.is_empty() || this.mcp_find.read(cx).value() != text {
                    return;
                }
                for input in [
                    &this.mcp_find,
                    &this.mcp_name,
                    &this.mcp_header_name,
                    &this.mcp_header_value,
                ] {
                    input.update(cx, |s, cx| s.set_value("", window, cx));
                }
            });
        })
        .detach();
    }

    /// What's in the field, or in the details of the server being edited, is on its way to the
    /// Keychain and the settings.
    fn mcp_is_saving(&self, cx: &App) -> bool {
        match &self.mcp_editing {
            Some(name) => self.workspace.read(cx).mcp_server_saving(name),
            None => self.mcp_adding,
        }
    }

    /// Edit server `name`, in its details: its command line with its environment in front (saved
    /// values shown as …, kept unless typed over), or its URL.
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
        self.mcp_open = Some(server.name.clone());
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
                package_line.map_or_else(|| t!("platform-package-manager"), str::to_string)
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
                .icon(crate::assets::Lucide::Download)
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
                &format!("A small floating picture of the window an agent works in, live, with Stop. Fold it to a pill or put it away; bring it back from the {}.", t!("platform-tray").to_lowercase()),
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
                    .icon(crate::assets::Lucide::Download)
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
        out.push(self.section(Some(SettingsSection::Browser), "Browser", "", cx));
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
            .chain(self.passkeys_row(&s, cx))
            .chain(self.extensions_row(cx))
            .collect(),
            cx,
        ));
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
                    t!("platform-video-watcher-note"),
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
            SettingsPage::Passwords => out.extend(self.passwords_page(&s, cx)),
            SettingsPage::Mobile => out.extend(self.mobile_page(&s, cx)),
            SettingsPage::Skills => out.extend(self.skills_page(cx)),
            SettingsPage::Snapshots => out.extend(self.snapshots_page(&s, cx)),
            SettingsPage::Models => {
                out.extend(self.api_keys_section(cx));
                out.extend(self.local_models_section(cx));
                out.extend(self.custom_endpoints_section(cx));
            }
            SettingsPage::Permissions => out.extend(self.permissions_page(&s, cx)),
            SettingsPage::Import => {
                let ws = self.workspace.read(cx);
                let importing = ws.importing;
                let summary = ws.import_summary.clone();
                out.push(ui::group(
                    vec![
                        Self::row(
                            h_flex()
                                .gap(px(8.))
                                .child(ui::agent_logo(&AgentId::ClaudeCode, px(18.), cx))
                                .child(
                                    div()
                                        .text_size(px(text::BODY))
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
                                .gap(px(8.))
                                .child(ui::agent_logo(&AgentId::Codex, px(18.), cx))
                                .child(
                                    div().text_size(px(text::BODY)).font_medium().child("Codex"),
                                ),
                            "~/.codex",
                            self.switch("imp-codex", s.import.codex, |s, v| s.import.codex = v),
                            cx,
                        ),
                        Self::row(
                            h_flex()
                                .gap(px(8.))
                                .child(ui::agent_logo(&AgentId::OpenCode, px(18.), cx))
                                .child(
                                    div()
                                        .text_size(px(text::BODY))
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
                        DialogClose::new().child(
                            Button::new("remove-agent-cancel")
                                .small()
                                .ghost()
                                .label("Cancel"),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("remove-agent-ok")
                                .small()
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
                            .child(Button::new("passkey-delete-cancel").small().ghost().label("Cancel")),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("passkey-delete-ok").small()
                                .with_variant(gpui_kit::component::button::ButtonVariant::Danger)
                                .label("Delete")
                                .on_click(move |_, _, cx| {
                                    let id = id.clone();
                                    // Its key may be in the Keychain, which can take seconds.
                                    let gone = cx.background_spawn(async move {
                                        let store = trek_passkeys::Store::default();
                                        trek_passkeys::delete(&store, &id)
                                    });
                                    let _ = view.update(cx, |_, cx| {
                                        cx.spawn(async move |this, cx| {
                                            if let Err(e) = gone.await {
                                                tracing::warn!("passkeys: couldn't delete: {e}");
                                            }
                                            let _ = this.update(cx, |_, cx| cx.notify());
                                        })
                                        .detach();
                                    });
                                }),
                        ),
                    ),
            )
    });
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
                .h(px(28.))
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
            self.landing.set(None);
        }
        // Only a look at what's asked for: nothing else on the workspace changes.
        if let Some(asked) = self
            .workspace
            .update(cx, |ws, _| ws.settings_section.take())
        {
            self.landing.set(Some(asked));
        }
        let blurb = if page == SettingsPage::Updates && self.workspace.read(cx).updates_by_hand() {
            t!("settings-blurb-updates-by-hand")
        } else {
            page_blurb(page).into_owned()
        };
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
                        .px(px(48.)) // scale: ok, the page's own margins
                        .pt(px(44.)) // scale: ok, the page's own margins
                        .pb(px(80.)) // scale: ok, the page's own margins
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_semibold()
                                .child(page.title()),
                        )
                        .when(!blurb.is_empty(), |el| {
                            el.child(
                                div()
                                    .pt(px(6.))
                                    .max_w(px(560.))
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.5))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(blurb),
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
    use super::{STARTED_FOR, SettingsPage, SettingsSection, Started, is_running, place_named};
    use crate::workspace::SettingsPlace;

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
        let ended = std::collections::HashMap::new();
        assert!(!is_running(&set, "droid", "curl x | sh", &ended));
        set.borrow_mut()
            .insert("droid".into(), std::time::Instant::now());
        assert!(is_running(&set, "droid", "curl x | sh", &ended));
        let long_ago = std::time::Instant::now()
            .checked_sub(STARTED_FOR + std::time::Duration::from_secs(1))
            .expect("an hour has passed since boot");
        set.borrow_mut().insert("droid".into(), long_ago);
        assert!(!is_running(&set, "droid", "curl x | sh", &ended));
    }

    #[test]
    fn an_install_that_ended_stops_counting_at_once() {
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
        let page = |name: &str| place_named(name).map(|p| (p.page, p.section));
        assert_eq!(page("updates"), Some((SettingsPage::Updates, None)));
        assert_eq!(page(" Models "), Some((SettingsPage::Models, None)));
        assert_eq!(page("passwords"), Some((SettingsPage::Passwords, None)));
        assert_eq!(page("phone"), Some((SettingsPage::Mobile, None)));
        assert_eq!(
            page("agents-&-subscriptions"),
            Some((SettingsPage::Agents, None))
        );
        assert_eq!(page("nowhere"), None);
        // Every page by its own name, the one that leaves the list included.
        for p in super::all_pages() {
            let name = p.label().to_lowercase().replace(' ', "-");
            assert_eq!(page(&name), Some((p, None)), "{name}");
        }
    }

    /// Each page's description line is in the catalog (it's asked for by key, not by `t!`).
    #[test]
    fn every_page_description_is_in_english() {
        for page in super::all_pages() {
            if let Some(key) = super::blurb_key(page) {
                assert_ne!(
                    trek_i18n::english_text(key),
                    key,
                    "{key} isn't in the catalog"
                );
                assert!(!super::page_blurb_in_english(page).is_empty());
            }
        }
    }

    /// Each navigation group's name is in the catalog (it's asked for by key, not by `t!`).
    #[test]
    fn every_group_has_a_name_in_english() {
        for (key, _) in super::NAV_GROUPS {
            assert_ne!(
                trek_i18n::english_text(key),
                *key,
                "{key} isn't in the catalog"
            );
        }
    }

    /// One idea, one icon: no two pages of the list share one, nor does one share the icon of
    /// what the sidebar holds.
    #[test]
    fn every_page_in_the_list_has_an_icon_of_its_own() {
        use crate::icons::Mark;
        use gpui_kit::component::IconNamed as _;
        let pages: Vec<SettingsPage> = super::NAV_GROUPS
            .iter()
            .flat_map(|(_, pages)| pages.iter().copied())
            .collect();
        assert_eq!(pages.len(), 20, "19, and Get Set Up until it's done");
        let mut seen = std::collections::HashMap::new();
        let sidebar = [
            Mark::NewThread,
            Mark::Basecamp,
            Mark::Notes,
            Mark::Study,
            Mark::Bots,
        ];
        for (what, mark) in sidebar
            .into_iter()
            .map(|m| (format!("{m:?} in the sidebar"), m))
            .chain(
                pages
                    .into_iter()
                    .map(|p| (p.label().to_string(), super::page_mark(p))),
            )
        {
            let icon = mark.path().to_string();
            if let Some(other) = seen.insert(icon.clone(), what.clone()) {
                panic!("{what} and {other} are both {icon}");
            }
        }
    }

    /// What a page was called before it moved lands on the part that holds it now: links, docs
    /// and the phone still say these.
    #[test]
    fn old_names_land_on_the_part_that_moved() {
        for (name, page, section) in [
            (
                "api-keys",
                SettingsPage::Models,
                Some(SettingsSection::ApiKeys),
            ),
            (
                "Local-Models",
                SettingsPage::Models,
                Some(SettingsSection::LocalModels),
            ),
            (
                "password-managers",
                SettingsPage::Passwords,
                Some(SettingsSection::PasswordManagers),
            ),
            ("passwords-&-passkeys", SettingsPage::Passwords, None),
            (
                "passkeys",
                SettingsPage::Tools,
                Some(SettingsSection::Browser),
            ),
            ("tools-&-mcp", SettingsPage::Tools, None),
        ] {
            assert_eq!(
                place_named(name),
                Some(SettingsPlace { page, section }),
                "{name}"
            );
        }
    }
}
