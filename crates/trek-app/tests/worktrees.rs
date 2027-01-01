//! Threads in worktrees of their own, through the real window: starting one, the branch chips,
//! the review in the Git tool, merging and removing, a worktree that vanished, and the warning
//! for threads sharing a folder. Git runs for real, in repos under the test's temp folder.

mod common;

use common::{Trek, open, run};
use common::{make_repo, use_worktree};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Point, ScrollDelta, TestAppContext, point, px};
use std::path::Path;
use trek_app::workspace::{PanelTool, Route, Scope};
use trek_app::worktree_ui::{Leave, confirm_leave};
use trek_core::RunState;
use trek_core::settings::ProjectAction;
use trek_core::store::Item;
use trek_core::worktree::{self, git};

fn clean(dir: &Path) -> bool {
    git(dir, &["status", "--porcelain"])
        .unwrap()
        .trim()
        .is_empty()
}

/// A thread in a worktree that has added a note (uncommitted) there.
async fn worktree_thread(trek: &Trek, cx: &mut TestAppContext) -> (String, worktree::Worktree) {
    make_repo(trek, cx);
    use_worktree(trek, cx);
    let id = trek.send(cx, "mock:write");
    trek.wait_done(cx, &id, RunState::Idle).await;
    let wt = trek
        .read(cx, |ws, _| ws.thread(&id).and_then(|t| t.worktree.clone()))
        .expect("a worktree");
    (id, wt)
}

#[test]
fn a_new_thread_can_run_in_a_worktree_of_its_own() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        // The draft offers where to run once the project's git state is in.
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| ws.refresh_git_at(project, cx));
        trek.render(cx);
        assert!(trek.visible(cx, "env-place"));
        use_worktree(&trek, cx);
        let id = trek.send(cx, "mock:write");
        trek.wait_done(cx, &id, RunState::Idle).await;

        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned()).unwrap();
        let wt = t.worktree.clone().expect("a worktree");
        assert_eq!(
            (wt.branch.as_str(), wt.base.as_str()),
            ("trek/mock-write", "main")
        );
        assert!(wt.path.starts_with(worktree::worktrees_dir()));
        assert_eq!(
            t.cwd.as_ref(),
            Some(&wt.path),
            "the agent ran in the worktree"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.project_dir(&t)),
            Some(trek.project.clone()),
            "still the project's thread"
        );
        // The agent's change landed there, not in the project folder; the env file came along.
        assert!(wt.path.join("NOTES.md").exists() && !trek.project.join("NOTES.md").exists());
        assert!(clean(&trek.project));
        assert_eq!(
            std::fs::read_to_string(wt.path.join(".env")).unwrap(),
            "TOKEN=1\n"
        );
        assert_eq!(
            git(&wt.path, &["branch", "--show-current"]).unwrap().trim(),
            "trek/mock-write"
        );
        assert!(trek.answers(cx, &id).contains("NOTES.md"));
        // Saved with the thread.
        assert_eq!(
            trek.read(cx, |ws, _| ws.store.thread(&id).unwrap().unwrap().worktree),
            Some(wt.clone())
        );

        // The branch shows in the title bar and in its own window; the composer says where it
        // runs. In the sidebar its row has the worktree's icon, and its card the name.
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-line-worktree-{id}")));
        assert!(trek.visible(cx, "title-branch"));
        assert!(trek.visible(cx, "env-worktree"));
        let own = trek.open_thread_window(cx, &id);
        assert!(trek.visible_in(cx, own, "title-branch"));

        // The strip's + from here starts in the project folder again, not in this worktree.
        trek.render(cx);
        trek.click(cx, "tab-new");
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft {
                project: Some(trek.project.clone())
            }
        );
    });
}

/// An `.env` that's a link to a file outside the project isn't copied, and the thread says so, in
/// the language Trek is in.
#[cfg(unix)]
#[test]
fn a_linked_file_a_worktree_didnt_get_is_named_in_the_thread() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        let shared = trek.project.with_extension("shared.env");
        std::fs::write(&shared, "TOKEN=2\n").unwrap();
        std::fs::remove_file(trek.project.join(".env")).unwrap();
        std::os::unix::fs::symlink(&shared, trek.project.join(".env")).unwrap();
        use_worktree(&trek, cx);
        let id = trek.send(cx, "mock:write");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let wt = trek
            .read(cx, |ws, _| ws.thread(&id).and_then(|t| t.worktree.clone()))
            .expect("a worktree");
        assert!(wt.path.join("NOTES.md").exists() && !wt.path.join(".env").exists());
        let notices: Vec<_> = (trek.items(cx, &id).into_iter())
            .filter_map(|i| match i {
                Item::Notice { text } => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert_eq!(
            notices[0].shown(),
            ".env wasn't copied into the worktree: it leads outside the project or is a link to a folder."
        );
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("it"));
        let there = notices[0].shown().into_owned();
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
        assert_eq!(
            there,
            ".env non è stato copiato nel worktree: porta fuori dal progetto o è un link a una cartella."
        );
    });
}

