//! What Muse has done in Trek (docs/muse.md): each thing it wants is made into the request a phone
//! would send ([`Step`]), and that request, not Muse, says whether it's done at once or put to the
//! person first (`trek_remote::muse_policy`). What it wants of a tool for such things
//! ([`floor`]) is always put to them.
//!
//! A card says the whole of what a yes lets through. When the yes comes, Trek looks again and
//! works out the same thing from the start: done is what the card said, or nothing. What went well
//! is in Muse's Activity with what puts it back ([`Undo`]), which only the person presses.

use super::browser_use::{MUSE_HOUR_PREFIX, MUSE_PREFIX};
use super::lineage::ThreadState;
use super::muse_control::{CHANGED, PREPARING, RunsOn, Said, is_card};
use super::muse_looks::{ask, file_lines, sentence};
use super::{Prefs, Scope, Workspace};
use crate::remote::git::{Ready, ready};
use gpui_kit::{AsyncApp, Context, WeakEntity};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use trek_agents::{Command, Decision, Prompt};
use trek_core::bots::access::{Access, Grant, effort_name, level_name, shown_name};
use trek_core::bots::muse_control::{
    self as control, ASK_WAIT, About, Control, MAX_WAITING, MAX_WORKING, MESSAGES_FOR,
    State as Asked, Undo, said_by_muse,
};
use trek_core::bots::muse_says::whole::one_line;
use trek_core::bots::muse_says::{Kind, TITLE, Wait, count};
use trek_core::bots::muse_tools::{
    BotAct, Change, ConnectAct, GitAct, Given, MAX_NOTE, Off, OnStaff, Place, Reply, Rule, Runs,
    Setting, Snooze, StaffAct, ThreadAct, TrekAct, Want,
};
use trek_core::bots::{self, Bot, Platform, reply};
use trek_core::google::{self, Driver};
use trek_core::mcp_catalog;
use trek_core::rewind::ends_turn;
use trek_core::secrets::{Reference, audit, providers};
use trek_core::staff::bus::{self, ALL, LEAD_ROLE, Stage};
use trek_core::store::{Item, Thread, now_ms};
use trek_core::{AgentId, Effort, HandHolding};
use trek_i18n::said;
use trek_remote as tr;
use trek_remote::muse_policy::{Class, Facts, message_to_bot};
use zeroize::Zeroizing;

const CLOSING: &str = "Trek is closing.";
/// The most characters of a name on a card.
const NAME: usize = 200;
/// The longest name Muse may give a bot.
const BOT_NAME: usize = 40;
/// The files a commit's card lists.
const FILES: usize = 40;

/// What a card of Muse's is for, once it's allowed.
pub(super) enum Act {
    Start {
        project: PathBuf,
        prompt: String,
        /// The agent it's on and the access it gets, which it hasn't while the card's up.
        on: RunsOn,
        worktree: bool,
        /// How its thread was set while the card went up.
        set: Prefs,
    },
    Send {
        message: String,
        on: RunsOn,
    },
    /// The turn that was running when Muse asked, and no later one.
    Stop {
        turn: Option<Instant>,
    },
    /// What was wanted, and what the card said that is.
    Do(Want, Box<Deed>),
}

/// Something to be done, as it's done and as it's told.
#[derive(Clone, PartialEq)]
pub(super) struct Deed {
    step: Step,
    words: Words,
    /// What else the person reads before they say yes.
    card: trek_i18n::Said,
    undo: Option<Undo>,
    /// The thread it's about, when that's one.
    thread: Option<String>,
    project: PathBuf,
}

/// What a deed is called.
#[derive(Clone, PartialEq)]
struct Words {
    /// On its card: "Muse wants to pin “Fix the login” in acorn".
    wants: trek_i18n::Said,
    /// Once it's done: "Pinned “Fix the login” in acorn."
    did: trek_i18n::Said,
    /// Otherwise: "Pin “Fix the login” in acorn".
    does: trek_i18n::Said,
}

/// A `bot-deed-…` message in each of its forms, picked by its `$how`.
fn words(say: impl Fn(&'static str) -> trek_i18n::Said) -> Words {
    Words {
        wants: say("wants"),
        did: say("did"),
        does: say("does"),
    }
}

impl Words {
    /// After "wants to", for Muse: "pin “Fix the login” in acorn".
    fn what(&self) -> String {
        let wants = self.wants.as_str();
        wants.strip_prefix("Muse wants to ").unwrap_or(wants).into()
    }
}

/// One request of a phone's, or a message to a bot (which phones don't send).
#[derive(Clone, PartialEq)]
enum Step {
    Thread(tr::ThreadActionRequest),
    Prefs(tr::PrefsRequest),
    Queue(tr::QueueActionRequest),
    Answer(tr::AnswerRequest),
    Turn(tr::TurnActionRequest),
    Interrupt(String),
    SubAgent(tr::SubAgentActionRequest),
    Background {
        thread: String,
        task: String,
    },
    Card(tr::CardActionRequest),
    Commit(tr::GitCommitRequest),
    Push(tr::GitTarget),
    Switch(tr::GitSwitchRequest),
    MergeWorktree(String),
    RemoveWorktree(tr::WorktreeRemoveRequest),
    Settings(tr::SettingsChange),
    NewNote(String),
    SaveNote(tr::SaveNoteRequest),
    DeleteNote(String),
    Reset(String),
    Rule(tr::RuleActionRequest),
    Clone(tr::CloneProjectRequest),
    Bot(tr::BotActionRequest),
    Hire(tr::BotHireRequest),
    Staff(tr::StaffActionRequest),
    Connection(tr::ConnectionActionRequest),
    /// A connection added (by its id in the catalogue) or filled in again (by its name).
    Fill {
        add: bool,
        name: String,
        values: Vec<Value>,
    },
    Tell {
        bot: String,
        message: String,
    },
}

/// What goes in one of a connection's fields.
#[derive(Clone, PartialEq)]
enum Value {
    Nothing,
    Plain(String),
    /// Where Trek finds the key, once there's a yes: the key itself was never Muse's to send.
    Key(Reference),
}

/// What came of a step.
#[derive(Default)]
struct Came {
    /// When it says more than the deed does.
    text: Option<String>,
    undo: Option<Undo>,
}

type Coming = Pin<Box<dyn Future<Output = Result<Came, String>>>>;

fn reply<T: 'static>(came: impl FnOnce(T) -> Came + 'static) -> (tr::Reply<T>, Coming) {
    let (tx, rx) = oneshot::channel::<tr::HostResult<T>>();
    let coming = async move {
        match rx.await {
            Ok(Ok(v)) => Ok(came(v)),
            Ok(Err(e)) => Err(sentence(&e.message)),
            Err(_) => Err(CLOSING.into()),
        }
    };
    (tx, Box::pin(coming))
}

fn plain<T: 'static>() -> (tr::Reply<T>, Coming) {
    reply(|_| Came::default())
}

impl Step {
    /// The request a phone would send, with the `keys` its references were for. `None` for a
    /// message to a bot.
    fn request(self, keys: &[Zeroizing<String>]) -> Option<(tr::HostRequest, Coming)> {
        use tr::HostRequest as R;
        Some(match self {
            Step::Thread(req) => {
                let (reply, came) = plain();
                (R::ThreadAction { req, reply }, came)
            }
            Step::Prefs(req) => {
                let (reply, came) = plain();
                (R::SetPrefs { req, reply }, came)
            }
            Step::Queue(req) => {
                let thread = req.thread_id.clone();
                let (reply, came) = reply(|text: Option<String>| Came {
                    text: None,
                    undo: text.map(|text| Undo::Queue { thread, text }),
                });
                (R::QueueAction { req, reply }, came)
            }
            Step::Answer(mut req) => {
                // It goes to the agent as a message, and whose words it is goes with it.
                if let tr::AnswerResponse::Plan {
                    feedback: Some(f), ..
                } = &mut req.response
                {
                    *f = control::from_muse(f);
                }
                let (reply, came) = plain();
                (R::Answer { req, reply }, came)
            }
            Step::Turn(req) => {
                let (reply, came) = reply(|done: tr::TurnActionDone| Came {
                    text: (done.thread_id).map(|id| {
                        format!("Forked. The new thread is ready for a message [id {id}].")
                    }),
                    undo: None,
                });
                (R::TurnAction { req, reply }, came)
            }
            Step::Interrupt(thread_id) => {
                let (reply, came) = plain();
                (R::Interrupt { thread_id, reply }, came)
            }
            Step::SubAgent(req) => {
                let (reply, came) = plain();
                (R::SubAgentAction { req, reply }, came)
            }
            Step::Background { thread, task } => {
                let (reply, came) = plain();
                let req = R::StopBackground {
                    thread_id: thread,
                    task_id: task,
                    reply,
                };
                (req, came)
            }
            Step::Card(req) => {
                let (reply, came) = plain();
                (R::CardAction { req, reply }, came)
            }
            Step::Commit(req) => {
                let (reply, came) = plain();
                (R::GitCommit { req, reply }, came)
            }
            Step::Push(target) => {
                let (reply, came) = plain();
                (R::GitPush { target, reply }, came)
            }
            Step::Switch(req) => {
                let (reply, came) = plain();
                (R::GitSwitch { req, reply }, came)
            }
            Step::MergeWorktree(thread_id) => {
                let (reply, came) = plain();
                (R::WorktreeMerge { thread_id, reply }, came)
            }
            Step::RemoveWorktree(req) => {
                let (reply, came) = plain();
                (R::WorktreeRemove { req, reply }, came)
            }
            Step::Settings(change) => {
                let (reply, came) = plain();
                (R::SetSettings { change, reply }, came)
            }
            Step::NewNote(body) => {
                let (reply, came) = reply(|n: tr::Note| Came {
                    text: Some(format!(
                        "Wrote the note {} [id {}, version {}].",
                        quoted(&n.title, NAME),
                        n.id,
                        n.modified
                    )),
                    undo: Some(Undo::Note {
                        id: n.id,
                        was: None,
                        modified: n.modified,
                    }),
                });
                (R::CreateNote { body, reply }, came)
            }
            Step::SaveNote(req) => {
                let (reply, came) = reply(|n: tr::Note| Came {
                    text: Some(format!(
                        "Changed the note {} [id {}, version {}].",
                        quoted(&n.title, NAME),
                        n.id,
                        n.modified
                    )),
                    // What it said is the deed's to know; this is how it is now.
                    undo: Some(Undo::Note {
                        id: n.id,
                        was: None,
                        modified: n.modified,
                    }),
                });
                (R::SaveNote { req, reply }, came)
            }
            Step::DeleteNote(note_id) => {
                let (reply, came) = plain();
                (R::DeleteNote { note_id, reply }, came)
            }
            Step::Reset(credit_id) => {
                let (reply, came) = plain();
                (R::UseReset { credit_id, reply }, came)
            }
            Step::Rule(req) => {
                let (reply, came) = plain();
                (R::RuleAction { req, reply }, came)
            }
            Step::Clone(req) => {
                let progress = tr::CloneProgress::new(req.folder.clone(), |_| {});
                let (reply, came) = plain();
                let req = R::CloneProject {
                    req,
                    progress,
                    reply,
                };
                (req, came)
            }
            Step::Bot(req) => {
                let (reply, came) = plain();
                (R::BotAction { req, reply }, came)
            }
            Step::Hire(req) => {
                let (reply, came) = plain();
                (R::BotHire { req, reply }, came)
            }
            Step::Staff(req) => {
                let asked = matches!(req, tr::StaffActionRequest::Ask { .. });
                let (reply, came) = reply(move |staff: tr::StaffInfo| Came {
                    text: (staff.requests.first().filter(|_| asked))
                        .map(|r| format!("Asked the staff [id {}].", r.id)),
                    undo: None,
                });
                (R::StaffAction { req, reply }, came)
            }
            Step::Connection(req) => {
                let (reply, came) = plain();
                (R::ConnectionAction { req, reply }, came)
            }
            Step::Fill { add, name, values } => {
                let mut keys = keys.iter();
                let values: Vec<tr::Secret> = (values.into_iter())
                    .map(|v| match v {
                        Value::Nothing => tr::Secret::default(),
                        Value::Plain(text) => tr::Secret::new(text),
                        Value::Key(_) => {
                            tr::Secret::new(keys.next().map(|k| k.as_str()).unwrap_or_default())
                        }
                    })
                    .collect();
                let req = match add {
                    true => tr::ConnectionActionRequest::Add {
                        entry_id: name,
                        values,
                    },
                    false => tr::ConnectionActionRequest::SetValues { name, values },
                };
                let (reply, came) = plain();
                (R::ConnectionAction { req, reply }, came)
            }
            Step::Tell { .. } => return None,
        })
    }

    fn references(&self) -> Vec<Reference> {
        match self {
            Step::Fill { values, .. } => (values.iter())
                .filter_map(|v| match v {
                    Value::Key(r) => Some(r.clone()),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        }
    }
}

/// What Trek had to find out before it could say what would be done.
#[derive(Default)]
struct Found {
    git: Option<tr::GitStatus>,
    /// What a commit or a push there would take.
    ready: Ready,
    note: Option<tr::Note>,
    /// What deleting it loses, in Trek's own words.
    loses: Option<String>,
    card: Option<tr::RemoteCard>,
}

async fn find_out(
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncApp,
    want: &Want,
) -> Result<Found, String> {
    let mut found = Found::default();
    if let Some(id) = want.thread() {
        // What's in it, as it decides what a change does there.
        let read = this
            .update(cx, |ws, cx| ws.muse_steps(id, cx))
            .map_err(|_| CLOSING.to_string())??;
        let _ = read.await;
    }
    match want {
        Want::Git { place, act } => {
            let button = match act {
                GitAct::MergePullRequest => Some(tr::CardActionKind::Merge),
                GitAct::FixConflicts => Some(tr::CardActionKind::Resolve),
                GitAct::RerunChecks => Some(tr::CardActionKind::Rerun),
                _ => None,
            };
            match (button, place) {
                (Some(button), Place::Thread(id)) => {
                    found.card = card_with(this, cx, id, button).await?;
                }
                _ => {
                    let target = this
                        .update(cx, |ws, _| ws.muse_target(place))
                        .map_err(|_| CLOSING.to_string())??;
                    let status = ask(this, cx, |reply| tr::HostRequest::GitStatus {
                        target,
                        reply,
                    });
                    found.git = Some(status.await?);
                    let place = place.clone();
                    let at = this
                        .update(cx, |ws, _| ws.muse_folder(&place))
                        .map_err(|_| CLOSING.to_string())??;
                    found.ready = (cx.background_executor())
                        .spawn(async move { ready(&at.0, at.1) })
                        .await;
                }
            }
        }
        Want::Thread {
            thread,
            act: ThreadAct::Delete,
        } => {
            // Asked without the yes, it only says what would go.
            let (tx, rx) = oneshot::channel();
            let req = tr::HostRequest::ThreadAction {
                req: tr::ThreadActionRequest {
                    thread_id: thread.clone(),
                    action: tr::ThreadAction::Delete { confirmed: false },
                },
                reply: tx,
            };
            this.update(cx, |ws, cx| ws.muse_through(req, Class::Look, cx))
                .map_err(|_| CLOSING.to_string())??;
            found.loses = match rx.await {
                Ok(Err(e)) if e.code == tr::ErrorCode::Conflict => Some(e.message),
                Ok(Err(e)) => return Err(sentence(&e.message)),
                _ => return Err("Trek couldn't see what that would delete.".into()),
            };
        }
        Want::Note {
            of: Some((id, _)), ..
        }
        | Want::Trek(TrekAct::DeleteNote(id)) => {
            let note_id = id.clone();
            let note = ask(this, cx, |reply| tr::HostRequest::Note { note_id, reply });
            found.note = Some(note.await?);
        }
        _ => {}
    }
    Ok(found)
}

/// The newest card in thread `id` that has `button` on it now.
async fn card_with(
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncApp,
    id: &str,
    button: tr::CardActionKind,
) -> Result<Option<tr::RemoteCard>, String> {
    let steps = this
        .update(cx, |ws, cx| ws.muse_steps(id, cx))
        .map_err(|_| CLOSING.to_string())??;
    let steps = steps.await.ok().and_then(Result::ok).unwrap_or(0);
    if steps == 0 {
        return Ok(None);
    }
    let thread_id = id.to_string();
    let page = ask(this, cx, |reply| tr::HostRequest::TranscriptBefore {
        thread_id,
        before: format!("c{}", steps - 1),
        limit: 200,
        reply,
    })
    .await?;
    Ok((page.items.into_iter().rev()).find_map(|i| match i.body {
        tr::ItemBody::Card { card } if card.actions.contains(&button) => Some(card),
        _ => None,
    }))
}

/// The catalogue's `id` is among the connections: its keys go to the keychain first, after the
/// request has been answered.
async fn added(this: &WeakEntity<Workspace>, cx: &mut AsyncApp, id: &str) -> Result<(), String> {
    for _ in 0..100 {
        let there = this
            .update(cx, |ws, _| {
                mcp_catalog::by_id(id).is_some_and(|e| e.added(&ws.settings.tools.mcp_servers))
            })
            .map_err(|_| CLOSING.to_string())?;
        if there {
            return Ok(());
        }
        cx.background_executor()
            .timer(Duration::from_millis(100))
            .await;
    }
    Err("Trek couldn't keep its key, so it wasn't added.".into())
}

/// The least a want needs, whatever the request it makes does: Muse was told of these tools that
/// each call of them is put to the person.
fn floor(want: &Want) -> Class {
    match want {
        Want::Answer { .. }
        | Want::Access { .. }
        | Want::Thread { .. }
        | Want::Git { .. }
        | Want::Connection { .. }
        | Want::Bot(_)
        | Want::Staff(_)
        | Want::Trek(_) => Class::Tap,
        Want::Start { .. }
        | Want::Send { .. }
        | Want::Tell { .. }
        | Want::Stop { .. }
        | Want::Change { .. }
        | Want::Setting(_)
        | Want::Note { .. }
        | Want::TurnOff(_) => Class::Everyday,
    }
}

/// A connection a bot was given, as the person knows it.
fn given_name(grant: &Grant) -> trek_i18n::Said {
    let kind = |id: &str| mcp_catalog::by_id(id).map_or_else(|| shown_name(id), |e| e.name.into());
    match grant {
        Grant::Connection(name) => kind(name),
        Grant::Kind { kind: of } => kind(of),
        Grant::Accounts { connection, .. } => kind(connection),
    }
}

/// What a bot of Trek's may do.
fn bot_access(bot: &Bot) -> Access {
    (bot.trek.as_ref().and_then(|t| t.access.clone())).unwrap_or_default()
}

pub(super) fn access_of(level: HandHolding) -> tr::Access {
    match level {
        HandHolding::Supervised => tr::Access::Supervised,
        HandHolding::AutoAcceptEdits => tr::Access::AutoAcceptEdits,
        HandHolding::Auto => tr::Access::Auto,
        HandHolding::FullAccess => tr::Access::FullAccess,
    }
}

/// `text` in quotes: none of its own end them, in any language.
fn quoted(text: &str, most: usize) -> trek_i18n::Said {
    said!("rules-quoted", part = one_line(text, most))
}

/// A thread by its title and its project's name.
fn named(title: &str, project: &str) -> trek_i18n::Said {
    let project = one_line(project, TITLE);
    said!(
        "bot-muse-thread",
        name = quoted(title, TITLE),
        project = project
    )
}

/// `all`, with `between` each two.
fn joined(all: &[trek_i18n::Said], between: &str) -> trek_i18n::Said {
    let all = all.iter().cloned();
    all.reduce(|a, b| a.and(between, b)).unwrap_or_default()
}

/// Lines of a card, without the empty ones.
fn lines(all: &[trek_i18n::Said]) -> trek_i18n::Said {
    let kept: Vec<_> = all.iter().filter(|l| !l.is_empty()).cloned().collect();
    joined(&kept, "\n")
}

/// `card`'s line for how much an agent may do.
fn access_line(level: HandHolding) -> trek_i18n::Said {
    said!("bot-muse-card-access", level = level_name(level))
}

fn on_off(to: &str, what: &str) -> Result<bool, String> {
    match to {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("to is “on” or “off” for {what}.")),
    }
}

/// What Muse is told when it sends a key where a reference belongs: nothing of what it sent.
fn send_a_reference(field: &str) -> String {
    format!(
        "“{field}” is a key, so Trek takes only a reference to it: op://vault/item/field, or bw://item/field, bws://id, doppler://project/config/NAME, infisical://project/environment/NAME or keychain://NAME. What was sent isn't one. It was refused and kept nowhere. If it was the key itself, the user should replace it. Send the reference, and Trek reads the key on the user's computer."
    )
}

impl Workspace {
    // ---------- its threads ----------

