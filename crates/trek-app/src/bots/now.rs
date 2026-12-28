//! What a bot is doing right now, in its chat: its character stands on the composer's edge with
//! the words beside it (thinking, the step it's at and for how long, what it needs from you, how
//! it ended) and the one thing to do about it. It keeps its place whichever bot is picked and
//! however far back the chat is scrolled, so there's one spot to look at. Under each answer is
//! what came of it: Copy, and the files it wrote.

use super::portrait::{self, Mood, portrait};
use super::*;
use crate::thread_view::KEY_GUARD;
use crate::ui::Tip as _;
use crate::workspace::turn_changes::edited;
use std::path::Path;
use std::time::Duration;
use trek_agents::Decision;

/// How big the character on the composer is.
const STANDS: f32 = 56.;
/// How wide Bots is where a command is answered beside the character.
const ANSWER_WIDTH: f32 = 960.;
/// How long it's glad about work that just ended in front of you.
const GLAD: Duration = Duration::from_millis(3200);
/// How long a step stays said once it's over, unless another starts: steps can follow each other
/// faster than they're read.
const LINGERS: Duration = Duration::from_millis(1200);
/// How long what's known of the files under an answer holds before a draw looks again.
const LOOK_AGAIN: Duration = Duration::from_secs(2);
/// The most ", " a file's name is thought to have in it.
const COMMAS: usize = 4;
/// The most files named under an answer; the thread has the rest.
const FILES_SHOWN: usize = 4;

/// What there is to say about a bot, and to do about it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Now {
    /// The thread it's about (none: another platform's bot).
    pub(super) thread: Option<String>,
    pub(super) state: ThreadState,
    /// The user stopped it.
    stopped: bool,
    words: String,
    /// A quieter second line: what's asked for, why it failed.
    more: Option<String>,
    /// The command it asks to run, whole, with its request: it can be answered from here.
    may: Option<(String, String)>,
    /// What was asked and the files that came with it, to try again with. None: it isn't for a
    /// press here to ask again.
    ask: Option<(String, Vec<PathBuf>)>,
    /// Its answer is there, whatever it still has at work.
    answered: bool,
}

/// What a button beside the character would do. It has to have been there to be read before a press
/// does it (`BotsView::was_read`): one meant for what stood there before does nothing.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Offer {
    /// Allow. Requests are numbered anew in each session, so one thread's can have another's id.
    Allow {
        thread: String,
        request: String,
        command: String,
    },
    /// Try again: the thread's last task, sent once more.
    Again { thread: String },
}

/// Which of the files a task wrote are there, as last looked for.
pub(super) struct There {
    wrote: Vec<String>,
    files: Vec<PathBuf>,
    at: std::time::Instant,
    /// Looking now.
    look: Option<gpui_kit::Task<()>>,
}

/// What comes with an answer.
pub(super) struct Came<'a> {
    pub(super) answer: &'a str,
    pub(super) files: Vec<PathBuf>,
    pub(super) model: Option<&'a str>,
    /// Its thread, where nothing else opens it.
    pub(super) opens: Option<&'a str>,
}

/// What `bot` needs the user for, for its row in the list.
pub(super) fn wants(bot: &Bot, ws: &Workspace) -> Option<String> {
    let t = bot.trek.as_ref()?;
    match (t.threads.iter().rev()).find_map(|t| ws.bot_thread_asks(t)) {
        Some(asks) => Some(one_line(&asks, 80)),
        None => failed(bot, ws).then(|| t!("bot-now-failed")),
    }
}

/// `bot` needs the user as its work failed, not to answer something.
pub(super) fn failed(bot: &Bot, ws: &Workspace) -> bool {
    (bot.trek.as_ref()).is_some_and(|t| {
        !(t.threads.iter()).any(|t| ws.bot_thread_asks(t).is_some())
            && (ws.bot_speaks_of(t)).is_some_and(|(_, s)| s == ThreadState::Failed)
    })
}

/// The room Copy and the files take under an answer, while it's still being written.
pub(super) fn result_room() -> AnyElement {
    // As high as they are, and as close to the answer.
    div().h(px(20.)).mt(px(-6.)).into_any_element()
}