/// What's picked for a new thread stays with it until it's sent: a look at Settings, or at another
/// thread, put the project's defaults back, and two agents could end up in one folder.
#[test]
fn what_was_picked_for_an_unsent_thread_is_there_on_coming_back() {
    use trek_app::workspace::SettingsPage;
    use trek_core::{Effort, HandHolding};
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        let draft = Route::Draft {
            project: Some(trek.project.clone()),
        };
        let go = |cx: &mut TestAppContext, route: &Route| {
            trek.update(cx, |ws, cx| ws.navigate(route.clone(), cx));
            trek.render(cx);
        };
        let prefs = |cx: &TestAppContext| trek.read(cx, |ws, _| ws.prefs_in(&Scope::Main));
        go(cx, &draft);
        let before = prefs(cx);
        assert!(!before.worktree);
        // Settings and back: nothing was picked, so a default changed there holds.
        go(cx, &Route::Settings(SettingsPage::General));
        trek.update(cx, |ws, cx| {
            ws.settings.general.default_effort = Effort::Low;
            ws.save_settings(cx);
        });
        trek.update(cx, |ws, cx| ws.leave_settings(cx));
        assert_eq!(prefs(cx).effort, Effort::Low);

        trek.update(cx, |ws, cx| {
            let mut p = ws.prefs_in(&Scope::Main);
            p.worktree = true;
            p.hand_holding = HandHolding::Supervised;
            p.effort = Effort::High;
            ws.set_prefs_in(&Scope::Main, p, cx);
        });
        let picked = prefs(cx);
        go(cx, &Route::Settings(SettingsPage::General));
        trek.update(cx, |ws, cx| ws.leave_settings(cx));
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), draft);
        assert_eq!(prefs(cx), picked);
        go(cx, &Route::Basecamp);
        go(cx, &draft);
        assert_eq!(prefs(cx), picked);
        // Sent, it runs where it was told to; the next one starts from the defaults.
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().worktree.is_some()));
        go(cx, &draft);
        assert!(!prefs(cx).worktree);
        assert_eq!(prefs(cx).effort, Effort::Low);
    });
}

#[test]
fn the_git_tool_reviews_commits_and_merges_a_worktree_thread() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| p.open_tool(PanelTool::Git, window, cx))
        });
        // The review is read off the UI thread; a frame after it's in shows it.
        trek.render(cx);
        assert!(
            trek.visible(cx, "gf-NOTES.md"),
            "the thread's new file is listed"
        );
        assert!(trek.visible(cx, "git-merge"));

        // Uncommitted work blocks the merge, and says so.
        let blocked = trek
            .update(cx, |ws, cx| ws.merge_worktree(&id, cx))
            .await
            .unwrap();
        assert_eq!(blocked, Err(worktree::MergeBlock::Uncommitted(1)));
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().settled_at.is_none()));

        worktree::commit(&wt.path, "Add a note").unwrap();
        let task = trek.update(cx, |ws, cx| ws.merge_worktree(&id, cx));
        let tid = id.clone();
        trek.wait(cx, "the merge to settle the thread", |ws| {
            ws.thread(&tid).is_some_and(|t| t.settled_at.is_some())
        })
        .await;
        drop(task);
        assert!(
            trek.project.join("NOTES.md").exists(),
            "merged into the project folder"
        );
        assert!(worktree::is_merged(&trek.project, &wt));

        // Removing a merged worktree takes its branch too; the thread moves to the project folder.
        let task = trek.update(cx, |ws, cx| ws.remove_worktree(&id, 0, false, cx));
        trek.wait(cx, "the worktree to go", |ws| {
            ws.thread(&tid).is_some_and(|t| t.worktree.is_none())
        })
        .await;
        drop(task);
        assert!(!wt.path.exists());
        assert!(
            git(
                &trek.project,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    "refs/heads/trek/mock-write"
                ]
            )
            .is_err()
        );
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned()).unwrap();
        assert_eq!((t.cwd, t.native_id), (Some(trek.project.clone()), None));
        assert!(
            matches!(trek.items(cx, &id).last(), Some(Item::Notice { text }) if text.contains("worktree was removed"))
        );
    });
}

/// Open the Git tool on the thread on screen.
fn open_git(trek: &Trek, cx: &mut TestAppContext) {
    let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
    trek.window(cx, |window, cx| {
        panel.update(cx, |p, cx| p.open_tool(PanelTool::Git, window, cx))
    });
    trek.render(cx);
}

