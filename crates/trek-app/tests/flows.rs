//! End-to-end flows through the real window: composer, transcript, cards, working bar, shortcuts.
//! The mock agent plays each script; see `trek_agents::mock` for what each keyword does.

mod common;

use common::long_answer;
use common::{Trek, open, open_with, run};
use gpui_kit::{Focusable as _, TestAppContext};
use trek_agents::AgentEvent;
use trek_app::workspace::{Route, SettingsPage, UpdateStatus};
use trek_core::settings::FollowUp;
use trek_core::store::{Item, ToolStatus};
use trek_core::{HandHolding, RunState};

fn turn_ends(items: &[Item]) -> usize {
    items
        .iter()
        .filter(|i| matches!(i, Item::TurnEnd { .. }))
        .count()
}

#[test]
fn a_new_thread_streams_an_answer_and_ends_with_a_footer() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "explain the startup");
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.title.clone())),
            Some("explain the startup".into())
        );
        trek.wait_done(cx, &id, RunState::Idle).await;
        let items = trek.items(cx, &id);
        assert!(matches!(&items[0], Item::User { text, .. } if text == "explain the startup"));
        assert!(
            matches!(items.last(), Some(Item::TurnEnd { .. })),
            "{items:?}"
        );
        assert!(trek.answers(cx, &id).starts_with("## How the app starts"));
        // The thought before the answer folds away; the answer and its footer show.
        assert_eq!(
            trek.rows(cx),
            ["user", "group: Thought it through", "assistant", "end"]
        );
        let end = items.len() - 1;
        assert!(
            trek.visible(cx, ("copy-turn", end)),
            "the footer row is drawn by the (cached) transcript"
        );
        assert_eq!(trek.working_bar(cx), None);
        assert_eq!(trek.composer_text(cx), "", "the composer clears on send");
        // Context usage reached the thread.
        assert!(trek.read(cx, |ws, _| {
            ws.live[&id]
                .context
                .is_some_and(|(used, window)| used > 0 && window == 200_000)
        }));
    });
}

#[test]
fn mock_threads_title_themselves_without_a_model() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.auto_title = true);
        // Claude Code looks ready, as in the real app; titles would normally go through it.
        trek.update(cx, |ws, _| {
            ws.agents.push(trek_core::detect::DetectedAgent {
                agent: trek_core::AgentId::ClaudeCode,
                name: "Claude Code".into(),
                path: None,
                version: None,
                availability: trek_core::detect::Availability::Ready,
                models: vec![],
                install_hint: None,
            })
        });
        let id = trek.send(cx, "explain the startup");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // Named by the mock as the turn ends: no title task, no `claude -p`.
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.title.clone())),
            Some("How the app starts".into())
        );
        // Only the first turn names the thread.
        trek.update(cx, |ws, cx| ws.rename(&id, "My title".into(), cx));
        trek.send(cx, "mock:long 1ms");
        let tid = id.clone();
        trek.wait(cx, "the second turn", |ws| {
            turn_ends(&ws.live[&tid].items) == 2
        })
        .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.title.clone())),
            Some("My title".into())
        );
    });
}

#[test]
fn tool_calls_fold_into_summary_rows() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "use the tools");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(
            trek.rows(cx),
            [
                "user",
                "group: Ran 1 command, read 1 file, and ran 1 search",
                "assistant",
                "group: Ran 1 command and edited 2 files",
                "assistant",
                "end"
            ]
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws
                .thread(&id)
                .map(|t| (t.additions, t.deletions))),
            Some((14, 3))
        );
        // Opening a group lists its calls; each one opens to its output.
        let first = trek.item_ix(cx, &id, |i| matches!(i, Item::Reasoning { .. }));
        trek.click(cx, ("tool-group", first));
        assert_eq!(
            &trek.rows(cx)[1..6],
            [
                "group: Ran 1 command, read 1 file, and ran 1 search",
                "  thought",
                "  tool",
                "  tool",
                "  tool"
            ]
        );
        let ls = trek.item_ix(
            cx,
            &id,
            |i| matches!(i, Item::Tool { detail, .. } if detail == "ls -la"),
        );
        assert!(!trek.visible(cx, ("tool-out", ls)));
        // A row that has output says it opens.
        assert!(trek.visible(cx, ("tool-chevron", ls)));
        trek.click(cx, ("tool", ls));
        assert!(trek.visible(cx, ("tool-out", ls)));
        // Tool calls stay out of the Markdown export.
        let md = trek.read(cx, |ws, _| ws.transcript_markdown(&id));
        assert!(md.starts_with("# use the tools\n\n## You\n\nuse the tools\n"));
        assert!(md.contains("All 14 tests pass."));
        assert!(!md.contains("ls -la") && !md.contains("Thought"));
    });
}

#[test]
fn opening_a_group_at_the_bottom_keeps_what_was_clicked_in_view() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "use the tools");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // On both platforms: the thread view scrolls an opened group into view on each.
        let first = trek.item_ix(cx, &id, |i| matches!(i, Item::Reasoning { .. }));
        trek.click(cx, ("tool-group", first));
        assert!(trek.visible(cx, ("tool-group", first)));
        assert!(trek.visible(cx, ("reasoning", first)));
        // Its first member opens and closes alone: the group stays open.
        trek.click(cx, ("reasoning", first));
        trek.click(cx, ("reasoning", first));
        assert!(trek.visible(cx, ("reasoning", first)));
        // Closing it again is one more click on the same header.
        trek.click(cx, ("tool-group", first));
        assert!(!trek.visible(cx, ("reasoning", first)));
    });
}

