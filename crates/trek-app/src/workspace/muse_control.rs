//! Muse using Trek, the workspace's part (docs/muse.md; `trek_core::bots::muse_control` and
//! `muse_link` are the rest): keeping the line to the person's Worker, and answering Muse's calls.
//! What it looks at is `muse_looks.rs`, what it has done `muse_deeds.rs`.
//!
//! Every call is taken for someone else's until shown otherwise, as Muse reads email and web
//! pages. So here, whatever the Worker let through:
//!
//! - Muse is a second caller of what a phone calls, through one door
//!   ([`Workspace::muse_through`]): each request is looked up in `trek_remote::muse_policy`, which
//!   has a word on every one there is, and refused unless it was let through as far as that says.
//! - Muse sees and works in the projects the person let it into, and no others. Threads of bots,
//!   sub-agents, side chats, other computers and no project aren't there for it.
//! - What the policy wants a yes for puts a card up ([`Workspace::browser_ask_card`]), answered on
//!   this computer or the phone like any other, every time. Nothing Muse calls answers a card.
//! - Its threads are held to a bot's safe access ([`Workspace::thread_bot`]): they ask about
//!   edits and commands, and have no connections and none of Trek's tools. That's on the thread
//!   itself (`Thread::from_muse`), so it outlasts Muse, and ends only with the person's word for
//!   that thread (`Thread::muse_allowed`).

use super::Workspace;
use super::bot_staff::Word;
use super::browser_use::{MUSE_HOUR_PREFIX, MUSE_PREFIX};
use super::resume::ResumeState;
use gpui_kit::{Context, Task};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};
use trek_core::bots::http::Http;
use trek_core::bots::muse_control::{
    self as control, ANSWER_WITHIN, Control, Mode, Pace, State as Asked, said_by_muse,
};
use trek_core::bots::muse_says as says;
use trek_core::bots::muse_tools::{Call, Want};
use trek_core::bots::{self, Bot, muse_link as link, reply};
use trek_core::interrupted::RESUME_MESSAGE;
use trek_core::limit::CONTINUE;
use trek_core::orchestrate::is_wake;
use trek_core::rewind::ends_turn;
use trek_core::store::{Item, Thread, now_ms};
use trek_core::{AgentId, HandHolding};
use trek_i18n::said;
use trek_remote as tr;
use trek_remote::muse_policy::{About as PolicyAbout, Class, Facts, ruling};

/// What a card of Muse's says Trek always asks about.
pub fn every_time_reason() -> trek_i18n::Said {
    said!("asks-always-muse")
}

/// And what a card in one of its threads does ([`Workspace::asks_always_for_muse`]).
pub fn thread_reason() -> trek_i18n::Said {
    said!("asks-always-muse-threads")
}

/// Why what the person allowed isn't done.
pub(super) const CHANGED: &str = "Its agent or access changed while Muse waited.";
/// What a call is told that Trek is still at the first of.
pub(super) const PREPARING: &str = "Trek is still looking at what that would do. The same call again, with the same request_id, says how it stands.";

/// Whether card `request` asks about something of Muse's.
pub fn is_card(request: &str) -> bool {
    request.starts_with(MUSE_PREFIX)
}

/// Whether card `request` is one whose yes can be for an hour ([`Workspace::muse_hour`]).
pub fn offers_hour(request: &str) -> bool {
    request.starts_with(MUSE_HOUR_PREFIX)
}

/// What the button that says yes to more than card `request` alone is called.
pub fn more_label(request: &str) -> trek_i18n::Said {
    match offers_hour(request) {
        true => said!("approval-messages-hour"),
        false => said!("keys-allow-session"),
    }
}

/// How often a waiting call looks whether there's an answer.
const ANSWER_TICK: Duration = Duration::from_millis(100);

/// The line, and what's in flight. Nothing here is saved.
#[derive(Default)]
pub struct MuseState {
    link: Option<link::Link>,
    _line: Option<Task<()>>,
    /// Muse's key's hash, while the line's open: what a call's own is compared with.
    key: Option<String>,
    /// How the line stands. `None`: Muse can't use Trek.
    pub state: Option<link::State>,
    pub(super) pace: Pace,
    /// Calls waiting to hear what became of a request, by its id.
    pub(super) waiting: HashMap<String, Vec<async_channel::Sender<()>>>,
    /// Requests Trek is still finding out about, before there's anything to do or to ask.
    pub(super) preparing: HashSet<String>,
    /// Threads the person lets Muse message for a while: till when, and on what.
    pub(super) hours: HashMap<String, (Instant, RunsOn)>,
    /// By thread, Muse's words that may go and can't yet (the agent's being updated, the history
    /// read): the request they're of, and what they may run on.
    held: HashMap<String, (String, RunsOn)>,
    /// The Test button's answer. `None` inside: under way.
    pub test: Option<Option<Result<Duration, trek_i18n::Said>>>,
}

/// What a call is answered.
pub(super) type Answer = Result<String, String>;

/// A call's answer.
pub(super) enum Said {
    Now(Answer),
    /// Once the person has answered request `.0`, or it's done.
    When(String, async_channel::Receiver<()>),
    /// Once Trek has found out, or `.1` when that takes longer than a call has.
    Soon(async_channel::Receiver<Said>, Answer),
}

/// What a request is about (the policy's, without its borrow).
enum MuseAbout {
    Thread(String),
    Project(String),
    Notes,
    Trek,
}

/// The agent and access a card said: when either has changed by the yes, nothing is done.
pub(super) type RunsOn = (AgentId, HandHolding);

/// Trek's own words to an agent, that go on with the turn before them.
fn goes_on(text: &str) -> bool {
    [CONTINUE, RESUME_MESSAGE].contains(&text) || is_wake(text)
}

/// Whether `text`, a message a thread was sent, is Muse's: by itself, or after who the bot is, in
/// the first message of one of a bot's conversations (`TrekBot::first_message_remembering`).
fn its_words(text: &str) -> bool {
    said_by_muse(text).is_some() || (text.starts_with("You are ") && control::tells_muse(text))
}

