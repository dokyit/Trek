//! Check tracks on the branch graph. The chip tooltip groups shards of the same job.
//! Each individual job still has a mark and an accessible name in the card.
//!
//! A skipped check counts nowhere: it was never going to run here, so it's neither passed nor
//! left. A cancelled one does count, as it never said the change is fine. The phones count the same
//! (`RemoteCard.checksCounted`).

use super::{Card, Check, CheckState, Hues, Ink, Kind, Phase, ring_spinner};
use crate::scale::{space, text};
use crate::ui::KeyboardReachable as _;
use gpui_kit::component::{Icon, IconName, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

/// A pull request's checks by where they stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub passed: usize,
    pub failed: usize,
    pub running: usize,
    pub waiting: usize,
    pub cancelled: usize,
    pub skipped: usize,
}

impl Tally {
    pub fn of(checks: &[Check]) -> Self {
        let mut tally = Tally::default();
        for check in checks {
            *match (check.state, check.cancelled) {
                (CheckState::Pass, _) => &mut tally.passed,
                (CheckState::Fail, _) => &mut tally.failed,
                (CheckState::Running, _) => &mut tally.running,
                (CheckState::Queued, _) => &mut tally.waiting,
                (CheckState::Skipped, true) => &mut tally.cancelled,
                (CheckState::Skipped, false) => &mut tally.skipped,
            } += 1;
        }
        tally
    }

    /// Those that count: all but the skipped.
    pub fn total(&self) -> usize {
        self.passed + self.failed + self.running + self.waiting + self.cancelled
    }

    /// Those not over yet.
    pub fn left(&self) -> usize {
        self.running + self.waiting
    }
}

/// A check's name in two: what it is, and the first thing its brackets say that isn't which part
/// of it this is. "Test (macOS, app 1/3)" is a "Test" on "macOS"; "Test (2)" is just a "Test".
fn read_name(name: &str) -> (&str, Option<&str>) {
    let part = |s: &str| {
        let last = s.rsplit(' ').next().unwrap_or(s);
        let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
        number(s)
            || last
                .split_once('/')
                .is_some_and(|(a, b)| number(a) && number(b))
    };
    let name = name.trim();
    let whole = match name.rsplit_once(' ') {
        Some((head, last)) if last.contains('/') && part(last) => head.trim_end(),
        _ => name,
    };
    let Some((head, inside)) = whole
        .strip_suffix(')')
        .and_then(|rest| rest.split_once('('))
        .filter(|(head, _)| !head.trim().is_empty())
    else {
        return (whole, None);
    };
    let first = inside.split(',').map(str::trim).find(|s| !part(s));
    (head.trim_end(), first.filter(|s| !s.is_empty()))
}

/// `names` with those that are parts of one thing told together, the largest first. The parts of
/// one system's tests are ("Test (macOS)", 3); one check on each of three systems is ("Live", 3).
/// One alone keeps its name, less the brackets when nothing in `all` could be mistaken for it.
fn grouped(names: &[&str], all: &[&str]) -> Vec<(String, usize)> {
    // By what it is, then by its system, each in the order they came.
    type Systems<'a> = Vec<(Option<&'a str>, Vec<&'a str>)>;
    let mut heads: Vec<(&str, Systems)> = vec![];
    for name in names {
        let (head, system) = read_name(name);
        let ix = heads.iter().position(|(h, _)| *h == head);
        let ix = ix.unwrap_or_else(|| {
            heads.push((head, vec![]));
            heads.len() - 1
        });
        let systems = &mut heads[ix].1;
        match systems.iter_mut().find(|(s, _)| *s == system) {
            Some((_, of)) => of.push(name),
            None => systems.push((system, vec![name])),
        }
    }
    let mut out: Vec<(String, usize)> = vec![];
    for (head, systems) in heads {
        if systems.len() > 1 && systems.iter().all(|(_, of)| of.len() == 1) {
            out.push((head.to_string(), systems.len()));
            continue;
        }
        for (system, of) in systems {
            let label = match (of.as_slice(), system) {
                ([one], _) => {
                    let alone = all.iter().filter(|n| read_name(n).0 == head).count() <= 1;
                    if alone { head } else { *one }.to_string()
                }
                (_, Some(system)) => format!("{head} ({system})"),
                (_, None) => head.to_string(),
            };
            out.push((label, of.len()));
        }
    }
    // Stable: those of one size stay in the order they came.
    out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    out
}