#[test]
fn sub_agents_out_after_the_answer_keep_the_thread_waiting_until_they_report() {
    run(async |cx| {
        let trek = open(cx);
        // Out for 10 s of real time, which the assertions below must beat: 3 s didn't survive a
        // loaded machine (the rows were "Done" by the time they were read).
        let id = trek.send(cx, "send subagents 10s");
        let tid = id.clone();
        trek.wait(cx, "the first turn to end with agents still out", |ws| {
            let l = &ws.live[&tid];
            l.turn_started.is_none() && l.background.len() == 2 && l.active_tasks() == 2 && l.items.iter().any(|i| matches!(i, Item::Assistant { text } if text.contains("Both scouts are out")))
        })
        .await;
        // The agent's answer is in (its turn has its footer), but it waits on the agents it sent:
        // it's at work, in the Working group, with the header saying on what.
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        assert_eq!(turn_ends(&trek.items(cx, &id)), 1);
        assert!(trek.read(cx, |ws, _| ws.waiting(&id)));
        assert!(trek.read(cx, |ws, _| ws.sections().iter().any(|(s, ts)| *s
            == trek_core::store::Section::Working
            && ts.iter().any(|t| t.id == id))));
        assert!(
            trek.working_bar(cx)
                .is_some_and(|l| l.starts_with("Waiting on 2 sub-agents · ")),
            "{:?}",
            trek.working_bar(cx)
        );
        trek.render(cx);
        assert!(trek.visible(cx, "working-bar") && trek.visible(cx, "waiting-on"));
        assert!(
            trek.read(cx, |ws, _| ws.any_turn_running()),
            "the Mac stays awake while they work"
        );
        // Their calls stay "running" (the tool call returned at once; the agent is still out).
        assert!(trek.items(cx, &id).iter().filter(|i| matches!(i, Item::Tool { title, status: ToolStatus::Running, .. } if title == "Subagent")).count() == 2);
        // Each is a row of its own, as sub-agents Trek runs are, with what it's doing now.
        let first = trek.item_ix(
            cx,
            &id,
            |i| matches!(i, Item::Tool { title, .. } if title == "Subagent"),
        );
        let rows = trek.rows(cx);
        assert!(
            rows.contains(&"subagent: Map the HTTP routes (Running)".to_string())
                && rows.contains(&"subagent: Audit error handling (Running)".to_string()),
            "{rows:?}"
        );
        assert!(trek.visible(cx, ("subagent", first)));
        trek.wait(cx, "progress from a sub-agent", |ws| {
            ws.live[&tid]
                .tasks
                .iter()
                .any(|t| t.activity == "Reading src/routes.rs")
        })
        .await;
        assert!(
            trek.rows(cx).contains(
                &"subagent: Map the HTTP routes (Reading src/routes.rs · 2 steps)".to_string()
            ),
            "{:?}",
            trek.rows(cx)
        );
        // Opened, the row shows the calls it made.
        trek.click(cx, ("subagent", first));
        assert!(trek.visible(cx, ("subagent-activity", first)));
        let rows = trek.rows(cx);
        let at = rows
            .iter()
            .position(|r| r.starts_with("subagent: Map the HTTP routes"))
            .unwrap();
        assert_eq!(
            rows[at + 1..at + 3],
            [
                "  Read 1 file · Exploring the project".to_string(),
                "  Read src/routes.rs".to_string()
            ],
            "{rows:?}"
        );

        // They report: the agent takes a turn of its own with what they found, and is done.
        trek.wait(cx, "the agent's own turn after the report", |ws| ws.live[&tid].items.iter().any(|i| matches!(i, Item::Assistant { text } if text.contains("Both scouts reported back")))).await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let items = trek.items(cx, &id);
        assert!(trek.read(cx, |ws, _| {
            ws.live[&id].tasks.iter().all(|t| t.done == Some(true))
        }));
        assert!(
            items
                .iter()
                .filter(|i| matches!(
                    i,
                    Item::Tool {
                        status: ToolStatus::Done,
                        ..
                    }
                ))
                .count()
                == 2
        );
        assert_eq!(turn_ends(&items), 2);
        assert!(matches!(items.last(), Some(Item::TurnEnd { .. })));
        assert!(!trek.read(cx, |ws, _| ws.waiting(&id)));
        assert_eq!(trek.working_bar(cx), None);
        trek.render(cx);
        assert!(!trek.visible(cx, "working-bar"));
    });
}

#[test]
fn permission_cards_allow_deny_and_always_allow() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:permission");
        trek.wait_needs_you(cx, &id).await;
        assert!(trek.read(cx, |ws, _| ws.needs_you_count() == 1));
        assert!(trek.visible(cx, "allow"), "the approval card shows");
        assert_eq!(
            trek.working_bar(cx),
            None,
            "the card takes the working bar's place"
        );
        trek.click(cx, "allow");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("Migrations applied"));
        assert!(!trek.visible(cx, "allow"));

        trek.send(cx, "permission again");
        trek.wait_needs_you(cx, &id).await;
        trek.click(cx, "deny");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("won't run it"));
        let last_tool = trek.items(cx, &id).into_iter().rev().find_map(|i| {
            if let Item::Tool { status, .. } = i {
                Some(status)
            } else {
                None
            }
        });
        assert_eq!(last_tool, Some(ToolStatus::Denied), "declined, not failed");

        trek.send(cx, "permission once more");
        trek.wait_needs_you(cx, &id).await;
        trek.click(cx, "allow-session");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // Always allowed for this session: the next one runs without asking.
        trek.send(cx, "permission, last time");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(turn_ends(&trek.items(cx, &id)), 4);
    });
}

