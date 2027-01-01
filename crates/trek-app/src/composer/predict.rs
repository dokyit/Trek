//! The prediction: grey text after the caret with what the user is likely about to write, and a
//! small "Press Tab to accept" chip after it. After a short pause in typing it's the end of the
//! word being typed, and only when that's likely right (`trek_predict::suggest`); nothing after
//! a space or for an empty prompt.
//!
//! Tab takes all of it, the next-word key (⌥→ on a Mac) a word at a time. Typing what it says
//! keeps it; anything else puts it away, and so does Esc. Nothing here sends a message. A
//! picker, the model menu, a `/` command, an input method composing, voice mode, a message being
//! edited and a card waiting for an answer all come first: no prediction is shown or asked for
//! then, so Tab, Esc and the arrows mean what they did.
//!
//! A model is asked only while someone is at this prompt: the window in front and the prompt
//! holding the keyboard (`Composer::attended`). A turn that ends in a window behind others, or
//! in a pane beside the one being typed in, sends nothing anywhere until the user comes to it.
//!
//! Like the `/` command's ghost (`pickers::slash_ghost_overlay`) it's painted over the textarea
//! at the caret and is never part of its text: drafts, copy and send can't include it. A screen
//! reader is told of it apart from that text (`Composer::prediction_announcer`).

use super::{Composer, look};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use std::time::Duration;
use trek_i18n::t;

/// How long typing pauses before a prediction is asked for.
const TYPING_PAUSE: Duration = Duration::from_millis(350);
/// The most lines a prediction takes after the caret's own; the rest isn't drawn (and a
/// prediction is cut well short of this before it gets here, `trek_predict::suggestion`).
const MAX_LINES: usize = 5;
/// The prompt's rows without a prediction (`Composer::new`), and the most it grows to.
const ROWS: (usize, usize) = (2, 12);

/// What a prediction is for: one draft's text. Anything else, and it no longer applies.
#[derive(Debug, Clone, PartialEq, Eq)]
struct For {
    draft: String,
    text: String,
}

/// The composer's prediction, if any, and the request for the next.
#[derive(Default)]
pub struct Prediction {
    /// The text drawn after the caret, and what it follows.
    ghost: Option<(For, String)>,
    /// The text on screen is as the model gave it, not what's left after typing on through it:
    /// only then is it announced to a screen reader, so typing isn't talked over.
    fresh: bool,
    /// What's being asked for: waiting out its pause, or with the model. Dropped, it stops both.
    asking: Option<(For, Task<()>)>,
    /// What was last asked for and what the model answered (`None`: nothing to show), so the
    /// same state isn't asked twice. A request that was given up is no answer and isn't kept.
    asked: Option<(For, Option<String>)>,
    /// What Esc put away: nothing is offered for it again.
    put_away: Option<For>,
    /// What the model gave up on for a newer request (another prompt's, at the one helper). It
    /// isn't asked again by itself, so two prompts can't take the model from each other in
    /// turn; it is when the prompt is looked at anew (`look_at_prediction_again`).
    given_up: Option<For>,
    /// The rows the prompt was given so the prediction's lines fit, or 0.
    rows: usize,
    /// How many times a prediction has been asked for, of the conversation or a model (tests
    /// count them).
    asked_times: usize,
}

