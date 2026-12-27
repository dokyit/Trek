//! Checking out another branch from the composer's branch chip: never under a working agent,
//! never a branch another worktree has, and what's on screen follows (open files, the chip).

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use std::path::Path;
use trek_core::RunState;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A repo on `main` with a `feature` branch: `a.rs` says "main" on one and "feature" on the other.
fn two_branches(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@t"),
        ("commit.gpgSign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a.rs"), "main\n").unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "init"]);
    git(dir, &["switch", "-qc", "feature"]);
    std::fs::write(dir.join("a.rs"), "feature\n").unwrap();
    git(dir, &["commit", "-qam", "feature"]);
    git(dir, &["switch", "-q", "main"]);
}

async fn on_branch(trek: &Trek, cx: &mut TestAppContext, branch: &str) {
    let (dir, want) = (trek.project.clone(), Some(branch.to_string()));
    trek.wait(cx, &format!("the chip to say {branch}"), |ws| {
        ws.git_info.get(&dir).is_some_and(|g| g.branch == want)
    })
    .await;
    trek.render(cx);
}

#[test]
fn open_files_follow_a_branch_switch_and_unsaved_edits_are_not_saved_over_it_unasked() {
    run(async |cx| {
        let trek = open(cx);
        two_branches(&trek.project);
        let file = trek.project.join("a.rs");
        trek.update(cx, |ws, cx| ws.refresh_git_at(trek.project.clone(), cx));
        on_branch(&trek, cx, "main").await;
        trek.update(cx, |ws, cx| ws.open_editor(file.clone(), None, cx));
        trek.render(cx);
        let editor = trek
            .root
            .read_with(cx, |r, cx| r.editor(cx))
            .expect("editor view");
        let text = |cx: &mut TestAppContext| {
            editor.read_with(cx, |e, cx| e.text_state().read(cx).value().to_string())
        };
        assert_eq!(text(cx), "main\n");

        trek.update(cx, |ws, cx| {
            ws.switch_branch(trek.project.clone(), "feature".into(), cx)
        });
        on_branch(&trek, cx, "feature").await;
        assert_eq!(
            text(cx),
            "feature\n",
            "a clean tab shows the branch checked out"
        );

        // Edited, not saved, and the branch changes under it: the edit stays, and the first save
        // says the file moved on instead of writing the other branch's version back.
        trek.window(cx, |window, cx| {
            editor.update(cx, |e, cx| {
                e.text_state()
                    .update(cx, |s, cx| s.insert("// mine\n", window, cx))
            })
        });
        cx.run_until_parked();
        trek.update(cx, |ws, cx| {
            ws.switch_branch(trek.project.clone(), "main".into(), cx)
        });
        on_branch(&trek, cx, "main").await;
        assert!(editor.read_with(cx, |e, _| e.dirty()));
        assert_eq!(text(cx), "// mine\nfeature\n");
        editor.update(cx, |e, cx| e.save_now(cx));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "main\n",
            "not written over unasked"
        );
        editor.update(cx, |e, cx| e.save_now(cx));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "// mine\nfeature\n",
            "saving again writes it"
        );
    });
}

#[test]
fn no_branch_is_switched_under_a_working_agent() {
    run(async |cx| {
        let trek = open(cx);
        two_branches(&trek.project);
        trek.update(cx, |ws, cx| ws.send("mock:long 600s".into(), vec![], cx));
        let id = trek.thread_id(cx);
        trek.wait(cx, "the long turn", |ws| ws.turn_running(&id))
            .await;
        assert!(
            trek.read(cx, |ws, _| ws.switch_blocked(&trek.project))
                .is_some()
        );
        // A subfolder of the checkout counts too.
        std::fs::create_dir_all(trek.project.join("sub")).unwrap();
        assert!(
            trek.read(cx, |ws, _| ws.switch_blocked(&trek.project.join("sub")))
                .is_some()
        );
        trek.update(cx, |ws, cx| {
            ws.switch_branch(trek.project.clone(), "feature".into(), cx)
        });
        cx.run_until_parked();
        assert_eq!(git(&trek.project, &["branch", "--show-current"]), "main");

        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(
            trek.read(cx, |ws, _| ws.switch_blocked(&trek.project))
                .is_none()
        );
        trek.update(cx, |ws, cx| {
            ws.switch_branch(trek.project.clone(), "feature".into(), cx)
        });
        on_branch(&trek, cx, "feature").await;
    });
}

