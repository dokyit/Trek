//! Muse's calls, read and checked: one [`Call`] for each thing the Worker's tools can ask
//! (docs/muse.md, "The tools"). What's here only says what was asked. What may be done of it is
//! `trek_remote::muse_policy`'s to say, and the app does it.
//!
//! Everything is read strictly: an argument a tool doesn't have, or a value it doesn't list, is
//! refused and not guessed at. Nothing of a refused call is kept, and a connection's values are in
//! no error and no log ([`Given`]): one may be a password sent where a reference belongs.

use super::muse_control::{MAX_NAME, digest, words};
use crate::{Effort, HandHolding};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use trek_i18n::{Said, said};

/// The most characters of a note Muse writes.
pub const MAX_NOTE: usize = 20_000;
/// The most characters of one of a connection's values.
const MAX_VALUE: usize = 2_000;
/// The most answers to an agent's questions, and values of a connection, in one call.
const MAX_LIST: usize = 12;

/// One of Muse's calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    ListProjects,
    ListThreads {
        /// A project's name, or its id.
        project: Option<String>,
        /// Words of a title.
        find: Option<String>,
    },
    ReadThread {
        thread: String,
        show: Show,
        /// Where the page before ended.
        before: Option<String>,
        /// The step, file, sub-agent or task to read whole.
        item: Option<String>,
    },
    NeedsYou,
    WhatsNew {
        since: Option<String>,
    },
    Search {
        text: String,
    },
    LookAt {
        what: Topic,
        find: Option<String>,
        id: Option<String>,
    },
    /// Something to be done, under the caller's own name for the request.
    Do {
        want: Want,
        request: String,
    },
}

/// What of a thread is read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    #[default]
    Answer,
    Transcript,
    Changes,
    Diff,
    SubAgents,
    Background,
}

/// What of Trek is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    Usage,
    Recap,
    Notes,
    Bots,
    Staff,
    Settings,
    Models,
    Connections,
    Catalog,
    Computers,
    Requests,
}

/// What Muse asks to have done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Want {
    Start {
        project: String,
        prompt: String,
        on: Runs,
    },
    Send {
        thread: String,
        message: String,
    },
    /// A message to one of the person's bots.
    Tell {
        bot: String,
        message: String,
    },
    Stop {
        thread: String,
    },
    Change {
        thread: String,
        change: Change,
    },
    Setting(Setting),
    Note {
        /// The note to write over, and the version Muse read. None: a new one.
        of: Option<(String, i64)>,
        text: String,
    },
    TurnOff(Off),
    Answer {
        thread: String,
        answer: Reply,
    },
    /// A thread's access, or what new threads get.
    Access {
        thread: Option<String>,
        level: HandHolding,
    },
    Thread {
        thread: String,
        act: ThreadAct,
    },
    Git {
        place: Place,
        act: GitAct,
    },
    Connection {
        /// Its id in the catalogue, or its name in Trek.
        name: String,
        act: ConnectAct,
    },
    Bot(BotAct),
    Staff(StaffAct),
    Trek(TrekAct),
}

/// What a thread Muse starts runs on, as far as it said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Runs {
    pub access: Option<HandHolding>,
    /// An agent's name or key.
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub plan: bool,
    pub worktree: bool,
}

/// A change to a thread that's easily undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Change {
    Rename(String),
    Pin,
    Unpin,
    Settle,
    Unsettle,
    Archive,
    Snooze(Snooze),
    Wake,
    ResumeAtReset,
    CancelResume,
    TryAgain,
    Resume,
    Compact,
    /// The message at this place in its queue, from 1.
    Unqueue(u32),
    Agent(String),
    Model(String),
    Effort(Effort),
    Plan(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Snooze {
    Hour,
    ThreeHours,
    Tomorrow,
    NextWeek,
    /// Until its agent's limit resets.
    Reset,
    /// Unix milliseconds.
    Until(i64),
}

/// A setting Muse changes by itself where it's let run Trek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Setting {
    Theme(String),
    Notifications(String),
    /// Empty: whatever the agent starts on.
    DefaultModel(String),
    DefaultEffort(Effort),
}

/// What Muse turns off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Off {
    Bot(String),
    /// The bots that work together, all of them.
    Staff,
    Connection(String),
}

