//! What's asked on the board and what came of it, written into the board's own thread as it
//! happens (`trek_core::designs::chat`), and what the panel shows with it (`pane`).

use super::DesignsView;
use super::why;
use super::work::{Job, Waits, closed, copied_from};
use crate::workspace::{ItemRef, PanelTool, Route, Scope, WorkspaceEvent};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::time::Instant;
use trek_core::designs::chat::{Chat, How, Left, Note, What, Why};
use trek_core::designs::work::Ask;
use trek_core::store::{Item, now_ms};
use trek_i18n::{Said, said, t};

/// One request that's being done, as a line over the message box.
#[derive(Clone, PartialEq)]
pub(super) struct Line {
    pub job: String,
    pub words: SharedString,
    pub began: Instant,
    /// It asks something: that's answered in its thread.
    pub needs: bool,
    pub follow: bool,
}

/// What came of a request, under its answer.
#[derive(Clone, PartialEq)]
pub(super) enum Came {
    Nothing,
    /// The page has changed, and that's the last thing that was done to the board.
    Undo,
    Undone,
    Versions {
        frame: String,
        /// Each one's id, name and size.
        all: Vec<(String, SharedString, (f32, f32))>,
        now: Versions,
    },
    /// It didn't work out, or was stopped: its thread has the rest.
    Thread(String),
    /// It's being built, in a thread of the person's own.
    Built(String),
}

#[derive(Clone, PartialEq)]
pub(super) enum Versions {
    /// Nobody has seen them.
    Ready,
    /// They're being looked at, and this one has the keyboard.
    Choosing(Option<String>),
    /// They were left for later.
    Left,
    /// This one is the page now.
    Kept(SharedString),
}

/// All that the panel draws of the board. It's drawn again when this isn't what it was: the board
/// itself moves many times a second.
#[derive(Clone, PartialEq, Default)]
pub(super) struct Seen {
    pub board: SharedString,
    /// The request whose own thread is shown, in words.
    pub worker: Option<SharedString>,
    pub lines: Vec<Line>,
    /// Whether anything was ever asked.
    pub said: bool,
    came: Vec<Came>,
    /// What the box is about: a frame, and its size in words.
    pub about: (SharedString, SharedString),
}

fn made_of(ask: &Ask) -> What {
    match ask {
        Ask::Improve | Ask::Redraw { .. } => What::Improve,
        Ask::New { .. } => What::New,
        Ask::Change(_) | Ask::Part { .. } => What::Change,
        // Its number comes with the job (`note_asked`).
        Ask::Takes { .. } => What::Versions(0),
    }
}

impl DesignsView {
    /// The chat of the board in `dir`, the open one or not, changed and kept.
    fn in_chat<R>(&mut self, dir: &Path, change: impl FnOnce(&mut Chat) -> R) -> R {
        let open = self.kept.as_ref().is_some_and(|k| k.dir == dir);
        let mut other;
        let chat = match open {
            true => &mut self.chat,
            false => {
                other = Chat::open(dir);
                &mut other
            }
        };
        let was = chat.clone();
        let done = change(chat);
        if *chat != was
            && let Err(why) = chat.save(dir)
        {
            self.unsaved(dir, &why);
        }
        done
    }

    /// The thread of the board in `dir`, made with the first thing that's said on it.
    fn chat_thread(&mut self, dir: &Path, cx: &mut Context<Self>) -> Option<String> {
        let ws = self.workspace.read(cx);
        let there = |id: &String| ws.thread(id).is_some();
        let kept = match self.kept.as_ref().filter(|k| k.dir == dir) {
            Some(_) => self.chat.thread.clone(),
            None => Chat::open(dir).thread,
        };
        if let Some(id) = kept.filter(there) {
            return Some(id);
        }
        let name = match self.kept.as_ref().filter(|k| k.dir == dir) {
            Some(kept) => kept.board.name.clone(),
            None => trek_core::designs::open(dir).ok()?.board.name,
        };
        let made = (self.workspace).update(cx, |ws, cx| ws.board_thread(&name, dir, cx));
        let id = made
            .inspect_err(|why| tracing::warn!("no thread for {}: {why}", dir.display()))
            .ok()?;
        self.in_chat(dir, |chat| {
            // What the notes were about went with the thread before, but for what isn't done.
            chat.notes.retain_mut(|n| {
                n.asked.clear();
                n.left.is_some()
            });
            chat.thread = Some(id.clone());
        });
        self.show_chat(cx);
        Some(id)
    }