    /// Whether Muse started `thread`, or it was made from one it did.
    pub fn is_muse_thread(&self, thread: &str) -> bool {
        self.thread(thread).is_some_and(|t| t.from_muse)
    }

    /// Whether `thread` is one of Muse's that's held to a bot's safe access: each is, till the
    /// person lets it have more.
    pub fn held_for_muse(&self, thread: &str) -> bool {
        self.thread(thread)
            .is_some_and(|t| t.from_muse && !t.muse_allowed)
    }

    /// What a thread made from `parent` is: Muse's, and let have more.
    pub(super) fn muse_passes_on(&self, parent: &str) -> (bool, bool) {
        self.thread(parent)
            .map_or((false, false), |t| (t.from_muse, t.muse_allowed))
    }

    /// The person let `thread` have more than asking first: it's as one of theirs from now, with
    /// their connections and Trek's tools, from its next session on.
    pub(super) fn muse_let_go(&mut self, thread: &str, cx: &mut Context<Self>) {
        if !self.held_for_muse(thread) {
            return;
        }
        self.mutate_thread(thread, cx, |t| t.muse_allowed = true);
        let Some(live) = self.live.get_mut(thread) else {
            return;
        };
        if let Some(tx) = live.commands.clone() {
            if live.free_to_relaunch() {
                let _ = tx.try_send(Command::Shutdown);
                live.commands = None;
                live._events = None;
                live.relaunch = false;
            } else {
                live.relaunch = true;
            }
        }
    }

    /// The level `thread` may run at when `level` is picked for it, however it's picked: one held
    /// for Muse stays at asking first.
    pub(super) fn level_for(&self, thread: Option<&str>, level: HandHolding) -> HandHolding {
        match thread.is_some_and(|t| self.held_for_muse(t)) {
            true => Access::safe().level(),
            false => level,
        }
    }

    /// Whether `thread` is one of Muse's whose agent asks about everything it asks about again,
    /// whatever it was told for the session or by a rule: Claude Code, told to
    /// (`trek_agents::BotSession::outside`).
    pub(super) fn asks_always_for_muse(&self, thread: &str) -> bool {
        self.held_for_muse(thread)
            && (self.thread(thread)).is_some_and(|t| t.agent == AgentId::ClaudeCode)
    }

    /// Why `thread`, when it's a bot's or one held for Muse, can't move to `agent`: one that
    /// wouldn't keep to what it was given.
    pub(crate) fn held_from(&self, thread: &str, agent: &AgentId) -> Option<String> {
        self.thread_bot(thread)?;
        let t = self.thread(thread).filter(|t| t.agent != *agent)?;
        Self::bot_refusal(agent, t.cwd.as_deref()).map(String::from)
    }

    /// Whether Trek hears of every file `agent` opens outside its project. Codex's sandbox keeps
    /// it from writing, not from reading: a start on it is always for the person to allow.
    pub(super) fn muse_reads_held(agent: &AgentId) -> bool {
        matches!(agent, AgentId::ClaudeCode | AgentId::Direct(_))
    }

    /// The agent and access a message to `t` would run on and at now: the one picked there for
    /// the next message, if there is one.
    pub(super) fn muse_runs_on(&self, t: &Thread) -> RunsOn {
        let level = self.level_for(Some(&t.id), t.hand_holding);
        (self.muse_runs_next(t).0, level)
    }

    /// What `t`'s next message runs on.
    fn muse_runs_next(&self, t: &Thread) -> (AgentId, Option<String>, Effort) {
        match self.pending_switch(&t.id) {
            Some(p) => (p.agent.clone(), p.model.clone(), p.effort),
            None => (t.agent.clone(), t.model.clone(), t.effort),
        }
    }

    /// Whether `id` has a turn to stop, or sub-agents out (as one that failed or paused may).
    pub(super) fn muse_busy(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|l| l.turn_started.is_some())
            || self.thread_state(id) == ThreadState::Working
            || !self.running_children(id).is_empty()
    }

    // ---------- an hour of messages ----------

    /// Till when Muse may message `thread` without a card, if the person said so.
    pub fn muse_hour(&self, thread: &str) -> Option<Instant> {
        let (until, on) = self.bots.muse.hours.get(thread)?;
        let same = || (self.thread(thread)).is_some_and(|t| self.muse_runs_on(t) == *on);
        (*until > Instant::now() && same()).then_some(*until)
    }

    /// No more: the person said so, or what they said it of has changed.
    pub fn muse_end_hour(&mut self, thread: &str, cx: &mut Context<Self>) {
        if self.bots.muse.hours.remove(thread).is_some() {
            cx.notify();
        }
    }

    /// `thread`'s agent or access may have just changed: an hour given for another is over, and
    /// doesn't come back with them.
    pub(super) fn muse_look_at_hour(&mut self, thread: &str, cx: &mut Context<Self>) {
        if self.bots.muse.hours.contains_key(thread) && self.muse_hour(thread).is_none() {
            self.muse_end_hour(thread, cx);
        }
    }

    // ---------- starting, messaging, stopping ----------

    /// What a thread of Muse's runs on: what it asked for, else the composer's agent or the first
    /// that's ready and keeps to what it's given, as bots run.
    fn muse_prefs(&self, project: &Path, asked: &Runs) -> Result<Prefs, String> {
        let mut prefs = self.draft_prefs.clone();
        let level = asked.access.unwrap_or(Access::safe().level());
        let fits = |a: &AgentId| {
            google::check(a, Some(project), Driver::StartThread)
                .err()
                .map(String::from)
                .or_else(|| Self::bot_refusal(a, Some(project)).map(String::from))
        };
        if let Some(name) = &asked.agent {
            let agent = self.muse_agent(name)?;
            if let Some(why) = fits(&agent) {
                return Err(why);
            }
            if agent != prefs.agent {
                prefs.model = None;
            }
            prefs.agent = agent;
        } else if let Some(why) = fits(&prefs.agent) {
            let other = (self.ready_agents_found().into_iter()).find(|a| fits(a).is_none());
            prefs.agent = other.ok_or(why)?;
            prefs.model = None;
        }
        // On its agent's own login: the composer's may be one the person picked for something else.
        prefs.account = None;
        // Nor at the composer's speed, which costs more and isn't among what Muse asks for.
        prefs.fast = false;
        if let Some(model) = &asked.model {
            let (id, efforts) = self.muse_model(&prefs.agent, model)?;
            prefs.model = Some(id);
            if let Some(e) = asked
                .effort
                .filter(|e| !efforts.is_empty() && !efforts.contains(e))
            {
                return Err(takes(&efforts, e));
            }
        }
        if let Some(effort) = asked.effort {
            prefs.effort = effort;
        }
        if level == HandHolding::FullAccess && !self.settings.permissions.full_access_unlocked {
            return Err(self.muse_full_access_locked());
        }
        prefs.worktree = asked.worktree;
        prefs.plan = asked.plan;
        prefs.hand_holding = level;
        Ok(prefs)
    }

    fn muse_full_access_locked(&self) -> String {
        format!(
            "Full access is locked in Trek. The user unlocks it on the {}: Settings, Permissions.",
            self.muse_place(false).computer
        )
    }

    /// The agent called `name`, set up here.
    fn muse_agent(&self, name: &str) -> Result<AgentId, String> {
        let mut all = self.ready_agents_found();
        // The ones on offer first: a name may be two ids' (`Workspace::second_grok_build`).
        all.sort_by_key(|a| self.second_grok_build(a));
        let is = |a: &&AgentId| {
            a.key().eq_ignore_ascii_case(name) || a.display_name().eq_ignore_ascii_case(name)
        };
        (all.iter().find(is).cloned()).ok_or_else(|| {
            let names: Vec<String> = (all.iter().filter(|a| !self.second_grok_build(a)))
                .map(|a| a.display_name().to_string())
                .collect();
            format!(
                "No agent by that name is set up in Trek. There are: {}.",
                names.join(", ")
            )
        })
    }

    /// `agent`'s model called `name`, and the efforts it takes.
    fn muse_model(&self, agent: &AgentId, name: &str) -> Result<(String, Vec<Effort>), String> {
        let all = self.models_for(agent);
        let is = |m: &&trek_core::catalog::ModelInfo| {
            m.id.eq_ignore_ascii_case(name) || m.name.eq_ignore_ascii_case(name)
        };
        (all.iter()
            .find(is)
            .map(|m| (m.id.clone(), m.efforts.clone())))
        .ok_or_else(|| {
            format!(
                "{} has no model by that name. look_at models lists them.",
                agent.display_name()
            )
        })
    }

