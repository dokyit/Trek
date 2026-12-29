//! Something Trek goes by was changed outside it (`workspace::seals`): one line in the sidebar,
//! and on the Bots and Phone & Machines pages, and the sheet where the owner says what's theirs.

use crate::scale::{radius, text, to_rems};
use crate::time::Since;
use crate::workspace::Workspace;
use crate::workspace::seals::Waits;
use crate::{fluent, palette};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::seal::Doubt;
use trek_core::seal::facts;
use trek_i18n::{Said, t};

const WIDTH: f32 = 520.;

/// What happened, in one sentence; `None` when nothing waits.
pub fn sentence(ws: &Workspace) -> Option<String> {
    if !ws.seal_waiting() && !ws.seal_needs_unlock() {
        return None;
    }
    Some(match ws.seal_doubt() {
        Some(Doubt::Locked) => t!("seal-locked"),
        Some(Doubt::Changed | Doubt::Gone) => t!("seal-changed"),
        Some(Doubt::Elsewhere) => t!("seal-elsewhere"),
        None => match &ws.seal_waits()[..] {
            [Waits::Back(names)] => t!(
                "seal-put-back",
                names = names.join(", "),
                count = names.len()
            ),
            [Waits::Phone(d)] => t!("seal-phone-added", phone = &d.name),
            _ => t!("seal-something"),
        },
    })
}

/// The line, with its one button.
pub fn notice(id: &'static str, ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let line = sentence(ws.read(cx))?;
    let tint = palette::needs_you(cx);
    let ws = ws.clone();
    Some(
        h_flex()
            .id(id)
            .test_support()
            .flex_none()
            .items_start()
            .pl(px(12.))
            .pr(px(6.))
            .py(px(8.))
            .gap(px(8.))
            .rounded(px(fluent::control(radius::BUTTON)))
            .bg(tint.opacity(0.08))
            .text_size(to_rems(text::META))
            .child(
                div().pt(px(2.)).child(
                    Icon::new(crate::assets::Lucide::Shield)
                        .small()
                        .text_color(tint),
                ),
            )
            .child(div().flex_1().min_w_0().child(line))
            .child(
                div().flex_none().child(
                    Button::new(SharedString::from(format!("{id}-review")))
                        .xsmall()
                        .outline()
                        .label(t!("seal-review"))
                        .on_click(move |_, window, cx| open(ws.clone(), window, cx)),
                ),
            )
            .into_any_element(),
    )
}

/// One thing that waits, in words: what it is, what it means, and the two answers.
pub struct Row {
    pub title: String,
    pub lines: Vec<String>,
    pub keep: String,
    /// `None`: there's nothing to undo.
    pub drop: Option<String>,
}

fn shown(lines: &[Said]) -> Vec<String> {
    lines.iter().map(|l| l.shown().into_owned()).collect()
}

pub fn row(ws: &Workspace, w: &Waits) -> Row {
    match w {
        Waits::Phone(d) => {
            let (when, time) = match crate::time::since(d.paired_at) {
                Since::Now => ("now", String::new()),
                Since::Ago(time) => ("ago", time.shown().into_owned()),
                Since::On(date) => ("on", date.shown().into_owned()),
            };
            let kind = if d.is_phone() { "phone" } else { "computer" };
            Row {
                title: d.name.clone(),
                lines: vec![t!("seal-device", kind = kind, when = when, time = time)],
                keep: t!("seal-mine"),
                drop: Some(t!("mobile-unpair")),
            }
        }
        Waits::Bot(b) => {
            let mut lines = vec![t!("seal-bot-on", platform = b.platform.label())];
            lines.extend(shown(&facts::bot_may(b)));
            Row {
                title: b.name.clone(),
                lines,
                keep: t!("seal-mine"),
                drop: Some(t!("settings-remove")),
            }
        }
        Waits::Changed(b) => {
            let mut lines = shown(&match ws.bot(&b.id) {
                Some(mine) => facts::bot_changes(mine, b),
                None => facts::bot_may(b),
            });
            lines.push(t!("seal-bot-meanwhile"));
            Row {
                title: t!("seal-bot-changes", bot = &b.name),
                lines,
                keep: t!("seal-use"),
                drop: Some(t!("seal-undo")),
            }
        }
        Waits::Group(g) => Row {
            title: t!("seal-group", group = &g.name),
            lines: vec![t!("seal-group-bots", count = g.members.len())],
            keep: t!("seal-mine"),
            drop: Some(t!("settings-remove")),
        },
        Waits::Permissions(lines) => Row {
            title: t!("seal-permissions"),
            lines: shown(lines),
            keep: t!("seal-use"),
            drop: Some(t!("seal-undo")),
        },
        Waits::Threads(n, titles) => Row {
            title: t!("seal-threads", count = *n),
            lines: vec![t!(
                "seal-threads-named",
                names = titles
                    .iter()
                    .map(|title| t!("seal-thread", thread = title))
                    .collect::<Vec<_>>()
                    .join(", "),
                more = n.saturating_sub(titles.len())
            )],
            keep: t!("seal-threads-let"),
            drop: Some(t!("seal-threads-ask")),
        },
        Waits::Back(names) => Row {
            title: names.join(", "),
            lines: vec![t!("seal-back")],
            keep: t!("bot-access-changed-ok"),
            drop: None,
        },
    }
}