    /// What the person asked is said in the chat, in their own words.
    pub(super) fn note_asked(&mut self, job: &Job, name: &str, cx: &mut Context<Self>) {
        let of = copied_from(name);
        let (words, name) = match &job.ask {
            Ask::Change(words) => (words.clone(), name.to_string()),
            Ask::Part {
                name: part, words, ..
            } => (words.clone(), format!("{name} · {part}")),
            Ask::Redraw { words } if !words.trim().is_empty() => (words.clone(), name.to_string()),
            Ask::Improve | Ask::Redraw { .. } => {
                (t!("designs-asked-improve", screen = of), name.to_string())
            }
            Ask::New { words, .. } => (words.clone(), name.to_string()),
            Ask::Takes { shown } if shown.is_empty() => (
                t!("designs-title-versions", screen = name),
                name.to_string(),
            ),
            Ask::Takes { .. } => (
                t!("designs-asked-more-versions", screen = name),
                name.to_string(),
            ),
        };
        let what = match made_of(&job.ask) {
            What::Versions(_) => What::Versions(job.set),
            what => what,
        };
        let left = Left {
            ask: job.ask.clone(),
            on: job.on.as_ref().map(|on| on.kept()).unwrap_or_default(),
            with: job.with.clone(),
            set: job.set,
            here: Default::default(),
            came: false,
            unseen: false,
            plan: String::new(),
            wrong: None,
        };
        self.in_chat(&job.board.clone(), |chat| match job.on.is_none() {
            true => chat.asked_anew(&job.frame, &job.ask),
            false => chat.part_anew(&job.frame),
        });
        let note = Note {
            id: job.id.clone(),
            what,
            frames: vec![job.frame.clone()],
            name,
            asked: vec![],
            worker: None,
            ended: None,
            took: None,
            left: Some(left),
        };
        self.say_asked(&job.board.clone(), note, words, &job.with, cx);
    }

    fn say_asked(
        &mut self,
        dir: &Path,
        mut note: Note,
        words: String,
        with: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        let Some(thread) = self.chat_thread(dir, cx) else {
            return;
        };
        note.asked = self.write_said(&thread, words, with, cx);
        self.in_chat(dir, |chat| chat.notes.push(note));
        cx.notify();
    }