#[test]
fn branches_other_worktrees_have_are_named_and_every_branch_is_listed() {
    let dir = common::new_project("branches");
    two_branches(&dir);
    for n in 0..25 {
        git(&dir, &["branch", &format!("b{n:02}")]);
    }
    let wt = dir.with_extension("wt");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "elsewhere",
            wt.to_str().unwrap(),
        ],
    );
    let info = trek_app::workspace::read_git_info(&dir);
    assert_eq!(info.elsewhere, ["elsewhere"]);
    assert_eq!(info.branches.len(), 28, "{:?}", info.branches);
    assert!(info.head.is_some());
    let _ = std::fs::remove_dir_all(&wt);
}

#[test]
fn the_git_read_gathers_everything_the_chip_and_panel_show() {
    let dir = common::new_project("git-read");
    two_branches(&dir);
    std::fs::write(dir.join("new.rs"), "untracked\n").unwrap();
    std::fs::write(dir.join("a.rs"), "edited\n").unwrap();
    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            "https://example.com/acme/app.git",
        ],
    );
    let info = trek_app::workspace::read_git_info(&dir);
    assert!(info.is_repo);
    assert_eq!(info.branch.as_deref(), Some("main"));
    assert_eq!(info.default_branch.as_deref(), Some("main"));
    assert_eq!(info.changed, 2, "one edit and one untracked file");
    assert_eq!((info.ahead, info.behind), (0, 0), "no upstream");
    assert_eq!(info.head, Some(git(&dir, &["rev-parse", "HEAD"])));
    assert_eq!(info.branches.len(), 2, "{:?}", info.branches);
    assert!(info.branches.iter().any(|b| b == "feature") && info.elsewhere.is_empty());
    assert!(
        info.remote
            .as_deref()
            .is_some_and(|r| r.contains("acme/app")),
        "{:?}",
        info.remote
    );
    // Not a repository: nothing to say.
    let plain = common::new_project("git-read-plain");
    assert_eq!(
        trek_app::workspace::read_git_info(&plain),
        trek_app::workspace::GitInfo::default()
    );
}

#[test]
fn a_git_read_is_counted_until_it_lands_so_a_screenshot_can_wait_for_the_chip() {
    run(async |cx| {
        let trek = open(cx);
        two_branches(&trek.project);
        // Not through `trek.update`, which lets the read land before it returns.
        let (before, during) = trek.ws.update(cx, |ws, cx| {
            let before = ws.git_inflight;
            ws.refresh_git_at(trek.project.clone(), cx);
            (before, ws.git_inflight)
        });
        assert_eq!(during, before + 1, "counted from the moment it's asked for");
        trek.wait(cx, "every git read to land", |ws| ws.git_inflight == 0)
            .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws
                .git_info
                .get(&trek.project)
                .and_then(|g| g.branch.clone()))
                .as_deref(),
            Some("main")
        );
    });
}

#[test]
fn git_errors_read_as_sentences_with_the_files_they_name() {
    use trek_app::workspace::git_error;
    let dirty = "error: Your local changes to the following files would be overwritten by checkout:\n\ta.rs\n\tb.rs\nPlease commit your changes or stash them before you switch branches.\nAborting\n";
    assert_eq!(
        git_error(dirty, "x"),
        "Your local changes to the following files would be overwritten by checkout a.rs, b.rs. Commit or stash them first."
    );
    assert_eq!(
        git_error(
            "fatal: 'wtb' is already used by worktree at '/tmp/w'\n",
            "x"
        ),
        "'wtb' is already used by worktree at '/tmp/w'"
    );
    assert_eq!(git_error("", "git switch failed"), "git switch failed");
}