/// "Test (macOS) 3, Live 3, iPhone app", at most `most` of them and then "+4 more".
fn list(groups: &[(String, usize)], most: usize) -> String {
    let mut words: Vec<String> = groups
        .iter()
        .take(most)
        .map(|(name, n)| match n {
            1 => name.clone(),
            n => format!("{name}\u{a0}{n}"),
        })
        .collect();
    let more: usize = groups.iter().skip(most).map(|(_, n)| n).sum();
    if more > 0 {
        words.push(t!("pr-files-more", count = more));
    }
    words.join(", ")
}

/// What's still to come: "Still running: Test (macOS) 3, Live 3, iPhone app · 2 waiting".
/// `None` once everything is over.
fn still(card: &Card, most: usize) -> Option<String> {
    let all: Vec<&str> = card.checks.iter().map(|c| c.name.as_str()).collect();
    let of = |state: CheckState| -> Vec<&str> {
        (card.checks.iter())
            .filter(|c| c.state == state)
            .map(|c| c.name.as_str())
            .collect()
    };
    let (running, waiting) = (of(CheckState::Running), of(CheckState::Queued));
    let named = |names: &[&str]| list(&grouped(names, &all), most);
    match (running.len(), waiting.len()) {
        (0, 0) => None,
        (0, _) => Some(t!("pr-still-waiting", checks = named(&waiting))),
        (_, 0) => Some(t!("pr-still-running", checks = named(&running))),
        (_, n) => Some(t!(
            "pr-still-running-and-waiting",
            checks = named(&running),
            count = n
        )),
    }
}

/// "clippy failed", "clippy and 2 more failed".
fn failure(card: &Card) -> Option<String> {
    let failing = super::failing(card);
    let first = failing.first()?;
    Some(t!(
        "ci-check-failed",
        check = first,
        more = failing.len() - 1
    ))
}

/// Under the pointer on the composer's chip while checks run: what failed, and what still runs.
pub(super) fn tip(card: &Card) -> Option<String> {
    if card.kind != Kind::Pr || card.phase != Phase::Checking {
        return None;
    }
    let still = still(card, usize::MAX)?;
    Some(match failure(card) {
        Some(failed) => format!("{failed}\n{still}"),
        None => still,
    })
}

/// The card's list of checks: whether it's unfolded, and what folds it.
pub struct Fold {
    pub open: bool,
    pub passed: bool,
    pub toggle_passed: std::rc::Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
    pub toggle: std::rc::Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
}

/// Keep a finished card at its usual height, even above a terminal in a split pane.
/// Its count opens the same platform lanes as the active card.
pub(super) fn finished(ix: usize, card: &Card, fold: &Fold, ink: &Ink, cx: &App) -> AnyElement {
    let tally = Tally::of(&card.checks);
    let count = t!(
        "pr-checks-passed-of",
        passed = tally.passed,
        count = tally.total()
    );
    let toggle = fold.toggle.clone();
    h_flex()
        .id(("pr-finished", ix))
        .keyboard_reachable(cx)
        .aria_label(count.clone())
        .aria_expanded(fold.open)
        .cursor_pointer()
        .hover(|s| s.text_color(ink.fg))
        .gap(px(4.))
        .flex_none()
        .child(count)
        .child(
            Icon::new(if fold.open {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            })
            .xsmall(),
        )
        .on_click(move |event, window, cx| toggle(event, window, cx))
        .test_support()
        .into_any_element()
}

/// Horizontal tracks share the branch graph's merge point. Positions belong to
/// the layout so the painted rails and accessible text always move together.
#[derive(Default)]
pub(super) struct Tracks {
    lanes: Vec<Lane>,
    pub height: f32,
}

struct Lane {
    name: String,
    y: f32,
    checks: Vec<usize>,
    names: Vec<(usize, f32)>,
}

impl Lane {
    // An entirely skipped lane is quiet, but has earned no success tick.
    fn has_pass(&self, card: &Card) -> bool {
        self.checks
            .iter()
            .any(|&i| card.checks[i].state == CheckState::Pass)
    }
}