    fn write_said(
        &mut self,
        thread: &str,
        words: String,
        with: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Vec<String> {
        let said = Item::User {
            text: words,
            images: (with.iter())
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            at: Some(now_ms()),
            resume: None,
            // No turn starts with it here, and there's none to go back to.
            aside: true,
        };
        (self.workspace).update(cx, |ws, cx| ws.write_in(thread, vec![said], cx))
    }

    /// More was said to the agent that's at the job `id`.
    pub(super) fn note_more(
        &mut self,
        id: &str,
        words: String,
        with: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.job(id).map(|j| j.board.clone()) else {
            return;
        };
        let Some(thread) = self.chat_thread(&dir, cx) else {
            return;
        };
        let said = self.write_said(&thread, words.clone(), with, cx);
        self.in_chat(&dir, |chat| {
            if let Some(note) = chat.note(id) {
                note.asked.extend(said);
                if let Some(left) = &mut note.left {
                    left.ask.more(&words);
                    left.with.extend(with.iter().cloned());
                }
            }
        });
        cx.notify();
    }

    /// What the job `id` was asked for has a name of its own now.
    pub(super) fn note_named(&mut self, dir: &Path, id: &str, name: &str) {
        self.in_chat(dir, |chat| {
            if let Some(note) = chat.note(id) {
                note.name = name.to_string();
            }
        });
    }

    /// The request `id` is seen on the frame `frame` from now on: the one it was seen on is put
    /// away.
    pub(super) fn note_stands(&mut self, dir: &Path, id: &str, frame: &str) {
        self.in_chat(dir, |chat| {
            if let Some(note) = chat.note(id) {
                note.frames.retain(|f| f != frame);
                note.frames.push(frame.to_string());
            }
        });
    }

    /// The agent has said what the page will be.
    pub(super) fn note_plan(&mut self, dir: &Path, id: &str, plan: &str) {
        self.in_chat(dir, |chat| {
            if let Some(left) = chat.note(id).and_then(|n| n.left.as_mut()) {
                left.plan = plan.to_string();
            }
        });
    }

    /// The request is gone on with, or asked for again: as it is now, and not over.
    pub(super) fn note_again(&mut self, job: &Job) {
        self.in_chat(&job.board.clone(), |chat| {
            if let Some(note) = chat.note(&job.id) {
                note.ended = None;
                if let Some(left) = &mut note.left {
                    (left.ask, left.wrong) = (job.ask.clone(), None);
                }
            }
        });
    }

    /// Nothing more is wanted of the request `id`.
    pub(super) fn note_let_go(&mut self, dir: &Path, id: &str) {
        self.in_chat(dir, |chat| {
            if let Some(note) = chat.note(id) {
                note.left = None;
            }
        });
    }

    /// The request `id` is to be done without what's there having been seen.
    pub(super) fn note_unseen(&mut self, dir: &Path, id: &str) {
        self.in_chat(dir, |chat| {
            if let Some(left) = chat.note(id).and_then(|n| n.left.as_mut()) {
                left.unseen = true;
            }
        });
    }

    /// The job is done in `thread`.
    pub(super) fn note_worker(&mut self, id: &str, thread: &str) {
        let Some(dir) = self.job(id).map(|j| j.board.clone()) else {
            return;
        };
        self.in_chat(&dir, |chat| {
            if let Some(note) = chat.note(id) {
                note.worker = Some(thread.to_string());
            }
        });
    }

    /// What of the job `id` is on the board by now.
    pub(super) fn note_here(&mut self, id: &str) {
        let Some(job) = self.job(id) else { return };
        let (dir, here, came) = (job.board.clone(), job.here.clone(), job.came());
        let on = job.on.as_ref().map(|on| on.kept()).unwrap_or_default();
        self.in_chat(&dir, |chat| {
            if let Some(left) = chat.note(id).and_then(|n| n.left.as_mut()) {
                (left.here, left.came, left.on) = (here, came, on);
            }
        });
    }

    /// The job is over: its agent's last words, or why nothing came of it.
    pub(super) fn note_ended(
        &mut self,
        job: &Job,
        how: How,
        why: Option<&Why>,
        cx: &mut Context<Self>,
    ) {
        let last = |thread: &String| {
            let ws = self.workspace.read(cx);
            let folder = ws.thread(thread).and_then(|t| t.cwd.clone());
            if let Some(said) = folder.and_then(|f| trek_core::designs::work::said(&f)) {
                return Some(said);
            }
            let items = ws.transcript_items(thread);
            items.into_iter().rev().find_map(|i| match i {
                Item::Assistant { text } if !text.trim().is_empty() => Some(text),
                _ => None,
            })
        };
        let said = match how {
            How::Made => Item::Assistant {
                text: (job.thread.as_ref().and_then(last))
                    .unwrap_or_else(|| t!("designs-said-done")),
            },
            How::Stopped => Item::Notice {
                text: said!("designs-stopped"),
            },
            How::Failed => Item::Notice {
                text: match why {
                    Some(_) => why::what(why, &job.agent),
                    None => said!("designs-said-nothing"),
                },
            },
        };
        let took = job.began.elapsed().as_secs() as u32;
        self.in_chat(&job.board.clone(), |chat| {
            if let Some(note) = chat.note(&job.id) {
                note.took = job.took();
                match (how, &mut note.left) {
                    // There's more of it to come, if the person says so.
                    (How::Made, Some(left)) if why.is_some() => left.wrong = why.cloned(),
                    (How::Failed, Some(left)) => left.wrong = why.cloned(),
                    (_, left) => *left = None,
                }
            }
        });
        self.say_ended(&job.board.clone(), &job.id, how, said, took, cx);
    }

    fn say_ended(
        &mut self,
        dir: &Path,
        id: &str,
        how: How,
        said: Item,
        took_secs: u32,
        cx: &mut Context<Self>,
    ) {
        let Some(thread) = self.chat_thread(dir, cx) else {
            return;
        };
        let end = Item::TurnEnd {
            at: now_ms(),
            took_secs,
        };
        let ids = (self.workspace).update(cx, |ws, cx| ws.write_in(&thread, vec![said, end], cx));
        self.in_chat(dir, |chat| {
            if let (Some(note), Some(end)) = (chat.note(id), ids.last()) {
                note.ended = Some((how, end.clone()));
            }
        });
        // Its thread was watched while it worked: what came of it is on the board's.
        if self.chat_at.as_deref() == Some(id) && how == How::Made {
            self.chat_at = None;
            self.show_chat(cx);
        }
        cx.notify();
    }

    /// Trek was closed while these were being done, and it says so. Those whose threads go on, or
    /// may by themselves, are gone on with; the others wait on their frames (`Under::Left`).
    pub(super) fn note_cut_off(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        let at_work = |id: &String| self.jobs.iter().any(|j| &j.id == id);
        let ids: Vec<String> = (self.chat.notes.iter())
            .filter(|n| n.ended.is_none() && !at_work(&n.id))
            .map(|n| n.id.clone())
            .collect();
        for id in ids {
            if self.goes_on_by_itself(&id, cx) {
                continue;
            }
            let said = Item::Notice { text: closed() };
            self.say_ended(&dir, &id, How::Failed, said, 0, cx);
        }
    }

    /// The picked screens were handed over to be built in `project`, in the thread `to`.
    pub(super) fn note_built(
        &mut self,
        dir: &Path,
        frames: Vec<String>,
        name: String,
        project: &str,
        to: Result<String, Said>,
        cx: &mut Context<Self>,
    ) {
        let id = uuid::Uuid::now_v7().simple().to_string();
        let note = Note {
            id: id.clone(),
            what: What::Build,
            frames,
            asked: vec![],
            worker: to.as_ref().ok().cloned(),
            ended: None,
            took: None,
            left: None,
            name: name.clone(),
        };
        let words = t!("designs-asked-build", what = name, project = project);
        self.say_asked(dir, note, words, &[], cx);
        let (how, said) = match to {
            Ok(_) => (
                How::Made,
                Item::Assistant {
                    text: t!("designs-said-building", project = project),
                },
            ),
            Err(why) => (
                How::Failed,
                Item::Notice {
                    text: said!("designs-not-handed", why = why),
                },
            ),
        };
        self.say_ended(dir, &id, how, said, 0, cx);
    }

    /// The frame `was` of the board in `dir` has another id.
    pub(super) fn chat_renamed(&mut self, dir: &Path, was: &str, to: &str) {
        self.in_chat(dir, |chat| chat.renamed(was, to));
    }

    // ───────────────────────────── what the panel shows ─────────────────────────────

    /// The panel shows the thread it should: the board's, or that of the request it was sent to.
    pub(super) fn show_chat(&mut self, cx: &mut Context<Self>) {
        let at = self.chat_at.clone();
        let worker = at.and_then(|id| {
            let job = self.jobs.iter().find(|j| j.id == id);
            job.and_then(|j| j.thread.clone())
                .or_else(|| self.chat.note(&id)?.worker.clone())
        });
        let worker = worker.filter(|id| self.workspace.read(cx).thread(id).is_some());
        if worker.is_none() {
            self.chat_at = None;
        }
        let show = worker.or_else(|| self.chat.thread.clone());
        // This may be the workspace's own doing: it's told once that's over.
        let workspace = self.workspace.clone();
        cx.defer(move |cx| {
            workspace.update(cx, |ws, cx| ws.show_design_thread(show, cx));
        });
        cx.notify();
    }

    /// The panel shows the thread the request `id` is done in, or the board's again.
    pub(super) fn watch(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.chat_at = id;
        self.show_chat(cx);
    }

    /// F: the thread of who's at the picked frame, or what was last said of it, in the panel.
    pub(super) fn follow_agent(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.job_here() {
            if job.thread.is_none() {
                return self.say(t!("designs-only-just-started"), cx);
            }
            let id = job.id.clone();
            self.watch(Some(id), cx);
        } else {
            let at = self.choosing.as_ref().map(|c| c.frame.clone());
            let at = at.or_else(|| self.at().map(|f| f.id.clone()));
            let note = at.and_then(|id| self.chat.last_for(&id));
            let Some(item) = note.and_then(|n| n.asked.first().cloned()) else {
                return self.say(t!("designs-nothing-asked"), cx);
            };
            self.watch(None, cx);
            let workspace = self.workspace.clone();
            cx.defer(move |cx| {
                workspace.update(cx, |ws, cx| {
                    ws.reveal_in(&Scope::Design, ItemRef::Id(item), cx)
                });
            });
        }
        (self.workspace).update(cx, |_, cx| {
            cx.emit(WorkspaceEvent::OpenTool(PanelTool::Design))
        });
    }

    /// Whether the message box is in the panel now, not at the board's foot. The board keeps what
    /// has the keyboard in view in the room that's left.
    pub fn set_chat_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.chat_open != open {
            self.chat_open = open;
            self.kept_in_view = Some(Instant::now());
            let now = self.heading();
            if open {
                self.chat_back = None;
                self.before_chat = Some((now, now));
            } else {
                // Back to where it was, unless it was moved since.
                self.chat_back = (self.before_chat.take())
                    .filter(|(_, left)| *left == now)
                    .map(|(before, _)| before);
            }
            cx.notify();
        }
    }

