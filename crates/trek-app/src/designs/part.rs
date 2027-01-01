//! Pointing at one part of an open page, and having only that changed
//! (`trek_core::designs::part`).
//!
//! While it's pointed at, the open frame is its picture: the page doesn't run, so an arrow or a
//! click is Trek's. Several parts can be changed at once, each in a thread of its own. Every one
//! is put into the page as it is when it's done, so the last to come undoes none before it.

use super::live::{self, Asks};
use super::said_by;
use super::work::{Came, Job, keep, off_board, tall, trek_closed, turn_over, was_stopped};
use super::{Area, DesignsView};
use crate::scale::{radius, space, text, to_rems};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use trek_core::designs::chat::{Fault, Why};
use trek_core::designs::page::{ENTRY, Files};
use trek_core::designs::part::{self, Around, Part, PartIs, Piece, Shot};
use trek_core::designs::walk::{self, Dir, Walk};
use trek_core::designs::work::{self, Ask};
use trek_core::designs::{self, Frame, Kind};
use trek_i18n::{said, t};

/// How often a part that doesn't fit goes back. In the trials the second try was enough.
const REPAIRS: usize = 2;
/// From a part's edge to the line round it, how thick that is, and its corners.
const CLEAR: f32 = 5.;
const LINE: f32 = 2.;
/// The name of who's at a part, under it.
const TAG: f32 = 20.;

/// The parts of the open page, one of them pointed at.
pub(super) struct Pointing {
    /// The frame, by the id it has now.
    pub frame: String,
    /// None until the page has said what they are.
    pub parts: Option<Vec<Part>>,
    pub at: usize,
    walk: Option<Walk>,
    /// It was opened to be pointed at: done with that, it closes.
    opened: bool,
    _task: Task<()>,
}

impl Pointing {
    pub fn part(&self) -> Option<&Part> {
        self.parts.as_ref()?.get(self.at)
    }

    /// The parts as frames, for the arrows: the rule between them is the board's own.
    fn frames(&self) -> Vec<Frame> {
        let frame = |p: &Part| {
            let mut f = Frame::new(p.n.to_string(), "", Kind::Part, (p.w, p.h));
            (f.x, f.y) = (p.x, p.y);
            f
        };
        self.parts.iter().flatten().map(frame).collect()
    }
}

/// What a job on a part is on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct OnPart {
    /// Its number in each page it was on: the frame's id then. Another part's change can move it
    /// up or down the page's text, and an undo brings an earlier page back.
    at: Vec<(String, usize)>,
    /// Where it was in the page it was pointed at in, from that page's corner. In a later one it
    /// may be elsewhere, and isn't said to be anywhere.
    spot: Option<(String, Area)>,
}

impl OnPart {
    pub fn new(f: &Frame, part: &Part) -> OnPart {
        let at = area_of(part, f);
        OnPart {
            at: vec![(f.id.clone(), part.n)],
            spot: Some((
                f.id.clone(),
                Area {
                    x: at.x - f.x,
                    y: at.y - f.y,
                    ..at
                },
            )),
        }
    }

    /// Where it is in the page `frame`, as far as that's known.
    pub fn spot(&self, frame: &str) -> Option<Area> {
        let (of, at) = self.spot.as_ref()?;
        (of == frame).then_some(*at)
    }

    /// As it's kept (`chat::Left::on`), and from there.
    pub fn kept(&self) -> Vec<(String, usize)> {
        self.at.clone()
    }

    pub fn from_kept(at: Vec<(String, usize)>) -> Option<OnPart> {
        (!at.is_empty()).then_some(OnPart { at, spot: None })
    }

    pub fn n(&self, frame: &str) -> Option<usize> {
        let of = self.at.iter().rev().find(|(id, _)| id == frame);
        of.map(|(_, n)| *n)
    }

    /// The latest page it was on that's `there`.
    pub fn there(&self, there: impl Fn(&str) -> bool) -> Option<&str> {
        let of = self.at.iter().rev().find(|(id, _)| there(id));
        of.map(|(id, _)| &**id)
    }

