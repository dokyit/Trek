//! The line above the prompt that says which step the thread's agent is on, and opens into its whole
//! list: what's done, what's left, what was added on the way, and how long each step took where
//! Trek saw it start and end (`workspace::steps`). There's none while the agent has no list.

use super::Composer;
use crate::assets::Lucide;
use crate::context_popover::figures;
use crate::palette;
use crate::scale::{space, text, to_rems};
use crate::ui::{self, KeyboardReachable as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;
use trek_core::steps::{Stands, State, Step};
use trek_core::store::now_ms;
use trek_i18n::t;

/// The list's part of the composer.
#[derive(Default)]
pub(super) struct Shown {
    /// The threads whose list is open.
    open: HashSet<String>,
    scroll: ScrollHandle,
    /// The thread and the step last brought into view, and how tall the list was: the next one is as
    /// the agent comes to it, and the user's own scrolling stands until then.
    at: Option<(String, Option<usize>, Pixels)>,
    /// The thread whose list `scroll` is of, while it's open, and the first step drawn of it.
    drawn: Option<(String, usize)>,
    /// Where the pane the composer is in ends, as last laid out (zero: with its window).
    pane_end: Rc<Cell<Pixels>>,
    /// Where the composer itself ends, in the frame being laid out, once its height has settled.
    pub(super) end: Rc<Cell<Option<Pixels>>>,
    /// As tall as the composer can be and still be whole in the pane, where the open list would make
    /// it taller, and the pane's end that was found with.
    fits: Rc<Cell<Option<(Pixels, Pixels)>>>,
    /// How tall the rest of the composer was when last laid out: the list has what that leaves.
    rest: Rc<Cell<Pixels>>,
    /// What else goes into that: the step the agent was on (the turn's rows above come and go with
    /// its steps), whether it was at work, and the text's size.
    fits_for: (Option<usize>, bool, Pixels),
}

/// How many steps are drawn, in a long list those around the one it's at. The rest are counted.
const ROWS: usize = 200;
/// A row's height, and the most the open list takes (about ten rows, or a third of the window, or
/// what its pane has room for).
const ROW: f32 = 26.;
const TALLEST: f32 = 270.;
/// A mark's size, and the width its column has.
const MARK: f32 = 13.;

/// "Step 3 of 6", "2 of 6 steps done", "All 6 steps done".
fn title(stands: Stands, total: usize) -> String {
    match stands {
        Stands::On(ix) => t!("composer-steps-on", step = ix + 1, total = total),
        Stands::Done(done) => t!("composer-steps-part", done = done, total = total),
        Stands::All => t!("composer-steps-all", total = total),
    }
}

impl Composer {
    pub(super) fn steps_bar(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (steps, working) = self.workspace.read(cx).steps(id)?;
        let stands = steps.stands(working);
        let total = steps.steps.len();
        let open = self.steps.open.contains(id);
        let title = title(stands, total);
        let on = match stands {
            Stands::On(ix) => Some(ix),
            _ => None,
        };
        let words = on.map(|ix| SharedString::from(steps.steps[ix].text.clone()));
        // Where it's at between turns too: the step that's next.
        let near = on.unwrap_or_else(|| {
            let next = steps.steps.iter().position(|s| s.state != State::Done);
            next.unwrap_or(total.saturating_sub(1))
        });
        // Half of what's drawn at a time, so the rows move seldom.
        let from = (near / (ROWS / 2)).saturating_sub(1) * (ROWS / 2);
        let rows: Vec<Step> = match open {
            true => (steps.steps.iter().skip(from).take(ROWS).cloned()).collect(),
            false => vec![],
        };
        let opened = open.then(|| (id.to_string(), from));
        if self.steps.drawn != opened {
            // Each opening starts at the top, with nothing measured.
            self.steps.scroll = ScrollHandle::new();
            self.steps.drawn = opened;
            self.steps.at = None;
            self.steps.fits.set(None);
        }
        let tallest = self.tallest((on, working, window.rem_size()), window);
        // Open, but with no room for a row: the line says what it says while closed.
        let listed = open && tallest > px(0.);
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let spoken = match &words {
            Some(words) => t!(
                "composer-steps-spoken",
                title = &title,
                step = words.as_str()
            ),
            None => title.clone(),
        };
        let line = theme.foreground.opacity(0.07);
        // Its place in the stack of bars above the prompt.
        let corners = self.bar_corners();
        let thread = id.to_string();
        let head = h_flex()
            .id("steps-bar-head")
            .role(Role::Button)
            .aria_label(spoken)
            .aria_expanded(open)
            .keyboard_reachable(cx)
            .test_support()
            .rounded_t(px(corners))
            .min_h(to_rems(32.))
            .pl(px(12.))
            .pr(px(space::L))
            .gap(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(theme.foreground.opacity(0.03)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.steps.open.remove(&thread) {
                    this.steps.open.insert(thread.clone());
                }
                // Opened, it shows the step the agent is on.
                this.steps.at = None;
                cx.notify();
            }))
            .when(open, |el| {
                el.on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if this.scroll_steps(&event.keystroke) {
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
            })
            .child(Icon::new(Lucide::ListTodo).size(px(14.)).text_color(muted))
            .child(
                div()
                    .id("steps-bar-title")
                    .test_support()
                    .flex_none()
                    // Set off from the step's words, where they follow.
                    .when(words.is_some() && !listed, |el| el.font_medium())
                    .child(title),
            )
            .children(words.filter(|_| !listed).map(|w| {
                ui::cut_text("steps-bar-words", w)
                    .test_support()
                    .text_color(muted)
            }))
            .child(div().flex_1())
            .child(
                Icon::new(if open {
                    Lucide::ChevronDown
                } else {
                    Lucide::ChevronUp
                })
                .size(px(MARK))
                .text_color(muted),
            );
        let list = open.then(|| {
            let height = self.steps.scroll.bounds().size.height;
            let at = Some((id.to_string(), on, height));
            if listed && self.steps.at != at {
                // The count of those before comes first.
                let ix = on.map(|ix| ix - from + usize::from(from > 0));
                if ix.is_none_or(|ix| self.bring_into_view(ix)) {
                    self.steps.at = at;
                } else {
                    // Just opened, or a step that's new: once it's been laid out.
                    let view = cx.entity();
                    window.on_next_frame(move |_, cx| view.update(cx, |_, cx| cx.notify()));
                }
            }
            let finished = stands == Stands::All;
            let more = total - from - rows.len();
            let count = |id: &'static str, words: String| {
                h_flex()
                    .id(id)
                    .test_support()
                    .flex_none()
                    .min_h(to_rems(ROW))
                    .pl(px(12. + MARK + 8.))
                    .text_color(muted)
                    .child(words)
            };
            let rows = (rows.into_iter().enumerate())
                .map(|(ix, step)| {
                    let ix = from + ix;
                    // An agent can be on several at once; the line names the first.
                    let on = on.is_some() && step.state == State::Active;
                    row(ix, step, on, finished, cx)
                })
                .collect::<Vec<_>>();
            div()
                .relative()
                .border_t_1()
                .border_color(line)
                .child(
                    v_flex()
                        .id("steps-bar-list")
                        .test_support()
                        .role(Role::List)
                        .aria_label(t!("composer-steps-list"))
                        .max_h(tallest)
                        .when(listed, |el| el.pt(px(2.)).pb(px(6.)))
                        .overflow_y_scroll()
                        .track_scroll(&self.steps.scroll)
                        .when(from > 0, |el| {
                            let words = t!("composer-steps-before", count = from);
                            el.child(count("steps-bar-before", words))
                        })
                        .children(rows)
                        .when(more > 0, |el| {
                            let words = t!("composer-restore-more", count = more);
                            el.child(count("steps-bar-more", words))
                        }),
                )
                .vertical_scrollbar(&self.steps.scroll)
                .child(self.measure_fit(cx))
        });
        Some(
            v_flex()
                .id("steps-bar")
                .test_support()
                .mx(px(12.))
                .rounded_t(px(corners))
                .border_1()
                .border_b_0()
                .border_color(theme.foreground.opacity(0.1))
                .bg(theme.foreground.opacity(0.03))
                .text_size(to_rems(text::BODY))
                .child(head)
                .children(list)
                .into_any_element(),
        )
    }

    /// The most the open list takes: what its pane has room for beside the rest of the composer, and
    /// nothing where that's less than a row.
    fn tallest(&mut self, now: (Option<usize>, bool, Pixels), window: &Window) -> Pixels {
        let window_height = window.viewport_size().height;
        // There may be more room than was found.
        if std::mem::replace(&mut self.steps.fits_for, now) != now {
            self.steps.fits.set(None);
        }
        let wanted = px(TALLEST).min(window_height * 0.34);
        let row = to_rems(ROW).to_pixels(window.rem_size());
        // The pane may have grown or shrunk since.
        let end = end_of(&self.steps.pane_end, window_height);
        let rest = self.steps.rest.get();
        let fits =
            (self.steps.fits.get()).map_or(wanted, |(fits, found)| fits + end - found - rest);
        match wanted.min(fits) {
            room if room >= row => room,
            _ => px(0.),
        }
    }

    /// Whether the composer, with the list open, runs past the end of its pane: the list then gives
    /// that much up.
    fn measure_fit(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (pane_end, end) = (self.steps.pane_end.clone(), self.steps.end.clone());
        let (fits, rest) = (self.steps.fits.clone(), self.steps.rest.clone());
        let height = self.height.clone();
        let me = cx.entity().downgrade();
        canvas(
            move |list, window, cx| {
                rest.set(height.get() - list.size.height);
                let Some(end) = end.get() else { return };
                let pane_end = end_of(&pane_end, window.viewport_size().height);
                let past = end - pane_end;
                let now = Some((height.get() - past, pane_end));
                // (With no list left to give up, it's the prompt itself that's too tall.)
                if past > px(0.5) && list.size.height > px(0.) && fits.replace(now) != now {
                    let me = me.clone();
                    cx.defer(move |cx| {
                        let _ = me.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// For the pane `composer` is in, as its first child: tells it where the pane ends.
    pub fn in_pane(composer: &Entity<Composer>, cx: &App) -> impl IntoElement + use<> {
        let pane_end = composer.read(cx).steps.pane_end.clone();
        let me = composer.downgrade();
        canvas(
            move |pane, _, cx| {
                if pane_end.replace(pane.bottom()) != pane.bottom() {
                    let me = me.clone();
                    cx.defer(move |cx| {
                        let _ = me.update(cx, |this, cx| {
                            if this.steps.drawn.is_some() {
                                cx.notify();
                            }
                        });
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Scroll the open list as little as shows its row `ix` whole. False while that hasn't been laid
    /// out. By where the rows are among themselves: where the list itself is changes as it opens.
    fn bring_into_view(&self, ix: usize) -> bool {
        let scroll = &self.steps.scroll;
        let height = scroll.bounds().size.height;
        let (Some(first), Some(row)) = (scroll.bounds_for_item(0), scroll.bounds_for_item(ix))
        else {
            return false;
        };
        if height <= px(0.) {
            return false;
        }
        let (top, bottom) = (row.top() - first.top(), row.bottom() - first.top() + px(8.));
        let now = scroll.offset();
        let y = (-now.y).max(bottom - height).min(top);
        scroll.set_offset(point(now.x, -y));
        true
    }

    /// The arrows, Page Up and Down, Home and End move the open list from its line.
    fn scroll_steps(&self, key: &Keystroke) -> bool {
        if key.modifiers.modified() {
            return false;
        }
        let scroll = &self.steps.scroll;
        let (page, end) = (scroll.bounds().size.height, scroll.max_offset().y);
        let by = match key.key.as_str() {
            "down" => px(ROW),
            "up" => px(-ROW),
            "pagedown" => page,
            "pageup" => -page,
            "home" => -end,
            "end" => end,
            _ => return false,
        };
        let now = scroll.offset();
        let y = (now.y - by).clamp(-end, px(0.));
        scroll.set_offset(point(now.x, y));
        true
    }
}

/// Where a composer's pane ends: with the window, unless it was told.
fn end_of(pane: &Cell<Pixels>, window_height: Pixels) -> Pixels {
    match pane.get() {
        end if end > px(0.) => end,
        _ => window_height,
    }
}

/// One step of the open list. `on`: the agent is on it now. `finished`: so is the whole list.
fn row(ix: usize, step: Step, on: bool, finished: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let done = step.state == State::Done;
    let added = step.added && !finished;
    let took = step
        .took
        .map(|ms| crate::time::elapsed(Duration::from_millis(ms.max(0) as u64)));
    let mark = if on {
        crate::pr_card::ring_spinner(MARK - 2., palette::working(cx), cx)
    } else if done {
        Icon::new(Lucide::Check)
            .size(px(MARK))
            .text_color(muted)
            .into_any_element()
    } else {
        div()
            .size(px(10.))
            .rounded_full()
            .border_1()
            .border_color(theme.foreground.opacity(0.38))
            .into_any_element()
    };
    let words = if on {
        t!("composer-steps-row-on", step = &step.text)
    } else if done {
        t!("composer-steps-row-done", step = &step.text)
    } else {
        t!("composer-steps-row-left", step = &step.text)
    };
    let spoken = [
        Some(words),
        added.then(|| t!("composer-steps-added")),
        took.clone(),
    ];
    let time = || {
        div()
            .flex_none()
            .text_size(to_rems(text::META))
            .font_features(figures())
    };
    h_flex()
        .id(("steps-bar-row", ix))
        .test_support()
        .role(Role::ListItem)
        .aria_label(spoken.into_iter().flatten().collect::<Vec<_>>().join(", "))
        .flex_none()
        .min_h(to_rems(ROW))
        .py(px(space::HAIR))
        .px(px(12.))
        .gap(px(8.))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(px(MARK))
                .child(mark),
        )
        // All its words: it's opened to read them.
        .child(
            div()
                .min_w_0()
                .when(on, |el| el.font_medium())
                .when(done, |el| el.text_color(muted))
                .child(step.text),
        )
        .when(added, |el| {
            el.child(
                div()
                    .id(("steps-bar-added", ix))
                    .test_support()
                    .flex_none()
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(t!("composer-steps-added")),
            )
        })
        .child(div().flex_1())
        .children(took.map(|t| {
            time()
                .id(("steps-bar-time", ix))
                .test_support()
                .text_color(muted)
                .child(t)
                .into_any_element()
        }))
        .children(
            step.began
                .filter(|_| on)
                .map(|began| time().child(running(began, palette::working(cx)))),
        )
        .into_any_element()
}

/// How long it has been since `began`, counting by itself (`Window::paint_live`): the composer
/// isn't drawn again for it.
fn running(began: i64, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, cx| {
            let style = window.text_style();
            let size = style.font_size.to_pixels(window.rem_size());
            window.paint_live(b, Duration::from_millis(250), cx, move |b, window, cx| {
                let for_ms = (now_ms() - began).max(0) as u64;
                let said: SharedString = crate::time::elapsed(Duration::from_millis(for_ms)).into();
                let run = TextRun {
                    color,
                    ..style.to_run(said.len())
                };
                let line = window.text_system().shape_line(said, size, &[run], None);
                let at = point(b.right() - line.width, b.top());
                let _ = line.paint(at, b.size.height, TextAlign::Left, None, window, cx);
            });
        },
    )
    // "59m 59s" fits.
    .w(rems(3.6))
    .h(to_rems(16.))
}

#[cfg(test)]
mod tests {
    use super::{Stands, title};

    #[test]
    fn the_line_says_where_the_list_stands() {
        assert_eq!(title(Stands::On(2), 6), "Step 3 of 6");
        assert_eq!(title(Stands::Done(0), 6), "0 of 6 steps done");
        assert_eq!(title(Stands::Done(4), 7), "4 of 7 steps done");
        assert_eq!(title(Stands::Done(0), 1), "0 of 1 step done");
        assert_eq!(title(Stands::All, 7), "All 7 steps done");
        assert_eq!(title(Stands::All, 1), "1 step done");
    }
}