/// A step as a person reads it: "Read notes.md", "Run cargo test". An agent's own words for one
/// stay as they are.
pub(super) fn step_words(title: &str, detail: &str) -> String {
    if detail.trim().is_empty() && !crate::activity::labelled(title) {
        return title.to_string();
    }
    let op = crate::activity::op(title, detail, None);
    let text = match op.file {
        // Which file is enough here; the thread has where it is.
        Some(_) => (op.text.split(", "))
            .map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p))
            .collect::<Vec<_>>()
            .join(", "),
        None => op.text,
    };
    match (op.verb.as_str(), text.as_str()) {
        ("", "") => title.to_string(),
        ("", command) => format!("Run {command}"),
        (verb, "") => verb.to_string(),
        (verb, about) => format!("{verb} {about}"),
    }
}

/// The step a task at work is running.
fn step_of(task: &Task) -> Option<String> {
    (task.steps.iter().rev())
        .find(|(_, s)| *s == Some(ToolStatus::Running))
        .map(|(title, _)| one_line(title, 70))
}

/// What a task at work is at: the step running, else writing its answer, else thinking.
pub(super) fn doing(task: Option<&Task>) -> Said {
    let Some(task) = task else {
        return said!("doing-thinking");
    };
    if task.took.is_some() {
        return said!("bot-now-answered");
    }
    match step_of(task) {
        Some(step) => step.into(),
        None => match (task.steps.is_empty(), task.saying) {
            (_, true) => said!("bot-now-writing"),
            (true, false) => said!("doing-thinking"),
            (false, false) => next(),
        },
    }
}

/// Between two steps.
fn next() -> Said {
    said!("bot-now-next")
}

/// `thread`'s last task, in words.
fn told(
    thread: String,
    state: ThreadState,
    task: Option<&Task>,
    asks: Option<String>,
    offline: bool,
) -> Option<Now> {
    let ask = (task.filter(|t| !t.ask.is_empty())).map(|t| (t.ask.clone(), t.images.clone()));
    let (words, more) = match state {
        ThreadState::NeedsApproval => (t!("mark-needs-you"), asks),
        ThreadState::Working => (doing(task).shown().into_owned(), None),
        ThreadState::Failed => (
            t!("bot-now-failed"),
            task.and_then(|t| t.error.as_ref())
                .map(|e| one_line(&e.shown(), 400)),
        ),
        ThreadState::Paused if offline => (t!("bot-now-offline"), None),
        ThreadState::Paused => (t!("thread-paused-at-limit"), None),
        _ => {
            let task = task?;
            let words = match task.took {
                _ if task.stopped => t!("notice-stopped"),
                Some(took) => t!("bot-finished-in", took = took_words(took)),
                // Nothing came of it, or it ended without a word.
                None if task.answer.is_empty() && task.steps.is_empty() => return None,
                None => t!("thread-finished"),
            };
            (words, None)
        }
    };
    Some(Now {
        thread: Some(thread),
        state,
        stopped: task.is_some_and(|t| t.stopped),
        words,
        more,
        may: None,
        ask,
        answered: task.is_some_and(|t| t.took.is_some()),
    })
}

impl Now {
    /// It says what the bot's state would.
    pub(super) fn tells(&self, status: Status) -> bool {
        match status {
            Status::Working => self.state == ThreadState::Working,
            Status::NeedsYou => {
                matches!(self.state, ThreadState::NeedsApproval | ThreadState::Failed)
            }
            Status::Done => matches!(self.state, ThreadState::Finished | ThreadState::Failed),
            _ => false,
        }
    }

    /// What Allow or Try again would do, where there is one.
    fn offers(&self) -> Option<Offer> {
        let thread = self.thread.clone()?;
        match &self.may {
            Some((request, command)) => Some(Offer::Allow {
                thread,
                request: request.clone(),
                command: command.clone(),
            }),
            None => (self.state == ThreadState::Failed && self.ask.is_some())
                .then_some(Offer::Again { thread }),
        }
    }

    /// It got to the end, rather than being stopped.
    fn finished(&self) -> bool {
        self.state == ThreadState::Finished && !self.stopped
    }
}

/// Files a program on this computer shows and never runs: opened. Anything else is shown in its
/// folder, as a script an agent wrote mustn't start because its name was clicked.
fn only_shown(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "md" | "txt" | "pdf" | "csv" | "png" | "jpg" | "jpeg" | "gif" | "webp"
        )
    })
}

fn open_result(path: &Path, cx: &mut App) {
    if cfg!(feature = "shots") {
        return;
    }
    // What a link leads to is what would open. One that's gone since: where it was.
    match crate::system::canonical(path) {
        Some(real) if real.is_file() && only_shown(&real) => cx.open_with_system(&real),
        Some(_) => cx.reveal_path(path),
        None => {
            if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
                // Never opened: a folder can be an app.
                cx.reveal_path(dir);
            }
        }
    }
}

