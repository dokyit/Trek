//! The card for what a remote server asks the person before it does something their agent called it
//! for (`workspace::server_asks`): who asks, the server's message as its own words, and exactly
//! the choices or fields that came (`trek_core::server_form`). A single pick is a row of buttons,
//! answered by one click; anything else is a small form. The thread and the editor's side bar
//! draw the same one.

use crate::fluent;
use crate::palette;
use crate::scale::{radius, text, to_rems};
use crate::thread_view::CardRead;
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Map, Value};
use std::time::{Duration, Instant};
use trek_agents::Decision;
use trek_core::server_form::{Choice, Field, Kind, ServerForm};

/// The tallest the server's message grows before it scrolls.
const MESSAGE_MAX: f32 = 220.;
/// The tallest its fields do.
const FIELDS_MAX: f32 = 320.;
/// A line of the message: what's left of it when the fields need the room.
const MESSAGE_MIN: f32 = 34.;
/// With less than this for the whole card, all but its name, its question and its buttons
/// scrolls as one; and the least it's ever given.
const TIGHT: f32 = 300.;
const TALL_MIN: f32 = 180.;
/// A card that has only just come up takes no click yet: it may have come up under one meant for
/// what was there before, such as the first of two questions.
const CLICK_GUARD: Duration = Duration::from_millis(if cfg!(any(test, feature = "test-support")) {
    0
} else {
    400
});

/// A view's height, as last laid out (zero before the first).
pub type Room = std::rc::Rc<std::cell::Cell<Pixels>>;

pub struct ServerCard {
    workspace: Entity<Workspace>,
    thread: String,
    request_id: String,
    form: ServerForm,
    /// The height of the view it's in, as last laid out (`ThreadView::room`). None in the
    /// editor's side bar, which is narrower too.
    room: Option<Room>,
    /// The text and number fields, by their place in the form.
    inputs: Vec<(usize, Entity<InputState>, Subscription)>,
    /// What's picked in the others, by the server's names.
    picked: Map<String, Value>,
    error: Option<String>,
    read: Option<CardRead>,
    read_fields: Option<CardRead>,
    up: Instant,
    /// On the buttons: Tab from the composer lands on the first.
    focus: FocusHandle,
}

impl ServerCard {
    /// The card for `request_id` of `thread`: the one in `kept`, or a new one put there. What's
    /// asked is part of which card it is: an answer is for the question that was read.
    #[allow(clippy::too_many_arguments)]
    pub fn of<T: 'static>(
        kept: &mut Option<Entity<ServerCard>>,
        workspace: &Entity<Workspace>,
        thread: &str,
        request_id: &str,
        form: ServerForm,
        room: Option<Room>,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Entity<ServerCard> {
        if let Some(card) = kept {
            let is = card.read(cx);
            if is.thread == thread && is.request_id == request_id && is.form == form {
                return card.clone();
            }
        }
        let workspace = workspace.clone();
        let card = cx.new(|cx| {
            let mut card = ServerCard {
                workspace,
                thread: thread.to_string(),
                request_id: request_id.to_string(),
                form,
                room,
                inputs: vec![],
                picked: Map::new(),
                error: None,
                read: None,
                read_fields: None,
                up: Instant::now(),
                focus,
            };
            card.fill_in(window, cx);
            card
        });
        kept.insert(card).clone()
    }

    fn compact(&self) -> bool {
        self.room.is_none()
    }

    /// The tallest it may be: its message and fields give way and scroll, so what answers it is
    /// always on screen, over the composer.
    fn tall(&self, window: &Window) -> Pixels {
        let guess = window.viewport_size().height;
        match &self.room {
            Some(room) if room.get() > px(0.) => room.get() - px(20.),
            Some(_) => guess * 0.6,
            None => (guess * 0.5).min(px(420.)),
        }
        .max(px(TALL_MIN))
    }

