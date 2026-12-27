//! "Continue on Studio…" (a thread's menu): what goes to the other computer and what stays, the
//! message it starts with there, and the button that sends it (`workspace::carry`).

use crate::scale::text;
use crate::settings_view::level_name;
use crate::workspace::Workspace;
use crate::workspace::carry::{CarryReady, blocked_words, named};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::carry::{self, Preview};
use trek_i18n::{Said, said, t};

const PAD: f32 = crate::scale::space::XL;
/// Files that stay, named before "and 4 more".
const NAMED: usize = 3;

/// Open the sheet for thread `id` and machine `host`.
pub fn open(workspace: Entity<Workspace>, id: &str, host: &str, window: &mut Window, cx: &mut App) {
    let sheet = cx.new(|cx| CarrySheet::new(workspace, id, host, window, cx));
    let focus = sheet.clone();
    window.defer(cx, move |window, cx| {
        focus.update(cx, |s, cx| {
            s.message.update(cx, |i, cx| i.focus(window, cx))
        })
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.w(px(520.)).p(px(0.)).child(sheet.clone())
    });
}

pub struct CarrySheet {
    workspace: Entity<Workspace>,
    id: String,
    host: String,
    message: Entity<TextareaState>,
    /// What would go, once it's read; or why none can.
    preview: Option<Result<Preview, Said>>,
    /// Why it wasn't sent.
    error: Option<Said>,
    _subscriptions: Vec<Subscription>,
}

impl CarrySheet {
    fn new(
        workspace: Entity<Workspace>,
        id: &str,
        host: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let first = workspace.read(cx).carry_message(id);
        let message = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx).auto_grow(2, 8);
            state.set_value(first, window, cx);
            state
        });
        let subs = vec![
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.observe(&message, |_, _, cx| cx.notify()),
        ];
        let dir = workspace.read(cx).thread(id).and_then(|t| t.cwd.clone());
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move {
                    let dir = dir.ok_or_else(|| said!("carry-no-folder"))?;
                    match carry::blocked(&dir) {
                        Some(b) => Err(said!("carry-not-now", why = blocked_words(b))),
                        None => carry::preview(&dir).map_err(|e| format!("{e:#}").into()),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.preview = Some(read);
                cx.notify();
            });
        })
        .detach();
        Self {
            workspace,
            id: id.to_string(),
            host: host.to_string(),
            message,
            preview: None,
            error: None,
            _subscriptions: subs,
        }
    }

    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.message.read(cx).value().to_string();
        let (id, host) = (self.id.clone(), self.host.clone());
        let shown = match &self.preview {
            Some(Ok(p)) => p.stays.clone(),
            _ => vec![],
        };
        let went =
            (self.workspace).update(cx, |ws, cx| ws.carry_to(&id, &host, &message, &shown, cx));
        match went {
            Ok(()) => window.close_dialog(cx),
            Err(why) => {
                self.error = Some(why);
                cx.notify();
            }
        }
    }
}

/// "The conversation, and main with 3 changed files and 2 commits that aren't pushed (.env in
/// them)".
fn goes(p: &Preview) -> String {
    let branch = (p.branch.clone()).unwrap_or_else(|| t!("carry-current-commit"));
    let changed = || t!("carry-goes-changed", count = p.changed);
    let unpushed = || t!("carry-goes-unpushed", count = p.unpushed);
    let goes = match (p.changed, p.unpushed) {
        (0, 0) => t!("carry-goes", branch = branch),
        (_, 0) => t!("carry-goes-with", branch = branch, what = changed()),
        (0, _) => t!("carry-goes-with", branch = branch, what = unpushed()),
        _ => t!(
            "carry-goes-with-both",
            branch = branch,
            files = changed(),
            commits = unpushed()
        ),
    };
    match p.keys.is_empty() {
        true => goes,
        false => t!(
            "carry-goes-keys",
            goes = goes,
            keys = named(&p.keys, NAMED).shown()
        ),
    }
}

/// "notes.key, .env.local and files git ignores".
fn stays(p: &Preview) -> String {
    match p.stays.is_empty() {
        true => t!("carry-stays-ignored"),
        false => t!("carry-stays", files = named(&p.stays, NAMED).shown()),
    }
}

