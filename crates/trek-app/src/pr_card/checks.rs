//! How far a pull request's checks are: the count, what is still running with its parts told as
//! one ("Test (macOS) 3"), and the card's section that says both and unfolds to every check.
//!
//! A skipped check counts nowhere: it was never going to run here, so it's neither passed nor
//! left. A cancelled one does count, as it never said the change is fine. The phones count the same
//! (`RemoteCard.checksCounted`).

use super::{Card, Check, CheckState, Hues, Ink, Kind, Phase, ring_spinner, tile};
use crate::fluent::ControlExt as _;
use crate::scale::{space, text};
use crate::ui::KeyboardReachable as _;
use gpui_kit::component::{Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

/// How many names the card's line gives before it says how many more there are.
const NAMED: usize = 3;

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
    pub toggle: std::rc::Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
}

/// Keep a finished card at its usual height, even above a terminal in a split pane.
/// The count in its footer opens the same list as the progress row did.
pub(super) fn finished(ix: usize, card: &Card, fold: &Fold, ink: &Ink, cx: &App) -> AnyElement {
    let tally = Tally::of(&card.checks);
    let count = t!(
        "pr-checks-passed-of",
        passed = tally.passed,
        count = tally.total()
    );
    let toggle = fold.toggle.clone();
    h_flex()
        .id(("pr-checks", ix))
        .keyboard_reachable(cx)
        .aria_label(count.clone())
        .aria_expanded(fold.open)
        .cursor_pointer()
        .rounded_control()
        .hover(|s| s.bg(ink.pill))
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

/// While checks run: how many passed of those that count, a line for it, and what still runs.
/// What failed comes first, by name. A click unfolds the list of them all.
pub(super) fn section(
    ix: usize,
    card: &Card,
    fold: Option<&Fold>,
    hue: &Hues,
    ink: &Ink,
    cx: &App,
) -> Option<AnyElement> {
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
    // A finished failure already has a footer with its name and actions.
    let failure = (card.phase == Phase::Checking)
        .then(|| failure(card))
        .flatten();
    let still_line = still(card, NAMED);
    let open = fold.is_some_and(|f| f.open);
    let spoken = [failure.clone(), Some(count.clone()), still_line.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(". ");
    let (lead, title, aside) = match failure {
        Some(failed) => (
            tile(
                Icon::new(IconName::TriangleAlert),
                hue.red.fill(),
                hue.red.text,
            ),
            failed,
            Some(count),
        ),
        None => (
            tile(
                Icon::new(crate::assets::Lucide::ListChecks),
                ink.pill,
                ink.muted,
            ),
            count,
            None,
        ),
    };
    let head = h_flex()
        .id(("pr-checks", ix))
        .aria_label(spoken)
        .mx(px(-8.))
        .px(px(8.))
        .py(px(6.))
        .gap(px(12.))
        .items_start()
        .rounded_control()
        .child(div().mt(px(2.)).child(lead))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    h_flex()
                        .min_w_0()
                        .gap(px(12.))
                        .child(
                            div()
                                .id(("pr-checks-title", ix))
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_size(px(text::TITLE))
                                .line_height(px(18.))
                                .font_semibold()
                                .text_color(ink.fg)
                                .child(title),
                        )
                        .children(aside.map(|count| {
                            div()
                                .id(("pr-checks-count", ix))
                                .test_support()
                                .flex_none()
                                .text_size(px(text::BODY))
                                .text_color(ink.muted)
                                .child(count)
                        }))
                        .when(fold.is_some(), |el| {
                            el.child(
                                Icon::new(if open {
                                    IconName::ChevronUp
                                } else {
                                    IconName::ChevronDown
                                })
                                .xsmall()
                                .text_color(ink.muted),
                            )
                        }),
                )
                .child(progress(&tally, hue, ink, cx))
                .children(still_line.map(|line| {
                    div()
                        .id(("pr-checks-still", ix))
                        .test_support()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(text::BODY))
                        .line_height(px(17.))
                        .text_color(ink.muted)
                        .child(line)
                })),
        )
        .when_some(fold.map(|f| f.toggle.clone()), |el, toggle| {
            el.keyboard_reachable(cx)
                .aria_expanded(open)
                .cursor_pointer()
                .hover(|s| s.bg(ink.pill))
                .on_click(move |event, window, cx| toggle(event, window, cx))
        })
        .test_support();
    Some(
        v_flex()
            .px(px(16.))
            .pt(px(12.))
            .pb(px(if open { 12. } else { 6. }))
            .child(head)
            .when(open, |el| el.child(every(ix, card, hue, ink, cx)))
            .into_any_element(),
    )
}

/// The thin line under the count: what passed in the working blue, what failed in red.
fn progress(tally: &Tally, hue: &Hues, ink: &Ink, cx: &App) -> AnyElement {
    let share = |n: usize| relative(n as f32 / tally.total().max(1) as f32);
    let part =
        |n: usize, color: Hsla| (n > 0).then(|| div().h_full().flex_none().w(share(n)).bg(color));
    h_flex()
        .w_full()
        .h(px(3.))
        .my(px(6.))
        .rounded_full()
        .overflow_hidden()
        .bg(ink.line)
        .children(part(tally.failed, hue.red.mark))
        .children(part(tally.passed, crate::palette::working(cx)))
        .into_any_element()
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

/// Every check by name, under where it stands, in two columns where there's room.
pub(super) fn every(ix: usize, card: &Card, hue: &Hues, ink: &Ink, cx: &App) -> AnyElement {
    const LINE: f32 = 20.;
    let groups = Group::ALL.into_iter().filter_map(|group| {
        let of: Vec<(usize, &Check)> = (card.checks.iter().enumerate())
            .filter(|(_, c)| Group::of(c) == group)
            .collect();
        if of.is_empty() {
            return None;
        }
        let label = group.label();
        let names = of.into_iter().map(|(n, c)| {
            crate::ui::cut_text(
                SharedString::from(format!("pr-check-{ix}-{n}")),
                c.name.clone(),
            )
            .test_support()
            .aria_label(format!("{}, {label}", c.name))
            .flex_grow(1.)
            .flex_basis(px(170.))
            .h(px(LINE))
            .line_height(px(LINE))
            .pr(px(8.))
        });
        Some(
            h_flex()
                .items_start()
                .gap(px(space::S))
                .text_size(px(text::BODY))
                .child(
                    h_flex()
                        .flex_none()
                        .w(px(84.))
                        .h(px(LINE))
                        .gap(px(6.))
                        .text_color(ink.muted)
                        .child(
                            h_flex()
                                .flex_none()
                                .size(px(12.))
                                .justify_center()
                                .child(group.mark(hue, ink, cx)),
                        )
                        .child(label.clone()),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .text_color(match group {
                            Group::Failed => hue.red.text,
                            Group::Skipped | Group::Cancelled => ink.muted,
                            _ => ink.fg,
                        })
                        .children(names),
                ),
        )
    });
    v_flex()
        .id(("pr-checks-all", ix))
        .test_support()
        .pt(px(8.))
        .gap(px(8.))
        .children(groups)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::super::demo;
    use super::{Card, Check, CheckState, Kind, Phase, Tally, grouped, list, still, tip};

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
        assert_eq!(red.chip(), "#596 1 check failing");
        assert_eq!(tip(&red).unwrap(), "clippy failed\nStill running: b");
    }
}
