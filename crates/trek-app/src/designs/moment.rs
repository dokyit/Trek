//! What the picked frame is about at this moment, and what can be done with it.
//!
//! How any of it looks is not here: `label` draws the ways on at the frame's label and in its
//! menu, `say` what hangs under it and the box at the board's foot, and what's pressed there is
//! a `Do`.

use super::work::Job;
use super::{DesignsView, why};
use crate::composer::OnBoard;
use crate::workspace::Scope;
use gpui_kit::*;
use std::path::PathBuf;
use trek_core::AgentId;
use trek_core::designs::work::{Ask, TAKES};
use trek_core::designs::{Frame, chat};
use trek_core::settings::FollowUp;
use trek_i18n::t;

/// What can be done, whatever it's pressed with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Do {
    Open,
    /// Run the open frame's page once more.
    Run,
    /// The open frame goes back to its place on the board.
    Close,
    Archive,
    /// Have five versions drawn, or go to the ones there are.
    Five,
    Versions,
    Improve,
    /// Point at its parts, or stop doing so.
    Point,
    Build,
    /// Take it off the board, as a file or on the clipboard.
    Export,
    /// Say what it belongs to, with others.
    Group,
    /// Go to where its agent works, or to what it asks.
    Thread,
    Answer,
    Stop,
    /// Look at the versions that are new, or leave them for later.
    Look,
    Later,
    Keep,
    KeepNone,
    /// Show the page as it is in place of the version, or the version again.
    AsItIs,
    /// Have what isn't done gone on with, or done from the start.
    GoOn,
    Again,
    /// What has to be done before that can work.
    Model,
    SignIn,
    LetGo,
    /// The same, where all there is of it is a place on the board.
    Remove,
    /// The first page is good, or more are wanted: draw the others.
    Rest,
    /// The others aren't wanted.
    Enough,
    /// Bring in a page or pictures of what it's about.
    Add,
    /// Draw it without what's there having been seen.
    Unseen,
}

impl Do {
    /// Its key on the board (`DesignsView::key`, `choosing_key`).
    pub fn key(self) -> &'static str {
        // keys: localized where used
        match self {
            Do::Open | Do::Run | Do::Look | Do::Keep => "↩",
            // Return does whichever of these is the main one (`Under::Left`).
            Do::GoOn | Do::Again | Do::Model | Do::SignIn => "↩",
            Do::Close | Do::Later | Do::KeepNone => "Esc",
            Do::Archive => "⌫",
            Do::Five | Do::Versions => "T",
            Do::Improve => "I",
            Do::Point => "P",
            Do::Build => "B",
            Do::Export => "⌘E",
            Do::Group => "⌘G",
            Do::Thread | Do::Answer => "F",
            Do::Stop | Do::LetGo | Do::Remove | Do::Enough => "X",
            Do::Rest => "Y",
            Do::Add => "N",
            Do::Unseen => "",
            Do::AsItIs => "O",
        }
        // keys: end
    }
}

/// What the picked frame offers: at its label, and in the menu after that. Groups have a line
/// between them.
#[derive(Default)]
pub(super) struct Offers {
    pub label: Vec<Vec<Do>>,
    pub menu: Vec<Vec<Do>>,
}

/// What hangs under the picked frame.
pub(super) enum Under {
    /// Versions nobody has seen, oldest first.
    Ready {
        new: Vec<String>,
        /// Laid out like a window, not like a phone.
        wide: bool,
        /// Who drew them, and whether they're still at it.
        agent: Option<SharedString>,
        works: bool,
    },
    /// The version with the keyboard, among the others.
    Choosing {
        idea: String,
        /// It's drawn: one that isn't can't be kept.
        here: bool,
    },
    /// What was asked for on it isn't done and nobody is at it, or its page was stopped.
    Left {
        why: String,
        /// What can be done about it, the main one first.
        ways: Vec<Do>,
    },
}

impl DesignsView {
    /// The one frame that's picked, where the board or its versions are what's on screen.
    pub(super) fn one(&self) -> Option<&Frame> {
        let one = self.picked.len() == 1 && !self.from_browser;
        self.at().filter(|_| one)
    }

