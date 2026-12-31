//! A chat app as a way in to a Trek bot (`trek_core::bots::gateway` has the rules): someone
//! paired with a Telegram bot writes to it, and the Trek bot that answers for it does the work
//! here, in a thread, and answers in the chat.
//!
//! - **Reading** is a long poll that starts again the moment it ends, so a message arrives in a
//!   second or two. When the network goes (sleep, a train) it tries again after 2 s, 4 s, up to a
//!   minute, and says so in the bot's settings; messages wait at Telegram meanwhile.
//! - **A chat is a thread** of the answering bot's, kept in `Link::threads`. `/new` starts
//!   another.
//! - **While it works** the bot shows as writing, and after a few seconds one quiet line says
//!   which step it's on, changed in place. The answer comes as ordinary messages, cut to fit,
//!   with the files it named.
//! - **Approvals and questions** come with buttons. Whichever answers first, the chat or Trek,
//!   settles it, and the other says so.
//!
//! Only what a paired person writes reaches an agent. Everyone else's words are kept and shown,
//! as before, and start nothing.

use super::bots::{ALERT_PREFIX, By};
use super::{ThreadState, Workspace, WorkspaceEvent};
use gpui_kit::{AppContext as _, Context, Task};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_agents::{Decision, Prompt};
use trek_core::bots::gateway::{self, Chat, Event, FileKind, Pressed, Said, Say, Step, words};
use trek_core::bots::http::{Http, Transport};
use trek_core::bots::{self, Author, Bot, Credential, Message, Platform};
use trek_core::store::{Item, ToolStatus, now_ms};
use trek_i18n::{said, t};

/// How long a read waits at the chat app for something to arrive, in seconds.
const WAIT: u64 = 25;
/// How often the bot is shown as writing while it works (Telegram shows it for five seconds).
const TYPING_EVERY: Duration = Duration::from_secs(4);
/// How long a turn runs before the chat gets a line saying what step it's on.
const PROGRESS_AFTER: Duration = Duration::from_secs(6);
/// The least time between changes to that line.
const PROGRESS_EVERY: Duration = Duration::from_secs(3);
/// How often chats with work under way are looked at.
const WATCH: Duration = Duration::from_secs(1);
/// The longest wait between tries to reach the chat app, in seconds.
const BACKOFF_MOST: u64 = 60;

/// How reading a chat app's bot is going.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    Connected,
    /// It couldn't be reached: trying again at `next` (ms).
    Retrying {
        why: trek_i18n::Said,
        tries: u32,
        next: i64,
    },
    /// The chat app refused the bot's token.
    Refused(trek_i18n::Said),
}

/// The line that says what a working bot is doing, in a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Progress {
    None,
    /// Being sent: its id isn't known yet.
    Sending,
    Shown(String),
}

/// A chat with work under way.
struct Run {
    bot: String,
    chat: String,
    /// The message it answers (in a group, so it's clear whom).
    reply_to: Option<String>,
    started: Instant,
    typed: Option<Instant>,
    progress: Progress,
    progress_text: String,
    progress_at: Instant,
    /// The requests already put to the chat.
    asked: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AskKind {
    Approval,
    Plan,
    /// The agent's questions, one put at a time: which one is up, and the answers so far.
    Questions {
        questions: Vec<(String, Vec<String>)>,
        index: usize,
        answers: Vec<(String, String)>,
    },
}

/// Something asked in a chat, waiting on a button or a typed answer.
#[derive(Debug, Clone)]
struct Ask {
    bot: String,
    chat: String,
    thread: String,
    request: String,
    /// The chat message its buttons are under (empty until it's sent).
    message: String,
    title: String,
    kind: AskKind,
}

#[derive(Default)]
pub struct GatewayState {
    /// Pairing codes on offer and wrong tries, by bot: while Trek runs only.
    doors: HashMap<String, gateway::Door>,
    /// How reading each chat app's bot goes.
    pub reading: HashMap<String, Reading>,
    /// Stand-ins for a platform's network (tests, the isolated app's demo).
    stand_ins: HashMap<Platform, Arc<dyn Transport>>,
    runs: HashMap<String, Run>,
    /// What's asked in chats, by the mark its buttons carry.
    asks: HashMap<String, Ask>,
    watch: Option<Task<()>>,
}

/// A file's name made safe to save under: letters, digits, dots, dashes, and never a hidden
/// file's name (no dot first).
fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') => c,
            _ => '_',
        })
        .take(80)
        .collect();
    let s = s.trim_start_matches(['.', '_']);
    match s.trim_matches('.').is_empty() {
        true => "file".into(),
        false => s.to_string(),
    }
}

/// What the last turn of a transcript came to: what the bot said last, and an error if it
/// ended in one.
fn last_answer(items: &[Item]) -> (String, Option<String>) {
    let from = items
        .iter()
        .rposition(|i| matches!(i, Item::User { aside: false, .. }))
        .unwrap_or(0);
    let mut answer = String::new();
    let mut error = None;
    for item in &items[from..] {
        match item {
            Item::Assistant { text } if !text.trim().is_empty() => answer = text.trim().to_string(),
            Item::Error { text } => error = Some(text.to_string()),
            _ => {}
        }
    }
    (answer, error)
}

/// The step a working thread is on: the tool running now, else the last one it ran.
fn current_step(items: &[Item]) -> Option<String> {
    let from = items
        .iter()
        .rposition(|i| matches!(i, Item::User { aside: false, .. }))
        .unwrap_or(0);
    let tools = || {
        items[from..].iter().rev().filter_map(|i| match i {
            Item::Tool { title, status, .. } if !title.trim().is_empty() => {
                Some((title.trim().to_string(), *status))
            }
            _ => None,
        })
    };
    tools()
        .find(|(_, s)| *s == ToolStatus::Running)
        .or_else(|| tools().next())
        .map(|(t, _)| t)
}

