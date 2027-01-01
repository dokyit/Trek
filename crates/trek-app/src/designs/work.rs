//! Agents at work on the board's pages: a better copy (I), a change in the person's words (/),
//! five takes (T), which people read of as versions. What's asked, and the folder it's done in: `trek_core::designs::work`.
//!
//! One frame has one piece of work at a time (`Job`), done in a thread of its own that F goes
//! to. What it makes is pictured as soon as it's there and goes on the board by itself; what
//! Trek then measures to be wrong with it goes back once, in the same thread.

use super::live::{self, Asks};
use super::part::OnPart;
use super::{Cam, DesignsView, bring, is_called, real, said_by, why};
use crate::workspace::design::BoardWork;
use crate::workspace::{Scope, Workspace};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};
use trek_core::designs::chat::{Fault, How, Left, Note, Why};
use trek_core::designs::faults::Faults;
use trek_core::designs::page::Files;
use trek_core::designs::work::{self, Ask, Idea, Start, TAKES, Take};
use trek_core::designs::{self, Asked, Board, Frame};
use trek_core::store::{INTERRUPTED, Item, Thread};
use trek_core::{HandHolding, RunState};
use trek_i18n::{Said, said, t};

/// How often the thread and its folder are looked at.
const LOOKS: Duration = Duration::from_millis(600);
/// A turn that hasn't begun after this isn't going to.
const BEGINS: Duration = Duration::from_secs(60);
/// What a page is called until its agent has said what it is.
pub(super) fn unnamed() -> Said {
    said!("designs-new-page")
}

/// What the page called `name` is a copy of, or `name` when it's none.
pub(super) fn copied_from(name: &str) -> &str {
    let end = said!("designs-improved", screen = "");
    let of = end.everywhere().find_map(|end| name.strip_suffix(&*end));
    of.unwrap_or(name)
}

/// A file nothing was written to for this long is whole, though the agent goes on.
const WHOLE: Duration = Duration::from_secs(3);

pub(super) struct Job {
    pub id: String,
    /// The board's folder: another board may be open by now.
    pub board: PathBuf,
    /// The frame it's for, by the id it has on the board now.
    pub frame: String,
    pub ask: Ask,
    /// The part of the page it's for (`Ask::Part`), beside which others may be changed.
    pub on: Option<OnPart>,
    pub thread: Option<String>,
    /// Who's at it, by name.
    pub agent: SharedString,
    pub began: Instant,
    /// The same, in milliseconds since the epoch.
    since: i64,
    /// The seconds since then, as they were last drawn.
    clock: u64,
    /// It asks something, in its thread.
    pub needs: bool,
    /// Its thread waits: for the plan's limit to reset, or for the connection.
    pub paused: Option<Waits>,
    /// The ideas so far, and the takes that are on the board: each one's id.
    pub ideas: [Option<Idea>; TAKES],
    pub here: [Option<String>; TAKES],
    /// The number its takes have in common.
    pub set: u32,
    /// Something of it is on the board.
    came: bool,
    /// Its takes are all drawn, and it's looking at their pictures.
    pub looking: bool,
    /// The real thing that Trek is looking at for it, before its agent begins (`real`).
    pub seeing: Option<SharedString>,
    /// It's to be drawn though what's there already wasn't seen.
    pub unseen: bool,
    /// What the person attached, until it's sent.
    pub with: Vec<PathBuf>,
    /// It goes on in the thread it was begun in.
    from: Option<From>,
    /// It's asked for again from the start, over what came of it before.
    again: bool,
    /// What it made couldn't be kept, and why.
    lost: Option<Why>,
    _task: Task<()>,
}

/// What a paused thread goes on after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Waits {
    Connection,
    Limit,
}

/// Where a request that wasn't done is gone on with.
#[derive(Clone)]
struct From {
    thread: String,
    folder: PathBuf,
    /// What it's told, or that it's at it already.
    told: Option<String>,
    /// What the person said now, of that.
    words: String,
    /// The page of its own, by number, that's another on the board by now.
    now: Option<usize>,
}

impl Job {
    /// Whether all that was asked for is there. `later`: the pages its agent left for another
    /// time. Several of one thing wait for a yes to the first.
    fn left(&self, later: Vec<String>) -> Result<(), Why> {
        if !matches!(self.ask, Ask::New { .. }) {
            return Ok(());
        }
        let listed = self.ideas.iter().zip(&self.here);
        let to_come = listed.filter(|(_, here)| here.is_none());
        let to_come: Vec<String> = (to_come.filter_map(|(i, _)| Some(i.as_ref()?.name.clone())))
            .chain(later)
            .collect();
        let mut all = self.ideas.iter().zip(&self.here);
        let waits = all.any(|(i, h)| i.is_some() && h.is_none());
        // One that's missing after the yes is asked for by itself, as what was left out is.
        let fault = match waits && self.here.iter().flatten().count() == 1 {
            true => Fault::First,
            false => Fault::More,
        };
        match to_come.is_empty() {
            true => Ok(()),
            false => Err(Why::said(fault, to_come.join(", "))),
        }
    }

    pub fn came(&self) -> bool {
        self.came
    }

    /// How long it took, if it was done in one go.
    pub fn took(&self) -> Option<u32> {
        let once = self.from.is_none();
        once.then(|| self.began.elapsed().as_secs() as u32)
    }
}

/// Why a request wasn't done, when nothing else was the matter.
pub(super) fn closed() -> Said {
    said!("designs-why-closed")
}

/// What a page file came to: the frame's new files under `id`.
pub(super) struct Came {
    pub id: String,
    pub size: (f32, f32),
    faults: Option<Faults>,
}

enum Turn {
    Runs,
    Over,
    /// Why nothing more comes of it.
    Ended(Why),
}

/// A page's picture is laid out in a window as tall as this: a phone's as a phone.
pub(super) fn tall(w: f32) -> f32 {
    if w <= 500. { 844. } else { live::TALL }
}

/// A page that was pictured, kept on the board in `board` under a new id.
pub(super) async fn keep(
    files: Files,
    width: f32,
    pixels: image::RgbaImage,
    board: PathBuf,
    cx: &AsyncApp,
) -> Result<Came, Said> {
    let kept = cx.background_spawn(async move {
        let ready = bring::page_ready(None, width, pixels)?;
        bring::keep_page(&board, &files, &ready)?;
        anyhow::Ok((ready.frame.id, (ready.frame.w, ready.frame.h)))
    });
    let (id, size) = kept.await.map_err(|e| said_by(&e))?;
    Ok(Came {
        id,
        size,
        faults: None,
    })
}

/// The page `files` are, pictured and measured, and kept on the board in `board` under a new id.
async fn take_in(
    files: Files,
    width: f32,
    board: PathBuf,
    workspace: &Entity<Workspace>,
    cx: &AsyncApp,
) -> Result<Came, Said> {
    let files = Rc::new(files);
    let window = live::window(workspace, cx)?;
    let asks = Asks {
        faults: true,
        ..Asks::default()
    };
    let still = live::still(files.clone(), (width, tall(width)), asks, window, cx).await?;
    let came = keep(Files::clone(&files), width, still.pixels, board, cx).await?;
    Ok(Came {
        faults: still.faults,
        ..came
    })
}

/// When `file` was last written to, if it's a file there.
fn written(file: &Path) -> Option<SystemTime> {
    let there = std::fs::symlink_metadata(file).ok()?;
    there.is_file().then(|| there.modified().ok()).flatten()
}

impl DesignsView {
    pub(super) fn job_on(&self, frame: &str) -> Option<&Job> {
        self.jobs.iter().find(|j| j.frame == frame)
    }

    /// Who's at the page `frame` as a whole, and not at a part of it.
    pub(super) fn job_on_page(&self, frame: &str) -> Option<&Job> {
        (self.jobs.iter()).find(|j| j.frame == frame && j.on.is_none())
    }

    pub(super) fn job(&mut self, id: &str) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// Whether the agent that would be asked can be: not signed out, say. Says so if not.
    pub(super) fn agent_ready(&mut self, cx: &mut Context<Self>) -> bool {
        let ws = self.workspace.read(cx);
        let agent = ws.prefs_in(&Scope::Design).agent;
        let unready = ws.unready_agents().into_iter().find(|a| a.0 == agent);
        let Some((_, name, why)) = unready else {
            return true;
        };
        use crate::workspace::Unready;
        let to_do = match why {
            Unready::SignedOut => t!("designs-agent-sign-in"),
            Unready::NotRunning => t!("designs-agent-start"),
            Unready::NotInstalled => t!("designs-agent-pick"),
        };
        self.tell(format!("{} {to_do}", why.says(&name)), cx);
        self.pick_model(cx);
        false
    }

    /// I: a copy beside the picked page, which an agent makes better.
    pub(super) fn improve(&mut self, cx: &mut Context<Self>) {
        if !self.agent_ready(cx) {
            return;
        }
        let Some(from) = self.page_at(cx) else { return };
        // Of a picture there's nothing to copy but what it shows: a page is drawn from that.
        let ask = match from.page {
            true => Ask::Improve,
            false => Ask::Redraw {
                words: String::new(),
            },
        };
        self.beside(from, ask, vec![], cx);
    }