    /// The agent at what's picked: the part that's pointed at, the version, or the page.
    pub(super) fn job_here(&self) -> Option<&Job> {
        if self.pointing.is_some() {
            let (frame, part) = self.pointed()?;
            return self.job_on_part(frame, part.n);
        }
        let at = self.at()?;
        let of = self.choosing.as_ref().map(|c| c.frame.as_str());
        (self.job_on(&at.id)).or_else(|| self.job_on(of?))
    }

    /// The agent that hears what's written: one that's at just what the box is about.
    fn hears(&self) -> Option<&Job> {
        if self.pointing.is_some() {
            return self.job_here();
        }
        self.job_on_page(&self.at()?.id)
    }

    /// What's written is a page that isn't there yet: nothing is picked that it could be about.
    fn is_new(&self) -> bool {
        self.picked.is_empty() && !self.from_browser && self.kept.is_some()
    }

    /// The versions of `f` that are new, oldest first.
    fn new_on(f: &Frame) -> Vec<String> {
        let new = f.takes.iter().rev().filter(|t| t.fresh).take(TAKES);
        let mut new: Vec<_> = new.map(|t| t.id.clone()).collect();
        new.reverse();
        new
    }

    pub(super) fn offers(&self, cx: &App) -> Offers {
        let Some(at) = self.one() else {
            return Offers::default();
        };
        let job = self.job_here();
        let at_work = job.map(|j| match j.needs {
            true => vec![Do::Answer, Do::Stop],
            false if j.thread.is_some() => vec![Do::Stop, Do::Thread],
            // Trek is still looking at what's there: no agent has begun.
            false => vec![Do::Stop],
        });
        if self.choosing.is_some() {
            let here = !super::work::is_waiting(&at.id);
            let keep = if here { vec![Do::Keep] } else { vec![] };
            return Offers {
                label: vec![vec![Do::AsItIs]],
                menu: vec![
                    keep,
                    vec![Do::AsItIs, Do::Export],
                    at_work.unwrap_or_default(),
                    vec![Do::KeepNone],
                ],
            };
        }
        let open = match self.open {
            Some(_) => Do::Close,
            None => Do::Open,
        };
        // From a picture a page can be drawn, but it has no parts: the menu says so.
        let of_page = |takes: Option<Do>| -> Vec<Do> {
            takes.into_iter().chain([Do::Improve, Do::Point]).collect()
        };
        let left = self.left_says(&at.id, cx).map(|(_, ways)| ways);
        if super::work::is_waiting(&at.id) {
            let waits = left.is_some();
            let threaded = (self.left_on(&at.id)).is_some_and(|(n, _)| n.worker.is_some());
            let work = match left {
                Some(mut ways) => {
                    if threaded && !ways.contains(&Do::Thread) {
                        ways.insert(ways.len() - 1, Do::Thread);
                    }
                    ways
                }
                None => at_work.unwrap_or_default(),
            };
            return Offers {
                label: match waits {
                    true if threaded => vec![vec![Do::Thread]],
                    true => vec![],
                    false => vec![work.clone()],
                },
                menu: vec![work],
            };
        }
        let whole = |rows: Vec<Do>| {
            let all = rows.into_iter().chain([Do::Build, Do::Export, Do::Group]);
            all.collect::<Vec<_>>()
        };
        if let Some(work) = at_work {
            // Beside one part, others may be changed.
            let more = match job.is_some_and(|j| j.on.is_some()) {
                true => vec![Do::Point],
                false => vec![],
            };
            return Offers {
                label: vec![work.clone(), more.clone()],
                menu: vec![vec![open], work, whole(more), vec![Do::Archive]],
            };
        }
        if !Self::new_on(at).is_empty() {
            return Offers {
                label: vec![],
                menu: vec![
                    vec![open, Do::Look],
                    whole(of_page(None)),
                    vec![Do::Later, Do::Archive],
                ],
            };
        }
        let takes = if at.takes.is_empty() {
            Do::Five
        } else {
            Do::Versions
        };
        Offers {
            label: vec![
                (of_page(Some(takes)).into_iter())
                    .filter(|what| at.page || *what != Do::Point)
                    .collect(),
                vec![Do::Build],
            ],
            menu: vec![
                vec![open],
                // Pointing is in the group after this one.
                (left.into_iter().flatten().filter(|w| *w != Do::Point)).collect(),
                whole(of_page(Some(takes))),
                vec![Do::Archive],
            ],
        }
    }