    /// The page `was` is `now`, with `more` elements where its part `n` was.
    pub fn moved(&mut self, (was, now): (&str, &str), n: usize, more: isize) {
        if let Some(at) = self.n(was) {
            let at = if at > n {
                at.saturating_add_signed(more)
            } else {
                at
            };
            self.at.push((now.to_string(), at));
        }
    }
}

impl DesignsView {
    /// Point at the parts of the picked page.
    pub fn point(&mut self, cx: &mut Context<Self>) {
        if self.pointing.is_some() || self.choosing.is_some() {
            return;
        }
        let Some(at) = self.at().cloned() else { return };
        if !at.page {
            let why = t!("designs-point-picture", name = &at.name);
            return self.tell(why, cx);
        }
        if (self.jobs.iter()).any(|j| j.frame == at.id && j.on.is_none()) {
            return self.tell(t!("designs-worked-on", screen = &at.name), cx);
        }
        let opened = self.open.is_none();
        self.pointing = Some(Pointing {
            frame: at.id.clone(),
            parts: None,
            at: 0,
            walk: None,
            opened,
            _task: Task::ready(()),
        });
        if opened {
            self.open_frame(cx);
        } else {
            // The page that runs over its picture goes.
            self.changed(cx);
        }
        self.read_parts(cx);
        self.say(t!("designs-pointing", screen = &at.name), cx);
    }

    /// Ask the page what its parts are. The one that stands where the last one pointed at did is
    /// pointed at now, else the first.
    fn read_parts(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.pointing.as_ref().map(|p| p.frame.clone()) else {
            return;
        };
        let (Some(dir), Some(w)) = (
            self.kept.as_ref().map(|k| k.dir.clone()),
            self.frame(&id).map(|f| f.w),
        ) else {
            return;
        };
        let workspace = self.workspace.clone();
        let task = cx.spawn(async move |this, cx| {
            let read = cx.background_spawn({
                let id = id.clone();
                async move { numbered(&dir, &id) }
            });
            let said = async {
                let files = Rc::new(read.await.map_err(|e| said_by(&e))?);
                let window = live::window(&workspace, cx)?;
                live::said(files, (w, tall(w)), part::PARTS_JS, window, cx).await
            };
            let said = said.await;
            let _ = this.update(cx, |this, cx| {
                let Some(p) = this.pointing.as_mut().filter(|p| p.frame == id) else {
                    return;
                };
                match said.map(|said| Part::read(&said)) {
                    Ok(parts) if !parts.is_empty() => {
                        let was = p.part().cloned();
                        let far = |p: &Part, was: &Part| {
                            let off = [p.x - was.x, p.y - was.y, p.w - was.w, p.h - was.h];
                            off.iter().map(|v| v.abs()).sum::<f32>()
                        };
                        let at = was.and_then(|was| {
                            let all = parts.iter().enumerate();
                            all.min_by(|a, b| far(a.1, &was).total_cmp(&far(b.1, &was)))
                        });
                        (p.at, p.walk) = (at.map_or(0, |(n, _)| n), None);
                        p.parts = Some(parts);
                        this.at_part(cx);
                    }
                    Ok(_) => {
                        this.leave_pointing(cx);
                        this.tell(t!("designs-no-parts"), cx);
                    }
                    Err(why) => {
                        this.leave_pointing(cx);
                        this.tell(t!("designs-parts-unread", why = why.shown()), cx);
                    }
                }
            });
        });
        if let Some(p) = &mut self.pointing {
            p._task = task;
        }
    }

    /// The part with the keyboard: in view, and its name said.
    fn at_part(&mut self, cx: &mut Context<Self>) {
        let Some((part, area)) = self.part_area() else {
            return;
        };
        self.say(part, cx);
        let to = self.reveal_from(self.heading(), area);
        if to != self.heading() {
            self.go(to, cx);
        }
        cx.notify();
    }

    /// The part that's pointed at, and the frame it's on.
    pub(super) fn pointed(&self) -> Option<(&str, &Part)> {
        let p = self.pointing.as_ref()?;
        Some((&*p.frame, p.part()?))
    }