impl Render for CarrySheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = SharedString::from(t!("carry-message-hint"));
        if self.message.read(cx).presentation().placeholder() != &hint {
            (self.message).update(cx, |s, cx| s.set_placeholder(hint, window, cx));
        }
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let name = (ws.machines.get(&self.host))
            .map(|m| m.entry.name.clone())
            .unwrap_or_else(|| t!("carry-another"));
        let ready = ws.carry_ready(&self.id, &self.host);
        let running = ws.turn_running(&self.id);
        let agent = ws
            .thread(&self.id)
            .map(|t| t.agent.display_name())
            .unwrap_or_default();
        let plans = ws.live.get(&self.id).is_some_and(|l| l.plan);
        let project = ws.thread(&self.id).and_then(|t| ws.project_dir(t));
        let row = |id: &'static str, label: String, value: AnyElement| {
            h_flex()
                .items_start()
                .gap(px(8.))
                .text_size(px(text::BODY))
                .child(
                    div()
                        .w(px(96.)) // scale: ok, a column for the longest label
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(div().id(id).test_support().flex_1().min_w_0().child(value))
        };
        let words = |s: String| div().child(s).into_any_element();
        let facts = match (&ready, &self.preview) {
            (
                CarryReady::Ready {
                    access, lowered, ..
                },
                Some(Ok(p)),
            ) => Some(
                v_flex()
                    .gap(px(8.))
                    .child(row("carry-goes", t!("carry-goes-label"), words(goes(p))))
                    .child(row("carry-stays", t!("carry-stays-label"), words(stays(p))))
                    .child(row(
                        "carry-access",
                        t!("carry-access-label"),
                        words(match (lowered, plans) {
                            (true, _) => t!(
                                "carry-access-lowered",
                                level = level_name(*access),
                                machine = &name
                            ),
                            (_, true) => t!("carry-access-plan", level = level_name(*access)),
                            _ => level_name(*access),
                        }),
                    )),
            ),
            _ => None,
        };
        let reading = self.preview.is_none() && matches!(ready, CarryReady::Ready { .. });
        let missing = matches!(ready, CarryReady::NoProject(_));
        let wrong = match (&ready, &self.preview) {
            (CarryReady::Not(why), _) => Some(why.clone()),
            (CarryReady::NoProject(p), _) => Some(said!(
                "carry-lacks-project-there",
                project = p,
                machine = &name
            )),
            (_, Some(Err(why))) => Some(why.clone()),
            _ => self.error.clone(),
        };
        let can = facts.is_some() && !self.message.read(cx).value().trim().is_empty();
        let workspace = self.workspace.clone();
        v_flex()
            .id("carry-sheet")
            .test_support()
            .w_full()
            .p(px(PAD))
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_semibold()
                    .child(t!("carry-title", machine = &name)),
            )
            .when(reading, |el| {
                el.child(
                    h_flex()
                        .gap(px(8.))
                        .text_size(px(text::BODY))
                        .text_color(theme.muted_foreground)
                        .child(Spinner::new().xsmall())
                        .child(t!("carry-reading")),
                )
            })
            .children(facts)
            .when(can && running, |el| {
                el.child(
                    div()
                        .id("carry-stops")
                        .test_support()
                        .text_size(px(text::BODY))
                        .text_color(theme.muted_foreground)
                        .child(t!("carry-stops", agent = agent)),
                )
            })
            .when(!missing, |el| {
                el.child(
                    div().id("carry-message").test_support().child(
                        Textarea::new(&self.message)
                            .aria_label(t!("composer-message"))
                            .text_size(px(text::BODY)),
                    ),
                )
            })
            .when_some(wrong, |el, why| {
                el.child(
                    div()
                        .id("carry-error")
                        .test_support()
                        .text_size(px(text::BODY))
                        .text_color(match missing {
                            true => theme.muted_foreground,
                            false => crate::palette::red(cx),
                        })
                        .child(why.shown().into_owned()),
                )
            })
            .child(
                h_flex()
                    .gap(px(8.))
                    .justify_end()
                    .border_t_1()
                    .border_color(theme.foreground.opacity(0.07))
                    .pt(px(12.))
                    .child(
                        Button::new("carry-cancel")
                            .small()
                            .ghost()
                            .label(t!("connections-cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .map(|el| match project.filter(|_| missing) {
                        Some(project) => el.child(
                            Button::new("carry-add-project")
                                .small()
                                .primary()
                                .label(t!("carry-add-project", machine = &name))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    super::sheets::open_clone(
                                        workspace.clone(),
                                        project.clone(),
                                        window,
                                        cx,
                                    )
                                }),
                        ),
                        None => el.child(
                            Button::new("carry-go")
                                .small()
                                .primary()
                                .label(t!("carry-go"))
                                .disabled(!can)
                                .on_click(cx.listener(|this, _, window, cx| this.go(window, cx))),
                        ),
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Preview, goes, stays};

    #[test]
    fn the_sheet_says_what_goes_and_what_stays() {
        let p = |changed: usize, stays: &[&str]| Preview {
            branch: Some("main".into()),
            changed,
            stays: stays.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        assert_eq!(goes(&p(0, &[])), "The conversation, and main");
        assert_eq!(
            goes(&p(1, &[])),
            "The conversation, and main with 1 changed file"
        );
        assert_eq!(
            goes(&p(3, &[])),
            "The conversation, and main with 3 changed files"
        );
        let commits = |changed, unpushed, keys: &[&str]| {
            goes(&Preview {
                unpushed,
                keys: keys.iter().map(|k| k.to_string()).collect(),
                ..p(changed, &[])
            })
        };
        assert_eq!(
            commits(0, 1, &[]),
            "The conversation, and main with 1 commit that isn't pushed"
        );
        assert_eq!(
            commits(3, 2, &[".env"]),
            "The conversation, and main with 3 changed files and 2 commits that aren't pushed (.env in them)"
        );
        assert_eq!(stays(&p(0, &[])), "Files git ignores");
        assert_eq!(stays(&p(0, &["a.key"])), "a.key and files git ignores");
        assert_eq!(
            stays(&p(0, &["a", "b", "c", "d", "e"])),
            "a, b, c, 2 more and files git ignores"
        );
    }
}