/// The approval card answers from the keyboard: each button shows its keys, a key pressed as the
/// card comes up answers nothing (it says so), Deny and Allow each take one chord once it's been
/// up a moment, Always allow… opens the rule row and allows nothing yet, typing in the composer
/// goes to the composer, and Tab from the composer lands on the card's first button, Deny.
#[test]
fn permission_cards_answer_from_the_keyboard() {
    use trek_app::keys::{Id, keystroke};
    use trek_app::thread_view::KEY_GUARD;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:permission");
        trek.wait_needs_you(cx, &id).await;
        trek.render(cx);
        for key in [
            Id::AllowRequest,
            Id::AllowRequestForSession,
            Id::AlwaysAllowRequest,
            Id::DenyRequest,
        ] {
            assert!(
                trek.visible(cx, format!("key-{}", key.name())),
                "{key:?}'s keys are on its button"
            );
        }

        // Too soon: the card stays, and nothing went to the agent.
        trek.press(cx, &keystroke(Id::AllowRequest));
        trek.render(cx);
        assert!(
            trek.visible(cx, "allow"),
            "a key just as it came up answers nothing"
        );
        assert!(trek.read(cx, |ws, _| !ws.live[&id].permissions.is_empty()));

        // Typing goes to the composer, card or no card.
        trek.type_text(cx, "yes and no");
        assert_eq!(trek.composer_text(cx), "yes and no");
        assert!(trek.visible(cx, "allow"));

        std::thread::sleep(KEY_GUARD);
        trek.press(cx, &keystroke(Id::DenyRequest));
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("won't run it"));
        assert!(!trek.visible(cx, "allow"));
        assert_eq!(
            trek.composer_text(cx),
            "yes and no",
            "the draft is left as it was"
        );
        trek.press(cx, "secondary-a");
        trek.press(cx, "backspace");
        assert_eq!(trek.composer_text(cx), "");

        trek.send(cx, "permission again");
        trek.wait_needs_you(cx, &id).await;
        trek.render(cx);
        std::thread::sleep(KEY_GUARD);
        trek.press(cx, &keystroke(Id::AlwaysAllowRequest));
        trek.render(cx);
        assert!(
            trek.visible(cx, "always-allow-pattern"),
            "the rule row opens"
        );
        assert!(
            trek.read(cx, |ws, _| !ws.live[&id].permissions.is_empty()),
            "and nothing is allowed yet"
        );
        trek.click(cx, "always-allow-cancel");
        trek.press(cx, &keystroke(Id::AllowRequest));
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("Migrations applied"));

        // One Tab from the composer, and Enter on what it reached: Deny.
        trek.send(cx, "permission once more");
        trek.wait_needs_you(cx, &id).await;
        trek.render(cx);
        trek.press(cx, "tab");
        trek.press(cx, "enter");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let items = trek.items(cx, &id);
        let last_tool = items.iter().rev().find_map(|i| match i {
            Item::Tool { status, .. } => Some(*status),
            _ => None,
        });
        assert_eq!(
            last_tool,
            Some(ToolStatus::Denied),
            "Deny, the safe one, is first"
        );

        // With no card up the keys do nothing here.
        trek.press(cx, &keystroke(Id::AllowRequest));
        assert!(trek.read(cx, |ws, _| ws.live[&id].permissions.is_empty()));
        assert_eq!(turn_ends(&trek.items(cx, &id)), 3);
    });
}

#[test]
fn stopping_while_a_card_is_up_clears_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "permission");
        trek.wait_needs_you(cx, &id).await;
        assert!(trek.visible(cx, "deny"));
        trek.press(cx, "secondary-.");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(!trek.visible(cx, "deny"));
        assert!(trek.read(cx, |ws, _| ws.live[&id].permissions.is_empty()
            && ws.needs_you_count() == 0));
        assert!(
            matches!(trek.items(cx, &id).last(), Some(Item::Notice { text }) if text == "Interrupted")
        );
    });
}

#[test]
fn the_working_bar_follows_the_thread_on_screen() {
    run(async |cx| {
        let trek = open(cx);
        // Longer than any other turn here can take (30 s ran out on a loaded machine while the
        // other thread's turn was still being waited for): the delete below ends it.
        let id = trek.send(cx, "mock:long 600s");
        let tid = id.clone();
        trek.wait(cx, "the build to start", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .any(|i| matches!(i, Item::Tool { .. }))
        })
        .await;
        assert!(trek.visible(cx, "working-bar"));
        // The build shows live in the bar, not (yet) in the transcript.
        assert!(trek.visible(cx, "live-group"));
        assert_eq!(trek.rows(cx), ["user"]);
        trek.press(cx, "secondary-n");
        assert_eq!(trek.working_bar(cx), None, "a draft has no working bar");
        let other = trek.send(cx, "meanwhile, explain");
        trek.wait_done(cx, &other, RunState::Idle).await;
        assert_eq!(trek.working_bar(cx), None, "the thread on screen is idle");
        assert_eq!(
            trek.run_state(cx, &id),
            RunState::Working,
            "the other one still works"
        );
        let section = trek.read(cx, |ws, _| {
            ws.sections()
                .into_iter()
                .find(|(_, t)| t.iter().any(|t| t.id == id))
                .map(|(s, _)| s)
        });
        assert_eq!(section, Some(trek_core::store::Section::Working));
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        assert!(trek.working_bar(cx).is_some());
        assert!(trek.visible(cx, "working-bar"));
        // Deleting a working thread ends its session.
        trek.update(cx, |ws, cx| ws.delete_thread(&id, cx));
        assert!(trek.read(cx, |ws, _| !ws.any_turn_running()));
        assert_eq!(trek.working_bar(cx), None);
    });
}

#[test]
fn a_running_turn_paces_its_frames() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:long 30s");
        let tid = id.clone();
        trek.wait(cx, "the build to start", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .any(|i| matches!(i, Item::Tool { .. }))
        })
        .await;
        trek.render(cx);
        // What the turn brings is drawn at most every 30 ms; input still draws at once (GPUI).
        assert_eq!(
            trek.window(cx, |window, _| window.frame_pace()),
            Some(trek_app::thread_view::TURN_FRAME_PACE)
        );
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        // The pace lapses a quarter second after the last frame that asked for it.
        std::thread::sleep(std::time::Duration::from_millis(300));
        trek.render(cx);
        assert_eq!(trek.window(cx, |window, _| window.frame_pace()), None);
    });
}