/// Let a dialog that just opened finish animating in: a click goes where the last frame drew its
/// buttons, and they move while it scales in.
fn dialog_open(trek: &Trek, cx: &mut TestAppContext) {
    trek.render(cx);
    std::thread::sleep(std::time::Duration::from_millis(400));
    trek.render(cx);
}

fn last_subject(dir: &Path) -> String {
    git(dir, &["log", "-1", "--format=%s"])
        .unwrap()
        .trim()
        .to_string()
}

#[test]
fn the_git_tools_buttons_revert_commit_merge_and_remove() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        std::fs::write(wt.path.join("scratch.txt"), "tmp\n").unwrap();
        open_git(&trek, cx);
        assert!(trek.visible(cx, "gf-scratch.txt"));

        // Revert shows on hover, and asks first.
        trek.window(cx, |window, cx| window.hover("gf-scratch.txt", cx));
        trek.render(cx);
        trek.click(cx, "gf-revert-scratch.txt");
        dialog_open(&trek, cx);
        assert!(
            wt.path.join("scratch.txt").exists(),
            "nothing reverted before the answer"
        );
        trek.click(cx, "ok");
        let scratch = wt.path.join("scratch.txt");
        trek.wait(cx, "the revert", |_| !scratch.exists()).await;
        assert!(wt.path.join("NOTES.md").exists(), "only that file");

        // Merging with the note uncommitted changes nothing.
        trek.render(cx);
        trek.click(cx, "git-merge");
        assert!(!trek.project.join("NOTES.md").exists());

        // Commit with a typed message.
        trek.render(cx);
        trek.click(cx, "git-message");
        trek.type_text(cx, "Add a note");
        trek.click(cx, "git-commit");
        let dir = wt.path.clone();
        trek.wait(cx, "the commit", |_| clean(&dir)).await;
        assert_eq!(last_subject(&wt.path), "Add a note");

        // Merge into the base: the project folder gets it, and the thread settles.
        trek.render(cx);
        trek.click(cx, "git-merge");
        let tid = id.clone();
        trek.wait(cx, "the merge to settle the thread", |ws| {
            ws.thread(&tid).is_some_and(|t| t.settled_at.is_some())
        })
        .await;
        assert!(trek.project.join("NOTES.md").exists());

        // Remove, through its dialog: merged, so the branch goes too.
        trek.render(cx);
        trek.click(cx, "git-remove");
        dialog_open(&trek, cx);
        assert!(wt.path.exists(), "nothing removed before the answer");
        trek.click(cx, "wt-remove");
        trek.wait(cx, "the worktree to go", |ws| {
            ws.thread(&tid).is_some_and(|t| t.worktree.is_none())
        })
        .await;
        assert!(!wt.path.exists());
        assert!(
            git(
                &trek.project,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    "refs/heads/trek/mock-write"
                ]
            )
            .is_err()
        );
    });
}

#[test]
fn archiving_can_take_the_worktree_and_keeps_unmerged_commits() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        worktree::commit(&wt.path, "Add a note").unwrap();
        std::fs::write(wt.path.join("scratch.txt"), "wip\n").unwrap();
        let removal = trek.update(cx, |ws, cx| ws.worktree_removal(&id, cx)).await;
        assert_eq!(
            removal,
            Some(worktree::Removal {
                uncommitted: 1,
                unmerged: 1,
                missing: false
            })
        );
        // Archive and remove, through the dialog that names the uncommitted file.
        let (ws, tid) = (trek.ws.clone(), id.clone());
        trek.window(cx, |window, cx| {
            confirm_leave(ws, tid, Leave::Archive, window, cx)
        });
        dialog_open(&trek, cx);
        assert!(trek.visible(cx, "wt-keep"));
        trek.click(cx, "wt-remove");
        let tid = id.clone();
        trek.wait(cx, "the folder to go", move |ws| {
            ws.store
                .thread(&tid)
                .ok()
                .flatten()
                .is_some_and(|t| t.worktree.is_none())
        })
        .await;
        assert!(!wt.path.exists());
        // The unmerged commit is still on its branch.
        assert!(
            git(
                &trek.project,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    "refs/heads/trek/mock-write"
                ]
            )
            .is_ok()
        );
        let stored = trek.read(cx, |ws, _| ws.store.thread(&id).unwrap().unwrap());
        assert!(stored.archived_at.is_some());
        assert_eq!(stored.cwd, Some(trek.project.clone()));
    });
}

