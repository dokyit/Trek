//! What the user's answers to an agent's requests do beyond a yes or no: permission rules added
//! from a card, a typed reply that declines a card, and secrets an agent asks for.
//!
//! A secret comes through `request_secret` on Trek's own MCP server, not through the chat. The
//! card's value goes to a private file (`trek_core::session_secrets`) and the agent gets the path
//! and nothing more. It's never in a `Call`'s reply, an item, a notice, a log line or anything a
//! paired device is sent: a device is told only that a request is waiting. Since 0.4.68 a device
//! may answer it (`remote_answer`, `secret_answer`): the value comes in over its connection and
//! goes where the card's does, and still nothing that holds it goes out.

use super::{Item, LiveThread, PendingPermission, Workspace, WorkspaceEvent};
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use trek_agents::{AgentEvent, Command, Decision, Prompt};
use trek_core::permission_rules::{self, PermissionRule, RuleAction};
use trek_core::{RunState, session_secrets};
use trek_i18n::{Said, said, t};

/// Requests for a secret: their ids start so, which keeps them apart from an agent's own.
const ASK_PREFIX: &str = "trek-secret-ask-";

/// The most of an agent's reason a card shows.
const MAX_WHY: usize = 400;
/// The most of what an agent says a command is for.
const MAX_ABOUT: usize = 160;

/// An approval card's heading: who wants to do what. A bot's card, and Muse's, already says whose
/// it is (`title`): the agent in the thread isn't the one asking.
pub fn card_heading(agent: &str, request_id: &str, title: &str) -> String {
    match super::browser_use::is_bot_ask(request_id) {
        true => title.to_string(),
        false => t!(
            "approval-wants",
            agent = agent,
            title = crate::activity::title_label(title).shown()
        ),
    }
}

/// The id of a request that's Trek's own to ask: never one it gave before, in this run or an
/// earlier one. A card drawn elsewhere (another computer, a phone) may outlive the run that asked,
/// and its answer mustn't find another question under the same id.
pub(super) fn new_id(prefix: &str) -> String {
    format!("{prefix}{}", uuid::Uuid::new_v4().simple())
}

/// Why a message from elsewhere (the phone) can't go while a secret's card is up.
pub fn secret_waits_here() -> String {
    format!(
        "This thread is waiting for a secret, which goes in its card on {}. Decline the card there to say something else.",
        crate::words::words().this_computer
    )
}

/// The reply each request waits for, by its request id.
static ASKS: LazyLock<Mutex<HashMap<String, async_channel::Sender<Reply>>>> =
    LazyLock::new(Default::default);

/// The user answered request `request_id` with a plain decision: whether it was for a secret (and
/// has now been refused: this is only ever a no, the value comes through `secret_answer`).
pub(super) fn answered(request_id: &str, _decision: Decision) -> bool {
    if !request_id.starts_with(ASK_PREFIX) {
        return false;
    }
    if let Some(tx) = ASKS.lock().unwrap().remove(request_id) {
        let _ = tx.try_send(Reply::Done(Err(
            "The user declined to give it. Don't ask for it in chat: carry on without it, or say what you can't do."
                .into(),
        )));
    }
    true
}

/// What the agent is told once the value is saved.
fn saved_message(name: &str, path: &std::path::Path) -> String {
    let path = path.display();
    format!(
        "{name} is saved in the file {path}. Its value isn't in this conversation and must stay out of it. Use it by reading the file inside a command, such as `curl -H \"Authorization: Bearer $(cat '{path}')\" …` or `{name}=$(cat '{path}') some-command`. Never print or echo it, never read the file by itself, and never write it into a file that's tracked or shared. The file lasts until Trek quits: if it's gone, call request_secret again."
    )
}

/// Whether the card `request` is up because one of the user's rules says to ask, every time.
pub(super) fn a_rule_asks(ws: &Workspace, thread: &str, request: &PendingPermission) -> bool {
    let cwd = ws.thread(thread).and_then(|t| t.cwd.clone());
    let rules = thread_rules(ws, thread);
    request.call.as_ref().is_some_and(|call| {
        permission_rules::decide(&rules, call, cwd.as_deref())
            .is_some_and(|v| v.action == RuleAction::Ask)
    })
}