    /// A copy of the frame `from`, beside it, for what's asked: that stays as it is.
    fn beside(&mut self, from: Frame, ask: Ask, with: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        let mut copy = from.clone();
        copy.id = uuid::Uuid::now_v7().simple().to_string();
        copy.name = t!("designs-improved", screen = &from.name);
        copy.added = chrono::Utc::now().timestamp_millis();
        (copy.takes, copy.kept, copy.fresh) = (vec![], None, false);
        // What comes of it is a drawing: the real one is the one it's a copy of.
        copy.redrawn = true;
        let id = copy.id.clone();
        let copied = cx.background_spawn({
            let (dir, from, to) = (dir.clone(), from.id.clone(), id.clone());
            async move { designs::copy_files(&dir, &from, &to) }
        });
        cx.spawn(async move |this, cx| {
            let copied = copied.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(why) = copied {
                    return this.tell(t!("designs-copy-failed", why = why.to_string()), cx);
                }
                if this.kept.as_ref().is_none_or(|k| k.dir != dir) {
                    return;
                }
                this.step(None);
                if let Some(kept) = &mut this.kept {
                    kept.board.put_beside(&from.id, copy);
                }
                this.leave_open(cx);
                this.pick(id.clone(), false, cx);
                this.read_pictures(cx);
                this.save(cx);
                this.follow(cx);
                this.begin(id, ask, None, with, cx);
            });
        })
        .detach();
    }

    /// T: the takes there are to look at, or five to be made.
    pub(super) fn takes(&mut self, cx: &mut Context<Self>) {
        if self.at().is_some_and(|f| !f.takes.is_empty()) {
            return self.look(cx);
        }
        self.five(cx);
    }

    /// Five takes of the picked page, unlike the ones it has.
    pub fn five(&mut self, cx: &mut Context<Self>) {
        if !self.agent_ready(cx) {
            return;
        }
        let at = match &self.choosing {
            Some(c) => (self.kept.as_ref()).and_then(|k| k.board.frame(&c.frame).cloned()),
            None => self.page_at(cx),
        };
        let Some(at) = at else { return };
        let shown = (at.takes.iter())
            .filter(|t| !t.idea.is_empty())
            .map(|t| Idea {
                name: t.name.clone(),
                idea: t.idea.clone(),
            })
            .collect();
        self.begin(at.id, Ask::Takes { shown }, None, vec![], cx);
    }

    /// A page that isn't there yet, or a few, as `words` say: its place is there at once.
    pub(super) fn design(
        &mut self,
        words: String,
        with: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) -> bool {
        if words.trim().is_empty() || self.kept.is_none() {
            return false;
        }
        self.leave_takes(cx);
        self.leave_open(cx);
        self.step(None);
        let id = format!("waits-{}", uuid::Uuid::now_v7().simple());
        let size = (1440., tall(1440.));
        let mut frame = Frame::new(id.clone(), &unnamed().shown(), designs::Kind::Web, size);
        frame.added = chrono::Utc::now().timestamp_millis();
        let first = self.frames().is_empty();
        if let Some(kept) = &mut self.kept {
            (frame.x, frame.y) = kept.board.place(None, size);
            kept.board.frames.push(frame);
            let name = work::board_name(&words);
            if first && is_called(&kept.board.name, &super::first::unnamed()) && !name.is_empty() {
                kept.board.name = name;
            }
        }
        self.pick(id.clone(), false, cx);
        self.save(cx);
        match first {
            true => self.to_selection(cx),
            false => self.follow(cx),
        }
        let style = self.style.learned.is_some();
        self.begin(id, Ask::New { words, style }, None, with, cx);
        true
    }

    /// The agent has said which pages it will make: the place that's kept has the first one's name
    /// and size from now on, and says what it will be.
    fn new_listed(&mut self, id: &str, widths: &[f32; TAKES], cx: &mut Context<Self>) {
        let Some(job) = self.job(id) else { return };
        let listed = job.ideas.iter().zip(widths).zip(&job.here);
        let mut to_come = listed.filter(|(_, here)| here.is_none());
        let Some((page, width)) = to_come.find_map(|((i, w), _)| Some((i.clone()?, *w))) else {
            return;
        };
        if !is_waiting(&job.frame) {
            return;
        }
        let first = !job.came;
        let (dir, frame) = (job.board.clone(), job.frame.clone());
        let (size, kind) = ((width, tall(width)), designs::Kind::of_width(width));
        let resized = self.frame(&frame).is_some_and(|f| (f.w, f.h) != size);
        self.on_board(&dir, id, cx, |b| {
            if let Some(f) = b.frames.iter_mut().find(|f| f.id == frame) {
                (f.name, f.kind) = (page.name.clone(), kind.clone());
                (f.w, f.h) = size;
            }
        });
        if first {
            self.note_named(&dir, id, &page.name);
        }
        self.note_plan(&dir, id, &page.idea);
        if resized && self.at().is_some_and(|f| f.id == frame) {
            self.to_selection(cx);
        }
        cx.notify();
    }

    /// The nth new page of the job `id` is there, or there again: in the place that's kept, if one
    /// is, or beside the one before.
    fn new_came(&mut self, id: &str, n: usize, came: &Came, cx: &mut Context<Self>) {
        let Some(job) = self.job(id) else { return };
        let first = job.here.iter().all(Option::is_none);
        let place = is_waiting(&job.frame) && job.here[n].is_none();
        let was = (job.here[n].clone()).or(place.then(|| job.frame.clone()));
        // Those it goes beside, the nearest last: one of them may be put away by now.
        let after = job.here[n..].iter().rev().chain(&job.here[..n]).flatten();
        let mut after: Vec<String> = after.cloned().collect();
        after.insert(0, job.frame.clone());
        let name = (job.ideas[n].as_ref()).map_or_else(|| t!("designs-a-page"), |i| i.name.clone());
        let named = name.clone();
        let names = place || job.again;
        let words = match &job.ask {
            Ask::New { words, .. } => words.clone(),
            _ => return,
        };
        let drawn = designs::Drawn { by: id.into(), n };
        job.here[n] = Some(came.id.clone());
        job.came = true;
        if was.as_ref() == Some(&job.frame) {
            job.frame = came.id.clone();
        }
        let dir = job.board.clone();
        let seen = was.is_some() && self.picked.last() == was.as_ref();
        let kind = designs::Kind::of_width(came.size.0);
        let (to, size, of) = (came.id.clone(), came.size, was.clone());
        self.on_board(&dir, id, cx, |b| {
            if let Some(was) = &of {
                if b.turn(was, &to, size)
                    && let Some(f) = b.frames.iter_mut().find(|f| f.id == to)
                    && names
                {
                    // Ready until it's gone on from or opened, also when it's being looked at.
                    (f.name, f.kind, f.fresh) = (name.clone(), kind.clone(), true);
                    f.drawn = Some(drawn.clone());
                    if place {
                        f.asked.push(Asked {
                            part: None,
                            words: words.clone(),
                        });
                    }
                }
                return;
            }
            let mut f = Frame::new(to.clone(), &name, kind.clone(), size);
            (f.page, f.fresh) = (true, true);
            f.drawn = Some(drawn.clone());
            f.added = chrono::Utc::now().timestamp_millis();
            f.asked.push(Asked {
                part: None,
                words: words.clone(),
            });
            b.put_after(&after, f);
        });
        if let Some(was) = &was {
            self.renamed(was, &came.id);
            self.chat_renamed(&dir, was, &came.id);
        }
        if first {
            self.note_named(&dir, id, &named);
        }
        self.note_here(id);
        self.came(&dir, cx);
        if first && seen && self.kept.as_ref().is_some_and(|k| k.dir == dir) {
            self.follow(cx);
        }
    }

    /// What Trek's end left on the board that's opened: the place of a page that never came, and
    /// a copy that nothing was made of.
    pub(super) fn clear_unmade(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = &self.kept else { return };
        let at_work = |id: &str| self.jobs.iter().any(|j| j.frame == id);
        let copies = self.chat.cut_off(designs::chat::What::Improve);
        let picture = |id: &str| std::fs::read(designs::base(&kept.dir, id)).ok();
        let same = |f: &Frame| {
            let is = picture(&f.id);
            let mut others = kept.board.frames.iter().filter(|o| o.id != f.id);
            is.is_some() && others.any(|o| picture(&o.id) == is)
        };
        let gone: Vec<String> = (kept.board.frames.iter())
            .filter(|f| !at_work(&f.id) && self.chat.left_on(&f.id).is_none())
            .filter(|f| is_waiting(&f.id) || (copies.contains(&f.id) && same(f)))
            .map(|f| f.id.clone())
            .collect();
        if let Some(kept) = self.kept.as_mut().filter(|_| !gone.is_empty()) {
            kept.board.frames.retain(|f| !gone.contains(&f.id));
            self.picked.retain(|id| !gone.contains(id));
            if self.picked.is_empty() {
                self.pick_first(cx);
            }
            self.save(cx);
        }
    }

    /// The picked page, or the picked take of one, as `words` say it should be.
    pub(super) fn change(
        &mut self,
        words: String,
        with: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(at) = self.page_at(cx) else {
            return false;
        };
        if !at.page {
            // A version stays where it is among the others, as one that's changed does.
            match self.choosing.is_none() {
                true => self.beside(at, Ask::Redraw { words }, with, cx),
                false => self.begin(at.id, Ask::Redraw { words }, None, with, cx),
            }
            return true;
        }
        self.begin(at.id, Ask::Change(words), None, with, cx);
        true
    }

    /// The picked frame, when nobody is at it. Says why not otherwise.
    fn page_at(&mut self, cx: &mut Context<Self>) -> Option<Frame> {
        let at = self.at().cloned()?;
        if self.job_on(&at.id).is_none() {
            return Some(at);
        }
        self.tell(t!("designs-worked-on", screen = &at.name), cx);
        None
    }

    pub(super) fn begin(
        &mut self,
        frame: String,
        ask: Ask,
        on: Option<OnPart>,
        with: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        // One at a page, but for its parts: each may have one.
        let taken = |j: &Job| j.frame == frame && (on.is_none() || j.on.is_none());
        if self.jobs.iter().any(taken) {
            return;
        }
        let id = uuid::Uuid::now_v7().simple().to_string();
        self.begin_as(id, frame, ask, (on, with), None, cx);
    }

    /// Begin the request `id`: a new one, or what's `left` of one, with the thread it goes on in
    /// if it can.
    fn begin_as(
        &mut self,
        id: String,
        frame: String,
        ask: Ask,
        (on, with): (Option<OnPart>, Vec<PathBuf>),
        left: Option<(Left, Option<From>)>,
        cx: &mut Context<Self>,
    ) {
        let Some(board) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        let version = self.frame(&frame).is_none();
        if matches!(ask, Ask::Change(_)) || (version && matches!(ask, Ask::Redraw { .. })) {
            // A step from the moment it's asked for: undone, the page is as it was.
            self.step(Some(asked(&id)));
        }
        let name = self.frame_name(&frame);
        let task = cx.spawn({
            let id = id.clone();
            async move |this, cx| {
                let ended = drive(&this, &id, cx).await;
                let _ = this.update(cx, |this, cx| this.ended(&id, ended, cx));
            }
        });
        self.say(format!("{}.", ask.title(&name).shown()), cx);
        let last = (self.kept.as_ref()).map_or(0, |k| k.board.newest(&frame));
        let before = left.is_some();
        let unseen = left.as_ref().is_some_and(|(left, _)| left.unseen);
        let (set, here, came, from) = match left {
            Some((left, from)) => (left.set, left.here, left.came, from),
            None => (last + 1, Default::default(), false, None),
        };
        let job = Job {
            id,
            board,
            frame,
            ask,
            on,
            thread: None,
            agent: SharedString::default(),
            began: Instant::now(),
            since: chrono::Utc::now().timestamp_millis(),
            clock: 0,
            needs: false,
            paused: None,
            ideas: Default::default(),
            here,
            set,
            came,
            looking: false,
            seeing: None,
            unseen,
            with,
            again: before && from.is_none(),
            from,
            lost: None,
            _task: task,
        };
        match before {
            true => self.note_again(&job),
            false => self.note_asked(&job, &name, cx),
        }
        self.jobs.push(job);
        self.tell_works(cx);
        // New ones have their places among the takes at once.
        self.lay_takes(cx);
        self.changed(cx);
    }

    /// What isn't done on the frame `id`, when nobody is at it.
    pub(super) fn left_on(&self, id: &str) -> Option<(&Note, &Left)> {
        let (note, left) = self.chat.left_on(id)?;
        (!self.jobs.iter().any(|j| j.id == note.id)).then_some((note, left))
    }

    /// The thread a request that isn't done can go on in: one whose agent had begun on it, and is
    /// still the one that would be asked.
    pub(super) fn goes_on_in(
        &self,
        note: &Note,
        left: &Left,
        cx: &App,
    ) -> Option<(String, PathBuf)> {
        self.workspace.read(cx).board_goes_on(note, left)
    }

    /// Return on a frame whose request isn't done, or more `words` about it: its agent goes on
    /// where it was, or it's asked for again from the start.
    pub(super) fn again(&mut self, more: Option<(String, Vec<PathBuf>)>, cx: &mut Context<Self>) {
        let Some(at) = self.at().map(|f| f.id.clone()) else {
            return;
        };
        let Some((note, left)) = self.left_on(&at) else {
            return;
        };
        let (note, mut left) = (note.clone(), left.clone());
        if self.job_on_page(&at).is_some() || !self.agent_ready(cx) {
            return;
        }
        let from = self.goes_on_in(&note, &left, cx);
        let fault = left.wrong.as_ref().map(|w| w.fault);
        let first = fault == Some(Fault::First);
        // Whoever drew it can't go on, and what's said is of the page that's there: it's changed by
        // somebody else, and the others still wait for a yes.
        if first
            && from.is_none()
            && let Some((words, files)) = more
        {
            self.change(words, files, cx);
            return;
        }
        if fault == Some(Fault::More) || (first && from.is_none()) {
            return self.the_rest(&note, &left, more, cx);
        }
        // The first page may have been changed since, or a version of it kept.
        let stands = |id: &Option<String>| id.as_ref().is_some_and(|id| note.frames.contains(id));
        let known = left.here.iter().flatten().any(|id| *id == at);
        let now = (left.here.iter().position(stands)).filter(|_| first && !known);
        if let Some(n) = now {
            left.here[n] = Some(at.clone());
        }
        // What was the matter with what it made is news to it.
        let go_on = match &left.wrong {
            _ if first => work::THE_REST.to_string(),
            Some(Why {
                fault: Fault::Unshown,
                said,
            }) => work::go_on_unshown(said),
            _ => work::GO_ON.to_string(),
        };
        let mut told = String::new();
        let mut with = vec![];
        if let Some((words, files)) = more {
            // Told that nothing is there, they say where it is.
            if let (Ask::New { words: was, .. }, Some(wrong)) = (&mut left.ask, &left.wrong)
                && matches!(wrong.fault, Fault::NotSeen | Fault::Behind)
            {
                let at = wrong.said.lines().next().unwrap_or_default();
                *was = trek_core::designs::seek::instead(was, at, &words);
            }
            left.ask.more(&words);
            left.with.extend(files.iter().cloned());
            (told, with) = (words, files);
        }
        let from = from.map(|(thread, folder)| From {
            thread,
            folder,
            told: Some(match told.is_empty() {
                true => go_on,
                false if first => work::of_the_first(&told),
                false => format!("{go_on}\n\n{told}"),
            }),
            words: told,
            now,
        });
        if from.is_none() {
            with = left.with.iter().filter(|f| f.is_file()).cloned().collect();
        }
        let on = OnPart::from_kept(left.on.clone());
        self.begin_as(
            note.id,
            at,
            left.ask.clone(),
            (on, with),
            Some((left, from)),
            cx,
        );
    }

    /// The pages that are left of a request are asked for by themselves, as those that are here
    /// say how they look: more than one request makes, or whoever drew the first can't go on.
    fn the_rest(
        &mut self,
        note: &Note,
        left: &Left,
        more: Option<(String, Vec<PathBuf>)>,
        cx: &mut Context<Self>,
    ) {
        let (Ask::New { words, .. }, Some(wrong)) = (&left.ask, &left.wrong) else {
            return;
        };
        let mut asks = work::left_out(&wrong.said, words);
        let mut with: Vec<PathBuf> = left.with.iter().filter(|f| f.is_file()).cloned().collect();
        if let Some((words, files)) = more {
            asks = format!("{asks}\n\n{words}");
            with.extend(files);
        }
        if let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) {
            self.note_let_go(&dir, &note.id);
        }
        // What was drawn without having been seen stays so.
        if self.design(asks, with, cx)
            && left.unseen
            && let Some(job) = self.jobs.last_mut()
        {
            job.unseen = true;
            let (dir, id) = (job.board.clone(), job.id.clone());
            self.note_unseen(&dir, &id);
        }
    }

    /// It's drawn though what's there already couldn't be seen: the person says so.
    pub(super) fn unseen(&mut self, cx: &mut Context<Self>) {
        let note = (self.at()).and_then(|f| Some(self.left_on(&f.id)?.0.id.clone()));
        let dir = self.kept.as_ref().map(|k| k.dir.clone());
        if let (Some(id), Some(dir)) = (note, dir) {
            self.note_unseen(&dir, &id);
            self.again(None, cx);
        }
    }

    /// The request `id` was cut off by Trek's end. Whether it goes on without being asked to: its
    /// thread is at it, waits for the plan's limit, or is one that's resumed by itself.
    pub(super) fn goes_on_by_itself(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let note = self.chat.notes.iter().find(|n| n.id == id).cloned();
        let Some((note, left)) = note.and_then(|n| Some((n.clone(), n.left?))) else {
            return false;
        };
        let there = |f: &&String| {
            self.kept
                .as_ref()
                .is_some_and(|k| k.board.frame(f).is_some())
        };
        let Some(frame) = note.frames.iter().rev().find(there).cloned() else {
            return false;
        };
        // It goes on whatever it had done, and whoever would be asked now: the board follows it.
        let runs = note.worker.clone().filter(|thread| {
            let paused =
                (self.workspace.read(cx).thread(thread)).is_some_and(|t| t.paused.is_some());
            paused || self.goes_on(thread, cx) || self.made_meanwhile(thread, &left, cx)
        });
        let (thread, folder, runs) = match runs {
            // A part is put into the page as that is now, so what this one would make is no use:
            // it's asked for again.
            Some(thread) if !left.on.is_empty() => {
                (self.workspace).update(cx, |ws, cx| ws.interrupt(&thread, cx));
                return false;
            }
            Some(thread) => {
                let ws = self.workspace.read(cx);
                let folder = ws.thread(&thread).and_then(|t| t.cwd.clone());
                let Some(folder) = folder.filter(|f| f.is_dir()) else {
                    return false;
                };
                (thread, folder, true)
            }
            None => {
                let Some((thread, folder)) = self.goes_on_in(&note, &left, cx) else {
                    return false;
                };
                let ws = self.workspace.read(cx);
                let resumes = ws.settings.general.resume_interrupted
                    && (ws.interrupted_offer(&thread))
                        .is_some_and(|o| o.open() && o.turn.may_auto_resume());
                if !resumes {
                    return false;
                }
                (thread, folder, false)
            }
        };
        let from = From {
            thread,
            folder,
            told: (!runs).then(|| work::GO_ON.to_string()),
            words: String::new(),
            now: None,
        };
        let ask = left.ask.clone();
        self.begin_as(
            note.id,
            frame,
            ask,
            (None, vec![]),
            Some((left, Some(from))),
            cx,
        );
        true
    }

    /// Whether the thread of a request came to its end with nobody there to take in what it made: the
    /// window with the board was closed as it was drawn, and Trek went on.
    fn made_meanwhile(&self, thread: &str, left: &Left, cx: &App) -> bool {
        let ws = self.workspace.read(cx);
        let Some(folder) = ws.thread(thread).and_then(|t| t.cwd.clone()) else {
            return false;
        };
        let made = |file: String| written(&folder.join(file)).is_some();
        let any = match &left.ask {
            // It's put into the page as that is now.
            Ask::Part { .. } => false,
            Ask::New { .. } => (0..TAKES).map(work::page_file).any(made),
            Ask::Takes { .. } => (0..TAKES).map(work::take_file).any(made),
            Ask::Improve | Ask::Change(_) | Ask::Redraw { .. } => made(work::OUT.into()),
        };
        any && ws.ended_well(thread)
    }

    /// X on a frame whose request isn't done: it's let go, and with it a place that nothing came
    /// to.
    pub(super) fn let_left_go(&mut self, cx: &mut Context<Self>) {
        let at = self.at().map(|f| f.id.clone());
        let Some((note, left)) = at.as_ref().and_then(|id| self.left_on(id)) else {
            return;
        };
        let place = at.as_ref().is_some_and(|id| is_waiting(id));
        let (id, ask, came) = (note.id.clone(), left.ask.clone(), left.came && !place);
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        self.note_let_go(&dir, &id);
        if let Some(frame) = at.filter(|_| !came) {
            self.take_back(&dir, &id, &frame, &ask, cx);
        }
        self.say(t!("designs-let-go-said"), cx);
        self.greets |= self.is_blank();
        self.changed(cx);
    }

    pub(super) fn frame_name(&self, id: &str) -> String {
        (self.kept.as_ref().and_then(|k| k.board.shown(id))).map_or(String::new(), |f| f.name)
    }

    /// What the job's frame is called, on whichever board that is. Of several pages it's one that
    /// came, though a place is kept for another.
    fn name_for(&self, job: &Job) -> String {
        let of = |board: &Board| {
            let came = job.here.iter().flatten().rev();
            let came = came.filter(|_| is_waiting(&job.frame));
            let ids = came.chain(std::iter::once(&job.frame));
            ids.filter_map(|id| board.shown(id)).map(|f| f.name).next()
        };
        let name = match self.kept.as_ref().filter(|k| k.dir == job.board) {
            Some(kept) => of(&kept.board),
            None => designs::open(&job.board).ok().and_then(|k| of(&k.board)),
        };
        name.unwrap_or_else(|| unnamed().shown().into_owned())
    }

    /// A job is over: by itself, or with why nothing more comes of it.
    fn ended(&mut self, id: &str, how: Result<(), Why>, cx: &mut Context<Self>) {
        let Some(n) = self.jobs.iter().position(|j| j.id == id) else {
            return;
        };
        let mut job = self.jobs.remove(n);
        self.tell_works(cx);
        // The last thing it made may be what couldn't be kept.
        let how = job.lost.take().map_or(how, Err);
        let name = self.name_for(&job);
        // The first of several pages, or all that one request makes, is what was wanted so far.
        let rest = how.as_ref().err().filter(|w| w.fault.waits()).cloned();
        let went = match how.is_ok() || rest.is_some() {
            true => How::Made,
            false => How::Failed,
        };
        if let Some(thread) = &job.thread {
            let open = self.kept.as_ref().is_some_and(|k| k.dir == job.board);
            let failed = went == How::Failed;
            (self.workspace).update(cx, |ws, cx| ws.board_done(thread, failed, open, cx));
        }
        self.note_ended(&job, went, how.as_ref().err(), cx);
        match how {
            Err(why) if rest.is_none() => {
                if matches!(why.fault, Fault::DiskFull | Fault::Unsaved) {
                    self.unsaid = None;
                }
                self.asks_which =
                    why.fault == Fault::WhichOne && self.one().is_some_and(|f| f.id == job.frame);
                // It stays where it was asked for, to be gone on with or asked again.
                let why = why::what(Some(&why), &job.agent);
                let words = t!(
                    "designs-job-failed",
                    job = job.ask.title(&name).shown(),
                    why = why.shown()
                );
                match self.one().is_some_and(|f| f.id == job.frame) {
                    true => self.say(words, cx),
                    false => self.tell(words, cx),
                }
            }
            _ => {
                // It made fewer than it had said.
                if is_waiting(&job.frame) {
                    self.take_back(&job.board, &job.id, &job.frame, &job.ask, cx);
                }
                // The first page on a board says how those after it should look.
                if matches!(job.ask, Ask::New { .. })
                    && self.kept.as_ref().is_some_and(|k| k.dir == job.board)
                {
                    self.learn_from(&job.frame, cx);
                }
                let words = match &job.ask {
                    _ if rest.is_some() => {
                        let what = why::what(rest.as_ref(), &job.agent);
                        what.shown().into_owned()
                    }
                    Ask::Takes { .. } => {
                        self.did.insert(job.frame.clone(), job.agent.clone());
                        t!("designs-versions-ready", screen = &name)
                    }
                    Ask::Part { name, .. } => t!(
                        "designs-part-changed",
                        part = trek_core::designs::part::said(name).shown()
                    ),
                    Ask::New { .. } if job.here.iter().flatten().count() > 1 => {
                        t!("designs-pages-ready", screen = &name)
                    }
                    _ => t!("designs-screen-ready", screen = &name),
                };
                self.say(words, cx);
            }
        }
        // No place is kept any more for one that didn't come.
        self.lay_takes(cx);
        self.tidy(cx);
        self.changed(cx);
    }

    /// X, or its frame went: nothing more comes of it, nor of what's changed on its parts.
    pub(super) fn stop(&mut self, frame: &str, cx: &mut Context<Self>) {
        while let Some(id) = self.job_on(frame).map(|j| j.id.clone()) {
            self.stop_job(&id, cx);
        }
    }

    pub(super) fn stop_job(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(n) = self.jobs.iter().position(|j| j.id == id) else {
            return;
        };
        let job = self.jobs.remove(n);
        self.tell_works(cx);
        if let Some(thread) = &job.thread {
            (self.workspace).update(cx, |ws, cx| ws.interrupt(thread, cx));
        }
        self.note_ended(&job, How::Stopped, None, cx);
        if !job.came || is_waiting(&job.frame) {
            self.take_back(&job.board, &job.id, &job.frame, &job.ask, cx);
        }
        self.lay_takes(cx);
        self.say(t!("designs-stopped"), cx);
        self.changed(cx);
    }

    /// What's being done here, for whoever isn't looking; its ends are told of here, once what was
    /// made is looked at.
    pub(super) fn tell_works(&self, cx: &mut Context<Self>) {
        let work = |j: &Job| BoardWork {
            job: j.id.clone(),
            thread: j.thread.clone(),
            agent: j.agent.to_string(),
            since: j.since,
        };
        let works = self.jobs.iter().map(work).collect();
        (self.workspace).update(cx, |ws, _| ws.board_works(works));
    }

    /// A copy nothing was made of is only the same page twice: off the board again.
    fn take_back(
        &mut self,
        board: &Path,
        job: &str,
        frame: &str,
        ask: &Ask,
        cx: &mut Context<Self>,
    ) {
        if !matches!(ask, Ask::Improve | Ask::Redraw { .. } | Ask::New { .. }) {
            return;
        }
        let id = frame.to_string();
        let at = self.picked.last() == Some(&id);
        self.on_board(board, job, cx, move |b| {
            b.frames.retain(|f| f.id != id);
            b.archived.retain(|f| f.id != id);
        });
        if at {
            self.pick_first(cx);
        }
    }

    /// Work whose frame was undone or archived isn't wanted any more.
    pub(super) fn drop_jobs(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = &self.kept else { return };
        let there = |id: &str| kept.board.shown(id).is_some();
        for job in self.jobs.iter_mut().filter(|j| j.board == kept.dir) {
            // Another part's change was undone, or done again: it's on the page from before.
            if !there(&job.frame)
                && let Some(id) = job.on.as_ref().and_then(|on| on.there(there))
            {
                job.frame = id.to_string();
            }
        }
        self.go_on_without(cx);
        let Some(kept) = &self.kept else { return };
        let there = |id: &str| kept.board.shown(id).is_some();
        let gone: Vec<String> = (self.jobs.iter())
            .filter(|j| j.board == kept.dir && !there(&j.frame))
            .map(|j| j.frame.clone())
            .collect();
        for frame in gone {
            self.stop(&frame, cx);
        }
    }

    /// Of several new pages the one that stands for the request was put away: another does now, or
    /// the place of the next one, for as long as there's one to come.
    fn go_on_without(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = &mut self.kept else { return };
        let mut moved = vec![];
        let mut placed = false;
        let taken: Vec<String> = self.jobs.iter().map(|j| j.frame.clone()).collect();
        for job in self.jobs.iter_mut().filter(|j| j.board == kept.dir) {
            let new = matches!(job.ask, Ask::New { .. });
            if !new || kept.board.shown(&job.frame).is_some() {
                continue;
            }
            let here = |id: &&String| kept.board.frame(id).is_some() && !taken.contains(id);
            let away = |id: &String| kept.board.archived.iter().any(|f| f.id == *id);
            if let Some(id) = job.here.iter().flatten().rev().find(here) {
                job.frame = id.clone();
            } else if job.here.iter().flatten().any(away) {
                let mut listed = job.ideas.iter().zip(&job.here);
                let Some((Some(next), _)) = listed.find(|(i, h)| i.is_some() && h.is_none()) else {
                    continue;
                };
                let id = format!("waits-{}", uuid::Uuid::now_v7().simple());
                let size = (1440., tall(1440.));
                let mut frame = Frame::new(id.clone(), &next.name, designs::Kind::Web, size);
                frame.added = chrono::Utc::now().timestamp_millis();
                (frame.x, frame.y) = kept.board.place(None, size);
                kept.board.frames.push(frame);
                job.frame = id;
                placed = true;
            } else {
                continue;
            }
            moved.push((job.id.clone(), job.frame.clone()));
        }
        let dir = kept.dir.clone();
        for (id, frame) in &moved {
            self.note_stands(&dir, id, frame);
        }
        if placed {
            if self.picked.is_empty() {
                self.pick_first(cx);
            }
            self.save(cx);
        }
    }

    /// Change the board in `dir`, the open one or not, as the job `id` on it asks. That it comes
    /// now is no step of the person's: whatever they'd go back to since they asked changes too.
    pub(super) fn on_board(
        &mut self,
        dir: &Path,
        id: &str,
        cx: &mut Context<Self>,
        change: impl Fn(&mut Board),
    ) {
        if let Some(kept) = self.kept.as_mut().filter(|k| k.dir == dir) {
            change(&mut kept.board);
            let asked = |w: &super::Was| w.key.as_deref().and_then(asked_by).as_deref() == Some(id);
            let since = self.undo.iter().rposition(asked).map_or(0, |n| n + 1);
            for was in self.undo[since..].iter_mut().chain(&mut self.redo) {
                change(&mut was.board);
            }
            return self.save(cx);
        }
        let changed = designs::open(dir).and_then(|mut kept| {
            change(&mut kept.board);
            designs::save(&kept)
        });
        if let Err(why) = changed {
            self.unsaved(dir, &why);
        }
    }

    /// What came for the board in `dir` couldn't be written there. It's said on screen by the
    /// requests on it, which are over with that.
    pub(super) fn unsaved(&mut self, dir: &Path, why: &anyhow::Error) {
        tracing::warn!("the board {} couldn’t be saved: {why:#}", dir.display());
        let full = (why.downcast_ref::<std::io::Error>())
            .is_some_and(|e| e.kind() == std::io::ErrorKind::StorageFull);
        let fault = if full {
            Fault::DiskFull
        } else {
            Fault::Unsaved
        };
        let why = Why::said(fault, why::fitted(&said_by(why)));
        let mut unsaid = true;
        for job in self.jobs.iter_mut().filter(|j| j.board == dir) {
            job.lost = Some(why.clone());
            unsaid = false;
        }
        if unsaid {
            self.unsaid = Some(why::what(Some(&why), ""));
        }
    }

    /// The frame of the job `id` is the page that came, from now on: what was `asked` for is
    /// made on it.
    pub(super) fn page_came(&mut self, id: &str, came: &Came, cx: &mut Context<Self>) {
        let Some(job) = self.job(id) else { return };
        let asked = match &job.ask {
            // Its second version is the same change.
            _ if job.came => None,
            Ask::Change(words) => Some((None, words)),
            Ask::Redraw { words } if !words.trim().is_empty() => Some((None, words)),
            Ask::Part { name, words, .. } => Some((Some(name.clone()), words)),
            _ => None,
        };
        let asked = asked.map(|(part, words)| Asked {
            part,
            words: words.clone(),
        });
        let was = std::mem::replace(&mut job.frame, came.id.clone());
        job.came = true;
        let dir = job.board.clone();
        let (to, size) = (came.id.clone(), came.size);
        let seen = self.picked.last() == Some(&was);
        self.note_here(id);
        self.on_board(&dir, id, cx, |b| {
            if b.turn(&was, &to, size) {
                let all = b.frames.iter_mut().chain(&mut b.archived);
                if let Some(f) = all.into_iter().find(|f| f.id == to) {
                    f.fresh = !seen;
                    f.asked.extend(asked.clone());
                } else if !seen {
                    // A take, whose page is what shows that something's new.
                    let of = |f: &&mut Frame| f.takes.iter().any(|t| t.id == to);
                    let all = b.frames.iter_mut().chain(&mut b.archived);
                    if let Some(f) = all.into_iter().find(of) {
                        f.fresh = true;
                        for t in f.takes.iter_mut().filter(|t| t.id == to) {
                            t.fresh = true;
                        }
                    }
                }
            }
        });
        self.renamed(&was, &to);
        self.chat_renamed(&dir, &was, &to);
        self.came(&dir, cx);
    }

    /// A frame has another id: whatever was picked under the old one is under this.
    pub(super) fn renamed(&mut self, was: &str, to: &str) {
        let steps = self.undo.iter_mut().chain(&mut self.redo);
        for id in (self.picked.iter_mut()).chain(steps.flat_map(|w| &mut w.picked)) {
            if id == was {
                *id = to.to_string();
            }
        }
        let named = (self.naming.iter_mut())
            .chain(self.choosing.iter_mut().map(|c| &mut c.frame))
            .chain(self.pointing.iter_mut().map(|p| &mut p.frame))
            .chain((self.jobs.iter_mut()).flat_map(|j| {
                // One of several new pages may be changed while the next is drawn.
                std::iter::once(&mut j.frame).chain(j.here.iter_mut().flatten())
            }));
        for id in named.filter(|id| *id == was) {
            *id = to.to_string();
        }
        if let Some(did) = self.did.remove(was) {
            self.did.insert(to.to_string(), did);
        }
        self.walk = None;
    }

    /// The nth take of the job `id` came: beside the others, or in place of its first version.
    fn take_came(&mut self, id: &str, n: usize, came: &Came, cx: &mut Context<Self>) {
        let choosing = self.choosing.as_ref().map(|c| c.frame.clone());
        let Some(job) = self.job(id) else { return };
        let was = job.here[n].replace(came.id.clone());
        job.came = true;
        let idea = job.ideas[n].clone().unwrap_or_else(|| Idea {
            name: t!("designs-another-way"),
            idea: String::new(),
        });
        let (dir, frame) = (job.board.clone(), job.frame.clone());
        let seen = choosing.as_ref() == Some(&frame);
        let take = Take {
            id: came.id.clone(),
            name: idea.name,
            idea: idea.idea,
            w: came.size.0,
            h: came.size.1,
            set: job.set,
            fresh: !seen,
            picture: false,
            real: false,
        };
        self.on_board(&dir, id, cx, |b| {
            let all = b.frames.iter_mut().chain(&mut b.archived);
            let Some(f) = all.into_iter().find(|f| f.id == frame) else {
                return;
            };
            match f.takes.iter_mut().find(|t| Some(&t.id) == was.as_ref()) {
                Some(old) => *old = take.clone(),
                None => f.takes.push(take.clone()),
            }
            f.fresh = !seen;
        });
        // The place that was kept for it is it now.
        match was {
            Some(was) => self.renamed(&was, &came.id),
            None if seen => self.renamed(&waits(n), &came.id),
            None => {}
        }
        self.note_here(id);
        self.came(&dir, cx);
    }

    fn came(&mut self, dir: &Path, cx: &mut Context<Self>) {
        if self.kept.as_ref().is_some_and(|k| k.dir == dir) {
            self.lay_takes(cx);
            self.changed(cx);
            self.read_pictures(cx);
        }
        cx.notify();
    }

    // ───────────────────────────── the takes, side by side ─────────────────────────────

    /// The takes of the picked page in a row, to choose from, in place of the board.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let Some((id, name)) = self.at().map(|f| (f.id.clone(), f.name.clone())) else {
            return;
        };
        self.leave_open(cx);
        self.choosing = Some(Choosing {
            frame: id.clone(),
            name: name.clone().into(),
            takes: vec![],
            sets: vec![],
            back: self.heading(),
            holding: false,
        });
        self.seen(&id, cx);
        self.lay_takes(cx);
        // The newest are what's looked for.
        let first = self.choosing.as_ref().and_then(|c| {
            let newest = c.sets.iter().max()?;
            c.takes.get(c.sets.iter().position(|s| s == newest)?)
        });
        self.picked = first.map(|f| f.id.clone()).into_iter().collect();
        self.walk = None;
        self.changed(cx);
        self.read_pictures(cx);
        self.go(self.takes_cam(), cx);
        self.say(t!("designs-choosing", screen = &name), cx);
    }

    /// What's new on the frame `id` has been seen: also where undo goes back to.
    pub(super) fn seen(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(kept) = &mut self.kept else { return };
        if !kept.board.seen(id) {
            return;
        }
        for was in self.undo.iter_mut().chain(&mut self.redo) {
            was.board.seen(id);
        }
        self.save(cx);
    }

    /// Put the takes side by side as they are now, with a place for each that's still to come:
    /// a phone's in a row, wide pages three to a row, so five can be seen together. Five more
    /// begin a row of their own.
    fn lay_takes(&mut self, cx: &mut Context<Self>) {
        let Some(c) = &self.choosing else { return };
        let Some(of) = (self.kept.as_ref()).and_then(|k| k.board.frame(&c.frame)) else {
            self.choosing = None;
            return;
        };
        let mut row: Vec<(u32, Frame)> = (of.takes.iter())
            .map(|t| {
                let mut f = Frame::new(t.id.clone(), &t.name, of.kind.clone(), (t.w, t.h));
                f.page = !t.picture;
                (t.set, f)
            })
            .collect();
        if let Some(job) = self.job_on(&c.frame)
            && matches!(job.ask, Ask::Takes { .. })
        {
            row.extend((0..TAKES).filter(|n| job.here[*n].is_none()).map(|n| {
                let name = (job.ideas[n].as_ref())
                    .map_or_else(|| t!("designs-a-version"), |i| i.name.clone());
                let size = (of.w, of.h.min(tall(of.w)));
                let f = Frame::new(waits(n), &name, of.kind.clone(), size);
                (job.set, f)
            }));
        }
        row.sort_by_key(|(set, _)| *set);
        let across = if of.w > of.h.min(tall(of.w)) {
            3
        } else {
            TAKES
        };
        // Under each there's room for why it is so and what can be done about it, as large as
        // those are where all are seen.
        let mut gap = designs::ROW_GAP;
        for _ in 0..3 {
            let mut y = 0.;
            let together = row.chunk_by_mut(|a, b| a.0 == b.0);
            for row in together.flat_map(|set| set.chunks_mut(across)) {
                let mut x = 0.;
                for (_, f) in &mut *row {
                    (f.x, f.y) = (x, y);
                    x += f.w + work::TAKE_GAP;
                }
                y += row.iter().map(|(_, f)| f.h).fold(0., f32::max) + gap;
            }
            let all = super::Area::round(row.iter().map(|(_, f)| f));
            let z = all.map_or(1., |all| Cam::fit(all, self.room, TAKES_ROOM, 1.).z);
            gap = designs::ROW_GAP.max(UNDER / z.max(APART));
        }
        let (sets, row): (Vec<u32>, Vec<Frame>) = row.into_iter().unzip();
        // One that was waited for and isn't coming: the last that did.
        let gone = |id: &String| !row.iter().any(|f| f.id == *id);
        let lost = self.picked.iter().any(gone);
        if lost {
            self.picked = row.last().map(|f| f.id.clone()).into_iter().collect();
        }
        if let Some(c) = &mut self.choosing {
            (c.takes, c.sets) = (row, sets);
        }
        if lost {
            self.follow(cx);
        }
    }

    /// All of them, when they can be told apart so; else those that were drawn with the one that
    /// has the keyboard, or it alone.
    pub(super) fn takes_cam(&self) -> Cam {
        let Some(area) = super::Area::round(self.frames()) else {
            return self.cam;
        };
        let apart = |area| Some(Cam::fit(area, self.room, TAKES_ROOM, 1.)).filter(|c| c.z >= APART);
        let together = || {
            let c = self.choosing.as_ref()?;
            let at = c.takes.iter().position(|f| Some(f) == self.at())?;
            let with = (c.takes.iter().zip(&c.sets)).filter(|(_, s)| **s == c.sets[at]);
            super::Area::round(with.map(|(f, _)| f))
        };
        (apart(area).or_else(|| apart(together()?)))
            .or_else(|| Some(Cam::close(super::Area::of(self.at()?), self.room)))
            .unwrap_or_else(|| Cam::fit(area, self.room, TAKES_ROOM, 1.))
    }

    /// Back to the board. None of the takes is kept, and none is lost: T shows them again.
    pub(super) fn leave_takes(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.choosing.take() else {
            return;
        };
        self.picked = vec![c.frame];
        self.walk = None;
        self.changed(cx);
        self.read_pictures(cx);
        self.go(c.back, cx);
    }

    /// ↩: the take with the keyboard is the page now.
    pub(super) fn keep_take(&mut self, cx: &mut Context<Self>) {
        let here = self.at().filter(|f| !is_waiting(&f.id));
        let Some(take) = here.map(|f| f.id.clone()) else {
            return self.say(t!("designs-version-not-here"), cx);
        };
        let Some(c) = self.choosing.take() else {
            return;
        };
        // The rest of a set that's still being made aren't wanted: one was chosen.
        self.stop(&c.frame, cx);
        self.picked = vec![c.frame.clone()];
        self.step(None);
        if let Some(kept) = &mut self.kept
            && kept.board.keep_take(&c.frame, &take)
        {
            let dir = kept.dir.clone();
            self.chat_renamed(&dir, &c.frame, &take);
            self.picked = vec![take];
        }
        self.walk = None;
        self.changed(cx);
        self.read_pictures(cx);
        self.save(cx);
        self.go(c.back, cx);
        self.follow(cx);
        self.say(t!("designs-is-that-version", screen = &*c.name), cx);
    }

    /// The page the takes are of, in the place of the one with the keyboard, while O is held.
    pub(super) fn as_it_is(&self) -> Option<Frame> {
        let c = self.choosing.as_ref()?;
        let at = self.at()?;
        let of = self.kept.as_ref()?.board.frame(&c.frame)?;
        let mut f = Frame::new(
            of.id.clone(),
            &t!("designs-as-it-is"),
            of.kind.clone(),
            (of.w, of.h),
        );
        (f.x, f.y) = (at.x, at.y);
        Some(f)
    }

    /// O held: the page as it is, in the place of the take.
    pub(super) fn hold(&mut self, holding: bool, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.choosing
            && c.holding != holding
        {
            c.holding = holding;
            cx.notify();
        }
    }
}