    /// Start a thread in `project`: made now, with a card on it that says the whole prompt and
    /// what it'll run on, and begun when the person allows it (or at once, where they let Muse run
    /// Trek and nothing in it needs them).
    pub(super) fn muse_start(
        &mut self,
        project: &str,
        prompt: &str,
        asked: &Runs,
        request: &str,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<Asked, String> {
        let (name, path) = self.muse_project(project)?;
        self.muse_room()?;
        // Those waiting for a yes count, to begin or to go on, as all of them could at once, and
        // those that go on by themselves when a limit resets.
        let at_work = (self.threads.iter())
            .filter(|t| t.from_muse && t.side_of.is_none())
            .filter(|t| {
                self.muse_busy(&t.id)
                    || self.thread_state(&t.id) == ThreadState::NeedsApproval
                    || t.paused.as_ref().is_some_and(|p| p.resume)
            })
            .count();
        if at_work >= MAX_WORKING {
            return Err(format!(
                "Nothing was started: {at_work} threads from Muse are still working or waiting for an answer, the most Trek allows at once."
            ));
        }
        // With the model it'll start on, so the card says it.
        let mut prefs = self.with_opencode_model(self.muse_prefs(&path, asked)?);
        let on: RunsOn = (prefs.agent.clone(), prefs.hand_holding);
        let project_id = (self.workspace_projects().into_iter())
            .find(|p| p.path == path)
            .map(|p| p.id.clone())
            .unwrap_or_default();
        let (reply, _) = plain();
        let class = self.muse_class(&tr::HostRequest::NewThread {
            req: tr::NewThreadRequest {
                project_id,
                agent: on.0.key(),
                model: prefs.model.clone(),
                text: String::new(),
                worktree: prefs.worktree,
                effort: None,
                access: Some(access_of(on.1)),
                plan: prefs.plan,
                fast: false,
                images: vec![],
                files: vec![],
                study: None,
            },
            reply,
        });
        if class == Class::Never {
            return Err(self.muse_never());
        }
        let now = class <= Class::Everyday && self.muse_runs_trek();
        let pace = &mut self.bots.muse.pace;
        pace.may_ask(now_ms())?;
        pace.start(now_ms())?;
        if !now {
            pace.ask(now_ms())?;
        }
        let card = self.muse_start_card(&name, &prefs, prompt);
        let worktree = prefs.worktree;
        if !now {
            // Till the yes it's only a place for the card: nothing is made, and it has no more
            // than any thread of Muse's.
            prefs.worktree = false;
            prefs.hand_holding = Access::safe().level();
        }
        // As any thread's, so it's named the same way once its agent has answered.
        let title = trek_core::import_title(prompt);
        let thread = self
            .make_thread(
                Some(path.clone()),
                prefs,
                prompt,
                false,
                |t| {
                    t.title = title.clone();
                    // Before anything of it runs: this is what holds it to the safe access.
                    t.from_muse = true;
                },
                cx,
            )
            .map_err(|_| "Trek couldn't make the thread.".to_string())?;
        let state = if now { Asked::Done } else { Asked::Waiting };
        let about = About {
            kind: Kind::Start,
            thread: thread.clone(),
            title,
            project: path.clone(),
            ..About::default()
        };
        self.muse_keep(request, what, about, state, cx);
        if now {
            self.send_to(&thread, control::from_muse(prompt), vec![], cx);
            self.muse_hold(&thread, request, on);
        } else {
            let act = Act::Start {
                project: path,
                prompt: prompt.into(),
                on,
                worktree,
                set: self.chosen_prefs_in(&Scope::Thread(thread.clone())),
            };
            self.muse_ask(
                &thread,
                said!("bot-muse-wants-start"),
                card,
                request,
                act,
                cx,
            );
        }
        Ok(state)
    }

    /// All a yes lets through, then the whole prompt.
    fn muse_start_card(&self, project: &str, prefs: &Prefs, prompt: &str) -> trek_i18n::Said {
        let agent = prefs.agent.display_name();
        let model = (prefs.model.as_ref())
            .map(|id| {
                let all = self.models_for(&prefs.agent);
                let label = all.into_iter().find(|m| m.id == *id).map(|m| m.name);
                format!(" ({})", label.unwrap_or_else(|| id.clone()))
            })
            .unwrap_or_default();

        let mut card = vec![
            said!("bot-muse-card-project", project = project),
            said!("bot-muse-card-agent", agent = format!("{agent}{model}")),
            match prefs.hand_holding {
                HandHolding::Supervised => access_line(prefs.hand_holding),
                level => said!("bot-muse-card-access-more", level = level_name(level)),
            },
            said!("bot-muse-card-effort", effort = effort_name(prefs.effort)),
        ];
        if prefs.plan {
            card.push(said!("bot-muse-card-plan"));
        }
        if prefs.worktree {
            card.push(said!("bot-muse-card-worktree"));
        }
        lines(&card).and("\n\n", prompt)
    }

    /// Send `message` to a thread of the person's or of Muse's own: at once where the person lets
    /// Muse run Trek and it can lead to nothing unasked, or said so for an hour. Else a card.
    pub(super) fn muse_send(
        &mut self,
        id: &str,
        message: &str,
        request: &str,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<Asked, String> {
        let (t, project) = self.muse_thread(id)?;
        let t = t.clone();
        (self.muse_can_message(&t)).map_err(|why| format!("Nothing was sent. {why}"))?;
        // What the agent may do with it unasked is part of what's being allowed.
        let on = self.muse_runs_on(&t);
        let class = self.muse_class(&Self::muse_message(id, message).0);
        if class == Class::Never {
            return Err(self.muse_never());
        }
        let told = self.muse_hour(id).is_some();
        let now = told || (class <= Class::Everyday && self.muse_runs_trek());
        if !now {
            self.muse_room()?;
        }
        let pace = &mut self.bots.muse.pace;
        pace.message(now_ms())?;
        let about = self.muse_concerning(Kind::Message, &t);
        if now {
            self.muse_put_in(id, message, request, on, class, cx)?;
            self.muse_keep(request, what, about, Asked::Done, cx);
            if let Some(bot) = self.muse_bot().map(|b| b.id.clone()) {
                let sent = said!("bot-log-muse-sent", name = named(&t.title, &project));
                let text = match told {
                    true => sent.and(" ", said!("bot-log-muse-hour")),
                    false => sent,
                };
                self.bot_note(&bot, text, false);
            }
            return Ok(Asked::Done);
        }
        self.bots.muse.pace.ask(now_ms())?;
        let detail = lines(&[
            said!("bot-muse-card-thread", name = one_line(&t.title, NAME)),
            self.muse_was_called(&t),
            said!("bot-muse-card-project", project = &project),
            self.muse_goes_on(&t),
        ])
        .and("\n\n", message);
        self.muse_keep(request, what, about, Asked::Waiting, cx);
        let act = Act::Send {
            message: message.into(),
            on,
        };
        self.muse_ask(id, said!("bot-muse-wants-send"), detail, request, act, cx);
        Ok(Asked::Waiting)
    }

    /// The message a phone would send, as Muse's.
    #[allow(clippy::type_complexity)]
    fn muse_message(
        id: &str,
        message: &str,
    ) -> (
        tr::HostRequest,
        oneshot::Receiver<tr::HostResult<Option<tr::Open>>>,
    ) {
        let (reply, rx) = oneshot::channel();
        let req = tr::SendRequest {
            thread_id: id.to_string(),
            text: control::from_muse(message),
            mode: Some(tr::SendMode::Queue),
            images: vec![],
            consult: None,
            files: vec![],
            shows_steers: false,
        };
        (tr::HostRequest::Send { req, reply }, rx)
    }

    fn muse_put_in(
        &mut self,
        id: &str,
        message: &str,
        request: &str,
        on: RunsOn,
        most: Class,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (req, mut rx) = Self::muse_message(id, message);
        self.muse_through(req, most, cx)?;
        if let Ok(Err(e)) = rx.try_recv() {
            return Err(format!("Nothing was sent. {}", sentence(&e.message)));
        }
        self.muse_hold(id, request, on);
        Ok(())
    }

    /// Why nothing may be put to `t`'s agent, nor let it do more, while it waits for the person:
    /// it could be taken for their answer. `who`: how it's called.
    fn muse_waits(&self, t: &Thread, who: &str) -> Result<(), String> {
        let up = (self.live.get(&t.id)).is_some_and(|l| !l.permissions.is_empty());
        if !up && self.thread_state(&t.id) != ThreadState::NeedsApproval {
            return Ok(());
        }
        let its = matches!(self.muse_waits_for(&t.id), Wait::Muse(_));
        let place = self.muse_place(its);
        Err(format!("{who} waits for an answer first, {place}."))
    }

    /// Why `t` takes no message now: what it was sent would answer something, or run later.
    fn muse_free(&self, t: &Thread, who: &str) -> Result<(), String> {
        self.muse_waits(t, who)?;
        // Held till it's done, it would run later, on a thread the person sees doing something
        // else by then.
        if self.muse_busy(&t.id) {
            return Err(format!(
                "{who} is still working. It takes a message once it has finished."
            ));
        }
        // So it would on one that's paused: hours later, when the limit resets.
        if self.held_back(&t.id) {
            return Err(format!("{who} is paused at its usage limit."));
        }
        Ok(())
    }

    /// Why `t` can't be sent a message now.
    fn muse_can_message(&self, t: &Thread) -> Result<(), String> {
        let agent = self.muse_runs_on(t).0;
        google::check(&agent, t.cwd.as_deref(), Driver::SendToThread)?;
        if self.held_for_muse(&t.id)
            && let Some(why) = Self::bot_refusal(&agent, t.cwd.as_deref())
        {
            return Err(why.into());
        }
        if super::worktree_missing(t) {
            return Err("That thread's folder is gone, so it can't go on.".into());
        }
        self.muse_free(t, "That thread").map_err(|why| {
            match t.paused.is_some() && why.ends_with("usage limit.") {
                true => {
                    format!("{why} change_thread can have it try again or go on when that resets.")
                }
                false => why,
            }
        })
    }

    /// The agent and access `t` goes on with, as a card says it.
    fn muse_goes_on(&self, t: &Thread) -> trek_i18n::Said {
        let (agent, level) = self.muse_runs_on(t);
        said!("bot-muse-card-agent", agent = agent.display_name()).and("\n", access_line(level))
    }

    /// What `t` was called before Muse changed that, so a card about it says which thread it is
    /// by a name the person gave it or saw it get.
    fn muse_was_called(&self, t: &Thread) -> trek_i18n::Said {
        let log = self.muse_bot().and_then(|b| self.bots.log(&b.id));
        let mut name = t.title.as_str();
        for l in log.iter().flat_map(|l| l.activity.iter().rev()) {
            if let (false, Some(Undo::Title { thread, was, to })) = (l.undone, &l.undo)
                && *thread == t.id
                && to == name
            {
                name = was;
            }
        }
        match name == t.title {
            true => trek_i18n::Said::default(),
            false => said!("bot-muse-card-renamed", name = quoted(name, NAME)),
        }
    }

    /// Stop a thread's turn: Muse's own at once, the person's when they say so or let Muse run
    /// Trek.
    pub(super) fn muse_stop(
        &mut self,
        id: &str,
        request: &str,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<Asked, String> {
        let (t, project) = self.muse_thread(id)?;
        let name = named(&t.title, &project);
        let detail = lines(&[
            said!("bot-muse-card-thread", name = one_line(&t.title, NAME)),
            self.muse_was_called(t),
        ]);
        let about = self.muse_concerning(Kind::Stop, t);
        if !self.muse_busy(id) {
            return Err("That thread isn't working, so there's nothing to stop.".into());
        }
        self.bots.muse.pace.stop(now_ms())?;
        let its_own = self.is_muse_thread(id) && self.muse_began(id);
        if its_own || self.muse_runs_trek() {
            self.muse_interrupt(id, cx)?;
            self.muse_keep(request, what, about, Asked::Done, cx);
            if !its_own && let Some(bot) = self.muse_bot().map(|b| b.id.clone()) {
                self.bot_note(&bot, said!("bot-log-muse-stopped", name = name), false);
            }
            return Ok(Asked::Done);
        }
        self.muse_room()?;
        self.bots.muse.pace.ask(now_ms())?;
        self.muse_keep(request, what, about, Asked::Waiting, cx);
        let turn = self.live.get(id).and_then(|l| l.turn_started);
        let act = Act::Stop { turn };
        self.muse_ask(id, said!("bot-muse-wants-stop"), detail, request, act, cx);
        Ok(Asked::Waiting)
    }

    fn muse_interrupt(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let (reply, _) = plain();
        let thread_id = id.to_string();
        let req = tr::HostRequest::Interrupt { thread_id, reply };
        self.muse_through(req, Class::Everyday, cx)
    }

    /// Room for one more on the person's plate.
    fn muse_room(&self) -> Result<(), String> {
        match self.muse_control().map_or(0, Control::waiting) {
            n if n >= MAX_WAITING => Err(format!(
                "Nothing was asked: {n} requests from Muse wait for a yes or a no already, {}.",
                self.muse_place(true)
            )),
            _ => Ok(()),
        }
    }

    fn muse_keep(
        &mut self,
        request: &str,
        what: &str,
        about: About,
        state: Asked,
        cx: &mut Context<Self>,
    ) {
        self.muse_change(|c| c.keep(request, what.into(), about, state, now_ms()), cx);
    }

    fn muse_concerning(&self, kind: Kind, t: &Thread) -> About {
        About {
            kind,
            thread: t.id.clone(),
            title: t.title.clone(),
            project: self.project_dir(t).unwrap_or_default(),
            ..About::default()
        }
    }

    // ---------- everything else it wants ----------

    /// Anything but a start, a message and a stop: Trek first looks at what it would do, then does
    /// it or asks.
    pub(super) fn muse_want(
        &mut self,
        want: &Want,
        request: &str,
        what: &str,
        label: &trek_i18n::Said,
        cx: &mut Context<Self>,
    ) -> Said {
        self.bots.muse.preparing.insert(request.to_string());
        let (tx, rx) = async_channel::bounded(1);
        let (want, request) = (want.clone(), request.to_string());
        let (what, label) = (what.to_string(), label.clone());
        cx.spawn(async move |this, cx| {
            let found = find_out(&this, cx, &want).await;
            let _ = this.update(cx, |ws, cx| {
                // Turned off while it was looking: that's what it's told.
                let still = ws.bots.muse.preparing.remove(&request);
                let done = match still {
                    true => found.and_then(|f| ws.muse_put(want, &f, &request, &what, cx)),
                    false => Err("Muse was turned off in Trek, so nothing was done.".into()),
                };
                if let Err(why) = &done
                    && let Some(bot) = ws.muse_bot().map(|b| b.id.clone())
                {
                    let note = said!("bot-log-muse-refused", what = &label, why = why);
                    ws.bot_note_minor(&bot, note, true);
                }
                cx.notify();
                let _ = tx.try_send(ws.muse_said(done, &request));
            });
        })
        .detach();
        Said::Soon(rx, Ok(PREPARING.into()))
    }

    /// Do what Muse wants, or put it to the person.
    fn muse_put(
        &mut self,
        want: Want,
        found: &Found,
        request: &str,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<Asked, String> {
        self.muse_may_act()?;
        let deed = self.muse_deed(&want, found)?;
        let class = self.muse_class_of(&deed.step).max(floor(&want));
        if class == Class::Never {
            return Err(self.muse_never());
        }
        let about = About {
            kind: Kind::Change,
            thread: deed.thread.clone().unwrap_or_default(),
            title: String::new(),
            project: deed.project.clone(),
            what: deed.words.what(),
            came: String::new(),
        };
        if class <= Class::Everyday && self.muse_runs_trek() {
            self.bots.muse.pace.change(now_ms())?;
            self.muse_keep(request, what, about, Asked::Doing, cx);
            self.muse_go(deed, None, request, class, cx);
            return Ok(Asked::Doing);
        }
        self.muse_room()?;
        self.bots.muse.pace.ask(now_ms())?;
        let on = self.muse_card_place(&deed, cx)?;
        let about = About {
            thread: on.clone(),
            ..about
        };
        self.muse_keep(request, what, about, Asked::Waiting, cx);
        let (title, detail) = (deed.words.wants.clone(), deed.card.clone());
        self.muse_ask(
            &on,
            title,
            detail,
            request,
            Act::Do(want, Box::new(deed)),
            cx,
        );
        Ok(Asked::Waiting)
    }

    fn muse_class_of(&self, step: &Step) -> Class {
        match step {
            Step::Tell { bot, .. } => match self.bot(bot) {
                Some(b) => message_to_bot(self.muse_bot_facts(b)),
                None => Class::Never,
            },
            _ => (step.clone().request(&[])).map_or(Class::Never, |(req, _)| self.muse_class(&req)),
        }
    }

    /// What the policy has to know of a bot before a message to it.
    pub(super) fn muse_bot_facts(&self, bot: &Bot) -> Facts {
        use trek_core::permission_rules::RuleAction;
        let access = bot_access(bot);
        let above = access.level() != HandHolding::Supervised;
        // One on another service takes what it's told out of this computer.
        let held =
            (bot.trek.as_ref()).is_some_and(|t| Self::muse_reads_held(&self.muse_bot_runs(t)));
        // It reads what it's connected to, and does what the person always allows, unasked.
        let given = !access.connections.is_empty() || !access.rules.is_empty();
        let allows =
            (self.settings.permissions.rules.iter()).any(|r| r.action == RuleAction::Allow);
        Facts {
            unasked: above || !held || given || allows,
            above,
            muse: bot.platform == Platform::Muse,
        }
    }

    /// The conversation a bot of Trek's goes on in, as [`Self::bot_send`] picks it: none that a
    /// chat app has with someone.
    fn muse_bot_thread(&self, bot: &bots::TrekBot) -> Option<&Thread> {
        let chats = self.chat_threads();
        (bot.threads.iter().rev())
            .filter(|t| !chats.contains(*t))
            .find_map(|t| self.thread(t))
    }

    /// The agent a bot of Trek's takes its next message on.
    fn muse_bot_runs(&self, bot: &bots::TrekBot) -> AgentId {
        match (&bot.agent, self.muse_bot_thread(bot)) {
            // Its own, or none at all while that isn't ready.
            (None, Some(t)) => t.agent.clone(),
            _ => self.bot_agent(bot),
        }
    }

    /// Where the card for `deed` goes: on the thread it's about, or on one made for it when that
    /// has an answer to wait for already, or there's none.
    fn muse_card_place(&mut self, deed: &Deed, cx: &mut Context<Self>) -> Result<String, String> {
        if let Some(id) = &deed.thread
            && self.thread_state(id) != ThreadState::NeedsApproval
            && self.live.get(id).is_none_or(|l| l.permissions.is_empty())
        {
            return Ok(id.clone());
        }
        let mut prefs = self.draft_prefs.clone();
        (prefs.worktree, prefs.plan) = (false, false);
        prefs.hand_holding = Access::safe().level();
        let title = one_line(&deed.words.does, 80);
        self.make_thread(
            None,
            prefs,
            &title,
            false,
            |t| {
                t.title = title.clone();
                t.from_muse = true;
            },
            cx,
        )
        .map_err(|_| "Trek couldn't put up a card for it.".into())
    }

    /// The yes came for `deed`: look again, and do it if it's still what the card said.
    fn muse_redo(
        &mut self,
        want: Want,
        deed: Deed,
        card: String,
        request: &str,
        cx: &mut Context<Self>,
    ) {
        self.muse_settle(request, Asked::Doing, cx);
        let request = request.to_string();
        cx.spawn(async move |this, cx| {
            let found = find_out(&this, cx, &want).await;
            let _ = this.update(cx, |ws, cx| {
                let again = (ws.muse_may_act())
                    .and(found)
                    .and_then(|f| ws.muse_deed(&want, &f));
                let why = match again {
                    Ok(again)
                        if (&again.step, &again.card, &again.words)
                            == (&deed.step, &deed.card, &deed.words) =>
                    {
                        return ws.muse_go(again, Some(card), &request, Class::Tap, cx);
                    }
                    Ok(_) => "What the card said had changed by then.".to_string(),
                    Err(why) => why,
                };
                ws.muse_went(&deed, Some(card), &request, Asked::Changed, Err(why), cx);
            });
        })
        .detach();
    }

    /// Do `deed`. `card`: the thread its card was on, when the person said yes to one.
    fn muse_go(
        &mut self,
        deed: Deed,
        card: Option<String>,
        request: &str,
        most: Class,
        cx: &mut Context<Self>,
    ) {
        let request = request.to_string();
        if let Step::Tell { bot, message } = &deed.step {
            let class = self.muse_class_of(&deed.step);
            let done = match (class > most, self.bot_cant_take(bot, false)) {
                (true, _) => Err("That needs a yes in Trek first.".into()),
                (_, Some(why)) => Err(why.into()),
                (false, None) => {
                    self.bot_send(bot, None, control::from_muse(message), vec![], cx);
                    Ok(Came::default())
                }
            };
            return self.muse_went(&deed, card, &request, Asked::Failed, done, cx);
        }
        // Where a sign-in it leads to opens: in Trek, for who said yes to it.
        if let Step::Fill {
            add: true, name, ..
        }
        | Step::Connection(tr::ConnectionActionRequest::SignIn { name }) = &deed.step
        {
            super::mcp::sign_in_for_muse(name);
        }
        // Known for whose it is before it's a project anything can start in.
        let cloned = match &deed.step {
            Step::Clone(req) => crate::remote::machines::clone_folder(&req.folder),
            _ => None,
        };
        let cloned = cloned.filter(|at| self.muse_cloned(at, cx));
        let references = deed.step.references();
        let account = self.settings.secrets.one_password_account.clone();
        let event = audit::Event {
            agent: "Muse".into(),
            references: references.iter().map(|r| r.text.clone()).collect(),
            mode: "connection".into(),
            command: deed.words.does.to_string(),
            by: format!("{} (this computer)", crate::remote::computer_name()),
            ..Default::default()
        };
        cx.spawn(async move |this, cx| {
            let keys = match references.is_empty() {
                true => Ok(vec![]),
                false => keys(references, account, event).await,
            };
            let came = match keys {
                Err(why) => Err(why),
                Ok(keys) => {
                    let Some((req, coming)) = deed.step.clone().request(&keys) else {
                        return;
                    };
                    drop(keys);
                    let sent = this.update(cx, |ws, cx| ws.muse_through(req, most, cx));
                    match sent {
                        Ok(Ok(())) => match (coming.await, &deed.step) {
                            (
                                Ok(came),
                                Step::Fill {
                                    add: true, name, ..
                                },
                            ) => added(&this, cx, name).await.map(|()| came),
                            (came, _) => came,
                        },
                        Ok(Err(why)) => Err(why),
                        Err(_) => Err(CLOSING.into()),
                    }
                }
            };
            let _ = this.update(cx, |ws, cx| {
                if let Some(at) = cloned.filter(|_| came.is_err()) {
                    ws.muse_change(|c| c.cloned.retain(|p| *p != at), cx);
                }
                // Given or not, the person's own answer is theirs.
                if let Step::Answer(req) = &deed.step {
                    ws.muse_answers(&req.thread_id, None);
                }
                ws.muse_went(&deed, card, &request, Asked::Failed, came, cx)
            });
        })
        .detach();
    }

    /// `at` is about to be cloned for Muse. Whether that's news.
    pub fn muse_cloned(&mut self, at: &Path, cx: &mut Context<Self>) -> bool {
        if self
            .muse_control()
            .is_some_and(|c| c.cloned.iter().any(|p| p == at))
        {
            return false;
        }
        self.muse_change(|c| c.cloned.push(at.to_path_buf()), cx);
        true
    }

    /// `deed` is done, or (`Err`) it isn't: kept, noted with what puts it back, and told to
    /// whoever waits. `not`: how it stands when it isn't.
    fn muse_went(
        &mut self,
        deed: &Deed,
        card: Option<String>,
        request: &str,
        not: Asked,
        came: Result<Came, String>,
        cx: &mut Context<Self>,
    ) {
        let bot = self.muse_bot().map(|b| b.id.clone());
        match came {
            Ok(came) => {
                let text = came.text.unwrap_or_else(|| deed.words.did.to_string());
                let undo = match (came.undo, &deed.undo) {
                    // What a note said is the deed's, and how it was left is the answer's.
                    (Some(Undo::Note { id, modified, .. }), Some(Undo::Note { was, .. })) => {
                        Some(Undo::Note {
                            id,
                            was: was.clone(),
                            modified,
                        })
                    }
                    (Some(undo), _) => Some(undo),
                    (None, undo) => undo.clone(),
                };
                if let Some(bot) = bot {
                    let did = deed.words.did.clone();
                    let note = match card.is_some() {
                        true => did.and(" ", said!("bot-log-muse-with-yes")),
                        false => did,
                    };
                    self.bot_note_change(&bot, note, undo);
                }
                self.muse_came(request, Asked::Done, text, cx);
            }
            Err(why) => {
                if let Some(bot) = bot {
                    let what = &deed.words.does;
                    let note = said!("bot-log-muse-not-done", what = what, why = &why);
                    self.bot_note(&bot, note, true);
                }
                self.muse_came(request, not, why, cx);
            }
        }
        if let Some(card) = card.filter(|c| deed.thread.as_ref() != Some(c)) {
            self.muse_drop_empty(&card, cx);
        }
        self.muse_tell(request);
        cx.notify();
    }

    /// Whoever waits on `request` hears.
    fn muse_tell(&mut self, request: &str) {
        for w in self.bots.muse.waiting.remove(request).unwrap_or_default() {
            let _ = w.try_send(());
        }
    }

    // ---------- what it would be ----------

    fn muse_target(&self, place: &Place) -> Result<tr::GitTarget, String> {
        Ok(match place {
            Place::Thread(id) => {
                self.muse_thread(id)?;
                tr::GitTarget {
                    thread_id: Some(id.clone()),
                    project_id: None,
                }
            }
            Place::Project(name) => {
                let path = self.muse_project(name)?.1;
                let id = (self.workspace_projects().into_iter()).find(|p| p.path == path);
                tr::GitTarget {
                    thread_id: None,
                    project_id: Some(id.ok_or("That project isn't in Trek any more.")?.id.clone()),
                }
            }
        })
    }

    /// The folder of `place`, and whether it's a thread's own worktree.
    fn muse_folder(&self, place: &Place) -> Result<(PathBuf, bool), String> {
        match place {
            Place::Thread(id) => {
                let t = self.muse_thread(id)?.0;
                let at = t.cwd.clone().ok_or("That thread has no folder.")?;
                Ok((at, t.worktree.is_some()))
            }
            Place::Project(name) => Ok((self.muse_project(name)?.1, false)),
        }
    }

    /// What `want` comes to here and now. Why it can't be done, for Muse.
    fn muse_deed(&self, want: &Want, found: &Found) -> Result<Deed, String> {
        let mut deed = self.muse_deed_itself(want, found)?;
        // A thread renamed by Muse is one the person may know by the name it had.
        if let Some(t) = deed.thread.as_deref().and_then(|id| self.thread(id)) {
            deed.card = lines(&[self.muse_was_called(t), deed.card]);
        }
        Ok(deed)
    }

    fn muse_deed_itself(&self, want: &Want, found: &Found) -> Result<Deed, String> {
        match want {
            Want::Change { thread, change } => self.muse_change_deed(thread, change),
            Want::Thread { thread, act } => self.muse_thread_deed(thread, act, found),
            Want::Access { thread, level } => self.muse_access_deed(thread.as_deref(), *level),
            Want::Answer { thread, answer } => self.muse_answer_deed(thread, answer),
            Want::Git { place, act } => self.muse_git_deed(place, act, found),
            Want::Setting(s) => self.muse_setting_deed(s),
            Want::Note { of, text } => self.muse_note_deed(of.as_ref(), text, found),
            Want::TurnOff(Off::Bot(name))
            | Want::Bot(BotAct::Resume(name) | BotAct::Remove(name)) => {
                self.muse_bot_deed(name, want)
            }
            Want::Bot(BotAct::Hire(h)) => self.muse_hire_deed(h),
            Want::TurnOff(Off::Staff) => self.muse_pause_staff_deed(),
            Want::Staff(act) => self.muse_staff_deed(act),
            Want::Tell { bot, message } => self.muse_tell_deed(bot, message),
            Want::TurnOff(Off::Connection(name)) => {
                let (name, title) = self.muse_connection(name)?;
                if !(self.settings.tools.mcp_servers.iter()).any(|s| s.name == name && s.enabled) {
                    return Err(format!("{title} is off already."));
                }
                let req = tr::ConnectionActionRequest::SetOn {
                    name: name.clone(),
                    on: false,
                };
                Ok(Deed {
                    undo: Some(Undo::Connection { name }),
                    ..Deed::of_trek(
                        Step::Connection(req),
                        words(|how| said!("bot-deed-connection-off", how = how, name = &title)),
                    )
                })
            }
            Want::Connection { name, act } => self.muse_connect_deed(name, act),
            Want::Trek(act) => self.muse_trek_deed(act, found),
            Want::Start { .. } | Want::Send { .. } | Want::Stop { .. } => {
                Err("Trek has no such tool.".into())
            }
        }
    }

    /// A deed of `step` about `t`.
    fn muse_deed_of(&self, t: &Thread, step: Step, words: Words) -> Deed {
        Deed {
            step,
            words,
            card: trek_i18n::Said::default(),
            undo: None,
            thread: Some(t.id.clone()),
            project: self.project_dir(t).unwrap_or_default(),
        }
    }

    fn muse_change_deed(&self, id: &str, change: &Change) -> Result<Deed, String> {
        use tr::ThreadAction as A;
        let (t, project) = self.muse_thread(id)?;
        let name = named(&t.title, &project);
        let thread = id.to_string();
        let already = |how: &str| Err(format!("{name} is {how} already."));
        let shelf = || {
            Some(Undo::Shelf {
                thread: thread.clone(),
                settled_at: t.settled_at,
                snoozed_until: t.snoozed_until,
                pinned_at: t.pinned_at,
                branch: t.branch.clone(),
            })
        };
        let pause = || {
            t.paused
                .as_ref()
                .ok_or_else(|| format!("{name} isn't paused at a usage limit."))
        };
        let pinned = t.pinned_at.is_some();
        let (action, words, undo) = match change {
            Change::Rename(title) => (
                A::Rename {
                    title: title.clone(),
                },
                words(|how| {
                    said!(
                        "bot-deed-rename",
                        how = how,
                        name = &name,
                        to = quoted(title, NAME)
                    )
                }),
                Some(Undo::Title {
                    thread: thread.clone(),
                    was: t.title.clone(),
                    to: title.clone(),
                }),
            ),
            Change::Pin if pinned => return already("pinned"),
            Change::Unpin if !pinned => return Err(format!("{name} isn't pinned.")),
            Change::Pin | Change::Unpin => {
                let (action, words) = match pinned {
                    true => (
                        A::Unpin,
                        words(|how| said!("bot-deed-unpin", how = how, name = &name)),
                    ),
                    false => (
                        A::Pin,
                        words(|how| said!("bot-deed-pin", how = how, name = &name)),
                    ),
                };
                (
                    action,
                    words,
                    Some(Undo::Pin {
                        thread: thread.clone(),
                        was: pinned,
                    }),
                )
            }
            Change::Settle if t.settled_at.is_some() => return already("settled"),
            Change::Settle => (
                A::Settle,
                words(|how| said!("bot-deed-settle", how = how, name = &name)),
                shelf(),
            ),
            Change::Unsettle if t.settled_at.is_none() => {
                return Err(format!("{name} isn't settled."));
            }
            Change::Unsettle => (
                A::Unsettle,
                words(|how| said!("bot-deed-unsettle", how = how, name = &name)),
                shelf(),
            ),
            // Its agent would stop and what waits in it go, which no Undo brings back.
            Change::Archive if self.muse_busy(id) => {
                return Err(format!("{name} is still working. Stop it first."));
            }
            Change::Archive
                if !self.remote_queued(t).is_empty() || !self.remote_background(t).is_empty() =>
            {
                return Err(format!(
                    "{name} has messages waiting or work in its background, which would go. It's archived in Trek."
                ));
            }
            Change::Archive => (
                A::Archive,
                words(|how| said!("bot-deed-archive", how = how, name = &name)),
                Some(Undo::Unarchive {
                    thread: thread.clone(),
                }),
            ),
            Change::Snooze(to) => {
                use tr::SnoozePreset as P;
                let preset = |p| A::Snooze {
                    until: None,
                    preset: Some(p),
                };
                let mut time = trek_i18n::Said::default();
                let (action, until) = match to {
                    Snooze::Hour => (preset(P::Hour), "hour"),
                    Snooze::ThreeHours => (preset(P::ThreeHours), "hours"),
                    Snooze::Tomorrow => (preset(P::Tomorrow), "tomorrow"),
                    Snooze::NextWeek => (preset(P::NextWeek), "week"),
                    Snooze::Reset => {
                        pause()?;
                        (A::SnoozeUntilReset, "reset")
                    }
                    Snooze::Until(at) => {
                        time = when(*at)?;
                        let action = A::Snooze {
                            until: Some(*at),
                            preset: None,
                        };
                        (action, "time")
                    }
                };
                (
                    action,
                    words(|how| {
                        said!(
                            "bot-deed-snooze",
                            how = how,
                            name = &name,
                            until = until,
                            time = &time
                        )
                    }),
                    shelf(),
                )
            }
            Change::Wake if t.snoozed_until.is_none_or(|at| at <= now_ms()) => {
                return Err(format!("{name} isn't snoozed."));
            }
            Change::Wake => (
                A::Wake,
                words(|how| said!("bot-deed-wake", how = how, name = &name)),
                shelf(),
            ),
            Change::ResumeAtReset | Change::CancelResume => {
                let p = pause()?;
                let was = p.resume;
                let on = matches!(change, Change::ResumeAtReset);
                // They'd go back to the composer, and Undo wouldn't send them again.
                if !on && !p.queued.is_empty() {
                    return Err(format!(
                        "Messages wait for {name}'s limit to reset, so it's changed only in Trek."
                    ));
                }
                if was == on {
                    return already(match on {
                        true => "set to go on when its limit resets",
                        false => "set to wait",
                    });
                }
                let undo = Some(Undo::AtReset {
                    thread: thread.clone(),
                    was,
                });
                if on {
                    self.muse_waits(t, &name)?;
                }
                match on {
                    true => (
                        A::ResumeAtReset,
                        words(|how| said!("bot-deed-at-reset", how = how, name = &name)),
                        undo,
                    ),
                    false => (
                        A::CancelResume,
                        words(|how| said!("bot-deed-not-at-reset", how = how, name = &name)),
                        undo,
                    ),
                }
            }
            Change::TryAgain => {
                pause()?;
                self.muse_waits(t, &name)?;
                (
                    A::TryAgain,
                    words(|how| said!("bot-deed-try-again", how = how, name = &name)),
                    None,
                )
            }
            Change::Resume if !self.interrupted_offer(id).is_some_and(|o| o.open()) => {
                return Err(format!(
                    "{name} wasn't cut off, so there's nothing to resume. send_message gives it more to do."
                ));
            }
            Change::Resume => {
                self.muse_waits(t, &name)?;
                (
                    A::ResumeInterrupted,
                    words(|how| said!("bot-deed-resume", how = how, name = &name)),
                    None,
                )
            }
            Change::Compact => {
                self.muse_free(t, &name)?;
                (
                    A::Compact,
                    words(|how| said!("bot-deed-compact", how = how, name = &name)),
                    None,
                )
            }
            Change::Unqueue(n) => return self.muse_unqueue_deed(t, &name, *n),
            Change::Agent(_) | Change::Model(_) | Change::Effort(_) | Change::Plan(_) => {
                return self.muse_runs_deed(t, &name, change);
            }
        };
        let step = Step::Thread(tr::ThreadActionRequest {
            thread_id: thread.clone(),
            action,
        });
        Ok(Deed {
            undo,
            ..self.muse_deed_of(t, step, words)
        })
    }

    fn muse_unqueue_deed(
        &self,
        t: &Thread,
        name: &trek_i18n::Said,
        n: u32,
    ) -> Result<Deed, String> {
        let all = self.remote_queued(t);
        let at = n as usize - 1;
        let q = all.get(at).ok_or_else(|| match all.len() {
            0 => format!("Nothing waits in {name}'s queue."),
            n => format!(
                "{} in {name}'s queue.",
                count(n, "message waits", "messages wait")
            ),
        })?;
        if q.images > 0 {
            return Err(
                "That message has pictures, which Undo couldn't bring back: it's removed in Trek."
                    .into(),
            );
        }
        // Those that wait for a limit come after those that wait for the turn, counted anew.
        let before = all.iter().take(at).filter(|b| b.reset == q.reset).count();
        let said = said_by_muse(&q.text).unwrap_or_else(|| q.text.clone());
        let step = Step::Queue(tr::QueueActionRequest {
            thread_id: t.id.clone(),
            index: before as u32,
            reset: q.reset,
            text: q.text.clone(),
            action: tr::QueueAction::Remove,
        });
        let words = words(|how| said!("bot-deed-unqueue", how = how, name = name));
        Ok(Deed {
            card: said.into(),
            ..self.muse_deed_of(t, step, words)
        })
    }

    /// What `t`'s composer has now, for a request that changes one thing of it: what's picked
    /// there for its next message stays picked.
    fn muse_picks(&self, t: &Thread) -> tr::PrefsRequest {
        let mut req = tr::PrefsRequest {
            thread_id: t.id.clone(),
            hold: true,
            ..Default::default()
        };
        if self.pending_switch(&t.id).is_some() {
            let (agent, model, effort) = self.muse_runs_next(t);
            req.agent = Some(agent.key());
            req.model = model;
            req.effort = Some(effort.as_str().to_string());
        }
        req
    }

    fn muse_runs_deed(
        &self,
        t: &Thread,
        name: &trek_i18n::Said,
        change: &Change,
    ) -> Result<Deed, String> {
        self.muse_waits(t, name)?;
        // What it would be switched on has no account in it: the one they picked would be lost.
        let other_account = |p: &super::switching::PendingSwitch| {
            p.account != t.account && (p.account.is_some() || p.agent == t.agent)
        };
        if self.pending_switch(&t.id).is_some_and(other_account) {
            return Err(format!(
                "The user has picked another account for {name}'s next message, so it's changed only in Trek."
            ));
        }
        let (agent, model, effort) = self.muse_runs_next(t);
        let plan = self.live.get(&t.id).is_some_and(|l| l.plan);
        let mut req = self.muse_picks(t);
        let words = match change {
            Change::Agent(to) => {
                let to = self.muse_agent(to)?;
                if to == agent {
                    return Err(format!("{name} is on {} already.", to.display_name()));
                }
                if let Some(why) = self.held_from(&t.id, &to) {
                    return Err(why);
                }
                google::check(&to, t.cwd.as_deref(), Driver::SendToThread)?;
                // Nothing of a switch that waits goes with it: its model and effort were picked for
                // the agent it was to.
                (req.agent, req.model, req.effort) = (Some(to.key()), None, None);
                let agent = to.display_name();
                words(|how| said!("bot-deed-agent", how = how, name = name, agent = &agent))
            }
            Change::Model(to) => {
                let (id, _) = self.muse_model(&agent, to)?;
                let label = (self.models_for(&agent).into_iter())
                    .find(|m| m.id == id)
                    .map_or_else(|| id.clone(), |m| m.name);
                if model.as_ref() == Some(&id) {
                    return Err(format!("{name} is on {label} already."));
                }
                req.model = Some(id);
                words(|how| said!("bot-deed-model", how = how, name = name, model = &label))
            }
            Change::Effort(to) => {
                let models = self.models_for(&agent);
                let takes_only = (models.iter())
                    .find(|m| model.as_ref() == Some(&m.id))
                    .map(|m| m.efforts.clone())
                    .filter(|e| !e.is_empty() && !e.contains(to));
                if let Some(efforts) = takes_only {
                    return Err(takes(&efforts, *to));
                }
                if effort == *to {
                    return Err(format!("{name} is at {} effort already.", to.as_str()));
                }
                req.effort = Some(to.as_str().to_string());
                let effort = said!("bot-muse-effort", effort = to.as_str());
                words(|how| said!("bot-deed-effort", how = how, name = name, effort = &effort))
            }
            Change::Plan(on) => {
                if plan == *on {
                    let is = if *on { "in" } else { "out of" };
                    return Err(format!("{name} is {is} plan mode already."));
                }
                req.plan = Some(*on);
                match on {
                    true => words(|how| said!("bot-deed-plan-on", how = how, name = name)),
                    false => words(|how| said!("bot-deed-plan-off", how = how, name = name)),
                }
            }
            _ => return Err("Trek has no such tool.".into()),
        };
        Ok(Deed {
            undo: Some(Undo::Runs {
                thread: t.id.clone(),
                agent: agent.key(),
                model,
                effort,
                plan,
            }),
            ..self.muse_deed_of(t, Step::Prefs(req), words)
        })
    }

    fn muse_thread_deed(&self, id: &str, act: &ThreadAct, found: &Found) -> Result<Deed, String> {
        use tr::ThreadAction as A;
        let (t, project) = self.muse_thread(id)?;
        let name = named(&t.title, &project);
        let row = || self.remote_summary(t, now_ms());
        let action = |action| {
            Step::Thread(tr::ThreadActionRequest {
                thread_id: id.to_string(),
                action,
            })
        };
        let turn = |action| {
            let live = self.live.get(id);
            let at = live.and_then(|l| l.items.iter().rposition(ends_turn));
            at.map(|at| {
                Step::Turn(tr::TurnActionRequest {
                    thread_id: id.to_string(),
                    item_id: format!("i{at}"),
                    action,
                    model: None,
                    restore_files: true,
                })
            })
            .ok_or_else(|| format!("{name} has no finished turn yet."))
        };
        // What the last turn was asked, so it's known by more than being the last.
        let asked = || {
            let live = self.live.get(id);
            let text = live.and_then(|l| {
                l.items.iter().rev().find_map(|i| match i {
                    Item::User {
                        text, aside: false, ..
                    } => Some(said_by_muse(text).unwrap_or_else(|| text.clone())),
                    _ => None,
                })
            });
            (text.map(|t| said!("bot-muse-card-turn", text = quoted(&t, 400)))).unwrap_or_default()
        };
        let busy = || match self.muse_busy(id) {
            true => Err(format!("{name} is still working. Stop it first.")),
            false => Ok(()),
        };
        // Where its agent goes on, what it's on and may do is part of what's allowed.
        let on = self.muse_goes_on(t);
        let (step, words, card) = match act {
            ThreadAct::Delete => {
                busy()?;
                let loses = found
                    .loses
                    .clone()
                    .ok_or("Trek couldn't see what that would delete.")?;
                (
                    action(A::Delete { confirmed: true }),
                    words(|how| said!("bot-deed-delete", how = how, name = &name)),
                    loses.into(),
                )
            }
            ThreadAct::UndoTurn => {
                busy()?;
                self.muse_waits(t, &name)?;
                (
                    turn(tr::TurnAction::Undo)?,
                    words(|how| said!("bot-deed-undo-turn", how = how, name = &name)),
                    lines(&[asked(), said!("bot-muse-card-files-back")]),
                )
            }
            ThreadAct::RetryTurn => {
                busy()?;
                self.muse_waits(t, &name)?;
                (
                    turn(tr::TurnAction::Retry)?,
                    words(|how| said!("bot-deed-retry-turn", how = how, name = &name)),
                    lines(&[on, asked(), said!("bot-muse-card-files-again")]),
                )
            }
            ThreadAct::Fork => (
                turn(tr::TurnAction::Fork)?,
                words(|how| said!("bot-deed-fork", how = how, name = &name)),
                trek_i18n::Said::default(),
            ),
            ThreadAct::StopBackground(task) => {
                let all = self.remote_background(t);
                let b = (all.iter().find(|b| b.id == *task))
                    .ok_or("That isn't running in the background any more.")?;
                (
                    Step::Background {
                        thread: id.to_string(),
                        task: task.clone(),
                    },
                    words(|how| said!("bot-deed-stop-background", how = how, name = &name)),
                    (&b.title).into(),
                )
            }
            ThreadAct::StopSubAgent(item) => {
                let all = row().sub_agents;
                let is = |a: &&tr::SubAgent| {
                    [&a.call_id, &a.thread_id]
                        .into_iter()
                        .flatten()
                        .any(|i| i == item)
                };
                let a = (all.iter().find(is)).ok_or("That sub-agent isn't at work any more.")?;
                let step = match (&a.call_id, &a.thread_id) {
                    (Some(call), _) => Step::SubAgent(tr::SubAgentActionRequest {
                        thread_id: id.to_string(),
                        call_id: call.clone(),
                        action: tr::SubAgentAction::Stop,
                        text: None,
                    }),
                    (None, Some(thread)) => Step::Interrupt(thread.clone()),
                    (None, None) => return Err("That sub-agent isn't at work any more.".into()),
                };
                (
                    step,
                    words(|how| said!("bot-deed-stop-sub-agent", how = how, name = &name)),
                    (&a.title).into(),
                )
            }
            ThreadAct::SendFailedChecks => {
                self.muse_can_message(t)?;
                let failing = row()
                    .checks
                    .ok_or("No check of its pull request is failing now.")?;
                (
                    action(A::SendFailedChecks),
                    words(|how| said!("bot-deed-send-checks", how = how, name = &name)),
                    lines(&[
                        on,
                        said!(
                            "bot-muse-card-failing",
                            checks = one_line(&failing.failing.join(", "), 400)
                        ),
                    ]),
                )
            }
            ThreadAct::ContinueOnOtherAccount => {
                self.muse_waits(t, &name)?;
                let next = (self.next_account(id))
                    .filter(|_| t.paused.is_some())
                    .ok_or("It isn't paused, or no other account of its agent has room now.")?;
                (
                    action(A::ContinueOnAccount { account: next.id }),
                    words(|how| said!("bot-deed-other-account", how = how, name = &name)),
                    lines(&[on, said!("bot-muse-card-account", account = &next.label)]),
                )
            }
        };
        Ok(Deed {
            card,
            ..self.muse_deed_of(t, step, words)
        })
    }

    fn muse_access_deed(&self, id: Option<&str>, level: HandHolding) -> Result<Deed, String> {
        if level == HandHolding::FullAccess && !self.settings.permissions.full_access_unlocked {
            return Err(self.muse_full_access_locked());
        }
        let Some(id) = id else {
            let was = self.settings.general.hand_holding;
            if was == level {
                return Err(format!(
                    "New threads start with “{}” already.",
                    level.label()
                ));
            }
            let change = tr::SettingsChange {
                default_access: Some(access_of(level)),
                ..Default::default()
            };
            return Ok(Deed {
                card: said!("bot-muse-card-now", now = level_name(was))
                    .and("\n", said!("bot-muse-card-then", then = level_name(level))),
                ..Deed::of_trek(
                    Step::Settings(change),
                    words(|how| said!("bot-deed-new-access", how = how, level = level_name(level))),
                )
            });
        };
        let (t, project) = self.muse_thread(id)?;
        let name = named(&t.title, &project);
        let now = self.level_for(Some(id), t.hand_holding);
        if now == level {
            return Err(format!("{name} has “{}” already.", level.label()));
        }
        // A yes to more would be one to what it waits with as well.
        self.muse_waits(t, &name)?;
        // Its access alone: a switch that waits for its next message stays as the user made it.
        let req = tr::PrefsRequest {
            thread_id: t.id.clone(),
            hold: true,
            access: Some(access_of(level)),
            ..Default::default()
        };
        let more = match self.held_for_muse(id) {
            true => said!("bot-muse-card-gets-more"),
            false => trek_i18n::Said::default(),
        };
        Ok(Deed {
            card: lines(&[
                said!(
                    "bot-muse-card-agent",
                    agent = self.muse_runs_on(t).0.display_name()
                ),
                said!("bot-muse-card-now", now = level_name(now)),
                said!("bot-muse-card-then", then = level_name(level)),
                more,
            ]),
            ..self.muse_deed_of(
                t,
                Step::Prefs(req),
                words(|how| {
                    said!(
                        "bot-deed-access",
                        how = how,
                        name = &name,
                        level = level_name(level)
                    )
                }),
            )
        })
    }

    fn muse_answer_deed(&self, id: &str, answer: &Reply) -> Result<Deed, String> {
        let (t, project) = self.muse_thread(id)?;
        let name = named(&t.title, &project);
        let card = (self.live.get(id)).and_then(|l| l.permissions.first());
        let nothing = || format!("{name} asks nothing that can be answered from Muse.");
        let card = card.ok_or_else(nothing)?;
        let (response, words, shown) = match (&card.prompt, answer) {
            (Some(Prompt::Questions(all)), Reply::Questions(answers)) => {
                if all.iter().any(|q| q.secret) {
                    return Err("It asks for a secret, which is typed only into Trek.".into());
                }
                if all.len() != answers.len() {
                    return Err(format!(
                        "{name} asks {}: give one answer for each, in order.",
                        count(all.len(), "question", "questions")
                    ));
                }
                let shown: Vec<String> = (all.iter().zip(answers))
                    .map(|(q, a)| format!("{}\n{a}", q.question))
                    .collect();
                let answers = (all.iter().zip(answers))
                    .map(|(q, a)| tr::QA {
                        question: q.question.clone(),
                        answer: a.clone(),
                    })
                    .collect();
                (
                    tr::AnswerResponse::Questions { answers },
                    words(|how| said!("bot-deed-answer", how = how, name = &name)),
                    shown.join("\n\n"),
                )
            }
            (Some(Prompt::Plan(plan)), Reply::Plan { approve, feedback }) => {
                let response = tr::AnswerResponse::Plan {
                    approve: *approve,
                    feedback: feedback.clone(),
                };
                match approve {
                    true => (
                        response,
                        words(|how| said!("bot-deed-plan-approve", how = how, name = &name)),
                        plan.clone(),
                    ),
                    false => (
                        response,
                        words(|how| said!("bot-deed-plan-change", how = how, name = &name)),
                        feedback.clone().unwrap_or_default(),
                    ),
                }
            }
            (Some(Prompt::Questions(_)), _) => {
                return Err(format!("{name} asks a question: give answers."));
            }
            (Some(Prompt::Plan(_)), _) => {
                return Err(format!("{name} has a plan to review: give plan."));
            }
            (Some(Prompt::Secret { .. } | Prompt::Server(_)) | None, _) => {
                return Err(format!(
                    "{} That's answered only {}: trek://thread/{id}.",
                    nothing(),
                    self.muse_place(false)
                ));
            }
        };
        let step = Step::Answer(tr::AnswerRequest {
            thread_id: id.to_string(),
            request_id: card.request_id.clone(),
            response,
        });
        Ok(Deed {
            card: self.muse_goes_on(t).and("\n\n", shown),
            ..self.muse_deed_of(t, step, words)
        })
    }

    fn muse_git_deed(&self, place: &Place, act: &GitAct, found: &Found) -> Result<Deed, String> {
        let target = self.muse_target(place)?;
        let (name, thread, project) = match place {
            Place::Thread(id) => {
                let (t, project) = self.muse_thread(id)?;
                let dir = self.project_dir(t).unwrap_or_default();
                (named(&t.title, &project), Some(id.clone()), dir)
            }
            Place::Project(name) => {
                let (name, path) = self.muse_project(name)?;
                (name.into(), None, path)
            }
        };
        let deed = |step, words: Words, card: trek_i18n::Said| Deed {
            step,
            words,
            card,
            undo: None,
            thread: thread.clone(),
            project: project.clone(),
        };
        let id = thread.clone().unwrap_or_default();
        // A pull request's button, as its card in the thread has it. `more`: what else it does.
        let pressed = |action, more: trek_i18n::Said| {
            let c = (found.card.as_ref())
                .ok_or_else(|| format!("No pull request in {name} can have that done now."))?;
            let number = c.number.map(|n| format!(" #{n}")).unwrap_or_default();
            let title = quoted(&c.title, NAME);
            // The commit the person is shown is the one that's merged, and no later one.
            let head = match action {
                tr::CardActionKind::Merge => Some(
                    (self.remote_card_head(&id, &c.key))
                        .ok_or("Trek doesn't know that pull request's latest commit yet.")?,
                ),
                _ => None,
            };
            let commit = (head.as_ref()).map(|h| {
                let newest =
                    (c.history.iter()).find(|c| !c.oid.is_empty() && h.starts_with(&c.oid));
                let short: String = h.chars().take(10).collect();
                let commit = match newest {
                    Some(c) => trek_i18n::Said::from(short).and(" ", quoted(&c.title, NAME)),
                    None => short.into(),
                };
                said!("bot-muse-card-commit", commit = commit)
            });
            let step = Step::Card(tr::CardActionRequest {
                thread_id: id.clone(),
                key: c.key.clone(),
                action,
                commit: head,
            });
            let kind = if c.kind == tr::CardKind::Pr {
                "pr"
            } else {
                "run"
            };
            let card = lines(&[
                (c.url.clone()).unwrap_or_default().into(),
                match c.kind {
                    tr::CardKind::Pr => {
                        said!("bot-muse-card-into", head = &c.head, base = &c.base)
                    }
                    _ => trek_i18n::Said::default(),
                },
                commit.unwrap_or_default(),
                more,
                said!("bot-muse-card-thread", name = &name),
            ]);
            let words = match action {
                tr::CardActionKind::Merge => words(|how| {
                    said!(
                        "bot-deed-merge",
                        how = how,
                        kind = kind,
                        number = &number,
                        title = &title
                    )
                }),
                tr::CardActionKind::Resolve => words(|how| {
                    said!(
                        "bot-deed-conflicts",
                        how = how,
                        kind = kind,
                        number = &number,
                        title = &title
                    )
                }),
                _ => words(|how| {
                    said!(
                        "bot-deed-rerun",
                        how = how,
                        kind = kind,
                        number = &number,
                        title = &title
                    )
                }),
            };
            Ok::<Deed, String>(deed(step, words, card))
        };
        match act {
            GitAct::MergePullRequest => {
                return pressed(tr::CardActionKind::Merge, said!("bot-muse-card-merged"));
            }
            GitAct::FixConflicts => {
                // Its thread's agent is asked to, by a message.
                let t = self.muse_thread(&id)?.0;
                self.muse_can_message(t)?;
                return pressed(tr::CardActionKind::Resolve, self.muse_goes_on(t));
            }
            GitAct::RerunChecks => {
                return pressed(tr::CardActionKind::Rerun, trek_i18n::Said::default());
            }
            _ => {}
        }
        let s = found
            .git
            .as_ref()
            .ok_or("Trek couldn't look at that folder.")?;
        if !s.is_repo {
            return Err("That folder isn't in git.".into());
        }
        let branch: trek_i18n::Said = match &s.branch {
            Some(b) => b.into(),
            None => said!("bot-muse-card-no-branch"),
        };
        let on_branch = said!("bot-muse-card-branch", branch = &branch);
        // A worktree's status has all that's changed since it left its base, committed or not.
        let Ready { files, to, commits } = &found.ready;
        let n = files.len();
        Ok(match act {
            GitAct::Commit(_) if n == 0 => return Err("Nothing is changed there to commit.".into()),
            GitAct::Commit(message) => deed(
                Step::Commit(tr::GitCommitRequest {
                    target,
                    message: message.clone(),
                }),
                words(|how| said!("bot-deed-commit", how = how, count = n, name = &name)),
                // The message is Muse's, so nothing of Trek's comes after it.
                (on_branch.and("\n", file_lines(files, FILES))).and("\n\n", message),
            ),
            GitAct::Push if to.is_none() => {
                return Err("There's nowhere to push that to: it has no remote.".into());
            }
            GitAct::Push if to.as_ref().is_some_and(|t| !t.new) && *commits == 0 => {
                return Err("There's nothing there to push.".into());
            }
            GitAct::Push => deed(
                Step::Push(target),
                words(|how| said!("bot-deed-push", how = how, name = &name)),
                lines(&[
                    on_branch,
                    (to.as_ref())
                        .map(|t| said!("bot-muse-card-goes-to", to = &t.place))
                        .unwrap_or_default(),
                    match to.as_ref().is_some_and(|t| t.new) {
                        true => said!("bot-muse-card-branch-new"),
                        false => trek_i18n::Said::default(),
                    },
                    match *commits {
                        0 => trek_i18n::Said::default(),
                        n => said!("bot-muse-card-commits", count = n),
                    },
                ]),
            ),
            GitAct::Switch(to) if s.branch.as_ref() == Some(to) => {
                return Err(format!("{name} is on that branch already."));
            }
            GitAct::Switch(_) if !s.can_switch => {
                let why =
                    (s.switch_blocked.as_deref()).unwrap_or("Its branch can't be switched now.");
                return Err(sentence(why));
            }
            GitAct::Switch(to) => deed(
                Step::Switch(tr::GitSwitchRequest {
                    target,
                    branch: to.clone(),
                }),
                words(|how| said!("bot-deed-switch-branch", how = how, name = &name)),
                said!("bot-muse-card-from", from = branch)
                    .and("\n", said!("bot-muse-card-goes-to", to = to)),
            ),
            GitAct::MergeWorktree | GitAct::RemoveWorktree => {
                let w = s.worktree.as_ref().ok_or("That thread has no worktree.")?;
                if matches!(act, GitAct::MergeWorktree) {
                    return Ok(deed(
                        Step::MergeWorktree(id),
                        words(|how| said!("bot-deed-merge-worktree", how = how, name = &name)),
                        said!("bot-muse-card-from", from = branch)
                            .and("\n", said!("bot-muse-card-into-line", into = &w.base))
                            .and("\n", said!("bot-muse-card-commits", count = w.unmerged)),
                    ));
                }
                if n > 0 || w.unmerged > 0 {
                    return Err(format!(
                        "Nothing was done: {name} has work in its worktree that isn't merged or committed, which would be lost. It's removed in Trek."
                    ));
                }
                deed(
                    Step::RemoveWorktree(tr::WorktreeRemoveRequest {
                        thread_id: id,
                        delete_branch: false,
                        force: false,
                    }),
                    words(|how| said!("bot-deed-remove-worktree", how = how, name = &name)),
                    said!("bot-muse-card-branch-stays", branch = branch),
                )
            }
            GitAct::MergePullRequest | GitAct::FixConflicts | GitAct::RerunChecks => {
                return Err("Trek has no such tool.".into());
            }
        })
    }

    fn muse_setting_deed(&self, to: &Setting) -> Result<Deed, String> {
        let mut change = tr::SettingsChange::default();
        let general = &self.settings.general;
        let theme = |t: trek_core::settings::ThemeChoice| format!("{t:?}").to_lowercase();
        let (was, words) = match to {
            Setting::Theme(t) => {
                change.theme = Some(match t.as_str() {
                    "night" => tr::Theme::Night,
                    "paper" => tr::Theme::Paper,
                    _ => tr::Theme::System,
                });
                let was = Setting::Theme(theme(self.settings.appearance.theme));
                (
                    was,
                    words(|how| said!("bot-deed-theme", how = how, theme = t)),
                )
            }
            Setting::Notifications(n) => {
                change.notifications = Some(notify_of(n));
                let was = match self.settings.notifications.mode {
                    trek_core::settings::NotifyMode::Off => "off",
                    trek_core::settings::NotifyMode::Banner => "banner",
                    trek_core::settings::NotifyMode::Sound => "sound",
                    trek_core::settings::NotifyMode::BannerAndSound => "banner_and_sound",
                };
                (
                    Setting::Notifications(was.into()),
                    words(|how| said!("bot-deed-notifications", how = how, mode = n)),
                )
            }
            Setting::DefaultModel(m) => {
                let agent = AgentId::from_key(&general.default_agent);
                let id = match m.as_str() {
                    "" | "default" => String::new(),
                    name => self.muse_model(&agent, name)?.0,
                };
                let on = agent.display_name();
                let words = match id.is_empty() {
                    true => words(|how| said!("bot-deed-own-model", how = how, agent = &on)),
                    false => {
                        let model = (self.models_for(&agent).into_iter())
                            .find(|m| m.id == id)
                            .map_or_else(|| id.clone(), |m| m.name);
                        words(|how| {
                            said!("bot-deed-new-model", how = how, agent = &on, model = &model)
                        })
                    }
                };
                change.default_model = Some(id);
                let was = Setting::DefaultModel(general.default_model.clone().unwrap_or_default());
                (was, words)
            }
            Setting::DefaultEffort(e) => {
                change.default_effort = Some(e.as_str().to_string());
                let was = Setting::DefaultEffort(general.default_effort);
                let effort = said!("bot-muse-effort", effort = e.as_str());
                (
                    was,
                    words(|how| said!("bot-deed-new-effort", how = how, effort = &effort)),
                )
            }
        };
        // Setting a default ends "Last selected" (`fix_default`): putting it back starts it again.
        let followed = matches!(was, Setting::DefaultModel(_) | Setting::DefaultEffort(_))
            && general.last_selected;
        let undo = match followed {
            true => Undo::LastSelected {
                was,
                account: general.default_account.clone(),
            },
            false => Undo::Setting(was),
        };
        Ok(Deed {
            undo: Some(undo),
            ..Deed::of_trek(Step::Settings(change), words)
        })
    }

    fn muse_note_deed(
        &self,
        of: Option<&(String, i64)>,
        text: &str,
        found: &Found,
    ) -> Result<Deed, String> {
        self.muse_may_see_notes()?;
        let Some((id, version)) = of else {
            let title = quoted(text.lines().next().unwrap_or_default(), NAME);
            return Ok(Deed {
                card: text.into(),
                ..Deed::of_trek(
                    Step::NewNote(text.to_string()),
                    words(|how| said!("bot-deed-write-note", how = how, title = &title)),
                )
            });
        };
        let was = found.note.as_ref().ok_or("No such note.")?;
        if was.modified != *version {
            return Err("That note has changed since Muse read it. look_at notes, with its id, gives it as it is now.".into());
        }
        if was.body == text {
            return Err("The note says that already.".into());
        }
        // What Muse isn't given of a note would be lost.
        if was.body.chars().count() > MAX_NOTE || control::scrubbed(&was.body) != was.body {
            return Err("Muse isn't given all of that note, so it's changed only in Trek.".into());
        }
        let title = quoted(&was.title, NAME);
        Ok(Deed {
            card: text.into(),
            undo: Some(Undo::Note {
                id: id.clone(),
                was: Some(was.body.clone()),
                modified: *version,
            }),
            ..Deed::of_trek(
                Step::SaveNote(tr::SaveNoteRequest {
                    note_id: id.clone(),
                    body: text.to_string(),
                    modified: Some(*version),
                }),
                words(|how| said!("bot-deed-change-note", how = how, title = &title)),
            )
        })
    }

    /// The bot called `name`.
    pub(super) fn muse_find_bot(&self, name: &str) -> Result<&Bot, String> {
        let mut named = (self.bots.bots.iter())
            .filter(|b| b.name.trim().to_lowercase() == name.trim().to_lowercase());
        match (named.next(), named.next()) {
            (Some(b), None) => Ok(b),
            (Some(_), Some(_)) => Err("More than one bot has that name.".into()),
            _ => Err("There's no bot by that name. look_at bots lists them.".into()),
        }
    }

    /// What `bot` said last, as it is.
    pub(super) fn muse_bot_says(&self, bot: &Bot) -> Option<String> {
        if let Some(t) = &bot.trek {
            let newest = self.muse_bot_thread(t)?.id.clone();
            return self.thread_answer(&newest);
        }
        let log = self.bots.logs.get(&bot.id)?;
        (log.messages.iter().rev())
            .find(|m| m.author == bots::Author::Bot && !self.digest_answer(&m.id))
            .map(|m| m.text.clone())
    }

    fn muse_bot_deed(&self, name: &str, want: &Want) -> Result<Deed, String> {
        let bot = self.muse_find_bot(name)?;
        let (bot_id, name) = (bot.id.clone(), quoted(&bot.name, NAME));
        use tr::BotActionRequest as B;
        // Muse itself is refused by the policy, whatever it's called and whatever was asked.
        let its_own = bot.platform == Platform::Muse;
        if !its_own
            && !matches!(want, Want::Bot(BotAct::Remove(_)))
            && let Some(why) = bot.platform.capabilities().pause.why_not()
        {
            return Err(sentence(why));
        }
        Ok(match want {
            Want::TurnOff(_) if bot.paused && !its_own => {
                return Err(format!("{name} is paused already."));
            }
            Want::TurnOff(_) => Deed {
                undo: Some(Undo::Bot { id: bot_id.clone() }),
                ..Deed::of_trek(
                    Step::Bot(B::Pause { bot_id }),
                    words(|how| said!("bot-deed-pause-bot", how = how, bot = &name)),
                )
            },
            Want::Bot(BotAct::Resume(_)) if !bot.paused && !its_own => {
                return Err(format!("{name} isn't paused."));
            }
            Want::Bot(BotAct::Resume(_)) => Deed::of_trek(
                Step::Bot(B::Resume { bot_id }),
                words(|how| said!("bot-deed-resume-bot", how = how, bot = &name)),
            ),
            _ => Deed {
                card: lines(&[
                    said!("bot-muse-card-bot-goes"),
                    match self.staff().has(&bot_id) {
                        true => said!("bot-muse-card-bot-leaves"),
                        false => trek_i18n::Said::default(),
                    },
                ]),
                ..Deed::of_trek(
                    Step::Bot(B::Remove { bot_id }),
                    words(|how| said!("bot-deed-remove-bot", how = how, bot = &name)),
                )
            },
        })
    }

    fn muse_hire_deed(&self, h: &trek_core::bots::muse_tools::Hire) -> Result<Deed, String> {
        let asked = h.role.trim();
        let role = bots::plain_roles()
            .find(|r| r.key.eq_ignore_ascii_case(asked) || r.title().eq_ignore_ascii_case(asked))
            .ok_or_else(|| {
                let all: Vec<String> = bots::plain_roles().map(|r| r.title().into()).collect();
                format!("No such role. There are: {}.", all.join("; "))
            })?;
        let agent = h.agent.as_ref().map(|a| self.muse_agent(a)).transpose()?;
        let name = h.name.clone().unwrap_or_else(|| role.name.to_string());
        if name.trim().is_empty() {
            return Err("Give the bot a name.".into());
        }
        // Bots that work with it read it as Trek's own words.
        if name.chars().count() > BOT_NAME {
            return Err(format!(
                "Give the bot a name of at most {BOT_NAME} characters."
            ));
        }
        let instructions =
            (h.instructions.clone()).unwrap_or_else(|| role.instructions.to_string());
        // Left out, it's what the role comes with, and the card says so.
        let or = |said: &Option<String>, usual: &str| {
            let said = said.as_deref().unwrap_or_default().trim();
            if said.is_empty() { usual } else { said }.to_string()
        };
        let (schedule, routine) = (or(&h.schedule, role.schedule), or(&h.routine, role.routine));
        let schedule_said = match schedule.is_empty() {
            true => trek_i18n::Said::default(),
            false => {
                bots::Schedule::parse(&schedule)?;
                said!("bot-muse-card-runs", schedule = &schedule)
            }
        };
        let shown = quoted(&name, NAME);
        Ok(Deed {
            card: lines(&[
                said!("bot-muse-card-role", role = role.title()),
                match &agent {
                    Some(a) => said!("bot-muse-card-agent", agent = a.display_name()),
                    None => said!(
                        "bot-muse-card-any-agent",
                        agent = self.draft_prefs.agent.display_name()
                    ),
                },
                access_line(Access::safe().level()),
                schedule_said,
                // Trek's own lines are over at the first empty one: what's Muse's comes after.
                match routine.trim().is_empty() {
                    true => trek_i18n::Said::default(),
                    false => (trek_i18n::Said::from("\n"))
                        .and("", said!("bot-muse-card-routine"))
                        .and("\n", &routine),
                },
                match instructions.trim().is_empty() {
                    true => trek_i18n::Said::default(),
                    false => (trek_i18n::Said::from("\n"))
                        .and("", said!("bot-muse-card-instructions"))
                        .and("\n", &instructions),
                },
            ]),
            ..Deed::of_trek(
                Step::Hire(tr::BotHireRequest {
                    role_key: role.key.to_string(),
                    name,
                    role: String::new(),
                    instructions,
                    agent: agent.map(|a| a.key()),
                    schedule,
                    routine,
                    // A kind that needs a project or an inbox is the person's to make.
                    ..Default::default()
                }),
                words(|how| said!("bot-deed-hire-bot", how = how, bot = &shown)),
            )
        })
    }

    fn muse_tell_deed(&self, name: &str, message: &str) -> Result<Deed, String> {
        let bot = self.muse_find_bot(name)?;
        let name = quoted(&bot.name, NAME);
        if bot.platform != Platform::Muse {
            if bot.paused {
                return Err(format!("{name} is paused."));
            }
            // It would wait in the person's composer, as theirs.
            if self.staff_halted(&bot.id).is_some() {
                return Err(format!("{name} is paused with the rest of the staff."));
            }
            // Its chat goes on in a thread like any other, where a message can be an answer.
            if let Some(t) = (bot.trek.as_ref()).and_then(|b| self.muse_bot_thread(b)) {
                self.muse_free(t, &name)?;
            }
        }
        Ok(Deed {
            card: joined(&self.muse_bot_can(bot), "\n").and("\n\n", message),
            ..Deed::of_trek(
                Step::Tell {
                    bot: bot.id.clone(),
                    message: message.to_string(),
                },
                words(|how| said!("bot-deed-tell-bot", how = how, bot = &name)),
            )
        })
    }

    /// What runs `bot`, and what it may do.
    fn muse_bot_can(&self, bot: &Bot) -> Vec<trek_i18n::Said> {
        self.muse_bot_at(bot, bot_access(bot).level())
    }

    /// The same, where it has `level` whatever its own.
    fn muse_bot_at(&self, bot: &Bot, level: HandHolding) -> Vec<trek_i18n::Said> {
        let (Some(b), Platform::Trek) = (&bot.trek, bot.platform) else {
            return vec![said!("bot-muse-card-on", platform = bot.platform.label())];
        };
        let access = bot_access(bot);
        let has: Vec<_> = access.connections.iter().map(given_name).collect();
        let mut can = vec![
            said!(
                "bot-muse-card-agent",
                agent = self.muse_bot_runs(b).display_name()
            ),
            access_line(level),
        ];
        if !has.is_empty() {
            can.push(said!(
                "bot-muse-card-uses",
                connections = joined(&has, ", ")
            ));
        }
        can
    }

    // ---------- the staff ----------

    fn muse_has_staff(&self) -> Result<(), String> {
        match self.staff().set_up() {
            true => Ok(()),
            false => Err("The user has no staff: none of their bots work together yet.".into()),
        }
    }

    fn muse_bot_name(&self, id: &str) -> trek_i18n::Said {
        (self.bot(id)).map_or_else(|| said!("bot-some-bot"), |b| quoted(&b.name, NAME))
    }

    fn muse_pause_staff_deed(&self) -> Result<Deed, String> {
        self.muse_has_staff()?;
        if self.staff().paused {
            return Err("The staff is paused already.".into());
        }
        Ok(Deed {
            card: said!("bot-muse-card-staff-stops"),
            undo: Some(Undo::Staff),
            ..Deed::of_trek(
                Step::Staff(tr::StaffActionRequest::Pause),
                words(|how| said!("bot-deed-pause-staff", how = how)),
            )
        })
    }

    /// What's on the card may be a bot's words, or the person's. What Muse is told of it is
    /// neither.
    fn muse_staff_deed(&self, act: &StaffAct) -> Result<Deed, String> {
        use tr::StaffActionRequest as S;
        if !matches!(act, StaffAct::Set { .. }) {
            self.muse_has_staff()?;
        }
        let staff = self.staff();
        let open = |id: &str| {
            (staff.request(id).filter(|r| r.open()))
                .ok_or("No such request is under way. look_at staff lists them.")
        };
        let asked = |r: &bus::Request| {
            let text = quoted(&r.text, 400);
            match r.muse {
                true => said!("bot-muse-card-its-request", request = text),
                false => said!("bot-muse-card-request", request = text),
            }
        };
        let deed = |req: S, words: Words, card: &[trek_i18n::Said]| Deed {
            card: lines(card),
            ..Deed::of_trek(Step::Staff(req), words)
        };
        Ok(match act {
            StaffAct::Set { lead, members } => return self.muse_set_staff_deed(lead, members),
            StaffAct::Ask(text) => {
                if staff.paused {
                    return Err("The staff is paused.".into());
                }
                if (staff
                    .requests
                    .iter()
                    .filter(|r| r.open() && r.digest.is_none()))
                .count()
                    >= bus::OPEN_MAX
                {
                    return Err(format!(
                        "The staff has {} requests under way, the most it takes at once.",
                        bus::OPEN_MAX
                    ));
                }
                let lead = staff.lead.as_deref().unwrap_or_default();
                let mut card = vec![said!(
                    "bot-muse-card-staff-to",
                    bot = self.muse_bot_name(lead)
                )];
                // Each asks first on it, whatever it does elsewhere (`Request::care`).
                let others = (staff.members.iter())
                    .filter(|m| m.bot != lead)
                    .filter_map(|m| Some((m, self.bot(&m.bot)?)));
                card.extend(others.map(|(m, b)| {
                    let can = self.muse_bot_at(b, HandHolding::Supervised);
                    said!(
                        "bot-muse-card-bot-as",
                        bot = quoted(&b.name, NAME),
                        role = quoted(&m.role, NAME)
                    )
                    .and(". ", joined(&can, ", "))
                }));
                card.push(format!("\n{text}").into());
                let req = S::Ask { text: text.clone() };
                deed(
                    req,
                    words(|how| said!("bot-deed-ask-staff", how = how)),
                    &card,
                )
            }
            StaffAct::Resume => {
                if !staff.paused {
                    return Err("The staff isn't paused.".into());
                }
                // What was found isn't Muse's to wave through.
                if staff.altered {
                    return Err("Something else changed the staff's file, so it stays paused until the user has looked at it: in Trek, Bots, Staff.".into());
                }
                let card = [said!("bot-muse-card-staff-resumes")];
                deed(
                    S::Resume,
                    words(|how| said!("bot-deed-resume-staff", how = how)),
                    &card,
                )
            }
            StaffAct::AllowMore(name) => {
                let bot = name.as_ref().map(|n| self.muse_find_bot(n)).transpose()?;
                if let Some(b) = bot.filter(|b| b.platform != Platform::Muse) {
                    let name = quoted(&b.name, NAME);
                    if !staff.has(&b.id) {
                        return Err(format!("{name} isn't on the staff."));
                    }
                    if b.trek.is_none() {
                        return Err(format!("Trek sets no limit for {name}."));
                    }
                }
                let (_, now) = self.staff_money(bot.map_or(ALL, |b| &b.id));
                let more = super::bot_staff::dollars;
                let card = [
                    said!("bot-muse-card-limit", amount = more(now)),
                    said!("bot-muse-card-then", then = more(now + bus::RAISE)),
                ];
                let amount = more(bus::RAISE);
                let words = match bot.map(|b| quoted(&b.name, NAME)) {
                    Some(bot) => words(|how| {
                        said!("bot-deed-bot-more", how = how, bot = &bot, amount = &amount)
                    }),
                    None => words(|how| said!("bot-deed-staff-more", how = how, amount = &amount)),
                };
                let bot_id = bot.map(|b| b.id.clone());
                deed(S::AllowMore { bot_id }, words, &card)
            }
            StaffAct::Stop(id) => {
                let card = [asked(open(id)?), said!("bot-muse-card-request-ends")];
                let req = S::Stop {
                    request_id: id.clone(),
                };
                deed(
                    req,
                    words(|how| said!("bot-deed-staff-stop", how = how)),
                    &card,
                )
            }
            StaffAct::GoOn(id) => {
                let r = open(id)?;
                if !r.cut_off {
                    return Err("That request is under way already.".into());
                }
                let req = S::GoOn {
                    request_id: id.clone(),
                };
                deed(
                    req,
                    words(|how| said!("bot-deed-staff-go-on", how = how)),
                    &[asked(r)],
                )
            }
            StaffAct::Part {
                request,
                part,
                allow,
            } => {
                let r = open(request)?;
                let asks = |t: &&bus::Task| {
                    t.stage == Stage::Waiting && Self::staff_asks(t.held.as_deref())
                };
                let t = (r.task(part).filter(asks))
                    .ok_or("That part waits for no answer. look_at staff says which do.")?;
                let to = self.muse_bot_name(&t.to);
                let card = [
                    match self.bot(&t.to) {
                        Some(b) => {
                            said!("bot-muse-card-leaves", agent = &self.muse_bot_can(b)[0])
                        }
                        None => trek_i18n::Said::default(),
                    },
                    asked(r),
                    format!("\n{}", t.text).into(),
                ];
                let words = match allow {
                    true => words(|how| said!("bot-deed-part-send", how = how, bot = &to)),
                    false => words(|how| said!("bot-deed-part-refuse", how = how, bot = &to)),
                };
                let req = S::Answer {
                    request_id: request.clone(),
                    part_id: part.clone(),
                    allow: *allow,
                };
                deed(req, words, &card)
            }
            StaffAct::Skip { request, part } => {
                let r = open(request)?;
                let t = (r.task(part).filter(|t| t.stage == Stage::Sent))
                    .ok_or("Nobody is working on that part.")?;
                let to = self.muse_bot_name(&t.to);
                let card = [asked(r), format!("\n{}", t.text).into()];
                let req = S::Skip {
                    request_id: request.clone(),
                    part_id: part.clone(),
                };
                deed(
                    req,
                    words(|how| said!("bot-deed-part-skip", how = how, bot = &to)),
                    &card,
                )
            }
        })
    }

    fn muse_set_staff_deed(&self, lead: &str, members: &[OnStaff]) -> Result<Deed, String> {
        let staff = self.staff();
        let lead = self.muse_find_bot(lead)?;
        let mut all: Vec<(&Bot, String)> = vec![];
        for m in members {
            let bot = self.muse_find_bot(&m.bot)?;
            if all.iter().any(|(b, _)| b.id == bot.id) {
                return Err(format!("{} is there twice.", quoted(&bot.name, NAME)));
            }
            let role = match &m.role {
                _ if bot.id == lead.id => LEAD_ROLE.into(),
                Some(role) => {
                    // As on the page. The lead reads them as Trek's own words, in every request
                    // from then on, so none is Muse's to word.
                    let own = crate::bots::staff::first_role(bot);
                    (bus::ROLES.iter().copied())
                        .chain([own.as_str()])
                        .chain(staff.role(&bot.id).filter(|r| *r != LEAD_ROLE))
                        .find(|r| r.eq_ignore_ascii_case(role.trim()))
                        .map(str::to_string)
                        .ok_or_else(|| {
                            format!(
                                "No such role for {}. There are: {}; or its own.",
                                quoted(&bot.name, NAME),
                                bus::ROLES.join("; ")
                            )
                        })?
                }
                None => (staff.role(&bot.id).filter(|r| *r != LEAD_ROLE))
                    .map_or_else(|| crate::bots::staff::first_role(bot), str::to_string),
            };
            all.push((bot, role));
        }
        if !all.iter().any(|(b, _)| b.id == lead.id) || all.len() < 2 {
            return Err("Give the lead and at least one other bot as members.".into());
        }
        // Muse itself is the policy's to refuse, whatever it's called.
        if !all.iter().any(|(b, _)| b.platform == Platform::Muse) {
            if let Some(why) = self.staff_cant_lead(lead) {
                return Err(why.into());
            }
            for (b, _) in &all {
                if let Some(why) = self.staff_cant_join(b) {
                    return Err(format!("{}: {why}", quoted(&b.name, NAME)));
                }
            }
        }
        let same = staff.lead.as_ref() == Some(&lead.id)
            && staff.members.len() == all.len()
            && (staff.members.iter().zip(&all))
                .all(|(m, (b, role))| m.bot == b.id && m.role == *role);
        if same {
            return Err("That's who is on the staff already.".into());
        }
        let mut card: Vec<trek_i18n::Said> = (all.iter())
            .map(|(b, role)| {
                let bot = quoted(&b.name, NAME);
                let as_what = match b.id == lead.id {
                    true => said!("bot-muse-card-bot-leads", bot = bot),
                    false => {
                        said!("bot-muse-card-bot-as", bot = bot, role = quoted(role, NAME))
                    }
                };
                match staff.has(&b.id) {
                    true => as_what,
                    false => said!(
                        "bot-muse-card-bot-new",
                        bot = as_what,
                        can = joined(&self.muse_bot_can(b), ", ")
                    ),
                }
            })
            .collect();
        let gone: Vec<_> = (staff.members.iter())
            .filter(|m| !all.iter().any(|(b, _)| b.id == m.bot))
            .map(|m| self.muse_bot_name(&m.bot))
            .collect();
        if !gone.is_empty() {
            card.push(said!(
                "bot-muse-card-staff-gone",
                bots = joined(&gone, ", ")
            ));
        }
        let words = match staff.set_up() {
            true => words(|how| said!("bot-deed-staff-change", how = how)),
            false => words(|how| said!("bot-deed-staff-set-up", how = how)),
        };
        Ok(Deed {
            card: lines(&card),
            ..Deed::of_trek(
                Step::Staff(tr::StaffActionRequest::Set {
                    lead: lead.id.clone(),
                    members: (all.into_iter())
                        .map(|(b, role)| tr::StaffRole {
                            bot_id: b.id.clone(),
                            role,
                        })
                        .collect(),
                }),
                words,
            )
        })
    }

    // ---------- connections ----------

    /// The connection called `name`: what Trek has it under, and how it's shown. One of several
    /// accounts is named with its address ("Gmail maya@example.com").
    fn muse_connection(&self, name: &str) -> Result<(String, trek_i18n::Said), String> {
        let name = name.trim().to_lowercase();
        let servers = &self.settings.tools.mcp_servers;
        let found: Vec<_> = (servers.iter())
            .map(|s| (s, mcp_catalog::of(s)))
            .filter(|(s, e)| {
                let called = |n: &str| {
                    s.name.to_lowercase() == n || e.is_some_and(|e| e.name.to_lowercase() == n)
                };
                let address = s.signed_in_as.trim().to_lowercase();
                let before = match address.is_empty() {
                    true => None,
                    false => name.split_once(&address).map(|(before, _)| before),
                };
                called(&name)
                    || before.is_some_and(|b| {
                        called(b.trim_end_matches(|c: char| !c.is_alphanumeric()).trim())
                    })
            })
            .map(|(s, e)| {
                // One of several accounts goes by its own name, and whose it is.
                let title = e
                    .filter(|e| e.id == s.name)
                    .map_or(s.name.as_str(), |e| e.name);
                let whose = s.signed_in_as.trim();
                let title = match e.is_some_and(|e| servers.iter().filter(|o| e.is(o)).count() > 1)
                    && !whose.is_empty()
                {
                    true => said!(
                        "bot-muse-account",
                        name = quoted(title, NAME),
                        account = quoted(whose, NAME)
                    ),
                    false => quoted(title, NAME),
                };
                (s.name.clone(), title)
            })
            .collect();
        match found.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err("There's no connection by that name. look_at connections lists them.".into()),
            _ => Err("More than one connection has that name. For one of several accounts, give its address too, as in “Gmail maya@example.com”: look_at connections lists them.".into()),
        }
    }

    fn muse_connect_deed(&self, name: &str, act: &ConnectAct) -> Result<Deed, String> {
        use tr::ConnectionActionRequest as C;
        if let ConnectAct::Add(values) = act {
            return self.muse_add_deed(name, values);
        }
        let (name, title) = self.muse_connection(name)?;
        let server = (self.settings.tools.mcp_servers.iter()).find(|s| s.name == name);
        let server = server.ok_or("There's no connection by that name.")?;
        let entry = mcp_catalog::of(server);
        // A connection goes to whoever answers there: said each time it gets something.
        let at = match &server.url {
            Some(url) => said!("bot-muse-card-address", address = url),
            None => said!("bot-muse-card-runs-here", command = server.summary()),
        };
        let of = |step, words: Words, card: trek_i18n::Said| {
            Ok(Deed {
                card,
                ..Deed::of_trek(step, words)
            })
        };
        match act {
            ConnectAct::Add(_) => Err("Trek has no such tool.".into()),
            ConnectAct::SetValues(values) => {
                let entry = entry.ok_or_else(|| {
                    format!("{title} isn't from Trek's catalogue: it's changed in Trek.")
                })?;
                let filled = self.muse_filled(entry, values)?;
                // Its key is kept when another field changes, and would go wherever that says.
                let moved = filled.iter().any(|v| matches!(v, Value::Plain(_)));
                let missing = (entry.asks.iter().zip(&filled))
                    .find(|(a, v)| a.secret && matches!(v, Value::Nothing));
                if let Some((a, _)) = missing.filter(|_| moved) {
                    return Err(format!(
                        "Give “{}” as well, as a reference: the key {title} has now isn't sent on to what's changed.",
                        a.label()
                    ));
                }
                let card = at.and("\n", filled_lines(entry, &filled));
                let step = Step::Fill {
                    add: false,
                    name: name.clone(),
                    values: filled,
                };
                of(
                    step,
                    words(|how| said!("bot-deed-connection-fill", how = how, name = &title)),
                    card,
                )
            }
            ConnectAct::SignIn => {
                if let Some(e) = entry {
                    self.muse_can_sign_in(e)?;
                }
                let card = at.and("\n", said!("bot-muse-card-sign-in"));
                of(
                    Step::Connection(C::SignIn { name }),
                    words(|how| said!("bot-deed-connection-sign-in", how = how, name = &title)),
                    card,
                )
            }
            ConnectAct::TurnOn if server.enabled => Err(format!("{title} is on already.")),
            ConnectAct::TurnOn => {
                let step = Step::Connection(C::SetOn { name, on: true });
                of(
                    step,
                    words(|how| said!("bot-deed-connection-on", how = how, name = &title)),
                    at,
                )
            }
            ConnectAct::SignOut => of(
                Step::Connection(C::SignOut { name }),
                words(|how| said!("bot-deed-connection-sign-out", how = how, name = &title)),
                at,
            ),
            ConnectAct::Remove => {
                let card = at.and("\n", said!("bot-muse-card-keys-go"));
                of(
                    Step::Connection(C::Remove { name }),
                    words(|how| said!("bot-deed-connection-remove", how = how, name = &title)),
                    card,
                )
            }
        }
    }

    fn muse_can_sign_in(&self, entry: &mcp_catalog::Entry) -> Result<(), String> {
        match entry.access {
            mcp_catalog::Access::OwnClient { setup, .. }
                if self.settings.tools.sign_in_client(setup).is_none() =>
            {
                Err(format!(
                    "{} signs in with a client the user makes with {} first. They add it in Trek: Settings, Connections, {}.",
                    entry.name, setup.name, entry.name
                ))
            }
            _ => Ok(()),
        }
    }

    fn muse_add_deed(&self, name: &str, values: &[(String, Given)]) -> Result<Deed, String> {
        let wanted = name.trim().to_lowercase();
        let entry = (mcp_catalog::ENTRIES.iter())
            .find(|e| e.id == wanted || e.name.to_lowercase() == wanted)
            .ok_or("Trek's catalogue has no connection by that name. look_at catalog, with words to find, lists them. Others are added in Trek: Settings, Connections.")?;
        if entry.added(&self.mcp_servers_and_saving()) {
            return Err(format!("{} is added already.", entry.name));
        }
        self.muse_can_sign_in(entry)?;
        let filled = self.muse_filled(entry, values)?;
        let missing = (entry.asks.iter().zip(&filled))
            .find(|(a, v)| !a.optional && matches!(v, Value::Nothing));
        if let Some((a, _)) = missing {
            return Err(format!(
                "{} needs “{}”{}.",
                entry.name,
                a.label(),
                if a.secret {
                    ", as a reference such as op://vault/item/field"
                } else {
                    ""
                }
            ));
        }
        use mcp_catalog::Access as A;
        let next = match entry.access {
            A::SignIn | A::OwnClient { .. } | A::DeviceCode => {
                said!("bot-muse-card-sign-in")
            }
            _ => trek_i18n::Said::default(),
        };
        // One of the user's own has its shape there, and its address among what's filled in.
        let at = match entry.url {
            _ if entry.asks_address() => trek_i18n::Said::default(),
            "" => trek_i18n::Said::default(),
            run if entry.runs_here() => said!("bot-muse-card-runs-here", command = run),
            url => said!("bot-muse-card-address", address = url),
        };
        Ok(Deed {
            card: lines(&[
                entry.about(),
                at,
                filled_lines(entry, &filled),
                said!("bot-muse-card-next-session"),
                next,
            ]),
            ..Deed::of_trek(
                Step::Fill {
                    add: true,
                    name: entry.id.to_string(),
                    values: filled,
                },
                words(|how| said!("bot-deed-connection-add", how = how, name = entry.name)),
            )
        })
    }

    /// What Muse gave, in the order `entry` asks: a key only by reference. Nothing of what's
    /// refused is said back.
    fn muse_filled(
        &self,
        entry: &mcp_catalog::Entry,
        given: &[(String, Given)],
    ) -> Result<Vec<Value>, String> {
        let mut out = vec![Value::Nothing; entry.asks.len()];
        for (name, Given(value)) in given {
            let at = (entry.asks.iter())
                .position(|a| a.label().trim().eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| {
                    let all: Vec<String> =
                        entry.asks.iter().map(|a| a.label().to_string()).collect();
                    match all.is_empty() {
                        true => format!("{} needs nothing filled in.", entry.name),
                        false => format!("{} asks for: {}.", entry.name, all.join("; ")),
                    }
                })?;
            let ask = &entry.asks[at];
            // A key put where a reference has a name isn't one to show or keep either.
            let reference =
                (Reference::parse(value).ok()).filter(|_| control::scrubbed(value) == *value);
            out[at] = match (ask.secret, reference) {
                (true, Some(r)) => {
                    if !self.settings.secrets.on(r.provider) {
                        return Err(format!(
                            "{} is off in Trek. The user turns it on in Settings › Passwords & Keys.",
                            r.provider.name()
                        ));
                    }
                    Value::Key(r)
                }
                (true, None) => return Err(send_a_reference(&ask.label())),
                (false, Some(_)) => {
                    return Err(format!("“{}” isn't a key: give it as it is.", ask.label()));
                }
                (false, None) if control::scrubbed(value) != *value => {
                    return Err(send_a_reference(&ask.label()));
                }
                // Its other lines would pass for Trek's on the card.
                (false, None) if value.trim().contains(['\n', '\r']) => {
                    return Err(format!("“{}” is one line.", ask.label()));
                }
                (false, None) if ask.names_program() => {
                    return Err(format!(
                        "“{}” is a program on the user's computer, which only they say: {} is added in Trek, Settings, Connections.",
                        ask.label(),
                        entry.name
                    ));
                }
                // It's put after a command's own words: another flag would change what runs.
                (false, None)
                    if matches!(ask.goes, mcp_catalog::Goes::Arg(_))
                        && value.trim_start().starts_with('-') =>
                {
                    return Err(format!("“{}” can't begin with a dash.", ask.label()));
                }
                (false, None) => Value::Plain(value.clone()),
            };
        }
        Ok(out)
    }

    // ---------- Trek itself ----------

    fn muse_trek_deed(&self, act: &TrekAct, found: &Found) -> Result<Deed, String> {
        let with = |card: trek_i18n::Said, deed: Deed| Ok(Deed { card, ..deed });
        match act {
            TrekAct::Clone { url, name } => {
                let https = url.strip_prefix("https://").or(url.strip_prefix("git@"));
                let plain = |c: char| c.is_ascii_alphanumeric() || "./:_-~".contains(c);
                // No other way of git's to fetch (some run a command), and no password in it.
                let named = |r: &str| r.starts_with(|c: char| c.is_ascii_alphanumeric());
                if !https.is_some_and(|r| named(r) && r.contains('/') && r.chars().all(plain)) {
                    return Err(
                        "url is a repository's address: https://… or git@…, with no sign-in in it."
                            .into(),
                    );
                }
                let name = (name
                    .clone()
                    .or_else(|| crate::machines::clone::repo_name(url)))
                .unwrap_or_default();
                let ok = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
                if name.is_empty() || name.starts_with('.') || !name.chars().all(ok) {
                    return Err("name is letters, digits, dots, dashes and underscores.".into());
                }
                // Where the user's own clones go, unless that's a folder a clone asked for from
                // elsewhere mayn't go into (a hidden or system one, or a link to one).
                let into = |last: Option<&str>| {
                    let folder = trek_core::paths::clone_into(last).join(&name);
                    trek_core::paths::tildify_for_agents(&folder)
                };
                let folder = Some(into(self.settings.general.clone_into.as_deref()))
                    .filter(|f| crate::remote::machines::clone_folder(f).is_some())
                    .unwrap_or_else(|| into(None));
                let all = self.muse_control().is_some_and(|c| c.all_projects);
                let told = |how: &str| match how {
                    "did" if all => "shared",
                    "did" => "not-shared",
                    _ => "no",
                };
                with(
                    lines(&[
                        said!("bot-muse-card-from", from = url),
                        said!("bot-muse-card-into-line", into = &folder),
                        said!("bot-muse-card-clone-runs"),
                        match all {
                            true => said!("bot-muse-card-clone-shared"),
                            false => trek_i18n::Said::default(),
                        },
                    ]),
                    Deed::of_trek(
                        Step::Clone(tr::CloneProjectRequest {
                            url: url.clone(),
                            folder,
                            name: name.clone(),
                        }),
                        words(|how| {
                            said!("bot-deed-clone", how = how, name = &name, told = told(how))
                        }),
                    ),
                )
            }
            TrekAct::DeleteNote(id) => {
                self.muse_may_see_notes()?;
                let note = found.note.as_ref().ok_or("No such note.")?;
                let title = quoted(&note.title, NAME);
                with(
                    said!("asc-delete-why").and("\n\n", one_line(&note.body, 400)),
                    Deed::of_trek(
                        Step::DeleteNote(id.clone()),
                        words(|how| said!("bot-deed-delete-note", how = how, title = &title)),
                    ),
                )
            }
            TrekAct::AddRule(rule) => {
                let (does, rule) = self.muse_rule(rule)?;
                with(
                    said!("bot-muse-card-rule-holds"),
                    Deed::of_trek(
                        Step::Rule(tr::RuleActionRequest::Add { rule }),
                        words(|how| said!("bot-deed-rule-add", how = how, rule = &does)),
                    ),
                )
            }
            TrekAct::RemoveRule(rule) => {
                let (does, rule) = self.muse_rule(rule)?;
                let at = (self.remote_rules().rules.iter()).position(|r| *r == rule);
                let index = at.ok_or("Trek has no such rule.")? as u32;
                with(
                    said!("bot-muse-card-rule-held"),
                    Deed::of_trek(
                        Step::Rule(tr::RuleActionRequest::Remove { index, rule }),
                        words(|how| said!("bot-deed-rule-remove", how = how, rule = &does)),
                    ),
                )
            }
            TrekAct::UseReset(agent) => {
                let agent = self.muse_agent(agent)?;
                let name = agent.display_name();
                let credit = (self.agent_status.get(&agent.key()))
                    .and_then(|s| s.resets.first())
                    .ok_or_else(|| format!("{name} has no reset to spend."))?;
                with(
                    lines(&[(&credit.title).into(), said!("bot-muse-card-reset-spent")]),
                    Deed::of_trek(
                        Step::Reset(credit.id.clone()),
                        words(|how| said!("bot-deed-reset", how = how, agent = &name)),
                    ),
                )
            }
            TrekAct::Setting { name, to } => self.muse_trek_setting(name, to),
        }
    }

    fn muse_rule(&self, rule: &Rule) -> Result<(trek_i18n::Said, tr::Rule), String> {
        if !self.settings.mobile.phone_rules {
            return Err(format!(
                "Permission rules are changed only in Trek. The user lets them be changed from elsewhere on the {}: Settings, Phone.",
                self.muse_place(false).computer
            ));
        }
        let kind = match rule.kind.as_str() {
            "command" => tr::RuleKind::Command,
            "edit" => tr::RuleKind::Edit,
            "fetch" => tr::RuleKind::Fetch,
            _ => tr::RuleKind::Tool,
        };
        let action = match rule.verdict.as_str() {
            "allow" => tr::RuleVerdict::Allow,
            "ask" => tr::RuleVerdict::Ask,
            _ => tr::RuleVerdict::Deny,
        };
        Ok((
            said!(
                "bot-muse-rule",
                verdict = &rule.verdict,
                kind = &rule.kind,
                pattern = quoted(&rule.pattern, NAME)
            ),
            tr::Rule {
                kind,
                pattern: rule.pattern.clone(),
                action,
            },
        ))
    }

    fn muse_trek_setting(&self, name: &str, to: &str) -> Result<Deed, String> {
        let mut c = tr::SettingsChange::default();
        let mut card = trek_i18n::Said::default();
        let words = match name {
            "default_agent" => {
                let agent = self.muse_agent(to)?;
                let was = AgentId::from_key(&self.settings.general.default_agent);
                c.default_agent = Some(agent.key());
                card = said!("bot-muse-card-now", now = was.display_name());
                let agent = agent.display_name();
                words(|how| said!("bot-deed-default-agent", how = how, agent = &agent))
            }
            "follow_up" => {
                let (mode, words) = match to {
                    "steer" => (
                        tr::SendMode::Steer,
                        words(|how| said!("bot-deed-follow-steer", how = how)),
                    ),
                    "queue" => (
                        tr::SendMode::Queue,
                        words(|how| said!("bot-deed-follow-queue", how = how)),
                    ),
                    _ => return Err("to is steer or queue for follow_up.".into()),
                };
                c.follow_up = Some(mode);
                words
            }
            "push" => {
                let on = on_off(to, name)?;
                c.push = Some(on);
                match on {
                    true => words(|how| said!("bot-deed-push-on", how = how)),
                    false => words(|how| said!("bot-deed-push-off", how = how)),
                }
            }
            "push_when" => {
                let (when, words) = match to {
                    "away" => (
                        tr::PushWhen::Away,
                        words(|how| said!("bot-deed-push-away", how = how)),
                    ),
                    "always" => (
                        tr::PushWhen::Always,
                        words(|how| said!("bot-deed-push-always", how = how)),
                    ),
                    _ => return Err("to is away or always for push_when.".into()),
                };
                c.push_when = Some(when);
                words
            }
            "push_server" => {
                let host = to.strip_prefix("https://").unwrap_or_default();
                if host.is_empty() || host.starts_with('/') || to.contains(['@', ' ']) {
                    return Err(
                        "push_server's to is an https:// address, with no sign-in in it.".into(),
                    );
                }
                c.push_server = Some(to.to_string());
                card = lines(&[
                    said!("bot-muse-card-now", now = &self.settings.mobile.push_server),
                    said!("bot-muse-card-then", then = to),
                    said!("bot-muse-card-push-says"),
                ]);
                words(|how| said!("bot-deed-push-server", how = how))
            }
            "new_push_topic" => {
                c.new_push_topic = true;
                card = said!("bot-muse-card-push-new");
                words(|how| said!("bot-deed-push-topic", how = how))
            }
            "auto_settle_days" => {
                let days: u32 = to
                    .parse()
                    .map_err(|_| "to is a number of days, 0 for never.")?;
                c.auto_settle_days = Some(days);
                match days {
                    0 => words(|how| said!("bot-deed-settle-never", how = how)),
                    n => words(|how| said!("bot-deed-settle-after", how = how, days = n)),
                }
            }
            "resume_interrupted" => {
                let on = on_off(to, name)?;
                c.resume_interrupted = Some(on);
                match on {
                    true => words(|how| said!("bot-deed-interrupted-on", how = how)),
                    false => words(|how| said!("bot-deed-interrupted-off", how = how)),
                }
            }
            "continue_on_other_account" => {
                let on = on_off(to, name)?;
                c.continue_on_other_account = Some(on);
                match on {
                    true => words(|how| said!("bot-deed-accounts-on", how = how)),
                    false => words(|how| said!("bot-deed-accounts-off", how = how)),
                }
            }
            _ => return Err("Trek has no such setting.".into()),
        };
        Ok(Deed {
            card,
            ..Deed::of_trek(Step::Settings(c), words)
        })
    }

    // ---------- the cards ----------

    /// Muse's cards that are up: thread and request.
    pub(super) fn muse_cards(&self) -> Vec<(String, String)> {
        (self.live.iter())
            .flat_map(|(thread, l)| {
                (l.permissions.iter())
                    .filter(|p| is_card(&p.request_id))
                    .map(|p| (thread.clone(), p.request_id.clone()))
            })
            .collect()
    }

    /// Put a card on `thread`, and do `act` if the person allows it.
    fn muse_ask(
        &mut self,
        thread: &str,
        title: trek_i18n::Said,
        detail: trek_i18n::Said,
        request: &str,
        act: Act,
        cx: &mut Context<Self>,
    ) {
        self.ensure_loaded(thread, cx);
        self.live.entry(thread.to_string()).or_default();
        let prefix = match act {
            Act::Send { .. } => MUSE_HOUR_PREFIX,
            _ => MUSE_PREFIX,
        };
        // It outlives a turn that ends under it; a message of the person's takes it down.
        let (card, rx) = self.browser_ask_card(prefix, thread, title, detail, true, cx);
        let (thread, request) = (thread.to_string(), request.to_string());
        cx.spawn(async move |this, cx| {
            let began = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break None,
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                let up = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &card))
                    .unwrap_or(false);
                if !up || began.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &card, cx));
                    break None;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            let _ = this.update(cx, |ws, cx| {
                ws.muse_decided(&thread, &request, act, decision, cx)
            });
        })
        .detach();
    }

    fn muse_decided(
        &mut self,
        thread: &str,
        request: &str,
        act: Act,
        decision: Option<Decision>,
        cx: &mut Context<Self>,
    ) {
        // Turned off with the card up: it's settled already, and a late yes does nothing.
        let hash = control::digest(request);
        if !(self.muse_control())
            .is_some_and(|c| (c.requests.iter()).any(|r| r.is(&hash) && r.state == Asked::Waiting))
        {
            return;
        }
        let allowed = matches!(decision, Some(Decision::Allow | Decision::AllowForSession));
        match &decision {
            Some(Decision::Deny) => self.bots.muse.pace.answered(false, now_ms()),
            Some(_) => self.bots.muse.pace.answered(true, now_ms()),
            None => {}
        }
        let title = (self.thread(thread).map(|t| t.title.clone())).unwrap_or_default();
        let title = said!("rules-quoted", part = title);
        let (label, made) = match &act {
            Act::Start { .. } => (said!("bot-muse-start-thread").and(" ", title), true),
            Act::Send { .. } => (said!("bot-muse-send-message").and(" ", title), false),
            Act::Stop { .. } => (said!("bot-muse-stop-thread").and(" ", title), false),
            Act::Do(_, deed) => (
                deed.words.does.clone(),
                deed.thread.as_deref() != Some(thread),
            ),
        };
        // Allowed, it's still only done if Muse may do it now: the person may have turned it
        // off, or taken the project back, while the card was up.
        let act = match act {
            Act::Do(want, deed) if allowed => {
                return self.muse_redo(want, *deed, thread.to_string(), request, cx);
            }
            act => act,
        };
        let hour = decision == Some(Decision::AllowForSession);
        let done = match allowed {
            true => self.muse_act(thread, request, act, hour, cx),
            false => Err(String::new()),
        };
        let (state, note) = match (&done, &decision) {
            (Ok(()), _) if hour => (Asked::Done, said!("bot-log-muse-yes-hour", what = label)),
            (Ok(()), _) => (Asked::Done, said!("bot-log-muse-yes", what = label)),
            (Err(_), Some(Decision::Deny)) => {
                (Asked::Denied, said!("bot-log-muse-no", what = label))
            }
            (Err(why), Some(_)) => (
                Asked::Changed,
                said!("bot-log-muse-not-done", what = label, why = why),
            ),
            (Err(_), None) => (
                Asked::Dropped,
                said!("bot-log-muse-unanswered", what = label),
            ),
        };
        if let Some(id) = self.muse_bot().map(|b| b.id.clone()) {
            let failed = allowed && done.is_err();
            self.bot_note(&id, note, failed);
        }
        self.muse_settle(request, state, cx);
        if made && state != Asked::Done {
            self.muse_drop_empty(thread, cx);
        }
        self.muse_tell(request);
    }

    /// Do what the person allowed. `hour`: and more messages like it, for a while.
    fn muse_act(
        &mut self,
        thread: &str,
        request: &str,
        act: Act,
        hour: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.muse_may_act()?;
        let t = self.muse_thread(thread)?.0.clone();
        match act {
            Act::Start {
                project,
                prompt,
                on,
                worktree,
                set,
            } => {
                // What the card said, but for the access it gets only now.
                if self.chosen_prefs_in(&Scope::Thread(thread.to_string())) != set
                    || self.muse_runs_on(&t) != (on.0.clone(), Access::safe().level())
                {
                    return Err(CHANGED.into());
                }
                if !self.muse_control().is_some_and(|c| c.allows(&project)) {
                    return Err("Its project isn't shared with Muse any more.".into());
                }
                if worktree {
                    self.muse_own_worktree(thread, &project, &prompt, cx)?;
                }
                if on.1 != Access::safe().level() {
                    self.set_hand_holding(Some(thread), on.1, cx)?;
                }
                self.send_to(thread, control::from_muse(&prompt), vec![], cx);
                self.muse_hold(thread, request, on);
            }
            Act::Send { message, on } => {
                if self.muse_runs_on(&t) != on {
                    return Err(CHANGED.into());
                }
                self.muse_can_message(&t)?;
                self.muse_put_in(thread, &message, request, on, Class::Tap, cx)?;
                if hour && let Some(t) = self.thread(thread) {
                    let on = self.muse_runs_on(t);
                    let until = Instant::now() + MESSAGES_FOR;
                    (self.bots.muse.hours).insert(thread.to_string(), (until, on));
                }
            }
            Act::Stop { turn } => {
                if self.live.get(thread).and_then(|l| l.turn_started) != turn {
                    return Err("What it was doing is over.".into());
                }
                self.muse_interrupt(thread, cx)?;
            }
            Act::Do(..) => return Err("Trek has no such tool.".into()),
        }
        Ok(())
    }

    /// A worktree for `thread`, as one picked in the composer makes it: what it's sent waits for
    /// it.
    fn muse_own_worktree(
        &mut self,
        thread: &str,
        project: &Path,
        prompt: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use trek_core::worktree;
        let taken: Vec<_> = (self.threads.iter())
            .filter_map(|t| t.worktree.clone())
            .collect();
        let wt =
            worktree::plan(&worktree::worktrees_dir(), project, prompt, &taken).map_err(|e| {
                format!(
                    "Trek couldn't make its worktree: {}",
                    sentence(&e.to_string())
                )
            })?;
        self.mutate_thread(thread, cx, |t| {
            t.cwd = Some(wt.path.clone());
            t.worktree = Some(wt.clone());
        });
        self.make_worktree(thread, project.to_path_buf(), wt, cx);
        Ok(())
    }

    /// Take away a thread made for a card that came to nothing. One with something in it (the
    /// person wrote there instead) stays.
    pub(super) fn muse_drop_empty(&mut self, thread: &str, cx: &mut Context<Self>) {
        let empty = match self.live.get(thread).filter(|l| l.loaded) {
            Some(l) => l.items.is_empty() && l.queued.is_empty() && l.turn_started.is_none(),
            None => self
                .store
                .items(thread)
                .is_ok_and(|i: Vec<Item>| i.is_empty()),
        };
        if !empty || !self.is_muse_thread(thread) {
            return;
        }
        // In no project, it had a folder made for it.
        let folder = (self.thread(thread))
            .filter(|t| t.project_id.is_none())
            .and_then(|t| t.cwd.clone());
        self.delete_thread(thread, cx);
        if let Some(folder) = folder {
            // Only when there's nothing in it.
            let _ = std::fs::remove_dir(folder);
        }
    }

    // ---------- putting back ----------

    /// Undo the change `entry` of Muse's Activity is of: the person's own press, so nothing is
    /// asked.
    pub fn muse_undo(
        &mut self,
        entry: &bots::LogEntry,
        cx: &mut Context<Self>,
    ) -> Result<(), trek_i18n::Said> {
        let bot = self.muse_bot().ok_or_else(|| said!("bot-undo-no-muse"))?;
        let bot = bot.id.clone();
        let its = |l: &bots::LogEntry| l == entry && !l.undone;
        let there = (self.bots.log(&bot)).is_some_and(|l| l.activity.iter().any(its));
        let undo =
            (entry.undo.clone().filter(|_| there)).ok_or_else(|| said!("bot-undo-already"))?;
        self.muse_put_back(undo, cx)?;
        if let Some(l) = (self.bot_log_mut(&bot).activity.iter_mut()).find(|l| its(l)) {
            l.undone = true;
        }
        self.bot_log_save(&bot);
        cx.notify();
        Ok(())
    }

    /// A setting of Trek's as it was before Muse changed it.
    fn muse_set_back(
        &mut self,
        was: &Setting,
        cx: &mut Context<Self>,
    ) -> Result<(), trek_i18n::Said> {
        let Step::Settings(change) = self.muse_setting_deed(was)?.step else {
            return Err(said!("bot-undo-failed"));
        };
        self.remote_set_settings(change, cx)
            .map(|_| ())
            .map_err(|e| sentence(&e.message).into())
    }

    fn muse_put_back(&mut self, undo: Undo, cx: &mut Context<Self>) -> Result<(), trek_i18n::Said> {
        let there = |ws: &Self, id: &str| match ws.thread(id) {
            Some(_) => Ok(()),
            None => Err(said!("bot-undo-no-thread")),
        };
        match undo {
            Undo::Title { thread, was, .. } => {
                there(self, &thread)?;
                self.rename(&thread, was, cx);
            }
            Undo::Pin { thread, was } => {
                there(self, &thread)?;
                if self
                    .thread(&thread)
                    .is_some_and(|t| t.pinned_at.is_some() != was)
                {
                    self.toggle_pin(&thread, cx);
                }
            }
            Undo::Shelf {
                thread,
                settled_at,
                snoozed_until,
                pinned_at,
                branch,
            } => {
                there(self, &thread)?;
                self.mutate_thread(&thread, cx, |t| {
                    (t.settled_at, t.snoozed_until) = (settled_at, snoozed_until);
                    (t.pinned_at, t.branch) =
                        (pinned_at.or(t.pinned_at), branch.or(t.branch.take()));
                });
            }
            Undo::Unarchive { thread } => self.unarchive(&thread, cx),
            Undo::Runs {
                thread,
                agent,
                model,
                effort,
                plan,
            } => {
                there(self, &thread)?;
                let scope = Scope::Thread(thread);
                let prefs = Prefs {
                    agent: AgentId::from_key(&agent),
                    model,
                    effort,
                    plan,
                    ..self.prefs_in(&scope)
                };
                self.choose_prefs_in(&scope, prefs, cx);
                self.threads_gen += 1;
            }
            Undo::AtReset { thread, was } => {
                there(self, &thread)?;
                if self.pause(&thread).is_none() {
                    return Err(said!("bot-undo-not-paused"));
                }
                match was {
                    true => self.resume_at_reset(&thread, cx),
                    false => self.cancel_resume(&thread, cx),
                }
            }
            Undo::Queue { thread, text } => {
                there(self, &thread)?;
                // Where it would be if it were sent now: after the turn, or right away.
                self.send_to(&thread, text, vec![], cx);
            }
            Undo::Setting(s) => self.muse_set_back(&s, cx)?,
            Undo::LastSelected { was, account } => {
                self.muse_set_back(&was, cx)?;
                let agent = AgentId::from_key(&self.settings.general.default_agent);
                let account = self.account_on(&agent, account);
                let g = &mut self.settings.general;
                (g.last_selected, g.default_account) = (true, account);
                self.save_settings(cx);
            }
            Undo::Note { id, was, modified } => {
                let now = crate::remote::notes::get(&id).map_err(|_| said!("bot-undo-no-note"))?;
                if now.modified != modified {
                    return Err(said!("bot-undo-note-changed"));
                }
                let done = match was {
                    Some(body) => {
                        let req = tr::SaveNoteRequest {
                            note_id: id,
                            body,
                            modified: Some(modified),
                        };
                        self.remote_save_note(req, cx).map(|_| ())
                    }
                    None => self.remote_delete_note(&id, cx),
                };
                done.map_err(|e| sentence(&e.message))?;
            }
            Undo::Bot { id } => {
                let paused = self.bot(&id).map(|b| b.paused);
                if paused.ok_or_else(|| said!("bot-undo-no-bot"))? {
                    self.bot_control(&id, bots::Control::Resume, cx);
                }
            }
            Undo::Staff => {
                if self.staff().altered {
                    return Err(said!("bot-undo-staff-look"));
                }
                if !self.staff().muse_paused {
                    return Err(said!("bot-undo-staff-resumed"));
                }
                self.staff_pause(false, cx);
            }
            Undo::Connection { name } => {
                let all = &self.settings.tools.mcp_servers;
                if !all.iter().any(|s| s.name == name) {
                    return Err(said!("bot-undo-no-connection"));
                }
                self.set_mcp_enabled(&name, true, cx);
            }
        }
        Ok(())
    }
}