/// Stops the model when the request it runs for is dropped.
struct StopOnDrop(tokio::task::JoinHandle<()>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// What a screen reader says of a prediction: that it's a suggestion and not text in the prompt,
/// what it says, and the key that takes it.
fn spoken(rest: &str) -> String {
    let rest = rest.trim();
    let stop = if rest.ends_with(['.', '!', '?', '…']) {
        ""
    } else {
        "."
    };
    t!("composer-suggestion-spoken", text = format!("{rest}{stop}"))
}

/// The first word of `text` with the space before it: what the next-word key takes.
fn first_word(text: &str) -> &str {
    let start = text.len() - text.trim_start().len();
    let end = text[start..]
        .find(char::is_whitespace)
        .map_or(text.len(), |i| start + i);
    &text[..end]
}

/// `text` as lines: the first `first` wide (what's left of the caret's line), the rest `full`.
/// `fits` says how many bytes of a text fit in a width. A word that fits on no line is broken;
/// a first line too short for the first word is left empty. At most `max` lines: the last one
/// runs on, to be clipped.
fn wrap(
    text: &str,
    first: Pixels,
    full: Pixels,
    max: usize,
    fits: impl Fn(&str, Pixels) -> usize,
) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut width = first;
    while start < text.len() {
        let rest = &text[start..];
        let mut fit = fits(rest, width).min(rest.len());
        while !rest.is_char_boundary(fit) {
            fit -= 1;
        }
        if fit == rest.len() || lines.len() + 1 >= max {
            lines.push(start..text.len());
            break;
        }
        // Back to the last space that fits; the space itself ends the line.
        let cut = if rest[fit..].starts_with(char::is_whitespace) {
            Some(fit)
        } else {
            rest[..fit]
                .char_indices()
                .rev()
                .find(|(_, c)| c.is_whitespace())
                .map(|(i, _)| i)
        };
        let (end, next) = match cut {
            Some(i) => {
                let after = rest[i..].len() - rest[i..].trim_start().len();
                (i, i + after)
            }
            // No space fits. On the caret's line, start on the next instead.
            None if lines.is_empty() && width < full => (0, 0),
            None => {
                let fit = if fit == 0 {
                    rest.chars().next().map_or(1, char::len_utf8)
                } else {
                    fit
                };
                (fit, fit)
            }
        };
        lines.push(start..start + end);
        start += next;
        width = full;
    }
    lines
}

impl Composer {
    /// What a prediction would be for now, or `None` where none is shown or asked for.
    fn prediction_for(&self, cx: &App) -> Option<For> {
        let ws = self.workspace.read(cx);
        if !ws.predictions_on()
            || self.voice.active()
            || self.voice.phase != super::voice::Phase::Idle
            || self.editing.is_some()
            || self.queue_edit.is_some()
            || self.pickers.trigger.is_some()
            || self.pickers.model_open
            || self.stop_open
        {
            return None;
        }
        let state = self.input.read(cx);
        let text = state.value();
        // The caret at the end with nothing selected, and no input method mid-word.
        if state.ime_composing()
            || !state.selected_range().is_empty()
            || state.cursor() != text.len()
            || text.starts_with('/')
        {
            return None;
        }
        let thread = ws.thread_id_in(&self.scope);
        let live = thread.and_then(|id| ws.live.get(id));
        // A card waiting on the user: Tab is the card's, and what's typed may be its answer.
        if live.is_some_and(|l| !l.permissions.is_empty())
            || thread.is_some_and(|id| ws.reply_note(id).is_some())
        {
            return None;
        }
        // Nothing typed: no guess at a whole next message, which was hardly ever right.
        if text.trim().is_empty() {
            return None;
        }
        Some(For {
            draft: self.draft_key.clone(),
            text: text.to_string(),
        })
    }

    /// Whether someone is at this prompt: its window is in front and it has the keyboard. Only
    /// then is a model asked.
    fn attended(&self, window: &Window, cx: &App) -> bool {
        (window.is_window_active() || crate::mascot::force_active())
            && self.input.read(cx).focus_handle(cx).is_focused(window)
    }

    /// The prediction on screen: its text, while it's still for what's there (the same text
    /// with the caret at its end, and nothing that comes first open).
    pub(super) fn shown_prediction(&self, cx: &App) -> Option<&str> {
        let (was, rest) = self.prediction.ghost.as_ref()?;
        (self.prediction_for(cx).as_ref() == Some(was)).then_some(rest.as_str())
    }