fn only_described(request: &PendingPermission) -> bool {
    request.call.as_ref().is_some_and(|c| c.described)
}

/// The rules for thread `thread`: a bot's own first (`super::bot_access`), then the user's.
pub(super) fn thread_rules(ws: &Workspace, thread: &str) -> Vec<permission_rules::PermissionRule> {
    let bot = ws.thread_bot(thread);
    // Another computer's rules, for a thread its agent started here (or one from that).
    let from_machine = bot.is_none().then(|| ws.rules_from_machines(thread));
    trek_agents::BotSession {
        asks_all: bot.as_ref().is_some_and(|b| b.asks_all),
        offline: bot.as_ref().is_some_and(|b| b.offline),
        searches: bot.as_ref().is_some_and(|b| b.searches),
        rules: match bot {
            Some(b) => b.rules(),
            None => from_machine.clone().unwrap_or_default(),
        },
        outside: ws.held_for_muse(thread),
        from_machine: from_machine.is_some_and(|r| !r.is_empty()),
    }
    .rules_before(&ws.settings.permissions.rules)
}

/// What the agent says, in its name: "Gemini says: …".
pub(super) fn agent_says(agent: &str, words: &str) -> Said {
    if words.trim().is_empty() {
        return said!("card-agent-says-nothing", agent = agent);
    }
    said!("card-agent-says", agent = agent, words = words)
}

/// The line under a card's command: what its agent says it's for.
pub fn about_line(agent: &str, request: &PendingPermission) -> Option<String> {
    let words = about_words(request)?;
    Some(trek_core::approval_text::shown(
        &agent_says(agent, &words).shown(),
    ))
}

/// The same line in English, as a phone reads what Trek says (docs/LOCALIZATION.md).
pub(crate) fn about_line_in_english(agent: &str, request: &PendingPermission) -> Option<String> {
    let words = about_words(request)?;
    let line = trek_i18n::said!("card-agent-says", agent = agent, words = words);
    Some(trek_core::approval_text::shown(line.as_str()))
}

fn about_words(request: &PendingPermission) -> Option<String> {
    let about = request.call.as_ref()?.about.as_deref()?;
    let one_line = about.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut words: String = one_line.chars().take(MAX_ABOUT).collect();
    if words.len() < one_line.len() {
        words.push('…');
    }
    (!words.trim().is_empty()).then_some(words)
}

/// Why a card is asked every time, with no "Allow for session".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EveryTime {
    /// The user's rule (or the bot's own), as Settings shows it.
    Rule(Said),
    /// What Trek always asks about, whatever the user's settings.
    Trek(Said),
}

impl EveryTime {
    /// The card's line about it.
    pub fn line(&self) -> String {
        match self {
            Self::Rule(rule) => t!("asks-always-rule", rule = rule.shown()),
            Self::Trek(what) => t!("asks-always", what = what.shown()),
        }
    }

    /// The rule, or what Trek asks about.
    pub fn what(&self) -> &str {
        match self {
            Self::Rule(rule) => rule,
            Self::Trek(what) => what,
        }
    }
}

/// What sending from the composer would do to the request on screen, for its quiet note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyNote {
    /// It declines an approval, and the words go with it.
    Declines,
    /// It keeps a plan from going ahead, and the words say why.
    KeepsPlanning,
    /// It won't go: a secret belongs in the card.
    SecretInCard,
    /// It answers the first open question, in the user's own words.
    Answers,
}

/// What the composer's message would do to `request`, if anything (a plan offered after its turn
/// is simply replaced by it).
fn note_for(request: &PendingPermission) -> Option<ReplyNote> {
    match &request.prompt {
        None => Some(ReplyNote::Declines),
        Some(Prompt::Questions(_)) => Some(ReplyNote::Answers),
        Some(Prompt::Plan(_)) if !request.after_turn => Some(ReplyNote::KeepsPlanning),
        // One the agent no longer waits on stays up: the words go to the agent all the same.
        Some(Prompt::Server(_)) if !request.after_turn => Some(ReplyNote::Declines),
        Some(Prompt::Secret { .. }) => Some(ReplyNote::SecretInCard),
        Some(_) => None,
    }
}