fn platform(name: &str) -> usize {
    let lower = name.to_lowercase();
    let words = lower
        .split(|c: char| !c.is_alphanumeric())
        .collect::<Vec<_>>();
    for (i, aliases) in [
        &["ios", "iphone", "ipad", "android"][..],
        &["macos", "mac", "darwin", "osx"],
        &["windows", "win", "win32", "win64"],
        &["linux", "ubuntu", "debian", "fedora"],
    ]
    .iter()
    .enumerate()
    {
        if aliases.iter().any(|a| words.contains(a)) {
            return [3, 0, 1, 2][i];
        }
    }
    4
}

impl Tracks {
    pub(super) fn new(card: &Card, fold: Option<&Fold>) -> Self {
        let mut tracks = Self::default();
        let open = fold.is_some_and(|f| f.open);
        let finished = matches!(card.phase, Phase::Ready | Phase::Merging | Phase::Merged);
        if card.kind != Kind::Pr
            || !(matches!(card.phase, Phase::Checking | Phase::Open) || finished && open)
            || Tally::of(&card.checks).total() == 0
        {
            return tracks;
        }
        let show_done = open
            && (finished || fold.is_some_and(|f| f.passed) || Tally::of(&card.checks).left() == 0);
        let mut groups: [Vec<usize>; 5] = Default::default();
        for (i, c) in card.checks.iter().enumerate() {
            groups[platform(&c.name)].push(i);
        }
        // First track below the branch label. Reserve a separate line for
        // each named check, including when the transcript remeasures a fold.
        let mut y = 126.;
        for (index, mut checks) in groups.into_iter().enumerate() {
            if checks.is_empty() {
                continue;
            }
            let name = match index {
                0 => "macOS".into(),
                1 => "Windows".into(),
                2 => "Linux".into(),
                3 => {
                    let android = checks
                        .iter()
                        .filter(|&&i| card.checks[i].name.to_lowercase().contains("android"))
                        .count();
                    if android == 0 {
                        "iPhone"
                    } else if android == checks.len() {
                        "Android"
                    } else {
                        "Mobile"
                    }
                    .into()
                }
                _ => t!("viz-lane-other"),
            };
            let state = |i: &usize| Group::of(&card.checks[*i]);
            checks.sort_by_key(|i| match state(i) {
                Group::Skipped => 0,
                Group::Passed => 1,
                Group::Waiting => 2,
                Group::Running => 3,
                Group::Cancelled => 4,
                Group::Failed => 5,
            });
            let top = y;
            y += 18. * (checks.len().div_ceil(14) - 1) as f32;
            let mut names = vec![];
            for group in Group::ALL {
                let show = match group {
                    Group::Failed | Group::Cancelled => true,
                    Group::Running | Group::Waiting => open || card.checks.len() == 1,
                    Group::Passed | Group::Skipped => show_done,
                };
                if show {
                    for &i in checks.iter().filter(|i| state(i) == group) {
                        y += 21.;
                        names.push((i, y));
                    }
                }
            }
            tracks.lanes.push(Lane {
                name,
                y: top,
                checks,
                names,
            });
            y += 27.;
        }
        tracks.height = y - 6.;
        tracks
    }