#[test]
fn removing_loses_no_more_than_the_dialog_said() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        // The dialog was asked with one uncommitted file (the note); the agent wrote another since.
        std::fs::write(wt.path.join("later.txt"), "later\n").unwrap();
        let result = trek
            .update(cx, |ws, cx| ws.remove_worktree(&id, 1, false, cx))
            .await;
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("2 uncommitted changes now")
        );
        assert!(wt.path.join("later.txt").exists() && wt.path.join("NOTES.md").exists());
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).and_then(|t| t.worktree.clone())),
            Some(wt.clone())
        );

        // Deleting the thread takes its worktree, once it may: the thread goes with it.
        let (ws, tid) = (trek.ws.clone(), id.clone());
        trek.window(cx, |window, cx| {
            confirm_leave(ws, tid, Leave::Delete, window, cx)
        });
        dialog_open(&trek, cx);
        assert!(
            !trek.visible(cx, "wt-keep"),
            "a deleted thread doesn't leave its worktree behind"
        );
        trek.click(cx, "wt-leave");
        let tid = id.clone();
        trek.wait(cx, "the thread to go", move |ws| {
            ws.thread(&tid).is_none() && ws.store.thread(&tid).ok().flatten().is_none()
        })
        .await;
        assert!(!wt.path.exists());
        // Its commits-free branch went too.
        assert!(
            git(
                &trek.project,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    "refs/heads/trek/mock-write"
                ]
            )
            .is_err()
        );
    });
}

#[test]
fn a_draft_set_to_a_worktree_says_so_even_where_one_cant_start() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(
                &project,
                |p| p.run_in = trek_core::settings::RunIn::Worktree,
                cx,
            )
        });
        git(&trek.project, &["checkout", "-q", "--detach"]).unwrap();
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Draft { project: None }, cx);
            ws.navigate(
                Route::Draft {
                    project: Some(project.clone()),
                },
                cx,
            );
            ws.refresh_git_at(project.clone(), cx);
        });
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.prefs_in(&Scope::Main).worktree));
        // The menu is there (not a plain "Local"), with the base it would start from.
        assert!(trek.visible(cx, "env-place"));
        assert!(trek.visible(cx, "env-base"));
        assert!(
            !trek.visible(cx, "branch-chip"),
            "no branch switcher for a worktree draft"
        );
        // Sending can't make a worktree: nothing starts, and the text comes back.
        trek.type_text(cx, "fix the build");
        trek.press(cx, "enter");
        assert!(matches!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { .. }
        ));
        assert!(trek.composer_text(cx).contains("fix the build"));
    });
}

#[test]
fn messages_wait_while_a_worktree_is_missing() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        worktree::commit(&wt.path, "Add a note").unwrap();
        std::fs::remove_dir_all(&wt.path).unwrap();
        trek.render(cx);
        assert!(trek.visible(cx, "worktree-missing"));
        // A message waits for a folder to run in.
        trek.send(cx, "explain the startup");
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 1);
        assert_eq!(
            trek.items(cx, &id)
                .iter()
                .filter(|i| matches!(i, Item::User { .. }))
                .count(),
            1
        );

        // Recreated from its branch: the message goes out there.
        trek.click(cx, "wt-recreate");
        let tid = id.clone();
        trek.wait(cx, "the waiting message's answer", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .filter(|i| matches!(i, Item::TurnEnd { .. }))
                .count()
                == 2
        })
        .await;
        assert!(
            !wt.is_missing() && wt.path.join("NOTES.md").exists(),
            "back with the thread's commits"
        );
        assert!(!trek.visible(cx, "worktree-missing"));

        // Gone again; this time the thread moves to the project folder.
        std::fs::remove_dir_all(&wt.path).unwrap();
        trek.render(cx);
        trek.send(cx, "explain the startup");
        assert!(
            trek.read(cx, |ws, _| ws.live[&tid].commands.is_some()),
            "the session from before is still up"
        );
        trek.click(cx, "wt-local");
        trek.wait(cx, "the answer in the project folder", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .filter(|i| matches!(i, Item::TurnEnd { .. }))
                .count()
                == 3
        })
        .await;
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned()).unwrap();
        assert_eq!((t.worktree, t.cwd), (None, Some(trek.project.clone())));
        // The session it had in the worktree has ended by now; its end isn't the new one's.
        settle_real_time(cx, 300);
        assert!(
            !trek
                .items(cx, &id)
                .iter()
                .any(|i| matches!(i, Item::Error { .. })),
            "{:?}",
            trek.items(cx, &id)
        );
        assert!(
            trek.read(cx, |ws, _| ws.live[&tid].commands.is_some()),
            "the new session is still up"
        );
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
    });
}