impl Deed {
    /// A deed about Trek, and no thread.
    fn of_trek(step: Step, words: Words) -> Deed {
        Deed {
            step,
            words,
            card: trek_i18n::Said::default(),
            undo: None,
            thread: None,
            project: PathBuf::new(),
        }
    }
}

fn takes(efforts: &[Effort], asked: Effort) -> String {
    let all: Vec<&str> = efforts.iter().map(|e| e.as_str()).collect();
    format!(
        "That model doesn't take {} effort. It takes: {}.",
        asked.as_str(),
        all.join(", ")
    )
}

fn notify_of(mode: &str) -> tr::NotifyMode {
    match mode {
        "off" => tr::NotifyMode::Off,
        "banner" => tr::NotifyMode::Banner,
        "sound" => tr::NotifyMode::Sound,
        _ => tr::NotifyMode::BannerAndSound,
    }
}

/// "Tue 5 Jan, 9:00 AM" here, for a time to come.
fn when(at: i64) -> Result<trek_i18n::Said, String> {
    use chrono::{Datelike as _, Timelike as _};
    if at <= now_ms() {
        return Err("That time has passed.".into());
    }
    let t = chrono::DateTime::from_timestamp_millis(at).ok_or("That isn't a time.")?;
    let t = t.with_timezone(&chrono::Local);
    let minute = format!("{:02}", t.minute());
    Ok(said!(
        "bot-muse-when",
        weekday = said!("time-weekday", weekday = t.weekday().number_from_monday()),
        day = t.day(),
        month = said!("time-month", month = t.month()),
        time = said!("time-clock", hour = t.hour(), minute = minute)
    ))
}