#[test]
fn thread_windows_have_their_own_working_bar() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:long 30s");
        let tid = id.clone();
        trek.wait(cx, "the build to start", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .any(|i| matches!(i, Item::Tool { .. }))
        })
        .await;
        let own = trek.open_thread_window(cx, &id);
        assert!(trek.visible_in(cx, own, "working-bar"));
        // The main window moves on to a new thread; the thread's own window keeps its bar.
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        assert!(!trek.visible(cx, "working-bar"));
        assert!(trek.visible_in(cx, own, "working-bar"));
        // Its bar shows the live group too; the transcript has it once it's over.
        assert!(trek.visible_in(cx, own, "live-group"));
        let group = trek.item_ix(cx, &id, |i| matches!(i, Item::Reasoning { .. }));
        assert!(!trek.visible_in(cx, own, ("tool-group", group)));
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(!trek.visible_in(cx, own, "working-bar"));
        // Its transcript is cached too, and still draws what changed.
        assert!(trek.visible_in(cx, own, ("tool-group", group)));
        let notice = trek.item_ix(
            cx,
            &id,
            |i| matches!(i, Item::Notice { text } if text == "Interrupted"),
        );
        assert_eq!(notice, trek.items(cx, &id).len() - 1);
    });
}

/// Markdown with a heading, a list, a code block and multi-byte characters.
const STREAMED: &str = "## Café startup — what happens\n\nStartup lives in `src/main.rs`:\n\n- **Flags** are parsed first — naïvely, but fast.\n- Settings load from `config.toml`.\n\n```rust\nfn main() {\n    app::run();\n}\n```\n\nThat's all ✓.";

/// Every document the transcript drew holds exactly the text of the item it's drawn for.
fn assert_documents_match(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    let items = trek.items(cx, id);
    let docs = trek.drawn_markdown(cx);
    assert!(!docs.is_empty(), "no documents drawn");
    for (ix, source) in docs {
        if let Some(Item::Assistant { text } | Item::Reasoning { text }) = items.get(ix) {
            assert_eq!(&source, text, "document for item {ix}");
        }
    }
}

#[test]
fn streamed_answers_draw_their_full_text() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![AgentEvent::ReasoningDelta(
                    "Looking at the entry point first.".into(),
                )],
                cx,
            )
        });
        // A batch of tokens at a time, each drawn before the next arrives, as while streaming.
        let chars: Vec<char> = STREAMED.chars().collect();
        for (n, chunk) in chars.chunks(7).enumerate() {
            let delta: String = chunk.iter().collect();
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, vec![AgentEvent::TextDelta(delta)], cx)
            });
            if n == 4 {
                // Built on its first frame, mid-stream, from the text so far.
                let answer = trek.item_ix(cx, &id, |i| matches!(i, Item::Assistant { .. }));
                assert!(trek.drawn_markdown(cx).iter().any(|(ix, _)| *ix == answer));
                assert_documents_match(&trek, cx, &id);
            }
        }
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    AgentEvent::TextDone(STREAMED.into()),
                    AgentEvent::TurnComplete { error: None },
                ],
                cx,
            )
        });
        assert_eq!(trek.answers(cx, &id), STREAMED);
        assert_documents_match(&trek, cx, &id);
    });
}

#[test]
fn documents_follow_answers_that_move() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        // Agents that hide their reasoning leave empty thoughts, dropped when the turn ends; the
        // answers after them move up. Once to a longer answer's place, once to one of equal length.
        for (first, second) in [
            ("First answer.", "Second, longer answer here."),
            ("Alpha", "Omega"),
        ] {
            for answer in [first, second] {
                let events = vec![
                    AgentEvent::ReasoningDelta(String::new()),
                    AgentEvent::TextDelta(answer.into()),
                    AgentEvent::TextDone(answer.into()),
                ];
                trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
            }
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, vec![AgentEvent::TurnComplete { error: None }], cx)
            });
            assert_documents_match(&trek, cx, &id);
        }
        assert_eq!(
            trek.answers(cx, &id),
            "First answer.\nSecond, longer answer here.\nAlpha\nOmega"
        );
        assert_eq!(
            trek.rows(cx).iter().filter(|r| *r == "assistant").count(),
            4
        );
    });
}

#[test]
fn a_long_answer_is_drawn_in_parts_that_add_up_to_it() {
    run(async |cx| {
        let trek = open(cx);
        // The transcript at the window's full width (the hub hidden): each part stays on screen
        // while it's the last, as the counts below assume.
        trek.update(cx, |ws, _| ws.settings.layout.hub_open = false);
        let id = trek.quiet_thread(cx);
        let full = long_answer();
        assert!(full.len() > 12_000, "{} bytes", full.len());
        // Streamed a couple of hundred bytes at a time, each batch drawn before the next.
        let chars: Vec<char> = full.chars().collect();
        for chunk in chars.chunks(200) {
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, vec![AgentEvent::TextDelta(chunk.iter().collect())], cx)
            });
            trek.render(cx);
        }
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    AgentEvent::TextDone(full.clone()),
                    AgentEvent::TurnComplete { error: None },
                ],
                cx,
            )
        });
        trek.render(cx);
        assert_eq!(trek.answers(cx, &id), full);
        let parts = trek
            .rows(cx)
            .iter()
            .filter(|r| r.starts_with("assistant part"))
            .count();
        assert!(parts >= 5, "{:?}", trek.rows(cx));
        assert!(
            !trek.rows(cx).iter().any(|r| r == "assistant"),
            "one answer, in parts only: {:?}",
            trek.rows(cx)
        );
        // Every part was drawn as it streamed (each was the last for a while); their documents
        // hold the answer between them, each cut where a new block starts.
        let answer = trek.item_ix(cx, &id, |i| matches!(i, Item::Assistant { .. }));
        let docs: Vec<String> = trek
            .drawn_markdown(cx)
            .into_iter()
            .filter(|(ix, _)| *ix == answer)
            .map(|(_, t)| t)
            .collect();
        assert_eq!(docs.len(), parts);
        assert_eq!(docs.concat(), full);
        for doc in &docs[1..] {
            assert!(
                !doc.starts_with(char::is_whitespace),
                "a part starts mid-block: {:?}",
                &doc[..40]
            );
        }
        // The last part is on screen, at the end of the transcript, and the first is the top of
        // the answer.
        assert!(trek.visible(
            cx,
            gpui_kit::ElementId::NamedInteger(
                "answer-part".into(),
                ((answer as u64) << 20) | (parts as u64 - 1)
            )
        ));
        // A short answer after it is one row, as ever.
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![
                    AgentEvent::TextDelta("Done.".into()),
                    AgentEvent::TextDone("Done.".into()),
                    AgentEvent::TurnComplete { error: None },
                ],
                cx,
            )
        });
        assert_eq!(
            trek.rows(cx).iter().filter(|r| *r == "assistant").count(),
            1
        );
    });
}

