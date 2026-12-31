//! Reading up through a long thread while its agent works: what's on screen stays put.

mod common;

use common::{Trek, open, run};
use gpui_kit::{SharedString, TestAppContext, point, px};
use trek_agents::AgentEvent;
use trek_core::store::{Item, ToolStatus};

fn started(id: &str, command: &str) -> AgentEvent {
    AgentEvent::ToolStarted {
        id: id.into(),
        title: "Run command".into(),
        detail: command.into(),
    }
}

fn wheel(trek: &Trek, cx: &mut TestAppContext, by: f32) {
    let wheel = gpui_kit::ScrollWheelEvent {
        position: point(px(640.), px(400.)),
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(by))),
        ..Default::default()
    };
    trek.window(cx, |window, cx| {
        _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
    });
    trek.render(cx);
}

/// Where the file each step names is on screen, for the steps in sight.
fn steps(trek: &Trek, cx: &mut TestAppContext) -> Vec<(usize, f32)> {
    (0..30)
        .filter_map(|n| {
            let at = trek.bounds(cx, SharedString::from(format!("path-src/step{n}.rs")))?;
            Some((n, at.top().as_f32()))
        })
        .collect()
}

/// How far each step in sight both times moved.
fn moved(was: &[(usize, f32)], now: &[(usize, f32)]) -> Vec<f32> {
    now.iter()
        .filter_map(|(n, y)| Some(y - was.iter().find(|(w, _)| w == n)?.1))
        .collect()
}

/// The reported case: scrolling up while the agent works, the page jumped by the height of an
/// answer. A pull request's card had gone from far above to the command that spoke of it, and
/// every row between was taken to be as tall as its neighbour.
#[test]
fn a_card_that_moves_down_the_thread_leaves_the_page_where_it_is() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            // No `gh` to ask: the card is made from the command alone.
            ws.pr_checks.set_gh_path(Some("/nonexistent/gh".into()));
            let made = AgentEvent::ToolFinished {
                id: "c1".into(),
                output: "https://github.com/acme/web/pull/43\n".into(),
                ok: true,
            };
            let create = "gh pr create --title \"A motion pass\" --base main";
            ws.apply_events(&id, vec![started("c1", create), made], cx);
            // Short rows and tall ones in turn, so a height a row out shows.
            let mut answers = vec![];
            for n in 0..30 {
                answers.push(Item::Tool {
                    id: format!("t{n}"),
                    title: "Run command".into(),
                    detail: "cargo test".into(),
                    output: String::new(),
                    status: ToolStatus::Done,
                });
                let more = "It reads the flags and then opens the window.\n\n".repeat(n % 5 * 3);
                answers.push(Item::Assistant {
                    text: format!("Look at `src/step{n}.rs` first.\n\n{more}"),
                });
            }
            let live = ws.live.get_mut(&id).unwrap();
            for item in answers {
                live.items.push(item);
            }
            live.revision += 1;
            cx.notify();
        });
        trek.render(cx);
        trek.render(cx);
        for _ in 0..30 {
            wheel(&trek, cx, 60.);
        }
        let list = cx.read(|cx| trek.root.read(cx).thread_view.read(cx).list(cx));
        let before = steps(&trek, cx);
        assert!(!before.is_empty());
        assert!(list.logical_scroll_top().item_ix > 5, "well below the card");

        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![started("k", "gh pr checks 43")], cx)
        });
        cx.run_until_parked();
        trek.render(cx);
        let last = trek.read(cx, |ws, _| ws.live[&id].items.last().cloned());
        assert!(
            matches!(&last, Some(Item::Tool { id, .. }) if id != "k"),
            "the card is at the call now: {last:?}"
        );
        let after = steps(&trek, cx);
        let by = moved(&before, &after);
        assert_eq!(by.len(), before.len(), "{before:?} {after:?}");
        assert!(by.iter().all(|y| y.abs() < 1.), "{before:?} {after:?}");

        // And on up, each turn of the wheel moves the page by as much as it was turned.
        let mut was = after;
        for turn in 0..15 {
            wheel(&trek, cx, 60.);
            let now = steps(&trek, cx);
            let by = moved(&was, &now);
            assert!(
                by.iter().all(|y| (y - 60.).abs() < 1.),
                "turn {turn}: {was:?} {now:?}"
            );
            was = now;
        }
    });
}
