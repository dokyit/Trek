//! Worktree pieces shared by the sidebar, the title bars, the composer and the Git tool: the
//! branch chip, and the confirmations before a worktree goes (each says what would be lost).

use crate::fluent;
use crate::palette;
use crate::scale::{radius, text, to_rems};
use crate::ui::Tip as _;
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::worktree::{BRANCH_PREFIX, Removal, Worktree};
use trek_i18n::{Said, said, t};

/// A thread's worktree branch: small and neutral, in the full ink once its folder is gone.
pub fn branch_chip(id: impl Into<ElementId>, wt: &Worktree, cx: &App) -> AnyElement {
    branch_chip_up_to(id, wt, 160., cx)
}

/// [`branch_chip`], at most `max_width` wide.
pub fn branch_chip_up_to(
    id: impl Into<ElementId>,
    wt: &Worktree,
    max_width: f32,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let missing = wt.is_missing();
    let label = if missing {
        t!("composer-worktree-missing")
    } else {
        wt.branch.trim_start_matches(BRANCH_PREFIX).to_string()
    };
    let tip = if missing {
        t!("worktree-folder-gone", branch = &wt.branch)
    } else {
        t!("worktree-off", branch = &wt.branch, base = &wt.base)
    };
    h_flex()
        .id(id)
        .test_support()
        // Gives way before the names beside it (the project's, on a sidebar card) do.
        .flex_shrink(100.)
        .min_w(px(48.))
        .max_w(px(max_width))
        .h(px(20.))
        .px(px(6.))
        .gap(px(4.))
        .rounded(px(fluent::control(radius::CONTROL)))
        .bg(theme.foreground.opacity(0.06))
        .text_size(to_rems(text::META))
        .text_color(if missing {
            palette::caution(cx)
        } else {
            theme.muted_foreground
        })
        .child(Icon::new(crate::assets::Lucide::GitBranch).xsmall())
        .child(div().min_w_0().truncate().child(label))
        .tip(tip.clone())
        .into_any_element()
}

/// The lines of a confirmation: plain, or a warning (the full ink).
fn body(lines: &[(Said, bool)], cx: &App) -> AnyElement {
    v_flex()
        .gap_2()
        .text_size(to_rems(text::LABEL))
        .children(lines.iter().map(|(text, warn)| {
            div()
                .text_color(if *warn {
                    palette::caution(cx)
                } else {
                    cx.theme().muted_foreground
                })
                .child(text.shown().into_owned())
        }))
        .into_any_element()
}

/// What goes with the worktree, in words: uncommitted work (lost) and the branch (kept with its
/// unmerged commits, or deleted).
pub fn losses(wt: &Worktree, r: &Removal, delete_unmerged: Option<bool>) -> Vec<(Said, bool)> {
    let mut out = vec![];
    if r.missing {
        out.push((said!("worktree-already-gone"), false));
    }
    if r.uncommitted > 0 {
        out.push((said!("worktree-loses-changes", count = r.uncommitted), true));
    }
    let (branch, base) = (&wt.branch, &wt.base);
    let branch_goes = match (r.unmerged, delete_unmerged) {
        (0, _) => said!("worktree-branch-goes", branch = branch, base = base),
        (n, None) => said!(
            "worktree-branch-stays",
            branch = branch,
            count = n,
            base = base
        ),
        (n, Some(_)) => said!(
            "worktree-branch-has",
            branch = branch,
            count = n,
            base = base
        ),
    };
    out.push((branch_goes, false));
    out
}

/// The other threads working in `id`'s worktree: the first one's title, and how many more.
fn sharers(ws: &Entity<Workspace>, id: &str, cx: &App) -> Option<(String, usize)> {
    let ws = ws.read(cx);
    let others = ws.worktree_sharers(id);
    let first = ws.thread(others.first()?)?.title.clone();
    Some((first, others.len() - 1))
}

/// A footer button that closes the dialog and runs `f`.
fn action(button: Button, f: impl Fn(&mut App) + 'static) -> DialogAction {
    DialogAction::new().child(button.on_click(move |_, _, cx| f(cx)))
}

fn cancel() -> DialogClose {
    DialogClose::new().child(
        Button::new("wt-cancel")
            .small()
            .ghost()
            .label(t!("connections-cancel")),
    )
}

/// How a thread in a worktree leaves the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    Archive,
    Delete,
}

