//! User settings, persisted as TOML. API keys live in the OS keychain, never in this file.

use crate::types::{Effort, HandHolding};
use serde::{Deserialize, Serialize};
use trek_i18n::{Said, said};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub general: General,
    pub appearance: Appearance,
    pub inbox: Inbox,
    pub permissions: Permissions,
    pub import: Import,
    pub updates: Updates,
    pub notifications: Notifications,
    pub onboarding: Onboarding,
    /// Providers the user enabled for direct API use (keys are in the keychain).
    pub api_providers: Vec<String>,
    /// Custom OpenAI-compatible endpoints.
    pub custom_endpoints: Vec<CustomEndpoint>,
    /// ACP agents the user added: from the ACP Registry, or a command of their own.
    pub added_agents: Vec<crate::registry::AddedAgent>,
    /// Logins of Claude Code and Codex beyond the user's normal one (`accounts`). None for most.
    pub accounts: Vec<crate::accounts::Account>,
    /// Folders the user added explicitly (always shown as projects).
    pub user_projects: Vec<String>,
    /// Installed agents the user switched off (`AgentId::key()`).
    pub disabled_agents: Vec<String>,
    pub tools: Tools,
    pub snapshots: Snapshots,
    pub layout: Layout,
    /// Per-project preferences, keyed by the project's folder path.
    pub projects: std::collections::BTreeMap<String, ProjectPrefs>,
    /// Projects removed from Trek (paths); adding the folder again brings one back.
    pub hidden_projects: Vec<String>,
    /// IDE mode: folders and loose files it opened recently.
    pub ide: Ide,
    /// Trek on your iPhone (Settings › Phone).
    pub mobile: Mobile,
    /// The sidebar's Usage card.
    pub usage: Usage,
    /// The built-in terminal panel.
    pub terminal: Terminal,
    /// The tools panel's Browser.
    pub browser: Browser,
    /// Password managers and Trek's own secrets, for agents to use by reference (Settings ›
    /// Connections, `crate::secrets`).
    pub secrets: Secrets,
    /// Payment connections: Link (Settings › Connections, `crate::payments`).
    pub payments: Payments,
    /// Keyboard shortcuts the user changed (Settings › Keyboard Shortcuts).
    #[serde(skip_serializing_if = "Keys::is_empty")]
    pub keys: Keys,
    /// What `load` couldn't read, and whether `save` may write the file.
    #[serde(skip)]
    pub guard: SaveGuard,
}

/// Kept alongside loaded settings: values from the file this build couldn't read (written back
/// unchanged on save), and whether saving is refused because the file couldn't be read at all.
/// Never part of a comparison.
#[derive(Debug, Clone, Default)]
pub struct SaveGuard {
    /// Why saves are refused, if they are.
    blocked: Option<String>,
    /// Values dropped on load: their path, the file's raw value, and what the default in their
    /// place serialized as when loaded.
    kept: Vec<(Vec<String>, toml::Value, Option<toml::Value>)>,
    /// What the file says of permissions where Trek didn't write it: not in force, and what
    /// `save` writes, until the owner decides (`crate::seal`).
    pub aside: Option<crate::seal::facts::Permissions>,
}

impl PartialEq for SaveGuard {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl SaveGuard {
    /// Refuse every save from now on, for `why`.
    pub fn block(&mut self, why: impl Into<String>) {
        self.blocked = Some(why.into());
    }

    pub fn blocked(&self) -> Option<&str> {
        self.blocked.as_deref()
    }
}

/// What went wrong reading the settings file, for a toast at launch.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadProblem {
    /// A copy of the file as it was, if one could be made.
    pub backup: Option<std::path::PathBuf>,
    /// Settings that couldn't be read (dotted paths): back at their defaults, and their values
    /// written back unchanged unless the user changes them.
    pub dropped: Vec<String>,
    /// The file isn't TOML at all: Trek runs on defaults and won't save over it.
    pub unreadable: bool,
    pub error: String,
}

impl LoadProblem {
    pub fn message(&self) -> Said {
        let said = if self.unreadable {
            said!(
                "launch-settings-unreadable",
                why = self.error.lines().next().unwrap_or("not TOML").trim()
            )
        } else {
            said!(
                "launch-settings-dropped",
                settings = (self.dropped.iter().take(4).cloned())
                    .collect::<Vec<_>>()
                    .join(", "),
                more = self.dropped.len().saturating_sub(4)
            )
        };
        match &self.backup {
            Some(b) => said.and(
                " ",
                said!("launch-settings-copy", path = crate::paths::tildify(b)),
            ),
            None => said,
        }
    }
}

/// The phone server: off until the user turns it on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mobile {
    pub enabled: bool,
    pub port: u16,
    /// Which of this Mac's addresses the pairing code points phones at.
    pub reach: Reach,
    /// Notifications on the phone, through ntfy (its free app and server): a thread needs you,
    /// finished or failed.
    pub push: bool,
    /// The ntfy server (`https://ntfy.sh`, or one of your own).
    pub push_server: String,
    /// The topic notifications go to: a long random name, as anyone who knows it can read them.
    /// Made when push is first turned on.
    pub push_topic: String,
    pub push_when: PushWhen,
    /// Notifications name the thread and its project. Off, they say only that a thread needs
    /// you, finished or failed: the ntfy server (someone else's, unless it's your own) reads
    /// whatever is sent through it.
    pub push_names: bool,
    /// The phone may allow a kind of request for the rest of a session, not just the one asked.
    /// Off, only this Mac can: Trek can't check from here who is holding the phone.
    pub session_approvals: bool,
    /// The phone may write permission rules (add or remove one, or "Always allow…" from an
    /// approval card). A rule outlasts the request it came from, so off, only this Mac can.
    pub phone_rules: bool,
    /// The web remote too (`trek_remote::web`): an Android phone pairs and connects from its
    /// browser, over UDP at the same port (an iPhone or iPad is pointed to the iPhone app: see
    /// docs/MOBILE.md, "Who it's for"). On with the phone server.
    pub web: bool,
    /// Agents on other computers paired with this one may start threads here and send them
    /// messages (`start_thread` with `machine`). Off until the user turns it on, on this
    /// computer: pairing a computer doesn't let its agents in.
    pub agent_threads: bool,
    /// While plugged in, this computer's sleep is held off for the devices paired with it, screen
    /// off or not. Off until the user turns it on.
    pub stay_reachable: bool,
}

impl Default for Mobile {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 7420,
            reach: Reach::Wifi,
            push: false,
            push_server: "https://ntfy.sh".into(),
            push_topic: String::new(),
            push_when: PushWhen::Away,
            push_names: false,
            session_approvals: false,
            phone_rules: false,
            web: true,
            agent_threads: false,
            stay_reachable: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PushWhen {
    /// Only while you're away from the Mac: no keyboard or mouse for two minutes, or the screen
    /// is locked.
    Away,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reach {
    /// The Mac's address on the local network: the phone on the same Wi-Fi.
    Wifi,
    /// The Mac's Tailscale address: the phone anywhere on the tailnet.
    Tailscale,
}

/// A command a project can run from the title bar (build, test, dev server…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectAction {
    pub name: String,
    pub command: String,
}

/// What new threads in a project start with, its icon, and its actions. `None` = Trek's default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectPrefs {
    /// `lucide:<name>` or `file:<path>`; `None` shows the two-letter monogram.
    pub icon: Option<String>,
    /// The project's colour, as a hue in degrees (0–359): its badge and folder icons. `None`
    /// picks one from the name.
    pub color: Option<u16>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub hand_holding: Option<HandHolding>,
    pub actions: Vec<ProjectAction>,
    /// Where new threads run (git projects).
    pub run_in: RunIn,
    /// Files and folders new worktrees get a copy of from the project folder (paths relative to
    /// it): ignored ones a fresh checkout lacks, such as `.env`.
    pub worktree_copy: Vec<String>,
    /// The project's verification skill, once it has one (`crate::verification`).
    pub verification: Option<Verification>,
    /// The skill Trek last recorded, while it's gone from the project folder (a branch without it
    /// checked out): when it comes back, so do the user's choices for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_away: Option<Verification>,
    /// The paired machine new threads start on (its host id, `machines.json`), from the composer's
    /// "On this Mac ▾"; `None` is this computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// A pull request's failing checks go back to the thread that opened it without asking, up to
    /// two tries per pull request. Off unless turned on: each try is a turn someone pays for.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub send_failed_checks: bool,
}

/// Where a project's verification skill lives and how it's kept up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Verification {
    /// The skill's folder.
    pub skill: String,
    /// Its name, as agents know it.
    pub name: String,
    /// How to run its CLI from the project folder, as the skill says.
    pub cli: Option<String>,
    /// When it was last maintained (ms): a Maintain run Trek saw finish, or a commit that changed it.
    pub maintained_at: Option<i64>,
    /// Remind the user once it's a week old.
    pub remind_weekly: bool,
    /// When the last reminder was given (ms).
    pub reminded_at: Option<i64>,
}

impl Default for ProjectPrefs {
    fn default() -> Self {
        Self {
            icon: None,
            color: None,
            agent: None,
            model: None,
            effort: None,
            hand_holding: None,
            actions: vec![],
            run_in: RunIn::Local,
            worktree_copy: crate::worktree::default_copy(),
            verification: None,
            verification_away: None,
            machine: None,
            send_failed_checks: false,
        }
    }
}

/// Where a thread runs: in the project folder, or in a worktree of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunIn {
    #[default]
    Local,
    Worktree,
}

impl ProjectPrefs {
    pub fn is_empty(&self) -> bool {
        *self == ProjectPrefs::default()
    }
}

/// Window layout the user adjusted by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// Width of the left sidebar, in points: the last width the user left it at. It stays while
    /// the sidebar is folded away, so showing it again brings it back as it was.
    pub sidebar_width: f32,
    /// Width of the right tools panel, in points.
    pub right_panel_width: f32,
    /// Height of the terminal docked under the chat, in points.
    pub terminal_height: f32,
    /// Whether the chat's terminal dock is shown (it comes back as it was left).
    pub terminal_open: bool,
    /// The tools panel is open beside a board of designs, where the board's thread is its first
    /// tool. Elsewhere it opens closed.
    pub design_panel_open: bool,
    /// Whether the hub (the title bar's overview) is pinned open at the window's right edge: on
    /// until its button hides it, and it comes back as it was left.
    pub hub_open: bool,
    /// Two threads side by side in the main window, as they were left. `None`: one thread.
    pub split: Option<SplitLayout>,
}

/// Which two threads share the main window, and how (`Layout::split`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitLayout {
    pub left: String,
    pub right: String,
    /// The right pane had the focus.
    pub right_focused: bool,
    /// The left pane's share of the width.
    pub ratio: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            right_panel_width: DEFAULT_RIGHT_PANEL_WIDTH,
            terminal_height: DEFAULT_TERMINAL_HEIGHT,
            terminal_open: false,
            design_panel_open: false,
            hub_open: true,
            split: None,
        }
    }
}

pub const DEFAULT_RIGHT_PANEL_WIDTH: f32 = 440.;
/// The sidebar as it opens, and what a double-click on its edge puts it back to.
pub const DEFAULT_SIDEBAR_WIDTH: f32 = 272.;
/// The narrowest the sidebar is drawn: its rows, counts and the foot still fit.
pub const MIN_SIDEBAR_WIDTH: f32 = 208.;
/// The widest it is drawn, whatever the window.
pub const MAX_SIDEBAR_WIDTH: f32 = 480.;
/// Dragged narrower than this, the sidebar folds away (as the toggle does).
pub const SIDEBAR_SNAP_WIDTH: f32 = 164.;
/// Once folded by a drag, it opens again only past the snap by this much, so the pointer
/// resting at the line doesn't make it flicker.
pub const SIDEBAR_SNAP_HYSTERESIS: f32 = 20.;

/// A sidebar width as it can be drawn: between the minimum and the maximum, and no wider than
/// `room` (what the window leaves for it). A width that isn't a number is the default.
pub fn fit_sidebar_width(width: f32, room: f32) -> f32 {
    let width = if width.is_finite() {
        width
    } else {
        DEFAULT_SIDEBAR_WIDTH
    };
    let most = room.min(MAX_SIDEBAR_WIDTH).max(MIN_SIDEBAR_WIDTH);
    width.clamp(MIN_SIDEBAR_WIDTH, most)
}

/// What a drag on the sidebar's edge makes of the sidebar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SidebarDrag {
    /// Shown, this wide.
    Open(f32),
    /// Folded away.
    Folded,
}

/// Where the sidebar goes when its edge is dragged to `wanted` points from the window's left:
/// the width, held within its range (`room` is the most the window allows), or folded when it's
/// pulled narrower than the snap. `folded` is how it is now: from there it takes a little more
/// than the snap to open again. A sidebar that can't fold (Settings' own list) stops at the minimum.
pub fn sidebar_drag(wanted: f32, room: f32, folded: bool, can_fold: bool) -> SidebarDrag {
    let line = SIDEBAR_SNAP_WIDTH + if folded { SIDEBAR_SNAP_HYSTERESIS } else { 0. };
    if can_fold && wanted < line {
        SidebarDrag::Folded
    } else {
        SidebarDrag::Open(fit_sidebar_width(wanted, room))
    }
}
pub const DEFAULT_TERMINAL_HEIGHT: f32 = 240.;
pub const MIN_TERMINAL_HEIGHT: f32 = 120.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotMode {
    Window,
    Area,
    Screen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotFormat {
    Png,
    Jpg,
}

/// App snapshots: screenshots taken from the composer (and ⌘⇧S) and attached to the message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshots {
    /// What ⌘⇧S captures.
    pub default_mode: SnapshotMode,
    /// Hide Trek while you pick, so it isn't in the shot.
    pub hide_trek: bool,
    /// Keep the window's drop shadow in window snapshots.
    pub window_shadow: bool,
    /// Play the camera shutter sound.
    pub sound: bool,
    pub format: SnapshotFormat,
    /// Delete snapshots older than this many days (0 = keep).
    pub keep_days: u32,
}

impl Default for Snapshots {
    fn default() -> Self {
        Self {
            default_mode: SnapshotMode::Window,
            hide_trek: true,
            window_shadow: false,
            sound: false,
            format: SnapshotFormat::Png,
            keep_days: 14,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    /// Give agents the computer-use MCP tools (screenshot, click, type).
    pub computer_use: bool,
    /// Computer use works in the background (macOS): the agent clicks and types in a window of its
    /// own behind the user's, without their pointer or keyboard. Off: in front, with both.
    pub computer_background: bool,
    /// Show what background computer use is doing in a small floating window (picture in
    /// picture), which the user can tuck away and bring back.
    pub background_pip: bool,
    /// Give agents the iOS Simulator MCP tools.
    pub simulator: bool,
    /// Open the Simulator tool, showing the device live, when the agent of the thread in view
    /// starts driving a simulator (its MCP tools, `simctl`, `xcodebuild test`).
    pub simulator_follow: bool,
    /// Give agents Trek's Android tools (`trek-mcp android`), once the Android SDK is on the
    /// computer: they start emulators, read and drive their screens, install and launch apps.
    pub android: bool,
    /// Give agents Trek's browser tools (`trek-mcp browser`): they drive the Browser tool's page,
    /// which the user watches.
    pub browser: bool,
    /// Open the Browser tool beside the chat when the agent of the thread in view starts using it.
    pub browser_follow: bool,
    /// Give agents Trek's iPhone tools (`trek-mcp phone`): they see and drive the user's real
    /// iPhone (screen over USB, taps and keys as a Bluetooth keyboard and mouse) and install
    /// apps and copy files over the cable, one agent at a time. macOS.
    pub phone: bool,
    /// Open the iPhone tool beside the chat when the agent of the thread in view starts using it.
    pub phone_follow: bool,
    /// Give agents Trek's video watcher (`watch_video`: frames and a transcript, through ffmpeg).
    pub video: bool,
    /// Give agents Trek's sub-agent tools (`delegate_task` and friends): they can hand work to
    /// other agents and models, which Trek runs as child threads.
    pub orchestration: bool,
    /// Agents working on one job share a board (`team_post`, `team_read`), and hear at work what
    /// the others found or are about to change (`crate::team`). Off until the user turns it on: it
    /// changes what agents are told and what they spend. Needs `orchestration`.
    pub team_board: bool,
    /// Hand Claude Code the built-in tools Trek does its own way or can't show
    /// (`trek_agents::claude::LEFT_OUT_TOOLS`: workflows, /loop's wake-ups, switching worktrees,
    /// the code-review findings card). Off by default: Trek leaves them out of every request,
    /// some 3.7K tokens each (docs/PROMPT_BUDGET.md, "2026-11-14").
    pub claude_extra_tools: bool,
    /// Extra MCP servers passed to every session.
    pub mcp_servers: Vec<McpServerConfig>,
    /// OAuth clients the user made with a vendor that registers no app by itself (Google), for
    /// its servers to sign in as (`mcp_catalog::Access::OwnClient`): the ID here, the secret in
    /// the Keychain (`secrets::oauth_client`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub oauth_clients: Vec<OAuthClient>,
    /// Give agents the Figma desktop app's Dev Mode MCP server (`FIGMA_DESKTOP_URL`), as
    /// `figma-desktop`. It answers only while Figma is open with the server turned on.
    pub figma_desktop: bool,
    /// Give agents Paper's own MCP server in its desktop app (`paper::URL`), as `paper`, while
    /// Paper is open and its server says it's Paper's (`paper::found`).
    pub paper: bool,
    /// Give agents App Store Connect (`app_store_connect`): asc-mcp, which Trek runs with the
    /// API key from the Keychain. Off until the user sets it up.
    pub app_store_connect: bool,
    /// The parts of App Store Connect agents get (`app_store_connect::Area::key`); never chosen,
    /// the defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_store_connect_areas: Option<Vec<String>>,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            computer_use: false,
            computer_background: true,
            background_pip: true,
            simulator: true,
            simulator_follow: true,
            android: true,
            browser: true,
            browser_follow: true,
            phone: true,
            phone_follow: true,
            video: true,
            orchestration: true,
            team_board: false,
            claude_extra_tools: false,
            mcp_servers: vec![],
            oauth_clients: vec![],
            figma_desktop: false,
            paper: true,
            app_store_connect: false,
            app_store_connect_areas: None,
        }
    }
}

/// An OAuth client the user made with `vendor` (`mcp_catalog::ClientSetup::vendor`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthClient {
    pub vendor: String,
    pub id: String,
    /// The user picked it over Trek's own client: sign-ins from then on are as this one. One
    /// that isn't picked is kept, and is what's used where Trek has no client of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub picked: bool,
}

