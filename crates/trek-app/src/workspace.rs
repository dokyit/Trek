//! The application model: threads, live agent sessions, routing, updates. Views observe it.

pub mod accounts;
mod added_agents;
mod agent_updates;
pub mod app_store_connect;
pub mod attention;
pub mod bot_access;
pub mod bot_events;
pub mod bot_gateway;
pub mod bot_groups;
mod bot_memory;
mod bot_muse;
pub mod bot_staff;
pub mod bots;
mod browser_use;
pub mod carry;
pub mod compact_offer;
pub mod custom_endpoints;
pub mod design;
pub mod desk;
mod diff_notes;
mod find;
mod finished;
mod follow_ups;
pub mod ground;
mod kept_log;
mod limits;
mod lineage;
mod mcp;
mod mcp_accounts;
mod mcp_phone;
mod media_setup;
pub mod muse_control;
mod muse_deeds;
mod muse_looks;
mod node_setup;
mod old_drafts;
mod orchestrate;
mod paper;
pub mod permission_requests;
pub mod phone_use;
pub mod pr_checks;
pub mod predicting;
pub mod schedules;
mod secret_queue;
pub(crate) mod server_asks;
mod setup;
mod sign_in;
pub mod steers;
mod steps;
mod tabs;
mod transcript_log;
#[cfg(any(test, feature = "test-support"))]
pub use tabs::MAX_TABS;
mod ide;
pub mod idle_transcripts;
pub mod project_setup;
#[cfg(test)]
mod prompt_budget;
pub mod pulls;
pub mod purchase;
mod recover;
pub mod relocate;
mod renamed;
pub mod resume;
mod review;
pub mod seals;
pub mod secret_use;
pub use secret_use::FillPage;
pub mod shop;
pub mod split;
pub mod staff_digest;
pub(crate) mod study;
pub mod sub_agents;
pub mod switching;
pub mod team;
pub(crate) mod turn_changes;
pub mod unsent;
pub mod update_card;
pub mod usage;
mod verification;
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub mod workers_demo;
pub mod worktree_apps;
mod worktrees;

pub use ide::{ChatMode, IdeChat, IdeTab, Mode};
pub use review::{FileReview, Review, as_given};

#[cfg(any(test, feature = "test-support"))]
pub use added_agents::Step as InstallStep;
pub use added_agents::{AddedAgents, Install as AgentInstall, is_added};
pub use agent_updates::Hold;
pub use limits::Clock;
pub use lineage::{LineageRow, ThreadState};
pub(crate) use lineage::{MachineStart, SENT_FROM, sent_from_another_computer};
pub(crate) use mcp::open_sign_in_page;
pub use mcp::{McpCheck, McpSignIn, mcp_server_of};
pub use mcp_accounts::AccountAsk;
pub use media_setup::MediaSetup;
pub use node_setup::NodeSetup;
pub use orchestrate::{Helper, TaskState, waiting_label};
pub use setup::FreeList;
pub(crate) use setup::{on_free_model, on_no_model};
pub use sign_in::{SignedIn, sign_in_hint, signed_out, without_hint};
pub use turn_changes::{TurnRange, TurnSpans};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, Task,
    WeakEntity,
};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_agents::{
    AcpInfo, AgentEvent, AgentStatus, Billing, Command, Decision, McpServer, SessionConfig,
    SlashCommand,
};
use trek_core::catalog::{self, ModelInfo};
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::grok_build;
use trek_core::import::ImportSummary;
use trek_core::queue::{self, Queued, Unheard};
use trek_core::rewind::Reopen;
use trek_core::settings::{FollowUp, Settings};
use trek_core::store::{
    Item, Project, ResumePoint, SearchHit, Section, Store, Thread, ToolStatus, WaitKind,
    WaitOutcome, now_ms,
};
use trek_core::transcript::Transcript;
use trek_core::{AgentId, Effort, HandHolding, RunState, ThreadSource};
use trek_i18n::{Said, said, t};

/// The project filter that keeps the threads without a project.
pub const NO_PROJECT: &str = "";
/// How many archived threads the sidebar's Archived list can show.
pub const ARCHIVED_SHOWN: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Route {
    /// Composing a new thread in a project.
    Draft {
        project: Option<PathBuf>,
    },
    Thread(String),
    Settings(SettingsPage),
    /// The recap of the day's (or week's) work, with what's ready for review.
    Basecamp,
    /// Notes: things jotted down, in markdown.
    Notes,
    /// Designs: boards of screens (`crate::designs`).
    Designs,
    /// Study: learning anything with an agent as a tutor (`crate::study`).
    Study,
    /// A page of Study past its starter: reviewing, a concept map, a book (`crate::study`).
    StudyPage(StudyPage),
    /// Bots: bots from other platforms and Trek's own (`crate::bots`).
    Bots,
    /// A file open in the in-app editor.
    Editor {
        path: PathBuf,
    },
    /// A plugin's page (`crate::plugins::page`), by its plugin and its own id.
    Page {
        plugin: String,
        page: String,
    },
    Onboarding,
}

/// Study's pages past its starter, each drawn by the Study screen (`crate::study`).
#[derive(Debug, Clone, PartialEq)]
pub enum StudyPage {
    /// Recall practice: the cards due, one at a time (`trek_core::study::review`). `deck`: one
    /// map's slug, or every map's cards.
    Review { deck: Option<String> },
    /// One topic's concept map, drawn as a graph.
    Map { path: PathBuf },
    /// A book the tutor wrote, open at its chapter.
    Book { dir: PathBuf },
}

/// Spends one reset credit by id (`Workspace::reset_consumer`).
pub type ResetConsumer = std::sync::Arc<dyn Fn(String) -> ResetFuture + Send + Sync>;
pub type ResetFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<()>> + Send>>;

/// What a transcript or composer is bound to: whatever the main window shows, one thread (a
/// thread window, which never follows the main window's route), or the editor's AI side bar
/// (its active chat tab, a thread or a draft).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Main,
    Thread(String),
    Ide,
    /// The side chat in the right panel: chat tabs of its own (`side_chat`), each a thread
    /// beside the one the main window shows, drawn as the editor's AI side bar is.
    Side,
    /// The right pane of a split in the main window (`split`); `Main` is the left.
    Beside,
    /// The thread of the board of designs on screen (`design`): one message box, slim on the
    /// board or whole in the panel beside it.
    Design,
}

/// The thread of the board of designs on screen, and what what's asked there runs with.
#[derive(Debug, Clone, Default)]
pub struct DesignChat {
    pub thread: Option<String>,
    /// None until one is picked there: a new thread's.
    pub prefs: Option<Prefs>,
}

impl Scope {
    /// Its views are the main window's, with the Git tool and native views beside them.
    pub fn in_main_window(&self) -> bool {
        matches!(self, Scope::Main | Scope::Beside)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    Project,
    /// The setup checklist (`setup::checklist`), listed while there's something left on it.
    GetSetUp,
    General,
    Appearance,
    Notifications,
    Shortcuts,
    Snapshots,
    Plugins,
    Agents,
    /// Models beyond the agents' own: by API key, and from servers on this computer.
    Models,
    Permissions,
    Skills,
    /// Other apps and MCP servers agents are handed (Figma, Paper, Linear, the user's own).
    Connections,
    /// Trek's own tools: computer use, the Browser, the Simulator, video, sub-agents.
    Tools,
    /// Where passwords, keys and tokens are kept, and who used them: password managers, what's
    /// saved in Trek, and (macOS) what the Browser signs in with.
    Passwords,
    Mobile,
    Import,
    Updates,
    Privacy,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 20] = [
        SettingsPage::Project,
        SettingsPage::GetSetUp,
        SettingsPage::General,
        SettingsPage::Appearance,
        SettingsPage::Notifications,
        SettingsPage::Shortcuts,
        SettingsPage::Snapshots,
        SettingsPage::Plugins,
        SettingsPage::Agents,
        SettingsPage::Models,
        SettingsPage::Permissions,
        SettingsPage::Skills,
        SettingsPage::Connections,
        SettingsPage::Tools,
        SettingsPage::Passwords,
        SettingsPage::Mobile,
        SettingsPage::Import,
        SettingsPage::Updates,
        SettingsPage::Privacy,
        SettingsPage::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsPage::Project => "Project",
            SettingsPage::GetSetUp => "Get Set Up",
            SettingsPage::General => "General",
            SettingsPage::Appearance => "Appearance",
            SettingsPage::Notifications => "Notifications",
            SettingsPage::Shortcuts => "Keyboard Shortcuts",
            SettingsPage::Snapshots => "App Snapshots",
            SettingsPage::Plugins => "Plugins",
            SettingsPage::Agents => "Agents & Subscriptions",
            SettingsPage::Models => "Models",
            SettingsPage::Permissions => "Permissions",
            SettingsPage::Skills => "Skills",
            SettingsPage::Connections => "Connections",
            SettingsPage::Tools => "Tools",
            SettingsPage::Passwords => "Passwords & Keys",
            SettingsPage::Mobile => "Phone & Machines",
            SettingsPage::Import => "Import Threads",
            SettingsPage::Updates => "Updates",
            SettingsPage::Privacy => "Privacy",
            SettingsPage::About => "About",
        }
    }

    /// The page's name as Settings shows it, in the user's language. `label` is its English name,
    /// which links (`settings/<name>`), ids and tests know it by.
    pub fn title(self) -> String {
        match self {
            SettingsPage::Project => t!("settings-page-project"),
            SettingsPage::GetSetUp => t!("settings-page-get-set-up"),
            SettingsPage::General => t!("settings-page-general"),
            SettingsPage::Appearance => t!("settings-page-appearance"),
            SettingsPage::Notifications => t!("settings-page-notifications"),
            SettingsPage::Shortcuts => t!("settings-page-shortcuts"),
            SettingsPage::Snapshots => t!("settings-page-snapshots"),
            SettingsPage::Plugins => t!("settings-page-plugins"),
            SettingsPage::Agents => t!("settings-page-agents"),
            SettingsPage::Models => t!("settings-page-models"),
            SettingsPage::Permissions => t!("settings-page-permissions"),
            SettingsPage::Skills => t!("settings-page-skills"),
            SettingsPage::Connections => t!("settings-page-connections"),
            SettingsPage::Tools => t!("settings-page-tools"),
            SettingsPage::Passwords => t!("settings-page-passwords"),
            SettingsPage::Mobile => t!("settings-page-mobile"),
            SettingsPage::Import => t!("settings-page-import"),
            SettingsPage::Updates => t!("settings-page-updates"),
            SettingsPage::Privacy => t!("settings-page-privacy"),
            SettingsPage::About => t!("settings-page-about"),
        }
    }
}

/// A part of a Settings page that a link opens the page at, scrolled to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsSection {
    ApiKeys,
    LocalModels,
    /// Servers the user added that speak OpenAI's Chat Completions.
    CustomEndpoints,
    PasswordManagers,
    /// What the Browser signs in with (macOS).
    WebsitePasswords,
    /// The Browser's settings, its passkeys among them.
    Browser,
    PhoneAlerts,
}

impl SettingsSection {
    pub fn page(self) -> SettingsPage {
        match self {
            SettingsSection::ApiKeys
            | SettingsSection::LocalModels
            | SettingsSection::CustomEndpoints => SettingsPage::Models,
            SettingsSection::PasswordManagers | SettingsSection::WebsitePasswords => {
                SettingsPage::Passwords
            }
            SettingsSection::Browser => SettingsPage::Tools,
            SettingsSection::PhoneAlerts => SettingsPage::Notifications,
        }
    }
}

/// Where in Settings a link goes: a page, at its top or at one of its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsPlace {
    pub page: SettingsPage,
    pub section: Option<SettingsSection>,
}

impl From<SettingsPage> for SettingsPlace {
    fn from(page: SettingsPage) -> Self {
        Self {
            page,
            section: None,
        }
    }
}

impl From<SettingsSection> for SettingsPlace {
    fn from(section: SettingsSection) -> Self {
        Self {
            page: section.page(),
            section: Some(section),
        }
    }
}

/// Why an agent isn't in the model menu's list of agents to pick from (`unready_agents`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unready {
    SignedOut,
    NotRunning,
    NotInstalled,
}

impl Unready {
    /// What the menu says of an agent named `name`.
    pub fn says(self, name: &str) -> String {
        match self {
            Unready::SignedOut => t!("unready-signed-out", name = name),
            Unready::NotRunning => t!("unready-not-running", name = name),
            Unready::NotInstalled => t!("unready-not-installed", name = name),
        }
    }
}

/// Composer choices: agent, model, effort, hand-holding, plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Prefs {
    pub agent: AgentId,
    pub model: Option<String>,
    pub effort: Effort,
    pub hand_holding: HandHolding,
    pub plan: bool,
    pub fast: bool,
    /// Runs in a worktree of its own. Chosen on a draft (in a git project); fixed once it starts.
    pub worktree: bool,
    /// The account it runs on (`Thread::account`). `None`: the user's normal login.
    pub account: Option<String>,
}

/// What the user picked in the composer of a new thread that hasn't been sent, over its project's
/// defaults (`Workspace::apply_project_defaults`): kept with it, as its text is, while they're
/// somewhere else.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftPicks {
    /// With its model and account, which are its own.
    agent: Option<(AgentId, Option<String>, Option<String>)>,
    effort: Option<Effort>,
    hand_holding: Option<HandHolding>,
    worktree: Option<bool>,
}

impl DraftPicks {
    /// The composer's choices went from `before` to `now` by the user's hand.
    fn note(&mut self, before: &Prefs, now: &Prefs) {
        let runs_on = |p: &Prefs| (p.agent.clone(), p.model.clone(), p.account.clone());
        if runs_on(before) != runs_on(now) {
            self.agent = Some(runs_on(now));
        }
        if before.effort != now.effort {
            self.effort = Some(now.effort);
        }
        if before.hand_holding != now.hand_holding {
            self.hand_holding = Some(now.hand_holding);
        }
        if before.worktree != now.worktree {
            self.worktree = Some(now.worktree);
        }
    }

    /// A thread started with `sent`: what was picked since stays, for the next one.
    pub(crate) fn started(&mut self, sent: &Self) {
        fn drop_sent<T: PartialEq>(now: &mut Option<T>, sent: &Option<T>) {
            if now == sent {
                *now = None;
            }
        }
        drop_sent(&mut self.agent, &sent.agent);
        drop_sent(&mut self.effort, &sent.effort);
        drop_sent(&mut self.hand_holding, &sent.hand_holding);
        drop_sent(&mut self.worktree, &sent.worktree);
    }
}

#[derive(Debug, Clone)]
pub struct PendingPermission {
    pub request_id: String,
    pub title: Said,
    pub detail: Said,
    /// A question or a plan, when the agent asked for more than yes/no.
    pub prompt: Option<trek_agents::Prompt>,
    /// Offered once its turn was over (Codex's plan): it outlives the session that offered it,
    /// and the next message answers it instead.
    pub after_turn: bool,
    /// What it would do, as a permission rule reads it, where the agent says.
    pub call: Option<trek_core::permission_rules::Call>,
}

/// The cloud providers with a key in the environment or the platform's secret store. One call to
/// the store for each: never on the main thread.
fn providers_with_a_key() -> Vec<&'static str> {
    catalog::DIRECT_PROVIDERS
        .iter()
        .filter(|p| !p.local && trek_core::settings::secrets::api_key(p.id).is_some())
        .map(|p| p.id)
        .collect()
}

/// How long a new title takes to animate in.
pub const TITLE_REVEAL: Duration = Duration::from_millis(380);

/// `TITLE_REVEAL` at the motion scale (never quite nothing: it's divided by).
fn title_reveal_time() -> Duration {
    crate::motion::scaled(TITLE_REVEAL).max(Duration::from_millis(1))
}

/// Until when the once-a-minute housekeeping (`start_housekeeping`) waits: `None` when it runs.
static HOUSEKEEPING_HELD: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

/// Hold the once-a-minute housekeeping off for at most `cap` from now, or (`None`) let it run
/// again; a round due meanwhile runs when the hold ends. For the capture build's live check of
/// what a working agent redraws (`housekeeping hold`): a round redraws the window on its own
/// clock (the pictures' look at what's on screen redraws every view; read usage lands in the
/// workspace, which the title bar and sidebar draw), and one landing in the two seconds the
/// check counts made it fail.
pub fn hold_housekeeping(cap: Option<Duration>) {
    let until = cap.map(|c| Instant::now() + c);
    *HOUSEKEEPING_HELD.lock().unwrap_or_else(|e| e.into_inner()) = until;
}

fn housekeeping_held() -> bool {
    let until = *HOUSEKEEPING_HELD.lock().unwrap_or_else(|e| e.into_inner());
    until.is_some_and(|until| Instant::now() < until)
}

/// In-memory state of an open thread: transcript plus its live agent session, if any.
#[derive(Default)]
pub struct LiveThread {
    /// The transcript, with each item's stable id. Change it through `Transcript`'s methods so
    /// saves (`persist_items`) write just the rows that changed.
    pub items: Transcript,
    pub loaded: bool,
    /// Since when nothing has needed the transcript (`idle_transcripts`).
    rested: Option<Instant>,
    /// While the transcript is let go: the few rows of it that are asked for all the same
    /// (`LiveThread::known`). Empty otherwise.
    rest: Vec<Item>,
    pub loading: bool,
    /// Its worktree is being made (or made again): messages wait for it, as while `loading`.
    pub preparing: bool,
    /// Its worktree is being removed: messages wait, so no session starts in a folder that's going.
    pub removing: bool,
    /// Index of the assistant item currently streaming.
    pub streaming: Option<usize>,
    pub reasoning: Option<usize>,
    /// How long each reasoning item (by id) took, as seen here: from its first piece to what
    /// came after it. Not kept: a transcript read back shows "Thought" alone.
    pub thought: HashMap<String, (Instant, Instant)>,
    pub permissions: Vec<PendingPermission>,
    /// When each of `permissions` was asked (unix ms), by request: how long the agent waited on
    /// the user goes in the store when it's answered (Basecamp's "Waited on you").
    pub asked: HashMap<String, i64>,
    /// Options picked so far on the question card: (request id, question index) → labels.
    pub picks: HashMap<(String, usize), Vec<String>>,
    pub commands: Option<async_channel::Sender<Command>>,
    /// What the agent's processes in its latest session wrote to stderr (the IDE's Output).
    pub stderr: Option<trek_agents::SessionLog>,
    /// Counts the sessions attached so far. A session that was let finish after another took its
    /// place (`end_session`) speaks for the thread no more: its events are dropped.
    session_gen: u64,
    pub turn_started: Option<Instant>,
    /// The running turn reported an error that didn't end it (an image the agent couldn't read).
    turn_error: bool,
    pub plan: bool,
    pub fast: bool,
    /// Ask mode (the editor's AI side bar): the agent answers without changing anything. Its
    /// session starts read-only where the agent can be (`Workspace::set_chat_mode_in`).
    pub ask: bool,
    /// Settings the agent reads only at launch changed mid-turn: the session restarts (and
    /// resumes) once the turn is over, or is told them then if it has work in the background.
    relaunch: bool,
    /// The session began before the user's answer about the project's setup, or before the setup
    /// changed: it restarts (and resumes) once nothing would be cut short.
    setup_changed: bool,
    /// What the thread and its sub-agents spent, as the store has it (`None`: not read yet).
    /// Updated as the agent reports usage, never per token.
    pub spend: Option<crate::cost::ThreadSpend>,
    /// How the current session is billed, once the agent has said.
    pub billing: Option<Billing>,
    /// Tokens in the context window and the window size, as last reported by the agent.
    pub context: Option<(u64, u64)>,
    /// Its agent's list of steps (`workspace::steps`).
    steps: Option<trek_core::steps::Steps>,
    /// What happened to it since the store last could be read, and whether the store lacks any of it.
    steps_happened: Vec<steps::Happened>,
    steps_unsaved: bool,
    /// How many tokens the context holds when the agent compacts by itself, where it says
    /// (`AgentEvent::CompactsAt`): the context card counts down to it.
    pub compacts_at: Option<u64>,
    /// Another agent the user picked: the thread moves when its next message goes.
    pub pending_switch: Option<switching::PendingSwitch>,
    /// Bumped on every transcript change so views can resync cheaply.
    pub revision: u64,
    /// Lines each tool call that changed a file added and removed, by call id (kept in the store).
    pub lines: HashMap<String, (u32, u32)>,
    /// Command calls moving a PR/release card (`pr_card`), call id → the card's `Item::Tool` id.
    pub pr_calls: HashMap<String, String>,
    /// `gh` watchers for the thread's live cards, by card row id, each with when it started
    /// (a count: the oldest goes first when there are [`PR_WATCHERS`]).
    pub pr_watching: HashMap<String, (u64, Task<()>)>,
    /// The group of tool calls folding into its summary row now that it's over (`activity`).
    pub fold: Option<crate::activity::Fold>,
    /// Shows the folded group in the transcript once the fold is over.
    _fold_done: Option<Task<()>>,
    /// A live group the user opened from the working bar: it shows in the transcript instead,
    /// open, with the call they clicked open too (`open_live_group`).
    pub opened: Option<crate::activity::Opened>,
    /// Messages waiting to go: the user's follow-ups held while a turn runs (`FollowUp::Queue`),
    /// sent one per finished turn, and what other threads' agents sent (`follow_ups`).
    pub queued: Vec<Queued>,
    /// What the user sent into the running turn that the agent hasn't said it read (`steers`).
    pub steers: Vec<steers::Steer>,
    /// Of the message the running turn was sent to begin it, and of those the turn before ended
    /// with unread: shown should the agent say that one waits (`LiveThread::message_waits`).
    steers_out: Vec<steers::Steer>,
    /// What the running turn was sent to begin it, and what was sent into it since, as they went:
    /// the agent hasn't said of these that they wait.
    began: Option<Unheard>,
    sent_into: Vec<Unheard>,
    /// What the agent said waits, oldest first, kept until it has each for good.
    waits_there: Vec<Unheard>,
    /// One of them is still to be told of to Trek's own waits (`prompt_left`).
    untold: bool,
    /// Has what the agent is on make way for them.
    _steers: Option<Task<()>>,
    /// For a thread on another machine: the same, as that machine says it.
    pub machine_steers: Vec<trek_remote::Steer>,
    /// The user stopped the last turn (or the running one): what agents sent waits for the user
    /// (`follow_ups`), until a message starts a turn.
    stopped: bool,
    /// What agents sent was left in `queued` by a turn that ended without it (stopped, failed, or
    /// cut off by a quit): it waits for the thread to go on (`follow_ups`), as after a Stop, and
    /// goes with nothing that only makes the thread ready again (its history read, its worktree
    /// back).
    left_behind: bool,
    /// The running turn was told to stop for an agent's message, which goes as it has.
    stop_first: bool,
    /// Messages its agent sent to threads it didn't start since the user last wrote here. Kept
    /// over a restart (`unsent`).
    sent_to_peers: usize,
    /// The turn running is a wake-up Trek sent while `queued` was left over from a turn that
    /// failed or stopped: those were written for that turn and don't follow this one out. They
    /// go back to the composer once the thread is on screen (`hand_back_queued`).
    hold_queue: bool,
    /// Follow-ups a failed turn left queued, set aside when the messages held for an agent
    /// update went without them: back to the composer once the thread is on screen
    /// (`hand_back_queued`).
    left_over: Vec<Queued>,
    /// Sub-agents launched this turn (and those still out from earlier ones), keyed by the tool
    /// call that started them.
    pub tasks: Vec<SubTask>,
    /// A sub-agent's row the transcript is to open and scroll to (`reveal_sub_agent`), with a
    /// count that tells one ask from the next.
    pub revealed: Option<(String, u64)>,
    /// What its agent's own sub-agents have done, as the agent reported it, by the call that
    /// started each; kept with the thread, and read back with its transcript.
    pub sub_logs: HashMap<String, SubLog>,
    /// What the agent has running in the background (`AgentEvent::Background`): shells, monitors
    /// and its own sub-agents. They outlive the turn that started them; the session ending ends
    /// them.
    pub background: Vec<Background>,
    /// For a thread on another machine (`machines`): its sub-agents' rows as that machine reads
    /// them, by the row each stands for (`SubAgentRow::read` takes them from here).
    pub machine_subs: HashMap<String, trek_remote::SubAgentLink>,
    /// For a thread on another machine: what its cards, turns and messages need beside their
    /// items, as that machine says it.
    pub machine: crate::machines::parts::Parts,
    /// For a thread on another machine: the outputs asked of it because their rows came with only
    /// the end, by call id.
    pub machine_outputs: HashMap<String, crate::machines::truth::Output>,
    /// For a thread on another machine: how often its transcript was rewritten there (a rewind,
    /// an edit) since it was opened here. Its item ids are positions, so what a view keeps by id
    /// (a long message opened, a confirmation waiting) is let go of when this moves.
    pub replaced: u64,
    /// When the user last stopped its agent's own sub-agents between turns. Claude Code takes a
    /// turn of its own to say they were stopped; that turn is no news (`quiet_turn`).
    stopped_out: Option<Instant>,
    /// The turn running is the agent saying the sub-agents the user stopped were stopped: it
    /// raises no alert as it ends.
    quiet_turn: bool,
    /// The user was taken off it mid-turn by its own handoff: the turn's end leaves it read.
    seen_at_turn_end: bool,
    /// The turn running is one the agent took by itself, woken by work in the background.
    self_started: bool,
    /// The turn running, or the last there was, began with Muse's words, or goes on from one that
    /// did. `None` until one starts here: the transcript says then (`muse_control::began`).
    muse_turn: Option<bool>,
    /// The request Muse is giving an answer to: that goes in the transcript as its words, not the
    /// person's.
    muse_answers: Option<String>,
    /// When Muse was turned off with a turn of its here, or what that set going, still at work:
    /// until the next message, nothing goes on from it.
    muse_stopped: Option<Instant>,
    /// When a turn its agent took by itself last raised an alert as it ended.
    woke_alert: Option<Instant>,
    /// Last prompt or agent event (idle sessions are shut down; they resume on the next message).
    pub last_active: Option<Instant>,
    /// Whether its session can be ended while idle and opened again (`trek_agents::Reopens`).
    reopens: trek_agents::Reopens,
    /// Its session was ended for being idle (`reap_idle_sessions`): the next one opens the same
    /// conversation again, and nothing it says as it starts that the thread has shown is shown
    /// twice.
    pub reaped: bool,
    /// Its session is starting because the user typed (`Workspace::warm_thread`): the errors it
    /// gave, shown (`warmed`) once it's up or anything is asked of it. They're nobody's answer yet.
    warming: Option<Vec<Said>>,
    /// When a session last ended by itself between turns: typing on doesn't start the next at once.
    warm_failed: Option<Instant>,
    /// When its session was last told the user is typing (`Command::Warm`).
    pub told_typing: Option<Instant>,
    /// Its session is one started again after `reaped`: the notes an agent gives as a session
    /// starts (an MCP server left out, say) are in the transcript already.
    revived: bool,
    /// The latest point the agent's session can be taken back to (`AgentEvent::Mark`); saved to
    /// the thread as turns end (`Thread::native_at`).
    pub mark: Option<String>,
    /// The model the session said it runs (`AgentEvent::Started`), for token reports that name
    /// none in a thread that names none either.
    session_model: Option<String>,
    /// Messages with a file checkpoint (as the store has them).
    pub checkpointed: HashSet<String>,
    /// Messages whose checkpoint couldn't be taken, and why.
    pub checkpoint_failed: HashMap<String, String>,
    /// Files the agent had edited by the time the checkpoint its turn started from was in, by
    /// the turn's message: it went to the agent ahead of a slow checkpoint (`CHECKPOINT_WAIT`),
    /// which may hold those edits already, so git can't be relied on to show them.
    edited_first: HashMap<String, Vec<String>>,
    /// Git work for this thread (checkpoints, restoring files), done in order off the main thread.
    git_jobs: VecDeque<GitJob>,
    git_busy: bool,
    /// The git work under way, while `git_busy`.
    git_running: Option<GitJob>,
    /// Shared with the git work under way, so deleting the thread can wait for it.
    git_guard: std::sync::Arc<GitGuard>,
    /// What git work done is only heard of once this closes (`LiveThread::hold_git`).
    #[cfg(any(test, feature = "test-support"))]
    git_held: Option<async_channel::Receiver<()>>,
    /// Messages for the agent held until the git work before them is done: a turn mustn't start
    /// before files a rewind restores are back, nor, for up to `CHECKPOINT_WAIT`, before its
    /// checkpoint is taken.
    pub held: Vec<Command>,
    /// `CHECKPOINT_WAIT` is over: the checkpoints left don't hold anything back.
    checkpoint_waited: bool,
    /// Ends that wait.
    _checkpoint_wait: Option<Task<()>>,
    _git: Option<Task<()>>,
    /// A usage limit the running turn reported: the thread pauses when the turn ends.
    limit: Option<limits::Hit>,
    /// The running turn was asked to wrap up ahead of a usage limit (once a turn).
    wrap_up: Option<limits::WrapUp>,
    /// Ends the turn here if the agent takes no notice of a stop (`Workspace::interrupt`).
    _stop: Option<Task<()>>,
    /// The turn the user asked to stop, by when it started: however it ends now, that's a stop, and
    /// one still going as Trek quits was stopped on purpose (`Workspace::settle_turns_for_quit`).
    stop_asked: Option<Instant>,
    /// The running turn is a resume after a usage limit: hitting the limit again resumes again.
    resuming: Option<limits::Resuming>,
    /// Trek is taking up a turn that failed for a reason that passes (`recover`).
    recovery: Option<recover::Recovery>,
    /// What the running turn was sent, until the agent shows it's working on it.
    unheard: Option<Unheard>,
    /// The same of a turn that has just ended, for what comes of it (`recover`).
    left: Vec<Unheard>,
    /// What an earlier turn's agent may never have had, to go with the next message.
    carry: Option<Unheard>,
    /// The last run left it: only with the user's own next, or the resume.
    carry_left: bool,
    /// What its agent may not have, as it was last saved (`keep_waiting`).
    waits_saved: Vec<Unheard>,
    /// What recovery gave up on the agent ever getting, for the user to have back.
    given_up: Option<Unheard>,
    /// A save of the transcript on its way (`persist_soon`).
    _save_soon: Option<Task<()>>,
    /// How many times in a row its stored history couldn't be read (`read_again`).
    reads_failed: u32,
    _events: Option<Task<()>>,
    /// The key its session's orchestration tools use to reach Trek (`ipc`).
    ipc_session: Option<String>,
    /// Rows for sub-agents and threads it started whose `delegate_task` (or `start_thread`,
    /// `handoff`) call hasn't reached the transcript yet (`place_task_rows`), with when each came.
    pending_rows: VecDeque<(Item, Instant)>,
    /// The calls of this turn that placed rows stand for, by item id (`place_task_rows`).
    claimed_calls: HashSet<String>,
    /// Calls to start one that its agent's own sub-agents made this turn (steps of theirs, never
    /// rows of this transcript), not yet stood for by a row.
    spawn_steps: usize,
    /// Project notes its session gives the agent with the next message: recorded as told once
    /// that message goes (`Store::told_notes`).
    pub notes_pending: Option<String>,
}

impl LiveThread {
    /// The checkpoint of `item` is under way or queued.
    fn taking_checkpoint(&self, item: &str) -> bool {
        self.git_running
            .iter()
            .chain(&self.git_jobs)
            .any(|j| matches!(j, GitJob::Checkpoint { item: i, .. } if i == item))
    }

    /// All the git work under way and queued is checkpoints.
    fn only_checkpoints(&self) -> bool {
        self.git_running
            .iter()
            .chain(&self.git_jobs)
            .all(|j| matches!(j, GitJob::Checkpoint { .. }))
    }

    /// What's for the agent goes to it now, though checkpoints are still being taken.
    fn past_checkpoints(&self) -> bool {
        self.checkpoint_waited && self.commands.is_some() && self.only_checkpoints()
    }

    /// The sub-agents' steps the store kept, read back with the transcript. One heard from
    /// since (it went on while the transcript was read) keeps what it has.
    fn keep_sub_logs(&mut self, stored: HashMap<String, trek_core::store::StoredSubLog>) {
        for (call, log) in stored {
            self.sub_logs
                .entry(call)
                .or_insert_with(|| SubLog::stored(log));
        }
    }

    /// Write the sub-agents' steps new or changed since the last save.
    fn save_sub_logs(&mut self, store: &Store, thread: &str) {
        for (call, log) in self.sub_logs.iter_mut().filter(|(_, l)| l.unsaved()) {
            if let Err(e) = log.save(store, thread, call) {
                tracing::warn!("save sub-agent steps {thread}/{call}: {e}");
            }
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl LiveThread {
    /// No git work queued or under way.
    pub fn git_jobs_idle(&self) -> bool {
        !self.git_busy && self.git_jobs.is_empty()
    }

    /// Git work that's under way until `Workspace::end_stalled_git`: a checkpoint in a repository
    /// too big for its wait, or else work a message waits for in full.
    pub fn stall_git(&mut self, checkpoint: bool) {
        self.git_busy = true;
        self.git_running = Some(if checkpoint {
            GitJob::Checkpoint {
                cwd: PathBuf::new(),
                item: String::new(),
            }
        } else {
            GitJob::Forget {
                repo: PathBuf::new(),
                items: vec![],
            }
        });
    }

    /// Git work is done as it comes, but Trek hears of it only once what this returns is
    /// dropped: a checkpoint of the files as they were that's in late.
    pub fn hold_git(&mut self) -> async_channel::Sender<()> {
        let (hold, held) = async_channel::bounded(1);
        self.git_held = Some(held);
        hold
    }
}

/// Held by a thread's git work while it runs. Once the thread is deleted (`gone`), work that
/// hadn't started does nothing, and the cleanup takes the lock, so it runs after any that had.
#[derive(Default)]
struct GitGuard {
    lock: std::sync::Mutex<()>,
    gone: std::sync::atomic::AtomicBool,
}

/// Work queued on a thread before its next message reaches the agent (see `LiveThread::git_jobs`):
/// git, mostly.
#[derive(Debug, Clone)]
enum GitJob {
    /// Snapshot the files in `cwd` (if it's in a git repo) as message `item` goes out.
    Checkpoint { cwd: PathBuf, item: String },
    /// Find where the agent's `session` stands (`trek_agents::session_tail`), for message `item`
    /// sent in a thread that doesn't know yet (imported, or kept by an older Trek).
    FindPoint {
        agent: AgentId,
        session: String,
        item: String,
    },
    /// Put the files back as checkpoint `sha` of `repo` has them: those `only` names.
    Restore {
        repo: PathBuf,
        sha: String,
        only: RestoreOnly,
    },
    /// Drop checkpoints by message (theirs left the transcript).
    Forget { repo: PathBuf, items: Vec<String> },
    /// Drop every checkpoint of the thread, and what would undo its last restore (its worktree
    /// went).
    ForgetAll { repo: PathBuf },
    /// Give a fork the checkpoints of the messages it copied: `(item, commit)`.
    Link {
        repo: PathBuf,
        checkpoints: Vec<(String, String)>,
    },
}

/// Which files a restore puts back; every other file is left as it is.
#[derive(Debug, Clone)]
enum RestoreOnly {
    /// Those the turns a rewind takes back changed.
    Turns(TurnSpans),
    /// These, relative to the repository's top folder (a restore being undone: the files it put back).
    Paths(Vec<String>),
}

/// What a `GitJob` came to.
enum GitDone {
    Nothing,
    /// A checkpoint was taken.
    Taken,
    Restored(trek_core::checkpoint::Restored),
    /// Where the session stands (`GitJob::FindPoint`).
    Point(Option<String>),
}

/// What a rewind would put back (`Workspace::rewind_files`).
pub struct RewindFiles {
    store: Store,
    thread: String,
    repo: PathBuf,
    sha: String,
    spans: TurnSpans,
}

impl RewindFiles {
    /// What restoring changes, file by file: the files the turns taken back changed, and only
    /// those. Blocks on git.
    pub fn changes(&self) -> anyhow::Result<Vec<trek_core::checkpoint::FileChange>> {
        let r = trek_core::checkpoint::Repo::find(&self.repo).ok_or_else(|| {
            anyhow::anyhow!("{} isn't a git repository any more", self.repo.display())
        })?;
        let only = self.spans.paths(&self.store, &self.thread, &r)?;
        if only.is_empty() {
            return Ok(vec![]);
        }
        r.changes_since_in(&self.sha, &only)
    }
}

/// Why a message has no file checkpoint to go back to.
#[derive(Debug, Clone, PartialEq)]
pub enum NoCheckpoint {
    /// The thread's folder isn't in a git repository.
    NotGit,
    /// Sent while a turn ran, it steered that turn: the turn's first message has its checkpoint.
    Steered,
    /// Taking it failed, and why.
    Failed(String),
    /// Sent before Trek kept checkpoints, or outside Trek (imported history).
    Missing,
    /// It has one, but the thread's worktree is missing: it can be restored once that's back.
    WorktreeMissing,
}

impl NoCheckpoint {
    /// Why, for a tooltip.
    pub fn short(&self) -> String {
        match self {
            NoCheckpoint::NotGit => t!("files-not-git"),
            NoCheckpoint::Steered => t!("files-steered"),
            NoCheckpoint::Failed(_) => t!("files-checkpoint-failed"),
            NoCheckpoint::Missing => t!("files-no-checkpoint"),
            NoCheckpoint::WorktreeMissing => t!("files-worktree-missing"),
        }
    }

    /// Why, in full.
    pub fn explain(&self) -> Said {
        match self {
            NoCheckpoint::NotGit => said!("checkpoint-not-git"),
            NoCheckpoint::Steered => said!("checkpoint-steered"),
            NoCheckpoint::Failed(why) => said!("checkpoint-failed", why = why),
            NoCheckpoint::Missing => said!("checkpoint-missing"),
            NoCheckpoint::WorktreeMissing => said!("checkpoint-worktree-missing"),
        }
    }

    /// Why message `pos` of `live` can't have its files restored now; `None` when it can.
    /// `worktree_missing`: the thread's worktree folder is gone (see `Workspace::restorable_checkpoint`);
    /// it was a git checkout, whatever the folder left behind looks like.
    pub fn now(
        live: &LiveThread,
        pos: usize,
        in_repo: bool,
        worktree_missing: bool,
    ) -> Option<NoCheckpoint> {
        if worktree_missing {
            return Some(
                NoCheckpoint::of(live, pos, true).unwrap_or(NoCheckpoint::WorktreeMissing),
            );
        }
        NoCheckpoint::of(live, pos, in_repo)
    }

    /// Why message `pos` of `live` has no checkpoint; `None` when it has one. `in_repo`: the
    /// thread's folder is in a git repository.
    pub fn of(live: &LiveThread, pos: usize, in_repo: bool) -> Option<NoCheckpoint> {
        let item = live.items.id_at(pos)?;
        if live.checkpointed.contains(item) {
            return None;
        }
        Some(if let Some(why) = live.checkpoint_failed.get(item) {
            NoCheckpoint::Failed(why.clone())
        } else if !in_repo {
            NoCheckpoint::NotGit
        } else if trek_core::rewind::turn_start(&live.items, pos + 1)
            .is_some_and(|start| start != pos)
        {
            NoCheckpoint::Steered
        } else {
            NoCheckpoint::Missing
        })
    }
}

/// Whether `t` runs in a worktree whose folder is gone.
pub fn worktree_missing(t: &Thread) -> bool {
    t.worktree.as_ref().is_some_and(|w| w.is_missing())
}

/// How long after its history couldn't be read a thread is read again; twice as long each time that
/// fails too, up to 32 times this.
pub const READ_AGAIN: Duration = Duration::from_secs(1);

/// How often a failing save is told of, at most.
pub const SAVE_WARNING_EVERY: Duration = Duration::from_secs(120);

/// What the user is told when Trek couldn't save, from what went wrong (`error`).
pub fn save_failure_message(error: &str) -> String {
    let lower = error.to_lowercase();
    if lower.contains("disk is full")
        || lower.contains("no space left")
        || lower.contains("os error 28")
        || lower.contains("os error 112")
    {
        t!("save-failed-full")
    } else if lower.contains("readonly")
        || lower.contains("read-only")
        || lower.contains("permission denied")
    {
        t!(
            "save-failed-read-only",
            folder = trek_core::paths::tildify(&trek_core::paths::data_dir())
        )
    } else {
        let first = error.lines().next().unwrap_or(error).trim();
        t!("save-failed", why = first)
    }
}

/// What a turn says when the folder its thread works in isn't there.
fn folder_gone_message(folder: &std::path::Path) -> Said {
    said!(
        "error-folder-gone",
        folder = trek_core::paths::tildify(folder)
    )
}

/// Whether `cwd` is in a git repository (as checkpoints see it).
pub fn in_repo(cwd: Option<&std::path::Path>) -> bool {
    cwd.is_some_and(|c| trek_core::store::project_root(c).join(".git").exists())
}

/// Where a fork takes its conversation up to.
#[derive(Debug, Clone, PartialEq)]
pub enum ForkAt {
    /// Up to just before this message (by item id); the message waits in the fork's composer.
    Before(String),
    /// Up to the end of the turn this `TurnEnd` (by item id) closes.
    After(String),
    /// The whole conversation.
    End,
}

/// Longest a message waits for the checkpoint of the files taken as it goes. A small repository
/// is done sooner, and the agent starts from just the files the checkpoint holds. A bigger one's
/// goes on being taken while the agent has the message, which so never waits on the size of a
/// repository: a model takes far longer to answer, let alone to change a file, than this wait or
/// most such checkpoints (docs/PERFORMANCE.md).
pub const CHECKPOINT_WAIT: Duration = Duration::from_millis(100);

pub use crate::idle_sessions::IDLE_SESSION;

/// A task the agent left running in the background, as a thread keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Background {
    pub task: trek_agents::BackgroundTask,
    /// When Trek first heard of it.
    pub started: Instant,
    /// The end of its output as last read (`Workspace::read_background`), once it has been.
    pub output: Option<String>,
    /// Bumped each time `output` changes, so views can tell without comparing it.
    pub output_rev: u64,
    /// Its output said where it's served, now or earlier: it's a server.
    pub serves: bool,
    /// Asked to stop: it goes once the agent says it has.
    pub stopping: bool,
    /// It began in a turn of Muse's (`LiveThread::muse_turn`).
    pub muse: bool,
}

impl Background {
    pub fn is_agent(&self) -> bool {
        self.task.kind == trek_agents::BackgroundKind::Agent
    }

    /// Its output's last line with something on it.
    pub fn last_line(&self) -> Option<&str> {
        self.output
            .as_deref()?
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
    }
}

/// How long a build, a test run or a CI watch left running keeps the computer awake by itself: long
/// enough for a slow suite or a queue, and an end for one that hangs.
pub const AWAKE_FOR_A_JOB: Duration = Duration::from_secs(4 * 3600);
/// As [`AWAKE_FOR_A_JOB`], for a command whose words don't say whether it ever ends.
pub const AWAKE_FOR_A_GUESS: Duration = Duration::from_secs(3600);

/// The title and the detail of call `id`, among `items`.
fn call_of<'a>(mut items: impl Iterator<Item = &'a Item>, id: &str) -> Option<(&'a str, &'a str)> {
    items.find_map(|i| match i {
        Item::Tool {
            id: call,
            title,
            detail,
            ..
        } if call == id => Some((title.as_str(), detail.as_str())),
        _ => None,
    })
}

/// Calls a sub-agent made that its row keeps, newest last (`SubTask::steps`).
pub const SUB_STEPS: usize = 6;
/// How many PR, run and release cards of one thread `gh` follows closely at once: a thread that
/// touches seven PRs in an hour (merging them one after another, looking at others) would
/// otherwise spend GitHub's limit, shared by every card and the slow watch, on all of them.
pub const PR_WATCHERS: usize = 6;

/// The most items a sub-agent's transcript keeps (`SubLog`): its latest.
pub const SUB_LOG: usize = 300;

/// What one of the agent's own sub-agents has done (`AgentEvent::TaskLog`): opened from its row
/// on the phone, it reads as a transcript of its own. Kept with its thread (`Store::sub_logs`): a
/// step is written once it's new or changed (`save`), as the thread's transcript is saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubLog {
    /// What it was sent to do.
    pub prompt: Option<String>,
    /// What it said (`Item::Assistant`), its calls (`Item::Tool`, with their output once back),
    /// and the messages it was sent since (`Item::User`), oldest first: the latest `SUB_LOG`.
    pub items: Vec<Item>,
    /// How many earlier ones were let go: item `i` is the `dropped + i`th, its id for good.
    pub dropped: usize,
    /// Steps new or changed since they were last written, by number (`dropped + i`).
    unsaved: BTreeSet<usize>,
    /// Its prompt is still to be written.
    prompt_unsaved: bool,
    /// Steps were let go since the last write: the store lets them go too.
    dropped_unsaved: bool,
}

impl SubLog {
    /// One as the store kept it. A call still running when it was written was cut off (Trek
    /// quit while it worked): it ended with its sub-agent.
    pub fn stored(log: trek_core::store::StoredSubLog) -> SubLog {
        let mut out = SubLog {
            prompt: log.prompt,
            dropped: log.items.first().map_or(0, |(n, _)| *n),
            items: log.items.into_iter().map(|(_, item)| item).collect(),
            ..SubLog::default()
        };
        out.settle(false);
        out.unsaved.clear();
        out
    }

    /// Something of it is still to be written.
    pub fn unsaved(&self) -> bool {
        !self.unsaved.is_empty() || self.prompt_unsaved || self.dropped_unsaved
    }

    /// Write what changed to the store, as the steps of `thread`'s sub-agent on call `call`.
    pub fn save(&mut self, store: &Store, thread: &str, call: &str) -> anyhow::Result<()> {
        if !self.unsaved() {
            return Ok(());
        }
        let items: Vec<(usize, &Item)> = self
            .unsaved
            .iter()
            .filter_map(|n| Some((*n, self.items.get(n.checked_sub(self.dropped)?)?)))
            .collect();
        store.save_sub_log(
            thread,
            call,
            trek_core::store::SubLogChange {
                prompt: self.prompt.as_deref().filter(|_| self.prompt_unsaved),
                items: &items,
                dropped: self.dropped,
            },
        )?;
        self.unsaved.clear();
        self.prompt_unsaved = false;
        self.dropped_unsaved = false;
        Ok(())
    }

    pub fn add(&mut self, entry: trek_agents::TaskEntry) {
        use trek_agents::TaskEntry;
        match entry {
            TaskEntry::Prompt(text) if self.prompt.is_none() => {
                self.prompt = Some(text);
                self.prompt_unsaved = true;
            }
            // Told more since.
            TaskEntry::Prompt(text) => self.told(text),
            TaskEntry::Text(text) => self.push(Item::Assistant { text }),
            TaskEntry::Call { id, title, detail } => self.push(Item::Tool {
                id,
                title,
                detail,
                output: String::new(),
                status: ToolStatus::Running,
            }),
            TaskEntry::Result {
                id: call,
                output,
                ok,
            } => {
                let Some(ix) = self
                    .items
                    .iter()
                    .rposition(|i| matches!(i, Item::Tool { id, .. } if *id == call))
                else {
                    return;
                };
                if let Item::Tool {
                    output: o, status, ..
                } = &mut self.items[ix]
                {
                    *status = ToolStatus::ended(ok, &output);
                    *o = output;
                }
                self.unsaved.insert(self.dropped + ix);
            }
        }
    }

    /// A message it was sent.
    pub fn told(&mut self, text: String) {
        self.push(Item::User {
            text,
            images: vec![],
            at: Some(trek_core::store::now_ms()),
            resume: None,
            aside: false,
        });
    }

    fn push(&mut self, item: Item) {
        self.items.push(item);
        self.unsaved.insert(self.dropped + self.items.len() - 1);
        if self.items.len() > SUB_LOG {
            let over = self.items.len() - SUB_LOG;
            self.items.drain(..over);
            self.dropped += over;
            self.dropped_unsaved = true;
            self.unsaved = self.unsaved.split_off(&self.dropped);
        }
    }

    /// Its calls still running end with it: cut off, when it didn't end well.
    fn settle(&mut self, ok: bool) {
        for (ix, i) in self.items.iter_mut().enumerate() {
            if let Item::Tool { status, .. } = i
                && *status == ToolStatus::Running
            {
                *status = if ok {
                    ToolStatus::Done
                } else {
                    ToolStatus::Interrupted
                };
                self.unsaved.insert(self.dropped + ix);
            }
        }
    }
}

/// A sub-agent's progress, shown on its tool row and in the working bar.
#[derive(Debug, Clone, PartialEq)]
pub struct SubTask {
    pub id: String,
    pub description: String,
    /// What it's doing right now ("Running grep …").
    pub activity: String,
    /// Its latest tool calls, (title, detail), as agents report them: at most `SUB_STEPS`.
    pub steps: Vec<(String, String)>,
    /// How many it has made in all (`steps` keeps the last few).
    pub stepped: usize,
    pub tool_uses: u64,
    /// `Some(ok)` once finished.
    pub done: Option<bool>,
    /// It was asked to stop: an end that isn't a good one is then that, not a failure.
    pub stopped: bool,
    /// When it started, and when it finished.
    pub started: Instant,
    pub ended: Option<Instant>,
    /// It was taken to be over because its turn ended, not because its agent said so.
    pub closed_with_turn: bool,
    /// The call of its earlier run, when it's one of the agent's own woken again (`SendMessage`):
    /// the row that run had says it works on here.
    pub resumes: Option<String>,
    /// The call of its later run, once it was woken again: this run's row points there.
    pub resumed_by: Option<String>,
}

impl SubTask {
    /// Where it stands, as its row says.
    pub fn state(&self) -> TaskState {
        match self.done {
            None => TaskState::Running,
            Some(true) => TaskState::Done,
            Some(false) if self.stopped => TaskState::Cancelled,
            Some(false) => TaskState::Failed,
        }
    }

    /// One that starts now, under call `id`, sent to do `description`.
    pub fn new(id: &str, description: &str) -> SubTask {
        SubTask {
            id: id.to_string(),
            description: description.to_string(),
            activity: String::new(),
            steps: vec![],
            stepped: 0,
            tool_uses: 0,
            done: None,
            started: Instant::now(),
            ended: None,
            closed_with_turn: false,
            stopped: false,
            resumes: None,
            resumed_by: None,
        }
    }
}

impl LiveThread {
    /// Whole seconds reasoning item `item` took, when it was seen here and took one or more.
    pub fn thought_secs(&self, item: &str) -> Option<u64> {
        self.thought
            .get(item)
            .map(|(a, b)| b.saturating_duration_since(*a).as_secs())
            .filter(|s| *s > 0)
    }

    pub fn active_tasks(&self) -> usize {
        self.tasks.iter().filter(|t| t.done.is_none()).count()
    }

    /// Its agent's own sub-agents its turn is blocked on: tool calls are running, every one of
    /// them is a sub-agent at work (a foreground `Task`), and the agent hasn't gone on to say or
    /// think anything since (Codex's spawn call returns at once; only its `wait`, which gets no
    /// row, blocks). Empty otherwise, mid-turn or not.
    pub fn blocked_on_tasks(&self) -> impl Iterator<Item = &SubTask> {
        let calls_last = self.items.iter().rev().find(|i| {
            matches!(
                i,
                Item::Assistant { .. }
                    | Item::Reasoning { .. }
                    | Item::Tool { .. }
                    | Item::User { .. }
            )
        });
        let running: Vec<&str> = if self.turn_started.is_some()
            && self.permissions.is_empty()
            && matches!(calls_last, Some(Item::Tool { .. }))
        {
            // The turn's own calls: back to the message that started it.
            self.items
                .iter()
                .rev()
                .take_while(|i| !matches!(i, Item::User { .. }))
                .filter_map(|i| {
                    if let Item::Tool {
                        id,
                        status: ToolStatus::Running,
                        ..
                    } = i
                    {
                        Some(id.as_str())
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            vec![]
        };
        let out = |id: &str| self.tasks.iter().any(|k| k.id == id && k.done.is_none());
        let blocked = !running.is_empty() && running.iter().all(|id| out(id));
        self.tasks
            .iter()
            .filter(move |k| blocked && k.done.is_none() && running.contains(&k.id.as_str()))
    }

    /// The agent's own sub-agents working in the background (it takes a turn when they report).
    pub fn background_agents(&self) -> impl Iterator<Item = &Background> {
        self.background.iter().filter(|b| b.is_agent())
    }

    /// The rest of its background work: shells, monitors, anything that isn't a sub-agent.
    pub fn background_work(&self) -> impl Iterator<Item = &Background> {
        self.background.iter().filter(|b| !b.is_agent())
    }

    /// Until when `b`, a command left running, counts as work that ends by itself, as
    /// [`Workspace::awake_for_commands`] tells it: `None` once it doesn't, or if it never did.
    fn works_until(&self, b: &Background, now: Instant) -> Option<Instant> {
        use crate::sidebar::workers_card::{Lasts, lasts};
        // Long past any limit: no need to know what it is.
        if b.stopping || now.duration_since(b.started) >= AWAKE_FOR_A_JOB {
            return None;
        }
        let command = b.task.call.as_ref().and_then(|call| {
            self.items.iter().rev().find_map(|i| match i {
                Item::Tool { id, detail, .. } if id == call => Some(detail.as_str()),
                _ => None,
            })
        });
        let command = command.filter(|c| !c.trim().is_empty());
        let most = match lasts(&b.task.title, command, b.task.kind, b.serves) {
            Lasts::UntilDone => AWAKE_FOR_A_JOB,
            Lasts::Unknown => AWAKE_FOR_A_GUESS,
            Lasts::ForGood => return None,
        };
        Some(b.started + most).filter(|until| *until > now)
    }

    /// One of the agent's own sub-agents woke again under call `id` (`AgentEvent::TaskResumed`),
    /// after it last worked under `of`. Its new run has a row of its own where that happened (the
    /// call that woke it stands for it from now on, here and in the store), and its earlier run's
    /// row points there. Under the call that first launched it, that run is simply open again.
    pub fn resume_task(&mut self, id: &str, of: Option<String>) {
        let again = of.as_deref() == Some(id)
            || (of.is_none() && self.tasks.iter().any(|t| t.id == id && t.resumes.is_none())
                && !self.items.iter().any(|i| matches!(i, Item::Tool { id: r, title, .. } if r == id && title != "Subagent")));
        if again {
            if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) {
                t.done = None;
                t.stopped = false;
                t.ended = None;
                t.closed_with_turn = false;
                t.resumed_by = None;
            }
            if let Some(Item::Tool { status, .. }) = self
                .items
                .rfind_mut(|i| matches!(i, Item::Tool { id: r, .. } if r == id))
            {
                *status = ToolStatus::Running;
            }
            return;
        }
        let named = self
            .tasks
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.description.clone())
            .filter(|d| !d.trim().is_empty() && d != "(resumed)");
        // The run before: as the agent said, or (a session started since doesn't know) the
        // latest earlier row for a sub-agent sent to do the same.
        let row_detail = |items: &trek_core::transcript::Transcript, call: &str| {
            items.iter().rev().find_map(|i| match i {
                Item::Tool {
                    id: r,
                    title,
                    detail,
                    ..
                } if r == call && title == "Subagent" => Some(detail.clone()),
                _ => None,
            })
        };
        let earlier = of
            .filter(|o| o != id)
            .filter(|o| {
                self.tasks.iter().any(|t| t.id == *o) || row_detail(&self.items, o).is_some()
            })
            .or_else(|| {
                let named = named.as_deref()?;
                self.items.iter().rev().find_map(|i| match i {
                    Item::Tool {
                        id: r,
                        title,
                        detail,
                        ..
                    } if r != id && title == "Subagent" && detail == named => Some(r.clone()),
                    _ => None,
                })
            });
        let before = earlier.as_deref().and_then(|e| {
            self.tasks
                .iter()
                .find(|t| t.id == e)
                .map(|t| t.description.clone())
                .or_else(|| row_detail(&self.items, e))
        });
        let description = named.or(before).unwrap_or_else(|| "Sub-agent".to_string());
        match self.tasks.iter_mut().find(|t| t.id == id) {
            Some(t) => {
                t.description = description.clone();
                t.done = None;
                t.stopped = false;
                t.ended = None;
                t.closed_with_turn = false;
            }
            None => self.tasks.push(SubTask::new(id, &description)),
        }
        if let Some(e) = &earlier {
            self.link_runs(e, id);
        }
        self.sub_agent_row(id, &description);
    }

    /// Run `later` of one of the agent's own sub-agents continues run `earlier`: the earlier
    /// row points to the later one. An earlier run Trek has no task for (the thread was read back
    /// from the store since) gets one, settled as its row was.
    fn link_runs(&mut self, earlier: &str, later: &str) {
        if !self.tasks.iter().any(|t| t.id == earlier) {
            let Some((detail, status)) = self.items.iter().rev().find_map(|i| match i {
                Item::Tool {
                    id, detail, status, ..
                } if id == earlier => Some((detail.clone(), *status)),
                _ => None,
            }) else {
                return;
            };
            let mut t = SubTask::new(earlier, &detail);
            t.done = Some(!status.fell_short());
            t.ended = Some(t.started);
            self.tasks.push(t);
        }
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == earlier) {
            t.resumed_by = Some(later.to_string());
        }
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == later) {
            t.resumes = Some(earlier.to_string());
        }
    }

    /// Just read back from the store with sub-agents of its own at work (its session reported
    /// them while it loaded): each continues the earlier run whose row the store had.
    fn relink_runs(&mut self) {
        let open: Vec<(String, String)> = self
            .tasks
            .iter()
            .filter(|t| t.done.is_none() && t.resumes.is_none())
            .map(|t| (t.id.clone(), t.description.clone()))
            .collect();
        for (id, description) in open {
            if let Some(earlier) = self.earlier_run(&id, &description) {
                self.link_runs(&earlier, &id);
            }
        }
    }

    /// The latest row before `call`'s for a sub-agent of the agent's own sent to do `description`
    /// that no later run continues yet: the run one Trek lost track of continues.
    fn earlier_run(&self, call: &str, description: &str) -> Option<String> {
        let at = self
            .items
            .iter()
            .position(|i| matches!(i, Item::Tool { id, .. } if id == call))
            .unwrap_or(self.items.len());
        self.items[..at].iter().rev().find_map(|i| match i {
            Item::Tool {
                id, title, detail, ..
            } if title == "Subagent"
                && detail == description
                && !self
                    .tasks
                    .iter()
                    .any(|t| t.id == *id && (t.resumed_by.is_some() || t.done.is_none())) =>
            {
                Some(id.clone())
            }
            _ => None,
        })
    }

    /// The row for one of the agent's own sub-agents at work under call `id`: the call's own,
    /// made a sub-agent's (a `SendMessage` that woke one), or a new one at the end when the
    /// transcript has no row for it.
    fn sub_agent_row(&mut self, id: &str, description: &str) {
        match self
            .items
            .rfind_mut(|i| matches!(i, Item::Tool { id: r, .. } if r == id))
        {
            Some(Item::Tool {
                title,
                detail,
                status,
                ..
            }) => {
                *title = "Subagent".to_string();
                *detail = description.to_string();
                *status = ToolStatus::Running;
            }
            _ => {
                self.streaming = None;
                self.items.push(Item::Tool {
                    id: id.to_string(),
                    title: "Subagent".to_string(),
                    detail: description.to_string(),
                    output: String::new(),
                    status: ToolStatus::Running,
                });
            }
        }
    }

    /// Take in the agent's report of what it has running in the background (the whole set).
    fn set_background(&mut self, tasks: Vec<trek_agents::BackgroundTask>) {
        // Every sub-agent of its own it lists by its call is one Trek follows, with a row: one
        // it never saw start (its call isn't in this transcript) gets one at the end, so what the
        // sidebar counts is always in the thread. One listed before the agent says its call
        // (`task_started` comes a moment later) waits for it.
        for t in tasks
            .iter()
            .filter(|t| t.kind == trek_agents::BackgroundKind::Agent)
        {
            let Some(call) = t.call.clone() else {
                continue;
            };
            if !self.tasks.iter().any(|k| k.id == call) {
                self.tasks.push(SubTask::new(&call, &t.title));
                let has_row = self.items.iter().any(|i| {
                    matches!(i, Item::Tool { id, title, .. } if *id == call && title == "Subagent")
                });
                if !has_row {
                    self.sub_agent_row(&call, &t.title);
                }
                // An earlier run of it (one woken since Trek last followed it) points here.
                if let Some(earlier) = self.earlier_run(&call, &t.title) {
                    self.link_runs(&earlier, &call);
                }
            }
        }
        // A sub-agent of its own listed as out after the turn that sent it ended (which closed
        // it with the turn) is still at work.
        for call in tasks
            .iter()
            .filter(|t| t.kind == trek_agents::BackgroundKind::Agent)
            .filter_map(|t| t.call.as_deref())
        {
            if let Some(t) = self
                .tasks
                .iter_mut()
                .find(|t| t.id == call && t.closed_with_turn)
            {
                t.done = None;
                t.stopped = false;
                t.ended = None;
                t.closed_with_turn = false;
            }
        }
        let mut old = std::mem::take(&mut self.background);
        self.background = tasks
            .into_iter()
            .map(|task| match old.iter().position(|b| b.task.id == task.id) {
                Some(ix) => Background {
                    task,
                    ..old.swap_remove(ix)
                },
                None => Background {
                    task,
                    started: Instant::now(),
                    output: None,
                    output_rev: 0,
                    serves: false,
                    stopping: false,
                    muse: self.muse_turn == Some(true),
                },
            })
            .collect();
    }

    /// Nothing would be cut short by restarting its session: no turn, nothing in the background.
    fn free_to_relaunch(&self) -> bool {
        self.turn_started.is_none() && self.background.is_empty()
    }

    /// The session is gone, and what it had running in the background with it: its sub-agents
    /// that were still out end, failed, and the transcript says what else stopped (the dev server
    /// the user was told to try).
    fn lose_background(&mut self) {
        let work: Vec<&str> = self
            .background_work()
            .map(|b| b.task.title.as_str())
            .collect();
        let notice = match work[..] {
            [] => None,
            [one] => Some(said!(
                "notice-task-stopped",
                task = one
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .take(80)
                    .collect::<String>()
            )),
            _ => Some(said!("notice-tasks-stopped", count = work.len())),
        };
        let out: Vec<String> = self
            .background_agents()
            .filter_map(|b| b.task.call.clone())
            .collect();
        for t in self
            .tasks
            .iter_mut()
            .filter(|t| t.done.is_none() && out.contains(&t.id))
        {
            t.done = Some(false);
            t.ended = Some(Instant::now());
        }
        for ix in 0..self.items.len() {
            if matches!(&self.items[ix], Item::Tool { id, status: ToolStatus::Running, .. } if out.contains(id))
            {
                if let Some(Item::Tool { status, .. }) = self.items.get_mut(ix) {
                    // Cut off with the session: it didn't fail.
                    *status = ToolStatus::Interrupted;
                }
            }
        }
        self.background.clear();
        if let Some(text) = notice {
            self.streaming = None;
            self.items.push(Item::Notice { text });
        }
    }

    /// Just loaded, with no turn and nothing in the background: calls its transcript has still
    /// running are an earlier run's, which Trek quit under (the agent's own sub-agents, out in
    /// the background while the thread was answered, aren't closed with turns). They failed, and
    /// the transcript says so. Trek's own sub-agents' rows aside: they end with their threads.
    /// `true` if anything changed.
    fn end_orphaned_calls(&mut self) -> bool {
        if self.turn_started.is_some() || !self.background.is_empty() {
            return false;
        }
        let mut ended = false;
        for ix in 0..self.items.len() {
            let orphan = matches!(&self.items[ix], Item::Tool { id, status: ToolStatus::Running, .. } if trek_core::orchestrate::task_of_row(id).is_none());
            // Asked first: `get_mut` alone has the row written again.
            if orphan && let Some(Item::Tool { status, .. }) = self.items.get_mut(ix) {
                *status = ToolStatus::Interrupted;
                ended = true;
            }
        }
        if ended {
            self.items.push(Item::Notice {
                text: said!("notice-orphans-ended"),
            });
            self.revision += 1;
        }
        ended
    }

    /// Append the rows of sub-agents started since, each after the agent's own call to
    /// `delegate_task` (transcripts only grow at the end, and the call may reach Trek before the
    /// agent's report of it does). A row goes in once a call of this turn that no row stands for
    /// yet is there (calls to `start_thread` and `handoff` have rows of their own too,
    /// `lineage`), or one of the agent's own sub-agents made such a call (`spawn_steps`); it waits
    /// for no call at all once it has waited `ROW_WAIT` (`place_waited_rows`: an agent that names
    /// the tool its own way), and `flush` (the turn is over) puts in whatever waits. Calls are
    /// told apart by id, within the turn: a row placed with no call to stand for (one asked
    /// between turns, or after waiting) holds back none after it.
    pub fn place_task_rows(&mut self, flush: bool) {
        self.place_rows(flush, None);
    }

    /// `place_task_rows`, with the rows that came by `came_by` waiting no longer for a call.
    pub fn place_waited_rows(&mut self, came_by: Instant) {
        self.place_rows(false, Some(came_by));
    }

    fn place_rows(&mut self, flush: bool, waited: Option<Instant>) {
        while let Some((_, came)) = self.pending_rows.front() {
            let came = *came;
            // The turn's own calls: back to where the last one ended.
            let call = self
                .items
                .ids()
                .iter()
                .zip(self.items.iter())
                .rev()
                .take_while(|(_, i)| !matches!(i, Item::TurnEnd { .. }))
                .filter(|(id, i)| {
                    matches!(i, Item::Tool { title, status, .. } if trek_core::orchestrate::is_spawn_call(title) && *status != ToolStatus::Failed)
                        && !self.claimed_calls.contains(*id)
                })
                .map(|(id, _)| id.to_string())
                .last();
            match call {
                Some(call) => {
                    self.claimed_calls.insert(call);
                }
                None if self.spawn_steps > 0 => self.spawn_steps -= 1,
                None if flush || waited.is_some_and(|by| came <= by) => {}
                None => return,
            }
            let Some((row, _)) = self.pending_rows.pop_front() else {
                return;
            };
            self.streaming = None;
            self.reasoning = None;
            self.items.push(row);
            self.revision += 1;
        }
    }

    /// Models that hide their reasoning leave an empty "Thought" before each step. It goes as soon
    /// as something follows it: left to the turn's end, hundreds went at once, every row after
    /// them moved, and the transcript was suddenly shorter than what a phone had been sent, which
    /// then had to read it again. `before`: how long it was before what just came in; it never
    /// gets shorter than that (a phone may have been sent all of it), so one that nothing took the
    /// place of yet stays until something does.
    fn drop_blank_thoughts(&mut self, before: usize) {
        // A card brought down to the end moves the rows after it up by one.
        const MOVED: usize = 8;
        let last = self.items.len().saturating_sub(1);
        let mut spare = self.items.len().saturating_sub(before);
        for ix in (before.saturating_sub(MOVED)..last).rev() {
            if spare == 0 {
                break;
            }
            if self.reasoning == Some(ix)
                || !matches!(&self.items[ix], Item::Reasoning { text } if text.trim().is_empty())
            {
                continue;
            }
            self.items.remove(ix);
            spare -= 1;
            for at in [&mut self.streaming, &mut self.reasoning] {
                *at = at.map(|p| p - usize::from(p > ix));
            }
        }
    }

    /// One of its agent's own sub-agents called `delegate_task` (or `start_thread`, `handoff`):
    /// the row Trek makes for it has no call in this transcript to wait for.
    fn spawned_by_step(&mut self) {
        if self.turn_started.is_some() {
            self.spawn_steps += 1;
            self.place_task_rows(false);
        }
    }

    /// The turn is over: open sub-agents and running tool rows end with it, done or failed. Those
    /// still at work in the background go on: Trek's own (each ends with its thread), and the
    /// agent's that it says run in the background (they end when it says).
    fn close_turn(&mut self, ok: bool) {
        if let Some(steps) = &mut self.steps {
            steps.rest();
        }
        self.place_task_rows(true);
        self.claimed_calls.clear();
        self.spawn_steps = 0;
        let out: Vec<String> = self
            .background_agents()
            .filter_map(|b| b.task.call.clone())
            .collect();
        for t in self
            .tasks
            .iter_mut()
            .filter(|t| t.done.is_none() && !out.contains(&t.id))
        {
            t.done = Some(ok);
            t.ended = Some(Instant::now());
            t.closed_with_turn = true;
        }
        for ix in 0..self.items.len() {
            let ends = matches!(&self.items[ix], Item::Tool { status: ToolStatus::Running, id, .. } if trek_core::orchestrate::task_of_row(id).is_none() && !out.contains(id));
            // Asked first: `get_mut` alone has the row written again, and a long thread has tens
            // of thousands.
            if ends && let Some(Item::Tool { status, .. }) = self.items.get_mut(ix) {
                // A turn that didn't end well (stopped, or an error) cut it off.
                *status = if ok {
                    ToolStatus::Done
                } else {
                    ToolStatus::Interrupted
                };
            }
        }
    }

    /// Offer `p` to the user, noting when it was asked.
    pub fn ask(&mut self, p: PendingPermission) {
        self.asked.insert(p.request_id.clone(), now_ms());
        self.permissions.push(p);
    }

    /// The prompt `request_id` is settled: its card and picks go. What it was and when it was
    /// asked, if it was still offered.
    fn settle_prompt(&mut self, request_id: &str) -> Option<(WaitKind, i64)> {
        let kind = self
            .permissions
            .iter()
            .find(|p| p.request_id == request_id)
            .map(|p| match &p.prompt {
                Some(trek_agents::Prompt::Questions(_)) => WaitKind::Question,
                Some(trek_agents::Prompt::Plan(_)) => WaitKind::Plan,
                Some(trek_agents::Prompt::Secret { .. }) => WaitKind::Secret,
                Some(trek_agents::Prompt::Server(_)) | None => WaitKind::Approval,
            });
        let asked = self.asked.remove(request_id);
        self.permissions.retain(|p| p.request_id != request_id);
        self.picks.retain(|(rid, _), _| rid != request_id);
        kind.map(|k| (k, asked.unwrap_or_else(now_ms)))
    }

    /// Its session, started as the user typed, is up or has been asked something: what goes wrong
    /// is theirs to see, and what already did.
    fn warmed(&mut self) {
        for text in self.warming.take().unwrap_or_default() {
            self.items.push(Item::Error { text });
        }
    }

    /// Drop prompts offered after their turn: a new message answers them instead.
    fn drop_after_turn(&mut self) {
        let stale: Vec<String> = self
            .permissions
            .iter()
            // What a server asks isn't the agent's to take back.
            .filter(|p| p.after_turn && !server_asks::is_ask(&p.request_id))
            .map(|p| p.request_id.clone())
            .collect();
        for rid in stale {
            self.settle_prompt(&rid);
        }
    }

    /// Stable ids of the transcript's items, parallel to `items` (they survive reloads once saved).
    pub fn item_ids(&self) -> &[String] {
        self.items.ids()
    }
}

/// A message to bring into view: by stable id, or by position for history that isn't stored in
/// Trek (an imported thread you haven't continued here).
#[derive(Debug, Clone, PartialEq)]
pub enum ItemRef {
    Id(String),
    Position(usize),
}

impl ItemRef {
    pub fn of_hit(hit: &SearchHit) -> Option<ItemRef> {
        match (&hit.item_id, hit.position) {
            (Some(id), _) => Some(ItemRef::Id(id.clone())),
            (None, Some(p)) => Some(ItemRef::Position(p)),
            (None, None) => None,
        }
    }
}

/// Answers for a question card when the user typed their own: `typed` answers the first question
/// nothing was picked for (the last one if all have picks), picks answer the rest, and questions
/// left open go unanswered. Also says whether the typed answer is a secret.
/// Card answers as the user's message: the answer alone for one question, else one line per
/// question under its short header. Secret answers are left out; `true` if there were any.
fn answers_text(
    questions: &[trek_agents::Question],
    answers: &[(String, String)],
) -> (String, bool) {
    let mut secret = false;
    let mut lines = Vec::new();
    for (question, answer) in answers {
        let q = questions.iter().find(|q| q.question == *question);
        if q.is_some_and(|q| q.secret) {
            secret = true;
            continue;
        }
        let label = q
            .map(|q| {
                if q.header.trim().is_empty() {
                    q.question.as_str()
                } else {
                    q.header.as_str()
                }
            })
            .unwrap_or(question);
        lines.push((label.trim().to_string(), answer.trim().to_string()));
    }
    let text = match lines.as_slice() {
        [(_, answer)] if answers.len() == 1 => answer.clone(),
        _ => lines
            .iter()
            .map(|(label, answer)| format!("{label}: {answer}"))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    (text, secret)
}

fn typed_answers(
    questions: &[trek_agents::Question],
    picked: impl Fn(usize) -> Option<String>,
    typed: &str,
) -> (Vec<(String, String)>, bool) {
    let target = (0..questions.len())
        .find(|i| picked(*i).is_none())
        .unwrap_or(questions.len().saturating_sub(1));
    let answers = questions
        .iter()
        .enumerate()
        .filter_map(|(i, q)| {
            if i == target {
                Some(typed.to_string())
            } else {
                picked(i)
            }
            .map(|a| (q.question.clone(), a))
        })
        .collect();
    (answers, questions.get(target).is_some_and(|q| q.secret))
}

/// Scroll the transcript to a message once the thread is on screen (search results).
#[derive(Debug, Clone, PartialEq)]
pub struct Reveal {
    pub thread: String,
    pub item: ItemRef,
    /// The search that found it, for where in a long message the match is.
    pub hit: Option<SearchHit>,
    /// The view asked to, by what it's bound to; `None`: the main window's.
    pub scope: Option<Scope>,
    /// Increases with every request, so the view can tell a new one from one it has handled.
    pub seq: u64,
}

/// Full-text results for the sidebar's search text.
#[derive(Debug, Default)]
pub struct SearchResults {
    /// The text they answer; while a newer search runs, results for a text it extends (or that
    /// extends it) stay up rather than blink out.
    pub query: String,
    /// Threads whose title matched: word prefixes, in any order, accents folded.
    pub titles: HashSet<String>,
    /// Threads whose messages matched, with the best match in each.
    pub messages: HashMap<String, SearchHit>,
}

impl SearchResults {
    fn from_hits(query: String, hits: Vec<SearchHit>) -> Self {
        let mut out = SearchResults {
            query,
            ..Default::default()
        };
        for h in hits {
            if h.position.is_some() {
                out.messages.insert(h.thread_id.clone(), h);
            } else {
                out.titles.insert(h.thread_id);
            }
        }
        out
    }

    /// Whether these results can stand in for `query`'s while its own search runs.
    fn relevant_to(&self, query: &str) -> bool {
        !self.query.is_empty() && (query.starts_with(&self.query) || self.query.starts_with(query))
    }

    fn title_matches(&self, query: &str, t: &Thread) -> bool {
        // The plain substring test answers at once, before the full-text results are in.
        t.title.to_lowercase().contains(query) || self.titles.contains(&t.id)
    }

    /// Whether `t` belongs in the list while searching for `query` (trimmed and lowercased, not
    /// empty).
    pub fn matches(&self, query: &str, t: &Thread) -> bool {
        self.title_matches(query, t) || self.messages.contains_key(&t.id)
    }

    /// The message that put `t` in the list, when its title didn't.
    pub fn content_hit(&self, query: &str, t: &Thread) -> Option<&SearchHit> {
        if self.title_matches(query, t) {
            None
        } else {
            self.messages.get(&t.id)
        }
    }
}

/// What a pre-warmed draft session was started with; it's used only if the draft still matches.
/// The last: the project notes it was given, so a skill set up or changed since starts afresh.
type WarmKey = (
    AgentId,
    PathBuf,
    Option<String>,
    Effort,
    HandHolding,
    bool,
    bool,
    Option<String>,
    Option<String>,
);

pub use crate::updater::{UpdateAction, UpdateStatus, UpdateView};

/// Tools that open as tabs in the right panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTool {
    Git,
    Explorer,
    Terminal,
    Browser,
    SideChat,
    Simulator,
    /// An Android emulator or a phone over USB, through the Android SDK: on every platform, the
    /// Simulator's counterpart off the Mac.
    Android,
    /// The user's real iPhone: on a Mac its screen live and agents driving it; on Windows its
    /// apps and files.
    Phone,
    /// A plugin's panel (`[[panel]]`): opened by the plugin's own actions and the palette, not
    /// from the tools' list.
    Plugin,
    /// The thread of the board of designs on screen, only there: its first tool.
    Design,
    /// Everyone on the job the thread in view is on, once there is someone.
    Team,
}

impl PanelTool {
    pub const ALL: [PanelTool; 8] = [
        PanelTool::Terminal,
        PanelTool::Browser,
        PanelTool::Simulator,
        PanelTool::Android,
        PanelTool::Phone,
        PanelTool::Explorer,
        PanelTool::SideChat,
        PanelTool::Git,
    ];

    /// The tools this platform has, in `ALL`'s order: the iOS Simulator needs Xcode's tools, so
    /// Windows has no Simulator tab. Its iPhone tab reaches the phone another way (CoreDevice's
    /// services and Apple Mobile Device Service), with the same tools.
    /// Linux has neither: no Xcode, and no Apple Mobile Device Service to reach a phone through.
    pub fn offered() -> Vec<PanelTool> {
        if crate::words::is_linux() {
            return Self::offered_on_linux();
        }
        Self::offered_on(crate::words::is_windows())
    }

    pub fn offered_on(windows: bool) -> Vec<PanelTool> {
        Self::ALL
            .into_iter()
            .filter(|t| !(windows && *t == PanelTool::Simulator))
            .collect()
    }

    pub fn offered_on_linux() -> Vec<PanelTool> {
        Self::ALL
            .into_iter()
            .filter(|t| !matches!(t, PanelTool::Simulator | PanelTool::Phone))
            .collect()
    }
    pub fn label(self) -> &'static str {
        match self {
            PanelTool::Git => "Git",
            PanelTool::Explorer => "Explorer",
            PanelTool::Terminal => "Terminal",
            PanelTool::Browser => "Browser",
            PanelTool::SideChat => "Side chat",
            PanelTool::Simulator => "Simulator",
            PanelTool::Android => "Android",
            PanelTool::Phone => "iPhone",
            PanelTool::Plugin => "Plugin",
            PanelTool::Design => "Design thread",
            PanelTool::Team => "Team",
        }
    }
}

/// Why `Workspace::make_thread` couldn't make a thread.
#[derive(Debug, Clone, PartialEq)]
pub enum MakeThreadError {
    /// A thread outside any project gets a folder of its own, which couldn't be made.
    Folder(String),
    /// Its worktree couldn't be planned.
    Worktree(String),
    Create(String),
}

impl MakeThreadError {
    pub fn said(&self) -> Said {
        match self {
            MakeThreadError::Folder(e) => said!("thread-folder-not-made", error = e),
            MakeThreadError::Worktree(e) => said!("thread-worktree-not-started", error = e),
            MakeThreadError::Create(e) => said!("thread-not-created", error = e),
        }
    }
}

/// In English, for an agent or a phone: `said` has the user's language.
impl std::fmt::Display for MakeThreadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.said().as_str())
    }
}

/// What can be done to the file in front in the editor from outside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorCommand {
    /// Close its tab (asking first about unsaved edits), or the file shown on its own.
    Close,
    /// Run the language's formatter over it.
    Format,
}

pub enum WorkspaceEvent {
    /// Open the update card over the main window (`crate::update_card`).
    /// `whats_new`: on what the version running brought.
    OpenUpdateCard {
        whats_new: bool,
    },
    /// Open a plugin's panel beside the thread (`crate::plugins::open_panel`).
    OpenPluginPanel {
        plugin: String,
        panel: String,
    },
    /// Open (or focus) a right-panel tool.
    OpenTool(PanelTool),
    /// Sent from the message box of the board of designs (`Scope::Design`).
    DesignAsked {
        text: String,
        images: Vec<PathBuf>,
    },
    /// Bring the Browser's page onto the board of screens, this much of it (`crate::designs`).
    /// None: the part that was to be clicked isn't wanted any more.
    BringPage(Option<crate::panels::browser::bring::Take>),
    /// The agent of `thread` drove a simulator; `follow`: the Simulator tool may come forward to
    /// show it (the setting is on and the thread is the one in the main window).
    Simulator {
        thread: String,
        activity: crate::panels::simulator::SimActivity,
        follow: bool,
    },
    /// An agent's browser tool call, for the main window's Browser to take (`browser_use`).
    BrowserUse(crate::panels::browser::AgentCallSlot),
    /// Show a Trek bot's browser profile in the main window's Browser: its newest tab, or a
    /// new one to sign in for it (Bots › the bot's Browser button).
    BotBrowser(String),
    /// An agent's iPhone tool call, for the main window's iPhone tool.
    PhoneUse(phone_use::PhoneCallSlot),
    /// A Link purchase's card or Pay Token, for the main window's Browser to fill.
    PaymentFill(purchase::PaymentFillSlot),
    /// The user said to open a checkout an agent put together: the main window's Browser, in a
    /// tab no agent acts in.
    OpenCheckout(shop::Page),
    /// Open the context card over the composer of `scope` (the title bar's hub asks for it).
    OpenContextCard(Scope),
    /// Open a page in the tools panel's Browser (a link clicked in a terminal).
    OpenInBrowser(String),
    /// A toast-worthy message with an optional undo.
    Toast {
        message: String,
        undo: Option<UndoAction>,
    },
    /// Something went wrong: a toast with the error face, kept up a little longer.
    Failure {
        message: String,
    },
    /// A thread needs the user or finished: an in-app toast when it's off screen, plus a system
    /// banner / sound per the notification settings.
    Attention {
        /// A phone is sent its English.
        message: Said,
        thread: String,
        button: Option<String>,
    },
    FocusComposer,
    /// The editor's AI side bar takes the keys (a chat tab switched or opened, the editor shown).
    FocusAiInput,
    /// Run one of Trek's own shell commands (an agent install or sign-in) in a new terminal tab,
    /// in `cwd` or else the folder on screen, then rescan agents. On Windows it runs in PowerShell,
    /// which these are written for, whatever `[terminal] shell` is.
    RunInTerminal {
        command: String,
        cwd: Option<PathBuf>,
    },
    /// A command of `RunInTerminal`'s ended, however it went.
    SetupFinished {
        command: String,
    },
    /// Stop was pressed on `id` between turns with several sub-agents out: its composer asks which,
    /// the one in the thread's own window or the main window's.
    ChooseStop {
        id: String,
        own_window: bool,
    },
    /// `RunInTerminal` for one of the user's project actions, which the shell they chose runs.
    RunProjectAction {
        command: String,
        cwd: Option<PathBuf>,
    },
    /// Insert text at the composer's cursor (e.g. an element picked in the browser).
    InsertIntoComposer(String),
    /// Open `path` in the in-app editor, at `line` when given (Explorer, `trek://edit`).
    /// `preview`: in the editor, a tab the next preview replaces until it's edited or kept.
    OpenEditor {
        path: PathBuf,
        line: Option<u32>,
        preview: bool,
    },
    /// Do something to the file in front in the editor (the palette, the header's ×).
    Editor(EditorCommand),
    /// Attach an image to the composer (e.g. a browser screenshot).
    AttachImage(std::path::PathBuf),
    /// Follow-ups held for a turn that stopped or failed go back into the composer showing `thread`.
    RestoreQueued {
        thread: String,
        text: String,
        images: Vec<PathBuf>,
    },
    /// A message goes back into the composer of `scope` (on `thread`): taken back by a rewind, or
    /// (`edit`: its item id) to be edited and sent again in its place.
    ComposeIn {
        scope: Scope,
        thread: String,
        text: String,
        images: Vec<PathBuf>,
        edit: Option<String>,
    },
    /// Something in a thread window changed what the main window shows: bring it forward.
    ActivateMain,
    /// ⌘K from a thread window: the palette opens in the main window (its commands act there),
    /// reopened if it was closed (`root::show_palette`).
    OpenPalette,
    /// The user said a restatement isn't quite right: the composer of `scope` (on `thread`) takes
    /// focus, asking for a restatement of the correction too.
    CorrectRestatement {
        scope: Scope,
        thread: String,
    },
    /// Only this thread's transcript changed (streamed text, tool calls). Sent instead of a
    /// notification, so views that don't draw transcripts aren't redrawn for every batch.
    /// `appended`: all that changed is text added to the messages already streaming.
    Transcript {
        id: String,
        appended: bool,
    },
    /// Only the output of this thread's background tasks changed (it's read while they run).
    Background {
        id: String,
    },
    /// What the turn ending at `end` (its `TurnEnd`, by item id) changed is in, or may have moved
    /// (`Workspace::load_turn_changes`).
    TurnChanges {
        id: String,
        end: String,
    },
    /// A PR/release card row (`pr_card`) changed in place: the row of transcript item `item`
    /// (its id) is measured and drawn again.
    CardChanged {
        id: String,
        item: String,
    },
    /// The user sent a prompt from this scope's composer: its transcript goes to its end.
    PromptSent(Scope),
    /// Show the changes of the turn ending at `end` (by item id) of `thread` in the Git tool,
    /// with `path`'s diff open (relative to the repository's top folder).
    ShowTurnDiff {
        thread: String,
        end: String,
        path: Option<String>,
    },
    /// A thread's review (Keep / Undo) moved: its pending files, or it closed.
    ReviewChanged {
        id: String,
    },
    /// Show the review of `thread`'s pending changes in the editor's diff tab.
    OpenReview {
        thread: String,
    },
    /// "Add to Chat" (the Explorer, the terminal): a chip for the editor's AI side bar.
    AddToChat(crate::ide::ai::context::ContextChip),
    /// Send what the main window's composer holds, as its send button would (a project was just
    /// cloned to another machine, and the draft starts its thread there).
    SendDraft,
}

#[derive(Debug, Clone)]
pub enum UndoAction {
    Unsettle(String),
    Unarchive(String),
    /// Bring back every thread "Archive finished" took (`finished`).
    UnarchiveAll(Vec<String>),
    /// Put a thread's snooze and its settling back as they were before it was snoozed.
    Unsnooze {
        thread: String,
        snoozed_until: Option<i64>,
        settled_at: Option<i64>,
    },
    /// Put a follow-up removed from the queue back where it was.
    Requeue {
        thread: String,
        ix: usize,
        message: Queued,
    },
    /// Put `paths` (relative to the top folder of `repo`) back as they were before a restore
    /// (`Restored::undo`, or the undo kept before a review's Undo); other files are left as they are.
    Unrestore {
        thread: String,
        repo: PathBuf,
        sha: String,
        paths: Vec<String>,
    },
    /// Call off a restart to update that's counting down (`RESTART_GRACE`); it waits for a click
    /// or a quit again.
    CancelRestart,
    /// Not an undo: the weekly reminder's way to maintain the project's verification skill.
    MaintainVerification(PathBuf),
    /// Not an undo: Windows, from a launch toast: move Trek to its own folder (`Workspace::move_trek`).
    MoveTrek,
    /// Call off a move to its own folder that's counting down; it waits for a click or for agents.
    CancelMove,
    /// Not an undo: after a move, delete the copy of Trek that was left in the old folder.
    RemoveOldCopy(PathBuf),
    /// Not an undo: open a thread (one an agent started or handed off to).
    OpenThread(String),
    /// Not an undo: open Settings › Plugins (a plugin was added).
    OpenPlugins,
    /// Not an undo: show a file in Finder (File Explorer), a download that just landed.
    RevealFile(PathBuf),
    /// Not an undo: open the system's pane where `Permission` is turned on for Trek.
    OpenPrivacy(crate::permissions::Permission),
    /// Not an undo: open Send feedback (the last run ended in an internal error).
    SendFeedback,
    /// Not an undo: restart into the update that's staged (`Workspace::restart_to_update`).
    RestartToUpdate,
    /// Not an undo: chats are running, so the same restart, once they finish.
    InstallWhenFree,
    /// Bring a deleted note back from the notes folder's `Deleted/`, with its pictures.
    RestoreNote(trek_core::notes::Note),
    /// Put back the comments Clear took off a diff (`diff_review`).
    RestoreComments {
        key: String,
        drafts: Vec<crate::diff_review::Draft>,
    },
}

/// How long a restart the user asked for while agents worked waits once they're done: they may
/// be typing the next message by then, and unsent text doesn't survive a restart.
pub const RESTART_GRACE: Duration = Duration::from_secs(10);

/// How long after one alert from a turn an agent took by itself (a watcher or a monitor woke it),
/// the next such turn ends without another.
const WOKE_ALERT_GAP: Duration = Duration::from_secs(10 * 60);

/// How long after a session started as the user typed didn't start, typing on starts another
/// (`Workspace::warm_thread`).
const WARM_AGAIN: Duration = Duration::from_secs(30);

/// How often a session is told the user is typing (`Command::Warm`), however many keys they press.
pub(crate) const TELL_TYPING: Duration = Duration::from_secs(20);

/// The folder for a new thread in no project, made as its message is typed.
#[derive(Debug, Default, Clone, PartialEq)]
enum SpareChat {
    #[default]
    None,
    Making,
    Ready(PathBuf),
}

/// How long an agent has to act on a stop before Trek ends the turn itself (`force_stop`):
/// longer than any of them takes to wind a tool down.
pub const STOP_GRACE: Duration = Duration::from_secs(20);

/// How soon after the user stops its sub-agents an agent's turn of its own is taken to be it
/// saying so (Claude Code takes one within seconds).
const STOPPED_ECHO: Duration = Duration::from_secs(30);

/// The longest a sub-agent's row waits in its parent's transcript for the call that started it
/// (`LiveThread::place_task_rows`): the agent's report of a call it made comes within moments,
/// so a row that has waited this long has none in this transcript to follow.
pub const ROW_WAIT: Duration = Duration::from_millis(1500);

/// How long a background task asked to stop shows as stopping before Stop is offered again.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// Git state of the folder on screen, for the composer's branch chip.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GitInfo {
    pub is_repo: bool,
    pub branch: Option<String>,
    pub changed: usize,
    pub ahead: u32,
    /// Commits on its upstream not pulled yet.
    pub behind: u32,
    /// The remote's default branch (origin/HEAD), else main/master.
    pub default_branch: Option<String>,
    /// Local branches, most recently committed first.
    pub branches: Vec<String>,
    /// Local branches checked out in another worktree (Trek's own included): git won't switch
    /// to them here.
    pub elsewhere: Vec<String>,
    /// The commit checked out: when it moves, files on disk changed under open editors.
    pub head: Option<String>,
    pub remote: Option<String>,
    /// The repository has a remote at all (any name): without one there's nothing to pull from
    /// or push to.
    pub has_remote: bool,
    /// The branch has an upstream to pull from and push to.
    pub has_upstream: bool,
}

impl GitInfo {
    pub fn on_default(&self) -> bool {
        self.branch.is_some() && self.branch == self.default_branch
    }
}

pub fn read_git_info(cwd: &std::path::Path) -> GitInfo {
    // Read-only: `git status` mustn't take index.lock and trip a switch or commit running now,
    // nor run anything the folder's config names.
    let run = |args: &[&str]| trek_core::git::read(cwd, args);
    if run(&["rev-parse", "--is-inside-work-tree"]).is_none() {
        return GitInfo::default();
    }
    // The rest are independent reads, each a process of its own: one after another they're ten
    // spawns, which on Windows (a hundred milliseconds apiece, or more under a virus scanner) kept
    // the branch chip off the composer for over a second. Side by side it waits for the slowest.
    let (branch, worktrees, head, status, ahead, behind, default_branch, branches, remote, remotes) =
        std::thread::scope(|s| {
            let branch = s.spawn(|| run(&["branch", "--show-current"]).filter(|b| !b.is_empty()));
            let worktrees = s.spawn(|| run(&["worktree", "list", "--porcelain"]));
            let head = s.spawn(|| run(&["rev-parse", "--verify", "-q", "HEAD"]));
            // Every untracked file, not their folders, so the count matches the Git panel's list.
            let status = s.spawn(|| run(&["status", "--porcelain", "-uall"]));
            let ahead = s.spawn(|| run(&["rev-list", "--count", "@{u}..HEAD"]));
            let behind = s.spawn(|| run(&["rev-list", "--count", "HEAD..@{u}"]));
            let default_branch = s.spawn(|| {
                run(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
                    .and_then(|s| s.split_once('/').map(|(_, b)| b.to_string()))
                    .or_else(|| {
                        let local =
                            run(&["branch", "--format=%(refname:short)"]).unwrap_or_default();
                        ["main", "master", "trunk"]
                            .iter()
                            .find(|b| local.lines().any(|l| l == **b))
                            .map(|b| b.to_string())
                    })
            });
            let branches = s.spawn(|| {
                run(&[
                    "for-each-ref",
                    "--sort=-committerdate",
                    "--format=%(refname:short)",
                    "refs/heads",
                ])
            });
            let remote = s.spawn(|| trek_core::repo_facts::fetch(cwd).remote);
            let remotes = s.spawn(|| run(&["remote"]));
            (
                branch.join().unwrap_or_default(),
                worktrees.join().unwrap_or_default(),
                head.join().unwrap_or_default(),
                status.join().unwrap_or_default(),
                ahead.join().unwrap_or_default(),
                behind.join().unwrap_or_default(),
                default_branch.join().unwrap_or_default(),
                branches.join().unwrap_or_default(),
                remote.join().unwrap_or_default(),
                remotes.join().unwrap_or_default(),
            )
        });
    let elsewhere = worktrees
        .map(|s| {
            s.lines()
                .filter_map(|l| l.strip_prefix("branch refs/heads/"))
                .filter(|b| Some(*b) != branch.as_deref())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    GitInfo {
        is_repo: true,
        head,
        elsewhere,
        branch,
        changed: status.map(|s| s.lines().count()).unwrap_or(0),
        has_upstream: ahead.is_some(),
        has_remote: remotes.is_some_and(|r| !r.trim().is_empty()),
        ahead: ahead.and_then(|s| s.parse().ok()).unwrap_or(0),
        behind: behind.and_then(|s| s.parse().ok()).unwrap_or(0),
        default_branch,
        branches: branches
            .map(|s| s.lines().map(str::to_string).collect())
            .unwrap_or_default(),
        remote,
    }
}

/// `models`, `agent`'s, and `chosen` after them when it's a Claude model that isn't there.
pub(crate) fn with_chosen(
    agent: &AgentId,
    mut models: Vec<ModelInfo>,
    chosen: Option<&str>,
) -> Vec<ModelInfo> {
    use crate::composer::same_model;
    if *agent == AgentId::ClaudeCode
        && let Some(id) = chosen
        && !models
            .iter()
            .any(|m| same_model(id, &m.id) || same_model(&m.id, id))
    {
        models.extend(catalog::unlisted_claude_model(id));
    }
    models
}

/// What git said went wrong, for a toast: its `error:`/`fatal:` line without the prefix, with the
/// files it names (local changes a checkout would overwrite), else `fallback`.
pub fn git_error(stderr: &str, fallback: &str) -> Said {
    let lines: Vec<&str> = stderr.lines().collect();
    let Some(at) = lines
        .iter()
        .position(|l| l.starts_with("error:") || l.starts_with("fatal:"))
    else {
        return stderr
            .trim()
            .lines()
            .last()
            .filter(|l| !l.trim().is_empty())
            .unwrap_or(fallback)
            .trim()
            .into();
    };
    let head = lines[at]
        .split_once(':')
        .map_or(lines[at], |(_, rest)| rest)
        .trim();
    let line: String = head
        .chars()
        .take(1)
        .flat_map(char::to_uppercase)
        .chain(head.chars().skip(1))
        .collect();
    let mut msg = Said::from(&line);
    let files: Vec<&str> = lines[at + 1..]
        .iter()
        .take_while(|l| l.starts_with(char::is_whitespace))
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if !files.is_empty() {
        msg = said!(
            "git-named-files",
            what = line.trim_end_matches(':'),
            files = files.iter().take(5).copied().collect::<Vec<_>>().join(", "),
            more = files.len().saturating_sub(5)
        );
    }
    if stderr.contains("commit your changes or stash them") {
        msg = msg.and(" ", said!("git-commit-first"));
    }
    msg
}

/// What goes to the agent as one turn ends.
enum Next {
    /// A queued message.
    Message(Queued),
    /// Recovery sending the agent on its way, with what it may never have had.
    CarryOn(Option<Unheard>),
}

pub struct Workspace {
    /// The message being sent is the user's own typing (`send_typed`), for `send_as` to take.
    typed_reply: bool,
    /// The message being sent is the user's own by another way than typing it in a composer: a
    /// retry, an edit, a word to a bot or a board (`send_own`).
    own_words: Option<i64>,
    /// The message being sent is from a phone, for `deliver` to take: it may show no row for one
    /// that waits (`steers`).
    pub(crate) from_phone: bool,
    /// The request under way is Muse's (`muse_through`): what it picks isn't the user's pick.
    pub(crate) muse_asks: bool,
    /// The message being sent is a retry's, for `deliver` to take: it adds no row.
    quiet_prompt: Option<recover::Quiet>,
    pub store: Store,
    pub settings: Settings,
    pub threads: Vec<Thread>,
    pub projects: Vec<Project>,
    /// Projects being read back from the cloud (`fetch_projects_in_the_cloud`).
    fetching_projects: HashSet<PathBuf>,
    pub agents: Vec<DetectedAgent>,
    /// Live models from the user's Codex setup (custom providers included).
    pub codex_models: Vec<ModelInfo>,
    /// Live models from direct providers (OpenRouter, DeepSeek, etc.).
    pub direct_models: HashMap<String, Vec<ModelInfo>>,
    /// Direct model fetches currently in flight, by provider id.
    pub direct_inflight: HashSet<String>,
    /// When each command Trek ran in a terminal for setup (an agent's install or sign-in) last
    /// ended, by the command's line: Settings stops saying "Installing…" at once.
    pub setup_ended: HashMap<String, std::time::Instant>,
    /// Agents and accounts whose sign-in was handed to a terminal (`sign_in`).
    logins_opened: HashMap<String, sign_in::LoginOpened>,
    /// Agents (`install_hint` keys) whose install ended in a terminal, to say how it went once
    /// they've been looked for again.
    installs_awaited: Vec<&'static str>,
    /// Agents (`AgentId::key`) whose sign-in terminal is open and who weren't signed in: asked
    /// every `login_recheck` until they are (`sign_in`).
    login_watch: HashMap<String, sign_in::LoginWatch>,
    pub login_recheck: std::time::Duration,
    /// Agents Trek saw sign in after opening their login terminal, for Settings and the terminal
    /// to say so.
    signed_in: HashMap<String, SignedIn>,
    /// A scan was asked for while one ran: another follows, so what it finds is current.
    detect_again: bool,
    /// What asking each provider about the key just saved found: `None` while it is asked
    /// (`check_api_key`; Settings › Models and onboarding say it).
    pub key_checks: HashMap<String, Option<trek_agents::KeyCheck>>,
    /// What the last look at each custom endpoint's models found, by its id
    /// (`custom_endpoints::check_custom_endpoint`; Settings › Models says it).
    pub custom_status: HashMap<String, custom_endpoints::EndpointStatus>,
    /// Which check of each custom endpoint is the latest, so an older answer is dropped.
    custom_checks: HashMap<String, u64>,
    /// Anthropic said its key is an organization's, so requests must name a workspace: Settings ›
    /// Models asks for the ID under the key, and only then (`anthropic_needs_workspace`).
    pub anthropic_wants_workspace: bool,
    /// What checking each of the user's MCP servers found, by name (`check_mcp_server`).
    pub mcp_checks: HashMap<String, McpCheck>,
    /// The sign-in to a remote MCP server that's under way, or why the last one failed, by the
    /// server's name (`sign_in_mcp_server`).
    pub mcp_sign_ins: HashMap<String, McpSignIn>,
    /// The work of each sign-in under way, to give it up.
    mcp_sign_in_work: HashMap<String, tokio::task::AbortHandle>,
    /// Those whose page is open on a phone, or will be (`mcp_phone`).
    mcp_phone: HashMap<String, mcp_phone::PhoneSide>,
    /// Ports the phone said are taken there, while its sign-in starts over at another.
    phone_ports_taken: Vec<u16>,
    /// The servers being added or changed, whose tokens are on their way to the Keychain.
    mcp_saving: Vec<mcp::McpSaving>,
    /// What's written to the Keychain for servers and added agents, in order.
    keychain: secret_queue::SecretQueue,
    /// What agents did with the user's secrets and money ([`Self::activity`]).
    activity: kept_log::KeptLog<trek_core::secrets::audit::Event>,
    /// What each sign-in to a Google account is for, by the same key (`sign_in_account`).
    pub mcp_asks: HashMap<String, AccountAsk>,
    /// Whether Trek is finding out whose the old sign-ins are (`find_out_accounts`).
    mcp_naming: bool,
    /// When Trek last asked whose the sign-ins are that don't say.
    mcp_named_at: Option<Instant>,
    /// Where the verify app's stand-in for Google is (`mcp_accounts::demo`).
    #[cfg(feature = "shots")]
    demo_google_at: Option<String>,
    pub detecting: bool,
    /// A look for agents has ended since launch: what's in `agents` is what was found.
    pub looked: bool,
    /// The cloud providers the user has a key for, as last read (each is a Keychain read, and
    /// `ready_agents` runs while drawing). Kept up as keys are saved and removed, and read again
    /// when the agents are looked for.
    pub keyed_providers: Vec<&'static str>,
    pub importing: bool,
    pub import_summary: Option<ImportSummary>,
    /// Worktrees other apps keep, on offer and brought over (`worktree_apps`).
    pub worktree_apps: worktree_apps::WorktreeApps,
    /// Pull requests threads opened, and what their checks say (`pr_checks`).
    pub pr_checks: pr_checks::PrChecks,
    /// The projects' pull requests, for the devices that look at them (`pulls`).
    pub pulls: pulls::PullList,
    pub live: HashMap<String, LiveThread>,
    pub route: Route,
    /// Onboarding is to start over at this step (`open_onboarding`); the onboarding view takes it.
    pub onboarding_restart: Option<crate::onboarding::Step>,
    pub draft_prefs: Prefs,
    /// What was picked for each project's unsent new thread, by the draft's folder.
    pub(crate) draft_picks: HashMap<PathBuf, DraftPicks>,
    /// What the Study screen's composer starts (`study::StudyDraft`).
    pub study: study::StudyDraft,
    /// Bots from other platforms and Trek's own (`bots`).
    pub bots: bots::BotsState,
    /// What Trek checks its files by, and what waits for the owner (`seals`).
    pub seal: seals::SealState,
    /// What a bot can be given of the owner's day (`ground`).
    pub ground: ground::GroundState,
    /// And of their professional presence (`desk`).
    pub desk: desk::DeskState,
    pub updater: crate::updater::Updater,
    /// The agent CLIs' versions and updates asked for.
    pub agent_updates: crate::agent_updates::AgentUpdates,
    pub sidebar_collapsed: bool,
    /// The sidebar was brought out beside a board of designs, which has the window to itself
    /// until it's asked for. Only while the board is open: `sidebar_collapsed` is how it is
    /// everywhere else, and a board never touches that (`put_sidebar`).
    pub board_sidebar: bool,
    /// The sidebar's edge is in hand (`root`'s drag): its width follows the pointer, not a spring.
    pub sidebar_dragging: bool,
    /// The threads open as tabs in the main window, by id, in order (see `tabs`).
    pub tabs: Vec<String>,
    /// The phone server, while Settings › Phone has it on (see `remote`).
    pub remote: Option<crate::remote::Remote>,
    /// This computer's power, followed while the phone server runs (`power`).
    pub power: Option<crate::power::Power>,
    /// The system said it was going to sleep, and hasn't said it woke.
    pub asleep: bool,
    /// Holds this computer's sleep off for its paired devices, let go when dropped (`power`).
    pub staying: Option<crate::power::Staying>,
    /// When the system last wouldn't, though it should.
    pub stay_refused: Option<Instant>,
    /// Other machines running Trek that this one drives, and their threads (`machines`).
    pub machines: crate::machines::Machines,
    pub remote_starting: bool,
    /// The paired devices as the devices file has them, read while the phone server is off (so
    /// Settings can list them and unpair one); `None` until read again (`remote::paired_devices`).
    pub saved_devices:
        std::cell::RefCell<Option<(Vec<trek_remote::DeviceInfo>, Vec<trek_remote::DeviceInfo>)>>,
    /// Devices unpaired while the server was starting: the server it started takes them off too.
    pub unpaired_while_starting: Vec<String>,
    /// What "Delete all Trek data" planned and what it couldn't delete, once it has run (`wipe`).
    pub wiped: Option<(trek_core::wipe::Plan, trek_core::wipe::Outcome)>,
    /// Why the phone server last failed to start; it's tried again shortly (`remote::RETRY`).
    pub remote_error: Option<String>,
    /// An update of the iPhone app run from here (`remote::phone_update`).
    pub phone_update: crate::remote::phone_update::PhoneUpdates,
    pub remote_retry: Option<Task<()>>,
    pub settled_open: bool,
    /// The sidebar's search text. Change it with `set_search`, which also searches messages.
    pub search: String,
    /// Full-text results for `search`.
    pub search_results: SearchResults,
    _search_task: Option<Task<()>>,
    /// Bumped when the search index takes in more than a turn's worth (background indexing, a
    /// finished turn), so searches on screen can run again.
    pub search_epoch: u64,
    /// The message the transcript should scroll to next (`open_thread_at`).
    pub reveal: Option<Reveal>,
    /// Threads whose title just changed, with the title before and when: it animates in where
    /// it's shown (`title_reveal`).
    pub retitled: HashMap<String, (String, Instant)>,
    /// Imported transcripts and older rows are being added to the search index.
    indexing: bool,
    /// More was handed to the index while it ran (a big save): go round once more.
    index_again: bool,
    pub project_filter: Option<String>,
    /// Bumped whenever any agent turn finishes (tools refresh on it).
    pub turns_finished: u64,
    /// Bumped when a phone changes a note: the Notes screen reads them again.
    pub notes_epoch: u64,
    pub git_info: HashMap<PathBuf, GitInfo>,
    /// When each folder's git info was last asked for (refresh_git throttles to it).
    git_fetched: HashMap<PathBuf, Instant>,
    /// The newest git read asked for, per folder (`refresh_git_at`).
    git_reads: HashMap<PathBuf, u64>,
    /// Git reads started and not yet landed, stale ones included (`shot` waits for it to reach 0).
    pub git_inflight: usize,
    /// Checkouts with a `git switch` running (by checkout root).
    pub switching: HashSet<PathBuf>,
    /// Bumped when files on disk changed wholesale under the app (another branch or commit
    /// checked out, a rewind): open editors reload, file lists read again.
    pub files_epoch: u64,
    /// Tests answer for the agents' usage reads (`refresh_usage`), as `usage_probe` does for
    /// the check before a resume.
    pub usage_fetch: Option<usage::UsageFetch>,
    /// Usage reads under way, by `AgentId::key()`.
    usage_inflight: HashSet<String>,
    /// When each agent's usage was last read (unix ms), by `AgentId::key()`.
    usage_fetched: HashMap<String, i64>,
    /// Agents whose commands and models were read this run (or are being read), with their
    /// usage or without: one the Usage card doesn't show isn't read again on its cadence.
    commands_read: HashSet<String>,
    /// Agents whose status was read without their usage (not on the Usage card): their rows
    /// show what was kept from before, if anything, until their usage is read.
    usage_unread: HashSet<String>,
    /// What each agent last said of its plan and limits, kept across launches: the Usage card
    /// shows it, with when it was read, until the agent is read again.
    pub usage_cached: HashMap<String, usage::Snapshot>,
    /// Tokens Trek recorded per agent today, and what they cost (`refresh_usage_today`).
    pub usage_today: HashMap<String, (u64, trek_core::pricing::Spend)>,
    usage_today_reading: bool,
    usage_today_again: bool,
    /// Basecamp's numbers, kept between its passes over the store (the window's and the phone's).
    pub basecamp_cache: trek_core::basecamp::Cache,
    /// Account, plan, usage limits and slash commands per vendor CLI, keyed by `AgentId::key()`.
    pub agent_status: HashMap<String, AgentStatus>,
    /// The same for the accounts beyond each agent's normal login, and more (`accounts`).
    pub accounts: accounts::AccountState,
    pub status_fetched_at: i64,
    /// Counts the changes to `threads` (one added, gone, or changed through `mutate_thread`):
    /// what's built from all of them is built again only when this has moved.
    pub threads_gen: u64,
    /// What the sidebar's Archived list shows: the threads the user archived, newest first (up to
    /// `ARCHIVED_SHOWN`). Read again when something is archived or brought back.
    pub archived: Vec<Thread>,
    /// When Devin was last asked for its plan and quota (`refresh_devin_usage`).
    devin_status_at: i64,
    /// Devin's plan and quota are being read.
    pub devin_loading: bool,
    /// When Grok was last asked for its plan and quota (`refresh_grok_usage`).
    grok_status_at: i64,
    /// Grok's plan and quota are being read.
    pub grok_loading: bool,
    /// What each installed ACP agent reported (models, login state), keyed by `AgentId::key()`.
    pub acp_info: HashMap<String, Result<AcpInfo, Said>>,
    /// ACP agents currently performing an authentication flow.
    pub authenticating_agents: HashSet<String>,
    /// The attempt under way for each of those: its number, and what stops it.
    acp_sign_ins: HashMap<String, (u64, tokio::task::AbortHandle)>,
    /// The ACP Registry and the agents being added from it (Settings › Agents › Add agent).
    pub added_agents: AddedAgents,
    /// Node.js being set up for an agent install that runs npm, or found missing by one.
    pub node_setup: Option<NodeSetup>,
    /// What's being asked for in context: a feature's macOS permissions, on a card over the
    /// composer (`setup::Feature`).
    pub permission_ask: Option<crate::setup::Feature>,
    /// What projects' own Claude Code setup holds, by the folder a session runs in, as last read.
    pub project_setups: HashMap<PathBuf, project_setup::ProjectSetup>,
    /// The last answer about a project's setup, while it's being kept: the next one waits for it.
    setup_answering: Option<gpui_kit::Task<()>>,
    /// Folders whose setup is being read, and whether to read it once more after.
    setup_looks: HashMap<PathBuf, bool>,
    /// How often what a folder's setup gives its sessions has changed: Claude Code's commands
    /// there, asked for before the last time, are no longer the ones on offer.
    setup_turns: HashMap<PathBuf, u32>,
    /// Permissions whose system prompt the ask card showed this run: their button opens the
    /// pane next time (Accessibility and Screen Recording don't say they were asked).
    pub permission_prompted: HashSet<crate::permissions::Permission>,
    /// While the ask card is up: its permissions looked at every second, so it goes once granted.
    permission_poll: Option<Task<()>>,
    /// An agent being installed and signed in from the new-thread screen, without a terminal.
    pub connect: Option<crate::setup::Connect>,
    /// The new-thread screen's "Other ways" to start are shown (an API key, a model on this
    /// computer, another agent).
    pub connect_others: bool,
    /// What OpenCode last said it offers for nothing (Start free, and after a turn on one failed).
    pub free_models: FreeList,
    /// "Start free" was begun and no way to start is done yet: OpenCode isn't one of the agents
    /// that are ready till then, as nobody has picked its model.
    free_unfinished: bool,
    /// "Start free" turned OpenCode on, which was off in Settings.
    free_was_off: bool,
    /// How far the panel that sets an agent up is scrolled, in a window too short for it.
    pub connect_scroll: gpui_kit::ScrollHandle,
    connect_task: Option<Task<()>>,
    /// Where a setup step opened from Settings › Get Set Up goes back to when it's done.
    pub onboarding_return: Option<Route>,
    /// The part of the Settings page in front that a link asked for: the page scrolls to it once
    /// and forgets it.
    pub settings_section: Option<SettingsSection>,
    /// A first run left onboarding while agents were still being looked for: the best one found
    /// becomes the default agent when the scan ends.
    pick_default_agent: bool,
    /// Screenshots of the new-thread screen with no agent ready (`setup-demo`): the mock hides.
    #[cfg(feature = "shots")]
    pub no_agent_demo: bool,
    /// ffmpeg or yt-dlp being downloaded for the video watcher (Settings › Tools › Video), or
    /// failed to download; `media_revision` counts the downloads that finished.
    pub media_setup: Option<MediaSetup>,
    pub media_revision: u32,
    /// Slash commands an agent offered in its last session in a folder: (`AgentId::key()`, cwd).
    agent_commands: HashMap<(String, PathBuf), Vec<SlashCommand>>,
    pub usage_loading: bool,
    /// Reset credits currently being consumed; keeps the Usage action single-flight.
    reset_credits_in_flight: HashSet<String>,
    /// The project open on Settings → Project (project id).
    pub settings_project: Option<String>,
    /// An agent session started while the user was still typing a new thread's first message.
    pub warm: Option<(WarmKey, trek_agents::SessionHandle, Instant)>,
    /// A `settle_merged` pass is running.
    checking_merges: bool,
    /// When `tidy_inbox` last ran: snoozes that ended since then bring their threads back.
    tidied_at: i64,
    /// The thread the user last sent a prompt to from a composer (`attention`).
    last_prompt: Option<String>,
    /// Where the jump key last went and its place on the list then (`attention`).
    jumped_to: Option<(String, usize)>,
    /// Threads this launch found mid-turn, and how recent they were then: until something newer
    /// happens in one, that's why it's unread (`attention`).
    cut_short: HashMap<String, i64>,
    /// A Trek menu is open over the window; native views (the browser) hide so they don't cover it.
    pub overlay_open: bool,
    /// The update card is open (`crate::update_card`).
    pub update_card_open: bool,
    /// An update is in and Trek is quitting for it.
    pub leaving: bool,
    pub main_window: Option<AnyWindowHandle>,
    /// The threads that boards of designs had started: the board says what came of them.
    board_work: Vec<design::BoardWork>,
    /// Whether an agent had worked in a board's thread that isn't loaded, and as of when.
    board_worked: std::cell::RefCell<HashMap<String, (i64, bool)>>,
    /// Which layout the main window shows: the harness, or the editor (Trek IDE).
    pub mode: Mode,
    /// The folder the IDE's file tree is rooted at (`None` → the welcome screen).
    pub ide_root: Option<PathBuf>,
    /// The editor's AI side bar: its chat tabs and what a new chat starts with.
    pub ide_chat: IdeChat,
    /// The side chat's tabs (`Scope::Side`), for this run.
    pub side_chat: IdeChat,
    /// The board of designs on screen: its thread (`Scope::Design`).
    pub design: DesignChat,
    /// Two threads side by side in the main window (`split`).
    pub split: Option<split::Split>,
    /// The main area's width as last drawn: whether two panes fit.
    pub split_room: std::cell::Cell<f32>,
    /// The main window has room for the overview's pinned column (set as the window draws).
    pub hub_room: std::cell::Cell<bool>,
    /// The chat tabs as last kept in the store for the IDE folder (`chats_moved`).
    ide_chats_saved: Option<String>,
    /// What the language servers last said about each open file, for Problems and the status bar.
    pub diagnostics: HashMap<PathBuf, Vec<lsp_types::Diagnostic>>,
    /// Open reviews of what agents changed (Keep / Undo), by thread (`review`).
    pub reviews: HashMap<String, Review>,
    /// Comments on diffs not sent yet and files marked viewed, by thread (or folder: see
    /// `diff_review`), kept in the store.
    pub review_notes: HashMap<String, crate::diff_review::Notes>,
    /// The keys of those that can't be read, still saved under them.
    unread_notes: HashSet<String>,
    /// Bumped when `review_notes` changes: the diffs on show build their rows again.
    pub review_notes_epoch: u64,
    /// Bumped as agents finish tool calls and turns, which may have written files: the editor's
    /// clean buffers read their files again.
    pub agent_edits: u64,
    /// A file the editor's file bar stepped to: its editor puts the caret on its first hunk.
    pub reveal_hunk: Option<PathBuf>,
    /// Live language servers per (root, language), spawned lazily as files open; only the most
    /// recently used roots keep theirs.
    lsp_servers: crate::lsp_client::Servers,
    ide_prev_route: Option<Route>,
    /// Threads open in windows of their own.
    pub thread_windows: HashMap<String, AnyWindowHandle>,
    /// Where the user was before the update that started this Trek (`come_back`).
    pub came_back: crate::come_back::CameBack,
    /// Agents using the computer in the background, and the picture-in-picture window that
    /// shows them (`background_use`).
    pub background_use: Entity<crate::background_use::BackgroundUse>,
    /// A message for the main window's composer while that window is being reopened: a window
    /// opened just now hears no events until later, so `TrekWindow::new` takes it from here.
    pub pending_compose: Option<(String, String, Vec<PathBuf>)>,
    /// Offer Trek's scripted mock agent (`TREK_MOCK_AGENT=1`, and in tests).
    pub mock_agent: bool,
    /// The models that can write the composer's prediction (`predicting`).
    pub predicting: predicting::Predicting,
    /// Tests: run once as the next turn ends, before its end checkpoint: what the agent changes
    /// over a turn, without an agent that changes files.
    #[cfg(any(test, feature = "test-support"))]
    pub at_turn_end: Option<Box<dyn FnOnce()>>,
    /// Where Basecamp goes back to (Esc): the screen it was opened from.
    basecamp_back: Option<Route>,
    /// Where leaving Settings goes back to: the thread or draft it was opened from.
    settings_back: Option<Route>,
    /// Where a file opened on its own (Agents mode, from the Explorer) goes back to when it's
    /// closed: the screen it was opened from.
    editor_back: Option<Route>,
    /// Composer defaults as last copied into `draft_prefs` (`default_prefs_key`),
    /// so `save_settings` can tell when the user changed them.
    applied_defaults: DefaultPrefs,
    /// Windows: whether the scheduled task that updates Trek while it's closed was last set up
    /// (`Some(true)`) or taken away, as Settings › Updates had it; `None` before it was.
    #[cfg(windows)]
    update_task: Option<bool>,
    tasks: Vec<Task<()>>,
    /// A restart the user asked for while agents worked, counting down now that they're done.
    restart_countdown: Option<Task<()>>,
    /// A restart asked for to get Trek's permissions back (its bundle was replaced on disk:
    /// `permissions::Status::Replaced`), waiting for agents like a restart to update.
    restart_wanted: bool,
    /// When a save last failed in a way the user was told of (`save_failed`): once in a while,
    /// not on every streamed word.
    save_warned: Option<Instant>,
    /// Trek is on its way out: what sessions say from here on isn't news (`root::quit`).
    pub quitting: bool,
    /// Chats a quit or a crash cut off, by thread, until they're dealt with (`resume`).
    pub interrupted: HashMap<String, resume::Offer>,
    /// Threads whose offer the user dismissed, and that haven't gone on since: their last turn
    /// still didn't finish.
    left_cut_off: HashSet<String>,
    /// Messages in progress, kept for the next launch (`unsent`).
    unsent: unsent::UnsentBook,
    /// The editors open: their unsaved edits hold a restart back (`unsaved_files`).
    editors: Vec<WeakEntity<crate::editor::EditorView>>,
    /// A move out of a folder Trek can't update itself in (Windows), under way.
    pub moving: relocate::Moving,
    /// What a move does to the machine; tests replace it.
    pub mover: relocate::Mover,
    /// The copy Trek left in the folder it moved out of, while the Updates page offers to remove it.
    pub old_copy: Option<crate::updater::OldCopy>,
    /// What a test says keeps Trek from updating itself, instead of where the test binary is.
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub blocked: Option<Option<trek_core::update::Blocker>>,
    /// Each check a test's `blocked` answered for: whether the user asked (`blocker_now`) or not.
    #[cfg(any(test, feature = "test-support"))]
    pub checks_asked: Vec<bool>,
    /// Why Trek's database couldn't be opened, until the main window has said so: this session
    /// runs on an in-memory copy and nothing is saved.
    pub store_error: Option<String>,
    /// Wall-clock time for usage limits (tests set their own).
    pub clock: Clock,
    /// Wakes when the next usage-limit pause ends (`schedule_limits`).
    pub limit_timer: Option<Task<()>>,
    /// No resume goes before this (unix ms): just after launch, Trek finds its feet first.
    resumes_from: i64,
    /// Threads whose agent is being asked whether its limit really reset.
    limit_checks: HashSet<String>,
    /// When each login's usage last read was asked for (unix ms; `limits::login_key`).
    limits_read_at: HashMap<String, i64>,
    /// When a running turn last said how full a window is, by login and the window's label.
    windows_said_at: HashMap<(String, String), i64>,
    /// How many times in a row each login's usage didn't come (`Workspace::note_missed`).
    usage_missed: HashMap<String, u32>,
    /// When `refresh_usage_when_due` last asked (unix ms).
    usage_asked_at: i64,
    /// Looks for the connection coming back while a thread waits for it (`watch_network`).
    network_watch: Option<Task<()>>,
    /// The waiting threads whose last look found no connection.
    network_down: HashSet<String>,
    /// Asks agents for their usage windows before a resume; Claude Code's and Codex's own report
    /// when unset (tests set their own).
    pub usage_probe: Option<limits::UsageProbe>,
    /// Says whether an agent's provider can be reached, before an offline thread goes again;
    /// Trek's own look when unset (tests set their own).
    pub online_probe: Option<recover::OnlineProbe>,
    /// Spends a granted reset credit (Usage › "Use reset"); Codex's app-server when unset (tests
    /// set their own). Runs on Trek's tokio runtime.
    pub reset_consumer: Option<ResetConsumer>,
    /// Trek's end of its agents' orchestration tools, when its socket could be opened.
    pub ipc: Option<crate::ipc::IpcServer>,
    _ipc_calls: Option<Task<()>>,
    /// Where calls to remote servers on their way ask something of this (`server_asks`), and
    /// those that have asked the person something, by their number.
    server_then: Option<async_channel::Sender<server_asks::Then>>,
    server_calls: HashMap<u64, server_asks::ServerCall>,
    /// How often each thread was stopped: a call from before doesn't ask after.
    server_stops: HashMap<String, u64>,
    /// Sub-agents started this run, by thread id (`workspace::orchestrate`).
    pub delegations: HashMap<String, orchestrate::Delegation>,
    /// The threads another of the user's computers has, or that are here from one (`carry`).
    carries: carry::Carries,
    schedules: schedules::Schedules,
    /// Sub-agents' reports for parents that haven't heard them yet (kept in the store too).
    wakes: HashMap<String, Vec<trek_core::orchestrate::Report>>,
    /// Reports that wait for the user: for parents whose own turn the last quit cut off, and news
    /// of threads for one woken as often as Trek allows since the user last wrote there. They go
    /// out once a turn of the user's has ended there (kept in the store too).
    parked: HashMap<String, Vec<trek_core::orchestrate::Report>>,
    /// Parents about to be woken: reports that come in meanwhile go in the same message.
    gathering: HashMap<String, Task<()>>,
    /// The jobs several agents work on, and the boards they share (`team`).
    teams: team::Teams,
    places: find::Places,
    /// Calls waiting on a thread to finish or need the user (`read_thread` with `wait`), by that
    /// thread's id: each with the thread whose agent made it.
    thread_waiters: HashMap<String, Vec<(String, async_channel::Sender<crate::ipc::Reply>)>>,
    /// Threads an agent started whose current work it waits to hear about (`start_thread` with
    /// `notify`, and each `send_to_thread` since): their turn's end wakes it (`lineage`). With the
    /// state it was last told of short of that, so it isn't told twice. Kept in the store too.
    awaited: HashMap<String, Option<String>>,
    /// By thread, the threads whose agents wrote there without having started it: each hears how
    /// the turn that message went to ends. Kept in the store too.
    awaited_by: HashMap<String, Vec<String>>,
    /// The orchestration key of the pre-warmed draft session (`warm`), until it has a thread.
    warm_ipc: Option<String>,
    /// The folder the thread being typed gets, when it's in no project (`warm_chat`).
    spare_chat: SpareChat,
    /// The thread the main window's draft last became as it was sent: the terminal dock hands
    /// the draft's shells on to it.
    pub draft_became: Option<String>,
    /// The paired machine a new thread with no project starts on (`None`: this Mac). For the
    /// session only; a project's choice is kept in its preferences.
    pub draft_machine_unfiled: Option<String>,
    /// The staged update a toast has already announced (once per version).
    ready_said: Option<String>,
    /// Threads setting up or maintaining a project's verification skill (`workspace::verification`).
    verify_runs: HashMap<String, verification::VerifyRun>,
    /// What finished turns changed (`turn_changes`).
    changes_cache: turn_changes::Cache,
    /// What quitting runs to end every child process group this process started
    /// (`trek_core::procs::end_all`). None in tests, which share one process: one test quitting
    /// mustn't end another's children.
    pub end_children_on_quit: Option<fn(std::time::Duration)>,
}

impl EventEmitter<WorkspaceEvent> for Workspace {}

impl Workspace {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (mut settings, settings_problem) = Settings::load_checked();
        let (store, store_error) = match Store::open_default() {
            Ok(store) => (store, None),
            // The main window asks whether to quit or go on with nothing saved (`store_error`).
            Err(e) => {
                tracing::error!("database: {e:#}; nothing is saved this session");
                (
                    Store::in_memory().expect("in-memory store"),
                    Some(format!("{e:#}")),
                )
            }
        };
        let alone = hold_data_folder();
        // The PATH agents get comes from the user's login shell, asked once a launch: 100 to 300
        // ms of `zsh -ilc` (its rc files). Asked now, on a thread of its own, so the first message
        // doesn't wait for it on the UI thread, as it did when its session started.
        std::thread::spawn(|| {
            trek_core::detect::login_path();
        });
        // And the Open in programs, which the hub lists on every frame: it's drawn without them
        // until they're found, then once more.
        let (found, openers) = async_channel::bounded::<()>(1);
        std::thread::spawn(move || {
            crate::hub::find_openers();
            let _ = found.try_send(());
        });
        cx.spawn(async move |_, cx| {
            if openers.recv().await.is_ok() {
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
        // Agents and language servers a crashed run left behind go first.
        cx.background_executor()
            .spawn(async { trek_core::procs::reap_stale() })
            .detach();
        let mut launch_toasts: Vec<String> = settings_problem
            .map(|p| p.message().shown().into_owned())
            .into_iter()
            .collect();
        // The last run ended in an internal error: said once, with a way to report it.
        let crash = crate::logging::take_crash_note(&trek_core::paths::data_dir());
        if store.newer_schema().is_some() {
            launch_toasts.push(t!("launch-newer-data"));
        }
        // Two Treks on one data folder would each write their own copy of the settings over the
        // other's: the one that came second leaves the file alone.
        if !alone {
            settings
                .guard
                .block("another Trek is using this data folder");
            launch_toasts.push(t!("launch-another-trek"));
        }
        // Side chats an earlier run started from a draft can't be reopened: they go before any
        // opens. Their file checkpoints go in the background, with those of threads put away
        // long ago, which only keep objects alive in the user's repos. Not while another Trek
        // has the data folder: its draft side chats are open right now.
        if alone {
            let orphans = store.drop_orphan_side_chats().unwrap_or_else(|e| {
                tracing::warn!("drop orphaned side chats: {e:#}");
                vec![]
            });
            let s = store.clone();
            cx.background_executor()
                .spawn(async move {
                    for (thread, checkpoints) in orphans {
                        let mut repos: HashSet<PathBuf> =
                            checkpoints.into_iter().map(|c| c.repo).collect();
                        repos.extend(thread.cwd.filter(|c| in_repo(Some(c))));
                        for repo in repos {
                            if let Some(Err(e)) = trek_core::checkpoint::Repo::find(&repo)
                                .map(|r| r.delete_all(&thread.id))
                            {
                                tracing::warn!("drop checkpoints of {}: {e:#}", thread.id);
                            }
                        }
                    }
                    if let Err(e) = trek_core::checkpoint::prune_stale(&s, now_ms()) {
                        tracing::warn!("prune old checkpoints: {e:#}");
                    }
                })
                .detach();
        }
        // Read, and gone, before anything else a broken launch could trip over.
        let back = crate::come_back::note_for_this_launch(alone);
        // Made beside the rest of the launch, which never waits for it.
        let painting = back.as_ref().and_then(|note| {
            crate::cover::Making::at_launch(note.cover.as_ref(), trek_core::VERSION, &settings)
        });
        // TREK_ONBOARDING=1 replays onboarding without resetting anything (design review, support).
        let replay = std::env::var("TREK_ONBOARDING").is_ok_and(|v| v == "1");
        let mut this = Self::build(store, settings, alone, true, cx);
        this.store_error = store_error;
        // What the files say of bots, phones and permissions, against what Trek wrote itself.
        this.seal_begin(cx);
        if replay {
            this.route = Route::Onboarding;
        }
        if let Some(note) = back {
            this.come_back(note, cx);
            this.came_back.painting = painting;
        }
        this.detect_agents(cx);
        this.look_for_on_device_model(false, cx);
        this.refresh_git(cx);
        this.pr_checks_start(cx);
        if this.settings.onboarding.completed {
            this.import_threads(cx);
        } else {
            this.index_for_search(cx);
        }
        // Only a bundled Trek manages updates; a dev build sharing the data folder leaves them be.
        let after_update = if trek_core::update::blocker().is_none() {
            trek_core::update::after_launch()
        } else {
            None
        };
        // Toasts with a button: a move out of where Trek is, and the old copy it left.
        let mut launch_actions: Vec<(String, UndoAction)> = vec![];
        launch_actions.extend(crash.map(|note| (note, UndoAction::SendFeedback)));
        let windows = crate::words::is_windows();
        // Where Trek runs now, and the old copy: told by a toast and the Updates page (`arrived`),
        // once the user's shortcuts have been looked through.
        if windows && let Some(relocated) = trek_core::update::relocate::at_launch() {
            tracing::info!(
                "relocation: now running from {}, moved from {}",
                relocated.moved.to.display(),
                relocated.moved.from.display()
            );
            this.arrived(relocated, cx);
        }
        // A .deb or tarball install, which the user updates by hand, shows what the new one brought
        // as well (`Blocker::notify_only`).
        if trek_core::update::blocker().is_none_or(|b| b.notify_only()) {
            // Windows: trek-update couldn't swap the update in, and put this version back.
            if let Some(failure) = trek_core::update::take_install_failure() {
                match relocate::failure_offer(&failure, windows) {
                    Some(undo) => launch_actions.push((failure.shown().into_owned(), undo)),
                    None => launch_toasts.push(failure.shown().into_owned()),
                }
            }
            // A first launch has nothing new to show; one after an update shows what it brought
            // (from a build older than "What's new", whose setting is still empty).
            if this.settings.updates.seen_notes.is_empty() {
                this.settings.updates.seen_notes = after_update
                    .clone()
                    .unwrap_or_else(|| trek_core::VERSION.into());
                this.save_settings(cx);
            }
            this.fetch_changelog(cx);
        }
        launch_actions.extend(relocate::guarded_offer(
            trek_core::update::blocker(),
            windows,
        ));
        launch_toasts.extend(this.store.tell_unread());
        if !launch_toasts.is_empty() || !launch_actions.is_empty() {
            // Spawned so they land after the window has subscribed to workspace events.
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |_, cx| {
                    for message in launch_toasts {
                        cx.emit(WorkspaceEvent::Toast {
                            message,
                            undo: None,
                        });
                    }
                    for (message, undo) in launch_actions {
                        cx.emit(WorkspaceEvent::Toast {
                            message,
                            undo: Some(undo),
                        });
                    }
                });
            })
            .detach();
        }
        if let Some(from) = after_update {
            tracing::info!("updated from {from} to {}", trek_core::VERSION);
            this.updated(from, cx);
        }
        if this.settings.updates.auto_check {
            this.check_for_updates(false, cx);
        }
        this.agent_updates = crate::agent_updates::AgentUpdates::at_launch();
        if this.agent_updates.mock && this.agent_updates.start_at_launch() {
            this.update_all_agents(cx);
        }
        // At every launch, whatever the last check found: a CLI may have been updated (or a
        // new version come out) while Trek was closed. Its cached finds show meanwhile.
        this.check_agent_updates(false, cx);
        this.start_housekeeping(cx);
        // The phone server, if it was on.
        this.sync_remote(cx);
        let keep = this.settings.snapshots.keep_days;
        cx.background_executor()
            .spawn(async move { crate::mentions::prune_snapshots(keep) })
            .detach();
        // TREK_MOCK_PROMPT starts a mock thread at launch, for performance measurements and demos
        // that can't touch the UI. Only with the mock agent on, and in a scratch folder of its
        // own: in one of the user's repos its turns would leave checkpoint refs behind.
        if let Some(prompt) = std::env::var("TREK_MOCK_PROMPT")
            .ok()
            .filter(|_| this.mock_agent)
        {
            let scratch = trek_core::paths::data_dir().join("mock-project");
            match std::fs::create_dir_all(&scratch)
                .map_err(anyhow::Error::from)
                .and_then(|_| this.store.ensure_project(&scratch))
            {
                Ok(p) => {
                    this.reload(cx);
                    this.route = Route::Draft {
                        project: Some(p.path),
                    };
                    this.draft_prefs.agent = AgentId::Direct(catalog::MOCK_PROVIDER.into());
                    this.draft_prefs.model = None;
                    this.draft_prefs.worktree = false;
                    this.send(prompt, vec![], cx);
                }
                Err(e) => tracing::warn!("mock prompt: {e:#}"),
            }
        }
        this
    }

    /// The model over `store` and `settings` alone: no agent detection, import, update check or
    /// housekeeping is started (`new` adds those). Tests build on this.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with(store: Store, settings: Settings, cx: &mut Context<Self>) -> Self {
        Self::build(store, settings, true, false, cx)
    }

    /// `with`, where `alone`: no other Trek is using the data folder (`hold_data_folder`), and
    /// `sealed`: what decides in it is checked before it counts (`seals`, begun by `new`).
    fn build(
        store: Store,
        mut settings: Settings,
        alone: bool,
        sealed: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let seal = seals::SealState::begun(sealed, &mut settings);
        // The endpoints the user added, where `direct_provider` finds them (before the lists kept
        // for them are read). Left alone when there are none: nothing is registered then, and a
        // test's own workspace must not take another's away.
        if !settings.custom_endpoints.is_empty() {
            trek_core::custom_endpoint::sync(&settings.custom_endpoints);
        }
        // Whatever a crash left of the secrets agents asked for.
        trek_core::session_secrets::forget_all();
        // No session runs yet: turns an earlier run left open (it quit or crashed mid-turn, or
        // with a card up) are over, and saying otherwise would leave them "Working" for good.
        // Unless another Trek has the data folder: those turns may well be its own, running.
        let closed = if alone {
            store.close_interrupted_turns()
        } else {
            Ok(vec![])
        };
        let closed = match closed {
            Ok(closed) => {
                if !closed.is_empty() {
                    tracing::info!(
                        "turns an earlier run left open, now closed: {}",
                        closed.len()
                    );
                }
                closed
            }
            Err(e) => {
                tracing::warn!("close interrupted turns: {e}");
                vec![]
            }
        };
        let cut_short = closed
            .iter()
            .filter_map(|id| Some((id.clone(), store.thread(id).ok()??.updated_at)))
            .collect();
        // A first run, or a new onboarding since this one was set up.
        let route = if settings.onboarding.due() {
            Route::Onboarding
        } else {
            Route::Draft { project: None }
        };
        let applied_defaults = default_prefs_key(&settings);
        let draft_prefs = Prefs {
            agent: AgentId::from_key(&settings.general.default_agent),
            model: settings.general.default_model.clone(),
            effort: settings.general.default_effort,
            hand_holding: settings.general.hand_holding,
            plan: false,
            fast: false,
            worktree: false,
            account: settings.general.default_account.clone(),
        };
        let store_for_loads = store.clone();
        let mut this = Self {
            typed_reply: false,
            own_words: None,
            from_phone: false,
            muse_asks: false,
            quiet_prompt: None,
            store,
            settings,
            threads: vec![],
            projects: vec![],
            fetching_projects: HashSet::new(),
            agents: vec![],
            codex_models: vec![],
            direct_models: trek_agents::load_all_cached_direct_models(),
            direct_inflight: HashSet::new(),
            setup_ended: HashMap::new(),
            logins_opened: HashMap::new(),
            installs_awaited: Vec::new(),
            login_watch: HashMap::new(),
            login_recheck: sign_in::RECHECK,
            signed_in: HashMap::new(),
            detect_again: false,
            key_checks: HashMap::new(),
            custom_status: HashMap::new(),
            custom_checks: HashMap::new(),
            anthropic_wants_workspace: false,
            mcp_checks: HashMap::new(),
            mcp_sign_ins: HashMap::new(),
            mcp_sign_in_work: HashMap::new(),
            mcp_phone: HashMap::new(),
            phone_ports_taken: vec![],
            mcp_saving: vec![],
            keychain: secret_queue::SecretQueue::new(cx),
            activity: Default::default(),
            mcp_asks: HashMap::new(),
            mcp_naming: false,
            mcp_named_at: None,
            #[cfg(feature = "shots")]
            demo_google_at: None,
            detecting: false,
            looked: false,
            keyed_providers: vec![],
            importing: false,
            import_summary: None,
            worktree_apps: worktree_apps::WorktreeApps::load(&store_for_loads),
            pr_checks: pr_checks::PrChecks::load(&store_for_loads),
            pulls: pulls::PullList::load(&store_for_loads),
            live: HashMap::new(),
            route,
            onboarding_restart: None,
            ide_chat: IdeChat::new(draft_prefs.clone()),
            side_chat: IdeChat::new(draft_prefs.clone()),
            design: DesignChat::default(),
            split: None,
            split_room: std::cell::Cell::new(f32::INFINITY),
            hub_room: std::cell::Cell::new(true),
            ide_chats_saved: None,
            draft_prefs,
            draft_picks: HashMap::new(),
            study: Default::default(),
            bots: Default::default(),
            seal,
            ground: Default::default(),
            desk: Default::default(),
            updater: Default::default(),
            agent_updates: Default::default(),
            sidebar_collapsed: false,
            board_sidebar: false,
            sidebar_dragging: false,
            tabs: if cfg!(any(test, feature = "test-support")) {
                vec![]
            } else {
                tabs::load_tabs()
            },
            remote: None,
            power: None,
            asleep: false,
            staying: None,
            stay_refused: None,
            machines: Default::default(),
            remote_starting: false,
            saved_devices: Default::default(),
            unpaired_while_starting: Vec::new(),
            wiped: None,
            remote_error: None,
            phone_update: Default::default(),
            remote_retry: None,
            settled_open: false,
            search: String::new(),
            search_results: SearchResults::default(),
            _search_task: None,
            search_epoch: 0,
            reveal: None,
            retitled: HashMap::new(),
            indexing: false,
            index_again: false,
            project_filter: None,
            turns_finished: 0,
            notes_epoch: 0,
            git_info: HashMap::new(),
            git_fetched: HashMap::new(),
            git_reads: HashMap::new(),
            git_inflight: 0,
            switching: HashSet::new(),
            files_epoch: 0,
            usage_fetch: None,
            usage_inflight: HashSet::new(),
            usage_fetched: HashMap::new(),
            commands_read: HashSet::new(),
            usage_unread: HashSet::new(),
            usage_cached: usage::load_snapshots(),
            usage_today: HashMap::new(),
            usage_today_reading: false,
            usage_today_again: false,
            basecamp_cache: Default::default(),
            agent_status: HashMap::new(),
            accounts: accounts::AccountState::load(),
            agent_commands: HashMap::new(),
            status_fetched_at: 0,
            threads_gen: 0,
            archived: vec![],
            devin_status_at: 0,
            devin_loading: false,
            grok_status_at: 0,
            grok_loading: false,
            acp_info: HashMap::new(),
            authenticating_agents: HashSet::new(),
            acp_sign_ins: HashMap::new(),
            added_agents: AddedAgents::default(),
            node_setup: None,
            permission_ask: None,
            project_setups: HashMap::new(),
            setup_answering: None,
            setup_looks: HashMap::new(),
            setup_turns: HashMap::new(),
            permission_prompted: HashSet::new(),
            permission_poll: None,
            connect: None,
            connect_others: false,
            free_models: FreeList::default(),
            free_unfinished: false,
            free_was_off: false,
            connect_scroll: Default::default(),
            connect_task: None,
            onboarding_return: None,
            settings_section: None,
            pick_default_agent: false,
            #[cfg(feature = "shots")]
            no_agent_demo: false,
            media_setup: None,
            media_revision: 0,
            usage_loading: false,
            reset_credits_in_flight: HashSet::new(),
            settings_project: None,
            warm: None,
            checking_merges: false,
            tidied_at: 0,
            last_prompt: None,
            jumped_to: None,
            cut_short,
            overlay_open: false,
            update_card_open: false,
            leaving: false,
            main_window: None,
            board_work: Default::default(),
            board_worked: Default::default(),
            mode: Mode::Agents,
            ide_root: None,
            diagnostics: HashMap::new(),
            reviews: HashMap::new(),
            review_notes: HashMap::new(),
            unread_notes: HashSet::new(),
            review_notes_epoch: 0,
            agent_edits: 0,
            reveal_hunk: None,
            lsp_servers: Default::default(),
            ide_prev_route: None,
            thread_windows: HashMap::new(),
            came_back: Default::default(),
            background_use: {
                let ws = cx.entity().downgrade();
                cx.new(|_| crate::background_use::BackgroundUse::new(ws))
            },
            pending_compose: None,
            mock_agent: trek_agents::mock::enabled(),
            predicting: Default::default(),
            #[cfg(any(test, feature = "test-support"))]
            at_turn_end: None,
            basecamp_back: None,
            settings_back: None,
            editor_back: None,
            applied_defaults,
            #[cfg(windows)]
            update_task: None,
            tasks: vec![],
            restart_countdown: None,
            restart_wanted: false,
            save_warned: None,
            quitting: false,
            interrupted: HashMap::new(),
            left_cut_off: HashSet::new(),
            unsent: Default::default(),
            editors: vec![],
            moving: relocate::Moving::default(),
            mover: relocate::Mover::default(),
            old_copy: None,
            #[cfg(any(test, feature = "test-support", feature = "shots"))]
            blocked: None,
            #[cfg(any(test, feature = "test-support"))]
            checks_asked: vec![],
            store_error: None,
            clock: Clock::default(),
            limit_timer: None,
            resumes_from: 0,
            limit_checks: HashSet::new(),
            limits_read_at: HashMap::new(),
            windows_said_at: HashMap::new(),
            usage_missed: HashMap::new(),
            usage_asked_at: 0,
            network_watch: None,
            network_down: HashSet::new(),
            usage_probe: None,
            online_probe: None,
            reset_consumer: None,
            ipc: None,
            _ipc_calls: None,
            server_then: None,
            server_calls: HashMap::new(),
            server_stops: HashMap::new(),
            delegations: HashMap::new(),
            carries: Default::default(),
            schedules: Default::default(),
            wakes: HashMap::new(),
            parked: HashMap::new(),
            gathering: HashMap::new(),
            teams: Default::default(),
            places: Default::default(),
            thread_waiters: HashMap::new(),
            awaited: HashMap::new(),
            awaited_by: HashMap::new(),
            warm_ipc: None,
            spare_chat: SpareChat::None,
            draft_became: None,
            draft_machine_unfiled: None,
            ready_said: None,
            verify_runs: HashMap::new(),
            changes_cache: Default::default(),
            end_children_on_quit: (!cfg!(any(test, feature = "test-support")))
                .then_some(trek_core::procs::end_all as fn(std::time::Duration)),
        };
        this.rules_in_force();
        if sealed {
            // Every thread asks until the list is known (`seal_landed`).
            let _ = this.store.keep_levels(Default::default(), |_| {});
        }
        this.reload(cx);
        // What came with threads other computers' agents started here (their rules and depth),
        // before any of them, or a thread they started, can take a turn.
        this.load_machine_starts();
        // And which threads another computer has.
        this.load_carried(alone, cx);
        // And which bots' schedules.
        this.load_schedules();
        // The machines paired before connect again.
        this.start_machines(cx);
        // Agents the user added are known before any thread of theirs is shown or resumed.
        if !this.settings.added_agents.is_empty() {
            this.sync_added_agents(cx);
        }
        this.restore_reviews(cx);
        this.restore_review_notes();
        this.start_ipc(cx);
        this.forget_logins_that_worked(cx);
        this.forget_setup_not_needed(cx);
        // Sub-agents' reports that hadn't reached their parents: they're delivered now. Not while
        // another Trek has the data folder: they may well be on their way there.
        if alone {
            this.restore_awaited();
            this.restore_teams(cx);
            this.restore_wakes(&closed, cx);
            this.load_interrupted(cx);
        }
        this.load_unsent(alone);
        if alone {
            this.sort_old_drafts(cx);
        }
        this.refresh_all_verification(cx);
        // Trek opens on a new thread in no project: which folder it works in is picked, not
        // guessed from whichever project happens to be first.
        cx.on_app_quit(|this, cx| {
            // What's typed is saved below, and by each composer as it goes: without the secrets'
            // values, which go with their files now.
            this.keep_secrets_for_quit();
            trek_core::session_secrets::forget_all();
            // A turn the user asked to stop doesn't count as cut off by the quit.
            this.settle_turns_for_quit();
            // What streamed since the last save is kept (a turn paused on a card, say); the next
            // launch closes the turns left open.
            this.persist_all();
            // What's typed and what's queued behind a turn comes back with the thread.
            this.save_unsent();
            trek_core::staff::writer::flush_within(std::time::Duration::from_secs(3));
            // Today's counts, started on their way first thing (`privacy::quitting`).
            crate::privacy::quit_wait();
            // Every way out ends what Trek started (the menu's Quit, the Dock, a logout): agents
            // and language servers sit in process groups of their own, which no hang-up reaches.
            this.shutdown_sessions();
            if let Some(end) = this.end_children_on_quit {
                end(std::time::Duration::from_millis(150));
            }
            this.install_on_quit();
            this.seal_flush();
            // The socket goes with the process.
            this.ipc = None;
            // A server just removed takes its tokens with it, and the logs have their last lines
            // (GPUI waits a moment for this).
            this.secrets_saved(cx)
        })
        .detach();
        this.resume_overdue(cx);
        this.refresh_usage_today(cx);
        // The agents read last time are read again now, without waiting for them to be found
        // (a few seconds): the card shows what they said then until they answer.
        this.refresh_usage(cx);
        this.read_ahead(cx);
        if this.route == (Route::Draft { project: None }) {
            this.restore_split(cx);
        }
        this
    }

    /// Every secret and every line of a log asked for so far is in its place.
    pub(crate) fn secrets_saved(&self, cx: &Context<Self>) -> Task<()> {
        let saved = self.keychain.settled();
        cx.background_spawn(async move {
            saved.await;
            trek_core::keychain::later::settle();
        })
    }

    /// Bring what the window needs at hand of the Keychain into memory, off its thread: the key
    /// the user's grants and Link's limits are sealed with, and whether Trek is signed in to Link.
    /// Only what's in use is asked for.
    fn read_ahead(&mut self, cx: &mut Context<Self>) {
        // What an older build kept apart moves into Trek's own store now, rather than in the way
        // of the first secret something asks for.
        cx.background_spawn(async { trek_core::keychain::move_in() })
            .detach();
        let granted = !self.settings.secrets.grants.is_empty();
        let (link, limits) = (
            self.settings.payments.link,
            self.settings.payments.link_limits.clone(),
        );
        if !granted && !link && limits.is_none() {
            return;
        }
        let read = cx.background_spawn(async move {
            if granted {
                trek_core::secrets::grants::key();
            }
            if link {
                trek_core::payments::link::session();
            }
            trek_core::payments::limits::verified(limits.as_ref());
        });
        cx.spawn(async move |this, cx| {
            read.await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    // ---------- data ----------

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.threads = self.store.threads().unwrap_or_default();
        self.threads_gen += 1;
        self.refresh_archived();
        self.projects = self.store.projects().unwrap_or_default();
        self.fetch_projects_in_the_cloud(cx);
        cx.notify();
    }

    /// Something saved couldn't be read, and is missing from what's shown: say so, once.
    pub(crate) fn tell_unread(&mut self, cx: &mut Context<Self>) {
        let files = trek_core::unread_file::tell();
        for message in self.store.tell_unread().into_iter().chain(files) {
            // Spawned: at launch the window hasn't subscribed yet.
            cx.spawn(async move |this, cx| {
                let toast = WorkspaceEvent::Toast {
                    message,
                    undo: None,
                };
                let _ = this.update(cx, |_, cx| cx.emit(toast));
            })
            .detach();
        }
    }

    /// Read what the list couldn't say of projects whose files are only in the cloud, each on a
    /// background thread for as long as its download takes, and put it in the list.
    fn fetch_projects_in_the_cloud(&mut self, cx: &mut Context<Self>) {
        let away: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|p| p.in_the_cloud && !self.fetching_projects.contains(&p.path))
            .map(|p| p.path.clone())
            .collect();
        for path in away {
            self.fetching_projects.insert(path.clone());
            let read = cx.background_executor().spawn({
                let path = path.clone();
                async move { trek_core::repo_facts::fetch(&path) }
            });
            let task = cx.spawn(async move |this, cx| {
                let facts = read.await;
                let _ = this.update(cx, |this, cx| {
                    this.fetching_projects.remove(&path);
                    for p in this.projects.iter_mut().filter(|p| p.path == path) {
                        p.remote = facts.remote.clone();
                        p.is_repo = facts.is_repo;
                        p.in_the_cloud = false;
                    }
                    cx.notify();
                });
            });
            self.keep(task);
        }
    }

    /// Read the Archived list again.
    fn refresh_archived(&mut self) {
        self.archived = self
            .store
            .archived_threads(ARCHIVED_SHOWN)
            .unwrap_or_default();
    }

    /// Show a session the import left out after all; later imports leave it in the sidebar.
    pub fn show_left_out(
        &mut self,
        session: &trek_core::import::ImportedThread,
        cx: &mut Context<Self>,
    ) {
        self.store
            .set_import_level(self.settings.general.hand_holding);
        match self.store.keep_imported(session) {
            Ok(t) => {
                if let Some(summary) = self.import_summary.as_mut() {
                    summary.left_out.retain(|s| {
                        !(s.source == session.source && s.native_id == session.native_id)
                    });
                }
                cx.emit(WorkspaceEvent::Toast {
                    message: t!("import-in-sidebar", title = t.title),
                    undo: None,
                });
            }
            Err(e) => cx.emit(WorkspaceEvent::Failure {
                message: t!("import-not-shown", error = e.to_string()),
            }),
        }
        self.reload(cx);
        // Its messages become searchable like the rest of the import's.
        self.index_for_search(cx);
    }

    /// The thread whose transcript has an answer holding the `trek-html` page `html` (the latest
    /// one when several do), and whether that thread is archived: where a card's `trek.send` goes.
    pub fn card_thread(&self, html: &str) -> Option<(String, bool)> {
        let (id, _) = self.card_at(html)?;
        let archived = self.thread(id).is_some_and(|t| t.archived_at.is_some());
        Some((id.clone(), archived))
    }

    /// The thread and item of the latest answer holding the card written as `html`.
    fn card_at(&self, html: &str) -> Option<(&String, usize)> {
        let mut best: Option<(&String, usize)> = None;
        for (id, live) in &self.live {
            let at = live
                .items
                .iter()
                .rposition(|i| matches!(i, Item::Assistant { text } if text.contains(html)));
            if let Some(at) = at {
                let newer = best.is_none_or(|(_, b)| at > b);
                if newer {
                    best = Some((id, at));
                }
            }
        }
        best
    }

    /// What the user sent after the answer holding the card written as `html`, up to the next
    /// answer with a card of its own, oldest first: what the card's page is handed
    /// (`trek.replies`), so a question card drawn again shows the answer it already got.
    pub fn card_replies(&self, html: &str) -> Vec<String> {
        let Some((id, at)) = self.card_at(html) else {
            return Vec::new();
        };
        let fence = format!("```{}", trek_core::artifact::FENCE);
        let mut out = Vec::new();
        for item in self.live[id].items.iter().skip(at + 1) {
            match item {
                Item::User { text, .. } => out.push(text.clone()),
                Item::Assistant { text } if text.contains(&fence) => break,
                _ => {}
            }
            if out.len() == trek_core::artifact::MAX_REPLIES {
                break;
            }
        }
        out
    }

    pub fn thread(&self, id: &str) -> Option<&Thread> {
        // A thread on another machine, as its row there reads (`machines`).
        if crate::machines::is_remote(id) {
            return self.machines.thread(id);
        }
        self.places.thread(&self.threads, id)
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn current_thread(&self) -> Option<&Thread> {
        match &self.route {
            Route::Thread(id) => self.thread(id),
            _ => None,
        }
    }

    /// The thread `scope` shows, if it shows one (the main window may be on a draft or settings,
    /// the AI side bar on a new chat).
    pub fn thread_id_in<'a>(&'a self, scope: &'a Scope) -> Option<&'a str> {
        match scope {
            Scope::Ide => self.ide_chat.active_thread(),
            Scope::Side => self.side_chat.active_thread(),
            // A split holds its threads, whichever has the route (the focus).
            Scope::Beside => self.split.as_ref().map(|s| s.right.as_str()),
            Scope::Design => self.design.thread.as_deref(),
            Scope::Main if self.split_live().is_some() => {
                self.split.as_ref().map(|s| s.left.as_str())
            }
            _ => scope_thread(scope, &self.route),
        }
    }

    pub fn thread_in(&self, scope: &Scope) -> Option<&Thread> {
        self.thread_id_in(scope).and_then(|id| self.thread(id))
    }

    /// `scope` is composing a new thread (the main window, or the AI side bar's new chat).
    pub fn is_draft_in(&self, scope: &Scope) -> bool {
        match scope {
            Scope::Ide => self.ide_chat.is_draft(),
            Scope::Side => self.side_chat.is_draft(),
            _ => scope_is_draft(scope, &self.route),
        }
    }

    /// The folder a new thread from `scope` would start in: the main window's draft project, or
    /// the IDE folder for the AI side bar's new chat. `None` for a scope on a thread.
    pub fn draft_project_in(&self, scope: &Scope) -> Option<PathBuf> {
        match (scope, &self.route) {
            (Scope::Ide, _) if self.ide_chat.is_draft() => self.ide_root.clone(),
            (Scope::Side, _) if self.side_chat.is_draft() => self.side_chat_folder(),
            (Scope::Main, Route::Draft { project }) => project.clone(),
            _ => None,
        }
    }

    /// Working directory for `scope`: its thread's folder, or the main window's draft project
    /// (on Study, the study folder: `@` offers its sources and maps).
    pub fn cwd_in(&self, scope: &Scope) -> Option<PathBuf> {
        match scope {
            Scope::Main if self.split_live().is_some() => {
                self.thread_in(scope).and_then(|t| t.cwd.clone())
            }
            Scope::Main => self
                .current_cwd()
                .or_else(|| self.is_study_in(scope).then(trek_core::study::dir)),
            Scope::Thread(id) => self.thread(id).and_then(|t| t.cwd.clone()),
            Scope::Beside => self.thread_in(scope).and_then(|t| t.cwd.clone()),
            // What's asked on a board is done in folders of its own, one for each.
            Scope::Design => None,
            Scope::Ide => match self.ide_chat.active_thread() {
                Some(id) => self.thread(id).and_then(|t| t.cwd.clone()),
                None => self.ide_root.clone(),
            },
            Scope::Side => match self.side_chat.active_thread() {
                Some(id) => self.thread(id).and_then(|t| t.cwd.clone()),
                None => self.current_cwd(),
            },
        }
    }

    pub fn git_in(&self, scope: &Scope) -> Option<&GitInfo> {
        self.cwd_in(scope).and_then(|c| self.git_info.get(&c))
    }

    /// Where `id` is on screen: its own window, else the main window when it shows the thread.
    /// Its own window wins, so queued follow-ups go back to that window's composer.
    pub fn shown_in(&self, id: &str) -> Option<Scope> {
        // The side chat's active tab, while the main window shows the harness.
        if self.mode == Mode::Agents
            && self.side_chat.active_thread() == Some(id)
            && !self.thread_windows.contains_key(id)
            && self.main_window.is_some()
        {
            return Some(Scope::Side);
        }
        let main = match self.mode {
            Mode::Agents => self.scope_showing(id),
            Mode::Editor => Scope::Ide,
        };
        shown_in(
            id,
            self.in_main(id).then_some(main),
            self.thread_windows.contains_key(id),
            self.main_window.is_some(),
        )
    }

    /// The main window shows `id`: the harness on it, or the editor's AI side bar.
    fn in_main(&self, id: &str) -> bool {
        match self.mode {
            Mode::Agents => {
                matches!(&self.route, Route::Thread(t) if t == id) || self.split_shows(id)
            }
            Mode::Editor => self.ide_chat.active_thread() == Some(id),
        }
    }

    /// The thread is on screen somewhere: in the main window or a window of its own.
    pub fn on_screen(&self, id: &str) -> bool {
        self.shown_in(id).is_some()
    }

    /// Whether the user is looking at `thread`: it's in the frontmost Trek window, or (when no
    /// Trek window is frontmost) in any of them.
    pub fn viewing(&self, thread: &str, active: Option<AnyWindowHandle>) -> bool {
        let in_main =
            self.main_window.is_some() && (self.in_main(thread) || self.bot_chat_shows(thread));
        viewing(
            in_main,
            self.thread_windows.get(thread).copied(),
            self.main_window,
            active,
        )
    }

    /// A window now shows `id` on its own.
    pub fn thread_window_opened(
        &mut self,
        id: &str,
        handle: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        self.thread_windows.insert(id.to_string(), handle);
        self.mutate_thread(id, cx, |t| t.last_seen_at = now_ms().max(t.updated_at));
        self.load_for_view(id, cx);
        if let Some(cwd) = self.thread(id).and_then(|t| t.cwd.clone()) {
            self.refresh_git_at(cwd, cx);
        }
        if let Some(t) = self.thread(id).filter(|t| t.agent == AgentId::ClaudeCode) {
            let cwd = t.cwd.clone().unwrap_or_else(trek_core::paths::home);
            self.fetch_claude_commands(cwd, cx);
        }
        self.hand_back_queued(id, cx);
        cx.notify();
    }

    /// Learn Claude Code's commands and skills in `cwd` (a thread window's folder; the status
    /// check covers the main window's), unless they're known. Sends no prompt, and doesn't ask
    /// for the plan's usage.
    fn fetch_claude_commands(&mut self, cwd: PathBuf, cx: &mut Context<Self>) {
        let key = (AgentId::ClaudeCode.key(), cwd);
        let ready = self
            .agents
            .iter()
            .any(|a| a.agent == AgentId::ClaudeCode && a.availability == Availability::Ready);
        if !ready
            || !trek_core::paths::real_agents()
            || self.settings.disabled_agents.contains(&key.0)
            || self.agent_commands.contains_key(&key)
        {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        let dir = key.1.clone();
        let turn = self.setup_turn(&dir);
        trek_core::runtime().spawn(async move {
            let _ = tx.send(trek_agents::claude_commands(&dir).await).await;
        });
        let task = cx.spawn(async move |this, cx| {
            let Ok(Ok(st)) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.setup_turn(&key.1) != turn {
                    return this.fetch_claude_commands(key.1, cx);
                }
                this.agent_commands.insert(key, st.commands);
                cx.notify();
            });
        });
        self.keep(task);
    }

    pub fn thread_window_closed(
        &mut self,
        id: &str,
        handle: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        if forget_window(&mut self.thread_windows, id, handle) {
            self.window_left_unsent(id);
            cx.notify();
        }
    }

    /// The main window closed (thread windows may still be open; it reopens on demand). What it
    /// left here goes with it: a reopened window must neither scroll back to an old search hit
    /// nor keep the browser hidden for a palette or menu that closed with it.
    pub fn main_window_closed(&mut self, handle: AnyWindowHandle, cx: &mut Context<Self>) {
        if self.main_window == Some(handle) {
            self.main_window = None;
            self.reveal = None;
            self.overlay_open = false;
            self.update_card_open = false;
            cx.notify();
        }
    }

    /// Navigate the main window from a thread window, and bring it forward (reopening it if it
    /// was closed).
    pub fn show_in_main(&mut self, route: Route, cx: &mut Context<Self>) {
        // The editor doesn't draw the harness's threads and drafts: the main window goes back to
        // the harness to show one (and its composer, which a fork's message goes to).
        if self.ide() && matches!(route, Route::Thread(_) | Route::Draft { .. }) {
            self.mode = Mode::Agents;
        }
        self.navigate(route, cx);
        cx.emit(WorkspaceEvent::ActivateMain);
    }

    /// Open Settings at `place`: a page, or a part of one.
    pub fn open_settings(&mut self, place: impl Into<SettingsPlace>, cx: &mut Context<Self>) {
        let place = place.into();
        self.navigate(Route::Settings(place.page), cx);
        self.settings_section = place.section;
        cx.notify();
    }

    /// Keep `task` running for as long as the workspace lives; finished ones are let go here, so
    /// the list doesn't grow with every navigation and turn.
    pub(crate) fn keep(&mut self, task: Task<()>) {
        self.tasks.retain(|t| !t.is_ready());
        self.tasks.push(task);
    }

    /// The transcript column's widest at the current text size (`md::column`): the transcript,
    /// its cards, the working bar and the composer line up on it.
    pub fn column(&self) -> gpui_kit::Pixels {
        crate::md::column(gpui_kit::px(
            self.settings.appearance.transcript_font_size(),
        ))
    }

    /// Motion is allowed: neither Trek's Reduce motion setting nor the system asks for less, and
    /// the motion scale isn't 0 (a "Still" Trek theme). The app's one motion policy
    /// (`motion::enabled` asks it).
    pub fn motion(&self, cx: &App) -> bool {
        !self.settings.appearance.reduce_motion
            && !crate::motion::stills(self.settings.appearance.motion_scale)
            && !crate::motion::reduced(cx)
    }

    /// The sidebar's width in a window `window_width` wide: what the user left it at, held within
    /// its range and what the window leaves it.
    pub fn sidebar_width(&self, window_width: f32) -> f32 {
        trek_core::settings::fit_sidebar_width(
            self.settings.layout.sidebar_width,
            crate::root::sidebar_room(window_width),
        )
    }

    /// Whether the sidebar is folded where the window is now: a board of designs keeps its own
    /// (`board_sidebar`).
    pub fn sidebar_folded(&self) -> bool {
        match self.route {
            Route::Designs => !self.board_sidebar,
            _ => self.sidebar_collapsed,
        }
    }

    /// Fold the sidebar, or bring it out, where the window is now.
    pub fn put_sidebar(&mut self, folded: bool) {
        match self.route {
            Route::Designs => self.board_sidebar = !folded,
            _ => self.sidebar_collapsed = folded,
        }
    }

    /// Whether the sidebar's opening or folding is animated: not while the pointer is bringing it
    /// out (it keeps up with the pointer), and not with motion off.
    pub fn sidebar_animates(&self, folded: bool, cx: &App) -> bool {
        self.motion(cx) && (folded || !self.sidebar_dragging)
    }

    /// How far `id`'s new title has animated in (0 to 1), and the title it replaces, while it does.
    pub fn title_reveal(&self, id: &str) -> Option<(f32, &str)> {
        let (old, at) = self.retitled.get(id)?;
        let t = at.elapsed().as_secs_f32() / title_reveal_time().as_secs_f32();
        (t < 1.).then_some((t, old.as_str()))
    }

    fn mutate_thread(&mut self, id: &str, cx: &mut Context<Self>, f: impl FnOnce(&mut Thread)) {
        let motion = self.motion(cx);
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == id) {
            self.threads_gen += 1;
            let before = t.title.clone();
            f(t);
            if t.title != before && motion {
                self.retitled
                    .retain(|_, (_, at)| at.elapsed() < title_reveal_time());
                self.retitled
                    .insert(id.to_string(), (before, Instant::now()));
            }
            if let Err(e) = self.store.save_thread(t) {
                tracing::warn!("save thread: {e}");
                self.save_failed(&e, cx);
            }
            cx.notify();
        }
    }

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        self.seal_the_settings();
        if let Err(e) = self.settings.save() {
            tracing::warn!("save settings: {e}");
            self.save_failed(&e, cx);
        }
        #[cfg(windows)]
        self.sync_update_task(cx);
        self.rules_in_force();
        if default_prefs_key(&self.settings) != self.applied_defaults {
            self.apply_default_prefs(cx);
        }
        // Another channel: what the old one found, downloaded or staged goes unless the new one
        // offers it too (a stable release is on every channel). A nightly staged before the user
        // left Nightly must not install on quit. The new channel is asked at once.
        let channel = self.settings.updates.channel;
        if self.updater.channel_changed(channel) {
            let dropped = self.updater.switch_channel(channel);
            self.discard_staged(dropped, cx);
            self.check_for_updates(true, cx);
        }
        self.sync_remote(cx);
        self.events_settings_changed();
        cx.notify();
    }

    /// Windows: the scheduled task that updates Trek while it's closed, as Settings › Updates has
    /// it (`update::closed::task`): set up for the trek-mcp beside Trek, or taken away. Only when
    /// that changed; never in the tests.
    #[cfg(windows)]
    fn sync_update_task(&mut self, cx: &mut Context<Self>) {
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        let want = self.settings.updates.while_closed;
        if self.update_task == Some(want) {
            return;
        }
        self.update_task = Some(want);
        let mcp = trek_mcp_binary();
        let task = cx.background_executor().spawn(async move {
            use trek_core::update::closed::task;
            let name = update_task_name();
            if want {
                let mcp = mcp.ok_or_else(|| said!("update-error-no-mcp"))?;
                task::register(name, &mcp)
            } else {
                task::unregister(name)
            }
        });
        cx.spawn(async move |this, cx| {
            if let Err(e) = task.await {
                tracing::warn!("update while closed: {e:#}");
                let _ = this.update(cx, |ws, cx| {
                    ws.update_task = None;
                    cx.emit(WorkspaceEvent::Failure {
                        message: if want {
                            t!(
                                "update-closed-not-set-up",
                                error = Said::of(e.as_ref()).shown()
                            )
                        } else {
                            t!(
                                "update-closed-not-stopped",
                                error = Said::of(e.as_ref()).shown()
                            )
                        },
                    })
                });
            }
        })
        .detach();
    }

    /// Copy the default agent, account, model, effort and hand-holding from settings into the draft
    /// composer, so the next new thread starts with them. Only fields that changed in settings
    /// since the last apply are copied; the draft's other picks (plan, fast) are kept, and so is
    /// what was picked for the unsent thread on screen: the change may be a pick in another window.
    /// `save_settings` calls this on its own when the defaults change.
    pub fn apply_default_prefs(&mut self, cx: &mut Context<Self>) {
        let defaults = default_prefs_key(&self.settings);
        let (old_agent, old_model, old_effort, old_hand, old_account) =
            std::mem::replace(&mut self.applied_defaults, defaults.clone());
        let (agent, model, effort, hand, account) = defaults;
        let agent_id = AgentId::from_key(&agent);
        let picks = match &self.route {
            Route::Draft { project: Some(p) } => self.draft_picks.get(p).cloned(),
            _ => None,
        }
        .unwrap_or_default();
        let none = DraftPicks::default();
        // The editor's new chats start from the same defaults as the harness's drafts.
        for (p, picks) in [
            (&mut self.draft_prefs, &picks),
            (&mut self.ide_chat.draft_prefs, &none),
            (&mut self.side_chat.draft_prefs, &none),
        ] {
            let agent_picked = picks.agent.is_some();
            if agent != old_agent && p.agent != agent_id && !agent_picked {
                p.agent = agent_id.clone();
                p.model = model.clone();
                p.account = account.clone();
            }
            // A model and an account are their agent's: a draft on another keeps its own.
            if model != old_model && p.agent == agent_id && !agent_picked {
                p.model = model.clone();
            }
            if account != old_account && p.agent == agent_id && !agent_picked {
                p.account = account.clone();
            }
            if effort != old_effort && picks.effort.is_none() {
                p.effort = effort;
            }
            if hand != old_hand && picks.hand_holding.is_none() {
                p.hand_holding = hand;
            }
        }
        cx.notify();
    }

    /// Open Trek's data folder (settings, database, backgrounds) in Finder.
    #[allow(dead_code)] // for the settings / composer UI
    pub fn reveal_data_folder(&self, cx: &App) {
        cx.open_with_system(&trek_core::paths::data_dir());
    }

    /// Plain-text report for "Copy diagnostics": versions, detected agents, where settings live.
    #[allow(dead_code)] // for the settings / composer UI
    pub fn diagnostics(&self) -> String {
        #[cfg(windows)]
        let os = format!(
            "{} · {}",
            crate::system::windows_version(),
            std::env::consts::ARCH
        );
        #[cfg(not(windows))]
        let os = {
            let sw = |flag: &str| {
                std::process::Command::new("/usr/bin/sw_vers")
                    .arg(flag)
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_else(|| "unknown".into())
            };
            format!(
                "macOS {} ({}) · {}",
                sw("-productVersion"),
                sw("-buildVersion"),
                std::env::consts::ARCH
            )
        };
        let mut out = vec![
            format!("Trek {}", env!("CARGO_PKG_VERSION")),
            os,
            format!("Settings: {}", trek_core::paths::settings_file().display()),
            format!("Data: {}", trek_core::paths::data_dir().display()),
            String::new(),
            "Agents:".into(),
        ];
        if self.agents.is_empty() {
            out.push(if self.detecting {
                "  (detecting…)".into()
            } else {
                "  (none detected)".into()
            });
        }
        for a in &self.agents {
            let state = match a.availability {
                Availability::Ready => "ready",
                Availability::NotInstalled => "not installed",
                Availability::NeedsLogin => "needs login",
                Availability::Offline => "offline",
            };
            let disabled = if self.settings.disabled_agents.contains(&a.agent.key()) {
                ", disabled"
            } else {
                ""
            };
            let version = a
                .version
                .as_deref()
                .map(|v| format!(" {v}"))
                .unwrap_or_default();
            let path = a
                .path
                .as_ref()
                .map(|p| format!(" · {}", p.display()))
                .unwrap_or_default();
            out.push(format!("  {}{version}: {state}{disabled}{path}", a.name));
        }
        out.join("\n")
    }

    /// Threads grouped into sidebar sections, filtered by search and project.
    pub fn sections(&self) -> Vec<(Section, Vec<&Thread>)> {
        let now = now_ms();
        let waiting = self.waiting_threads();
        let q = self.search.trim().to_lowercase();
        let mut map: HashMap<Section, Vec<&Thread>> = HashMap::new();
        for t in &self.threads {
            if !q.is_empty() && !self.search_results.matches(&q, t) {
                continue;
            }
            if let Some(p) = &self.project_filter {
                // `NO_PROJECT` keeps the threads that belong to none.
                if t.project_id.as_ref() != Some(p) && !(p == NO_PROJECT && t.project_id.is_none())
                {
                    continue;
                }
            }
            // A search finds sub-agents too, though the inbox lists them only in their parent.
            let section = if q.is_empty() {
                t.section(now)
            } else {
                t.own_section(now)
            };
            // Waiting on its sub-agents, a thread is still at work.
            let section = match section {
                Some(Section::Inbox) if waiting.contains(&t.id) => Some(Section::Working),
                s => s,
            };
            if let Some(s) = section {
                map.entry(s).or_default().push(t);
            }
        }
        let mut out: Vec<(Section, Vec<&Thread>)> = map.into_iter().collect();
        out.sort_by_key(|(s, _)| *s);
        for (s, list) in &mut out {
            match s {
                Section::Inbox => list.sort_by_key(|t| t.inbox_rank()),
                Section::Pinned => list.sort_by_key(|t| t.pinned_at),
                _ => list.sort_by_key(|t| -t.updated_at),
            }
        }
        out
    }

    /// Threads waiting on the user (approval or failure), as the inbox shows them: a settled
    /// thread that asks again is back in the inbox, so it counts too. Archived ones don't, nor do
    /// side chats and editor chats: the inbox doesn't list them, so nothing there could settle
    /// them. Sub-agents
    /// aren't listed either: one waiting on an approval counts as its parent's card, which says
    /// so (a failed one reports to its parent instead). What waits on another machine counts:
    /// it's listed with the rest.
    pub fn needs_you_count(&self) -> usize {
        let sub_agents = self.waiting_on_sub_agents();
        self.threads
            .iter()
            .filter(|t| {
                t.parent_id.is_none()
                    && t.archived_at.is_none()
                    && t.side_of.is_none()
                    && !t.editor_chat
                    && (t.needs_you()
                        || (!t.for_board
                            && (sub_agents.contains(&t.id) || self.cut_off_waiting(t))))
            })
            .count()
            + self.machines_needing_you().len()
    }

    /// Follow-ups waiting for the running turn of `id` to finish (`FollowUp::Queue`).
    pub fn queued(&self, id: &str) -> usize {
        self.live.get(id).map_or(0, |l| l.queued.len())
    }

    /// An agent is at work in this process: a live turn, or sub-agents of an agent's own working
    /// in the background (Trek's run turns of their own). Threads left marked Working by an
    /// earlier run that quit mid-turn don't count, nor do shells and monitors left running: a dev
    /// server can run all day, and whatever it reports wakes its agent into a turn. (Those that
    /// keep the computer awake: [`Self::awake_for_commands`].)
    pub fn any_turn_running(&self) -> bool {
        self.threads.iter().any(|t| {
            t.run_state == RunState::Working
                && self
                    .live
                    .get(&t.id)
                    .is_some_and(|l| l.turn_started.is_some())
        }) || self
            .live
            .values()
            .any(|l| l.commands.is_some() && l.background_agents().next().is_some())
    }

    /// Until when commands that agents left running here keep the computer awake: `None` with none
    /// that does. One that ends by itself does (a build, a test run), for [`AWAKE_FOR_A_JOB`] at
    /// most; one that runs for good never does (a dev server, a file watcher); one that can't be
    /// told does for [`AWAKE_FOR_A_GUESS`], as a computer that never sleeps again is worse than a
    /// paused build. Another machine's are that machine's to stay awake for.
    pub fn awake_for_commands(&self) -> Option<Instant> {
        let now = Instant::now();
        self.live
            .iter()
            .filter(|(id, l)| l.commands.is_some() && !crate::machines::is_remote(id))
            .flat_map(|(_, l)| l.background_work().map(move |b| (l, b)))
            .filter_map(|(l, b)| l.works_until(b, now))
            .max()
    }

    /// Ask `thread`'s agent for the end of background task `task`'s output (it arrives as a
    /// `WorkspaceEvent::Background`). Nothing happens when its session is gone.
    pub fn read_background(&mut self, thread: &str, task: &str, cx: &mut Context<Self>) {
        // On another machine: asked of it (`background_output`).
        if crate::machines::is_remote(thread) {
            return self.machine_read_background(thread, task, cx);
        }
        let Some(live) = self.live.get(thread) else {
            return;
        };
        if live
            .background
            .iter()
            .any(|b| b.task.id == task && b.task.readable)
        {
            if let Some(tx) = &live.commands {
                let _ = tx.try_send(Command::ReadTask {
                    id: task.to_string(),
                });
            }
        }
    }

    /// Stop background task `task` of `thread` (the agent says when it has). Still running
    /// `STOP_WAIT` later (the agent couldn't stop it, and said so in the transcript), it can be
    /// asked again.
    pub fn stop_background(&mut self, thread: &str, task: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(thread) else {
            return;
        };
        let Some(b) = live
            .background
            .iter_mut()
            .find(|b| b.task.id == task && b.task.stoppable && !b.stopping)
        else {
            return;
        };
        b.stopping = true;
        let call = b.task.call.clone().unwrap_or_else(|| task.to_string());
        if let Some(t) = live.tasks.iter_mut().find(|t| t.id == call) {
            t.stopped = true;
        }
        if let Some(tx) = &live.commands {
            let _ = tx.try_send(Command::StopTask {
                id: task.to_string(),
            });
        }
        // On another machine: stopped there (its row says "Stopping…" meanwhile).
        if crate::machines::is_remote(thread) {
            let task = task.to_string();
            self.machine_stop_background(thread, task, cx);
        }
        let (id, task) = (thread.to_string(), task.to_string());
        let again = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STOP_WAIT).await;
            let _ = this.update(cx, |ws, cx| {
                if let Some(live) = ws.live.get_mut(&id)
                    && let Some(b) = live
                        .background
                        .iter_mut()
                        .find(|b| b.task.id == task && b.stopping)
                {
                    b.stopping = false;
                    // It works on, so how it ends is its own doing.
                    let call = b.task.call.as_ref().unwrap_or(&task);
                    if let Some(t) = live.tasks.iter_mut().find(|t| t.id == *call) {
                        t.stopped = false;
                    }
                    cx.emit(WorkspaceEvent::Background { id: id.clone() });
                    cx.notify();
                }
            });
        });
        self.keep(again);
        cx.notify();
    }

    // ---------- navigation ----------

    /// Projects worth offering in pickers: repos and folders the user added.
    pub fn workspace_projects(&self) -> Vec<&Project> {
        self.projects
            .iter()
            .filter(|p| {
                p.is_workspace(&self.settings.user_projects)
                    && !self
                        .settings
                        .hidden_projects
                        .contains(&p.path.display().to_string())
            })
            .collect()
    }

    pub fn refresh_git(&mut self, cx: &mut Context<Self>) {
        // A split's other pane shows its folder's branch and changes too.
        let beside = self
            .split_live()
            .and_then(|s| self.thread(s.thread(s.focus.other())))
            .and_then(|t| t.cwd.clone());
        for cwd in self.current_cwd().into_iter().chain(beside) {
            // Tab/project cycling lands here: a folder read moments ago doesn't need another.
            if self
                .git_fetched
                .get(&cwd)
                .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
            {
                continue;
            }
            self.refresh_git_at(cwd, cx);
        }
    }

    pub fn refresh_git_at(&mut self, cwd: PathBuf, cx: &mut Context<Self>) {
        self.git_fetched.insert(cwd.clone(), Instant::now());
        // Reads can overlap (a switch right after a navigation): only the newest one lands.
        let seq = {
            let n = self.git_reads.entry(cwd.clone()).or_default();
            *n += 1;
            *n
        };
        self.git_inflight += 1;
        let task = cx.spawn(async move |this, cx| {
            let c = cwd.clone();
            let info = cx
                .background_executor()
                .spawn(async move { read_git_info(&c) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.git_inflight = this.git_inflight.saturating_sub(1);
                if this.git_reads.get(&cwd) != Some(&seq) {
                    return;
                }
                let old = this.git_info.get(&cwd);
                if old != Some(&info) {
                    // Another branch or commit checked out (here or in a terminal): files on
                    // disk changed under open editors and file lists.
                    if old.is_some_and(|o| o.head != info.head || o.branch != info.branch) {
                        this.files_epoch += 1;
                    }
                    this.git_info.insert(cwd, info);
                    cx.notify();
                }
            });
        });
        self.keep(task);
    }

    /// Read git again for every folder on file that's in the same checkout as `cwd`: a thread
    /// window or a subfolder's thread shows the same branch.
    pub fn refresh_checkout(&mut self, cwd: PathBuf, cx: &mut Context<Self>) {
        let root = trek_core::worktree::checkout_root(&cwd);
        let mut dirs: Vec<PathBuf> = self
            .git_info
            .keys()
            .filter(|k| trek_core::worktree::checkout_root(k) == root)
            .cloned()
            .collect();
        if !dirs.contains(&cwd) {
            dirs.push(cwd);
        }
        for dir in dirs {
            self.refresh_git_at(dir, cx);
        }
    }

    /// The title of a thread other than `except` with a turn under way in the checkout `cwd` is in.
    pub fn working_in_checkout(&self, cwd: &Path, except: &str) -> Option<String> {
        let root = trek_core::worktree::checkout_root(cwd);
        self.threads
            .iter()
            .filter(|t| t.id != except && t.cwd.as_deref().is_some_and(|c| c.starts_with(&root)))
            .find(|t| {
                t.run_state == RunState::Working
                    || self
                        .live
                        .get(&t.id)
                        .is_some_and(|l| l.turn_started.is_some())
            })
            .map(|t| t.title.clone())
    }

    /// Why another branch can't be checked out in `cwd` right now, if it can't: an agent working
    /// anywhere in that checkout would have its files changed mid-turn.
    pub fn switch_blocked(&self, cwd: &Path) -> Option<Said> {
        if self
            .switching
            .contains(&trek_core::worktree::checkout_root(cwd))
        {
            return Some(said!("branch-switching"));
        }
        self.working_in_checkout(cwd, "")
            .map(|_| said!("branch-folder-busy"))
    }

    /// `git switch <branch>` in `cwd`: never under a working agent, one at a time per checkout.
    pub fn switch_branch(&mut self, cwd: PathBuf, branch: String, cx: &mut Context<Self>) {
        if let Some(why) = self.switch_blocked(&cwd) {
            cx.emit(WorkspaceEvent::Toast {
                message: why.shown().into_owned(),
                undo: None,
            });
            return;
        }
        let root = trek_core::worktree::checkout_root(&cwd);
        self.switching.insert(root.clone());
        cx.notify();
        let task = cx.spawn(async move |this, cx| {
            let dir = cwd.clone();
            let out = cx
                .background_executor()
                .spawn(async move {
                    // `--no-guess`: a branch deleted since the menu was drawn isn't quietly
                    // re-made from origin; `--`: a name can't be read as an option.
                    trek_core::procs::command("git")
                        .args(["switch", "--no-guess", "--", &branch])
                        .current_dir(&dir)
                        .output()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.switching.remove(&root);
                match out {
                    Ok(o) if o.status.success() => this.files_epoch += 1,
                    Ok(o) => cx.emit(WorkspaceEvent::Failure {
                        message: git_error(
                            &String::from_utf8_lossy(&o.stderr),
                            &t!("hub-git-failed", command = "git switch"),
                        )
                        .shown()
                        .into_owned(),
                    }),
                    // No git here: how to get one, rather than "No such file or directory".
                    Err(e) => cx.emit(WorkspaceEvent::Failure {
                        message: format!("{:#}", trek_core::git::run_error(e)),
                    }),
                }
                this.refresh_checkout(cwd, cx);
                cx.notify();
            });
        });
        self.keep(task);
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        // An editor chat never shows in the harness: it opens in the editor's AI side bar.
        if let Route::Thread(id) = &route
            && self.thread(id).is_some_and(|t| t.editor_chat)
        {
            let id = id.clone();
            return self.open_editor_chat(&id, cx);
        }
        // A thread on another machine is only followed here: never loaded from the store, given
        // a tab, or kept (`machines`).
        if let Route::Thread(id) = &route
            && crate::machines::is_remote(id)
        {
            let id = id.clone();
            if let Some((host, _)) = crate::machines::split_id(&id) {
                self.ask_for_machine(host);
            }
            self.follow_machine_thread(&id, cx);
            if self.split_follow(&route) {
                self.save_split(cx);
            }
            self.route = route;
            cx.emit(WorkspaceEvent::FocusComposer);
            cx.notify();
            return;
        }
        // Screens only the harness draws (settings, Basecamp, notes) bring it back from the editor.
        if self.ide()
            && matches!(
                route,
                Route::Settings(_)
                    | Route::Basecamp
                    | Route::Notes
                    | Route::Designs
                    | Route::Study
                    | Route::StudyPage(_)
                    | Route::Bots
                    | Route::Page { .. }
                    | Route::Onboarding
            )
        {
            self.mode = Mode::Agents;
        }
        if let Route::Thread(id) = &route {
            let id = id.clone();
            self.open_tab(&id);
            // Seen already: skip the store write and the redraw it would schedule.
            if self.thread(&id).is_some_and(|t| t.is_unseen()) {
                self.mutate_thread(&id, cx, |t| t.last_seen_at = now_ms().max(t.updated_at));
            }
            self.load_for_view(&id, cx);
        }
        if let Route::Draft { project: Some(p) } = &route {
            if self.route != route {
                self.apply_project_defaults(&p.clone());
                // Back to one that wasn't sent: as it was left.
                self.apply_draft_picks(&p.clone());
                // Its first session is told about the project's verification skill as it is now.
                self.refresh_verification(&p.clone(), cx);
            }
        }
        if route == (Route::Draft { project: None }) && self.route != route {
            self.apply_last_selected();
        }
        if route == Route::Settings(SettingsPage::Project) && self.route != route {
            // Shown as last recorded until the look through every project is back.
            self.refresh_all_verification(cx);
        }
        if route == Route::Settings(SettingsPage::Updates) && self.route != route {
            // The old copy of Trek may have been deleted by hand since it was last looked at.
            self.recheck_old_copy(cx);
        }
        if route == Route::Settings(SettingsPage::Import) && self.route != route {
            self.scan_worktree_apps(cx);
        }
        if matches!(route, Route::Settings(_)) && !matches!(self.route, Route::Settings(_)) {
            self.settings_back = Some(self.route.clone())
                .filter(|r| matches!(r, Route::Thread(_) | Route::Draft { .. }));
        }
        if route == Route::Designs && self.route != route {
            self.board_sidebar = false;
        }
        if matches!(route, Route::Editor { .. }) && !matches!(self.route, Route::Editor { .. }) {
            self.editor_back = Some(self.route.clone()).filter(|r| !matches!(r, Route::Onboarding));
        }
        if route == Route::Basecamp && self.route != Route::Basecamp {
            self.basecamp_back =
                Some(self.route.clone()).filter(|r| !matches!(r, Route::Onboarding));
            // Plan limits for its "Left on" tiles (asked at most every 30 seconds).
            self.refresh_usage(cx);
            self.refresh_devin_usage(cx);
            self.refresh_grok_usage(cx);
        }
        if route == Route::Settings(SettingsPage::Agents) && self.route != route {
            // Devin's and Grok's plans for their account lines, as Claude Code's and Codex's
            // have theirs.
            self.refresh_devin_usage(cx);
            self.refresh_grok_usage(cx);
        }
        if self.split_follow(&route) {
            self.save_split(cx);
        }
        self.route = route;
        self.look_at_setup_on_screen(true, cx);
        self.settings_section = None;
        self.follow_setup(cx);
        self.refresh_git(cx);
        cx.emit(WorkspaceEvent::FocusComposer);
        if let Route::Thread(id) = self.route.clone() {
            self.hand_back_queued(&id, cx);
        }
        cx.notify();
    }

    /// Open a thread scrolled to one of its messages (a search result).
    pub fn open_thread_at(&mut self, id: &str, item: ItemRef, cx: &mut Context<Self>) {
        self.ask_reveal(id, item, None, None);
        self.navigate(Route::Thread(id.to_string()), cx);
    }

    /// Open the thread a search found, at the match when one of its messages has it.
    pub fn open_hit(&mut self, hit: &SearchHit, cx: &mut Context<Self>) {
        if let Some(item) = ItemRef::of_hit(hit) {
            self.ask_reveal(&hit.thread_id, item, Some(hit.clone()), None);
        }
        self.navigate(Route::Thread(hit.thread_id.clone()), cx);
    }

    /// Scroll the transcript `scope` shows, wherever it is, to an item of its thread.
    pub fn reveal_in(&mut self, scope: &Scope, item: ItemRef, cx: &mut Context<Self>) {
        if let Some(id) = self.thread_id_in(scope).map(str::to_string) {
            self.ask_reveal(&id, item, None, Some(scope.clone()));
            cx.notify();
        }
    }

    fn ask_reveal(
        &mut self,
        id: &str,
        item: ItemRef,
        hit: Option<SearchHit>,
        scope: Option<Scope>,
    ) {
        let seq = self.reveal.as_ref().map_or(1, |r| r.seq + 1);
        self.reveal = Some(Reveal {
            thread: id.to_string(),
            item,
            hit,
            scope,
            seq,
        });
    }

    // ---------- search ----------

    /// Set the sidebar's search text. Titles are matched as you type; the full-text search runs
    /// in the background and its threads join the list when the results arrive.
    pub fn set_search(&mut self, text: String, cx: &mut Context<Self>) {
        if text == self.search {
            return;
        }
        self.search = text;
        // Results for an unrelated text would list the wrong threads until the new ones arrive.
        if !self.search_results.relevant_to(self.search.trim()) {
            self.search_results = SearchResults::default();
        }
        self.run_search(cx);
    }

    fn run_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search.trim().to_string();
        if trek_core::store::fts_query(&query).is_none() {
            self.search_results = SearchResults::default();
            self._search_task = None;
            cx.notify();
            return;
        }
        let store = self.store.clone();
        self._search_task = Some(cx.spawn(async move |this, cx| {
            let q = query.clone();
            let hits = cx
                .background_executor()
                .spawn(async move { store.search(&q, 500) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.search.trim() != query {
                    return;
                }
                this.search_results = match hits {
                    Ok(hits) => SearchResults::from_hits(query, hits),
                    Err(e) => {
                        tracing::warn!("search: {e}");
                        SearchResults::default()
                    }
                };
                cx.notify();
            });
        }));
    }

    /// The index took in new text: searches on screen run again.
    fn search_index_changed(&mut self, cx: &mut Context<Self>) {
        self.search_epoch += 1;
        if !self.search.trim().is_empty() {
            self.run_search(cx);
        }
        cx.notify();
    }

    /// Fill the search index in the background: rows waiting for it (saved before it existed, or
    /// appended in bulk), then imported threads' transcripts that are new or changed since the
    /// last run (small ones only; bigger ones are indexed when opened, see `ensure_loaded`). Runs
    /// at launch, after every import and after big saves; searches on screen refresh as it goes.
    fn index_for_search(&mut self, cx: &mut Context<Self>) {
        if self.indexing {
            self.index_again = true;
            return;
        }
        self.indexing = true;
        self.index_again = false;
        let store = self.store.clone();
        let task = cx.spawn(async move |this, cx| {
            let s = store.clone();
            if let Err(e) = cx
                .background_executor()
                .spawn(async move { s.prune_search() })
                .await
            {
                tracing::warn!("search prune: {e}");
            }
            loop {
                let s = store.clone();
                let more = cx
                    .background_executor()
                    .spawn(async move { index_step(&s) })
                    .await;
                if this
                    .update(cx, |this, cx| this.search_index_changed(cx))
                    .is_err()
                {
                    return;
                }
                if !more {
                    break;
                }
            }
            // Indexing read through every page that holds text, on a store that may be a gigabyte.
            cx.background_executor()
                .spawn(async move { store.shrink_memory() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.indexing = false;
                if this.index_again {
                    this.index_for_search(cx);
                }
            });
        });
        self.keep(task);
    }

    // ---------- projects: preferences ----------

    pub fn project_prefs(&self, path: &std::path::Path) -> trek_core::settings::ProjectPrefs {
        self.settings
            .projects
            .get(&path.display().to_string())
            .cloned()
            .unwrap_or_default()
    }

    /// The icon and colour chosen for a project folder, if any.
    pub fn project_look(&self, path: &std::path::Path) -> crate::ui::ProjectLook {
        self.settings
            .projects
            .get(&path.display().to_string())
            .map(crate::ui::ProjectLook::of)
            .unwrap_or_default()
    }

    /// The look of the project a thread belongs to.
    pub fn thread_project_look(&self, t: &Thread) -> crate::ui::ProjectLook {
        let project = t
            .project_id
            .as_ref()
            .and_then(|pid| self.projects.iter().find(|p| &p.id == pid));
        project
            .map(|p| self.project_look(&p.path))
            .unwrap_or_default()
    }

    /// The colour the folders of a thread's project are tinted with (`ui::project_tint`).
    pub fn thread_project_tint(&self, t: &Thread, cx: &App) -> Option<gpui_kit::Hsla> {
        let pid = t.project_id.as_ref()?;
        let p = self.projects.iter().find(|p| &p.id == pid)?;
        Some(crate::ui::project_tint(
            &p.name,
            &self.project_look(&p.path),
            cx,
        ))
    }

    /// The folder tint of the project in the project folder `path`.
    pub fn project_tint_at(&self, path: &std::path::Path, cx: &App) -> Option<gpui_kit::Hsla> {
        let p = self.projects.iter().find(|p| p.path == path)?;
        Some(crate::ui::project_tint(
            &p.name,
            &self.project_look(&p.path),
            cx,
        ))
    }

    /// The folder tint of the project on screen: the thread's, or the draft's.
    #[cfg(any(test, feature = "test-support"))]
    pub fn current_project_tint(&self, cx: &App) -> Option<gpui_kit::Hsla> {
        match &self.route {
            Route::Thread(id) => self
                .thread(id)
                .and_then(|t| self.thread_project_tint(t, cx)),
            Route::Draft {
                project: Some(path),
            } => self.project_tint_at(path, cx),
            _ => None,
        }
    }

    pub fn update_project_prefs(
        &mut self,
        path: &std::path::Path,
        f: impl FnOnce(&mut trek_core::settings::ProjectPrefs),
        cx: &mut Context<Self>,
    ) {
        let key = path.display().to_string();
        let mut prefs = self
            .settings
            .projects
            .get(&key)
            .cloned()
            .unwrap_or_default();
        f(&mut prefs);
        if prefs.is_empty() {
            self.settings.projects.remove(&key);
        } else {
            self.settings.projects.insert(key, prefs);
        }
        self.save_settings(cx);
    }

    /// The user picks `prefs` for the new thread on screen.
    fn pick_for_draft(&mut self, prefs: Prefs) {
        if let Route::Draft { project: Some(p) } = &self.route {
            let picks = self.draft_picks.entry(p.clone()).or_default();
            picks.note(&self.draft_prefs, &prefs);
        }
        self.draft_prefs = prefs;
    }

    /// What was picked for the unsent thread in `project`, back over the defaults, as far as it can
    /// still be had (an agent or account signed out since, Full access locked again).
    fn apply_draft_picks(&mut self, project: &Path) {
        let Some(picks) = self.draft_picks.get(project).cloned() else {
            return;
        };
        let agent_there = |a: &AgentId| self.ready_agents().contains(a);
        let agent = (picks.agent)
            .filter(|(a, ..)| agent_there(a))
            .map(|(a, model, account)| {
                let account = self.account_to_start_on(&a, account);
                (a, model, account)
            });
        let unlocked = self.settings.permissions.full_access_unlocked;
        let p = &mut self.draft_prefs;
        if let Some((agent, model, account)) = agent {
            p.agent = agent;
            p.model = model;
            p.account = account;
        }
        if let Some(effort) = picks.effort {
            p.effort = effort;
        }
        if let Some(level) = picks.hand_holding
            && (level != HandHolding::FullAccess || unlocked)
        {
            p.hand_holding = level;
        }
        if let Some(worktree) = picks.worktree {
            p.worktree = worktree && project.join(".git").exists();
        }
    }

    /// A new thread in `project` starts from Trek's defaults, overridden by the project's own.
    fn apply_project_defaults(&mut self, project: &std::path::Path) {
        let g = &self.settings.general;
        let prefs = self.project_prefs(project);
        let agent = prefs
            .agent
            .as_deref()
            .map(AgentId::from_key)
            .filter(|a| self.ready_agents().contains(a));
        // With no agent of its own, a project can still pick the model Trek's default agent uses
        // (Settings → Project offers that agent's models); one that agent doesn't have is ignored.
        let default_agent = AgentId::from_key(&g.default_agent);
        let model_for_default = prefs.model.clone().filter(|m| {
            prefs.agent.is_none()
                && self
                    .models_for(&default_agent)
                    .iter()
                    .any(|i| crate::composer::same_model(m, &i.id))
        });
        let p = &mut self.draft_prefs;
        match agent {
            Some(a) => {
                p.model = prefs.model.clone();
                p.agent = a;
            }
            None => {
                p.agent = default_agent;
                p.model = model_for_default.or_else(|| g.default_model.clone());
            }
        }
        p.effort = prefs.effort.unwrap_or(g.default_effort);
        p.hand_holding = prefs.hand_holding.unwrap_or(g.hand_holding);
        p.worktree =
            prefs.run_in == trek_core::settings::RunIn::Worktree && project.join(".git").exists();
        if p.hand_holding == HandHolding::FullAccess
            && !self.settings.permissions.full_access_unlocked
        {
            p.hand_holding = HandHolding::Auto;
        }
        // (The project's own agent may not be the one the account is of.)
        let p = &self.draft_prefs;
        self.draft_prefs.account = match g.last_selected {
            true => self.account_to_start_on(&p.agent, g.default_account.clone()),
            false => self.account_on(&p.agent, p.account.clone()),
        };
    }

    /// Run one of a project's actions in a terminal tab in `dir`: the project's folder (wherever
    /// in it the thread on screen works), or the worktree of a thread that has one. From
    /// Settings, a new thread in the project comes up beside it.
    pub fn run_project_action(&mut self, dir: PathBuf, command: String, cx: &mut Context<Self>) {
        if command.trim().is_empty() {
            return;
        }
        if matches!(self.route, Route::Settings(_)) {
            self.navigate(
                Route::Draft {
                    project: Some(dir.clone()),
                },
                cx,
            );
        }
        cx.emit(WorkspaceEvent::RunProjectAction {
            command,
            cwd: Some(dir),
        });
    }

    pub fn open_project_settings(&mut self, project_id: Option<String>, cx: &mut Context<Self>) {
        let current = self
            .current_thread()
            .and_then(|t| t.project_id.clone())
            .or_else(|| {
                self.current_cwd().and_then(|c| {
                    self.projects
                        .iter()
                        .find(|p| p.path == trek_core::store::project_root(&c))
                        .map(|p| p.id.clone())
                })
            });
        self.settings_project = project_id
            .or(current)
            .or_else(|| self.workspace_projects().first().map(|p| p.id.clone()));
        self.navigate(Route::Settings(SettingsPage::Project), cx);
    }

    pub fn rename_project(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Err(e) = self.store.rename_project(id, name) {
            cx.emit(WorkspaceEvent::Failure {
                message: t!("project-not-renamed", error = e.to_string()),
            });
        }
        self.reload(cx);
    }

    /// Take a project out of Trek: its threads are archived and it leaves every list. Files on
    /// disk and the agents' own history aren't touched; opening the folder again brings it back.
    pub fn remove_project(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(project) = self.projects.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        let key = project.path.display().to_string();
        let ids: Vec<String> = self
            .threads
            .iter()
            .filter(|t| t.project_id.as_deref() == Some(id))
            .map(|t| t.id.clone())
            .collect();
        for tid in &ids {
            if let Some(tx) = self.live.get(tid).and_then(|l| l.commands.clone()) {
                let _ = tx.try_send(Command::Shutdown);
            }
            self.live.remove(tid);
            // Nothing reads what was sent into its turn now.
            if let Some(ipc) = &self.ipc {
                ipc.user_wrote(tid, false);
            }
        }
        let _ = self.store.archive_project_threads(id);
        self.settings.user_projects.retain(|p| *p != key);
        self.settings.projects.remove(&key);
        if !self.settings.hidden_projects.contains(&key) {
            self.settings.hidden_projects.push(key);
        }
        self.save_settings(cx);
        if self.project_filter.as_deref() == Some(id) {
            self.project_filter = None;
        }
        self.settings_project = None;
        self.reload(cx);
        let gone = match &self.route {
            Route::Thread(t) => ids.contains(t),
            Route::Draft { project: Some(p) } => trek_core::store::project_root(p) == project.path,
            Route::Editor { path } => path.starts_with(&project.path),
            _ => false,
        };
        if gone || matches!(self.route, Route::Settings(_)) {
            self.navigate(Route::Draft { project: None }, cx);
        }
        cx.emit(WorkspaceEvent::Toast {
            message: t!("project-removed", project = project.name),
            undo: None,
        });
    }

    /// ⌘N, the menu's New Thread and the sidebar's new-thread button: a thread in no project.
    /// One in a project comes from its header's +, the palette's "New thread in…" or the
    /// composer's project chip; a draft already in a project stays there.
    pub fn new_thread(&mut self, cx: &mut Context<Self>) {
        let project = match &self.route {
            Route::Draft { project } => project.clone(),
            _ => None,
        };
        self.navigate(Route::Draft { project }, cx);
    }

    /// Leave Basecamp for the screen it was opened from (a thread that's gone since: a new one).
    pub fn leave_basecamp(&mut self, cx: &mut Context<Self>) {
        let back = self.basecamp_back.take();
        self.go_back(back, cx);
    }

    /// Leave Settings for the thread or draft it was opened from (a thread that's gone since, or
    /// another screen: a new one).
    pub fn leave_settings(&mut self, cx: &mut Context<Self>) {
        let back = self.settings_back.take();
        self.go_back(back, cx);
    }

    /// A file shown on its own (Agents mode) is closed: back to the screen it was opened from (a
    /// thread that's gone since: a new one).
    pub fn leave_editor(&mut self, cx: &mut Context<Self>) {
        let back = self
            .editor_back
            .take()
            .filter(|r| !matches!(r, Route::Editor { .. } | Route::Onboarding));
        self.go_back(back, cx);
    }

    /// Navigate to `back`, a screen left for another; a thread that's gone since, or none, opens
    /// a new one.
    fn go_back(&mut self, back: Option<Route>, cx: &mut Context<Self>) {
        match back {
            Some(Route::Thread(id)) if self.thread(&id).is_none() => self.new_thread(cx),
            Some(route) => self.navigate(route, cx),
            None => self.new_thread(cx),
        }
    }

    /// Threads waiting on the user and finished ones they haven't looked at, for Basecamp's
    /// "Ready for review": what needs them first, then newest first. A thread whose sub-agent
    /// waits on an approval needs them, working or not.
    pub fn ready_for_review(&self) -> Vec<&Thread> {
        let now = now_ms();
        let sub_agents = self.waiting_on_sub_agents();
        // What the sidebar's Inbox counts as needing the user, so Basecamp's "Needs you" agrees.
        let needs =
            |t: &Thread| t.needs_you() || sub_agents.contains(&t.id) || self.checks_failing(t);
        // Still waiting on its own sub-agents, a thread isn't ready yet.
        let waiting = self.waiting_threads();
        let mut out: Vec<&Thread> = self
            .threads
            .iter()
            .filter(|t| match t.section(now) {
                Some(_) if sub_agents.contains(&t.id) => true,
                Some(Section::Inbox | Section::Pinned) => {
                    t.run_state != RunState::Working
                        && !waiting.contains(&t.id)
                        && (t.needs_you() || t.is_unseen() || self.checks_failing(t))
                }
                _ => false,
            })
            .collect();
        out.sort_by_key(|t| (!needs(t), std::cmp::Reverse(t.updated_at)));
        out
    }

    /// What a thread waiting on the user is waiting for, while its session holds the request.
    pub fn pending_request(&self, id: &str) -> Option<&PendingPermission> {
        self.live.get(id)?.permissions.first()
    }

    /// Mark what "Ready for review" lists read (Basecamp's "Mark all read"). What needs the
    /// user stays.
    pub fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let unread: Vec<String> = self
            .ready_for_review()
            .into_iter()
            .filter(|t| t.is_unseen())
            .map(|t| t.id.clone())
            .collect();
        for id in unread {
            self.mutate_thread(&id, cx, |t| t.last_seen_at = now.max(t.updated_at));
        }
    }

    /// `ensure_loaded` for a thread coming on screen: its stored history is read off the main
    /// thread, as an imported one's is, so opening a long thread doesn't stall the click (the
    /// transcript shows it loading meanwhile). Work that needs the history at once (forking, a
    /// resume, reports) still calls `ensure_loaded`.
    pub fn load_for_view(&mut self, id: &str, cx: &mut Context<Self>) {
        // Another machine's thread comes from that machine (a thread window opened on it).
        if crate::machines::is_remote(id) {
            return self.follow_machine_thread(id, cx);
        }
        // Its cards may have moved on GitHub while it was out of sight.
        self.pr_came_back(id, cx);
        if self.live.get(id).is_some_and(|l| l.loaded || l.loading) || self.thread(id).is_none() {
            return self.ensure_loaded(id, cx);
        }
        self.read_stored(id, cx);
    }

    /// Read thread `id`'s stored history off the main thread.
    fn read_stored(&mut self, id: &str, cx: &mut Context<Self>) {
        let need_spend = self.live.get(id).is_none_or(|l| l.spend.is_none());
        self.live.entry(id.to_string()).or_default().loading = true;
        let (store, tid) = (self.store.clone(), id.to_string());
        let task = cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move {
                    if let Err(e) = trek_core::import::opencode::replies::restore(&store, &tid) {
                        tracing::warn!("replies of {tid}: {e:#}");
                    }
                    let checkpointed: HashSet<String> = store
                        .checkpoints(&tid)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|c| c.item_id)
                        .collect();
                    let spend_data = if need_spend {
                        let mut own = store.usage_of(&[tid.clone()]).unwrap_or_default();
                        if let Ok(Some(t)) = store.thread(&tid) {
                            own.splice(0..0, trek_core::basecamp::history_usage(&store, &t, true));
                        }
                        let subs = store.descendants(&tid).unwrap_or_default();
                        let theirs = store.usage_of(&subs).unwrap_or_default();
                        Some((own, subs, theirs))
                    } else {
                        None
                    };
                    (
                        tid.clone(),
                        checkpointed,
                        store.tool_lines(&tid).unwrap_or_default(),
                        store.items_with_ids(&tid),
                        spend_data,
                        store.sub_logs(&tid).unwrap_or_default(),
                        store.context(&tid).unwrap_or_default(),
                        store.steps(&tid).unwrap_or_default(),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let (id, checkpointed, lines, rows, spend_data, sub_logs, context, steps) = read;
                if let Some((own, subs, theirs)) = spend_data {
                    let sub_threads = theirs
                        .iter()
                        .map(|r| r.thread_id.as_str())
                        .collect::<HashSet<_>>()
                        .len();
                    let consults = subs.iter().all(|c| {
                        this.delegations
                            .get(c)
                            .is_none_or(|d| d.mode == trek_core::orchestrate::Mode::Advise)
                    });
                    let spend = crate::cost::ThreadSpend {
                        own: trek_core::store::UsageRow::spend(&own),
                        subs: trek_core::store::UsageRow::spend(&theirs),
                        sub_threads,
                        consults,
                    };
                    // Not for a thread deleted while it was read (its live state went with it).
                    if let Some(live) = this.live.get_mut(&id) {
                        live.spend = Some(spend);
                    }
                }
                let Some(live) = this.live.get_mut(&id) else {
                    return;
                };
                live.loading = false;
                this.tell_unread(cx);
                // Deleted while it was read: nothing is left to show it in.
                if this.thread(&id).is_none() {
                    return;
                }
                let rows = match rows {
                    Ok(rows) => rows,
                    Err(e) => return this.read_again(&id, &e, cx),
                };
                // Nothing stored yet (an imported thread's history is still in the agent's files,
                // or a thread with no messages): the usual path takes it from here.
                if rows.is_empty() {
                    return this.ensure_loaded(&id, cx);
                }
                let updated_at = this.thread(&id).map_or_else(now_ms, |t| t.updated_at);
                let live = this.live.entry(id.clone()).or_default();
                live.checkpointed = checkpointed;
                live.lines = lines;
                live.keep_sub_logs(sub_logs);
                live.context = live.context.or(context);
                live.steps = live.steps.take().or(steps);
                // Anything that arrived while it was read (a message held for it, a notice) goes
                // after the history, still to be saved.
                let arrived = std::mem::replace(&mut live.items, Transcript::stored(rows));
                if matches!(live.items.last(), Some(Item::Assistant { .. })) {
                    // As in `ensure_loaded`: a turn saved before Trek marked ends gets one.
                    live.items.push(Item::TurnEnd {
                        at: updated_at,
                        took_secs: 0,
                    });
                }
                let n = live.items.len();
                // Those saved already came with the history: what's streaming is after them.
                let read = live.items.follow(arrived);
                let more = live.items.len() > n;
                live.rest = vec![];
                live.reads_failed = 0;
                live.streaming = live.streaming.map(|i| i + n - read.min(i));
                live.reasoning = live.reasoning.map(|i| i + n - read.min(i));
                live.loaded = true;
                live.revision += 1;
                live.relink_runs();
                if live.end_orphaned_calls() || more {
                    this.persist_items(&id, cx);
                }
                this.settle_cut_off_rows(&id, cx);
                this.pr_resume(&id, cx);
                // Messages sent while it loaded go out now, after the history; then reports from
                // its sub-agents.
                this.send_queued(&id, cx);
                this.deliver_wakes(&id, cx);
                cx.notify();
            });
        });
        self.keep(task);
    }

    /// Thread `id`'s stored history couldn't be read (a disk that fails, a file that's locked).
    /// That isn't an empty thread: it counts as still being read, so messages wait and what's said
    /// meanwhile is saved after the history, and it's read again in a moment.
    fn read_again(&mut self, id: &str, e: &anyhow::Error, cx: &mut Context<Self>) {
        let live = self.live.entry(id.to_string()).or_default();
        live.loading = true;
        let wait = READ_AGAIN * (1 << live.reads_failed.min(5));
        live.reads_failed = live.reads_failed.saturating_add(1);
        tracing::warn!("read transcript {id}, again in {wait:?}: {e:#}");
        let id = id.to_string();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                // Deleted or archived meanwhile: `loaded` stays false, as in `ensure_loaded`.
                let gone = this.thread(&id).is_none();
                let Some(live) = this.live.get_mut(&id) else {
                    return;
                };
                live.loading = false;
                if !gone {
                    this.read_stored(&id, cx);
                }
            });
        });
        self.keep(task);
        cx.notify();
    }

    pub fn ensure_loaded(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return;
        }
        if self.live.get(id).is_none_or(|l| l.spend.is_none()) {
            let spend = self.load_spend(id);
            self.live.entry(id.to_string()).or_default().spend = Some(spend);
        }
        let thread = self.thread(id).cloned();
        let live = self.live.entry(id.to_string()).or_default();
        if live.loaded || live.loading {
            return;
        }
        live.checkpointed = self
            .store
            .checkpoints(id)
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.item_id)
            .collect();
        live.lines = self.store.tool_lines(id).unwrap_or_default();
        live.keep_sub_logs(self.store.sub_logs(id).unwrap_or_default());
        if live.context.is_none() {
            live.context = self.store.context(id).unwrap_or_default();
        }
        live.read_steps(&self.store, id);
        live.items.mark_edited(0);
        let rows = self.store.items_with_ids(id);
        self.tell_unread(cx);
        let rows = match rows {
            Ok(rows) => rows,
            Err(e) if thread.is_some() => return self.read_again(id, &e, cx),
            Err(_) => return,
        };
        // Saved by a Trek that missed its replies: read off the main thread, where they're found.
        if (thread.as_ref())
            .is_some_and(|t| trek_core::import::opencode::replies::lacks_replies(t.source, &rows))
        {
            return self.read_stored(id, cx);
        }
        let live = self.live.entry(id.to_string()).or_default();
        live.rest = vec![];
        live.reads_failed = 0;
        if !rows.is_empty() {
            // What was said in it before it was read (a notice, say) goes after the history.
            let arrived = std::mem::replace(&mut live.items, Transcript::stored(rows));
            // Turns saved before Trek marked their ends have none: the last one gets its end
            // (and with it the footer that copies, undoes, retries and forks it).
            if matches!(live.items.last(), Some(Item::Assistant { .. })) {
                live.items.push(Item::TurnEnd {
                    at: thread.as_ref().map_or_else(now_ms, |t| t.updated_at),
                    took_secs: 0,
                });
            }
            let n = live.items.len();
            live.items.follow(arrived);
            let more = live.items.len() > n;
            live.loaded = true;
            live.revision += 1;
            live.relink_runs();
            if live.end_orphaned_calls() || more {
                self.persist_items(id, cx);
            }
            self.settle_cut_off_rows(id, cx);
            self.pr_resume(id, cx);
            return;
        }
        let Some(thread) = thread else { return };
        let (Some(native), true) = (
            thread.native_id.clone(),
            thread.source != ThreadSource::Trek,
        ) else {
            live.loaded = true;
            return;
        };
        live.loading = true;
        let id = id.to_string();
        let store = self.store.clone();
        let task = cx.spawn(async move |this, cx| {
            let (source, updated_at) = (thread.source, thread.updated_at);
            // History read from the agent's own files stays there until the thread is continued
            // here. Unless this version is in the search index already, a copy goes there too (the
            // only way big transcripts get indexed), made off the main thread like the read.
            let (s, tid) = (store.clone(), id.clone());
            let result = cx
                .background_executor()
                .spawn(async move {
                    let items = trek_core::import::load_transcript(source, &native)?;
                    let to_index = (!s.imported_indexed(&tid, updated_at).unwrap_or(false))
                        .then(|| items.clone());
                    anyhow::Ok((items, to_index))
                })
                .await;
            let (items, to_index) = match result {
                Ok((items, to_index)) => (items, to_index),
                Err(e) => (
                    vec![Item::Error {
                        text: permission_requests::error_text(said!(
                            "error-thread-not-loaded",
                            why = e.to_string()
                        )),
                    }],
                    None,
                ),
            };
            let _ = this.update(cx, |this, cx| {
                // Deleted or archived while its history was read: nothing is left to show it in.
                // An archived thread keeps its live state (Undo brings it back), so the flag is
                // cleared and `loaded` stays false: the next view reads the history again.
                if this.thread(&id).is_none() {
                    if let Some(live) = this.live.get_mut(&id) {
                        live.loading = false;
                    }
                    return;
                }
                let live = this.live.entry(id.clone()).or_default();
                live.loading = false;
                live.loaded = true;
                // Anything that arrived meanwhile (a warmed-up session's error, say) wasn't saved
                // (`persist_items` waits for the history) and goes after it.
                let n = items.len();
                live.items.prepend_unsaved(items);
                live.streaming = live.streaming.map(|i| i + n);
                live.reasoning = live.reasoning.map(|i| i + n);
                live.revision += 1;
                this.settle_cut_off_rows(&id, cx);
                this.pr_resume(&id, cx);
                // Messages sent while it loaded go out now, after the history; then reports from
                // its sub-agents.
                this.send_queued(&id, cx);
                this.deliver_wakes(&id, cx);
                cx.notify();
            });
            if let Some(items) = to_index {
                let tid = id.clone();
                match cx
                    .background_executor()
                    .spawn(async move { store.index_imported(&tid, Some(&items), updated_at) })
                    .await
                {
                    Ok(true) => _ = this.update(cx, |this, cx| this.search_index_changed(cx)),
                    Ok(false) => {}
                    Err(e) => tracing::warn!("search index {id}: {e}"),
                }
            }
        });
        self.keep(task);
    }

    // ---------- composer prefs ----------

    pub fn prefs(&self) -> Prefs {
        self.prefs_in(&self.harness_scope())
    }

    pub fn prefs_in(&self, scope: &Scope) -> Prefs {
        if *scope == Scope::Design {
            let mut prefs = (self.design.prefs.clone()).unwrap_or_else(|| self.draft_prefs.clone());
            // It draws: there's no plan to agree on first, nor a control that would turn it off.
            prefs.plan = false;
            return prefs;
        }
        match self.thread_in(scope) {
            Some(t) => Prefs {
                agent: t.agent.clone(),
                model: t.model.clone(),
                effort: t.effort,
                hand_holding: t.hand_holding,
                plan: self.live.get(&t.id).is_some_and(|l| l.plan),
                fast: self.live.get(&t.id).is_some_and(|l| l.fast),
                worktree: t.worktree.is_some(),
                account: t.account.clone(),
            },
            None if *scope == Scope::Ide => self.ide_chat.draft_prefs.clone(),
            None if *scope == Scope::Side => self.side_chat.draft_prefs.clone(),
            None => self.draft_prefs.clone(),
        }
    }

    pub fn set_prefs(&mut self, prefs: Prefs, cx: &mut Context<Self>) {
        let scope = self.harness_scope();
        self.set_prefs_in(&scope, prefs, cx);
    }

    pub fn set_prefs_in(&mut self, scope: &Scope, prefs: Prefs, cx: &mut Context<Self>) {
        let mut prefs = prefs;
        // For what's asked next: what runs already goes on as it began.
        if *scope == Scope::Design {
            prefs.account = self.account_on(&prefs.agent, prefs.account.clone());
            self.design.prefs = Some(prefs);
            return cx.notify();
        }
        let held = self.thread_id_in(scope).map(str::to_string);
        // One Muse started asks first until the person says otherwise, as here.
        if let Some(id) = &held
            && prefs.hand_holding != HandHolding::Supervised
        {
            self.muse_let_go(id, cx);
        }
        // A bot's thread stays on an agent that keeps to what the bot was given.
        if let Some(id) = held
            && let Some(message) = self.held_from(&id, &prefs.agent)
            && let Some(t) = self.thread(&id)
        {
            (prefs.agent, prefs.model) = (t.agent.clone(), t.model.clone());
            (prefs.account, prefs.effort) = (t.account.clone(), t.effort);
            cx.emit(WorkspaceEvent::Failure { message });
        }
        // An account belongs to one agent: another agent starts on its normal login.
        let prefs = Prefs {
            account: self.account_on(&prefs.agent, prefs.account.clone()),
            hand_holding: self.level_for(self.thread_id_in(scope), prefs.hand_holding),
            ..prefs
        };
        // A new draft on Grok has no turn to end, so nothing else would read its plan until
        // housekeeping. The footer follows the model in use.
        let on_grok = prefs.agent == grok_agent();
        if let Some(id) = self
            .thread_id_in(scope)
            .filter(|id| crate::machines::is_remote(id))
            .map(str::to_string)
        {
            return self.machine_set_prefs(&id, prefs, cx);
        }
        // Back on its agent's default (a bot's, say): for OpenCode that's a model to name. Not for a
        // draft: it may start on another machine, where this one's default would pass for a pick.
        let prefs = match self.thread_id_in(scope) {
            Some(_) => self.with_opencode_model(prefs),
            None => prefs,
        };
        match self.thread_id_in(scope).map(str::to_string) {
            Some(id) => {
                let before = self.thread(&id).cloned();
                let was = before
                    .as_ref()
                    .map(|b| (b.agent.clone(), b.model.clone(), b.account.clone()));
                let leveled =
                    (before.as_ref()).is_some_and(|b| b.hand_holding != prefs.hand_holding);
                self.mutate_thread(&id, cx, |t| {
                    t.model = prefs.model.clone();
                    t.effort = prefs.effort;
                    t.hand_holding = prefs.hand_holding;
                    // Switching agent on an existing thread forks it into a new session, and so
                    // does another account: its session stays in the old one's config folder.
                    if t.agent != prefs.agent || t.account != prefs.account {
                        t.agent = prefs.agent.clone();
                        t.account = prefs.account.clone();
                        t.native_id = None;
                        // A rewind's way back into the old agent's session is no way into the new
                        // one's: it starts from a recap of what the transcript keeps.
                        t.reopen = None;
                    }
                });
                let fast_tier = self.fast_tier(&prefs.agent, prefs.model.as_ref(), prefs.fast);
                let fast_was = before.as_ref().and_then(|b| {
                    let on = self.live.get(&id).is_some_and(|l| l.fast);
                    self.fast_tier(&b.agent, b.model.as_ref(), on)
                });
                let live = self.live.entry(id.clone()).or_default();
                let switched = before
                    .as_ref()
                    .is_some_and(|b| b.agent != prefs.agent || b.account != prefs.account);
                if switched {
                    live.pending_switch = None;
                }
                // Another agent means another login and a fresh session: how the old one was
                // billed says nothing about the new one, and the old agent's questions and plans
                // go with it, as does a turn it was running. What it spent stays the thread's.
                let mut cut = false;
                if switched {
                    // What waited to be read goes in the chat, which the new agent is handed.
                    if live.land_steers() {
                        cut = true;
                        if let Some(ipc) = &self.ipc {
                            ipc.user_wrote(&id, false);
                        }
                    }
                    live.billing = None;
                    // What the old agent hadn't read is stopped with it, as by Stop.
                    live.forget_sent();
                    live.permissions.clear();
                    live.picks.clear();
                    if live.turn_started.take().is_some() {
                        live.close_turn(false);
                        live.streaming = None;
                        live.reasoning = None;
                        // A message still held for its checkpoint goes nowhere: the new agent's
                        // session would otherwise be sent it, interrupted as it shows.
                        live.held.retain(|c| !matches!(c, Command::Prompt { .. }));
                        live.items.push(Item::Notice {
                            text: trek_core::store::interrupted(),
                        });
                        live.revision += 1;
                        cut = true;
                    }
                    // The old agent's session goes, and what it ran in the background with it.
                    if !live.background.is_empty() {
                        live.lose_background();
                        live.revision += 1;
                        cut = true;
                    }
                }
                // Another model may have fast mode where the one before had none, or none.
                let fast_changed = live.fast != prefs.fast || fast_was != fast_tier;
                let plan_changed = live.plan != prefs.plan;
                live.plan = prefs.plan;
                live.fast = prefs.fast;
                if let (Some(before), Some(tx)) = (before, live.commands.clone()) {
                    // Claude reads effort, fast mode and plan at launch: restart idle sessions (they
                    // resume), and running ones once their turn is over. One with work running in
                    // the background can't restart (it would end that work, and its sub-agents
                    // would never report): it's told the new settings as it runs.
                    // OpenCode with no model to go to can't stay on the one it had: a new session
                    // of its own asks the user for one.
                    let unnamed = prefs.agent == AgentId::OpenCode
                        && prefs.model.is_none()
                        && before.model.is_some();
                    let at_launch = fast_changed
                        || plan_changed
                        || unnamed
                        || (prefs.agent == AgentId::ClaudeCode && before.effort != prefs.effort);
                    let relaunch = at_launch && live.free_to_relaunch();
                    let in_place = at_launch && !relaunch && live.turn_started.is_none();
                    live.relaunch |= at_launch && !relaunch && !in_place;
                    if in_place && before.agent == prefs.agent {
                        live.warmed();
                        let _ = tx.try_send(Command::SetModes {
                            plan: prefs.plan,
                            fast: fast_tier,
                            effort: prefs.effort,
                        });
                    }
                    if before.agent != prefs.agent || before.account != prefs.account || relaunch {
                        let _ = tx.try_send(Command::Shutdown);
                        live.commands = None;
                        // What it says from here on (its exit above all) isn't the thread's news.
                        live._events = None;
                        live.relaunch = false;
                    } else {
                        if before.hand_holding != prefs.hand_holding {
                            let _ = tx.try_send(Command::SetHandHolding(prefs.hand_holding));
                        }
                        if before.model != prefs.model || before.effort != prefs.effort {
                            if let Some(m) = prefs.model.clone() {
                                live.warmed();
                                let _ = tx.try_send(Command::SetModel {
                                    model: m,
                                    effort: prefs.effort,
                                });
                            }
                        }
                    }
                }
                // Nothing is left running or waiting on the user (a plan offered after its turn
                // went with the old agent), unless its worktree is still being made.
                if switched && !self.live.get(&id).is_some_and(|l| l.preparing) {
                    if cut {
                        self.persist_items(&id, cx);
                    }
                    self.mutate_thread(&id, cx, |t| {
                        if matches!(t.run_state, RunState::Working | RunState::NeedsYou) {
                            t.run_state = RunState::Idle;
                        }
                    });
                }
                // Follow-ups queued behind the turn (or the background work) that just went with
                // the old agent don't follow the next, unrelated turn: they go back to the composer.
                if switched {
                    self.hand_back_queued(&id, cx);
                    self.keep_waiting(&id);
                }
                // Only a level that's new covers what waits: a change of model or effort says
                // nothing about a request asked for under the one it has.
                if leveled {
                    self.approve_covered_prompts(&id, prefs.hand_holding, cx);
                }
                self.muse_look_at_hour(&id, cx);
                if let Some((agent, model, account)) = was {
                    // Another agent (or another account of it) picks the conversation up from a
                    // recap: the transcript says so, and a usage limit on the old one holds nothing
                    // back any more. Within one agent, only another model gets past a limit on a
                    // model.
                    let past_limit = if agent != prefs.agent || account != prefs.account {
                        if self.live.get(&id).is_some_and(|l| l.is_let_go()) {
                            self.ensure_loaded(&id, cx);
                        }
                        if self.note_handoff(
                            &id,
                            (&agent, model, account.as_deref()),
                            (&prefs.agent, prefs.model.clone(), prefs.account.as_deref()),
                        ) {
                            self.persist_items(&id, cx);
                        }
                        true
                    } else {
                        model != prefs.model
                            && self.pause(&id).is_some_and(|p| {
                                matches!(p.scope, trek_agents::LimitScope::Model(_))
                            })
                    };
                    if past_limit && self.pause(&id).is_some() {
                        self.end_pause(&id, false, cx);
                        // Reports from sub-agents held while it was paused go to the new agent now,
                        // ahead of whatever the user sends next.
                        self.deliver_wakes(&id, cx);
                    }
                }
            }
            None if *scope == Scope::Ide => self.ide_chat.draft_prefs = prefs,
            None if *scope == Scope::Side => self.side_chat.draft_prefs = prefs,
            None => self.pick_for_draft(prefs),
        }
        if on_grok {
            self.refresh_grok_usage(cx);
        }
        cx.notify();
    }

    /// ⌘⇧A: move `scope` to the next hand-holding level (skipping Full access until it's allowed).
    pub fn cycle_hand_holding(&mut self, scope: &Scope, cx: &mut Context<Self>) {
        let mut p = self.prefs_in(scope);
        let all = HandHolding::ALL;
        let i = all.iter().position(|h| *h == p.hand_holding).unwrap_or(0);
        let mut next = all[(i + 1) % all.len()];
        if next == HandHolding::FullAccess && !self.settings.permissions.full_access_unlocked {
            next = all[0];
        }
        p.hand_holding = next;
        self.set_prefs_in(scope, p, cx);
    }

    /// Thread `id`'s session said which effort levels `model` offers (they can change with the
    /// model: OpenCode 2's do) and the one it's on. The model's levels are those from now on; a
    /// thread on an effort the model doesn't have takes the session's (its default, mostly).
    fn model_efforts(
        &mut self,
        id: &str,
        model: &str,
        offered: Vec<Effort>,
        effort: Option<Effort>,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.thread(id) else { return };
        let (agent, on_model, current) = (
            t.agent.clone(),
            t.model
                .as_deref()
                .is_none_or(|m| crate::composer::same_model(m, model)),
            t.effort,
        );
        if let Some(Ok(info)) = self.acp_info.get_mut(&agent.key())
            && let Some(m) = info
                .models
                .iter_mut()
                .find(|m| crate::composer::same_model(&m.id, model))
        {
            m.efforts = offered.clone();
        }
        if on_model
            && current != Effort::Off
            && !offered.contains(&current)
            && let Some(e) = effort.filter(|e| offered.contains(e))
        {
            self.mutate_thread(id, cx, |t| t.effort = e);
        }
    }

    /// A provider's model that's used when none is named goes first, as `composer::default_model`
    /// takes the first: the default model set for it (by the user, or by Start free), and for
    /// OpenRouter, whose own list often starts with a paid model, a free one that can call tools,
    /// so nothing is spent on a model nobody picked.
    fn picked_first(&self, provider: &str, models: &mut Vec<ModelInfo>) {
        let general = &self.settings.general;
        let default = (general.default_agent == AgentId::Direct(provider.into()).key())
            .then_some(general.default_model.as_deref())
            .flatten()
            .and_then(|m| models.iter().position(|x| x.id == m));
        let free = || {
            (provider == crate::setup::OPENROUTER)
                .then(|| {
                    models.iter().position(|m| {
                        m.id.ends_with(":free")
                            && m.caps.as_ref().is_none_or(|c| c.tools != Some(false))
                    })
                })
                .flatten()
        };
        if let Some(at) = default.or_else(free) {
            let m = models.remove(at);
            models.insert(0, m);
        }
    }

    /// Models for an agent: live data for local servers, catalog otherwise.
    pub fn models_for(&self, agent: &AgentId) -> Vec<ModelInfo> {
        // A custom endpoint's own list, then the ids typed for it.
        if let AgentId::Direct(p) = agent
            && trek_core::custom_endpoint::is_custom_id(p)
        {
            let listed = self.direct_models.get(p).cloned().unwrap_or_default();
            return self.with_typed_models(p, listed);
        }
        if let AgentId::Direct(p) = agent {
            if let Some(models) = self.direct_models.get(p) {
                if !models.is_empty() {
                    let mut models = models.clone();
                    self.picked_first(p, &mut models);
                    return models;
                }
            }
            if let Some(found) = self.agents.iter().find(|a| &a.agent == agent) {
                if !found.models.is_empty() {
                    return found
                        .models
                        .iter()
                        .map(|m| ModelInfo {
                            id: m.clone(),
                            name: m.clone(),
                            efforts: vec![],
                            tier: 0,
                            fast: None,
                            context: None,
                            caps: None,
                            about: None,
                            older: false,
                        })
                        .collect();
                }
            }
            return match p.as_str() {
                "anthropic" => catalog::default_models(&AgentId::ClaudeCode),
                "openai" => catalog::default_models(&AgentId::Codex),
                _ => catalog::default_models(agent),
            };
        }
        if *agent == AgentId::Codex && !self.codex_models.is_empty() {
            return self.codex_models.clone();
        }
        if let Some(Ok(info)) = self.acp_info.get(&agent.key()) {
            if !info.models.is_empty() {
                return info.models.clone();
            }
        }
        if *agent == AgentId::ClaudeCode {
            if let Some(st) = self
                .agent_status
                .get(&agent.key())
                .filter(|s| !s.models.is_empty())
            {
                return st.models.clone();
            }
        }
        catalog::default_models(agent)
    }

    /// The older models `agent` runs though its own list leaves them out: Claude Code's
    /// (`catalog::older_claude_models`), once it has said what it lists. Only the model menu offers
    /// them: everything that picks from `models_for` (defaults, sub-agents, Consult, bots, what a
    /// phone or another computer is sent) goes on without them. Codex's and Anthropic's own lists
    /// have their older models in them, marked.
    pub fn older_models_for(&self, agent: &AgentId) -> Vec<ModelInfo> {
        if *agent != AgentId::ClaudeCode {
            return vec![];
        }
        self.agent_status
            .get(&agent.key())
            .map(|s| catalog::older_claude_models(&s.models))
            .unwrap_or_default()
    }

    /// `models_for`, and `chosen` with them when it's a Claude model Claude Code doesn't list: what
    /// its name, its efforts and its fast mode are looked up in, and where it has its tick.
    pub fn models_with(&self, agent: &AgentId, chosen: Option<&str>) -> Vec<ModelInfo> {
        with_chosen(agent, self.models_for(agent), chosen)
    }

    /// The model a thread of `agent` runs on when nobody names one: the agent's default
    /// (`composer::default_model`). OpenCode has none that's safe to assume, as the first it lists
    /// may be a paid one: it's the user's choice in Trek (the default for new threads, else the
    /// last they picked), then the one in their own OpenCode config, then a free one whose terms
    /// were read (`opencode_free::start_on`). `None`: the user chooses.
    pub fn default_model_for(&self, agent: &AgentId) -> Option<ModelInfo> {
        let models = self.models_for(agent);
        if *agent != AgentId::OpenCode {
            return crate::composer::default_model(&models).cloned();
        }
        let general = &self.settings.general;
        let default = (general.default_agent == agent.key())
            .then_some(general.default_model.as_deref())
            .flatten();
        let own = trek_agents::opencode_free::own_model();
        let chosen = [default, general.opencode_model.as_deref(), own.as_deref()];
        let id = trek_agents::opencode_free::start_on(&chosen, &models)?;
        let listed = models.into_iter().find(|m| m.id == id);
        Some(listed.unwrap_or_else(|| ModelInfo::new(&id, &id, 0, &[])))
    }

    /// `default_model_for`, where a message from `scope` runs: another machine says its own.
    pub fn default_model_in(&self, scope: &Scope, agent: &AgentId) -> Option<ModelInfo> {
        let Some(machine) = self.machine_in(scope) else {
            return self.default_model_for(agent);
        };
        let models = machine.models_for(agent).unwrap_or_default();
        if *agent != AgentId::OpenCode {
            return crate::composer::default_model(&models).cloned();
        }
        let there = machine.agents.iter().find(|a| a.key == agent.key())?;
        let id = there.default_model.as_deref()?;
        if models.is_empty() {
            return Some(ModelInfo::new(id, id, 0, &[]));
        }
        models.into_iter().find(|m| m.id == id)
    }

    /// The user picked `model` for `agent` by hand: what OpenCode runs on where none is named.
    pub fn chose_model(&mut self, agent: &AgentId, model: &str, cx: &mut Context<Self>) {
        let kept = &mut self.settings.general.opencode_model;
        if *agent == AgentId::OpenCode && kept.as_deref() != Some(model) {
            *kept = Some(model.to_string());
            self.save_settings(cx);
        }
    }

    /// `prefs` with OpenCode's model named when nobody did, so the thread says what it runs on.
    pub(crate) fn with_opencode_model(&self, mut prefs: Prefs) -> Prefs {
        if prefs.agent == AgentId::OpenCode && prefs.model.is_none() {
            prefs.model = self.default_model_for(&prefs.agent).map(|m| m.id);
        }
        prefs
    }

    /// The art behind the window's chrome, when it goes there ("Sidebar" in Settings, and
    /// always for ASCII art: `backgrounds::placement`).
    pub fn backdrop(&self) -> Option<(String, f32)> {
        let a = &self.settings.appearance;
        (crate::backgrounds::placement(a) == trek_core::settings::BackgroundPlacement::Everywhere)
            .then(|| a.background.clone().map(|b| (b, a.background_dim)))
            .flatten()
    }

    /// The new thread `scope` shows has the user's art straight behind it, so what lies on the
    /// chat pane itself (the composer's chips, the line under it) needs a ground of its own
    /// (`composer::look::ground`). Only the main window's chat pane draws any (the Editor's and
    /// the side chat's stay plain), and a thread's grey text is held by its art's scrim
    /// (`backgrounds::chat_pane_art`).
    pub fn draft_on_art(&self, scope: &Scope) -> bool {
        let a = &self.settings.appearance;
        a.background.is_some()
            && crate::backgrounds::placement(a)
                != trek_core::settings::BackgroundPlacement::Everywhere
            && *scope == Scope::Main
            && self.is_draft_in(scope)
            && !self.is_study_in(scope)
    }

    /// Liquid glass's tint, when it's on and no window-wide image covers the desktop (and the
    /// system allows it: macOS isn't set to Reduce transparency; Windows has the system backdrop, with
    /// Transparency effects on).
    pub fn glass(&self) -> Option<f32> {
        self.glass_unless(
            !cfg!(any(test, feature = "test-support")) && crate::system::reduce_transparency(),
        )
    }

    /// Say whether something GPUI draws is up that the panel's native views would otherwise cover.
    pub fn set_overlay_open(&mut self, open: bool, cx: &mut gpui_kit::Context<Self>) {
        if self.overlay_open != open {
            self.overlay_open = open;
            cx.notify();
        }
    }

    /// `glass`, given whether the system asks for less transparency (macOS's Reduce transparency;
    /// Windows 10, or 11 with Transparency effects off or a contrast theme on:
    /// `winlook::glass_available`): then the
    /// window stays opaque.
    pub fn glass_unless(&self, reduced: bool) -> Option<f32> {
        if self.backdrop().is_some() || reduced {
            return None;
        }
        self.settings.appearance.glass_tint()
    }

    /// The window's chrome is see-through: over the backdrop image, or the desktop through glass.
    pub fn see_through(&self) -> bool {
        self.backdrop().is_some() || self.glass().is_some()
    }

    /// `trek://` links ride a channel out of the platform's open-URL callback, which has no
    /// App context — they drain here on the workspace's lifetime.
    pub fn hear_deep_links(&mut self, rx: async_channel::Receiver<String>, cx: &mut Context<Self>) {
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            while let Ok(url) = rx.recv().await {
                let _ = cx.update(|cx| crate::deep_link::open(&url, cx));
            }
        })
        .detach();
    }

    /// ⌥⌘E and the title bar's switch: Agents ⇄ Editor (`set_mode`).
    pub fn toggle_ide(&mut self, cx: &mut Context<Self>) {
        let mode = if self.ide() {
            Mode::Agents
        } else {
            Mode::Editor
        };
        self.set_mode(mode, cx);
    }

    /// Pick the folder the IDE's file tree roots at.
    pub fn set_ide_root(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.move_ide_root(Some(path.clone()));
        self.look_at_setup_on_screen(true, cx);
        self.settings
            .ide
            .remember_folder(&path.display().to_string());
        let _ = self.settings.save();
        cx.notify();
    }

    /// "Open Folder…" on the IDE's welcome screen.
    pub fn open_ide_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("open-folder").into()),
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| this.set_ide_root(path, cx));
                }
            }
        });
        self.keep(task);
    }

    /// "Open File…" on the welcome screen: a loose file, not part of a folder.
    pub fn open_ide_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("open-file").into()),
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| this.open_editor(path, None, cx));
                }
            }
        });
        self.keep(task);
    }

    /// The language server programs looked for and not found on PATH (`lsp_client::Servers`).
    pub fn lsp_missing(&self) -> &[&'static str] {
        self.lsp_servers.missing()
    }

    /// Note whether a language server's `program` was found (tests have no servers to look for).
    #[cfg(any(test, feature = "test-support"))]
    pub fn note_lsp_found(&mut self, program: &'static str, found: bool) {
        self.lsp_servers.note_found(program, found);
    }

    /// The language server for a file's grammar, spawning it on first use. Rooted at the IDE
    /// folder (or the file's git root when opened outside one).
    pub fn lsp_for(&mut self, path: &Path, lang: &str) -> Option<Arc<crate::lsp_client::Client>> {
        if cfg!(any(test, feature = "test-support")) {
            return None;
        }
        let root = self
            .ide_root
            .clone()
            .unwrap_or_else(|| trek_core::store::project_root(path));
        self.lsp_servers.get_or_start(root, lang)
    }

    /// A file opened in the editor — remember it for the welcome screen.
    pub fn ide_file_seen(&mut self, path: &Path) {
        self.settings.ide.remember_file(&path.display().to_string());
        let _ = self.settings.save();
    }

    /// Open `path` in the main window's editor; `line` puts the caret there (Explorer,
    /// `trek://edit` deep links).
    pub fn open_editor(&mut self, path: PathBuf, line: Option<u32>, cx: &mut Context<Self>) {
        cx.emit(WorkspaceEvent::OpenEditor {
            path,
            line,
            preview: false,
        });
    }

    /// A single click in the editor's Explorer: open `path` in the preview tab.
    pub fn preview_editor(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        cx.emit(WorkspaceEvent::OpenEditor {
            path,
            line: None,
            preview: true,
        });
    }

    /// Working directory for whatever is on screen: the thread's folder or the draft's project.
    pub fn current_cwd(&self) -> Option<PathBuf> {
        match &self.route {
            Route::Thread(id) => self.thread(id).and_then(|t| t.cwd.clone()),
            Route::Draft { project } => project.clone(),
            // The folder of the thread or draft it was opened from, while the file is in it (so the
            // Explorer the file was clicked in, and a new shell, stay there); else its project's.
            Route::Editor { path } => {
                let from = match &self.editor_back {
                    Some(Route::Thread(id)) => self.thread(id).and_then(|t| t.cwd.clone()),
                    Some(Route::Draft { project }) => project.clone(),
                    _ => None,
                };
                from.filter(|d| path.starts_with(d))
                    .or_else(|| path.parent().map(trek_core::store::project_root))
            }
            _ => None,
        }
    }

    /// Copy a user-picked image into Trek's data folder and use it as the background.
    pub fn set_background_image(&mut self, src: PathBuf, cx: &mut Context<Self>) {
        let dir = trek_core::paths::data_dir().join("backgrounds");
        let _ = std::fs::create_dir_all(&dir);
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "background".into());
        let dest = dir.join(name);
        match std::fs::copy(&src, &dest) {
            Ok(_) => {
                self.settings.appearance.background = Some(dest.display().to_string());
                self.save_settings(cx);
            }
            Err(e) => cx.emit(WorkspaceEvent::Failure {
                message: t!("background-not-used", error = e.to_string()),
            }),
        }
    }

    pub fn pick_background_image(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("background-use").into()),
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(p) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| this.set_background_image(p, cx));
                }
            }
        });
        self.keep(task);
    }

    /// Start a side chat next to `parent` (or the current draft's project). Hidden from the sidebar.
    pub fn create_side_chat(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let mut p = self.prefs();
        p.hand_holding = HandHolding::Supervised;
        self.create_side_chat_with(p, cx)
    }

    /// `create_side_chat`, with the agent, model, effort and access picked for it.
    pub fn create_side_chat_with(&mut self, p: Prefs, cx: &mut Context<Self>) -> Option<String> {
        let cwd = self.current_cwd();
        let parent = match &self.route {
            Route::Thread(id) => id.clone(),
            _ => "draft".into(),
        };
        // Same project as its thread, and the same folder (a worktree, maybe).
        let project = self
            .current_thread()
            .and_then(|t| self.project_dir(t))
            .or_else(|| cwd.clone().filter(|c| !trek_core::paths::is_chat_dir(c)));
        self.side_chat_beside(parent, cwd, project, p, cx)
    }

    /// A side chat of `parent` (a thread's id, or `"draft"`), in `project` and working in `cwd`.
    pub(crate) fn side_chat_beside(
        &mut self,
        parent: String,
        cwd: Option<PathBuf>,
        project: Option<PathBuf>,
        p: Prefs,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        // Beside a bot's thread or one of Muse's, on an agent that keeps to what it's given.
        let mut p = p;
        if self.held_from(&parent, &p.agent).is_some()
            && let Some(t) = self.thread(&parent)
        {
            (p.agent, p.model, p.account) = (t.agent.clone(), t.model.clone(), t.account.clone());
        }
        let account = self.account_on(&p.agent, p.account.clone());
        // Beside one of Muse's, it's Muse's too, and held as far.
        let level = self.level_for(Some(&parent), p.hand_holding);
        let mut t = self
            .store
            .create_thread(project.as_deref(), p.agent, p.model, p.effort, level)
            .ok()?;
        t.cwd = cwd;
        t.account = account;
        t.title = "Side chat".into();
        (t.from_muse, t.muse_allowed) = self.muse_passes_on(&parent);
        t.side_of = Some(parent);
        let _ = self.store.save_thread(&t);
        let id = t.id.clone();
        self.threads.push(t);
        self.threads_gen += 1;
        self.live.entry(id.clone()).or_default().loaded = true;
        cx.notify();
        Some(id)
    }

    /// The cloud providers with a key in the environment or the Keychain, as last read
    /// when the agents were looked for, off the main thread: this runs while drawing, and each key
    /// is a call to the system's secret store, which can take seconds to answer.
    pub fn keyed_providers(&self) -> Vec<&'static str> {
        self.keyed_providers.clone()
    }

    /// Provider `id` has a key now: turn it on and list its models.
    pub fn api_key_added(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(p) = catalog::direct_provider(id)
            && !self.keyed_providers.contains(&p.id)
        {
            self.keyed_providers.push(p.id);
        }
        // A look for agents under way may have read the keys before this one was there.
        self.detect_again |= self.detecting;
        if id == "anthropic" {
            // Another key: Anthropic says again whether it needs a workspace.
            self.anthropic_wants_workspace = false;
        }
        if !self.settings.api_providers.iter().any(|p| p == id) {
            self.settings.api_providers.push(id.to_string());
        }
        self.save_settings(cx);
        self.fetch_direct_models(id, cx);
        cx.notify();
    }

    /// Save `key` for API provider `id` in the platform's secret store, turn the provider on and
    /// list its models (Settings › Models and onboarding). The store is written off the main
    /// thread: macOS's can take seconds, and the whole window waited for it.
    pub fn save_api_key(
        &mut self,
        id: &str,
        key: &str,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        let (id, key) = (id.to_string(), key.to_string());
        let write = cx.background_spawn({
            let (id, key) = (id.clone(), key.clone());
            async move { trek_core::settings::secrets::set_api_key(&id, &key) }
        });
        cx.spawn(async move |this, cx| {
            write.await?;
            this.update(cx, |this, cx| {
                this.key_changed(&id);
                this.api_key_added(&id, cx);
                this.check_api_key(&id, &key, cx);
            })
        })
    }

    /// Ask the provider whether the key just saved is valid, with its model list (nothing is
    /// spent). The key stays saved either way; the answer is said beside it and, for a refusal,
    /// in a toast.
    fn check_api_key(&mut self, id: &str, key: &str, cx: &mut Context<Self>) {
        if !trek_core::paths::real_agents() {
            return;
        }
        self.key_checks.insert(id.to_string(), None);
        let (id, key) = (id.to_string(), key.to_string());
        let (tx, rx) = async_channel::bounded(1);
        let asked = id.clone();
        trek_core::runtime().spawn(async move {
            // Read here, not on the main thread: the Keychain can take its time.
            let workspace = (asked == "anthropic")
                .then(trek_core::settings::secrets::anthropic_workspace)
                .flatten();
            let _ = tx
                .send(trek_agents::check_api_key(&asked, &key, workspace.as_deref()).await)
                .await;
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(found) = rx.recv().await {
                let _ = this.update(cx, |this, cx| this.key_checked(&id, found, cx));
            }
        });
        self.keep(task);
        cx.notify();
    }

    /// The provider answered about `id`'s key. Ignored if the key was removed meanwhile.
    pub fn key_checked(&mut self, id: &str, found: trek_agents::KeyCheck, cx: &mut Context<Self>) {
        if !self.key_checks.contains_key(id) {
            return;
        }
        if let trek_agents::KeyCheck::Refused(_) = found {
            let name = catalog::direct_provider(id).map_or(id, |p| p.name);
            cx.emit(WorkspaceEvent::Failure {
                message: t!("key-refused-toast", name = name),
            });
        }
        if let trek_agents::KeyCheck::NeedsWorkspace = found {
            self.anthropic_wants_workspace = true;
            cx.emit(WorkspaceEvent::Failure {
                message: t!("key-needs-workspace-toast"),
            });
        }
        self.key_checks.insert(id.to_string(), Some(found));
        cx.notify();
    }

    /// Listing Anthropic's models said its key needs a workspace. The models are listed at launch,
    /// so a key saved before, or one from the shell, asks for the ID too, not only one just pasted.
    pub fn anthropic_needs_workspace(&mut self, cx: &mut Context<Self>) {
        self.anthropic_wants_workspace = true;
        self.key_checks
            .entry("anthropic".into())
            .or_insert(Some(trek_agents::KeyCheck::NeedsWorkspace));
        cx.notify();
    }

    /// What the last check of provider `id`'s key found, in a few words for beside the key, and
    /// whether it is bad news.
    pub fn key_check_note(&self, id: &str) -> Option<(String, bool)> {
        use trek_agents::KeyCheck;
        let name = catalog::direct_provider(id).map_or(id, |p| p.name);
        let found = self.key_checks.get(id)?;
        let bad = matches!(found, Some(KeyCheck::Refused(_)));
        Some((
            match found {
                None => t!("connections-checking"),
                Some(KeyCheck::Works(0)) => t!("key-works"),
                Some(KeyCheck::Works(n)) => t!("key-works-models", count = *n),
                Some(KeyCheck::Refused(_)) => t!("key-refused", name = name),
                Some(KeyCheck::NeedsWorkspace) => {
                    t!("key-needs-workspace")
                }
                Some(KeyCheck::Unchecked(_)) => t!("key-unchecked"),
            },
            bad,
        ))
    }

    /// Remove provider `id`'s key, off the main thread, and turn it off. A key that is already
    /// gone (removed in Keychain Access) counts as removed. What the store holds under its name
    /// afterwards comes back: a key an earlier copy of Trek saved stays, locked.
    pub fn remove_api_key(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<trek_core::keychain::Lookup>> {
        use trek_core::settings::secrets;
        let id = id.to_string();
        let delete = cx.background_spawn({
            let id = id.clone();
            async move {
                let deleted = secrets::delete_api_key(&id);
                let left = secrets::stored_api_key_lookup(&id);
                if let Err(e) = deleted
                    && matches!(left, trek_core::keychain::Lookup::Found(_))
                {
                    return Err(e);
                }
                if id == "anthropic" {
                    let _ = secrets::delete_anthropic_workspace();
                }
                // Still there from the shell's environment: the provider stays offered.
                Ok((left, secrets::api_key(&id).is_some()))
            }
        });
        cx.spawn(async move |this, cx| {
            let (left, from_env) = delete.await?;
            this.update(cx, |this, cx| {
                this.key_changed(&id);
                if !from_env {
                    this.keyed_providers.retain(|p| *p != id);
                }
                this.detect_again |= this.detecting;
                this.settings.api_providers.retain(|p| *p != id);
                this.direct_models.remove(&id);
                this.key_checks.remove(&id);
                if id == "anthropic" && !from_env {
                    this.anthropic_wants_workspace = false;
                }
                this.save_settings(cx);
            })?;
            Ok(left)
        })
    }

    /// Save Anthropic's workspace id and ask again, so an organization key can be checked.
    pub fn save_anthropic_workspace(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        use trek_core::settings::secrets;
        let id = id.to_string();
        self.change_anthropic_workspace(move || secrets::set_anthropic_workspace(&id), cx)
    }

    /// Remove Anthropic's workspace id and ask again: an organization key needs one still.
    pub fn remove_anthropic_workspace(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        use trek_core::settings::secrets;
        self.change_anthropic_workspace(secrets::delete_anthropic_workspace, cx)
    }

    /// Make `change` to the saved workspace id, off the main thread, then ask Anthropic about the
    /// key again.
    fn change_anthropic_workspace(
        &mut self,
        change: impl FnOnce() -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        let write = cx.background_spawn(async move {
            change()?;
            anyhow::Ok(trek_core::settings::secrets::api_key("anthropic"))
        });
        cx.spawn(async move |this, cx| {
            let key = write.await?;
            this.update(cx, |this, cx| {
                if let Some(key) = key {
                    this.check_api_key("anthropic", &key, cx);
                }
                cx.notify();
            })
        })
    }

    /// The agents that can answer now: installed and signed in, a provider with a key, a local
    /// server with models. Empty when none can.
    pub fn ready_agents_found(&self) -> Vec<AgentId> {
        let mut out: Vec<AgentId> = self
            .agents
            .iter()
            .filter(|a| a.availability == Availability::Ready)
            .filter(|a| match &a.agent {
                AgentId::ClaudeCode | AgentId::Codex => true,
                // A server that had no models when it was looked for, and has some now (the model
                // menu asked it again), is pickable too.
                AgentId::Direct(p) => {
                    !a.models.is_empty() || self.direct_models.get(p).is_some_and(|m| !m.is_empty())
                }
                // ACP agents are pickable once probed and signed in.
                other => self
                    .acp_info
                    .get(&other.key())
                    .is_some_and(|i| i.as_ref().is_ok_and(|i| !i.needs_auth)),
            })
            .map(|a| a.agent.clone())
            .collect();
        for p in &self.settings.api_providers {
            let id = AgentId::Direct(p.clone());
            if !out.contains(&id) {
                out.push(id);
            }
        }
        for p in self.keyed_providers() {
            let id = AgentId::Direct(p.to_string());
            if !out.contains(&id) {
                out.push(id);
            }
        }
        // An endpoint the user added is offered once there's a model to pick on it.
        for e in &self.settings.custom_endpoints {
            let id = AgentId::Direct(e.id.clone());
            if !out.contains(&id)
                && catalog::direct_provider(&e.id).is_some()
                && !self.models_for(&id).is_empty()
            {
                out.push(id);
            }
        }
        if self.mock_agent {
            out.push(AgentId::Direct(catalog::MOCK_PROVIDER.into()));
            out.push(AgentId::Direct(catalog::MOCK_RELAY_PROVIDER.into()));
        }
        out.retain(|a| !self.settings.disabled_agents.contains(&a.key()));
        if self.free_unfinished {
            out.retain(|a| *a != crate::setup::free_agent());
        }
        out
    }

    /// The agents the user can pick: those found ready (`ready_agents_found`), or Claude Code
    /// when none is, so there's always one to name.
    pub fn ready_agents(&self) -> Vec<AgentId> {
        let mut out = self.ready_agents_found();
        if out.is_empty() {
            out.push(AgentId::ClaudeCode);
        }
        out
    }

    /// `ready_agents`, with Grok Build once (`second_grok_build`): what to choose from. What's
    /// already on the one left out keeps working, so whether an agent can run is `ready_agents`'
    /// to say.
    pub fn offered_agents(&self) -> Vec<AgentId> {
        let mut out = self.ready_agents();
        out.retain(|a| !self.second_grok_build(a));
        out
    }

    /// What the model menu's rail lists: the agents the user can pick (`ready_agents`), and a
    /// local model server that's running with no models yet (Ollama before its first `pull`).
    /// That one has nothing to pick, but leaving it off the rail left a user who'd just installed
    /// Ollama with no sign that Trek had seen it; its panel says how to get a model.
    pub fn picker_agents(&self) -> Vec<AgentId> {
        let mut out = self.ready_agents();
        for a in &self.agents {
            if matches!(&a.agent, AgentId::Direct(p) if catalog::is_local_provider(p))
                && a.availability == Availability::Ready
                && !out.contains(&a.agent)
                && !self.settings.disabled_agents.contains(&a.agent.key())
            {
                out.push(a.agent.clone());
            }
        }
        out.retain(|a| !self.shadowed_by_cli(a));
        out
    }

    /// A registry agent whose maker's own CLI is installed too (`registry::same_maker_cli`): the
    /// registry's Google Antigravity beside Antigravity CLI, which offers the same account more
    /// models. Settings and the model menu show the CLI alone; the registry one still runs a
    /// thread already on it, and is the one shown when the CLI isn't installed.
    ///
    /// And Grok Build's second id (`second_grok_build`).
    pub fn shadowed_by_cli(&self, agent: &AgentId) -> bool {
        if grok_build::is(agent) {
            return self.second_grok_build(agent);
        }
        let AgentId::Acp(id) = agent else {
            return false;
        };
        trek_core::registry::same_maker_cli(id).is_some_and(|cli| {
            self.agents
                .iter()
                .any(|a| a.agent == cli && a.availability != Availability::NotInstalled)
        })
    }

    /// Whether the local model server `provider` (`ollama`, `lmstudio`, `llamacpp`) answered when
    /// agents were last looked for.
    pub fn local_server_running(&self, provider: &str) -> bool {
        self.agents.iter().any(|a| {
            a.agent == AgentId::Direct(provider.to_string())
                && a.availability == Availability::Ready
        })
    }

    /// Why `agent` can't be put in plan mode, when what it reported says it has none: said in the
    /// composer before a message goes, not after (`None`: it has one, or isn't known not to).
    pub fn plan_unavailable(&self, agent: &AgentId) -> Option<String> {
        let reported = self.acp_info.get(&agent.key())?.as_ref().ok()?;
        (reported.plan == Some(false))
            .then(|| t!("plan-mode-missing", agent = agent.display_name()))
    }

    /// Agents the model menu can't offer, and why, so it can say so and point at Settings: signed
    /// out, a local server that isn't running, and (only when nothing else is ready, so a user who
    /// never installed Codex isn't reminded of it) not installed.
    pub fn unready_agents(&self) -> Vec<(AgentId, String, Unready)> {
        let ready = self.ready_agents();
        let nothing_works = ready.iter().all(|a| {
            self.agents
                .iter()
                .find(|d| d.agent == *a)
                .is_some_and(|d| d.availability != Availability::Ready)
        });
        let mut out = Vec::new();
        for d in &self.agents {
            if ready.contains(&d.agent)
                || self.settings.disabled_agents.contains(&d.agent.key())
                || self.shadowed_by_cli(&d.agent)
            {
                continue;
            }
            let why = match d.availability {
                Availability::NeedsLogin => Unready::SignedOut,
                Availability::Offline => Unready::NotRunning,
                Availability::NotInstalled if nothing_works => Unready::NotInstalled,
                Availability::NotInstalled => continue,
                // Installed, but its login lapsed (found when it was probed).
                Availability::Ready
                    if self
                        .acp_info
                        .get(&d.agent.key())
                        .is_some_and(|i| i.as_ref().is_ok_and(|i| i.needs_auth)) =>
                {
                    Unready::SignedOut
                }
                Availability::Ready => continue,
            };
            out.push((d.agent.clone(), d.name.clone(), why));
        }
        out
    }

    // ---------- sending ----------

    pub fn send(&mut self, text: String, images: Vec<PathBuf>, cx: &mut Context<Self>) {
        let text = text.trim().to_string();
        if text.is_empty() && images.is_empty() {
            return;
        }
        // Trek's own commands are answered in a draft too, without starting a thread for them.
        if matches!(self.route, Route::Draft { .. } | Route::Study) {
            if let Some(reply) = self.run_builtin_command(None, &text, cx) {
                if !reply.is_empty() {
                    cx.emit(WorkspaceEvent::Toast {
                        message: reply.shown().replace("**", "").replace('`', ""),
                        undo: None,
                    });
                }
                return;
            }
        }
        let id = match self.route.clone() {
            Route::Thread(id) => id,
            Route::Draft { project } => {
                let prefs = self.draft_prefs.clone();
                let draft_of = project.clone();
                let Some(id) = self.start_thread(project, prefs, &text, &images, cx) else {
                    return;
                };
                if let Some(project) = &draft_of {
                    self.draft_picks.remove(project);
                }
                // The draft's tab becomes the thread's.
                self.open_tab(&id);
                let route = Route::Thread(id.clone());
                if self.split_follow(&route) {
                    self.save_split(cx);
                }
                self.route = route;
                self.draft_became = Some(id.clone());
                id
            }
            // Study's composer starts a session of the kind chosen on the screen.
            Route::Study => {
                let kind = self.study.kind;
                let picked = std::mem::take(&mut self.study.picked);
                return self.start_study_with(kind, text, None, images, picked, cx);
            }
            _ => return,
        };
        self.send_to(&id, text, images, cx);
    }

    /// Make a new thread for a first message: in `project` (none: a folder of its own), with
    /// `prefs`, in a worktree when they ask for one, on the session warmed up while it was typed
    /// if that still fits. Puts it nowhere on screen (the harness's draft and the editor's AI side
    /// bar each do that their own way) and sends nothing. `None` when it couldn't be made (said in
    /// a toast; the message goes back to the composer).
    pub fn start_thread(
        &mut self,
        project: Option<PathBuf>,
        prefs: Prefs,
        text: &str,
        images: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Option<String> {
        self.start_thread_with(project, prefs, text, images, |_| {}, cx)
    }

    /// `start_thread`, with `shape` adjusting the thread before it's first saved (the editor's
    /// chats are marked so).
    pub fn start_thread_with(
        &mut self,
        project: Option<PathBuf>,
        prefs: Prefs,
        text: &str,
        images: &[PathBuf],
        shape: impl FnOnce(&mut Thread),
        cx: &mut Context<Self>,
    ) -> Option<String> {
        match self.make_thread(project, prefs, text, true, shape, cx) {
            Ok(id) => {
                crate::privacy::count_action("thread-started");
                Some(id)
            }
            Err(e) => {
                cx.emit(WorkspaceEvent::Toast {
                    message: e.said().shown().into_owned(),
                    undo: None,
                });
                // The message goes back to the composer (which let go of it as it was sent).
                cx.emit(WorkspaceEvent::InsertIntoComposer(text.to_string()));
                for image in images {
                    cx.emit(WorkspaceEvent::AttachImage(image.clone()));
                }
                None
            }
        }
    }

    /// `start_thread`'s work, saying what went wrong rather than showing it. `warm`: the session
    /// warmed up while the user typed may be the thread's (an agent's thread leaves it for the
    /// user's draft). `shape` adjusts the thread before it's first saved.
    pub fn make_thread(
        &mut self,
        project: Option<PathBuf>,
        prefs: Prefs,
        text: &str,
        warm: bool,
        shape: impl FnOnce(&mut Thread),
        cx: &mut Context<Self>,
    ) -> Result<String, MakeThreadError> {
        // Its title and branch come from the first message: never what an agent was given in
        // secret (another agent's brief for it may have it).
        let secrets = trek_core::session_secrets::known();
        let clean = trek_core::session_secrets::scrub(text, &secrets);
        let text = clean.as_ref();
        // No project: the thread gets a folder of its own to work in, and belongs to none.
        let chat = project.is_none();
        let cwd = match project {
            Some(cwd) => cwd,
            // The one made while the message was typed, which its session is already in.
            None => match std::mem::take(&mut self.spare_chat) {
                SpareChat::Ready(dir) if warm && dir.is_dir() => dir,
                other => {
                    self.spare_chat = other;
                    trek_core::paths::new_chat_dir()
                        .map_err(|e| MakeThreadError::Folder(e.to_string()))?
                }
            },
        };
        let p = self.with_opencode_model(prefs);
        // A worktree of its own: its branch and folder are picked now, and it's made in
        // the background while the message waits. Other threads' worktrees are taken,
        // made yet or not.
        let taken: Vec<_> = self
            .threads
            .iter()
            .filter_map(|t| t.worktree.clone())
            .collect();
        // A bot's is named for what it's asked, not for who it is.
        let hint = trek_core::bots::TrekBot::asked(text);
        let planned = match (p.worktree && !chat).then(|| {
            trek_core::worktree::plan(&trek_core::worktree::worktrees_dir(), &cwd, hint, &taken)
        }) {
            Some(Err(e)) => return Err(MakeThreadError::Worktree(e.to_string())),
            Some(Ok(wt)) => Some(wt),
            None => None,
        };
        let key = self.draft_key_with(&p, &cwd);
        let made = self.store.create_thread(
            (!chat).then_some(cwd.as_path()),
            p.agent,
            p.model,
            p.effort,
            p.hand_holding,
        );
        let mut thread = match made {
            Ok(thread) => thread,
            Err(e) => {
                // The folder waits for the next try, or goes with the session.
                if chat && self.spare_chat == SpareChat::None {
                    self.spare_chat = SpareChat::Ready(cwd);
                }
                return Err(MakeThreadError::Create(e.to_string()));
            }
        };
        thread.account = key.8.clone();
        thread.title = trek_core::import_title(text);
        if chat {
            thread.cwd = Some(cwd.clone());
        }
        if let Some(wt) = &planned {
            thread.cwd = Some(wt.path.clone());
            thread.worktree = Some(wt.clone());
        }
        shape(&mut thread);
        let _ = self.store.save_thread(&thread);
        let id = thread.id.clone();
        self.reload(cx);
        let live = self.live.entry(id.clone()).or_default();
        live.loaded = true;
        live.plan = p.plan;
        live.fast = p.fast;
        match planned {
            Some(wt) => self.make_worktree(&id, cwd, wt, cx),
            None if !warm => {}
            // Use the session that was started while the message was being typed, if it still fits.
            None => match self.warm.take() {
                // One that has ended (it couldn't start, say) would only fail the message with
                // what went wrong then.
                Some((k, handle, _)) if k == key && !handle.commands.is_closed() => {
                    // A new session, given the project notes the key says.
                    let notes = k.7.filter(|_| {
                        !self
                            .thread(&id)
                            .is_some_and(|t| trek_agents::notes_in_system_prompt(&t.agent))
                    });
                    self.live.entry(id.clone()).or_default().notes_pending = notes;
                    self.attach(&id, handle, cx);
                    let ipc = self.warm_ipc.take();
                    self.adopt_ipc_session(&id, ipc);
                    // It started with no thread, so with no transcript to search later on.
                    if let Some((path, _)) = self.transcript_log(&id, cx)
                        && let Some(tx) = self.live.get(&id).and_then(|l| l.commands.as_ref())
                    {
                        let _ = tx.try_send(Command::Transcript(path));
                    }
                }
                // It doesn't fit (or there's none): its tools' key goes with it.
                _ => {
                    if let (Some(key), Some(ipc)) = (self.warm_ipc.take(), &self.ipc) {
                        ipc.close_session(&key);
                    }
                }
            },
        }
        Ok(id)
    }

    /// Send from `scope`'s composer: the main window's (which may start a new thread), a thread
    /// window's, or the editor's AI side bar (whose new chat starts a thread without moving the
    /// harness off what it shows).
    pub fn send_in(
        &mut self,
        scope: &Scope,
        text: String,
        images: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        match scope {
            // A pane sends to its own thread, whichever pane has the focus.
            Scope::Main | Scope::Beside if self.split_live().is_some() => {
                if let Some(id) = self.thread_id_in(scope).map(str::to_string) {
                    self.send_to(&id, text, images, cx);
                }
            }
            // A split waiting behind a draft: its right pane isn't on screen to send from.
            Scope::Beside => {}
            // A draft whose project is set to start on another machine starts its thread there.
            Scope::Main => {
                let machine = match &self.route {
                    Route::Draft { project } => self
                        .draft_machine(project.as_deref())
                        .map(|host| (host, project.clone())),
                    _ => None,
                };
                match machine {
                    Some((host, project)) => {
                        self.machine_start_thread(&host, project, text, images, cx)
                    }
                    None => self.send(text, images, cx),
                }
            }
            Scope::Thread(id) => {
                let before = self.route.clone();
                self.send_to(id, text, images, cx);
                // `/new` and friends open a draft in the main window.
                if self.route != before {
                    cx.emit(WorkspaceEvent::ActivateMain);
                }
            }
            Scope::Ide => match self.ide_chat.active_thread().map(str::to_string) {
                Some(id) => self.send_to(&id, text, images, cx),
                None => self.send_ide_draft(text, images, cx),
            },
            Scope::Side => match self.side_chat.active_thread().map(str::to_string) {
                Some(id) => self.send_to(&id, text, images, cx),
                None => self.send_side_draft(text, images, cx),
            },
            // The board knows what it's about, and who does it.
            Scope::Design => cx.emit(WorkspaceEvent::DesignAsked { text, images }),
        }
    }

    /// Send a prompt to a specific thread (main view or a side chat).
    pub fn send_to(
        &mut self,
        id: &str,
        text: String,
        images: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.send_as(id, text, images, None, cx);
    }

    /// `send_to`, saying how a message sent while a turn runs goes: queued for after it, or
    /// steering it now (`None`: as Settings › General has it).
    pub fn send_as(
        &mut self,
        id: &str,
        text: String,
        images: Vec<PathBuf>,
        follow: Option<FollowUp>,
        cx: &mut Context<Self>,
    ) {
        let said = self.own_words.take();
        let own = self.typed_reply || self.from_phone;
        let message = Queued {
            said: said.or_else(|| own.then(trek_core::queue::stamp)),
            ..Queued::new(text, images)
        };
        self.deliver(id, message, follow, true, cx);
    }

    /// `send_as` for the user's own words, or something they pressed that says the same.
    pub fn send_own(
        &mut self,
        id: &str,
        text: String,
        images: Vec<PathBuf>,
        follow: Option<FollowUp>,
        cx: &mut Context<Self>,
    ) {
        self.send_said(id, text, images, follow, trek_core::queue::stamp(), cx);
    }

    /// `send_own` for words written at `said` (`queue::stamp`) that had to wait to go out: a Stop
    /// pressed on the computer meanwhile came after them.
    pub fn send_said(
        &mut self,
        id: &str,
        text: String,
        images: Vec<PathBuf>,
        follow: Option<FollowUp>,
        said: i64,
        cx: &mut Context<Self>,
    ) {
        self.own_words = Some(said);
        self.send_as(id, text, images, follow, cx);
    }

    /// `send_as` for a message that may be another agent's (`Queued::from`). `along`: if it starts
    /// a turn, what agents had sent and was left waiting goes with it (`follow_ups`). Not for one
    /// that comes out of the queue itself: the rest keep their turns.
    fn deliver(
        &mut self,
        id: &str,
        message: Queued,
        follow: Option<FollowUp>,
        along: bool,
        cx: &mut Context<Self>,
    ) {
        let Queued {
            text,
            images,
            from,
            mixed,
            awaited_by,
            planned,
            by_hand,
            went: again,
            held: _,
            said: said_at,
            row: _,
        } = message;
        // The user's own typing, not a message Trek or another agent is sending (`send_typed`).
        let typed = std::mem::take(&mut self.typed_reply);
        let from_phone = std::mem::take(&mut self.from_phone);
        // A retry: the agent gets it, and the transcript gets nothing new.
        let quiet = std::mem::take(&mut self.quiet_prompt);
        // The user asks something anew, in their own words. (Trek's word to go on isn't theirs;
        // the same words are when the user wrote them. What goes again after a limit was asked
        // the first time.)
        let by_user = from.is_none()
            && !trek_core::orchestrate::is_wake(&text)
            && trek_core::bots::muse_control::said_by_muse(&text).is_none();
        let asked_anew = by_user
            && quiet.is_none()
            && !again
            && (said_at.is_some() || !self.goes_on_with(&text));
        // As it's written: on a job or by itself (`team`). Nothing is asked of its agent where
        // there's nothing to send, or Trek answers it.
        let alone = along && asked_anew && lineage::is_users(&text);
        let ours = builtin_command(&text).is_some();
        let empty = text.trim().is_empty() && images.is_empty();
        if !ours && !empty {
            self.team_sent(id, alone);
        }
        // What agents were given in secret stays out of every message, whoever sends it (an
        // agent's brief for a handoff or a new thread, the phone, the user): it would become an
        // item, a recap and the phone's.
        let secrets = trek_core::session_secrets::known();
        let text = match trek_core::session_secrets::scrub(&text, &secrets) {
            std::borrow::Cow::Owned(clean) => clean,
            std::borrow::Cow::Borrowed(_) => text,
        };
        if crate::machines::is_remote(id) {
            let declined = typed
                && follow != Some(FollowUp::Queue)
                && !text.trim().is_empty()
                && self.decline_for_reply(id, cx);
            let follow = if declined {
                Some(FollowUp::Steer)
            } else {
                follow
            };
            return self.machine_send(id, text, images, follow, cx);
        }
        let id = id.to_string();
        let text = text.trim().to_string();
        if text.is_empty() && images.is_empty() {
            return;
        }
        // A card's answer the card marked wrong goes in the learner's question bank.
        if quiet.is_none() {
            self.study_message_sent(&id, &text);
        }
        // Typed while a secret's card is up, it may be the secret: before anything keeps the
        // words (a command's row, a message held or queued), they go back.
        if typed && self.hold_reply_for_secret(&id, &text, &images, cx) {
            return;
        }
        // Its history comes in first (a thread not opened this run, sent to from the phone or by
        // another agent): the message goes after it, rather than be read back in as new when the
        // thread is opened. One read from the agent's files holds the message (below).
        if self.thread(&id).is_some() {
            self.ensure_loaded(&id, cx);
        }
        // The thread's history is still being read from the agent's files, or its worktree is being
        // made or is missing: hold the message until that's sorted (`ensure_loaded`,
        // `worktree_ready` and `run_in_project_folder` send it).
        if self.holds_messages(&id) {
            // Another computer has the thread: the message waits here until it's back.
            if from.is_none() {
                self.carry_refuses(&id, cx);
            }
            // Held for an agent update: sent when it's done (`agent_released`). Follow-ups a
            // failed turn left queued ahead of it aren't.
            if self
                .thread(&id)
                .is_some_and(|t| self.agent_updating(&t.agent.key()))
                && !self.agent_updates.held.contains_key(&id)
            {
                let left = if self.stale_queue(&id) && !self.holds_queue(&id) {
                    self.queued(&id)
                } else {
                    0
                };
                self.agent_updates.held.insert(id.clone(), left);
            }
            let held = Queued {
                text,
                images,
                from,
                mixed,
                awaited_by,
                planned,
                by_hand,
                went: false,
                held: false,
                said: said_at,
                row: None,
            };
            self.queue_push(&id, held, cx);
            return;
        }
        if let Some(reply) = self.run_builtin_command(Some(&id), &text, cx) {
            if reply.is_empty() {
                return;
            }
            let live = self.live.entry(id.clone()).or_default();
            live.items.push(Item::User {
                text: text.clone(),
                images: vec![],
                at: Some(now_ms()),
                resume: None,
                aside: true,
            });
            live.items.push(Item::Notice { text: reply });
            live.revision += 1;
            self.persist_items(&id, cx);
            cx.notify();
            return;
        }
        if ours {
            self.team_sent(&id, alone);
        }
        // The agent is waiting on a question: what the user types is their answer, in their own words.
        let question = self
            .live
            .get(&id)
            .and_then(|l| l.permissions.first())
            .filter(|_| quiet.is_none())
            .and_then(|p| match &p.prompt {
                Some(trek_agents::Prompt::Questions(q)) => Some((p.request_id.clone(), q.clone())),
                _ => None,
            });
        if let Some((request_id, questions)) = question {
            if let Some(at) = said_at {
                self.background_use.update(cx, |b, _| b.hand_back(&id, at));
            }
            let picks = self
                .live
                .get(&id)
                .map(|l| l.picks.clone())
                .unwrap_or_default();
            let picked = |i: usize| {
                picks
                    .get(&(request_id.clone(), i))
                    .filter(|v| !v.is_empty())
                    .map(|v| v.join(", "))
            };
            let (answers, secret) = typed_answers(&questions, picked, &text);
            if let Some(live) = self.live.get_mut(&id) {
                // A secret (a token, a password) goes to the agent and nowhere else.
                live.items.push(if secret {
                    Item::Notice {
                        text: said!("notice-private-answer"),
                    }
                } else {
                    Item::User {
                        text,
                        images: vec![],
                        at: Some(now_ms()),
                        resume: None,
                        aside: true,
                    }
                });
            }
            self.send_answers(&id, &request_id, answers, cx);
            self.persist_items(&id, cx);
            return;
        }
        // Waiting on an approval or a plan, what the user types is their "no" and their reason, and
        // goes now whatever the default: queued, it would wait on the very card it answers. Only
        // the queue key, on purpose, leaves the card up and holds the words for after the turn.
        let declined = typed && follow != Some(FollowUp::Queue) && self.decline_for_reply(&id, cx);
        let follow = if declined {
            Some(FollowUp::Steer)
        } else {
            follow
        };
        // Queue mode: hold follow-ups until the running turn finishes (see `apply_events`).
        let running = self
            .live
            .get(&id)
            .is_some_and(|l| l.turn_started.is_some() && l.commands.is_some());
        // Paused at a usage limit: it goes when the limit resets.
        let message = Queued {
            text,
            images,
            from,
            mixed,
            awaited_by,
            planned,
            by_hand,
            went: false,
            held: false,
            said: said_at,
            row: None,
        };
        let message = match running {
            false => match self.send_while_paused(&id, message, cx) {
                Some(message) => message,
                None => return,
            },
            true => message,
        };
        if running && follow.unwrap_or(self.settings.general.follow_up) == FollowUp::Queue {
            self.queue_push(&id, message, cx);
            return;
        }
        // Its folder was moved or deleted: no agent can start there (each said "No such file or
        // directory", as if it weren't installed). The message stays, and the turn fails saying so.
        let gone = (!running).then(|| self.folder_gone(&id)).flatten();
        let waited = (along && !running && gone.is_none())
            .then(|| self.takes_along(&id, &message))
            .flatten();
        // What the turn is made of, should its agent never get it.
        let mut said: Vec<Queued> = waited.iter().cloned().collect();
        said.push(message.clone());
        let awaits: Vec<String> = said.iter().flat_map(|q| q.awaited_by.clone()).collect();
        for by in &awaits {
            self.await_reply(&id, by);
        }
        let Queued {
            text,
            images,
            from: sender,
            ..
        } = message;
        // The user carries on with the agent, which may use the computer again: from now, not
        // while what they wrote waited for the turn before to end.
        if let Some(at) = said_at.filter(|_| by_user) {
            self.background_use.update(cx, |b, _| b.hand_back(&id, at));
        }
        let resume = self.resume_point(&id);
        // Where the session stands isn't known yet (an imported thread, or one an older Trek
        // kept): it's read from the agent's files before the message goes, or a rewind to it
        // couldn't take the agent's own session back.
        let find_point = match (&resume, self.thread(&id)) {
            (
                Some(ResumePoint {
                    session,
                    after: None,
                }),
                Some(t),
            ) if !running
                && t.reopen.is_none()
                && trek_agents::resumes_partway(&t.agent, t.model.as_deref()) =>
            {
                Some((t.agent.clone(), session.clone()))
            }
            _ => None,
        };
        let muse_turn = (!running).then(|| self.muse_begins(&id, &text));
        let cwd = self.thread(&id).and_then(|t| t.cwd.clone());
        if gone.is_none() {
            self.ensure_session(&id, cx);
        }
        // Only the user's own words get a row, should they have to wait: sent into the running
        // turn, they go in the transcript once the agent has read them (`steers`).
        let users = quiet.is_none() && sender.is_none();
        let steer = (running && users)
            .then(|| self.steer(&id, &text, &images, resume.clone(), from_phone, cx))
            .flatten();
        let row = steer.as_ref().and_then(|s| s.row_to_come());
        let waits = row.is_some();
        // Kept with the message: a crash before it's read would leave it out of the transcript.
        if let Some(q) = said.last_mut() {
            q.row = row;
        }
        let live = self.live.entry(id.clone()).or_default();
        live.drop_after_turn();
        live.warmed();
        let counted = asked_anew && std::mem::take(&mut live.sent_to_peers) > 0;
        // Something new is asked for: what the turns before worked through is behind it.
        if !running && (asked_anew || sender.is_some()) {
            live.steps_past(&self.store, &id);
        }
        // What was sent into the turn before and wasn't read goes ahead of this one.
        if !running
            && live.steers_turn_begins()
            && let Some(ipc) = &self.ipc
        {
            ipc.user_wrote(&id, false);
        }
        let ix = (quiet.is_none() && !waits).then(|| {
            live.items.push(Item::User {
                text: text.clone(),
                images: images.iter().map(|p| p.display().to_string()).collect(),
                at: Some(now_ms()),
                resume,
                aside: false,
            })
        });
        if let (Some((agent, session)), Some(item)) =
            (find_point, ix.and_then(|ix| live.items.id_at(ix)))
        {
            live.git_jobs.push_back(GitJob::FindPoint {
                agent,
                session,
                item: item.to_string(),
            });
        }
        // Under the message it goes with: a rewind to that one takes back both, as the agent's
        // session then knows neither.
        if let Some(w) = &waited {
            live.items.push(Item::User {
                text: w.text.clone(),
                images: w.images.iter().map(|p| p.display().to_string()).collect(),
                at: Some(now_ms()),
                resume: None,
                aside: true,
            });
        }
        // With no row under it, what the agent is in the middle of saying goes on where it is.
        if !running || ix.is_some() || waited.is_some() {
            live.streaming = None;
            live.reasoning = None;
        }
        // A turn starting: the message it starts from (a review of its changes may open there).
        let started = (!running)
            .then(|| ix.and_then(|ix| live.items.id_at(ix)).map(str::to_string))
            .flatten();
        // A message sent while a turn runs steers that turn: its clock and its sub-agents go on.
        let mut was_stopped = false;
        if !running {
            live.turn_started = Some(Instant::now());
            live.turn_error = false;
            live.wrap_up = None;
            live.stopped_out = None;
            live.stop_first = false;
            // Going on again, unless it's only told that what it had sent out is done.
            if !trek_core::orchestrate::is_wake(&text) {
                was_stopped = std::mem::take(&mut live.stopped);
                live.left_behind = false;
            }
            live.quiet_turn = false;
            live.self_started = false;
            live.muse_turn = muse_turn;
            live.muse_stopped = None;
            // The agent's own sub-agents still out in the background carry on into this turn.
            live.tasks.retain(|t| t.done.is_none());
            // A new turn starts from a checkpoint of the files, so a rewind can put them back,
            // taken before the agent has the message (it's held until then, or `CHECKPOINT_WAIT`).
            if let (Some(cwd), Some(item), true) = (
                cwd.clone(),
                ix.and_then(|ix| live.items.id_at(ix)).map(str::to_string),
                in_repo(cwd.as_deref()),
            ) {
                live.git_jobs.push_back(GitJob::Checkpoint { cwd, item });
                live.checkpoint_waited = false;
                live._checkpoint_wait = None;
            }
        }
        live.last_active = Some(cx.background_executor().now());
        live.revision += 1;
        if was_stopped || counted {
            self.unsent_changed();
        }
        if !running {
            self.team_starts(&id, cx);
        }
        if let Some(folder) = gone {
            self.apply_events(
                &id,
                vec![AgentEvent::TurnComplete {
                    error: Some(folder_gone_message(&folder)),
                }],
                cx,
            );
            self.persist_items(&id, cx);
            self.keep_agents_queue();
            return;
        }
        let (text, mut images) = match &waited {
            Some(w) => {
                let goes_on = self.goes_on_with(&text);
                (queue::with_waiting(w, &text, goes_on), images)
            }
            None => (text, images),
        };
        images.extend(waited.iter().flat_map(|w| w.images.clone()));
        // A message the agent may never have had goes with this one.
        let carried = (self.live.get_mut(&id))
            .filter(|l| !running && quiet.is_none() && (by_user || !l.carry_left))
            .filter(|_| !text.starts_with('/'))
            .and_then(|l| l.carry.take())
            .and_then(|c| {
                let goes = self.leave_held(&id, vec![c]).pop();
                // An older message of a sender's may have stayed: this one's answer is due still.
                for by in &awaits {
                    self.await_reply(&id, by);
                }
                goes
            });
        let text = match carried {
            Some(c) => {
                images.splice(0..0, c.sent.images);
                said.splice(0..0, c.said);
                queue::with_unheard(&c.sent.text, &text)
            }
            None => text,
        };
        // What goes again is sent as it went: a note a resume put on it is on it already.
        let prompt = self.resume_prompt(&id, text.clone());
        let prompt = match quiet {
            Some(recover::Quiet::Again) => text.clone(),
            _ => prompt,
        };
        let sent = Unheard::new(said, Queued::new(prompt.clone(), images.clone()));
        if running {
            // Whatever the agent is waiting on, it reads the user's own words within seconds.
            if let Some(steer) = steer {
                self.steer_sent(&id, steer, &sent.sent, cx);
            }
            if let Some(l) = self.live.get_mut(&id) {
                l.sent_into.push(sent);
            }
        } else {
            let row = (users.then(|| self.lost(sent.said.last().cloned().into_iter().collect())))
                .and_then(|mut m| m.pop())
                .filter(|m| !m.text.starts_with('/'))
                .map(|m| steers::Steer::new(&m, &sent.sent, cx.background_executor().now()));
            if let Some(l) = self.live.get_mut(&id) {
                l.begins_with(sent, row);
            }
        }
        let text = prompt;
        crate::privacy::count_agent(self, &id);
        self.dispatch(&id, Command::Prompt { text, images });
        self.run_git(&id, cx);
        if let Some(item) = started {
            self.review_turn_started(&id, &item, cx);
        }
        self.awaited_goes_on(&id, cx);
        self.mutate_thread(&id, cx, |t| {
            t.run_state = RunState::Working;
            t.settled_at = None;
            t.snoozed_until = None;
            t.updated_at = now_ms();
            // A retry isn't the user looking.
            if quiet.is_none() {
                t.last_seen_at = t.updated_at;
            }
        });
        self.persist_items(&id, cx);
        // It's in the transcript now: no longer kept as waiting.
        if let Some(from) = sender.or_else(|| waited.and_then(|w| w.from)) {
            // The thread that sent it hears how this goes, however long it had waited.
            if (self.thread(&id))
                .is_some_and(|t| t.notify_starter && t.started_by.as_ref() == Some(&from.thread))
            {
                self.await_thread(&id);
            }
            self.keep_agents_queue();
        }
        self.keep_waiting(&id);
    }

    /// The agent restated the request and got it right: it goes ahead, with whatever else the
    /// request asked for (a consult, an arena) that waited for the restatement.
    pub fn go_ahead(&mut self, id: &str, cx: &mut Context<Self>) {
        let users = self
            .live
            .get(id)
            .map(|l| {
                l.items
                    .iter()
                    .rev()
                    .filter_map(|i| {
                        if let Item::User {
                            text, aside: false, ..
                        } = i
                        {
                            Some(text.as_str())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let text = trek_core::restate::go_ahead_after(users);
        self.send_to(id, text, vec![], cx);
    }

    /// Messages to `id` wait: its history is still being read, its worktree is being made,
    /// removed or has gone missing, or its agent's CLI is being updated.
    fn holds_messages(&self, id: &str) -> bool {
        self.holds_queue(id)
            || self
                .thread(id)
                .is_some_and(|t| self.agent_updating(&t.agent.key()))
    }

    /// What's queued for `id` waits to go: its history is still being read, its worktree is
    /// being made, removed or has gone missing, or it was sent while its agent's CLI updated.
    /// Otherwise follow-ups queued while it has no turn were left by one that failed or stopped.
    fn holds_queue(&self, id: &str) -> bool {
        self.live
            .get(id)
            .is_some_and(|l| l.loading || l.preparing || l.removing)
            || self
                .thread(id)
                .is_some_and(|t| t.worktree.as_ref().is_some_and(|w| w.is_missing()))
            || self.agent_updates.held.contains_key(id)
            || self.carry_closed(id)
    }

    /// The folder `id` works in, when it has one and it's gone (moved, renamed or deleted since).
    /// A worktree's own folder has its own way back (`worktree_missing`), and a thread on another
    /// machine runs in a folder there.
    pub fn folder_gone(&self, id: &str) -> Option<PathBuf> {
        if crate::machines::is_remote(id) {
            return None;
        }
        let t = self.thread(id)?;
        if t.worktree.is_some() {
            return None;
        }
        t.cwd.clone().filter(|c| !c.is_dir())
    }

    /// Send what was queued while nothing ran (a thread whose history was loading): the first
    /// message starts a turn, and the rest wait for it as queued follow-ups do.
    fn send_queued(&mut self, id: &str, cx: &mut Context<Self>) {
        // A message its session never took (it ended under it) needs one to go to.
        if !self.holds_messages(id)
            && self.live.get(id).is_some_and(|l| {
                l.commands.is_none() && l.held.iter().any(|c| matches!(c, Command::Prompt { .. }))
            })
        {
            self.ensure_session(id, cx);
        }
        while !self.holds_messages(id)
            && self.live.get(id).is_some_and(|l| l.turn_started.is_none())
        {
            self.muse_look_again(id, cx);
            let Some(message) = self.next_queued(id, true) else {
                break;
            };
            // The user's takes along what agents sent that an earlier turn left behind.
            self.deliver(id, message, None, true, cx);
        }
        // Ready to go but for an agent update that started meanwhile (its worktree or history
        // came in while it ran): held for it, so they go once it's done (`agent_released`).
        if self
            .live
            .get(id)
            .is_some_and(|l| !l.queued.is_empty() && l.turn_started.is_none())
            && self
                .thread(id)
                .is_some_and(|t| self.agent_updating(&t.agent.key()))
        {
            self.agent_updates.held.entry(id.to_string()).or_insert(0);
        }
    }

    fn fast_tier(&self, agent: &AgentId, model: Option<&String>, fast_on: bool) -> Option<String> {
        if !fast_on {
            return None;
        }
        let model = model.map(String::as_str);
        crate::composer::fast_tier(&self.models_with(agent, model), model)
    }

    fn ensure_session(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return;
        }
        let Some(mut thread) = self.thread(id).cloned() else {
            return;
        };
        if self
            .live
            .get(id)
            .is_some_and(|l| l.commands.is_some() || l.preparing || l.removing)
        {
            return;
        }
        // A recap is made from the history, so none starts before it's in: one still being read
        // starts its session when it lands, with the first message that waited for it (`send_queued`).
        self.ensure_loaded(id, cx);
        if self.live.get(id).is_some_and(|l| l.loading) {
            return;
        }
        // No folder to run in until the worktree is back (or the thread moves to the project's),
        // and no CLI to run while it's being updated.
        if thread.worktree.as_ref().is_some_and(|w| w.is_missing())
            || self.agent_updating(&thread.agent.key())
            || self.folder_gone(id).is_some()
        {
            return;
        }
        // Another computer has it: two agents on one thread would each go their own way.
        if self.carry_closed(id) {
            return;
        }
        let (plan, fast_on, asking) = self
            .live
            .get(id)
            .map(|l| (l.plan, l.fast, l.ask))
            .unwrap_or_default();
        // After a rewind or a fork the session picks up from part of one, or from a recap: a short
        // orientation pointing at the transcript log, brought up to date first.
        let log = self.transcript_log(id, cx);
        let recap = || {
            // Fresh from another agent: what the user was shown goes, rather than a plain recap.
            let own = self
                .handover_for_session(id, &thread, log.is_some())
                .or_else(|| {
                    self.live.get(id).map(|l| {
                        trek_core::rewind::recap(
                            &l.items,
                            log.as_ref().map(|(p, n)| (p.as_path(), *n)),
                        )
                    })
                });
            // What went on on another computer isn't in the history here.
            [self.carry_recap(id), own]
                .into_iter()
                .flatten()
                .filter(|r| !r.is_empty())
                .reduce(|a, b| format!("{a}\n\n{b}"))
        };
        let (resume, resume_at, fork, recap) = match thread.reopen.clone() {
            Some(Reopen::Native { session, at, fork }) => (Some(session), at, fork, recap()),
            Some(Reopen::Recap) => (None, None, false, recap()),
            // No session of the agent's own to go back to (direct models keep none, and a thread
            // that changed agent left its old one): the conversation so far comes as a recap.
            None if thread.native_id.is_none() => (None, None, false, recap()),
            // Back after a quit cut it off: the recap is there if its session has gone.
            None if self.interrupted.contains_key(id) => {
                (thread.native_id.clone(), None, false, recap())
            }
            // Its session was ended for being idle, or its turn failed and Trek takes it up again:
            // it opens again, with a recap to fall back on should the agent have lost it meanwhile.
            None if (self.live.get(id)).is_some_and(|l| l.reaped || l.recovery.is_some()) => {
                (thread.native_id.clone(), None, false, recap())
            }
            // Another app's session, and that app's to move or delete since: the recap is there if
            // it won't open.
            None if thread.source != ThreadSource::Trek => {
                (thread.native_id.clone(), None, false, recap())
            }
            None => (thread.native_id.clone(), None, false, None),
        };
        // A session of OpenCode's nobody named a model for: one moved to it, say, or one Trek left
        // to OpenCode's own pick before it had this rule (an imported one names the one it was on).
        if thread.model.is_none()
            && thread.agent == AgentId::OpenCode
            && let Some(m) = self.default_model_for(&thread.agent)
        {
            thread.model = Some(m.id.clone());
            self.mutate_thread(id, cx, |t| t.model = Some(m.id));
        }
        // A bot's thread runs with the bot's own access (`bot_access`): its level, its servers
        // and its rules, whatever the composer or the thread say. Bots are read first, so a
        // bot's thread opened before the Bots page never runs as an ordinary one.
        self.bots_ensure(cx);
        let bot = self.thread_bot(id);
        let (mcp_servers, ipc) = self.session_mcp(&thread.agent, Some(id));
        // What the project's verification skill is now (made outside Trek, or since the last look).
        let project = self.project_dir(&thread);
        if let Some(p) = &project {
            self.refresh_verification(p, cx);
        }
        let cwd = thread.cwd.clone().unwrap_or_else(trek_core::paths::home);
        let told = resume
            .is_some()
            .then(|| self.store.told_notes(id).ok().flatten())
            .flatten();
        // A sub-agent that only advises, and a side chat, change nothing: they aren't asked for a recap.
        let recaps = !self.advising(id) && thread.side_of.is_none();
        let instructions = verification::notes_to_give(
            self.session_notes(&thread.agent, Some(id), project.as_deref(), &cwd, recaps),
            &thread.agent,
            resume.is_some(),
            told.as_deref(),
        );
        self.live.entry(id.to_string()).or_default().notes_pending = instructions
            .clone()
            .filter(|_| !trek_agents::notes_in_system_prompt(&thread.agent));
        let account = thread
            .account
            .as_deref()
            .and_then(|a| self.account(a).cloned());
        let start = |config| start_session(config, account);
        let handle = start(SessionConfig {
            agent: thread.agent.clone(),
            cwd,
            model: thread.model.clone(),
            effort: thread.effort,
            // Codex reads only in its Supervised sandbox: Ask mode holds it there.
            hand_holding: if asking && thread.agent == AgentId::Codex {
                HandHolding::Supervised
            } else if let Some(b) = &bot {
                b.access.level()
            } else {
                thread.hand_holding
            },
            plan,
            // A sub-agent that only advises can't change anything, nor can a chat in Ask mode.
            // Nor can the staff's lead: it reads what came from outside (`bot_staff`).
            read_only: self.advising(id) || asking || self.staff_leads(id),
            resume,
            resume_at,
            fork,
            recap,
            fast: self.fast_tier(&thread.agent, thread.model.as_ref(), fast_on),
            mcp_servers,
            instructions,
            read_dirs: [
                Some(trek_core::skills::shipped_root()),
                self.carry_read_dir(id),
                trek_core::designs::hand::folder(id).filter(|d| d.is_dir()),
            ]
            .into_iter()
            .flatten()
            .collect(),
            claude_extra_tools: self.settings.tools.claude_extra_tools,
            compact_claude_at: self.settings.general.compact_claude_at(),
            script: false,
            transcript: log.map(|(path, _)| path),
            bot: match bot {
                Some(b) => Some(trek_agents::BotSession {
                    rules: b.rules(),
                    asks_all: b.asks_all,
                    offline: b.offline,
                    searches: b.searches,
                    outside: self.held_for_muse(id),
                    from_machine: false,
                }),
                // Started by another computer's agent (or from one that was): that computer's
                // rules that ask or refuse hold here too, besides this one's.
                None => Some(self.rules_from_machines(id))
                    .filter(|rules| !rules.is_empty())
                    .map(|rules| trek_agents::BotSession {
                        rules,
                        from_machine: true,
                        ..Default::default()
                    }),
            },
            ignore_project_config: thread.for_board,
        });
        self.attach(id, handle, cx);
        self.adopt_ipc_session(id, ipc);
    }

    /// Wire a running session to a thread: commands go out, events come back in batches.
    fn attach(&mut self, id: &str, handle: trek_agents::SessionHandle, cx: &mut Context<Self>) {
        // What waited in the last one's process went with it.
        let waited = (self.live.get_mut(id)).map(|l| std::mem::take(&mut l.waits_there));
        self.carry_along(id, waited.unwrap_or_default());
        let live = self.live.entry(id.to_string()).or_default();
        live.commands = Some(handle.commands);
        live.stderr = Some(handle.log);
        live.reopens = handle.reopens;
        live.relaunch = false;
        live.setup_changed = false;
        live.warming = None;
        live.last_active = Some(cx.background_executor().now());
        // A new process says how it's billed again (the login may have changed since). One
        // opened again after an idle stop keeps what it had until it says: nothing on screen
        // changes for that.
        live.revived = std::mem::take(&mut live.reaped);
        if !live.revived {
            live.billing = None;
            live.compacts_at = None;
        }
        live.session_gen += 1;
        let session = live.session_gen;
        let events = handle.events;
        let (id, thread) = (id.to_string(), id.to_string());
        live._events = Some(cx.spawn(async move |this, cx| {
            while let Ok(first) = events.recv().await {
                // Batch everything already queued so a burst of tokens is one update.
                let mut batch = vec![first];
                while let Ok(more) = events.try_recv() {
                    batch.push(more);
                }
                let applied = this.update(cx, |this, cx| {
                    // Another session has taken this one's place (it was let finish, see
                    // `end_session`): its last words, its exit above all, aren't the thread's.
                    // Nor is an exit Trek's own quit brought on: the turn was cut off, not failed
                    // (Windows has a moment between the two: `root::quit`).
                    if !this.quitting
                        && this.live.get(&id).is_some_and(|l| l.session_gen == session)
                    {
                        this.apply_events(&id, batch, cx);
                    }
                });
                if applied.is_err() {
                    break;
                }
                // Cap UI updates at ~60 Hz while streaming.
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        }));
        // What was held for a session that had gone (`run_git`) goes to this one.
        self.run_git(&thread, cx);
        self.team_starts(&thread, cx);
    }

    /// What a session warmed up for a new thread in `cwd` with `p` was started with: one that
    /// still matches when the message goes takes it.
    fn draft_key_with(&self, p: &Prefs, cwd: &std::path::Path) -> WarmKey {
        (
            p.agent.clone(),
            cwd.to_path_buf(),
            p.model.clone(),
            p.effort,
            p.hand_holding,
            p.plan,
            p.fast,
            self.session_notes(&p.agent, None, Some(cwd), cwd, true),
            self.account_on(&p.agent, p.account.clone()),
        )
    }

    /// What a new session is told besides its messages (`SessionConfig::instructions`): Trek's
    /// native visualization capability, interactive artifacts while those are on, the project's
    /// notes, and the recap Trek asks for at the end of work while that's on and the session
    /// `recaps` (it can change things). The team's board is for a session of `agent` in `thread`
    /// that has its tools (`session_mcp`).
    pub fn session_notes(
        &self,
        agent: &AgentId,
        thread: Option<&str>,
        project: Option<&std::path::Path>,
        cwd: &std::path::Path,
        recaps: bool,
    ) -> Option<String> {
        agent_notes(
            &self.settings,
            trek_mcp_binary().is_some(),
            self.consult_unavailable(agent).is_none() && self.orchestrates(agent, thread),
            self.project_notes(project, cwd),
            recaps,
            Some(&trek_core::skills::shipped_root()),
        )
    }

    /// Start the agent before the first message is sent (called when the user begins typing), so
    /// the process, its login check and its MCP servers are ready by the time they hit Return.
    /// Costs nothing with the provider: no request is made until a prompt is sent.
    pub fn warm_up(&mut self, cx: &mut Context<Self>) {
        match self.route.clone() {
            Route::Thread(id) => self.warm_thread(&id, cx),
            // Not for a thread that starts on another machine.
            Route::Draft { project: Some(cwd) } if self.draft_machine(Some(&cwd)).is_none() => {
                let prefs = self.draft_prefs.clone();
                self.warm_draft(cwd, prefs, cx);
            }
            Route::Draft { project: None } if self.draft_machine(None).is_none() => {
                self.warm_chat(cx)
            }
            _ => {}
        }
    }

    /// `warm_up` for a new thread in no project. The folder it will have is made first, off the
    /// main thread, and is the thread's if the message goes (`make_thread`); if it doesn't, it's
    /// taken away with the session (`drop_spare_chat`).
    fn warm_chat(&mut self, cx: &mut Context<Self>) {
        match &self.spare_chat {
            SpareChat::Ready(dir) if dir.is_dir() => {
                let (cwd, mut prefs) = (dir.clone(), self.draft_prefs.clone());
                // There's no project to have a worktree of.
                prefs.worktree = false;
                self.warm_draft(cwd, prefs, cx);
            }
            SpareChat::Making => {}
            SpareChat::None | SpareChat::Ready(_) => {
                self.spare_chat = SpareChat::Making;
                let made = cx.background_spawn(async { trek_core::paths::new_chat_dir() });
                let task = cx.spawn(async move |this, cx| {
                    let made = made.await;
                    let _ = this.update(cx, |this, cx| {
                        let Ok(dir) = made else {
                            // The message says why, if it goes; the next letter tries again.
                            this.spare_chat = SpareChat::None;
                            return;
                        };
                        this.spare_chat = SpareChat::Ready(dir);
                        if this.route == (Route::Draft { project: None }) {
                            this.warm_up(cx);
                        } else {
                            this.drop_spare_chat();
                        }
                    });
                });
                self.keep(task);
            }
        }
    }

    /// The folder made for a chat that wasn't sent goes, if nothing was put in it.
    pub(crate) fn drop_spare_chat(&mut self) {
        let SpareChat::Ready(dir) = &self.spare_chat else {
            return;
        };
        let dir = dir.clone();
        self.spare_chat = SpareChat::None;
        // Windows keeps a folder while a process is in it: the session's is just ending, or runs
        // the last of what it asks git as it starts, which takes its time on a busy computer.
        if trek_core::paths::remove_unused_chat_dir(&dir) {
            let here = trek_core::paths::here();
            std::thread::spawn(move || {
                here.run(|| {
                    for _ in 0..120 {
                        std::thread::sleep(Duration::from_millis(500));
                        if !trek_core::paths::remove_unused_chat_dir(&dir) {
                            break;
                        }
                    }
                })
            });
        }
    }

    /// Provider `id`'s key was saved or removed: a session started by typing (a draft's, or a
    /// thread's) read the one before. Those with no turn running and no work in the background
    /// end; the next message starts them with the key there is then.
    pub(crate) fn key_changed(&mut self, id: &str) {
        self.drop_warm();
        let agent = AgentId::Direct(id.to_string());
        let on_it = (self.threads.iter()).filter(|t| t.agent == agent);
        let ids: Vec<String> = on_it.map(|t| t.id.clone()).collect();
        for id in ids {
            if let Some(live) = self.live.get_mut(&id)
                && live.turn_started.is_none()
                && live.free_to_relaunch()
                && let Some(tx) = live.commands.take()
            {
                live.reaped = true;
                let _ = tx.try_send(Command::Shutdown);
            }
        }
    }

    /// `warm_up` for a new thread in `cwd` with `p` (the harness's draft, or the AI side bar's
    /// new chat: one session is kept warm at a time, for whichever was typed in last).
    fn warm_draft(&mut self, cwd: PathBuf, p: Prefs, cx: &mut Context<Self>) {
        // As `make_thread` names it, so the session warmed up is the one the thread wants.
        let p = self.with_opencode_model(p);
        // A thread in a worktree starts its agent there, once the worktree is made. The mock starts
        // with the message, as its tests expect.
        if matches!(&p.agent, AgentId::Direct(d) if catalog::is_mock(d))
            || p.worktree
            || self.agent_updating(&p.agent.key())
        {
            return;
        }
        let key = self.draft_key_with(&p, &cwd);
        if let Some((_, _, at)) = self.warm.as_mut().filter(|(k, _, _)| *k == key) {
            // Still typing: it isn't idle (`reap_idle_sessions`).
            *at = cx.background_executor().now();
            return;
        }
        let (mcp_servers, ipc) = self.session_mcp(&p.agent, None);
        if let (Some(old), Some(server)) = (std::mem::replace(&mut self.warm_ipc, ipc), &self.ipc) {
            server.close_session(&old);
        }
        self.refresh_verification(&cwd, cx);
        let key = self.draft_key_with(&p, &cwd);
        let instructions = key.7.clone();
        let account = key.8.as_deref().and_then(|a| self.account(a).cloned());
        let start = |config| start_session(config, account);
        let handle = start(SessionConfig {
            agent: p.agent.clone(),
            cwd,
            model: p.model.clone(),
            effort: p.effort,
            hand_holding: p.hand_holding,
            plan: p.plan,
            read_only: false,
            resume: None,
            resume_at: None,
            fork: false,
            recap: None,
            fast: self.fast_tier(&p.agent, p.model.as_ref(), p.fast),
            mcp_servers,
            instructions,
            read_dirs: vec![trek_core::skills::shipped_root()],
            claude_extra_tools: self.settings.tools.claude_extra_tools,
            compact_claude_at: self.settings.general.compact_claude_at(),
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        });
        // Replacing the old one drops its command channel, which ends that process.
        self.warm = Some((key, handle, cx.background_executor().now()));
    }

    /// End the session kept warm for a new thread: it was started before its agent was set up.
    pub(crate) fn drop_warm(&mut self) {
        self.warm = None;
        if let (Some(key), Some(ipc)) = (self.warm_ipc.take(), &self.ipc) {
            ipc.close_session(&key);
        }
    }

    pub fn warm_up_in(&mut self, scope: &Scope, cx: &mut Context<Self>) {
        match scope {
            Scope::Main | Scope::Beside if self.split_live().is_some() => {
                if let Some(id) = self.thread_id_in(scope).map(str::to_string) {
                    self.warm_thread(&id, cx);
                }
            }
            Scope::Beside => {}
            // Nothing to start: no agent could answer.
            Scope::Main if self.no_agent_yet(scope) => {}
            Scope::Main => self.warm_up(cx),
            Scope::Thread(id) => self.warm_thread(id, cx),
            Scope::Ide => match (
                self.ide_chat.active_thread().map(str::to_string),
                self.ide_root.clone(),
            ) {
                (Some(id), _) => self.warm_thread(&id, cx),
                // Ask mode starts its session read-only, which a warm one isn't.
                (None, Some(_)) if self.ide_chat.draft_ask => {}
                (None, Some(cwd)) => {
                    let prefs = self.ide_chat.draft_prefs.clone();
                    self.warm_draft(cwd, prefs, cx);
                }
                (None, None) => {}
            },
            Scope::Side => {
                if let Some(id) = self.side_chat.active_thread().map(str::to_string) {
                    self.warm_thread(&id, cx);
                }
            }
            // Each request has a folder of its own, made when it's sent.
            Scope::Design => {}
        }
    }

    /// Start an existing thread's session ahead of its next message, one ended for being idle
    /// included. Trek's own loop, already running, is told of the typing: what it had ready may
    /// have gone cold (`Command::Warm`).
    /// One already running isn't idle while its next message is being typed
    /// (`reap_idle_sessions`).
    pub(crate) fn warm_thread(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_typing(id, cx);
        }
        // The mock plays an agent with a process only as far as idle stops go: it's kept, or
        // started again after one, and otherwise starts with the message (as its tests expect).
        let Some(agent) = self.thread(id).map(|t| t.agent.clone()) else {
            return;
        };
        let mock = matches!(&agent, AgentId::Direct(p) if catalog::is_mock(p));
        let unstarted = (self.live.get(id)).is_none_or(|l| l.commands.is_none() && !l.reaped);
        if mock && unstarted {
            return;
        }
        let now = cx.background_executor().now();
        match self.live.get_mut(id).filter(|l| l.commands.is_some()) {
            Some(live) => {
                live.last_active = Some(now);
                let told = live
                    .told_typing
                    .is_some_and(|at| now.saturating_duration_since(at) < TELL_TYPING);
                if matches!(agent, AgentId::Direct(_))
                    && !mock
                    && !told
                    && live.turn_started.is_none()
                    && let Some(tx) = &live.commands
                {
                    let _ = tx.try_send(Command::Warm);
                    live.told_typing = Some(now);
                }
            }
            None => {
                // This runs for every key pressed. Whatever kept the last one from starting is
                // likely still so, and each try costs a process and its servers' connections: a
                // message, when it goes, starts one all the same.
                let failed = self.live.get(id).and_then(|l| l.warm_failed);
                if failed.is_some_and(|at| now.duration_since(at) < WARM_AGAIN) {
                    return;
                }
                self.ensure_session(id, cx);
                if let Some(live) = self.live.get_mut(id).filter(|l| l.commands.is_some()) {
                    live.warming = Some(vec![]);
                }
            }
        }
    }

    pub fn apply_events(&mut self, id: &str, events: Vec<AgentEvent>, cx: &mut Context<Self>) {
        // A finished call may have changed files, and a finished turn ends a span of changes:
        // an open review works its pending files out again.
        let finished = events.iter().any(|e| {
            matches!(
                e,
                AgentEvent::ToolFinished { .. } | AgentEvent::TurnComplete { .. }
            )
        });
        let moved = self.reviews.contains_key(id) && finished;
        // Open editors read files an agent may have written again (`agent_edits`).
        if finished {
            self.agent_edits += 1;
        }
        self.apply_agent_events(id, events, cx);
        self.keep_waiting(id);
        if moved {
            self.review_moved(id, cx);
        }
    }

    fn apply_agent_events(
        &mut self,
        id: &str,
        mut events: Vec<AgentEvent>,
        cx: &mut Context<Self>,
    ) {
        // Clean the batch before any part of it goes its own way, including a plan
        // returned by an advising agent and a background task's output.
        let secrets = trek_core::session_secrets::known();
        if !secrets.is_empty() {
            for ev in &mut events {
                permission_requests::scrub_event(ev, &secrets);
            }
        }
        // A session ended for being idle (`reap_idle_sessions`) has nothing to say to its thread:
        // its exit, or a complaint about being stopped, only lets its orchestration key go. No
        // row, no redraw: nothing on screen changes.
        if self
            .live
            .get(id)
            .is_some_and(|l| l.reaped && l.commands.is_none() && l.turn_started.is_none())
        {
            for e in &events {
                if let AgentEvent::Error(e) = e {
                    tracing::info!("idle session of thread {id} said as it ended: {e}");
                }
            }
            if events.iter().any(|e| matches!(e, AgentEvent::Exited)) {
                self.retire_ipc_session(id);
            }
            return;
        }
        // An advising sub-agent's requests are declined before anyone sees them, and an asking
        // chat's requests to change things.
        let events = self.screen_advice(id, events);
        let events = self.screen_ask(id, events);
        let events = self.screen_sign_in(id, events, cx);
        // Background tasks' output is read while it runs (polled): it goes to whatever shows it,
        // and changes nothing else.
        let (outputs, events): (Vec<AgentEvent>, Vec<AgentEvent>) = events
            .into_iter()
            .partition(|e| matches!(e, AgentEvent::TaskOutput { .. }));
        if !outputs.is_empty() {
            use crate::sidebar::workers_card::says_where_its_served;
            // It turns out to be a server: the computer isn't kept awake for it any more.
            let mut serves = false;
            if let Some(live) = self.live.get_mut(id) {
                for ev in outputs {
                    if let AgentEvent::TaskOutput { id: task, output } = ev
                        && let Some(b) = live.background.iter_mut().find(|b| b.task.id == task)
                    {
                        if b.output.as_ref() != Some(&output) {
                            if !b.serves && says_where_its_served(&output) {
                                (b.serves, serves) = (true, true);
                            }
                            b.output = Some(output);
                            b.output_rev += 1;
                        }
                    }
                }
            }
            cx.emit(WorkspaceEvent::Background { id: id.to_string() });
            if serves {
                cx.notify();
            }
        }
        if events.is_empty() {
            return;
        }
        // The session ended: its orchestration key goes.
        let exited = events.iter().any(|e| matches!(e, AgentEvent::Exited));
        // The agent has something to say: one resumed after a quit is back.
        if events.iter().any(|e| {
            matches!(
                e,
                AgentEvent::TextDelta(_)
                    | AgentEvent::TextDone(_)
                    | AgentEvent::ReasoningDelta(_)
                    | AgentEvent::ToolStarted { .. }
                    | AgentEvent::PermissionRequest { .. }
            )
        }) {
            self.resume_took(id);
        }
        let mut run_state: Option<RunState> = None;
        // What it just asked for: the alert says so, as its row does.
        let mut notify_why: Option<attention::Why> = None;
        let mut native: Option<String> = None;
        // A session started (reported its id): whatever a rewind or fork asked of it is done.
        let mut started = false;
        // It's another session than the thread's: its points so far are unknown.
        let mut new_session = false;
        // The model a session that started is on.
        let mut started_on = None;
        let current_native = self.thread(id).and_then(|t| t.native_id.clone());
        // Whose list of steps it is.
        let steps_of = self.thread(id).map(|t| t.agent.key()).unwrap_or_default();
        // `gh`/`git` command calls may move a PR/release card (`pr_card`); its side-effects
        // (watchers, remeasures) are collected and applied once `live` is free.
        let pr_cwd = self.thread(id).and_then(|t| t.cwd.clone());
        let mut pr_fx = crate::pr_card::Effects::default();
        // The pull request cards that commands ending here may have moved.
        let mut pr_moved: Vec<String> = vec![];
        // Paper cards put in by this batch, to be filled from Paper (`paper_refresh`).
        let mut paper_rows: Vec<String> = vec![];
        // Whether it says what waits, and what it has read (`LiveThread::process_gone`).
        let (says, reads) = self.thread(id).map_or((false, false), |t| {
            let reads = trek_agents::takes_messages_mid_turn(&t.agent);
            (trek_agents::says_what_waits(&t.agent), reads)
        });
        // Something a message of the user's may have waited for.
        let mut steers_moved = false;
        // One was read, and is in the transcript now.
        let mut steer_landed = false;
        let mut steer_waits = false;
        // What the pause would send again, to tell which messages the agent has are of those.
        let mut in_pause: Vec<Unheard> = vec![];
        let mut kept: Vec<String> = vec![];
        if events.iter().any(|e| matches!(e, AgentEvent::Kept(_))) {
            let pause = self.pause(id).cloned();
            in_pause.extend(pause.into_iter().flat_map(|mut p| p.take_unsent()));
        }
        // The group of tool calls on show in the working bar, which these events may end.
        let live_group = self.live_group_start(id);
        let mut diff: Option<(i64, i64)> = None;
        let mut finished = false;
        // The turn ended cleanly: queued follow-ups may go out. After a stop or failure they go back
        // to the composer instead, so the user can rethink them.
        let mut continue_queue = false;
        let mut background_wake = None;
        let mut muse_again = false;
        let mut notify_text: Option<Said> = None;
        // What the agent did to a simulator, for the Simulator tool.
        let mut sim: Vec<crate::panels::simulator::SimActivity> = vec![];
        // What a tool call says about the Mac's permissions: computer use started, or a protected
        // folder refused (`setup`), asked for once the batch is in.
        let mut computer_used = false;
        let mut refused: Vec<String> = vec![];
        // The user stopped the turn: nothing to tell them.
        let mut interrupted = false;
        // The turn ended at a usage limit: the thread pauses until it resets.
        let mut hit: Option<limits::Hit> = None;
        // How full the agent said its plan's windows are.
        let mut windows: Vec<limits::Window> = vec![];
        // The turn ended as Trek asked it to, ahead of a usage limit.
        let mut wrapped: Option<limits::WrapUp> = None;
        // The agent stopped to ask the user something.
        let mut asked = false;
        let mut commands: Option<Vec<SlashCommand>> = None;
        // The effort levels the session's model offers, and the one it's on.
        let mut efforts: Option<(String, Vec<Effort>, Option<Effort>)> = None;
        // Tokens the agent reported (by the model it named) and their cost, kept once the batch
        // is through.
        // What its running turn has used so far, where it says.
        let mut spending: Option<(f64, u64)> = None;
        let mut used: Vec<(
            Option<String>,
            trek_core::TokenUsage,
            Option<trek_core::UsageCost>,
        )> = vec![];
        // A turn that failed (true) or was stopped: transcripts keep no turn end for it, but the
        // time it ran counts in Basecamp.
        let mut stopped: Option<(u32, bool)> = None;
        // Streamed text and tool calls change nothing but the transcript; mostly they only extend
        // the messages already streaming.
        let mut transcript_only = true;
        let mut appended = true;
        let mut turn_began: Option<i64>;
        // The agent's own sub-agents all ended with no turn of its own open: their reports went
        // nowhere yet (the agent may still take a turn for them), or the session took them.
        let agents_gone;
        let mut agents_lost = false;
        {
            let live = self.live.entry(id.to_string()).or_default();
            let rows_before = live.items.len();
            let had_agents = live.background_agents().next().is_some();
            live.last_active = Some(cx.background_executor().now());
            // When the turn ending here began, as wall time (`note_branch`).
            turn_began = live
                .turn_started
                .map(|t| now_ms() - t.elapsed().as_millis() as i64);
            let now = cx.background_executor().now();
            for ev in events {
                // Whatever comes after a reasoning item ends its time.
                if let (Some(ix), false) =
                    (live.reasoning, matches!(ev, AgentEvent::ReasoningDelta(_)))
                {
                    if let Some(span) = live
                        .items
                        .id_at(ix)
                        .and_then(|item| live.thought.get_mut(item))
                    {
                        span.1 = now;
                    }
                }
                // A point the session can be taken back to changes nothing on screen.
                let ev = match ev {
                    AgentEvent::Mark(m) => {
                        live.mark = Some(m);
                        continue;
                    }
                    AgentEvent::Read(text) => {
                        let landed = live.steer_read(&text);
                        steer_landed |= landed;
                        appended &= !landed;
                        steers_moved = true;
                        continue;
                    }
                    AgentEvent::Kept(text) => {
                        // Those of the pause are the older ones.
                        match in_pause.iter().position(|m| m.is(&text)) {
                            Some(ix) => {
                                in_pause.remove(ix);
                                kept.push(text);
                            }
                            None => live.message_kept(&text),
                        }
                        continue;
                    }
                    AgentEvent::Waits(text) => {
                        if live.message_waits(&text) {
                            steer_waits = true;
                            if let Some(ipc) = &self.ipc {
                                ipc.user_wrote(id, true);
                            }
                        }
                        continue;
                    }
                    ev => ev,
                };
                // The agent at work: it has what it was sent.
                if ev.at_work() {
                    live.unheard = None;
                }
                // A turn begins, or there's output, with none open: the agent woke itself (a
                // background sub-agent finished).
                if matches!(
                    ev,
                    AgentEvent::TurnBegan
                        | AgentEvent::TextDelta(_)
                        | AgentEvent::ReasoningDelta(_)
                        | AgentEvent::ToolStarted { .. }
                ) && live.turn_started.is_none()
                {
                    turn_began = Some(now_ms());
                    live.quiet_turn = live
                        .stopped_out
                        .is_some_and(|at| at.elapsed() < STOPPED_ECHO);
                    live.self_started = true;
                    live.warmed();
                    live.turn_started = Some(Instant::now());
                    if live.steers_turn_begins()
                        && let Some(ipc) = &self.ipc
                    {
                        ipc.user_wrote(id, false);
                    }
                    // For a message that was sent as the turn before ended, unless the agent says
                    // that it waits in this one.
                    if matches!(ev, AgentEvent::TurnBegan) && !live.sent_into.is_empty() {
                        live.began = Some(live.sent_into.remove(0));
                        live.unheard = live.began.clone();
                    }
                    muse_again = live
                        .muse_stopped
                        .is_some_and(|at| at.elapsed() < STOPPED_ECHO);
                    run_state = Some(RunState::Working);
                    transcript_only = false;
                }
                steers_moved |= !live.steers.is_empty()
                    && matches!(
                        ev,
                        AgentEvent::ToolStarted { .. }
                            | AgentEvent::ToolFinished { .. }
                            | AgentEvent::TurnComplete { .. }
                            | AgentEvent::Exited
                    );
                transcript_only &= matches!(
                    ev,
                    AgentEvent::TextDelta(_)
                        | AgentEvent::TextDone(_)
                        | AgentEvent::ReasoningDelta(_)
                        | AgentEvent::ToolStarted { .. }
                        | AgentEvent::ToolFinished { .. }
                        | AgentEvent::ToolLines { .. }
                        | AgentEvent::TaskStep { .. }
                        | AgentEvent::TaskLog { .. }
                );
                // Text after a thought ends the thought, which then gets a row of its own.
                appended &= match ev {
                    AgentEvent::TextDelta(_) => {
                        live.streaming.is_some() && live.reasoning.is_none()
                    }
                    AgentEvent::ReasoningDelta(_) => live.reasoning.is_some(),
                    _ => false,
                };
                match ev {
                    AgentEvent::Task {
                        id: tid,
                        description,
                        activity,
                        tool_uses,
                        done,
                    } => {
                        let known = live.tasks.iter().position(|t| t.id == tid);
                        let ix = match (known, &description) {
                            (Some(ix), _) => Some(ix),
                            (None, Some(d)) => {
                                live.tasks.push(SubTask::new(&tid, d));
                                Some(live.tasks.len() - 1)
                            }
                            // Progress for something we never saw start (a shell command): ignore.
                            (None, None) => None,
                        };
                        if let Some(ix) = ix {
                            let task = &mut live.tasks[ix];
                            if let Some(a) = activity {
                                task.activity = a;
                            }
                            if let Some(n) = tool_uses {
                                task.tool_uses = n;
                            }
                            if let Some(ok) = done {
                                task.done = done;
                                task.closed_with_turn = false;
                                task.ended.get_or_insert_with(Instant::now);
                                if let Some(log) = live.sub_logs.get_mut(&tid) {
                                    log.settle(ok);
                                }
                            }
                            let status = match task.state() {
                                TaskState::Running | TaskState::NeedsYou => ToolStatus::Running,
                                TaskState::Done => ToolStatus::Done,
                                TaskState::Cancelled => ToolStatus::Interrupted,
                                TaskState::Failed => ToolStatus::Failed,
                            };
                            if let Some(Item::Tool {
                                status: st,
                                output: o,
                                ..
                            }) = live
                                .items
                                .rfind_mut(|i| matches!(i, Item::Tool { id, .. } if *id == tid))
                            {
                                // A sub-agent started in the background: its launch went well,
                                // whatever became of the agent (its own row and notice say).
                                *st = match status {
                                    ToolStatus::Failed
                                        if trek_core::store::launched_in_background(o) =>
                                    {
                                        ToolStatus::Done
                                    }
                                    other => other,
                                };
                            }
                        }
                    }
                    AgentEvent::TaskResumed { id: tid, of } => live.resume_task(&tid, of),
                    AgentEvent::TaskStep {
                        task,
                        title,
                        detail,
                    } => {
                        if trek_core::orchestrate::is_spawn_call(&title) {
                            live.spawned_by_step();
                        }
                        if let Some(t) = live.tasks.iter_mut().find(|t| t.id == task) {
                            t.steps.push((title, detail));
                            if t.steps.len() > SUB_STEPS {
                                t.steps.remove(0);
                            }
                            t.stepped += 1;
                        }
                    }
                    AgentEvent::TaskLog { task, entry } => {
                        // What a sub-agent waits on (CI, a merge, a release) gets its card here,
                        // where the user is looking (`pr_card::sub_tool_started`).
                        let fx = match &entry {
                            trek_agents::TaskEntry::Call { id, title, detail } => {
                                crate::pr_card::sub_tool_started(
                                    live,
                                    &format!("{task}/{id}"),
                                    title,
                                    detail,
                                    pr_cwd.as_deref(),
                                )
                            }
                            trek_agents::TaskEntry::Result { id, output, ok } => {
                                crate::pr_card::tool_finished(
                                    live,
                                    &format!("{task}/{id}"),
                                    *ok,
                                    output,
                                    pr_cwd.as_deref(),
                                )
                            }
                            _ => Default::default(),
                        };
                        pr_fx.watch.extend(fx.watch);
                        pr_fx.changed.extend(fx.changed);
                        if let trek_agents::TaskEntry::Result { id, output, .. } = &entry
                            && let Some(log) = live.sub_logs.get(&task)
                            && let Some((title, detail)) = call_of(log.items.iter().rev(), id)
                        {
                            pr_moved.extend(crate::pr_card::may_have_moved(
                                live, title, detail, output,
                            ));
                        }
                        live.sub_logs.entry(task).or_default().add(entry);
                    }
                    AgentEvent::BackgroundWake(request) => background_wake = Some(request),
                    AgentEvent::BackgroundGone => live.lose_background(),
                    AgentEvent::Background(tasks) => {
                        // One that ended in the background may have merged something, as one the
                        // agent waited for may.
                        for b in live.background_work() {
                            if tasks.iter().any(|t| t.id == b.task.id) {
                                continue;
                            }
                            let call = b.task.call.as_deref();
                            let (title, detail) = call
                                .and_then(|call| call_of(live.items.iter().rev(), call))
                                .unwrap_or(("Run command", &b.task.title));
                            pr_moved
                                .extend(crate::pr_card::may_have_moved(live, title, detail, ""));
                        }
                        live.set_background(tasks);
                    }
                    // Taken out above.
                    AgentEvent::TaskOutput { .. } => {}
                    // One row says it, in place of the error the turn ends with.
                    AgentEvent::LimitReached {
                        message,
                        resets_at,
                        scope,
                    } => {
                        live.streaming = None;
                        live.reasoning = None;
                        live.items.push(Item::Limit {
                            text: message.clone(),
                            resets_at,
                            scope: scope.clone(),
                        });
                        live.limit = Some(limits::Hit {
                            message,
                            resets_at,
                            scope,
                            wrapped: false,
                        });
                    }
                    AgentEvent::LimitUsed {
                        scope,
                        percent,
                        resets_at,
                    } => windows.push(limits::Window {
                        scope,
                        percent,
                        resets_at,
                    }),
                    AgentEvent::Commands(c) => commands = Some(c),
                    AgentEvent::Efforts {
                        model,
                        efforts: offered,
                        effort,
                    } => efforts = Some((model, offered, effort)),
                    // A session opened again after an idle stop says what it said as it first
                    // started (an MCP server it left out): the transcript has it already. Until
                    // its first turn is over: a message can be what opens it.
                    AgentEvent::Notice(text)
                        if (live.revived || project_setup::says_off(&text))
                            && live
                                .items
                                .iter()
                                .any(|i| matches!(i, Item::Notice { text: t } if *t == text)) => {}
                    AgentEvent::Notice(text) => {
                        live.streaming = None;
                        live.items.push(Item::Notice { text });
                    }
                    AgentEvent::PermissionResolved { request_id } => {
                        live.settle_prompt(&request_id);
                        if live.permissions.is_empty() {
                            run_state = Some(if live.turn_started.is_some() {
                                RunState::Working
                            } else {
                                RunState::Idle
                            });
                        }
                    }
                    AgentEvent::Started { native_id, model } => {
                        started = true;
                        live.warmed();
                        started_on = model.clone();
                        live.session_model = model.or(live.session_model.take());
                        if !native_id.is_empty() {
                            if current_native.as_ref() != Some(&native_id) {
                                new_session = true;
                                live.mark = None;
                            }
                            native = Some(native_id);
                        }
                    }
                    AgentEvent::TextDelta(t) => {
                        // A whitespace-only delta carries nothing new to show: it mustn't open a
                        // blank bubble or cut a reasoning span short (some providers interleave
                        // empty content chunks between reasoning ones), but it can still join a
                        // message already streaming.
                        if !t.trim().is_empty() || live.streaming.is_some() {
                            let ix = match live.streaming {
                                Some(ix) => ix,
                                None => {
                                    if crate::perf::on()
                                        && let Some(turn) = live.turn_started
                                    {
                                        tracing::info!(
                                            "perf: first_token ms={}",
                                            crate::perf::ms(turn.elapsed())
                                        );
                                    }
                                    let ix = live.items.push(Item::Assistant {
                                        text: String::new(),
                                    });
                                    live.streaming = Some(ix);
                                    ix
                                }
                            };
                            if let Some(Item::Assistant { text }) = live.items.get_mut(ix) {
                                text.push_str(&t);
                                // One value can come in two pieces.
                                trek_core::session_secrets::scrub_string(text, &secrets);
                                // A tutor's question, once written, is the card it asks for.
                                if let Some(drawn) = trek_core::study::expand_cards(text) {
                                    *text = drawn;
                                }
                            }
                        }
                        if !t.trim().is_empty() {
                            live.reasoning = None;
                        }
                    }
                    AgentEvent::TextDone(t) => {
                        let t = trek_core::study::expand_cards_done(&t).unwrap_or(t);
                        // The same message again in one turn (GPT models in Codex can say their
                        // final answer twice, once as commentary): shown once, so a question card
                        // isn't asked twice.
                        let turn_start = live
                            .items
                            .iter()
                            .rposition(|i| matches!(i, Item::User { .. }))
                            .map_or(0, |ix| ix + 1);
                        let said_before = |items: &[Item], before: usize| {
                            !t.trim().is_empty()
                                && items[turn_start.min(before)..before].iter().any(
                                    |i| matches!(i, Item::Assistant { text } if text.trim() == t.trim()),
                                )
                        };
                        match live.streaming.take() {
                            Some(ix)
                                if ix + 1 == live.items.len() && said_before(&live.items, ix) =>
                            {
                                live.items.truncate(ix);
                            }
                            Some(ix) => {
                                if let Some(Item::Assistant { text }) = live.items.get_mut(ix) {
                                    *text = t;
                                }
                            }
                            None if !t.trim().is_empty()
                                && !said_before(&live.items, live.items.len()) =>
                            {
                                live.items.push(Item::Assistant { text: t });
                            }
                            None => {}
                        }
                        live.reasoning = None;
                    }
                    AgentEvent::ReasoningDelta(t) => {
                        let ix = match live.reasoning {
                            Some(ix) => ix,
                            None => {
                                let ix = live.items.push(Item::Reasoning {
                                    text: String::new(),
                                });
                                live.reasoning = Some(ix);
                                if let Some(item) = live.items.id_at(ix) {
                                    live.thought.insert(item.to_string(), (now, now));
                                }
                                ix
                            }
                        };
                        if let Some(Item::Reasoning { text }) = live.items.get_mut(ix) {
                            text.push_str(&t);
                            trek_core::session_secrets::scrub_string(text, &secrets);
                        }
                    }
                    AgentEvent::ToolStarted {
                        id: tid,
                        title,
                        detail,
                    } => {
                        live.streaming = None;
                        live.reasoning = None;
                        live.items.push(Item::Tool {
                            id: tid.clone(),
                            title: title.clone(),
                            detail: detail.clone(),
                            output: String::new(),
                            status: ToolStatus::Running,
                        });
                        // A sub-agent row waiting for this call goes right after it, before any
                        // text later in the batch opens a new message.
                        live.place_task_rows(false);
                        let fx = crate::pr_card::tool_started(
                            live,
                            &tid,
                            &title,
                            &detail,
                            pr_cwd.as_deref(),
                        );
                        pr_fx.watch.extend(fx.watch);
                        pr_fx.changed.extend(fx.changed);
                        sim.extend(sim_activity(&tid, &title, &detail));
                        computer_used |= is_computer_tool(&title);
                    }
                    AgentEvent::ToolLines {
                        id: tid,
                        added,
                        removed,
                    } => {
                        let lines = (added > 0 || removed > 0).then_some((added, removed));
                        if let Err(e) = self.store.set_tool_lines(id, &tid, lines) {
                            tracing::warn!("save tool lines: {e}");
                        }
                        // The call's row shows them: followers of the transcript look at it again.
                        if let Some(ix) = live
                            .items
                            .iter()
                            .rposition(|i| matches!(i, Item::Tool { id, .. } if *id == tid))
                        {
                            live.items.mark_edited(ix);
                        }
                        match lines {
                            Some(l) => live.lines.insert(tid, l),
                            None => live.lines.remove(&tid),
                        };
                    }
                    AgentEvent::ToolFinished {
                        id: tid,
                        output,
                        ok,
                    } => {
                        // A step done: whatever outage the turn was carried on after is over.
                        if let Some(r) = live.recovery.as_mut() {
                            r.reached();
                        }
                        if output.contains("Operation not permitted") {
                            refused.push(output.clone());
                        }
                        let testing = live.items.iter().rev().any(|i| {
                            matches!(i, Item::Tool { id, title, detail, .. } if *id == tid
                                && matches!(sim_activity(&tid, title, detail),
                                    Some(crate::panels::simulator::SimActivity::TestStarted { .. })))
                        });
                        if testing {
                            sim.push(crate::panels::simulator::SimActivity::TestFinished {
                                call: tid.clone(),
                                output: output.clone(),
                                ok,
                            });
                        }
                        let fx = crate::pr_card::tool_finished(
                            live,
                            &tid,
                            ok,
                            &output,
                            pr_cwd.as_deref(),
                        );
                        pr_fx.watch.extend(fx.watch);
                        pr_fx.changed.extend(fx.changed);
                        if let Some((title, detail)) = call_of(live.items.iter().rev(), &tid) {
                            pr_moved.extend(crate::pr_card::may_have_moved(
                                live, title, detail, &output,
                            ));
                        }
                        if let Some(Item::Tool {
                            output: o, status, ..
                        }) = live
                            .items
                            .rfind_mut(|i| matches!(i, Item::Tool { id, .. } if *id == tid))
                        {
                            // A background sub-agent's tool call returns at once; it's done when its task is.
                            if !live.tasks.iter().any(|t| t.id == tid && t.done.is_none()) {
                                // The user saying no is a denial, not a failure.
                                // Nor is a sub-agent they stopped.
                                let stopped = (live.tasks.iter())
                                    .any(|t| t.id == tid && t.state() == TaskState::Cancelled);
                                *status = match stopped {
                                    true => ToolStatus::Interrupted,
                                    false => ToolStatus::ended(ok, &output),
                                };
                            }
                            *o = output;
                        }
                        // The agent said it's done in Paper: what it drew gets its card.
                        paper_rows.extend(crate::paper_card::tool_finished(live, &tid, ok));
                    }
                    AgentEvent::PermissionRequest {
                        request_id,
                        title,
                        detail,
                        prompt,
                        call,
                    } => {
                        // Only the agent's words for a command: wherever they're shown, they're its.
                        let detail = match &call {
                            Some(c) if c.described => {
                                let thread = self.threads.iter().find(|t| t.id == id);
                                let agent = thread.map(|t| t.agent.display_name());
                                permission_requests::agent_says(
                                    agent.as_deref().unwrap_or("The agent"),
                                    &detail,
                                )
                            }
                            _ => detail.into(),
                        };
                        notify_why = Some(attention::Why::asking(
                            &title,
                            detail.clone(),
                            prompt.as_ref(),
                        ));
                        let after_turn = live.turn_started.is_none();
                        live.ask(PendingPermission {
                            request_id,
                            title: title.into(),
                            detail,
                            prompt,
                            after_turn,
                            call,
                        });
                        run_state = Some(RunState::NeedsYou);
                        asked = true;
                    }
                    AgentEvent::DiffStat {
                        additions,
                        deletions,
                    } => diff = Some((additions, deletions)),
                    AgentEvent::Context { used, window } => {
                        // Kept for after a restart, when only the store has it.
                        if let Err(e) = self.store.set_context(id, used, window) {
                            tracing::warn!("save context: {e}");
                        }
                        live.context = Some((used, window));
                    }
                    AgentEvent::Steps(change) => {
                        live.steps_changed(&self.store, id, &steps_of, change, self.clock.now())
                    }
                    AgentEvent::CompactsAt(at) => live.compacts_at = at,
                    AgentEvent::Usage {
                        model,
                        tokens,
                        cost,
                    } => used.push((model, tokens, cost)),
                    AgentEvent::Spending { usd, unpriced } => spending = Some((usd, unpriced)),
                    AgentEvent::Billing(b) => live.billing = Some(b),
                    AgentEvent::TurnComplete { error } => {
                        live.revived = false;
                        let asked_to_stop =
                            live.stop_asked.is_some() && live.stop_asked == live.turn_started;
                        // Asked to stop, an agent may put it its own way ("exit status 130"): the
                        // user stopped it, and nothing failed.
                        let error = error.map(|e| match asked_to_stop {
                            true => trek_core::store::interrupted(),
                            false => e,
                        });
                        // An empty "Thought" row (a model that hides its reasoning) with nothing
                        // after it yet goes too (`drop_blank_thoughts`), and any from before.
                        live.items.retain(
                            |i| !matches!(i, Item::Reasoning { text } if text.trim().is_empty()),
                        );
                        live.streaming = None;
                        live.reasoning = None;
                        // What a server asks outlives the turn, once its agent was told it waits.
                        (live.permissions)
                            .retain(|p| p.after_turn && server_asks::is_ask(&p.request_id));
                        // The turn is over, whatever it left running in the background: its answer
                        // is in. What it waits on (its sub-agents) keeps it among the working
                        // (`Workspace::waiting`); a shell, a monitor or a browser left running doesn't.
                        let took = live
                            .turn_started
                            .take()
                            .map(|t| t.elapsed().as_secs() as u32)
                            .unwrap_or(0);
                        live.turn_error = false;
                        live.turn_over(error.as_deref());
                        live.close_turn(error.is_none());
                        // What the turn drew in Paper without saying it was done gets its card
                        // now, after its answer and before the turn's own last row.
                        let answered = matches!(live.items.last(), Some(Item::Assistant { .. }));
                        paper_rows.extend(crate::paper_card::turn_ended(live));
                        if error.is_none() && answered {
                            live.items.push(Item::TurnEnd {
                                at: now_ms(),
                                took_secs: took,
                            });
                        }
                        if let Some(e) = &error {
                            // Paused at a usage limit isn't failed, but its time on the trail counts.
                            stopped = Some((
                                took,
                                e != trek_core::store::INTERRUPTED && live.limit.is_none(),
                            ));
                        }
                        let wrap_up = live.wrap_up.take();
                        if let Some(h) = live.limit.take() {
                            // Paused, not failed: its limit row says why.
                            hit = Some(h);
                            run_state = Some(RunState::Idle);
                            continue_queue = false;
                        } else if let Some(e) = error {
                            live.resuming = None;
                            if e != trek_core::store::INTERRUPTED {
                                live.items.push(Item::Error { text: e });
                                run_state = Some(RunState::Failed);
                                continue_queue = false;
                            } else {
                                live.items.push(Item::Notice {
                                    text: trek_core::store::interrupted(),
                                });
                                run_state = Some(RunState::Idle);
                                continue_queue = false;
                                interrupted = true;
                            }
                        } else {
                            live.resuming = None;
                            run_state = Some(RunState::Idle);
                            // Done just as the user pressed Stop: that still counts, and what was
                            // queued goes where it does after any other.
                            continue_queue = !(live.stopped && asked_to_stop);
                            wrapped = wrap_up;
                        }
                        finished = true;
                    }
                    AgentEvent::Mark(_)
                    | AgentEvent::Read(_)
                    | AgentEvent::Waits(_)
                    | AgentEvent::Kept(_)
                    | AgentEvent::TurnBegan => {}
                    // Shown, and that's all: agents report trouble that ends nothing this way too
                    // (an image they couldn't read, a model change they turned down). A turn that
                    // fails says so as it completes, or its session ends (`Exited`).
                    AgentEvent::Error(e) if live.warming.is_some() => {
                        live.warming.get_or_insert_default().push(e);
                    }
                    AgentEvent::Error(e) => {
                        live.streaming = None;
                        live.reasoning = None;
                        live.items.push(Item::Error { text: e });
                        live.turn_error |= live.turn_started.is_some();
                    }
                    AgentEvent::Exited => {
                        continue_queue = false;
                        // Started ahead of a message that never came: nothing the user did
                        // failed, so nothing is said. One Trek ended itself may start again.
                        if live.commands.is_some() && live.turn_started.is_none() {
                            live.warm_failed = Some(cx.background_executor().now());
                        }
                        for e in live.warming.take().unwrap_or_default() {
                            tracing::info!("the session warmed up for {id} didn't start: {e}");
                        }
                        live.commands = None;
                        live.process_gone(says || reads && live.turn_started.is_some());
                        // What it ran in the background went with it.
                        agents_lost |= live.turn_started.is_none()
                            && live.background_agents().next().is_some();
                        live.lose_background();
                        // Nobody is left to answer what the agent was asking.
                        live.permissions.retain(|p| p.after_turn);
                        live.picks.retain(|(rid, _), _| {
                            live.permissions.iter().any(|p| p.request_id == *rid)
                        });
                        // The process ended mid-turn: the turn failed, and ends here like any other
                        // (saved, queued follow-ups handed back, an alert). Unless the error it
                        // reported says why, that it stopped is all there is to say.
                        live.wrap_up = None;
                        if let Some(began) = live.turn_started.take() {
                            // An agent asked to stop may just end: that's the stop, no failure.
                            let asked = live.stop_asked == Some(began);
                            live.turn_over(Some(if asked { "Interrupted" } else { "exited" }));
                            stopped = Some((
                                began.elapsed().as_secs() as u32,
                                live.limit.is_none() && !asked,
                            ));
                            live.close_turn(false);
                            live.streaming = None;
                            live.reasoning = None;
                            if let Some(h) = live.limit.take() {
                                hit = Some(h);
                                run_state = Some(RunState::Idle);
                            } else if asked {
                                live.turn_error = false;
                                live.items.push(Item::Notice {
                                    text: trek_core::store::interrupted(),
                                });
                                run_state = Some(RunState::Idle);
                                interrupted = true;
                            } else {
                                if !std::mem::take(&mut live.turn_error) {
                                    live.items.push(Item::Error {
                                        text: said!("error-agent-stopped"),
                                    });
                                }
                                run_state.get_or_insert(RunState::Failed);
                            }
                            finished = true;
                        }
                    }
                }
            }
            live.place_task_rows(false);
            live.drop_blank_thoughts(rows_before);
            live.revision += 1;
            agents_gone = had_agents
                && !exited
                && live.turn_started.is_none()
                && live.background_agents().next().is_none();
        }
        if steer_waits {
            self.watch_steers(id, cx);
        }
        if !kept.is_empty() {
            self.update_pause(id, cx, |p| kept.iter().for_each(|text| p.kept(text)));
        }
        if steers_moved {
            self.steers_moved(id, cx);
        }
        // Saved at once: from here on it's no longer kept as waiting (`keep_waiting`).
        if steer_landed {
            self.persist_items(id, cx);
        }
        // What the turn ended on, as it said it: kept with its stop. A turn that failed for a
        // reason that passes (the network, a crash, the output limit) is taken up again
        // (`recover`): stopped, not failed, unless recovery gives up.
        let mut recovery: Option<recover::Plan> = None;
        let mut stop_reason: Option<Said> = None;
        if let Some((took, failed)) = stopped {
            stop_reason = self
                .live
                .get(id)
                .and_then(|l| recover::turn_end_reason(&l.items));
            if failed {
                recovery = self.recovery_plan(id, exited);
            }
            if recovery.is_some() {
                stopped = Some((took, false));
                // (The agent may have gone on by itself to what it was sent since.)
                run_state = Some(match self.turn_running(id) {
                    true => RunState::Working,
                    false => RunState::Idle,
                });
                continue_queue = false;
            }
        }
        if finished && recovery.is_none() && stopped.is_none_or(|(_, failed)| !failed) {
            self.recovery_over(id);
        }
        // Full access asks the user nothing: what its agent still asks to do (Claude Code asks
        // about some paths even when told to bypass its checks) is allowed here, so a thread, or a
        // sub-agent working for one, never stops for it. Questions, plans and secrets still need
        // the user, and so does what a rule of theirs says to ask about every time.
        if asked
            && self.thread(id).is_some_and(|t| {
                self.level_for(Some(id), t.hand_holding) == HandHolding::FullAccess
            })
        {
            let covered: Vec<String> = self
                .live
                .get(id)
                .map(|l| {
                    l.permissions
                        .iter()
                        .filter(|p| p.prompt.is_none())
                        .filter(|p| !permission_requests::a_rule_asks(self, id, p))
                        .filter(|p| !browser_use::is_ask(&p.request_id))
                        .map(|p| p.request_id.clone())
                        .collect()
                })
                .unwrap_or_default();
            for rid in covered {
                self.settle_request(id, &rid, Decision::Allow, cx);
            }
            if self.live.get(id).is_some_and(|l| l.permissions.is_empty()) {
                run_state = run_state.filter(|s| *s != RunState::NeedsYou);
                notify_why = None;
            }
        }
        // The session went with no turn open and nothing left to answer: whatever had the thread
        // marked at work (an answer it never got to) or waiting (a request that went with it) is
        // over, and nothing else would ever say so.
        if exited
            && run_state.is_none()
            && self.live.get(id).is_some_and(|l| {
                l.turn_started.is_none() && l.permissions.is_empty() && !l.preparing
            })
            && self
                .thread(id)
                .is_some_and(|t| matches!(t.run_state, RunState::Working | RunState::NeedsYou))
        {
            run_state = Some(RunState::Idle);
        }
        self.pr_apply(id, pr_fx, cx);
        self.pr_ask(id, pr_moved, cx);
        for row in paper_rows {
            self.paper_refresh(id, &row, cx);
        }
        if agents_lost {
            self.background_agents_lost(id, cx);
        } else if agents_gone {
            self.background_agents_gone(id, cx);
        }
        if let Some((took, failed)) = stopped {
            if failed {
                crate::privacy::count_failed_turn(stop_reason.as_deref());
                self.look_for_free_models(id, cx);
            } else {
                crate::privacy::count_action("turn-stopped");
            }
            if let Err(e) =
                self.store
                    .record_stop_why(id, now_ms(), took, failed, stop_reason.as_deref())
            {
                tracing::warn!("record stopped turn: {e:#}");
            }
        }
        if !used.is_empty() {
            self.record_usage(id, used);
            self.staff_usage_kept(id, cx);
        } else if let Some((usd, unpriced)) = spending {
            self.staff_running(id, usd, unpriced, cx);
        }
        if exited {
            self.retire_ipc_session(id);
            // What waited there went with it, and what the turn that failed so was sent, if the
            // agent never showed it had that. A retry sends them again; with none, they go with
            // the user's next.
            let again = (recovery.as_ref()).is_some_and(recover::Plan::sends_again);
            let failed = stopped.is_some_and(|(_, failed)| failed);
            if !again && let Some(l) = self.live.get_mut(id) {
                let mut lost = std::mem::take(&mut l.waits_there);
                if failed {
                    lost.append(&mut l.left);
                }
                self.carry_along(id, lost);
            }
        }
        let mark = self.live.get(id).and_then(|l| l.mark.clone());
        // (Not from a session that began before its project's setup was answered about.)
        let old = self.live.get(id).is_some_and(|l| l.setup_changed);
        if let (Some(c), Some(t)) = (commands.filter(|_| !old), self.thread(id)) {
            let key = (
                t.agent.key(),
                t.cwd.clone().unwrap_or_else(trek_core::paths::home),
            );
            self.agent_commands.insert(key, c);
        }
        if let Some((model, offered, effort)) = efforts {
            self.model_efforts(id, &model, offered, effort, cx);
        }
        // Before anything hands queued messages back: they wait for the reset now.
        let mut paused = hit.is_some() || recovery.is_some();
        if let Some(hit) = hit {
            self.look_for_free_models(id, cx);
            self.pause_at_limit(id, hit, cx);
        }
        // The network failed it: the thread waits for the connection.
        if let Some(plan @ recover::Plan::Offline { .. }) = recovery.clone() {
            self.pause_offline(id, plan, cx);
        }
        // It stopped where Trek asked it to, ahead of its limit: the thread waits for the reset
        // like one the limit stopped.
        if let Some(wrap_up) = wrapped {
            paused |= self.pause_wrapped(id, wrap_up, cx);
        }
        if !windows.is_empty() {
            self.windows_used(id, windows, cx);
        }
        // What a server asks goes on needing the user when the turn is over.
        if run_state == Some(RunState::Idle)
            && (self.live.get(id)).is_some_and(|l| {
                l.permissions
                    .iter()
                    .any(|p| server_asks::is_ask(&p.request_id))
            })
        {
            run_state = Some(RunState::NeedsYou);
        }
        let viewing = self.on_screen(id);
        // Its turn over, it's read if the user is looking, or if its own handoff took them off it.
        // What the user stopped themselves is no news either, wherever they stopped it from.
        let seen = viewing
            || interrupted
            || (finished
                && self
                    .live
                    .get_mut(id)
                    .is_some_and(|l| std::mem::take(&mut l.seen_at_turn_end)));
        // Streaming text changes nothing on the thread row: skip the database write (this runs
        // up to 60 times a second) unless something actually changed.
        let changed = finished
            || diff.is_some()
            || self.thread(id).is_some_and(|t| {
                (started && t.reopen.is_some())
                    || native
                        .as_ref()
                        .is_some_and(|n| t.native_id.as_ref() != Some(n))
                    || run_state.is_some_and(|s| t.run_state != s)
            });
        // OpenCode's list wasn't known when it was sent, so the session found its model.
        if let Some(on) = started_on
            && self
                .thread(id)
                .is_some_and(|t| t.agent == AgentId::OpenCode && t.model.is_none())
        {
            self.mutate_thread(id, cx, |t| t.model = Some(on));
        }
        // The agent moved to another session than the thread's (it couldn't cut its own back, or
        // started over): the one left behind isn't this thread's any more, and mustn't come
        // back as an imported thread of its own.
        let left = native
            .as_ref()
            .and_then(|n| current_native.clone().filter(|old| old != n));
        if let Some(old) = &left {
            if let Err(e) = self.store.retire_session(old, id) {
                tracing::warn!("retire session {old}: {e}");
            }
        }
        if changed {
            self.mutate_thread(id, cx, |t| {
                if let Some(n) = native {
                    t.native_id = Some(n);
                }
                if left.is_some() {
                    t.become_trek_thread();
                }
                if started {
                    t.reopen = None;
                }
                // The latest point to take the session back to, kept for the next launch.
                match mark {
                    Some(m) => t.native_at = Some(m),
                    None if new_session => t.native_at = None,
                    None => {}
                }
                if let Some(s) = run_state {
                    t.run_state = s;
                }
                if let Some((a, d)) = diff {
                    t.additions = a;
                    t.deletions = d;
                }
                if finished {
                    t.updated_at = now_ms();
                    if seen {
                        t.last_seen_at = t.updated_at;
                    }
                }
            });
        }
        // Answered by the agent's own side, it goes on all the same.
        if run_state == Some(RunState::Working) {
            self.team_goes_on(id, cx);
        }
        // Mid-turn, what changed is saved a second later (only changed rows are written), so a
        // crash loses a second at most (up to five while a very long answer streams: `save_delay`).
        // A turn that stops to ask is saved as it stops: the user may well leave it waiting, or quit.
        if !finished {
            if asked {
                self.persist_items(id, cx);
            } else {
                self.persist_soon(id, cx);
            }
        }
        // Settings read at launch changed while it was busy: now it isn't, it restarts (and
        // resumes) before anything more goes to it. Unless it has work running in the background:
        // then it's told them instead.
        if let Some(live) = self
            .live
            .get_mut(id)
            .filter(|l| l.relaunch && l.turn_started.is_none())
        {
            live.relaunch = false;
            let (free, plan, fast) = (live.free_to_relaunch(), live.plan, live.fast);
            if free {
                if let Some(tx) = live.commands.take() {
                    let _ = tx.try_send(Command::Shutdown);
                }
            } else if let (Some(tx), Some(t)) = (live.commands.clone(), self.thread(id)) {
                let fast = self.fast_tier(&t.agent, t.model.as_ref(), fast);
                let _ = tx.try_send(Command::SetModes {
                    plan,
                    fast,
                    effort: t.effort,
                });
            }
        }
        self.restart_for_setup(id);
        // Its background work over between turns, an agent update held back for it may start.
        if !finished && self.live.get(id).is_some_and(|l| l.free_to_relaunch()) {
            self.pump_agent_updates(cx);
        }
        if finished {
            let (left, given_up) = match self.live.get_mut(id) {
                Some(l) => (std::mem::take(&mut l.left), l.given_up.take()),
                None => (vec![], None),
            };
            // Recovery gave up: what never got to the agent is the user's again.
            if let Some(u) = given_up {
                let lost = self.lost(u.said);
                self.hand_back(id, lost, cx);
            }
            self.resume_turn_ended(id, cx);
            self.turns_finished += 1;
            if let Some(agent) = self.thread(id).map(|t| t.agent.clone()) {
                self.usage_after_turn(&agent, cx);
            }
            self.checkpoint_turn_end(id, cx);
            // The turn's count waits on its end checkpoint.
            self.forget_turn_changes(id, false, cx);
            self.refresh_git(cx);
            if let Some(cwd) = self
                .thread(id)
                .and_then(|t| t.cwd.clone())
                .filter(|c| Some(c) != self.current_cwd().as_ref())
            {
                self.refresh_git_at(cwd, cx);
            }
            self.persist_items(id, cx);
            self.search_index_changed(cx);
            self.note_branch(id, turn_began, cx);
            // The agent may have changed the project's own setup, or what it runs.
            if let Some(cwd) = self
                .thread(id)
                .filter(|t| project_setup::goes_by_setup(t))
                .and_then(|t| t.cwd.clone())
            {
                self.look_at_setup(cwd, cx);
            }
            let (hold, stop_first) = self.live.get_mut(id).map_or((false, false), |l| {
                (
                    std::mem::take(&mut l.hold_queue),
                    std::mem::take(&mut l.stop_first),
                )
            });
            if interrupted && !stop_first {
                if let Some(l) = self.live.get_mut(id) {
                    l.stopped = true;
                }
            }
            // Stopped for an agent's message: that goes now, whatever the turn ended on.
            let first = stop_first
                .then(|| self.next_queued_from_agents(id))
                .flatten();
            let stopped_for_it = first.is_some();
            // Restarted after a crash, or past its output limit: it carries on at once, and what
            // was queued follows that.
            let carry_on = recovery.as_ref().is_some_and(recover::Plan::carries_on);
            let unheard = match &recovery {
                Some(plan) if carry_on => self.goes_again(id, plan, left, cx),
                _ => None,
            };
            let next = if let Some(first) = first {
                // It goes ahead of the retry: what the agent may never have had goes with it.
                self.carry_along(id, unheard.into_iter().collect());
                Some(Next::Message(first))
            } else if carry_on {
                Some(Next::CarryOn(unheard))
            } else if continue_queue {
                self.next_queued(id, !hold).map(Next::Message)
            } else {
                None
            };
            if (!continue_queue || hold) && viewing && recovery.is_none() && !stopped_for_it {
                self.restore_queued(id, cx);
            }
            // After a turn that ended well they go with the next, once nothing is asked.
            if next.is_none() && !continue_queue {
                self.leave_behind(id);
            }
            // A sub-agent reports how its turn ended; a parent stopped by the user isn't woken.
            // One Trek is taking up again hasn't ended yet.
            if recovery.is_none() {
                self.task_turn_ended(id, interrupted, cx);
            }
            // A bot's answer may say what to remember.
            if !interrupted {
                self.bot_memory_turn_ended(id, cx);
            }
            // A bot's turn in a group chat: its answer goes to the group.
            self.group_turn_ended(id, interrupted, paused, cx);
            // A bot's turn on the staff's work: its answer goes to the lead, the lead's to the
            // owner. One Trek is taking up again hasn't ended yet.
            if recovery.is_none() {
                self.staff_turn_ended(id, interrupted, paused, cx);
            }
            // A chat app's thread: its answer goes to the chat.
            self.gateway_turn_ended(id, interrupted, paused, cx);
            self.verification_turn_ended(id, !interrupted && !paused, cx);
            // The files `use_secret` gave this turn go with it.
            if trek_core::session_secrets::forget_turn(id) {
                tracing::debug!("a turn's secret files went with it");
            }
            if interrupted {
                self.forget_wakes(id);
            }
            if let Some(next) = next {
                // The thread keeps going with a queued follow-up: not "finished" yet.
                match next {
                    Next::Message(message) => {
                        // Stopped for an agent's message, it owes its answer once that's done.
                        if continue_queue && recovery.is_none() {
                            self.answer_before_next(id, cx);
                        }
                        self.deliver(id, message, None, false, cx)
                    }
                    Next::CarryOn(unheard) => self.carry_on(id, unheard, cx),
                }
            } else {
                self.maybe_auto_title(id, cx);
                // Waiting on its sub-agents, it isn't done: it says so when it is.
                let waiting = self.waiting(id) || self.wakes.get(id).is_some_and(|w| !w.is_empty());
                // The agent saying that what the user stopped has stopped isn't news either. Nor is
                // every turn a watcher or a monitor wakes it for: one alert a while is enough,
                // unless it failed.
                let (echo, woke) = self.live.get_mut(id).map_or((false, false), |l| {
                    (
                        std::mem::take(&mut l.quiet_turn),
                        std::mem::take(&mut l.self_started),
                    )
                });
                let woke_again = woke
                    && self
                        .live
                        .get(id)
                        .and_then(|l| l.woke_alert)
                        .is_some_and(|at| at.elapsed() < WOKE_ALERT_GAP);
                let failed = self
                    .thread(id)
                    .is_some_and(|t| t.run_state == RunState::Failed);
                let told = self.told_by_a_board(id);
                if let Some(t) = self.thread(id).filter(|_| {
                    !interrupted && !paused && !waiting && !echo && !told && (failed || !woke_again)
                }) {
                    // A thread an agent started (or handed off to) the user may not have seen
                    // start: it says so, with a way to it.
                    let message = match (failed, lineage::agent_started(t)) {
                        (false, false) => said!("alert-finished", title = &t.title),
                        (true, false) => said!("alert-failed", title = &t.title),
                        (false, true) => said!("alert-thread-finished", title = &t.title),
                        (true, true) => said!("alert-thread-failed", title = &t.title),
                    };
                    notify_text.get_or_insert(message);
                    if let Some(l) = self.live.get_mut(id).filter(|_| woke) {
                        l.woke_alert = Some(Instant::now());
                    }
                }
                self.maybe_restart_for_update(cx);
            }
            // An agent update held back for this turn may start now.
            self.pump_agent_updates(cx);
        }
        // Picked up again after a quit cut its turn off, it hears what was kept for it then.
        if finished && !interrupted && !paused {
            self.unpark_wakes(id);
        }
        // Free now (its turn over, an answer settled, a request withdrawn), it hears from its
        // sub-agents that reported meanwhile.
        if self.wakes.contains_key(id) {
            self.deliver_wakes(id, cx);
        }
        // A background command may finish in the very batch that pauses or closes the
        // thread. Decide only now, after recovery, wrap-up and queued messages have run.
        if let Some(request) = background_wake
            && !paused
            && !interrupted
            && !exited
            && self.thread(id).is_some_and(can_wake_for_command)
            && !self.carry_closed(id)
            && !self.holds_messages(id)
            && !self.held_from_schedules(id)
            && self.bot_of_thread(id).is_none()
            && let Some(l) = self.live.get(id)
            && l.turn_started.is_none()
            && l.permissions.is_empty()
            && l.held.is_empty()
            && l.queued.is_empty()
            && !l.stopped
            && !l.setup_changed
            && let Some(tx) = &l.commands
        {
            let _ = tx.try_send(Command::WakeBackground(request));
        }
        // A side chat answers in the panel it was asked in, beside its thread; the inbox doesn't
        // list it, so an alert would lead nowhere. A sub-agent's end goes to its parent, not the
        // user; only its requests for approval are theirs.
        let side_chat = self
            .thread(id)
            .is_some_and(|t| t.side_of.is_some() || (t.parent_id.is_some() && !asked));
        // Whoever waits on a thread an agent started hears it's finished, or needs the user.
        if (finished && recovery.is_none()) || asked {
            self.lineage_turn_ended(id, interrupted, cx);
            self.team_over(id, cx);
        }
        // Told that what Muse had it start was stopped, the agent took a turn over it: that stops
        // too, or it might go on with what Muse asked.
        if muse_again && self.turn_running(id) {
            self.interrupt(id, cx);
        }
        if computer_used {
            self.ask_for(crate::setup::Feature::ComputerUse, true, cx);
        }
        for output in refused {
            self.check_protected_refusal(&output, cx);
        }
        if !sim.is_empty() {
            let follow = self.settings.tools.simulator_follow
                && self.mode == Mode::Agents
                && self.in_main(id);
            for activity in sim {
                cx.emit(WorkspaceEvent::Simulator {
                    thread: id.to_string(),
                    activity,
                    follow,
                });
            }
        }
        if let Some(why) = notify_why {
            let title = self
                .thread(id)
                .map(|t| t.title.as_str())
                .unwrap_or_default();
            notify_text = Some(why.alert(title));
        }
        if let Some(message) = notify_text.filter(|_| !side_chat) {
            let button = self
                .thread(id)
                .filter(|t| lineage::agent_started(t))
                .map(|_| t!("toast-open-thread"));
            cx.emit(WorkspaceEvent::Attention {
                message: message.into(),
                thread: id.to_string(),
                button,
            });
        }
        if let Some(first) = live_group {
            // Text, the turn's end or a stop ended it (not a card, which shows it as it is): it
            // folds into its summary row.
            let card = self.live.get(id).is_some_and(|l| !l.permissions.is_empty());
            if self.live_group_start(id).as_ref() != Some(&first) && !card && self.motion(cx) {
                self.fold_group(id, first, cx);
            }
        }
        if transcript_only {
            // Only the transcript views redraw; the sidebar, title bar and composer would
            // otherwise redraw with every batch, up to 60 times a second while text streams.
            cx.emit(WorkspaceEvent::Transcript {
                id: id.to_string(),
                appended,
            });
        } else {
            cx.notify();
        }
    }

    /// The id of the first item of `id`'s live group of tool calls (`activity::live`).
    fn live_group_start(&self, id: &str) -> Option<String> {
        let start = crate::activity::live(self, id)?.start;
        self.live.get(id)?.items.id_at(start).map(str::to_string)
    }

    /// Show `id`'s live group in the transcript, open (and its call `call` too), rather than in
    /// the working bar: every call can be read there, output and all, while the turn goes on.
    pub fn open_live_group(&mut self, id: &str, call: Option<String>, cx: &mut Context<Self>) {
        let Some(first) = self.live_group_start(id) else {
            return;
        };
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        live.opened = Some(crate::activity::Opened { first, call });
        cx.emit(WorkspaceEvent::Transcript {
            id: id.to_string(),
            appended: false,
        });
    }

    /// The live group starting at item `first` is over: the working bar folds it away while the
    /// transcript holds it (and what came after) back, then shows it as a summary row.
    fn fold_group(&mut self, id: &str, first: String, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        live.fold = Some(crate::activity::Fold {
            first,
            until: Instant::now() + crate::activity::FOLD,
        });
        let id = id.to_string();
        live._fold_done = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::activity::FOLD).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(l) = this.live.get_mut(&id) {
                    l.fold = None;
                }
                cx.emit(WorkspaceEvent::Transcript {
                    id,
                    appended: false,
                });
            });
        }));
    }

    /// Put the user's queued follow-ups back into the composer (the thread must be on screen).
    /// What agents sent stays queued.
    fn restore_queued(&mut self, id: &str, cx: &mut Context<Self>) {
        let mine = self.take_mine(id);
        self.hand_back(id, mine, cx);
    }

    /// Follow-ups held for a turn that stopped or failed while `id` was off screen go back to the
    /// composer now that it's on screen. Left queued, they'd go out after some later turn, long
    /// after the turn they were written for.
    pub fn hand_back_queued(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.on_screen(id) || self.carry_closed(id) {
            return;
        }
        if let Some(left) = self
            .live
            .get_mut(id)
            .map(|l| std::mem::take(&mut l.left_over))
            .filter(|l| !l.is_empty())
        {
            self.hand_back(id, left, cx);
        }
        // While its agent updates too: only messages sent meanwhile are held for that.
        if self.stale_queue(id) && !self.holds_queue(id) {
            self.restore_queued(id, cx);
        }
    }

    /// `id` has follow-ups queued with no turn of its own, nor its agent's sub-agents, to follow.
    fn stale_queue(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|l| {
            !l.queued.is_empty()
                && l.turn_started.is_none()
                && l.background_agents().next().is_none()
        })
    }

    // ---------- PR and release cards (`pr_card`) ----------

    /// What a batch of agent events did to `id`'s cards: remeasure the rows it touched and
    /// (re)start the watchers of the cards still live.
    fn pr_apply(&mut self, id: &str, fx: crate::pr_card::Effects, cx: &mut Context<Self>) {
        if fx.changed.is_empty() && fx.watch.is_empty() {
            return;
        }
        for item in fx.changed {
            cx.emit(WorkspaceEvent::CardChanged {
                id: id.to_string(),
                item,
            });
        }
        for row in fx.watch {
            self.watch_pr(id, &row, cx);
        }
    }

    /// Cards read back from the store that are still live get their `gh` watchers back.
    fn pr_resume(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get(id) else {
            return;
        };
        // A card whose command is still running (it arrived while the history loaded) is its
        // call's to finish; one nothing can follow any more stops instead of spinning for good.
        let gh = trek_core::detect::which("gh").is_some() || self.pr_checks.gh_path().is_some();
        let rows: Vec<(String, bool)> = live
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Tool { id, detail, .. } => crate::pr_card::read(id, detail)
                    .filter(|c| !c.phase.terminal())
                    .filter(|_| !live.pr_calls.values().any(|r| r == id))
                    .map(|c| (id.clone(), gh && crate::pr_card::followable(&c))),
                _ => None,
            })
            .collect();
        for (row, follow) in rows {
            // Whatever was merging it is gone with the app that ran it: GitHub says if it did.
            if self.pr_card_at(id, &row).is_some_and(|c| c.merging) {
                self.pr_edit(id, &row, cx, |c| c.merging = false);
            }
            if follow {
                self.watch_pr(id, &row, cx);
            } else {
                self.pr_settle(id, &row, cx);
            }
        }
    }

    /// The card row `row` of `id` stops working (`pr_card::settle`) and the change is kept.
    fn pr_settle(&mut self, id: &str, row: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let Some(ix) = live
            .items
            .iter()
            .position(|i| matches!(i, Item::Tool { id, .. } if *id == row))
        else {
            return;
        };
        let mut changed = false;
        crate::pr_card::edit(live, ix, |c| changed = crate::pr_card::settle(c));
        if !changed {
            return;
        }
        live.revision += 1;
        let item = live.items.id_at(ix).map(str::to_string);
        if let Some(item) = item {
            cx.emit(WorkspaceEvent::CardChanged {
                id: id.to_string(),
                item,
            });
        }
        cx.emit(WorkspaceEvent::Transcript {
            id: id.to_string(),
            appended: false,
        });
        cx.notify();
        self.persist_soon(id, cx);
    }

    /// Follow the card row `row` (`Item::Tool` id) of `id` with `gh`: every few seconds at
    /// first, slower later, until it's merged, closed or done, a PR the thread only looked at has
    /// said where it stands (`pr_card::looked_enough`), or the thread is gone. A thread follows
    /// [`PR_WATCHERS`] cards at most: one more and the longest followed stops.
    pub(crate) fn watch_pr(&mut self, id: &str, row: &str, cx: &mut Context<Self>) {
        // A machine's cards are watched there: no `gh` runs here for them.
        if crate::machines::is_remote(id) {
            return;
        }
        if trek_core::detect::which("gh").is_none() && self.pr_checks.gh_path().is_none() {
            return;
        }
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if live.pr_watching.contains_key(row) {
            self.pr_checks.hurry(id, row, now_ms());
            return;
        }
        let mut dropped = None;
        if live.pr_watching.len() >= PR_WATCHERS {
            let oldest = live
                .pr_watching
                .iter()
                .min_by_key(|(_, (n, _))| *n)
                .map(|(k, _)| k.clone());
            if let Some(oldest) = oldest {
                // Its task goes with it, and stops at its next wait.
                live.pr_watching.remove(&oldest);
                dropped = Some(oldest);
            }
        }
        let seq = live
            .pr_watching
            .values()
            .map(|(n, _)| *n)
            .max()
            .unwrap_or(0)
            + 1;
        let tid = id.to_string();
        let row = row.to_string();
        let row_key = row.clone();
        let row_ins = row.clone();
        let task = cx.spawn(async move |this, cx| {
            let mut polls = 0u32;
            let mut followed = Duration::ZERO;
            let mut gave_up = false;
            loop {
                // The first look comes soon: a run watched after it ended shows how it ended.
                let wait = Duration::from_secs(match polls {
                    0 => 1,
                    1..30 => 4,
                    _ => 20,
                });
                cx.background_executor().timer(wait).await;
                let mut waited = wait;
                // Longer once the hour's looks run down, unless a command says it may have moved.
                while this
                    .update(cx, |this, _| {
                        polls >= pr_checks::FIRST_LOOK_TRIES
                            && this.pr_waits(&tid, &row, waited.as_millis() as i64)
                    })
                    .unwrap_or(false)
                {
                    cx.background_executor().timer(wait).await;
                    waited += wait;
                }
                polls += 1;
                followed += waited;
                // An hour or so at most; a PR open longer keeps its last state.
                if polls > 240 || followed > Duration::from_secs(80 * 60) {
                    gave_up = true;
                    break;
                }
                let found = this
                    .update(cx, |this, _| {
                        let card = this.live.get(&tid).and_then(|l| {
                            l.items.iter().find_map(|i| match i {
                                Item::Tool { id, detail, .. } if *id == row => {
                                    crate::pr_card::read(id, detail)
                                }
                                _ => None,
                            })
                        });
                        // Offline or near GitHub's limit nothing goes out; the card keeps what it has.
                        let over = card.as_ref().is_none_or(|c| c.phase.terminal());
                        let first = polls <= pr_checks::FIRST_LOOK_TRIES
                            && card.as_ref().is_some_and(crate::pr_card::never_seen)
                            || this.pr_checks.goes_first(&tid, &row);
                        let may_poll = !over
                            && if first {
                                this.pr_checks.take_first(now_ms())
                            } else {
                                this.pr_checks.take_poll(now_ms())
                            };
                        if may_poll {
                            this.pr_checks.look_begins(&tid, &row, now_ms());
                        }
                        (card, may_poll, this.pr_checks.gh_path())
                    })
                    .ok();
                let Some((Some(card), may_poll, gh_path)) = found else {
                    break;
                };
                if card.phase.terminal() {
                    break;
                }
                if !may_poll {
                    continue;
                }
                let fetched = cx
                    .background_executor()
                    .spawn({
                        let card = card.clone();
                        async move { crate::pr_card::fetch_with(&card, gh_path.as_deref()) }
                    })
                    .await;
                let keep = this
                    .update(cx, |this, cx| {
                        // Merge was pressed, or gave up, while GitHub was asked: what it said is
                        // older than that.
                        let merging = this.pr_card_at(&tid, &row).map(|c| c.merging);
                        if merging.is_some_and(|m| m != card.merging)
                            && matches!(&fetched, Ok(next) if !next.phase.terminal())
                        {
                            return true;
                        }
                        // No such run, or none the user may see: there's nothing to wait for.
                        if matches!(&fetched, Err(crate::pr_card::GhFailure::Gone))
                            && crate::pr_card::nameless(&card)
                        {
                            return false;
                        }
                        let fetched = match fetched {
                            Ok(next) => {
                                this.pr_checks_saw(&tid, &row, &next, cx);
                                Some(next)
                            }
                            Err(failure) => {
                                this.pr_checks_gh_failed(failure, card.url.as_deref(), cx);
                                None
                            }
                        };
                        let Some(live) = this.live.get_mut(&tid) else {
                            return false;
                        };
                        let Some(ix) = live
                            .items
                            .iter()
                            .position(|i| matches!(i, Item::Tool { id, .. } if *id == row))
                        else {
                            return false;
                        };
                        match fetched {
                            Some(next) => {
                                let card = live.items.get(ix).and_then(|i| match i {
                                    Item::Tool { id, detail, .. } => {
                                        crate::pr_card::read(id, detail)
                                    }
                                    _ => None,
                                });
                                // Looked at again until the reason has been up for long enough.
                                if card.as_ref().is_some_and(|c| {
                                    crate::pr_card::failure_stays(c, &next, now_ms())
                                }) {
                                    return true;
                                }
                                if card.as_ref() != Some(&next) {
                                    crate::pr_card::edit(live, ix, |c| *c = next.clone());
                                    let item = live.items.id_at(ix).map(str::to_string);
                                    live.revision += 1;
                                    if let Some(item) = item {
                                        cx.emit(WorkspaceEvent::CardChanged {
                                            id: tid.clone(),
                                            item,
                                        });
                                    }
                                    cx.emit(WorkspaceEvent::Transcript {
                                        id: tid.clone(),
                                        appended: false,
                                    });
                                    // The composer's chip mirrors it; the store keeps it.
                                    cx.notify();
                                    this.persist_soon(&tid, cx);
                                }
                                !next.phase.terminal() && !crate::pr_card::looked_enough(&next)
                            }
                            None => true,
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(l) = this.live.get_mut(&tid) {
                    l.pr_watching.remove(&row_key);
                }
                // Nothing follows it now: a card still working stops rather than spin for good.
                // One the slow watch has is still followed, just less closely.
                if gave_up && !this.pr_checks.follows(&tid, &row_key) {
                    this.pr_settle(&tid, &row_key, cx);
                }
                // What a command asked for since its last look began.
                this.pr_glance(cx);
            });
        });
        live.pr_watching.insert(row_ins.clone(), (seq, task));
        self.pr_checks_note(id, &row_ins, cx);
        if let Some(row) = dropped.filter(|r| !self.pr_checks.follows(id, r)) {
            self.pr_settle(id, &row, cx);
        }
    }

    /// The card's Merge button: a look at GitHub first, as the card can be older than what happened
    /// there, then `gh pr merge --merge --delete-branch`, both off the main thread, the card showing
    /// Merging meanwhile (the next fetch sees it merged, or the call fails it). One that's merged or
    /// closed already, or has a conflict or checks to wait for since, only shows that.
    /// It asks the `gh` the card's own looks ask: a made-up one in tests and the isolated app
    /// (`shots`' `checks-demo`), which has no other. `commit`: only if that's still its latest.
    pub fn pr_merge(
        &mut self,
        id: &str,
        row: &str,
        commit: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if crate::machines::is_remote(id) {
            let merge = trek_remote::CardActionKind::Merge;
            return self.machine_card_action(id, row, merge, cx);
        }
        let Some(card) = self.pr_card_at(id, row).filter(|c| !c.merging) else {
            return;
        };
        let Some(pr) = card
            .url
            .clone()
            .or_else(|| card.number.map(|n| n.to_string()))
        else {
            return;
        };
        self.pr_edit(id, row, cx, |c| {
            c.merging = true;
            c.phase = crate::pr_card::Phase::Merging;
            c.step = "Merging the pull request".into();
        });
        // Counted with the rest, but a press is never refused for it.
        let now = now_ms();
        self.pr_checks.take_first(now);
        self.pr_checks.look_begins(id, row, now);
        let dir = PathBuf::from(&card.repo_dir);
        let (tid, row) = (id.to_string(), row.to_string());
        let gh_path = self.pr_checks.gh_path();
        let task = cx.spawn(async move |this, cx| {
            let look = cx
                .background_executor()
                .spawn({
                    let gh_path = gh_path.clone();
                    async move { crate::pr_card::fetch_with(&card, gh_path.as_deref()) }
                })
                .await;
            let go = this.update(cx, |this, cx| this.pr_merge_looked(&tid, &row, look, cx));
            if !matches!(go, Ok(true)) {
                return;
            }
            let out = cx
                .background_executor()
                .spawn(async move {
                    crate::pr_card::gh_with(gh_path.as_deref(), &dir)?
                        .args(["pr", "merge", &pr, "--merge", "--delete-branch"])
                        .args(commit.iter().flat_map(|c| ["--match-head-commit", c]))
                        .output()
                        .ok()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let ok = out.as_ref().is_some_and(|o| o.status.success());
                let why = out
                    .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
                    .filter(|e| !e.is_empty())
                    .unwrap_or_else(|| said!("pr-merge-refused").into());
                this.pr_edit(&tid, &row, cx, |c| {
                    c.branch_deleted |= ok;
                    // The card's watcher can have seen it merged before `gh` was done.
                    if c.phase.terminal() {
                        return;
                    }
                    if ok {
                        c.merging = false;
                        c.phase = crate::pr_card::Phase::Merging;
                    } else {
                        crate::pr_card::merge_failed(c, &why);
                    }
                });
            });
        });
        self.keep(task);
    }

    /// GitHub's word on the card whose Merge was pressed: `true` to go on and merge it, the card
    /// followed until it's through. Otherwise the card says what's in the way.
    fn pr_merge_looked(
        &mut self,
        id: &str,
        row: &str,
        look: Result<crate::pr_card::Card, crate::pr_card::GhFailure>,
        cx: &mut Context<Self>,
    ) -> bool {
        match look {
            Ok(now) if crate::pr_card::may_merge(&now) => {
                self.watch_pr(id, row, cx);
                true
            }
            Ok(now) => {
                self.pr_edit(id, row, cx, |c| *c = now.clone());
                self.pr_checks_saw(id, row, &now, cx);
                false
            }
            // Merging one that's merged would still delete its branch: not without knowing.
            Err(failure) => {
                let why = failure
                    .explain()
                    .unwrap_or_else(|| said!("pr-merge-unsure"));
                self.pr_edit(id, row, cx, |c| crate::pr_card::merge_failed(c, &why));
                let url = self.pr_card_at(id, row).and_then(|c| c.url);
                self.pr_checks_gh_failed(failure, url.as_deref(), cx);
                false
            }
        }
    }

    /// Change the card `row` of `id`, shown and kept.
    fn pr_edit(
        &mut self,
        id: &str,
        row: &str,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut crate::pr_card::Card),
    ) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let Some(ix) = live
            .items
            .iter()
            .position(|i| matches!(i, Item::Tool { id, .. } if *id == row))
        else {
            return;
        };
        crate::pr_card::edit(live, ix, f);
        live.revision += 1;
        if let Some(item) = live.items.id_at(ix) {
            let item = item.to_string();
            cx.emit(WorkspaceEvent::CardChanged {
                id: id.to_string(),
                item,
            });
        }
        cx.emit(WorkspaceEvent::Transcript {
            id: id.to_string(),
            appended: false,
        });
        cx.notify();
        self.persist_soon(id, cx);
    }

    /// A failed run's (or release workflow's) Re-run: `gh run rerun <id> --failed` off the main
    /// thread. Once GitHub has taken it, the card's failed jobs queue again and it's followed
    /// until the run ends; if it refuses, the card stays failed and says why.
    pub fn pr_rerun(&mut self, id: &str, row: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            let rerun = trek_remote::CardActionKind::Rerun;
            return self.machine_card_action(id, row, rerun, cx);
        }
        let Some(card) = self.live.get(id).and_then(|live| {
            live.items.iter().find_map(|i| match i {
                Item::Tool { id, detail, .. } if *id == row => crate::pr_card::read(id, detail),
                _ => None,
            })
        }) else {
            return;
        };
        let runs = crate::pr_card::rerun_runs(&card);
        if runs.is_empty() {
            return;
        }
        let args: Vec<Vec<String>> = runs
            .iter()
            .map(|run| crate::pr_card::rerun_args(&card, *run))
            .collect();
        let pr = card.kind == crate::pr_card::Kind::Pr;
        let dir = PathBuf::from(&card.repo_dir);
        let tid = id.to_string();
        let row = row.to_string();
        let task = cx.spawn(async move |this, cx| {
            let out = cx
                .background_executor()
                .spawn(async move {
                    let gh = trek_core::detect::which("gh")?;
                    // Each run in turn; the first GitHub refuses is the one said.
                    let mut last = None;
                    for args in args {
                        let out = trek_core::procs::command(&gh)
                            .env("PATH", trek_core::detect::login_path())
                            .current_dir(&dir)
                            .args(args)
                            .output()
                            .ok()?;
                        let failed = !out.status.success();
                        last = Some(out);
                        if failed {
                            break;
                        }
                    }
                    last
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let ok = out.as_ref().is_some_and(|o| o.status.success());
                let Some(live) = this.live.get_mut(&tid) else {
                    return;
                };
                let Some(ix) = live
                    .items
                    .iter()
                    .position(|i| matches!(i, Item::Tool { id, .. } if *id == row))
                else {
                    return;
                };
                crate::pr_card::edit(live, ix, |c| {
                    if ok && pr {
                        crate::pr_card::rerun_queued(c);
                    } else if ok {
                        crate::pr_card::rerun_started(c);
                    } else {
                        let why = out
                            .and_then(|o| {
                                let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
                                (!e.is_empty()).then(|| Said::from(e))
                            })
                            .unwrap_or_else(|| said!("pr-gh-unavailable").into());
                        c.step = said!("pr-rerun-failed", why = why).into();
                    }
                });
                if let Some(item) = live.items.id_at(ix) {
                    let item = item.to_string();
                    cx.emit(WorkspaceEvent::CardChanged {
                        id: tid.clone(),
                        item,
                    });
                }
                live.revision += 1;
                cx.emit(WorkspaceEvent::Transcript {
                    id: tid.clone(),
                    appended: false,
                });
                if ok {
                    this.watch_pr(&tid, &row, cx);
                }
                this.persist_soon(&tid, cx);
                cx.notify();
            });
        });
        self.keep(task);
    }

    /// The card's Resolve conflicts: the thread's agent is asked to merge the base into the
    /// head and push; the card counts down as the files clear.
    pub fn pr_resolve(&mut self, id: &str, row: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            let resolve = trek_remote::CardActionKind::Resolve;
            return self.machine_card_action(id, row, resolve, cx);
        }
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let Some(ix) = live
            .items
            .iter()
            .position(|i| matches!(i, Item::Tool { id, .. } if *id == row))
        else {
            return;
        };
        let Some(card) = live.items.get(ix).and_then(|i| match i {
            Item::Tool { id, detail, .. } => crate::pr_card::read(id, detail),
            _ => None,
        }) else {
            return;
        };
        crate::pr_card::edit(live, ix, |c| {
            c.resolving = true;
            c.step = "Resolving the conflicts".into();
        });
        if let Some(item) = live.items.id_at(ix) {
            let item = item.to_string();
            cx.emit(WorkspaceEvent::CardChanged {
                id: id.to_string(),
                item,
            });
        }
        live.revision += 1;
        let pr = card
            .number
            .map(|n| format!(" #{n}"))
            .unwrap_or_else(|| " pull request".to_string());
        let (head, base) = (card.head.clone(), card.base.clone());
        self.send_to(
            id,
            format!(
                "The pull request{pr} has merge conflicts with `{base}`. Merge `{base}` into `{head}` (or rebase `{head}` on it), resolve the conflicts and push, so the pull request can merge."
            ),
            vec![],
            cx,
        );
        self.persist_soon(id, cx);
    }

    /// The composer's mirror of `id`'s latest card, when there is one: its chip.
    /// The newest PR/run/release card of `id` with its row id (`pr_card::latest`).
    pub fn pr_chip_keyed(&self, id: &str) -> Option<(String, crate::pr_card::Card)> {
        crate::pr_card::latest(self.live.get(id)?)
    }

    pub fn pr_chip(&self, id: &str) -> Option<crate::pr_card::Card> {
        crate::pr_card::latest(self.live.get(id)?).map(|(_, c)| c)
    }

    /// Save `id`'s transcript a second from now (longer once a changed row is large, see
    /// `save_delay`), unless a save is on its way already.
    fn persist_soon(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id).filter(|l| {
            l._save_soon.is_none()
                && (l.items.is_dirty() || l.sub_logs.values().any(SubLog::unsaved))
        }) else {
            return;
        };
        let changes = live.items.changes();
        let delay = save_delay(
            changes
                .changed
                .iter()
                .chain(&changes.appended)
                .map(|(_, item)| item_bytes(item))
                .max()
                .unwrap_or(0),
        );
        let id = id.to_string();
        live._save_soon = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(l) = this.live.get_mut(&id) {
                    l._save_soon = None;
                }
                this.persist_items(&id, cx);
            });
        }));
    }

    /// Save every open transcript's unsaved changes (Trek is quitting).
    fn persist_all(&mut self) {
        // Said in a thread whose stored history isn't in memory (it was let go, or couldn't be
        // read): that goes after the stored rows, and nothing else of the thread is touched.
        let behind: HashSet<String> = (self.live.iter())
            .filter(|(id, l)| {
                l.is_let_go()
                    || l.reads_failed > 0
                        && (self.thread(id)).is_some_and(|t| t.source == ThreadSource::Trek)
            })
            .map(|(id, _)| id.clone())
            .collect();
        // Another machine's threads are that machine's to keep.
        for (id, live) in self
            .live
            .iter_mut()
            .filter(|(id, l)| !l.loading || behind.contains(*id))
            .filter(|(id, _)| !crate::machines::is_remote(id))
        {
            if behind.contains(id) {
                if let Err(e) = self.store.append_arrived(id, &mut live.items) {
                    tracing::warn!("save transcript {id}: {e}");
                }
                live.save_sub_logs(&self.store, id);
                live.save_steps(&self.store, id);
                continue;
            }
            if let Err(e) = self.store.save_transcript(id, &mut live.items) {
                tracing::warn!("save transcript {id}: {e}");
            }
            live.save_sub_logs(&self.store, id);
            live.save_steps(&self.store, id);
        }
    }

    /// Save what changed in a thread's transcript: new rows, edited rows (streaming text, tool
    /// status and output) and removed rows. Cheap enough to run mid-turn. A big first save (an
    /// imported thread's history) is indexed for search in the background. Nothing is saved while
    /// the history is still being read: it has to be written first (`ensure_loaded`).
    /// Save thread `id`'s transcript now, as its timer would (tests).
    #[cfg(any(test, feature = "test-support"))]
    pub fn persist_now(&mut self, id: &str, cx: &mut Context<Self>) {
        self.persist_items(id, cx);
    }

    fn persist_items(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return;
        }
        // Said in a thread whose transcript was let go: that's read back, and saves this after it.
        if (self.live.get(id)).is_some_and(|l| l.is_let_go() && !l.loading && !l.items.is_empty()) {
            return self.ensure_loaded(id, cx);
        }
        let Some(live) = self.live.get_mut(id).filter(|l| !l.loading) else {
            return;
        };
        let began = std::time::Instant::now();
        let saved = self.store.save_transcript(id, &mut live.items);
        // Its sub-agents' steps, as they've grown: only what's new or changed.
        live.save_sub_logs(&self.store, id);
        live.save_steps(&self.store, id);
        if crate::perf::on() && began.elapsed() >= Duration::from_millis(4) {
            let largest = live
                .items
                .iter()
                .rev()
                .take(4)
                .map(item_bytes)
                .max()
                .unwrap_or(0);
            tracing::info!(
                "perf: save ms={} largest_recent={largest}",
                crate::perf::ms(began.elapsed())
            );
        }
        match saved {
            Ok(true) => self.index_for_search(cx),
            Ok(false) => {}
            Err(e) => {
                tracing::warn!("save transcript: {e}");
                self.save_failed(&e, cx);
            }
        }
    }

    /// A save failed: the user is told, once in a while, why and what to do, rather than finding
    /// the work gone at the next launch (a full disk failed every save in silence).
    pub fn save_failed(&mut self, e: &dyn std::fmt::Display, cx: &mut Context<Self>) {
        if self
            .save_warned
            .is_some_and(|at| at.elapsed() < SAVE_WARNING_EVERY)
        {
            return;
        }
        self.save_warned = Some(Instant::now());
        cx.emit(WorkspaceEvent::Failure {
            message: save_failure_message(&format!("{e:#}")),
        });
    }

    /// The user answered what thread `id` asked at `asked`: kept for Basecamp.
    fn record_wait(&self, id: &str, asked: i64, kind: WaitKind, outcome: WaitOutcome) {
        if let Err(e) = self.store.record_wait(id, asked, now_ms(), kind, outcome) {
            tracing::warn!("basecamp: record wait: {e:#}");
        }
    }

    pub fn respond(
        &mut self,
        id: &str,
        request_id: &str,
        decision: Decision,
        cx: &mut Context<Self>,
    ) {
        if crate::machines::is_remote(id) {
            return self.machine_respond(id, request_id, decision, cx);
        }
        // A server's question takes no plain yes, whoever gives it: its own choices are in the
        // card (`server_answer`). A no closes it.
        if server_asks::is_ask(request_id) {
            if decision == Decision::Deny {
                self.close_server_ask(request_id, cx);
            }
            return;
        }
        // What a rule asks about every time is allowed once, however it was answered (the editor's
        // card, a phone): for the session, the agent would never ask again.
        let decision = match decision {
            Decision::AllowForSession if !self.session_approval_offered(id, request_id) => {
                Decision::Allow
            }
            d => d,
        };
        self.tell_decision(id, request_id, decision);
        self.settle_request(id, request_id, decision, cx);
    }

    /// `decision` on request `request_id` of a thread here goes to who asked, and its card goes.
    fn settle_request(
        &mut self,
        id: &str,
        request_id: &str,
        decision: Decision,
        cx: &mut Context<Self>,
    ) {
        let mut still_waiting = false;
        let mut running = false;
        let mut settled = None;
        if let Some(live) = self.live.get_mut(id) {
            settled = live.settle_prompt(request_id);
            still_waiting = !live.permissions.is_empty();
            running = live.turn_started.is_some() && live.commands.is_some();
            // Trek's own approvals are answered here, with or without an agent running (Muse's
            // cards go up on threads that aren't at work); the rest go to the agent.
            let ours = browser_use::answered(request_id, decision)
                || permission_requests::answered(request_id, decision);
            if let Some(tx) = live.commands.as_ref().filter(|_| !ours) {
                let _ = tx.try_send(Command::Respond {
                    request_id: request_id.to_string(),
                    decision,
                });
            }
            live.revision += 1;
        }
        if let Some((kind, asked)) = settled {
            let outcome = match decision {
                Decision::Deny => WaitOutcome::Denied,
                _ if kind == WaitKind::Approval || kind == WaitKind::Plan => WaitOutcome::Allowed,
                _ => WaitOutcome::Answered,
            };
            self.record_wait(id, asked, kind, outcome);
        }
        // A prompt can outlive its turn (Codex offers its plan once the turn is over): answering
        // it then leaves the thread idle unless it starts new work, free for reports from its
        // sub-agents that waited.
        if !still_waiting {
            let state = if running {
                RunState::Working
            } else {
                RunState::Idle
            };
            self.mutate_thread(id, cx, |t| t.run_state = state);
            match running {
                true => self.team_goes_on(id, cx),
                false => {
                    self.deliver_wakes(id, cx);
                    self.team_over(id, cx);
                }
            }
        }
        cx.notify();
    }

    /// Answer the agent's questions from the question card: `(question, chosen labels)`. The
    /// answers go in the transcript as the user's message, as typed ones do (`send_to`); secret
    /// ones never do.
    pub fn answer(
        &mut self,
        id: &str,
        request_id: &str,
        answers: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        if crate::machines::is_remote(id) {
            // A secret's card: its value goes to the machine that asked, over its own pinned
            // connection, as a secret (never as a question's answer, which a transcript keeps).
            let secret = self
                .live
                .get(id)
                .and_then(|l| l.permissions.iter().find(|p| p.request_id == request_id))
                .is_some_and(|p| matches!(p.prompt, Some(trek_agents::Prompt::Secret { .. })));
            if secret {
                let value = answers
                    .into_iter()
                    .next()
                    .map(|(_, value)| value.trim().to_string())
                    .filter(|v| !v.is_empty());
                let Some(value) = value else { return };
                return self.machine_answer(
                    id,
                    request_id,
                    trek_remote::AnswerResponse::Secret {
                        value: Some(trek_remote::SecretValue::new(value)),
                    },
                    cx,
                );
            }
            let answers = answers
                .into_iter()
                .map(|(question, answer)| trek_remote::QA { question, answer })
                .collect();
            return self.machine_answer(
                id,
                request_id,
                trek_remote::AnswerResponse::Questions { answers },
                cx,
            );
        }
        // What a server asks is answered in its own card (`server_answer`), never in words.
        if server_asks::is_ask(request_id) {
            return;
        }
        let is_secret = self
            .live
            .get(id)
            .and_then(|l| l.permissions.iter().find(|p| p.request_id == request_id))
            .is_some_and(|p| matches!(p.prompt, Some(trek_agents::Prompt::Secret { .. })));
        if is_secret {
            let value = answers.first().map(|(_, value)| value.as_str());
            self.secret_answer(id, request_id, value.unwrap_or_default(), cx);
            return;
        }
        let questions = self
            .live
            .get(id)
            .and_then(|l| l.permissions.iter().find(|p| p.request_id == request_id))
            .and_then(|p| match &p.prompt {
                Some(trek_agents::Prompt::Questions(q)) => Some(q.clone()),
                _ => None,
            });
        if let Some(questions) = &questions {
            self.tell_answers(id, request_id, questions, &answers);
        }
        if let (Some(questions), Some(live)) = (questions, self.live.get_mut(id)) {
            let (text, secret) = answers_text(&questions, &answers);
            if !text.is_empty() {
                let muses = (live.muse_answers.take_if(|r| r == request_id)).is_some();
                live.items.push(Item::User {
                    text: match muses {
                        true => trek_core::bots::muse_control::from_muse(&text),
                        false => text,
                    },
                    images: vec![],
                    at: Some(now_ms()),
                    resume: None,
                    aside: true,
                });
            }
            if secret {
                live.items.push(Item::Notice {
                    text: said!("notice-private-answer"),
                });
            }
        }
        self.send_answers(id, request_id, answers, cx);
        self.persist_items(id, cx);
    }

    fn send_answers(
        &mut self,
        id: &str,
        request_id: &str,
        answers: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let (mut still_waiting, mut taken) = (false, false);
        if let Some(live) = self.live.get_mut(id) {
            if let Some((kind, asked)) = live.settle_prompt(request_id) {
                if let Err(e) =
                    self.store
                        .record_wait(id, asked, now_ms(), kind, WaitOutcome::Answered)
                {
                    tracing::warn!("basecamp: record wait: {e:#}");
                }
            }
            still_waiting = !live.permissions.is_empty();
            if let Some(tx) = &live.commands {
                taken = tx
                    .try_send(Command::Answer {
                        request_id: request_id.to_string(),
                        answers,
                    })
                    .is_ok();
            }
            live.revision += 1;
        }
        if !still_waiting {
            // The session that asked has gone (it quit, or was restarted): nothing is working on
            // the answer, and the thread mustn't look as if something were.
            let state = if taken {
                RunState::Working
            } else {
                RunState::Idle
            };
            self.mutate_thread(id, cx, |t| t.run_state = state);
            if taken {
                self.team_goes_on(id, cx);
            } else {
                self.team_over(id, cx);
                cx.emit(WorkspaceEvent::Toast {
                    message: t!("answer-session-ended"),
                    undo: None,
                });
            }
        }
        cx.notify();
    }

    /// Approve the agent's plan: it leaves plan mode and starts the work.
    pub fn approve_plan(&mut self, id: &str, request_id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_answer(
                id,
                request_id,
                trek_remote::AnswerResponse::Plan {
                    approve: true,
                    feedback: None,
                },
                cx,
            );
        }
        // A plan offered after its turn needs a session to take its approval: none starts while
        // the agent's CLI is being updated, so the plan stays offered until it's done.
        let after_turn = self.live.get(id).is_some_and(|l| {
            l.permissions
                .iter()
                .any(|p| p.request_id == request_id && p.after_turn)
        });
        if let Some(agent) = self
            .thread(id)
            .map(|t| t.agent.clone())
            .filter(|a| after_turn && self.agent_updating(&a.key()))
        {
            let message = t!("plan-agent-updating", agent = agent.display_name());
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            });
            return;
        }
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        live.plan = false;
        // Offered after its turn ended (Codex), the plan's approval starts a new turn. If the
        // session that offered it has gone (restarted, or quit), a new one, out of plan mode,
        // takes the approval: the agent still has the plan in the thread's history.
        if live
            .permissions
            .iter()
            .any(|p| p.request_id == request_id && p.after_turn)
        {
            self.ensure_session(id, cx);
            if let Some(live) = self.live.get_mut(id).filter(|l| l.commands.is_some()) {
                live.warmed();
                live.turn_started = Some(Instant::now());
                live.tasks.retain(|t| t.done.is_none());
                if live.steers_turn_begins()
                    && let Some(ipc) = &self.ipc
                {
                    ipc.user_wrote(id, false);
                }
            }
        }
        self.respond(id, request_id, Decision::Allow, cx);
    }

    /// The user's Stop on `id`. A turn running, it ends, and its agent's own sub-agents out in the
    /// background work on: each has a Stop of its own. None running, they're what there is to stop:
    /// one goes at once, and of several the composer it was pressed at (`from`) asks which
    /// (`ChooseStop`).
    pub fn stop_pressed(&mut self, id: &str, from: &Scope, cx: &mut Context<Self>) {
        let turn = self.live.get(id).is_some_and(|l| l.turn_started.is_some());
        let here = !crate::machines::is_remote(id);
        if here && !turn && self.helpers_out(id).len() > 1 {
            cx.emit(WorkspaceEvent::ChooseStop {
                id: id.to_string(),
                own_window: matches!(from, Scope::Thread(_)),
            });
        } else {
            self.stop_here(id, cx);
        }
    }

    /// `stop_pressed` where nothing can ask which (a phone, the editor's side bar, a thread on
    /// another computer): between turns every sub-agent stops.
    pub fn stop_here(&mut self, id: &str, cx: &mut Context<Self>) {
        let turn = self.live.get(id).is_some_and(|l| l.turn_started.is_some());
        if !turn || crate::machines::is_remote(id) {
            return self.interrupt(id, cx);
        }
        self.note_stopped(id);
        self.stop_waiting(id, cx);
        self.stop_turn(id, false, cx);
        self.leave_behind(id);
    }

    /// The user stopped `id`: nothing an agent had sent goes out after it by itself.
    fn note_stopped(&mut self, id: &str) {
        if let Some(live) = self.live.get_mut(id) {
            live.stopped = true;
            live.stop_first = false;
        }
    }

    /// Stop `id` and everything under it, its agent's own sub-agents too: nothing an agent had sent
    /// goes out after it by itself (`follow_ups`).
    pub fn interrupt(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_interrupt(id, cx);
        }
        self.note_stopped(id);
        // Waiting for the connection there's no turn to stop: the wait ends.
        self.stop_waiting(id, cx);
        self.stop_turn(id, true, cx);
        // Kept at once: a crash mustn't undo the Stop.
        self.leave_behind(id);
    }

    /// `interrupt`'s work, for an agent's message that asked for the stop too. `all`: its agent's own
    /// sub-agents out in the background stop as well.
    fn stop_turn(&mut self, id: &str, all: bool, cx: &mut Context<Self>) {
        // What a server asks in it goes first: the agent hears that nothing was done.
        self.stop_server_asks(id, cx);
        // A sub-agent the user stops between turns, while it waits on sub-agents of its own, has
        // no turn whose end would report that: it reports now, stopped. (Stopped from above, it
        // ends silently, `stop_task`.)
        if self.live.get(id).is_some_and(|l| l.turn_started.is_none())
            && self
                .delegations
                .get(id)
                .is_some_and(|d| d.outcome.is_none() && !d.is_cancelled())
        {
            self.task_turn_ended(id, true, cx);
        }
        // Its sub-agents stop with it.
        self.stop_children(id, cx);
        // Its agent's own sub-agents: an interrupt leaves them at work, so each is stopped. Between
        // turns nothing that was due wakes it either.
        let between = self.live.get(id).is_some_and(|l| l.turn_started.is_none());
        if all {
            let agents: Vec<String> = self
                .live
                .get(id)
                .map(|l| {
                    l.background_agents()
                        .filter(|b| b.task.stoppable)
                        .map(|b| b.task.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            if let Some(live) = self.live.get_mut(id).filter(|_| !agents.is_empty()) {
                live.stopped_out = Some(Instant::now());
            }
            for task in agents {
                self.stop_background(id, &task, cx);
            }
        }
        if between {
            self.forget_wakes(id);
        }
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        // A stop never waits behind git work. If the message is still held for its checkpoint,
        // the agent never gets it: the turn ends here.
        if live
            .held
            .iter()
            .any(|c| matches!(c, Command::Prompt { .. }))
        {
            live.held.retain(|c| !matches!(c, Command::Prompt { .. }));
            live.sent_into.clear();
            self.apply_events(
                id,
                vec![AgentEvent::TurnComplete {
                    error: Some(trek_core::store::interrupted()),
                }],
                cx,
            );
            return;
        }
        if let Some(tx) = &live.commands {
            let _ = tx.try_send(Command::Interrupt);
        }
        live.stop_asked = live.turn_started;
        // The sub-agents the turn itself waits on end with it.
        let out: Vec<String> = (live.background_agents())
            .filter_map(|b| b.task.call.clone())
            .collect();
        for t in &mut live.tasks {
            t.stopped |= t.done.is_none() && !out.contains(&t.id);
        }
        // Marked at work with no turn open (an answer the agent hasn't started on): there's no
        // turn whose end would say it's over, so it's over now.
        let no_turn = live.turn_started.is_none() && live.permissions.is_empty() && !live.preparing;
        // Stop is a request, and an agent can sit on it (hung in a tool, or gone deaf): the turn
        // that's still running after a while is ended here, and its session with it.
        if let Some(turn) = live.turn_started.filter(|_| live.commands.is_some()) {
            let thread = id.to_string();
            live._stop = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STOP_GRACE).await;
                let _ = this.update(cx, |this, cx| {
                    if this
                        .live
                        .get(&thread)
                        .is_some_and(|l| l.turn_started == Some(turn))
                    {
                        this.force_stop(&thread, cx);
                    }
                });
            }));
        }
        if no_turn
            && self
                .thread(id)
                .is_some_and(|t| t.run_state == RunState::Working)
        {
            self.mutate_thread(id, cx, |t| t.run_state = RunState::Idle);
        }
        cx.notify();
    }

    /// The agent didn't stop when asked (`interrupt`): the turn ends as the user's stop, and the
    /// session goes (its processes with it), so nothing it says late lands in the transcript. The
    /// next message starts a new one, from where this one stood.
    fn force_stop(&mut self, id: &str, cx: &mut Context<Self>) {
        tracing::warn!("{id}: the agent took no notice of a stop; ending its session");
        // A message it was stopped for goes once the old session is gone, not into it.
        let first = (self.live.get_mut(id)).is_some_and(|l| std::mem::take(&mut l.stop_first));
        self.stop_session(id, cx);
        if first {
            self.send_agents_queue(id, cx);
        }
    }

    /// End `id`'s session, and every process of its, whether or not it's in a turn: one that's
    /// running ends as the user's stop.
    fn stop_session(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.live.get(id).is_some_and(|l| l.turn_started.is_some()) {
            self.apply_events(
                id,
                vec![AgentEvent::TurnComplete {
                    error: Some(trek_core::store::interrupted()),
                }],
                cx,
            );
        }
        if let Some(live) = self.live.get_mut(id) {
            if let Some(tx) = live.commands.take() {
                let _ = tx.try_send(Command::Shutdown);
            }
            live._events = None;
            // Nor does it say any more what it was sent and hasn't read.
            live.forget_sent();
            live.permissions.clear();
            live.lose_background();
            live.revision += 1;
        }
        self.keep_waiting(id);
        self.retire_ipc_session(id);
        // What it asked between turns (a plan's approval) went with it.
        if self
            .thread(id)
            .is_some_and(|t| matches!(t.run_state, RunState::Working | RunState::NeedsYou))
        {
            self.mutate_thread(id, cx, |t| t.run_state = RunState::Idle);
        }
        self.persist_items(id, cx);
        cx.notify();
    }

    /// A turn of `id` ended: the files are checkpointed as they stand, so what it changed is
    /// counted up to here (`turn_changes`, a review, a rewind), and what the user or another
    /// thread changes afterwards isn't its. Keyed by the item that ended it (its footer, error
    /// or interruption), or the turn's last item when nothing did.
    fn checkpoint_turn_end(&mut self, id: &str, cx: &mut Context<Self>) {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(f) = self.at_turn_end.take() {
            f();
        }
        let Some(cwd) = self
            .thread(id)
            .and_then(|t| t.cwd.clone())
            .filter(|c| in_repo(Some(c)))
        else {
            return;
        };
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let items = &live.items;
        let Some(last) = items.len().checked_sub(1) else {
            return;
        };
        let end = match items.iter().rposition(trek_core::rewind::ends_turn) {
            Some(e)
                if !items[e + 1..]
                    .iter()
                    .any(|i| matches!(i, Item::User { aside: false, .. })) =>
            {
                e
            }
            _ => last,
        };
        let start = if trek_core::rewind::ends_turn(&items[end]) {
            trek_core::rewind::turn_start(items, end)
        } else {
            trek_core::rewind::turn_start(items, end + 1)
        };
        // A turn the agent took by itself has no checkpoint to count from.
        let Some(start) = start.filter(|s| *s < end) else {
            return;
        };
        let (Some(first), Some(item)) = (items.id_at(start), items.id_at(end)) else {
            return;
        };
        if live.checkpoint_failed.contains_key(first) || live.checkpointed.contains(item) {
            return;
        }
        live.git_jobs.push_back(GitJob::Checkpoint {
            cwd,
            item: item.to_string(),
        });
        self.run_git(id, cx);
    }

    /// Send `cmd` to `id`'s agent once the git work queued before it is done (of a checkpoint, once
    /// it has had `CHECKPOINT_WAIT`).
    fn dispatch(&mut self, id: &str, cmd: Command) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if (live.git_busy || !live.git_jobs.is_empty()) && !live.past_checkpoints() {
            live.held.push(cmd);
        } else if let Some(tx) = &live.commands {
            let prompt = matches!(cmd, Command::Prompt { .. });
            let _ = tx.try_send(cmd);
            if prompt {
                self.notes_told(id);
                self.prompt_left(id);
            }
        }
    }

    /// A message reached `id`'s session: the project notes it had to give went with it. Not
    /// before: one a stop kept from the agent (`interrupt`) took nothing with it.
    fn notes_told(&mut self, id: &str) {
        if let Some(notes) = self.live.get_mut(id).and_then(|l| l.notes_pending.take()) {
            let _ = self.store.set_told_notes(id, &notes);
        }
    }

    /// What's held goes to the agent. With no session to take it (it ended while git worked, its
    /// worktree being removed) it stays held, for the session that starts next (`attach`).
    fn send_held(&mut self, id: &str) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let Some(tx) = &live.commands else { return };
        let held = std::mem::take(&mut live.held);
        let prompt = held.iter().any(|c| matches!(c, Command::Prompt { .. }));
        for cmd in held {
            let _ = tx.try_send(cmd);
        }
        if prompt {
            self.notes_told(id);
            self.prompt_left(id);
        }
    }

    /// What's held goes to the agent if only checkpoints are left, and their wait is over.
    fn send_past_checkpoints(&mut self, id: &str) {
        if self.live.get(id).is_some_and(LiveThread::past_checkpoints) {
            self.send_held(id);
        }
    }

    /// A message held for nothing but checkpoints starts their wait: a big repository's snapshot
    /// goes on behind the agent rather than ahead of it.
    fn wait_for_checkpoints(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if live._checkpoint_wait.is_some()
            || !live.only_checkpoints()
            || !live
                .held
                .iter()
                .any(|c| matches!(c, Command::Prompt { .. }))
        {
            return;
        }
        let thread = id.to_string();
        live._checkpoint_wait = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHECKPOINT_WAIT).await;
            let _ = this.update(cx, |this, _| {
                if let Some(live) = this.live.get_mut(&thread) {
                    live.checkpoint_waited = true;
                }
                this.send_past_checkpoints(&thread);
            });
        }));
    }

    /// Do `id`'s git work one job at a time, off the main thread; what was held for it goes to
    /// the agent once it's all done (if that's only checkpoints, `CHECKPOINT_WAIT` at most).
    fn run_git(&mut self, id: &str, cx: &mut Context<Self>) {
        self.wait_for_checkpoints(id, cx);
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if live.git_busy {
            return self.send_past_checkpoints(id);
        }
        let Some(job) = live.git_jobs.pop_front() else {
            live.checkpoint_waited = false;
            live._checkpoint_wait = None;
            return self.send_held(id);
        };
        live.git_busy = true;
        live.git_running = Some(job.clone());
        let (store, thread, run, guard) = (
            self.store.clone(),
            id.to_string(),
            job.clone(),
            live.git_guard.clone(),
        );
        #[cfg(any(test, feature = "test-support"))]
        let held = live.git_held.clone();
        live._git = Some(cx.spawn(async move |this, cx| {
            let t = thread.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _held = guard.lock.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.gone.load(std::sync::atomic::Ordering::SeqCst) {
                        return Ok(GitDone::Nothing);
                    }
                    git_job(&store, &t, run)
                })
                .await;
            #[cfg(any(test, feature = "test-support"))]
            if let Some(held) = held {
                let _ = held.recv().await;
            }
            let _ = this.update(cx, |this, cx| this.git_done(&thread, job, result, cx));
        }));
        self.send_past_checkpoints(id);
    }

    /// The work `LiveThread::stall_git` said was under way is done.
    #[cfg(any(test, feature = "test-support"))]
    pub fn end_stalled_git(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(live) = self.live.get_mut(id) {
            live.git_busy = false;
            live.git_running = None;
        }
        self.run_git(id, cx);
    }

    fn git_done(
        &mut self,
        id: &str,
        job: GitJob,
        result: anyhow::Result<GitDone>,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        live.git_busy = false;
        live.git_running = None;
        // A checkpoint ends a turn's count; restored files move it.
        let files_moved = matches!(job, GitJob::Checkpoint { .. } | GitJob::Restore { .. });
        match (job, result) {
            // Taking one may have pruned the oldest.
            (GitJob::Checkpoint { item, .. }, Ok(GitDone::Taken)) => {
                live.checkpointed = self
                    .store
                    .checkpoints(id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|c| c.item_id)
                    .collect();
                // Its message left the transcript while it was taken (stopped, then rewound): the
                // rewind found nothing to drop yet, so it goes now.
                if live.items.position(&item).is_none() {
                    if let Ok(Some(c)) = self.store.checkpoint(id, &item) {
                        live.git_jobs.push_back(GitJob::Forget {
                            repo: c.repo,
                            items: vec![item],
                        });
                    }
                } else if let Some(edited) = turn_changes::edited_since(&live.items, &item) {
                    live.edited_first.insert(item, edited);
                }
            }
            (GitJob::Checkpoint { item, .. }, Err(e)) => {
                tracing::warn!("checkpoint of {id}: {e:#}");
                // Said once per thread: a repo where it fails tends to fail every time.
                let first = live.checkpoint_failed.is_empty();
                live.checkpoint_failed.insert(item, format!("{e:#}"));
                live.revision += 1;
                if first {
                    cx.emit(WorkspaceEvent::Failure {
                        message: t!("checkpoint-not-taken", error = format!("{:#}", e)),
                    });
                }
            }
            (GitJob::FindPoint { session, item, .. }, Ok(GitDone::Point(Some(at)))) => {
                if let Some(pos) = live.items.position(&item) {
                    if let Some(Item::User {
                        resume: Some(ResumePoint { session: s, after }),
                        ..
                    }) = live.items.get_mut(pos)
                    {
                        if *s == session && after.is_none() {
                            *after = Some(at.clone());
                        }
                    }
                }
                live.mark.get_or_insert(at);
                self.persist_items(id, cx);
            }
            (GitJob::Restore { repo, .. }, result) => {
                let restored = result.as_ref().ok().and_then(|d| {
                    if let GitDone::Restored(r) = d {
                        Some(r)
                    } else {
                        None
                    }
                });
                let failed = match &result {
                    Err(e) => Some(t!("restore-failed", error = format!("{:#}", e))),
                    Ok(_) => restored
                        .and_then(|r| {
                            r.failed
                                .first()
                                .map(|(path, why)| (r.failed.len(), path, why))
                        })
                        .map(|(n, path, why)| {
                            let what = if path.is_empty() {
                                why.clone()
                            } else {
                                format!("{path}: {why}")
                            };
                            t!("restore-some-failed", what = what, more = n - 1)
                        }),
                };
                // Restoring went wrong: the checkpoints it would have dropped stay, so the
                // files can still be had from them.
                if failed.is_some() {
                    live.git_jobs
                        .retain(|j| !matches!(j, GitJob::Forget { .. }));
                }
                let n = restored.map_or(0, |r| r.restored());
                let message = match (n, failed) {
                    (0, Some(f)) => Some(f),
                    (n, Some(f)) => Some(format!("{} · {f}", t!("restore-done", count = n))),
                    (0, None) => None,
                    (n, None) => Some(t!("restore-done", count = n)),
                };
                let undo = restored.and_then(|r| {
                    let paths = r
                        .changes
                        .iter()
                        .filter(|c| {
                            !matches!(
                                c.change,
                                trek_core::checkpoint::Change::Nested
                                    | trek_core::checkpoint::Change::Kept
                            )
                        })
                        .map(|c| c.path.clone())
                        .collect();
                    Some(UndoAction::Unrestore {
                        thread: id.to_string(),
                        repo: repo.clone(),
                        sha: r.undo.clone()?,
                        paths,
                    })
                });
                if restored.is_some_and(|r| r.restored() > 0) {
                    // Open editors and file lists show the files put back.
                    self.files_epoch += 1;
                }
                if let Some(message) = message {
                    cx.emit(WorkspaceEvent::Toast { message, undo });
                }
                self.refresh_git_at(repo, cx);
                if let Some(cwd) = self.thread(id).and_then(|t| t.cwd.clone()) {
                    self.refresh_git_at(cwd, cx);
                }
            }
            (GitJob::Forget { items, .. }, Ok(_)) => {
                for i in &items {
                    live.checkpointed.remove(i);
                }
            }
            (GitJob::ForgetAll { .. }, Ok(_)) => live.checkpointed.clear(),
            (GitJob::Link { checkpoints, .. }, Ok(_)) => live
                .checkpointed
                .extend(checkpoints.into_iter().map(|(item, _)| item)),
            (_, Err(e)) => tracing::warn!("git work for {id}: {e:#}"),
            _ => {}
        }
        if files_moved {
            self.forget_turn_changes(id, false, cx);
        }
        self.run_git(id, cx);
    }

    /// Where the agent's session will stand when the next message reaches it.
    fn resume_point(&self, id: &str) -> Option<ResumePoint> {
        let t = self.thread(id)?;
        match &t.reopen {
            Some(r) => r.point(),
            None => {
                let after = self
                    .live
                    .get(id)
                    .and_then(|l| l.mark.clone())
                    .or_else(|| t.native_at.clone());
                t.native_id
                    .clone()
                    .map(|session| ResumePoint { session, after })
            }
        }
    }

    /// A turn is under way on `id` (working, or waiting on the user). Sub-agents still out after
    /// it don't count: the thread is free for a message (`waiting` says it waits on them).
    pub fn turn_running(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|l| {
            l.turn_started.is_some()
                // A thread on another machine that waits on a card: its machine's row says it
                // needs the user, not that it works, but its turn is under way there all the
                // same (nothing can be taken back until it's answered or stopped).
                || (crate::machines::is_remote(id) && !l.permissions.is_empty())
        })
    }

    /// Take `id` back to just before message `item`: it and everything after it leave the
    /// transcript, the agent's next session doesn't know them either (`Reopen`), and with
    /// `restore` the files go back to the checkpoint taken as it was sent. Returns the message
    /// (text and images) for the composer; `None` when nothing was done (a turn is running).
    pub fn rewind(
        &mut self,
        id: &str,
        item: &str,
        restore: bool,
        cx: &mut Context<Self>,
    ) -> Option<(String, Vec<PathBuf>)> {
        // On another machine: it rewinds its thread, and the message comes back into the
        // composer once it has (`machines::turns`). Nothing is taken back here and now.
        if crate::machines::is_remote(id) {
            self.machine_take_back(id, item, false, restore, Scope::Main, cx);
            return None;
        }
        if self.carry_refuses(id, cx) {
            return None;
        }
        if self.turn_running(id) {
            cx.emit(WorkspaceEvent::Toast {
                message: t!("stop-turn-first"),
                undo: None,
            });
            return None;
        }
        let thread = self.thread(id)?.clone();
        // Putting files back rewrites the whole checkout: not under another thread's agent at work
        // in it.
        if restore && self.store.checkpoint(id, item).ok().flatten().is_some() {
            if let Some(other) = thread
                .cwd
                .as_deref()
                .and_then(|c| self.working_in_checkout(c, id))
            {
                cx.emit(WorkspaceEvent::Toast {
                    message: t!("restore-folder-busy", thread = other),
                    undo: None,
                });
                return None;
            }
        }
        // Taken back past what was cut off, or to it: the user has dealt with it.
        self.forget_interrupted(id);
        let reopen = self.rewind_plan(id, item);
        let checkpoints = self.store.checkpoints(id).unwrap_or_default();
        // Only the files the turns taken back changed go back: not the user's edits between
        // them, nor what other threads did meanwhile.
        let spans = self
            .live
            .get(id)
            .and_then(|l| l.items.position(item))
            .map(|pos| self.turn_spans(id, pos))
            .unwrap_or_default();
        // A missing worktree's files can't be put back. The refs of its checkpoints are in the
        // repository the project folder shares with it, so they're dropped from there.
        let shared = worktree_missing(&thread)
            .then(|| self.project_dir(&thread))
            .flatten();
        let restore = restore && !worktree_missing(&thread);
        let live = self.live.get_mut(id).filter(|l| l.loaded && !l.loading)?;
        let pos = live.items.position(item)?;
        let Item::User {
            text,
            images,
            aside: false,
            ..
        } = live.items[pos].clone()
        else {
            return None;
        };
        let removed: HashSet<String> = live.items.ids()[pos..].iter().cloned().collect();
        let taken_back: Vec<String> = (live.items.iter().skip(pos))
            .filter_map(|i| match i {
                Item::User { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        // The session goes; the next message starts one that knows only what's kept.
        if let Some(tx) = live.commands.take() {
            let _ = tx.try_send(Command::Shutdown);
        }
        live._events = None;
        live.items.truncate(pos);
        live.streaming = None;
        live.reasoning = None;
        live.permissions.clear();
        live.picks.clear();
        live.tasks.clear();
        live.background.clear();
        live.steps_gone(&self.store, id);
        live.mark = match &reopen {
            Some(Reopen::Native { at, .. }) => at.clone(),
            _ => None,
        };
        if reopen == Some(Reopen::Recap) {
            live.items.push(Item::Notice {
                text: recap_notice(&thread.agent),
            });
        }
        live.revision += 1;
        if restore {
            if let Some(c) = checkpoints.iter().find(|c| c.item_id == item) {
                live.git_jobs.push_back(GitJob::Restore {
                    repo: c.repo.clone(),
                    sha: c.sha.clone(),
                    only: RestoreOnly::Turns(spans),
                });
            }
        }
        // The checkpoints of messages that left the transcript go too.
        let mut gone: HashMap<PathBuf, Vec<String>> = HashMap::new();
        for c in checkpoints
            .into_iter()
            .filter(|c| removed.contains(&c.item_id))
        {
            gone.entry(shared.clone().unwrap_or(c.repo))
                .or_default()
                .push(c.item_id);
        }
        live.git_jobs.extend(
            gone.into_iter()
                .map(|(repo, items)| GitJob::Forget { repo, items }),
        );
        let mark = live.mark.clone();
        self.forget_turn_changes(id, true, cx);
        self.persist_items(id, cx);
        let same_session = matches!(reopen, Some(Reopen::Native { fork: false, .. }));
        if let Some(old) = thread.native_id.as_deref().filter(|_| !same_session) {
            if let Err(e) = self.store.retire_session(old, id) {
                tracing::warn!("retire session {old}: {e}");
            }
        }
        self.mutate_thread(id, cx, |t| {
            t.reopen = reopen;
            t.native_at = mark;
            if !same_session {
                t.native_id = None;
                // The conversation goes on in a session Trek starts: the thread is Trek's own
                // now, and imports no longer speak for it.
                t.become_trek_thread();
            }
            t.run_state = RunState::Idle;
            t.updated_at = now_ms();
            t.last_seen_at = t.updated_at;
        });
        self.messages_taken_back(id, &taken_back, cx);
        self.run_git(id, cx);
        // Another thread's agent's goes back as words for the user to send as theirs.
        let text = match queue::said_by_peer(&text) {
            Some(peer) => peer.words.to_string(),
            None => text,
        };
        Some((text, images.into_iter().map(PathBuf::from).collect()))
    }

    /// Whether `id` can be rewound to just before message `item` now (see `rewind`).
    pub fn can_rewind(&self, id: &str, item: &str) -> bool {
        let live = self.live.get(id).filter(|l| l.loaded && !l.loading);
        !self.turn_running(id)
            && live
                .and_then(|l| {
                    l.items
                        .position(item)
                        .map(|p| matches!(l.items[p], Item::User { aside: false, .. }))
                })
                .unwrap_or(false)
    }

    /// Why message `item` of `id` has no file checkpoint to go back to now; `None` when it has one.
    pub fn no_checkpoint(&self, id: &str, item: &str) -> Option<NoCheckpoint> {
        let live = self.live.get(id)?;
        let thread = self.thread(id);
        NoCheckpoint::now(
            live,
            live.items.position(item)?,
            in_repo(thread.and_then(|t| t.cwd.as_deref())),
            thread.is_some_and(worktree_missing),
        )
    }

    /// The checkpoint the files can be put back to as they were when message `item` of `id` was
    /// sent. None while the thread's worktree is missing: there's nowhere to put them back, so a
    /// rewind then takes back only the conversation.
    pub fn restorable_checkpoint(
        &self,
        id: &str,
        item: &str,
    ) -> Option<trek_core::store::Checkpoint> {
        if self.thread(id).is_none_or(worktree_missing) {
            return None;
        }
        self.store.checkpoint(id, item).ok().flatten()
    }

    /// What a rewind of `id` to just before message `item` would put back, worked out off the
    /// main thread (`RewindFiles::changes`): `None` when there's no checkpoint to restore.
    pub fn rewind_files(&self, id: &str, item: &str) -> Option<RewindFiles> {
        let c = self.restorable_checkpoint(id, item)?;
        let pos = self.live.get(id)?.items.position(item)?;
        Some(RewindFiles {
            store: self.store.clone(),
            thread: id.to_string(),
            repo: c.repo,
            sha: c.sha,
            spans: self.turn_spans(id, pos),
        })
    }

    /// How the agent would pick up `id` if it were rewound to just before message `item`.
    pub fn rewind_plan(&self, id: &str, item: &str) -> Option<Reopen> {
        let thread = self.thread(id)?;
        let live = self.live.get(id)?;
        let pos = live.items.position(item)?;
        let Item::User { resume, .. } = &live.items[pos] else {
            return None;
        };
        let native = trek_agents::resumes_partway(&thread.agent, thread.model.as_deref());
        trek_core::rewind::reopen_before(
            &live.items[..pos],
            resume.as_ref(),
            thread.native_id.as_deref(),
            native,
        )
    }

    /// The message that started the turn a `TurnEnd` (by item id) closes.
    pub fn turn_start_item(&self, id: &str, end: &str) -> Option<String> {
        let live = self.live.get(id)?;
        let start = trek_core::rewind::turn_start(&live.items, live.items.position(end)?)?;
        live.items.id_at(start).map(str::to_string)
    }

    /// Take back the turn a `TurnEnd` closes (see `rewind`).
    pub fn undo_turn(
        &mut self,
        id: &str,
        end: &str,
        restore: bool,
        cx: &mut Context<Self>,
    ) -> Option<(String, Vec<PathBuf>)> {
        let start = self.turn_start_item(id, end)?;
        self.rewind(id, &start, restore, cx)
    }

    /// Take back the turn a `TurnEnd` closes and send its message again, with `model` if given.
    pub fn retry(
        &mut self,
        id: &str,
        end: &str,
        model: Option<String>,
        restore: bool,
        cx: &mut Context<Self>,
    ) {
        if crate::machines::is_remote(id) {
            return self.machine_retry(id, end, model, restore, cx);
        }
        let Some((text, images)) = self.undo_turn(id, end, restore, cx) else {
            return;
        };
        if let Some(m) = model {
            if let Some(agent) = self.thread(id).map(|t| t.agent.clone()) {
                self.chose_model(&agent, &m, cx);
            }
            self.mutate_thread(id, cx, |t| t.model = Some(m));
        }
        // Asked for now, by hand: no waiting for a usage limit's reset.
        self.end_pause(id, false, cx);
        self.send_own(id, text, images, None, cx);
    }

    /// Send an edited message in place of message `item`: the conversation is taken back to just
    /// before it (see `rewind`), then the new text goes out. False when nothing was done.
    pub fn edit_and_resend(
        &mut self,
        id: &str,
        item: &str,
        text: String,
        images: Vec<PathBuf>,
        restore: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if crate::machines::is_remote(id) {
            return self.machine_edit_and_resend(id, item, text, images, restore, cx);
        }
        if self.rewind(id, item, restore, cx).is_none() {
            return false;
        }
        self.end_pause(id, false, cx);
        self.send_own(id, text, images, None, cx);
        true
    }

    /// Branch `id` into a new thread in the same project, with the same agent and model, holding
    /// the conversation up to `at`; the agent's session is forked too (or, for agents that can't,
    /// the new one gets a recap). The original is left as it is. The fork opens in the main
    /// window. Returns its id.
    pub fn fork_thread(
        &mut self,
        id: &str,
        at: ForkAt,
        scope: &Scope,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        // On another machine: the fork is that machine's thread too, and opens once it's made.
        if crate::machines::is_remote(id) {
            self.machine_fork(id, at, scope, cx);
            return None;
        }
        if at == ForkAt::End && self.turn_running(id) {
            cx.emit(WorkspaceEvent::Toast {
                message: t!("fork-turn-running"),
                undo: None,
            });
            return None;
        }
        self.ensure_loaded(id, cx);
        if self.live.get(id).is_some_and(|l| l.loading) {
            // History still being read from the agent's files: fork once it's in.
            let (id, scope) = (id.to_string(), scope.clone());
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    let Ok(loading) =
                        this.read_with(cx, |ws, _| ws.live.get(&id).is_some_and(|l| l.loading))
                    else {
                        return;
                    };
                    if !loading {
                        break;
                    }
                }
                let _ = this.update(cx, |this, cx| this.fork_thread(&id, at, &scope, cx));
            });
            self.keep(task);
            return None;
        }
        let (fork_id, message) = self.fork_quietly(id, &at, cx)?;
        // The editor's fork opens as a chat tab beside the one it came from.
        let into = match scope {
            Scope::Ide | Scope::Side => scope.clone(),
            _ => Scope::Main,
        };
        match scope {
            Scope::Main | Scope::Beside | Scope::Design => {
                self.navigate(Route::Thread(fork_id.clone()), cx)
            }
            Scope::Thread(_) => self.show_in_main(Route::Thread(fork_id.clone()), cx),
            Scope::Ide | Scope::Side => self.open_chat_in(scope, &fork_id, cx),
        }
        if let Some((text, images)) = message {
            // A main window reopened for the fork can't hear it yet: it takes the message itself.
            if self.main_window.is_some() {
                cx.emit(WorkspaceEvent::ComposeIn {
                    scope: into,
                    thread: fork_id.clone(),
                    text,
                    images,
                    edit: None,
                });
            } else {
                self.pending_compose = Some((fork_id.clone(), text, images));
            }
        }
        Some(fork_id)
    }

    /// `fork_thread` of a loaded thread, without opening the fork anywhere: its id, and for a
    /// fork from before a message, that message (for a composer).
    pub fn fork_quietly(
        &mut self,
        id: &str,
        at: &ForkAt,
        cx: &mut Context<Self>,
    ) -> Option<(String, Option<(String, Vec<PathBuf>)>)> {
        let thread = self.thread(id)?.clone();
        let native = trek_agents::resumes_partway(&thread.agent, thread.model.as_deref());
        let live = self.live.get(id)?;
        let items = &live.items;
        let (cut, point, message) = match at {
            ForkAt::Before(item) => {
                let pos = items.position(item)?;
                let Item::User {
                    text,
                    images,
                    resume,
                    ..
                } = &items[pos]
                else {
                    return None;
                };
                (
                    pos,
                    Some(resume.clone()),
                    Some((
                        queue::to_compose(text),
                        images.iter().map(PathBuf::from).collect::<Vec<_>>(),
                    )),
                )
            }
            ForkAt::After(end) => {
                let pos = items.position(end)? + 1;
                let next = items[pos..].iter().find_map(|i| {
                    if let Item::User { resume, .. } = i {
                        Some(resume.clone())
                    } else {
                        None
                    }
                });
                (pos, next, None)
            }
            ForkAt::End => (items.len(), None, None),
        };
        let kept: Vec<Item> = items[..cut].to_vec();
        let kept_ids: Vec<String> = items.ids()[..cut].to_vec();
        let kept_lines: HashMap<String, (u32, u32)> = kept
            .iter()
            .filter_map(|i| match i {
                Item::Tool { id: call, .. } => live.lines.get(call).map(|l| (call.clone(), *l)),
                _ => None,
            })
            .collect();
        let reopen = match point {
            // Where the session stood as the first message left out was sent.
            Some(point) => trek_core::rewind::reopen_before(&kept, point.as_ref(), None, native),
            // The conversation as it stands: the whole session.
            None => whole_session(&thread, live.mark.clone(), &kept, native),
        };
        // Made in the thread's project, as a new thread in a worktree is (`send`).
        // (A thread in no project's fork is in none: its folder isn't one.)
        let folder = self.draft_folder(&thread);
        let mut fork = match self.store.create_thread(
            folder.as_deref(),
            thread.agent.clone(),
            thread.model.clone(),
            thread.effort,
            self.level_for(Some(id), thread.hand_holding),
        ) {
            Ok(t) => t,
            Err(e) => {
                cx.emit(WorkspaceEvent::Failure {
                    message: t!("fork-failed", error = e.to_string()),
                });
                return None;
            }
        };
        fork.title = format!("{} (fork)", thread.title);
        // Its session, when it picks one up, is in that account's folder.
        fork.account = thread.account.clone();
        // An editor chat's fork is one too.
        fork.editor_chat = thread.editor_chat;
        // With Muse's words in it, it's held as the thread is; with what Muse isn't to see in
        // it, it's kept from Muse as the thread is.
        (fork.from_muse, fork.muse_allowed) = (thread.from_muse, thread.muse_allowed);
        fork.kept_from_muse = self.kept_from_muse(&thread);
        // A thread in a worktree forks into the same one: its files are there, and so is the
        // agent's session (agents keep them per folder). The two share it from then on.
        fork.cwd = thread.cwd.clone();
        fork.worktree = thread.worktree.clone();
        fork.native_at = match &reopen {
            Some(Reopen::Native { at, .. }) => at.clone(),
            _ => None,
        };
        fork.reopen = reopen.clone();
        let _ = self.store.save_thread(&fork);
        // After a restart nothing would hold it.
        if let Err(e) = self.events_forked(id, &fork.id) {
            let _ = self.store.delete_thread(&fork.id);
            cx.emit(WorkspaceEvent::Failure {
                message: t!("fork-failed", error = e.to_string()),
            });
            return None;
        }
        let mut transcript = Transcript::unsaved(kept);
        let new_ids: HashMap<&str, &str> = kept_ids
            .iter()
            .map(String::as_str)
            .zip(transcript.ids().iter().map(String::as_str))
            .collect();
        // Its messages keep their checkpoints: the fork can take its files back too.
        let mut links: HashMap<PathBuf, Vec<(String, String)>> = HashMap::new();
        for c in self.store.checkpoints(id).unwrap_or_default() {
            if let Some(new) = new_ids.get(c.item_id.as_str()) {
                links
                    .entry(c.repo)
                    .or_default()
                    .push((new.to_string(), c.sha));
            }
        }
        if reopen == Some(Reopen::Recap) {
            transcript.push(Item::Notice {
                text: recap_notice(&thread.agent),
            });
        }
        match self.store.save_transcript(&fork.id, &mut transcript) {
            // A long conversation's copy is indexed in the background.
            Ok(true) => self.index_for_search(cx),
            Ok(false) => {}
            Err(e) => tracing::warn!("save fork: {e}"),
        }
        for (call, lines) in &kept_lines {
            if let Err(e) = self.store.set_tool_lines(&fork.id, call, Some(*lines)) {
                tracing::warn!("save tool lines: {e}");
            }
        }
        let fork_id = fork.id.clone();
        let live = self.live.entry(fork_id.clone()).or_default();
        live.items = transcript;
        live.lines = kept_lines;
        live.loaded = true;
        live.mark = fork.native_at.clone();
        live.git_jobs.extend(
            links
                .into_iter()
                .map(|(repo, checkpoints)| GitJob::Link { repo, checkpoints }),
        );
        self.reload(cx);
        self.run_git(&fork_id, cx);
        Some((fork_id, message))
    }

    // ---------- inbox lifecycle ----------

    /// Out of the inbox. A failure settled stays Failed but no longer needs the user
    /// (`Thread::needs_you`); undone, it's back in the inbox as it was.
    pub fn settle(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_thread_action(id, trek_remote::ThreadAction::Settle, cx);
        }
        self.mutate_thread(id, cx, |t| {
            t.settled_at = Some(now_ms());
            t.pinned_at = None;
            t.snoozed_until = None;
            t.last_seen_at = t.updated_at.max(t.last_seen_at);
            // Dealt with: a merge of its branch later has nothing left to settle.
            t.branch = None;
        });
        // Named, so a stray ⌘E is noticed (and undone) before the thread leaves sight.
        let message = match self.thread(id) {
            Some(t) => t!(
                "thread-settled",
                title = trek_core::orchestrate::preview(&t.title, 48)
            ),
            None => t!("thread-settled-unnamed"),
        };
        cx.emit(WorkspaceEvent::Toast {
            message,
            undo: Some(UndoAction::Unsettle(id.into())),
        });
    }

    /// Back to the inbox, and counted as looked at now: auto-settle (which waits from the last
    /// look) or a merge of its branch would otherwise send an old thread straight back. Its last
    /// activity stays as it was, and an unread thread stays unread.
    pub fn unsettle(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_thread_action(id, trek_remote::ThreadAction::Unsettle, cx);
        }
        self.mutate_thread(id, cx, |t| {
            t.settled_at = None;
            t.branch = None;
            if !t.is_unseen() {
                t.last_seen_at = now_ms().max(t.last_seen_at);
            }
        });
    }

    pub fn toggle_pin(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            let action = if self.thread(id).is_some_and(|t| t.pinned_at.is_some()) {
                trek_remote::ThreadAction::Unpin
            } else {
                trek_remote::ThreadAction::Pin
            };
            return self.machine_thread_action(id, action, cx);
        }
        self.mutate_thread(id, cx, |t| {
            t.pinned_at = if t.pinned_at.is_some() {
                None
            } else {
                Some(now_ms())
            }
        });
    }

    /// Out of the inbox until then; when it wakes it's back in the inbox, settled or not before.
    pub fn snooze(&mut self, id: &str, hours: i64, cx: &mut Context<Self>) {
        let said = t!("thread-snoozed-hours", hours = hours);
        self.snooze_at(id, now_ms() + hours * 3_600_000, Some(said), cx);
    }

    /// Wake it now, as if its snooze had just run out: auto-settle gives it the full wait again.
    pub fn unsnooze(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_snooze(id, None, cx);
        }
        self.mutate_thread(id, cx, |t| t.snoozed_until = Some(now_ms()));
    }

    pub fn mark_unread(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_thread_action(id, trek_remote::ThreadAction::MarkUnread, cx);
        }
        self.mutate_thread(id, cx, |t| t.last_seen_at = t.updated_at - 1);
    }

    /// Out of every list until it's unarchived. Its agent stops: nothing could answer it once
    /// the thread is out of sight, and nothing would save what it does. A turn under way ends
    /// here, saved as it stands.
    pub fn archive(&mut self, id: &str, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_thread_action(id, trek_remote::ThreadAction::Archive, cx);
        }
        self.archive_quietly(id, cx);
        cx.emit(WorkspaceEvent::Toast {
            message: t!("thread-archived"),
            undo: Some(UndoAction::Unarchive(id.into())),
        });
    }

    /// [`Self::archive`] for a thread of this machine's, with no word of it on screen.
    pub(crate) fn archive_quietly(&mut self, id: &str, cx: &mut Context<Self>) {
        self.split_lost(id, cx);
        let sub_agents = self.archive_children(id, cx);
        // Closed on purpose: it isn't offered back.
        self.forget_interrupted(id);
        trek_core::session_secrets::forget(id);
        // A sub-agent still at its task: its parent hears it was stopped, rather than wait on it.
        if self.delegations.contains_key(id) {
            self.end_task_now(id, cx);
        }
        let mut cut = false;
        if let Some(live) = self.live.get_mut(id) {
            if let Some(tx) = live.commands.take() {
                let _ = tx.try_send(Command::Shutdown);
            }
            live._events = None;
            live.held.clear();
            live.queued.clear();
            live.forget_sent();
            live.permissions.clear();
            live.picks.clear();
            if live.land_steers() {
                cut = true;
                if let Some(ipc) = &self.ipc {
                    ipc.user_wrote(id, false);
                }
            }
            if live.turn_started.take().is_some() {
                live.close_turn(false);
                live.streaming = None;
                live.reasoning = None;
                live.items.push(Item::Notice {
                    text: trek_core::store::interrupted(),
                });
                cut = true;
            }
            if !live.background.is_empty() {
                live.lose_background();
                cut = true;
            }
            live.revision += 1;
        }
        self.keep_agents_queue();
        if cut {
            self.persist_items(id, cx);
        }
        self.mutate_thread(id, cx, |t| {
            t.archived_at = Some(now_ms());
            if matches!(t.run_state, RunState::Working | RunState::NeedsYou) {
                t.run_state = RunState::Idle;
            }
        });
        if self.route == Route::Thread(id.into()) {
            self.new_thread(cx);
        }
        // Its chat tab in the editor goes too, and its sub-agents' (the main window may be on one
        // of them, opened from the transcript row: that thread is gone with its parent).
        self.ide_chat.forget(id);
        self.side_chat.forget(id);
        for child in &sub_agents {
            self.ide_chat.forget(child);
        }
        self.chats_moved();
        self.threads.retain(|t| t.archived_at.is_none());
        self.threads_gen += 1;
        self.refresh_archived();
        if matches!(&self.route, Route::Thread(open) if sub_agents.contains(open)) {
            self.new_thread(cx);
        }
    }

    /// Bring an archived thread back into the lists (with its sub-agents), and its project when
    /// that was taken out of Trek since.
    pub fn unarchive(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.carry_unarchived(id, cx) {
            return;
        }
        let _ = self.store.update_thread(id, |t| t.archived_at = None);
        self.unarchive_children(id);
        let project = self
            .store
            .thread(id)
            .ok()
            .flatten()
            .and_then(|t| t.project_id)
            .and_then(|pid| {
                self.store
                    .projects()
                    .ok()?
                    .into_iter()
                    .find(|p| p.id == pid)
            });
        if let Some(project) = project {
            let key = project.path.display().to_string();
            if self.settings.hidden_projects.contains(&key) {
                self.settings.hidden_projects.retain(|h| *h != key);
                if !self.settings.user_projects.contains(&key) {
                    self.settings.user_projects.push(key);
                }
                self.save_settings(cx);
            }
        }
        self.reload(cx);
    }

    /// The Archived list's row: the thread comes back and opens.
    pub fn restore_archived(&mut self, id: &str, cx: &mut Context<Self>) {
        self.unarchive(id, cx);
        if self.thread(id).is_some() {
            self.navigate(Route::Thread(id.to_string()), cx);
        }
    }

    pub fn rename(&mut self, id: &str, title: String, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_thread_action(id, trek_remote::ThreadAction::Rename { title }, cx);
        }
        let title = title.trim().to_string();
        if !title.is_empty() {
            self.mutate_thread(id, cx, |t| t.title = title);
        }
    }

    /// Snooze until 9:00 on the morning `days` from now (see `time::morning`).
    pub fn snooze_until_morning(&mut self, id: &str, days: i64, cx: &mut Context<Self>) {
        let Some(at) = crate::time::morning(&chrono::Local::now(), days) else {
            return;
        };
        self.snooze_until(id, at.timestamp_millis(), cx);
    }

    /// Snooze until `at` (ms), as `snooze` does. The toast says until when, and its Undo puts the
    /// thread back as it was (a settled thread is un-settled by snoozing, and says so).
    pub fn snooze_until(&mut self, id: &str, at: i64, cx: &mut Context<Self>) {
        self.snooze_at(id, at, None, cx);
    }

    /// `snooze_until`, with what the toast says (none: until when).
    fn snooze_at(&mut self, id: &str, at: i64, said: Option<String>, cx: &mut Context<Self>) {
        // On another machine: it snoozes its thread (its row says so when it has).
        if crate::machines::is_remote(id) {
            return self.machine_snooze(id, Some(at), cx);
        }
        let Some(before) = self.thread(id).map(|t| (t.snoozed_until, t.settled_at)) else {
            return;
        };
        self.mutate_thread(id, cx, |t| {
            t.snoozed_until = Some(at);
            t.settled_at = None;
            t.branch = None;
        });
        let said = said.unwrap_or_else(|| snoozed_until(at));
        let message = match before.1 {
            Some(_) => t!("thread-snoozed-unsettled", snoozed = said),
            None => said,
        };
        cx.emit(WorkspaceEvent::Toast {
            message,
            undo: Some(UndoAction::Unsnooze {
                thread: id.to_string(),
                snoozed_until: before.0,
                settled_at: before.1,
            }),
        });
    }

    pub fn set_never_settle(&mut self, id: &str, never: bool, cx: &mut Context<Self>) {
        self.mutate_thread(id, cx, |t| t.never_settle = never);
    }

    /// Delete a thread from Trek. A thread imported from another agent stays in that agent's own
    /// history, so here its row stays, out of every list, for imports to leave it out, and its
    /// copy of the transcript is dropped.
    pub fn delete_thread(&mut self, id: &str, cx: &mut Context<Self>) {
        // On another machine: asked for after its own confirmation (`machines::turns::
        // confirm_delete`), so it deletes now.
        if crate::machines::is_remote(id) {
            return self.machine_thread_action(
                id,
                trek_remote::ThreadAction::Delete { confirmed: true },
                cx,
            );
        }
        let Some(thread) = self.thread(id).cloned() else {
            return;
        };
        if self.carry_placing(id) {
            self.carry_refuses(id, cx);
            return;
        }
        self.split_lost(id, cx);
        self.forget_interrupted(id);
        // Whoever waits for it could do nothing with news of it.
        self.stop_awaiting(id);
        if let Some(starter) = &thread.started_by {
            self.heard(starter, id);
        }
        trek_core::session_secrets::forget(id);
        // A sub-agent still at its task: its parent hears it was stopped, rather than wait on it.
        if self.delegations.contains_key(id) {
            self.end_task_now(id, cx);
        }
        if let Some(tx) = self.live.get(id).and_then(|l| l.commands.clone()) {
            let _ = tx.try_send(Command::Shutdown);
        }
        // Its file checkpoints go with it, and its side chats' (they go too): in the repos they
        // were taken in, and the one its folder is in (a checkpoint may be being taken now).
        let mut threads = vec![thread.clone()];
        threads.extend(
            self.threads
                .iter()
                .filter(|t| t.side_of.as_deref() == Some(id))
                .cloned(),
        );
        // Its sub-agents go too, theirs as well, and those its side chats started.
        let sides: Vec<String> = threads[1..].iter().map(|t| t.id.clone()).collect();
        let mut children = self.drop_children(id, cx);
        for side in sides {
            children.extend(self.drop_children(&side, cx));
        }
        threads.extend(children);
        let mut refs: HashSet<(String, PathBuf)> = HashSet::new();
        for t in &threads {
            refs.extend(
                self.store
                    .checkpoints(&t.id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|c| (t.id.clone(), c.repo)),
            );
            if let Some(cwd) = t.cwd.as_deref().filter(|c| in_repo(Some(c))) {
                refs.insert((t.id.clone(), cwd.to_path_buf()));
            }
            // A worktree thread's refs are in the repository its project shares, even with the
            // worktree gone.
            if let Some(project) = self.project_dir(t).filter(|p| in_repo(Some(p))) {
                refs.insert((t.id.clone(), project));
            }
        }
        let result = if thread.source == ThreadSource::Trek {
            self.store.delete_thread(id)
        } else {
            self.store.remove_imported(id) // It stays, put away for good.
        };
        if let Err(e) = result {
            // All that's saved of it stays, then. Its turn and its sub-agents were stopped.
            cx.emit(WorkspaceEvent::Failure {
                message: t!("thread-not-deleted", error = e.to_string()),
            });
            self.reload(cx);
            return;
        }
        self.carry_deleted(id, cx);
        for t in &threads {
            trek_core::designs::hand::forget(&t.id);
            self.team_forgets(&t.id);
        }
        // A thread in no project takes its folder to the Trash (it's the thread's own), unless a
        // thread that stays (a fork) still works in it, or may.
        let chat_dirs: HashSet<&PathBuf> = (threads.iter().filter_map(|t| t.cwd.as_ref()))
            .filter(|c| trek_core::paths::is_chat_dir(c) && *c != &trek_core::paths::chats_dir())
            .collect();
        for dir in chat_dirs.into_iter().filter(|d| d.exists()) {
            if self.store.works_in(dir).unwrap_or(true) {
                continue;
            }
            if let Err(e) = crate::system::trash(dir) {
                tracing::warn!("trash {}: {e:#}", dir.display());
            }
        }
        let mut guards = vec![];
        for t in &threads {
            if let Some(ipc) = &self.ipc {
                ipc.user_wrote(&t.id, false);
            }
            if let Some(live) = self.live.remove(&t.id) {
                live.git_guard
                    .gone
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                guards.push(live.git_guard.clone());
            }
        }
        if !refs.is_empty() {
            let store = self.store.clone();
            cx.background_executor()
                .spawn(async move {
                    // After the git work under way: what it took goes too.
                    let _held: Vec<_> = guards
                        .iter()
                        .map(|g| g.lock.lock().unwrap_or_else(|e| e.into_inner()))
                        .collect();
                    for (thread, repo) in refs {
                        if let Some(Err(e)) =
                            trek_core::checkpoint::Repo::find(&repo).map(|r| r.delete_all(&thread))
                        {
                            tracing::warn!("drop checkpoints of {thread}: {e:#}");
                        }
                        let items: Vec<String> = store
                            .checkpoints(&thread)
                            .unwrap_or_default()
                            .into_iter()
                            .map(|c| c.item_id)
                            .collect();
                        if let Err(e) = store.delete_checkpoints(&thread, &items) {
                            tracing::warn!("drop checkpoints of {thread}: {e:#}");
                        }
                    }
                })
                .detach();
        }
        // The main window may be on the thread, a side chat or a sub-agent that went with it.
        let was_open = matches!(
            &self.route,
            Route::Thread(open) if threads.iter().any(|t| t.id == *open)
        );
        if thread.source != ThreadSource::Trek {
            self.index_for_search(cx); // Its search entries go.
        }
        for t in &threads {
            self.forget_unsent(&t.id);
            self.ide_chat.forget(&t.id);
            self.side_chat.forget(&t.id);
        }
        // What was on screen gives way to a draft where the thread worked.
        let project = self.draft_folder(&thread);
        self.chats_moved();
        self.reload(cx);
        if was_open {
            self.navigate(Route::Draft { project }, cx);
        }
    }

    /// The conversation as Markdown: your messages with the images you attached, the agent's
    /// answers, and turns that failed. Thinking, tool calls and sub-agents are left out (the
    /// Share sheet chooses otherwise with `share::render`).
    pub fn transcript_markdown(&self, id: &str) -> String {
        let title = self.thread(id).map(|t| t.title.clone()).unwrap_or_default();
        let items = crate::share::render::prepare(
            self.transcript_items(id),
            crate::share::render::Options::default(),
            None,
        );
        crate::share::render::markdown(&title, &items)
    }

    /// Thread `id`'s items: the open transcript's, else as stored.
    pub fn transcript_items(&self, id: &str) -> Vec<Item> {
        match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(id).unwrap_or_default(),
        }
    }

    pub fn title_inputs(&self, id: &str) -> Option<(String, String)> {
        let items = match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(id).unwrap_or_default(),
        };
        let request = items.iter().find_map(|i| match i {
            Item::User { text, .. } if !text.trim().is_empty() => Some(
                trek_core::bots::muse_control::said_by_muse(text).unwrap_or_else(|| {
                    trek_core::quotes::topic(trek_core::restate::as_written(text)).into_owned()
                }),
            ),
            _ => None,
        })?;
        let reply = items.iter().find_map(|i| match i {
            Item::Assistant { text } if !text.trim().is_empty() => Some(text.clone()),
            _ => None,
        });
        Some((request, reply.unwrap_or_default()))
    }

    /// Ask a small model for a short title (through the user's Claude Code login).
    pub fn regenerate_title(&mut self, id: &str, announce: bool, cx: &mut Context<Self>) {
        if crate::machines::is_remote(id) {
            return self.machine_thread_action(id, trek_remote::ThreadAction::RegenerateTitle, cx);
        }
        // Not while Claude Code's CLI is being replaced: written once it's back.
        if self.agent_updating(&AgentId::ClaudeCode.key()) {
            self.agent_updates.titles.retain(|(t, _)| t != id);
            self.agent_updates.titles.push((id.to_string(), announce));
            return;
        }
        let Some((request, reply)) = self.title_inputs(id) else {
            return;
        };
        // The mock agent names its own threads: it makes no model calls, titles included.
        if self
            .thread(id)
            .is_some_and(|t| matches!(&t.agent, AgentId::Direct(p) if catalog::is_mock(p)))
        {
            self.rename(id, trek_agents::mock::title(&request), cx);
            return;
        }
        let claude = self
            .agents
            .iter()
            .any(|a| a.agent == AgentId::ClaudeCode && a.availability == Availability::Ready);
        if !claude {
            if announce {
                self.rename(id, trek_core::import_title(&request), cx);
                cx.emit(WorkspaceEvent::Toast {
                    message: t!("title-no-claude"),
                    undo: None,
                });
            }
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx
                .send(
                    trek_agents::generate_title(&request, &reply)
                        .await
                        .map_err(|e| format!("{e:#}")),
                )
                .await;
        });
        let id = id.to_string();
        // An automatic title doesn't overwrite a name given while it was being written.
        let asked_over = self.thread(&id).map(|t| t.title.clone());
        let task = cx.spawn(async move |this, cx| {
            let Ok(result) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| match result {
                Ok(_) if !announce && this.thread(&id).map(|t| t.title.clone()) != asked_over => {}
                Ok(title) => this.rename(&id, title, cx),
                Err(e) if announce => cx.emit(WorkspaceEvent::Failure {
                    message: t!("title-failed", error = e),
                }),
                Err(e) => tracing::warn!("auto title: {e}"),
            });
        });
        self.keep(task);
    }

    /// After a new Trek thread's first answer, replace the truncated first message with a real title.
    fn maybe_auto_title(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.settings.general.auto_title {
            return;
        }
        let Some(t) = self.thread(id) else { return };
        // Sub-agents are named by the agent that started them. Side chats are named as threads are:
        // their tabs and history list them by it.
        if t.source != ThreadSource::Trek || t.parent_id.is_some() {
            return;
        }
        let Some(live) = self.live.get(id) else {
            return;
        };
        let Some(first) = live.items.iter().find_map(|i| {
            if let Item::User { text, .. } = i {
                Some(text)
            } else {
                None
            }
        }) else {
            return;
        };
        // Only as the first prompt's turn ends (answers to the agent's questions on the way are
        // asides, not prompts), and only if the title is still the automatic one. Counting prompts
        // as well as turn ends: a first turn cut off (Trek quit, the user stopped it) ends with no
        // `TurnEnd`, and a later prompt mustn't name the thread after the first one.
        let turns = live
            .items
            .iter()
            .filter(|i| matches!(i, Item::TurnEnd { .. }))
            .count();
        let prompts = live
            .items
            .iter()
            .filter(|i| matches!(i, Item::User { aside: false, .. }))
            .count();
        let muses = trek_core::bots::muse_control::said_by_muse(first);
        let first = muses.as_deref().unwrap_or(first);
        if turns > 1
            || prompts > 1
            || t.title != trek_core::import_title(first)
            || first.starts_with('/')
        {
            return;
        }
        self.regenerate_title(id, false, cx);
    }

    pub fn undo(&mut self, action: UndoAction, cx: &mut Context<Self>) {
        match action {
            UndoAction::Unsettle(id) => self.unsettle(&id, cx),
            UndoAction::Unsnooze {
                thread,
                snoozed_until,
                settled_at,
            } => self.mutate_thread(&thread, cx, |t| {
                t.snoozed_until = snoozed_until;
                t.settled_at = settled_at;
            }),
            UndoAction::Requeue {
                thread,
                ix,
                message,
            } => self.queue_put(&thread, ix, message, cx),
            UndoAction::Unarchive(id) => self.unarchive(&id, cx),
            UndoAction::UnarchiveAll(ids) => {
                for id in &ids {
                    self.unarchive(id, cx);
                }
            }
            // Not under a running turn: the agent's edits since would be lost under it.
            UndoAction::Unrestore { thread, .. } if self.turn_running(&thread) => {
                cx.emit(WorkspaceEvent::Toast {
                    message: t!("stop-turn-first"),
                    undo: None,
                });
            }
            // Not for a thread deleted since: its refs are gone.
            UndoAction::Unrestore {
                thread,
                repo,
                sha,
                paths,
            } if self.thread(&thread).is_some() => {
                self.live
                    .entry(thread.clone())
                    .or_default()
                    .git_jobs
                    .push_back(GitJob::Restore {
                        repo,
                        sha,
                        only: RestoreOnly::Paths(paths),
                    });
                self.run_git(&thread, cx);
            }
            UndoAction::Unrestore { .. } => {}
            UndoAction::MaintainVerification(project) => self.start_verification(project, true, cx),
            UndoAction::MoveTrek => self.move_trek(cx),
            UndoAction::CancelMove => self.cancel_move(cx),
            UndoAction::RemoveOldCopy(old) => self.remove_old_copy(old, cx),
            UndoAction::OpenThread(id) if self.thread(&id).is_some() => {
                self.open_thread_here(&id, cx);
                cx.emit(WorkspaceEvent::ActivateMain);
            }
            UndoAction::OpenThread(_) => {}
            UndoAction::OpenPlugins => {
                self.navigate(Route::Settings(SettingsPage::Plugins), cx);
                cx.emit(WorkspaceEvent::ActivateMain);
            }
            UndoAction::RevealFile(path) => cx.reveal_path(&path),
            UndoAction::OpenPrivacy(permission) => crate::permissions::open_pane(permission, cx),
            UndoAction::SendFeedback => crate::feedback::open_in_main(cx),
            UndoAction::RestartToUpdate | UndoAction::InstallWhenFree => {
                self.updater.later = None;
                self.restart_to_update(cx)
            }
            UndoAction::RestoreNote(note) => match trek_core::notes::restore(&note) {
                // The Notes screen reads the folder again, as when a phone changes it.
                Ok(()) => {
                    self.notes_epoch += 1;
                    cx.notify();
                }
                Err(e) => cx.emit(WorkspaceEvent::Failure {
                    message: t!("note-not-restored", error = e.to_string()),
                }),
            },
            UndoAction::RestoreComments { key, drafts } => self.restore_comments(&key, drafts, cx),
            UndoAction::CancelRestart => {
                self.restart_wanted = false;
                self.put_update_off(cx);
            }
        }
    }

    /// Auto-settle and snooze wake-ups, once a minute.
    fn start_housekeeping(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                // A live check counting renders holds it off while it counts (`hold_housekeeping`).
                while housekeeping_held() {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                }
                let alive = this.update(cx, |this, cx| {
                    let now = now_ms();
                    this.tidy_inbox(now, cx);
                    // And the pictures of threads no longer shown, and text shaped for frames
                    // that never came (a window that stopped drawing).
                    crate::pictures::forget_idle(cx);
                    gpui_kit::base::text::forget_idle_layouts();
                    this.refresh_usage_when_due(cx);
                    if this.watches_devin_usage() {
                        this.refresh_devin_usage(cx);
                    }
                    if this.watches_grok_usage() {
                        this.refresh_grok_usage(cx);
                    }
                    this.maybe_check_for_updates(cx);
                    this.maybe_check_agent_updates(cx);
                    this.maybe_restart_for_update(cx);
                    this.save_unsent_if_changed();
                    this.remind_verification(now, cx);
                    // No redraw otherwise: the views that show times keep their own clocks.
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        self.keep(task);
        // Whose the Google sign-ins of an earlier Trek are, once the window is up.
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |this, cx| this.find_out_accounts(cx));
        });
        self.keep(task);
        // Idle threads' agent processes go within `REAP_EVERY` of being quiet `IDLE_SESSION`.
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(crate::idle_sessions::REAP_EVERY)
                    .await;
                if housekeeping_held() {
                    continue;
                }
                let alive = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    this.reap_idle_sessions(now);
                    this.let_idle_transcripts_go(now, cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        self.keep(task);
    }

    /// Settle threads left alone for the configured days and ones whose branch merged. Snoozes
    /// that have ended need nothing but a redraw: `Thread::section` puts them back in the inbox
    /// as of `now`.
    pub fn tidy_inbox(&mut self, now: i64, cx: &mut Context<Self>) {
        let since = std::mem::replace(&mut self.tidied_at, now);
        if self
            .threads
            .iter()
            .any(|t| t.snoozed_until.is_some_and(|u| u > since && u <= now))
        {
            cx.notify();
        }
        let days = self.settings.inbox.auto_settle_days;
        let due: Vec<String> = self
            .threads
            .iter()
            .filter(|t| t.should_auto_settle(now, days))
            .map(|t| t.id.clone())
            .collect();
        for id in due {
            self.mutate_thread(&id, cx, |t| {
                t.settled_at = Some(now);
                t.branch = None;
            });
        }
        self.settle_merged(cx);
    }

    /// After a turn that began at `began` (ms), remember the branch the thread's folder is on if
    /// it holds unmerged commits and was committed to during the turn, so the thread can settle
    /// once that branch is merged (`settle_merged`). A thread that only read or talked on a
    /// branch isn't tied to it.
    fn note_branch(&mut self, id: &str, began: Option<i64>, cx: &mut Context<Self>) {
        let Some(began) = began.filter(|_| self.settings.inbox.auto_settle_on_merge) else {
            return;
        };
        let Some(cwd) = self
            .thread(id)
            .filter(|t| t.source == ThreadSource::Trek)
            .and_then(|t| t.cwd.clone())
        else {
            return;
        };
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            // Commit times are in whole seconds.
            let since = began.div_euclid(1000);
            let Some(branch) = cx
                .background_executor()
                .spawn(async move { trek_core::git::branch_committed_since(&cwd, since) })
                .await
            else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this
                    .thread(&id)
                    .is_some_and(|t| t.branch.as_ref() != Some(&branch))
                {
                    this.mutate_thread(&id, cx, |t| t.branch = Some(branch));
                }
            });
        })
        .detach();
    }

    /// Settle idle threads whose branch has been merged (`inbox.auto_settle_on_merge`). Checked
    /// with the rest of the housekeeping, off the main thread, one pass at a time.
    fn settle_merged(&mut self, cx: &mut Context<Self>) {
        if !self.settings.inbox.auto_settle_on_merge || self.checking_merges {
            return;
        }
        let candidates: Vec<(String, PathBuf, String)> = self
            .threads
            .iter()
            .filter(|t| t.source == ThreadSource::Trek && t.settled_at.is_none())
            .filter_map(|t| Some((t.id.clone(), t.cwd.clone()?, t.branch.clone()?)))
            .collect();
        if candidates.is_empty() {
            return;
        }
        self.checking_merges = true;
        cx.spawn(async move |this, cx| {
            use trek_core::git::BranchState;
            let checked: Vec<(String, String, BranchState)> = cx
                .background_executor()
                .spawn(async move {
                    candidates
                        .into_iter()
                        .map(|(id, cwd, branch)| {
                            (
                                id,
                                branch.clone(),
                                trek_core::git::branch_state(&cwd, &branch),
                            )
                        })
                        .collect()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.checking_merges = false;
                let now = now_ms();
                for (id, branch, state) in checked {
                    let Some(t) = this
                        .thread(&id)
                        .filter(|t| t.branch.as_ref() == Some(&branch) && t.settled_at.is_none())
                    else {
                        continue;
                    };
                    // Merged, or gone: either way there's nothing left to watch for.
                    let settle = state == BranchState::Merged && settles_on_merge(t, now);
                    if state != BranchState::Unmerged {
                        this.mutate_thread(&id, cx, |t| {
                            t.branch = None;
                            if settle {
                                t.settled_at = Some(now);
                            }
                        });
                    }
                }
            });
        })
        .detach();
    }

    /// Shut down the agent processes (120–250 MB each, with their MCP servers) of threads quiet
    /// for `IDLE_SESSION` that nothing waits on (`idle_sessions::keep`), on screen or not, and the
    /// pre-warmed draft session after as long. A thread's next message, or the user starting to
    /// type one, starts its session again on the same conversation. `now` is the executor's
    /// clock (a test's own).
    pub fn reap_idle_sessions(&mut self, now: Instant) {
        let idle: Vec<String> = self
            .live
            .keys()
            .filter(|id| crate::idle_sessions::keep(&self.quiet(id), now).is_none())
            .cloned()
            .collect();
        for id in idle {
            let Some(live) = self.live.get_mut(&id) else {
                continue;
            };
            if let Some(tx) = live.commands.take() {
                tracing::info!(
                    "idle session of thread {id} ended; it opens again on the next message"
                );
                live.reaped = true;
                let _ = tx.try_send(Command::Shutdown);
            }
        }
        if self
            .warm
            .as_ref()
            .is_some_and(|(_, _, at)| now.saturating_duration_since(*at) >= IDLE_SESSION)
        {
            self.warm = None;
            if let (Some(key), Some(ipc)) = (self.warm_ipc.take(), &self.ipc) {
                ipc.close_session(&key);
            }
        }
        if self.warm.is_none() {
            self.drop_spare_chat();
        }
    }

    /// What `id`'s session is doing, as far as ending it for being idle goes.
    pub fn quiet(&self, id: &str) -> crate::idle_sessions::Quiet {
        let Some(live) = self.live.get(id) else {
            return Default::default();
        };
        crate::idle_sessions::Quiet {
            // A thread on another machine has its session there.
            session: live.commands.is_some() && !crate::machines::is_remote(id),
            turn: live.turn_started.is_some(),
            background: !live.background.is_empty(),
            sub_agents: live.tasks.iter().any(|t| t.done.is_none()),
            asking: !live.permissions.is_empty(),
            delegated: !self.waiting_on(id).is_empty()
                || !self.running_children(id).is_empty()
                || self.wakes.get(id).is_some_and(|w| !w.is_empty()),
            held: !live.held.is_empty()
                || (!live.queued.is_empty() && self.queue_waits(id))
                || live.git_busy
                || live.loading
                || live.preparing,
            reopens: live.reopens.get(),
            last_active: live.last_active,
        }
    }

    // ---------- projects ----------

    pub fn open_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("open-project").into()),
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| this.add_project(path, cx));
                }
            }
        });
        self.keep(task);
    }

    pub fn add_project(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match self.store.ensure_project(&path) {
            Ok(p) => {
                let key = p.path.display().to_string();
                let was_hidden = self.settings.hidden_projects.contains(&key);
                self.settings.hidden_projects.retain(|h| *h != key);
                if !self.settings.user_projects.contains(&key) || was_hidden {
                    if !self.settings.user_projects.contains(&key) {
                        self.settings.user_projects.push(key);
                    }
                    let _ = self.settings.save();
                }
                self.reload(cx);
                self.navigate(
                    Route::Draft {
                        project: Some(p.path),
                    },
                    cx,
                );
            }
            Err(e) => cx.emit(WorkspaceEvent::Failure {
                message: t!("project-not-opened", error = e.to_string()),
            }),
        }
    }

    /// The folder a clone goes into unless another is chosen: the last one used, to start with.
    pub fn clone_folder(&self) -> PathBuf {
        trek_core::paths::clone_into(self.settings.general.clone_into.as_deref())
    }

    /// Clone `owner/repo` (or a URL) into a folder of its own in `into` with the GitHub CLI,
    /// falling back to git. The next clone starts from `into`.
    pub fn clone_repo(&mut self, spec: String, into: PathBuf, cx: &mut Context<Self>) {
        let spec = spec.trim().to_string();
        if spec.is_empty() {
            return;
        }
        let name = spec
            .trim_end_matches(".git")
            .rsplit(['/', ':'])
            .next()
            .unwrap_or("repo")
            .to_string();
        let folder = into.display().to_string();
        if self.settings.general.clone_into.as_ref() != Some(&folder) {
            self.settings.general.clone_into = Some(folder);
            self.save_settings(cx);
        }
        let shown = trek_core::paths::tildify(&into);
        let dest = into.join(&name);
        // Cloned before: it's there already, so it opens as it is rather than failing.
        if dest.join(".git").exists() {
            cx.emit(WorkspaceEvent::Toast {
                message: t!("clone-already-there", name = name, folder = shown),
                undo: None,
            });
            return self.add_project(dest, cx);
        }
        if dest.exists() {
            cx.emit(WorkspaceEvent::Failure {
                message: t!(
                    "clone-folder-taken",
                    folder = trek_core::paths::tildify(&dest)
                ),
            });
            return;
        }
        cx.emit(WorkspaceEvent::Toast {
            message: t!("clone-started", repository = &spec, folder = shown),
            undo: None,
        });
        let spec_shown = spec.clone();
        let task = cx.spawn(async move |this, cx| {
            let dest2 = dest.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _ = std::fs::create_dir_all(dest2.parent().unwrap());
                    let path = trek_core::detect::login_path();
                    let gh = trek_core::detect::which("gh");
                    let status = if let (Some(gh), false) = (gh, spec.contains("://")) {
                        trek_core::procs::command(gh)
                            .args(["repo", "clone", &spec])
                            .arg(&dest2)
                            .env("PATH", path)
                            .output()
                    } else {
                        let url = if spec.contains("://") || spec.starts_with("git@") {
                            spec.clone()
                        } else {
                            format!("https://github.com/{spec}.git")
                        };
                        trek_core::procs::command("git")
                            .args(["clone", &url])
                            .arg(&dest2)
                            .env("PATH", path)
                            .output()
                    };
                    match status {
                        Ok(o) if o.status.success() => Ok(()),
                        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                        Err(e) => Err(e.to_string()),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => {
                    cx.emit(WorkspaceEvent::Toast {
                        message: t!("clone-done", name = name),
                        undo: None,
                    });
                    this.add_project(dest, cx)
                }
                Err(e) => cx.emit(WorkspaceEvent::Failure {
                    message: t!(
                        "clone-failed",
                        repository = spec_shown,
                        why = clone_failure(&e)
                    ),
                }),
            });
        });
        self.keep(task);
    }

    // ---------- discovery ----------

    /// Look for installed agents, then ask the ones found about their models, logins and usage.
    /// Not in an isolated (test) process: that would run the user's own CLIs. (A capture run asked
    /// for them, `paths::allow_real_agents`, does.)
    pub fn detect_agents(&mut self, cx: &mut Context<Self>) {
        if !trek_core::paths::real_agents() {
            // Nothing of the user's own is looked for, but an endpoint on this computer is asked
            // (`custom_endpoints::reachable`).
            self.check_custom_endpoints(cx);
            return;
        }
        if self.detecting {
            // What the running scan finds may predate what asked (an install that just ended).
            self.detect_again = true;
            return;
        }
        self.detecting = true;
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let agents = trek_core::detect::detect_all().await;
            let _ = tx.send((agents, providers_with_a_key())).await;
            // OpenCode 1.x opens the history OpenCode 2 started, in a terminal too.
            trek_agents::share_opencode_history().await;
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok((agents, keyed)) = rx.recv().await {
                let _ =
                    this.update(cx, |this, cx| {
                        this.agents = agents;
                        this.one_switch();
                        this.name_agents_again();
                        this.claude_on_added_accounts();
                        this.keyed_providers = keyed;
                        this.detecting = false;
                        this.looked = true;
                        if this.agents.iter().any(|a| {
                            a.agent == AgentId::Codex && a.availability == Availability::Ready
                        }) {
                            this.fetch_codex_models(cx);
                        }
                        for p in this.settings.api_providers.clone() {
                            this.fetch_direct_models(&p, cx);
                        }
                        for p in this.keyed_providers() {
                            this.fetch_direct_models(p, cx);
                        }
                        this.check_custom_endpoints(cx);
                        // Not again for the agents read since launch (`refresh_usage` at launch).
                        this.refresh_usage(cx);
                        // Opened on something that shows Devin's plan before Devin was found.
                        if matches!(
                            this.route,
                            Route::Basecamp | Route::Settings(SettingsPage::Agents)
                        ) || std::env::var_os("TREK_OPEN_USAGE").is_some()
                        {
                            this.refresh_devin_usage(cx);
                            this.refresh_grok_usage(cx);
                        }
                        this.probe_acp_agents(cx);
                        // Default to an agent that's actually installed: the best one ready
                        // (`setup::best_agent`).
                        let ready = this.ready_agents();
                        let best = crate::setup::best_agent(&this.offered_agents());
                        for p in [
                            &mut this.draft_prefs,
                            &mut this.ide_chat.draft_prefs,
                            &mut this.side_chat.draft_prefs,
                        ] {
                            if !ready.contains(&p.agent) {
                                if let Some(a) = &best {
                                    p.agent = a.clone();
                                    p.model = None;
                                }
                            }
                        }
                        // A first run that went straight to a thread before the scan was over:
                        // what it found is the default from now on.
                        if std::mem::take(&mut this.pick_default_agent)
                            && let Some(a) = &best
                        {
                            this.settings.general.default_agent = a.key();
                            this.save_settings(cx);
                        }
                        // The day's setup counts the agents found, not a guess made before.
                        crate::privacy::tell_setup(this);
                        if std::mem::take(&mut this.detect_again) {
                            this.detect_agents(cx);
                        } else {
                            this.say_how_installs_went(cx);
                        }
                        cx.notify();
                    });
            }
        });
        self.keep(task);
    }

    /// Installs that ended in a terminal, now that the agents were looked for again: each is
    /// found (and may want signing in to) or isn't, which the terminal shows why.
    pub fn say_how_installs_went(&mut self, cx: &mut Context<Self>) {
        for key in std::mem::take(&mut self.installs_awaited) {
            let id = if trek_core::catalog::ACP_AGENTS.iter().any(|a| a.id == key) {
                AgentId::Acp(key.into())
            } else {
                AgentId::from_key(key)
            };
            let name = match &id {
                AgentId::Acp(acp) => catalog::acp_display_name(acp),
                other => other.display_name(),
            };
            let found = self
                .agents
                .iter()
                .find(|a| a.agent == id && a.availability != Availability::NotInstalled);
            let message = match found.map(|a| &a.availability) {
                None => t!("agent-not-installed", name = name),
                Some(Availability::NeedsLogin) => {
                    t!("agent-installed-sign-in", name = name)
                }
                Some(_) => t!("agent-installed", name = name),
            };
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            });
        }
    }

    /// Spend one granted rate-limit reset (Usage › "Use reset"), then re-read the plan.
    pub fn use_reset_credit(&mut self, credit_id: String, cx: &mut Context<Self>) {
        self.use_reset_credit_then(credit_id, |_| {}, cx);
    }

    /// `use_reset_credit`, telling `done` how it went (a phone waits to hear).
    pub fn use_reset_credit_then(
        &mut self,
        credit_id: String,
        done: impl FnOnce(Result<(), Said>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if !self.reset_credits_in_flight.insert(credit_id.clone()) {
            done(Err(said!("reset-in-use")));
            return;
        }
        cx.notify();
        let cwd = self.current_cwd().unwrap_or_else(trek_core::paths::home);
        // The app-server talk needs tokio's timers and processes: on gpui's executor it panics.
        let (tx, rx) = async_channel::bounded(1);
        let consume: ResetFuture = match &self.reset_consumer {
            Some(consumer) => consumer(credit_id.clone()),
            None => {
                let id = credit_id.clone();
                // A credit an account was granted is that account's to spend.
                let account = self
                    .settings
                    .accounts
                    .iter()
                    .find(|a| {
                        self.accounts
                            .status
                            .get(&a.id)
                            .is_some_and(|st| st.resets.iter().any(|r| r.id == id))
                    })
                    .cloned();
                Box::pin(async move {
                    trek_agents::on_account(
                        account.as_ref(),
                        trek_agents::codex_consume_reset(&cwd, &id),
                    )
                    .await
                })
            }
        };
        trek_core::runtime().spawn(async move {
            let _ = tx.send(consume.await).await;
        });
        cx.spawn(async move |this, cx| {
            let res = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the request was dropped")));
            let _ = this.update(cx, |this, cx| {
                this.reset_credits_in_flight.remove(&credit_id);
                cx.notify();
                let res =
                    res.map_err(|e| said!("reset-failed", error = trek_agents::error_said(&e)));
                match &res {
                    Ok(()) => {
                        // Spent: gone from the list now, not when the re-read lands.
                        for st in this
                            .agent_status
                            .values_mut()
                            .chain(this.accounts.status.values_mut())
                        {
                            st.resets.retain(|r| r.id != credit_id);
                        }
                        // Re-read now (past the 30-second throttle) so the bars jump to 0%.
                        this.refresh_usage_now(cx);
                        cx.emit(WorkspaceEvent::Toast {
                            message: t!("reset-used"),
                            undo: None,
                        });
                    }
                    Err(e) => cx.emit(WorkspaceEvent::Failure {
                        message: e.shown().into_owned(),
                    }),
                }
                done(res);
            });
        })
        .detach();
    }

    pub fn reset_credit_in_flight(&self, credit_id: &str) -> bool {
        self.reset_credits_in_flight.contains(credit_id)
    }

    /// Re-read Devin's plan and quota. Devin shows them only in its terminal UI, which takes a
    /// few seconds to run and leaves Devin a session lock each time, so it's asked only when
    /// something shows them (the Usage popover, Basecamp, Settings → Agents, a Devin thread
    /// paused at its limit), at most every ten minutes.
    pub fn refresh_devin_usage(&mut self, cx: &mut Context<Self>) {
        if self.devin_loading
            || now_ms() - self.devin_status_at < DEVIN_STATUS_EVERY
            || trek_core::paths::isolated()
            || !self.agent_ready(&devin_agent())
            || self.agent_updating(&devin_agent().key())
        {
            return;
        }
        self.devin_loading = true;
        self.devin_status_at = now_ms();
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx.send(trek_agents::devin_status().await).await;
        });
        let task = cx.spawn(async move |this, cx| {
            let Ok(res) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| this.apply_devin_status(res, cx));
        });
        self.keep(task);
        cx.notify();
    }

    /// Take in what Devin said of its plan and quota. It says nothing of its commands, which
    /// its ACP sessions report per folder and stay as they were.
    pub fn apply_devin_status(&mut self, res: anyhow::Result<AgentStatus>, cx: &mut Context<Self>) {
        let key = devin_agent().key();
        let asked = match self.devin_loading {
            true => self.devin_status_at,
            false => self.now(),
        };
        match res {
            // Another reading, asked for later (`resume_when_clear`), got here first.
            Ok(_) if self.read_since(&devin_agent(), None, asked) => {}
            Ok(st) => {
                if self.take_usage(&devin_agent(), None, st, asked, cx) != usage::Came::Nothing {
                    self.limits_read(&devin_agent(), None, asked, cx);
                }
            }
            // Without a status of its own, Settings keeps what Devin's ACP probe said of its login.
            Err(e) => {
                let why = trek_agents::error_said(&e);
                if !self.missed_with_limits(&devin_agent(), None, &why)
                    && let Some(st) = self.agent_status.get_mut(&key)
                {
                    st.error = Some(why);
                }
            }
        }
        self.devin_loading = false;
        self.fill_unknown_resets(cx);
        self.wrap_up_where_due(&devin_agent(), cx);
        cx.notify();
    }

    /// Re-read Grok's plan and quota. The dashboard panel takes a few seconds, so it's asked
    /// only when something shows it (the Usage card, the footer while a Grok model is in use,
    /// Basecamp, Settings → Agents), at most every ten minutes.
    pub fn refresh_grok_usage(&mut self, cx: &mut Context<Self>) {
        if self.grok_loading
            || now_ms() - self.grok_status_at < usage::GROK_READ_EVERY_MS
            || trek_core::paths::isolated()
            || !self.agent_ready(&grok_agent())
            || self.agent_updating(&grok_agent().key())
        {
            return;
        }
        self.grok_loading = true;
        self.grok_status_at = now_ms();
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx.send(trek_agents::grok_status().await).await;
        });
        let task = cx.spawn(async move |this, cx| {
            let Ok(res) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| this.apply_grok_status(res, cx));
        });
        self.keep(task);
        cx.notify();
    }

    /// Take in what Grok said of its plan and quota. Its models and commands come from its ACP
    /// session, and stay as they were when this report doesn't include them.
    pub fn apply_grok_status(&mut self, res: anyhow::Result<AgentStatus>, cx: &mut Context<Self>) {
        let key = grok_agent().key();
        let asked = match self.grok_loading {
            true => self.grok_status_at,
            false => self.now(),
        };
        match res {
            // Another reading, asked for later (`resume_when_clear`), got here first.
            Ok(_) if self.read_since(&grok_agent(), None, asked) => {
                self.usage_unread.remove(&key);
            }
            Ok(mut st) => {
                if let Some(old) = self.agent_status.get(&key) {
                    if st.commands.is_empty() {
                        st.commands = old.commands.clone();
                    }
                    if st.models.is_empty() {
                        st.models = old.models.clone();
                    }
                    // A dashboard that didn't answer this time leaves the last plan on the card.
                    if st.limits.is_empty() && st.error.is_some() && st.plan.is_none() {
                        st.plan = old.plan.clone();
                    }
                }
                self.usage_unread.remove(&key);
                if self.take_usage(&grok_agent(), None, st, asked, cx) != usage::Came::Nothing {
                    self.limits_read(&grok_agent(), None, asked, cx);
                }
            }
            Err(e) => {
                let why = trek_agents::error_said(&e);
                if !self.missed_with_limits(&grok_agent(), None, &why)
                    && let Some(st) = self.agent_status.get_mut(&key)
                {
                    st.error = Some(why);
                }
            }
        }
        self.grok_loading = false;
        self.fill_unknown_resets(cx);
        self.wrap_up_where_due(&grok_agent(), cx);
        cx.notify();
    }

    /// Installed, signed in as far as Trek knows, and not turned off in Settings.
    fn agent_ready(&self, id: &AgentId) -> bool {
        self.agents
            .iter()
            .any(|a| a.agent == *id && a.availability == Availability::Ready)
            && !self.settings.disabled_agents.contains(&id.key())
    }

    /// Ask each installed ACP agent for its models and login state. Answered from what the agent
    /// reported last time; only a new install or version (or a missing sign-in) is asked afresh.
    pub fn probe_acp_agents(&mut self, cx: &mut Context<Self>) {
        self.probe_acp(None, cx);
    }

    /// Probe one ACP agent (by key) that isn't known yet, e.g. one just turned back on.
    pub fn probe_acp_agent(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.acp_info.contains_key(key) {
            self.probe_acp(Some(&self.shown_key(key)), cx);
        }
    }

    /// Authenticate an ACP agent (e.g. Google Antigravity, Devin, Grok Build). Runs the agent's
    /// `authenticate` flow (browser OAuth or token exchange), updates `acp_info`, and notifies.
    /// One that's under way for it is stopped: its page may have been closed, which nothing says.
    pub fn authenticate_acp_agent(
        &mut self,
        key: &str,
        method_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let key_str = key.to_string();
        self.authenticating_agents.insert(key_str.clone());
        cx.notify();
        let probe_id = key.strip_prefix("acp:").unwrap_or(key).to_string();
        let p_id = probe_id.clone();
        let (tx, rx) = async_channel::bounded(1);
        let running = trek_core::runtime().spawn(async move {
            let r = trek_agents::acp_authenticate(&p_id, method_id.as_deref())
                .await
                .map_err(|e| trek_agents::error_said(&e));
            let _ = tx.send(r).await;
        });
        let before = self.acp_sign_ins.remove(key);
        let attempt = before.as_ref().map_or(0, |(n, _)| n + 1);
        if let Some((_, stop)) = before {
            stop.abort();
        }
        self.acp_sign_ins
            .insert(key_str.clone(), (attempt, running.abort_handle()));
        let task = cx.spawn(async move |this, cx| {
            if let Ok(r) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    // Ended just as another was started in its place: that one says how it went.
                    if this.acp_sign_ins.get(&key_str).map(|(n, _)| *n) != Some(attempt) {
                        return;
                    }
                    this.acp_sign_ins.remove(&key_str);
                    this.authenticating_agents.remove(&key_str);
                    match &r {
                        Ok(info) => {
                            this.keep_acp_info(key_str.clone(), Ok(info.clone()));
                            cx.emit(WorkspaceEvent::Toast {
                                message: t!(
                                    "agent-signed-in",
                                    agent = trek_core::catalog::acp_display_name(&probe_id)
                                ),
                                undo: None,
                            });
                        }
                        Err(e) => {
                            cx.emit(WorkspaceEvent::Failure {
                                message: t!(
                                    "agent-sign-in-failed",
                                    agent = trek_core::catalog::acp_display_name(&probe_id),
                                    why = e
                                        .shown()
                                        .lines()
                                        .next()
                                        .map_or_else(|| t!("agent-no-answer"), str::to_string)
                                ),
                            });
                        }
                    }
                    cx.notify();
                });
            }
        });
        self.keep(task);
    }

    fn probe_acp(&mut self, only: Option<&str>, cx: &mut Context<Self>) {
        self.probe_acp_as(only, false, cx);
    }

    /// Ask the ACP agent keyed `key` what it offers now, whatever it said last time: after its
    /// login terminal, as the account (and so its plan's models) may be another one.
    pub(crate) fn reprobe_acp_agent(&mut self, key: &str, cx: &mut Context<Self>) {
        self.probe_acp_as(Some(&self.shown_key(key)), true, cx);
    }

    fn probe_acp_as(&mut self, only: Option<&str>, fresh: bool, cx: &mut Context<Self>) {
        // Probing starts the agent and opens a session in its history: not for agents the user
        // turned off, nor from an isolated (test) process, unless it's one that process installed
        // itself from a fixture registry (`registry::from_fixture`).
        let ids: Vec<String> = self
            .acp_to_probe()
            .into_iter()
            .filter(|k| only.is_none_or(|o| o == k))
            .collect();
        for id in ids {
            let (tx, rx) = async_channel::bounded(1);
            let probe_id = id.strip_prefix("acp:").unwrap_or(&id).to_string();
            trek_core::runtime().spawn(async move {
                let r = if fresh {
                    trek_agents::acp_probe_fresh(&probe_id).await
                } else {
                    trek_agents::acp_probe(&probe_id).await
                }
                .map_err(|e| trek_agents::error_said(&e));
                let _ = tx.send(r).await;
            });
            let task = cx.spawn(async move |this, cx| {
                if let Ok(r) = rx.recv().await {
                    let _ = this.update(cx, |this, cx| {
                        this.keep_acp_info(id, r);
                        // The last to answer completes the day's setup.
                        crate::privacy::tell_setup(this);
                        cx.notify();
                    });
                }
            });
            self.keep(task);
        }
    }

    /// The ACP agents (OpenCode, Droid and the rest) to ask what they offer, by key: installed,
    /// ready and not turned off; in an isolated (test) process, only one it installed itself from
    /// a fixture registry.
    fn acp_to_probe(&self) -> Vec<String> {
        let real = trek_core::paths::real_agents();
        self.agents
            .iter()
            .filter(|a| {
                a.availability == Availability::Ready
                    && matches!(
                        a.agent,
                        AgentId::OpenCode | AgentId::Droid | AgentId::Acp(_)
                    )
            })
            .filter(|a| {
                real || matches!(&a.agent, AgentId::Acp(id) if trek_core::catalog::added_agent(id)
                    .is_some_and(|added| trek_core::registry::from_fixture(&added)))
            })
            .map(|a| a.agent.key())
            .filter(|k| !self.settings.disabled_agents.contains(k))
            // What Grok Build says of itself goes for both its ids (`keep_acp_info`).
            .filter(|k| !(*k == renamed::OLD && self.one_grok_build()))
            .collect()
    }

    /// An ACP agent hasn't answered yet whether it's signed in (`probe_acp_agents`).
    pub fn acp_probes_pending(&self) -> bool {
        self.acp_to_probe()
            .iter()
            .any(|k| !self.acp_info.contains_key(k))
    }

    /// Slash commands for an agent in `scope`'s folder: Trek's own first, then the agent's
    /// commands and skills (project ones are the folder's own).
    pub fn slash_commands(&self, scope: &Scope, agent: &AgentId) -> Vec<SlashCommand> {
        let mut out: Vec<SlashCommand> = BUILTIN_COMMANDS
            .iter()
            .map(|n| SlashCommand {
                name: n.to_string(),
                description: (builtin_about(n).unwrap_or_default().shown()).into_owned(),
                kind: trek_agents::CommandKind::Command,
            })
            .collect();
        let cwd = self.cwd_in(scope).unwrap_or_else(trek_core::paths::home);
        // What the agent offered in this folder; the last status check (made for the main
        // window's folder) only until then.
        let commands = match self.agent_commands.get(&(agent.key(), cwd)) {
            Some(offered) => offered.as_slice(),
            None => self
                .agent_status
                .get(&agent.key())
                .map_or(&[][..], |st| st.commands.as_slice()),
        };
        for c in commands {
            if !out.iter().any(|o| o.name == c.name) {
                out.push(c.clone());
            }
        }
        out
    }

    /// Commands Trek answers itself instead of sending to the agent.
    /// Prompts already on screen when the user raises the level: approve the ones the new level
    /// would never have asked about (everything for Full access, file edits for Auto-accept edits).
    fn approve_covered_prompts(&mut self, id: &str, level: HandHolding, cx: &mut Context<Self>) {
        let covered: Vec<String> = self
            .live
            .get(id)
            .map(|l| {
                l.permissions
                    .iter()
                    // Questions and plans always need a person, whatever the level.
                    .filter(|p| p.prompt.is_none())
                    // And so does what a rule says to ask about, every time.
                    .filter(|p| !permission_requests::a_rule_asks(self, id, p))
                    // And what the Browser asks at every level (a passkey).
                    .filter(|p| !browser_use::asks_each_time(&p.request_id))
                    .filter(|p| match level {
                        HandHolding::FullAccess => true,
                        HandHolding::AutoAcceptEdits | HandHolding::Auto => {
                            matches!(p.title.as_str(), "Edit" | "Write")
                        }
                        HandHolding::Supervised => false,
                    })
                    .map(|p| p.request_id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for rid in covered {
            self.respond(id, &rid, Decision::Allow, cx);
        }
    }

    /// Change a thread's hand-holding (or the draft's), as the composer menu does.
    pub fn set_hand_holding(
        &mut self,
        id: Option<&str>,
        level: HandHolding,
        cx: &mut Context<Self>,
    ) -> Result<(), Said> {
        if level == HandHolding::FullAccess && !self.settings.permissions.full_access_unlocked {
            return Err(said!("error-full-access-off"));
        }
        // One Muse started, as in `set_prefs_in`.
        if let Some(id) = id.filter(|_| level != HandHolding::Supervised) {
            self.muse_let_go(id, cx);
        }
        // A bot's thread runs at the bot's level, which only its settings change.
        if let Some(bot) = id.and_then(|id| self.thread_bot(id))
            && level != bot.access.level()
        {
            return Err(said!(
                "error-bot-level",
                bot = &bot.name,
                level = level_said(bot.access.level())
            ));
        }
        match id {
            Some(id) if self.route == Route::Thread(id.to_string()) => {
                let mut p = self.prefs();
                p.hand_holding = level;
                self.set_prefs(p, cx);
            }
            Some(id) => {
                self.mutate_thread(id, cx, |t| t.hand_holding = level);
                if let Some(tx) = self.live.get(id).and_then(|l| l.commands.clone()) {
                    let _ = tx.try_send(Command::SetHandHolding(level));
                }
                self.approve_covered_prompts(id, level, cx);
                self.muse_look_at_hour(id, cx);
            }
            None => self.pick_for_draft(Prefs {
                hand_holding: level,
                ..self.draft_prefs.clone()
            }),
        }
        cx.notify();
        Ok(())
    }

    /// `/permissions [supervised|edits|auto|full]` — shows or changes the level.
    fn permissions_command(
        &mut self,
        id: Option<&str>,
        arg: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Said {
        let current = id
            .and_then(|i| self.thread(i))
            .map(|t| t.hand_holding)
            .unwrap_or(self.draft_prefs.hand_holding);
        let level = match arg.map(|a| a.to_lowercase()) {
            None => {
                return said!("notice-level", level = level_said(current));
            }
            Some(a) => match a.as_str() {
                "supervised" | "ask" | "default" => HandHolding::Supervised,
                "edits" | "accept-edits" | "auto-accept" | "auto-accept-edits" | "acceptedits" => {
                    HandHolding::AutoAcceptEdits
                }
                "auto" => HandHolding::Auto,
                "full" | "full-access" | "bypass" | "yolo" => HandHolding::FullAccess,
                other => {
                    return said!("notice-level-unknown", level = other);
                }
            },
        };
        match self.set_hand_holding(id, level, cx) {
            Ok(()) => said!(
                "notice-level-set",
                level = level_said(level),
                means = match level {
                    HandHolding::Supervised => said!("level-supervised"),
                    HandHolding::AutoAcceptEdits => said!("level-edits"),
                    HandHolding::Auto => said!("level-auto"),
                    HandHolding::FullAccess => said!("level-full"),
                }
            ),
            Err(e) => e,
        }
    }

    /// Answer one of Trek's own commands (`builtin_command`) in thread `id`, or in the
    /// draft (`None`). `None` when `text` isn't one Trek answers there: it goes to the agent.
    fn run_builtin_command(
        &mut self,
        id: Option<&str>,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Option<Said> {
        let cmd = builtin_command(text)?;
        let thread = match id {
            Some(id) => Some(self.thread(id)?.clone()),
            None => None,
        };
        let draft_project = match &self.route {
            Route::Draft { project } => project.clone(),
            _ => None,
        };
        let (agent, model) = match &thread {
            Some(t) => (t.agent.clone(), t.model.clone()),
            None => (
                self.draft_prefs.agent.clone(),
                self.draft_prefs.model.clone(),
            ),
        };
        let live = id.and_then(|id| self.live.get(id));
        match cmd {
            "permissions" | "access" | "mode" => {
                let arg = text.split_whitespace().nth(1).map(str::to_string);
                Some(self.permissions_command(id, arg.as_deref(), cx))
            }
            "clear" | "new" => {
                let project = match &thread {
                    Some(t) => self.draft_folder(t),
                    None => draft_project,
                };
                self.navigate(Route::Draft { project }, cx);
                Some(Said::default())
            }
            "usage" => {
                self.refresh_usage_now(cx);
                // Asked for: read even when the Usage card doesn't show it.
                if agent == devin_agent() {
                    self.refresh_devin_usage(cx);
                } else if agent == grok_agent() {
                    self.grok_status_at = 0;
                    self.refresh_grok_usage(cx);
                } else {
                    self.fetch_usage(agent.clone(), true, cx);
                }
                let Some(st) = self.usage_row_on(&agent, None) else {
                    // In a thread the agent may answer it itself; a draft has no agent to ask.
                    return (thread.is_none())
                        .then(|| said!("notice-usage-unknown", agent = agent.display_name()));
                };
                let plan = match &st.plan {
                    Some(plan) => plan.into(),
                    None => said!("notice-no-plan"),
                };
                let mut reply =
                    Said::from(format!("**{}**", agent.display_name())).and(" · ", plan);
                for l in &st.limits {
                    let limit = trek_agents::limits::limit_name(l);
                    let left = format!("{:.0}", crate::limit_bar::remaining(l.percent));
                    let allowance = match l.resets_at {
                        Some(at) => said!(
                            "hub-usage-resets",
                            left = left,
                            when = crate::time::until(at)
                        ),
                        None => said!("usage-left", left = left),
                    };
                    let mut line = limit.and(": ", allowance);
                    if let Some(at) = st.limit_as_of(&l.label) {
                        line = line.and(" · ", usage::as_of(at));
                    }
                    reply = reply.and("\n- ", line);
                }
                if let Some(note) = &st.note {
                    reply = reply.and("\n", note.clone());
                }
                Some(reply)
            }
            "context" => match live.and_then(|l| l.context) {
                Some((used, window)) => Some(said!(
                    "notice-context",
                    used = fmt_tokens(used),
                    window = fmt_tokens(window),
                    percent = format!("{:.0}", used as f64 / window.max(1) as f64 * 100.)
                )),
                None => thread.is_none().then(|| said!("notice-context-empty")),
            },
            "cost" => match &thread {
                None => Some(said!("notice-cost-unstarted")),
                Some(t) => {
                    let spend = self.spend_of(&t.id);
                    Some(cost_reply(self.billing_of(t).as_ref(), &spend))
                }
            },
            "model" => Some(Said::from(agent.display_name()).and(
                " · ",
                model.map_or_else(|| said!("notice-default-model"), Said::from),
            )),
            _ => None,
        }
    }

    /// MCP servers handed to every new agent session: Trek's own tools plus the user's.
    pub fn mcp_servers(&self) -> Vec<McpServer> {
        let mut out = self.own_mcp_servers();
        out.extend(self.user_mcp_servers());
        out
    }

    /// The user's own servers that agents get ([`Workspace::for_agents`]), as a session is given
    /// them.
    pub(crate) fn user_mcp_servers(&self) -> Vec<McpServer> {
        self.servers_for_agents().map(mcp_server_of).collect()
    }

    /// The names of the servers a session is handed, for drawing: `mcp_servers` reads the user's
    /// tokens from the Keychain, which can take seconds.
    pub fn mcp_server_names(&self) -> Vec<String> {
        let own = self.own_mcp_servers().into_iter().map(|s| s.name);
        own.chain(self.servers_for_agents().map(|s| s.name.clone()))
            .collect()
    }

    fn servers_for_agents(&self) -> impl Iterator<Item = &trek_core::settings::McpServerConfig> {
        (self.settings.tools.mcp_servers.iter()).filter(|s| self.for_agents(s))
    }

    /// The same for a session that starts now: a command with tools switched off goes through
    /// `trek_mcp` (Trek's tool server as a command, when there is one), which leaves them out.
    pub(crate) fn session_user_servers(&self, trek_mcp: Option<&str>) -> Vec<McpServer> {
        (self.settings.tools.mcp_servers.iter())
            .filter(|s| self.for_agents(s))
            .map(|s| {
                let whose = mcp::whose_of_several(&self.settings.tools.mcp_servers, s);
                mcp::session_server_of(s, trek_mcp, whose)
            })
            .collect()
    }

    /// The servers Trek itself builds for every session (its tools, Figma's desktop server):
    /// nothing in here comes from the user's settings but which of them are on.
    pub(crate) fn own_mcp_servers(&self) -> Vec<McpServer> {
        let tools = &self.settings.tools;
        let mut out = vec![];
        if let Some(bin) = trek_mcp_binary() {
            let bin = bin.display().to_string();
            let windows = crate::words::is_windows();
            // The simulator's tools only where there's a simulator to drive (Xcode, not just its
            // command line tools): elsewhere they're tool names and words in every request.
            let sim_tools = tools.simulator && trek_core::detect::has_simulator();
            let computer_use = tools.computer_use;
            for family in trek_mcp_families(computer_use, sim_tools, windows) {
                let mut env = trek_mcp_env(family, tools.computer_background, windows);
                // The simulator's `sim_test` writes its run where the Simulator tool reads it,
                // and a test run takes minutes.
                let simulator = family == "simulator";
                if simulator {
                    env.push((
                        trek_ipc::simtest::ENV_RUNS_DIR.to_string(),
                        crate::panels::simulator::runs_dir().display().to_string(),
                    ));
                }
                out.push(McpServer {
                    tool_timeout_secs: simulator.then_some(SIM_TEST_TIMEOUT_SECS),
                    ..McpServer::stdio(
                        format!("trek-{family}"),
                        bin.clone(),
                        vec![family.into()],
                        env,
                    )
                });
            }
            if let Some(server) = android_server(&bin, tools, trek_core::android::find_sdk()) {
                out.push(server);
            }
            if tools.video {
                out.push(video_server(&bin));
            }
        }
        // Figma's own server in its desktop app: local and without a login, so every agent can
        // have it (one that can't take HTTP servers says so when its session starts).
        if tools.figma_desktop
            && !tools
                .mcp_servers
                .iter()
                .any(|s| s.enabled && s.name == trek_core::settings::FIGMA_DESKTOP_SERVER)
        {
            out.push(McpServer::http(
                trek_core::settings::FIGMA_DESKTOP_SERVER,
                trek_core::settings::FIGMA_DESKTOP_URL,
                vec![],
            ));
        }
        // Paper's own server in its desktop app, the same way, while Paper is open: a session
        // started with it closed would only be told the server failed.
        if let Some(paper) = paper_server(tools, trek_core::paper::found()) {
            out.push(paper);
        }
        out
    }

    pub fn fetch_direct_models(&mut self, provider_id: &str, cx: &mut Context<Self>) {
        if !(trek_core::paths::real_agents() || custom_endpoints::reachable(provider_id))
            || self.direct_inflight.contains(provider_id)
        {
            return;
        }
        self.direct_inflight.insert(provider_id.to_string());
        let pid = provider_id.to_string();
        let (tx, rx) = async_channel::bounded(1);
        let pid_clone = pid.clone();
        trek_core::runtime().spawn(async move {
            let listed = trek_agents::direct_provider_models(&pid_clone, None).await;
            let needs_workspace = listed
                .as_ref()
                .is_err_and(|e| e.is::<trek_agents::NeedsWorkspace>());
            let models = listed.unwrap_or_default();
            if !models.is_empty() {
                trek_agents::cache_direct_models(&pid_clone, &models);
            }
            let _ = tx.send((pid_clone, models, needs_workspace)).await;
        });
        let task = cx.spawn(async move |this, cx| {
            let res = rx.recv().await;
            let _ = this.update(cx, |this, cx| {
                this.direct_inflight.remove(&pid);
                if let Ok((pid, models, needs_workspace)) = res {
                    if !models.is_empty() {
                        this.direct_models.insert(pid, models);
                    }
                    if needs_workspace {
                        this.anthropic_needs_workspace(cx);
                    }
                }
                // Also when nothing came back: the menu's "Loading models…" is over.
                cx.notify();
            });
        });
        self.keep(task);
    }

    fn fetch_codex_models(&mut self, cx: &mut Context<Self>) {
        if !trek_core::paths::real_agents() {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx
                .send(trek_agents::codex_models().await.unwrap_or_default())
                .await;
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(models) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.codex_models = models;
                    cx.notify();
                });
            }
        });
        self.keep(task);
    }

    pub fn import_threads(&mut self, cx: &mut Context<Self>) {
        if self.seal_pending() {
            self.seal.import = true;
            return;
        }
        if self.importing {
            return;
        }
        self.importing = true;
        cx.notify();
        let store = self.store.clone();
        let settings = self.settings.import.clone();
        // A session brought in starts at the user's level for new threads, whatever it ran at.
        store.set_import_level(self.settings.general.hand_holding);
        let task = cx.spawn(async move |this, cx| {
            let summary = cx
                .background_executor()
                .spawn(async move { trek_core::import::import_all(&store, &settings) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.importing = false;
                this.import_summary = Some(summary);
                // Projects removed from Trek stay removed: archive anything the import brought back.
                if let Ok(projects) = this.store.projects() {
                    for p in projects.iter().filter(|p| {
                        this.settings
                            .hidden_projects
                            .contains(&p.path.display().to_string())
                    }) {
                        let _ = this.store.archive_project_threads(&p.id);
                    }
                }
                this.reload(cx);
                this.index_for_search(cx);
            });
        });
        self.keep(task);
    }

    /// Onboarding finished or skipped: what it chose becomes the defaults, and it doesn't show
    /// again until a new version ships. `project`: where the first thread starts (else the first
    /// project there is).
    pub fn finish_onboarding(&mut self, project: Option<PathBuf>, cx: &mut Context<Self>) {
        let first_time = !self.settings.onboarding.completed;
        self.settings.onboarding.finish();
        // A first run's draft was seeded from what the scan found; a re-run must not turn
        // whatever the live draft holds (a one-off agent or Full access) into the defaults. The
        // Approvals step saves its own choice.
        if first_time {
            // The best agent that's ready, where the one the draft has isn't.
            let ready = self.ready_agents_found();
            if !ready.contains(&self.draft_prefs.agent)
                && let Some(best) = crate::setup::best_agent(&ready)
            {
                self.draft_prefs.agent = best;
                self.draft_prefs.model = None;
            }
            self.settings.general.hand_holding = self.draft_prefs.hand_holding;
            self.settings.general.default_agent = self.draft_prefs.agent.key();
            // Still looking for agents: the best one found becomes the default when it's over.
            self.pick_default_agent = self.detecting;
        }
        self.save_settings(cx);
        // Someone new hasn't had their threads brought over yet (launch does it once set up).
        if first_time && self.import_summary.is_none() && !self.importing {
            self.import_threads(cx);
        }
        // A step opened from Settings › Get Set Up goes back there.
        if let Some(route) = self.onboarding_return.take() {
            self.navigate(route, cx);
            return;
        }
        let project = project.or_else(|| self.projects.first().map(|p| p.path.clone()));
        self.navigate(Route::Draft { project }, cx);
    }

    /// Open the first-run steps from `step` (the start when `None`): Get Set Up's Go step by step,
    /// and each item on its list. Nothing is reset; finishing it again changes only what it's told to.
    pub fn open_onboarding(
        &mut self,
        step: Option<crate::onboarding::Step>,
        cx: &mut Context<Self>,
    ) {
        self.onboarding_restart = Some(step.unwrap_or(crate::onboarding::Step::Welcome));
        self.onboarding_return = None;
        self.navigate(Route::Onboarding, cx);
        cx.notify();
    }

    /// Where an unfinished onboarding is, saved so the next launch picks up there.
    pub fn remember_onboarding_step(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.settings.onboarding.due() && self.settings.onboarding.step.as_deref() != Some(key) {
            self.settings.onboarding.step = Some(key.to_string());
            self.save_settings(cx);
        }
    }

    // ---------- updates ----------

    /// Why this copy can't replace itself (`trek_core::update::blocker`), or what a test said.
    fn update_blocker(&self) -> Option<trek_core::update::Blocker> {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        if let Some(said) = self.blocked {
            return said;
        }
        trek_core::update::blocker()
    }

    /// This copy says when a new version is out, and the user downloads and installs it (Linux's
    /// .deb and tarball: `Blocker::notify_only`).
    pub fn updates_by_hand(&self) -> bool {
        self.update_blocker().is_some_and(|b| b.notify_only())
    }

    pub fn update_view(&self, cx: &App) -> UpdateView {
        let blocker = self.update_blocker();
        self.moving_view(crate::updater::wait::with_running(
            crate::updater::describe_update(
                &self.updater.status,
                self.settings.updates.auto_check,
                blocker,
                self.settings.updates.channel,
            ),
            &self.updater.status,
            self.restart_moment(cx),
            self.updater.later.as_deref(),
        ))
    }

    pub fn run_update_action(&mut self, action: UpdateAction, cx: &mut Context<Self>) {
        match action {
            UpdateAction::Move => self.move_trek(cx),
            UpdateAction::MoveNow => self.move_now(cx),
            UpdateAction::RemoveOldCopy => self.remove_offered_old_copy(cx),
            UpdateAction::DismissOldCopy => self.dismiss_old_copy(cx),
            UpdateAction::Check => self.check_for_updates(true, cx),
            UpdateAction::Download => self.download_update(cx),
            // Linux's .deb and tarball: the release's page, built from the feed and the version
            // the check found (never a link the manifest gives).
            UpdateAction::OpenDownloadPage => {
                if let Some(offer) = &self.updater.offer {
                    cx.open_url(&trek_core::update::download_page(
                        &self.settings.updates,
                        &offer.version,
                    ));
                }
            }
            UpdateAction::Restart => {
                self.updater.later = None;
                self.restart_to_update(cx)
            }
            UpdateAction::Later => self.put_update_off(cx),
            // The user's call: what's running stops, and is offered back after the restart.
            UpdateAction::InstallNow => {
                if let UpdateStatus::Ready { staged, .. }
                | UpdateStatus::RestartPending { staged, .. } = self.updater.status.clone()
                {
                    self.restart_countdown = None;
                    self.install_update(staged, cx);
                }
            }
            // The user's call: what's running stops.
            UpdateAction::RestartNow => {
                if let UpdateStatus::RestartPending { staged, .. } = self.updater.status.clone() {
                    self.restart_countdown = None;
                    self.install_update(staged, cx);
                } else if self.restart_wanted {
                    self.restart_countdown = None;
                    self.restart_wanted = false;
                    self.restart_now(cx);
                }
            }
        }
    }

    /// Ask the release feed for something newer. A background check stays quiet when it fails; a
    /// check the user asked for reports. Never runs while an update is downloading or a restart
    /// into one is pending; one staged and ready is replaced by a newer release.
    pub fn check_for_updates(&mut self, user_initiated: bool, cx: &mut Context<Self>) {
        // A dev build (or one macOS runs from a read-only copy) can't replace itself: don't ask.
        // The user asking asks Windows again whether Trek may write where it is.
        #[cfg(any(test, feature = "test-support"))]
        let said = self
            .blocked
            .inspect(|_| self.checks_asked.push(user_initiated));
        #[cfg(not(any(test, feature = "test-support")))]
        let said: Option<Option<trek_core::update::Blocker>> = None;
        let blocked = said.unwrap_or_else(|| {
            if user_initiated {
                trek_core::update::blocker_now()
            } else {
                trek_core::update::blocker()
            }
        });
        // Linux's .deb and tarball do ask, only to say what's out (`Blocker::notify_only`): what the
        // check finds is never downloaded.
        if blocked.is_some_and(|b| !b.notify_only()) {
            cx.notify();
            return;
        }
        let downloads = blocked.is_none();
        let Some(ticket) = self
            .updater
            .begin_check(self.settings.updates.channel, now_ms())
        else {
            return;
        };
        cx.notify();
        let urls = trek_core::update::manifest_urls(&self.settings.updates);
        let channel = self.settings.updates.channel;
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx
                .send(
                    trek_core::update::check(&urls, channel)
                        .await
                        .map_err(|e| trek_core::update::why(&e)),
                )
                .await;
        });
        let task = cx.spawn(async move |this, cx| {
            let Ok(result) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                let auto_download = downloads && this.settings.updates.auto_download;
                let before = this.updater.offer.as_ref().map(|o| o.version.clone());
                let download = this.updater.finish_check(
                    ticket,
                    result,
                    user_initiated,
                    auto_download,
                    now_ms(),
                );
                // A newer release than the one staged: that one goes.
                let replaced = this.updater.take_replaced();
                this.discard_staged(replaced, cx);
                if download {
                    this.download_update(cx);
                }
                let found = this.updater.offer.as_ref().map(|o| o.version.clone());
                if found.is_some() && found != before {
                    this.fetch_changelog(cx);
                }
                cx.notify();
            });
        });
        self.keep(task);
    }

    /// Read the published release notes (`trek_core::changelog`) for "What's new" and the release
    /// history; an update that was found reads them again, as they now include it.
    pub fn fetch_changelog(&mut self, cx: &mut Context<Self>) {
        let updates = self.settings.updates.clone();
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx.send(trek_core::changelog::fetch(&updates).await).await;
        });
        let task = cx.spawn(async move |this, cx| match rx.recv().await {
            Ok(Ok(releases)) => {
                let _ = this.update(cx, |this, cx| {
                    this.updater.changelog = releases;
                    cx.notify();
                });
            }
            Ok(Err(e)) => tracing::info!("release notes: {e:#}"),
            Err(_) => {}
        });
        self.keep(task);
    }

    /// What this version brought, until the user has seen it: only after an update, and only for
    /// a release (a dev build has no notes of its own).
    pub fn whats_new(&self) -> Option<&trek_core::changelog::Release> {
        // A .deb or tarball install is updated by hand (`notify_only`), and has notes as much.
        if trek_core::update::blocker().is_some_and(|b| !b.notify_only())
            || self.settings.updates.seen_notes == trek_core::VERSION
        {
            return None;
        }
        self.updater
            .installed_release()
            .filter(|r| !r.notes.is_empty())
    }

    /// Trek was updated, and the user hasn't looked at what that brought: the sidebar says so, from
    /// the first frame (the notes themselves take a moment to arrive).
    pub fn just_updated(&self) -> bool {
        self.whats_new().is_some()
            || (self.settings.updates.seen_notes != trek_core::VERSION
                && self.updated_from().is_some())
    }

    pub fn mark_whats_new_seen(&mut self, cx: &mut Context<Self>) {
        if self.settings.updates.seen_notes != trek_core::VERSION {
            self.settings.updates.seen_notes = trek_core::VERSION.into();
            self.save_settings(cx);
            cx.notify();
        }
    }

    /// Release notes for the update on offer: every release since this one.
    pub fn pending_changes(&self) -> Option<crate::updater::Changes> {
        self.updater.pending_changes(
            self.settings.updates.channel,
            trek_core::changelog::github_repo(&self.settings.updates).as_deref(),
        )
    }

    /// Trek came to the front: look for an update now if the last look is a few minutes old.
    pub fn check_for_updates_on_activate(&mut self, cx: &mut Context<Self>) {
        self.updater.check_on_activate(now_ms());
        self.maybe_check_for_updates(cx);
    }

    /// Re-check every quarter hour while Trek stays open, an update staged or not (housekeeping
    /// calls this every minute).
    fn maybe_check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self
            .updater
            .check_due(self.settings.updates.auto_check, now_ms())
        {
            self.check_for_updates(false, cx);
        }
    }

    /// Download, verify and unpack the update the last check found; it's `Ready` once the new
    /// bundle sits staged, so installing is a rename.
    pub fn download_update(&mut self, cx: &mut Context<Self>) {
        // Linux's .deb and tarball only say what's out: nothing downloads there.
        if self.updates_by_hand() {
            return;
        }
        let Some(crate::updater::DownloadJob {
            update,
            ticket,
            cancel,
        }) = self.updater.begin_download()
        else {
            return;
        };
        let version = update.version.to_string();
        cx.notify();
        // The error, and whether it may pass (offline) so it's worth retrying within the hour.
        let (tx, rx) = async_channel::bounded::<Result<PathBuf, (Said, bool)>>(1);
        let (ptx, prx) = async_channel::unbounded::<f32>();
        trek_core::runtime().spawn(async move {
            let staged = async {
                let archive = trek_core::update::download(&update, &cancel, |p| {
                    let _ = ptx.try_send(p);
                })
                .await?;
                let expected = update.build();
                tokio::task::spawn_blocking(move || {
                    trek_core::update::stage(&archive, &expected, &cancel)
                })
                .await?
            };
            let result = staged.await.map_err(|e: anyhow::Error| {
                (
                    trek_core::update::why(&e),
                    trek_core::update::is_transient(&e),
                )
            });
            let _ = tx.send(result).await;
        });
        let progress_task = cx.spawn(async move |this, cx| {
            while let Ok(p) = prx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    if this.updater.download_progress(ticket, p) {
                        cx.notify();
                    }
                });
            }
        });
        let task = cx.spawn(async move |this, cx| {
            let Ok(result) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                if let Some(unwanted) =
                    this.updater
                        .finish_download(ticket, version, result, now_ms())
                {
                    cx.background_executor()
                        .spawn(async move { trek_core::update::discard(&unwanted) })
                        .detach();
                }
                // Said once, where it can't be missed: the sidebar's pill alone read as "it never
                // told me". With chats running its button doesn't stop them, it waits for them.
                if let UpdateStatus::Ready { version, .. } = this.updater.status.clone()
                    && this.ready_said.as_deref() != Some(version.as_str())
                {
                    this.ready_said = Some(version.clone());
                    let running = this.running_work();
                    // The update card says it itself.
                    if !this.update_card_open {
                        cx.emit(WorkspaceEvent::Toast {
                            message: if running.any() {
                                this.update_view(cx).line
                            } else {
                                t!("update-ready", version = version)
                            },
                            undo: Some(if running.any() {
                                UndoAction::InstallWhenFree
                            } else {
                                UndoAction::RestartToUpdate
                            }),
                        });
                    }
                }
                // Test hook (docs/RELEASING.md): restart as soon as the update is ready instead of
                // waiting for a click or for Trek to quit.
                if matches!(this.updater.status, UpdateStatus::Ready { .. })
                    && std::env::var_os("TREK_UPDATE_AUTO_RESTART").is_some()
                {
                    this.restart_to_update(cx);
                }
                cx.notify();
            });
        });
        self.keep(progress_task);
        self.keep(task);
    }

    /// Delete a staged update that won't be installed (the channel changed, a newer release took
    /// its place), so it's never installed on quit.
    fn discard_staged(&mut self, staged: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(staged) = staged {
            cx.background_executor()
                .spawn(async move { trek_core::update::discard(&staged) })
                .detach();
        }
    }

    /// What holds an update's restart back: agent turns and the agent's own sub-agents working in
    /// the background, Trek's own work on files, and the iPhone app being installed. Shells and
    /// monitors don't: a dev server can run all day, and the restart notice says it stops them.
    pub fn work_in_flight(&self) -> bool {
        let update_due = self
            .agent_updates
            .queued_where(|a| self.agent_hold(a) != Some(Hold::Background));
        self.agent_updates.running()
            || update_due
            || self.phone_update.running
            || self.live.values().any(|l| {
                chat_at_work(l)
                    || l.preparing
                    || l.loading
                    || l.removing
                    || l.git_busy
                    || !l.held.is_empty()
            })
    }

    /// What a restart would stop now, as the user knows it: chats, however many sub-agents and
    /// side chats each has out (those aren't chats of their own to the user). The iPhone app being
    /// installed counts; a phone that's connected doesn't, as it reconnects by itself.
    pub fn running_work(&self) -> crate::updater::wait::Running {
        let root = |id: &str| {
            let mut at = id.to_string();
            // Bounded in case a store ever held a loop.
            for _ in 0..32 {
                match self
                    .thread(&at)
                    .and_then(|t| t.parent_id.clone().or_else(|| t.side_of.clone()))
                    .filter(|up| self.thread(up).is_some())
                {
                    Some(up) => at = up,
                    None => break,
                }
            }
            at
        };
        let chats: HashSet<String> = self
            .live
            .iter()
            .filter(|(id, l)| !crate::machines::is_remote(id) && chat_at_work(l))
            .map(|(id, _)| root(id))
            .collect();
        crate::updater::wait::Running {
            chats: chats.len(),
            phone: self.phone_update.running,
            other: chats.is_empty() && !self.phone_update.running && self.work_in_flight(),
        }
    }

    /// How things stand for a restart: what it would stop, what the user would lose, and whether
    /// they're in the middle of something.
    pub fn restart_moment(&self, cx: &App) -> crate::updater::wait::Moment {
        crate::updater::wait::Moment {
            running: self.running_work(),
            typing: self.typing_now(cx),
            unsaved: self.unsaved_files(cx),
        }
    }

    /// Install now unless a restart would cut something off (`restart_moment`); otherwise once it
    /// wouldn't.
    pub fn restart_to_update(&mut self, cx: &mut Context<Self>) {
        if let UpdateStatus::Ready { version, staged } = self.updater.status.clone() {
            let moment = self.restart_moment(cx);
            if moment.running.any() || moment.unsaved > 0 {
                self.updater.status = UpdateStatus::RestartPending { version, staged };
                // The update card says it itself.
                if !self.update_card_open {
                    let message = self.update_view(cx).line;
                    cx.emit(WorkspaceEvent::Toast {
                        message,
                        undo: None,
                    });
                }
                cx.notify();
            } else {
                self.install_update(staged, cx);
            }
        }
    }

    /// Later, or a countdown called off: the update waits for the user to come back to it, or for
    /// Trek to quit, whichever is first.
    fn put_update_off(&mut self, cx: &mut Context<Self>) {
        self.restart_countdown = None;
        if let UpdateStatus::Ready { version, .. } | UpdateStatus::RestartPending { version, .. } =
            &self.updater.status
        {
            self.updater.later = Some(version.clone());
        }
        if let UpdateStatus::RestartPending { version, staged } = self.updater.status.clone() {
            self.updater.status = UpdateStatus::Ready { version, staged };
        }
        cx.notify();
    }

    /// Once nothing holds it back (`updater::wait::Moment::hold`), a restart left pending counts
    /// down `RESTART_GRACE` first, with a toast that can call it off. Someone typing, or with edits
    /// not saved, isn't interrupted: it comes back to this as turns end, and every minute.
    fn maybe_restart_for_update(&mut self, cx: &mut Context<Self>) {
        self.maybe_move(cx);
        let to_update = matches!(self.updater.status, UpdateStatus::RestartPending { .. });
        if !(to_update || self.restart_wanted)
            || self.restart_moment(cx).hold().is_some()
            || self.restart_countdown.is_some()
        {
            return;
        }
        // Shells left running don't hold the update back (a dev server can run all day), but the
        // restart ends them: the toast says so while it can still be cancelled.
        let work: Vec<&str> = self
            .live
            .values()
            .filter(|l| l.commands.is_some())
            .flat_map(|l| l.background.iter().map(|b| b.task.title.as_str()))
            .collect();
        let message = restart_message(RESTART_GRACE.as_secs(), to_update, &work);
        cx.emit(WorkspaceEvent::Toast {
            message,
            undo: Some(UndoAction::CancelRestart),
        });
        self.restart_countdown = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESTART_GRACE).await;
            let _ = this.update(cx, |this, cx| {
                this.restart_countdown = None;
                // Work that started meanwhile is waited for again, and someone who started typing
                // (housekeeping comes back).
                if this.restart_moment(cx).hold().is_some() {
                    return;
                }
                if let UpdateStatus::RestartPending { staged, .. } = this.updater.status.clone() {
                    this.install_update(staged, cx);
                } else if this.restart_wanted {
                    this.restart_wanted = false;
                    this.restart_now(cx);
                }
            });
        }));
    }

    fn install_update(&mut self, staged: PathBuf, cx: &mut Context<Self>) {
        let version = match &self.updater.status {
            UpdateStatus::Ready { version, .. } | UpdateStatus::RestartPending { version, .. } => {
                Some(version.clone())
            }
            _ => None,
        };
        let installed = match trek_core::update::install(&staged) {
            Ok(installed) => installed,
            Err(e) => {
                tracing::warn!("update install failed: {e:#}");
                self.updater.failure = crate::updater::card::Failure::Install;
                self.updater.status = UpdateStatus::Failed(said!(
                    "update-not-installed",
                    error = trek_core::update::why(&e)
                ));
                cx.notify();
                return;
            }
        };
        // Installed: nothing is left for the quit hook to do.
        self.updater.status = UpdateStatus::Idle;
        if let Err(e) = trek_core::update::relaunch(&installed, crate::system::app_is_active()) {
            tracing::warn!("relaunch after update failed: {e:#}");
            // On Windows the relaunch is the install (trek-update swaps the folder once Trek has
            // quit): nothing changed, and the next check downloads the update again.
            let (failure, message) = if cfg!(windows) {
                (
                    crate::updater::card::Failure::Install,
                    said!("update-not-installed", error = trek_core::update::why(&e)),
                )
            } else {
                (
                    crate::updater::card::Failure::Restart,
                    said!("update-installed"),
                )
            };
            self.updater.failure = failure;
            self.updater.status = UpdateStatus::Failed(message);
            cx.notify();
            return;
        }
        self.leaving = true;
        // Once this update is over: where the user is, is the windows' to say, and one of them may
        // be what asked for the restart.
        let ws = cx.entity();
        cx.defer(move |cx| {
            if let Some(version) = version {
                crate::come_back::leave(&ws, version, cx);
            }
            ws.update(cx, |ws, _| ws.shutdown_sessions());
            cx.quit();
        });
    }

    /// Start Trek again: the way back to its permissions once its bundle was replaced on disk
    /// (`permissions::Status::Replaced`). Now, or once agent turns are over, as "Restart to
    /// update" does.
    pub fn restart_trek(&mut self, cx: &mut Context<Self>) {
        if self.work_in_flight() {
            self.restart_wanted = true;
            cx.emit(WorkspaceEvent::Toast {
                message: t!("restart-later"),
                undo: None,
            });
            cx.notify();
            return;
        }
        self.restart_now(cx);
    }

    fn restart_now(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = trek_core::update::restart(crate::system::app_is_active()) {
            tracing::warn!("restart failed: {e:#}");
            cx.emit(WorkspaceEvent::Failure {
                message: t!("restart-failed", error = trek_core::update::why(&e).shown()),
            });
            return;
        }
        self.shutdown_sessions();
        cx.quit();
    }

    /// Quitting with an update ready installs it, so the next launch is the new version.
    fn install_on_quit(&mut self) {
        if let UpdateStatus::Ready { staged, .. } | UpdateStatus::RestartPending { staged, .. } =
            &self.updater.status
        {
            // On Windows `install` gets it ready and `swap_on_exit` has trek-update swap it in once
            // Trek has exited.
            match trek_core::update::install(staged)
                .and_then(|installed| trek_core::update::swap_on_exit(&installed))
            {
                Ok(()) => tracing::info!("update installed on quit"),
                Err(e) => tracing::warn!("update install on quit failed: {e:#}"),
            }
        }
    }

    pub fn shutdown_sessions(&mut self) {
        for live in self.live.values() {
            if let Some(tx) = &live.commands {
                let _ = tx.try_send(Command::Shutdown);
            }
        }
        self.drop_warm();
        self.drop_spare_chat();
    }
}

/// One piece of a thread's git work (blocking). Returns how many files a restore changed.
fn git_job(store: &Store, thread: &str, job: GitJob) -> anyhow::Result<GitDone> {
    use trek_core::checkpoint::{KEEP, Repo};
    let repo_at = |path: &std::path::Path| {
        Repo::find(path)
            .ok_or_else(|| anyhow::anyhow!("{} isn't a git repository any more", path.display()))
    };
    match job {
        GitJob::Checkpoint { cwd, item } => {
            // Folders outside git get no checkpoints; one with a `.git` that git can't open is
            // told why (an unknown extension, dubious ownership).
            if !in_repo(Some(&cwd)) {
                return Ok(GitDone::Nothing);
            }
            let repo = Repo::open(&cwd)?;
            let sha = repo.snapshot(thread, &item)?;
            store.add_checkpoint(thread, &item, &repo.top, &sha)?;
            // Taken all the same if the oldest can't go now (a lock held): next time.
            if let Err(e) = prune_checkpoints(store, thread, KEEP) {
                tracing::warn!("prune checkpoints of {thread}: {e:#}");
            }
            Ok(GitDone::Taken)
        }
        GitJob::FindPoint { agent, session, .. } => {
            Ok(GitDone::Point(trek_agents::session_tail(&agent, &session)))
        }
        GitJob::Restore { repo, sha, only } => {
            let r = repo_at(&repo)?;
            let only: HashSet<String> = match only {
                RestoreOnly::Turns(spans) => spans.paths(store, thread, &r)?,
                RestoreOnly::Paths(paths) => paths.into_iter().collect(),
            };
            if only.is_empty() {
                return Ok(GitDone::Restored(trek_core::checkpoint::Restored::default()));
            }
            Ok(GitDone::Restored(r.restore_in(&sha, thread, &only)?))
        }
        GitJob::Forget { repo, items } => {
            if let Some(r) = trek_core::checkpoint::refs_repo(store, thread, &repo) {
                r.delete(thread, &items)?;
            }
            store.delete_checkpoints(thread, &items)?;
            Ok(GitDone::Nothing)
        }
        GitJob::ForgetAll { repo } => {
            if let Some(r) = trek_core::checkpoint::refs_repo(store, thread, &repo) {
                r.delete_all(thread)?;
            }
            let items: Vec<String> = store
                .checkpoints(thread)?
                .into_iter()
                .map(|c| c.item_id)
                .collect();
            store.delete_checkpoints(thread, &items)?;
            Ok(GitDone::Nothing)
        }
        GitJob::Link { repo, checkpoints } => {
            repo_at(&repo)?.link(thread, &checkpoints)?;
            for (item, sha) in &checkpoints {
                store.add_checkpoint(thread, item, &repo, sha)?;
            }
            Ok(GitDone::Nothing)
        }
    }
}

/// Keep only `thread`'s newest `keep` checkpoints, so refs don't pile up in the repo.
fn prune_checkpoints(store: &Store, thread: &str, keep: usize) -> anyhow::Result<()> {
    let all = store.checkpoints(thread)?;
    let Some(old) = all
        .len()
        .checked_sub(keep)
        .filter(|n| *n > 0)
        .map(|n| &all[..n])
    else {
        return Ok(());
    };
    let mut by_repo: HashMap<&std::path::Path, Vec<String>> = HashMap::new();
    for c in old {
        by_repo
            .entry(c.repo.as_path())
            .or_default()
            .push(c.item_id.clone());
    }
    for (path, items) in by_repo {
        if let Some(r) = trek_core::checkpoint::Repo::find(path) {
            r.delete(thread, &items)?;
        }
        store.delete_checkpoints(thread, &items)?;
    }
    Ok(())
}

/// How a fork of `thread`'s whole conversation (`kept`) picks it up: the agent's session copied
/// as it stands (`mark`: its latest point), or a recap.
fn whole_session(
    thread: &Thread,
    mark: Option<String>,
    kept: &[Item],
    native: bool,
) -> Option<Reopen> {
    if !kept.iter().any(|i| matches!(i, Item::User { .. })) {
        return None;
    }
    // A rewind or fork not yet picked up says where the conversation stands.
    let (session, at) = match &thread.reopen {
        Some(Reopen::Native { session, at, .. }) => (Some(session.clone()), at.clone()),
        Some(Reopen::Recap) => (None, None),
        None => (
            thread.native_id.clone(),
            mark.or_else(|| thread.native_at.clone()),
        ),
    };
    match session {
        Some(session) if native => Some(Reopen::Native {
            session,
            at,
            fork: true,
        }),
        _ => Some(Reopen::Recap),
    }
}

/// A chat a restart would cut off: its turn, a plan waiting for an answer, messages waiting to go,
/// or its agent's sub-agents out.
fn chat_at_work(l: &LiveThread) -> bool {
    (l.commands.is_some() && (l.turn_started.is_some() || l.background_agents().next().is_some()))
        || l.permissions.iter().any(|p| p.after_turn)
        // What agents sent is kept across a restart, and left as it is may wait for days.
        || l.queued.iter().any(|q| !q.from_agent() || l.loading || l.preparing)
        || !l.left_over.is_empty()
}

/// Until when a thread is snoozed: its time, and its day unless that's today.
pub(crate) fn snoozed_until(at: i64) -> String {
    use chrono::{Datelike as _, Timelike as _};
    let Some(at) = chrono::DateTime::from_timestamp_millis(at) else {
        return String::new();
    };
    let at = at.with_timezone(&chrono::Local);
    let time = t!(
        "time-clock",
        hour = at.hour(),
        minute = format!("{:02}", at.minute())
    );
    if at.date_naive() == chrono::Local::now().date_naive() {
        t!("thread-snoozed-until-time", time = time)
    } else {
        t!(
            "thread-snoozed-until-day",
            weekday = t!("time-weekday", weekday = at.weekday().number_from_monday()),
            time = time
        )
    }
}

/// The toast before an update restart, naming the background work it will end.
fn restart_message(secs: u64, to_update: bool, work: &[&str]) -> String {
    let why = if to_update { "update" } else { "plain" };
    let name = |t: &str| {
        t.lines()
            .next()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(60)
            .collect::<String>()
    };
    match work {
        [] => t!("restart-in", why = why, seconds = secs),
        [one] => t!(
            "restart-stops-one",
            why = why,
            seconds = secs,
            task = name(one)
        ),
        _ => t!(
            "restart-stops",
            why = why,
            seconds = secs,
            count = work.len()
        ),
    }
}

/// Said in a transcript whose next session starts with a recap.
fn recap_notice(agent: &AgentId) -> Said {
    said!("notice-recap", agent = agent.display_name())
}

fn level_said(level: HandHolding) -> Said {
    match level {
        HandHolding::Supervised => said!("palette-supervised"),
        HandHolding::AutoAcceptEdits => said!("palette-edits"),
        HandHolding::Auto => said!("palette-auto"),
        HandHolding::FullAccess => said!("palette-full"),
    }
}

/// One round of background indexing: everything waiting in the backfill, then up to 16 imported
/// transcripts. Returns true while imported threads remain.
fn index_step(store: &Store) -> bool {
    loop {
        match store.backfill_search(500) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => {
                tracing::warn!("search backfill: {e}");
                break;
            }
        }
    }
    let batch = match store.imported_to_index(16) {
        Ok(batch) => batch,
        Err(e) => {
            tracing::warn!("search index: {e}");
            return false;
        }
    };
    for t in &batch {
        let items = match trek_core::import::transcript_bytes(t.source, &t.native_id) {
            Some(n) if n > trek_core::store::INDEX_MAX_BYTES => None,
            _ => trek_core::import::load_transcript(t.source, &t.native_id).ok(),
        };
        if let Err(e) = store.index_imported(&t.thread_id, items.as_deref(), t.updated_at) {
            tracing::warn!("search index {}: {e}", t.thread_id);
            return false;
        }
    }
    !batch.is_empty()
}

/// Start an agent session. In an isolated (test) process only the mock agent runs: any other
/// would be one of the user's own CLIs, signed in to their account, writing to their history.
/// Live tests ask for a real one (`TREK_LIVE_AGENT`), a capture run for the real agents
/// (`paths::allow_real_agents`) too.
fn start_session(
    config: SessionConfig,
    account: Option<trek_core::accounts::Account>,
) -> trek_agents::SessionHandle {
    let mock = matches!(&config.agent, AgentId::Direct(p) if catalog::is_mock(p));
    // An endpoint on this computer is no account of the user's: a stand-in server answers for it.
    let here = matches!(&config.agent, AgentId::Direct(p) if custom_endpoints::reachable(p));
    if mock
        || here
        || trek_core::paths::real_agents()
        || std::env::var_os("TREK_LIVE_AGENT").is_some()
    {
        return trek_agents::start_on(config, account);
    }
    let (commands, _) = async_channel::unbounded();
    let (tx, events) = async_channel::unbounded();
    let why = format!("{} isn't started in tests.", config.agent.display_name());
    let _ = tx.try_send(AgentEvent::Error(why.into()));
    let _ = tx.try_send(AgentEvent::Exited);
    trek_agents::SessionHandle {
        commands,
        events,
        log: Default::default(),
        reopens: Default::default(),
    }
}

/// Lock `dir` for this process (an advisory `flock` on a file in it, released when the process
/// ends): `Ok(Some(lock))` to keep while the folder is ours, `Ok(None)` when another process
/// holds it.
#[cfg(windows)]
pub fn lock_folder(dir: &std::path::Path) -> std::io::Result<Option<std::fs::File>> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Foundation::ERROR_LOCK_VIOLATION;
    use windows_sys::Win32::Storage::FileSystem::{
        LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
    };
    // Opened with the default sharing: another Trek opens the file too, and its lock is what says no.
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("trek.lock"))?;
    // SAFETY: LockFileEx on a handle this function owns; an all-zero OVERLAPPED locks from offset 0.
    let mut overlapped = unsafe { std::mem::zeroed() };
    // The lock goes when the handle closes, which the system does when the process ends.
    if unsafe {
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut overlapped,
        )
    } != 0
    {
        return Ok(Some(file));
    }
    match std::io::Error::last_os_error() {
        e if e.raw_os_error() == Some(ERROR_LOCK_VIOLATION as i32) => Ok(None),
        e => Err(e),
    }
}

#[cfg(unix)]
pub fn lock_folder(dir: &std::path::Path) -> std::io::Result<Option<std::fs::File>> {
    use std::os::fd::AsRawFd as _;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("trek.lock"))?;
    // SAFETY: flock on a descriptor this function owns.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(file));
    }
    match std::io::Error::last_os_error() {
        e if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        e => Err(e),
    }
}

/// The data folder's lock, and which folder it's for, held for as long as the process runs.
static DATA_FOLDER_LOCK: std::sync::OnceLock<(PathBuf, std::fs::File)> = std::sync::OnceLock::new();

/// Keep the lock on data folder `dir` a launch took before the workspace existed
/// (`single_instance`). Locks are per open file, so taking it again would find it taken.
pub fn keep_data_folder_lock(dir: PathBuf, lock: std::fs::File) {
    let _ = DATA_FOLDER_LOCK.set((dir, lock));
}

/// Take the data folder for this process, for as long as it runs. False when another Trek has
/// it (a dev build sharing the folder, say): what that one has open isn't this one's to close.
fn hold_data_folder() -> bool {
    let dir = trek_core::paths::data_dir();
    if DATA_FOLDER_LOCK.get().is_some_and(|(held, _)| *held == dir) {
        return true;
    }
    match lock_folder(&dir) {
        Ok(Some(lock)) => {
            let _ = DATA_FOLDER_LOCK.set((dir, lock));
            true
        }
        Ok(None) => {
            tracing::warn!(
                "another Trek is using {}; turns it left open are left to it",
                trek_core::paths::data_dir().display()
            );
            false
        }
        Err(e) => {
            tracing::warn!("lock the data folder: {e}");
            true
        }
    }
}

/// The default agent, model, effort, hand-holding and account.
type DefaultPrefs = (String, Option<String>, Effort, HandHolding, Option<String>);

/// The settings that seed a new thread's composer.
fn default_prefs_key(s: &Settings) -> DefaultPrefs {
    let g = &s.general;
    (
        g.default_agent.clone(),
        g.default_model.clone(),
        g.default_effort,
        g.hand_holding,
        g.default_account.clone(),
    )
}

/// How much text an item holds: what a save writes for it, and indexes for search.
fn item_bytes(item: &Item) -> usize {
    match item {
        Item::User { text, .. }
        | Item::Assistant { text }
        | Item::Reasoning { text }
        | Item::Limit { text, .. } => text.len(),
        Item::Notice { text } | Item::Error { text } => text.len(),
        Item::Tool {
            title,
            detail,
            output,
            ..
        } => title.len() + detail.len() + output.len(),
        Item::TurnEnd { .. } | Item::Handoff { .. } => 0,
    }
}

/// How long a save mid-turn waits after a change, when the largest changed row holds `largest`
/// bytes. A save rewrites a changed row whole and indexes all its text for search again, on the
/// main thread: an answer streaming for half an hour grows past a megabyte, and saving it every
/// second stalled the window more each minute. A second for anything under 128 KB, as ever, and
/// a second more for each 64 KB beyond, up to five (reached at 320 KB, where a save costs about
/// 20 ms): an answer is that long only once, and a crash then loses the last five seconds of
/// it at most, a few KB of text.
fn save_delay(largest: usize) -> Duration {
    const PER_SECOND: usize = 64 * 1024;
    const LONGEST: usize = 5;
    Duration::from_secs((largest / PER_SECOND).clamp(1, LONGEST) as u64)
}

/// Convenience for views.
pub fn workspace_global(cx: &App) -> Entity<Workspace> {
    cx.global::<GlobalWorkspace>().0.clone()
}

pub struct GlobalWorkspace(pub Entity<Workspace>);
impl gpui_kit::Global for GlobalWorkspace {}

pub fn init(cx: &mut App) -> Entity<Workspace> {
    let ws = cx.new(Workspace::new);
    cx.set_global(GlobalWorkspace(ws.clone()));
    ws
}

/// The command `text` is, if it's one Trek answers itself (`run_builtin_command`).
fn builtin_command(text: &str) -> Option<&str> {
    let cmd = text.trim().strip_prefix('/')?.split_whitespace().next()?;
    matches!(
        cmd,
        "permissions"
            | "access"
            | "mode"
            | "clear"
            | "new"
            | "usage"
            | "context"
            | "cost"
            | "model"
    )
    .then_some(cmd)
}

/// Commands Trek handles itself, shown first in the `/` menu.
pub const BUILTIN_COMMANDS: &[&str] = &[
    "new",
    "usage",
    "context",
    "cost",
    "model",
    "permissions",
    "permissions supervised",
    "permissions edits",
    "permissions auto",
    "permissions full",
    "consult",
    "consult arena",
    "restate",
];

/// What Trek's own command `name` does, as the `/` menu and a phone's say it.
pub fn builtin_about(name: &str) -> Option<Said> {
    Some(match name {
        "new" => said!("command-new"),
        "usage" => said!("command-usage"),
        "context" => said!("command-context"),
        "cost" => said!("command-cost"),
        "model" => said!("command-model"),
        "permissions" => said!("command-permissions"),
        "permissions supervised" => said!("command-supervised"),
        "permissions edits" => said!("command-edits"),
        "permissions auto" => said!("command-auto"),
        "permissions full" => said!("command-full"),
        "consult" => said!("command-consult"),
        "consult arena" => said!("command-arena"),
        "restate" => said!("command-restate"),
        _ => return None,
    })
}

/// The thread `scope` shows: a thread window's own, or whatever thread the main window is on.
fn scope_thread<'a>(scope: &'a Scope, route: &'a Route) -> Option<&'a str> {
    match (scope, route) {
        (Scope::Thread(id), _) | (Scope::Main, Route::Thread(id)) => Some(id),
        _ => None,
    }
}

/// The main window is composing a new thread: a draft, or Study (whose composer starts a session).
fn scope_is_draft(scope: &Scope, route: &Route) -> bool {
    *scope == Scope::Main && matches!(route, Route::Draft { .. } | Route::Study)
}

/// See `Workspace::shown_in`. `main`: the main window's scope showing the thread, if one does;
/// `own_window`: the thread has a window of its own; `main_open`: the main window hasn't been
/// closed.
fn shown_in(id: &str, main: Option<Scope>, own_window: bool, main_open: bool) -> Option<Scope> {
    if own_window {
        Some(Scope::Thread(id.to_string()))
    } else if main_open {
        main
    } else {
        None
    }
}

/// What a failed clone says: the last line of what git or gh wrote (it names the cause), without
/// its "fatal:", and for a repository it couldn't see, what to check.
fn clone_failure(stderr: &str) -> String {
    let Some(last) = stderr.lines().map(str::trim).rev().find(|l| !l.is_empty()) else {
        return t!("error-claude-no-reason");
    };
    let last = last
        .trim_start_matches("fatal: ")
        .trim_start_matches("error: ");
    let lower = last.to_lowercase();
    if lower.contains("not found") || lower.contains("could not read username") {
        t!("clone-not-seen")
    } else {
        last.to_string()
    }
}

/// Drop `id`'s window from the registry if it's still `handle` (a newer window for the same
/// thread may have replaced it). Returns whether anything changed.
fn forget_window<W: PartialEq>(windows: &mut HashMap<String, W>, id: &str, handle: W) -> bool {
    let current = windows.get(id) == Some(&handle);
    if current {
        windows.remove(id);
    }
    current
}

/// `scope`'s view of who's looking: shown in the main window (`in_main`) or its own `window`,
/// against the frontmost Trek window (`active`, none when another app is in front).
fn viewing<W: PartialEq + Copy>(
    in_main: bool,
    window: Option<W>,
    main: Option<W>,
    active: Option<W>,
) -> bool {
    match active {
        None => in_main || window.is_some(),
        Some(a) => (in_main && main == Some(a)) || window == Some(a),
    }
}

impl Workspace {
    /// What `id` and the sub-agents under it spent, from the store (an imported thread's
    /// history before Trek took it on as far as the store kept it: `load_for_view` reads it).
    fn load_spend(&self, id: &str) -> crate::cost::ThreadSpend {
        let mut own = self.store.usage_of(&[id.to_string()]).unwrap_or_default();
        if let Some(t) = self.thread(id) {
            own.splice(
                0..0,
                trek_core::basecamp::history_usage(&self.store, t, false),
            );
        }
        let subs = self.store.descendants(id).unwrap_or_default();
        let theirs = self.store.usage_of(&subs).unwrap_or_default();
        let sub_threads = theirs
            .iter()
            .map(|r| r.thread_id.as_str())
            .collect::<HashSet<_>>()
            .len();
        // Started to advise (the default), as far as this run knows.
        let consults = subs.iter().all(|c| {
            self.delegations
                .get(c)
                .is_none_or(|d| d.mode == trek_core::orchestrate::Mode::Advise)
        });
        crate::cost::ThreadSpend {
            own: trek_core::store::UsageRow::spend(&own),
            subs: trek_core::store::UsageRow::spend(&theirs),
            sub_threads,
            consults,
        }
    }

    /// What `id` spent, as the status strip shows it.
    pub fn spend_of(&self, id: &str) -> crate::cost::ThreadSpend {
        self.live
            .get(id)
            .and_then(|l| l.spend.clone())
            .unwrap_or_else(|| self.load_spend(id))
    }

    /// How `t`'s tokens are paid for: as its session said, else as its agent's login is (a plan,
    /// a key), or as its provider is.
    pub fn billing_of(&self, t: &Thread) -> Option<Billing> {
        if let Some(b) = self.live.get(&t.id).and_then(|l| l.billing.clone()) {
            return Some(b);
        }
        match &t.agent {
            AgentId::Direct(p)
                if catalog::is_mock(p) || catalog::direct_provider(p).is_some_and(|d| d.local) =>
            {
                Some(Billing::Local)
            }
            AgentId::Direct(_) => Some(Billing::Metered),
            agent => self
                .status_on(agent, t.account.as_deref())
                .and_then(|s| s.billing.clone()),
        }
    }

    /// Keep what a turn of `id` used, priced: by the agent, else from the price table at
    /// today's prices, so later price changes don't rewrite what it cost. The thread's spend,
    /// and its share in the threads above it, follow.
    fn record_usage(
        &mut self,
        id: &str,
        used: Vec<(
            Option<String>,
            trek_core::TokenUsage,
            Option<trek_core::UsageCost>,
        )>,
    ) {
        let at = now_ms();
        let Some(t) = self.thread(id) else { return };
        // Unnamed, it's the thread's model (picked since the session started, maybe), or the one
        // the session said it runs when the thread leaves it to the agent.
        let fallback = t
            .model
            .clone()
            .or_else(|| self.live.get(id).and_then(|l| l.session_model.clone()));
        let (agent, parent) = (t.agent.clone(), t.parent_id.clone());
        let mut kept = vec![];
        for (model, tokens, cost) in used {
            let model = model.or_else(|| fallback.clone());
            let cost = cost.or_else(|| {
                model
                    .as_deref()
                    .and_then(|m| trek_core::pricing::estimate(m, &agent, &tokens, at))
                    .map(trek_core::UsageCost::priced)
            });
            if let Err(e) = self
                .store
                .record_usage(id, at, &agent, model.as_deref(), &tokens, cost)
            {
                tracing::warn!("record token usage: {e:#}");
            }
            crate::privacy::count_tokens(self, &agent, model.as_deref(), &tokens, cost);
            kept.push((model, tokens, cost));
        }
        match self.live.get_mut(id).and_then(|l| l.spend.as_mut()) {
            Some(spend) => {
                for (model, tokens, cost) in &kept {
                    spend.own.add(&agent, model.as_deref(), tokens, *cost, at);
                }
            }
            // Started here, it hasn't been read yet: the store has it all now.
            None => {
                let spend = self.load_spend(id);
                self.live.entry(id.to_string()).or_default().spend = Some(spend);
            }
        }
        let mut up = parent;
        while let Some(p) = up {
            if self.live.get(&p).is_some_and(|l| l.spend.is_some()) {
                let spend = self.load_spend(&p);
                if let Some(l) = self.live.get_mut(&p) {
                    l.spend = Some(spend);
                }
            }
            up = self.thread(&p).and_then(|t| t.parent_id.clone());
        }
    }
}

/// Devin, the ACP agent whose plan and quota Trek reads (`trek_agents::devin_status`).
pub fn devin_agent() -> AgentId {
    AgentId::Acp("devin".into())
}

/// Grok Build, the ACP agent whose plan and quota Trek reads (`trek_agents::grok_status`).
pub fn grok_agent() -> AgentId {
    AgentId::Acp("grok".into())
}

/// How often Devin is asked for its quota, at most.
const DEVIN_STATUS_EVERY: i64 = 10 * 60_000;

/// The `/cost` answer: the breakdown the status strip's tooltip shows, as text.
fn cost_reply(billing: Option<&Billing>, spend: &crate::cost::ThreadSpend) -> Said {
    match (billing, crate::cost::breakdown(billing, spend)) {
        (Some(Billing::Local), _) => said!("notice-cost-local"),
        (_, Some(b)) => crate::cost::reply(&b),
        (Some(Billing::Plan(plan)), None) => said!(
            "notice-cost-unused-plan",
            plan = crate::cost::plan_phrase(plan)
        ),
        (_, None) => said!("notice-cost-unused"),
    }
}

pub fn fmt_tokens(n: u64) -> String {
    if n < 1_000 {
        return n.to_string();
    }
    // Rounded first, then named: 999.6K is "1M", not "1000K", and 1.96M is "2M", not "2.0M".
    let k = (n as f64 / 1_000.).round();
    if k < 1_000. {
        return format!("{k:.0}K");
    }
    let tenths = |div: f64| (n as f64 / div * 10.).round() / 10.;
    let (x, unit) = match tenths(1e6) {
        m if m < 1_000. => (m, "M"),
        _ => (tenths(1e9), "B"),
    };
    let s = format!("{x:.1}");
    format!("{}{unit}", s.strip_suffix(".0").unwrap_or(&s))
}

/// Windows: the scheduled task's name for this build. A capture build has one of its own, so
/// running one never touches the installed Trek's.
#[cfg(windows)]
pub fn update_task_name() -> &'static str {
    if cfg!(feature = "shots") {
        r"Trek\Update while closed (live check)"
    } else {
        trek_core::update::closed::task::NAME
    }
}

/// The bundled `trek-mcp` server: next to the app binary, else a dev build. `TREK_MCP_BIN`
/// where it's set is a capture build's pointer at the `trek-mcp` CI builds apart — honored only
/// in test and shots builds, since in a release it would let anything that can set Trek's
/// environment choose the binary every agent session runs as its MCP servers.
pub fn trek_mcp_binary() -> Option<PathBuf> {
    if cfg!(any(test, feature = "test-support", feature = "shots"))
        && let Some(bin) = std::env::var_os("TREK_MCP_BIN")
            .map(PathBuf::from)
            .filter(|p| p.is_file())
    {
        return Some(bin);
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let name = format!("trek-mcp{}", std::env::consts::EXE_SUFFIX);
    // `../Resources` is inside the macOS app bundle; Windows keeps it beside `trek.exe`.
    [dir.join(&name), dir.join("../Resources").join(&name)]
        .into_iter()
        .find(|p| p.exists())
}

/// Paper's MCP server as a session is handed it (`paper::SERVER`): when it's on in Settings ›
/// Connections, Paper's own server answers (`found`: something else on its port never counts),
/// and the user has no server of their own by that name (theirs is the one they get).
pub(crate) fn paper_server(
    tools: &trek_core::settings::Tools,
    found: trek_core::paper::Paper,
) -> Option<McpServer> {
    use trek_core::paper::{Paper, SERVER as PAPER_SERVER, URL as PAPER_URL};
    (tools.paper && found == Paper::Running && !paper_replaced(tools))
        .then(|| McpServer::http(PAPER_SERVER, PAPER_URL, vec![]))
}

/// Whether the user has a server of their own on by Paper's name: sessions get theirs, and
/// Paper's row says so rather than describe a server agents aren't handed.
pub(crate) fn paper_replaced(tools: &trek_core::settings::Tools) -> bool {
    tools
        .mcp_servers
        .iter()
        .any(|s| s.enabled && s.name.trim().eq_ignore_ascii_case(trek_core::paper::SERVER))
}

/// Trek's Android tools, where there's an Android SDK to drive (one the Android tool installed, or
/// Android Studio's): `trek-mcp android`, told which SDK. Without one they'd only be tool names and
/// words in every request.
fn android_server(
    bin: &str,
    tools: &trek_core::settings::Tools,
    sdk: Option<trek_core::android::Sdk>,
) -> Option<McpServer> {
    let sdk = sdk.filter(|s| tools.android && s.has_adb())?;
    Some(McpServer::stdio(
        trek_core::android::SERVER,
        bin.to_string(),
        vec!["android".into()],
        vec![(
            trek_core::android::ENV_SDK.to_string(),
            sdk.root.display().to_string(),
        )],
    ))
}

/// Which of Trek's own MCP servers a session is given, by the name `trek-mcp` takes. The
/// simulator's tools drive Xcode's `simctl`, so a Windows agent isn't offered them.
fn trek_mcp_families(computer_use: bool, simulator: bool, windows: bool) -> Vec<&'static str> {
    [
        (computer_use, "computer"),
        (simulator && !windows, "simulator"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, family)| family)
    .collect()
}

/// `Workspace::session_notes` from its parts: the settings, whether Trek has its tool server
/// (`trek_mcp_binary`: the video notes go only where the watcher is handed over), the project's
/// notes (`project_notes`), whether the session `recaps`, and where Trek's own skills are (the
/// artifact note names some: an agent not handed the folder, as Claude Code is with `--add-dir`,
/// learns where it is). Every agent hears these on every request (see docs/PROMPT_BUDGET.md), so
/// they stay short; what's long and rarely needed is in a skill.
pub(crate) fn agent_notes(
    settings: &Settings,
    tool_server: bool,
    orchestrates: bool,
    project: Option<String>,
    recaps: bool,
    skills: Option<&std::path::Path>,
) -> Option<String> {
    let recap =
        (recaps && settings.general.ask_recap).then(|| trek_core::changes::RECAP.to_string());
    let artifacts = settings
        .general
        .interactive_artifacts
        .then(|| match skills {
            Some(dir) => format!(
                "{} Trek's skills are in {}, a folder each with its SKILL.md.",
                trek_core::artifact::AGENT_INSTRUCTIONS,
                dir.display()
            ),
            None => trek_core::artifact::AGENT_INSTRUCTIONS.to_string(),
        });
    let video = (settings.tools.video && tool_server)
        .then(|| trek_core::media::AGENT_INSTRUCTIONS.to_string());
    // The same words for the lead and its team, and for a thread that never has one: being told
    // later would start its session anew.
    let team = (settings.tools.team_board && orchestrates)
        .then(|| trek_core::team::AGENT_NOTE.to_string());
    // Every session has its thread's transcript to search (`transcript_log`), and is told where
    // to look when asked to restyle Trek (`themes`).
    let transcript = format!(
        "{} {}",
        trek_core::session_log::AGENT_NOTE,
        trek_core::plugins::agent_note()
    );
    let notes: Vec<String> =
        std::iter::once(trek_core::visualization::AGENT_INSTRUCTIONS.to_string())
            .chain(artifacts)
            .chain(video)
            .chain(team)
            .chain(std::iter::once(transcript))
            .chain(project)
            .chain(recap)
            .collect();
    (!notes.is_empty()).then(|| notes.join("\n\n"))
}

/// Trek's video watcher (`trek-mcp video`): it keeps what it watches in Trek's cache, and a call
/// may take minutes (a download, a transcript), past what agents give a tool by default.
fn video_server(bin: &str) -> McpServer {
    let dir = trek_core::media::video_cache_dir();
    // Where Trek downloads ffmpeg and yt-dlp: the watcher looks there, and downloads there when it
    // finds none.
    let mut env = vec![
        (
            trek_core::media::ENV_VIDEO_DIR.to_string(),
            dir.display().to_string(),
        ),
        (
            trek_core::media_tools::ENV_TOOLS_DIR.to_string(),
            trek_core::media_tools::dir().display().to_string(),
        ),
    ];
    // Where dictation keeps a speech model of its own (Windows, Linux), the watcher
    // transcribes with it.
    if let Some(models) = crate::dictate::model_dir_in(&trek_core::paths::local_data_dir()) {
        env.push((
            trek_core::media::ENV_DICTATION_DIR.to_string(),
            models.display().to_string(),
        ));
    }
    McpServer {
        tool_timeout_secs: Some(VIDEO_TIMEOUT_SECS),
        ..McpServer::stdio(
            trek_core::media::VIDEO_SERVER,
            bin,
            vec!["video".into()],
            env,
        )
    }
}

/// How long a `watch_video` call may take.
const VIDEO_TIMEOUT_SECS: u64 = 1800;

/// How long a simulator tool call may take: `sim_test` runs a whole test suite (trek-mcp stops
/// one at 30 minutes).
const SIM_TEST_TIMEOUT_SECS: u64 = 1860;

/// What tool call `call` (its title and detail, as the transcript has them) does to a simulator:
/// one of Trek's simulator tools or a shell command that drives one (`simctl`, AXe) or runs tests.
/// A call to one of computer use's tools (Trek's `trek-computer` server, by any agent's naming).
fn is_computer_tool(title: &str) -> bool {
    title.contains(orchestrate::COMPUTER_SERVER)
}

fn sim_activity(
    call: &str,
    title: &str,
    detail: &str,
) -> Option<crate::panels::simulator::SimActivity> {
    use crate::panels::simulator::SimActivity;
    use trek_ipc::simtest::{SimCommand, is_sim_tool, sim_command};
    if is_sim_tool(title) {
        return Some(SimActivity::Drove);
    }
    if crate::activity::tool_kind(title) != crate::activity::ToolKind::Command {
        return None;
    }
    match sim_command(detail)? {
        SimCommand::Drive => Some(SimActivity::Drove),
        SimCommand::Test(label) => Some(SimActivity::TestStarted {
            call: call.to_string(),
            label,
        }),
    }
}

/// The environment Trek's own MCP server `family` starts with: the computer's works in the
/// background where asked, on a Mac (Windows' works in front).
fn trek_mcp_env(family: &str, background: bool, windows: bool) -> Vec<(String, String)> {
    if family == "computer" && background && !windows {
        vec![(
            trek_ipc::ENV_COMPUTER_MODE.to_string(),
            trek_ipc::COMPUTER_BACKGROUND.to_string(),
        )]
    } else {
        vec![]
    }
}

/// A command can continue its own open conversation, never a paused or finished one.
fn can_wake_for_command(t: &Thread) -> bool {
    t.agent == AgentId::Codex
        && t.run_state == RunState::Idle
        && t.paused.is_none()
        && t.archived_at.is_none()
        && t.settled_at.is_none()
        && t.parent_id.is_none()
        && t.side_of.is_none()
}

/// Whether merging a thread's work settles it: only one sitting idle in the inbox. Merged while
/// it was busy, pinned, kept or snoozed, it stays where the user put it. Shared by the merge
/// watch (`settle_merged`) and the Git tool's "Merge into <base>".
pub fn settles_on_merge(t: &Thread, now: i64) -> bool {
    t.settled_at.is_none()
        && t.run_state == RunState::Idle
        && t.pinned_at.is_none()
        && !t.never_settle
        && !t.snoozed_until.is_some_and(|u| u > now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use trek_agents::Question;

    /// A thread of tens of thousands of rows had them all written again as each turn ended,
    /// and Trek stood still meanwhile.
    #[test]
    fn a_turn_that_ends_writes_only_the_rows_it_ends() {
        let call = |id: &str, status| Item::Tool {
            id: id.into(),
            title: "Run".into(),
            detail: String::new(),
            output: String::new(),
            status,
        };
        let stored = || LiveThread {
            items: trek_core::transcript::Transcript::stored(vec![
                ("a".into(), Item::Assistant { text: "hi".into() }),
                ("b".into(), call("done", ToolStatus::Done)),
                ("c".into(), call("open", ToolStatus::Running)),
                ("d".into(), Item::Assistant { text: "bye".into() }),
            ]),
            ..Default::default()
        };
        let written = |live: &LiveThread| -> Vec<String> {
            let changes = live.items.changes();
            changes
                .changed
                .iter()
                .map(|(id, _)| id.to_string())
                .collect()
        };
        let mut live = stored();
        live.close_turn(true);
        assert_eq!(written(&live), ["c"]);
        assert!(matches!(
            &live.items[2],
            Item::Tool {
                status: ToolStatus::Done,
                ..
            }
        ));
        live.items.mark_saved();
        live.close_turn(true);
        assert!(written(&live).is_empty(), "nothing was left running");

        let mut live = stored();
        assert!(live.end_orphaned_calls());
        assert_eq!(written(&live), ["c"]);
        live.items.mark_saved();
        assert!(!live.end_orphaned_calls());
        assert!(written(&live).is_empty());
    }

    #[test]
    fn a_thread_that_started_takes_only_what_it_was_sent_with() {
        let on = |account: &str| Some((AgentId::ClaudeCode, None, Some(account.to_string())));
        let sent = DraftPicks {
            agent: on("work"),
            effort: Some(Effort::High),
            worktree: Some(true),
            ..Default::default()
        };
        let mut now = sent.clone();
        now.started(&sent);
        assert_eq!(now, DraftPicks::default());
        // Picked while it was on its way: that one is for the next thread, the rest isn't.
        let mut now = DraftPicks {
            agent: on("home"),
            worktree: Some(false),
            hand_holding: Some(HandHolding::default()),
            ..sent.clone()
        };
        now.started(&sent);
        assert_eq!(
            now,
            DraftPicks {
                agent: on("home"),
                worktree: Some(false),
                hand_holding: Some(HandHolding::default()),
                ..Default::default()
            }
        );
    }

    #[test]
    fn a_failed_clone_says_why_in_a_line() {
        assert_eq!(
            clone_failure(
                "Cloning into 'x'...\nremote: Repository not found.\nfatal: repository 'https://github.com/a/x.git/' not found\n"
            ),
            "check the name, and that you can see it (for a private one, sign in with gh auth login)"
        );
        assert_eq!(
            clone_failure(
                "fatal: unable to access 'https://github.com/a/b.git/': Could not resolve host: github.com\n"
            ),
            "unable to access 'https://github.com/a/b.git/': Could not resolve host: github.com"
        );
        assert_eq!(clone_failure(""), "it didn't say why");
    }

    #[test]
    fn trek_mcp_bin_is_honored_in_test_builds() {
        // Test builds are the capture builds' stand-in: TREK_MCP_BIN still names the server.
        // The env is process-wide, so hold a lock for the few lines it's set.
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK.lock().unwrap();
        let bin = std::env::temp_dir().join(format!("trek-mcp-bin-test-{}", std::process::id()));
        std::fs::write(&bin, b"").unwrap();
        let old = std::env::var_os("TREK_MCP_BIN");
        // SAFETY: tests run on threads of one process; the lock above keeps this the only
        // thread touching TREK_MCP_BIN while it's set.
        unsafe { std::env::set_var("TREK_MCP_BIN", &bin) };
        assert_eq!(trek_mcp_binary().as_deref(), Some(bin.as_path()));
        match old {
            Some(v) => unsafe { std::env::set_var("TREK_MCP_BIN", v) },
            None => unsafe { std::env::remove_var("TREK_MCP_BIN") },
        }
        let _ = std::fs::remove_file(&bin);
    }

    fn q(text: &str, secret: bool) -> Question {
        Question {
            question: text.into(),
            header: String::new(),
            options: vec![("Yes".into(), String::new())],
            multi: false,
            secret,
        }
    }

    #[test]
    fn a_save_mid_turn_waits_longer_as_the_row_it_rewrites_grows() {
        let s = Duration::from_secs;
        // Small rows: a second, as ever.
        assert_eq!(save_delay(0), s(1));
        assert_eq!(save_delay(64 * 1024 - 1), s(1));
        assert_eq!(save_delay(128 * 1024 - 1), s(1));
        assert_eq!(save_delay(128 * 1024), s(2));
        assert_eq!(save_delay(256 * 1024), s(4));
        // Never more than five: that's all a crash can cost of an answer.
        assert_eq!(save_delay(320 * 1024), s(5));
        assert_eq!(save_delay(5_000_000), s(5));
        assert_eq!(item_bytes(&Item::Assistant { text: "abc".into() }), 3);
        assert_eq!(
            item_bytes(&Item::TurnEnd {
                at: 0,
                took_secs: 1
            }),
            0
        );
        let tool = Item::Tool {
            id: "t".into(),
            title: "Read".into(),
            detail: "a.rs".into(),
            output: "xyz".into(),
            status: ToolStatus::Done,
        };
        assert_eq!(item_bytes(&tool), 11);
    }

    #[test]
    fn the_simulator_is_handed_to_no_agent_on_windows() {
        assert_eq!(
            trek_mcp_families(true, true, false),
            ["computer", "simulator"]
        );
        let background = vec![("TREK_COMPUTER_MODE".to_string(), "background".to_string())];
        assert_eq!(
            trek_mcp_env("computer", true, false),
            background,
            "a Mac's computer use works in the background"
        );
        assert_eq!(
            trek_mcp_env("computer", false, false),
            vec![],
            "unless asked to work in front"
        );
        assert_eq!(
            trek_mcp_env("computer", true, true),
            vec![],
            "Windows' works in front"
        );
        assert_eq!(trek_mcp_env("simulator", true, false), vec![]);
    }

    #[test]
    fn simulator_work_in_tool_calls() {
        use crate::panels::simulator::SimActivity;
        assert_eq!(
            sim_activity("c1", "mcp__trek-simulator__sim_tap", "{\"x\":1}"),
            Some(SimActivity::Drove)
        );
        assert_eq!(
            sim_activity("c2", "Run command", "xcrun simctl boot 'iPhone 17'"),
            Some(SimActivity::Drove)
        );
        assert_eq!(
            sim_activity(
                "c3",
                "Run command",
                "xcodebuild test -scheme Sample -destination 'platform=iOS Simulator,name=iPhone 17'"
            ),
            Some(SimActivity::TestStarted {
                call: "c3".into(),
                label: "Sample".into()
            })
        );
        // Words in a file being read aren't a command.
        assert_eq!(
            sim_activity("c4", "Read notes.md", "xcrun simctl boot"),
            None
        );
        assert_eq!(sim_activity("c5", "Run command", "cargo test"), None);
        assert_eq!(trek_mcp_families(false, true, false), ["simulator"]);
        assert_eq!(
            trek_mcp_families(true, true, true),
            ["computer"],
            "its switch may still be on in settings that came from a Mac"
        );
        assert!(trek_mcp_families(false, true, true).is_empty());
        assert!(trek_mcp_families(false, false, false).is_empty());
    }

    #[test]
    fn the_android_tools_go_where_there_is_an_sdk_to_drive() {
        let root =
            std::env::temp_dir().join(format!("trek-android-sdk-test-{}", std::process::id()));
        let sdk = trek_core::android::Sdk { root: root.clone() };
        let mut tools = trek_core::settings::Tools::default();
        assert!(tools.android, "on unless turned off");
        assert!(android_server("trek-mcp", &tools, None).is_none());
        assert!(
            android_server("trek-mcp", &tools, Some(sdk.clone())).is_none(),
            "no adb in it yet"
        );
        std::fs::create_dir_all(sdk.adb().parent().unwrap()).unwrap();
        std::fs::write(sdk.adb(), b"").unwrap();
        let server = android_server("trek-mcp", &tools, Some(sdk.clone())).expect("a server");
        assert_eq!(server.name, trek_core::android::SERVER);
        assert!(mcp::is_reserved_server(&server.name));
        tools.android = false;
        assert!(android_server("trek-mcp", &tools, Some(sdk)).is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_video_watcher_keeps_its_videos_in_treks_cache_and_has_time() {
        let s = video_server("/Applications/Trek.app/Contents/Resources/trek-mcp");
        assert_eq!(s.name, "trek-video");
        assert_eq!(s.tool_timeout_secs, Some(VIDEO_TIMEOUT_SECS));
        match &s.transport {
            trek_agents::McpTransport::Stdio { args, env, .. } => {
                assert_eq!(args, &["video".to_string()]);
                assert_eq!(env[0].0, "TREK_VIDEO_DIR");
                assert!(
                    std::path::Path::new(&env[0].1).ends_with("videos"),
                    "{env:?}"
                );
                // Where ffmpeg and yt-dlp are downloaded: the watcher reads and writes the folder
                // Trek's Settings and its own PATH use.
                assert!(
                    env.contains(&(
                        "TREK_TOOLS_DIR".to_string(),
                        trek_core::media_tools::dir().display().to_string()
                    )),
                    "{env:?}"
                );
                // Dictation's speech model, where it has one (Windows, Linux): transcripts
                // without whisper are made with it. Nothing on a Mac, whose Speech framework has its own.
                let models = env
                    .iter()
                    .find(|(k, _)| k == "TREK_DICTATION_DIR")
                    .map(|(_, v)| std::path::PathBuf::from(v));
                assert_eq!(
                    models,
                    crate::dictate::model_dir_in(&trek_core::paths::local_data_dir())
                );
                assert!(models.is_none_or(|m| m.ends_with("dictation")), "{env:?}");
            }
            other => panic!("{other:?}"),
        }
        assert!(
            trek_core::settings::Tools::default().video,
            "on unless turned off"
        );
    }

    #[test]
    fn windows_offers_the_iphone_not_the_simulator() {
        assert_eq!(PanelTool::offered_on(false), PanelTool::ALL);
        let windows = PanelTool::offered_on(true);
        assert!(!windows.contains(&PanelTool::Simulator));
        assert!(windows.contains(&PanelTool::Phone), "its apps and files");
        assert!(
            windows.contains(&PanelTool::Android),
            "the emulator in the Simulator's place"
        );
        assert_eq!(windows.len(), PanelTool::ALL.len() - 1);
        // The others keep their order.
        assert_eq!(
            windows,
            PanelTool::ALL
                .into_iter()
                .filter(|t| *t != PanelTool::Simulator)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn linux_offers_neither_the_iphone_nor_the_simulator() {
        let linux = PanelTool::offered_on_linux();
        assert!(!linux.contains(&PanelTool::Simulator));
        assert!(!linux.contains(&PanelTool::Phone));
        assert!(linux.contains(&PanelTool::Browser), "WebKitGTK");
        assert!(linux.contains(&PanelTool::Android));
        assert_eq!(linux.len(), PanelTool::ALL.len() - 2);
        let _linux = crate::words::pretend_os(crate::words::Os::Linux);
        assert_eq!(PanelTool::offered(), linux);
    }

    #[test]
    fn the_update_toast_names_what_the_restart_stops() {
        assert_eq!(
            restart_message(10, true, &[]),
            "Trek restarts to update in 10 seconds."
        );
        assert_eq!(
            restart_message(10, true, &["npm run dev\n# more"]),
            "Trek restarts to update in 10 seconds, stopping npm run dev."
        );
        assert_eq!(
            restart_message(10, true, &["npm run dev", "cargo watch"]),
            "Trek restarts to update in 10 seconds, stopping 2 background tasks."
        );
        // A plain restart (permissions after a replaced bundle) says just that.
        assert_eq!(
            restart_message(10, false, &["npm run dev"]),
            "Trek restarts in 10 seconds, stopping npm run dev."
        );
    }

    #[test]
    fn typed_text_answers_the_first_open_question() {
        let qs = [q("Name?", false), q("Color?", false), q("Size?", false)];
        // "Color?" was picked on the card; the typed text answers "Name?", "Size?" stays open.
        let picked = |i: usize| (i == 1).then(|| "Blue".to_string());
        let (answers, secret) = typed_answers(&qs, picked, "Trek");
        assert_eq!(
            answers,
            vec![
                ("Name?".to_string(), "Trek".to_string()),
                ("Color?".into(), "Blue".into())
            ]
        );
        assert!(!secret);
        // Everything picked: the typed text replaces the last answer.
        let (answers, _) = typed_answers(&qs, |_| Some("Yes".to_string()), "No, large");
        assert_eq!(
            answers.last(),
            Some(&("Size?".to_string(), "No, large".to_string()))
        );
        assert_eq!(answers.len(), 3);
    }

    #[test]
    fn a_typed_secret_is_flagged() {
        let qs = [q("User?", false), q("Token?", true)];
        let (answers, secret) =
            typed_answers(&qs, |i| (i == 0).then(|| "me".to_string()), "s3cr3t");
        assert_eq!(answers[1], ("Token?".to_string(), "s3cr3t".to_string()));
        assert!(secret);
        assert!(!typed_answers(&qs, |_| None, "me").1);
    }

    #[test]
    fn card_answers_read_as_the_users_message_without_secrets() {
        let one = [q("Which database?", false)];
        assert_eq!(
            answers_text(&one, &[("Which database?".into(), "SQLite".into())]),
            ("SQLite".to_string(), false)
        );
        let db = Question {
            header: "Database".into(),
            ..q("Which database?", false)
        };
        let qs = [db, q("What ships with it?", false), q("Token?", true)];
        let answers = [
            ("Which database?".to_string(), "Postgres".to_string()),
            ("What ships with it?".into(), "Migrations, Backups".into()),
            ("Token?".into(), "s3cr3t".into()),
        ];
        let (text, secret) = answers_text(&qs, &answers);
        assert_eq!(
            text,
            "Database: Postgres\nWhat ships with it?: Migrations, Backups"
        );
        assert!(secret);
        assert_eq!(answers_text(&qs, &answers[2..]), (String::new(), true));
    }

    #[test]
    fn prompts_offered_after_their_turn_go_when_new_work_starts() {
        let mut live = LiveThread::default();
        let card = |rid: &str, after_turn| PendingPermission {
            call: None,
            request_id: rid.into(),
            title: "Plan".into(),
            detail: Said::default(),
            prompt: None,
            after_turn,
        };
        live.permissions = vec![card("codex-plan-1", true), card("codex-7", false)];
        live.picks
            .insert(("codex-plan-1".into(), 0), vec!["x".into()]);
        live.drop_after_turn();
        assert_eq!(
            live.permissions
                .iter()
                .map(|p| p.request_id.as_str())
                .collect::<Vec<_>>(),
            vec!["codex-7"]
        );
        assert!(live.picks.is_empty());
    }

    fn thread(s: &Store, title: &str) -> Thread {
        let mut t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        t.title = title.into();
        s.save_thread(&t).unwrap();
        t
    }

    #[test]
    fn background_commands_leave_paused_and_closed_threads_alone() {
        let mut t = thread(&Store::in_memory().unwrap(), "Build");
        t.agent = AgentId::Codex;
        t.run_state = RunState::Idle;
        assert!(can_wake_for_command(&t));
        let mut pause =
            trek_core::limit::Pause::new("limit".into(), Some(100), Default::default(), 1, true);
        for (wrapped, offline) in [(false, false), (true, false), (false, true)] {
            pause.wrapped = wrapped;
            pause.offline = offline;
            t.paused = Some(pause.clone());
            assert!(!can_wake_for_command(&t));
        }
        t.paused = None;
        t.archived_at = Some(2);
        assert!(!can_wake_for_command(&t));
        t.archived_at = None;
        t.settled_at = Some(2);
        assert!(!can_wake_for_command(&t));
    }

    #[test]
    fn sidebar_search_lists_title_and_message_matches() {
        let s = Store::in_memory().unwrap();
        let lights = thread(&s, "Stadium lighting");
        let kits = thread(&s, "Kit colours");
        let other = thread(&s, "Unrelated");
        let mut tr = Transcript::default();
        tr.push(Item::Assistant {
            text: "the stadium shader tints the kits".into(),
        });
        s.save_transcript(&kits.id, &mut tr).unwrap();

        let q = "stad light";
        let results = SearchResults::from_hits(q.into(), s.search(q, 50).unwrap());
        // Word prefixes find the title the substring test misses; no message line under it.
        assert!(results.matches(q, &lights) && results.content_hit(q, &lights).is_none());
        assert!(!results.matches(q, &kits) && !results.matches(q, &other));

        let q = "shader";
        let results = SearchResults::from_hits(q.into(), s.search(q, 50).unwrap());
        assert!(results.matches(q, &kits));
        assert_eq!(
            results.content_hit(q, &kits).and_then(|h| h.position),
            Some(0)
        );
        assert!(!results.matches(q, &lights));
        // Typed straight into the title: matched before the full-text search answers.
        assert!(SearchResults::default().matches("colo", &kits));
    }

    #[test]
    fn results_stand_in_only_for_related_text() {
        let results = SearchResults {
            query: "dark".into(),
            ..Default::default()
        };
        assert!(results.relevant_to("dark t") && results.relevant_to("dar"));
        assert!(!results.relevant_to("light") && !SearchResults::default().relevant_to("dark"));
    }

    #[test]
    fn scopes_resolve_against_the_main_route() {
        let on_a = Route::Thread("a".into());
        let draft = Route::Draft { project: None };
        let settings = Route::Settings(super::SettingsPage::General);
        let window_b = Scope::Thread("b".into());
        // The main window follows its route.
        assert_eq!(scope_thread(&Scope::Main, &on_a), Some("a"));
        assert_eq!(scope_thread(&Scope::Main, &draft), None);
        assert_eq!(scope_thread(&Scope::Main, &settings), None);
        assert!(scope_is_draft(&Scope::Main, &draft));
        // Study's composer starts a session: a draft too, as far as the composer is concerned.
        assert!(scope_is_draft(&Scope::Main, &Route::Study));
        assert!(!scope_is_draft(&Scope::Main, &on_a));
        assert!(!scope_is_draft(&Scope::Main, &settings));
        // A thread window stays on its thread whatever the main window shows.
        assert_eq!(scope_thread(&window_b, &on_a), Some("b"));
        assert_eq!(scope_thread(&window_b, &draft), Some("b"));
        assert!(!scope_is_draft(&window_b, &draft));
    }

    #[test]
    fn queued_follow_ups_go_where_the_thread_is_shown() {
        // The main window on "a" (the harness's route or the editor's AI side bar).
        let main = Some(Scope::Main);
        assert_eq!(shown_in("a", main.clone(), false, true), Some(Scope::Main));
        assert_eq!(
            shown_in("a", Some(Scope::Ide), false, true),
            Some(Scope::Ide)
        );
        // Its own window wins over the main window showing it too.
        assert_eq!(
            shown_in("a", main.clone(), true, true),
            Some(Scope::Thread("a".into()))
        );
        assert_eq!(
            shown_in("b", None, true, true),
            Some(Scope::Thread("b".into()))
        );
        assert_eq!(shown_in("b", None, false, true), None);
        // A closed main window shows nothing, whatever its route says.
        assert_eq!(shown_in("a", main.clone(), false, false), None);
        assert_eq!(
            shown_in("a", main, true, false),
            Some(Scope::Thread("a".into()))
        );
    }

    #[test]
    fn closing_a_thread_window_forgets_only_that_window() {
        let mut windows = HashMap::from([("a".to_string(), 1), ("b".to_string(), 2)]);
        assert!(forget_window(&mut windows, "a", 1));
        assert!(!windows.contains_key("a"));
        // A window released after the thread got a newer one leaves the newer one registered.
        windows.insert("b".into(), 3);
        assert!(!forget_window(&mut windows, "b", 2));
        assert_eq!(windows.get("b"), Some(&3));
        assert!(!forget_window(&mut windows, "c", 9));
    }

    #[test]
    fn cost_command_answers_per_billing() {
        let plus = Billing::Plan(Some("ChatGPT Plus".into()));
        let none = crate::cost::ThreadSpend::default();
        assert_eq!(
            cost_reply(Some(&plus), &none),
            "Nothing used yet. This thread is included in your ChatGPT Plus plan."
        );
        assert_eq!(
            cost_reply(Some(&Billing::Local), &none),
            "This session runs on a local model, so nothing is billed."
        );
        let mut spend = crate::cost::ThreadSpend::default();
        let tokens = trek_core::TokenUsage {
            input: 1_000,
            output: 100,
            ..Default::default()
        };
        spend.own.add(
            &AgentId::ClaudeCode,
            Some("claude-opus-5-5"),
            &tokens,
            Some(trek_core::UsageCost::reported(3.5)),
            0,
        );
        assert!(
            cost_reply(Some(&Billing::Plan(Some("Claude Max".into()))), &spend)
                .starts_with("≈ $3.50 at API prices\nIncluded in your Claude Max plan.")
        );
        assert!(
            cost_reply(Some(&Billing::Metered), &spend)
                .starts_with("$3.50 so far\nBilled per token by your API provider.")
        );
    }

    #[test]
    fn messages_without_a_checkpoint_say_why() {
        let user = |t: &str| Item::User {
            text: t.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        };
        let mut live = LiveThread::default();
        live.items = Transcript::unsaved(vec![
            user("a"),
            Item::Assistant { text: "1".into() },
            user("steer"),
            Item::TurnEnd {
                at: 1,
                took_secs: 1,
            },
            user("b"),
            user("c"),
        ]);
        let id = |ix: usize| live.items.id_at(ix).unwrap().to_string();
        live.checkpointed.insert(id(0));
        live.checkpoint_failed
            .insert(id(5), "git add took longer than 10s".into());
        assert_eq!(NoCheckpoint::of(&live, 0, true), None);
        assert_eq!(
            NoCheckpoint::of(&live, 2, true),
            Some(NoCheckpoint::Steered)
        );
        assert_eq!(
            NoCheckpoint::of(&live, 4, true),
            Some(NoCheckpoint::Missing)
        );
        assert_eq!(
            NoCheckpoint::of(&live, 4, false),
            Some(NoCheckpoint::NotGit)
        );
        assert!(
            matches!(NoCheckpoint::of(&live, 5, true), Some(NoCheckpoint::Failed(why)) if why.contains("longer"))
        );
        assert!(
            NoCheckpoint::Failed("boom".into())
                .explain()
                .contains("(boom)")
        );
        // In a worktree that's gone: checkpoints wait for it; the rest keep their reason.
        assert_eq!(
            NoCheckpoint::now(&live, 0, false, true),
            Some(NoCheckpoint::WorktreeMissing)
        );
        assert_eq!(
            NoCheckpoint::now(&live, 2, false, true),
            Some(NoCheckpoint::Steered)
        );
        assert_eq!(NoCheckpoint::now(&live, 0, true, false), None);
        assert_eq!(
            NoCheckpoint::now(&live, 4, false, false),
            Some(NoCheckpoint::NotGit)
        );
    }

    #[test]
    fn only_the_newest_checkpoints_are_kept() {
        let dir =
            std::env::temp_dir().join(format!("trek-prune-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            assert!(
                std::process::Command::new("git")
                    .args(args)
                    .current_dir(&dir)
                    .output()
                    .unwrap()
                    .status
                    .success()
            )
        };
        git(&["init", "-q"]);
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        let s = Store::in_memory().unwrap();
        let t = thread(&s, "checkpoints");
        let repo = trek_core::checkpoint::Repo::find(&dir).unwrap();
        for item in ["m1", "m2", "m3"] {
            let sha = repo.snapshot(&t.id, item).unwrap();
            s.add_checkpoint(&t.id, item, &repo.top, &sha).unwrap();
        }
        prune_checkpoints(&s, &t.id, 2).unwrap();
        assert_eq!(
            s.checkpoints(&t.id)
                .unwrap()
                .into_iter()
                .map(|c| c.item_id)
                .collect::<Vec<_>>(),
            ["m2", "m3"]
        );
        assert_eq!(repo.items(&t.id).unwrap(), ["m2", "m3"]);
        prune_checkpoints(&s, &t.id, 2).unwrap();
        assert_eq!(
            repo.items(&t.id).unwrap().len(),
            2,
            "nothing past the limit: nothing goes"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn one_process_at_a_time_holds_a_data_folder() {
        let dir =
            std::env::temp_dir().join(format!("trek-lock-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = lock_folder(&dir).unwrap().expect("free");
        // Another holder (flock locks are per open file, so this stands in for a second Trek).
        assert!(lock_folder(&dir).unwrap().is_none());
        drop(first);
        // A child another test forks shares the lock's descriptor until it execs: wait that out.
        let again = (0..100).any(|_| {
            lock_folder(&dir).unwrap().is_some() || {
                std::thread::sleep(std::time::Duration::from_millis(10));
                false
            }
        });
        assert!(again, "free again once the first is gone");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn viewing_follows_the_frontmost_window() {
        let (main, thread_win, other) = (Some(1), Some(2), Some(3));
        // Trek in the background: on screen anywhere counts.
        assert!(viewing(true, None, main, None));
        assert!(viewing(false, thread_win, main, None));
        assert!(!viewing(false, None, main, None));
        // Trek in front: only the frontmost window counts.
        assert!(viewing(true, None, main, main));
        assert!(!viewing(true, None, main, thread_win));
        assert!(viewing(false, thread_win, main, thread_win));
        assert!(!viewing(false, thread_win, main, main));
        assert!(!viewing(false, thread_win, main, other));
    }
}