/// What goes in each of `entry`'s fields, as a card shows it, and where a key is sent when Muse
/// gave that.
fn filled_lines(entry: &mcp_catalog::Entry, values: &[Value]) -> trek_i18n::Said {
    let filled = || entry.asks.iter().zip(values);
    let to = filled().find_map(|(a, v)| match v {
        Value::Plain(url) if a.names_host() => Some(reply::host(url)),
        _ => None,
    });
    let key = filled().any(|(_, v)| matches!(v, Value::Key(_)));
    let mut all: Vec<trek_i18n::Said> = filled()
        .filter_map(|(a, v)| match v {
            Value::Nothing => None,
            Value::Plain(text) => Some(a.label().and(": ", text.as_str())),
            Value::Key(r) => Some(said!(
                "bot-muse-card-key-read",
                field = a.label(),
                reference = &r.text
            )),
        })
        .collect();
    if let Some(to) = to.filter(|_| key) {
        all.push(said!("bot-muse-card-key-sent", host = to));
    }
    joined(&all, "\n")
}

/// Read the keys `references` are for, off the main thread, and log that Trek did. They're known
/// to what cuts secrets out of everything Trek says from then on.
async fn keys(
    references: Vec<Reference>,
    account: Option<String>,
    event: audit::Event,
) -> Result<Vec<Zeroizing<String>>, String> {
    let (tx, rx) = async_channel::bounded(1);
    trek_core::runtime().spawn_blocking(move || {
        let log = |kind, detail: &str| {
            audit::note(audit::Event {
                kind: Some(kind),
                detail: detail.to_string(),
                ..event.clone()
            });
        };
        log(audit::Kind::Allowed, "");
        let read: Result<Vec<_>, String> = (references.iter())
            .map(|r| {
                let key = providers::fetch(r, account.as_deref())?;
                trek_core::secrets::remember_value("MUSE_CONNECTION_KEY", &key);
                Ok(key)
            })
            .collect();
        match &read {
            Ok(_) => log(audit::Kind::Used, ""),
            Err(why) => log(audit::Kind::Failed, why),
        }
        let _ = tx.send_blocking(read);
    });
    match rx.recv().await {
        Ok(Ok(keys)) => Ok(keys),
        // What a password manager answers may say more than that it couldn't.
        Ok(Err(_)) => Err("Trek couldn't read that key. Its password manager may be locked, or have nothing there.".into()),
        Err(_) => Err(CLOSING.into()),
    }
}