impl Tools {
    /// The ID of the client the user made with `vendor`, if they did.
    pub fn oauth_client(&self, vendor: &str) -> Option<&str> {
        self.oauth_clients
            .iter()
            .find(|c| c.vendor == vendor)
            .map(|c| c.id.as_str())
    }

    /// Keep `id` as the client made with `vendor` (its secret goes to the Keychain apart).
    /// Whether sign-ins use it stays as it was ([`Tools::pick_own_client`]).
    pub fn set_oauth_client(&mut self, vendor: &str, id: &str) {
        let picked = self.own_client_picked(vendor);
        self.oauth_clients.retain(|c| c.vendor != vendor);
        self.oauth_clients.push(OAuthClient {
            vendor: vendor.to_string(),
            id: id.to_string(),
            picked,
        });
    }

    /// Whether the user picked their own client with `vendor` over Trek's.
    pub fn own_client_picked(&self, vendor: &str) -> bool {
        self.oauth_clients
            .iter()
            .any(|c| c.vendor == vendor && c.picked)
    }

    /// Sign in to `vendor`'s servers as the user's own client from now on (`own`), or as Trek.
    /// The client that isn't picked is kept.
    pub fn pick_own_client(&mut self, vendor: &str, own: bool) {
        for c in self.oauth_clients.iter_mut().filter(|c| c.vendor == vendor) {
            c.picked = own;
        }
    }

    /// Forget the client the user made with `vendor` (its secret is deleted apart).
    pub fn forget_oauth_client(&mut self, vendor: &str) {
        self.oauth_clients.retain(|c| c.vendor != vendor);
    }

    /// Who a sign-in to `setup`'s servers signs in as: Trek's own client, when this build has
    /// one, unless the user picked the client they made; without one of Trek's, theirs.
    pub fn sign_in_client(
        &self,
        setup: &'static crate::mcp_catalog::ClientSetup,
    ) -> Option<SignInClient> {
        let own = self.own_client_picked(setup.vendor);
        (self.client_of(setup, own)).or_else(|| self.client_of(setup, !own))
    }

    /// The client the user made with `setup`'s vendor (`own`), or Trek's: whichever was asked
    /// for, where there is one, and whatever is picked for new accounts.
    pub fn client_of(
        &self,
        setup: &'static crate::mcp_catalog::ClientSetup,
        own: bool,
    ) -> Option<SignInClient> {
        match own {
            true => (self.oauth_client(setup.vendor)).map(|id| SignInClient::Own(id.to_string())),
            false => setup.trek_client().map(SignInClient::Trek),
        }
    }
}

/// The client a sign-in to a vendor's servers uses ([`Tools::sign_in_client`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInClient {
    /// The user's own: its ID (its secret, if any, is in the Keychain).
    Own(String),
    /// Trek's own with the vendor.
    Trek(&'static crate::mcp_catalog::TrekClient),
}

impl SignInClient {
    /// Its ID with the vendor, which a sign-in made as it says too (`mcp_oauth::Saved`).
    pub fn id(&self) -> &str {
        match self {
            SignInClient::Own(id) => id,
            SignInClient::Trek(trek) => trek.id,
        }
    }

    pub fn is_own(&self) -> bool {
        matches!(self, SignInClient::Own(_))
    }
}

/// The Figma desktop app's MCP server (Dev Mode): local, no login.
pub const FIGMA_DESKTOP_URL: &str = "http://127.0.0.1:3845/mcp";

/// Figma's remote MCP server, which lets in only clients Figma approved: Trek reaches it through
/// Claude Code and Codex (Settings › Connections › Apps), never as a listed integration.
pub const FIGMA_REMOTE_URL: &str = "https://mcp.figma.com/mcp";
/// The name Trek gives it in a session.
pub const FIGMA_DESKTOP_SERVER: &str = "figma-desktop";

/// One of the user's MCP servers: a command Trek starts (stdio), or a remote server at `url`
/// (streamable HTTP). Servers saved before HTTP was supported have only `command` and `args`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Sent with every request to `url`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<McpHeader>,
    /// The environment `command` is started with (tokens, mostly): names here, values in the
    /// Keychain (`secrets::mcp_env`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<McpEnvVar>,
    #[serde(default)]
    pub enabled: bool,
    /// Its tools that are switched off: agents aren't offered them, and a call to one is turned
    /// down (Trek stands between the agent and the server to see to it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off_tools: Vec<String>,
    /// Signed in from Trek (OAuth): what the sign-in gave is in the Keychain
    /// (`secrets::mcp_sign_in`), and Trek makes this server's calls itself, so no agent holds it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signed_in: bool,
    /// Who signed in (an email or a name), where the sign-in said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub signed_in_as: String,
    /// The sign-in it shares with the account's other services, by the name that's kept under in
    /// the Keychain (`mcp_accounts`); empty: one of its own, kept under its name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sign_in: String,
    /// The account's sign-in was asked for this service and came back without it: it's off, and
    /// Settings offers to ask again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refused: bool,
    /// It was on when its whole account was switched off: it comes back with the account.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resumes: bool,
    /// Its check found that it wants a sign-in, and nobody has signed in to it
    /// ([`McpServerConfig::needs_sign_in`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsigned: bool,
}

impl McpServerConfig {
    pub fn stdio(name: impl Into<String>, command: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            name: name.into(),
            command: command.into(),
            args,
            url: None,
            headers: vec![],
            env: vec![],
            enabled: true,
            off_tools: vec![],
            signed_in: false,
            signed_in_as: String::new(),
            sign_in: String::new(),
            refused: false,
            resumes: false,
            unsigned: false,
        }
    }

    pub fn http(name: impl Into<String>, url: impl Into<String>, headers: Vec<McpHeader>) -> Self {
        Self {
            name: name.into(),
            command: String::new(),
            args: vec![],
            url: Some(url.into()),
            headers,
            env: vec![],
            enabled: true,
            off_tools: vec![],
            signed_in: false,
            signed_in_as: String::new(),
            sign_in: String::new(),
            refused: false,
            resumes: false,
            unsigned: false,
        }
    }

    /// What the add row was given, read as a server: an `http(s)://` URL is a remote server,
    /// anything else a command line, split as a shell would, with any `KEY=value` before the
    /// command as its environment. `None` when there's nothing to run or it doesn't split (an
    /// open quote). Values are inline; `stash_secrets` moves them to the Keychain.
    pub fn parse(name: &str, line: &str) -> Option<Self> {
        let (name, line) = (name.trim(), line.trim());
        if name.is_empty() || line.is_empty() {
            return None;
        }
        if is_mcp_url(line) {
            return Some(Self::http(name, line, vec![]));
        }
        let mut words = crate::mcp::split_words(line).ok()?.into_iter().peekable();
        // `env A=1 cmd` says the same as `A=1 cmd`.
        if words.peek().is_some_and(|w| w == "env") {
            words.next();
        }
        let mut env = vec![];
        while let Some((k, v)) = words.peek().and_then(|w| crate::mcp::assignment(w)) {
            env.push(McpEnvVar {
                name: k.to_string(),
                value: v.to_string(),
                secret: false,
            });
            words.next();
        }
        let command = words.next()?;
        Some(Self {
            env,
            ..Self::stdio(name, command, words.collect())
        })
    }

    pub fn is_http(&self) -> bool {
        self.url.is_some()
    }

    /// What its sign-in is kept under in the Keychain (`secrets::mcp_sign_in`): the one its
    /// account's services share, or its own name.
    pub fn sign_in_key(&self) -> &str {
        match self.sign_in.is_empty() {
            true => &self.name,
            false => &self.sign_in,
        }
    }

    /// Take over the sign-in of `old`, the same server before it was edited.
    pub fn keep_sign_in_of(&mut self, old: &McpServerConfig) {
        self.signed_in = old.signed_in;
        self.signed_in_as = old.signed_in_as.clone();
        self.sign_in = old.sign_in.clone();
        (self.refused, self.resumes) = (old.refused, old.resumes);
        self.unsigned = old.unsigned;
    }

    /// What a check found: it answered (`open`), or wants a sign-in. Whether that's news to keep.
    pub fn found_open(&mut self, open: bool) -> bool {
        use crate::mcp_catalog::{self, Access};
        let signs_in = || {
            mcp_catalog::of(self).is_some_and(|e| {
                use Access::{DeviceCode, OwnClient, SignIn};
                matches!(e.access, SignIn | OwnClient { .. } | DeviceCode)
            })
        };
        let unsigned = !open && self.never_signed_in() && signs_in();
        std::mem::replace(&mut self.unsigned, unsigned) != unsigned
    }

    /// Whether nobody has signed in to it, if it's one to sign in to. One with a token of the
    /// user's own in a header has that; one that keeps its own sign-in says who as, also once
    /// that ended.
    fn never_signed_in(&self) -> bool {
        match self.is_http() {
            true => !self.signed_in && self.headers.iter().all(|h| is_plain_header(&h.name)),
            false => self.signed_in_as.trim().is_empty(),
        }
    }

    /// Whether it wants a sign-in and never had one: agents don't get one. Google's are known to
    /// from the start, as they list their tools to anyone and refuse every call. Any other goes
    /// to agents until its check finds that it does: its vendor may let anyone in.
    pub fn needs_sign_in(&self) -> bool {
        use crate::mcp_catalog::{self, Access};
        let googles =
            || mcp_catalog::of(self).is_some_and(|e| matches!(e.access, Access::OwnClient { .. }));
        self.never_signed_in() && (self.unsigned || googles())
    }

    /// Whether `now` still reaches what this connection reached: the same server, signed in as
    /// the same account. Its address being found out, or its account's sign-in being renewed,
    /// doesn't make it another.
    pub fn reaches_the_same(&self, now: &McpServerConfig) -> bool {
        let (was, is) = (self.signed_in_as.trim(), now.signed_in_as.trim());
        let same_sign_in = self.sign_in_key() == now.sign_in_key();
        self.name == now.name
            && self.url == now.url
            && self.command == now.command
            && self.args == now.args
            && self.signed_in == now.signed_in
            && match was.is_empty() {
                true => same_sign_in,
                false => was.eq_ignore_ascii_case(is),
            }
    }

    /// Whether tool `name` is switched on (every tool is unless it was turned off).
    pub fn tool_on(&self, name: &str) -> bool {
        !self.off_tools.iter().any(|t| t == name)
    }

    /// Switch tool `name` on or off.
    pub fn set_tool(&mut self, name: &str, on: bool) {
        self.off_tools.retain(|t| t != name);
        if !on {
            self.off_tools.push(name.to_string());
            self.off_tools.sort();
        }
    }

    /// Whether Trek stands between agents and this server (`trek-mcp remote` or `trek-mcp
    /// filter`) rather than hand it over as it is: it's signed in from Trek, or some of its
    /// tools are switched off.
    pub fn goes_through_trek(&self) -> bool {
        (self.is_http() && self.signed_in) || !self.off_tools.is_empty()
    }

    /// The command line, or the URL: what the server's row shows.
    pub fn summary(&self) -> String {
        match &self.url {
            Some(url) => url.clone(),
            None => std::iter::once(self.command.as_str())
                .chain(self.args.iter().map(String::as_str))
                .map(crate::mcp::quote)
                .collect::<Vec<_>>()
                .join(" "),
        }
    }

    /// What the add row shows when the server is edited: the URL, or the command line with its
    /// environment in front, a value kept in the Keychain as `KEPT` (left as it is, it stays).
    pub fn command_line(&self) -> String {
        let env = self.env.iter().map(|e| {
            format!(
                "{}={}",
                e.name,
                if e.secret {
                    KEPT.to_string()
                } else {
                    crate::mcp::quote(&e.value)
                }
            )
        });
        env.chain(std::iter::once(self.summary()))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Move every env and header value given inline to the Keychain, leaving its name here.
    /// `was` is the server's name before an edit: an env value left as `KEPT` is the one saved
    /// under it, and a renamed server's saved values move to the new name.
    pub fn stash_secrets(&mut self, was: Option<&str>) -> anyhow::Result<()> {
        let name = self.name.clone();
        let renamed = was.filter(|w| *w != name);
        for e in &mut self.env {
            if e.value == KEPT {
                e.value = was
                    .and_then(|w| secrets::mcp_env(w, &e.name))
                    .ok_or_else(|| {
                        anyhow::anyhow!("{} has no saved value to keep, so type it in", e.name)
                    })?;
                e.secret = false;
            } else if e.secret {
                if let Some(v) = renamed.and_then(|w| secrets::mcp_env(w, &e.name)) {
                    secrets::set_mcp_env(&name, &e.name, &v)?;
                }
                continue;
            }
            if !e.value.is_empty() {
                secrets::set_mcp_env(&name, &e.name, &e.value)?;
                (e.value, e.secret) = (String::new(), true);
            }
        }
        for h in &mut self.headers {
            if h.secret {
                if let Some(v) = renamed.and_then(|w| secrets::mcp_header(w, &h.name)) {
                    secrets::set_mcp_header(&name, &h.name, &v)?;
                }
            } else if !h.value.is_empty() {
                secrets::set_mcp_header(&name, &h.name, &h.value)?;
                (h.value, h.secret) = (String::new(), true);
            }
        }
        if self.signed_in
            && self.sign_in.is_empty()
            && let Some(kept) = renamed.and_then(secrets::mcp_sign_in)
        {
            secrets::set_mcp_sign_in(&name, &kept)?;
        }
        Ok(())
    }

    /// This server as `stash_secrets` leaves it, before it has run: every value given inline
    /// marked as kept in the Keychain, and none of them here. What to `forget_secrets` of one
    /// that isn't wanted after all.
    pub fn without_values(&self) -> McpServerConfig {
        let mut server = self.clone();
        for e in server.env.iter_mut().filter(|e| !e.value.is_empty()) {
            (e.value, e.secret) = (String::new(), true);
        }
        for h in server.headers.iter_mut().filter(|h| !h.value.is_empty()) {
            (h.value, h.secret) = (String::new(), true);
        }
        server
    }

    /// Delete what this server keeps in the Keychain (it's been removed), but for what `kept`
    /// (the server it was edited into) still uses.
    pub fn forget_secrets(&self, kept: Option<&McpServerConfig>) {
        let same = kept.filter(|k| k.name == self.name);
        for h in self.headers.iter().filter(|h| h.secret) {
            if !same.is_some_and(|k| {
                k.headers
                    .iter()
                    .any(|n| n.secret && n.name.eq_ignore_ascii_case(&h.name))
            }) {
                let _ = secrets::delete_mcp_header(&self.name, &h.name);
            }
        }
        for e in self.env.iter().filter(|e| e.secret) {
            if !same.is_some_and(|k| k.env.iter().any(|n| n.secret && n.name == e.name)) {
                let _ = secrets::delete_mcp_env(&self.name, &e.name);
            }
        }
        // Its sign-in is for its address: gone with the server, or once that changed. One it
        // shares goes with the last that uses it (`mcp_accounts`).
        if self.signed_in
            && self.sign_in.is_empty()
            && !same.is_some_and(|k| k.signed_in && k.url == self.url)
        {
            secrets::delete_mcp_sign_in(&self.name);
        }
    }

    /// Its environment with the values read back from the Keychain; one whose value is gone
    /// isn't set.
    pub fn resolved_env(&self) -> Vec<(String, String)> {
        self.env
            .iter()
            .filter_map(|e| {
                let value = match e.secret {
                    true => self.kept_env(e).read()?,
                    false => e.value.clone(),
                };
                Some((e.name.clone(), value))
            })
            .collect()
    }

    fn kept_env(&self, e: &McpEnvVar) -> KeptValue {
        KeptValue {
            name: e.name.clone(),
            account: secrets::mcp_env_account(&self.name, &e.name),
            what: "MCP env",
        }
    }

    fn kept_header(&self, h: &McpHeader) -> KeptValue {
        KeptValue {
            name: h.name.clone(),
            account: secrets::mcp_account(&self.name, &h.name),
            what: "MCP header",
        }
    }

    /// What `resolved_env` gives (for a command) or `resolved_headers` (for an address), without
    /// calling the Keychain: the values that are in the settings, and those still to read.
    pub fn values(&self) -> (Vec<(String, String)>, Vec<KeptValue>) {
        let (mut plain, mut kept) = (vec![], vec![]);
        if self.is_http() {
            for h in &self.headers {
                match h.secret {
                    true => kept.push(self.kept_header(h)),
                    false => plain.push((h.name.clone(), h.value.clone())),
                }
            }
        } else {
            for e in &self.env {
                match e.secret {
                    true => kept.push(self.kept_env(e)),
                    false => plain.push((e.name.clone(), e.value.clone())),
                }
            }
        }
        (plain, kept)
    }

    /// Its headers, the same way.
    pub fn resolved_headers(&self) -> Vec<(String, String)> {
        self.headers
            .iter()
            .filter_map(|h| {
                let value = match h.secret {
                    true => self.kept_header(h).read()?,
                    false => h.value.clone(),
                };
                Some((h.name.clone(), value))
            })
            .collect()
    }

    /// The Keychain accounts of its saved values, with the name each is for.
    fn secret_accounts(&self) -> Vec<(String, String)> {
        let headers = self
            .headers
            .iter()
            .filter(|h| h.secret)
            .map(|h| (h.name.clone(), secrets::mcp_account(&self.name, &h.name)));
        let env = self.env.iter().filter(|e| e.secret).map(|e| {
            (
                e.name.clone(),
                secrets::mcp_env_account(&self.name, &e.name),
            )
        });
        headers.chain(env).collect()
    }

    /// The names of its saved values that macOS keeps locked (saved by another build of Trek),
    /// as the last quiet read found them: they aren't sent until the user allows access.
    pub fn locked_secrets(&self) -> Vec<String> {
        let mut locked: Vec<String> = self
            .secret_accounts()
            .into_iter()
            .filter(|(_, account)| crate::keychain::is_locked(account))
            .map(|(name, _)| name)
            .collect();
        if self.signed_in && secrets::mcp_sign_in_locked(self.sign_in_key()) {
            locked.push("sign-in".into());
        }
        locked
    }

    /// Unlock its locked values (macOS asks the user's login password for each): only for their
    /// Allow access, off the main thread. How many are still locked.
    pub fn unlock_secrets(&self) -> usize {
        let values = self
            .secret_accounts()
            .into_iter()
            .filter(|(_, account)| crate::keychain::unlock(account).is_locked())
            .count();
        let sign_in = self.signed_in
            && secrets::mcp_sign_in_locked(self.sign_in_key())
            && !secrets::unlock_mcp_sign_in(self.sign_in_key());
        values + usize::from(sign_in)
    }
}