    /// Why what was asked for on the frame `id` isn't done, and what can be done about it: the
    /// first of it is Return's, and the last lets it go.
    fn left_says(&self, id: &str, cx: &App) -> Option<(String, Vec<Do>)> {
        let (note, left) = self.left_on(id)?;
        let now = self.stands(note, left, cx);
        let (words, mut ways) = why::says(left.wrong.as_ref(), &now);
        ways.push(self.no_more(id));
        Some((words, ways))
    }

    /// How things stand now for a request that isn't done, for `why`.
    fn stands(&self, note: &chat::Note, left: &chat::Left, cx: &App) -> why::Now {
        let ws = self.workspace.read(cx);
        let was = note.worker.as_ref().and_then(|id| ws.thread(id));
        let prefs = ws.prefs_in(&Scope::Design);
        let other = was.and_then(|was| {
            if was.agent != prefs.agent {
                return Some(prefs.agent.display_name());
            }
            // One that nobody named runs on the agent's own, as the box says; but where there was
            // none at all, its models hadn't been listed yet, and it's one that's there by now.
            let own = || ws.default_model_for(&prefs.agent).map(|m| m.id);
            let none = (left.wrong.as_ref()).is_some_and(|w| w.fault == chat::Fault::NoModel);
            let had = was.model.clone().or_else(|| own().filter(|_| !none));
            let model = (prefs.model.or_else(own)).filter(|m| Some(m) != had.as_ref())?;
            Some(crate::composer::model_name(
                &ws.models_for(&prefs.agent),
                &model,
            ))
        });
        let agent = was.map(|t| &t.agent);
        let own = was.is_some_and(|t| t.account.is_none());
        let signs_in = |a: &AgentId| matches!(a, AgentId::ClaudeCode | AgentId::Codex);
        why::Now {
            brought: self.brought_since(&note.id),
            agent: agent.map(|a| a.display_name()).unwrap_or_default(),
            goes_on: self.goes_on_in(note, left, cx).is_some(),
            other,
            signs_in: own && agent.is_some_and(signs_in),
            signed_in: own && agent.is_some_and(|a| ws.agent_signed_in(&a.key()) == Some(true)),
        }
    }

    /// The agent's own sign-in, for the request that isn't done here.
    fn sign_in(&mut self, cx: &mut Context<Self>) {
        let worker = self
            .one()
            .and_then(|f| self.left_on(&f.id)?.0.worker.clone());
        let ws = self.workspace.read(cx);
        let agent = worker.and_then(|id| Some(ws.thread(&id)?.agent.clone()));
        if let Some(agent) = agent {
            (self.workspace).update(cx, |ws, cx| ws.sign_in_again(&agent, cx));
        }
    }

    /// Return on a frame whose request isn't done: the main thing there is to do about it.
    pub(super) fn left_return(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rest_waits() {
            // It's there to be looked at: Return opens it, as any page.
            return self.open_frame(cx);
        }
        let ways = self.one().and_then(|f| self.left_says(&f.id, cx));
        if let Some(way) = ways.and_then(|(_, ways)| ways.first().copied()) {
            self.does(way, window, cx);
        }
    }

    /// The picked page is the first of several, or there are more to be had: Y has them drawn.
    pub(super) fn rest_waits(&self) -> bool {
        let left = self.one().and_then(|f| self.left_on(&f.id));
        let fault = left.and_then(|(_, l)| Some(l.wrong.as_ref()?.fault));
        self.choosing.is_none() && fault.is_some_and(|f| f.waits())
    }

