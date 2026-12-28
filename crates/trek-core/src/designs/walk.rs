//! The arrow walk of a board: frames in, the next frame out.
//!
//! 1. **Level first.** Of the frames that way which are level with this one (they share at least
//!    a quarter of the shorter one's side), the nearest: the gap between the edges, plus twice how
//!    far the frame is off your lane.
//! 2. **Else diagonal.** The nearest that lies more that way than sideways, and failing that, one
//!    that lies wholly past this one's edge. Only when nothing does: stay.
//! 3. **The lane.** Walking left and right keeps the height you started at, up and down the
//!    column. So a tall frame between two rows hands you on to the row you came from. It starts
//!    in the middle of a page's first screenful, and whatever begins where that page does is on
//!    it: a button brought in beside a page is in its row, however small.
//! 4. **The way back.** The opposite arrow goes back to the frame you came from, step by step,
//!    for as long as you only walk. A click, a jump or a moved frame starts afresh.

use super::Frame;
use std::collections::HashMap;

/// How much of the shorter one's side two frames share to be level.
const LEVEL: f32 = 0.25;
/// What a point off your lane costs against a point of gap.
const OFF_LANE: f32 = 2.;
/// A page longer than this is seen from its top.
const SCREENFUL: f32 = 900.;
/// The most steps that can be retraced.
const TRAIL: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Left, Dir::Right, Dir::Up, Dir::Down];

    pub fn back(self) -> Dir {
        match self {
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
        }
    }

    fn flat(self) -> bool {
        matches!(self, Dir::Left | Dir::Right)
    }
}

/// Where a walk is: the frame it's at, the lane it keeps, and the way it came.
#[derive(Debug, Clone, PartialEq)]
pub struct Walk {
    at: String,
    lane: Lane,
    trail: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq)]
struct Step {
    dir: Dir,
    from: String,
    lane: Lane,
}

/// The column and the height a walk keeps, and the left and top edges of where it took them.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lane {
    x: f32,
    y: f32,
    left: f32,
    top: f32,
}

impl Lane {
    fn of(f: &Frame) -> Lane {
        Lane {
            x: f.x + f.w / 2.,
            y: f.y + f.h.min(SCREENFUL) / 2.,
            left: f.x,
            top: f.y,
        }
    }
}

/// A frame as the walk sees it: `a` runs the way the arrow points, `c` across it.
struct Seen {
    a0: f32,
    a1: f32,
    c0: f32,
    c1: f32,
}

fn seen(f: &Frame, dir: Dir) -> Seen {
    let (x0, x1, y0, y1) = (f.x, f.x + f.w, f.y, f.y + f.h);
    let (a0, a1, c0, c1) = match dir {
        Dir::Right => (x0, x1, y0, y1),
        Dir::Left => (-x1, -x0, y0, y1),
        Dir::Down => (y0, y1, x0, x1),
        Dir::Up => (-y1, -y0, x0, x1),
    };
    Seen { a0, a1, c0, c1 }
}

fn mid(f: &Frame) -> (f32, f32) {
    (f.x + f.w / 2., f.y + f.h / 2.)
}

/// The frame an arrow goes to from `here`, on `lane`.
fn pick<'a>(frames: &'a [Frame], here: &Frame, dir: Dir, lane: Lane) -> Option<&'a Frame> {
    let h = seen(here, dir);
    let (lane, edge) = match dir.flat() {
        true => (lane.y, lane.top),
        false => (lane.x, lane.left),
    };
    let (along_mid, across_mid) = ((h.a0 + h.a1) / 2., (h.c0 + h.c1) / 2.);
    let mut best: Option<(&Frame, [f32; 5])> = None;
    for f in frames.iter().filter(|f| f.id != here.id) {
        let s = seen(f, dir);
        let along = (s.a0 + s.a1) / 2. - along_mid;
        if along <= 0.5 {
            continue;
        }
        let shared = h.c1.min(s.c1) - h.c0.max(s.c0);
        let level = shared >= LEVEL * (h.c1 - h.c0).min(s.c1 - s.c0);
        let across = ((s.c0 + s.c1) / 2. - across_mid).abs();
        if !level && along < across && s.a0 < h.a1 {
            continue;
        }
        let off = match (s.c0 - edge).abs() <= 1. {
            true => 0.,
            false => (s.c0 - lane).max(lane - s.c1).max(0.),
        };
        let rank = match (level, along >= across) {
            (true, _) => 0.,
            (false, true) => 1.,
            (false, false) => 2.,
        };
        let cost = (s.a0 - h.a1).max(0.) + OFF_LANE * off;
        let r = [rank, cost, across, s.c0, s.a0];
        if best.as_ref().is_none_or(|(_, b)| less(&r, b)) {
            best = Some((f, r));
        }
    }
    best.map(|(f, _)| f)
}