/// Archive or delete a thread that has a worktree, asking whether the worktree goes too. Its
/// state is checked first, so the question names uncommitted work that would be lost; removing
/// loses no more than that (anything written since stops it). A deleted thread takes its worktree
/// with it: nothing in Trek would lead back to one left behind. An archived one can keep it.
/// A worktree another thread works in too (a fork) stays, and isn't asked about.
pub fn confirm_leave(
    ws: Entity<Workspace>,
    id: String,
    leave: Leave,
    window: &mut Window,
    cx: &mut App,
) {
    let Some((title, wt)) = ws
        .read(cx)
        .thread(&id)
        .and_then(|t| Some((t.title.clone(), t.worktree.clone()?)))
    else {
        return;
    };
    if let Some((other, more)) = sharers(&ws, &id, cx) {
        let verb_past = if leave == Leave::Archive {
            "archived"
        } else {
            "deleted"
        };
        let stays = said!("worktree-stays", title = other, more = more);
        let sub_agents = ws.read(cx).leave_note(&id, verb_past);
        let asks = sub_agents.is_some();
        let stays = match sub_agents {
            Some(note) => stays.and(" ", note),
            None => stays,
        };
        match leave {
            // Nothing to ask unless sub-agents go with it.
            Leave::Archive if !asks => ws.update(cx, |ws, cx| ws.archive(&id, cx)),
            Leave::Archive => window.open_alert_dialog(cx, move |alert, _, _| {
                let (ws, id) = (ws.clone(), id.clone());
                alert
                    .title(t!("thread-archive-title", title = &title))
                    .description(stays.shown().into_owned())
                    .footer(
                        DialogFooter::new().child(cancel()).child(action(
                            Button::new("wt-leave")
                                .small()
                                .with_variant(ButtonVariant::Primary)
                                .label(t!("thread-archive-confirm")),
                            move |cx| ws.update(cx, |ws, cx| ws.archive(&id, cx)),
                        )),
                    )
            }),
            Leave::Delete => window.open_alert_dialog(cx, move |alert, _, _| {
                let (ws, id) = (ws.clone(), id.clone());
                alert
                    .title(t!("thread-delete-title", title = &title))
                    .description(format!("{} {}", t!("thread-delete-note"), stays.shown()))
                    .footer(
                        DialogFooter::new().child(cancel()).child(action(
                            Button::new("wt-leave")
                                .small()
                                .with_variant(ButtonVariant::Danger)
                                .label(t!("connections-delete")),
                            move |cx| ws.update(cx, |ws, cx| ws.delete_thread(&id, cx)),
                        )),
                    )
            }),
        }
        return;
    }
    let check = ws.update(cx, |ws, cx| ws.worktree_removal(&id, cx));
    window
        .spawn(cx, async move |cx| {
            let Some(r) = check.await else { return };
            let _ = cx.update(|window, cx| {
                let (title, button, intro) = match leave {
                    Leave::Archive => (
                        said!("thread-archive-title", title = title),
                        said!("thread-archive-confirm"),
                        said!("worktree-archive-note"),
                    ),
                    Leave::Delete => (
                        said!("thread-delete-title", title = title),
                        said!("connections-delete"),
                        said!("worktree-delete-note"),
                    ),
                };
                let mut lines = vec![(intro, false)];
                let verb_past = if leave == Leave::Archive {
                    "archived"
                } else {
                    "deleted"
                };
                if let Some(note) = ws.read(cx).leave_note(&id, verb_past) {
                    lines.push((note, false));
                }
                lines.extend(losses(&wt, &r, None));
                let remove_variant = if r.uncommitted > 0 || leave == Leave::Delete {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                };
                let (keep_ws, remove_ws, keep_id, remove_id) =
                    (ws.clone(), ws.clone(), id.clone(), id.clone());
                let discard = r.uncommitted;
                window.open_alert_dialog(cx, move |alert, _, cx| {
                    let (keep_ws, remove_ws, keep_id, remove_id) = (
                        keep_ws.clone(),
                        remove_ws.clone(),
                        keep_id.clone(),
                        remove_id.clone(),
                    );
                    let remove = move |cx: &mut App| {
                        let id = remove_id.clone();
                        remove_ws.update(cx, |ws, cx| match leave {
                            Leave::Archive => ws.archive_removing_worktree(&id, discard, cx),
                            Leave::Delete => ws.delete_removing_worktree(&id, discard, cx),
                        })
                    };
                    let footer = DialogFooter::new().child(cancel());
                    let footer = if r.missing || leave == Leave::Delete {
                        footer.child(action(
                            Button::new("wt-leave")
                                .small()
                                .with_variant(remove_variant)
                                .label(button.shown().into_owned()),
                            remove,
                        ))
                    } else {
                        footer
                            .child(action(
                                Button::new("wt-keep")
                                    .small()
                                    .outline()
                                    .label(t!("worktree-archive-keep")),
                                move |cx| {
                                    let id = keep_id.clone();
                                    keep_ws.update(cx, |ws, cx| ws.archive(&id, cx))
                                },
                            ))
                            .child(action(
                                Button::new("wt-remove")
                                    .small()
                                    .with_variant(remove_variant)
                                    .label(t!("worktree-archive-remove")),
                                remove,
                            ))
                    };
                    alert
                        .title(title.shown().into_owned())
                        .description(body(&lines, cx))
                        .footer(footer)
                });
            });
        })
        .detach();
}