#[test]
fn raising_hand_holding_approves_what_the_new_level_covers() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.permissions.full_access_unlocked = true);
        let id = trek.send(cx, "permission");
        trek.wait_needs_you(cx, &id).await;
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::FullAccess, cx)
        })
        .expect("unlocked");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("Migrations applied"));
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.hand_holding)),
            Some(HandHolding::FullAccess)
        );
    });
}

/// The card shows every option whole when it can: the mock's two questions (five options, the
/// last with a description) fit without clipping at the card's edge.
#[test]
fn a_question_card_shows_every_option_whole() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "ask me a question");
        trek.wait_needs_you(cx, &id).await;
        let rid = trek.request(cx, &id);
        trek.render(cx);
        let area = trek
            .bounds(cx, "question-scroll")
            .expect("the options' scroll area");
        let last = trek
            .bounds(cx, format!("q-{rid}-1-2"))
            .expect("the last option");
        assert!(
            last.bottom() <= area.bottom(),
            "the last option ({last:?}) isn't clipped by the card ({area:?})"
        );
    });
}

/// A long command scrolls inside its box: the card stays short enough to reach its buttons.
#[test]
fn an_approval_card_keeps_a_long_command_to_a_scrolling_box() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let script = (1..=60)
            .map(|n| format!("echo step {n} && sleep 1"))
            .collect::<Vec<_>>()
            .join("\n");
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![AgentEvent::PermissionRequest {
                    request_id: "long".into(),
                    title: "Run command".into(),
                    detail: script,
                    prompt: None,
                    call: None,
                }],
                cx,
            )
        });
        trek.render(cx);
        let detail = trek
            .bounds(cx, "permission-detail")
            .expect("the command's box");
        assert!(
            detail.size.height <= gpui_kit::px(160.5),
            "the command's box stops at its limit: {detail:?}"
        );
        assert!(trek.visible(cx, "allow"), "the buttons are still on screen");
    });
}

/// Several approvals waiting: the card says which one it is.
#[test]
fn an_approval_card_counts_the_ones_waiting() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let ask = |rid: &str| AgentEvent::PermissionRequest {
            request_id: rid.into(),
            title: "Run command".into(),
            detail: format!("make {rid}"),
            prompt: None,
            call: None,
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![ask("one")], cx));
        trek.render(cx);
        assert!(trek.visible(cx, "allow") && !trek.visible(cx, "permission-count"));
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![ask("two"), ask("three")], cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "permission-count"));
    });
}

#[test]
fn question_cards_take_picks_typed_answers_or_a_skip() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "ask me a question");
        trek.wait_needs_you(cx, &id).await;
        let rid = trek.request(cx, &id);
        assert!(trek.visible(cx, "q-send"));
        // Picks live in the workspace and don't change the transcript; the (cached) card still
        // redraws for them, even when no pointer movement redraws the window.
        trek_app::test_support::take_renders();
        trek.update(cx, |ws, cx| {
            ws.live
                .get_mut(&id)
                .expect("live")
                .picks
                .insert((rid.clone(), 0), vec!["SQLite".into()]);
            cx.notify();
        });
        assert!(
            trek_app::test_support::take_renders()
                .get("ThreadView")
                .is_some_and(|n| *n > 0),
            "the card redrew for a pick"
        );
        trek.click(cx, format!("q-{rid}-0-1")); // Postgres
        trek.click(cx, format!("q-{rid}-1-0")); // Migrations
        trek.click(cx, format!("q-{rid}-1-2")); // Backups
        trek.click(cx, format!("q-{rid}-1-0")); // …and not Migrations after all
        trek.click(cx, "q-send");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let answer = trek.answers(cx, &id);
        assert!(
            answer.contains("Which database should the service use? **Postgres**"),
            "{answer}"
        );
        assert!(
            answer.contains("What should ship with it? **Backups**"),
            "{answer}"
        );

        // Typing in the composer answers in the user's own words.
        trek.send(cx, "another question");
        trek.wait_needs_you(cx, &id).await;
        trek.send(cx, "SQLite, keep it simple");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("**SQLite, keep it simple**"));
        assert!(
            trek.items(cx, &id)
                .iter()
                .any(|i| matches!(i, Item::User { text, .. } if text == "SQLite, keep it simple"))
        );

        trek.send(cx, "one more question");
        trek.wait_needs_you(cx, &id).await;
        trek.click(cx, "q-skip");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("No problem"));
    });
}

#[test]
fn secret_answers_are_typed_into_the_cached_card() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let question = trek_agents::Question {
            question: "Paste your deploy token".into(),
            header: "Token".into(),
            options: vec![],
            multi: false,
            secret: true,
        };
        let ask = AgentEvent::PermissionRequest {
            request_id: "token".into(),
            title: "AskUserQuestion".into(),
            detail: String::new(),
            prompt: Some(trek_agents::Prompt::Questions(vec![question])),
            call: None,
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![ask], cx));
        assert!(trek.visible(cx, "q-send"));
        let field = trek.thread_view(cx).read_with(cx, |v, _| v.secret_field(0));
        trek.window(cx, |window, cx| {
            field.read(cx).focus_handle(cx).focus(window, cx)
        });
        cx.run_until_parked();
        // Each key redraws the (cached) card, without a full refresh.
        trek_app::test_support::take_renders();
        trek.type_live(cx, "s3cret");
        assert!(
            trek_app::test_support::take_renders()
                .get("ThreadView")
                .is_some_and(|n| *n > 0),
            "the card redrew as the secret was typed"
        );
        assert_eq!(field.read_with(cx, |f, _| f.value().to_string()), "s3cret");
        // So does moving the cursor, which changes no text.
        trek_app::test_support::take_renders();
        trek.press_live(cx, "left");
        assert!(
            trek_app::test_support::take_renders()
                .get("ThreadView")
                .is_some_and(|n| *n > 0),
            "the card redrew for the cursor"
        );
        trek.press_live(cx, "enter");
        assert!(
            trek.read(cx, |ws, _| ws.live[&id].permissions.is_empty()),
            "answered"
        );
        assert!(
            !trek
                .items(cx, &id)
                .iter()
                .any(|i| format!("{i:?}").contains("s3cret")),
            "a secret is never kept"
        );
    });
}