/// One of a server's values that's kept in the Keychain: read as a session that has the server
/// starts, off the window's thread (`trek_agents::start_on`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptValue {
    /// The header's or the variable's name.
    pub name: String,
    account: String,
    what: &'static str,
}

impl KeptValue {
    /// Read quietly; `None` when it's gone, or locked. Off the window's thread.
    pub fn read(&self) -> Option<String> {
        let value = crate::keychain::read(&self.account).found()?;
        crate::session_secrets::remember(&format!("{} {}", self.what, self.name), &value);
        Some(value)
    }
}

/// Stands for a value kept in the Keychain when a server's command line is shown for editing.
pub const KEPT: &str = "…";

/// An environment variable a stdio MCP server is started with. A `secret` one keeps its value
/// in the Keychain (`secrets::mcp_env`), never in the settings file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpEnvVar {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
    #[serde(default)]
    pub secret: bool,
}

/// Whether header `name` is one any request may have, so it lets nobody in: not a token's.
fn is_plain_header(name: &str) -> bool {
    const PLAIN: [&str; 9] = [
        "accept",
        "accept-encoding",
        "accept-language",
        "cache-control",
        "content-type",
        "mcp-protocol-version",
        "origin",
        "user-agent",
        "x-goog-user-project",
    ];
    let name = name.trim();
    PLAIN.iter().any(|p| name.eq_ignore_ascii_case(p))
}

/// A line the user gave as an MCP server that is a remote server's address.
pub fn is_mcp_url(line: &str) -> bool {
    let l = line.trim();
    (l.starts_with("https://") || l.starts_with("http://"))
        && !l.contains(char::is_whitespace)
        && l.len() > "https://".len()
}

/// A header sent to a remote MCP server. A `secret` one (a token) keeps its value in the
/// Keychain (`secrets::mcp_header`), never in the settings file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpHeader {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
    #[serde(default)]
    pub secret: bool,
}

impl McpHeader {
    /// `Name: value`, as typed in Settings (`Authorization: Bearer …`).
    pub fn parse(line: &str) -> Option<(String, String)> {
        let (name, value) = line.split_once(':')?;
        let (name, value) = (name.trim(), value.trim());
        (!name.is_empty() && !value.is_empty() && !name.contains(char::is_whitespace))
            .then(|| (name.to_string(), value.to_string()))
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            general: General::default(),
            appearance: Appearance::default(),
            inbox: Inbox::default(),
            permissions: Permissions::default(),
            import: Import::default(),
            updates: Updates::default(),
            notifications: Notifications::default(),
            onboarding: Onboarding::default(),
            api_providers: vec![],
            custom_endpoints: vec![],
            added_agents: vec![],
            accounts: vec![],
            user_projects: vec![],
            disabled_agents: vec![],
            tools: Tools::default(),
            snapshots: Snapshots::default(),
            layout: Layout::default(),
            projects: Default::default(),
            hidden_projects: vec![],
            ide: Ide::default(),
            mobile: Mobile::default(),
            usage: Usage::default(),
            terminal: Terminal::default(),
            browser: Browser::default(),
            secrets: Secrets::default(),
            payments: Payments::default(),
            keys: Keys::default(),
            guard: SaveGuard::default(),
        }
    }
}

/// Password managers and Trek's own secrets (`crate::secrets`). Values and tokens are in the
/// Keychain; this holds names, switches and the sealed "always" grants.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Secrets {
    /// The names of Trek's own secrets (`keychain://NAME`); their values are Keychain items.
    pub keychain: Vec<String>,
    /// Agents may use 1Password references (`op://`).
    pub one_password: bool,
    /// The 1Password account `op` uses with the desktop app, when there's more than one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_password_account: Option<String>,
    /// Agents may use Bitwarden Password Manager references (`bw://`).
    pub bitwarden: bool,
    /// Agents may use Bitwarden Secrets Manager references (`bws://`).
    pub bitwarden_secrets: bool,
    /// Agents may use Doppler references (`doppler://`).
    pub doppler: bool,
    /// Agents may use Infisical references (`infisical://`).
    pub infisical: bool,
    /// Grants that last always: each counts only with its seal (`secrets::grants`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub grants: Vec<crate::secrets::grants::Grant>,
}

impl Secrets {
    /// Whether agents may use `provider`'s references. Trek's own are on once there's one.
    pub fn on(&self, provider: crate::secrets::Provider) -> bool {
        use crate::secrets::Provider;
        match provider {
            Provider::Trek => true,
            Provider::OnePassword => self.one_password,
            Provider::Bitwarden => self.bitwarden,
            Provider::BitwardenSecrets => self.bitwarden_secrets,
            Provider::Doppler => self.doppler,
            Provider::Infisical => self.infisical,
            // The Browser's own passwords, under its own setting (Settings › Passwords).
            Provider::Vault => true,
        }
    }

    pub fn set_on(&mut self, provider: crate::secrets::Provider, on: bool) {
        use crate::secrets::Provider;
        match provider {
            Provider::Trek | Provider::Vault => {}
            Provider::OnePassword => self.one_password = on,
            Provider::Bitwarden => self.bitwarden = on,
            Provider::BitwardenSecrets => self.bitwarden_secrets = on,
            Provider::Doppler => self.doppler = on,
            Provider::Infisical => self.infisical = on,
        }
    }
}

/// Payment connections (`crate::payments`). Link's sign-in is in the Keychain; this holds
/// whether agents get it, and Trek's own spending limits, sealed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Payments {
    /// Agents get Trek's Link tools (`trek-link`) while Link is signed in.
    pub link: bool,
    /// Trek's limits for Link; they count only with their seal (`payments::limits`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_limits: Option<crate::payments::limits::Limits>,
    /// The ask rules Trek added to Settings › Permissions for Link's CLI, so it takes away only its
    /// own when Link is disconnected.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub link_rules: Vec<String>,
    /// Agents get Trek's Shop tools (`trek-shop`): they build a checkout, the user pays on the
    /// shop's page.
    pub shop: bool,
    /// The ask rules Trek added for Shop's CLI, as `link_rules`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shop_rules: Vec<String>,
}

/// The keyboard shortcuts the user changed, and only those: a shortcut not named here has Trek's
/// default, so a default a later version changes still arrives. Each platform has its own (their
/// defaults differ: ⌘ on a Mac, Ctrl and other keys on Windows), keyed by the command's id
/// (`new-thread`, `plugin:<plugin>/<command>`) and written as gpui reads a keystroke
/// (`cmd-shift-k`, `ctrl-alt-k`). An empty value is a shortcut taken away.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub mac: std::collections::BTreeMap<String, String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub windows: std::collections::BTreeMap<String, String>,
}

impl Keys {
    pub fn is_empty(&self) -> bool {
        self.mac.is_empty() && self.windows.is_empty()
    }

    /// The changes for the Mac (`mac`) or Windows.
    pub fn for_platform(&self, mac: bool) -> &std::collections::BTreeMap<String, String> {
        if mac { &self.mac } else { &self.windows }
    }

    pub fn for_platform_mut(
        &mut self,
        mac: bool,
    ) -> &mut std::collections::BTreeMap<String, String> {
        if mac {
            &mut self.mac
        } else {
            &mut self.windows
        }
    }
}

/// The color scheme the Browser asks pages for (CSS `prefers-color-scheme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PageScheme {
    /// Trek's own theme: dark pages in a dark theme, light in a light one.
    #[default]
    Auto,
    Light,
    Dark,
}

impl PageScheme {
    /// Whether pages are asked for their dark scheme, Trek's theme being `trek_dark`.
    pub fn is_dark(self, trek_dark: bool) -> bool {
        match self {
            PageScheme::Auto => trek_dark,
            PageScheme::Light => false,
            PageScheme::Dark => true,
        }
    }

    /// The next one round the toolbar button: Auto, Light, Dark, Auto…
    pub fn next(self) -> Self {
        match self {
            PageScheme::Auto => PageScheme::Light,
            PageScheme::Light => PageScheme::Dark,
            PageScheme::Dark => PageScheme::Auto,
        }
    }
}

/// The tools panel's Browser. Its page scheme is one for every site (not per site): it says how
/// the user wants pages to look, which doesn't change from one site to the next.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Browser {
    pub page_scheme: PageScheme,
    /// While pages are asked for dark: darken (invert) one that stays light, having no dark
    /// scheme of its own.
    pub force_dark: bool,
    /// Block trackers in pages: on macOS the big ad and tracker networks (WebKit content rules;
    /// the Browser's tracker list), on Windows as Edge's Strict tracking prevention does.
    pub block_trackers: bool,
    /// Block ads with the uBlock Origin the user imported (the Browser's ad blocker: on macOS its
    /// rules as WebKit content rules, on Windows the extension itself). Turned on by an import.
    pub ad_blocker: bool,
    /// Sites the ad blocker leaves alone ("Allow ads on this site"): host names, lowercase.
    pub ad_allow: Vec<String>,
    /// Leave pages' passkey requests to the web view (macOS: WebKit, which refuses them all in
    /// an app like Trek) instead of answering them with Trek's own authenticator, which keeps
    /// passkeys on this computer. Off (the authenticator answers) unless the user turns it off.
    pub passkeys_off: bool,
    /// Don't offer to save the passwords the user signs in with, or to fill the ones Trek keeps
    /// (macOS and Linux; `trek_passkeys::vault`). Off (offering) unless the user turns it off; what's kept
    /// stays either way.
    pub passwords_off: bool,
    /// Turn off Trek's own ad blocker (uBlock Origin's default lists through Brave's engine, with
    /// its scriptlets and element hiding). Off (blocking) unless the user turns it off; sites in
    /// `ad_allow` are let through either way.
    pub blocker_off: bool,
    /// Linux and Windows: the user turned that blocker on, where the menu says what it downloads.
    /// Until then it is off there and fetches nothing. A Mac doesn't ask, and leaves this alone.
    pub blocker_agreed: bool,
    /// The user's own filters (the element picker's `site##selector` lines, and any they add),
    /// read by Trek's ad blocker with uBlock Origin's lists.
    pub my_filters: Vec<String>,
    /// Don't keep the Browser's tabs between launches (`browser_tabs`). Off (they're kept, and
    /// come back on the next launch) unless the user turns it off; turning it off deletes them.
    pub keep_tabs_off: bool,
    /// Don't suspend idle tabs. Off (a background tab not looked at for a while, or all but the
    /// last few when memory runs low, lets its page go and loads it again when shown) unless the
    /// user turns it off.
    pub suspend_tabs_off: bool,
}

/// The built-in terminal panel.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Terminal {
    /// The shell it opens: a path, or a name found on PATH (`pwsh`, `nu`). Empty, the automatic
    /// choice: `$SHELL` on macOS; on Windows PowerShell 7, else Windows PowerShell, else `%COMSPEC%`.
    /// It is the shell of the terminal tabs and of a project's own actions. Trek's own commands
    /// (agent Install / Sign in) are PowerShell one-liners on Windows, so they run in PowerShell
    /// whatever this says. Read when the app starts and when it saves settings, so a hand edit
    /// of the file applies to the next launch.
    pub shell: String,
    /// Where a link ⌘-clicked in a terminal opens. Until the user picks, the first click asks
    /// and stores the answer here.
    pub open_links: OpenLinks,
}

/// Where a link clicked in the terminal opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenLinks {
    /// Not chosen yet: the first click asks, and the answer is kept.
    #[default]
    Ask,
    /// The tools panel's Browser.
    BuiltIn,
    /// The system's default browser.
    Default,
}

/// How many providers the Usage card shows at once.
pub const USAGE_SHOWN_MAX: usize = 3;

/// The sidebar's Usage card.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// The providers it shows (`AgentId::key()`), up to `USAGE_SHOWN_MAX`, as the user picked
    /// them. Unset: the first few that have usage to show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// The language Trek's own words are shown in, by its tag (`de`, `pt-BR`; `trek_i18n`).
    /// Unset: the system's, as far as Trek has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// `AgentId::key()` of the default agent.
    pub default_agent: String,
    pub default_model: Option<String>,
    /// The model the user last picked for OpenCode. It's what OpenCode runs on when nobody names
    /// one and it isn't the default agent (`Workspace::default_model_for`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opencode_model: Option<String>,
    pub default_effort: Effort,
    /// The default agent's account, by id, while `last_selected` is on. Unset: its normal login.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_account: Option<String>,
    /// The four above follow the composer: what's selected there becomes the default
    /// (`Workspace::note_picked`). Setting one of them elsewhere turns it off (`fix_default`).
    pub last_selected: bool,
    pub hand_holding: HandHolding,
    /// What Enter does while the agent is running.
    pub follow_up: FollowUp,
    /// Send with ⌘↩ instead of ↩.
    pub send_with_cmd_enter: bool,
    /// Ending a dictated message with "send it" sends it (`trek_dictate::written`). Off, those
    /// words are written into the message like any others.
    pub voice_send: bool,
    /// The language dictation listens for, by its tag (`de`; `trek_dictate::tongues`). Unset: it's
    /// worked out from what's said, or is the system's where the recognizer can't do that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dictation_language: Option<String>,
    /// Give new threads a short title with a small, fast model after the first message.
    pub auto_title: bool,
    /// The composer predicts the next message: grey text after the caret that Tab takes. Unset
    /// until the user chooses: then it's on only where a model on the device itself writes the
    /// predictions (Apple's, on a Mac), and off where a model server would. Set to on, it's a
    /// yes to what Settings' row named when it was turned on, kept in the two fields below, and
    /// to nothing else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predict_next: Option<bool>,
    /// The server's model the switch was turned on for (or the picker last chose), as
    /// `provider/model` (`ollama/qwen2.5:3b`). Unset: it was turned on for the device's own
    /// model, and no server's model is used in its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predict_model: Option<String>,
    /// The address that isn't this computer's own (`192.168.1.20:11434`) which the user allowed
    /// a thread's text to be sent to for predictions: set when the switch was turned on while
    /// its row named that address. A server at any other such address is never asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predict_at: Option<String>,
    pub prevent_sleep_while_running: bool,
    /// Where closing the main window would end Trek (Windows, with no Dock to keep it up): keep it
    /// running in the tray instead, as a Mac's stays in the Dock (`root::close_main`). Its tray
    /// icon (`notifications.menu_bar_icon`) brings the window back, so it needs that on. On unless
    /// turned off: a window that closes is expected to leave the app in the tray, and one that
    /// quit instead looked like a Trek running somewhere it couldn't be found.
    ///
    /// Kept as `keep_in_tray`: it was `stay_in_tray`, off unless turned on, and every settings file
    /// saved then says `false` whether or not anyone chose it. Under a new name those start on too.
    #[serde(rename = "keep_in_tray")]
    pub stay_in_tray: bool,
    /// Favorite models as `agent-key/model-id`.
    pub favorite_models: Vec<String>,
    /// What a thread does when its agent hits a usage limit.
    pub on_usage_limit: OnUsageLimit,
    /// A thread its usage limit stops carries on by itself on another account of its agent with
    /// room left (from a recap). Off: that's offered, and stays the user's choice.
    pub continue_on_other_account: bool,
    /// Ask a running agent to wrap up when its usage window is nearly used up, rather than
    /// let the limit cut it off mid-edit (`limit::wrap_up_prompt`).
    pub wrap_up_near_limit: bool,
    /// At launch, resume by itself each chat a quit or crash cut off while it worked
    /// (`interrupted::Interrupted::may_auto_resume`). Off, Trek offers them and waits to be asked.
    pub resume_interrupted: bool,
    /// What a resumed chat is sent (`interrupted::RESUME_MESSAGE` to start with).
    pub resume_message: String,
    /// Ask agents to start an answer that ends work with a recap: Done, Still to do, Found
    /// (`changes::RECAP`).
    pub ask_recap: bool,
    /// Agents are told they may answer with live HTML (`artifact::AGENT_INSTRUCTIONS`), and
    /// `trek-html` blocks run in a sandboxed web view in the answer; off, they show as code.
    pub interactive_artifacts: bool,
    /// The sites the user chose "Always allow" for on an artifact's card (or "Always from this
    /// site" on a video from the web): every page an agent writes may load from them, besides
    /// what loads without asking (`artifact::net::OPEN_SOURCES`). Public https hosts by name
    /// (`artifact::net::clean_hosts`).
    pub artifact_hosts: Vec<String>,
    /// Claude models compact their conversation by themselves when it nears this many tokens
    /// (`COMPACT_CLAUDE_AT` to start with), on models whose window is larger too: Claude Code
    /// and ACP agents built on it are started with `CLAUDE_CODE_AUTO_COMPACT_WINDOW`, and
    /// Trek's own loop counts a Claude model's window as no larger. 0: left to the agent. A
    /// value the user set for Claude Code themselves (its variable or its settings) wins.
    pub compact_claude_at: u64,
    /// The folder the last clone went into: the next one starts there (`paths::clone_into`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clone_into: Option<String>,
}

/// Where Claude models compact unless the user chose otherwise: long before a 1M window fills,
/// since every request re-reads (and pays for) what the conversation holds.
pub const COMPACT_CLAUDE_AT: u64 = 400_000;

impl General {
    /// `compact_claude_at` as a session is given it: `None` when it's off.
    pub fn compact_claude_at(&self) -> Option<u64> {
        (self.compact_claude_at > 0).then_some(self.compact_claude_at)
    }

    /// The default no longer follows the composer: a fixed one has no account of its own.
    pub fn fix_default(&mut self) {
        self.last_selected = false;
        self.default_account = None;
    }
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: None,
            default_agent: "claude-code".into(),
            default_model: None,
            opencode_model: None,
            default_effort: Effort::Medium,
            default_account: None,
            last_selected: false,
            hand_holding: HandHolding::AutoAcceptEdits,
            follow_up: FollowUp::Steer,
            send_with_cmd_enter: false,
            voice_send: true,
            dictation_language: None,
            auto_title: true,
            predict_next: None,
            predict_model: None,
            predict_at: None,
            prevent_sleep_while_running: true,
            stay_in_tray: true,
            favorite_models: vec![],
            on_usage_limit: OnUsageLimit::Ask,
            continue_on_other_account: false,
            wrap_up_near_limit: true,
            resume_interrupted: false,
            resume_message: crate::interrupted::RESUME_MESSAGE.into(),
            ask_recap: true,
            interactive_artifacts: true,
            artifact_hosts: vec![],
            compact_claude_at: COMPACT_CLAUDE_AT,
            clone_into: None,
        }
    }
}