/// Round the takes, for all of them to be seen: over the box, with what hangs under one.
const TAKES_ROOM: super::Pad = [60., 44., 168., 44.];
/// The furthest out they can be told apart. Three wide pages beside an open sidebar are at 0.24.
const APART: f32 = 0.2;
/// On screen, from a take to the row under it: why it is so in two lines, what can be done, and
/// the next one's label.
const UNDER: f32 = 124.;

/// The takes of one page, to choose from.
pub(super) struct Choosing {
    pub frame: String,
    pub name: SharedString,
    /// In rows of their own, as frames, and the set each was drawn in.
    pub takes: Vec<Frame>,
    sets: Vec<u32>,
    /// Where the board was looked at from.
    back: Cam,
    pub holding: bool,
}

/// The key of the step that asked for a change: this, and the job's id.
const ASKED: &str = "asked ";

/// That key.
pub(super) fn asked(id: &str) -> String {
    format!("{ASKED}{id}")
}

/// The job that a step with this key asked for.
pub(super) fn asked_by(key: &str) -> Option<String> {
    key.strip_prefix(ASKED).map(str::to_string)
}

/// The id of the place the nth take will have. No frame's own: those have no dash.
fn waits(n: usize) -> String {
    format!("waits-{n}")
}

/// What an agent's doing on a frame, or has done, for its label.
pub(super) enum Status {
    /// The job, in a word or two, and for how long.
    Works(SharedString, Option<SharedString>),
    /// It waits for the person: an answer, or a look. And how long it took, if that's known.
    Waits(SharedString, Option<SharedString>),
    /// It's there and nobody has seen it yet. And how long it took, if that's known.
    New(Option<SharedString>),
    /// It goes on by itself, later.
    Rests(SharedString),
    /// Nobody is at what was asked for, and it isn't done.
    Left(SharedString),
}