/// Let `ms` of real time pass (agent sessions run on other threads), handling what arrives.
fn settle_real_time(cx: &mut TestAppContext, ms: u64) {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < until {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    cx.run_until_parked();
}

#[test]
fn messages_wait_while_a_worktree_is_removed() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        worktree::commit(&wt.path, "Add a note").unwrap();
        // Sent while the folder is on its way out: it waits, and no session starts in there.
        let removed = trek.ws.update(cx, |ws, cx| {
            let task = ws.remove_worktree(&id, 0, false, cx);
            ws.send_to(&id, "explain the startup".into(), vec![], cx);
            assert_eq!(ws.queued(&id), 1);
            assert!(ws.live[&id].commands.is_none());
            assert!(ws.work_in_flight(), "a restart would lose the message");
            task
        });
        assert!(
            !removed.await.expect("removed"),
            "unmerged: the branch is kept"
        );
        let tid = id.clone();
        trek.wait(cx, "the waiting message's answer", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .filter(|i| matches!(i, Item::TurnEnd { .. }))
                .count()
                == 2
        })
        .await;
        assert!(!wt.path.exists());
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned()).unwrap();
        assert_eq!(
            (t.worktree, t.cwd),
            (None, Some(trek.project.clone())),
            "it went out in the project folder"
        );
        settle_real_time(cx, 200);
        assert!(
            !trek
                .items(cx, &id)
                .iter()
                .any(|i| matches!(i, Item::Error { .. })),
            "{:?}",
            trek.items(cx, &id)
        );
    });
}

#[test]
fn the_git_tool_waits_for_a_worktree_being_made() {
    run(async |cx| {
        let trek = open(cx);
        let (id, _) = worktree_thread(&trek, cx).await;
        open_git(&trek, cx);
        assert!(trek.visible(cx, "gf-NOTES.md"));
        // Being made (again): not missing, nothing to offer yet.
        trek.update(cx, |ws, cx| {
            ws.live.get_mut(&id).unwrap().preparing = true;
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "git-wt-preparing"));
        assert!(
            !trek.visible(cx, "git-wt-local"),
            "no way to move a thread out of a worktree that's on its way"
        );
        // Made: the review comes in without waiting for a turn to end.
        trek.update(cx, |ws, cx| {
            ws.live.get_mut(&id).unwrap().preparing = false;
            cx.notify();
        });
        trek.wait(cx, "the review", |_| true).await;
        trek.render(cx);
        assert!(trek.visible(cx, "gf-NOTES.md"));
    });
}

#[test]
fn the_git_tool_keeps_its_place_and_a_turned_down_commit_message() {
    run(async |cx| {
        let trek = open(cx);
        let (id, _) = worktree_thread(&trek, cx).await;
        open_git(&trek, cx);
        trek.click(cx, "gf-NOTES.md");
        assert!(trek.visible(cx, "git-diff-view"));
        // The thread gets its title: the diff stays open.
        trek.update(cx, |ws, cx| {
            ws.rename(&id, "Add a note to the readme".into(), cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "git-diff-view"));

        // A hook turns the commit down: the message is still there to try again.
        let hook = trek.project.join(".git/hooks/pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "#!/bin/sh\necho 'lint failed' >&2\nexit 1\n").unwrap();
        // Git for Windows runs a hook with a shebang through its own sh: no executable bit needed.
        #[cfg(unix)]
        std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        trek.click(cx, "git-message");
        trek.type_text(cx, "Add a note");
        trek.click(cx, "git-commit");
        let message = |trek: &Trek, cx: &TestAppContext| {
            cx.read(|cx| trek.root.read(cx).right_panel.read(cx).git_message(cx))
        };
        trek.wait(cx, "the commit to be turned down", |_| true)
            .await;
        let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
        while trek.window(cx, |window, cx| trek_app::toast::count(window, cx)) == 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "no word on the commit"
            );
            settle_real_time(cx, 20);
        }
        assert_eq!(message(&trek, cx).as_deref(), Some("Add a note"));
        // Without the hook it goes through, and the box empties.
        std::fs::remove_file(&hook).unwrap();
        trek.render(cx);
        trek.click(cx, "git-commit");
        let dir = trek
            .read(cx, |ws, _| ws.thread(&id).and_then(|t| t.cwd.clone()))
            .unwrap();
        trek.wait(cx, "the commit", |_| clean(&dir)).await;
        trek.wait(cx, "the box to empty", |_| true).await;
        assert_eq!(message(&trek, cx).as_deref(), Some(""));
        // The composer's branch chip reads the same checkout: it catches up with the commit.
        trek.wait(cx, "the changed count to clear", move |ws| {
            ws.git_info.get(&dir).is_some_and(|g| g.changed == 0)
        })
        .await;
    });
}