#[test]
fn plans_can_be_sent_back_or_approved() {
    run(async |cx| {
        let trek = open(cx);
        // ⇧⇥ in the composer turns plan mode on for the new thread.
        trek.press(cx, "shift-tab");
        assert!(trek.read(cx, |ws, _| ws.draft_prefs.plan));
        let id = trek.send(cx, "add auth");
        trek.wait_needs_you(cx, &id).await;
        trek.render(cx);
        assert!(trek.visible(cx, "plan-approve"));
        // Waiting on the user is what the composer's button says, not Stop; the tab says so too.
        assert!(trek.visible(cx, "awaiting") && !trek.visible(cx, "stop"));
        assert!(trek.visible(cx, format!("tab-glyph-{id}")));
        trek.click(cx, "plan-revise");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("keep refining the plan"));
        assert!(trek.read(cx, |ws, _| ws.live[&id].plan), "still planning");

        trek.send(cx, "drop the 401 body");
        trek.wait_needs_you(cx, &id).await;
        trek.click(cx, "plan-approve");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);
        assert!(!trek.visible(cx, "awaiting"), "answered: nothing waits");
        assert!(trek.answers(cx, &id).contains("Implemented the plan"));
        assert!(
            !trek.read(cx, |ws, _| ws.live[&id].plan),
            "approving leaves plan mode"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.additions)),
            Some(31)
        );
    });
}

#[test]
fn queued_follow_ups_wait_for_the_turn() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let id = trek.send(cx, "mock:long 8s");
        let tid = id.clone();
        trek.wait(cx, "the build to start", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .any(|i| matches!(i, Item::Tool { .. }))
        })
        .await;
        trek.send(cx, "then summarize");
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 1);
        assert!(
            !trek
                .items(cx, &id)
                .iter()
                .any(|i| matches!(i, Item::User { text, .. } if text == "then summarize"))
        );
        trek.wait(cx, "both turns", |ws| turn_ends(&ws.live[&tid].items) == 2)
            .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let items = trek.items(cx, &id);
        let first_end = items
            .iter()
            .position(|i| matches!(i, Item::TurnEnd { .. }))
            .unwrap();
        let follow_up = items
            .iter()
            .position(|i| matches!(i, Item::User { text, .. } if text == "then summarize"))
            .unwrap();
        assert!(follow_up > first_end, "sent after the first turn finished");
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 0);
    });
}

#[test]
fn steered_follow_ups_join_the_running_turn() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:long 8s");
        let tid = id.clone();
        trek.wait(cx, "the build to start", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .any(|i| matches!(i, Item::Tool { .. }))
        })
        .await;
        // Sent with ↩, and looked at before the app hears from the agent again: it reads a message
        // within a quarter of a second, and its row goes then.
        trek.type_text(cx, "use tabs");
        trek.window(cx, |window, cx| {
            use gpui_kit::test::TestWindowExt as _;
            window.press("enter", cx)
        });
        // Sent at once, mid-turn: with the agent, not in line for the turn's end.
        assert_eq!(trek.read(cx, |ws, _| ws.steers(&id))[0].text, "use tabs");
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 0);
        assert_eq!(trek.run_state(cx, &id), RunState::Working);
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.answers(cx, &id).contains("Noted — use tabs"));
        let items = trek.items(cx, &id);
        assert!(
            items
                .iter()
                .any(|i| matches!(i, Item::User { text, .. } if text == "use tabs"))
        );
        assert_eq!(turn_ends(&items), 1);
    });
}

#[test]
fn a_message_while_sub_agents_are_out_is_a_turn_of_its_own_and_they_stay_tracked() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "send subagents 10s");
        let tid = id.clone();
        trek.wait(cx, "the answer with agents out", |ws| {
            ws.live[&tid].turn_started.is_none() && ws.live[&tid].active_tasks() == 2
        })
        .await;
        trek.send(cx, "check the auth routes too");
        trek.read(cx, |ws, _| {
            let live = &ws.live[&id];
            assert!(
                live.turn_started.is_some(),
                "the agent is free: the message starts a turn"
            );
            assert_eq!(
                live.active_tasks(),
                2,
                "the agents it sent are still tracked"
            );
        });
        trek.wait(cx, "progress after the message", |ws| {
            ws.live[&tid].tasks.iter().any(|t| !t.activity.is_empty())
        })
        .await;
        trek.wait(cx, "the report", |ws| ws.live[&tid].items.iter().any(|i| matches!(i, Item::Assistant { text } if text.contains("Both scouts reported back")))).await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.read(cx, |ws, _| {
            ws.live[&id].tasks.iter().all(|t| t.done == Some(true))
        }));
    });
}

#[test]
fn stopping_a_turn_returns_queued_follow_ups_to_the_composer() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let id = trek.send(cx, "mock:long 30s");
        let tid = id.clone();
        trek.wait(cx, "the build to start", |ws| {
            ws.live[&tid]
                .items
                .iter()
                .any(|i| matches!(i, Item::Tool { .. }))
        })
        .await;
        assert!(trek.working_bar(cx).is_some());
        trek.send(cx, "and deploy it");
        trek.press(cx, "secondary-.");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let items = trek.items(cx, &id);
        assert!(
            matches!(items.last(), Some(Item::Notice { text }) if text == "Interrupted"),
            "{items:?}"
        );
        // The call Stop cut off: interrupted, not failed.
        assert!(items.iter().any(|i| matches!(
            i,
            Item::Tool {
                status: ToolStatus::Interrupted,
                ..
            }
        )));
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 0);
        assert_eq!(trek.composer_text(cx), "and deploy it");
        assert_eq!(trek.working_bar(cx), None);
    });
}