    /// The frame a note is about, by the id it has on the board now.
    fn frame_of(&self, note: &Note) -> Option<String> {
        let board = &self.kept.as_ref()?.board;
        note.frames.iter().rev().find_map(|id| {
            let of =
                |f: &&trek_core::designs::Frame| f.id == *id || f.takes.iter().any(|t| t.id == *id);
            board.frames.iter().find(of).map(|f| f.id.clone())
        })
    }

    /// The words in the chat that `item` says were pressed: the frame they're about is picked.
    pub(super) fn to_said(&mut self, item: &str, cx: &mut Context<Self>) {
        let note = self.chat.asking(item).or_else(|| self.chat.ending(item));
        let Some(id) = note.and_then(|n| self.frame_of(n)) else {
            return self.tell(t!("designs-chat-screen-gone"), cx);
        };
        if self.choosing.is_some() {
            self.leave_takes(cx);
        }
        self.leave_open(cx);
        self.pick(id, false, cx);
        self.follow(cx);
    }

    /// Over what was asked: the frame it's for.
    pub(super) fn tag(&self, item: &str) -> Option<SharedString> {
        let note = self.chat.asking(item)?;
        Some(note.name.clone().into())
    }

    pub(super) fn came_of(&self, item: &str) -> Came {
        let Some(note) = self.chat.ending(item) else {
            return Came::Nothing;
        };
        self.result(note)
    }