/// An answer for a thread's agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Reply {
    /// One for each question, in order.
    Questions(Vec<String>),
    Plan {
        approve: bool,
        feedback: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ThreadAct {
    Delete,
    UndoTurn,
    RetryTurn,
    Fork,
    StopBackground(String),
    StopSubAgent(String),
    SendFailedChecks,
    ContinueOnOtherAccount,
}

/// Whose folder: a thread's or a project's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Place {
    Thread(String),
    Project(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum GitAct {
    Commit(String),
    Push,
    Switch(String),
    MergeWorktree,
    RemoveWorktree,
    MergePullRequest,
    FixConflicts,
    RerunChecks,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ConnectAct {
    /// With what it needs, by the name of each: a key only as a reference.
    Add(Vec<(String, Given)>),
    SetValues(Vec<(String, Given)>),
    SignIn,
    TurnOn,
    SignOut,
    Remove,
}

/// What Muse gave for one of a connection's values. It may be a password it shouldn't have sent,
/// so it's never printed.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Given(pub String);

impl std::fmt::Debug for Given {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Given([hidden])")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum BotAct {
    Hire(Hire),
    Resume(String),
    Remove(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Hire {
    pub role: String,
    pub name: Option<String>,
    pub instructions: Option<String>,
    pub agent: Option<String>,
    pub schedule: Option<String>,
    pub routine: Option<String>,
}

/// What the person's staff (their bots that work together) is to do, or who's on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum StaffAct {
    Ask(String),
    /// Who is on it, all of them by name, the lead too: whoever isn't leaves.
    Set {
        lead: String,
        members: Vec<OnStaff>,
    },
    Resume,
    /// More money today, for one of them or for all.
    AllowMore(Option<String>),
    Stop(String),
    GoOn(String),
    /// Whether a part leaves the computer.
    Part {
        request: String,
        part: String,
        allow: bool,
    },
    Skip {
        request: String,
        part: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnStaff {
    pub bot: String,
    /// The one it has, if left out.
    pub role: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TrekAct {
    Clone {
        url: String,
        name: Option<String>,
    },
    DeleteNote(String),
    AddRule(Rule),
    RemoveRule(Rule),
    /// A reset credit of this agent's, spent.
    UseReset(String),
    Setting {
        name: String,
        to: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rule {
    /// `command`, `edit`, `fetch` or `tool`.
    pub kind: String,
    pub pattern: String,
    /// `allow`, `ask` or `deny`.
    pub verdict: String,
}

/// The settings `manage_trek` changes, each with a yes in Trek.
pub const SETTINGS: [&str; 9] = [
    "default_agent",
    "follow_up",
    "push",
    "push_when",
    "push_server",
    "new_push_topic",
    "auto_settle_days",
    "resume_interrupted",
    "continue_on_other_account",
];

// ---------- reading ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WhichArgs {
    project: Option<String>,
    find: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    thread_id: String,
    show: Option<Show>,
    before: Option<String>,
    item: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SinceArgs {
    since: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookArgs {
    what: Topic,
    find: Option<String>,
    id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartArgs {
    project: String,
    prompt: String,
    access: Option<String>,
    agent: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    plan_mode: Option<bool>,
    worktree: Option<bool>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendArgs {
    thread_id: Option<String>,
    bot: Option<String>,
    message: String,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopArgs {
    thread_id: String,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeArgs {
    thread_id: String,
    change: String,
    to: Option<String>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingArgs {
    setting: String,
    to: String,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteArgs {
    note_id: Option<String>,
    version: Option<String>,
    text: String,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OffArgs {
    bot: Option<String>,
    staff: Option<bool>,
    connection: Option<String>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerArgs {
    thread_id: String,
    answers: Option<Vec<String>>,
    plan: Option<String>,
    feedback: Option<String>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccessArgs {
    thread_id: Option<String>,
    access: String,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActArgs {
    thread_id: String,
    action: String,
    item: Option<String>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GitArgs {
    thread_id: Option<String>,
    project: Option<String>,
    action: String,
    message: Option<String>,
    branch: Option<String>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectArgs {
    action: String,
    connection: String,
    values: Option<Vec<ValueArgs>>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ValueArgs {
    name: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BotArgs {
    action: String,
    bot: Option<String>,
    role: Option<String>,
    name: Option<String>,
    instructions: Option<String>,
    agent: Option<String>,
    schedule: Option<String>,
    routine: Option<String>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StaffArgs {
    action: String,
    text: Option<String>,
    lead: Option<String>,
    members: Option<Vec<MemberArgs>>,
    bot: Option<String>,
    staff_request: Option<String>,
    part: Option<String>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberArgs {
    bot: String,
    role: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrekArgs {
    action: String,
    url: Option<String>,
    name: Option<String>,
    note_id: Option<String>,
    kind: Option<String>,
    pattern: Option<String>,
    verdict: Option<String>,
    agent: Option<String>,
    setting: Option<String>,
    to: Option<String>,
    request_id: String,
}

fn read<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T, String> {
    let args = match args {
        Value::Null => serde_json::json!({}),
        a => a.clone(),
    };
    serde_json::from_value(args).map_err(|e| super::clip(&format!("Bad arguments: {e}.")))
}

impl Call {
    /// Read `tool`'s call. What's wrong with it, for Muse.
    pub fn parse(tool: &str, args: &Value) -> Result<Call, String> {
        Ok(match tool {
            "list_projects" => {
                read::<Nothing>(args)?;
                Call::ListProjects
            }
            "list_threads" => {
                let a: WhichArgs = read(args)?;
                Call::ListThreads {
                    project: named(a.project, "project")?,
                    find: named(a.find, "find")?,
                }
            }
            "read_thread" => {
                let a: ReadArgs = read(args)?;
                let show = a.show.unwrap_or_default();
                let item = line(a.item, "item")?;
                if show == Show::Diff && item.is_none() {
                    return Err(
                        "A diff is one file's: give its path as item. “changes” lists the files."
                            .into(),
                    );
                }
                Call::ReadThread {
                    thread: id(a.thread_id)?,
                    show,
                    before: line(a.before, "before")?,
                    item,
                }
            }
            "needs_you" => {
                read::<Nothing>(args)?;
                Call::NeedsYou
            }
            "whats_new" => Call::WhatsNew {
                since: line(read::<SinceArgs>(args)?.since, "since")?,
            },
            "search" => Call::Search {
                text: needed(named(Some(read::<SearchArgs>(args)?.text), "text")?, "text")?,
            },
            "look_at" => {
                let a: LookArgs = read(args)?;
                Call::LookAt {
                    what: a.what,
                    find: named(a.find, "find")?,
                    id: line(a.id, "id")?,
                }
            }
            _ => {
                let (want, request) = Want::parse(tool, args)?;
                Call::Do {
                    want,
                    request: request_id(request)?,
                }
            }
        })
    }

    /// What the Activity calls it.
    pub fn label(&self) -> Said {
        match self {
            Call::ListProjects => said!("bot-muse-list-projects"),
            Call::ListThreads { .. } => said!("bot-muse-list-threads"),
            Call::ReadThread { show, .. } => match show {
                Show::Answer => said!("bot-muse-read-thread"),
                Show::Transcript => said!("bot-muse-read-transcript"),
                Show::Changes => said!("bot-muse-look-files"),
                Show::Diff => said!("bot-muse-read-diff"),
                Show::SubAgents => said!("bot-muse-look-sub-agents"),
                Show::Background => said!("bot-muse-look-background"),
            },
            Call::NeedsYou => said!("bot-muse-list-needs-you"),
            Call::WhatsNew { .. } => said!("bot-muse-see-new"),
            Call::Search { .. } => said!("bot-muse-search"),
            Call::LookAt { what, .. } => match what {
                Topic::Usage => said!("bot-muse-look-usage"),
                Topic::Recap => said!("bot-muse-look-basecamp"),
                Topic::Notes => said!("bot-muse-read-notes"),
                Topic::Bots => said!("bot-muse-look-bots"),
                Topic::Staff => said!("bot-muse-look-staff"),
                Topic::Settings => said!("bot-muse-look-settings"),
                Topic::Models => said!("bot-muse-list-models"),
                Topic::Connections => said!("bot-muse-look-connections"),
                Topic::Catalog => said!("bot-muse-search-catalog"),
                Topic::Computers => said!("bot-muse-list-computers"),
                Topic::Requests => said!("bot-muse-list-requests"),
            },
            Call::Do { want, .. } => want.label(),
        }
    }

    /// Its request id, when it does something.
    pub fn request(&self) -> Option<&str> {
        match self {
            Call::Do { request, .. } => Some(request),
            _ => None,
        }
    }

    /// What it asks, without its request id, as a hash: a retry asks the same.
    pub fn what(&self) -> String {
        match self {
            Call::Do { want, .. } => digest(&serde_json::to_string(want).unwrap_or_default()),
            _ => String::new(),
        }
    }
}

impl Want {
    fn parse(tool: &str, args: &Value) -> Result<(Want, String), String> {
        Ok(match tool {
            "start_thread" => {
                let a: StartArgs = read(args)?;
                let want = Want::Start {
                    project: needed(named(Some(a.project), "project")?, "project")?,
                    prompt: words(&a.prompt, "prompt")?,
                    on: Runs {
                        access: some(a.access).map(|a| access(&a)).transpose()?,
                        agent: named(a.agent, "agent")?,
                        model: named(a.model, "model")?,
                        effort: some(a.effort).map(|e| effort(&e)).transpose()?,
                        plan: a.plan_mode.unwrap_or_default(),
                        worktree: a.worktree.unwrap_or_default(),
                    },
                };
                (want, a.request_id)
            }
            "send_message" => {
                let a: SendArgs = read(args)?;
                let message = words(&a.message, "message")?;
                let want = match (some(a.thread_id), named(a.bot, "bot")?) {
                    (Some(thread), None) => Want::Send {
                        thread: id(thread)?,
                        message,
                    },
                    (None, Some(bot)) => Want::Tell { bot, message },
                    _ => return Err("Give a thread_id or a bot, one of them.".into()),
                };
                (want, a.request_id)
            }
            "stop_thread" => {
                let a: StopArgs = read(args)?;
                let thread = id(a.thread_id)?;
                (Want::Stop { thread }, a.request_id)
            }
            "change_thread" => {
                let a: ChangeArgs = read(args)?;
                let want = Want::Change {
                    thread: id(a.thread_id)?,
                    change: change(&a.change, some(a.to))?,
                };
                (want, a.request_id)
            }
            "change_settings" => {
                let a: SettingArgs = read(args)?;
                (Want::Setting(setting(&a.setting, &a.to)?), a.request_id)
            }
            "write_note" => {
                let a: NoteArgs = read(args)?;
                let of = match (line(a.note_id, "note_id")?, some(a.version)) {
                    (None, None) => None,
                    (Some(note), Some(v)) => {
                        Some((note, v.trim().parse().map_err(|_| BAD_VERSION.to_string())?))
                    }
                    _ => return Err(BAD_VERSION.into()),
                };
                let text = note(&a.text)?;
                (Want::Note { of, text }, a.request_id)
            }
            "turn_off" => {
                let a: OffArgs = read(args)?;
                let (bot, connection) = (named(a.bot, "bot")?, named(a.connection, "connection")?);
                let off = match (bot, connection, a.staff.unwrap_or_default()) {
                    (Some(bot), None, false) => Off::Bot(bot),
                    (None, Some(name), false) => Off::Connection(name),
                    (None, None, true) => Off::Staff,
                    _ => return Err("Give a bot, a connection or staff, one of them.".into()),
                };
                (Want::TurnOff(off), a.request_id)
            }
            "answer_agent" => {
                let a: AnswerArgs = read(args)?;
                let feedback = (some(a.feedback).map(|f| words(&f, "feedback"))).transpose()?;
                let answer = match (a.answers.filter(|a| !a.is_empty()), some(a.plan)) {
                    (Some(all), None) if feedback.is_none() && all.len() <= MAX_LIST => {
                        Reply::Questions(
                            (all.iter().map(|t| words(t, "answer"))).collect::<Result<_, _>>()?,
                        )
                    }
                    (None, Some(plan)) => Reply::Plan {
                        approve: match plan.as_str() {
                            "approve" if feedback.is_none() => true,
                            "change" if feedback.is_some() => false,
                            _ => return Err("plan is “approve”, or “change” with feedback that says what to change.".into()),
                        },
                        feedback,
                    },
                    _ => return Err(format!("Give answers (up to {MAX_LIST}, one for each question, in order) or plan, one of them.")),
                };
                let thread = id(a.thread_id)?;
                (Want::Answer { thread, answer }, a.request_id)
            }
            "change_access" => {
                let a: AccessArgs = read(args)?;
                let want = Want::Access {
                    thread: some(a.thread_id).map(id).transpose()?,
                    level: access(&a.access)?,
                };
                (want, a.request_id)
            }
            "act_on_thread" => {
                let a: ActArgs = read(args)?;
                let item = line(a.item, "item")?;
                let of = |what: &str| item.clone().ok_or(format!("Give item: the {what}'s id."));
                let act = match a.action.as_str() {
                    "delete" => ThreadAct::Delete,
                    "undo_last_turn" => ThreadAct::UndoTurn,
                    "retry_last_turn" => ThreadAct::RetryTurn,
                    "fork" => ThreadAct::Fork,
                    "stop_background" => ThreadAct::StopBackground(of("background task")?),
                    "stop_sub_agent" => ThreadAct::StopSubAgent(of("sub-agent")?),
                    "send_failed_checks" => ThreadAct::SendFailedChecks,
                    "continue_on_other_account" => ThreadAct::ContinueOnOtherAccount,
                    _ => return Err("action is delete, undo_last_turn, retry_last_turn, fork, stop_background, stop_sub_agent, send_failed_checks or continue_on_other_account.".into()),
                };
                let thread = id(a.thread_id)?;
                (Want::Thread { thread, act }, a.request_id)
            }
            "git_action" => {
                let a: GitArgs = read(args)?;
                let place = match (some(a.thread_id), named(a.project, "project")?) {
                    (Some(thread), None) => Place::Thread(id(thread)?),
                    (None, Some(project)) => Place::Project(project),
                    _ => return Err("Give a thread_id or a project, one of them.".into()),
                };
                let act = match a.action.as_str() {
                    "commit" => {
                        GitAct::Commit(words(&a.message.unwrap_or_default(), "commit message")?)
                    }
                    "push" => GitAct::Push,
                    "switch_branch" => {
                        GitAct::Switch(needed(line(a.branch, "branch")?, "branch")?)
                    }
                    "merge_worktree" => GitAct::MergeWorktree,
                    "remove_worktree" => GitAct::RemoveWorktree,
                    "merge_pull_request" => GitAct::MergePullRequest,
                    "fix_conflicts" => GitAct::FixConflicts,
                    "rerun_checks" => GitAct::RerunChecks,
                    _ => return Err("action is commit, push, switch_branch, merge_worktree, remove_worktree, merge_pull_request, fix_conflicts or rerun_checks.".into()),
                };
                let its_own = !matches!(act, GitAct::Commit(_) | GitAct::Push | GitAct::Switch(_));
                if its_own && matches!(place, Place::Project(_)) {
                    return Err("That's done in a thread: give its thread_id.".into());
                }
                (Want::Git { place, act }, a.request_id)
            }
            "connect" => {
                // The usual error says what was wrong with the value, and has the value in it.
                let a: ConnectArgs = read(args).map_err(|_| BAD_CONNECT.to_string())?;
                let values = given(a.values.unwrap_or_default())?;
                let takes = matches!(&*a.action, "add" | "set_values");
                if !takes && !values.is_empty() {
                    return Err("values go with add and set_values only.".into());
                }
                let act = match a.action.as_str() {
                    "add" => ConnectAct::Add(values),
                    "set_values" => ConnectAct::SetValues(values),
                    "sign_in" => ConnectAct::SignIn,
                    "turn_on" => ConnectAct::TurnOn,
                    "sign_out" => ConnectAct::SignOut,
                    "remove" => ConnectAct::Remove,
                    _ => return Err(BAD_CONNECT.into()),
                };
                let name = named(Some(a.connection), "connection")?;
                let name = needed(name, "connection")?;
                (Want::Connection { name, act }, a.request_id)
            }
            "manage_bot" => {
                let a: BotArgs = read(args)?;
                let bot = named(a.bot, "bot")?;
                let act = match a.action.as_str() {
                    "hire" => BotAct::Hire(Hire {
                        role: needed(named(a.role, "role")?, "role")?,
                        name: named(a.name, "name")?,
                        instructions: (some(a.instructions).map(|t| words(&t, "instructions")))
                            .transpose()?,
                        agent: named(a.agent, "agent")?,
                        schedule: named(a.schedule, "schedule")?,
                        routine: some(a.routine).map(|t| words(&t, "routine")).transpose()?,
                    }),
                    "resume" => BotAct::Resume(needed(bot, "bot")?),
                    "remove" => BotAct::Remove(needed(bot, "bot")?),
                    _ => return Err("action is hire, resume or remove.".into()),
                };
                (Want::Bot(act), a.request_id)
            }
            "manage_staff" => {
                let a: StaffArgs = read(args)?;
                let request = a.request_id.clone();
                (Want::Staff(staff(a)?), request)
            }
            "manage_trek" => {
                let a: TrekArgs = read(args)?;
                let rule = || -> Result<Rule, String> {
                    let one = |v: &Option<String>, of: &[&str], what: &str| {
                        (v.as_deref().filter(|v| of.contains(v)).map(str::to_string))
                            .ok_or(format!("{what} is {}.", of.join(", ")))
                    };
                    Ok(Rule {
                        kind: one(&a.kind, &["command", "edit", "fetch", "tool"], "kind")?,
                        pattern: needed(line(a.pattern.clone(), "pattern")?, "pattern")?,
                        verdict: one(&a.verdict, &["allow", "ask", "deny"], "verdict")?,
                    })
                };
                let act = match a.action.as_str() {
                    "clone_project" => TrekAct::Clone {
                        url: needed(line(a.url, "url")?, "url")?,
                        name: named(a.name, "name")?,
                    },
                    "delete_note" => {
                        TrekAct::DeleteNote(needed(line(a.note_id, "note_id")?, "note_id")?)
                    }
                    "add_rule" => TrekAct::AddRule(rule()?),
                    "remove_rule" => TrekAct::RemoveRule(rule()?),
                    "use_reset" => TrekAct::UseReset(needed(named(a.agent, "agent")?, "agent")?),
                    "change_setting" => {
                        let name = a.setting.unwrap_or_default();
                        if !SETTINGS.contains(&&*name) {
                            return Err(format!("setting is {}.", SETTINGS.join(", ")));
                        }
                        let to = line(a.to, "to")?.unwrap_or_default();
                        TrekAct::Setting { name, to }
                    }
                    _ => return Err("action is clone_project, delete_note, add_rule, remove_rule, use_reset or change_setting.".into()),
                };
                (Want::Trek(act), a.request_id)
            }
            _ => return Err("Trek has no such tool.".into()),
        })
    }

    pub fn label(&self) -> Said {
        match self {
            Want::Start { .. } => said!("bot-muse-start-thread"),
            Want::Send { .. } => said!("bot-muse-send-message"),
            Want::Tell { .. } => said!("bot-muse-message-bot"),
            Want::Stop { .. } => said!("bot-muse-stop-thread"),
            Want::Change { .. } => said!("bot-muse-change-thread"),
            Want::Setting(_) => said!("bot-muse-change-setting"),
            Want::Note { of: None, .. } => said!("bot-muse-write-note"),
            Want::Note { of: Some(_), .. } => said!("bot-muse-change-note"),
            Want::TurnOff(Off::Bot(_)) => said!("bot-muse-pause-bot"),
            Want::TurnOff(Off::Staff) => said!("bot-muse-pause-staff"),
            Want::TurnOff(Off::Connection(_)) => said!("bot-muse-connection-off"),
            Want::Answer { .. } => said!("bot-muse-answer-agent"),
            Want::Access { .. } => said!("bot-muse-change-access"),
            Want::Thread { .. } => said!("bot-muse-act-thread"),
            Want::Git { .. } => said!("bot-muse-use-git"),
            Want::Connection { .. } => said!("bot-muse-change-connection"),
            Want::Bot(BotAct::Hire(_)) => said!("bot-muse-hire-bot"),
            Want::Bot(_) => said!("bot-muse-change-bot"),
            Want::Staff(StaffAct::Ask(_)) => said!("bot-muse-ask-staff"),
            Want::Staff(StaffAct::Part { .. }) => said!("bot-muse-answer-for-bot"),
            Want::Staff(_) => said!("bot-muse-change-staff"),
            Want::Trek(_) => said!("bot-muse-change-trek"),
        }
    }

    /// The thread it's about, if it's about one.
    pub fn thread(&self) -> Option<&str> {
        match self {
            Want::Send { thread, .. }
            | Want::Stop { thread }
            | Want::Change { thread, .. }
            | Want::Answer { thread, .. }
            | Want::Thread { thread, .. }
            | Want::Access {
                thread: Some(thread),
                ..
            }
            | Want::Git {
                place: Place::Thread(thread),
                ..
            } => Some(thread),
            _ => None,
        }
    }
}

const BAD_VERSION: &str = "To change a note, give its note_id and the version look_at gave with it. A new note has neither.";
const BAD_CONNECT: &str = "Bad arguments. action is add, set_values, sign_in, turn_on, sign_out or remove; connection is its name; values is a list of {name, value}, and a key's value is a reference such as op://vault/item/field, never the key itself.";

/// Left empty, as some callers fill in what they don't use, it's not there.
fn some(v: Option<String>) -> Option<String> {
    v.filter(|v| !v.trim().is_empty())
}

fn needed(v: Option<String>, what: &str) -> Result<String, String> {
    v.ok_or_else(|| format!("{what} is missing."))
}

/// A thread's id: Trek's own are short and plain.
fn id(id: String) -> Result<String, String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    if id.is_empty() || id.len() > 80 || !id.chars().all(plain) {
        return Err("Bad thread_id. list_threads gives each thread's id in brackets.".into());
    }
    Ok(id)
}

/// A name, or words to look for: only compared with Trek's own, or shown on a card.
fn named(v: Option<String>, what: &str) -> Result<Option<String>, String> {
    let Some(name) = some(v) else {
        return Ok(None);
    };
    let name = name.trim();
    let shown = words(name, what).ok();
    if name.chars().count() > MAX_NAME || shown.as_deref() != Some(name) || name.contains('\n') {
        return Err(format!(
            "Bad {what}: it's 1 to {MAX_NAME} plain characters."
        ));
    }
    Ok(Some(name.to_string()))
}

/// The same for what may be longer: an address, a path, a pattern.
fn line(v: Option<String>, what: &str) -> Result<Option<String>, String> {
    let Some(text) = some(v) else {
        return Ok(None);
    };
    let text = text.trim();
    let shown = words(text, what).ok();
    if text.len() > MAX_VALUE || shown.as_deref() != Some(text) || text.contains(['\n', '\t']) {
        return Err(format!("Bad {what}: it's one line of plain characters."));
    }
    Ok(Some(text.to_string()))
}

fn staff(a: StaffArgs) -> Result<StaffAct, String> {
    let members = a.members.filter(|m| !m.is_empty());
    let given = [
        ("text", some(a.text.clone()).is_some()),
        ("lead", some(a.lead.clone()).is_some()),
        ("members", members.is_some()),
        ("bot", some(a.bot.clone()).is_some()),
        ("staff_request", some(a.staff_request.clone()).is_some()),
        ("part", some(a.part.clone()).is_some()),
    ];
    let takes: &[&str] = match a.action.as_str() {
        "ask" => &["text"],
        "set" => &["lead", "members"],
        "resume" => &[],
        "allow_more" => &["bot"],
        "stop" | "go_on" => &["staff_request"],
        "send_part" | "decline_part" | "skip_part" => &["staff_request", "part"],
        _ => return Err("action is ask, set, resume, allow_more, stop, go_on, send_part, decline_part or skip_part.".into()),
    };
    if let Some((extra, _)) = (given.iter()).find(|(what, is)| *is && !takes.contains(what)) {
        return Err(format!("{} takes no {extra}.", a.action));
    }
    let of = |v: Option<String>, what: &str| {
        id(needed(some(v), what)?)
            .map_err(|_| format!("Bad {what}. look_at staff gives it in brackets."))
    };
    let request = |v| of(v, "staff_request");
    Ok(match a.action.as_str() {
        "ask" => StaffAct::Ask(words(&a.text.unwrap_or_default(), "text")?),
        "set" => StaffAct::Set {
            lead: needed(named(a.lead, "lead")?, "lead")?,
            members: match members.unwrap_or_default() {
                all if all.len() > MAX_LIST => {
                    return Err(format!("A staff is at most {MAX_LIST} bots."));
                }
                all => (all.into_iter())
                    .map(|m| {
                        Ok(OnStaff {
                            bot: needed(named(Some(m.bot), "bot")?, "bot")?,
                            role: named(m.role, "role")?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
            },
        },
        "resume" => StaffAct::Resume,
        "allow_more" => StaffAct::AllowMore(named(a.bot, "bot")?),
        "stop" => StaffAct::Stop(request(a.staff_request)?),
        "go_on" => StaffAct::GoOn(request(a.staff_request)?),
        "skip_part" => StaffAct::Skip {
            request: request(a.staff_request)?,
            part: of(a.part, "part")?,
        },
        act => StaffAct::Part {
            request: request(a.staff_request)?,
            part: of(a.part, "part")?,
            allow: act == "send_part",
        },
    })
}

/// A connection's values, with nothing of one in an error.
fn given(all: Vec<ValueArgs>) -> Result<Vec<(String, Given)>, String> {
    if all.len() > MAX_LIST {
        return Err(BAD_CONNECT.into());
    }
    (all.into_iter())
        .map(|v| {
            let name = named(Some(v.name), "name").ok().flatten();
            let value = line(Some(v.value), "value").ok().flatten();
            Ok((name.ok_or(BAD_CONNECT)?, Given(value.ok_or(BAD_CONNECT)?)))
        })
        .collect()
}

/// A note's text, however long: the same characters a message may have.
fn note(text: &str) -> Result<String, String> {
    if text.chars().count() > MAX_NOTE {
        return Err(format!(
            "The note is over {MAX_NOTE} characters, the most Trek takes. Nothing was done."
        ));
    }
    super::muse_control::long_words(text, "note", MAX_NOTE)
}

fn access(level: &str) -> Result<HandHolding, String> {
    serde_json::from_value(Value::String(level.replace('_', "-")))
        .map_err(|_| "access is supervised, auto_accept_edits, auto or full_access.".into())
}

fn effort(e: &str) -> Result<Effort, String> {
    Effort::parse(e).ok_or_else(|| "effort is low, medium, high, xhigh or max.".into())
}

fn on_off(to: Option<String>, what: &str) -> Result<bool, String> {
    match to.as_deref() {
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        _ => Err(format!("to is “on” or “off” for {what}.")),
    }
}

const CHANGES: &str = "change is rename, pin, unpin, settle, unsettle, archive, snooze, wake, resume, resume_at_reset, cancel_resume, try_again, compact, remove_queued, agent, model, effort or plan_mode.";

fn change(change: &str, to: Option<String>) -> Result<Change, String> {
    let takes = matches!(
        change,
        "rename" | "snooze" | "remove_queued" | "agent" | "model" | "effort" | "plan_mode"
    );
    if takes && to.is_none() {
        return Err(format!("{change} needs to."));
    }
    if !takes && to.is_some() {
        return Err(format!("{change} takes no to."));
    }
    let name = |to: Option<String>| needed(named(to, "to")?, "to");
    Ok(match change {
        "rename" => Change::Rename(name(to)?),
        "pin" => Change::Pin,
        "unpin" => Change::Unpin,
        "settle" => Change::Settle,
        "unsettle" => Change::Unsettle,
        "archive" => Change::Archive,
        "snooze" => Change::Snooze(snooze(&to.unwrap_or_default())?),
        "wake" => Change::Wake,
        "resume" => Change::Resume,
        "resume_at_reset" => Change::ResumeAtReset,
        "cancel_resume" => Change::CancelResume,
        "try_again" => Change::TryAgain,
        "compact" => Change::Compact,
        "remove_queued" => Change::Unqueue(
            (to.and_then(|t| t.trim().parse().ok()).filter(|n| *n > 0))
                .ok_or("to is the message's number in the queue, from 1.")?,
        ),
        "agent" => Change::Agent(name(to)?),
        "model" => Change::Model(name(to)?),
        "effort" => Change::Effort(effort(&to.unwrap_or_default())?),
        "plan_mode" => Change::Plan(on_off(to, "plan_mode")?),
        _ => return Err(CHANGES.into()),
    })
}

fn snooze(to: &str) -> Result<Snooze, String> {
    Ok(match to {
        "hour" => Snooze::Hour,
        "three_hours" => Snooze::ThreeHours,
        "tomorrow" => Snooze::Tomorrow,
        "next_week" => Snooze::NextWeek,
        "limit_reset" => Snooze::Reset,
        at => Snooze::Until(
            (chrono::DateTime::parse_from_rfc3339(at).map(|t| t.timestamp_millis()))
                .map_err(|_| "to is hour, three_hours, tomorrow, next_week, limit_reset or a time such as 2026-12-20T09:00:00Z.")?,
        ),
    })
}

fn setting(setting: &str, to: &str) -> Result<Setting, String> {
    let one = |of: &[&str]| {
        (of.contains(&to).then(|| to.to_string()))
            .ok_or_else(|| format!("to is {} for {setting}.", of.join(", ")))
    };
    Ok(match setting {
        "theme" => Setting::Theme(one(&["system", "night", "paper"])?),
        "notifications" => Setting::Notifications(one(&["off", "banner", "sound", "banner_and_sound"])?),
        "default_model" => Setting::DefaultModel(needed(named(Some(to.into()), "to")?, "to")?),
        "default_effort" => Setting::DefaultEffort(effort(to)?),
        _ => return Err("setting is theme, notifications, default_model or default_effort. Others are manage_trek's, and a default access is change_access's.".into()),
    })
}

fn request_id(id: String) -> Result<String, String> {
    match id.chars().count() {
        8..=80 => Ok(id),
        _ => Err("request_id is 8 to 80 characters, unique to this request.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn want(tool: &str, mut args: Value) -> Result<Want, String> {
        args["request_id"] = json!("request-1");
        match Call::parse(tool, &args)? {
            Call::Do { want, request } => {
                assert_eq!(request, "request-1");
                Ok(want)
            }
            c => panic!("{c:?}"),
        }
    }

    #[test]
    fn a_threads_changes_are_read_one_at_a_time() {
        let change = |change: &str, to: Value| {
            want(
                "change_thread",
                json!({ "thread_id": "t1", "change": change, "to": to }),
            )
            .map(|w| match w {
                Want::Change { change, .. } => change,
                w => panic!("{w:?}"),
            })
        };
        for (word, to, is) in [
            ("pin", Value::Null, Change::Pin),
            ("pin", json!(""), Change::Pin),
            (
                "rename",
                json!(" Fix the login "),
                Change::Rename("Fix the login".into()),
            ),
            (
                "snooze",
                json!("tomorrow"),
                Change::Snooze(Snooze::Tomorrow),
            ),
            (
                "snooze",
                json!("1970-01-01T00:00:01Z"),
                Change::Snooze(Snooze::Until(1000)),
            ),
            ("remove_queued", json!("2"), Change::Unqueue(2)),
            ("effort", json!("high"), Change::Effort(Effort::High)),
            ("plan_mode", json!("off"), Change::Plan(false)),
        ] {
            assert_eq!(change(word, to), Ok(is), "{word}");
        }
        for (word, to) in [
            ("delete", Value::Null),
            ("access", json!("full_access")),
            ("rename", Value::Null),
            ("rename", json!("a\u{202E}b")),
            ("pin", json!("now")),
            ("snooze", json!("later")),
            ("remove_queued", json!("0")),
            ("plan_mode", json!("maybe")),
        ] {
            assert!(change(word, to).is_err(), "{word}");
        }
    }

    /// What needs a yes isn't reached through a tool for what doesn't.
    #[test]
    fn a_setting_is_one_of_those_the_tool_lists() {
        let set = |setting: &str, to: &str| {
            want("change_settings", json!({ "setting": setting, "to": to }))
        };
        assert!(set("theme", "night").is_ok() && set("default_effort", "high").is_ok());
        for (setting, to) in [
            ("default_access", "full_access"),
            ("push_server", "https://ntfy.example.com"),
            ("default_agent", "codex"),
            ("theme", "neon"),
        ] {
            assert!(set(setting, to).is_err(), "{setting}");
        }
        let trek = |setting: &str| {
            want(
                "manage_trek",
                json!({ "action": "change_setting", "setting": setting, "to": "on" }),
            )
        };
        assert!(SETTINGS.iter().all(|s| trek(s).is_ok()));
        for never in ["default_access", "phone_server", "full_access", "muse"] {
            assert!(trek(never).is_err(), "{never}");
        }
    }

    #[test]
    fn a_call_is_for_one_thing() {
        for (tool, args) in [
            (
                "send_message",
                json!({ "thread_id": "t", "bot": "b", "message": "hi" }),
            ),
            ("send_message", json!({ "message": "hi" })),
            ("turn_off", json!({})),
            ("turn_off", json!({ "bot": "a", "connection": "b" })),
            ("turn_off", json!({ "bot": "a", "staff": true })),
            ("turn_off", json!({ "staff": false })),
            ("manage_staff", json!({ "action": "pause" })),
            ("manage_staff", json!({ "action": "ask" })),
            ("manage_staff", json!({ "action": "resume", "bot": "a" })),
            (
                "manage_staff",
                json!({ "action": "set", "members": [{ "bot": "a" }] }),
            ),
            (
                "manage_staff",
                json!({ "action": "send_part", "staff_request": "r-1" }),
            ),
            (
                "manage_staff",
                json!({ "action": "stop", "staff_request": "r 1" }),
            ),
            ("git_action", json!({ "action": "push" })),
            (
                "git_action",
                json!({ "action": "push", "thread_id": "t", "project": "p" }),
            ),
            (
                "git_action",
                json!({ "action": "remove_worktree", "project": "p" }),
            ),
            (
                "git_action",
                json!({ "action": "commit", "thread_id": "t" }),
            ),
            ("answer_agent", json!({ "thread_id": "t" })),
            (
                "answer_agent",
                json!({ "thread_id": "t", "answers": ["a"], "plan": "approve" }),
            ),
            (
                "answer_agent",
                json!({ "thread_id": "t", "plan": "change" }),
            ),
            (
                "answer_agent",
                json!({ "thread_id": "t", "answers": vec!["a"; MAX_LIST + 1] }),
            ),
            ("write_note", json!({ "text": "hi", "note_id": "a.md" })),
            ("write_note", json!({ "text": "x".repeat(MAX_NOTE + 1) })),
            ("change_access", json!({ "access": "root" })),
            ("manage_bot", json!({ "action": "pause", "bot": "b" })),
            ("manage_trek", json!({ "action": "update" })),
        ] {
            assert!(want(tool, args.clone()).is_err(), "{tool} {args}");
        }
        assert_eq!(
            want("change_access", json!({ "access": "full_access" })),
            Ok(Want::Access {
                thread: None,
                level: HandHolding::FullAccess
            })
        );
        assert!(want("write_note", json!({ "text": "x".repeat(MAX_NOTE) })).is_ok());
        let diff = json!({ "thread_id": "t", "show": "diff" });
        assert!(Call::parse("read_thread", &diff).is_err());
    }

    #[test]
    fn what_the_staff_is_to_do_is_one_thing() {
        let staff = |args: Value| match want("manage_staff", args) {
            Ok(Want::Staff(act)) => act,
            w => panic!("{w:?}"),
        };
        // What a caller fills in and leaves empty isn't there.
        let empty = json!({ "action": "allow_more", "bot": "", "text": " ", "members": [] });
        assert_eq!(staff(empty), StaffAct::AllowMore(None));
        assert_eq!(
            staff(json!({
                "action": "set",
                "lead": "Maple",
                "members": [{ "bot": "Maple" }, { "bot": "Wren", "role": "PR" }],
            })),
            StaffAct::Set {
                lead: "Maple".into(),
                members: vec![
                    OnStaff {
                        bot: "Maple".into(),
                        role: None
                    },
                    OnStaff {
                        bot: "Wren".into(),
                        role: Some("PR".into())
                    }
                ]
            }
        );
        for (action, allow) in [("send_part", true), ("decline_part", false)] {
            assert_eq!(
                staff(json!({ "action": action, "staff_request": "r-1", "part": "t-1" })),
                StaffAct::Part {
                    request: "r-1".into(),
                    part: "t-1".into(),
                    allow
                }
            );
        }
        assert_eq!(
            want("turn_off", json!({ "staff": true, "bot": "" })),
            Ok(Want::TurnOff(Off::Staff))
        );
    }

    /// A password sent where a reference belongs is in nothing Trek says or prints.
    #[test]
    fn a_connections_values_are_never_repeated() {
        let secret = format!("pw-{}", uuid::Uuid::new_v4().simple());
        let connect = |values: Value| {
            want(
                "connect",
                json!({ "action": "add", "connection": "linear", "values": values }),
            )
        };
        for values in [
            json!(secret),
            json!({ "key": secret }),
            json!([{ "name": "Key", "value": secret, "extra": secret }]),
            json!([{ "name": "Key", "value": format!("{secret}\n{secret}") }]),
            json!([{ "name": format!("{secret}\n"), "value": secret.repeat(90) }]),
        ] {
            let why = connect(values).unwrap_err();
            assert!(!why.contains(&secret), "{why}");
        }
        let read = connect(json!([{ "name": "Key", "value": secret }])).unwrap();
        assert!(!format!("{read:?}").contains(&secret));
    }

    #[test]
    fn a_retry_is_the_same_request_and_another_isnt() {
        let what = |args: Value| Call::parse("change_thread", &args).unwrap().what();
        let pin = json!({ "thread_id": "t", "change": "pin", "request_id": "request-1" });
        let again =
            json!({ "thread_id": "t", "change": "pin", "to": "", "request_id": "request-2" });
        let other = json!({ "thread_id": "t", "change": "unpin", "request_id": "request-1" });
        assert_eq!(what(pin.clone()), what(again));
        assert_ne!(what(pin), what(other));
    }
}