    /// What's done with it instead.
    pub(super) fn no_more(&self, id: &str) -> Do {
        let place = super::work::is_waiting(id);
        let copy = |l: &chat::Left| {
            (!l.came || place)
                && matches!(l.ask, Ask::Improve | Ask::Redraw { .. } | Ask::New { .. })
        };
        if (self.left_on(id))
            .is_some_and(|(_, l)| l.wrong.as_ref().is_some_and(|w| w.fault.waits()))
        {
            return Do::Enough;
        }
        match self.left_on(id).is_some_and(|(_, l)| copy(l)) {
            true => Do::Remove,
            false => Do::LetGo,
        }
    }

    /// There's something on the picked frame to be gone on with: Return does.
    pub(super) fn left_waits(&self) -> bool {
        let at = self
            .one()
            .filter(|_| self.choosing.is_none() && self.open.is_none());
        at.is_some_and(|f| Self::new_on(f).is_empty() && self.left_on(&f.id).is_some())
    }

    pub(super) fn under(&self, cx: &App) -> Option<Under> {
        let at = self.one()?;
        if let Some(c) = &self.choosing {
            let job = self.job_on(&c.frame);
            let of = self.kept.as_ref().and_then(|k| k.board.frame(&c.frame));
            let idea = (of.iter().flat_map(|f| &f.takes))
                .find(|t| t.id == at.id)
                .map(|t| t.idea.clone())
                .or_else(|| {
                    let idea = job?.ideas.iter().flatten().find(|i| i.name == at.name)?;
                    Some(idea.idea.clone())
                });
            return Some(Under::Choosing {
                idea: idea.unwrap_or_default(),
                here: !super::work::is_waiting(&at.id),
            });
        }
        if let Some(why) = self.why_ended() {
            let (why, ways) = (why.to_string(), vec![Do::Run, Do::Close]);
            return Some(Under::Left { why, ways });
        }
        if self.left_waits() {
            let (why, ways) = self.left_says(&at.id, cx)?;
            return Some(Under::Left { why, ways });
        }
        let new = Self::new_on(at);
        if new.is_empty() || self.open.is_some() {
            return None;
        }
        let job = (self.job_on(&at.id)).filter(|j| matches!(j.ask, Ask::Takes { .. }));
        let did = self.did.get(&at.id).cloned();
        Some(Under::Ready {
            new,
            wide: at.w > at.h,
            agent: (job.map(|j| j.agent.clone()).or(did)).filter(|a| !a.is_empty()),
            works: job.is_some(),
        })
    }

    /// There are versions to look at: Return does, and Esc leaves them for later.
    pub(super) fn takes_wait(&self) -> bool {
        self.choosing.is_none()
            && self.open.is_none()
            && self.one().is_some_and(|f| !Self::new_on(f).is_empty())
    }

    pub(super) fn does(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        match what {
            Do::Open => self.open_frame(cx),
            Do::Run => self.run_again(cx),
            Do::Close => match self.pointing.is_some() {
                true => {
                    self.leave_pointing(cx);
                    self.close_frame(cx);
                }
                false => self.close_frame(cx),
            },
            Do::Archive => self.archive(cx),
            Do::Five | Do::Versions => self.takes(cx),
            Do::Improve => self.improve(cx),
            Do::Point if self.pointing.is_some() => self.leave_pointing(cx),
            Do::Point => self.point(cx),
            Do::Build => self.ask_build(window, cx),
            Do::Export => self.ask_export(false, cx),
            Do::Group => self.ask(super::Asking::NameGroup, window, cx),
            Do::Thread | Do::Answer => self.follow_agent(cx),
            Do::Stop => self.stop_picked(cx),
            Do::Look => self.look(cx),
            Do::Later => self.later(cx),
            Do::Keep => self.keep_take(cx),
            Do::KeepNone => self.leave_takes(cx),
            Do::GoOn | Do::Again => self.again(None, cx),
            Do::Model => self.pick_model(cx),
            Do::SignIn => self.sign_in(cx),
            Do::LetGo | Do::Remove | Do::Enough => self.let_left_go(cx),
            Do::Rest => self.again(None, cx),
            // Its first row is for words, and those are in the box.
            Do::Add => self.menu = Some((super::MenuOf::New, 1)),
            Do::Unseen => self.unseen(cx),
            Do::AsItIs => {
                let on = self.choosing.as_ref().is_some_and(|c| c.holding);
                self.hold(!on, cx)
            }
        }
        cx.notify();
    }