    pub(super) fn draw(
        &self,
        card: &Card,
        w: f32,
        hue: &Hues,
        ink: &Ink,
        dark: bool,
    ) -> Vec<super::Prim> {
        use super::{Align, Glyph, LabelKind, Prim, Stroke, label, styled};
        let mut p = vec![];
        let end = (w - 42., 42.);
        // Keep the live end aligned across platforms, leaving room for the
        // curves even in the narrowest pane.
        let right = (w - 110.).max(w * 0.69);
        let start = 100_f32.min(right - 12.);
        for lane in &self.lanes {
            let done = lane
                .checks
                .iter()
                .all(|&i| matches!(Group::of(&card.checks[i]), Group::Passed | Group::Skipped));
            let color = if done {
                ink.merge_in
            } else if dark {
                hue.blue.mark.opacity(0.56)
            } else {
                hue.blue.lane()
            };
            p.push(styled(
                label(&lane.name, 25., lane.y - 7.5, Align::Left, LabelKind::Lane),
                ink.mono,
                ink.lane_pill,
                None,
            ));
            for (row, part) in lane.checks.chunks(14).enumerate() {
                let y = lane.y + 18. * row as f32;
                p.push(Prim::Line {
                    a: (start, y),
                    b: (right, y),
                    stroke: Stroke::Solid,
                    color,
                    width: 1.5,
                    t: 1.,
                });
                p.push(Prim::Curve {
                    a: (right, y),
                    b: end,
                    stroke: Stroke::Solid,
                    color,
                    width: 1.5,
                    t: 1.,
                });
                let pitch = ((right - start - 12.) / (part.len().saturating_sub(1).max(1) as f32))
                    .clamp(2., 22.);
                let r = (pitch * 0.34).clamp(1., 5.);
                for (offset, &i) in part.iter().rev().enumerate() {
                    let at = (right - 12. - pitch * offset as f32, y);
                    let group = Group::of(&card.checks[i]);
                    match group {
                        Group::Passed => p.push(Prim::Dot {
                            at,
                            r: r.min(3.4),
                            color: ink.muted,
                        }),
                        Group::Running => {
                            p.push(Prim::Dot {
                                at,
                                r,
                                color: ink.surface,
                            });
                            p.push(Prim::Spinner {
                                at,
                                r,
                                color: hue.blue.mark,
                            });
                        }
                        Group::Failed => {
                            p.push(Prim::Ring {
                                at,
                                r: r + 1.,
                                color: hue.red.mark,
                                dashed: false,
                            });
                            p.push(Prim::Dot {
                                at,
                                r: 1.5,
                                color: hue.red.mark,
                            });
                        }
                        Group::Skipped => {
                            p.push(Prim::Dot {
                                at,
                                r,
                                color: ink.surface,
                            });
                            let half = r * 0.75;
                            p.push(Prim::Line {
                                a: (at.0 - half, y),
                                b: (at.0 + half, y),
                                stroke: Stroke::Solid,
                                color: ink.muted,
                                width: 2.,
                                t: 1.,
                            });
                        }
                        _ => p.push(Prim::Ring {
                            at,
                            r: r.min(3.8),
                            color: ink.muted,
                            dashed: group != Group::Waiting,
                        }),
                    }
                }
                if done && row == 0 && lane.has_pass(card) {
                    p.push(Prim::Node {
                        at: (right + 4., y),
                        r: 6.,
                        color: hue.green.mark,
                        glyph: Some(Glyph::Check),
                    });
                }
            }
        }
        p
    }

    pub(super) fn overlay(
        &self,
        ix: usize,
        card: &Card,
        fold: Option<&Fold>,
        hue: &Hues,
        ink: &Ink,
        cx: &App,
    ) -> Option<AnyElement> {
        if self.lanes.is_empty() {
            return None;
        }
        let tally = Tally::of(&card.checks);
        let count = t!(
            "pr-checks-passed-of",
            passed = tally.passed,
            count = tally.total()
        );
        let spoken = card
            .checks
            .iter()
            .map(|c| format!("{}, {}", c.name, Group::of(c).label()))
            .collect::<Vec<_>>()
            .join(". ");
        let remaining = if tally.left() > 0 {
            t!("pr-checks-left", count = tally.left())
        } else {
            String::new()
        };
        let mut layer = div()
            .id(("pr-checks", ix))
            .absolute()
            .inset_0()
            .aria_label(format!("{remaining} {count}. {spoken}"))
            .when_some(fold, |el, f| {
                let toggle = f.toggle.clone();
                el.keyboard_reachable(cx)
                    .aria_expanded(f.open)
                    .cursor_pointer()
                    .on_click(move |e, w, cx| toggle(e, w, cx))
            });
        if card.phase == Phase::Checking && tally.left() > 0 {
            layer = layer.child(
                div()
                    .absolute()
                    .right(px(31.))
                    .top(px(9.))
                    .text_size(px(text::DISPLAY_S))
                    .line_height(px(24.))
                    .font_semibold()
                    .text_color(ink.fg)
                    .child(remaining),
            );
        }
        for lane in &self.lanes {
            for &(i, y) in &lane.names {
                let c = &card.checks[i];
                let group = Group::of(c);
                let name = match group {
                    Group::Failed => t!("ci-check-failed", check = c.name.clone(), more = 0),
                    Group::Skipped | Group::Cancelled | Group::Waiting => {
                        format!("{} · {}", c.name, group.label())
                    }
                    _ => c.name.clone(),
                };
                layer = layer.child(
                    h_flex()
                        .absolute()
                        .left(px(32.))
                        .right(px(94.))
                        .top(px(y - 10.))
                        .h(px(20.))
                        .gap(px(space::M))
                        .text_size(px(text::BODY))
                        .text_color(match group {
                            Group::Failed => hue.red.text,
                            Group::Running => ink.fg,
                            _ => ink.muted,
                        })
                        .child(
                            h_flex()
                                .w(px(12.))
                                .flex_none()
                                .justify_center()
                                .child(group.mark(hue, ink, cx)),
                        )
                        .child(
                            crate::ui::cut_text(
                                SharedString::from(format!("pr-check-{ix}-{i}")),
                                name,
                            )
                            .test_support()
                            .aria_label(format!("{}, {}", c.name, group.label()))
                            .flex_1(),
                        ),
                );
            }
        }
        Some(layer.test_support().into_any_element())
    }
}

