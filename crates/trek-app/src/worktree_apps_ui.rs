//! Offering what other apps left: the line that says what's there, and the dialog that shows all
//! of it before anything happens (`workspace::worktree_apps`). Settings › Import Threads and
//! onboarding both use them.

use crate::scale::text;
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::import::worktree_apps::{AppPlan, WorktreeApp};
use trek_i18n::t;

/// What's on offer from each app, for a row each: (app, its folder as the user knows it, the
/// counts).
pub fn offers(ws: &Workspace) -> Vec<(WorktreeApp, String, String)> {
    ws.worktree_apps
        .plans
        .iter()
        .map(|p| {
            let counts = p.counts().shown().into_owned();
            (p.app, ws.worktree_app_path(&p.folder), counts)
        })
        .collect()
}

fn plan_list(ws: &Workspace, plan: &AppPlan, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let mono = theme.mono_font_family.clone();
    v_flex()
        .id("worktree-app-list")
        .test_support()
        .w_full()
        .max_h(px(280.))
        .overflow_y_scroll()
        .gap(px(12.))
        .children(plan.repos.iter().map(|repo| {
            v_flex()
                .w_full()
                .gap(px(2.))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(text::BODY))
                                .font_medium()
                                .text_color(theme.foreground)
                                .child(repo.name.clone()),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(text::LABEL))
                                .text_color(muted)
                                .child(ws.worktree_app_path(&repo.path)),
                        ),
                )
                .children(repo.worktrees.iter().map(|w| {
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap(px(6.))
                        .pl(px(2.))
                        .text_size(px(text::BODY))
                        .child(
                            Icon::new(crate::assets::Lucide::GitBranch)
                                .xsmall()
                                .text_color(muted),
                        )
                        .child(
                            div()
                                .flex_shrink(2.)
                                .min_w_0()
                                .truncate()
                                .font_family(mono.clone())
                                .text_size(px(text::LABEL))
                                .text_color(theme.foreground)
                                .child(w.branch.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(muted)
                                .child(w.name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(text::LABEL))
                                .text_color(muted)
                                // A worktree with no session gets a new thread instead.
                                .child(t!("worktree-app-sessions", count = w.sessions.len())),
                        )
                }))
        }))
        .into_any_element()
}

/// Everything `app` would bring over, with the counts, then the choice. Nothing happens before it.
pub fn review(ws: Entity<Workspace>, app: WorktreeApp, window: &mut Window, cx: &mut App) {
    let Some(plan) = ws.read(cx).worktree_apps.plan(app).cloned() else {
        return;
    };
    let name = app.name();
    window.open_alert_dialog(cx, move |alert, _, cx| {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let foreground = theme.foreground;
        let list = plan_list(ws.read(cx), &plan, cx);
        let left_out: Vec<String> = plan
            .left_out
            .words()
            .iter()
            .map(|said| said.shown().into_owned())
            .collect();
        let moving = plan.moving();
        let body = v_flex()
            .id("worktree-app-review")
            .test_support()
            .w_full()
            .gap(px(12.))
            .text_size(px(text::BODY))
            .child(
                div()
                    .id("worktree-app-counts")
                    .test_support()
                    .font_medium()
                    .text_color(foreground)
                    .child(plan.counts().shown().into_owned()),
            )
            .child(
                div()
                    .text_color(muted)
                    .child(t!("worktree-app-note", app = name)),
            )
            .child(list)
            .when(moving > 0, |el| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(muted)
                        .child(t!("worktree-app-moving", count = moving)),
                )
            })
            .when(!left_out.is_empty(), |el| {
                el.child(
                    div()
                        .id("worktree-app-left-out")
                        .test_support()
                        .text_size(px(text::LABEL))
                        .text_color(muted)
                        .child(t!("worktree-app-left-out", list = left_out.join(", "))),
                )
            });
        let ws = ws.clone();
        alert
            .title(t!("worktree-app-title", app = name))
            .description(body.into_any_element())
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new().child(
                            Button::new("worktree-app-cancel")
                                .small()
                                .ghost()
                                .label(t!("connections-cancel")),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("worktree-app-adopt")
                                .small()
                                .with_variant(ButtonVariant::Primary)
                                .label(t!("worktree-app-bring"))
                                .on_click(move |_, _, cx| {
                                    ws.update(cx, |ws, cx| ws.adopt_from(app, cx))
                                }),
                        ),
                    ),
            )
    });
}
