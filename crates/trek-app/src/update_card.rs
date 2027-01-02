//! The update card, over the main window: what the updater has to say (`trek_updater::card`), with
//! the version in numerals of Trek's own and a painting that fills in as the download does.
//!
//! It opens only when asked: from the sidebar's row or Settings › Updates. Escape, its cross and a
//! click beside it put it away, and whatever is under way carries on.
//!
//! The painting is made off the main thread, one picture at a time and only when what it shows has
//! changed (`trek_updater::art`). It's never ahead of the download. In a window with no room for
//! it, it goes and the words stay.

use crate::cover::{self, Covered, Sheet, on_screen};
use crate::motion::{self, Presence, QUICK, SURFACE, Spring, UNIT};
use crate::scale::{height, radius, text, to_rems};
use crate::ui;
use crate::updater::art::{self, Cover, Painting};
use crate::updater::card::{Button as Step, Card, Look, Picture, Press};
use crate::updater::wait::Moment;
use crate::workspace::{UpdateAction, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_i18n::t;

/// The words' column, and the room round it.
const WORDS: f32 = 400.;
const EDGE: f32 = 24.;
/// Left round the card in a small window.
const AROUND: f32 = 24.;
/// How long the picture and the numerals take to come in, the first time the card shows them.
const ENTRANCE: Duration = Duration::from_millis(1000);
/// How long the painting takes out of the card and over the window, before Trek quits.
const SPREADS: Duration = Duration::from_millis(570);

/// How long it then stays whole: installing holds the main thread, so a frame of it comes first.
const WHOLE: Duration = Duration::from_millis(60);

/// Trek is about to restart: the painting goes over the window first, then the update goes in.
struct Going {
    /// The whole painting, once it's made, and since when it has been spreading.
    sheet: Option<(Arc<Sheet>, Instant)>,
    _work: Task<()>,
}

/// A picture asked for: which painting, and how far along.
#[derive(Clone, PartialEq)]
struct Ask {
    art: String,
    dark: bool,
    come: art::Come,
    scale: f32,
}

/// The painting, off the main thread: read once, then drawn one picture at a time.
#[derive(Default)]
struct Art {
    painting: Option<(String, bool, Arc<Painting>)>,
    asked: Option<Ask>,
    drawn: Option<(Ask, Arc<RenderImage>)>,
    at_work: Option<Task<()>>,
}

pub struct UpdateCard {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    presence: Presence<()>,
    /// Opened on what this version brought: that's what it shows until it's closed, and then it
    /// has been seen.
    after: bool,
    /// The whole of what changed, in place of the short lines.
    everything: bool,
    opened: Instant,
    /// The download, as far as the picture shows it.
    reached: Spring,
    art: Art,
    notes: ScrollHandle,
    going: Option<Going>,
    _observe: Subscription,
}

impl UpdateCard {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        let now = motion::now(cx);
        UpdateCard {
            _observe: cx.observe(&workspace, |this, _, cx| {
                if this.presence.item().is_some() {
                    cx.notify();
                }
            }),
            workspace,
            focus: cx.focus_handle(),
            restore: None,
            presence: Presence::new(SURFACE).exit_with(QUICK),
            after: false,
            everything: false,
            opened: now,
            reached: Spring::new(SURFACE, UNIT, 0., now),
            art: Art::default(),
            notes: ScrollHandle::new(),
            going: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.presence.is_present()
    }

    /// The keys are the card's, whatever in it had them and is gone.
    pub fn hold_keys(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    /// `whats_new`: what this version brought, rather than what the updater is at.
    pub fn open(&mut self, whats_new: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            return;
        }
        let now = motion::now(cx);
        let ws = self.workspace.read(cx);
        self.after = whats_new;
        self.everything = false;
        self.opened = now;
        self.reached.snap(0., now);
        let moves = ws.motion(cx);
        self.presence.enter((), moves, now);
        self.restore = window.focused(cx);
        self.focus.focus(window, cx);
        self.cover_window(true, cx);
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        // Escape while the painting spreads calls the restart off.
        self.stay(window, cx);
        let moves = self.workspace.read(cx).motion(cx);
        self.presence.exit(moves, motion::now(cx));
        if self.focus.contains_focused(window, cx) {
            match self.restore.take() {
                Some(before) => before.focus(window, cx),
                None => window.blur(cx),
            }
        }
        self.cover_window(false, cx);
        // Seen once the card closes: saying so as it opens would empty the card being read.
        // Not before the notes have come: there was nothing to see.
        if self.after && self.workspace.read(cx).update_changes(true).is_some() {
            self.workspace
                .update(cx, |ws, cx| ws.mark_whats_new_seen(cx));
        }
        cx.notify();
    }

    /// Native views (the browser) hide while a Trek surface is over them, and what the card says
    /// isn't said again in a toast.
    fn cover_window(&self, on: bool, cx: &mut Context<Self>) {
        let says = on && !self.after;
        self.workspace.update(cx, |ws, cx| {
            ws.overlay_open = on;
            ws.update_card_open = says;
            cx.notify();
        });
    }

    fn press(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        match press {
            Press::Close => self.close(window, cx),
            Press::Skip => {
                self.workspace.update(cx, |ws, cx| ws.skip_update(cx));
                self.close(window, cx);
            }
            Press::Do(action)
                if self.workspace.read(cx).motion(cx)
                    && self.workspace.read(cx).restarts_at_once(action, cx) =>
            {
                self.go(action, window, cx)
            }
            Press::Do(action) => {
                self.workspace
                    .update(cx, |ws, cx| ws.run_update_action(action, cx));
                // The rest change what the card says: it stays to say it.
                if matches!(action, UpdateAction::Later | UpdateAction::OpenDownloadPage) {
                    self.close(window, cx);
                }
            }
        }
    }

    /// The painting over the window, then `action`, which restarts Trek. By the clock: a window
    /// hidden meanwhile gets no frames, and the update goes in all the same.
    fn go(&mut self, action: UpdateAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.going.is_some() {
            return;
        }
        let was = Covered::of(window, cx);
        let ws = self.workspace.read(cx);
        let costs = ws.restart_moment(cx);
        let art = ws.update_art(&ws.update_card(self.after, cx).version);
        let painting = self
            .art
            .painting
            .as_ref()
            .filter(|(a, dark, _)| *a == art && *dark == was.dark)
            .map(|(_, _, p)| p.clone());
        let work = cx.spawn_in(window, async move |this, cx| {
            let sheet = cx
                .background_executor()
                .spawn(async move { Sheet::new(&art, painting, &was).map(Arc::new) })
                .await;
            // No painting is no reason to hold the update.
            if let Some(sheet) = sheet {
                let _ = this.update(cx, |this, cx| {
                    let now = motion::now(cx);
                    if let Some(going) = &mut this.going {
                        going.sheet = Some((sheet, now));
                    }
                    cx.notify();
                });
                cx.background_executor()
                    .timer(motion::real_time(motion::scaled(SPREADS) + WHOLE))
                    .await;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.restart(action, costs, window, cx)
            });
        });
        self.going = Some(Going {
            sheet: None,
            _work: work,
        });
        cx.notify();
    }

    /// The update goes in, unless that would now cost more than it did when it was asked for
    /// (`costs`): then, and if it can't go in, the painting comes off the card, which says so.
    fn restart(
        &mut self,
        action: UpdateAction,
        costs: Moment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let leaving = self.workspace.update(cx, |ws, cx| {
            if !ws.restart_moment(cx).costs_more_than(costs) {
                ws.run_update_action(action, cx);
            }
            ws.leaving
        });
        if !leaving {
            self.stay(window, cx);
        }
    }

    fn stay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((sheet, _)) = self.going.take().and_then(|g| g.sheet) {
            sheet.forget(window, cx);
        }
        cx.notify();
    }

    /// The painting as it goes over the window, out of the card at `from`.
    fn spread(
        &self,
        from: [f32; 4],
        window: &Window,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let (sheet, since) = self.going.as_ref()?.sheet.as_ref()?;
        let length = motion::scaled(SPREADS).as_secs_f32().max(f32::EPSILON);
        let since = motion::now(cx).saturating_duration_since(*since);
        let t = (since.as_secs_f32() / length).min(1.);
        if t < 1. {
            window.request_animation_frame();
        }
        let eased = match t < 0.5 {
            true => 4. * t.powi(3),
            false => 1. - (2. - 2. * t).powi(3) / 2.,
        };
        // It takes every press until Trek is gone.
        Some(
            div()
                .id("update-cover")
                .test_support()
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(cover::laid(sheet.clone(), Cover::Spreading(from, eased))),
        )
    }

    /// The picture for `ask`, or the last one drawn while it's being made.
    fn picture(
        &mut self,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let same = |a: &Ask| a.art == ask.art && a.dark == ask.dark;
        // Another painting, or the other theme's: nothing of the one before.
        if let Some((old, _)) = &self.art.drawn
            && !same(old)
            && let Some((_, old)) = self.art.drawn.take()
        {
            cx.drop_image(old, Some(window));
        }
        if self.art.asked.as_ref() != Some(&ask) {
            self.art.asked = Some(ask);
            self.draw_next(window, cx);
        }
        self.art.drawn.as_ref().map(|(_, image)| image.clone())
    }

    /// Draw what was asked for last, if nothing is being drawn.
    fn draw_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = self.art.asked.clone() else {
            return;
        };
        if self.art.at_work.is_some() || self.art.drawn.as_ref().is_some_and(|(d, _)| *d == ask) {
            return;
        }
        let painting = self
            .art
            .painting
            .as_ref()
            .filter(|(art, dark, _)| *art == ask.art && *dark == ask.dark)
            .map(|(_, _, p)| p.clone());
        self.art.at_work = Some(cx.spawn_in(window, async move |this, cx| {
            let made = cx
                .background_executor()
                .spawn({
                    let ask = ask.clone();
                    async move {
                        let painting = match painting {
                            Some(p) => p,
                            None => Arc::new(crate::backgrounds::read_art(&ask.art, ask.dark)?),
                        };
                        let image = on_screen(art::on_card(&painting, ask.come, ask.scale))?;
                        Some((painting, image))
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.art.at_work = None;
                // One that can't be read: the card does without.
                let Some((painting, image)) = made else {
                    return;
                };
                this.art.painting = Some((ask.art.clone(), ask.dark, painting));
                if let Some((_, old)) = this.art.drawn.replace((ask, image)) {
                    cx.drop_image(old, Some(window));
                }
                this.draw_next(window, cx);
                cx.notify();
            });
        }));
    }

    /// Gone: the painting and its picture are let go of.
    fn forget(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, old)) = std::mem::take(&mut self.art).drawn {
            cx.drop_image(old, Some(window));
        }
    }

    /// How much of the picture to show now: the download's own progress, arriving as the card
    /// does. `None`: it's all where it's going.
    fn come(&mut self, picture: Picture, window: &Window, cx: &App) -> art::Come {
        let now = motion::now(cx);
        let moves = self.workspace.read(cx).motion(cx);
        let to = match picture {
            Picture::Dim => 0.,
            Picture::To(p) => p.clamp(0., 1.),
            Picture::Whole => 1.,
        };
        self.reached.set(to, moves, now);
        let t = self.entrance(window, cx);
        let out = |from: f32, to: f32| 1. - (1. - ((t - from) / (to - from)).clamp(0., 1.)).powi(3);
        art::Come {
            dim: out(0., 0.9),
            full: self.reached.frame(now, window).min(out(0.1, 1.)).min(to),
        }
    }

    /// The entrance, 0 to 1.
    fn entrance(&self, window: &Window, cx: &App) -> f32 {
        let length = motion::scaled(ENTRANCE);
        if !self.workspace.read(cx).motion(cx) || length.is_zero() {
            return 1.;
        }
        let since = motion::now(cx).saturating_duration_since(self.opened);
        let t = (since.as_secs_f32() / length.as_secs_f32()).min(1.);
        if t < 1. {
            window.request_animation_frame();
        }
        t
    }

    fn words(&mut self, card: &Card, ink: Hsla, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let changes = ws.update_changes(self.after);
        if self.everything
            && let Some(changes) = changes
        {
            let channel = format!("{:?}", ws.settings.updates.channel);
            return v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(heading(changes.title, ink))
                        .child(
                            div()
                                .text_size(to_rems(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(channel),
                        ),
                )
                .child(ui::releases_notes(
                    "updater-notes",
                    &changes.releases,
                    px(200.),
                    cx,
                ))
                .children(
                    changes
                        .link
                        .map(|(label, url)| ui::web_link("updater-link", label, url, cx)),
                )
                .into_any_element();
        }
        let lines = ws.update_lines(self.after);
        let link = palette_link(cx);
        v_flex()
            .child(heading(card.head.clone(), ink))
            .when(!card.line.is_empty() || card.link.is_some(), |el| {
                el.child(
                    sentence(&card.line)
                        .id("updater-line")
                        .test_support()
                        .aria_label(card.line.clone())
                        .mt(px(2.))
                        .max_w(px(372.))
                        .text_size(to_rems(text::BODY))
                        .line_height(to_rems(19.))
                        .text_color(theme.muted_foreground)
                        .children(card.link.clone().map(|(label, action)| {
                            div()
                                .id("updater-now")
                                .test_support()
                                .role(Role::Button)
                                .aria_label(label.clone())
                                .tab_index(0)
                                .text_color(link)
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.press(Press::Do(action), window, cx)
                                }))
                        })),
                )
            })
            .when(!lines.is_empty(), |el| {
                el.child(
                    v_flex()
                        .id("updater-lines")
                        .test_support()
                        .mt(px(24.))
                        .max_w(px(372.))
                        .gap(px(8.))
                        .text_size(to_rems(text::BODY))
                        .line_height(to_rems(18.))
                        .children(lines.into_iter().map(|line| {
                            h_flex()
                                .items_start()
                                .gap(px(12.))
                                .child(
                                    div()
                                        .flex_none()
                                        .mt(px(7.)) // scale: ok, beside the middle of the first line
                                        .size(px(4.))
                                        .bg(theme.muted_foreground),
                                )
                                .child(div().flex_1().min_w_0().child(line))
                        })),
                )
            })
            .when(changes.is_some(), |el| {
                el.child(
                    div().flex().mt(px(12.)).child(
                        div()
                            .id("updater-everything")
                            .test_support()
                            .role(Role::Button)
                            .aria_label(t!("updater-card-everything"))
                            .tab_index(0)
                            .text_size(to_rems(text::BODY))
                            .text_color(link)
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .child(t!("updater-card-everything"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.everything = true;
                                this.hold_keys(window, cx);
                                cx.notify();
                            })),
                    ),
                )
            })
            .into_any_element()
    }

    fn step(&self, i: usize, step: Step, busy: bool, cx: &mut Context<Self>) -> Button {
        // The names the checks know them by: by what they do, whatever they say.
        let id = match step.press {
            Press::Close => "updater-close",
            Press::Skip => "updater-skip",
            Press::Do(UpdateAction::Later) => "updater-later",
            Press::Do(_) if i == 0 => "updater-action",
            Press::Do(_) => "updater-secondary",
        };
        Button::new(id)
            .h(px(height::REGULAR))
            .map(|b| match step.look {
                Look::Main => b.primary(),
                Look::Outline => b.outline(),
                Look::Plain | Look::Quiet => b.ghost(),
            })
            .when(step.look == Look::Quiet, |b| {
                b.text_color(cx.theme().muted_foreground)
            })
            .loading(busy)
            .disabled(busy)
            .label(step.label)
            .on_click(cx.listener(move |this, _, window, cx| this.press(step.press, window, cx)))
    }
}

