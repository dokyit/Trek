//! A bot's Activity, in its settings: what it did and when, with Undo where that can be put back.
//! Muse looks far more often than it does anything, so what it only looked at, one after the
//! other, is one line that opens.

use super::{BotsView, caption, section};
use crate::scale::{text, to_rems};
use crate::workspace::WorkspaceEvent;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use trek_core::bots::LogEntry;
use trek_i18n::t;

/// The most of it that's read: what's folded takes no room.
pub(super) const MOST: usize = 150;

/// `entries` as lines: one each, or a run of them that changed nothing and went as they should.
fn lines(entries: &[LogEntry]) -> Vec<Range<usize>> {
    let quiet = |e: &LogEntry| e.minor && !e.failed;
    let mut out: Vec<Range<usize>> = vec![];
    for (n, e) in entries.iter().enumerate() {
        match out.last_mut() {
            Some(run) if quiet(e) && quiet(&entries[run.start]) => run.end = n + 1,
            _ => out.push(n..n + 1),
        }
    }
    out
}

impl BotsView {
    /// `entries`, newest first, under its heading.
    pub(super) fn activity(&self, entries: &[LogEntry], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = vec![];
        for run in lines(entries) {
            if run.len() > 1 {
                // New ones join a run at its start: it's known by where it began.
                let began = entries[run.end - 1].at;
                let open = self.looks_open.contains(&began);
                rows.push(looks(&entries[run.start], run.len(), open, began, cx));
                if !open {
                    continue;
                }
            }
            rows.extend(run.map(|n| entry(n, &entries[n], cx)));
        }
        vec![
            section(t!("managers-activity"), cx),
            v_flex()
                .id("bot-activity")
                .test_support()
                .gap(px(4.))
                .when(rows.is_empty(), |el| {
                    el.child(caption(t!("managers-activity-none"), cx))
                })
                .children(rows)
                .into_any_element(),
        ]
    }
}

fn when(at: i64, cx: &App) -> Div {
    div()
        .w(px(70.))
        .flex_none()
        .text_size(to_rems(text::META))
        .text_color(cx.theme().muted_foreground)
        .child(crate::time::relative(at))
}

/// The line `n` looks fold into.
fn looks(
    newest: &LogEntry,
    n: usize,
    open: bool,
    began: i64,
    cx: &mut Context<BotsView>,
) -> AnyElement {
    let theme = cx.theme().clone();
    h_flex()
        .id(("activity-looks", began as u64))
        .test_support()
        .role(Role::Button)
        .aria_expanded(open)
        .gap(px(8.))
        .cursor_pointer()
        .text_color(theme.muted_foreground)
        .hover(|s| s.text_color(theme.foreground))
        .child(when(newest.at, cx))
        .child(
            h_flex()
                .gap(px(4.))
                .text_size(px(text::LABEL))
                .child(t!("bot-activity-looks", count = n))
                .child(
                    Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .xsmall(),
                ),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.looks_open.remove(&began) {
                this.looks_open.insert(began);
            }
            cx.notify();
        }))
        .into_any_element()
}

fn entry(n: usize, e: &LogEntry, cx: &mut Context<BotsView>) -> AnyElement {
    h_flex()
        .gap(px(8.))
        .items_start()
        .child(when(e.at, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(text::LABEL))
                .when(e.failed, |el| el.text_color(crate::palette::failed(cx)))
                .child(e.text.shown().into_owned()),
        )
        .when(e.undone, |el| {
            el.child(
                div()
                    .flex_none()
                    // In line with the Undo buttons' words.
                    .pr(px(4.))
                    .text_size(px(text::LABEL))
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("bot-activity-undone")),
            )
        })
        .when(e.undo.is_some() && !e.undone, |el| {
            let entry = e.clone();
            el.child(
                Button::new(("activity-undo", n))
                    .xsmall()
                    .ghost()
                    .label(t!("toast-undo"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| {
                            if let Err(message) = ws.muse_undo(&entry, cx) {
                                cx.emit(WorkspaceEvent::Failure {
                                    message: message.shown().into_owned(),
                                });
                            }
                        });
                    })),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{LogEntry, lines};

    #[test]
    fn looking_folds_and_what_was_done_or_refused_doesnt() {
        let of = |(text, minor, failed): (&str, bool, bool)| LogEntry {
            at: 0,
            text: text.into(),
            failed,
            minor,
            undo: None,
            undone: false,
        };
        let all: Vec<LogEntry> = [
            ("List threads", true, false),
            ("Renamed “a”", false, false),
            ("List threads", true, false),
            ("Read a thread", true, false),
            ("Read a thread: refused", true, true),
            ("Read a thread: refused", true, true),
            ("List threads", true, false),
            ("List threads", true, false),
        ]
        .map(of)
        .into();
        assert_eq!(lines(&all), [0..1, 1..2, 2..4, 4..5, 5..6, 6..8]);
        assert!(lines(&[]).is_empty());
    }
}
