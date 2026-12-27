//! Upkeep jobs, through the real window: one is made only once its project is chosen, on the day
//! picked, and each run works in a worktree of its own, never in the owner's checkout.

mod common;

use common::{Trek, make_repo, open, run};
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use trek_app::workspace::Route;
use trek_core::bots::{Control, Schedule, TrekBot, upkeep};
use trek_core::worktree::{self, git};
use trek_core::{HandHolding, RunState};

/// New bot, with the cards on screen.
fn new_bot(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, cx| ws.navigate(Route::Bots, cx));
    trek.render(cx);
    trek.click(cx, "bots-empty-add");
    trek.render(cx);
}

/// Item `n` of the menu `button` opens.
fn choose(trek: &Trek, cx: &mut TestAppContext, button: &'static str, n: usize) {
    trek.click(cx, button);
    trek.render(cx);
    trek.window(cx, |window, cx| window.within("popup-menu").click(n, cx));
    trek.render(cx);
}

fn made(trek: &Trek, cx: &TestAppContext) -> Vec<TrekBot> {
    trek.read(cx, |ws, _| {
        (ws.bots.bots.iter())
            .filter_map(|b| b.trek.clone())
            .collect()
    })
}

#[test]
fn a_job_is_made_with_a_project_and_a_day_and_runs_in_its_own_worktree() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        new_bot(&trek, cx);
        for job in ["flaky", "dead-code", "stale-docs"] {
            assert!(trek.visible(cx, format!("hire-role-{job}")), "{job}");
        }
        trek.click(cx, "hire-role-flaky");
        trek.render(cx);
        trek.click(cx, "hire-make");
        trek.render(cx);
        for shown in ["hire-project", "hire-day", "hire-hour", "hire-level"] {
            assert!(trek.visible(cx, shown), "{shown}");
        }

        // Nothing is made without a project.
        trek.click(cx, "hire-go");
        trek.render(cx);
        assert!(trek.visible(cx, "add-error"));
        assert!(made(&trek, cx).is_empty());

        choose(&trek, cx, "hire-project", 0);
        assert!(!trek.visible(cx, "add-error"));
        choose(&trek, cx, "hire-day", 2);
        choose(&trek, cx, "hire-hour", 7);
        trek.click(cx, ("hire-level", 0usize));
        trek.render(cx);
        // Another job in its place keeps all that was picked.
        trek.click(cx, "hire-roles-all");
        trek.render(cx);
        trek.click(cx, "hire-role-dead-code");
        trek.render(cx);
        trek.click(cx, "hire-make");
        trek.render(cx);
        trek.click(cx, "hire-go");
        trek.render(cx);

        let bot = made(&trek, cx).pop().expect("the job");
        assert_eq!(bot.role, "Remove dead code");
        assert_eq!(bot.instructions, upkeep::DEAD_CODE);
        assert_eq!(bot.project.as_ref(), Some(&trek.project));
        assert!(bot.worktree);
        assert_eq!(
            bot.schedule,
            Some(Schedule::Week {
                day: 2,
                hour: 7,
                minute: 0
            })
        );
        let mut access = upkeep::access();
        access.level = HandHolding::Supervised;
        assert_eq!(bot.access, Some(access));
        assert!(bot.agent.is_none(), "the owner's own agent and model");
        trek.update(cx, |ws, cx| ws.bots_tick(cx));
        assert!(
            made(&trek, cx)[0].threads.is_empty(),
            "nothing runs before its day"
        );
        // Its day come round, it runs once.
        trek.update(cx, |ws, cx| {
            ws.bots.bots[0].created -= 8 * 24 * 60 * 60 * 1000;
            ws.bots_tick(cx);
            ws.bots_tick(cx);
        });
        assert_eq!(made(&trek, cx)[0].threads.len(), 1);

        // In a worktree of its own, named for the work.
        let thread = made(&trek, cx)[0].threads[0].clone();
        trek.wait_done(cx, &thread, RunState::Idle).await;
        let t = trek
            .read(cx, |ws, _| ws.thread(&thread).cloned())
            .expect("its thread");
        let wt = t.worktree.expect("a worktree");
        assert_eq!(t.cwd.as_ref(), Some(&wt.path));
        assert!(wt.path.starts_with(worktree::worktrees_dir()));
        assert!(wt.branch.starts_with("trek/find-code-nothing"), "{wt:?}");
        assert_eq!(t.hand_holding, HandHolding::Supervised);
        let here = git(&trek.project, &["branch", "--show-current"]).unwrap();
        assert_eq!(here.trim(), "main");

        // Run now is another run, in another worktree.
        trek.update(cx, |ws, cx| {
            let id = ws.bots.bots[0].id.clone();
            ws.bot_control(&id, Control::RunNow, cx);
        });
        let next = made(&trek, cx)[0].threads[1].clone();
        trek.wait_done(cx, &next, RunState::Idle).await;
        let other = trek
            .read(cx, |ws, _| {
                ws.thread(&next).and_then(|t| t.worktree.clone())
            })
            .expect("a worktree");
        assert_ne!(other.path, wt.path);
    });
}

#[test]
fn another_kind_after_a_job_has_none_of_what_the_job_had() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        new_bot(&trek, cx);
        trek.click(cx, "hire-role-stale-docs");
        trek.render(cx);
        trek.click(cx, "hire-make");
        trek.render(cx);
        choose(&trek, cx, "hire-project", 0);
        trek.click(cx, "hire-roles-all");
        trek.render(cx);
        trek.click(cx, "hire-role-docs");
        trek.render(cx);
        trek.click(cx, "hire-make");
        trek.render(cx);
        assert!(!trek.visible(cx, "hire-project"));
        trek.click(cx, "hire-go");
        trek.render(cx);

        let bot = made(&trek, cx).pop().expect("the bot");
        assert!(bot.project.is_none() && !bot.worktree && bot.schedule.is_none());
        assert_eq!(bot.access, Some(trek_core::bots::access::Access::safe()));
    });
}