/// What a thread does when its agent hits a usage limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum OnUsageLimit {
    /// Pause, and offer to resume at the reset, snooze, or switch agents.
    #[default]
    Ask,
    /// Pause, and resume on its own once the limit resets.
    Resume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FollowUp {
    Steer,
    Queue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    System,
    Night,
    Paper,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: ThemeChoice,
    /// Base UI text size in points (the theme's rem). Read through [`Appearance::ui_font_size`].
    pub ui_font_size: f32,
    /// Message text in the transcript, in points. Read through [`Appearance::transcript_font_size`].
    pub transcript_font_size: f32,
    /// How far the whole interface is zoomed, as a browser zooms a page (1 = as designed):
    /// Settings › Appearance › Interface, and ⌘+ / ⌘− / ⌘0. Read through [`Appearance::zoom`].
    pub zoom: f32,
    pub code_font_size: f32,
    pub reduce_motion: bool,
    /// Scales every animation duration (0 = instant, 1 = designed timing).
    pub motion_scale: f32,
    /// `builtin:<name>` (`builtin:dawn`, or `builtin:<collection>/<piece>` for the collections in
    /// trek-app's `backgrounds`) or an absolute path to a copied image; `None` = no image (the
    /// default: art is opt-in, in Settings › Appearance).
    pub background: Option<String>,
    pub background_placement: BackgroundPlacement,
    /// How strongly the image is darkened/lightened under content, 0.0–0.9.
    pub background_dim: f32,
    /// Liquid glass: the window lets the desktop show through, blurred, under translucent chrome.
    pub glass: bool,
    /// How much of the theme's colour the glass keeps, 0.2 (clear) to 0.95 (frosted).
    pub glass_tint: f32,
    /// Windows' one clean-up of a file from when its windows could go see-through has run
    /// (`keep_windows_opaque`), so what's chosen from here on stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub windows_opaque_applied: bool,
    /// The Dock icon: the signpost on Night's navy, or one of its alternatives.
    pub app_icon: AppIcon,
    /// The Trek theme in use (`themes`): a built-in's id or a theme file's name; `trek`, Trek's
    /// own look, by default and in files from before themes.
    pub trek_theme: String,
    /// What the user had set before they first left Trek's own theme, put back when they return.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_look: Option<crate::themes::OwnLook>,
}

/// The app icons Trek can show in the Dock (`assets/brand/trek_icon.py`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppIcon {
    /// The signpost, a cream post and ember boards, on a near-black navy tile: the icon in the
    /// app bundle (before it, the mountain on charcoal). `ember` is the default of versions
    /// before the mountain (stones on an orange tile, which is no more): a file that says so
    /// gets today's default.
    #[default]
    #[serde(alias = "ember")]
    Night,
    /// The signpost on a lavender tile, the post near-black ("Lavender" in Settings; the
    /// mountain on the Paper theme's cream before the signpost, still stored as `paper`).
    Paper,
    /// The signpost in glass, ember boards and a frosted post, against a dusk sky.
    Glass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BackgroundPlacement {
    /// Behind the new-thread composer (Capy style).
    NewThread,
    /// Behind the window's chrome: the sidebar and the title bar, the chat pane staying plain
    /// ("Sidebar" in Settings, the classic look). ASCII art always shows here.
    Everywhere,
    /// Across the whole chat pane: the new-thread screen, and behind the transcript and the
    /// composer, under a scrim that keeps the text readable.
    Chat,
}

/// The sizes Trek is designed at: the theme's 14 pt rem and 14.5 pt transcript text.
pub const DEFAULT_UI_FONT_SIZE: f32 = 14.0;
pub const DEFAULT_TRANSCRIPT_FONT_SIZE: f32 = 14.5;
/// Sizes outside this range are treated as unset (0 = default).
pub const FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 9.0..=32.0;
/// Conversation text's presets in Settings (Small, Default, Large, Larger); anything else in
/// `FONT_SIZE_RANGE` is Custom.
pub const TRANSCRIPT_PRESETS: [f32; 4] = [13.5, 14.5, 16.0, 17.5];

/// How far the interface can be zoomed: half size to three times, so text stays readable and a
/// window still has room for the sidebar and a thread. ⌘0 is 1 again from anywhere in it.
pub const ZOOM_MIN: f32 = 0.5;
pub const ZOOM_MAX: f32 = 3.0;
/// Interface's presets in Settings (Small, Default, Large, Larger); anything else is Custom.
pub const ZOOM_PRESETS: [f32; 4] = [0.9, 1.0, 1.1, 1.25];
/// What ⌘+ and ⌘− step through, as browsers do: the presets, and on past them both ways.
pub const ZOOM_STEPS: [f32; 13] = [
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

/// `zoom`, kept in range: 1 for a value that isn't a zoom.
pub fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() && zoom > 0.0 {
        zoom.clamp(ZOOM_MIN, ZOOM_MAX)
    } else {
        1.0
    }
}

/// The step after `zoom` (`up`) or before it: the next one in `ZOOM_STEPS`, from a custom value
/// too; at either end it stays.
pub fn zoom_step(zoom: f32, up: bool) -> f32 {
    let zoom = clamp_zoom(zoom);
    let next = if up {
        ZOOM_STEPS.iter().copied().find(|s| *s > zoom + 0.001)
    } else {
        ZOOM_STEPS.iter().rev().copied().find(|s| *s < zoom - 0.001)
    };
    next.unwrap_or(zoom)
}

/// A zoom as Settings and the toast write it: `110%`.
pub fn zoom_percent(zoom: f32) -> String {
    format!("{:.0}%", clamp_zoom(zoom) * 100.0)
}

fn font_size_or(v: f32, default: f32) -> f32 {
    if v.is_finite() && FONT_SIZE_RANGE.contains(&v) {
        v
    } else {
        default
    }
}

impl Appearance {
    /// The UI font size to apply: the stored value, or the default when unset or out of range.
    pub fn ui_font_size(&self) -> f32 {
        font_size_or(self.ui_font_size, DEFAULT_UI_FONT_SIZE)
    }

    /// The transcript font size to apply: the stored value, or the default when unset or out of range.
    pub fn transcript_font_size(&self) -> f32 {
        font_size_or(self.transcript_font_size, DEFAULT_TRANSCRIPT_FONT_SIZE)
    }

    /// The interface zoom to apply: the stored one kept in `ZOOM_MIN..=ZOOM_MAX` (a file that says
    /// 10 opens at 3, never unusably large), 1 where it isn't a number.
    pub fn zoom(&self) -> f32 {
        clamp_zoom(self.zoom)
    }

    /// The glass's tint to draw with, when glass is on: the stored one, kept in its range.
    pub fn glass_tint(&self) -> Option<f32> {
        self.glass.then(|| {
            if self.glass_tint.is_finite() {
                self.glass_tint.clamp(0.2, 0.95)
            } else {
                0.6
            }
        })
    }
}

impl Appearance {
    /// The user chose something about how Trek looks: anything but what it starts with.
    pub fn is_chosen(&self) -> bool {
        let start = Self {
            // Trek's own note, not a choice.
            windows_opaque_applied: self.windows_opaque_applied,
            ..Self::default()
        };
        *self != start
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            ui_font_size: DEFAULT_UI_FONT_SIZE,
            transcript_font_size: DEFAULT_TRANSCRIPT_FONT_SIZE,
            zoom: 1.0,
            code_font_size: 12.5,
            reduce_motion: false,
            motion_scale: 1.0,
            background: None,
            background_placement: BackgroundPlacement::NewThread,
            background_dim: 0.35,
            glass: false,
            glass_tint: 0.6,
            windows_opaque_applied: cfg!(windows),
            app_icon: AppIcon::Night,
            trek_theme: crate::themes::DEFAULT.into(),
            own_look: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inbox {
    /// Settle finished threads after this many idle days (0 = never).
    pub auto_settle_days: u32,
    pub auto_settle_on_merge: bool,
}

impl Default for Inbox {
    fn default() -> Self {
        Self {
            auto_settle_days: 3,
            auto_settle_on_merge: true,
        }
    }
}

/// The threads an agent may list, read and message besides those it started or handed off to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OtherThreads {
    #[default]
    Off,
    Project,
    All,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Permissions {
    /// Full access must be unlocked once before it appears in the composer.
    pub full_access_unlocked: bool,
    pub other_threads: OtherThreads,
    /// Rules on top of a thread's level (`permission_rules`). `Workspace::save_settings` puts
    /// them in force.
    pub rules: Vec<crate::permission_rules::PermissionRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Import {
    pub claude_code: bool,
    pub codex: bool,
    pub opencode: bool,
    /// Only index threads updated within this many days (0 = all).
    pub max_age_days: u32,
}

impl Default for Import {
    fn default() -> Self {
        Self {
            claude_code: true,
            codex: true,
            opencode: true,
            max_age_days: 90,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    Stable,
    Beta,
    Nightly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    pub channel: Channel,
    pub auto_check: bool,
    pub auto_download: bool,
    /// Where releases come from: a GitHub releases URL, a manifest URL template with `{channel}`,
    /// or one manifest URL ending in `.json` (see `update::manifest_urls`).
    pub feed_url: String,
    /// The version whose "What's new" the user has seen. Behind the running version after an
    /// update, until they open it.
    pub seen_notes: String,
    /// The version the user skipped: the sidebar doesn't offer it. A newer one is offered as usual.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub skipped: String,
    /// The last update Trek started up from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated: Option<Updated>,
    /// Look for new versions of the agent CLIs (`agent_update`) at launch and every 12 hours.
    pub check_agents: bool,
    /// Windows: update the installed Trek while it's closed, every half hour while the user is
    /// signed in (a scheduled task runs `trek-mcp win-update`: `update::closed::task`).
    pub while_closed: bool,
}

/// An update that was installed: from which version to which, and when (milliseconds since 1970).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Updated {
    pub from: String,
    pub to: String,
    pub at: i64,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            // The build's own: a nightly installed on a computer new to Trek stays on Nightly,
            // rather than moving to the next stable release at its first check.
            channel: crate::changelog::channel_of(&crate::update::current_version()),
            auto_check: true,
            auto_download: true,
            feed_url: crate::update::OFFICIAL_FEED.into(),
            seen_notes: String::new(),
            skipped: String::new(),
            updated: None,
            check_agents: true,
            while_closed: false,
        }
    }
}

/// The placeholder feed earlier builds saved before Trek had a published home.
const RETIRED_FEED_PREFIX: &str = "https://github.com/trek-app/trek/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotifyMode {
    Off,
    Banner,
    Sound,
    BannerAndSound,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    pub mode: NotifyMode,
    pub only_when_unfocused: bool,
    pub dock_badge: bool,
    pub menu_bar_icon: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            mode: NotifyMode::BannerAndSound,
            only_when_unfocused: true,
            dock_badge: true,
            menu_bar_icon: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Onboarding {
    /// Through some onboarding at least once: Trek has been set up here before (threads are
    /// imported at launch, and an onboarding shown again is a refresher).
    pub completed: bool,
    /// The onboarding version last finished (or skipped). Below [`ONBOARDING_VERSION`], the
    /// next launch shows onboarding: on a first run, and once more for everyone when a new
    /// onboarding ships. 0: from before versions were kept.
    pub version: u32,
    /// The step an unfinished onboarding was left on (its key), so the next launch picks up
    /// there. `None` once it's finished.
    pub step: Option<String>,
    /// The setup steps settled with Done or Continue (their keys), whatever was chosen on them:
    /// Get Set Up ticks them off. (Kept under the name it had when opening a step was enough, so
    /// what was ticked then stays ticked.)
    #[serde(rename = "seen")]
    pub kept: Vec<String>,
    /// The setup steps opened at least once (their keys): the card under a new thread doesn't
    /// suggest them again.
    pub looked: Vec<String>,
    /// Setup is behind the user: everything on its list was done once, or they put it away. Its
    /// page in Settings and its card under a new thread go together, and don't come back by
    /// themselves. (Kept under the name it had when only the card could be put away.)
    #[serde(rename = "card_dismissed")]
    pub setup_over: bool,
    /// The features Trek has asked for macOS permissions for in context (`asked_for`): each asks
    /// by itself once; after that only the feature's own button or Settings asks again.
    pub asked: Vec<String>,
}

/// `key` into `list`, if it isn't there yet.
fn once(list: &mut Vec<String>, key: &str) -> bool {
    let new = !list.iter().any(|k| k == key);
    if new {
        list.push(key.to_string());
    }
    new
}

/// The onboarding this build shows. Bump it when onboarding changes enough that everyone should
/// see it once more (and the `[onboarding] version` the test and verify profiles write).
pub const ONBOARDING_VERSION: u32 = 2;

impl Onboarding {
    /// Onboarding shows at launch: never finished, or finished before this version shipped.
    pub fn due(&self) -> bool {
        self.version < ONBOARDING_VERSION
    }

    /// Finished or skipped: not shown again until the next version.
    pub fn finish(&mut self) {
        self.completed = true;
        self.version = self.version.max(ONBOARDING_VERSION);
        self.step = None;
    }

    /// Setup step `key` was settled as it is: Done or Continue on it. False when it already was.
    pub fn keep(&mut self, key: &str) -> bool {
        once(&mut self.kept, key)
    }

    pub fn has_kept(&self, key: &str) -> bool {
        self.kept.iter().any(|k| k == key)
    }

    /// Setup step `key` was opened. False when it already had been.
    pub fn look_at(&mut self, key: &str) -> bool {
        once(&mut self.looked, key)
    }

    pub fn has_looked_at(&self, key: &str) -> bool {
        self.looked.iter().any(|k| k == key)
    }

    /// Feature `key` asked for its permissions by itself: never again on its own. False when it
    /// already had.
    pub fn ask_once(&mut self, key: &str) -> bool {
        once(&mut self.asked, key)
    }

    /// Settings that exist but couldn't be read: whoever wrote them was set up, so onboarding
    /// doesn't take over the window (and saving is blocked anyway).
    fn assume_done(&mut self) {
        self.completed = true;
        self.version = ONBOARDING_VERSION;
    }
}

/// A server that speaks OpenAI's Chat Completions, added in Settings › Models
/// (`custom_endpoint`). Its key, when it has one, is in the platform's secret store under `id`,
/// never in this file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomEndpoint {
    /// `custom-` and eight hex digits: the provider id, and the name of its key and model list.
    pub id: String,
    pub name: String,
    /// As `custom_endpoint::normalize` gives it.
    pub base_url: String,
    /// Model ids typed by hand, for a server that doesn't list its own (or lists too few).
    #[serde(default)]
    pub models: Vec<String>,
}

impl Settings {
    pub fn load() -> Settings {
        Self::load_checked().0
    }

    /// The settings file, read as well as it can be: a value this build can't read (a typo, or a
    /// choice a newer Trek added) falls back to its default alone, and a file that isn't TOML at
    /// all leaves every setting at its default with saving refused, so it's never written over.
    /// Either way a copy of the file is kept, and the problem returned for the user to see.
    pub fn load_checked() -> (Settings, Option<LoadProblem>) {
        Self::load_from(&crate::paths::settings_file())
    }

    fn load_from(path: &std::path::Path) -> (Settings, Option<LoadProblem>) {
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Self::migrated(Settings::default()), None);
            }
            // A file that is there but can't be read (permissions, a lock) isn't a fresh install:
            // run on defaults and refuse to save over it.
            Err(e) => {
                let mut s = Settings::default();
                s.onboarding.assume_done();
                s.guard.block("settings.toml couldn't be read");
                return (
                    Self::migrated(s),
                    Some(LoadProblem {
                        backup: None,
                        dropped: vec![],
                        unreadable: true,
                        error: e.to_string(),
                    }),
                );
            }
        };
        let (s, problem) = Self::parse(&text);
        let problem = problem.map(|mut p| {
            tracing::warn!("settings: {}; dropped: {:?}", p.error, p.dropped);
            p.backup = back_up(path, &text);
            p
        });
        (Self::migrated(s), problem)
    }

    /// `text` as settings, salvaging what can be read (see `load_checked`). No copy is made.
    pub fn parse(text: &str) -> (Settings, Option<LoadProblem>) {
        let table = match toml::from_str::<toml::Table>(text) {
            Ok(t) => t,
            Err(e) => {
                let mut s = Settings::default();
                // Whoever wrote a settings file got past onboarding.
                if !text.trim().is_empty() {
                    s.onboarding.assume_done();
                }
                s.guard.block("settings.toml couldn't be read");
                return (
                    s,
                    Some(LoadProblem {
                        backup: None,
                        dropped: vec![],
                        unreadable: true,
                        error: e.to_string(),
                    }),
                );
            }
        };
        let error = match toml::Value::Table(table.clone()).try_into::<Settings>() {
            Ok(mut s) => {
                s.keep_unknown(&table);
                return (s, None);
            }
            Err(e) => e.to_string(),
        };
        let mut kept = toml::Table::new();
        let mut dropped = vec![];
        salvage::<Settings>(&table, &mut vec![], &mut kept, &mut dropped);
        let salvaged = kept.clone();
        let mut s = toml::Value::Table(kept)
            .try_into::<Settings>()
            .unwrap_or_else(|_| {
                dropped = table.keys().map(|k| vec![k.clone()]).collect();
                Settings::default()
            });
        let defaults = toml::Value::try_from(&s).ok();
        s.guard.kept = dropped
            .iter()
            .filter_map(|p| {
                Some((
                    p.clone(),
                    value_at(&toml::Value::Table(table.clone()), p)?.clone(),
                    defaults.as_ref().and_then(|d| value_at(d, p)).cloned(),
                ))
            })
            .collect();
        // What was read cleanly: unknown keys are looked for there, past the unreadable values.
        s.keep_unknown(&salvaged);
        let dropped = dropped.iter().map(|p| p.join(".")).collect();
        (
            s,
            Some(LoadProblem {
                backup: None,
                dropped,
                unreadable: false,
                error,
            }),
        )
    }

    /// Remember the keys of the file that this build has no setting for (a newer build's, or one
    /// added by hand), so `to_toml` writes them back. A key is unknown when leaving it out of the
    /// file changes nothing about the settings read.
    fn keep_unknown(&mut self, table: &toml::Table) {
        fn walk(
            node: &toml::Table,
            path: &mut Vec<String>,
            all: &toml::Table,
            base: &toml::Value,
            kept: &mut Vec<(Vec<String>, toml::Value, Option<toml::Value>)>,
        ) {
            for (k, v) in node {
                path.push(k.clone());
                if let Some(known) = value_at(base, path) {
                    if let (toml::Value::Table(t), true) = (v, known.is_table()) {
                        walk(t, path, all, base, kept);
                    }
                } else if !kept.iter().any(|(p, ..)| path.starts_with(p)) {
                    // The file without this key, read again.
                    let mut without = toml::Value::Table(all.clone());
                    if let Some(parent) = path[..path.len() - 1]
                        .iter()
                        .try_fold(&mut without, |v, k| v.as_table_mut()?.get_mut(k))
                        .and_then(toml::Value::as_table_mut)
                    {
                        parent.remove(k);
                    }
                    let same = without
                        .try_into::<Settings>()
                        .ok()
                        .and_then(|s| toml::Value::try_from(&s).ok());
                    if same.as_ref() == Some(base) {
                        kept.push((path.clone(), v.clone(), None));
                    }
                }
                path.pop();
            }
        }
        if let Ok(base) = toml::Value::try_from(&*self) {
            walk(table, &mut vec![], table, &base, &mut self.guard.kept);
        }
    }

    fn migrated(mut s: Settings) -> Settings {
        s.migrate();
        s
    }

    /// Bring older files up to date. Font sizes were saved (13 / 14) before Trek applied them; those
    /// untouched defaults become the sizes the app actually renders at, so nothing shrinks. The
    /// update feed pointed at a placeholder repository before releases were published. Windows
    /// gave up see-through windows (`keep_windows_opaque`). Connections added from Trek's list
    /// under a command that has stopped working get the one that works.
    pub fn migrate(&mut self) {
        let a = &mut self.appearance;
        if a.ui_font_size == 13.0 && a.transcript_font_size == 14.0 {
            a.ui_font_size = DEFAULT_UI_FONT_SIZE;
            a.transcript_font_size = DEFAULT_TRANSCRIPT_FONT_SIZE;
        }
        let feed = self.updates.feed_url.trim();
        if feed.is_empty() || feed.starts_with(RETIRED_FEED_PREFIX) {
            self.updates.feed_url = crate::update::OFFICIAL_FEED.into();
        }
        keep_windows_opaque(self, cfg!(windows));
        crate::mcp_catalog::bring_up_to_date(&mut self.tools.mcp_servers);
    }

    /// The file's text for these settings: values `load` couldn't read go back in unless the
    /// setting was changed since.
    pub fn to_toml(&self) -> anyhow::Result<String> {
        if self.guard.kept.is_empty() {
            return Ok(toml::to_string_pretty(self)?);
        }
        let mut value = toml::Value::try_from(self)?;
        for (path, raw, default) in &self.guard.kept {
            if value_at(&value, path) == default.as_ref() {
                set_at(&mut value, path, raw.clone());
            }
        }
        Ok(toml::to_string_pretty(&value)?)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        use std::io::Write as _;
        if let Some(why) = self.guard.blocked() {
            anyhow::bail!("not saved: {why}");
        }
        // A temp file of each save's own: two saves at once (two Treks, or tests side by side)
        // mustn't rename each other's half-written file into place.
        static SAVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = crate::paths::settings_file();
        let n = SAVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!("toml.{}-{n}.tmp", std::process::id()));
        let text = match &self.guard.aside {
            Some(theirs) => {
                let mut file = self.clone();
                theirs.apply(&mut file);
                file.to_toml()?
            }
            None => self.to_toml()?,
        };
        // On disk before the rename: after a power cut, an empty file would read as defaults.
        let saved = std::fs::File::create(&tmp)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all()))
            .and_then(|_| std::fs::rename(&tmp, &path));
        if saved.is_err() {
            let _ = std::fs::remove_file(&tmp);
        } else if let Some(dir) = path.parent().and_then(|d| std::fs::File::open(d).ok()) {
            let _ = dir.sync_all();
        }
        Ok(saved?)
    }
}