    /// What the server suggests is filled in, in a form: never a choice it would keep, which is
    /// the person's to pick.
    fn fill_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.buttons().is_some() {
            return;
        }
        for (n, field) in self.form.fields.clone().iter().enumerate() {
            match &field.kind {
                Kind::Text { format, .. } => {
                    let hint = match format.as_deref() {
                        Some("email") => "name@example.com",
                        Some("uri") => "https://",
                        Some("date") => "2026-12-24",
                        Some("date-time") => "2026-12-24T09:30:00Z",
                        _ => "",
                    };
                    let said = field.default.as_ref().and_then(|v| v.as_str());
                    self.input(n, hint, said.unwrap_or_default(), window, cx);
                }
                Kind::Number { .. } => {
                    let said = field.default.as_ref().map(|v| v.to_string());
                    self.input(n, "", &said.unwrap_or_default(), window, cx);
                }
                Kind::YesNo | Kind::Choice { .. } | Kind::Several { .. } => {
                    let mut given = Map::new();
                    given.extend(field.default.clone().map(|v| (field.key.clone(), v)));
                    if !field.lasting && !self.form.picks_lasting(&given) {
                        self.picked.extend(given);
                    }
                }
            }
        }
    }

    fn input(
        &mut self,
        n: usize,
        hint: &'static str,
        said: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let said = said.to_string();
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(hint)
                .default_value(said)
        });
        let watch = cx.subscribe_in(
            &state,
            window,
            |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::PressEnter { .. } => this.send(cx),
                InputEvent::Change => {
                    this.error = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        self.inputs.push((n, state, watch));
    }

    /// What's filled in and picked so far.
    fn given(&self, cx: &App) -> Map<String, Value> {
        let mut given = self.picked.clone();
        for (n, state, _) in &self.inputs {
            let field = &self.form.fields[*n];
            match field.typed(&state.read(cx).value()) {
                Value::Null => {}
                value => {
                    given.insert(field.key.clone(), value);
                }
            }
        }
        given
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let given = self.given(cx);
        self.answer(given, cx);
    }

    fn answer(&mut self, given: Map<String, Value>, cx: &mut Context<Self>) {
        if self.up.elapsed() < CLICK_GUARD {
            return;
        }
        let (thread, request_id) = (self.thread.clone(), self.request_id.clone());
        let answered = (self.workspace).update(cx, |ws, cx| {
            ws.server_answer(&thread, &request_id, &given, cx)
        });
        self.error = answered.err();
        cx.notify();
    }

    /// Closed without an answer: nothing is sent, and nothing is done.
    fn close(&mut self, cx: &mut Context<Self>) {
        let (thread, request_id) = (self.thread.clone(), self.request_id.clone());
        (self.workspace).update(cx, |ws, cx| {
            ws.respond(&thread, &request_id, Decision::Deny, cx)
        });
    }

    /// The whole question as buttons: the server's no first, what it would keep next, and the yes
    /// for this once last, as Trek's own cards have them.
    fn buttons(&self, lasting: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (field, choices) = self.form.buttons()?;
        let key = field.key.clone();
        // With no no among them they're alternatives, and none is the one to press.
        let a_yes_or_no = choices.iter().any(|c| c.no);
        let main = (choices.iter())
            .position(|c| a_yes_or_no && !c.no && !c.lasting)
            .filter(|_| a_yes_or_no);
        let mut order: Vec<usize> = (0..choices.len()).collect();
        if a_yes_or_no {
            order.sort_by_key(|n| match &choices[*n] {
                c if c.no => 0,
                _ if Some(*n) == main => 2,
                _ => 1,
            });
        }
        let buttons = order.into_iter().map(|n| {
            let choice = &choices[n];
            let (key, value) = (key.clone(), choice.value.clone());
            let button = Button::new(("server-choice", n)).label(choice.title.clone());
            let button = self.sized(button);
            match () {
                _ if choice.no => button.ghost().map(card_button),
                _ if Some(n) == main => crate::ui::ember_button(button, cx),
                _ => chip(button, cx),
            }
            .disabled(choice.lasting && !lasting)
            .on_click(cx.listener(move |this, _, _, cx| {
                let given = Map::from_iter([(key.clone(), Value::from(value.clone()))]);
                this.answer(given, cx);
            }))
        });
        Some(
            h_flex()
                .gap_2()
                .justify_end()
                .flex_wrap()
                .children(buttons)
                .track_focus(&self.focus)
                .into_any_element(),
        )
    }

    fn sized(&self, button: Button) -> Button {
        match self.compact() {
            true => button.xsmall(),
            false => button.small(),
        }
    }

    /// The form's fields, each with its name over it.
    fn fields(&self, lasting: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let mut out = v_flex().gap(px(12.));
        for (n, field) in self.form.fields.iter().enumerate() {
            let named = match field.required {
                true => field.title.clone(),
                false => format!("{} (optional)", field.title),
            };
            let takes: AnyElement = match &field.kind {
                Kind::Text { .. } | Kind::Number { .. } => {
                    let state = self.inputs.iter().find(|(at, ..)| *at == n);
                    let Some((_, state, _)) = state else { continue };
                    Input::new(state)
                        .id(("server-field", n))
                        .small()
                        .when(fluent::WINDOWS, |i| i.rounded(px(fluent::CONTROL_RADIUS)))
                        .into_any_element()
                }
                Kind::YesNo => h_flex()
                    .gap(px(6.))
                    .children([("Yes", true), ("No", false)].map(|(label, value)| {
                        let open = lasting || !field.lasting || !value;
                        self.pick(n, field, value as usize, label, value.into(), open, cx)
                            .flex_1()
                    }))
                    .into_any_element(),
                Kind::Choice { choices } | Kind::Several { choices, .. } => v_flex()
                    .gap(px(6.))
                    .children(choices.iter().enumerate().map(|(at, c): (usize, &Choice)| {
                        let open = lasting || !c.lasting;
                        self.pick(n, field, at, &c.title, c.value.clone().into(), open, cx)
                    }))
                    .into_any_element(),
            };
            out = out.child(
                v_flex()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(to_rems(text::LABEL))
                            .font_medium()
                            .child(named),
                    )
                    .when(!field.about.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(field.about.clone()),
                        )
                    })
                    .child(takes),
            );
        }
        out
    }

    /// One thing to pick in field `n`: a row with a dot, or a box when several may be.
    #[allow(clippy::too_many_arguments)]
    fn pick(
        &self,
        n: usize,
        field: &Field,
        at: usize,
        label: &str,
        value: Value,
        open: bool,
        cx: &mut Context<Self>,
    ) -> impl Styled + IntoElement + use<> {
        let theme = cx.theme().clone();
        let accent = palette::accent(cx);
        let several = matches!(field.kind, Kind::Several { .. });
        let on = match self.picked.get(&field.key) {
            Some(Value::Array(all)) => all.contains(&value),
            Some(one) => *one == value,
            None => false,
        };
        let key = field.key.clone();
        let mark = div()
            .size(px(14.))
            .flex_none()
            .map(|el| match several {
                true => el.rounded(px(radius::TAG)),
                false => el.rounded_full(),
            })
            .border_1()
            .border_color(match on {
                true => accent,
                false => theme.foreground.opacity(0.3),
            })
            .flex()
            .items_center()
            .justify_center()
            .when(on, |el| {
                el.child(
                    div()
                        .size(px(7.))
                        .when(!several, |d| d.rounded_full())
                        // scale: ok, the box's mark, a glyph
                        .when(several, |d| d.rounded(px(1.)))
                        .bg(accent),
                )
            });
        h_flex()
            .id(SharedString::from(format!("server-pick-{n}-{at}")))
            .test_support()
            .role(match several {
                true => Role::CheckBox,
                false => Role::RadioButton,
            })
            .aria_label(label.to_string())
            .aria_toggled(match on {
                true => gpui_kit::accesskit::Toggled::True,
                false => gpui_kit::accesskit::Toggled::False,
            })
            .px(px(12.))
            .py(px(6.))
            .gap(px(8.))
            .rounded(px(fluent::control(radius::BUTTON)))
            .border_1()
            .border_color(match on {
                true => accent.opacity(0.7),
                false => theme.foreground.opacity(0.1),
            })
            .when(on, |el| el.bg(accent.opacity(0.08)))
            .child(mark)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(to_rems(text::LABEL))
                    .child(label.to_string()),
            )
            .map(|el| match open {
                false => el.opacity(0.5),
                true => el
                    .cursor_pointer()
                    .when(!on, |el| el.hover(|s| s.bg(theme.foreground.opacity(0.04))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.error = None;
                        let was = this.picked.remove(&key);
                        let now = match (several, was) {
                            (false, _) => Some(value.clone()),
                            (true, Some(Value::Array(mut all))) => {
                                match all.iter().position(|v| *v == value) {
                                    Some(at) => {
                                        all.remove(at);
                                    }
                                    None => all.push(value.clone()),
                                }
                                (!all.is_empty()).then_some(Value::Array(all))
                            }
                            (true, _) => Some(Value::Array(vec![value.clone()])),
                        };
                        this.picked.extend(now.map(|v| (key.clone(), v)));
                        cx.notify();
                    })),
            })
    }
}