impl Status {
    /// It in words, without the time.
    pub fn words(&self) -> SharedString {
        match self {
            Status::Works(words, _)
            | Status::Waits(words, _)
            | Status::Rests(words)
            | Status::Left(words) => words.clone(),
            Status::New(_) => t!("designs-new").into(),
        }
    }
}

/// For tests: pages that come without an agent drawing them.
#[doc(hidden)]
impl DesignsView {
    /// The nth of the pages called `all` is drawn, as the agent of the last request would.
    pub fn lands(&mut self, n: usize, all: &[&str], cx: &mut Context<Self>) {
        let Some(job) = self.jobs.last_mut() else {
            return;
        };
        for (idea, name) in job.ideas.iter_mut().zip(all) {
            *idea = Some(Idea {
                name: name.to_string(),
                idea: String::new(),
            });
        }
        let id = job.id.clone();
        self.new_listed(&id, &[1440.; TAKES], cx);
        let came = Came {
            id: format!("drawn{n}"),
            size: (1440., 900.),
            faults: None,
        };
        self.new_came(&id, n, &came, cx);
    }

    /// A board is made, and it's the one that's open.
    pub fn another_board(&mut self, cx: &mut Context<Self>) {
        self.new_board(&t!("designs-another-board"), cx);
    }

    /// How many requests are being done.
    pub fn at_work(&self) -> usize {
        self.jobs.len()
    }