struct Sheet {
    ws: Entity<Workspace>,
    /// The credential store was being asked, when last looked.
    unlocking: bool,
    _sub: Subscription,
}

/// Open the sheet in `window`.
pub fn open(ws: Entity<Workspace>, window: &mut Window, cx: &mut App) {
    let sheet = cx.new(|cx| Sheet {
        _sub: cx.observe_in(&ws, window, |this: &mut Sheet, ws, window, cx| {
            // Unlocking takes its time, and may be all it needed.
            let ws = ws.read(cx);
            let (now, waits) = (ws.seal.unlocking, ws.seal_waiting());
            if std::mem::replace(&mut this.unlocking, now) && !now && !waits {
                window.close_dialog(cx);
            }
            cx.notify();
        }),
        unlocking: false,
        ws,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(t!("seal-title"))
            .w(px(WIDTH))
            .child(sheet.clone())
    });
}

impl Sheet {
    /// What's done changes what waits; with nothing left, the sheet goes.
    fn act(
        &mut self,
        f: impl FnOnce(&mut Workspace, &mut Context<Workspace>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ws.update(cx, f);
        if !self.ws.read(cx).seal_waiting() {
            window.close_dialog(cx);
        }
    }
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let ws = self.ws.read(cx);
        let locked = ws.seal_doubt() == Some(Doubt::Locked);
        let unlocking = ws.seal.unlocking;
        let waits = ws.seal_waits();
        let intro = match ws.seal_doubt() {
            Some(Doubt::Locked) => t!("seal-intro-locked"),
            Some(Doubt::Elsewhere) => t!("seal-intro-elsewhere"),
            Some(_) => t!("seal-intro-changed"),
            None => t!("seal-intro-program"),
        };
        let rows: Vec<AnyElement> = waits
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let r = row(ws, w);
                let (keep, drop) = (w.clone(), w.clone());
                h_flex()
                    .id(("seal-row", i))
                    .test_support()
                    .items_start()
                    .gap(px(12.))
                    .py(px(8.))
                    .when(i > 0, |el| {
                        el.border_t_1().border_color(theme.border.opacity(0.6))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(div().font_medium().child(r.title))
                            .children(r.lines.into_iter().map(|l| {
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(l)
                            })),
                    )
                    .children(r.drop.map(|label| {
                        Button::new(("seal-drop", i))
                            .small()
                            .ghost()
                            // What it was goes; the other answers only undo a change.
                            .when(
                                matches!(w, Waits::Phone(_) | Waits::Bot(_) | Waits::Group(_)),
                                |b| b.destructive(),
                            )
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let w = drop.clone();
                                this.act(|ws, cx| ws.seal_drop(&w, cx), window, cx)
                            }))
                    }))
                    .child(
                        Button::new(("seal-keep", i))
                            .small()
                            .outline()
                            .label(r.keep)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let w = keep.clone();
                                this.act(|ws, cx| ws.seal_keep(&w, cx), window, cx)
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        let several = rows.len() > 1;
        v_flex()
            .id("seal-review")
            .test_support()
            .gap(px(8.))
            .text_size(px(text::BODY))
            .child(div().text_color(theme.muted_foreground).child(intro))
            .child(
                v_flex()
                    .id("seal-rows")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .when(locked || several, |el| {
                el.child(
                    h_flex()
                        .pt(px(4.))
                        .gap(px(8.))
                        .justify_end()
                        .when(several, |el| {
                            el.child(
                                Button::new("seal-keep-all")
                                    .small()
                                    .outline()
                                    .label(t!("seal-all-mine"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.act(|ws, cx| ws.seal_keep_all(cx), window, cx)
                                    })),
                            )
                        })
                        .when(locked, |el| {
                            el.child(
                                Button::new("seal-unlock")
                                    .small()
                                    .primary()
                                    .label(if unlocking {
                                        t!("seal-waiting")
                                    } else {
                                        t!("managers-unlock")
                                    })
                                    .loading(unlocking)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.act(|ws, cx| ws.seal_unlock(cx), window, cx)
                                    })),
                            )
                        }),
                )
            })
    }
}