impl LiveThread {
    /// The cards a typed reply declines: approvals and plans waiting mid-turn. All of them, since
    /// the agent can't read the reply until it has its answers.
    fn declined_by_reply(&self) -> Vec<String> {
        self.permissions
            .iter()
            .filter(|p| {
                matches!(
                    note_for(p),
                    Some(ReplyNote::Declines | ReplyNote::KeepsPlanning)
                )
            })
            .map(|p| p.request_id.clone())
            .collect()
    }
}

impl Workspace {
    /// Save `id`'s transcript now, as a turn's end would.
    #[cfg(any(test, feature = "test-support"))]
    pub fn persist_for_test(&mut self, id: &str, cx: &mut Context<Self>) {
        self.persist_items(id, cx);
    }

    /// Add a rule (from a card's "Always allow…"), unless it's already there. It's in force from
    /// here on, in sessions already running, and listed in Settings › Permissions.
    pub fn add_permission_rule(&mut self, rule: PermissionRule, cx: &mut Context<Self>) {
        let rules = &mut self.settings.permissions.rules;
        if !rules.contains(&rule) {
            rules.push(rule);
        }
        self.save_settings(cx);
    }

    pub fn remove_permission_rule(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.settings.permissions.rules.len() {
            self.settings.permissions.rules.remove(index);
        }
        self.save_settings(cx);
    }

    /// Send from a composer, as the user's own typing: if it's waiting on the thread's card, the
    /// words decline it (`send_as` reads `typed_reply`). `follow`: how they said to send it, if
    /// they used the other key from their default.
    pub fn send_typed(
        &mut self,
        scope: &crate::workspace::Scope,
        text: String,
        images: Vec<std::path::PathBuf>,
        follow: Option<trek_core::settings::FollowUp>,
        cx: &mut Context<Self>,
    ) {
        self.typed_reply = true;
        // A board hears what's written beside it itself, whichever thread is shown there.
        let running = (self.thread_id_in(scope))
            .filter(|_| *scope != crate::workspace::Scope::Design)
            .map(str::to_string)
            .filter(|id| self.turn_running(id));
        match (follow, running) {
            (Some(follow), Some(id)) => self.send_as(&id, text, images, Some(follow), cx),
            _ => self.send_in(scope, text, images, cx),
        }
        self.typed_reply = false;
    }

    /// `send_typed` for thread `id` itself, saying how a message sent while a turn runs goes:
    /// what the phone's composer sends, which declines a card as the Mac's does.
    pub fn send_typed_to(
        &mut self,
        id: &str,
        text: String,
        images: Vec<std::path::PathBuf>,
        follow: Option<trek_core::settings::FollowUp>,
        cx: &mut Context<Self>,
    ) {
        self.typed_reply = true;
        self.send_as(id, text, images, follow, cx);
        self.typed_reply = false;
    }

    /// The quiet note the composer shows for thread `id`, if sending would answer its card.
    pub fn reply_note(&self, id: &str) -> Option<ReplyNote> {
        self.live.get(id)?.permissions.iter().find_map(note_for)
    }