/// Blue, as the card's filled button is: ember is for what needs the user.
fn palette_link(cx: &App) -> Hsla {
    cx.theme().primary
}

fn heading(words: String, ink: Hsla) -> Div {
    div()
        .text_size(to_rems(text::HEADING))
        .line_height(to_rems(24.))
        .font_semibold()
        .text_color(ink)
        .child(words)
}

/// A sentence laid out word by word, so a link can follow its last one on the same line.
fn sentence(words: &str) -> Div {
    h_flex()
        .flex_wrap()
        .gap_x(rems(0.25)) // scale: ok, a space between words
        .children(words.split_whitespace().map(|w| div().child(w.to_string())))
}

/// The version in numerals, growing in from the left as the card opens (`t`, 0 to 1).
fn numerals(version: &str, room: f32, ink: Hsla, t: f32) -> impl IntoElement {
    let set = art::numerals(version, room);
    let (width, tall) = (set.width, art::NUMERALS_TALL);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let scale = window.scale_factor();
            let snap = |v: f32| px((v * scale).round() / scale);
            for [x, y, w, h] in &set.squares {
                // Each row grows to its size as the entrance passes it.
                let come = ((t * 1.75 - x / width.max(1.) * 0.9) / 0.35).clamp(0., 1.);
                if come <= 0. {
                    continue;
                }
                let (left, top) = (snap(*x), snap(y + h * (1. - come) / 2.));
                let right = snap(x + w * come);
                let bottom = snap(y + h * (1. + come) / 2.);
                let corner = bounds.origin + point(left, top);
                window.paint_quad(gpui_kit::fill(
                    Bounds::new(corner, size(right - left, bottom - top)),
                    ink,
                ));
            }
        },
    )
    .w(px(width))
    .h(px(tall))
}