/// Whether the last turn in `items` began with Muse's words (`Workspace::muse_began`), for a
/// thread none has started in since it was opened. A turn can end with nothing to show for it, so
/// the one after it may be taken for part of it.
fn began(items: &[Item]) -> bool {
    let (mut muse, mut open) = (false, false);
    for item in items {
        match item {
            Item::User {
                text, aside: false, ..
            } => {
                muse = its_words(text) || (muse && (open || goes_on(text)));
                open = true;
            }
            i if ends_turn(i) => open = false,
            _ => {}
        }
    }
    muse
}

/// Whether any of the last turn's messages is Muse's, an answer among them.
fn had_a_say(items: &[Item]) -> bool {
    let (mut muse, mut open) = (false, false);
    for item in items {
        match item {
            Item::User { text, aside, .. } => {
                if !aside {
                    muse &= open || goes_on(text);
                    open = true;
                }
                muse |= its_words(text);
            }
            i if ends_turn(i) => open = false,
            _ => {}
        }
    }
    muse
}

impl Workspace {
    // ---------- the permission ----------

    /// What Muse may do, if the person ever set it up.
    pub fn muse_control(&self) -> Option<&Control> {
        self.muse_bot()?.control.as_ref()
    }

    pub(super) fn muse_change(
        &mut self,
        change: impl FnOnce(&mut Control),
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
            return;
        };
        if let Some(b) = self.bot_mut(&id) {
            change(b.control.get_or_insert_default());
            self.bots_save();
            cx.notify();
        }
    }

    pub fn muse_set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.muse_change(|c| c.mode = mode, cx);
        if mode == Mode::Read {
            self.muse_recall(None, cx);
        }
    }

    pub fn muse_set_project(&mut self, project: &Path, on: bool, cx: &mut Context<Self>) {
        self.muse_change(|c| c.set_project(project, on), cx);
        self.muse_recall_unshared(cx);
    }

    /// Every project, those added later too, or the ones picked.
    pub fn muse_set_all_projects(&mut self, on: bool, cx: &mut Context<Self>) {
        self.muse_change(|c| c.all_projects = on, cx);
        self.muse_recall_unshared(cx);
    }

    /// The person's notes, read and written.
    pub fn muse_set_notes(&mut self, on: bool, cx: &mut Context<Self>) {
        self.muse_change(|c| c.notes = on, cx);
    }

    /// [`Self::muse_recall`] where the project isn't shared any more.
    fn muse_recall_unshared(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.muse_control() else { return };
        // A card about no project's thread is about Trek, and stays.
        let gone: Vec<String> = (self.threads.iter())
            .filter(|t| self.project_dir(t).is_some_and(|p| !c.allows(&p)))
            .map(|t| t.id.clone())
            .collect();
        self.muse_recall(Some(gone), cx);
    }

    /// What Muse asked for and hasn't got is off, in `only` or everywhere: its cards come
    /// down, a message of its that was allowed and hasn't gone yet doesn't go, and it messages
    /// no thread without a card.
    fn muse_recall(&mut self, only: Option<Vec<String>>, cx: &mut Context<Self>) {
        let threads: Vec<String> = match only {
            Some(only) => only,
            None => self.threads.iter().map(|t| t.id.clone()).collect(),
        };
        for (thread, card) in self.muse_cards() {
            if threads.contains(&thread) {
                self.browser_withdraw(&thread, &card, cx);
            }
        }
        for id in threads {
            self.bots.muse.hours.remove(&id);
            self.muse_unqueue(&id, cx);
            self.muse_unpause(&id, false, cx);
        }
        cx.notify();
    }

    /// Muse's words that wait in `thread` to go don't. What it asked for wasn't done then.
    fn muse_unqueue(&mut self, thread: &str, cx: &mut Context<Self>) {
        if let Some(live) = self.live.get_mut(thread) {
            live.queued.retain(|q| said_by_muse(&q.text).is_none());
            live.left_over.retain(|q| said_by_muse(&q.text).is_none());
        }
        let Some((request, _)) = self.bots.muse.held.remove(thread) else {
            return;
        };
        self.muse_settle(&request, Asked::Changed, cx);
        self.muse_drop_empty(thread, cx);
    }

    /// Muse's words just went to `thread`, as the person allowed on `on`. If they wait there,
    /// that's kept, to be looked at again when they go.
    pub(super) fn muse_hold(&mut self, thread: &str, request: &str, on: RunsOn) {
        let waits =
            |l: &super::LiveThread| l.queued.iter().any(|q| said_by_muse(&q.text).is_some());
        if self.live.get(thread).is_some_and(waits) {
            (self.bots.muse.held).insert(thread.into(), (request.into(), on));
        }
    }

    /// What waited in `thread` goes now. Muse's doesn't, if its agent or access has changed since
    /// it was allowed: that was for what the card said.
    pub(super) fn muse_look_again(&mut self, thread: &str, cx: &mut Context<Self>) {
        let Some((_, on)) = self.bots.muse.held.get(thread) else {
            return;
        };
        let now = self.thread(thread).map(|t| self.muse_runs_on(t));
        if now.as_ref() == Some(on) {
            self.bots.muse.held.remove(thread);
            return;
        }
        let title = self.thread(thread).map(|t| t.title.clone());
        self.muse_unqueue(thread, cx);
        if let Some(id) = self.muse_bot().map(|b| b.id.clone()) {
            let title = title.unwrap_or_default();
            let text = said!("bot-log-muse-changed", title = title);
            self.bot_note(&id, text, true);
        }
        cx.notify();
    }

    pub(super) fn muse_settle(&mut self, request: &str, state: Asked, cx: &mut Context<Self>) {
        self.muse_change(
            |c| {
                if let Some(r) = c.request_mut(request) {
                    (r.state, r.at) = (state, now_ms());
                }
            },
            cx,
        );
    }

    /// The same, with what came of it.
    pub(super) fn muse_came(
        &mut self,
        request: &str,
        state: Asked,
        came: String,
        cx: &mut Context<Self>,
    ) {
        self.muse_change(
            |c| {
                if let Some(r) = c.request_mut(request) {
                    (r.state, r.at, r.about.came) = (state, now_ms(), came);
                }
            },
            cx,
        );
    }

    /// What of Muse's waits for the end of `thread`'s pause doesn't go then. With `turn`, nor
    /// does the turn of its that was paused.
    fn muse_unpause(&mut self, thread: &str, turn: bool, cx: &mut Context<Self>) {
        let Some(p) = self.pause(thread) else { return };
        let queued = p.queued.iter().any(|q| said_by_muse(&q.text).is_some());
        let offline = p.offline;
        if !queued && !(turn && (self.held_for_muse(thread) || self.muse_began(thread))) {
            return;
        }
        self.update_pause(thread, cx, |p| {
            p.queued.retain(|q| said_by_muse(&q.text).is_none());
            // With nothing of the person's to send, it doesn't go on by itself.
            p.resume &= !p.queued.is_empty();
        });
        if offline && self.pause(thread).is_some_and(|p| !p.resume) {
            self.end_pause(thread, false, cx);
        }
    }

    /// Whether the turn `thread` is in, or was in last, began with Muse's words. What the person
    /// put into it since (an answer, a command, a word to steer it) doesn't make it theirs.
    pub(super) fn muse_began(&self, thread: &str) -> bool {
        let live = self.live.get(thread);
        if let Some(muse) = live.and_then(|l| l.muse_turn) {
            return muse;
        }
        match live.filter(|l| l.loaded) {
            Some(l) => began(&l.items[..]),
            None => (self.store.items(thread)).is_ok_and(|i: Vec<Item>| began(&i)),
        }
    }

    /// Whether Muse's words are in the turn `thread` is in, or was in last: they began it, or one of
    /// its agent's questions was answered with them.
    pub(super) fn muse_had_a_say(&self, thread: &str) -> bool {
        self.muse_began(thread)
            || match self.live.get(thread).filter(|l| l.loaded) {
                Some(l) => had_a_say(&l.items[..]),
                None => (self.store.items(thread)).is_ok_and(|i: Vec<Item>| had_a_say(&i)),
            }
    }

    /// Whether Muse has written in `thread`, in this turn or one before.
    pub(super) fn muse_wrote_in(&self, thread: &str) -> bool {
        let its = |i: &Item| matches!(i, Item::User { text, .. } if its_words(text));
        match self.live.get(thread).filter(|l| l.loaded) {
            Some(l) => l.items.iter().any(its),
            None => (self.store.items(thread)).is_ok_and(|i: Vec<Item>| i.iter().any(its)),
        }
    }

    /// Whether the turn `text` starts in `thread` is Muse's: its own words, Trek's to go on with a
    /// turn of its (a limit that reset, a sub-agent's answer, a quit that cut it off), or a task
    /// such a turn gives a sub-agent.
    pub(super) fn muse_begins(&self, thread: &str, text: &str) -> bool {
        let resumed =
            (self.interrupted.get(thread)).is_some_and(|o| o.state == ResumeState::Resuming);
        its_words(text)
            || ((resumed || goes_on(text)) && self.muse_began(thread))
            || (self.live.get(thread)).is_some_and(|l| l.muse_turn.is_none())
                && (self.delegations.get(thread)).is_some_and(|d| self.muse_began(&d.parent))
    }

    /// Everything Muse has at work stops, and nothing of it goes on later: whatever runs in a
    /// thread it started, and in the person's a turn its words began, with what that sent out.
    /// `why`: what the staff's page says ended its requests there.
    fn muse_halt(&mut self, why: trek_i18n::Said, cx: &mut Context<Self>) {
        self.muse_recall(None, cx);
        self.staff_stop_muses(&why, cx);
        // One a quit cut off isn't there to resume.
        for id in self.interrupted.keys().cloned().collect::<Vec<_>>() {
            if self.held_for_muse(&id) || self.muse_began(&id) {
                self.forget_interrupted(&id);
            }
        }
        // Sub-agents its turns sent out stop whatever the thread has gone on to since, and what
        // they had to say isn't told there.
        let sent: Vec<String> = (self.delegations.keys())
            .filter(|id| self.muse_began(id))
            .cloned()
            .collect();
        for id in &sent {
            self.drop_task(id, cx);
        }
        let (its, told): (Vec<String>, Vec<String>) = (self.live.keys())
            .filter(|id| !sent.contains(id))
            .cloned()
            .partition(|id| self.held_for_muse(id));
        let resume = self.resume_message();
        for id in its.iter().chain(&told) {
            let began = self.muse_began(id);
            let Some(live) = self.live.get_mut(id).filter(|_| began) else {
                continue;
            };
            // Trek's own word to go on, held until the agent can take it.
            (live.queued).retain(|q| !goes_on(&q.text) && q.text != resume);
        }
        for id in told {
            let began = self.muse_began(&id);
            let at_work = began && self.muse_busy(&id);
            let left: Vec<String> = (self.live.get(&id).iter())
                .flat_map(|l| l.background.iter().filter(|b| b.muse))
                .map(|b| b.task.id.clone())
                .collect();
            if !at_work && left.is_empty() {
                continue;
            }
            if let Some(live) = self.live.get_mut(&id).filter(|_| began) {
                live.muse_stopped = Some(Instant::now());
            }
            for task in &left {
                self.stop_background(&id, task, cx);
            }
            if at_work {
                self.interrupt(&id, cx);
            }
        }
        // Its own threads' sessions end: an agent may have a command running that it never told
        // Trek of. The next message there opens one again.
        for id in its {
            if self.live.get(&id).is_some_and(|l| l.commands.is_some()) || self.muse_busy(&id) {
                self.interrupt(&id, cx);
                self.stop_session(&id, cx);
            }
        }
        // Last, as a limit may have come with the stop.
        let paused: Vec<String> = (self.threads.iter())
            .filter(|t| t.paused.as_ref().is_some_and(|p| p.resume))
            .map(|t| t.id.clone())
            .collect();
        for id in paused {
            self.muse_unpause(&id, true, cx);
        }
    }

    /// The Worker written to its folder with a key of this Trek's, and the command that deploys
    /// it. What the Copy button does.
    pub fn muse_worker(&mut self, cx: &mut Context<Self>) -> Result<String, trek_i18n::Said> {
        (self.bots_are_here()).map_err(|e| trek_i18n::Said::of(e.as_ref()))?;
        let muse = self.muse_bot().ok_or_else(|| said!("bot-muse-add-first"))?;
        let id = muse.id.clone();
        self.muse_keys_here(&id)?;
        let failed = |e: &dyn std::fmt::Display| said!("bot-muse-no-worker", error = e.to_string());
        let keys = match control::read_keys(&id) {
            Some(k) => k,
            None => {
                let k = control::Keys::new();
                control::set_keys(&id, &k).map_err(|e| failed(&e))?;
                self.bot_keys_save(&id, cx);
                k
            }
        };
        let dir = control::worker_dir();
        control::write_worker(&dir, &keys).map_err(|e| failed(&e))?;
        Ok(control::deploy_command(&dir))
    }

    /// Whether Muse's keys can be read, and why not.
    fn muse_keys_here(&self, id: &str) -> Result<(), trek_i18n::Said> {
        if !bots::keys_at_hand(id) {
            return Err(said!("bot-muse-reading-keys"));
        }
        match control::keys_locked(id) {
            true => Err(said!("bot-muse-allow-first")),
            false => Ok(()),
        }
    }

    /// Turn it on with the Worker at `address`. It starts as it was left: read only and no
    /// project, the first time.
    pub fn muse_on(
        &mut self,
        address: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), trek_i18n::Said> {
        let worker = reply::check_relay(address)
            .map_err(|_| said!("bot-muse-bad-address", example = control::ADDRESS_HINT))?;
        self.muse_worker(cx)?;
        let was = self.muse_control().is_some_and(|c| c.on);
        self.muse_change(
            |c| {
                c.worker = worker;
                c.on = true;
            },
            cx,
        );
        if let Some(bot) = self.muse_bot().map(|b| b.id.clone()).filter(|_| !was) {
            self.bot_note(&bot, said!("bot-log-muse-on"), false);
        }
        self.muse_connect(cx);
        Ok(())
    }

    /// Turn it off: from now no call is answered, what waits on the person is dropped, and what
    /// Muse has at work stops. The Worker is told, to take Muse's key no more.
    pub fn muse_off(&mut self, cx: &mut Context<Self>) {
        self.muse_off_noted(said!("bot-log-muse-off"), cx);
    }

    /// [`Self::muse_off`], with what its Activity says of it.
    pub(crate) fn muse_off_noted(&mut self, note: trek_i18n::Said, cx: &mut Context<Self>) {
        if let Err(e) = self.bots_are_here() {
            if let Some(bot) = self.muse_bot().map(|b| b.id.clone()) {
                self.bot_failed(&bot, trek_i18n::Said::of(e.as_ref()), cx);
            }
            return;
        }
        let was = self.muse_control().is_some_and(|c| c.on);
        self.muse_disconnect(cx);
        self.muse_change(|c| c.on = false, cx);
        if let Some(bot) = self.muse_bot().map(|b| b.id.clone()).filter(|_| was) {
            self.bot_note(&bot, note, false);
        }
    }

    /// As if an hour had gone by, where a test asks for more than one has room for.
    #[cfg(any(test, feature = "test-support"))]
    pub fn muse_forget_pace(&mut self) {
        self.bots.muse.pace = Pace::default();
    }

    /// The line closed, its cards down, and the Worker told.
    fn muse_disconnect(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.muse_bot() else { return };
        let keys = bots::keys_at_hand(&bot.id)
            .then(|| control::read_keys(&bot.id))
            .flatten();
        let worker = (bot.control.as_ref()).map(|c| c.worker.clone());
        self.muse_hang_up();
        self.bots.muse.pace = Pace::default();
        self.muse_drop_waiting(false, cx);
        self.muse_halt(said!("bot-log-muse-was-off"), cx);
        if let (Some(keys), Some(worker)) = (keys, worker.filter(|w| !w.is_empty())) {
            trek_core::runtime().spawn(async move {
                if !link::turn_off(Http::shared(), &worker, &keys).await {
                    tracing::info!("muse: the Worker wasn't told it's off (Trek has stopped)");
                }
            });
        }
    }

    fn muse_hang_up(&mut self) {
        let muse = &mut self.bots.muse;
        (muse.link, muse._line, muse.key) = (None, None, None);
        (muse.state, muse.test) = (None, None);
        muse.hours.clear();
    }

    /// Both keys replaced: Muse's old one is refused from now, and Trek's goes as soon as the
    /// Worker has the new one. Whoever had the old one may have asked for what's waiting and
    /// what's running, so that stops as on Turn off.
    pub fn muse_replace_keys(&mut self, cx: &mut Context<Self>) -> Result<(), trek_i18n::Said> {
        (self.bots_are_here()).map_err(|e| trek_i18n::Said::of(e.as_ref()))?;
        let muse = self.muse_bot().ok_or_else(|| said!("bot-muse-add-first"))?;
        let id = muse.id.clone();
        self.muse_keys_here(&id)?;
        let mut keys = control::read_keys(&id).unwrap_or_default();
        keys.replace();
        control::set_keys(&id, &keys)
            .map_err(|e| said!("bot-muse-keys-kept", error = e.to_string()))?;
        self.bot_keys_save(&id, cx);
        // Deployed again from the folder, the Worker takes the new one too.
        let _ = control::write_worker(&control::worker_dir(), &keys);
        self.bot_note(&id, said!("bot-log-muse-key"), false);
        self.muse_drop_waiting(false, cx);
        self.muse_halt(said!("bot-log-muse-key-replaced"), cx);
        self.muse_connect(cx);
        cx.notify();
        Ok(())
    }

    /// What the person has to put right before Muse reaches Trek again, for its row in the list.
    pub fn muse_trouble(&self, bot: &Bot) -> Option<trek_i18n::Said> {
        let on = bot.control.as_ref().is_some_and(|c| c.on);
        match &self.bots.muse.state {
            Some(
                link::State::Refused
                | link::State::Locked
                | link::State::NotThere
                | link::State::Replaced,
            ) if on => Some(said!("bot-muse-trouble")),
            _ => None,
        }
    }

    /// Let macOS ask the person for the keys an earlier build of Trek saved, and connect.
    pub fn muse_unlock(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
            return;
        };
        let asked = cx
            .background_executor()
            .spawn(async move { control::unlock_keys(&id) });
        cx.spawn(async move |this, cx| {
            if asked.await {
                let _ = this.update(cx, |ws, cx| ws.muse_connect(cx));
            }
        })
        .detach();
    }

    /// Muse's key, to paste in its secure prompt.
    pub fn muse_key(&self) -> Option<String> {
        Some(control::read_keys(&self.muse_bot()?.id)?.muse)
    }

    /// Muse was removed: so is everything it could use Trek with (its keys go with the bot).
    pub(super) fn muse_forget(&mut self, bot: &str, cx: &mut Context<Self>) {
        if self.muse_bot().is_none_or(|b| b.id != bot) {
            return;
        }
        self.muse_disconnect(cx);
        let _ = std::fs::remove_dir_all(control::worker_dir());
    }

    // ---------- the line ----------

    /// At Trek's start: what waited on the person when it quit is dropped, and the line opened
    /// if it's on.
    pub(super) fn muse_begin(&mut self, cx: &mut Context<Self>) {
        if self.muse_control().is_some() && !self.second_here() {
            self.muse_drop_waiting(true, cx);
            self.muse_connect(cx);
        }
    }

    /// Nothing waits on the person any more: each card is taken down, whoever waited on it hears,
    /// and a thread made for one goes, as there's nothing in it. `began`: Trek just has.
    fn muse_drop_waiting(&mut self, began: bool, cx: &mut Context<Self>) {
        self.bots.muse.preparing.clear();
        let mut threads = vec![];
        let open = |r: &control::Request| matches!(r.state, Asked::Waiting | Asked::Doing);
        if (self.muse_control()).is_some_and(|c| c.requests.iter().any(open)) {
            self.muse_change(
                |c| {
                    for r in &mut c.requests {
                        // Under way when Trek quit: how far it got isn't known.
                        if r.state == Asked::Doing && began {
                            (r.state, r.at) = (Asked::Failed, now_ms());
                            r.about.came = "Trek quit while it was being done.".into();
                        }
                        if r.state == Asked::Waiting {
                            (r.state, r.at) = (Asked::Dropped, now_ms());
                            threads.push(r.about.thread.clone());
                        }
                    }
                },
                cx,
            );
        }
        for (thread, request) in self.muse_cards() {
            self.browser_withdraw(&thread, &request, cx);
        }
        for thread in threads {
            let title = self.thread(&thread).map(|t| t.title.clone());
            if let Some((bot, title)) = self.muse_bot().map(|b| b.id.clone()).zip(title) {
                let what = said!("rules-quoted", part = title);
                self.bot_note(&bot, said!("bot-log-muse-unanswered", what = what), false);
            }
            self.muse_drop_empty(&thread, cx);
        }
        for w in self.bots.muse.waiting.drain().flat_map(|(_, w)| w) {
            let _ = w.try_send(());
        }
    }

    /// Open the line, or open it again with what's set now. Off: closed.
    pub(super) fn muse_connect(&mut self, cx: &mut Context<Self>) {
        self.muse_hang_up();
        if self.second_here() {
            return;
        }
        let Some(bot) = self.muse_bot() else { return };
        let Some(worker) = (bot.control.as_ref())
            .filter(|c| c.on)
            .map(|c| c.worker.clone())
        else {
            return;
        };
        if !bots::keys_at_hand(&bot.id) {
            // Trek has just opened and is still reading them: it comes back here then.
            self.bots.muse.state = Some(link::State::Connecting);
            return;
        }
        let Some(keys) = control::read_keys(&bot.id) else {
            // None at all: it's deployed again, with the new ones that makes.
            self.bots.muse.state = Some(match control::keys_locked(&bot.id) {
                true => link::State::Locked,
                false => link::State::Refused,
            });
            cx.notify();
            return;
        };
        self.bots.muse.key = Some(keys.muse_hash());
        let (line, events) = link::open(worker, keys);
        self.bots.muse.link = Some(line);
        self.bots.muse.state = Some(link::State::Connecting);
        self.bots.muse._line = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |ws, cx| ws.muse_event(event, cx)).is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn muse_event(&mut self, event: link::Event, cx: &mut Context<Self>) {
        match event {
            link::Event::State(s) => {
                // A try after a failure doesn't take the reason off the page.
                let again = s == link::State::Connecting
                    && !matches!(self.bots.muse.state, None | Some(link::State::Connected));
                if !again && self.bots.muse.state.as_ref() != Some(&s) {
                    self.bots.muse.state = Some(s);
                    cx.notify();
                }
            }
            link::Event::KeysTaken => {
                let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
                    return;
                };
                if let Some(mut keys) = control::read_keys(&id) {
                    keys.taken();
                    match control::set_keys(&id, &keys) {
                        Ok(()) => self.bot_keys_save(&id, cx),
                        Err(e) => tracing::warn!("muse: couldn't keep the Worker's key: {e:#}"),
                    }
                }
            }
            link::Event::Call(call) => self.muse_call(call, cx),
        }
    }

    /// The whole way tried, as Muse would: its key, the Worker, this Trek, and back.
    pub fn muse_test(&mut self, cx: &mut Context<Self>) {
        let Some((worker, key)) = self
            .muse_control()
            .filter(|c| c.on)
            .map(|c| c.worker.clone())
            .zip(self.muse_key())
        else {
            return;
        };
        self.bots.muse.test = Some(None);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let said = link::test(Http::shared(), &worker, &key).await;
            let _ = this.update(cx, |ws, cx| {
                // Turned off meanwhile, there's nothing to say.
                if ws.bots.muse.test.is_some() {
                    ws.bots.muse.test = Some(Some(said));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ---------- what it may do ----------

    /// Whether Muse may still do anything but look. Why not, for Muse.
    pub(super) fn muse_may_act(&self) -> Result<(), String> {
        let computer = self.muse_place(false).computer;
        match self.muse_control() {
            Some(c) if !c.on => Err("Muse is turned off in Trek, so nothing was done.".into()),
            Some(c) if c.mode != Mode::Read => Ok(()),
            _ => Err(format!(
                "Muse may only look here, so nothing was done. That's changed in Trek on the {computer}: Bots, Muse, Settings."
            )),
        }
    }

    /// Whether what's easily undone happens without a card.
    pub(super) fn muse_runs_trek(&self) -> bool {
        self.muse_control()
            .is_some_and(|c| c.on && c.mode == Mode::Run)
    }

    /// What of `t` the policy has to know.
    pub(super) fn muse_facts_of(&self, t: &Thread) -> Facts {
        let (agent, level) = self.muse_runs_on(t);
        let above = level != HandHolding::Supervised;
        // One of the person's own has their connections, Trek's Browser and what they always
        // allow, so its agent can do things with a message that nobody is asked about.
        let held = self.held_for_muse(&t.id) && Self::muse_reads_held(&agent);
        Facts {
            unasked: above || !held,
            above,
            muse: false,
        }
    }

    /// Whether `project` is one Muse had cloned and the person has started nothing in: a start runs
    /// what somebody else put there, hooks and all.
    fn muse_strange(&self, project: &str) -> bool {
        let Some(p) = self.project(project) else {
            return true;
        };
        let at = |c: &std::path::PathBuf| {
            *c == p.path || crate::system::canonical(c).as_ref() == Some(&p.path)
        };
        let theirs = |t: &Thread| t.project_id.as_deref() == Some(project) && !t.from_muse;
        self.muse_control().is_some_and(|c| c.cloned.iter().any(at))
            && !self.threads.iter().any(theirs)
    }

    /// What the policy says of `req`, going by what's in it and what Trek knows of what it names:
    /// nothing whoever made it says.
    fn muse_ruling(&self, req: &tr::HostRequest) -> (Class, MuseAbout) {
        let mut facts = Facts::default();
        let about = ruling(req, facts).about;
        match req {
            tr::HostRequest::NewThread { req, .. } => {
                facts.above = req.access != Some(tr::Access::Supervised);
                let agent = AgentId::from_key(&req.agent);
                facts.unasked = facts.above
                    || !Self::muse_reads_held(&agent)
                    || self.muse_strange(&req.project_id);
            }
            tr::HostRequest::BotAction { req, .. } => {
                use tr::BotActionRequest as B;
                let (B::Pause { bot_id }
                | B::Resume { bot_id }
                | B::Remove { bot_id }
                | B::SetKey { bot_id, .. }
                | B::TakeOver { bot_id }
                | B::TurnOff { bot_id }) = req;
                facts.muse = self.muse_bot().is_none_or(|b| b.id == *bot_id);
            }
            tr::HostRequest::BotChat {
                req: tr::BotChatRequest { bot_id, .. },
                ..
            }
            | tr::HostRequest::BotSend {
                req: tr::BotSendRequest { bot_id, .. },
                ..
            }
            | tr::HostRequest::BotSeen {
                req: tr::BotSeenRequest { bot_id, .. },
                ..
            }
            | tr::HostRequest::BotEdit {
                req: tr::BotEditRequest { bot_id, .. },
                ..
            }
            | tr::HostRequest::BotPage { bot_id, .. } => {
                // One that isn't here is ruled as Muse itself: never.
                facts.muse = true;
                if let Some(b) = self.bot(bot_id) {
                    facts = self.muse_bot_facts(b);
                }
            }
            tr::HostRequest::StaffAction { req, .. } => {
                use tr::StaffActionRequest as S;
                let muse = |id: &String| self.muse_bot().is_none_or(|b| b.id == *id);
                facts.muse = match req {
                    S::Set { lead, members } => {
                        muse(lead) || members.iter().any(|m| muse(&m.bot_id))
                    }
                    S::AllowMore { bot_id } => bot_id.as_ref().is_some_and(muse),
                    S::Pause
                    | S::Resume
                    | S::Ask { .. }
                    | S::Stop { .. }
                    | S::GoOn { .. }
                    | S::Answer { .. }
                    | S::Skip { .. } => false,
                };
            }
            _ => {
                if let PolicyAbout::Thread(id) = about
                    && let Some(t) = self.thread(id)
                {
                    facts = self.muse_facts_of(t);
                }
            }
        }
        let r = ruling(req, facts);
        let about = match r.about {
            PolicyAbout::Thread(id) => MuseAbout::Thread(id.to_string()),
            PolicyAbout::Project(id) => MuseAbout::Project(id.to_string()),
            PolicyAbout::Notes => MuseAbout::Notes,
            PolicyAbout::Trek => MuseAbout::Trek,
        };
        (r.class, about)
    }

    /// What `req` needs before Muse has it.
    pub(super) fn muse_class(&self, req: &tr::HostRequest) -> Class {
        self.muse_ruling(req).0
    }

    /// The one way from Muse to what a phone calls. `req` goes no further unless the policy lets
    /// it through at `most`, and what it's about is shared with Muse.
    pub(super) fn muse_through(
        &mut self,
        req: tr::HostRequest,
        most: Class,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (class, about) = self.muse_ruling(&req);
        if class == Class::Never {
            return Err(self.muse_never());
        }
        if !self.muse_control().is_some_and(|c| c.on) {
            return Err("Muse is turned off in Trek, so nothing was done.".into());
        }
        if class > Class::Look {
            self.muse_may_act()?;
        }
        if class > most {
            return Err("That needs a yes in Trek first.".into());
        }
        match about {
            MuseAbout::Thread(id) => {
                // A sub-agent of Trek's goes by the thread that sent it out.
                let of = (self.thread(&id).and_then(|t| t.parent_id.clone())).unwrap_or(id);
                self.muse_thread(&of)?;
            }
            MuseAbout::Project(id) => {
                let shared = (self.project(&id))
                    .is_some_and(|p| self.muse_projects().iter().any(|(_, at)| *at == p.path));
                if !shared {
                    return Err("That project isn't shared with Muse.".into());
                }
            }
            MuseAbout::Notes => self.muse_may_see_notes()?,
            MuseAbout::Trek => {}
        }
        if let tr::HostRequest::Answer { req, .. } = &req {
            self.muse_answers(&req.thread_id, Some(&req.request_id));
        }
        // It's done by the time this is back, so its trail says whose word it was.
        if matches!(req, tr::HostRequest::StaffAction { .. }) {
            let word = match most {
                Class::Tap => Word::OwnerForMuse,
                _ => Word::Muse,
            };
            self.staff_on_word(word, |ws| ws.remote_request(req, cx));
            return Ok(());
        }
        self.muse_asks = true;
        // Muse's pick of a model is for that thread, or for new ones while the setting says so: it
        // isn't the user's choice for OpenCode.
        match req {
            tr::HostRequest::SetPrefs { req, reply } => {
                let _ = reply.send(self.remote_set_prefs(req, cx));
            }
            tr::HostRequest::SetSettings { change, reply } => {
                let _ = reply.send(self.remote_set_settings(change, cx));
            }
            req => self.remote_request(req, cx),
        }
        self.muse_asks = false;
        Ok(())
    }

    /// What's answered in `thread` next is Muse's, if it's `request` that is; `None`: it's over.
    pub(super) fn muse_answers(&mut self, thread: &str, request: Option<&str>) {
        if let Some(live) = self.live.get_mut(thread) {
            live.muse_answers = request.map(str::to_string);
        }
    }

    pub(super) fn muse_never(&self) -> String {
        format!(
            "That isn't Muse's to ask for. The user changes it themselves in Trek on the {}.",
            self.muse_place(false).computer
        )
    }

    pub(super) fn muse_may_see_notes(&self) -> Result<(), String> {
        match self.muse_control().is_some_and(|c| c.notes) {
            true => Ok(()),
            false => Err(format!(
                "The user's notes aren't shared with Muse. That's changed in Trek on the {}: Bots, Muse, Settings.",
                self.muse_place(false).computer
            )),
        }
    }

    // ---------- calls ----------

    /// Answer one of Muse's calls: now, or when it's been worked out or the person has answered,
    /// if that's soon.
    pub fn muse_call(&mut self, call: link::Call, cx: &mut Context<Self>) {
        let link::Call {
            key,
            tool,
            args,
            answer,
        } = call;
        let mut said = self.muse_answer(&key, &tool, &args, cx);
        if let Said::Now(said) = said {
            return match said {
                Ok(text) => answer.send(text, false),
                Err(why) => answer.send(why, true),
            };
        }
        cx.spawn(async move |this, cx| {
            let since = Instant::now();
            let said = loop {
                match said {
                    Said::Now(said) => break said,
                    Said::Soon(rx, late) => match within(&rx, since, cx).await {
                        Some(next) => said = next,
                        None => break late,
                    },
                    Said::When(request, rx) => {
                        within(&rx, since, cx).await;
                        break this
                            .update(cx, |ws, _| ws.muse_outcome(&request))
                            .unwrap_or_else(|_| Err("Trek is closing.".into()));
                    }
                }
            };
            match said {
                Ok(text) => answer.send(text, false),
                Err(why) => answer.send(why, true),
            }
        })
        .detach();
    }

    /// One call, checked here whatever the Worker checked, noted, and answered.
    fn muse_answer(&mut self, key: &str, tool: &str, args: &Value, cx: &mut Context<Self>) -> Said {
        let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
            return Said::Now(Err("Muse isn't in Trek any more.".into()));
        };
        let on = self.muse_control().is_some_and(|c| c.on);
        let known = |k: &String| control::same(key, k);
        if !on || !self.bots.muse.key.as_ref().is_some_and(known) {
            self.muse_note_once(&id, said!("bot-log-muse-old-key"), cx);
            return Said::Now(Err("Trek doesn't take this key any more.".into()));
        }
        if let Err(why) = self.bots.muse.pace.call(now_ms()) {
            self.muse_note_once(&id, said!("bot-log-muse-too-many"), cx);
            return Said::Now(Err(why));
        }
        let call = match Call::parse(tool, args) {
            Ok(c) => c,
            Err(why) => {
                // Why names what the call had in it, which is anyone's words.
                self.muse_note_once(&id, said!("bot-log-muse-unreadable"), cx);
                return Said::Now(Err(why));
            }
        };
        let label = self.muse_label(&call);
        let (want, request) = match &call {
            Call::Do { want, request } => (want, request),
            _ => {
                let said = self.muse_look(&call, &label, cx);
                if let Said::Now(answer) = &said {
                    self.muse_note_look(&label, answer.as_ref().err());
                }
                cx.notify();
                return said;
            }
        };
        // Asked before, under the same request id: nothing new comes of it.
        let again = self
            .muse_control()
            .is_some_and(|c| matches!(c.earlier(request, &call.what()), Ok(Some(_))));
        let said = self.muse_do(want, request, &call.what(), &label, cx);
        // What was done is noted where it's done, and a card's answer when it's given. A retry or
        // a refusal is minor: however many there are, what was done stays in sight.
        match &said {
            _ if again => {
                self.bot_note_minor(&id, said!("bot-log-muse-again", what = &label), false)
            }
            Said::Now(Err(why)) => {
                let note = said!("bot-log-muse-refused", what = &label, why = why);
                self.bot_note_minor(&id, note, true);
            }
            _ => {}
        }
        cx.notify();
        said
    }

    /// Note that Muse looked at something, or why it couldn't.
    pub(super) fn muse_note_look(&mut self, label: &trek_i18n::Said, why: Option<&String>) {
        let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
            return;
        };
        let text = match why {
            None => said!("bot-log-muse-allowed", what = label),
            Some(why) => said!("bot-log-muse-refused", what = label, why = why),
        };
        self.bot_note_minor(&id, text, why.is_some());
    }

    /// Note a refusal once, not for each of a flood.
    fn muse_note_once(&mut self, id: &str, text: trek_i18n::Said, cx: &mut Context<Self>) {
        let last = self.bots.log(id).and_then(|l| l.activity.last());
        if last.is_none_or(|l| l.text != text) {
            self.bot_note_minor(id, text, true);
            cx.notify();
        }
    }

    /// What the Activity calls a call, with the thread or project it's about: only one Muse may
    /// see.
    fn muse_label(&self, call: &Call) -> trek_i18n::Said {
        let label = call.label();
        let thread = match call {
            Call::ReadThread { thread, .. } => Some(thread.as_str()),
            // Where, and not the thread, which goes by its own title once it's answered.
            Call::Do {
                want: Want::Start { project, .. },
                ..
            } => {
                return match self.muse_project(project) {
                    Ok(p) => said!("bot-muse-in-project", what = label, project = p.0),
                    Err(_) => label,
                };
            }
            Call::Do { want, .. } => want.thread(),
            _ => None,
        };
        match thread.and_then(|t| self.muse_thread(t).ok()) {
            Some((t, _)) => label.and(" ", said!("rules-quoted", part = &t.title)),
            None => label,
        }
    }

    /// Do what Muse asks, put it to the person, or say why neither.
    fn muse_do(
        &mut self,
        want: &Want,
        request: &str,
        what: &str,
        label: &trek_i18n::Said,
        cx: &mut Context<Self>,
    ) -> Said {
        if let Err(why) = self.muse_may_act() {
            return Said::Now(Err(why));
        }
        // A retry gets what became of the first, or waits for it again.
        let earlier = self.muse_control().map(|c| c.earlier(request, what));
        match earlier {
            Some(Err(why)) => return Said::Now(Err(why)),
            Some(Ok(Some(r))) => {
                return match r.state {
                    Asked::Waiting | Asked::Doing => self.muse_wait(request),
                    _ => Said::Now(self.muse_outcome(request)),
                };
            }
            _ => {}
        }
        if self.bots.muse.preparing.contains(request) {
            return Said::Now(Ok(PREPARING.into()));
        }
        let done = match want {
            Want::Start {
                project,
                prompt,
                on,
            } => self.muse_start(project, prompt, on, request, what, cx),
            Want::Send { thread, message } => self.muse_send(thread, message, request, what, cx),
            Want::Stop { thread } => self.muse_stop(thread, request, what, cx),
            _ => return self.muse_want(want, request, what, label, cx),
        };
        self.muse_said(done, request)
    }

    /// What a request just made is answered: what came of it, or that once there's something.
    pub(super) fn muse_said(&mut self, done: Result<Asked, String>, request: &str) -> Said {
        match done {
            Err(why) => Said::Now(Err(why)),
            Ok(Asked::Waiting | Asked::Doing) => self.muse_wait(request),
            Ok(_) => Said::Now(self.muse_outcome(request)),
        }
    }

    /// Hear when request `id` is answered.
    fn muse_wait(&mut self, id: &str) -> Said {
        let (tx, rx) = async_channel::bounded(1);
        let waiting = self.bots.muse.waiting.entry(id.to_string()).or_default();
        waiting.retain(|w| !w.is_closed());
        waiting.push(tx);
        Said::When(id.to_string(), rx)
    }

    /// What became of request `id`, for Muse.
    fn muse_outcome(&self, id: &str) -> Answer {
        let found = self.muse_control().and_then(|c| {
            let id = control::digest(id);
            c.requests.iter().find(|r| r.is(&id))
        });
        let Some(r) = found else {
            return Err("Trek no longer has that request.".into());
        };
        let thread = (self.muse_thread(&r.about.thread).ok()).map(|(t, p)| self.muse_told(t, &p));
        let said = says::outcome(
            &self.muse_asked(r),
            thread.as_ref(),
            self.muse_place(true),
            self.muse_place(false),
            now_ms(),
        );
        match r.state {
            Asked::Failed => Err(said),
            _ => Ok(said),
        }
    }
}

/// What `rx` brings before the time a call has is over. `None`: nothing did.
async fn within<T>(
    rx: &async_channel::Receiver<T>,
    since: Instant,
    cx: &mut gpui_kit::AsyncApp,
) -> Option<T> {
    for _ in 0..ANSWER_WITHIN.as_millis() / ANSWER_TICK.as_millis() {
        match rx.try_recv() {
            Ok(v) => return Some(v),
            // The word itself comes as the sender's going.
            Err(async_channel::TryRecvError::Closed) => return None,
            Err(async_channel::TryRecvError::Empty) => {}
        }
        if since.elapsed() >= ANSWER_WITHIN {
            return None;
        }
        cx.background_executor().timer(ANSWER_TICK).await;
    }
    rx.try_recv().ok()
}

#[cfg(test)]
mod tests {
    use super::{CONTINUE, RESUME_MESSAGE, began};
    use trek_core::bots::muse_control::from_muse;
    use trek_core::store::Item;

    fn said(text: &str) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        }
    }

    #[test]
    fn whose_the_last_turn_is() {
        let muse = || said(&from_muse("Fix it"));
        let end = || Item::TurnEnd {
            at: 1,
            took_secs: 1,
        };
        assert!(!began(&[]) && !began(&[said("hi")]) && began(&[muse()]));
        // Steered by the person, gone on with after a limit, a quit or a sub-agent: still Muse's.
        for more in [
            "and the docs",
            CONTINUE,
            RESUME_MESSAGE,
            "[Trek] Sub-agent x",
        ] {
            assert!(began(&[end(), muse(), said(more)]), "{more}");
        }
        for more in [CONTINUE, RESUME_MESSAGE, "[Trek] Sub-agent x"] {
            assert!(began(&[muse(), end(), said(more)]), "{more}");
            assert!(!began(&[said("hi"), end(), said(more)]), "{more}");
            assert!(!began(&[muse(), end(), said("hi"), end(), said(more)]));
        }
        // The person's next turn is theirs.
        assert!(!began(&[muse(), end(), said("and the docs")]));
        assert!(began(&[said("hi"), end(), muse()]));
    }
}