/// An answer without its `Remember:` lines: those are for the bot's memory, not the person.
fn without_memory(answer: &str) -> String {
    let mut fenced = false;
    answer
        .lines()
        .filter(|l| {
            if l.trim_start().starts_with("```") {
                fenced = !fenced;
            }
            fenced || bots::memory::learned(l).is_empty()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One line of at most `n` characters.
fn line(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match one.chars().count() > n {
        true => format!("{}…", one.chars().take(n).collect::<String>()),
        false => one,
    }
}

impl Workspace {
    // ---------- which network ----------

    /// Use `transport` in place of the network for `platform`'s bots (tests, the isolated app's
    /// demo).
    pub fn bots_stand_in(&mut self, platform: Platform, transport: Arc<dyn Transport>) {
        self.bots.gateway.stand_ins.insert(platform, transport);
    }

    /// Reach `platform` over the network again.
    #[cfg(feature = "shots")]
    pub fn bots_stand_in_clear(&mut self, platform: Platform) {
        self.bots.gateway.stand_ins.remove(&platform);
    }

    pub(super) fn bots_transport(&self, platform: Platform) -> Arc<dyn Transport> {
        self.bots
            .gateway
            .stand_ins
            .get(&platform)
            .cloned()
            .unwrap_or_else(Http::shared)
    }

    /// `bot`'s platform as a chat app, when it is one.
    pub(super) fn bot_chat(&self, bot: &Bot) -> Option<Arc<dyn Chat>> {
        bots::chat(bot.platform, self.bots_transport(bot.platform))
    }

    // ---------- what the page asks ----------

    /// The chat app bots that Trek bot `id` answers for.
    pub fn bot_reached_from(&self, id: &str) -> Vec<Bot> {
        self.bots
            .bots
            .iter()
            .filter(|b| {
                b.link
                    .as_ref()
                    .is_some_and(|l| l.answers.as_deref() == Some(id))
            })
            .cloned()
            .collect()
    }

    /// Every thread that is or was a chat's.
    pub(super) fn chat_threads(&self) -> HashSet<String> {
        self.bots
            .bots
            .iter()
            .filter_map(|b| b.link.as_ref())
            .flat_map(|l| l.threads.values().chain(&l.past).cloned())
            .collect()
    }

    /// Where a Trek bot's thread gets its asks from, when that's a chat app: "Telegram · Trek
    /// Helper".
    pub fn bot_thread_chat(&self, thread: &str) -> Option<String> {
        let bot = self
            .bots
            .bots
            .iter()
            .find(|b| b.link.as_ref().is_some_and(|l| l.knows(thread)))?;
        Some(format!("{} · {}", bot.platform.label(), bot.name))
    }

    /// Whether someone other than the owner has written in `thread`, one of a Trek bot's own:
    /// whoever reaches it from a chat app (the owner too: the app can't say who that is), a
    /// plugin, or an event it was started by. Once so it stays so, as their words stay in what the bot goes on from.
    pub(super) fn bot_hears_others(&self, thread: &str) -> bool {
        if self.bot_thread_chat(thread).is_some() || self.event_thread(thread) {
            return true;
        }
        let marked = (self.bots.bots.iter())
            .filter_map(|b| b.trek.as_ref())
            .any(|t| t.others.iter().any(|t| t == thread));
        // One from before they were marked, whose chat app's bot is gone: its first message says.
        let first = |items: &[Item]| {
            (items.iter().find_map(|i| match i {
                Item::User { text, .. } => Some(gateway::briefed(text)),
                _ => None,
            }))
            .unwrap_or(false)
        };
        marked
            || match self.live.get(thread).filter(|l| l.loaded) {
                Some(l) => first(&l.items),
                // One that can't be read isn't known to be the owner's alone.
                None => (self.store.items(thread)).map_or(true, |i: Vec<Item>| first(&i)),
            }
    }

    /// Someone other than the owner writes in `thread`: kept, when it's one of a Trek bot's own.
    pub(crate) fn bot_others_write(&mut self, thread: &str) {
        let its = (self.bots.bots.iter_mut())
            .filter_map(|b| b.trek.as_mut())
            .find(|t| t.threads.iter().any(|t| t == thread));
        if let Some(trek) = its
            && !trek.others.iter().any(|t| t == thread)
        {
            trek.others.push(thread.to_string());
            self.bots_save();
        }
    }

    /// Try to reach `id`'s chat app now, rather than when the next try is due.
    pub fn bot_retry(&mut self, id: &str, cx: &mut Context<Self>) {
        self.gateway_reset(id);
        self.bot_poll(id, cx);
        cx.notify();
    }

    /// Whether a Trek bot answers `chat` of `bot`'s: one of its people's, or a group it works in.
    pub fn bot_answers_chat(&self, bot: &Bot, chat: &str) -> bool {
        bot.link.as_ref().is_some_and(|l| {
            l.answers.is_some() && (l.paired(chat) || l.threads.contains_key(chat))
        })
    }

    /// The thread behind `chat` of `bot`'s, while it's there.
    pub fn bot_chat_thread(&self, bot: &Bot, chat: &str) -> Option<String> {
        bot.link
            .as_ref()
            .and_then(|l| l.threads.get(chat))
            .filter(|t| self.thread(t).is_some())
            .cloned()
    }

    /// The pairing code on offer for `id`, a new one when the last ran out or was used.
    pub fn bot_pair_code(&mut self, id: &str) -> gateway::Code {
        self.bots
            .gateway
            .doors
            .entry(id.to_string())
            .or_default()
            .offer(now_ms())
    }

    /// The link that opens `bot` in its chat app and pairs whoever presses Start.
    pub fn bot_pair_link(&mut self, bot: &Bot) -> String {
        let code = self.bot_pair_code(&bot.id);
        bots::telegram::pair_link(&bot.detail, &code.code)
    }

    /// How reading `bot` is going, in words, and whether that's a problem.
    pub fn bot_reading(&self, bot: &Bot) -> (String, bool) {
        let app = bot.platform.label();
        if self.bot_halted(bot) {
            return (t!("bot-reading-paused", app = app), false);
        }
        if let Some(words) = self.bot_conflict_words(&bot.id) {
            return (words.shown().into_owned(), true);
        }
        match self.bots.gateway.reading.get(&bot.id) {
            Some(Reading::Connected) => (t!("bot-reading-connected", app = app), false),
            Some(Reading::Retrying { why, next, .. }) => {
                let secs = ((next - now_ms()) / 1000).max(1);
                (
                    t!(
                        "bot-reading-retrying",
                        app = app,
                        why = why.shown().trim_end_matches('.'),
                        seconds = secs
                    ),
                    true,
                )
            }
            Some(Reading::Refused(why)) => (why.shown().into_owned(), true),
            None => (t!("bot-reading-connecting", app = app), false),
        }
    }

    /// What to tell the user while something else takes bot `id`'s messages (Telegram's 409):
    /// a webhook, another program, or another program that still reads it after Take over.
    pub fn bot_conflict_words(&self, id: &str) -> Option<trek_i18n::Said> {
        let webhook = *self.bots.conflicts.get(id)?;
        Some(match !webhook && self.bots.took_over.contains(id) {
            true => said!("bot-conflict-still"),
            false => bots::Error::Conflict { webhook }.said(),
        })
    }

    /// The one line over a chat while `bot` can't be reached: short, as the reason is in its
    /// settings.
    pub fn bot_unreached(&self, bot: &Bot) -> trek_i18n::Said {
        let app = bot.platform.label();
        let secs = match self.bots.gateway.reading.get(&bot.id) {
            Some(Reading::Retrying { next, .. }) => ((next - now_ms()) / 1000).max(1),
            _ => 1,
        };
        said!("bot-unreached", app = app, seconds = secs)
    }

    /// Whether `bot` can't be reached right now, after more than one try.
    pub fn bot_offline(&self, bot: &Bot) -> bool {
        matches!(
            self.bots.gateway.reading.get(&bot.id),
            Some(Reading::Retrying { tries, .. }) if *tries > 1
        )
    }

    fn link_mut(&mut self, id: &str) -> Option<&mut gateway::Link> {
        self.bot_mut(id)
            .map(|b| b.link.get_or_insert_with(Default::default))
    }

    /// Which Trek bot answers for chat app bot `id` (`None`: the user does, from Trek).
    pub fn bot_set_answers(&mut self, id: &str, answers: Option<String>, cx: &mut Context<Self>) {
        let name = answers
            .as_deref()
            .and_then(|a| self.bot(a))
            .map(|b| b.name.clone());
        if let Some(link) = self.link_mut(id) {
            if link.answers == answers {
                return;
            }
            link.answers = answers;
            // Another bot answers from here on: each chat starts a thread of its own with it.
            link.retire_all();
        }
        self.bots_save();
        self.bot_note(
            id,
            match name {
                Some(n) => said!("bot-log-answers", bot = n),
                None => said!("bot-log-you-answer"),
            },
            false,
        );
        self.gateway_ensure_watch(cx);
        cx.notify();
    }

    /// Whether approvals can be answered in `id`'s chats.
    pub fn bot_set_approve(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if let Some(link) = self.link_mut(id) {
            link.approve = on;
        }
        self.bots_save();
        cx.notify();
    }

    /// Stop letting `user` reach bot `id`.
    pub fn bot_unpair(&mut self, id: &str, user: &str, cx: &mut Context<Self>) {
        let name = self
            .bot(id)
            .and_then(|b| b.link.as_ref())
            .and_then(|l| l.people.iter().find(|p| p.user == user))
            .map(|p| p.name.clone());
        if let Some(link) = self.link_mut(id) {
            link.unpair(user);
        }
        self.bots_save();
        if let Some(name) = name {
            self.bot_note(id, said!("bot-log-unpaired", name = name), false);
        }
        cx.notify();
    }

    /// Let someone who wrote to bot `id` reach it: approved here, on the computer.
    pub fn bot_pair_person(&mut self, id: &str, user: &str, name: &str, cx: &mut Context<Self>) {
        let person = gateway::Person {
            user: user.to_string(),
            name: name.to_string(),
            handle: None,
            at: now_ms(),
        };
        if let Some(link) = self.link_mut(id) {
            link.pair(person.clone());
        }
        self.bots_save();
        self.gateway_paired(id, user.to_string(), person, false, cx);
    }

    // ---------- reading ----------

    /// Read what came in for chat app bot `bot`, waiting at the app for something to arrive, and
    /// read again when that ends.
    pub(super) fn gateway_read(
        &mut self,
        bot: Bot,
        chat: Arc<dyn Chat>,
        credential: Credential,
        cx: &mut Context<Self>,
    ) {
        let id = bot.id.clone();
        self.bots.polling.insert(id.clone());
        let fut = chat.read(credential, bot.clone(), bot.cursor.clone(), WAIT);
        let began = Instant::now();
        cx.spawn(async move |this, cx| {
            let result = fut.await;
            let quick = began.elapsed() < Duration::from_secs(1);
            let Ok(again) = this.update(cx, |ws, cx| {
                ws.bots.polling.remove(&id);
                let again = ws.gateway_read_done(&id, result, quick, cx);
                cx.notify();
                again
            }) else {
                return;
            };
            let Some(wait) = again else { return };
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let _ = this.update(cx, |ws, cx| ws.bot_poll(&id, cx));
        })
        .detach();
    }

    /// Take in what a read brought. How long to wait before reading again (`None`: don't).
    fn gateway_read_done(
        &mut self,
        id: &str,
        result: bots::Result<bots::Poll>,
        quick: bool,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let bot = self.bot(id)?.clone();
        // Paused while the read waited: what it brought stays at the chat app (nothing here says
        // it was read), and comes again on Resume.
        if self.bot_halted(&bot) {
            return None;
        }
        match result {
            Ok(poll) => {
                let was = self
                    .bots
                    .gateway
                    .reading
                    .insert(id.to_string(), Reading::Connected);
                if matches!(was, Some(Reading::Retrying { tries, .. }) if tries > 1) {
                    self.bot_note(
                        id,
                        said!("bot-log-reached-again", platform = bot.platform.label()),
                        false,
                    );
                }
                self.bots.errors.remove(id);
                self.bots.conflicts.remove(id);
                self.bots.took_over.remove(id);
                self.bots.held.remove(id);
                if poll.cursor != bot.cursor
                    && let Some(b) = self.bot_mut(id)
                {
                    b.cursor = poll.cursor.clone();
                    self.bots_save();
                }
                let nothing = poll.messages.is_empty() && poll.events.is_empty();
                // Telegram dates a message to the second, Trek what it sends to the millisecond:
                // an answer written within the same second still comes after what it answers.
                let mut messages = poll.messages;
                let log = self.bot_log_mut(id);
                for m in messages.iter_mut() {
                    // The pairing link starts the bot with its code: Trek's copy says what the
                    // person did, not the code.
                    if m.text
                        .strip_prefix("/start ")
                        .is_some_and(|code| !code.trim().is_empty())
                    {
                        m.text = "Opened the pairing link".into();
                    }
                    let newest = log
                        .messages
                        .iter()
                        .filter(|o| o.conversation == m.conversation)
                        .map(|o| o.at)
                        .max();
                    if let Some(newest) = newest
                        && m.at <= newest
                        && newest - m.at < 2000
                    {
                        m.at = newest + 1;
                    }
                }
                let added = self.bot_log_mut(id).add_messages(messages);
                for event in poll.events {
                    self.gateway_event(id, event, cx);
                }
                if added > 0 {
                    self.gateway_mark_seen(id);
                    self.bot_log_save(id);
                    self.bot_alert_waiting(id, cx);
                }
                // An answer that came at once with nothing in it isn't a long poll: don't spin.
                Some(match quick && nothing {
                    true => Duration::from_secs(1),
                    false => Duration::ZERO,
                })
            }
            Err(bots::Error::Limited(s)) => {
                let s = s.clamp(1, 600);
                self.bots
                    .held
                    .insert(id.to_string(), now_ms() + s as i64 * 1000 - 50);
                Some(Duration::from_secs(s))
            }
            Err(bots::Error::Conflict { webhook }) => {
                if self
                    .bots
                    .conflicts
                    .insert(id.to_string(), webhook)
                    .is_none()
                {
                    let words = self.bot_conflict_words(id).unwrap_or_default();
                    self.bot_note(id, words, true);
                }
                None
            }
            Err(e @ bots::Error::Credential(_)) => {
                self.bots
                    .gateway
                    .reading
                    .insert(id.to_string(), Reading::Refused(e.said()));
                self.bot_failed(id, e.said(), cx);
                None
            }
            Err(e) => {
                let tries = match self.bots.gateway.reading.get(id) {
                    Some(Reading::Retrying { tries, .. }) => tries + 1,
                    _ => 1,
                };
                let wait = (1u64 << tries.min(6)).min(BACKOFF_MOST);
                let next = now_ms() + wait as i64 * 1000;
                let why = match e {
                    bots::Error::Unreachable(why) => why,
                    e => e.said(),
                }
                .rewritten(|w| w.trim_end_matches('.').into());
                // Said once in the activity, when it isn't a blip.
                if tries == 2 {
                    self.bot_note(
                        id,
                        said!(
                            "bot-log-unreached",
                            platform = bot.platform.label(),
                            why = &why
                        ),
                        true,
                    );
                }
                self.bots
                    .gateway
                    .reading
                    .insert(id.to_string(), Reading::Retrying { why, tries, next });
                // The page's own ticker doesn't cut the wait short.
                self.bots.held.insert(id.to_string(), next - 50);
                Some(Duration::from_secs(wait))
            }
        }
    }

    /// What's in the chats a Trek bot answers doesn't wait on the user: it's read on the phone,
    /// and what the bot needs of them comes through its thread.
    fn gateway_mark_seen(&mut self, id: &str) {
        let Some(bot) = self.bot(id).cloned() else {
            return;
        };
        let chats: Vec<String> = self
            .bot_log_mut(id)
            .conversations()
            .into_iter()
            .map(|(chat, _, _)| chat)
            .filter(|chat| self.bot_answers_chat(&bot, chat))
            .collect();
        let log = self.bot_log_mut(id);
        for chat in chats {
            log.mark_seen(&chat);
        }
    }

    /// Reading `id` starts over: after Resume or Take over.
    pub(super) fn gateway_reset(&mut self, id: &str) {
        self.bots.gateway.reading.remove(id);
        self.bots.held.remove(id);
    }

    /// Whether `id`'s token was refused: nothing reads it until the bot is added again.
    pub(super) fn gateway_refused(&self, id: &str) -> bool {
        matches!(self.bots.gateway.reading.get(id), Some(Reading::Refused(_)))
    }

    /// Forget what's kept in memory about bot `id` (it was removed).
    pub(super) fn gateway_forget(&mut self, id: &str) {
        let g = &mut self.bots.gateway;
        g.doors.remove(id);
        g.reading.remove(id);
        g.runs.retain(|_, r| r.bot != id);
        g.asks.retain(|_, a| a.bot != id);
        // A Trek bot that answered for chat app bots: they go back to the user.
        let orphaned: Vec<String> = self
            .bots
            .bots
            .iter()
            .filter(|b| {
                b.link
                    .as_ref()
                    .is_some_and(|l| l.answers.as_deref() == Some(id))
            })
            .map(|b| b.id.clone())
            .collect();
        for b in orphaned {
            if let Some(link) = self.link_mut(&b) {
                link.answers = None;
                link.retire_all();
            }
        }
    }

    // ---------- what people do ----------

    fn gateway_event(&mut self, id: &str, event: Event, cx: &mut Context<Self>) {
        let Some(bot) = self.bot(id).cloned() else {
            return;
        };
        let mut link = bot.link.clone().unwrap_or_default();
        let answers = link
            .answers
            .as_deref()
            .and_then(|a| self.bot(a))
            .map(|b| b.name.clone());
        let names = gateway::Names {
            bot: &bot.name,
            answers: answers.as_deref(),
        };
        let door = self.bots.gateway.doors.entry(id.to_string()).or_default();
        let steps = gateway::route(&mut link, door, names, event, now_ms());
        if bot.link.as_ref() != Some(&link) {
            if let Some(b) = self.bot_mut(id) {
                b.link = Some(link);
            }
            self.bots_save();
        }
        for step in steps {
            match step {
                Step::Say { chat, text } => self.gateway_say(id, &chat, Say::plain(text), cx),
                Step::Paired { chat, person } => self.gateway_paired(id, chat, person, true, cx),
                Step::Ask(said) => self.gateway_asked(id, said, cx),
                Step::New { chat } => {
                    self.gateway_end_run(id, &chat, cx);
                    self.gateway_say(id, &chat, Say::plain(words::new_thread()), cx);
                }
                Step::Stop { chat } => {
                    let thread = self.bot_chat_thread(&bot, &chat).filter(|t| {
                        matches!(
                            self.thread_state(t),
                            ThreadState::Working | ThreadState::NeedsApproval
                        )
                    });
                    let said = match thread {
                        Some(t) => {
                            self.interrupt(&t, cx);
                            words::stopped()
                        }
                        None => words::nothing_running(),
                    };
                    self.gateway_say(id, &chat, Say::plain(said), cx);
                }
                Step::Status { chat } => {
                    let said = self.gateway_status(&bot, &chat);
                    self.gateway_say(id, &chat, Say::plain(said), cx);
                }
                Step::Press(p) => self.gateway_pressed(&bot, p, cx),
                Step::Dismiss { press, text } => self.gateway_popup(&bot, press, Some(text), cx),
            }
        }
    }

    /// Someone paired with bot `id`: said in the chat, in the activity and as Trek's alert.
    /// `by_code`: with the code Trek showed (else approved here).
    fn gateway_paired(
        &mut self,
        id: &str,
        chat: String,
        person: gateway::Person,
        by_code: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(bot) = self.bot(id).cloned() else {
            return;
        };
        let answers = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| self.bot(a))
            .map(|b| b.name.clone());
        self.bot_note(id, said!("bot-log-paired", person = person.label()), false);
        self.gateway_say(id, &chat, Say::plain(words::paired(answers.as_deref())), cx);
        // The commands Trek answers, in the chat app's own menu, unless the bot has its own.
        if bot
            .config
            .commands
            .as_deref()
            .is_none_or(|c| c.trim().is_empty())
            && let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot))
        {
            cx.background_spawn(app.commands(credential, gateway::commands()))
                .detach();
        }
        if by_code {
            cx.emit(WorkspaceEvent::Attention {
                message: said!(
                    "bot-alert-paired",
                    person = person.label(),
                    bot = bot.name,
                    platform = bot.platform.label()
                ),
                thread: format!("{ALERT_PREFIX}{id}"),
                button: Some(t!("bot-open")),
            });
        }
        self.gateway_ensure_watch(cx);
        cx.notify();
    }

    /// What `chat`'s thread is doing, in a line.
    fn gateway_status(&self, bot: &Bot, chat: &str) -> String {
        let name = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| self.bot(a))
            .map_or_else(|| bot.name.clone(), |b| b.name.clone());
        let Some(thread) = self.bot_chat_thread(bot, chat) else {
            return words::nothing_running();
        };
        match self.thread_state(&thread) {
            ThreadState::Working => match current_step(&self.bot_transcript(&thread)) {
                Some(step) => format!("{name} is working: {}", line(&step, 120)),
                None => format!("{name} is working."),
            },
            // What kind of thing it asks, not the thing itself: that's in its own message, where
            // approvals are answered in the chat, and otherwise in Trek.
            ThreadState::NeedsApproval => format!(
                "{name} is waiting for your OK: {}",
                (self.live.get(&thread))
                    .and_then(|l| l.permissions.first())
                    .map_or_else(|| "Needs you".into(), |p| line(&p.title, 120))
            ),
            ThreadState::Paused => words::limit(&name, None),
            ThreadState::Interrupted => {
                format!("{name}'s last task was cut off when Trek closed.")
            }
            ThreadState::Failed => format!("{name}'s last task stopped with an error."),
            ThreadState::Finished => words::nothing_running(),
        }
    }

    /// A paired person wrote: an answer to what's asked of them, or the next thing for the bot.
    fn gateway_asked(&mut self, id: &str, said: Said, cx: &mut Context<Self>) {
        let Some(bot) = self.bot(id).cloned() else {
            return;
        };
        if bot.link.as_ref().is_none_or(|l| l.answers.is_none()) {
            // Nobody answers for it: the message is in the bot's chat, for the user.
            return;
        }
        // A typed answer to what's asked in this chat.
        let pending = self
            .bots
            .gateway
            .asks
            .iter()
            .find(|(_, a)| a.bot == id && a.chat == said.chat && !a.message.is_empty())
            .map(|(mark, a)| (mark.clone(), a.kind.clone()));
        if let Some((mark, kind)) = pending
            && said.files.is_empty()
        {
            match kind {
                AskKind::Questions { .. } if !said.text.trim().is_empty() => {
                    return self.gateway_answer(&mark, said.text.trim().to_string(), None, cx);
                }
                AskKind::Approval | AskKind::Plan => {
                    if let Some(yes) = gateway::verdict(&said.text) {
                        return self.gateway_decide(&mark, yes, None, cx);
                    }
                }
                _ => {}
            }
        }
        let spoken = said.files.iter().any(|f| f.kind == FileKind::Voice);
        let files: Vec<gateway::FileRef> = said
            .files
            .iter()
            .filter(|f| f.kind != FileKind::Voice)
            .cloned()
            .collect();
        if spoken && said.text.trim().is_empty() && files.is_empty() {
            return self.gateway_say(id, &said.chat, Say::plain(words::voice()), cx);
        }
        if files.is_empty() {
            return self.gateway_deliver(id, said, vec![], cx);
        }
        let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot)) else {
            return;
        };
        // Shown as writing while the files come.
        cx.background_spawn(app.typing(credential.clone(), said.chat.clone()))
            .detach();
        let dir = bots::store::dir().join("inbox").join(safe_name(id));
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let mut got: Vec<(PathBuf, FileKind)> = vec![];
            let mut failed: Vec<String> = vec![];
            for file in files {
                let path = dir.join(format!(
                    "{}-{}",
                    safe_name(&said.message),
                    safe_name(&file.name)
                ));
                match app.fetch(credential.clone(), file.clone()).await {
                    Ok(bytes) => {
                        let to = path.clone();
                        let wrote = cx
                            .background_spawn(async move {
                                if let Some(parent) = to.parent() {
                                    std::fs::create_dir_all(parent)?;
                                }
                                std::fs::write(&to, bytes)
                            })
                            .await;
                        match wrote {
                            Ok(()) => got.push((path, file.kind)),
                            Err(_) => failed.push(words::fetch_failed(&file.name)),
                        }
                    }
                    // A file too large says so in its own words; anything else is "send again".
                    Err(bots::Error::Other(why)) if why.contains("over 20 MB") => {
                        failed.push(why.into())
                    }
                    Err(_) => failed.push(words::fetch_failed(&file.name)),
                }
            }
            let _ = this.update(cx, |ws, cx| {
                for why in failed {
                    ws.gateway_say(&id, &said.chat, Say::plain(why), cx);
                }
                if !got.is_empty() || !said.text.trim().is_empty() {
                    ws.gateway_deliver(&id, said, got, cx);
                }
            });
        })
        .detach();
    }

    /// Hand what a paired person said to the answering bot, in the chat's thread (a new one
    /// when the chat has none).
    fn gateway_deliver(
        &mut self,
        id: &str,
        said: Said,
        files: Vec<(PathBuf, FileKind)>,
        cx: &mut Context<Self>,
    ) {
        let Some(bot) = self.bot(id).cloned() else {
            return;
        };
        let Some(answers) = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.clone())
            .and_then(|a| self.bot(&a).cloned())
        else {
            return;
        };
        let images: Vec<PathBuf> = files
            .iter()
            .filter(|(_, k)| *k == FileKind::Image)
            .map(|(p, _)| p.clone())
            .collect();
        let mut text = said.text.trim().to_string();
        if text.is_empty() && !images.is_empty() {
            text = "Look at this picture.".into();
        }
        // Anything but a picture is a file on this computer the bot can read.
        for (path, _) in files.iter().filter(|(_, k)| *k != FileKind::Image) {
            text.push_str(&format!("\n\nAttached file: {}", path.display()));
        }
        let text = text.trim().to_string();
        // Not what a run of its still waits for.
        if !self.bot_run_is_waiting(&answers.id) {
            self.bot_clear_error(&answers.id, cx);
        }
        let thread = match self.bot_chat_thread(&bot, &said.chat) {
            Some(thread) => {
                if let Some(why) = self.bot_apply_prefs(&answers, &thread, cx).or_else(|| {
                    (self.thread(&thread))
                        .and_then(|t| Self::bot_refusal(&t.agent, t.cwd.as_deref()))
                }) {
                    return self.gateway_say(
                        id,
                        &said.chat,
                        Say::plain(words::cant_start(&why)),
                        cx,
                    );
                }
                self.bot_others_write(&thread);
                self.send_to(&thread, text, images, cx);
                Some(thread)
            }
            None => {
                let brief = gateway::brief(bot.platform.label(), &said.name);
                self.bot_start_thread_briefed(&answers.id, &text, images, By::Owner, &brief, cx)
            }
        };
        let Some(thread) = thread else {
            // Why is in the answering bot's own chat too (`bot_failed`).
            let why = self
                .bots
                .errors
                .get(&answers.id)
                .cloned()
                .unwrap_or_else(|| format!("{} couldn't start a thread.", answers.name).into());
            return self.gateway_say(id, &said.chat, Say::plain(words::cant_start(&why)), cx);
        };
        self.bot_others_write(&thread);
        if let Some(link) = self.link_mut(id)
            && link.threads.get(&said.chat) != Some(&thread)
        {
            link.threads.insert(said.chat.clone(), thread.clone());
            self.bots_save();
        }
        let now = Instant::now();
        let run = self.bots.gateway.runs.entry(thread).or_insert_with(|| Run {
            bot: id.to_string(),
            chat: said.chat.clone(),
            reply_to: None,
            started: now,
            typed: None,
            progress: Progress::None,
            progress_text: String::new(),
            progress_at: now,
            asked: HashSet::new(),
        });
        run.reply_to = (!said.private).then(|| said.message.clone());
        // Shown as writing at once: the person sees their message was taken.
        run.typed = Some(now);
        if let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot)) {
            cx.background_spawn(app.typing(credential, said.chat.clone()))
                .detach();
        }
        self.gateway_ensure_watch(cx);
        self.gateway_watch(cx);
        cx.notify();
    }

    // ---------- saying things ----------

    fn gateway_log(&mut self, id: &str, chat: &str, ids: &[String], text: &str, files: &[String]) {
        let message = Message {
            id: ids.first().cloned().unwrap_or_default(),
            conversation: chat.to_string(),
            author: Author::Bot,
            text: text.to_string(),
            at: now_ms(),
            attachments: files.to_vec(),
        };
        self.bot_log_mut(id).add_messages([message]);
        self.gateway_mark_seen(id);
        self.bot_log_save(id);
    }

    /// Say something in `chat` as bot `id`, and keep it in the bot's chat in Trek.
    fn gateway_say(&mut self, id: &str, chat: &str, say: Say, cx: &mut Context<Self>) {
        self.gateway_say_then(id, chat, say, true, |_, _, _| {}, cx);
    }

    /// `gateway_say`, then `then` with the ids of the messages sent (none when it failed).
    /// `keep`: it shows in the bot's chat in Trek too (a progress line doesn't).
    fn gateway_say_then(
        &mut self,
        id: &str,
        chat: &str,
        say: Say,
        keep: bool,
        then: impl FnOnce(&mut Workspace, Vec<String>, &mut Context<Workspace>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(bot) = self.bot(id).cloned() else {
            return;
        };
        let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot)) else {
            return;
        };
        let (id, chat) = (id.to_string(), chat.to_string());
        cx.spawn(async move |this, cx| {
            let mut result = app.say(credential.clone(), chat.clone(), say.clone()).await;
            // Asked to slow down: once more, after the wait it named.
            if let Err(bots::Error::Limited(s)) = result {
                cx.background_executor()
                    .timer(Duration::from_secs(s.clamp(1, BACKOFF_MOST)))
                    .await;
                result = app.say(credential, chat.clone(), say.clone()).await;
            }
            let _ = this.update(cx, |ws, cx| {
                match result {
                    Ok(ids) => {
                        if keep {
                            ws.gateway_log(&id, &chat, &ids, &say.text, &[]);
                        }
                        then(ws, ids, cx);
                    }
                    Err(e) => {
                        ws.bot_note(&id, said!("bot-log-no-answer", error = e.said()), true);
                        then(ws, vec![], cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn gateway_popup(
        &mut self,
        bot: &Bot,
        press: String,
        text: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let (Some(app), Some(credential)) = (self.bot_chat(bot), self.credential(bot)) {
            cx.background_spawn(app.pressed(credential, press, text))
                .detach();
        }
    }

    fn gateway_edit(
        &mut self,
        id: &str,
        chat: &str,
        message: &str,
        say: Say,
        cx: &mut Context<Self>,
    ) {
        let Some(bot) = self.bot(id).cloned() else {
            return;
        };
        if message.is_empty() {
            return;
        }
        // Trek's page of the chat says what the chat says now.
        if let Some(m) = self
            .bot_log_mut(id)
            .messages
            .iter_mut()
            .find(|m| m.id == message && m.conversation == chat)
        {
            m.text = say.text.clone();
            self.bot_log_save(id);
        }
        if let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot)) {
            cx.background_spawn(app.edit(credential, chat.to_string(), message.to_string(), say))
                .detach();
        }
    }

    /// The chat's run is over: its progress line goes.
    fn gateway_end_run(&mut self, id: &str, chat: &str, cx: &mut Context<Self>) {
        let threads: Vec<String> = self
            .bots
            .gateway
            .runs
            .iter()
            .filter(|(_, r)| r.bot == id && r.chat == chat)
            .map(|(t, _)| t.clone())
            .collect();
        for t in threads {
            self.gateway_drop_run(&t, cx);
        }
    }

    fn gateway_drop_run(&mut self, thread: &str, cx: &mut Context<Self>) -> Option<String> {
        let run = self.bots.gateway.runs.remove(thread)?;
        if let Progress::Shown(message) = &run.progress
            && let Some(bot) = self.bot(&run.bot).cloned()
            && let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot))
        {
            cx.background_spawn(app.unsay(credential, run.chat.clone(), message.clone()))
                .detach();
        }
        run.reply_to
    }

    /// The chat app bot and chat that `thread` is the thread of.
    fn gateway_chat_of(&self, thread: &str) -> Option<(Bot, String)> {
        self.bots.bots.iter().find_map(|b| {
            let link = b.link.as_ref()?;
            link.answers.as_ref()?;
            let chat = link.threads.iter().find(|(_, t)| *t == thread)?.0;
            Some((b.clone(), chat.clone()))
        })
    }

    /// A turn of a chat's thread ended: its answer goes to the chat.
    pub(super) fn gateway_turn_ended(
        &mut self,
        thread: &str,
        interrupted: bool,
        paused: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((bot, chat)) = self.gateway_chat_of(thread) else {
            return;
        };
        let reply_to = self.gateway_drop_run(thread, cx);
        // Stopped by the person (who was told) or from Trek: nothing more to say.
        if interrupted {
            return;
        }
        let name = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| self.bot(a))
            .map_or_else(|| bot.name.clone(), |b| b.name.clone());
        if paused {
            return self.gateway_say(&bot.id, &chat, Say::plain(words::limit(&name, None)), cx);
        }
        let (answer, error) = last_answer(&self.bot_transcript(thread));
        // A chat app draws no study cards: one in the answer goes as its question in text.
        let answer = trek_core::bots::partner::plain_cards(&without_memory(&answer));
        let (text, files_named) = gateway::attachments(&answer);
        if text.is_empty() && files_named.is_empty() {
            if let Some(why) = error {
                let why = trek_core::scrub::redact_secrets(&line(&why, 300));
                self.gateway_say(&bot.id, &chat, Say::plain(words::failed(&name, &why)), cx);
            }
            return;
        }
        let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot)) else {
            return;
        };
        let text = trek_core::scrub::redact_secrets(&text);
        // Only the files in the bot's own folder (its thread's) go: not one anywhere this
        // computer can read, a hidden one or Trek's own.
        let folder = self.thread(thread).and_then(|t| t.cwd.clone());
        let data = trek_core::paths::data_dir();
        let (mut files, mut refused) = (vec![], vec![]);
        for path in files_named {
            match gateway::attachable(&path, folder.as_deref(), &data) {
                Ok(real) => files.push(real),
                Err(why) => refused.push(why.into()),
            }
        }
        // An answer too long for a few messages goes as a file, with how it starts.
        let pieces = gateway::chunks(&text, gateway::CHUNK);
        let as_file = (pieces.len() > gateway::MOST_CHUNKS).then(|| {
            let path = bots::store::dir()
                .join("outbox")
                .join(format!("{}-answer.md", safe_name(thread)));
            (path, line(pieces.first().map_or("", String::as_str), 600))
        });
        let (id, thread) = (bot.id.clone(), thread.to_string());
        cx.spawn(async move |this, cx| {
            let mut sent: Vec<String> = vec![];
            let mut names: Vec<String> = vec![];
            let mut failed: Vec<trek_i18n::Said> = refused;
            match as_file {
                Some((path, caption)) => {
                    let (to, body) = (path.clone(), text.clone());
                    let wrote = cx
                        .background_spawn(async move {
                            if let Some(parent) = to.parent() {
                                std::fs::create_dir_all(parent)?;
                            }
                            std::fs::write(&to, body)
                        })
                        .await;
                    let result = match wrote {
                        Ok(()) => {
                            app.send_file(credential.clone(), chat.clone(), path.clone(), caption)
                                .await
                        }
                        Err(e) => Err(bots::Error::Other(e.to_string().into())),
                    };
                    match result {
                        Ok(m) => {
                            sent.push(m);
                            names.push("answer.md".into());
                        }
                        Err(e) => failed.push(e.said()),
                    }
                    let _ = std::fs::remove_file(&path);
                }
                None if !text.is_empty() => {
                    let say = Say::markdown(text.clone()).reply_to(reply_to);
                    let mut result = app.say(credential.clone(), chat.clone(), say.clone()).await;
                    if let Err(bots::Error::Limited(s)) = result {
                        cx.background_executor()
                            .timer(Duration::from_secs(s.clamp(1, BACKOFF_MOST)))
                            .await;
                        result = app.say(credential.clone(), chat.clone(), say).await;
                    }
                    match result {
                        Ok(ids) => sent.extend(ids),
                        Err(e) => failed.push(e.said()),
                    }
                }
                None => {}
            }
            for path in files {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                match app
                    .send_file(credential.clone(), chat.clone(), path, String::new())
                    .await
                {
                    Ok(m) => {
                        sent.push(m);
                        names.push(name);
                    }
                    Err(e) => failed.push(e.said()),
                }
            }
            let _ = this.update(cx, |ws, cx| {
                if !sent.is_empty() {
                    ws.gateway_log(&id, &chat, &sent, &text, &names);
                    // Read on the phone: it doesn't wait as unseen in Trek too.
                    ws.mutate_thread(&thread, cx, |t| t.last_seen_at = now_ms().max(t.updated_at));
                }
                for why in failed {
                    ws.bot_note(&id, said!("bot-log-no-answer", error = &why), true);
                    // A file that isn't there, or isn't the bot's to send, is the person's to
                    // know; the rest is Trek's.
                    if why.contains("isn't there")
                        || why.contains("over 50 MB")
                        || why.contains("wasn't sent")
                    {
                        ws.gateway_say(&id, &chat, Say::plain(why.as_str()), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- while it works ----------

    pub(super) fn gateway_ensure_watch(&mut self, cx: &mut Context<Self>) {
        if self.bots.gateway.watch.is_some() {
            return;
        }
        let any = self
            .bots
            .bots
            .iter()
            .any(|b| b.link.as_ref().is_some_and(|l| l.answers.is_some()));
        if !any {
            return;
        }
        self.bots.gateway.watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH).await;
                if this.update(cx, |ws, cx| ws.gateway_watch(cx)).is_err() {
                    break;
                }
            }
        }));
    }

    /// Look at every chat's thread: show the bot as writing while it works, say which step it's
    /// on, put what it asks to the chat, and settle what was answered in Trek meanwhile.
    pub fn gateway_watch(&mut self, cx: &mut Context<Self>) {
        let chats: Vec<(Bot, String, String)> = self
            .bots
            .bots
            .iter()
            .filter(|b| !self.bot_halted(b))
            .filter_map(|b| Some((b, b.link.as_ref().filter(|l| l.answers.is_some())?)))
            .flat_map(|(b, l)| {
                l.threads
                    .iter()
                    .map(|(chat, thread)| (b.clone(), chat.clone(), thread.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (bot, chat, thread) in chats {
            if self.thread(&thread).is_none() {
                continue;
            }
            let state = self.thread_state(&thread);
            if !matches!(state, ThreadState::Working | ThreadState::NeedsApproval) {
                continue;
            }
            let (Some(app), Some(credential)) = (self.bot_chat(&bot), self.credential(&bot)) else {
                continue;
            };
            let now = Instant::now();
            let step = current_step(&self.bot_transcript(&thread));
            let run = self
                .bots
                .gateway
                .runs
                .entry(thread.clone())
                .or_insert_with(|| Run {
                    bot: bot.id.clone(),
                    chat: chat.clone(),
                    reply_to: None,
                    started: now,
                    typed: None,
                    progress: Progress::None,
                    progress_text: String::new(),
                    progress_at: now,
                    asked: HashSet::new(),
                });
            if state == ThreadState::Working {
                if run
                    .typed
                    .is_none_or(|t| now.duration_since(t) >= TYPING_EVERY)
                {
                    run.typed = Some(now);
                    cx.background_spawn(app.typing(credential.clone(), chat.clone()))
                        .detach();
                }
                if let Some(step) = step {
                    let text = format!("Working: {}", line(&step, 160));
                    match run.progress.clone() {
                        Progress::None if now.duration_since(run.started) >= PROGRESS_AFTER => {
                            run.progress = Progress::Sending;
                            run.progress_text = text.clone();
                            run.progress_at = now;
                            let t = thread.clone();
                            self.gateway_say_then(
                                &bot.id,
                                &chat,
                                Say::plain(text).quiet(),
                                false,
                                move |ws, ids, cx| {
                                    let Some(message) = ids.into_iter().next() else {
                                        if let Some(run) = ws.bots.gateway.runs.get_mut(&t) {
                                            run.progress = Progress::None;
                                        }
                                        return;
                                    };
                                    match ws.bots.gateway.runs.get_mut(&t) {
                                        Some(run) => run.progress = Progress::Shown(message),
                                        // The turn ended while the line was on its way.
                                        None => {
                                            let Some(run) = ws.gateway_chat_of(&t) else {
                                                return;
                                            };
                                            let (bot, chat) = run;
                                            if let (Some(app), Some(credential)) =
                                                (ws.bot_chat(&bot), ws.credential(&bot))
                                            {
                                                cx.background_spawn(
                                                    app.unsay(credential, chat, message),
                                                )
                                                .detach();
                                            }
                                        }
                                    }
                                },
                                cx,
                            );
                        }
                        Progress::Shown(message)
                            if run.progress_text != text
                                && now.duration_since(run.progress_at) >= PROGRESS_EVERY =>
                        {
                            run.progress_text = text.clone();
                            run.progress_at = now;
                            cx.background_spawn(app.edit(
                                credential.clone(),
                                chat.clone(),
                                message,
                                Say::plain(text),
                            ))
                            .detach();
                        }
                        _ => {}
                    }
                }
            }
            if state == ThreadState::NeedsApproval {
                self.gateway_put_asks(&bot, &chat, &thread, cx);
            }
        }
        self.gateway_settle_asks(cx);
    }

    /// Put what `thread` asks of the user to its chat, each request once.
    fn gateway_put_asks(&mut self, bot: &Bot, chat: &str, thread: &str, cx: &mut Context<Self>) {
        let pending = self
            .live
            .get(thread)
            .map(|l| l.permissions.clone())
            .unwrap_or_default();
        let name = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| self.bot(a))
            .map_or_else(|| bot.name.clone(), |b| b.name.clone());
        let approve = bot.link.as_ref().is_none_or(|l| l.approve);
        for p in pending {
            let Some(run) = self.bots.gateway.runs.get_mut(thread) else {
                return;
            };
            if !run.asked.insert(p.request_id.clone()) {
                continue;
            }
            let reply_to = run.reply_to.clone();
            let title = line(&p.title, 200);
            if let Some(Prompt::Secret { name: key, .. }) = &p.prompt {
                self.gateway_say(&bot.id, chat, Say::plain(words::secret(&name, key)), cx);
                continue;
            }
            // Sending in the owner's name is answered on the Mac or the phone only (D4), and so
            // is a secret's use: a chat account isn't proof of who pressed the button.
            if super::browser_use::mac_and_phone_only(&p.request_id) {
                let said = if super::secret_use::is_card(&p.request_id) {
                    words::secret_waits_on_mac_or_phone(&name, &title)
                } else {
                    words::send_waits_on_mac_or_phone(&name, &title)
                };
                self.gateway_say(&bot.id, chat, Say::plain(said), cx);
                continue;
            }
            if !approve {
                self.gateway_say(
                    &bot.id,
                    chat,
                    Say::plain(words::waits_in_trek(&name, &title)),
                    cx,
                );
                continue;
            }
            let mark = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
            let kind = match &p.prompt {
                Some(Prompt::Questions(qs)) => AskKind::Questions {
                    questions: qs
                        .iter()
                        .map(|q| {
                            (
                                q.question.clone(),
                                q.options.iter().map(|(l, _)| l.clone()).collect(),
                            )
                        })
                        .collect(),
                    index: 0,
                    answers: vec![],
                },
                Some(Prompt::Plan(_)) => AskKind::Plan,
                _ => AskKind::Approval,
            };
            let say = match (&kind, &p.prompt) {
                (AskKind::Questions { questions, .. }, _) => match questions.first() {
                    Some((q, options)) => question_say(&name, q, options, &mark),
                    None => continue,
                },
                (AskKind::Plan, Some(Prompt::Plan(plan))) => Say::markdown(format!(
                    "**{name} has a plan and waits for your OK**\n\n{plan}"
                ))
                .buttons(vec![vec![
                    ("Approve".into(), gateway::button(&mark, 1)),
                    ("Keep planning".into(), gateway::button(&mark, 0)),
                ]]),
                _ => {
                    let detail = line(&p.detail, 600);
                    Say::plain(match detail.is_empty() || detail == title {
                        true => format!("{name} needs your OK\n\n{title}"),
                        false => format!("{name} needs your OK\n\n{title}\n{detail}"),
                    })
                    .buttons(vec![vec![
                        ("Allow".into(), gateway::button(&mark, 1)),
                        ("Deny".into(), gateway::button(&mark, 0)),
                    ]])
                }
            };
            self.bots.gateway.asks.insert(
                mark.clone(),
                Ask {
                    bot: bot.id.clone(),
                    chat: chat.to_string(),
                    thread: thread.to_string(),
                    request: p.request_id.clone(),
                    message: String::new(),
                    title,
                    kind,
                },
            );
            self.gateway_say_then(
                &bot.id,
                chat,
                say.reply_to(reply_to),
                true,
                move |ws, ids, _| match ids.into_iter().last() {
                    Some(message) => {
                        if let Some(ask) = ws.bots.gateway.asks.get_mut(&mark) {
                            ask.message = message;
                        }
                    }
                    None => {
                        ws.bots.gateway.asks.remove(&mark);
                    }
                },
                cx,
            );
        }
    }

    /// What was asked in a chat and answered in Trek since: the chat says so, and its buttons go.
    fn gateway_settle_asks(&mut self, cx: &mut Context<Self>) {
        let settled: Vec<(String, Ask)> = self
            .bots
            .gateway
            .asks
            .iter()
            .filter(|(_, a)| !a.message.is_empty())
            .filter(|(_, a)| {
                !self
                    .live
                    .get(&a.thread)
                    .is_some_and(|l| l.permissions.iter().any(|p| p.request_id == a.request))
            })
            .map(|(m, a)| (m.clone(), a.clone()))
            .collect();
        for (mark, ask) in settled {
            self.bots.gateway.asks.remove(&mark);
            self.gateway_edit(
                &ask.bot,
                &ask.chat,
                &ask.message,
                Say::plain(words::answered_in_trek(&ask.title)),
                cx,
            );
        }
    }

    fn gateway_pressed(&mut self, bot: &Bot, p: Pressed, cx: &mut Context<Self>) {
        let ask = gateway::pressed(&p.data).and_then(|(mark, choice)| {
            let ask = self.bots.gateway.asks.get(mark)?;
            (ask.bot == bot.id && ask.chat == p.chat)
                .then(|| (mark.to_string(), choice, ask.clone()))
        });
        let Some((mark, choice, ask)) = ask else {
            // Answered already (here or in Trek), or from before Trek restarted.
            self.gateway_popup(bot, p.press, Some("That's already answered.".into()), cx);
            return;
        };
        match &ask.kind {
            AskKind::Approval | AskKind::Plan => {
                self.gateway_decide(&mark, choice == 1, Some(p.press), cx)
            }
            AskKind::Questions {
                questions, index, ..
            } => {
                let label = questions
                    .get(*index)
                    .and_then(|(_, options)| options.get(choice))
                    .cloned();
                match label {
                    Some(label) => self.gateway_answer(&mark, label, Some(p.press), cx),
                    None => self.gateway_popup(bot, p.press, None, cx),
                }
            }
        }
    }

    /// Allow or deny what ask `mark` asks, from the chat.
    fn gateway_decide(
        &mut self,
        mark: &str,
        allow: bool,
        press: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(ask) = self.bots.gateway.asks.remove(mark) else {
            return;
        };
        let Some(bot) = self.bot(&ask.bot).cloned() else {
            return;
        };
        let still = self
            .live
            .get(&ask.thread)
            .is_some_and(|l| l.permissions.iter().any(|p| p.request_id == ask.request));
        let said = match (still, allow) {
            (false, _) => words::answered_in_trek(&ask.title),
            (true, true) => words::allowed(&ask.title),
            (true, false) => words::denied(&ask.title),
        };
        if still {
            match (&ask.kind, allow) {
                (AskKind::Plan, true) => self.approve_plan(&ask.thread, &ask.request, cx),
                (_, true) => self.respond(&ask.thread, &ask.request, Decision::Allow, cx),
                (_, false) => self.respond(&ask.thread, &ask.request, Decision::Deny, cx),
            }
            self.bot_note(
                &ask.bot,
                match allow {
                    true => said!("bot-log-chat-allowed", what = &ask.title),
                    false => said!("bot-log-chat-denied", what = &ask.title),
                },
                false,
            );
        }
        if let Some(press) = press {
            let popup = match (still, allow) {
                (false, _) => "That's already answered.",
                (true, true) => "Allowed",
                (true, false) => "Denied",
            };
            self.gateway_popup(&bot, press, Some(popup.into()), cx);
        }
        self.gateway_edit(&ask.bot, &ask.chat, &ask.message, Say::plain(said), cx);
        cx.notify();
    }

    /// Answer the question ask `mark` has up with `text`; the next one is put, or all of them
    /// go to the agent.
    fn gateway_answer(
        &mut self,
        mark: &str,
        text: String,
        press: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut ask) = self.bots.gateway.asks.remove(mark) else {
            return;
        };
        let Some(bot) = self.bot(&ask.bot).cloned() else {
            return;
        };
        if let Some(press) = press {
            self.gateway_popup(&bot, press, None, cx);
        }
        let AskKind::Questions {
            questions,
            index,
            answers,
        } = &mut ask.kind
        else {
            return;
        };
        let Some((question, _)) = questions.get(*index).cloned() else {
            return;
        };
        answers.push((question.clone(), text.clone()));
        *index += 1;
        self.gateway_edit(
            &ask.bot,
            &ask.chat,
            &ask.message,
            Say::plain(format!("{question}\n→ {text}")),
            cx,
        );
        let name = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| self.bot(a))
            .map_or_else(|| bot.name.clone(), |b| b.name.clone());
        match questions.get(*index).cloned() {
            Some((next, options)) => {
                let say = question_say(&name, &next, &options, mark);
                ask.message = String::new();
                let (id, chat, mark) = (ask.bot.clone(), ask.chat.clone(), mark.to_string());
                self.bots.gateway.asks.insert(mark.clone(), ask);
                self.gateway_say_then(
                    &id,
                    &chat,
                    say,
                    true,
                    move |ws, ids, _| match ids.into_iter().last() {
                        Some(message) => {
                            if let Some(ask) = ws.bots.gateway.asks.get_mut(&mark) {
                                ask.message = message;
                            }
                        }
                        None => {
                            ws.bots.gateway.asks.remove(&mark);
                        }
                    },
                    cx,
                );
            }
            None => {
                let answers = answers.clone();
                self.answer(&ask.thread, &ask.request, answers, cx);
            }
        }
        cx.notify();
    }

    // ---------- the isolated app's stand-in ----------

    /// Empty bot `id`'s chats, as if nobody had written yet (the driver's `bots tg fresh`).
    #[cfg(feature = "shots")]
    pub fn bot_forget_chats(&mut self, id: &str, cx: &mut Context<Self>) {
        let log = self.bot_log_mut(id);
        log.messages.clear();
        log.seen.clear();
        self.bot_log_save(id);
        if let Some(link) = self.link_mut(id) {
            link.retire_all();
        }
        self.bots_save();
        cx.notify();
    }

    /// The demo's Telegram bot answered by a Trek bot, on a Telegram that lives in memory, with
    /// one person paired: what a person "sends" from the driver goes the whole way round.
    #[cfg(feature = "shots")]
    pub fn gateway_demo(&mut self, cx: &mut Context<Self>) -> Option<bots::fake::Telegram> {
        let helper = self
            .bots
            .bots
            .iter()
            .find(|b| b.platform == Platform::Telegram)?
            .clone();
        let quill = self
            .bots
            .bots
            .iter()
            .find(|b| b.platform == Platform::Trek && b.name == "Quill")?
            .id
            .clone();
        let fake = bots::fake::Telegram::new("trek_helper_bot", &helper.name);
        self.bots_stand_in(Platform::Telegram, fake.arc());
        // In memory alone: nothing of the user's is touched.
        bots::set_secret(&helper.id, &bots::fake::telegram_token());
        if let Some(b) = self.bot_mut(&helper.id) {
            b.remote_id = Some(bots::fake::BOT_ID.to_string());
            b.cursor = None;
            let mut link = gateway::Link {
                answers: Some(quill),
                ..Default::default()
            };
            link.pair(gateway::Person {
                user: DEMO_PERSON.0.to_string(),
                name: DEMO_PERSON.1.to_string(),
                handle: Some("alex".into()),
                at: now_ms(),
            });
            b.link = Some(link);
        }
        self.bots_save();
        self.gateway_ensure_watch(cx);
        self.bot_poll(&helper.id, cx);
        Some(fake)
    }
}

/// The person the isolated app's driver writes as: their id on the stand-in Telegram, and name.
#[cfg(feature = "shots")]
pub const DEMO_PERSON: (i64, &str) = (4242, "Alex");

/// A question, with a button for each of its choices.
fn question_say(name: &str, question: &str, options: &[String], mark: &str) -> Say {
    let rows: Vec<Vec<(String, String)>> = options
        .iter()
        .take(8)
        .enumerate()
        .map(|(i, label)| vec![(line(label, 40), gateway::button(mark, i))])
        .collect();
    Say::plain(match options.is_empty() {
        true => format!("{name} asks\n\n{question}\n\nWrite your answer."),
        false => format!("{name} asks\n\n{question}\n\nPick one, or write your own answer."),
    })
    .buttons(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        }
    }

    fn tool(title: &str, status: ToolStatus) -> Item {
        Item::Tool {
            id: title.into(),
            title: title.into(),
            detail: String::new(),
            output: String::new(),
            status,
        }
    }

    #[test]
    fn the_answer_is_what_was_said_last_in_the_last_turn() {
        let items = vec![
            user("first"),
            Item::Assistant {
                text: "Old answer.".into(),
            },
            user("second"),
            Item::Assistant {
                text: "I'll look.".into(),
            },
            tool("Read the log", ToolStatus::Done),
            Item::Assistant {
                text: "It was the signing step.".into(),
            },
        ];
        assert_eq!(
            last_answer(&items),
            ("It was the signing step.".to_string(), None)
        );
        let failed = vec![
            user("go"),
            Item::Error {
                text: "The agent quit.".into(),
            },
        ];
        assert_eq!(
            last_answer(&failed),
            (String::new(), Some("The agent quit.".to_string()))
        );
    }

    #[test]
    fn the_step_is_the_tool_running_now_else_the_last_one() {
        let mut items = vec![
            user("old"),
            tool("Old step", ToolStatus::Done),
            user("go"),
            tool("Read the log", ToolStatus::Done),
            tool("Run the tests", ToolStatus::Running),
        ];
        assert_eq!(current_step(&items).as_deref(), Some("Run the tests"));
        items.pop();
        assert_eq!(current_step(&items).as_deref(), Some("Read the log"));
        assert_eq!(current_step(&[user("go")]), None);
    }

    #[test]
    fn what_to_remember_isnt_sent_to_the_person() {
        let answer = "Done.\nRemember: Alex likes short answers\n```\nRemember: in code\n```";
        assert_eq!(without_memory(answer), "Done.\n```\nRemember: in code\n```");
    }

    #[test]
    fn a_file_is_saved_under_a_safe_name() {
        assert!(!safe_name("../../etc/passwd").contains('/'));
        assert!(!safe_name("../../etc/passwd").starts_with('.'));
        assert_eq!(safe_name("plan v2.pdf"), "plan_v2.pdf");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name(""), "file");
    }

    #[test]
    fn a_question_has_a_button_for_each_choice() {
        let say = question_say(
            "Quill",
            "Which branch?",
            &["main".into(), "beta".into()],
            "m1",
        );
        assert_eq!(say.buttons.len(), 2);
        assert_eq!(
            say.buttons[1][0],
            ("beta".to_string(), gateway::button("m1", 1))
        );
        assert!(say.text.contains("Which branch?") && say.text.contains("Pick one"));
        assert!(question_say("Quill", "Why?", &[], "m1").buttons.is_empty());
    }
}
