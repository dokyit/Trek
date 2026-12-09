//! Review: recall practice from the learner's maps, one card at a time, scheduled by Trek
//! (`trek_core::study::review`, FSRS) rather than the tutor. Read the question, try to recall,
//! show the answer, say how it went: Again, Hard, Good or Easy (1–4; Space shows the answer and
//! then means Good). Questions answered wrong in a quiz come back here too, as the question they
//! were, to answer again.
//!
//! No agent runs here: it's the one part of Study that's only the learner and the material.

use super::{plural, section_title};
use crate::fluent;
use crate::scale::{radius, text};
use crate::workspace::{Route, StudyPage, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::store::now_ms;
use trek_core::study::review::{self, Counts, Missed, Next, Rating};
use trek_core::study::{self, Question};

use crate::assets::Lucide as L;

/// The card's column.
const COLUMN: f32 = 640.;

pub struct ReviewPage {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    deck: Option<String>,
    /// What's left today, in order, and how many of each kind.
    queue: Vec<Next>,
    counts: Counts,
    /// Questions missed in quizzes that are due again.
    missed: Vec<Missed>,
    /// The answer is showing.
    shown: bool,
    /// A missed question's option picked, and whether it was right.
    picked: Option<(usize, bool)>,
    /// Cards rated since the page opened.
    done: usize,
    loaded: bool,
    /// The retention aimed for, for the settings menu.
    retention: f64,
    new_per_day: u32,
    _read: Option<Task<()>>,
}

impl ReviewPage {
    pub fn new(workspace: Entity<Workspace>, deck: Option<String>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            workspace,
            focus: cx.focus_handle(),
            deck,
            queue: vec![],
            counts: Counts::default(),
            missed: vec![],
            shown: false,
            picked: None,
            done: 0,
            loaded: false,
            retention: 0.9,
            new_per_day: 20,
            _read: None,
        };
        this.reload(cx);
        this
    }

    pub fn deck(&self) -> Option<&str> {
        self.deck.as_deref()
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Read the queue again (off the main thread): after a rating, or on opening.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let deck = self.deck.clone();
        let read = cx.background_spawn(async move {
            let dir = study::dir();
            let now = now_ms();
            let (queue, counts) = review::queue(&dir, now, deck.as_deref());
            let missed = if deck.is_none() {
                review::bank_due(&dir, now)
            } else {
                vec![]
            };
            let store = review::Store::load(&dir);
            (queue, counts, missed, store.retention, store.new_per_day)
        });
        self._read = Some(cx.spawn(async move |this, cx| {
            let (queue, counts, missed, retention, new_per_day) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.queue = queue;
                this.counts = counts;
                this.missed = missed;
                this.retention = retention;
                this.new_per_day = new_per_day;
                this.loaded = true;
                this.shown = false;
                this.picked = None;
                cx.notify();
            });
        }));
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        if !self.shown && !self.queue.is_empty() {
            self.shown = true;
            cx.notify();
        }
    }

    /// Rate the card in front, and on to the next.
    fn rate(&mut self, rating: Rating, cx: &mut Context<Self>) {
        let Some(next) = self.queue.first() else {
            return;
        };
        if !self.shown {
            return;
        }
        let (item, cue) = (next.item.id.clone(), next.cue);
        let _ = review::rate(&study::dir(), &item, cue, rating, now_ms());
        self.done += 1;
        // Out of the queue at once (the page answers the key now); the read puts back a learning
        // card when it's due again in minutes.
        self.queue.remove(0);
        self.shown = false;
        cx.notify();
        self.reload(cx);
        crate::privacy::count_action("study-review");
    }

    /// A missed question answered again: right or wrong, from the option picked.
    fn answer_missed(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(m) = self.missed.first() else {
            return;
        };
        if self.picked.is_some() {
            return;
        }
        let right = Question::read(&m.question.to_string())
            .map(|q| key_index(&q) == Some(ix))
            .unwrap_or(false);
        self.picked = Some((ix, right));
        let _ = review::retry(&study::dir(), &m.id, right, now_ms());
        cx.notify();
    }

    fn next_missed(&mut self, cx: &mut Context<Self>) {
        if self.picked.is_some() {
            self.done += 1;
            self.reload(cx);
        }
    }

    fn key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.platform || k.modifiers.control || k.modifiers.alt {
            return;
        }
        let missed = self.queue.is_empty() && !self.missed.is_empty();
        match k.key.as_str() {
            "space" | "enter" if missed => self.next_missed(cx),
            "space" | "enter" if !self.shown => self.show(cx),
            "space" | "enter" => self.rate(Rating::Good, cx),
            "1" | "2" | "3" | "4" if missed => {
                let ix = k.key.parse::<usize>().unwrap_or(1) - 1;
                self.answer_missed(ix, cx)
            }
            "1" => self.rate(Rating::Again, cx),
            "2" => self.rate(Rating::Hard, cx),
            "3" => self.rate(Rating::Good, cx),
            "4" => self.rate(Rating::Easy, cx),
            "escape" => self
                .workspace
                .update(cx, |ws, cx| ws.navigate(Route::Study, cx)),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The page's header: back to Study, what's being reviewed, how much is left, and the menu.
    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.clone();
        let title = match &self.deck {
            Some(d) => format!("Review · {}", deck_title(d)),
            None => "Review".to_string(),
        };
        let c = &self.counts;
        let mut left = vec![];
        // Where they are in today's queue: the card in front, of those rated and those left.
        let total = self.done + self.queue.len() + self.missed.len();
        if total > self.done {
            left.push(format!("{} of {total}", self.done + 1));
        }
        if c.learning > 0 {
            left.push(format!("{} learning", c.learning));
        }
        if c.due > 0 {
            left.push(format!("{} due", c.due));
        }
        if c.new > 0 {
            left.push(format!("{} new", c.new));
        }
        if !self.missed.is_empty() {
            left.push(plural(
                self.missed.len(),
                "missed question",
                "missed questions",
            ));
        }
        let me = cx.entity();
        let retention = self.retention;
        let per_day = self.new_per_day;
        h_flex()
            .w_full()
            .gap(px(12.))
            .child(
                Button::new("study-review-back")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::ArrowLeft))
                    .tooltip("Back to Study (Esc)")
                    .on_click(move |_, _, cx| {
                        ws.update(cx, |ws, cx| ws.navigate(Route::Study, cx))
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_semibold()
                            .child(title),
                    )
                    .child(
                        div()
                            .id("study-review-left")
                            .test_support()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(if left.is_empty() {
                                "Nothing left for today".to_string()
                            } else {
                                left.join(" · ")
                            }),
                    ),
            )
            .child(
                Button::new("study-review-menu")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::Ellipsis))
                    .tooltip("Review settings and export")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        let (m1, m2, m3) = (me.clone(), me.clone(), me.clone());
                        menu.min_w(px(240.))
                            .label("Remember")
                            .item(
                                PopupMenuItem::new("85% (fewer reviews)")
                                    .checked((retention - 0.85).abs() < 0.001)
                                    .on_click(move |_, _, cx| {
                                        m1.update(cx, |this, cx| this.set_retention(0.85, cx))
                                    }),
                            )
                            .item(
                                PopupMenuItem::new("90%")
                                    .checked((retention - 0.9).abs() < 0.001)
                                    .on_click(move |_, _, cx| {
                                        m2.update(cx, |this, cx| this.set_retention(0.9, cx))
                                    }),
                            )
                            .item(
                                PopupMenuItem::new("95% (more reviews)")
                                    .checked((retention - 0.95).abs() < 0.001)
                                    .on_click(move |_, _, cx| {
                                        m3.update(cx, |this, cx| this.set_retention(0.95, cx))
                                    }),
                            )
                            .separator()
                            .label(format!("{per_day} new cards a day per map"))
                            .item(
                                PopupMenuItem::new("10 a day")
                                    .checked(per_day == 10)
                                    .on_click({
                                        let me = me.clone();
                                        move |_, _, cx| {
                                            me.update(cx, |this, cx| this.set_new(10, cx))
                                        }
                                    }),
                            )
                            .item(
                                PopupMenuItem::new("20 a day")
                                    .checked(per_day == 20)
                                    .on_click({
                                        let me = me.clone();
                                        move |_, _, cx| {
                                            me.update(cx, |this, cx| this.set_new(20, cx))
                                        }
                                    }),
                            )
                            .item(
                                PopupMenuItem::new("40 a day")
                                    .checked(per_day == 40)
                                    .on_click({
                                        let me = me.clone();
                                        move |_, _, cx| {
                                            me.update(cx, |this, cx| this.set_new(40, cx))
                                        }
                                    }),
                            )
                            .separator()
                            .item(
                                PopupMenuItem::new("Export to Anki…")
                                    .icon(L::Download)
                                    .on_click(|_, window, cx| export_anki(window, cx)),
                            )
                    }),
            )
            .into_any_element()
    }

    fn set_retention(&mut self, r: f64, cx: &mut Context<Self>) {
        let _ = review::set_retention(&study::dir(), r);
        self.retention = r;
        self.reload(cx);
    }

    fn set_new(&mut self, n: u32, cx: &mut Context<Self>) {
        let _ = review::set_new_per_day(&study::dir(), n);
        self.new_per_day = n;
        self.reload(cx);
    }

    /// The card in front: where it's from, the question, and once shown the answer and the four
    /// ratings with when each would bring it back.
    fn card(&self, next: &Next, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let size = px(text::HEADING);
        let Some(cue) = next.item.cues.get(next.cue) else {
            return div().into_any_element();
        };
        let eyebrow = format!(
            "{} · {}{}",
            next.item.map_title,
            next.item.claim,
            if next.is_new { " · new" } else { "" }
        );
        let now = now_ms();
        let waits = review::preview(&next.state, now, self.retention);
        let rating = |ix: usize, rating: Rating, label: &'static str, cx: &mut Context<Self>| {
            Button::new(("study-rate", ix))
                .outline()
                .flex_1()
                .h(px(52.))
                .child(
                    v_flex()
                        .items_center()
                        .gap(px(2.))
                        .child(div().text_size(px(text::BODY)).font_medium().child(label))
                        .child(
                            div()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "{} · {}",
                                    review::interval_label(waits[ix]),
                                    ix + 1
                                )),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.rate(rating, cx)))
                .into_any_element()
        };
        let _ = window;
        v_flex()
            .id("study-review-card")
            .test_support()
            .w_full()
            .gap(px(16.))
            .child(
                v_flex()
                    .w_full()
                    .min_h(px(160.))
                    .p(px(24.))
                    .gap(px(16.))
                    .rounded(px(fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.1))
                    .bg(theme.foreground.opacity(0.02))
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(eyebrow),
                    )
                    .child(div().font_medium().text_color(theme.foreground).child(
                        crate::md::keyed(
                            SharedString::from(format!(
                                "study-review-q-{}-{}",
                                next.item.id, next.cue
                            )),
                            cue.question.clone(),
                            Some(study::dir()),
                            None,
                            size,
                            false,
                            false,
                            None,
                            cx,
                        ),
                    ))
                    .when(self.shown, |el| {
                        el.child(div().w_full().h(px(1.)).bg(theme.foreground.opacity(0.08)))
                            .child(div().id("study-review-answer").test_support().child(
                                crate::md::keyed(
                                    SharedString::from(format!(
                                        "study-review-a-{}-{}",
                                        next.item.id, next.cue
                                    )),
                                    cue.answer.clone(),
                                    Some(study::dir()),
                                    None,
                                    size,
                                    false,
                                    false,
                                    None,
                                    cx,
                                ),
                            ))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(next.item.claim_text.clone()),
                            )
                    }),
            )
            .child(if self.shown {
                h_flex()
                    .id("study-ratings")
                    .test_support()
                    .w_full()
                    .gap(px(8.))
                    .child(rating(0, Rating::Again, "Again", cx))
                    .child(rating(1, Rating::Hard, "Hard", cx))
                    .child(rating(2, Rating::Good, "Good", cx))
                    .child(rating(3, Rating::Easy, "Easy", cx))
                    .into_any_element()
            } else {
                h_flex()
                    .w_full()
                    .justify_center()
                    .child(
                        Button::new("study-show-answer")
                            .outline()
                            .px(px(24.))
                            .label("Show answer")
                            .child(
                                div()
                                    .ml(px(8.))
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child("Space"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.show(cx))),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }

    /// A question missed in a quiz, asked again as it was: pick an option, see if it's right.
    fn missed_card(&self, m: &Missed, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let size = px(text::HEADING);
        let Some(q) = Question::read(&m.question.to_string()) else {
            return div().into_any_element();
        };
        let key = key_index(&q);
        let options: Vec<String> = if q.options.is_empty() && q.qtype == "truefalse" {
            vec!["True".into(), "False".into()]
        } else {
            q.options.clone()
        };
        let picked = self.picked;
        let rows = options.iter().enumerate().map(|(i, o)| {
            let letter = char::from(b'A' + i as u8);
            let mark = match picked {
                Some((p, _)) if Some(i) == key => Some((true, p == i)),
                Some((p, false)) if p == i => Some((false, true)),
                _ => None,
            };
            let ok = crate::palette::emerald(cx);
            let bad = crate::palette::failed(cx);
            h_flex()
                .id(("study-missed-opt", i))
                .test_support()
                .w_full()
                .gap(px(10.))
                .px(px(12.))
                .py(px(9.))
                .rounded(px(fluent::control(radius::BUTTON)))
                .border_1()
                .border_color(match mark {
                    Some((true, _)) => ok,
                    Some((false, _)) => bad,
                    None => theme.foreground.opacity(0.1),
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.foreground.opacity(0.03)))
                .child(
                    div()
                        .w(px(20.))
                        .text_size(px(text::LABEL))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child(letter.to_string()),
                )
                .child(div().flex_1().min_w_0().child(crate::md::keyed(
                    SharedString::from(format!("study-missed-{}-{i}", m.id)),
                    o.clone(),
                    None,
                    None,
                    px(text::BODY),
                    false,
                    false,
                    None,
                    cx,
                )))
                .when_some(mark, |el, (right, _)| {
                    el.child(
                        Icon::new(if right { L::Check } else { L::X })
                            .size(px(14.))
                            .text_color(if right { ok } else { bad }),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| this.answer_missed(i, cx)))
                .into_any_element()
        });
        v_flex()
            .id("study-missed-card")
            .test_support()
            .w_full()
            .p(px(24.))
            .gap(px(14.))
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.foreground.opacity(0.1))
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(format!("Missed in a quiz · {}", m.topic)),
            )
            .child(crate::md::keyed(
                SharedString::from(format!("study-missed-q-{}", m.id)),
                q.prompt.clone(),
                None,
                None,
                size,
                false,
                false,
                None,
                cx,
            ))
            .child(v_flex().gap(px(6.)).children(rows))
            .when_some(picked, |el, (_, right)| {
                el.child(
                    div()
                        .text_size(px(text::BODY))
                        .font_medium()
                        .child(if right {
                            "Right this time."
                        } else {
                            "Not yet: it comes back in ten minutes."
                        }),
                )
                .when(!q.explanation.is_empty(), |el| {
                    el.child(crate::md::keyed(
                        SharedString::from(format!("study-missed-x-{}", m.id)),
                        q.explanation.clone(),
                        None,
                        None,
                        px(text::BODY),
                        false,
                        false,
                        None,
                        cx,
                    ))
                })
                .child(
                    h_flex().justify_end().child(
                        Button::new("study-missed-next")
                            .outline()
                            .label("Next")
                            .on_click(cx.listener(|this, _, _, cx| this.next_missed(cx))),
                    ),
                )
            })
            .into_any_element()
    }

    /// Nothing left: what was done, and when the next card is due.
    fn all_done(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.clone();
        v_flex()
            .id("study-review-done")
            .test_support()
            .w_full()
            .items_center()
            .gap(px(12.))
            .py(px(48.))
            .child(
                Icon::new(L::CircleCheck)
                    .size(px(28.))
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_medium()
                    .child(if self.done == 0 {
                        "Nothing to review right now"
                    } else {
                        "That's everything for now"
                    }),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(if self.done == 0 {
                        "Cards come from your maps: the tutor writes a few for each idea it teaches, and Trek brings each back just before you'd forget it."
                            .to_string()
                    } else {
                        format!(
                            "{} reviewed. Each comes back just before you'd forget it.",
                            plural(self.done, "card", "cards")
                        )
                    }),
            )
            .child(
                Button::new("study-review-home")
                    .outline()
                    .label("Back to Study")
                    .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.navigate(Route::Study, cx))),
            )
            .into_any_element()
    }

    pub fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let header = self.header(cx);
        let body = if !self.loaded {
            div().into_any_element()
        } else if let Some(next) = self.queue.first().cloned() {
            self.card(&next, window, cx)
        } else if let Some(m) = self.missed.first().cloned() {
            self.missed_card(&m, cx)
        } else {
            self.all_done(cx)
        };
        div()
            .id("study-review")
            .test_support()
            .track_focus(&self.focus)
            .key_context("StudyReview")
            .on_key_down(
                cx.listener(|this, ev: &KeyDownEvent, window, cx| this.key(ev, window, cx)),
            )
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(COLUMN + 48.))
                    .mx_auto()
                    .px(px(24.))
                    .pt(px(32.))
                    .pb(px(48.))
                    .gap(px(24.))
                    .child(header)
                    .child(body)
                    .child(section_title("", None, cx)),
            )
            .into_any_element()
    }
}