/// A branch with a long name is cut short on the line under the composer: it never runs on over
/// what ends the line, and the whole name is in its menu.
#[test]
fn a_long_branch_name_shortens_before_the_terminal() {
    run(async |cx| {
        let trek = open(cx);
        two_branches(&trek.project);
        let long = format!("feature-{}", "a-very-long-name-".repeat(12));
        let long = long.trim_end_matches('-');
        git(&trek.project, &["switch", "-qc", long]);
        trek.update(cx, |ws, cx| ws.refresh_git_at(trek.project.clone(), cx));
        on_branch(&trek, cx, long).await;
        // The composer hears of its width as it's drawn, and draws again.
        trek.render(cx);
        let lead = trek.bounds(cx, "composer-lead").expect("the lead");
        let branch = trek.bounds(cx, "branch-chip").expect("the branch");
        let terminal = trek.bounds(cx, "open-terminal").expect("Terminal");
        assert!(
            branch.right() <= lead.right() && lead.right() <= terminal.left(),
            "{branch:?} in {lead:?}, before {terminal:?}"
        );
    });
}

/// A new thread says where it runs under its message box at every width, on one line: short of
/// room its words go to their icons, and nothing runs past the card.
#[test]
fn where_a_new_thread_runs_stays_under_its_box_in_a_narrow_window() {
    run(async |cx| {
        let trek = open(cx);
        two_branches(&trek.project);
        std::fs::write(trek.project.join("new.txt"), "new").unwrap();
        trek.update(cx, |ws, cx| ws.refresh_git_at(trek.project.clone(), cx));
        on_branch(&trek, cx, "main").await;
        let mut place = vec![];
        for wide in [1400f32, 900., 760., 700.] {
            cx.simulate_window_resize(trek.window, gpui_kit::size(wide.into(), 800f32.into()));
            // The composer hears of its width as it's drawn, and draws again.
            trek.render(cx);
            trek.render(cx);
            let card = trek.bounds(cx, "composer-card").expect("the box");
            for id in [
                "project-picker",
                "machine-chip",
                "env-place",
                "branch-chip",
                "open-terminal",
            ] {
                let chip = trek
                    .bounds(cx, id)
                    .unwrap_or_else(|| panic!("{id} at {wide}"));
                assert!(chip.top() >= card.bottom(), "{id} at {wide}: {chip:?}");
                assert!(
                    chip.left() >= card.left() && chip.right() <= card.right(),
                    "{id} at {wide}: {chip:?} past {card:?}"
                );
            }
            let branch = trek.bounds(cx, "branch-chip").unwrap();
            let terminal = trek.bounds(cx, "open-terminal").unwrap();
            assert!(branch.right() <= terminal.left(), "{branch:?} {terminal:?}");
            place.push((
                card.size.width,
                trek.bounds(cx, "env-place").unwrap().size.width,
            ));
        }
        assert!(
            place[3].1 < place[0].1,
            "Local is its icon in a narrow window: {place:?}"
        );
        // A long branch name is cut short; the short name beside it is not.
        let project =
            |cx: &mut TestAppContext| trek.bounds(cx, "project-picker").unwrap().size.width;
        let whole = project(cx);
        let long = "a-very-long-name-".repeat(12);
        let long = long.trim_end_matches('-');
        git(&trek.project, &["switch", "-qc", long]);
        trek.update(cx, |ws, cx| ws.refresh_git_at(trek.project.clone(), cx));
        on_branch(&trek, cx, long).await;
        trek.render(cx);
        assert_eq!(project(cx), whole, "the project's name is cut");
        let branch = trek.bounds(cx, "branch-chip").unwrap();
        let terminal = trek.bounds(cx, "open-terminal").unwrap();
        assert!(branch.right() <= terminal.left(), "{branch:?} {terminal:?}");
    });
}