fn less(p: &[f32; 5], q: &[f32; 5]) -> bool {
    p.iter()
        .zip(q)
        .find(|(p, q)| (*p - *q).abs() > 1e-3)
        .is_some_and(|(p, q)| p < q)
}

/// One arrow from the frame `id`: the frame it goes to and the walk so far, or `None` to stay.
/// `walk` is what the last step returned, if nothing but walking happened since.
pub fn step(frames: &[Frame], id: &str, dir: Dir, walk: Option<Walk>) -> Option<(String, Walk)> {
    let by = |id: &str| frames.iter().find(|f| f.id == id);
    let here = by(id)?;
    let mut walk = walk.filter(|w| w.at == id).unwrap_or_else(|| Walk {
        at: id.to_string(),
        lane: Lane::of(here),
        trail: vec![],
    });
    if let Some(last) = walk.trail.last()
        && last.dir == dir.back()
        && by(&last.from).is_some()
    {
        let last = walk.trail.pop()?;
        walk.at = last.from.clone();
        walk.lane = last.lane;
        return Some((last.from, walk));
    }
    let to = pick(frames, here, dir, walk.lane)?;
    // Along the way the lane goes to the new frame; across it stays, pulled inside if need be.
    let keep = |v: f32, lo: f32, len: f32| v.max(lo).min(lo + len);
    let (was, own) = (walk.lane, Lane::of(to));
    let lane = if dir.flat() {
        Lane {
            y: keep(was.y, to.y, to.h),
            top: was.top,
            ..own
        }
    } else {
        Lane {
            x: keep(was.x, to.x, to.w),
            left: was.left,
            ..own
        }
    };
    walk.trail.push(Step {
        dir,
        from: id.to_string(),
        lane: walk.lane,
    });
    if walk.trail.len() > TRAIL {
        walk.trail.remove(0);
    }
    walk.lane = lane;
    walk.at = to.id.clone();
    Some((to.id.clone(), walk))
}

/// Where each arrow would go from `id`, for the labels of the frames one arrow away.
pub fn reachable(frames: &[Frame], id: &str, walk: Option<&Walk>) -> HashMap<String, Dir> {
    let mut to = HashMap::new();
    for dir in Dir::ALL {
        if let Some((there, _)) = step(frames, id, dir, walk.cloned()) {
            to.entry(there).or_insert(dir);
        }
    }
    to
}

/// Reading order (Tab): rows from the top, each left to right. A row is as tall as its shortest
/// frame, and holds the frames whose middle is in it, so a tall one leads the row it starts in.
pub fn reading(frames: &[Frame]) -> Vec<String> {
    let mut left: Vec<&Frame> = frames.iter().collect();
    left.sort_by(|p, q| p.y.total_cmp(&q.y).then(p.x.total_cmp(&q.x)));
    let mut out = Vec::with_capacity(left.len());
    while let Some(&top) = left.first() {
        let (lo, mut hi) = (top.y, top.y + top.h);
        let mut row: Vec<&Frame>;
        loop {
            row = (left.iter().copied())
                .filter(|f| {
                    let middle = mid(f).1;
                    f.id == top.id
                        || (middle >= lo && middle <= hi)
                        || (f.y >= lo && f.y < lo + (hi - lo) / 2.)
                })
                .collect();
            let short = row.iter().map(|f| f.y + f.h).fold(f32::MAX, f32::min);
            if short >= hi {
                break;
            }
            hi = short;
        }
        row.sort_by(|p, q| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y)));
        left.retain(|f| !row.iter().any(|r| r.id == f.id));
        out.extend(row.into_iter().map(|f| f.id.clone()));
    }
    out
}

#[cfg(test)]
#[path = "walk_tests.rs"]
mod tests;