#[test]
fn threads_editing_one_folder_are_warned_and_offered_a_worktree() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        let first = trek.send(cx, "mock:long 20s");
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        let second = trek.send(cx, "mock:long 20s");
        assert_ne!(first, second);
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.sharing_folder(&first)
            && ws.sharing_folder(&second)));
        assert!(trek.visible(cx, "next-in-worktree"));
        // In a narrow window the warning is cut short before what ends the line.
        let wide = trek.window(cx, |window, _| window.viewport_size());
        cx.simulate_window_resize(trek.window, gpui_kit::size(gpui_kit::px(700.), wide.height));
        // The composer hears of its width as it's drawn, and draws again.
        trek.render(cx);
        trek.render(cx);
        let note = trek.bounds(cx, "folder-shared").expect("the warning");
        let link = trek.bounds(cx, "next-in-worktree").expect("its link");
        let terminal = trek.bounds(cx, "open-terminal").expect("Terminal");
        assert!(
            link.right() <= note.right() && note.right() <= terminal.left(),
            "{link:?} in {note:?}, before {terminal:?}"
        );
        cx.simulate_window_resize(trek.window, wide);
        trek.render(cx);
        // The link opens a new thread for the project, in a worktree.
        trek.click(cx, "next-in-worktree");
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft {
                project: Some(trek.project.clone())
            }
        );
        assert!(trek.read(cx, |ws, _| ws.prefs_in(&Scope::Main).worktree));
        // One stops: the other is alone again.
        trek.update(cx, |ws, cx| ws.interrupt(&first, cx));
        trek.wait_done(cx, &first, RunState::Idle).await;
        assert!(!trek.read(cx, |ws, _| ws.sharing_folder(&second)));
        trek.update(cx, |ws, cx| ws.interrupt(&second, cx));
        trek.wait_done(cx, &second, RunState::Idle).await;
    });
}

#[test]
fn a_merge_from_the_git_tool_leaves_a_pinned_thread_where_it_is() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        worktree::commit(&wt.path, "Add a note").unwrap();
        // Pinned, and watched for a merge of its branch (as after a turn that committed).
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&id, |t| t.branch = Some(wt.branch.clone()))
                .unwrap();
            ws.reload(cx);
            ws.toggle_pin(&id, cx);
        });
        let task = trek.update(cx, |ws, cx| ws.merge_worktree(&id, cx));
        let tid = id.clone();
        trek.wait(cx, "the merge to land", |ws| {
            ws.thread(&tid).is_some_and(|t| t.branch.is_none())
        })
        .await;
        drop(task);
        assert!(
            trek.project.join("NOTES.md").exists(),
            "merged into the project folder"
        );
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned()).unwrap();
        assert!(
            t.settled_at.is_none() && t.pinned_at.is_some(),
            "stays pinned, as a merge seen by the watch would leave it"
        );
    });
}

#[test]
fn a_worktree_threads_project_actions_run_in_its_worktree() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        let ran = common::runs(&trek, cx);
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(
                &project,
                |p| {
                    p.actions = vec![ProjectAction {
                        name: "Check".into(),
                        command: "true".into(),
                    }]
                },
                cx,
            )
        });
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        trek.click(cx, "hub-run");
        assert_eq!(
            *ran.borrow(),
            [("true".to_string(), Some(wt.path.clone()))],
            "on the thread's copy of the code"
        );

        // Once its folder is gone, they run in the project folder.
        std::fs::remove_dir_all(&wt.path).unwrap();
        trek.update(cx, |_, cx| cx.notify());
        trek.render(cx);
        trek.click(cx, "hub-run");
        assert_eq!(
            ran.borrow().last(),
            Some(&("true".to_string(), Some(project)))
        );
    });
}

fn checkpoint_refs(dir: &Path) -> usize {
    git(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/trek/checkpoints/",
        ],
    )
    .unwrap()
    .lines()
    .count()
}