    /// The board or what's picked on it changed: another page is open now (an undo, a change that
    /// landed), or none.
    pub(super) fn follow_pointing(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.pointing else { return };
        let page = (self.at()).filter(|f| self.open.is_some() && f.page);
        match page.map(|f| f.id.clone()) {
            Some(id) if id == p.frame => {}
            Some(id) => {
                if let Some(p) = &mut self.pointing {
                    p.frame = id;
                }
                self.read_parts(cx);
            }
            None => self.pointing = None,
        }
    }

    /// The part pointed at by name, and where it is on the board.
    fn part_area(&self) -> Option<(String, Area)> {
        let p = self.pointing.as_ref()?;
        let (part, f) = (p.part()?, self.frame(&p.frame)?);
        Some((part.name(), area_of(part, f)))
    }

    /// Esc: done with pointing. What's being changed goes on.
    pub fn leave_pointing(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.pointing.take() else {
            return;
        };
        match p.opened {
            true => self.close_frame(cx),
            false => {
                self.changed(cx);
                self.go(self.open_cam(), cx);
            }
        }
        cx.notify();
    }

    /// A key while parts are pointed at. False: not one of these.
    pub(super) fn pointing_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &ev.keystroke;
        if k.modifiers.modified() && !k.modifiers.function {
            return false;
        }
        let dir = match k.key.as_str() {
            "left" => Dir::Left,
            "right" => Dir::Right,
            "up" => Dir::Up,
            "down" => Dir::Down,
            "escape" => {
                self.leave_pointing(cx);
                return true;
            }
            "f" => {
                self.follow_agent(cx);
                return true;
            }
            "x" => {
                let job =
                    (self.pointed()).and_then(|(frame, part)| self.job_on_part(frame, part.n));
                match job.map(|j| j.id.clone()) {
                    Some(id) => self.stop_job(&id, cx),
                    None => self.say(t!("designs-nobody-on-part"), cx),
                }
                return true;
            }
            // On to what's to change in it.
            "enter" => {
                self.write(window, cx);
                return true;
            }
            "p" => {
                self.leave_pointing(cx);
                return true;
            }
            // What's archived is a page, never a part.
            "backspace" | "delete" => return true,
            _ => return false,
        };
        let Some(p) = &mut self.pointing else {
            return false;
        };
        let (frames, walk) = (p.frames(), p.walk.take());
        let to = p.part().map(|at| at.n.to_string());
        let to = to.and_then(|at| walk::step(&frames, &at, dir, walk));
        if let Some((to, walk)) = to {
            p.at = frames.iter().position(|f| f.id == to).unwrap_or(p.at);
            p.walk = Some(walk);
            self.at_part(cx);
        }
        true
    }

    /// Tab: the next part as the page reads, or the one before; false past either end.
    pub(super) fn next_part(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        let Some(p) = &mut self.pointing else {
            return false;
        };
        let to = if back {
            p.at.checked_sub(1)
        } else {
            Some(p.at + 1)
        };
        let there = p.parts.as_ref().map_or(0, Vec::len);
        let Some(to) = to.filter(|n| *n < there) else {
            return false;
        };
        (p.at, p.walk) = (to, None);
        self.at_part(cx);
        true
    }

    /// The part under the pointer is pointed at.
    pub(super) fn point_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(p) = &self.pointing else { return };
        let Some(f) = self.frame(&p.frame) else {
            return;
        };
        let x = self.cam.x + (at.x - self.corner.x).as_f32() / self.cam.z - f.x;
        let y = self.cam.y + (at.y - self.corner.y).as_f32() / self.cam.z - f.y;
        let in_it = |p: &Part| x >= p.x && x <= p.x + p.w && y >= p.y && y <= p.y + p.h;
        // The smallest of those there: what lies over a picture, not the picture.
        let hit = (p.parts.iter().flatten().enumerate())
            .filter(|(_, p)| in_it(p))
            .min_by(|(_, a), (_, b)| (a.w * a.h).total_cmp(&(b.w * b.h)))
            .map(|(n, _)| n);
        if let (Some(hit), Some(p)) = (hit, &mut self.pointing) {
            (p.at, p.walk) = (hit, None);
            // It's under the pointer: the view stays where it is.
            if let Some((name, _)) = self.part_area() {
                self.say(name, cx);
            }
            cx.notify();
        }
    }

    /// Change the part that's pointed at, and only that, as `words` say. False, once it's said
    /// why: nobody is at it.
    pub fn change_part(
        &mut self,
        words: String,
        with: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = &self.pointing else {
            return false;
        };
        let (part, frame) = (p.part().cloned(), p.frame.clone());
        let Some(part) = part else {
            self.tell(t!("designs-page-being-read"), cx);
            return false;
        };
        let words = words.trim().to_string();
        if words.is_empty() {
            return false;
        }
        if self.job_on_part(&frame, part.n).is_some() {
            let part = part::said(&part.name());
            self.tell(t!("designs-part-being-changed", part = part.shown()), cx);
            return false;
        }
        if self.job_on_page(&frame).is_some() {
            let name = self.frame_name(&frame);
            self.tell(t!("designs-worked-on-whole", screen = name), cx);
            return false;
        }
        let Some(on) = self.frame(&frame).map(|f| OnPart::new(f, &part)) else {
            return false;
        };
        let ask = Ask::Part {
            name: part.name(),
            size: (part.w, part.h),
            words,
        };
        self.begin(frame, ask, Some(on), with, cx);
        true
    }

    /// Who's at the part `n` of the page `frame`.
    pub(super) fn job_on_part(&self, frame: &str, n: usize) -> Option<&Job> {
        let at =
            |j: &&Job| j.frame == frame && j.on.as_ref().is_some_and(|o| o.n(frame) == Some(n));
        self.jobs.iter().find(at)
    }

    /// A line round the part that's pointed at, with its name over it, and round each that's
    /// being changed. What turns meanwhile is at the frame's label.
    pub(super) fn paint_parts(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let Some(p) = &self.pointing else { return };
        let Some(f) = self.frame(&p.frame) else {
            return;
        };
        let accent = crate::palette::working(cx);
        for (n, part) in p.parts.iter().flatten().enumerate() {
            let works = self.job_on_part(&p.frame, part.n).is_some();
            if n != p.at && !works {
                continue;
            }
            let place = self.on_screen(area_of(part, f), bounds).dilate(px(CLEAR));
            let ink = if n == p.at {
                accent
            } else {
                accent.opacity(0.55)
            };
            // On any page there is: the accent, inside a hairline of the board's own ground.
            let ring = |place: Bounds<Pixels>, wide: f32, ink: Hsla| {
                quad(
                    place,
                    px(CLEAR),
                    transparent_black(),
                    px(wide),
                    ink,
                    BorderStyle::Solid,
                )
            };
            let ground = cx.theme().background.opacity(0.7);
            window.paint_quad(ring(place.dilate(px(1.)), LINE + 2., ground));
            window.paint_quad(ring(place, LINE, ink));
        }
    }

    /// On the board, a box round each part that's being changed, with who's at it: the part that was
    /// pointed at, in the page it was in then. Where only the page is known, only that is said.
    pub(super) fn parts_at_work(&self, cx: &App) -> Vec<AnyElement> {
        if self.open.is_some() || self.fading.is_some() || self.choosing.is_some() {
            return vec![];
        }
        /// Smaller than this it's a speck, and its name would hide the page.
        const LEAST: f32 = 24.;
        let accent = crate::palette::working(cx);
        let pane = self.pane();
        let boxes = self.jobs.iter().filter_map(|job| {
            let f = self.frame(&job.frame)?;
            let spot = job.on.as_ref()?.spot(&f.id)?;
            let spot = Area {
                x: f.x + spot.x,
                y: f.y + spot.y,
                ..spot
            };
            let of = self.on_screen(Area::of(f), pane);
            // What of it is on the page: a part can reach past the page's foot.
            let at = self.on_screen(spot, pane).intersect(&of);
            if at.size.width < px(LEAST) || !at.intersects(&pane) {
                return None;
            }
            let who = (job.thread.as_ref())
                .and_then(|id| Some(self.workspace.read(cx).thread(id)?.agent.clone()));
            let ink = cx.theme().primary_foreground;
            let tag = who.map(|agent| {
                h_flex()
                    .absolute()
                    .left(px(-LINE))
                    .top(at.size.height)
                    .h(px(TAG))
                    .px(px(space::S))
                    .gap(px(space::XS))
                    .rounded_b(px(radius::TAG))
                    .bg(accent)
                    .text_size(to_rems(text::LABEL))
                    .font_medium()
                    .text_color(ink)
                    .child(crate::ui::agent_logo(&agent, px(12.), cx))
                    .child(job.agent.clone())
            });
            Some(
                div()
                    .id(ElementId::Name(
                        format!("designs-part-of-{}", job.id).into(),
                    ))
                    .test_support()
                    .absolute()
                    .left(at.left() - pane.left())
                    .top(at.top() - pane.top())
                    .w(at.size.width)
                    .h(at.size.height)
                    .border(px(LINE))
                    .border_color(accent)
                    .children(tag)
                    .into_any_element(),
            )
        });
        boxes.collect()
    }

    /// The part of the job `id` is in the page: the frame is that page from now on, as a step of
    /// its own to undo.
    fn part_came(&mut self, id: &str, n: usize, more: isize, came: &Came, cx: &mut Context<Self>) {
        let Some(job) = self.job(id) else { return };
        let (dir, was) = (job.board.clone(), job.frame.clone());
        for other in self.jobs.iter_mut().filter(|j| j.frame == was) {
            if let Some(on) = &mut other.on {
                on.moved((&was, &came.id), n, more);
            }
        }
        if self.kept.as_ref().is_some_and(|k| k.dir == dir) {
            self.step(Some(super::work::asked(id)));
        }
        self.page_came(id, came, cx);
        if self.pointing.as_ref().is_some_and(|p| p.frame == came.id) {
            self.read_parts(cx);
        }
    }
}