    fn result(&self, note: &Note) -> Came {
        let made = matches!(note.ended, Some((How::Made, _)));
        if !made {
            return note.worker.clone().map_or(Came::Nothing, Came::Thread);
        }
        match note.what {
            What::Build => note.worker.clone().map_or(Came::Nothing, Came::Built),
            What::Improve | What::New => Came::Nothing,
            What::Change => {
                let asked = super::work::asked(&note.id);
                let is = |w: &super::Was| w.key.as_ref() == Some(&asked);
                match () {
                    _ if self.undo.last().is_some_and(is) => Came::Undo,
                    _ if self.redo.iter().any(is) => Came::Undone,
                    _ => Came::Nothing,
                }
            }
            What::Versions(set) => {
                let frame = self.frame_of(note);
                let of = frame.and_then(|id| self.kept.as_ref()?.board.frame(&id).cloned());
                let Some(of) = of else { return Came::Nothing };
                let mine: Vec<_> = of.takes.iter().filter(|t| t.set == set).collect();
                if mine.is_empty() {
                    return Came::Nothing;
                }
                // What was there before stands among them, by an id it had.
                let was = mine.iter().any(|t| note.frames.contains(&t.id));
                let kept = of.kept.clone().filter(|_| was);
                let now = match &self.choosing {
                    Some(c) if c.frame == of.id => {
                        let at = self.at().filter(|a| mine.iter().any(|t| t.id == a.id));
                        Versions::Choosing(at.map(|a| a.id.clone()))
                    }
                    _ if mine.iter().any(|t| t.fresh) => Versions::Ready,
                    _ => match kept {
                        Some(name) => Versions::Kept(name.into()),
                        None => Versions::Left,
                    },
                };
                Came::Versions {
                    frame: of.id.clone(),
                    all: (mine.iter())
                        .map(|t| (t.id.clone(), t.name.clone().into(), (t.w, t.h)))
                        .collect(),
                    now,
                }
            }
        }
    }