/// A failed turn's error can be copied, and a long one scrolls in its box.
#[test]
fn a_failed_turn_s_error_can_be_copied_and_stays_short() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:error");
        trek.wait_done(cx, &id, RunState::Failed).await;
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::Error { .. }));
        trek.render(cx);
        trek.click(cx, ("copy-error", ix));
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert!(
            copied
                .as_deref()
                .is_some_and(|t| t.contains("the build failed")),
            "the error's words are on the clipboard: {copied:?}"
        );
        // A provider's long answer: the box stops short and scrolls.
        let long = (1..=60)
            .map(|n| format!("line {n} of the provider's reply"))
            .collect::<Vec<_>>()
            .join("\n");
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::Error(long.into())], cx)
        });
        trek.render(cx);
        let last = trek.item_ix(
            cx,
            &id,
            |i| matches!(i, Item::Error { text } if text.contains("line 60")),
        );
        let area = trek
            .bounds(cx, ("error-text", last))
            .expect("the error's box");
        assert!(
            area.size.height <= gpui_kit::px(160.5),
            "the error's box stops at its limit: {area:?}"
        );
    });
}

#[test]
fn a_failed_turn_needs_the_user() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:error");
        trek.wait_done(cx, &id, RunState::Failed).await;
        assert!(matches!(
            trek.items(cx, &id).last(),
            Some(Item::Error { .. })
        ));
        assert!(trek.rows(cx).ends_with(&["error".to_string()]));
        assert_eq!(trek.read(cx, |ws, _| ws.needs_you_count()), 1);
        let inbox = trek.read(cx, |ws, _| {
            ws.sections()
                .into_iter()
                .find(|(s, _)| *s == trek_core::store::Section::Inbox)
                .map(|(_, t)| t.len())
        });
        assert_eq!(inbox, Some(1));
    });
}

/// A thread whose folder was moved or deleted says so when sent to, in place of the agent's
/// "No such file or directory" (which read as the agent not being installed); the message stays,
/// and once the folder is back the thread carries on.
#[test]
fn a_thread_whose_folder_is_gone_says_so_and_keeps_the_message() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let moved = trek.project.with_extension("moved");
        std::fs::rename(&trek.project, &moved).unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.folder_gone(&id)),
            ws_cwd(&trek, cx, &id)
        );
        trek.send(cx, "and again");
        trek.wait_done(cx, &id, RunState::Failed).await;
        let items = trek.items(cx, &id);
        assert!(
            matches!(items.last(), Some(Item::Error { text }) if text.starts_with("The folder this thread works in isn't there any more")),
            "{items:?}"
        );
        assert!(
            items
                .iter()
                .any(|i| matches!(i, Item::User { text, .. } if text == "and again"))
        );
        // Put back, it works as before.
        std::fs::rename(&moved, &trek.project).unwrap();
        assert_eq!(trek.read(cx, |ws, _| ws.folder_gone(&id)), None);
        trek.send(cx, "once more");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(!matches!(
            trek.items(cx, &id).last(),
            Some(Item::Error { .. })
        ));
    });
}

fn ws_cwd(trek: &Trek, cx: &TestAppContext, id: &str) -> Option<std::path::PathBuf> {
    trek.read(cx, |ws, _| ws.thread(id).and_then(|t| t.cwd.clone()))
}

#[test]
fn keyboard_shortcuts_reach_their_actions() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.permissions.full_access_unlocked = false);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;

        trek.press(cx, "secondary-shift-a");
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.hand_holding)),
            Some(HandHolding::AutoAcceptEdits)
        );
        assert!(trek.visible(cx, "settle"), "the title bar offers Settle");
        trek.press(cx, "secondary-e");
        assert!(trek.read(cx, |ws, _| {
            ws.thread(&id).is_some_and(|t| t.settled_at.is_some())
        }));
        assert!(!trek.visible(cx, "settle"));
        // The title bar is a cached view: a workspace change alone brings the button back.
        trek.update(cx, |ws, cx| ws.unsettle(&id, cx));
        assert!(trek.visible(cx, "settle"));

        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.press(cx, "secondary-j");
        assert!(panel.read_with(cx, |p, _| p.open));
        trek.press(cx, "secondary-j");
        assert!(!panel.read_with(cx, |p, _| p.open));

        trek.press(cx, "secondary-b");
        assert!(trek.read(cx, |ws, _| ws.sidebar_collapsed));
        trek.press(cx, "secondary-b");

        trek.press(cx, "secondary-n");
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { project: None }
        );

        trek.press(cx, "secondary-,");
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(SettingsPage::General)
        );
    });
}

/// An update staged at a path that doesn't exist: installing it can only fail, here as in a test
/// binary, which isn't an app bundle anyway.
fn stage_fake_update(trek: &Trek, cx: &mut TestAppContext) {
    let staged = common::data_dir().join("no-such-update/Trek.app");
    trek.update(cx, |ws, cx| {
        ws.updater.status = UpdateStatus::Ready {
            version: "9.9.9".into(),
            staged,
        };
        ws.restart_to_update(cx);
    });
}

fn update_status(trek: &Trek, cx: &TestAppContext) -> UpdateStatus {
    trek.read(cx, |ws, _| ws.updater.status.clone())
}

#[test]
fn updates_wait_for_a_turn_paused_on_a_card() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:permission");
        trek.wait_needs_you(cx, &id).await;
        // Waiting for the user isn't idle: restarting would end the turn behind the card.
        stage_fake_update(&trek, cx);
        assert!(
            matches!(
                update_status(&trek, cx),
                UpdateStatus::RestartPending { .. }
            ),
            "{:?}",
            update_status(&trek, cx)
        );
        trek.click(cx, "allow");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // With the turn over, the restart counts down first: the user may be typing by now.
        assert!(
            matches!(
                update_status(&trek, cx),
                UpdateStatus::RestartPending { .. }
            ),
            "{:?}",
            update_status(&trek, cx)
        );
        cx.executor()
            .advance_clock(trek_app::workspace::RESTART_GRACE);
        cx.run_until_parked();
        // Then the install went ahead (and stopped, as no app bundle runs here).
        let status = update_status(&trek, cx);
        assert!(
            matches!(&status, UpdateStatus::Failed(e) if e.contains(common::INSTALL_BLOCKED)),
            "{status:?}"
        );
    });
}