fn area_of(part: &Part, f: &Frame) -> Area {
    Area {
        x: f.x + part.x,
        y: f.y + part.y - part.over[0],
        w: part.w,
        h: part.over[0] + part.h + part.over[1],
    }
}

/// The page of the frame `id`, with its elements numbered.
fn numbered(dir: &Path, id: &str) -> anyhow::Result<Files> {
    let files = Files::kept(dir, id)?;
    let html = part::number(&files.html()).into_bytes();
    Ok(files.with(ENTRY, html))
}

/// What became of a new part.
enum Put {
    /// It's in the page, which is kept: the part's number, and how many elements it has more.
    In(Came, usize, isize),
    /// Why not, and how the page came out, if it was tried.
    Refused(Vec<String>, Option<image::RgbaImage>),
    /// The page is another one by now.
    Again,
}

/// What the agent wrote for the part, read whole or not at all.
fn new_part(folder: &Path) -> Result<(String, String), String> {
    let read = |name: &str| -> Result<Option<String>, String> {
        let path = folder.join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(m) if !m.is_file() || m.len() > part::CAP => Err(format!("{name} can’t be read.")),
            Ok(_) => {
                (std::fs::read_to_string(&path).map(Some)).map_err(|e| format!("{name}: {e}."))
            }
            Err(_) => Ok(None),
        }
    };
    let html = read(part::NEW)?.ok_or(format!("{} is missing.", part::NEW))?;
    // Without new rules it keeps those it has: they were in its folder to be kept or changed.
    let css = match read(part::NEW_CSS)? {
        Some(css) => css,
        None => read(part::PART_CSS)?.unwrap_or_default(),
    };
    Ok((html, css))
}