    // ───────────────────────────── the message box ─────────────────────────────

    /// The picked page is the first of several, and the others wait for a yes to it.
    fn first_waits(&self) -> bool {
        let left = self.one().and_then(|f| self.left_on(&f.id));
        let fault = left.and_then(|(_, l)| Some(l.wrong.as_ref()?.fault));
        self.choosing.is_none() && fault == Some(chat::Fault::First)
    }

    /// Trek has asked which site the picked page is about.
    fn asked_which(&self) -> bool {
        let left = self.one().and_then(|f| self.left_on(&f.id));
        let fault = left.and_then(|(_, l)| Some(l.wrong.as_ref()?.fault));
        fault == Some(chat::Fault::WhichOne)
    }

    /// What the message box is about now, and why nothing can be sent if so.
    pub(super) fn about(&self) -> OnBoard {
        let board = (self.kept.as_ref())
            .and_then(|k| k.dir.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let part =
            (self.pointed()).map(|(_, p)| trek_core::designs::part::said(&p.name()).shown().into());
        let of = |hint: String, cant: Option<String>| OnBoard {
            board: board.clone(),
            hint: hint.into(),
            part: part.clone(),
            cant: cant.map(Into::into),
            slim: !self.chat_open,
            starts: self.is_blank(),
        };
        let Some(at) = self.one() else {
            // Nothing is picked: it's for what isn't there yet.
            return match self.is_new() {
                true => of(t!("designs-say-what"), None),
                false => of(
                    t!("designs-box-pick-one"),
                    Some(t!("designs-box-pick-one-first")),
                ),
            };
        };
        // Its agent hasn't named it yet.
        let unnamed = super::is_called(&at.name, &super::work::unnamed());
        let more = || match self.choosing.is_some() {
            true => t!("designs-box-more-version"),
            false if unnamed => t!("designs-box-more-page"),
            false => t!("designs-box-more-about", screen = &at.name),
        };
        let change = || match self.choosing.is_some() {
            true => t!("designs-box-change-version"),
            false if unnamed => t!("designs-box-change-on-page"),
            false => t!("designs-box-change-on", screen = &at.name),
        };
        let picture = || match self.choosing.is_some() {
            true => t!("designs-picture-hint-version"),
            false if unnamed => t!("designs-picture-hint-page"),
            false => t!("designs-picture-hint", name = &at.name),
        };
        match self.hears() {
            Some(job) => {
                let starts = job.thread.is_none();
                let why = t!("designs-box-starting", screen = &at.name);
                // The chip beside it names the part.
                let more = match part.is_some() {
                    true => t!("designs-box-more"),
                    false => more(),
                };
                of(more, starts.then_some(why))
            }
            None if self.asked_which() => of(t!("designs-which-one-hint"), None),
            None if super::work::is_waiting(&at.id) && self.left_waits() => of(more(), None),
            None if super::work::is_waiting(&at.id) => of(
                t!("designs-box-change-version"),
                Some(t!("designs-box-version-waits")),
            ),
            None if self.rest_waits() && self.first_waits() => of(t!("designs-first-hint"), None),
            None if !at.page => of(picture(), None),
            None if part.is_some() => of(t!("designs-box-change"), None),
            None => of(change(), None),
        }
    }

    /// `words` were sent from the box, with what's attached. False: they were for nothing that's
    /// there any more.
    pub(super) fn asked_for(
        &mut self,
        words: String,
        with: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) -> bool {
        let went = self.asks(words, with, cx);
        if went {
            self.words_went(cx);
        }
        went
    }

    fn asks(&mut self, words: String, with: Vec<PathBuf>, cx: &mut Context<Self>) -> bool {
        if let Some(why) = self.about().cant {
            self.tell(why, cx);
            return false;
        }
        if !self.agent_ready(cx) {
            return false;
        }
        // Who's at it already is told, and goes on from there.
        let at_it = (self.hears()).and_then(|j| Some((j.id.clone(), j.thread.clone()?)));
        if let Some((id, thread)) = at_it {
            self.note_more(&id, words.clone(), &with, cx);
            let folder = self.workspace.read(cx).thread(&thread);
            let folder = folder.and_then(|t| t.cwd.clone());
            let workspace = self.workspace.clone();
            let said = trek_core::queue::stamp();
            // What's attached goes in its folder, as with what was asked first.
            let lent = cx.background_spawn(async move {
                match folder {
                    Some(of) => trek_core::designs::given::lend(&of, &words, &words),
                    None => words,
                }
            });
            cx.spawn(async move |_, cx| {
                let words = lent.await;
                workspace.update(cx, |ws, cx| {
                    ws.send_said(&thread, words, with, Some(FollowUp::Steer), said, cx)
                })
            })
            .detach();
            self.say(t!("designs-told-agent"), cx);
            true
        } else if self.is_new() {
            self.design(words, with, cx)
        } else if let Some(id) =
            (self.one().map(|f| f.id.clone())).filter(|id| super::work::is_waiting(id))
        {
            // It can't be done before a model is picked: the words wait in the box for that.
            let first = self.left_says(&id, cx).map(|(_, ways)| ways[0]);
            if first == Some(Do::Model) {
                self.pick_model(cx);
                return false;
            }
            self.again(Some((words, with)), cx);
            true
        } else if self.first_waits() && self.pointing.is_none() {
            // Whoever drew it hears that it's good, or what isn't yet.
            self.again(Some((words, with)), cx);
            true
        } else if self.pointing.is_some() {
            self.change_part(words, with, cx)
        } else {
            self.change(words, with, cx)
        }
    }

    /// X on the picked frame.
    pub(super) fn stop_picked(&mut self, cx: &mut Context<Self>) {
        if self.pointing.is_none()
            && self.choosing.is_none()
            && let Some(frame) = self.at().map(|f| f.id.clone())
        {
            // All of its parts' too.
            match self.job_on(&frame).is_some() {
                true => self.stop(&frame, cx),
                false => self.let_left_go(cx),
            }
            self.greets |= self.is_blank();
            return;
        }
        if let Some(id) = self.job_here().map(|j| j.id.clone()) {
            self.stop_job(&id, cx);
        }
    }

    /// The versions stay, and nothing more is said of them.
    pub(super) fn later(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.at().map(|f| f.id.clone()) {
            self.seen(&id, cx);
        }
        cx.notify();
    }

    /// A key while the versions are there to choose from.
    pub(super) fn choosing_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use trek_core::designs::walk::Dir;
        let k = &ev.keystroke;
        let m = k.modifiers;
        if m.modified() && !m.function {
            return false;
        }
        match k.key.as_str() {
            "left" => self.step_to(Dir::Left, false, cx),
            "right" => self.step_to(Dir::Right, false, cx),
            "up" => self.step_to(Dir::Up, false, cx),
            "down" => self.step_to(Dir::Down, false, cx),
            "enter" if !ev.is_held => self.keep_take(cx),
            "escape" => self.leave_takes(cx),
            "o" => self.hold(true, cx),
            "x" if !ev.is_held => self.stop_picked(cx),
            "f" => self.follow_agent(cx),
            "/" => self.write(window, cx),
            "." => self.toggle_menu(super::MenuOf::Frame, cx),
            "0" => self.actual_size(cx),
            "1" => {
                let to = self.takes_cam();
                self.go(to, cx);
            }
            "2" => self.to_selection(cx),
            "=" | "+" => self.zoom_step(1.25, cx),
            "-" => self.zoom_step(0.8, cx),
            _ => return false,
        }
        true
    }
}