/// Windows opens opaque after the update that made that its default: a file saved with glass, or
/// with art behind the whole window, has both put away, once. The art stays chosen, in the
/// New-thread panel, which is opaque. Settings offers both, so choosing them again sticks.
fn keep_windows_opaque(s: &mut Settings, windows: bool) {
    if !windows || s.appearance.windows_opaque_applied {
        return;
    }
    let a = &mut s.appearance;
    a.windows_opaque_applied = true;
    a.glass = false;
    if a.background_placement == BackgroundPlacement::Everywhere {
        a.background_placement = BackgroundPlacement::NewThread;
    }
}

/// Copy `text` (the file at `path`) to `settings.toml.bad-<time>` beside it, unless the latest
/// copy already holds it.
fn back_up(path: &std::path::Path, text: &str) -> Option<std::path::PathBuf> {
    let dir = path.parent()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let prefix = format!("{name}.bad-");
    let latest = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|f| f.to_string_lossy().starts_with(&prefix))
        })
        .max();
    if let Some(latest) = latest.filter(|l| std::fs::read_to_string(l).is_ok_and(|t| t == text)) {
        return Some(latest);
    }
    let copy = dir.join(format!(
        "{prefix}{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    std::fs::write(&copy, text).ok().map(|_| copy)
}

/// Keep from `node` (the table at `path` of the file) into `kept` every value `T` reads on its
/// own; a table that doesn't is gone through key by key. What's left out goes in `dropped`.
fn salvage<T: serde::de::DeserializeOwned>(
    node: &toml::Table,
    path: &mut Vec<String>,
    kept: &mut toml::Table,
    dropped: &mut Vec<Vec<String>>,
) {
    for (k, v) in node {
        path.push(k.clone());
        let mut probe = toml::Value::Table(toml::Table::new());
        set_at(&mut probe, path, v.clone());
        if probe.try_into::<T>().is_ok() {
            let mut root = toml::Value::Table(std::mem::take(kept));
            set_at(&mut root, path, v.clone());
            if let toml::Value::Table(t) = root {
                *kept = t;
            }
        } else if let toml::Value::Table(t) = v {
            salvage::<T>(t, path, kept, dropped);
        } else if let toml::Value::Array(items) = v
            && items.iter().all(toml::Value::is_table)
        {
            // A list of tables (the MCP servers): one bad entry shouldn't take the others along.
            let good: Vec<toml::Value> = items
                .iter()
                .filter(|item| {
                    let mut probe = toml::Value::Table(toml::Table::new());
                    set_at(&mut probe, path, toml::Value::Array(vec![(*item).clone()]));
                    probe.try_into::<T>().is_ok()
                })
                .cloned()
                .collect();
            if !good.is_empty() {
                let mut root = toml::Value::Table(std::mem::take(kept));
                set_at(&mut root, path, toml::Value::Array(good));
                if let toml::Value::Table(t) = root {
                    *kept = t;
                }
            }
            dropped.push(path.clone());
        } else {
            dropped.push(path.clone());
        }
        path.pop();
    }
}

fn value_at<'a>(v: &'a toml::Value, path: &[String]) -> Option<&'a toml::Value> {
    path.iter().try_fold(v, |v, k| v.as_table()?.get(k))
}

/// Put `value` at `path` in `root`, making the tables on the way.
fn set_at(root: &mut toml::Value, path: &[String], value: toml::Value) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut node = root;
    for k in parents {
        let Some(t) = node.as_table_mut() else { return };
        node = t
            .entry(k.clone())
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    }
    if let Some(t) = node.as_table_mut() {
        t.insert(last.clone(), value);
    }
}

/// API keys and MCP server tokens in the macOS Keychain (or platform secret store), through
/// `keychain`: every read here is quiet (a key another build of Trek saved reads as locked, never
/// a password prompt); only the `unlock_*` calls, for an Allow access button, may prompt.
pub mod secrets {
    use crate::keychain::{self, Lookup};
    use std::collections::BTreeMap;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    pub fn set_api_key(provider: &str, key: &str) -> anyhow::Result<()> {
        // A provider's name never takes a connection's.
        anyhow::ensure!(
            !keychain::is_mcp(provider),
            "{provider} isn't a provider's name"
        );
        keychain::write(provider, key)?;
        crate::session_secrets::remember(&format!("{provider} API key"), key);
        Ok(())
    }

    /// The Keychain account for header `header` of MCP server `server` (its own namespace, so
    /// it can't collide with a provider's API key).
    pub fn mcp_account(server: &str, header: &str) -> String {
        format!("mcp-header:{server}:{}", header.to_ascii_lowercase())
    }

    /// The same for its environment variable `var` (names are case-sensitive there).
    pub fn mcp_env_account(server: &str, var: &str) -> String {
        format!("mcp-env:{server}:{var}")
    }

    pub fn set_mcp_header(server: &str, header: &str, value: &str) -> anyhow::Result<()> {
        keychain::write(&mcp_account(server, header), value)
    }

    pub fn mcp_header(server: &str, header: &str) -> Option<String> {
        keychain::read(&mcp_account(server, header)).found()
    }

    pub fn delete_mcp_header(server: &str, header: &str) -> anyhow::Result<()> {
        keychain::delete(&mcp_account(server, header))
    }

    pub fn set_mcp_env(server: &str, var: &str, value: &str) -> anyhow::Result<()> {
        keychain::write(&mcp_env_account(server, var), value)
    }

    pub fn mcp_env(server: &str, var: &str) -> Option<String> {
        keychain::read(&mcp_env_account(server, var)).found()
    }

    pub fn delete_mcp_env(server: &str, var: &str) -> anyhow::Result<()> {
        keychain::delete(&mcp_env_account(server, var))
    }

    /// The most of a sign-in one Keychain item holds. Windows' Credential Manager takes 2,560
    /// bytes an item and keeps text as UTF-16, which is at most twice its UTF-8; a sign-in (two
    /// tokens, often long ones) can be more, so it's kept in parts.
    const SIGN_IN_PART: usize = 1200;

    /// The Keychain account for part `n` of what signing in to MCP server `server` gave. Part 0
    /// starts with how many parts there are.
    pub fn mcp_sign_in_account(server: &str, n: usize) -> String {
        match n {
            0 => format!("mcp-oauth:{server}"),
            n => format!("mcp-oauth:{server}:{n}"),
        }
    }

    /// `text` in parts of at most `SIGN_IN_PART` bytes, cut between characters.
    fn parts(text: &str) -> Vec<&str> {
        let mut out = vec![];
        let mut rest = text;
        while rest.len() > SIGN_IN_PART {
            let mut at = SIGN_IN_PART;
            while !rest.is_char_boundary(at) {
                at -= 1;
            }
            let (part, more) = rest.split_at(at);
            out.push(part);
            rest = more;
        }
        out.push(rest);
        out
    }

    /// Sign-ins that couldn't be saved, by server: what a renewal gave while the Keychain took
    /// nothing. A refresh token is often good for one use, so the one still saved may be spent.
    /// They're used from here, and saved when next asked for, or within a minute ([`save_unsaved`]).
    static UNSAVED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    /// One save or removal of a sign-in at a time, so a late save of an unsaved one can't land
    /// on a newer.
    static SAVING: Mutex<()> = Mutex::new(());

    fn unsaved() -> MutexGuard<'static, BTreeMap<String, String>> {
        UNSAVED.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn saving() -> MutexGuard<'static, ()> {
        SAVING.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keep what signing in to `server` gave (`trek_agents::mcp_oauth::Saved`, as text). When it
    /// can't be saved, what was saved stays whole.
    pub fn set_mcp_sign_in(server: &str, text: &str) -> anyhow::Result<()> {
        let _one = saving();
        let before = saved_mcp_sign_in(server);
        if let Err(e) = save_mcp_sign_in(server, text) {
            // Where its parts couldn't all be put back either, it's kept as an unsaved one is.
            if let Some(before) = before.filter(|b| saved_mcp_sign_in(server).as_ref() != Some(b)) {
                unsaved().entry(server.to_string()).or_insert(before);
            }
            return Err(e);
        }
        unsaved().remove(server);
        Ok(())
    }

    /// [`set_mcp_sign_in`] for what a renewal gave. One that can't be saved is still what
    /// [`mcp_sign_in`] gives for as long as Trek runs, and is saved as soon as it can be.
    pub fn set_renewed_mcp_sign_in(server: &str, text: &str) -> anyhow::Result<()> {
        let _one = saving();
        let saved = save_mcp_sign_in(server, text);
        match &saved {
            Ok(()) => unsaved().remove(server),
            Err(_) => unsaved().insert(server.to_string(), text.to_string()),
        };
        saved
    }

    fn save_mcp_sign_in(server: &str, text: &str) -> anyhow::Result<()> {
        let was = mcp_sign_in_parts(server);
        let parts = parts(text);
        // The later parts first: part 0 names how many there are, so a save cut short leaves
        // the old count (and a sign-in that doesn't read, not half of two).
        let mut before = vec![];
        for (n, part) in parts.iter().enumerate().skip(1) {
            let account = mcp_sign_in_account(server, n);
            let old = keychain::read(&account).found();
            if let Err(e) = keychain::write(&account, part) {
                put_back(before);
                return Err(e);
            }
            before.extend(old.map(|old| (account, old)));
        }
        let head = format!("{}\n{}", parts.len(), parts[0]);
        if let Err(e) = keychain::write(&mcp_sign_in_account(server, 0), &head) {
            put_back(before);
            return Err(e);
        }
        for n in parts.len()..was {
            let _ = keychain::delete(&mcp_sign_in_account(server, n));
        }
        Ok(())
    }

    /// Parts of a sign-in whose new ones couldn't all be saved, as they were.
    fn put_back(before: Vec<(String, String)>) {
        for (account, old) in before {
            if keychain::write(&account, &old).is_err() {
                tracing::warn!("couldn't put back a part of a sign-in");
            }
        }
    }

    /// How many parts `server`'s saved sign-in has (0: none).
    fn mcp_sign_in_parts(server: &str) -> usize {
        keychain::read(&mcp_sign_in_account(server, 0))
            .found()
            .and_then(|head| head.split_once('\n')?.0.parse().ok())
            .unwrap_or(0)
    }

    /// What signing in to `server` gave, if it's still there whole.
    pub fn mcp_sign_in(server: &str) -> Option<String> {
        if unsaved().contains_key(server) {
            let _one = saving();
            // Saved, or signed out of, while this waited: read below.
            let text = unsaved().get(server).cloned();
            if let Some(text) = text {
                // Nobody asked for this save: it never has the desktop ask for the keyring's
                // password, and waits until the keyring is open.
                if !keychain::save_would_ask(&mcp_sign_in_account(server, 0))
                    && save_mcp_sign_in(server, &text).is_ok()
                {
                    unsaved().remove(server);
                    tracing::info!("the sign-in {server} is saved now");
                }
                return Some(text);
            }
        }
        saved_mcp_sign_in(server)
    }

    /// Save every sign-in that couldn't be, if it can be now without asking the user anything. Off the main thread: it waits for
    /// the Keychain.
    pub fn save_unsaved() {
        let servers: Vec<String> = unsaved().keys().cloned().collect();
        for server in servers {
            mcp_sign_in(&server);
        }
    }

    /// Whether nothing is kept for `server`: signed out of, not only unreadable just now.
    pub fn mcp_signed_out(server: &str) -> bool {
        !unsaved().contains_key(server)
            && keychain::read(&mcp_sign_in_account(server, 0)) == Lookup::Missing
    }

    fn saved_mcp_sign_in(server: &str) -> Option<String> {
        let head = keychain::read(&mcp_sign_in_account(server, 0)).found()?;
        let (count, first) = head.split_once('\n')?;
        let mut text = first.to_string();
        for n in 1..count.parse::<usize>().ok()? {
            text.push_str(&keychain::read(&mcp_sign_in_account(server, n)).found()?);
        }
        Some(text)
    }

    /// The Keychain account of the secret of the OAuth client the user made with `vendor`.
    pub fn oauth_client_account(vendor: &str) -> String {
        format!("oauth-client:{vendor}")
    }

    pub fn set_oauth_client_secret(vendor: &str, secret: &str) -> anyhow::Result<()> {
        keychain::write(&oauth_client_account(vendor), secret)
    }

    /// The secret of the client the user made with `vendor` (its ID is in the settings).
    pub fn oauth_client_secret(vendor: &str) -> Option<String> {
        keychain::read(&oauth_client_account(vendor)).found()
    }

    pub fn delete_oauth_client_secret(vendor: &str) {
        let _ = keychain::delete(&oauth_client_account(vendor));
    }

    /// Whether the last read of `server`'s sign-in found a part of it locked: a build of Trek
    /// signed some other way saved it (see `keychain`).
    pub fn mcp_sign_in_locked(server: &str) -> bool {
        keychain::locked().iter().any(|a| {
            a == &mcp_sign_in_account(server, 0)
                || a.starts_with(&format!("{}:", mcp_sign_in_account(server, 0)))
        })
    }

    /// Unlock `server`'s sign-in, part by part (macOS asks for each locked one): only for the
    /// user's Allow access, off the main thread. Each part is Trek's own to read from then on.
    /// Whether it reads whole now.
    pub fn unlock_mcp_sign_in(server: &str) -> bool {
        let Some(head) = keychain::unlock(&mcp_sign_in_account(server, 0)).found() else {
            return false;
        };
        let Some(count) = head
            .split_once('\n')
            .and_then(|(n, _)| n.parse::<usize>().ok())
        else {
            return false;
        };
        (1..count).all(|n| {
            keychain::unlock(&mcp_sign_in_account(server, n))
                .found()
                .is_some()
        })
    }

    pub fn delete_mcp_sign_in(server: &str) {
        let _one = saving();
        unsaved().remove(server);
        for n in (0..mcp_sign_in_parts(server).max(1)).rev() {
            let _ = keychain::delete(&mcp_sign_in_account(server, n));
        }
    }

    /// The key for `provider`: its environment variable if set, else the one saved in the Keychain.
    pub fn api_key(provider: &str) -> Option<String> {
        api_key_lookup(provider).found()
    }

    /// The same, saying whether a saved key is there but locked (the reason a send can't go).
    pub fn api_key_lookup(provider: &str) -> Lookup {
        // An isolated process (tests) doesn't take the developer's shell keys either.
        if !crate::paths::isolated()
            && let Some(env) = crate::catalog::direct_provider(provider).and_then(|p| p.env_key)
            && let Ok(v) = std::env::var(env)
            && !v.is_empty()
        {
            crate::session_secrets::remember(&format!("{provider} API key"), &v);
            return Lookup::Found(v);
        }
        stored_api_key_lookup(provider)
    }

    /// The key saved in the Keychain for `provider`, ignoring its environment variable (what
    /// Remove can remove).
    pub fn stored_api_key(provider: &str) -> Option<String> {
        stored_api_key_lookup(provider).found()
    }

    pub fn stored_api_key_lookup(provider: &str) -> Lookup {
        let found = keychain::read(provider);
        if let Lookup::Found(ref value) = found {
            crate::session_secrets::remember(&format!("{provider} API key"), value);
        }
        found
    }

    /// Read `provider`'s locked key, letting macOS ask the user's login password: only for
    /// their Allow access, off the main thread (it waits for their answer).
    pub fn unlock_api_key(provider: &str) -> Lookup {
        let found = keychain::unlock(provider);
        if let Lookup::Found(ref value) = found {
            crate::session_secrets::remember(&format!("{provider} API key"), value);
        }
        found
    }