/// Put what's in `folder` in the place of the part `was`, in the page as it is now, and see that
/// nothing else on it is different. Only then is it kept.
async fn put(
    this: &WeakEntity<DesignsView>,
    id: &str,
    (was, folder, board): (&Piece, &Path, &Path),
    workspace: &Entity<crate::workspace::Workspace>,
    cx: &mut AsyncApp,
) -> Result<Put, Why> {
    let now = |cx: &mut AsyncApp| {
        this.update(cx, |this, _| {
            let job = this.jobs.iter().find(|j| j.id == id)?;
            Some((job.frame.clone(), job.on.as_ref()?.n(&job.frame)?))
        })
        .map_err(|_| trek_closed())?
        .ok_or_else(was_stopped)
    };
    let (frame, n) = now(cx)?;
    let read = cx.background_spawn({
        let (board, frame) = (board.to_path_buf(), frame.clone());
        let (folder, was, key) = (
            folder.to_path_buf(),
            was.clone(),
            id[id.len() - 10..].to_string(),
        );
        async move {
            let files = Files::kept(&board, &frame).map_err(|e| said_by(&e))?;
            let html = files.html();
            let piece = Piece::of(&html, n).filter(|p| p.html == was.html);
            let piece = piece.ok_or_else(|| Why::of(Fault::PartGone))?;
            let (new, css) = match new_part(&folder) {
                Ok(new) => new,
                Err(why) => return Ok(Err(vec![why])),
            };
            let wrong = part::wrong(&piece.html, &new, &css);
            if !wrong.is_empty() {
                return Ok(Err(wrong));
            }
            let (out, more) = part::put(&html, &piece, &new, &css, &key);
            let before = files.clone().with(ENTRY, part::number(&html).into_bytes());
            let after = files.with(ENTRY, out.into_bytes());
            let named = PartIs::Named(part::name_after(&piece, &key));
            Ok::<_, Why>(Ok((before, after, named, more)))
        }
    });
    let (before, after, named, more) = match read.await? {
        Ok(tried) => tried,
        Err(why) => return Ok(Put::Refused(why, None)),
    };
    let width = this
        .update(cx, |this, _| {
            let kept = this.kept.as_ref().filter(|k| k.dir == board)?;
            Some(kept.board.frame(&frame)?.w)
        })
        .map_err(|_| trek_closed())?;
    // Another board may be open by now: the page is as wide as it was pictured.
    let width = match width {
        Some(w) => w,
        None => {
            let kept = trek_core::designs::open(board).map_err(|e| said_by(&e))?;
            kept.board.frame(&frame).ok_or_else(off_board)?.w
        }
    };
    let window = live::window(workspace, cx)?;
    let size = (width, tall(width));
    let mut shots = vec![];
    for (files, is) in [(before, PartIs::Numbered(n)), (after, named)] {
        let files = Rc::new(files);
        let asks = Asks {
            said: Some(part::around_js(&is)),
            ..Asks::default()
        };
        let still = (live::still(files.clone(), size, asks, window, cx).await)
            .map_err(super::why::of_part)?;
        let around = still.said.as_deref().and_then(Around::read);
        shots.push((
            files,
            still.pixels,
            around.ok_or_else(|| Why::of(Fault::PartGone))?,
        ));
    }
    let (Some((after, new, there)), Some((_, old, stood))) = (shots.pop(), shots.pop()) else {
        return Err(said!("designs-cause-not-pictured").into());
    };
    let mut why = there.moved(&stood);
    let scale = new.width() as f32 / width;
    let look = cx.background_spawn(async move {
        fn shot(of: &image::RgbaImage) -> Shot<'_> {
            Shot {
                size: of.dimensions(),
                rgba: of.as_raw(),
            }
        }
        let off = part::outside(shot(&old), shot(&new), scale, [stood.ink(), there.ink()]);
        (part::differs(off, scale), new)
    });
    let (differs, new) = look.await;
    if why.is_empty() && differs {
        why.push("Something outside the part looks different than before.".into());
    }
    if !why.is_empty() {
        return Ok(Put::Refused(why, Some(new)));
    }
    let came = keep(Files::clone(&after), width, new, board.to_path_buf(), cx).await?;
    // Another part came while this one was looked at: it goes into that page.
    match now(cx)?.0 == frame {
        true => Ok(Put::In(came, n, more)),
        false => Ok(Put::Again),
    }
}