#[test]
fn a_worktree_thread_checkpoints_rewinds_and_forks_in_its_worktree() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:write".into(), vec![], cx)
        });
        trek.wait(cx, "the second note", |ws| {
            ws.live[&id]
                .items
                .iter()
                .filter(|i| matches!(i, Item::TurnEnd { .. }))
                .count()
                == 2
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let notes = || std::fs::read_to_string(wt.path.join("NOTES.md")).unwrap();
        assert_eq!(notes(), "# Notes\n\n- Note 1\n- Note 2\n");
        // Checkpoints of the worktree (as each turn started and ended), their refs in the
        // repository it shares with the project.
        let id2 = id.clone();
        trek.wait(cx, "the second turn's end checkpoint", move |ws| {
            ws.store.checkpoints(&id2).unwrap().len() == 4
        })
        .await;
        assert_eq!(checkpoint_refs(&trek.project), 4);

        // Rewinding puts the worktree's files back; the project folder is untouched.
        let second = trek.read(cx, |ws, _| {
            let items = &ws.live[&id].items;
            let ix = items
                .iter()
                .rposition(|i| matches!(i, Item::User { .. }))
                .unwrap();
            items.ids()[ix].clone()
        });
        assert!(
            trek.update(cx, |ws, cx| ws.rewind(&id, &second, true, cx))
                .is_some()
        );
        let path = wt.path.join("NOTES.md");
        trek.wait(cx, "the restore", move |_| {
            std::fs::read_to_string(&path).is_ok_and(|n| n == "# Notes\n\n- Note 1\n")
        })
        .await;
        assert!(clean(&trek.project) && !trek.project.join("NOTES.md").exists());

        // A fork stays in the worktree, with the checkpoints of the messages it copied.
        let fork = trek
            .update(cx, |ws, cx| {
                ws.fork_thread(&id, trek_app::workspace::ForkAt::End, &Scope::Main, cx)
            })
            .expect("a fork");
        trek.wait(cx, "the fork's checkpoints", |ws| {
            ws.live[&fork].checkpointed.len() == 2
        })
        .await;
        let f = trek.read(cx, |ws, _| ws.thread(&fork).cloned()).unwrap();
        assert_eq!(
            (f.worktree.as_ref(), f.cwd.as_ref()),
            (Some(&wt), Some(&wt.path))
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.project_dir(&f)),
            Some(trek.project.clone())
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.worktree_sharers(&id)),
            [fork.clone()]
        );
        assert_eq!(checkpoint_refs(&trek.project), 4);

        // Removing the worktree moves both threads to the project folder. Their checkpoints were
        // of the worktree, so they go.
        let lose = trek
            .update(cx, |ws, cx| ws.worktree_removal(&id, cx))
            .await
            .unwrap()
            .uncommitted;
        trek.update(cx, |ws, cx| ws.remove_worktree(&id, lose, false, cx))
            .await
            .unwrap();
        for t in [&id, &fork] {
            let t = trek.read(cx, |ws, _| ws.thread(t).cloned()).unwrap();
            assert_eq!(
                (t.worktree, t.cwd, t.native_id),
                (None, Some(trek.project.clone()), None)
            );
        }
        let (a, b) = (id.clone(), fork.clone());
        trek.wait(cx, "the checkpoints to go", move |ws| {
            ws.store.checkpoints(&a).unwrap().is_empty()
                && ws.store.checkpoints(&b).unwrap().is_empty()
        })
        .await;
        assert_eq!(checkpoint_refs(&trek.project), 0);
        // Earlier messages say why their files can't come back.
        let why = trek.read(cx, |ws, _| {
            trek_app::workspace::NoCheckpoint::of(&ws.live[&id], 0, true)
        });
        assert_eq!(why, Some(trek_app::workspace::NoCheckpoint::Missing));
    });
}

/// What the open rewind/undo confirmation says about the files, once it has checked them.
async fn confirm_files(trek: &Trek, cx: &mut TestAppContext) -> String {
    let view = trek.thread_view(cx);
    let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
    loop {
        cx.run_until_parked();
        match view.read_with(cx, |v, _| v.confirm_files()) {
            Some(f) if f != "checking" => return f,
            None => panic!("no confirmation open"),
            _ => {}
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out checking the files"
        );
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
}

#[test]
fn a_thread_whose_worktree_is_missing_rewinds_only_the_conversation() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:write".into(), vec![], cx)
        });
        trek.wait(cx, "the second note", |ws| {
            ws.live[&id]
                .items
                .iter()
                .filter(|i| matches!(i, Item::TurnEnd { .. }))
                .count()
                == 2
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        worktree::commit(&wt.path, "Add notes").unwrap();
        let id2 = id.clone();
        trek.wait(cx, "the second turn's end checkpoint", move |ws| {
            ws.store.checkpoints(&id2).unwrap().len() == 4
        })
        .await;
        assert_eq!(checkpoint_refs(&trek.project), 4);
        std::fs::remove_dir_all(&wt.path).unwrap();
        trek.render(cx);
        let toasts = |trek: &Trek, cx: &mut TestAppContext| {
            trek.window(cx, |window, cx| trek_app::toast::count(window, cx))
        };
        let before = toasts(&trek, cx);

        // Undoing the last turn says the files can't come back, and doesn't try.
        let end = trek
            .items(cx, &id)
            .iter()
            .rposition(|i| matches!(i, Item::TurnEnd { .. }))
            .unwrap();
        let why = trek.read(cx, |ws, _| {
            let start = ws
                .turn_start_item(&id, &ws.live[&id].items.ids()[end])
                .unwrap();
            ws.no_checkpoint(&id, &start)
        });
        assert_eq!(
            why,
            Some(trek_app::workspace::NoCheckpoint::WorktreeMissing)
        );
        trek.click(cx, ("undo-turn", end));
        assert_eq!(confirm_files(&trek, cx).await, "unavailable");
        trek.click(cx, "confirm-go");
        assert_eq!(
            trek.items(cx, &id)
                .iter()
                .filter(|i| matches!(i, Item::User { .. }))
                .count(),
            1
        );
        assert_eq!(trek.composer_text(cx), "mock:write");
        // The undone turn's checkpoints go, from the repository the worktree shared; the first
        // turn's stay for when the worktree is back.
        let tid = id.clone();
        trek.wait(cx, "the undone checkpoints to go", move |ws| {
            ws.store.checkpoints(&tid).unwrap().len() == 2
        })
        .await;
        assert_eq!(checkpoint_refs(&trek.project), 2);
        assert_eq!(toasts(&trek, cx), before, "no failed restore");

        // Recreated from its branch, the first message's files can be put back again.
        trek.click(cx, "wt-recreate");
        let tid = id.clone();
        trek.wait(cx, "the worktree back", move |ws| {
            !ws.live[&tid].preparing
                && ws
                    .thread(&tid)
                    .and_then(|t| t.worktree.clone())
                    .is_some_and(|w| !w.is_missing())
        })
        .await;
        trek.render(cx);
        let end = trek
            .items(cx, &id)
            .iter()
            .rposition(|i| matches!(i, Item::TurnEnd { .. }))
            .unwrap();
        trek.click(cx, ("undo-turn", end));
        assert_eq!(confirm_files(&trek, cx).await, "changes: NOTES.md");
    });
}