/// The Git tool's "Remove worktree": asks first, and separately about a branch with commits its
/// base doesn't have.
pub fn confirm_remove(ws: Entity<Workspace>, id: String, window: &mut Window, cx: &mut App) {
    let Some(wt) = ws.read(cx).thread(&id).and_then(|t| t.worktree.clone()) else {
        return;
    };
    let others = sharers(&ws, &id, cx);
    let check = ws.update(cx, |ws, cx| ws.worktree_removal(&id, cx));
    window
        .spawn(cx, async move |cx| {
            let Some(r) = check.await else { return };
            let _ = cx.update(|window, cx| {
                let mut lines = vec![(
                    said!(
                        "worktree-removes",
                        path = trek_core::paths::tildify(&wt.path)
                    ),
                    false,
                )];
                if let Some((other, more)) = &others {
                    lines.push((
                        said!("worktree-moves-too", title = other, more = *more),
                        false,
                    ));
                }
                lines.extend(losses(&wt, &r, Some(true)));
                let danger = if r.uncommitted > 0 {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                };
                let discard = r.uncommitted;
                let (ws1, ws2, id1, id2) = (ws.clone(), ws.clone(), id.clone(), id.clone());
                window.open_alert_dialog(cx, move |alert, _, cx| {
                    let (ws1, ws2, id1, id2) = (ws1.clone(), ws2.clone(), id1.clone(), id2.clone());
                    let footer = DialogFooter::new().child(cancel());
                    let footer = if r.unmerged > 0 {
                        footer
                            .child(action(
                                Button::new("wt-remove-keep")
                                    .small()
                                    .outline()
                                    // The branch keeps its commits; uncommitted work is lost.
                                    .when(discard > 0, |b| b.destructive())
                                    .label(t!("worktree-remove-keep-branch")),
                                move |cx| {
                                    let id = id1.clone();
                                    ws1.update(cx, |ws, cx| {
                                        ws.remove_worktree(&id, discard, false, cx).detach()
                                    })
                                },
                            ))
                            .child(action(
                                Button::new("wt-remove-all")
                                    .small()
                                    .with_variant(ButtonVariant::Danger)
                                    .label(t!("worktree-remove-with-branch")),
                                move |cx| {
                                    let id = id2.clone();
                                    ws2.update(cx, |ws, cx| {
                                        ws.remove_worktree(&id, discard, true, cx).detach()
                                    })
                                },
                            ))
                    } else {
                        footer.child(action(
                            Button::new("wt-remove")
                                .small()
                                .with_variant(danger)
                                .label(t!("worktree-remove")),
                            move |cx| {
                                let id = id1.clone();
                                ws1.update(cx, |ws, cx| {
                                    ws.remove_worktree(&id, discard, false, cx).detach()
                                })
                            },
                        ))
                    };
                    alert
                        .title(t!("worktree-remove-title"))
                        .description(body(&lines, cx))
                        .footer(footer)
                });
            });
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::losses;
    use trek_core::worktree::{Removal, Worktree};

    fn wt() -> Worktree {
        Worktree {
            path: "/tmp/w".into(),
            branch: "trek/fix".into(),
            base: "main".into(),
        }
    }

    #[test]
    fn confirmations_name_what_would_be_lost() {
        let clean = losses(
            &wt(),
            &Removal {
                uncommitted: 0,
                unmerged: 0,
                missing: false,
            },
            None,
        );
        assert_eq!((clean.len(), clean[0].1), (1, false));
        assert_eq!(
            clean[0].0,
            "trek/fix has nothing main doesn't, so it goes too."
        );
        let dirty = losses(
            &wt(),
            &Removal {
                uncommitted: 2,
                unmerged: 1,
                missing: false,
            },
            None,
        );
        assert!(dirty[0].1);
        assert_eq!(
            dirty[0].0,
            "2 uncommitted changes in the worktree would be lost."
        );
        assert_eq!(
            dirty[1].0,
            "trek/fix keeps its 1 commit that main doesn't have."
        );
        let asked = losses(
            &wt(),
            &Removal {
                uncommitted: 0,
                unmerged: 3,
                missing: true,
            },
            Some(true),
        );
        assert_eq!(asked[0].0, "Its worktree folder is already gone.");
        assert_eq!(asked[1].0, "trek/fix has 3 commits that main doesn't have.");
    }
}
