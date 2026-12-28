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
use trek_i18n::t;

const WIDTH: f32 = 520.;

/// What happened, in one sentence; `None` when nothing waits.
pub fn sentence(ws: &Workspace) -> Option<String> {
    if !ws.seal_waiting() && !ws.seal_needs_unlock() {
        return None;
    }
    let store = crate::words::words().your_credential_store;
    Some(match ws.seal_doubt() {
        Some(Doubt::Locked) => format!(
            "Trek couldn't check your bots and phones, as {store} is locked: they wait for you."
        ),
        Some(Doubt::Changed | Doubt::Gone) => {
            "Trek's own record of what you allow was changed outside Trek: your bots and phones wait for you."
                .into()
        }
        Some(Doubt::Elsewhere) => {
            "These bots and phones weren't set up in this Trek: they wait for you.".into()
        }
        None => match &ws.seal_waits()[..] {
            [Waits::Back(names)] => format!(
                "{} {} missing from Trek's files, and Trek put {} back.",
                names.join(", "),
                if names.len() == 1 { "was" } else { "were" },
                if names.len() == 1 { "it" } else { "them" },
            ),
            [Waits::Phone(d)] => format!(
                "A phone, “{}”, was added outside Trek: it can't connect until you say it's yours.",
                d.name
            ),
            _ => "Something was changed outside Trek: it isn't used until you've looked.".into(),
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
                        .label("Review")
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
    pub keep: &'static str,
    /// `None`: there's nothing to undo.
    pub drop: Option<&'static str>,
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub fn row(ws: &Workspace, w: &Waits) -> Row {
    let yours = "It's mine";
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
                keep: yours,
                drop: Some("Unpair"),
            }
        }
        Waits::Bot(b) => {
            let mut lines = vec![format!("A bot on {}.", b.platform.label())];
            lines.extend(facts::bot_may(b));
            Row {
                title: b.name.clone(),
                lines,
                keep: yours,
                drop: Some("Remove"),
            }
        }
        Waits::Changed(b) => {
            let mut lines = match ws.bot(&b.id) {
                Some(mine) => facts::bot_changes(mine, b),
                None => facts::bot_may(b),
            };
            lines.push("Until you choose, it runs as you left it.".into());
            Row {
                title: format!("Changes to {}", b.name),
                lines,
                keep: "Use them",
                drop: Some("Undo them"),
            }
        }
        Waits::Group(g) => Row {
            title: format!("The group chat “{}”", g.name),
            lines: vec![format!("{} bots.", g.members.len())],
            keep: yours,
            drop: Some("Remove"),
        },
        Waits::Permissions(lines) => Row {
            title: "Your permission settings".into(),
            lines: lines.clone(),
            keep: "Use them",
            drop: Some("Undo them"),
        },
        Waits::Threads(n, titles) => Row {
            title: match n {
                1 => "1 thread that runs commands without asking".into(),
                n => format!("{n} threads that run commands without asking"),
            },
            lines: vec![capital(&format!(
                "{}{}. They ask first meanwhile.",
                titles
                    .iter()
                    .map(|t| format!("“{t}”"))
                    .collect::<Vec<_>>()
                    .join(", "),
                match n.saturating_sub(titles.len()) {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                }
            ))],
            keep: "Let them",
            drop: Some("Ask first"),
        },
        Waits::Back(names) => Row {
            title: names.join(", "),
            lines: vec!["Missing from Trek's files, and put back as you left it.".into()],
            keep: "Got it",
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
            .title("Are these yours?")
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
        let store = crate::words::words().your_credential_store;
        let locked = ws.seal_doubt() == Some(Doubt::Locked);
        let unlocking = ws.seal.unlocking;
        let waits = ws.seal_waits();
        let intro = match ws.seal_doubt() {
            Some(Doubt::Locked) => format!(
                "Trek keeps its record of them in {store}, which it can't read just now. Unlock it, or say here which are yours. Nothing is deleted meanwhile."
            ),
            Some(Doubt::Elsewhere) => "They came with this data folder. Keep the ones you know: the others can't do anything until you do.".into(),
            Some(_) => "Trek can't tell which of them you set up, as its record was changed or removed by something else. After moving to a new computer this is normal. Keep the ones you know: the others can't do anything until you do.".into(),
            None => "Another program changed Trek's files, so Trek went by what you last set in it. If that was you, keep the change.".to_string(),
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
                                    .label("They're all mine")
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
                                    .label(if unlocking { "Waiting…" } else { "Unlock" })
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