pub(super) fn section(
    ix: usize,
    card: &Card,
    fold: Option<&Fold>,
    ink: &Ink,
    cx: &App,
) -> Option<AnyElement> {
    let f = fold?;
    let tally = Tally::of(&card.checks);
    if card.kind != Kind::Pr
        || !matches!(card.phase, Phase::Checking | Phase::Open)
        || tally.total() == 0
    {
        return None;
    }
    let count = t!(
        "pr-checks-passed-of",
        passed = tally.passed,
        count = tally.total()
    );
    let mut counts = vec![count];
    if !f.open && card.checks.len() > 1 {
        if tally.running > 0 {
            counts.push(t!("pr-checks-running-count", count = tally.running));
        }
        if tally.waiting > 0 {
            counts.push(t!("pr-checks-waiting-count", count = tally.waiting));
        }
    }
    if tally.skipped > 0 {
        counts.push(t!("pr-checks-skipped-count", count = tally.skipped));
    }
    let count = counts.join(" · ");
    let more = f.open && tally.left() > 0 && tally.passed + tally.skipped > 0;
    let toggle = if more {
        f.toggle_passed.clone()
    } else {
        f.toggle.clone()
    };
    let fg = ink.fg;
    let expanded = if more { f.passed } else { f.open };
    Some(
        h_flex()
            .px(px(space::XXL))
            .pb(px(space::L))
            .justify_between()
            .flex_wrap()
            .gap(px(6.))
            .child(
                h_flex()
                    .id(("pr-passed", ix))
                    .keyboard_reachable(cx)
                    .aria_label(count.clone())
                    .aria_expanded(expanded)
                    .cursor_pointer()
                    .gap(px(space::S))
                    .text_size(px(text::BODY))
                    .text_color(ink.muted)
                    .hover(move |el| el.text_color(fg))
                    .child(
                        Icon::new(if expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall(),
                    )
                    .child(count)
                    .on_click(move |e, w, cx| toggle(e, w, cx))
                    .test_support(),
            )
            .when(more, |row| {
                let toggle = f.toggle.clone();
                row.child(
                    h_flex()
                        .id(("pr-fold", ix))
                        .keyboard_reachable(cx)
                        .aria_label(t!("artifact-hide-details"))
                        .aria_expanded(true)
                        .cursor_pointer()
                        .text_color(ink.muted)
                        .text_size(px(text::BODY))
                        .child(t!("artifact-hide-details"))
                        .on_click(move |e, w, cx| toggle(e, w, cx))
                        .test_support(),
                )
            })
            .into_any_element(),
    )
}
/// Where a check in the unfolded list stands. What went wrong first, what's done last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Failed,
    Running,
    Waiting,
    Cancelled,
    Passed,
    Skipped,
}

impl Group {
    const ALL: [Group; 6] = [
        Group::Failed,
        Group::Running,
        Group::Waiting,
        Group::Cancelled,
        Group::Passed,
        Group::Skipped,
    ];

    fn of(check: &Check) -> Self {
        match check.state {
            CheckState::Fail => Group::Failed,
            CheckState::Running => Group::Running,
            CheckState::Queued => Group::Waiting,
            CheckState::Pass => Group::Passed,
            CheckState::Skipped if check.cancelled => Group::Cancelled,
            CheckState::Skipped => Group::Skipped,
        }
    }

    fn label(self) -> String {
        match self {
            Group::Failed => t!("pr-failed"),
            Group::Running => t!("task-running"),
            Group::Waiting => t!("sidebar-waiting"),
            Group::Cancelled => t!("pr-cancelled"),
            Group::Passed => t!("pr-passed"),
            Group::Skipped => t!("pr-check-skipped"),
        }
    }