    /// Bring the prediction in line with the prompt and the thread: keep it, move it on past
    /// what was typed through it, put it away, or ask for one. Called whenever either changed;
    /// asks nothing of a model itself until the pause is over.
    pub(super) fn sync_prediction(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.prediction_for(cx);
        let ghost = match (self.prediction.ghost.take(), &now) {
            (Some((was, rest)), Some(now)) if was == *now => Some((was, rest)),
            // Typed on through it: what was typed since is how it began.
            (Some((was, rest)), Some(now)) if was.draft == now.draft => {
                self.prediction.fresh = false;
                now.text
                    .strip_prefix(was.text.as_str())
                    .and_then(|typed| rest.strip_prefix(typed))
                    .filter(|left| !left.is_empty())
                    .map(|left| (now.clone(), left.to_string()))
            }
            _ => None,
        };
        let had = ghost.is_some() || self.prediction.asking.is_some();
        self.prediction.ghost = ghost;
        if self.prediction.ghost.is_none() {
            self.ask_for_prediction(now, window, cx);
        } else {
            self.prediction.asking = None;
        }
        self.sync_prediction_look(window, cx);
        if had || self.prediction.ghost.is_some() {
            cx.notify();
        }
    }

    /// With no prediction on screen: show the one already asked for `now`, or ask for it.
    fn ask_for_prediction(
        &mut self,
        now: Option<For>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(now) = now.filter(|now| self.prediction.put_away.as_ref() != Some(now)) else {
            self.prediction.asking = None;
            return;
        };
        if let Some((was, answer)) = &self.prediction.asked
            && *was == now
        {
            self.prediction.ghost = answer.clone().map(|rest| (now, rest));
            self.prediction.fresh = true;
            self.prediction.asking = None;
            return;
        }
        if self.prediction.given_up.as_ref() == Some(&now) {
            self.prediction.asking = None;
            return;
        }
        // Nobody at this prompt: nothing is asked, and a request under way is given up. Coming
        // back to it (the window in front again, the prompt focused) asks then.
        if !self.attended(window, cx) {
            self.prediction.asking = None;
            return;
        }
        if self
            .prediction
            .asking
            .as_ref()
            .is_some_and(|(asking, _)| *asking == now)
        {
            return;
        }
        let stamp = now.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            // Still what's there after the pause, with someone still at it: now the thread is
            // read and the model asked.
            let Ok(Some((model, request))) = this.update_in(cx, |this, window, cx| {
                if !this.attended(window, cx) || this.prediction_for(cx).as_ref() != Some(&stamp) {
                    return None;
                }
                let ws = this.workspace.read(cx);
                let model = ws.predictor()?;
                let turns = ws
                    .thread_id_in(&this.scope)
                    .map(|id| ws.prediction_turns(id))
                    .unwrap_or_default();
                this.prediction.asked_times += 1;
                Some((
                    model,
                    trek_predict::Request {
                        turns,
                        typed: stamp.text.clone(),
                    },
                ))
            }) else {
                return;
            };
            // On Trek's tokio runtime (the helper's pipes and the local server's HTTP are
            // tokio's); the answer comes back over a channel. Dropping this task stops it.
            let (tx, rx) = async_channel::bounded(1);
            let _stop = StopOnDrop(trek_core::runtime().spawn(async move {
                let _ = tx
                    .send(trek_predict::suggest(model.as_ref(), &request).await)
                    .await;
            }));
            // A request that ended without answering was given up, as a cancelled one was.
            let answer = rx.recv().await.unwrap_or(Err(trek_predict::Cancelled));
            let _ = this.update_in(cx, |this, window, cx| {
                this.predicted(stamp, answer, window, cx)
            });
        });
        self.prediction.asking = Some((now, task));
    }

    /// The prompt is looked at anew (it took the keyboard, or its window came to the front):
    /// a request the model gave up on may be asked again.
    pub(super) fn look_at_prediction_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prediction.given_up = None;
        self.sync_prediction(window, cx);
    }

    /// A model's answer for `stamp` is in: text to show, nothing to show, or no answer at all
    /// because the request was given up for a newer one at the model (another pane's, say).
    /// That last isn't kept as an answer: when the prompt is looked at anew, it's asked again.
    fn predicted(
        &mut self,
        stamp: For,
        answer: Result<Option<String>, trek_predict::Cancelled>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prediction.asking = None;
        let Ok(answer) = answer else {
            self.prediction.given_up = Some(stamp);
            cx.notify();
            return;
        };
        self.prediction.given_up = None;
        self.prediction.asked = Some((stamp.clone(), answer.clone()));
        if self.prediction_for(cx).as_ref() == Some(&stamp) {
            self.prediction.ghost = answer.map(|rest| (stamp, rest));
            self.prediction.fresh = true;
        }
        self.sync_prediction_look(window, cx);
        cx.notify();
    }

    /// Tab, or the next-word key: put the prediction (or its first word) into the prompt as
    /// typed text. Whether there was one to take.
    pub(super) fn accept_prediction(
        &mut self,
        word: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(rest) = self.shown_prediction(cx) else {
            return false;
        };
        let taken = if word { first_word(rest) } else { rest }.to_string();
        if taken.len() == rest.len() {
            // All of it taken: nothing more is offered until something else is typed.
            let mut text = self.input.read(cx).value().to_string();
            text.push_str(&taken);
            self.prediction.put_away = Some(For {
                draft: self.draft_key.clone(),
                text,
            });
        }
        // The prompt's own change event follows (`sync_prediction`): typed through, the
        // prediction moves on past what was taken, or is used up.
        self.input.update(cx, |s, cx| s.insert(taken, window, cx));
        cx.notify();
        true
    }

    /// Esc: put the prediction away, and offer nothing more for this text. Whether one was up.
    pub(super) fn dismiss_prediction(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.shown_prediction(cx).is_none() {
            return false;
        }
        self.prediction.put_away = self.prediction.ghost.take().map(|(was, _)| was);
        self.prediction.asking = None;
        self.sync_prediction_look(window, cx);
        cx.notify();
        true
    }

    /// The prompt's rows go back to their own once a prediction that needed more is gone.
    fn sync_prediction_look(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.shown_prediction(cx).is_none() {
            self.set_prediction_rows(0, cx);
        }
    }

    /// Give the prompt the rows a prediction's lines need (0: its own again).
    fn set_prediction_rows(&mut self, rows: usize, cx: &mut Context<Self>) {
        let rows = if rows <= ROWS.0 { 0 } else { rows.min(ROWS.1) };
        if rows != self.prediction.rows {
            self.prediction.rows = rows;
            self.input
                .update(cx, |s, cx| s.set_min_rows(rows.max(ROWS.0), cx));
            cx.notify();
        }
    }

    /// What a screen reader is told of the prediction: a status with nothing on screen, next to
    /// the prompt, that says "Suggestion: …. Tab to accept." It's never the prompt's own value,
    /// which holds only what was typed. A live region while the text is as the model gave it, so
    /// it's said once as it appears; typed on through, it stays to be read but isn't said again
    /// at every key.
    fn prediction_announcer(&self, rest: &str) -> impl IntoElement + use<> {
        div()
            .id("prediction-announcer")
            .absolute()
            .size_0()
            .overflow_hidden()
            .role(Role::Status)
            .when(self.prediction.fresh, |el| {
                el.aria_live(gpui_kit::accesskit::Live::Polite)
            })
            .aria_value(spoken(rest))
    }

    /// The prediction, painted after the textarea with its caret's geometry of this frame: grey
    /// text that wraps as the prompt's own would, then the chip that names Tab while the prompt has the
    /// keyboard. The canvas owns no text, selection or hitbox.
    pub(super) fn prediction_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ghost: SharedString = self.shown_prediction(cx)?.to_string().into();
        let announcer = self.prediction_announcer(&ghost);
        let input = self.input.clone();
        let theme = cx.theme();
        // Grey, as a placeholder is: never the accent, and never ember (that's "needs you").
        let color = theme.muted_foreground.opacity(0.75);
        let chip_color = theme.muted_foreground;
        let chip_fill = look::chip_fill(cx);
        let chip_ring = look::ring(cx);
        let family = theme.font_family.clone();
        let me = cx.entity().downgrade();
        let rows_given = self.prediction.rows;
        // A named element for what checks the app from outside to count; the canvas in it does
        // the drawing.
        Some(
            div()
                .id("prediction")
                .test_support()
                .absolute()
                .size_full()
                .child(announcer)
                .child(
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, cx| {
                            let s = input.read(cx);
                            let Some((caret, height)) = s.cursor_layout() else {
                                return;
                            };
                            let bounds = s.input_bounds();
                            let focused = s.focus_handle(cx).is_focused(window);
                            let scroll = s.scroll_offset().y;
                            let top = caret.top() - (height - caret.size.height) / 2. + scroll;
                            let font_size = window.rem_size() * look::TEXT;
                            let shape = |text: &str, color: Hsla, size: Pixels, window: &Window| {
                                window.text_system().shape_line(
                                    text.to_string().into(),
                                    size,
                                    &[TextRun {
                                        len: text.len(),
                                        font: font(family.clone()),
                                        color,
                                        background_color: None,
                                        underline: None,
                                        strikethrough: None,
                                    }],
                                    None,
                                )
                            };
                            let full = bounds.size.width;
                            let first = (bounds.right() - caret.left()).max(px(0.));
                            let lines = wrap(&ghost, first, full, MAX_LINES, |text, width| {
                                let line = shape(text, color, font_size, window);
                                if line.width() <= width {
                                    text.len()
                                } else {
                                    line.index_for_x(width).unwrap_or(text.len())
                                }
                            });
                            // The chip: a small pill after the last word, on a line of its own when
                            // the last one has no room for it.
                            let chip_size = font_size * 0.82;
                            let accept = t!("composer-suggestion-accept");
                            let label = shape(&accept, chip_color, chip_size, window);
                            let chip_width = label.width() + px(10.);
                            let chip_gap = px(7.);
                            let mut used = lines.len();
                            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                                let mut end = caret.left();
                                for (row, range) in lines.iter().enumerate() {
                                    let x = if row == 0 {
                                        caret.left()
                                    } else {
                                        bounds.left()
                                    };
                                    let line =
                                        shape(&ghost[range.clone()], color, font_size, window);
                                    let y = top + height * row as f32;
                                    let _ = line.paint(
                                        point(x, y),
                                        height,
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    );
                                    end = x + line.width();
                                }
                                if focused {
                                    let last = lines.len().saturating_sub(1);
                                    let (x, row) = if end + chip_gap + chip_width <= bounds.right()
                                    {
                                        (end + chip_gap, last)
                                    } else {
                                        (bounds.left(), last + 1)
                                    };
                                    used = row + 1;
                                    let chip_height = (height - px(4.)).max(px(12.));
                                    let y = top + height * row as f32 + (height - chip_height) / 2.;
                                    let chip =
                                        Bounds::new(point(x, y), size(chip_width, chip_height));
                                    window.paint_quad(quad(
                                        chip,
                                        px(5.),
                                        chip_fill,
                                        px(1.),
                                        chip_ring,
                                        BorderStyle::default(),
                                    ));
                                    let _ = label.paint(
                                        point(x + px(5.), y + (chip_height - height) / 2.),
                                        height,
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    );
                                }
                            });
                            // The rows the prompt needs for it: the caret's row and what follows.
                            let caret_row =
                                ((top - bounds.top() - scroll) / height).round().max(0.) as usize;
                            let needs = caret_row + used;
                            let needs = if needs <= ROWS.0 {
                                0
                            } else {
                                needs.min(ROWS.1)
                            };
                            if needs != rows_given {
                                let me = me.clone();
                                window.defer(cx, move |_, cx| {
                                    let _ = me
                                        .update(cx, |this, cx| this.set_prediction_rows(needs, cx));
                                });
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                )
                .into_any_element(),
        )
    }

    /// Tests and the capture build: the prediction on screen.
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn prediction(&self, cx: &App) -> Option<String> {
        self.shown_prediction(cx).map(String::from)
    }

    /// Tests: how many times a model has been asked for a prediction.
    #[cfg(any(test, feature = "test-support"))]
    pub fn predictions_asked(&self) -> usize {
        self.prediction.asked_times
    }

    /// Tests: a prediction is being waited for (the pause before a model is asked, or its
    /// answer).
    #[cfg(any(test, feature = "test-support"))]
    pub fn prediction_on_its_way(&self) -> bool {
        self.prediction.asking.is_some()
    }

    /// Tests: an input method starts composing `text` at the caret (marked, not yet typed).
    #[cfg(any(test, feature = "test-support"))]
    pub fn compose_with_input_method(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input.update(cx, |s, cx| {
            EntityInputHandler::replace_and_mark_text_in_range(s, None, text, None, window, cx)
        });
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings gpui's `test` attribute in over the built-in one.
    use super::{first_word, spoken, wrap};
    use gpui_kit::{Pixels, px};

    /// Ten points a character.
    fn fits(text: &str, width: Pixels) -> usize {
        let n = (f32::from(width) / 10.).floor() as usize;
        text.char_indices().nth(n).map_or(text.len(), |(i, _)| i)
    }

    fn lines(text: &str, first: f32, full: f32, max: usize) -> Vec<&str> {
        wrap(text, px(first), px(full), max, fits)
            .into_iter()
            .map(|r| &text[r])
            .collect()
    }

    #[test]
    fn a_screen_reader_hears_a_suggestion_and_its_key() {
        assert_eq!(
            spoken(" and show me the result"),
            "Suggestion: and show me the result. Tab to accept."
        );
        assert_eq!(
            spoken("Yes, push it."),
            "Suggestion: Yes, push it. Tab to accept."
        );
        assert_eq!(
            spoken("Does it pass now?"),
            "Suggestion: Does it pass now? Tab to accept."
        );
    }

    #[test]
    fn the_next_word_key_takes_one_word_with_its_space() {
        assert_eq!(first_word(" a timeout for the check."), " a");
        assert_eq!(first_word("tract shapes"), "tract");
        assert_eq!(first_word("  two  spaces"), "  two");
        assert_eq!(first_word("last"), "last");
        assert_eq!(first_word(""), "");
    }

    #[test]
    fn a_prediction_wraps_from_the_caret_then_from_the_left_edge() {
        // All of it fits after the caret.
        assert_eq!(lines("yes, push it", 200., 300., 5), ["yes, push it"]);
        // The caret's line takes what fits; the next lines are full width.
        assert_eq!(
            lines(
                "can you show me more options that are abstract",
                120.,
                200.,
                5
            ),
            ["can you show", "me more options that", "are abstract"]
        );
        // No word fits what's left of the caret's line: it starts on the next.
        assert_eq!(
            lines("abstract shapes", 30., 200., 5),
            ["", "abstract shapes"]
        );
        // A word longer than a whole line is broken rather than lost.
        assert_eq!(lines("abcdefghijkl", 50., 50., 5), ["abcde", "fghij", "kl"]);
        // Past the most lines, the last one runs on (and is clipped by the prompt).
        assert_eq!(
            lines("one two three four five six", 40., 40., 3),
            ["one", "two", "three four five six"]
        );
        assert_eq!(lines("", 100., 100., 5), Vec::<&str>::new());
        // Letters of more than one byte are never split.
        assert_eq!(
            lines("prüfe ähnliche wörter", 60., 90., 5),
            ["prüfe", "ähnliche", "wörter"]
        );
    }
}