    /// Thread `id` waits on a secret's card, whatever else waits with it. Words for it from
    /// anywhere but that card may be the secret itself, pasted in the wrong place.
    pub fn asks_for_secret(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|l| {
            l.permissions
                .iter()
                .any(|p| note_for(p) == Some(ReplyNote::SecretInCard))
        })
    }

    /// Whether the card `request_id` of `id` may be allowed for the rest of the session: not when
    /// one of the user's rules asks about it every time (the session would never ask again).
    pub fn session_approval_offered(&self, id: &str, request_id: &str) -> bool {
        // For Muse's message it's an hour (`Workspace::muse_hour`).
        if super::muse_control::offers_hour(request_id) {
            return true;
        }
        // Nor what Trek asks about on every call (an App Store Connect release; a passkey may
        // still be allowed for the session).
        if super::browser_use::never_for_session(request_id) || self.asks_always_for_muse(id) {
            return false;
        }
        // Nor a secret where someone else's words are behind a bot's work, or Muse's anyone's.
        if super::secret_use::each_time(request_id).is_some() {
            return false;
        }
        self.live
            .get(id)
            .and_then(|l| l.permissions.iter().find(|p| p.request_id == request_id))
            .is_none_or(|p| !only_described(p) && !a_rule_asks(self, id, p))
    }

    /// Why card `request_id` of `id` is asked every time, if it is.
    pub fn rule_asking(&self, id: &str, request_id: &str) -> Option<EveryTime> {
        let request = self
            .live
            .get(id)?
            .permissions
            .iter()
            .find(|p| p.request_id == request_id)?;
        if super::muse_control::offers_hour(request_id) {
            return None;
        }
        if super::muse_control::is_card(request_id) {
            return Some(EveryTime::Trek(super::muse_control::every_time_reason()));
        }
        if super::browser_use::is_bot_ask(request_id) {
            return Some(EveryTime::Trek(super::bot_access::every_call_reason()));
        }
        if super::purchase::is_card(request_id) || super::shop::is_card(request_id) {
            return Some(EveryTime::Trek(said!("asks-always-paid")));
        }
        if super::browser_use::never_for_session(request_id) {
            return Some(EveryTime::Trek(said!("asks-always-app-store")));
        }
        if let Some(why) = super::secret_use::each_time(request_id) {
            return Some(EveryTime::Trek(why.into()));
        }
        if request.prompt.is_none() && self.asks_always_for_muse(id) {
            return Some(EveryTime::Trek(super::muse_control::thread_reason()));
        }
        if only_described(request) {
            return Some(EveryTime::Trek(said!("asks-always-described")));
        }
        let cwd = self.thread(id).and_then(|t| t.cwd.clone());
        let rules = &thread_rules(self, id);
        let verdict = permission_rules::decide(rules, request.call.as_ref()?, cwd.as_deref())?;
        (verdict.action == RuleAction::Ask)
            .then(|| EveryTime::Rule(rules[verdict.rule].named().into()))
    }

    /// The user typed a reply while cards wait on `id`: they're declined, for the words to go
    /// straight to the agent as their reason. Whether any was.
    pub(super) fn decline_for_reply(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let waiting = self
            .live
            .get(id)
            .map(LiveThread::declined_by_reply)
            .unwrap_or_default();
        // Said first, so the agent doesn't go on to the next card before the words are there.
        if let Some(tx) = (self.live.get(id))
            .filter(|_| !waiting.is_empty())
            .and_then(|l| l.commands.as_ref())
        {
            let _ = tx.try_send(Command::Replying);
        }
        for request in &waiting {
            self.respond(id, request, Decision::Deny, cx);
        }
        !waiting.is_empty()
    }

    /// A message typed while a secret's card is up can't go: it's where a token pasted by
    /// mistake would land in the transcript for good. It goes back to the composer it came from
    /// (whichever window or pane shows the thread), and whether that happened.
    pub(super) fn hold_reply_for_secret(
        &mut self,
        id: &str,
        text: &str,
        images: &[std::path::PathBuf],
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.asks_for_secret(id) {
            return false;
        }
        cx.emit(WorkspaceEvent::Toast {
            message: t!("secret-in-card"),
            undo: None,
        });
        cx.emit(WorkspaceEvent::RestoreQueued {
            thread: id.to_string(),
            text: text.to_string(),
            images: images.to_vec(),
        });
        true
    }

    /// `request_secret` from `call.thread`'s agent: its card goes up, and the reply waits for it.
    pub(super) fn secret_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let text = |key: &str| {
            call.params
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_string()
        };
        let (name, why) = (text("name"), text("why"));
        self.ask_for_secret(&call.thread, &name, &why, call.reply, cx);
    }

    /// Put up thread `thread`'s card for secret `name`, with the agent's reason. `reply` hears
    /// the file's path, or that the user said no.
    pub fn ask_for_secret(
        &mut self,
        thread: &str,
        name: &str,
        why: &str,
        reply: async_channel::Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        if !session_secrets::valid_name(name) {
            let _ = reply.try_send(Reply::Done(Err(
                "name has to be a plain variable name, like GITHUB_TOKEN.".into(),
            )));
            return;
        }
        let why: String = why.split_whitespace().collect::<Vec<_>>().join(" ");
        let why: String = why.chars().take(MAX_WHY).collect();
        if why.is_empty() {
            let _ = reply.try_send(Reply::Done(Err(
                "why is required: say what it's for, so the user can decide.".into(),
            )));
            return;
        }
        if !self.live.contains_key(thread) {
            let _ = reply.try_send(Reply::Done(Err(
                "This thread isn't in Trek any more.".into()
            )));
            return;
        }
        let request_id = new_id(ASK_PREFIX);
        // Requests whose turn ended took their cards with them: their replies go too.
        {
            let open: Vec<String> = self
                .live
                .values()
                .flat_map(|l| l.permissions.iter().map(|p| p.request_id.clone()))
                .collect();
            let mut asks = ASKS.lock().unwrap();
            asks.retain(|id, _| open.contains(id));
            asks.insert(request_id.clone(), reply);
        }
        let Some(live) = self.live.get_mut(thread) else {
            return;
        };
        let prompt = Prompt::Secret {
            name: name.to_string(),
            why,
        };
        let title = said!("secret-card-name", name = name);
        let reason = super::attention::Why::asking(title.clone(), "", Some(&prompt));
        live.ask(PendingPermission {
            request_id,
            title,
            detail: Said::default(),
            prompt: Some(prompt),
            after_turn: false,
            call: None,
        });
        live.revision += 1;
        self.mutate_thread(thread, cx, |t| t.run_state = RunState::NeedsYou);
        let shown = self
            .thread(thread)
            .map(|t| t.title.as_str())
            .unwrap_or_default();
        let message = reason.alert(shown);
        cx.emit(WorkspaceEvent::Attention {
            message: message.into(),
            thread: thread.to_string(),
            button: None,
        });
        cx.notify();
    }

    /// The card's value: into the private file, and the agent told where. The transcript says the
    /// name was given; the value stays out of it, and comes out of whatever the agent prints.
    /// Whether it was saved: if not, the agent has been told to carry on without it.
    pub(crate) fn secret_answer(
        &mut self,
        id: &str,
        request_id: &str,
        value: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let value = value.trim();
        let name = self.live.get(id).and_then(|l| {
            l.permissions
                .iter()
                .find(|p| p.request_id == request_id)
                .and_then(|p| match &p.prompt {
                    Some(Prompt::Secret { name, .. }) => Some(name.clone()),
                    _ => None,
                })
        });
        let Some(name) = name.filter(|_| !value.is_empty()) else {
            return false;
        };
        let reply = ASKS.lock().unwrap().remove(request_id);
        let saved = session_secrets::save(id, &name, value);
        let kept = saved.is_ok();
        let Some(live) = self.live.get_mut(id) else {
            return kept;
        };
        live.settle_prompt(request_id);
        live.revision += 1;
        match saved {
            Ok(path) => {
                if let Some(tx) = reply {
                    let _ = tx.try_send(Reply::Done(Ok(
                        json!({ "text": saved_message(&name, &path) }),
                    )));
                }
                live.items.push(Item::Notice {
                    text: said!("notice-secret-saved", name = name),
                });
            }
            Err(e) => {
                if let Some(tx) = reply {
                    let _ = tx.try_send(Reply::Done(Err(format!(
                        "Trek couldn't save it ({}). Ask again, or carry on without it.",
                        e.kind()
                    ))));
                }
                cx.emit(WorkspaceEvent::Failure {
                    message: t!("secret-not-saved", name = name),
                });
            }
        }
        let (waiting, running) = (!live.permissions.is_empty(), live.turn_started.is_some());
        if !waiting {
            let state = if running {
                RunState::Working
            } else {
                RunState::Idle
            };
            self.mutate_thread(id, cx, |t| t.run_state = state);
        }
        self.persist_items(id, cx);
        cx.notify();
        kept
    }
}