/// One part, from asking to landing.
pub(super) async fn drive(
    this: &WeakEntity<DesignsView>,
    id: &str,
    cx: &mut AsyncApp,
) -> Result<(), Why> {
    let gone = |_| trek_closed();
    let (workspace, board, frame, n, ask, style) = this
        .update(cx, |this, _| {
            let job = this.jobs.iter().find(|j| j.id == id)?;
            let n = job.on.as_ref()?.n(&job.frame)?;
            let of = (job.board.clone(), job.frame.clone(), n, job.ask.clone());
            let style = this.style.learned.clone();
            Some((this.workspace.clone(), of.0, of.1, of.2, of.3, style))
        })
        .map_err(gone)?
        .ok_or_else(off_board)?;
    let laid = cx.background_spawn({
        let (board, ask) = (board.clone(), ask.clone());
        async move {
            let html = Files::kept(&board, &frame)?.html();
            let Some(piece) = Piece::of(&html, n) else {
                return Ok(Err(Fault::PartGone));
            };
            if piece.weighs() as u64 > part::CAP {
                return Ok(Err(Fault::PartTooLarge));
            }
            let of = trek_core::paths::new_chat_dir()?;
            work::lay(&board, &frame, &of, &ask, style.as_ref())?;
            designs::put(&of, part::PART, piece.html.as_bytes())?;
            if !piece.css.is_empty() {
                designs::put(&of, part::PART_CSS, piece.css.as_bytes())?;
            }
            anyhow::Ok(Ok((of, piece)))
        }
    });
    let laid = laid.await.map_err(|e| said_by(&e))?;
    let (folder, piece) = laid.map_err(Why::of)?;
    let mut words = ask.words();
    let started = this.update(cx, |this, cx| this.start(id, &folder, &words, cx));
    let thread = started.map_err(gone)??;
    let mut sent = std::time::Instant::now();
    let mut tries = 0;
    loop {
        turn_over(this, id, &thread, sent, cx).await?;
        let at = (&piece, &*folder, &*board);
        let tried = loop {
            match put(this, id, at, &workspace, cx).await? {
                Put::Again => continue,
                tried => break tried,
            }
        };
        // More was said while it was being tried: what comes of that is what's put in.
        if this
            .read_with(cx, |this, cx| this.goes_on(&thread, cx))
            .map_err(gone)?
        {
            sent = std::time::Instant::now();
            continue;
        }
        let (why, picture) = match tried {
            Put::Again => continue,
            Put::Refused(why, picture) => (why, picture),
            Put::In(came, n, more) => {
                tracing::info!("designs: part {id} is in after {tries} more tries");
                return this
                    .update(cx, |this, cx| this.part_came(id, n, more, &came, cx))
                    .map_err(|_| trek_closed().into());
            }
        };
        tracing::info!("designs: part {id} doesn’t fit: {}", why.join(" "));
        if tries == REPAIRS {
            return Err(Why::said(Fault::NoFit, why.join(" ")));
        }
        tries += 1;
        let shown = picture.is_some();
        if let Some(picture) = picture {
            let of = folder.clone();
            let put = cx.background_spawn(async move {
                let mut png = std::io::Cursor::new(vec![]);
                picture.write_to(&mut png, image::ImageFormat::Png)?;
                designs::put(&of, work::PART_NOW, &png.into_inner())?;
                anyhow::Ok(())
            });
            put.await.map_err(|e| super::said_by(&e))?;
        }
        words = work::part_back(&why, shown);
        sent = std::time::Instant::now();
        this.update(cx, |this, cx| {
            (this.workspace).update(cx, |ws, cx| ws.send_to(&thread, words.clone(), vec![], cx))
        })
        .map_err(gone)?;
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, OnPart};

    #[test]
    fn a_part_is_found_again_after_others_were_changed() {
        let there = Area {
            x: 5.,
            y: 6.,
            w: 70.,
            h: 80.,
        };
        let mut on = OnPart {
            at: vec![("a".into(), 7)],
            spot: Some(("a".into(), there)),
        };
        assert_eq!(on.spot("a"), Some(there));
        assert_eq!(on.spot("b"), None, "in a later page it may be elsewhere");
        // One before it is two elements longer now, one after it changed too.
        on.moved(("a", "b"), 3, 2);
        on.moved(("b", "c"), 20, -4);
        assert_eq!(
            [on.n("a"), on.n("b"), on.n("c")],
            [Some(7), Some(9), Some(9)]
        );
        // The second was undone: it's on the page before, by the number it had there.
        assert_eq!(on.there(|id| id != "c"), Some("b"));
        on.moved(("b", "d"), 1, -1);
        assert_eq!(on.n("d"), Some(8));
        assert_eq!(on.there(|_| false), None);
    }
}