/// Note in `files` what the tool call `item` wrote, and take out what it deleted.
pub(super) fn wrote(files: &mut Vec<String>, item: &Item) {
    let gone = matches!(item, Item::Tool { title, .. } if title == "Delete");
    if let Some(named) = edited(item) {
        files.retain(|f| f != named);
        if !gone {
            files.push(named.to_string());
        }
    }
}

/// `files` where they are, those that still are: under `cwd`, the thread's folder, unless they say
/// so themselves. An entry can name several with ", " between them, and a name can have ", " in it:
/// the longest that is a file is one. Reads the disk, so never as it draws.
pub(super) fn placed(files: &[String], cwd: Option<&Path>) -> Vec<PathBuf> {
    let there = |name: &str| {
        let name = Path::new(name.trim());
        let path = match (name.is_absolute(), cwd) {
            (true, _) => name.to_path_buf(),
            (false, Some(cwd)) => cwd.join(name),
            (false, None) => return None,
        };
        path.is_file().then_some(path)
    };
    let mut out: Vec<PathBuf> = vec![];
    for entry in files {
        let parts: Vec<&str> = entry.split(", ").collect();
        let mut from = 0;
        while from < parts.len() {
            let longest = parts.len().min(from + 1 + COMMAS);
            let found = (from + 1..=longest)
                .rev()
                .find_map(|to| Some((to, there(&parts[from..to].join(", "))?)));
            from = match found {
                Some((to, path)) => {
                    // Written again, it's the newest.
                    out.retain(|p| *p != path);
                    out.push(path);
                    to
                }
                None => from + 1,
            };
        }
    }
    out
}

impl BotsView {
    /// What to say about `bot` over its composer.
    pub(super) fn now(&self, bot: &Bot, cx: &App) -> Option<Now> {
        let ws = self.workspace.read(cx);
        let Some(t) = &bot.trek else {
            let (state, words, more) = match ws.bots.busy.contains(&bot.id) {
                true => (ThreadState::Working, t!("doing-thinking"), None),
                false => {
                    if ws.bot_status(bot, &ws.threads_calling()) != Status::NeedsYou {
                        return None;
                    }
                    // Someone in another of its chats: this one is seen by being looked at.
                    let log = ws.bots.log(&bot.id)?;
                    let waits = log.waiting();
                    let (_, who, _) = (log.conversations().into_iter())
                        .find(|(id, name, _)| waits.contains(id) && !name.is_empty())?;
                    let more = t!("bot-now-reply-wanted", who = one_line(&who, 40));
                    (ThreadState::NeedsApproval, t!("mark-needs-you"), Some(more))
                }
            };
            return Some(Now {
                thread: None,
                state,
                stopped: false,
                words,
                more,
                may: None,
                ask: None,
                answered: false,
            });
        };
        let (id, state) = ws.bot_speaks_of(t)?;
        let tasks = tasks_of(ws, id, state);
        // Where what it asks isn't known, there's only that it does.
        let asks = (ws.bot_thread_asks(id)).filter(|a| *a != t!("mark-needs-you"));
        let offline = (ws.thread(id).and_then(|t| t.paused.as_ref())).is_some_and(|p| p.offline);
        let mut now = told(id.clone(), state, tasks.last(), asks, offline)?;
        if state == ThreadState::Working {
            now.words = self.doing_now(id, ws);
        }
        // Only with room to show all of the command: nobody allows what they can't read.
        if self.fold.width() >= px(ANSWER_WIDTH) {
            now.may = ws.bot_thread_may(id);
        }
        // Asked again, one from a chat app would be answered on someone's phone.
        if ws.bot_thread_chat(id).is_some() {
            now.ask = None;
        }
        Some(now)
    }

    /// How long `thread` has been at it.
    fn at_it_for(&self, thread: &str, cx: &App) -> Option<Duration> {
        let ws = self.workspace.read(cx);
        ws.live
            .get(thread)
            .and_then(|l| l.turn_started)
            .map(|s| s.elapsed())
            .or_else(|| ws.machines.working_for(thread))
    }