#[test]
fn a_restart_counting_down_can_be_called_off() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:permission");
        trek.wait_needs_you(cx, &id).await;
        stage_fake_update(&trek, cx);
        trek.click(cx, "allow");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.undo(trek_app::workspace::UndoAction::CancelRestart, cx)
        });
        cx.executor()
            .advance_clock(trek_app::workspace::RESTART_GRACE * 2);
        cx.run_until_parked();
        // Nothing installed: it waits for a click on Restart, or for Trek to quit.
        assert!(
            matches!(update_status(&trek, cx), UpdateStatus::Ready { .. }),
            "{:?}",
            update_status(&trek, cx)
        );
    });
}

#[test]
fn updates_wait_for_a_plan_offered_after_its_turn() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        // Codex offers its plan once the turn is over; the card lives only in memory.
        let plan = AgentEvent::PermissionRequest {
            request_id: "codex-plan-turn-1".into(),
            title: "Plan".into(),
            detail: String::new(),
            prompt: Some(trek_agents::Prompt::Plan(
                "1. Add the route\n2. Test it".into(),
            )),
            call: None,
        };
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![AgentEvent::TextDelta("Here's the plan.".into())],
                cx,
            );
            ws.apply_events(
                &id,
                vec![AgentEvent::TurnComplete { error: None }, plan],
                cx,
            );
        });
        assert_eq!(trek.run_state(cx, &id), RunState::NeedsYou);
        stage_fake_update(&trek, cx);
        assert!(
            matches!(
                update_status(&trek, cx),
                UpdateStatus::RestartPending { .. }
            ),
            "{:?}",
            update_status(&trek, cx)
        );
        // Answered, there's nothing left a restart would lose.
        trek.update(cx, |ws, cx| {
            ws.respond(&id, "codex-plan-turn-1", trek_agents::Decision::Deny, cx)
        });
        assert!(!trek.read(cx, |ws, _| ws.work_in_flight()));
    });
}

#[test]
fn transcripts_are_saved_as_turns_pause_soon_after_changes_and_on_quit() {
    run(async |cx| {
        let trek = open(cx);
        let store = trek.read(cx, |ws, _| ws.store.clone());
        let id = trek.send(cx, "mock:permission");
        trek.wait_needs_you(cx, &id).await;
        // Everything up to the card is stored as the turn stops for it: the text, the command.
        let stored = store.items(&id).expect("items");
        assert_eq!(stored, trek.items(cx, &id));
        assert!(
            stored.iter().any(|i| matches!(
                i,
                Item::Tool {
                    status: ToolStatus::Running,
                    ..
                }
            )),
            "{stored:?}"
        );

        // Streamed text is saved a second after it arrives.
        let quiet = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &quiet,
                vec![AgentEvent::TextDelta("Half an ans".into())],
                cx,
            )
        });
        assert!(
            store.items(&quiet).expect("items").is_empty(),
            "not on every batch"
        );
        trek.wait(cx, "the save", |ws| {
            ws.store.items(&quiet).is_ok_and(|i| {
                i == vec![Item::Assistant {
                    text: "Half an ans".into(),
                }]
            })
        })
        .await;

        // Whatever came since is saved when Trek quits.
        trek.update(cx, |ws, cx| {
            ws.apply_events(&quiet, vec![AgentEvent::TextDelta("wer".into())], cx)
        });
        assert_eq!(
            store.items(&quiet).expect("items"),
            vec![Item::Assistant {
                text: "Half an ans".into()
            }]
        );
        cx.quit();
        assert_eq!(
            store.items(&quiet).expect("items"),
            vec![Item::Assistant {
                text: "Half an answer".into()
            }]
        );
    });
}

#[test]
fn tests_run_none_of_the_users_agents_or_shells() {
    run(async |cx| {
        let trek = open(cx);
        // Detection would run every agent CLI on this Mac, and then their sign-ins and probes.
        trek.update(cx, |ws, cx| ws.detect_agents(cx));
        assert!(trek.read(cx, |ws, _| !ws.detecting && ws.agents.is_empty()));
        assert_eq!(
            std::env::var_os("HOME").map(std::path::PathBuf::from),
            Some(common::data_dir().join("home"))
        );
        // A project action opens its terminal tab without running anything.
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.run_project_action(project, "touch ran.txt".into(), cx)
        });
        trek.render(cx);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!trek.project.join("ran.txt").exists());
    });
}

#[test]
fn an_answer_is_read_aloud_from_its_footer_and_stopped_there() {
    run(async |cx| {
        let trek = open(cx);
        // No voice in a test: what would be said is kept instead.
        cx.update(trek_app::speech::stand_in);
        let id = trek.send(cx, "explain the startup");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let end = trek.items(cx, &id).len() - 1;
        assert!(
            trek.visible(cx, ("read-aloud", end)),
            "the footer offers Read aloud beside Copy"
        );
        trek.click(cx, ("read-aloud", end));
        assert_eq!(
            cx.update(|cx| trek_app::speech::playing(cx)),
            Some((id.clone(), end))
        );
        let said = cx.update(|cx| trek_app::speech::said(cx));
        assert_eq!(said.len(), 1);
        // The answer's heading reads as a sentence, without its marks.
        assert!(said[0].starts_with("How the app starts."), "{said:?}");
        assert!(
            !said[0].contains('#') && !said[0].contains("**"),
            "{said:?}"
        );
        // The same button stops it.
        assert!(trek.visible(cx, ("read-aloud", end)));
        trek.click(cx, ("read-aloud", end));
        assert_eq!(cx.update(|cx| trek_app::speech::playing(cx)), None);
        assert_eq!(cx.update(|cx| trek_app::speech::said(cx)).len(), 1);
    });
}