    /// The last request is over, as it is when its agent's turn is.
    pub fn is_done(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.jobs.last().map(|j| j.id.clone()) {
            self.ended(&id, Ok(()), cx);
        }
    }

    /// What was said last.
    pub fn last_said(&self) -> String {
        self.said.to_string()
    }
}

impl DesignsView {
    pub(super) fn status(&self, f: &Frame) -> Option<Status> {
        if is_waiting(&f.id) && self.job_on(&f.id).is_none() && self.choosing.is_some() {
            // They're drawn one after the other: the first that isn't here is the one being drawn.
            let first = self.frames().iter().find(|f| is_waiting(&f.id));
            let now = first.is_some_and(|w| w.id == f.id);
            return now.then(|| Status::Works(t!("designs-drawing").into(), None));
        }
        if let Some(job) = self.job_on(&f.id) {
            let here = job.here.iter().flatten().count();
            let works = |words: String| {
                let since = lasted(job.began.elapsed().as_secs());
                Status::Works(words.into(), Some(since.into()))
            };
            return Some(match &job.ask {
                _ if job.needs => Status::Waits(t!("designs-asks-you").into(), None),
                _ if job.paused == Some(Waits::Connection) => {
                    Status::Rests(t!("designs-offline").into())
                }
                _ if job.paused.is_some() => Status::Rests(t!("designs-at-limit").into()),
                _ if job.seeing.is_some() => {
                    let what = job.seeing.clone().unwrap_or_default().to_string();
                    works(t!("designs-real-looking", what = what))
                }
                Ask::Redraw { .. } if job.looking => works(t!("designs-looking-over")),
                Ask::Redraw { words } if !words.trim().is_empty() => works(t!("designs-drawing")),
                Ask::Improve | Ask::Redraw { .. } => works(t!("designs-improving")),
                Ask::New { .. } if job.looking => works(t!("designs-looking-over")),
                Ask::New { .. } => match job.ideas.iter().flatten().count() {
                    all if all > 1 && here > 0 => {
                        works(t!("designs-pages-of", here = here, all = all))
                    }
                    _ => works(t!("designs-drawing")),
                },
                Ask::Change(_) | Ask::Part { .. } => works(t!("designs-changing")),
                Ask::Takes { .. } if job.looking => works(t!("designs-looking-over-all")),
                Ask::Takes { .. } if here == 0 => works(t!("designs-five")),
                Ask::Takes { .. } => works(t!("designs-versions-of", here = here, all = TAKES)),
            });
        }
        // One of several pages isn't ready while their agent may still change it: it looks over
        // them all once they're drawn.
        let drawn = |j: &Job| {
            matches!(j.ask, Ask::New { .. }) && j.here.iter().flatten().any(|id| *id == f.id)
        };
        if f.fresh && !self.jobs.iter().any(drawn) {
            let took = self.chat.drawn_in(&f.id);
            let took = took.map(|s| t!("designs-drawn-in", time = lasted(s.into())).into());
            let first = (self.left_on(&f.id))
                .and_then(|(_, l)| l.wrong.as_ref())
                .is_some_and(|w| w.fault == Fault::First);
            return Some(match f.takes.iter().any(|t| t.fresh) {
                true => Status::Waits(t!("designs-pick-one").into(), took),
                false if first => Status::Waits(t!("designs-first-waits").into(), None),
                false => Status::New(took),
            });
        }
        let left = self.left_on(&f.id)?.1;
        match left.wrong.as_ref().map(|w| w.fault) {
            Some(Fault::First) => Some(Status::Waits(t!("designs-first-waits").into(), None)),
            Some(Fault::More) => None,
            _ => Some(Status::Left(t!("designs-not-done").into())),
        }
    }
}