impl Render for ReviewPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_page(window, cx)
    }
}

/// The option a keyed question's answer names: its letter, or its text.
pub fn key_index(q: &Question) -> Option<usize> {
    let a = q.answer.trim();
    if a.is_empty() {
        return None;
    }
    if q.qtype == "truefalse" && q.options.is_empty() {
        return match a.to_ascii_lowercase().as_str() {
            "true" | "t" => Some(0),
            "false" | "f" => Some(1),
            _ => None,
        };
    }
    let letter = a.trim_end_matches(['.', ')']).chars().collect::<Vec<_>>();
    if letter.len() == 1 && letter[0].is_ascii_alphabetic() {
        let i = (letter[0].to_ascii_uppercase() as u8 - b'A') as usize;
        return (i < q.options.len()).then_some(i);
    }
    q.options
        .iter()
        .position(|o| o.trim().eq_ignore_ascii_case(a))
}

/// A map's title from its slug: "gradient-descent" → "Gradient descent".
pub fn deck_title(slug: &str) -> String {
    let words = slug.replace(['-', '_'], " ");
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Write the cards (and missed questions) as a file Anki imports, and show it.
pub fn export_anki(window: &mut Window, cx: &mut App) {
    let dir = study::dir();
    let tsv = review::anki_tsv(&dir);
    let rows = tsv.lines().filter(|l| !l.starts_with('#')).count();
    if rows == 0 {
        crate::toast::push(window, "No cards to export yet", cx);
        return;
    }
    let path = dir.join("Trek study cards.txt");
    match std::fs::write(&path, tsv) {
        Ok(()) => {
            cx.reveal_path(&path);
            crate::toast::push(
                window,
                format!(
                    "{} saved for Anki: File › Import in Anki",
                    plural(rows, "card", "cards")
                ),
                cx,
            );
        }
        Err(e) => crate::toast::push(window, format!("Couldn't save the cards: {e}"), cx),
    }
}

/// Open Review on `deck` (one map's slug), or every map's cards.
pub fn open(ws: &Entity<Workspace>, deck: Option<String>, cx: &mut App) {
    ws.update(cx, |ws, cx| {
        ws.navigate(Route::StudyPage(StudyPage::Review { deck }), cx)
    });
}

#[cfg(test)]
mod tests {
    use super::{deck_title, key_index};
    use trek_core::study::Question;

    fn q(json: &str) -> Question {
        Question::read(json).unwrap()
    }

    #[test]
    fn a_keyed_question_names_its_option_by_letter_or_text() {
        let by_letter = q(r#"{"kind":"quiz","prompt":"p","options":["a","b","c"],"answer":"B"}"#);
        assert_eq!(key_index(&by_letter), Some(1));
        let by_text = q(r#"{"kind":"quiz","prompt":"p","options":["a","b","c"],"answer":"c"}"#);
        assert_eq!(key_index(&by_text), Some(2));
        let tf = q(r#"{"kind":"quiz","type":"truefalse","prompt":"p","answer":"false"}"#);
        assert_eq!(key_index(&tf), Some(1));
        let open = q(r#"{"kind":"quiz","prompt":"p","options":[]}"#);
        assert_eq!(key_index(&open), None);
        assert_eq!(deck_title("gradient-descent"), "Gradient descent");
    }
}