/// A button in a card is as tall as a Windows control there.
fn card_button(button: Button) -> Button {
    match fluent::WINDOWS {
        true => button.rounded(px(fluent::CONTROL_RADIUS)).h(px(28.)),
        false => button,
    }
}

/// A card's second choice: outlined, with a chip's fill on Windows.
fn chip(button: Button, cx: &App) -> Button {
    let theme = cx.theme();
    card_button(button.outline()).when(fluent::WINDOWS, |b| {
        b.bg(theme.foreground.opacity(0.06))
            .border_color(fluent::stroke(theme.border, cx))
    })
}

impl Render for ServerCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = self.form.clone();
        let seen = CardRead::look(
            &mut self.read,
            &self.request_id,
            !form.message.is_empty() || !form.fields.is_empty(),
            window,
            cx,
        );
        let boxes = form.buttons().is_none() && !form.fields.is_empty();
        let seen_fields =
            CardRead::look(&mut self.read_fields, &self.request_id, boxes, window, cx);
        let ws = self.workspace.read(cx);
        let waiting = (ws.live.get(&self.thread)).map_or(0, |l| l.permissions.len());
        let lasting = ws.takes_lasting(&self.thread);
        let width = ws.column();
        let theme = cx.theme().clone();
        let quiet = |words: String| {
            div()
                .text_size(to_rems(text::META))
                .text_color(theme.muted_foreground)
                .child(words)
        };
        let tone = palette::needs_you(cx);
        let tall = self.tall(window);
        let tight = tall < px(TIGHT);
        let buttons = self.buttons(lasting, cx);
        // One pick's own name goes over its buttons, where the question is read before them.
        let asked = form.buttons().map(|(field, _)| {
            v_flex()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .font_medium()
                        .child(field.title.clone()),
                )
                .when(!field.about.is_empty(), |el| {
                    el.child(quiet(field.about.clone()))
                })
        });
        let fields = (buttons.is_none() && !form.fields.is_empty())
            .then(|| self.fields(lasting, cx))
            .map(|fields| {
                div()
                    .id("server-form")
                    .test_support()
                    .when(!tight, |el| {
                        el.max_h(px(FIELDS_MAX))
                            .overflow_y_scroll()
                            .track_scroll(&seen_fields.scroll)
                    })
                    .child(fields)
            });
        let kept = form.lasts().then(|| match lasting {
            true => format!("An “always” choice is kept at {}, not in Trek.", form.from),
            false => format!(
                "An “always” choice is kept at {}, not in Trek. It's made on the computer this \
                 thread runs on.",
                form.from
            ),
        });
        let buttons = buttons.unwrap_or_else(|| {
            let ready = form.check(&self.given(cx)).is_ok();
            let answer = self.sized(Button::new("server-answer"));
            h_flex()
                .gap_2()
                .justify_end()
                .child(
                    self.sized(Button::new("server-cancel"))
                        .ghost()
                        .map(card_button)
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                )
                .child(
                    crate::ui::ember_button(answer, cx)
                        .label(match form.fields.is_empty() {
                            true => "Continue",
                            false => "Answer",
                        })
                        // What's missing is said when they press it; nothing filled in at all
                        // needs no words.
                        .disabled(!ready && self.given(cx).is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
                )
                .track_focus(&self.focus)
                .into_any_element()
        });
        let more = seen
            .more
            .then(|| quiet("There's more: scroll to read it all".into()));
        let again = form.again.then(|| {
            quiet(format!(
                "{} asks again: what it asked before ran out, or it has more to ask.",
                form.from
            ))
        });
        let message = (!form.message.is_empty()).then(|| {
            div()
                .id("server-message")
                .test_support()
                .when(!tight, |el| {
                    el.min_h(px(MESSAGE_MIN))
                        .max_h(px(MESSAGE_MAX))
                        .overflow_y_scroll()
                        .track_scroll(&seen.scroll)
                })
                .px(px(12.))
                .py(px(8.))
                .rounded(px(fluent::control(theme.radius.as_f32())))
                .bg(theme.muted)
                .text_size(to_rems(text::LABEL))
                .line_height(relative(1.5))
                .child(form.message.clone())
        });
        let mut kept = kept.map(quiet);
        let gap = px(if tight { 6. } else { 10. });
        let body: Vec<AnyElement> = match tight {
            true => vec![
                div()
                    .id("server-body")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&seen.scroll)
                    .child(
                        v_flex()
                            .gap(gap)
                            .children(again)
                            .children(message)
                            .children(fields)
                            .children(kept.take()),
                    )
                    .into_any_element(),
            ]
            .into_iter()
            .chain(more.map(|m| m.into_any_element()))
            .collect(),
            false => (again.map(|e| e.into_any_element()).into_iter())
                .chain(message.map(|e| e.into_any_element()))
                .chain(more.map(|e| e.into_any_element()))
                .chain(fields.map(|e| e.into_any_element()))
                .chain((boxes && seen_fields.more).then(|| {
                    quiet("There's more to fill in: scroll to see it all".into())
                        .id("server-more-fields")
                        .test_support()
                        .into_any_element()
                }))
                .collect(),
        };
        v_flex()
            .id("server-card")
            .test_support()
            .w_full()
            .when(!self.compact(), |el| el.max_w(width))
            .max_h(tall)
            .gap(gap)
            .p(px(if self.compact() { 10. } else { 12. }))
            .rounded(px(fluent::surface(theme.radius_lg.as_f32())))
            .border_1()
            .border_color(fluent::stroke(tone.opacity(0.6), cx))
            .bg(tone.opacity(0.07))
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        Icon::new(crate::assets::Lucide::ShieldCheck)
                            .small()
                            .mt(px(2.))
                            .text_color(palette::needs_you_text(cx)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .text_size(to_rems(text::LABEL))
                                    .child({
                                        // The tool by its own name, for who wants to know.
                                        let tool = SharedString::from(form.tool.clone());
                                        div()
                                            .id("server-title")
                                            .min_w_0()
                                            .font_semibold()
                                            .child(form.title())
                                            .tooltip(move |window, cx| {
                                                Tooltip::new(tool.clone()).build(window, cx)
                                            })
                                    })
                                    .when(waiting > 1, |el| {
                                        el.child(
                                            div()
                                                .flex_none()
                                                .text_color(theme.muted_foreground)
                                                .child(format!("1 of {waiting}")),
                                        )
                                    }),
                            )
                            .children(form.account.clone().map(quiet)),
                    )
                    .child(
                        Button::new("server-close")
                            .xsmall()
                            .ghost()
                            .flex_none()
                            .icon(
                                Icon::new(crate::assets::Lucide::X)
                                    .text_color(theme.muted_foreground),
                            )
                            .tooltip("Close: nothing is done")
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
            .children(body)
            .children(asked)
            .children(self.error.clone().map(|why| {
                div()
                    .id("server-error")
                    .test_support()
                    .text_size(to_rems(text::META))
                    .text_color(theme.danger)
                    .child(why)
            }))
            .child(buttons)
            .children(kept)
    }
}

/// A request's card coming in, as the approval's does: once per request, and where it stands when
/// nothing moves.
pub fn coming_in(request_id: &str, rise: bool, card: Div) -> AnyElement {
    card.with_animation(
        SharedString::from(format!("server-in-{request_id}")),
        crate::motion::timed(crate::motion::ENTER),
        move |el, t| {
            el.opacity(t).mt(px(match rise {
                true => crate::motion::RISE * (1. - t),
                false => 0.,
            }))
        },
    )
    .into_any_element()
}