/// `secs` as they're read beside a frame's name.
fn lasted(secs: u64) -> String {
    match (secs / 3600, secs / 60 % 60, secs % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// Whether the frame `id` is a place kept for a page that isn't there yet.
pub(crate) fn is_waiting(id: &str) -> bool {
    id.starts_with("waits-")
}

pub(super) fn trek_closed() -> Said {
    said!("designs-cause-trek-closed")
}

pub(super) fn off_board() -> Said {
    said!("designs-cause-off-board")
}

pub(super) fn was_stopped() -> Said {
    said!("designs-cause-stopped")
}

/// Wait until the turn that was `sent` to the job's thread is over.
pub(super) async fn turn_over(
    this: &WeakEntity<DesignsView>,
    id: &str,
    thread: &str,
    sent: Instant,
    cx: &mut AsyncApp,
) -> Result<(), Why> {
    let mut began = false;
    loop {
        cx.background_executor().timer(LOOKS).await;
        let turn = this.update(cx, |this, cx| this.turn(id, thread, &mut began, sent, cx));
        match turn.map_err(|_| trek_closed())? {
            Turn::Runs => {}
            Turn::Over => return Ok(()),
            Turn::Ended(why) => return Err(why),
        }
    }
}

/// See the job `id` through, from its folder to the last page it makes.
async fn drive(this: &WeakEntity<DesignsView>, id: &str, cx: &mut AsyncApp) -> Result<(), Why> {
    // The job is there once the update that started this is over.
    cx.background_executor()
        .timer(Duration::from_millis(1))
        .await;
    let gone = |_| trek_closed();
    let part = this.read_with(cx, |this, _| {
        this.jobs.iter().any(|j| j.id == id && j.on.is_some())
    });
    if part.map_err(gone)? {
        return super::part::drive(this, id, cx).await;
    }
    let (workspace, board, frame, ask, width, from, here) = this
        .update(cx, |this, _| {
            let ws = this.workspace.clone();
            let job = this.jobs.iter().find(|j| j.id == id)?;
            let width = (this.kept.as_ref())
                .and_then(|k| k.board.shown(&job.frame))?
                .w;
            let (board, frame) = (job.board.clone(), job.frame.clone());
            let (from, here) = (job.from.clone(), job.here.clone());
            Some((ws, board, frame, job.ask.clone(), width, from, here))
        })
        .map_err(gone)?
        .ok_or_else(off_board)?;
    // What's there already is looked at before anything is drawn over it.
    let picture = {
        let page = board.join("frames").join(&frame).join(designs::page::ENTRY);
        let there = cx.background_spawn(async move { page.is_file() });
        !matches!(ask, Ask::New { .. }) && !there.await
    };
    // It was drawn already, and begins anew: from that page, as any other.
    let ask = match ask {
        Ask::Redraw { words } if !picture && from.is_none() => match words.trim().is_empty() {
            true => Ask::Improve,
            false => Ask::Change(words),
        },
        ask => ask,
    };
    let seen = match &ask {
        _ if from.is_some() => real::Seen::default(),
        Ask::New { .. } => {
            let seen = real::see(this, id, cx).await;
            let _ = this.update(cx, |this, cx| this.seeing(id, None, cx));
            seen?
        }
        _ if picture => real::of_picture(this, &board, &frame, cx).await,
        _ => real::Seen::default(),
    };
    // Another board may be open by now, with a style of its own.
    let (style, with) = this
        .update(cx, |this, _| {
            let with = this.job(id).map(|j| j.with.clone());
            let here = this.kept.as_ref().is_some_and(|k| k.dir == board);
            let style = here.then(|| this.style.learned.clone());
            (style, with.unwrap_or_default())
        })
        .map_err(gone)?;
    let laid = cx.background_spawn({
        let (board, ask) = (board.clone(), ask.clone());
        let there = from.as_ref().map(|f| (f.folder.clone(), f.now));
        async move {
            if let Some((there, now)) = there {
                if let Some(n) = now {
                    work::lay_now(&board, &frame, &there, &work::page_file(n))?;
                }
                return Ok((there, Start::default()));
            }
            let of = trek_core::paths::new_chat_dir()?;
            let kept = || trek_core::designs::style::Learned::kept(&board);
            let style = style.unwrap_or_else(kept);
            work::lay(&board, &frame, &of, &ask, style.as_ref())?;
            let start = match picture || matches!(ask, Ask::New { .. }) {
                true => real::lay(&board, &of, &seen, &with)?,
                false => Start::default(),
            };
            anyhow::Ok((of, Start { picture, ..start }))
        }
    });
    let (folder, start) = laid.await.map_err(|e| said_by(&e))?;
    // How it was: a product whose pages are full of colour may stay so.
    let window = live::window(&workspace, cx)?;
    let before = async {
        if matches!(ask, Ask::New { .. }) {
            return None;
        }
        let page = folder.join(designs::page::ENTRY);
        let read = cx.background_spawn(async move { Files::beside(&page) });
        let files = Rc::new(read.await.ok()?);
        live::faults(files, (width, tall(width)), window, cx).await
    };
    let before = before.await;
    // What they attached is in its folder too: it needn't ask to read that.
    let (told, from) = cx
        .background_spawn({
            let (folder, ask) = (folder.clone(), ask.clone());
            async move {
                let mut words = ask.said().to_string();
                if let Some(from) = &from {
                    words = format!("{words}\n{}", from.words);
                }
                let lend = |told: String| designs::given::lend(&folder, &told, &words);
                let from = from.map(|f| From {
                    told: f.told.map(lend),
                    ..f
                });
                match from {
                    Some(from) => (String::new(), Some(from)),
                    None => (lend(ask.told(&start)), None),
                }
            }
        })
        .await;
    let started = this.update(cx, |this, cx| match &from {
        Some(from) => this.start_from(id, from, cx),
        None => this.start(id, &folder, &told, cx),
    });
    let thread = started.map_err(gone)??;

    let (takes, new) = (
        matches!(ask, Ask::Takes { .. }),
        matches!(ask, Ask::New { .. }),
    );
    let redraw = matches!(ask, Ask::Redraw { .. });
    // Several, one file after the other.
    let many = takes || new;
    let mut widths = [width; TAKES];
    // When each file that was tried last was written, what of it was taken in last (with all it
    // loads), and what's wrong with that.
    let mut tried: [Option<SystemTime>; TAKES] = Default::default();
    let mut taken: [Option<u64>; TAKES] = Default::default();
    let mut wrong: [Option<String>; TAKES] = Default::default();
    let named: fn(usize) -> String = match new {
        true => work::page_file,
        false => work::take_file,
    };
    let files: Vec<PathBuf> = match many {
        true => (0..TAKES).map(|n| folder.join(named(n))).collect(),
        false => vec![folder.join(work::OUT)],
    };
    // What it had made of it is on the board: that's looked at again once it's written to.
    if from.is_some() {
        for (n, file) in files.iter().enumerate().filter(|(n, _)| here[*n].is_some()) {
            tried[n] = written(file);
        }
    }
    let mut sent = Instant::now();
    let mut began = from.as_ref().is_some_and(|f| f.told.is_none());
    let mut back = false;
    loop {
        cx.background_executor().timer(LOOKS).await;
        let turn = this.update(cx, |this, cx| this.turn(id, &thread, &mut began, sent, cx));
        let turn = turn.map_err(gone)?;
        if many {
            let work = folder.clone();
            let read = cx.background_spawn(async move {
                if !new {
                    return (work::ideas(&work), None);
                }
                let pages = work::pages(&work);
                let named = |p: &work::Fresh| Idea {
                    name: p.name.clone(),
                    idea: p.first.clone(),
                };
                let names = pages
                    .as_ref()
                    .map(|p| p.each_ref().map(|p| p.as_ref().map(named)));
                (names, pages)
            });
            let (ideas, pages) = read.await;
            for (width, page) in widths.iter_mut().zip(pages.iter().flatten()) {
                *width = match page {
                    Some(page) if page.phone => 390.,
                    _ => 1440.,
                };
            }
            this.update(cx, |this, cx| {
                if let (Some(ideas), Some(job)) = (ideas, this.job(id))
                    && job.ideas != ideas
                {
                    job.ideas = ideas;
                    if new {
                        this.new_listed(id, &widths, cx);
                    }
                    this.lay_takes(cx);
                    cx.notify();
                }
            })
            .map_err(gone)?;
        }
        let over = matches!(turn, Turn::Over);
        let mut failed = None;
        for (n, file) in files.iter().enumerate() {
            let Some(at) = written(file) else { continue };
            // Being written still, perhaps. A page that's done with is taken in at once. When the
            // turn is over each is looked at again: what it loads may have changed and not it.
            let next = files.get(n + 1).is_some_and(|f| written(f).is_some());
            let whole = at.elapsed().is_ok_and(|since| since >= WHOLE);
            // A page whose size isn't known yet waits for the list.
            let whole = whole && (!new || files[0].with_file_name("pages.json").is_file());
            if !over && (tried[n] == Some(at) || !(many && (next || whole))) {
                continue;
            }
            tried[n] = Some(at);
            let read = cx.background_spawn({
                let file = file.clone();
                async move { Files::beside(&file).map(|files| (files.mark(), files)) }
            });
            let came = match read.await {
                Ok((mark, _)) if taken[n] == Some(mark) => continue,
                Ok((mark, page)) => (take_in(page, widths[n], board.clone(), &workspace, cx).await)
                    .map(|came| (mark, came)),
                Err(why) => Err(said_by(&why)),
            };
            let (mark, came) = match came {
                Ok(came) => came,
                Err(why) => {
                    tracing::info!("designs: {} isn’t a page yet: {why}", file.display());
                    failed = Some(why);
                    continue;
                }
            };
            taken[n] = Some(mark);
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            wrong[n] = came.faults.clone().and_then(|f| match ask {
                Ask::Change(_) | Ask::Part { .. } => {
                    f.since(before.as_ref()).told(&name, before.as_ref())
                }
                Ask::Takes { .. } | Ask::New { .. } => f.seen(&name, before.as_ref()),
                Ask::Improve | Ask::Redraw { .. } => f.told(&name, before.as_ref()),
            });
            this.update(cx, |this, cx| match (takes, new) {
                (true, _) => this.take_came(id, n, &came, cx),
                (_, true) => this.new_came(id, n, &came, cx),
                _ => this.page_came(id, &came, cx),
            })
            .map_err(gone)?;
        }
        match turn {
            Turn::Runs => continue,
            Turn::Ended(why) => return Err(why),
            Turn::Over => {}
        }
        if taken.iter().all(Option::is_none) {
            return Err(match failed {
                Some(why) => why::of_page(why),
                None => Why::of(Fault::NoPage),
            });
        }
        let told: String = wrong.iter_mut().filter_map(Option::take).collect();
        tracing::info!(
            "designs: work {id} turn over in {} s, back={back} wrong={}",
            sent.elapsed().as_secs(),
            told.len()
        );
        // More was said meanwhile: that turn is seen through too.
        if this
            .read_with(cx, |this, cx| this.goes_on(&thread, cx))
            .map_err(gone)?
        {
            (began, sent) = (true, Instant::now());
            continue;
        }
        // Takes are always looked at once by the one who drew them: in its picture a page shows
        // what its code doesn't. Another page only goes back with something wrong, and so do
        // those that were looked at before and only changed a little.
        let came = |here: &[Option<String>; TAKES]| here.iter().flatten().count();
        let more = this.update(cx, |this, _| {
            this.job(id).is_some_and(|j| came(&j.here) > came(&here))
        });
        let looks = redraw || (many && (from.is_none() || more.map_err(gone)?));
        if back || (told.is_empty() && !looks) {
            let folder = folder.clone();
            let later = cx.background_spawn(async move { work::later(&folder) });
            let later = if new { later.await } else { vec![] };
            let left = this.update(cx, |this, _| this.job(id).map(|j| j.left(later)));
            return left.map_err(gone)?.unwrap_or(Ok(()));
        }
        let words = match looks {
            true => {
                let here = this.update(cx, |this, cx| {
                    let job = this.job(id)?;
                    job.looking = true;
                    let mut here = job.here.clone();
                    if redraw {
                        here[0] = Some(job.frame.clone());
                    }
                    cx.notify();
                    Some(here)
                });
                let here = here.map_err(gone)?.ok_or_else(was_stopped)?;
                let (board, folder) = (board.clone(), folder.clone());
                let made = here.iter().flatten().count();
                let named: fn(usize) -> String = match redraw {
                    true => |_| work::OUT.to_string(),
                    false => named,
                };
                let put = cx
                    .background_spawn(async move { work::look_at(&board, &folder, &here, named) });
                if let Err(why) = put.await {
                    tracing::warn!("designs: what was drawn can’t be looked at: {why}");
                    return Ok(());
                }
                match new {
                    true => work::look_new(&told, made),
                    false if redraw => work::look_drawn(&told),
                    false => work::look(&told),
                }
            }
            false => work::back(&told),
        };
        // Once: a second round of it made pages worse, not better.
        back = true;
        (began, sent) = (false, Instant::now());
        this.update(cx, |this, cx| {
            (this.workspace).update(cx, |ws, cx| ws.send_to(&thread, words, vec![], cx))
        })
        .map_err(gone)?;
    }
}

impl DesignsView {
    /// The job's thread, in its folder: it may write files, and asks before anything else, however
    /// the person has their own threads. What it reads is a page, which can say anything.
    pub(super) fn start(
        &mut self,
        id: &str,
        folder: &Path,
        words: &str,
        cx: &mut Context<Self>,
    ) -> Result<String, Why> {
        let job = self.jobs.iter().find(|j| j.id == id);
        let job = job.ok_or_else(was_stopped)?;
        let title = job.ask.title(&self.name_for(job));
        let with = job.with.clone();
        let made = self.workspace.update(cx, |ws, cx| {
            let mut prefs = ws.prefs_in(&Scope::Design);
            prefs.hand_holding = HandHolding::AutoAcceptEdits;
            (prefs.plan, prefs.worktree) = (false, false);
            let agent = prefs.agent.display_name();
            let folder = folder.to_path_buf();
            let shape = move |t: &mut trek_core::store::Thread| {
                crate::workspace::design::in_folder(t, &folder);
                (t.title, t.for_board) = (title.into(), true);
            };
            let thread = ws.make_thread(None, prefs, words, false, shape, cx);
            let thread = thread.map_err(|e| e.said())?;
            ws.send_to(&thread, words.to_string(), with, cx);
            Ok::<_, Said>((thread, agent))
        });
        let (thread, agent) = made?;
        if let Some(job) = self.job(id) {
            (job.thread, job.agent) = (Some(thread.clone()), agent.into());
        }
        self.note_worker(id, &thread);
        self.tell_works(cx);
        cx.notify();
        Ok(thread)
    }

    /// The job goes on in the thread it was begun in.
    fn start_from(&mut self, id: &str, from: &From, cx: &mut Context<Self>) -> Result<String, Why> {
        let job = self.jobs.iter().find(|j| j.id == id);
        let with = job.ok_or_else(was_stopped)?.with.clone();
        let agent = self.workspace.update(cx, |ws, cx| {
            let agent = ws.thread(&from.thread)?.agent.display_name();
            if let Some(told) = &from.told {
                ws.send_own(&from.thread, told.clone(), with, None, cx);
            }
            Some(agent)
        });
        let agent = agent.ok_or_else(|| Why::of(Fault::ThreadGone))?;
        if let Some(job) = self.job(id) {
            (job.thread, job.agent) = (Some(from.thread.clone()), agent.into());
        }
        self.tell_works(cx);
        cx.notify();
        Ok(from.thread.clone())
    }

    /// The job's thread has begun another turn since the one that was waited for.
    pub(super) fn goes_on(&self, thread: &str, cx: &App) -> bool {
        let thread = self.workspace.read(cx).thread(thread);
        thread.is_some_and(|t| matches!(t.run_state, RunState::Working | RunState::NeedsYou))
    }

    /// Where the job's thread is with its turn.
    fn turn(
        &mut self,
        id: &str,
        thread: &str,
        began: &mut bool,
        sent: Instant,
        cx: &mut Context<Self>,
    ) -> Turn {
        if let Some(why) = self.job(id).and_then(|j| j.lost.take()) {
            (self.workspace).update(cx, |ws, cx| ws.interrupt(thread, cx));
            return Turn::Ended(why);
        }
        let ws = self.workspace.read(cx);
        let of = |t: &Thread| {
            let waits = t.paused.as_ref().map(|p| match p.offline {
                true => Waits::Connection,
                false => Waits::Limit,
            });
            (t.run_state, waits)
        };
        let Some((state, paused)) = ws.thread(thread).map(of) else {
            return Turn::Ended(Why::of(Fault::ThreadGone));
        };
        let last = ws.last_item(thread);
        // Stopped in its thread, a turn ends as one that's done does, but for its last words.
        let stopped = state == RunState::Idle
            && *began
            && paused.is_none()
            && matches!(&last, Some(Item::Notice { text }) if *text == INTERRUPTED);
        // In the agent's own words. What it is is read from them as they were written, whatever
        // language Trek is in.
        let last = match last {
            Some(Item::Error { text }) => Some((why::of_error(text.as_str(), false), text)),
            Some(Item::Limit { text, .. }) => Some((Fault::Limit, text.into())),
            _ => None,
        };
        let because = |none: Fault| {
            let (fault, said) = last.clone().unwrap_or((none, Said::default()));
            Why::said(fault, why::fitted(&said))
        };
        if let Some(job) = self.job(id) {
            let now = (state == RunState::NeedsYou, paused);
            let secs = job.began.elapsed().as_secs();
            if (job.needs, job.paused, job.clock) != (now.0, now.1, secs) {
                (job.needs, job.paused, job.clock) = (now.0, now.1, secs);
                cx.notify();
            }
        }
        match state {
            RunState::Working | RunState::NeedsYou => {
                *began = true;
                Turn::Runs
            }
            // It goes on by itself, or when the person says so there.
            _ if paused.is_some() => Turn::Runs,
            RunState::Idle if stopped => Turn::Ended(Why::of(Fault::Stopped)),
            RunState::Idle if *began => Turn::Over,
            RunState::Idle if sent.elapsed() < BEGINS => Turn::Runs,
            RunState::Idle => Turn::Ended(because(Fault::NeverBegan)),
            RunState::Failed => Turn::Ended(because(Fault::Agent)),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_trek_gave_is_known_in_any_language() {
        for said in [super::unnamed(), super::super::first::unnamed()] {
            trek_i18n::set(trek_i18n::by_code("it").unwrap());
            let given = said.shown().into_owned();
            trek_i18n::set(trek_i18n::english());
            assert_ne!(given, said.as_str());
            assert!(super::is_called(&given, &said), "{given}");
            assert!(super::is_called(&said, &said), "{said}");
            assert!(!super::is_called("Home", &said));
        }
        for copy in ["Home, improved", "Home, migliorata", "Home"] {
            assert_eq!(super::copied_from(copy), "Home");
        }
    }

    #[test]
    fn how_long_is_read_at_a_glance() {
        let of = |secs| super::lasted(secs);
        assert_eq!(
            [of(20), of(70), of(120), of(210), of(3600), of(5000)],
            [
                "20 s",
                "1 min 10 s",
                "2 min",
                "3 min 30 s",
                "1 h",
                "1 h 23 min"
            ]
        );
    }
}