    fn mark(self, hue: &Hues, ink: &Ink, cx: &App) -> AnyElement {
        let icon = |icon: Icon, color: Hsla| icon.size(px(12.)).text_color(color);
        let ring = |color: Hsla| {
            div()
                .size(px(8.))
                .rounded_full()
                .border_2()
                .border_color(color)
        };
        match self {
            // Red is a ring wherever it says something broke (docs/COLOUR.md).
            Group::Failed => ring(hue.red.mark).into_any_element(),
            Group::Running => ring_spinner(12., crate::palette::working(cx), cx),
            Group::Waiting => ring(ink.dot).border_1().into_any_element(),
            Group::Cancelled => {
                icon(Icon::new(crate::assets::Lucide::X), ink.muted).into_any_element()
            }
            Group::Passed => icon(Icon::new(IconName::Check), hue.green.text).into_any_element(),
            Group::Skipped => {
                icon(Icon::new(crate::assets::Lucide::Minus), ink.muted).into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::demo;
    use super::{Card, Check, CheckState, Kind, Phase, Tally, grouped, list, still, tip};

    #[test]
    fn platforms_keep_each_job_once_and_open_failures_first() {
        let c = demo("checks-failed");
        let tracks = super::Tracks::new(&c, None);
        assert_eq!(tracks.lanes.len(), 5);
        let mut indices: Vec<_> = tracks
            .lanes
            .iter()
            .flat_map(|l| l.checks.iter().copied())
            .collect();
        indices.sort_unstable();
        assert_eq!(indices, (0..40).collect::<Vec<_>>());
        assert_eq!(tracks.lanes[1].names.len(), 1);
        assert_eq!(c.checks[tracks.lanes[1].names[0].0].state, CheckState::Fail);
        assert_eq!(super::platform("iPhone app (macOS)"), 3);
        assert_eq!(super::platform("Darwin"), 0);
    }

    #[test]
    fn a_skipped_platform_has_no_success_tick() {
        let mut card = checking(vec![
            check("Android", CheckState::Skipped),
            check("Linux", CheckState::Running),
        ]);
        let tracks = super::Tracks::new(&card, None);
        let mobile = &tracks.lanes[1];
        assert!(!mobile.has_pass(&card));
        card.checks[0].state = CheckState::Pass;
        assert!(mobile.has_pass(&card));
    }

    fn check(name: &str, state: CheckState) -> Check {
        Check {
            name: name.into(),
            state,
            cancelled: false,
        }
    }

    fn checking(checks: Vec<Check>) -> Card {
        Card {
            kind: Kind::Pr,
            number: Some(596),
            phase: Phase::Checking,
            checks,
            ..Default::default()
        }
    }

    #[test]
    fn expanded_tracks_name_the_active_jobs_before_the_quiet_ones() {
        let card = demo("checks-running");
        let mut fold = super::Fold {
            open: true,
            passed: false,
            toggle: std::rc::Rc::new(|_, _, _| {}),
            toggle_passed: std::rc::Rc::new(|_, _, _| {}),
        };
        let active = super::Tracks::new(&card, Some(&fold));
        assert_eq!(active.lanes.iter().map(|l| l.names.len()).sum::<usize>(), 9);
        fold.passed = true;
        let all = super::Tracks::new(&card, Some(&fold));
        assert_eq!(all.lanes.iter().map(|l| l.names.len()).sum::<usize>(), 40);
        for lane in all.lanes {
            assert!(lane.names.windows(2).all(|w| w[0].1 < w[1].1));
        }
        assert_eq!(
            super::Tracks::new(&demo("checks-five"), None).lanes.len(),
            5
        );
        assert_eq!(super::Tracks::new(&demo("checks-one"), None).lanes.len(), 1);
    }

    #[test]
    fn skipped_checks_count_nowhere_and_cancelled_ones_do() {
        let mut cancelled = check("f", CheckState::Skipped);
        cancelled.cancelled = true;
        let all = [
            check("a", CheckState::Pass),
            check("b", CheckState::Fail),
            check("c", CheckState::Running),
            check("d", CheckState::Queued),
            check("e", CheckState::Skipped),
            cancelled,
        ];
        let tally = Tally::of(&all);
        assert_eq!((tally.total(), tally.left(), tally.skipped), (5, 2, 1));
        assert_eq!((tally.passed, tally.failed, tally.cancelled), (1, 1, 1));
        assert_eq!((Tally::of(&[]).total(), Tally::of(&[]).left()), (0, 0));
        let forty = Tally::of(&demo("checks-running").checks);
        assert_eq!((forty.passed, forty.left(), forty.total()), (29, 9, 38));
        assert_eq!(forty.skipped, 2);
    }

    #[test]
    fn parts_of_one_thing_are_named_once() {
        let all: Vec<String> = (demo("checks-running").checks.into_iter())
            .map(|c| c.name)
            .collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let told = |names: &[&str]| list(&grouped(names, &all), usize::MAX).replace('\u{a0}', " ");
        assert_eq!(
            told(&[
                "iPhone app (build, tests)",
                "Test (macOS, app 1/3)",
                "Live (Linux)",
                "Test (macOS, app 2/3)",
                "Live (Windows)",
                "Test (macOS, app 3/3)",
                "Live (macOS)",
            ]),
            "Test (macOS) 3, Live 3, iPhone app"
        );
        // One of several keeps what tells it from the others.
        assert_eq!(told(&["Clippy (Windows)"]), "Clippy (Windows)");
        assert_eq!(told(&["Test (macOS, app 2/3)"]), "Test (macOS, app 2/3)");
        // Two systems, one of them in parts: each by itself.
        assert_eq!(
            told(&[
                "Test (Linux)",
                "Test (macOS, app 1/3)",
                "Test (macOS, app 2/3)"
            ]),
            "Test (macOS) 2, Test (Linux)"
        );
    }

    #[test]
    fn names_other_projects_give_their_checks_group_too() {
        let told = |names: &[&str]| list(&grouped(names, names), usize::MAX).replace('\u{a0}', " ");
        assert_eq!(told(&["test (1)", "test (2)", "test (3)"]), "test 3");
        assert_eq!(told(&["test 1/4", "test 2/4"]), "test 2");
        assert_eq!(told(&["test (3.11)", "test (3.12)"]), "test 2");
        assert_eq!(told(&["build", "build"]), "build 2");
        assert_eq!(
            told(&["ci/circleci: build", "lint"]),
            "ci/circleci: build, lint"
        );
        // Nothing to split, or nothing left once it's split.
        assert_eq!(told(&["(odd)", "", "a (", "b ()"]), "(odd), , a (, b");
        assert_eq!(told(&["テスト (macOS)", "テスト (Linux)"]), "テスト 2");
    }

    #[test]
    fn a_long_list_says_how_many_more() {
        let names = ["a", "b", "c (x)", "c (y)", "d", "e"];
        assert_eq!(
            list(&grouped(&names, &names), 3).replace('\u{a0}', " "),
            "c 2, a, b, +2 more"
        );
    }

    #[test]
    fn the_line_tells_running_from_waiting() {
        let line = |checks| still(&checking(checks), 3);
        let (run, wait) = (CheckState::Running, CheckState::Queued);
        assert_eq!(line(vec![]), None);
        assert_eq!(line(vec![check("a", CheckState::Pass)]), None);
        assert_eq!(line(vec![check("a", run)]).unwrap(), "Still running: a");
        assert_eq!(line(vec![check("a", wait)]).unwrap(), "Waiting to start: a");
        assert_eq!(
            line(vec![check("a", run), check("b", wait), check("c", wait)]).unwrap(),
            "Still running: a · 2 waiting"
        );
    }

    #[test]
    fn the_chip_says_how_many_are_left_or_what_failed() {
        let (pass, run) = (CheckState::Pass, CheckState::Running);
        let card = checking(vec![
            check("a", pass),
            check("b", run),
            check("c", CheckState::Queued),
            check("d", CheckState::Skipped),
        ]);
        assert_eq!(card.chip(), "#596 2 left");
        assert_eq!(tip(&card).unwrap(), "Still running: b · 1 waiting");
        // None reported yet, or all over while GitHub works out the merge.
        assert_eq!(checking(vec![]).chip(), "#596 Checking");
        assert_eq!(tip(&checking(vec![])), None);
        assert_eq!(checking(vec![check("a", pass)]).chip(), "#596 Checking");
        // A failure shows at once, though others still run.
        let red = checking(vec![check("clippy", CheckState::Fail), check("b", run)]);
        assert_eq!(red.chip(), "#596 1 left");
        assert_eq!(tip(&red).unwrap(), "clippy failed\nStill running: b");
    }
}