#[test]
fn a_fork_sharing_a_worktree_leaves_without_it() {
    run(async |cx| {
        let trek = open(cx);
        let (id, wt) = worktree_thread(&trek, cx).await;
        let fork = trek
            .update(cx, |ws, cx| {
                ws.fork_thread(&id, trek_app::workspace::ForkAt::End, &Scope::Main, cx)
            })
            .expect("a fork");
        // Deleting the fork asks only about the thread: the worktree is the other's too.
        let (ws, tid) = (trek.ws.clone(), fork.clone());
        trek.window(cx, |window, cx| {
            confirm_leave(ws, tid, Leave::Delete, window, cx)
        });
        dialog_open(&trek, cx);
        assert!(!trek.visible(cx, "wt-keep"));
        trek.click(cx, "wt-leave");
        let tid = fork.clone();
        trek.wait(cx, "the fork to go", move |ws| ws.thread(&tid).is_none())
            .await;
        assert!(wt.path.join("NOTES.md").exists(), "the worktree stays");
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).and_then(|t| t.worktree.clone())),
            Some(wt.clone())
        );
        // Alone in it again, the thread is asked as before.
        let (ws, tid) = (trek.ws.clone(), id.clone());
        trek.window(cx, |window, cx| {
            confirm_leave(ws, tid, Leave::Archive, window, cx)
        });
        dialog_open(&trek, cx);
        assert!(trek.visible(cx, "wt-keep"));
    });
}

#[test]
fn the_git_tools_diff_scrolls_sideways_to_reach_long_lines() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        // A line far wider than the panel, committed, then changed so it shows in the diff.
        let wide = "wide ".repeat(160);
        std::fs::write(trek.project.join("wide.md"), format!("- {wide}\n")).unwrap();
        std::fs::write(trek.project.join("NOTES.md"), "short\n").unwrap();
        git(&trek.project, &["add", "-A"]).unwrap();
        git(&trek.project, &["commit", "-qm", "files"]).unwrap();
        std::fs::write(trek.project.join("wide.md"), format!("- {wide}\n- tail\n")).unwrap();
        std::fs::write(trek.project.join("NOTES.md"), "short\nmore\n").unwrap();

        open_git(&trek, cx);
        trek.click(cx, "gf-wide.md");
        trek.render(cx);
        assert!(
            trek.visible(cx, "git-diff-view"),
            "the selected file's diff"
        );

        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        let before = cx
            .read(|cx| panel.read(cx).git_diff_offset(cx))
            .unwrap_or_default();
        // A trackpad's sideways swipe moves the diff content, not just the panel.
        trek.window(cx, |window, cx| {
            window.scroll(
                "git-diff-view",
                ScrollDelta::Pixels(point(px(-240.), px(0.))),
                cx,
            );
        });
        let after = cx
            .read(|cx| panel.read(cx).git_diff_offset(cx))
            .unwrap_or_default();
        assert!(
            after.x != before.x,
            "a sideways swipe moved the diff: {before:?} → {after:?}"
        );
        // A new selection starts the next file's diff back at the top left.
        trek.click(cx, "gf-NOTES.md");
        trek.render(cx);
        let reset = cx
            .read(|cx| panel.read(cx).git_diff_offset(cx))
            .unwrap_or_default();
        assert_eq!(
            reset,
            Point::default(),
            "selecting another file resets the diff's scroll"
        );
    });
}