    pub fn delete_api_key(provider: &str) -> anyhow::Result<()> {
        keychain::delete(provider)
    }

    /// Keychain account for an Anthropic organization key's workspace (`wrkspc_…`).
    /// Kept apart from the key named `anthropic`.
    const ANTHROPIC_WORKSPACE: &str = "anthropic-workspace";

    /// Workspace an organization-scoped Anthropic key must name (`anthropic-workspace-id`).
    /// `ANTHROPIC_WORKSPACE_ID` wins when set, the same way `ANTHROPIC_API_KEY` wins.
    pub fn anthropic_workspace() -> Option<String> {
        if !crate::paths::isolated()
            && let Ok(v) = std::env::var("ANTHROPIC_WORKSPACE_ID")
            && !v.trim().is_empty()
        {
            return Some(v.trim().to_string());
        }
        keychain::read(ANTHROPIC_WORKSPACE)
            .found()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    pub fn set_anthropic_workspace(id: &str) -> anyhow::Result<()> {
        let id = id.trim();
        if id.is_empty() {
            anyhow::bail!("Paste a workspace ID first");
        }
        keychain::write(ANTHROPIC_WORKSPACE, id)
    }

    pub fn delete_anthropic_workspace() -> anyhow::Result<()> {
        keychain::delete(ANTHROPIC_WORKSPACE)
    }
}

#[cfg(test)]
mod tests {
    /// A new install updates on the channel its build came from; a file that names a channel
    /// keeps it.
    #[test]
    fn a_new_install_stays_on_its_builds_channel() {
        let own = crate::changelog::channel_of(&crate::update::current_version());
        assert_eq!(super::Updates::default().channel, own);
        let chosen: Settings = toml::from_str("[updates]\nchannel = \"beta\"\n").unwrap();
        assert_eq!(chosen.updates.channel, super::Channel::Beta);
    }

    /// Every settings file saved before the tray was the default says `stay_in_tray = false`,
    /// chosen or not: Trek is kept in the tray all the same, until it's turned off under its new name.
    #[test]
    fn a_file_from_before_the_tray_was_the_default_keeps_trek_in_the_tray() {
        let old: Settings = toml::from_str(
            "[general]
stay_in_tray = false
",
        )
        .unwrap();
        assert!(old.general.stay_in_tray);
        let off: Settings = toml::from_str(
            "[general]
keep_in_tray = false
",
        )
        .unwrap();
        assert!(!off.general.stay_in_tray);
        assert!(
            toml::to_string(&off)
                .unwrap()
                .contains("keep_in_tray = false")
        );
    }

    #[test]
    fn the_sidebar_stays_in_its_range_and_folds_when_pulled_narrow() {
        use super::*;
        let room = 1000.;
        assert_eq!(fit_sidebar_width(10., room), MIN_SIDEBAR_WIDTH);
        assert_eq!(fit_sidebar_width(9000., room), MAX_SIDEBAR_WIDTH);
        assert_eq!(fit_sidebar_width(300., room), 300.);
        // A narrow window leaves less than the maximum, never less than the minimum.
        assert_eq!(fit_sidebar_width(400., 350.), 350.);
        assert_eq!(fit_sidebar_width(400., 100.), MIN_SIDEBAR_WIDTH);
        assert_eq!(fit_sidebar_width(f32::NAN, room), DEFAULT_SIDEBAR_WIDTH);
        assert_eq!(Layout::default().sidebar_width, DEFAULT_SIDEBAR_WIDTH);
        // Between the snap and the minimum it holds at the minimum; under the snap it folds.
        assert_eq!(
            sidebar_drag(SIDEBAR_SNAP_WIDTH + 1., room, false, true),
            SidebarDrag::Open(MIN_SIDEBAR_WIDTH)
        );
        assert_eq!(
            sidebar_drag(SIDEBAR_SNAP_WIDTH - 1., room, false, true),
            SidebarDrag::Folded
        );
        assert_eq!(
            sidebar_drag(320., room, false, true),
            SidebarDrag::Open(320.)
        );
        // Folded, it takes a little more than the snap to open again.
        assert_eq!(
            sidebar_drag(SIDEBAR_SNAP_WIDTH + 1., room, true, true),
            SidebarDrag::Folded
        );
        assert_eq!(
            sidebar_drag(
                SIDEBAR_SNAP_WIDTH + SIDEBAR_SNAP_HYSTERESIS + 1.,
                room,
                true,
                true
            ),
            SidebarDrag::Open(MIN_SIDEBAR_WIDTH)
        );
        // A list that can't fold (Settings') stops at the minimum.
        assert_eq!(
            sidebar_drag(0., room, false, false),
            SidebarDrag::Open(MIN_SIDEBAR_WIDTH)
        );
        // A settings file from before the width has the default.
        let old: Settings = toml::from_str("[layout]\nright_panel_width = 500.0\n").unwrap();
        assert_eq!(old.layout.sidebar_width, DEFAULT_SIDEBAR_WIDTH);
        let kept: Settings = toml::from_str("[layout]\nsidebar_width = 333.0\n").unwrap();
        assert_eq!(kept.layout.sidebar_width, 333.);
    }

    #[test]
    fn page_scheme_follows_trek_only_on_auto() {
        use super::PageScheme::*;
        assert!(Auto.is_dark(true) && !Auto.is_dark(false));
        assert!(Dark.is_dark(false) && !Light.is_dark(true));
        assert_eq!(
            [Auto.next(), Light.next(), Dark.next()],
            [Light, Dark, Auto]
        );
        let s: super::Settings =
            toml::from_str("[browser]\npage_scheme = \"dark\"\nforce_dark = true\n").unwrap();
        assert_eq!(s.browser.page_scheme, Dark);
        assert!(s.browser.force_dark);
        assert!(super::Settings::default().tools.simulator_follow);
        // Browser use is on, and shown, unless turned off; files from before it have it on.
        let t = super::Settings::default().tools;
        assert!(t.browser && t.browser_follow);
        let old: super::Settings = toml::from_str("[tools]\nvideo = false\n").unwrap();
        assert!(old.tools.browser && old.tools.browser_follow && !old.tools.video);
        assert!(
            old.tools.phone && old.tools.phone_follow,
            "iPhone tools on for old files too"
        );
    }

    use super::*;