impl Render for UpdateCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(t) = self.presence.sample(motion::now(cx), window) else {
            self.forget(window, cx);
            return div().into_any_element();
        };
        let closing = !self.is_open();
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let card = self.workspace.read(cx).update_card(self.after, cx);
        let room = window.viewport_size();
        // The words alone where the picture has no room.
        let pictured = room.width >= px(art::CARD_WIDE + 2. * AROUND);
        let wide = match pictured {
            true => px(art::CARD_WIDE),
            false => px(WORDS + 2. * EDGE).min(room.width - px(2. * AROUND)),
        };
        let tall = px(art::CARD_TALL).min(room.height - px(2. * AROUND));
        let come = self.come(card.picture, window, cx);
        let picture = if pictured {
            let scale = window.scale_factor();
            let art = self.workspace.read(cx).update_art(&card.version);
            // Steps too small to see aren't worth a picture each.
            let step = |v: f32| (v * 500.).floor() / 500.;
            let ask = Ask {
                art,
                dark,
                come: art::Come {
                    dim: step(come.dim),
                    full: step(come.full),
                },
                scale,
            };
            self.picture(ask, window, cx).map(|image| {
                let size = image.size(0);
                img(ImageSource::Render(image))
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(size.width.0 as f32 / scale))
                    .h(px(size.height.0 as f32 / scale))
                    .rounded_tr(px(radius::CARD))
                    .rounded_br(px(radius::CARD))
            })
        } else {
            None
        };
        let ink: Hsla = match dark {
            true => rgb(0xF3EEE6).into(),
            false => theme.foreground,
        };
        let numbers_wide = art::NUMERALS_WIDE.min(f32::from(wide) - 2. * EDGE);
        let entrance = self.entrance(window, cx);
        // Pressed: nothing else is, while the painting is made.
        let busy = card.busy || self.going.is_some();
        let words = self.words(&card, theme.foreground, cx);
        let steps: Vec<AnyElement> = if self.everything {
            vec![
                Button::new("updater-back")
                    .h(px(height::REGULAR))
                    .outline()
                    .label(t!("updater-card-back"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.everything = false;
                        this.hold_keys(window, cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        } else {
            card.buttons
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    self.step(i, s.clone(), busy && i == 0, cx)
                        .into_any_element()
                })
                .collect()
        };
        let cross = Button::new("updater-cross")
            .ghost()
            .small()
            .icon(Icon::new(IconName::Close).text_color(ink))
            .tooltip(t!("updater-card-close"))
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
        let surface = div()
            .id("update-card")
            .test_support()
            .role(Role::Dialog)
            .aria_label(format!("Trek {}: {}", card.version, card.head))
            .occlude()
            .relative()
            .w(wide)
            .h(tall)
            .when(t < 1., |el| el.opacity(t).mt(px(8. * (1. - t)))) // scale: ok, eased into place
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.foreground)
            .shadow_xl()
            .overflow_hidden()
            .children(picture)
            .child(
                v_flex()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(px(WORDS + EDGE).min(wide))
                    .pl(px(EDGE))
                    .pt(px(24.))
                    .pb(px(EDGE))
                    .child(div().flex_none().child(numerals(
                        &card.version,
                        numbers_wide,
                        ink,
                        entrance,
                    )))
                    .child(
                        div()
                            .id("updater-words")
                            .mt(px(16.))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.notes)
                            .child(words),
                    )
                    .child(h_flex().flex_none().pt(px(12.)).gap(px(8.)).children(steps)),
            )
            .child(div().absolute().top(px(12.)).right(px(12.)).child(cross));
        let (x, y) = (
            f32::from(room.width - wide) / 2.,
            f32::from(room.height - tall) / 2.,
        );
        let from = [x, y, x + f32::from(wide), y + f32::from(tall)];
        let spread = self.spread(from, window, cx);
        let overlay = div()
            .id("update-overlay")
            .test_support()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.overlay.opacity(t))
            .when(!closing, |el| {
                el.occlude()
                    .track_focus(&self.focus)
                    .key_context("UpdateCard")
                    .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                        if ev.keystroke.key == "escape" {
                            // From the whole of what changed, back to the card first.
                            match std::mem::take(&mut this.everything) {
                                true => cx.notify(),
                                false => this.close(window, cx),
                            }
                            cx.stop_propagation();
                        }
                    }))
                    .on_action(
                        cx.listener(|this, _: &crate::CloseTab, window, cx| this.close(window, cx)),
                    )
                    .on_action(cx.listener(|this, _: &crate::CloseWindow, window, cx| {
                        this.close(window, cx)
                    }))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            })
            .child(surface)
            .children(spread);
        // Going, it's inert: a click reaches what's under it.
        if closing {
            motion::inert(overlay).into_any_element()
        } else {
            overlay.into_any_element()
        }
    }
}