/// Errors made outside the session event stream, including those from git and paired computers.
pub(crate) fn error_text(text: impl Into<Said>) -> Said {
    scrubbed(text.into(), &session_secrets::known())
}

/// `text` without the secrets' values, in its English and in what its message was given.
fn scrubbed(text: Said, secrets: &[(String, String)]) -> Said {
    text.rewritten(|s| session_secrets::scrub(s, secrets).into_owned())
}

/// `ev` with any of `secrets`' values taken out of what it says: an agent that reads its file and
/// prints it doesn't get it into the transcript, the store, a recap or the phone.
pub(super) fn scrub_event(ev: &mut AgentEvent, secrets: &[(String, String)]) {
    use session_secrets::scrub_string as clean;
    use trek_agents::{Billing, LimitScope, TaskEntry};
    use trek_core::steps::Change;

    match ev {
        AgentEvent::TextDelta(t) | AgentEvent::TextDone(t) | AgentEvent::ReasoningDelta(t) => {
            clean(t, secrets)
        }
        AgentEvent::Notice(t)
        | AgentEvent::Error(t)
        | AgentEvent::TurnComplete { error: Some(t) } => {
            *t = scrubbed(std::mem::take(t), secrets);
        }
        AgentEvent::Started { model, .. }
        | AgentEvent::Usage { model, .. }
        | AgentEvent::Billing(Billing::Plan(model)) => {
            if let Some(name) = model {
                clean(name, secrets);
            }
        }
        AgentEvent::LimitReached { message, scope, .. } => {
            clean(message, secrets);
            if let LimitScope::Model(name) = scope {
                clean(name, secrets);
            }
        }
        AgentEvent::LimitUsed { scope, .. } => {
            if let LimitScope::Model(name) = scope {
                clean(name, secrets);
            }
        }
        AgentEvent::Commands(commands) => {
            // The command name goes back to the agent verbatim. Omit one we can't show.
            commands.retain_mut(|command| {
                clean(&mut command.description, secrets);
                matches!(
                    session_secrets::scrub(&command.name, secrets),
                    std::borrow::Cow::Borrowed(_)
                )
            });
        }
        AgentEvent::ToolStarted { title, detail, .. }
        | AgentEvent::TaskStep { title, detail, .. } => {
            clean(title, secrets);
            clean(detail, secrets);
        }
        AgentEvent::ToolFinished { output, .. } | AgentEvent::TaskOutput { output, .. } => {
            clean(output, secrets)
        }
        AgentEvent::PermissionRequest {
            title,
            detail,
            prompt,
            call,
            ..
        } => {
            clean(title, secrets);
            clean(detail, secrets);
            if let Some(call) = call {
                clean(&mut call.target, secrets);
                if let Some(about) = &mut call.about {
                    clean(about, secrets);
                }
            }
            match prompt {
                Some(Prompt::Questions(questions)) => {
                    for question in questions {
                        clean(&mut question.header, secrets);
                        clean(&mut question.question, secrets);
                        for (label, description) in &mut question.options {
                            clean(label, secrets);
                            clean(description, secrets);
                        }
                    }
                }
                Some(Prompt::Plan(plan)) => clean(plan, secrets),
                // Trek creates these cards directly, outside the agent event stream.
                Some(Prompt::Secret { .. } | Prompt::Server(_)) | None => {}
            }
        }
        AgentEvent::TaskLog { entry, .. } => match entry {
            TaskEntry::Prompt(t) | TaskEntry::Text(t) => clean(t, secrets),
            TaskEntry::Call { title, detail, .. } => {
                clean(title, secrets);
                clean(detail, secrets);
            }
            TaskEntry::Result { output, .. } => clean(output, secrets),
        },
        AgentEvent::Task {
            description,
            activity,
            ..
        } => {
            if let Some(d) = description {
                clean(d, secrets);
            }
            if let Some(a) = activity {
                clean(a, secrets);
            }
        }
        AgentEvent::Background(tasks) => {
            for task in tasks {
                clean(&mut task.title, secrets);
            }
        }
        AgentEvent::Steps(change) => match change {
            Change::All(list) => list.iter_mut().for_each(|s| clean(&mut s.text, secrets)),
            Change::Add(said) => clean(&mut said.text, secrets),
            Change::Set { text, .. } => {
                if let Some(text) = text {
                    clean(text, secrets);
                }
            }
            Change::Remove(_) => {}
        },
        // Acknowledgments must match the original message. Session, tool and task
        // identifiers must also round-trip unchanged.
        AgentEvent::Read(_)
        | AgentEvent::Waits(_)
        | AgentEvent::Kept(_)
        | AgentEvent::Mark(_)
        | AgentEvent::Efforts { .. }
        | AgentEvent::Billing(Billing::Local | Billing::Metered)
        | AgentEvent::ToolLines { .. }
        | AgentEvent::PermissionResolved { .. }
        | AgentEvent::BackgroundWake(_)
        | AgentEvent::BackgroundGone
        | AgentEvent::DiffStat { .. }
        | AgentEvent::Context { .. }
        | AgentEvent::CompactsAt(_)
        | AgentEvent::Spending { .. }
        | AgentEvent::TaskResumed { .. }
        | AgentEvent::TurnBegan
        | AgentEvent::TurnComplete { error: None }
        | AgentEvent::Exited => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(prompt: Option<Prompt>, after_turn: bool) -> PendingPermission {
        PendingPermission {
            request_id: "r".into(),
            title: "t".into(),
            detail: Said::default(),
            prompt,
            after_turn,
            call: None,
        }
    }

    #[test]
    fn a_card_says_who_asks() {
        let muse = format!("{}1", crate::workspace::browser_use::MUSE_PREFIX);
        let title = "Muse wants to start this thread";
        assert_eq!(card_heading("Codex", &muse, title), title);
        assert_eq!(
            card_heading("Codex", "toolu_1", "Run command"),
            "Codex wants to: Run command"
        );
    }

    #[test]
    fn a_typed_reply_only_declines_what_it_should() {
        assert_eq!(note_for(&card(None, false)), Some(ReplyNote::Declines));
        assert_eq!(
            note_for(&card(Some(Prompt::Plan("p".into())), false)),
            Some(ReplyNote::KeepsPlanning)
        );
        // A plan offered after its turn: the next message replaces it, as it did.
        assert_eq!(note_for(&card(Some(Prompt::Plan("p".into())), true)), None);
        // A question takes the words as its answer, and the composer says so.
        assert_eq!(
            note_for(&card(Some(Prompt::Questions(vec![])), false)),
            Some(ReplyNote::Answers)
        );
        assert_eq!(
            note_for(&card(
                Some(Prompt::Secret {
                    name: "T".into(),
                    why: "w".into()
                }),
                false
            )),
            Some(ReplyNote::SecretInCard)
        );
    }

    /// Trek starts twice (two processes): no id of the first comes again in the second.
    #[test]
    fn an_id_never_comes_twice() {
        const CHILD: &str = "TREK_TEST_GIVES_IDS";
        let give = || (0..3).map(|_| new_id("trek-test-ask-")).collect::<Vec<_>>();
        if std::env::var_os(CHILD).is_some() {
            println!("\nids {}", give().join(" "));
            return;
        }
        let started = || {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "--nocapture"])
                .arg("workspace::permission_requests::tests::an_id_never_comes_twice")
                .env(CHILD, "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout).into_owned();
            let ids = said.lines().find_map(|l| l.strip_prefix("ids "));
            let ids: Vec<String> = (ids.unwrap_or_else(|| panic!("no ids: {said}")).split(' '))
                .map(str::to_string)
                .collect();
            ids
        };
        let mut all = [started(), started(), give()].concat();
        assert_eq!(all.len(), 9);
        for id in &all {
            // Nor can one be guessed.
            let own = id.strip_prefix("trek-test-ask-").expect("its prefix");
            assert_eq!(uuid::Uuid::parse_str(own).unwrap().get_version_num(), 4);
        }
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 9, "{all:?}");
    }

    #[test]
    fn a_requests_plain_answer_is_only_ever_a_no() {
        let (tx, rx) = async_channel::bounded(1);
        ASKS.lock().unwrap().insert(format!("{ASK_PREFIX}t1"), tx);
        assert!(!answered("toolu_1", Decision::Allow), "an agent's own");
        assert!(answered(&format!("{ASK_PREFIX}t1"), Decision::Allow));
        let Ok(Reply::Done(Err(why))) = rx.try_recv() else {
            panic!("no refusal");
        };
        assert!(why.contains("declined"), "{why}");
    }

    #[test]
    fn what_the_agent_is_told_has_the_path_and_how_to_use_it() {
        let text = saved_message("TOKEN", std::path::Path::new("/x/TOKEN"));
        assert!(
            text.contains("/x/TOKEN") && text.contains("$(cat '/x/TOKEN')"),
            "{text}"
        );
    }

    #[test]
    fn a_printed_secret_comes_out_of_everything_an_event_says() {
        use trek_agents::{Billing, CommandKind, LimitScope, Question, SlashCommand, TaskEntry};

        let value = uuid::Uuid::new_v4().to_string();
        let secrets = vec![("T".to_string(), value.clone())];
        let hidden = "[T hidden]";
        let mut call = permission_rules::Call::command("b", &value);
        call.about = Some(value.clone());
        let mut events = vec![
            AgentEvent::TextDelta(format!("a {value}")),
            AgentEvent::TextDone(format!("b {value}")),
            AgentEvent::ReasoningDelta(format!("c {value}")),
            AgentEvent::Notice(said!("error-session-crashed", why = format!("d {value}"))),
            AgentEvent::Error(said!("error-session-crashed", why = format!("e {value}"))),
            AgentEvent::TurnComplete {
                error: Some(said!("error-session-crashed", why = format!("e {value}"))),
            },
            AgentEvent::LimitReached {
                message: format!("limit {value}"),
                resets_at: None,
                scope: LimitScope::Model(value.clone()),
            },
            AgentEvent::LimitUsed {
                scope: LimitScope::Model(value.clone()),
                percent: 50.,
                resets_at: None,
            },
            AgentEvent::Started {
                native_id: "session".into(),
                model: Some(value.clone()),
            },
            AgentEvent::Usage {
                model: Some(value.clone()),
                tokens: Default::default(),
                cost: None,
            },
            AgentEvent::Billing(Billing::Plan(Some(value.clone()))),
            AgentEvent::Commands(vec![
                SlashCommand {
                    name: "build".into(),
                    description: value.clone(),
                    kind: CommandKind::Command,
                },
                SlashCommand {
                    name: value.clone(),
                    description: String::new(),
                    kind: CommandKind::Command,
                },
            ]),
            AgentEvent::ToolStarted {
                id: "i".into(),
                title: format!("curl {value}"),
                detail: format!("curl {value}"),
            },
            AgentEvent::ToolFinished {
                id: "i".into(),
                output: format!("out {value}"),
                ok: true,
            },
            AgentEvent::TaskOutput {
                id: "i".into(),
                output: format!("out {value}"),
            },
            AgentEvent::TaskStep {
                task: "i".into(),
                title: value.clone(),
                detail: value.clone(),
            },
            AgentEvent::PermissionRequest {
                request_id: "r".into(),
                title: value.clone(),
                detail: value.clone(),
                prompt: None,
                call: Some(call),
            },
            AgentEvent::Task {
                id: "i".into(),
                description: Some(value.clone()),
                activity: Some(value.clone()),
                tool_uses: None,
                done: None,
            },
        ];
        for entry in [
            TaskEntry::Prompt(value.clone()),
            TaskEntry::Text(value.clone()),
            TaskEntry::Call {
                id: "i".into(),
                title: value.clone(),
                detail: value.clone(),
            },
            TaskEntry::Result {
                id: "i".into(),
                output: value.clone(),
                ok: true,
            },
        ] {
            events.push(AgentEvent::TaskLog {
                task: "task".into(),
                entry,
            });
        }
        for prompt in [
            Prompt::Plan(value.clone()),
            Prompt::Questions(vec![Question {
                header: value.clone(),
                question: value.clone(),
                options: vec![(value.clone(), value.clone())],
                multi: false,
                secret: false,
            }]),
        ] {
            events.push(AgentEvent::PermissionRequest {
                request_id: "r".into(),
                title: "Review".into(),
                detail: String::new(),
                prompt: Some(prompt),
                call: None,
            });
        }
        for ev in &mut events {
            scrub_event(ev, &secrets);
            if let AgentEvent::Commands(commands) = ev {
                assert_eq!(commands.len(), 1);
                assert_eq!(commands[0].name, "build");
            }
            let shown = format!("{ev:?}");
            assert!(!shown.contains(&value), "{shown}");
            assert!(shown.contains(hidden), "{shown}");
        }
    }
}