    #[test]
    fn settings_round_trip_and_tolerate_missing_fields() {
        let s = Settings::default();
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), s);
        let partial: Settings = toml::from_str("[general]\nhand_holding = \"auto\"\n").unwrap();
        assert_eq!(partial.general.hand_holding, HandHolding::Auto);
        assert_eq!(partial.inbox.auto_settle_days, 3);
    }

    #[test]
    fn a_file_that_still_has_the_removed_inbox_keys_loads() {
        // `project_grouping` and `show_working_shelf` were saved but never read (#358). A file
        // written with them loads with no problem and keeps the rest of its [inbox]; like any
        // key this build has no setting for, they stay in the file on a save.
        let (mut s, problem) = Settings::parse(
            "[inbox]\nauto_settle_days = 7\nauto_settle_on_merge = false\nproject_grouping = \"folder\"\nshow_working_shelf = false\n",
        );
        assert!(problem.is_none(), "{problem:?}");
        assert_eq!(s.inbox.auto_settle_days, 7);
        assert!(!s.inbox.auto_settle_on_merge);
        s.inbox.auto_settle_days = 1;
        let back: toml::Table = toml::from_str(&s.to_toml().unwrap()).unwrap();
        assert_eq!(back["inbox"]["auto_settle_days"].as_integer(), Some(1));
        assert_eq!(back["inbox"]["project_grouping"].as_str(), Some("folder"));
        // A new file never writes them.
        let fresh = Settings::default().to_toml().unwrap();
        assert!(!fresh.contains("project_grouping") && !fresh.contains("show_working_shelf"));
    }

    #[test]
    fn a_split_is_kept_in_the_layout_and_none_writes_nothing() {
        // One thread, as ever: nothing about splits in the file, and files from before them load.
        let single = toml::to_string_pretty(&Settings::default()).unwrap();
        assert!(!single.contains("split"), "{single}");
        let old: Settings = toml::from_str("[layout]\nhub_open = false\n").unwrap();
        assert_eq!(old.layout.split, None);
        let mut s = Settings::default();
        s.layout.split = Some(SplitLayout {
            left: "a".into(),
            right: "b".into(),
            right_focused: true,
            ratio: 0.4,
        });
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), s);
    }

    #[test]
    fn the_usage_card_picks_automatically_until_the_user_picks() {
        // Files from before the choice existed: automatic, and nothing is written for it.
        let old: Settings = toml::from_str("[general]\nhand_holding = \"auto\"\n").unwrap();
        assert_eq!(old.usage.shown, None);
        assert!(!toml::to_string_pretty(&old).unwrap().contains("shown"));
        let mut s = Settings::default();
        s.usage.shown = Some(vec!["claude-code".into(), "acp:devin".into()]);
        let text = toml::to_string_pretty(&s).unwrap();
        assert!(text.contains("[usage]"), "{text}");
        assert_eq!(
            toml::from_str::<Settings>(&text).unwrap().usage.shown,
            s.usage.shown
        );
        // Unchecking every one is a choice too (an empty card), not a return to automatic.
        s.usage.shown = Some(vec![]);
        assert_eq!(
            toml::from_str::<Settings>(&toml::to_string_pretty(&s).unwrap())
                .unwrap()
                .usage
                .shown,
            Some(vec![])
        );
    }

    #[test]
    fn an_app_icon_from_before_the_mountain_is_todays_default() {
        // `ember` was the default (stones on an orange tile), an icon that is no more.
        let old: Settings = toml::from_str("[appearance]\napp_icon = \"ember\"\n").unwrap();
        assert_eq!(old.appearance.app_icon, AppIcon::Night);
        assert_eq!(AppIcon::default(), AppIcon::Night);
        assert_eq!(Settings::default().appearance.app_icon, AppIcon::Night);
        // It's written back under today's name.
        let text = toml::to_string_pretty(&old).unwrap();
        assert!(text.contains("app_icon = \"night\""), "{text}");
        for (name, icon) in [
            ("night", AppIcon::Night),
            ("paper", AppIcon::Paper),
            ("glass", AppIcon::Glass),
        ] {
            let s: Settings =
                toml::from_str(&format!("[appearance]\napp_icon = \"{name}\"\n")).unwrap();
            assert_eq!(s.appearance.app_icon, icon);
            let text = toml::to_string_pretty(&s).unwrap();
            assert!(text.contains(&format!("app_icon = \"{name}\"")), "{text}");
        }
    }

    #[test]
    fn the_terminal_shell_is_automatic_until_one_is_named() {
        let old: Settings = toml::from_str("[general]\nhand_holding = \"auto\"\n").unwrap();
        assert_eq!(
            old.terminal.shell, "",
            "files from before the key: the automatic choice"
        );
        let mut s = Settings::default();
        s.terminal.shell = r"C:\Program Files\PowerShell\7\pwsh.exe".into();
        let text = toml::to_string_pretty(&s).unwrap();
        assert!(text.contains("[terminal]"), "{text}");
        assert_eq!(
            toml::from_str::<Settings>(&text).unwrap().terminal.shell,
            s.terminal.shell
        );
        assert_eq!(
            toml::from_str::<Settings>("[terminal]\nshell = \"nu\"\n")
                .unwrap()
                .terminal
                .shell,
            "nu"
        );
    }

    #[test]
    fn terminal_links_ask_until_a_browser_is_chosen() {
        let old: Settings = toml::from_str("[terminal]\nshell = \"nu\"\n").unwrap();
        assert_eq!(
            old.terminal.open_links,
            OpenLinks::Ask,
            "files from before the key ask first"
        );
        for (choice, word) in [
            (OpenLinks::Ask, "ask"),
            (OpenLinks::BuiltIn, "built-in"),
            (OpenLinks::Default, "default"),
        ] {
            let mut s = Settings::default();
            s.terminal.open_links = choice;
            let text = toml::to_string_pretty(&s).unwrap();
            assert!(text.contains(&format!("open_links = \"{word}\"")), "{text}");
            assert_eq!(
                toml::from_str::<Settings>(&text)
                    .unwrap()
                    .terminal
                    .open_links,
                choice
            );
        }
        // A value from a later build is kept in the file but read as asking; the shell beside it survives.
        let (s, problem) =
            Settings::parse("[terminal]\nshell = \"nu\"\nopen_links = \"some-new-browser\"\n");
        assert_eq!(
            (s.terminal.shell.as_str(), s.terminal.open_links),
            ("nu", OpenLinks::Ask)
        );
        assert_eq!(
            problem.map(|p| p.dropped),
            Some(vec!["terminal.open_links".to_string()])
        );
        assert!(
            s.to_toml()
                .unwrap()
                .contains("open_links = \"some-new-browser\""),
            "written back as it was"
        );
    }

    #[test]
    fn mcp_servers_from_before_http_load_unchanged_and_http_ones_round_trip() {
        // A settings file written before remote servers existed.
        let old = "[tools]\ncomputer_use = true\n\n[[tools.mcp_servers]]\nname = \"github\"\ncommand = \"npx\"\nargs = [\"-y\", \"@modelcontextprotocol/server-github\"]\nenabled = true\n";
        let s: Settings = toml::from_str(old).unwrap();
        assert!(
            s.tools.computer_use && !s.tools.figma_desktop,
            "the Figma desktop server is opt-in"
        );
        assert!(s.tools.paper, "Paper's server is on unless turned off");
        assert_eq!(
            s.general.compact_claude_at(),
            Some(COMPACT_CLAUDE_AT),
            "Claude compacts near 400K unless told otherwise"
        );
        let off: Settings = toml::from_str("[general]\ncompact_claude_at = 0\n").unwrap();
        assert_eq!(off.general.compact_claude_at(), None);
        let gh = &s.tools.mcp_servers[0];
        assert_eq!(
            *gh,
            McpServerConfig::stdio(
                "github",
                "npx",
                vec!["-y".into(), "@modelcontextprotocol/server-github".into()]
            )
        );
        assert!(!gh.is_http());
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(
            toml::to_string(gh).unwrap(),
            "name = \"github\"\ncommand = \"npx\"\nargs = [\"-y\", \"@modelcontextprotocol/server-github\"]\nenabled = true\n",
            "a stdio server saves as it did"
        );
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), s);

        let mut s = Settings::default();
        s.tools.figma_desktop = true;
        s.tools.mcp_servers.push(McpServerConfig::http(
            "linear",
            "https://mcp.linear.app/mcp",
            vec![
                McpHeader {
                    name: "Authorization".into(),
                    value: String::new(),
                    secret: true,
                },
                McpHeader {
                    name: "X-Team".into(),
                    value: "core".into(),
                    secret: false,
                },
            ],
        ));
        let text = toml::to_string_pretty(&s).unwrap();
        assert!(
            !toml::to_string(&s.tools.mcp_servers[0])
                .unwrap()
                .contains("command"),
            "an HTTP server has no command"
        );
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), s);
    }

    /// One that wants a sign-in and never had one isn't for agents: Google's from the start, any
    /// other once its check found so. One with a token of the user's own, one that takes none, and
    /// one of their own are theirs to judge.
    #[test]
    fn a_listed_server_needs_its_sign_in_before_agents_get_it() {
        use crate::mcp_catalog::by_id;
        let listed = |id: &str| by_id(id).unwrap().server();
        let again = |s: &McpServerConfig| -> McpServerConfig {
            toml::from_str(&toml::to_string(s).unwrap()).unwrap()
        };
        for id in ["gmail", "bigquery"] {
            let mut s = listed(id);
            assert!(s.needs_sign_in(), "{id}");
            s.signed_in = true;
            assert!(!s.needs_sign_in(), "{id}, signed in");
        }
        // What an older Trek saved says nothing of it: agents keep it until a check does, and
        // what that found is kept, so it's known while the next is under way and after a restart.
        for id in ["linear", "outlook"] {
            let mut s = listed(id);
            assert!(!toml::to_string(&s).unwrap().contains("unsigned"), "{id}");
            assert!(!s.needs_sign_in(), "{id}, not checked yet");
            assert!(!s.found_open(true), "{id}: it answers, nothing new");
            assert!(s.found_open(false) && s.needs_sign_in(), "{id}");
            assert!(!s.found_open(false), "{id}: nothing new");
            assert!(again(&s).needs_sign_in(), "{id}, kept");
            assert!(s.found_open(true) && !s.needs_sign_in(), "{id}");
        }
        // Once signed in to, one whose sign-in ended has still had one.
        let mut linear = listed("linear");
        linear.signed_in = true;
        let mut outlook = listed("outlook");
        outlook.signed_in_as = "sam@example.com".into();
        for mut s in [linear, outlook] {
            assert!(!s.found_open(false) && !s.needs_sign_in(), "{}", s.name);
        }
        for mut s in [
            listed("github"),
            listed("context7"),
            listed("googlecolab"),
            McpServerConfig::http("mine", "https://mcp.example.com/mcp", vec![]),
            McpServerConfig::stdio("mine", "my-server", vec![]),
        ] {
            assert!(!s.found_open(false) && !s.needs_sign_in(), "{}", s.name);
        }
        let mut with_token = listed("gmail");
        with_token.headers.push(McpHeader {
            name: "Authorization".into(),
            value: String::new(),
            secret: true,
        });
        assert!(!with_token.needs_sign_in());
        // A header that's no token lets nobody in.
        with_token.headers[0].name = "Accept".into();
        assert!(with_token.needs_sign_in());
    }

    /// New accounts go as Trek unless the user picked their own client, and either can be asked
    /// for by name. Google Cloud's servers have the user's alone.
    #[test]
    fn a_sign_in_can_go_as_either_client() {
        use crate::mcp_catalog::{GOOGLE, GOOGLE_CLOUD, with_trek_clients_for_tests};
        let own = |c: Option<SignInClient>| c.map(|c| c.is_own());
        let mut tools = Tools::default();
        assert_eq!(tools.sign_in_client(&GOOGLE), None);
        with_trek_clients_for_tests(true);
        assert_eq!(own(tools.sign_in_client(&GOOGLE)), Some(false));
        assert_eq!(tools.client_of(&GOOGLE, true), None, "none of theirs");
        tools.set_oauth_client("google", "123-mine");
        assert_eq!(own(tools.sign_in_client(&GOOGLE)), Some(false));
        assert_eq!(tools.client_of(&GOOGLE, true).unwrap().id(), "123-mine");
        tools.pick_own_client("google", true);
        assert_eq!(own(tools.sign_in_client(&GOOGLE)), Some(true));
        assert_eq!(own(tools.client_of(&GOOGLE, false)), Some(false));
        for picked in [true, false] {
            tools.pick_own_client("google", picked);
            assert_eq!(own(tools.sign_in_client(&GOOGLE_CLOUD)), Some(true));
            assert_eq!(tools.client_of(&GOOGLE_CLOUD, false), None);
        }
        with_trek_clients_for_tests(false);
        assert_eq!(own(tools.sign_in_client(&GOOGLE)), Some(true));
    }

    #[test]
    fn an_mcp_servers_tokens_go_to_the_keychain_and_follow_it() {
        // Values typed in are moved out of the settings file; only the names are saved.
        let mut gh = McpServerConfig::parse(
            "gh-keys",
            "GITHUB_TOKEN=ghp_1 LOG=debug npx -y @modelcontextprotocol/server-github",
        )
        .unwrap();
        gh.headers.push(McpHeader {
            name: "X-Key".into(),
            value: "header-key".into(),
            secret: false,
        });
        let before = gh.without_values();
        gh.stash_secrets(None).unwrap();
        assert_eq!(before, gh, "known before it's saved");
        assert!(gh.env.iter().all(|e| e.secret && e.value.is_empty()) && gh.headers[0].secret);
        let saved = toml::to_string(&gh).unwrap();
        assert!(
            !saved.contains("ghp_1") && saved.contains("GITHUB_TOKEN"),
            "{saved}"
        );
        assert_eq!(toml::from_str::<McpServerConfig>(&saved).unwrap(), gh);
        assert_eq!(
            gh.resolved_env(),
            [
                ("GITHUB_TOKEN".to_string(), "ghp_1".to_string()),
                ("LOG".into(), "debug".into())
            ]
        );
        assert_eq!(
            gh.resolved_headers(),
            [("X-Key".to_string(), "header-key".to_string())]
        );
        assert!(
            crate::session_secrets::scrub("token ghp_1", &crate::session_secrets::known())
                .to_string()
                .contains("hidden")
        );
        assert!(
            crate::session_secrets::scrub("header header-key", &crate::session_secrets::known())
                .to_string()
                .contains("hidden")
        );

        // Edited and renamed: a value left as it was moves with it, a new one replaces it, and
        // what the old name kept is let go of.
        let mut edited =
            McpServerConfig::parse("gh-keys-2", &gh.command_line().replace("LOG=…", "LOG=info"))
                .unwrap();
        edited.headers = gh.headers.clone();
        edited.stash_secrets(Some("gh-keys")).unwrap();
        gh.forget_secrets(Some(&edited));
        assert_eq!(
            edited.resolved_env(),
            [
                ("GITHUB_TOKEN".to_string(), "ghp_1".to_string()),
                ("LOG".into(), "info".into())
            ]
        );
        assert_eq!(
            edited.resolved_headers(),
            [("X-Key".to_string(), "header-key".to_string())]
        );
        assert!(gh.resolved_env().is_empty() && gh.resolved_headers().is_empty());
        // A kept value with nothing saved behind it is an error, not an empty token.
        assert!(
            McpServerConfig::parse("new", "A=… run")
                .unwrap()
                .stash_secrets(Some("nothing"))
                .is_err()
        );

        // Edited in place: what it still uses stays.
        let mut again = McpServerConfig::parse("gh-keys-2", &edited.command_line()).unwrap();
        again.stash_secrets(Some("gh-keys-2")).unwrap();
        edited.forget_secrets(Some(&again));
        assert_eq!(again.resolved_env().len(), 2);
        again.forget_secrets(None);
        assert!(
            again.resolved_env().is_empty(),
            "removed, its tokens go too"
        );
    }

    /// A sign-in 0.4.79 to 0.4.82 kept, in parts, reads whole after the update, and from then on
    /// from Trek's own store, part by part.
    #[test]
    fn a_sign_in_an_older_build_kept_reads_whole_after_the_update() {
        let long = format!(
            "{{\"access\":\"{}\",\"refresh\":\"r-1\"}}",
            "a".repeat(3000)
        );
        // Saved as those builds saved it: in parts, the same as now.
        secrets::set_mcp_sign_in("survives", &long).unwrap();
        let head = crate::keychain::read(&secrets::mcp_sign_in_account("survives", 0)).found();
        let parts: usize = head.unwrap().split_once('\n').unwrap().0.parse().unwrap();
        assert!(parts > 1);
        // Every part read, then gone from Trek's own store, then all in the older one at once.
        let saved: Vec<(String, String)> = (0..parts)
            .map(|n| secrets::mcp_sign_in_account("survives", n))
            .map(|a| (a.clone(), crate::keychain::read(&a).found().unwrap()))
            .collect();
        for (account, _) in &saved {
            crate::keychain::delete(account).unwrap();
        }
        for (account, part) in &saved {
            crate::keychain::plant_shared(account, part);
        }
        for _ in 0..2 {
            assert_eq!(
                secrets::mcp_sign_in("survives").as_deref(),
                Some(long.as_str())
            );
            assert!(!secrets::mcp_sign_in_locked("survives"));
        }
        for n in 0..parts {
            let account = secrets::mcp_sign_in_account("survives", n);
            assert!(!crate::keychain::in_older_store(&account), "part {n} moved");
        }
        secrets::delete_mcp_sign_in("survives");
        assert_eq!(secrets::mcp_sign_in("survives"), None);
    }

    /// One a build signed some other way saved for itself (0.4.78 and before) is locked:
    /// Connections says so, and Allow access makes it Trek's own, part by part.
    #[test]
    fn a_sign_in_an_older_build_saved_is_offered_to_allow_and_then_kept() {
        let mut server = McpServerConfig::http("older", "https://mcp.example.com/mcp", vec![]);
        server.signed_in = true;
        let (head, rest) = ("2\n{\"access\":\"a-1\",", "\"refresh\":\"r-1\"}");
        crate::keychain::plant_locked(&secrets::mcp_sign_in_account("older", 0), head);
        crate::keychain::plant_locked(&secrets::mcp_sign_in_account("older", 1), rest);
        assert_eq!(secrets::mcp_sign_in("older"), None);
        assert_eq!(server.locked_secrets(), ["sign-in"]);
        assert_eq!(server.unlock_secrets(), 0, "nothing still locked");
        let whole = r#"{"access":"a-1","refresh":"r-1"}"#;
        assert_eq!(secrets::mcp_sign_in("older").as_deref(), Some(whole));
        assert!(server.locked_secrets().is_empty());
        // Read quietly from then on.
        assert_eq!(secrets::mcp_sign_in("older").as_deref(), Some(whole));
        assert!(server.locked_secrets().is_empty());
    }

    /// A renewed sign-in that can't be saved, whichever part of it, leaves the one before whole,
    /// is used meanwhile, and is saved when it can be. Signing out takes it too.
    #[test]
    fn a_renewed_sign_in_that_cant_be_saved_isnt_lost() {
        let text = |of: &str| format!("{of}:{}", of.repeat(2600));
        let (old, new) = (text("o"), text("n"));
        let account = |n| secrets::mcp_sign_in_account("full", n);
        // As a Trek started afresh reads it: from the Keychain alone.
        let saved = || {
            let part = |n| crate::keychain::read(&account(n)).found();
            let (count, first) = part(0)?
                .split_once('\n')
                .map(|(c, f)| (c.to_string(), f.to_string()))?;
            let rest: Option<String> = (1..count.parse().ok()?).map(part).collect();
            Some(first + &rest?)
        };
        for full in 0..3 {
            secrets::set_mcp_sign_in("full", &old).unwrap();
            crate::keychain::refuse_saves(&account(full), true);
            // A sign-in of the user's own that fails is only that: they're told.
            assert!(secrets::set_mcp_sign_in("full", &new).is_err());
            assert_eq!(secrets::mcp_sign_in("full"), Some(old.clone()));
            assert!(secrets::set_renewed_mcp_sign_in("full", &new).is_err());
            assert_eq!(saved(), Some(old.clone()), "part {full}");
            assert_eq!(secrets::mcp_sign_in("full"), Some(new.clone()));
            crate::keychain::refuse_saves(&account(full), false);
            assert_eq!(secrets::mcp_sign_in("full"), Some(new.clone()));
            assert_eq!(saved(), Some(new.clone()), "part {full}");
        }
        crate::keychain::refuse_saves(&account(0), true);
        assert!(secrets::set_renewed_mcp_sign_in("full", &old).is_err());
        secrets::delete_mcp_sign_in("full");
        crate::keychain::refuse_saves(&account(0), false);
        assert_eq!(secrets::mcp_sign_in("full"), None);
    }

    /// While the keyring is locked, a renewed sign-in waits in memory: nothing is read or saved, so no
    /// window asks for the keyring's password. Once it's open, it's saved, and once only.
    #[test]
    fn a_locked_keyring_isnt_opened_to_save_a_renewed_sign_in() {
        let account = secrets::mcp_sign_in_account("shut", 0);
        crate::keychain::refuse_saves(&account, true);
        assert!(secrets::set_renewed_mcp_sign_in("shut", "renewed").is_err());
        crate::keychain::refuse_saves(&account, false);

        crate::keychain::follow_keyring(&account, true);
        secrets::save_unsaved();
        secrets::save_unsaved();
        // An agent that asks for it meanwhile gets it, with no window either.
        assert_eq!(secrets::mcp_sign_in("shut").as_deref(), Some("renewed"));
        let locked = crate::keychain::follow_keyring(&account, false);
        assert_eq!((locked.windows, locked.saves), (0, 0));

        secrets::save_unsaved();
        secrets::save_unsaved();
        assert_eq!(secrets::mcp_sign_in("shut").as_deref(), Some("renewed"));
        let open = crate::keychain::follow_keyring(&account, false);
        assert_eq!((open.windows, open.saves), (0, 1));
        let kept = crate::keychain::read(&account).found();
        assert_eq!(kept.as_deref(), Some("1\nrenewed"));
        secrets::delete_mcp_sign_in("shut");
    }

    /// A sign-in is kept in parts small enough for Windows' Credential Manager, follows a
    /// renamed server, and goes when the server does or its address changes.
    #[test]
    fn a_sign_in_is_kept_in_parts_and_follows_its_server() {
        // Long, with a name outside ASCII where a cut could fall.
        let long = format!(
            "{{\"who\":\"Zoë Ångström\",\"access\":\"{}é\"}}",
            "t".repeat(2399)
        );
        for text in ["short", long.as_str()] {
            secrets::set_mcp_sign_in("parts", text).unwrap();
            assert_eq!(secrets::mcp_sign_in("parts").as_deref(), Some(text));
        }
        let part = |n| crate::keychain::read(&secrets::mcp_sign_in_account("parts", n)).found();
        assert!(part(2).is_some(), "three parts");
        assert!((0..3).all(|n| part(n).unwrap().len() <= 1210));
        // A shorter one saved over it leaves no stale part behind.
        secrets::set_mcp_sign_in("parts", "short").unwrap();
        assert_eq!((part(1), part(2)), (None, None));
        secrets::delete_mcp_sign_in("parts");
        assert_eq!(secrets::mcp_sign_in("parts"), None);

        let mut server = McpServerConfig::http("was", "https://mcp.example.com/mcp", vec![]);
        server.signed_in = true;
        secrets::set_mcp_sign_in("was", &long).unwrap();
        let mut renamed = McpServerConfig {
            name: "now".into(),
            ..server.clone()
        };
        renamed.stash_secrets(Some("was")).unwrap();
        server.forget_secrets(Some(&renamed));
        assert_eq!(secrets::mcp_sign_in("was"), None);
        assert_eq!(secrets::mcp_sign_in("now").as_deref(), Some(long.as_str()));
        // Edited to another address: the sign-in was for the old one.
        let moved = McpServerConfig::http("now", "https://other.example.com/mcp", vec![]);
        renamed.forget_secrets(Some(&moved));
        assert_eq!(secrets::mcp_sign_in("now"), None);

        // Tools are on unless switched off, and the list stays in order.
        let mut s = McpServerConfig::stdio("fs", "npx", vec![]);
        assert!(s.tool_on("write") && !s.goes_through_trek());
        s.set_tool("write", false);
        s.set_tool("delete", false);
        s.set_tool("delete", false);
        assert_eq!(s.off_tools, ["delete", "write"]);
        assert!(!s.tool_on("write") && s.tool_on("read") && s.goes_through_trek());
        let text = toml::to_string(&s).unwrap();
        assert_eq!(toml::from_str::<McpServerConfig>(&text).unwrap(), s);
        s.set_tool("write", true);
        s.set_tool("delete", true);
        assert!(!toml::to_string(&s).unwrap().contains("off_tools"));
    }

    #[test]
    fn the_add_row_tells_a_url_from_a_command() {
        let http = McpServerConfig::parse("linear", " https://mcp.linear.app/mcp ").unwrap();
        assert_eq!(http.url.as_deref(), Some("https://mcp.linear.app/mcp"));
        assert_eq!(http.summary(), "https://mcp.linear.app/mcp");
        assert!(
            McpServerConfig::parse("figma", "http://127.0.0.1:3845/mcp")
                .unwrap()
                .is_http()
        );
        let stdio =
            McpServerConfig::parse("gh", "npx -y @modelcontextprotocol/server-github").unwrap();
        assert_eq!(
            (stdio.command.as_str(), stdio.args.len(), stdio.is_http()),
            ("npx", 2, false)
        );
        assert_eq!(
            stdio.summary(),
            "npx -y @modelcontextprotocol/server-github"
        );
        assert_eq!(
            McpServerConfig::parse("", "npx srv"),
            None,
            "a server needs a name"
        );
        assert_eq!(McpServerConfig::parse("x", "  "), None);
        assert!(!is_mcp_url("https://"), "a scheme alone isn't an address");
        assert!(
            !is_mcp_url("httpie get"),
            "a command that starts like a scheme is a command"
        );
        assert_eq!(
            McpHeader::parse("Authorization: Bearer abc:def"),
            Some(("Authorization".into(), "Bearer abc:def".into()))
        );
        assert_eq!(McpHeader::parse("Bearer abc"), None);
        assert_eq!(McpHeader::parse("X Y: z"), None);
    }

    #[test]
    fn background_art_is_opt_in_and_a_chosen_one_is_kept() {
        assert_eq!(
            Settings::default().appearance.background,
            None,
            "a new install has a plain new-thread screen"
        );
        // A settings file that names the art (saved before it was opt-in, or chosen) keeps it.
        let s: Settings = toml::from_str("[appearance]\nbackground = \"builtin:dawn\"\n").unwrap();
        assert_eq!(s.appearance.background.as_deref(), Some("builtin:dawn"));
        // None survives a save and a load (TOML leaves it out; the default fills it back in).
        let back: Settings =
            toml::from_str(&toml::to_string_pretty(&Settings::default()).unwrap()).unwrap();
        assert_eq!(back.appearance.background, None);
    }

    #[test]
    fn background_files_from_before_the_collections_read_as_they_were() {
        // The classic art and both of its old placements, as earlier versions saved them.
        for (place, want) in [
            ("new-thread", BackgroundPlacement::NewThread),
            ("everywhere", BackgroundPlacement::Everywhere),
        ] {
            let text = format!(
                "[appearance]\nbackground = \"builtin:dawn\"\nbackground_placement = \"{place}\"\nbackground_dim = 0.2\n"
            );
            let s: Settings = toml::from_str(&text).unwrap();
            assert_eq!(s.appearance.background.as_deref(), Some("builtin:dawn"));
            assert_eq!(s.appearance.background_placement, want);
            assert_eq!(s.appearance.background_dim, 0.2);
        }
        // A piece from a collection, across the chat, survives a save and a load.
        let mut s = Settings::default();
        s.appearance.background = Some("builtin:paintings/oxbow".into());
        s.appearance.background_placement = BackgroundPlacement::Chat;
        let text = toml::to_string_pretty(&s).unwrap();
        assert!(text.contains("background_placement = \"chat\""), "{text}");
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.appearance, s.appearance);
    }

    #[test]
    fn projects_from_before_worktrees_run_locally_and_copy_env_files() {
        let s: Settings =
            toml::from_str("[projects.\"/code/app\"]\nicon = \"lucide:rocket\"\n").unwrap();
        let p = &s.projects["/code/app"];
        assert_eq!(p.run_in, RunIn::Local);
        assert_eq!(p.worktree_copy, [".env", ".env.local"]);
        assert!(!p.is_empty());
        let mut back = p.clone();
        back.icon = None;
        assert!(
            back.is_empty(),
            "defaults alone don't keep a project's entry"
        );
        back.run_in = RunIn::Worktree;
        let text = toml::to_string(&back).unwrap();
        assert_eq!(toml::from_str::<ProjectPrefs>(&text).unwrap(), back);
    }

    #[test]
    fn a_project_colour_is_kept_and_alone_keeps_the_entry() {
        let s: Settings = toml::from_str("[projects.\"/code/app\"]\ncolor = 210\n").unwrap();
        let p = &s.projects["/code/app"];
        assert_eq!(p.color, Some(210));
        assert!(!p.is_empty(), "a chosen colour is worth keeping");
        assert_eq!(
            toml::from_str::<ProjectPrefs>(&toml::to_string(p).unwrap()).unwrap(),
            *p
        );
        assert_eq!(
            ProjectPrefs::default().color,
            None,
            "colours come from the name until chosen"
        );
    }

    #[test]
    fn font_sizes_fall_back_and_migrate() {
        let mut s: Settings =
            toml::from_str("[appearance]\nui_font_size = 0.0\ntranscript_font_size = 16.0\n")
                .unwrap();
        assert_eq!(s.appearance.ui_font_size(), DEFAULT_UI_FONT_SIZE);
        assert_eq!(s.appearance.transcript_font_size(), 16.0);
        s.appearance.ui_font_size = 13.0;
        s.appearance.transcript_font_size = 14.0;
        s.migrate();
        assert_eq!(
            (s.appearance.ui_font_size, s.appearance.transcript_font_size),
            (DEFAULT_UI_FONT_SIZE, DEFAULT_TRANSCRIPT_FONT_SIZE)
        );
        s.appearance.ui_font_size = 13.0;
        s.migrate();
        assert_eq!(s.appearance.ui_font_size, 13.0);
    }

    #[test]
    fn zoom_is_kept_in_range_and_steps_through_the_presets_and_past_them() {
        let s: Settings = toml::from_str("").unwrap();
        assert_eq!(
            s.appearance.zoom(),
            1.0,
            "a file from before zoom opens at 100%"
        );
        for (stored, applied) in [
            (10.0, ZOOM_MAX),
            (0.1, ZOOM_MIN),
            (0.0, 1.0),
            (f32::NAN, 1.0),
            (1.33, 1.33),
        ] {
            let s: Settings =
                toml::from_str(&format!("[appearance]\nzoom = {stored:?}\n").replace("NaN", "nan"))
                    .unwrap();
            assert_eq!(s.appearance.zoom(), applied, "{stored}");
        }
        // Every preset is a step, so the keys land on what Settings offers.
        for preset in ZOOM_PRESETS {
            assert!(ZOOM_STEPS.contains(&preset), "{preset}");
        }
        assert_eq!(zoom_step(1.0, true), 1.1);
        assert_eq!(zoom_step(1.0, false), 0.9);
        assert_eq!(zoom_step(1.25, true), 1.5, "past Larger into custom sizes");
        assert_eq!(
            zoom_step(1.33, true),
            1.5,
            "from a custom size, the next step"
        );
        assert_eq!(zoom_step(1.33, false), 1.25);
        assert_eq!(zoom_step(ZOOM_MAX, true), ZOOM_MAX);
        assert_eq!(zoom_step(ZOOM_MIN, false), ZOOM_MIN);
        let mut z = 1.0;
        let mut n = 0;
        while z < ZOOM_MAX {
            z = zoom_step(z, true);
            n += 1;
        }
        assert_eq!(n, 7);
        assert_eq!(zoom_percent(1.1), "110%");
        assert_eq!(zoom_percent(0.67), "67%");
    }

    #[test]
    fn key_changes_are_saved_per_platform_and_only_when_there_are_some() {
        let mut s = Settings::default();
        let text = toml::to_string(&s).unwrap();
        assert!(!text.contains("[keys"), "{text}");
        s.keys.mac.insert("new-thread".into(), "cmd-t".into());
        s.keys.windows.insert("quit".into(), String::new());
        let text = toml::to_string(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.keys, s.keys);
        assert_eq!(back.keys.for_platform(true)["new-thread"], "cmd-t");
        assert_eq!(back.keys.for_platform(false)["quit"], "");
        let value: toml::Value = toml::from_str(&text).unwrap();
        assert_eq!(value["keys"]["mac"]["new-thread"].as_str(), Some("cmd-t"));
    }

    #[test]
    fn computer_use_is_opt_in_and_a_choice_to_have_it_stays() {
        assert!(!Settings::default().tools.computer_use);
        let s: Settings = toml::from_str("[tools]\nsimulator = true\n").unwrap();
        assert!(!s.tools.computer_use);
        let s: Settings = toml::from_str("[tools]\ncomputer_use = true\n").unwrap();
        assert!(s.tools.computer_use);
    }

    #[test]
    fn spoken_sending_is_on_unless_turned_off() {
        assert!(Settings::default().general.voice_send);
        let s: Settings = toml::from_str("[general]\nsend_with_cmd_enter = true\n").unwrap();
        assert!(s.general.voice_send, "a settings file from before it");
        let s: Settings = toml::from_str("[general]\nvoice_send = false\n").unwrap();
        assert!(!s.general.voice_send);
    }

    #[test]
    fn dictation_takes_any_language_until_one_is_chosen() {
        let s = Settings::default();
        assert_eq!(s.general.dictation_language, None);
        assert!(!toml::to_string(&s).unwrap().contains("dictation_language"));
        let s: Settings = toml::from_str("[general]\ndictation_language = \"de\"\n").unwrap();
        assert_eq!(s.general.dictation_language.as_deref(), Some("de"));
    }

    #[test]
    fn one_bad_value_falls_back_alone_and_is_written_back() {
        let text = "[general]\nsend_with_cmd_enter = true\n\n[appearance]\ntheme = \"aurora\"\nui_font_size = 16.0\n\n[onboarding]\ncompleted = true\n";
        let (s, problem) = Settings::parse(text);
        let problem = problem.expect("a problem");
        assert!(!problem.unreadable);
        assert_eq!(problem.dropped, ["appearance.theme"]);
        assert!(problem.message().contains("appearance.theme"));
        // Everything else survives.
        assert!(s.general.send_with_cmd_enter && s.onboarding.completed);
        assert_eq!(s.appearance.ui_font_size, 16.0);
        assert_eq!(s.appearance.theme, ThemeChoice::System);
        assert!(s.guard.blocked().is_none());
        // The newer value goes back in the file while the user leaves the theme alone…
        let back: toml::Table = toml::from_str(&s.to_toml().unwrap()).unwrap();
        assert_eq!(back["appearance"]["theme"].as_str(), Some("aurora"));
        // …and gives way once they pick one.
        let mut s = s;
        s.appearance.theme = ThemeChoice::Paper;
        let back: toml::Table = toml::from_str(&s.to_toml().unwrap()).unwrap();
        assert_eq!(back["appearance"]["theme"].as_str(), Some("paper"));
    }

    #[test]
    fn keys_this_build_has_no_setting_for_survive_a_save() {
        let text = "[general]\nsend_with_cmd_enter = true\nnewer_option = 3\n\n[mobile]\nfuture = { a = 1 }\n\n[from_nightly]\nx = \"y\"\n\n[appearance]\ntheme = \"aurora\"\n";
        let (mut s, problem) = Settings::parse(text);
        // The bad theme is the only problem reported; the unknown keys are not.
        assert_eq!(problem.unwrap().dropped, ["appearance.theme"]);
        s.general.send_with_cmd_enter = false;
        s.appearance.ui_font_size = 15.0;
        let back: toml::Table = toml::from_str(&s.to_toml().unwrap()).unwrap();
        assert_eq!(back["general"]["newer_option"].as_integer(), Some(3));
        assert_eq!(
            back["general"]["send_with_cmd_enter"].as_bool(),
            Some(false)
        );
        assert_eq!(back["mobile"]["future"]["a"].as_integer(), Some(1));
        assert_eq!(back["from_nightly"]["x"].as_str(), Some("y"));
        assert_eq!(back["appearance"]["theme"].as_str(), Some("aurora"));
        // A file with only known keys carries nothing extra, and a cleared optional value stays cleared.
        let (mut s, problem) = Settings::parse("[appearance]\nui_font_size = 16.0\n");
        assert!(problem.is_none() && s.guard.kept.is_empty());
        s.appearance.ui_font_size = 15.0;
        let back: toml::Table = toml::from_str(&s.to_toml().unwrap()).unwrap();
        assert_eq!(back["appearance"]["ui_font_size"].as_float(), Some(15.0));
    }

    #[test]
    fn bad_values_in_nested_tables_and_maps_fall_back_alone() {
        let text = "[projects.\"/code/app\"]\nicon = \"lucide:rocket\"\nrun_in = \"cloud\"\n\n[mobile]\nport = \"x\"\nenabled = true\nreach = \"tailscale\"\n";
        let (s, problem) = Settings::parse(text);
        let mut dropped = problem.unwrap().dropped;
        dropped.sort();
        assert_eq!(dropped, ["mobile.port", "projects./code/app.run_in"]);
        assert_eq!(
            s.projects["/code/app"].icon.as_deref(),
            Some("lucide:rocket")
        );
        assert_eq!(s.projects["/code/app"].run_in, RunIn::Local);
        assert!(s.mobile.enabled);
        assert_eq!((s.mobile.port, s.mobile.reach), (7420, Reach::Tailscale));
    }

    #[test]
    fn a_file_that_isnt_toml_is_never_saved_over() {
        let (s, problem) = Settings::parse("[general\nsend_with_cmd_enter = true\n");
        let problem = problem.unwrap();
        assert!(problem.unreadable);
        assert!(problem.message().contains("won't save"));
        assert!(
            s.onboarding.completed && !s.onboarding.due(),
            "someone who has a settings file has been through onboarding"
        );
        assert!(s.save().is_err());
        assert_eq!(Settings::parse("").1, None);
    }

    #[test]
    fn onboarding_shows_on_a_first_run_and_once_more_for_each_new_version() {
        // A first run: nothing saved.
        let fresh = Settings::default();
        assert!(fresh.onboarding.due());
        // Someone set up before versions were kept sees the new onboarding once.
        let (old, problem) = Settings::parse("[onboarding]\ncompleted = true\n");
        assert!(problem.is_none());
        assert!(old.onboarding.completed && old.onboarding.due());
        // Finishing (or skipping) it keeps it away until the next version, and forgets the step.
        let mut s = old;
        s.onboarding.step = Some("agents".into());
        // The checklist's ticks, what was looked at and the in-context asks are kept once each.
        assert!(s.onboarding.keep("agents") && !s.onboarding.keep("agents"));
        assert!(s.onboarding.has_kept("agents") && !s.onboarding.has_kept("phone"));
        assert!(s.onboarding.look_at("phone") && !s.onboarding.look_at("phone"));
        assert!(s.onboarding.has_looked_at("phone") && !s.onboarding.has_kept("phone"));
        assert!(s.onboarding.ask_once("dictation") && !s.onboarding.ask_once("dictation"));
        s.onboarding.finish();
        assert!(!s.onboarding.due() && s.onboarding.step.is_none());
        let back: Settings = toml::from_str(&s.to_toml().unwrap()).unwrap();
        assert_eq!(back.onboarding.version, ONBOARDING_VERSION);
        assert!(!back.onboarding.due());
        // A step left half way through is read back, so the next launch resumes there.
        let (s, _) = Settings::parse("[onboarding]\nversion = 1\nstep = \"providers\"\n");
        assert!(s.onboarding.due());
        assert_eq!(s.onboarding.step.as_deref(), Some("providers"));
        // A newer build's version doesn't bring it back in an older one, nor does finishing lower it.
        let mut s = Settings::default();
        s.onboarding.version = ONBOARDING_VERSION + 3;
        assert!(!s.onboarding.due());
        s.onboarding.finish();
        assert_eq!(s.onboarding.version, ONBOARDING_VERSION + 3);
    }

    /// A step counted once it was opened: those ticks are in people's files, and stay.
    #[test]
    fn what_setup_ticked_before_stays_ticked() {
        let (s, problem) = Settings::parse(
            "[onboarding]\ncompleted = true\nversion = 2\nseen = [\"appearance\"]\ncard_dismissed = true\n",
        );
        assert!(problem.is_none());
        assert!(s.onboarding.has_kept("appearance") && s.onboarding.looked.is_empty());
        assert!(s.onboarding.setup_over, "put away stays put away");
        let back: Settings = toml::from_str(&s.to_toml().unwrap()).unwrap();
        assert_eq!(back.onboarding, s.onboarding);
    }

    #[test]
    fn one_bad_mcp_server_leaves_the_others() {
        let text = "[[tools.mcp_servers]]\nname = \"a\"\ncommand = \"x\"\n\n[[tools.mcp_servers]]\nname = \"b\"\ncommand = \"y\"\nenabled = \"yes\"\n\n[[tools.mcp_servers]]\nname = \"c\"\ncommand = \"z\"\n";
        let (mut s, problem) = Settings::parse(text);
        assert_eq!(problem.expect("a problem").dropped, ["tools.mcp_servers"]);
        let names: Vec<&str> = s
            .tools
            .mcp_servers
            .iter()
            .map(|m| m.name.as_str())
            .collect();
        assert_eq!(names, ["a", "c"]);
        // Untouched, the file is written back as it was; once the list changes, the good servers stay.
        assert!(s.to_toml().unwrap().contains("yes"));
        s.tools
            .mcp_servers
            .push(McpServerConfig::stdio("d", "w", vec![]));
        let back: Settings = toml::from_str(&s.to_toml().unwrap()).unwrap();
        let names: Vec<&str> = back
            .tools
            .mcp_servers
            .iter()
            .map(|m| m.name.as_str())
            .collect();
        assert_eq!(names, ["a", "c", "d"]);
    }

    #[test]
    fn a_file_that_cant_be_read_is_not_a_missing_one() {
        let dir = std::env::temp_dir().join(format!("trek-settings-read-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // Nothing there: a fresh install, saving allowed.
        let (s, problem) = Settings::load_from(&dir.join("settings.toml"));
        assert!(problem.is_none() && s.guard.blocked().is_none() && !s.onboarding.completed);
        // A folder where the file should be reads as an error other than "not found".
        let (s, problem) = Settings::load_from(&dir);
        assert!(problem.expect("a problem").unreadable);
        assert!(s.onboarding.completed && !s.onboarding.due() && s.save().is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_problem_keeps_one_copy_of_the_file() {
        let dir = std::env::temp_dir().join(format!("trek-settings-bad-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        let first = back_up(&path, "bad = [").unwrap();
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "bad = [");
        assert!(
            first
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("settings.toml.bad-")
        );
        assert_eq!(
            back_up(&path, "bad = [").unwrap(),
            first,
            "the same text isn't copied twice"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_from_the_environment_is_not_one_saved_in_the_keychain() {
        // The API Keys page offers Remove for what the Keychain holds; a shell variable isn't that.
        let var = crate::catalog::direct_provider("openrouter")
            .and_then(|p| p.env_key)
            .expect("env var");
        let value = format!("sk-env-{}", uuid::Uuid::new_v4());
        unsafe { std::env::set_var(var, &value) };
        let (found, stored) = (
            secrets::api_key("openrouter"),
            secrets::stored_api_key("openrouter"),
        );
        unsafe { std::env::remove_var(var) };
        assert_ne!(
            stored.as_deref(),
            Some(value.as_str()),
            "the environment is not the Keychain"
        );
        // (Another test may have isolated the process, which turns every key off.)
        assert!(found.is_none() || found.as_deref() == Some(value.as_str()));
    }

    #[test]
    fn old_update_feed_moves_to_the_published_one() {
        let mut s: Settings =
            toml::from_str("[updates]\nchannel = \"beta\"\nfeed_url = \"https://github.com/trek-app/trek/releases/latest/download/{channel}.json\"\n").unwrap();
        s.migrate();
        assert_eq!(s.updates.feed_url, crate::update::OFFICIAL_FEED);
        assert_eq!(s.updates.channel, Channel::Beta);
        // A feed the user chose stays.
        s.updates.feed_url = "http://127.0.0.1:8765/{channel}.json".into();
        s.migrate();
        assert_eq!(s.updates.feed_url, "http://127.0.0.1:8765/{channel}.json");
    }

    /// Glass over the desktop, with art behind the whole window: what a file from before Windows
    /// went opaque can hold.
    const SEE_THROUGH: &str = "[appearance]\nbackground = \"builtin:dawn\"\nbackground_placement = \"everywhere\"\nbackground_dim = 0.2\nglass = true\nglass_tint = 0.2\n";

    #[test]
    fn a_see_through_file_opens_opaque_on_windows_and_keeps_its_art() {
        let mut s: Settings = toml::from_str(SEE_THROUGH).unwrap();
        keep_windows_opaque(&mut s, true);
        let a = &s.appearance;
        assert!(!a.glass);
        assert_eq!(a.background_placement, BackgroundPlacement::NewThread);
        assert_eq!(a.background.as_deref(), Some("builtin:dawn"), "not cleared");
        assert_eq!(a.background_dim, 0.2);
        // Saved like this, it stays like this.
        let again: Settings = toml::from_str(&toml::to_string_pretty(&s).unwrap()).unwrap();
        assert!(!again.appearance.glass);
        assert_eq!(
            again.appearance.background_placement,
            BackgroundPlacement::NewThread
        );
    }

    #[test]
    fn a_see_through_file_is_left_alone_off_windows() {
        let mut s: Settings = toml::from_str(SEE_THROUGH).unwrap();
        keep_windows_opaque(&mut s, false);
        let a = &s.appearance;
        assert!(a.glass);
        assert_eq!(a.glass_tint, 0.2);
        assert_eq!(a.background_placement, BackgroundPlacement::Everywhere);
        assert_eq!(a.background.as_deref(), Some("builtin:dawn"));
    }

    #[test]
    fn a_new_windows_user_starts_opaque() {
        let mut s = Settings::default();
        keep_windows_opaque(&mut s, true);
        assert!(!s.appearance.glass);
        assert_ne!(
            s.appearance.background_placement,
            BackgroundPlacement::Everywhere
        );
    }

    /// The clean-up runs once: glass chosen in Settings afterwards is there on the next launch.
    #[test]
    fn glass_chosen_on_windows_after_the_clean_up_stays() {
        let mut s: Settings = toml::from_str(SEE_THROUGH).unwrap();
        keep_windows_opaque(&mut s, true);
        assert!(!s.appearance.glass);
        s.appearance.glass = true;
        s.appearance.background_placement = BackgroundPlacement::Everywhere;
        let mut again: Settings = toml::from_str(&toml::to_string_pretty(&s).unwrap()).unwrap();
        keep_windows_opaque(&mut again, true);
        assert!(again.appearance.glass);
        assert_eq!(
            again.appearance.background_placement,
            BackgroundPlacement::Everywhere
        );
    }

    /// Off Windows the mark is never set, so a Mac's file doesn't gain a line.
    #[test]
    fn the_clean_up_leaves_no_mark_off_windows() {
        let mut s: Settings = toml::from_str(SEE_THROUGH).unwrap();
        keep_windows_opaque(&mut s, false);
        assert!(
            !toml::to_string_pretty(&s)
                .unwrap()
                .contains("windows_opaque")
        );
    }
}

/// The editor (Trek IDE): recent picks and the workbench's layout.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ide {
    /// Folders opened as the IDE's workspace, most recent first.
    pub recent_folders: Vec<String>,
    /// Loose files opened in the editor (from a folder or on their own), most recent first.
    pub recent_files: Vec<String>,
    pub layout: IdeLayout,
}

/// The workbench's regions as the user left them: sizes in points, and which are shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdeLayout {
    pub primary_width: f32,
    pub ai_width: f32,
    pub panel_height: f32,
    pub primary_open: bool,
    pub ai_open: bool,
    pub panel_open: bool,
}

impl IdeLayout {
    pub const PRIMARY: std::ops::RangeInclusive<f32> = 180.0..=480.0;
    pub const AI: std::ops::RangeInclusive<f32> = 320.0..=720.0;
    pub const MIN_PANEL: f32 = 120.;
}

impl Default for IdeLayout {
    fn default() -> Self {
        Self {
            primary_width: 260.,
            ai_width: 400.,
            panel_height: 240.,
            primary_open: true,
            ai_open: true,
            panel_open: false,
        }
    }
}

impl Ide {
    pub fn remember_folder(&mut self, path: &str) {
        self.recent_folders.retain(|f| f != path);
        self.recent_folders.insert(0, path.to_string());
        self.recent_folders.truncate(15);
    }

    pub fn remember_file(&mut self, path: &str) {
        self.recent_files.retain(|f| f != path);
        self.recent_files.insert(0, path.to_string());
        self.recent_files.truncate(15);
    }
}