    /// While the bot on screen works, its clock ticks: one draw a second, and none while the
    /// window is hidden (nothing draws, so nothing asks for the next).
    pub(super) fn keep_time(&mut self, working: bool, window: &Window, cx: &mut Context<Self>) {
        if !working {
            self.ticking = None;
        } else if self.ticking.is_none() && window.is_visible() {
            self.ticking = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let _ = this.update(cx, |this, cx| {
                    this.ticking = None;
                    cx.notify();
                });
            }));
        }
    }

    /// What `thread` is at, in the words its bot's row in the list and the character on the
    /// composer both use. Between two quick steps the first stays said.
    fn doing_now(&self, thread: &str, ws: &Workspace) -> String {
        let kept;
        let items: &[Item] = match ws.live.get(thread).filter(|l| l.loaded) {
            Some(live) => &live.items,
            None => {
                kept = ws.bot_transcript(thread);
                &kept
            }
        };
        // Its last task alone: a thread can be long, and this is read for each draw.
        let from = (items.iter())
            .rposition(|i| matches!(i, Item::User { aside: false, .. }))
            .unwrap_or(0);
        let mut words = doing(turns(&items[from..]).last());
        let mut did = self.did.borrow_mut();
        if words != next() {
            did.insert(thread.to_string(), (words.clone(), self.frame_at));
        } else if let Some((last, at)) = did.get(thread)
            && self.frame_at.saturating_duration_since(*at) < LINGERS
        {
            words = last.clone();
        }
        words.shown().into_owned()
    }

    /// What `bot` is at, for its row in the list: of the thread its chat speaks about, when
    /// that's at work.
    pub(super) fn row_doing(&self, bot: &Bot, ws: &Workspace) -> Option<String> {
        let t = bot.trek.as_ref()?;
        let at_work = |id: &&String| ws.thread_state(id) == ThreadState::Working;
        let thread = (ws.bot_speaks_of(t).map(|(id, _)| id))
            .filter(at_work)
            .or_else(|| t.threads.iter().rev().find(at_work))?;
        Some(self.doing_now(thread, ws))
    }

    /// The files `wrote` names that are there, under the answer `at`: as last looked for, off the
    /// main thread. What's found out since is drawn when it's in.
    pub(super) fn files_there(
        &self,
        at: &str,
        wrote: &[String],
        cwd: Option<&Path>,
        cx: &mut Context<Self>,
    ) -> Vec<PathBuf> {
        if wrote.is_empty() {
            return vec![];
        }
        let mut all = self.there.borrow_mut();
        let known = all.get(at).filter(|t| t.wrote == wrote);
        let files = known.map(|t| t.files.clone()).unwrap_or_default();
        if known.is_some_and(|t| {
            t.look.is_some() || self.frame_at.saturating_duration_since(t.at) < LOOK_AGAIN
        }) {
            return files;
        }
        let (names, cwd) = (wrote.to_vec(), cwd.map(Path::to_path_buf));
        let found = cx.background_spawn(async move { placed(&names, cwd.as_deref()) });
        let key = at.to_string();
        let look = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(t) = this.there.borrow_mut().get_mut(&key) {
                    t.look = None;
                    if t.files != found {
                        t.files = found;
                        cx.notify();
                    }
                }
            });
        });
        all.insert(
            at.to_string(),
            There {
                wrote: wrote.to_vec(),
                files: files.clone(),
                at: self.frame_at,
                look: Some(look),
            },
        );
        files
    }

    /// What it says as its chat opens is there at once; what it says next fades in.
    pub(super) fn opens_with(&mut self, bot: &Bot, now: Option<&Now>) {
        self.open_with(bot, now.map(|n| &n.words));
    }

    fn open_with(&mut self, bot: &Bot, words: Option<&String>) {
        match &mut self.opened {
            Some((id, said)) if *id == bot.id => {
                if said.as_ref() != words {
                    *said = None;
                }
            }
            _ => self.opened = Some((bot.id.clone(), words.cloned())),
        }
    }

    /// Notices work ending while its chat is looked at, for the character to be glad about.
    /// And since when Allow or Try again has been there, for what it would do now.
    pub(super) fn notice_the_end(&mut self, now: Option<&Now>, cx: &mut Context<Self>) {
        let offer = now.and_then(Now::offers);
        if self.offered.as_ref().map(|(o, _)| o) != offer.as_ref() {
            // The app's clock, which a test holds still.
            let now = cx.background_executor().now();
            self.offered = offer.map(|o| (o, now));
        }
        let Some(now) = now else {
            self.at_work = None;
            return;
        };
        match now.state {
            ThreadState::Working | ThreadState::NeedsApproval => {
                // Answered already, what's left of it ends quietly.
                self.at_work = now.thread.clone().filter(|_| !now.answered);
                self.glad = None;
            }
            _ => {
                let was = self.at_work.take();
                if now.finished() && was.is_some() && was == now.thread {
                    let over = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(GLAD).await;
                        let _ = this.update(cx, |this, cx| {
                            this.glad = None;
                            cx.notify();
                        });
                    });
                    self.glad = was.map(|t| (t, over));
                }
            }
        }
    }

    /// The character on the composer, with what it's doing.
    pub(super) fn now_line(
        &self,
        bot: &Bot,
        now: Option<Now>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let glad = (now.as_ref().zip(self.glad.as_ref()))
            .is_some_and(|(n, (t, _))| n.thread.as_ref() == Some(t));
        let (mood, status) = {
            let ws = self.workspace.read(cx);
            let status = ws.bot_status(bot, &ws.threads_calling());
            let mood = match (&now, portrait::mood(bot, status, ws)) {
                // At work somewhere else (a group), its face says so and the words don't.
                (Some(n), _) if n.state == ThreadState::NeedsApproval => Mood::Alert,
                _ if glad => Mood::Happy,
                (_, mood) => mood,
            };
            (mood, status)
        };
        let clock = now
            .as_ref()
            .filter(|n| n.state == ThreadState::Working)
            .and_then(|n| n.thread.as_deref())
            .and_then(|t| self.at_it_for(t, cx))
            .filter(|d| d.as_secs() > 0)
            .map(crate::time::elapsed);
        let said = now.as_ref().map(|n| {
            let color = match n.state {
                ThreadState::Working => crate::palette::working(cx),
                ThreadState::NeedsApproval => crate::palette::needs_you_text(cx),
                ThreadState::Failed => crate::palette::failed(cx),
                _ if glad => theme.foreground,
                _ => theme.muted_foreground,
            };
            let opened = (self.opened.as_ref())
                .is_some_and(|(id, said)| *id == bot.id && said.as_ref() == Some(&n.words));
            let words = v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .when(glad, |el| {
                            el.child(
                                Icon::new(crate::assets::Lucide::Check)
                                    .size(px(14.))
                                    .text_color(crate::palette::emerald(cx)),
                            )
                        })
                        .child(
                            div()
                                .id(match n.stopped {
                                    true => "bot-now-stopped",
                                    false => "bot-now-told",
                                })
                                .test_support()
                                .min_w_0()
                                .truncate()
                                .text_size(px(text::LABEL))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color)
                                .child(n.words.clone()),
                        ),
                )
                // To be allowed here, all of it is read here.
                .children(n.may.clone().map(|(_, command)| {
                    div()
                        .id("bot-now-command")
                        .test_support()
                        .font_family(theme.mono_font_family.clone())
                        .text_size(px(text::LABEL))
                        .text_color(theme.foreground)
                        .child(command)
                }))
                .children(n.more.clone().filter(|_| n.may.is_none()).map(|m| {
                    div()
                        .id("bot-now-more")
                        .test_support()
                        .tip(m.clone())
                        .truncate()
                        .text_size(px(text::LABEL))
                        .text_color(theme.foreground.opacity(0.8))
                        .child(m)
                }));
            // Each new line comes up where the last one was, never from nothing: the steps can
            // follow each other fast.
            let words = match opened {
                true => words.into_any_element(),
                false => words
                    .with_animation(
                        SharedString::from(format!("now-{}-{}-{glad}", bot.id, n.words)),
                        crate::motion::timed(crate::motion::FADE),
                        |el, t| el.opacity(0.35 + 0.65 * t),
                    )
                    .into_any_element(),
            };
            h_flex()
                // Its state, where the header leaves it to be said here.
                .id(match n.tells(status) {
                    true => state_id(status),
                    false => "bot-now-said".into(),
                })
                .test_support()
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .child(words)
                .children(clock.map(|c| {
                    div()
                        .id("bot-now-clock")
                        .test_support()
                        .flex_none()
                        .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(c)
                }))
        });
        let id = now.as_ref().and_then(|n| n.thread.clone());
        h_flex()
            .id("bot-now")
            .test_support()
            .w_full()
            .max_w(px(CHAT_W))
            .min_h(px(STANDS))
            .items_end()
            .gap(px(8.))
            .pl(px(8.))
            .pr(px(4.))
            .child(portrait(&bot.avatar(), STANDS, mood, 0))
            .child(
                h_flex()
                    .id(match &id {
                        Some(t) => SharedString::from(format!("bot-result-{t}")),
                        None => "bot-now-words".into(),
                    })
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(STANDS))
                    .gap(px(6.))
                    .children(said)
                    .children(now.map(|n| self.now_buttons(bot, n, cx))),
            )
            .into_any_element()
    }

    /// `press` is for `offer`: it was there long enough to be read, and this isn't the second half
    /// of a double click, whose first half was for something else.
    fn was_read(&self, offer: Option<&Offer>, press: &ClickEvent, cx: &App) -> bool {
        let now = cx.background_executor().now();
        press.click_count() < 2
            && (self.offered.as_ref()).is_some_and(|(o, at)| {
                Some(o) == offer && now.saturating_duration_since(*at) >= KEY_GUARD
            })
    }

    /// What can be done about it: Review, Stop, Try again, or its thread.
    fn now_buttons(&self, bot: &Bot, now: Now, cx: &mut Context<Self>) -> AnyElement {
        let offer = now.offers();
        let Some(thread) = now.thread else {
            return div().into_any_element();
        };
        let open = |label: String| {
            let thread = thread.clone();
            Button::new(SharedString::from(format!("bot-open-{thread}")))
                .small()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| this.open_thread(thread.clone(), cx)))
        };
        let row = h_flex().flex_none().gap(px(4.));
        // Its thread is there for more, and stays quieter than what's said. It's last in the row,
        // so it's in the same place whatever comes and goes beside it.
        let quiet = open(t!("toast-open-thread"))
            .ghost()
            .text_color(cx.theme().muted_foreground);
        if let Some((request, _)) = now.may {
            let answer = |id: &'static str, label: String, decision: Decision| {
                let (thread, request, offer) = (thread.clone(), request.clone(), offer.clone());
                Button::new(id).small().label(label).on_click(cx.listener(
                    move |this, press: &ClickEvent, window, cx| {
                        // A press meant for what was there a moment ago never allows.
                        if decision == Decision::Allow && !this.was_read(offer.as_ref(), press, cx)
                        {
                            crate::toast::push(window, t!("bot-allow-early"), cx);
                            return;
                        }
                        // Nor does a double click refuse the next thing asked too.
                        if press.click_count() > 1 {
                            return;
                        }
                        this.workspace
                            .update(cx, |ws, cx| ws.respond(&thread, &request, decision, cx));
                    },
                ))
            };
            return row
                .child(crate::ui::ember_button(
                    answer("bot-allow", t!("rules-allow"), Decision::Allow),
                    cx,
                ))
                .child(answer("bot-deny", t!("rules-deny"), Decision::Deny).outline())
                .child(quiet)
                .into_any_element();
        }
        match now.state {
            ThreadState::NeedsApproval => {
                // Review is for what needs you: ember, as Allow is.
                row.child(crate::ui::ember_button(open(t!("changes-review")), cx))
            }
            ThreadState::Working => {
                let stop = thread.clone();
                let button = Button::new("bot-stop").small().outline();
                let button = button.label(t!("composer-stop"));
                row.child(
                    button.on_click(cx.listener(move |this, press: &ClickEvent, _, cx| {
                        // The second half of a double click was for what stood here before.
                        if press.click_count() < 2 {
                            this.workspace.update(cx, |ws, cx| ws.interrupt(&stop, cx));
                        }
                    })),
                )
                .child(quiet)
            }
            ThreadState::Failed if now.ask.is_some() => {
                let (bot, thread) = (bot.id.clone(), thread.clone());
                let (ask, files) = now.ask.unwrap_or_default();
                let button = Button::new("bot-again").small().outline();
                row.child(
                    button
                        .label(t!("connections-try-again"))
                        .on_click(cx.listener(move |this, press: &ClickEvent, window, cx| {
                            // Stop was here: a press meant for it sends nothing again.
                            if !this.was_read(offer.as_ref(), press, cx) {
                                crate::toast::push(window, t!("bot-again-early"), cx);
                                return;
                            }
                            this.workspace.update(cx, |ws, cx| {
                                let (ask, files) = (ask.clone(), files.clone());
                                ws.bot_send(&bot, Some(thread.clone()), ask, files, cx)
                            });
                        })),
                )
                .child(quiet)
            }
            _ => row.child(quiet),
        }
        .into_any_element()
    }

    /// Under an answer: Copy, the files it wrote, its thread, and what it ran on.
    pub(super) fn result_line(&self, key: &str, line: Came, cx: &mut Context<Self>) -> AnyElement {
        let Came {
            answer,
            files,
            model,
            opens,
        } = line;
        let theme = cx.theme().clone();
        let copied = self.copied.as_ref().is_some_and(|(k, _)| k == key);
        let (k, words) = (key.to_string(), answer.to_string());
        let more = files.len().saturating_sub(FILES_SHOWN);
        h_flex()
            .id(SharedString::from(format!("bot-answer-{key}")))
            .test_support()
            .w_full()
            .flex_wrap()
            .gap(px(4.))
            .mt(px(-6.))
            .pl(px(6.))
            // As far as the answer goes.
            .pr(px(60.)) // scale: ok, the answer's own right margin
            .child(
                Button::new(SharedString::from(format!("bot-copy-{key}")))
                    .xsmall()
                    .ghost()
                    .icon(match copied {
                        true => Icon::new(crate::assets::Lucide::Check)
                            .text_color(crate::palette::emerald(cx)),
                        false => Icon::new(gpui_kit::component::IconName::Copy),
                    })
                    .label(match copied {
                        true => t!("connections-copied"),
                        false => t!("connections-copy"),
                    })
                    .text_color(theme.muted_foreground)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(words.clone()));
                        this.say_copied(k.clone(), cx);
                    })),
            )
            .children(files.iter().take(FILES_SHOWN).enumerate().map(|(i, p)| {
                let path = p.clone();
                let name = (p.file_name())
                    .map(|n| one_line(&n.to_string_lossy(), 32))
                    .unwrap_or_default();
                Button::new(SharedString::from(format!("bot-file-{key}-{i}")))
                    .xsmall()
                    .ghost()
                    .bg(theme.foreground.opacity(0.06))
                    .icon(
                        Icon::new(gpui_kit::component::IconName::FileText)
                            .text_color(theme.muted_foreground),
                    )
                    .label(name)
                    .tooltip(match only_shown(p) {
                        true => t!("palette-open-item", item = p.display().to_string()),
                        false => t!("bot-file-show", file = p.display().to_string()),
                    })
                    .on_click(move |_, _, cx| open_result(&path, cx))
            }))
            .when(more > 0, |el| {
                el.child(
                    div()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(t!("bot-files-more", count = more)),
                )
            })
            .children(opens.map(|t| {
                let thread = t.to_string();
                Button::new(SharedString::from(format!("bot-open-{t}")))
                    .xsmall()
                    .ghost()
                    .label(t!("toast-open-thread"))
                    .text_color(theme.muted_foreground)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_thread(thread.clone(), cx)),
                    )
            }))
            .child(div().flex_1())
            .children(model.map(|m| {
                div()
                    .pr(px(6.))
                    .text_size(to_rems(text::META))
                    .text_color(theme.muted_foreground)
                    .child(m.to_string())
            }))
            .into_any_element()
    }

    /// Copy says so for a moment.
    fn say_copied(&mut self, key: String, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1600))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            });
        });
        self.copied = Some((key, task));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // By name: `gpui_kit::*` has a `test` of its own.
    use super::super::turns;
    use super::{Path, PathBuf, Task, ThreadState, doing, only_shown, placed, step_words, told};
    use crate::workspace::bots::telling;
    use trek_core::store::{Item, ToolStatus};

    #[test]
    fn a_chat_speaks_about_what_needs_you_first() {
        use ThreadState::*;
        assert_eq!(telling(&[]), None);
        assert_eq!(telling(&[(Finished, 1), (Finished, 1)]), Some(1));
        assert_eq!(telling(&[(Working, 1), (Finished, 2)]), Some(0));
        let asks = [(NeedsApproval, 1), (Working, 2), (Finished, 3)];
        assert_eq!(telling(&asks), Some(0));
        assert_eq!(telling(&[(Working, 1), (Failed, 3), (Working, 2)]), Some(2));
        // With nothing under way, what happened last: an older thread that failed since.
        assert_eq!(telling(&[(Failed, 3), (Finished, 2)]), Some(0));
    }

    #[test]
    fn a_step_says_what_its_about() {
        for (title, detail, words) in [
            ("Read", "/work/site/docs/notes.md", "Read notes.md"),
            ("Edit", "src/a.rs, src/b.rs", "Edit a.rs, b.rs"),
            ("Run command", "cargo test\n--all", "Run cargo test …"),
            ("Search the web", "bees", "Search bees"),
            // Its agent's own words, or nothing more to say.
            ("Grouped them by area", "", "Grouped them by area"),
            ("Run command", "", "Run command"),
        ] {
            assert_eq!(step_words(title, detail), words);
        }
    }

    #[test]
    fn it_says_what_its_at() {
        let mut task = Task::default();
        assert_eq!(doing(None), "Thinking");
        assert_eq!(doing(Some(&task)), "Thinking");
        task.steps = vec![
            ("Read the log".into(), Some(ToolStatus::Done)),
            ("Run the tests".into(), Some(ToolStatus::Running)),
        ];
        assert_eq!(doing(Some(&task)), "Run the tests");
        task.steps[1].1 = Some(ToolStatus::Done);
        assert_eq!(doing(Some(&task)), "Thinking about the next step");
        // What it said before the step isn't its answer yet.
        task.answer = "I'll run them.".into();
        assert_eq!(doing(Some(&task)), "Thinking about the next step");
        task.saying = true;
        assert_eq!(doing(Some(&task)), "Writing it up");
        // Its answer is there, and its sub-agents aren't done.
        task.took = Some(12);
        assert_eq!(doing(Some(&task)), "Answered, and still at work");
    }

    #[test]
    fn how_it_ended_and_why() {
        let done = Task {
            took: Some(74),
            ..Default::default()
        };
        let said = |state, task: &Task| told("t".into(), state, Some(task), None, false);
        let now = said(ThreadState::Finished, &done).unwrap();
        assert_eq!(now.words, "Finished in 1m 14s");
        // Nothing has run yet, so there's nothing to say about how it went.
        assert_eq!(said(ThreadState::Finished, &Task::default()), None);
        let stopped = Task {
            stopped: true,
            ..Default::default()
        };
        let now = said(ThreadState::Finished, &stopped).unwrap();
        assert_eq!(now.words, "Stopped");
        // Stopped after it had answered, too.
        let late = Task {
            took: Some(12),
            ..stopped
        };
        let now = said(ThreadState::Finished, &late).unwrap();
        assert_eq!(now.words, "Stopped");
        let offline = told("t".into(), ThreadState::Paused, Some(&done), None, true).unwrap();
        assert_eq!(offline.words, "Waiting for the connection");
        let failed = Task {
            ask: "Check the build".into(),
            images: vec!["log.txt".into()],
            error: Some("The network\nwent away".into()),
            ..Default::default()
        };
        let now = said(ThreadState::Failed, &failed).unwrap();
        assert_eq!(now.more.as_deref(), Some("The network went away"));
        let again = (
            "Check the build".to_string(),
            vec![PathBuf::from("log.txt")],
        );
        assert_eq!(now.ask, Some(again));
    }

    #[test]
    fn a_tasks_files_are_its_own_and_a_script_is_never_opened() {
        let user = |text: &str| Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        };
        let did = |title: &str, path: &str| Item::Tool {
            id: format!("{title} {path}"),
            title: title.into(),
            detail: path.into(),
            output: String::new(),
            status: ToolStatus::Done,
        };
        // Under the folder the thread is in, on any system.
        let cwd = std::env::temp_dir().join(format!("trek-files-{}", uuid::Uuid::new_v4()));
        let plan = cwd.join("elsewhere").join("plan.txt");
        std::fs::create_dir_all(cwd.join("elsewhere")).unwrap();
        for there in [
            "notes.md",
            "run.sh",
            "draft.md",
            "bees, wasps.md",
            "a.md",
            "b.md",
        ] {
            std::fs::write(cwd.join(there), "x").unwrap();
        }
        std::fs::write(&plan, "x").unwrap();
        let items = [
            user("one"),
            did("Write", "notes.md"),
            user("two"),
            did("Write", &plan.display().to_string()),
            did("Write", "run.sh"),
            did("Write", "draft.md"),
            did("Delete", "draft.md"),
            user("three"),
            did("Edit", "a.md, bees, wasps.md, gone.md, b.md"),
            did("Edit", "bees, wasps.md"),
            did("Edit", "elsewhere"),
        ];
        let tasks = turns(&items);
        let files = |i: usize| placed(&tasks[i].files, Some(&cwd));
        assert_eq!(files(0), [cwd.join("notes.md")]);
        assert_eq!(files(1), [plan, cwd.join("run.sh")]);
        // A name with a comma is one file, and one that isn't there (or is a folder) is none.
        let named =
            |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|n| cwd.join(n)).collect() };
        assert_eq!(files(2), named(&["a.md", "b.md", "bees, wasps.md"]));
        std::fs::remove_file(cwd.join("a.md")).unwrap();
        assert_eq!(files(2), named(&["b.md", "bees, wasps.md"]));
        std::fs::remove_dir_all(&cwd).unwrap();
        assert_eq!(placed(&tasks[0].files, None), Vec::<PathBuf>::new());
        assert!(only_shown(Path::new("a/notes.MD")));
        for risky in ["run.sh", "go.command", "page.html", "tool.app", "x"] {
            assert!(!only_shown(Path::new(risky)), "{risky}");
        }
    }
}