    /// The versions of `frame`, side by side, with `at` picked among them.
    pub(super) fn look_from_chat(
        &mut self,
        frame: String,
        at: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        if self.choosing.as_ref().is_none_or(|c| c.frame != frame) {
            if self.choosing.is_some() {
                self.leave_takes(cx);
            }
            self.leave_open(cx);
            self.pick(frame, false, cx);
            self.look(cx);
        }
        if let Some(at) = at {
            self.pick(at, false, cx);
        }
    }

    /// The chat shows the thread `id`, in which one of its requests was done.
    pub(super) fn watch_thread(&mut self, id: &str, cx: &mut Context<Self>) {
        let by = |n: &&Note| n.worker.as_deref() == Some(id);
        if let Some(note) = self.chat.notes.iter().find(by).map(|n| n.id.clone()) {
            self.watch(Some(note), cx);
        }
    }

    pub(super) fn board_dir(&self) -> Option<PathBuf> {
        Some(self.kept.as_ref()?.dir.clone())
    }

    pub(super) fn go_to_thread(&mut self, id: String, cx: &mut Context<Self>) {
        (self.workspace).update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx));
    }

    pub(super) fn undo_from_chat(&mut self, cx: &mut Context<Self>) {
        self.undo(true, cx);
    }

    pub(super) fn seen_in_chat(&self) -> Seen {
        let here = self.kept.as_ref().map(|k| k.dir.as_path());
        let lines = (self.jobs.iter())
            .filter(|j| Some(j.board.as_path()) == here)
            .map(|j| {
                let name = self.frame_name(&j.frame);
                let words = match &j.ask {
                    _ if j.needs => t!("designs-works-answer", screen = name),
                    _ if j.paused == Some(Waits::Connection) => {
                        t!("designs-works-connection", screen = name)
                    }
                    _ if j.paused.is_some() => t!("designs-works-limit", screen = name),
                    _ if j.seeing.is_some() => {
                        let what = j.seeing.clone().unwrap_or_default().to_string();
                        t!("designs-real-looking", what = what)
                    }
                    Ask::Improve | Ask::Redraw { .. } => {
                        t!("designs-works-improving", screen = copied_from(&name))
                    }
                    Ask::New { .. } if j.looking => match j.here.iter().flatten().count() {
                        n if n > 1 => t!("designs-chat-looking", count = n as i64),
                        _ => t!("designs-works-looking", screen = name),
                    },
                    Ask::New { .. } => match j.ideas.iter().flatten().count() {
                        n if n > 1 => match j.here.iter().flatten().count() {
                            0 => t!("designs-chat-first", count = n as i64),
                            here => {
                                t!("designs-chat-drawn", here = here as i64, count = n as i64)
                            }
                        },
                        _ => t!("designs-works-page"),
                    },
                    Ask::Change(_) => t!("designs-works-changing", screen = name),
                    Ask::Part { name, .. } => {
                        t!(
                            "designs-works-changing",
                            screen = trek_core::designs::part::said(name).shown()
                        )
                    }
                    Ask::Takes { .. } if j.looking => {
                        t!("designs-works-looking-versions", screen = name)
                    }
                    Ask::Takes { .. } => t!("designs-works-versions", screen = name),
                };
                Line {
                    job: j.id.clone(),
                    words: words.into(),
                    began: j.began,
                    needs: j.needs,
                    follow: j.thread.is_some(),
                }
            })
            .collect();
        let watched = self.chat_at.as_ref().map(|id| {
            let job = self.jobs.iter().find(|j| j.id == *id);
            let words = job.map(|j| (j.ask.title(&self.frame_name(&j.frame)).shown()).into_owned());
            let note = self.chat.notes.iter().find(|n| n.id == *id);
            words
                .or_else(|| note.map(|n| n.name.clone()))
                .unwrap_or_default()
                .into()
        });
        let about = match self.one() {
            Some(at) => (
                match &self.choosing {
                    Some(c) => format!("{}, {}", c.name, at.name).into(),
                    None => SharedString::from(at.name.clone()),
                },
                super::draw::size_words(at, self),
            ),
            None => (self.board_name(), SharedString::default()),
        };
        Seen {
            board: self.board_name(),
            worker: watched,
            lines,
            said: !self.chat.notes.is_empty(),
            came: self.chat.notes.iter().map(|n| self.result(n)).collect(),
            about,
        }
    }

    /// The board's chat as `file` has it, for pictures: a list of what was asked and answered.
    #[cfg(feature = "shots")]
    pub fn act_chat(&mut self, file: &Path, cx: &mut Context<Self>) -> anyhow::Result<()> {
        #[derive(serde::Deserialize)]
        struct Said {
            what: What,
            frame: String,
            name: String,
            asked: String,
            said: String,
            how: How,
            at: i64,
        }
        let all: Vec<Said> = serde_json::from_slice(&std::fs::read(file)?)?;
        let dir = self
            .board_dir()
            .ok_or_else(|| anyhow::anyhow!("no board"))?;
        self.chat = Chat::default();
        let thread = (self.chat_thread(&dir, cx)).ok_or_else(|| anyhow::anyhow!("no thread"))?;
        for one in all {
            let items = vec![
                Item::User {
                    text: one.asked,
                    images: vec![],
                    at: Some(one.at),
                    resume: None,
                    aside: true,
                },
                match one.how {
                    How::Made => Item::Assistant { text: one.said },
                    _ => Item::Notice {
                        text: one.said.into(),
                    },
                },
                Item::TurnEnd {
                    at: one.at,
                    took_secs: 1,
                },
            ];
            let ids = (self.workspace).update(cx, |ws, cx| ws.write_in(&thread, items, cx));
            let id = uuid::Uuid::now_v7().simple().to_string();
            let changed = one.what == What::Change && one.how == How::Made;
            self.in_chat(&dir, |chat| {
                chat.notes.push(Note {
                    id: id.clone(),
                    what: one.what,
                    frames: vec![one.frame],
                    name: one.name,
                    asked: vec![ids[0].clone()],
                    worker: None,
                    ended: Some((one.how, ids[2].clone())),
                    took: None,
                    left: None,
                })
            });
            if changed {
                self.step(Some(super::work::asked(&id)));
            }
        }
        self.show_chat(cx);
        Ok(())
    }
}
