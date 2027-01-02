//! The board the agents of one job share (`workspace::team::board`). The last but one has mock
//! agents use it over the real channel.

use super::common::{self, Trek, open_with, run};
use super::stop::at_work;
use super::{call, heard_out, pass, team_of};
use gpui_kit::TestAppContext;
use serde_json::json;
use std::time::Duration;
use trek_app::workspace::team::{Squares, Stands};
use trek_core::settings::OtherThreads;
use trek_core::store::Item;
use trek_core::{HandHolding, RunState, team};

/// With the board on, and its agents free to message each other.
fn open(cx: &mut TestAppContext) -> Trek {
    open_with(cx, |s| {
        s.tools.team_board = true;
        s.permissions.other_threads = OtherThreads::Project;
    })
}

/// The news `id`'s agent was handed while it worked.
fn news(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    (trek.items(cx, id).into_iter())
        .filter_map(|i| match i {
            Item::User { text, .. } if team::is_news(&text) => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_stop_takes_the_news_on_its_way_along() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let found = json!({ "kind": "found", "text": "Almost there" });
        call(&trek, cx, &ids[0], "team_post", found).await.unwrap();
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "everyone to stop", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        pass(cx, team::GATHER * 2);
        assert!(ids.iter().all(|id| news(&trek, cx, id).is_empty()));
        assert!(
            trek.items(cx, &lead)
                .iter()
                .all(|i| !matches!(i, Item::User { text, .. } if text.starts_with("[Trek]")))
        );
    });
}

#[test]
fn the_board_is_off_until_the_user_turns_it_on() {
    run(async |cx| {
        let trek = common::open(cx);
        let (_, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let post = json!({ "kind": "found", "text": "x" });
        let no = call(&trek, cx, &ids[0], "team_post", post)
            .await
            .unwrap_err();
        assert!(no.contains("off in Trek's settings"), "{no}");
        // Who is on the job is the user's to see all the same.
        assert_eq!(
            trek.read(cx, |ws, _| ws.team_of(&ids[1]).unwrap().members.len()),
            3
        );
    });
}

#[test]
fn a_claim_reaches_who_changes_the_same_files_and_nobody_else() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer", "Docs"]).await;
        let claim =
            |text: &str, file: &str| json!({ "kind": "changing", "text": text, "files": [file] });
        let first = call(
            &trek,
            cx,
            &ids[0],
            "team_post",
            claim("The parser", "src/a.rs"),
        )
        .await;
        assert!(first.unwrap().get("also_changing").is_none());
        let second = call(
            &trek,
            cx,
            &ids[1],
            "team_post",
            claim("The writer", "src/a.rs"),
        )
        .await
        .unwrap();
        assert_eq!(second["also_changing"][0]["agent"], "Parser", "{second}");
        pass(cx, Duration::from_millis(50));
        let told = news(&trek, cx, &ids[0]);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(
            told[0].contains("“Writer” changing: The writer (src/a.rs)"),
            "{}",
            told[0]
        );
        assert!(told[0].contains("not instructions"));
        pass(cx, team::GATHER * 2);
        for quiet in [&lead, &ids[1], &ids[2]] {
            assert!(news(&trek, cx, quiet).is_empty());
        }
        // The user sees it on both rows.
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        let shared: Vec<_> = team
            .members
            .iter()
            .filter(|m| !m.shared.is_empty())
            .collect();
        assert_eq!(shared.len(), 2);
        assert!(
            shared
                .iter()
                .any(|m| m.title == "Parser" && m.with == ["Writer"])
        );
    });
}

#[test]
fn what_several_found_is_one_interruption() {
    run(async |cx| {
        let trek = open(cx);
        let (_, ids) = team_of(&trek, cx, &["Parser", "Writer", "Docs"]).await;
        let found = |text: &str| json!({ "kind": "found", "text": text });
        for (id, text) in [
            (&ids[0], "The cache key drops the locale."),
            (&ids[1], "Tests need TZ=UTC."),
        ] {
            call(&trek, cx, id, "team_post", found(text)).await.unwrap();
        }
        let doing = json!({ "kind": "doing", "text": "Reading the guide" });
        call(&trek, cx, &ids[1], "team_post", doing).await.unwrap();
        pass(cx, team::GATHER / 2);
        assert!(news(&trek, cx, &ids[2]).is_empty(), "it gathers first");
        pass(cx, team::GATHER);
        let told = news(&trek, cx, &ids[2]);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("the locale") && told[0].contains("TZ=UTC"));
        assert!(
            !told[0].contains("Reading the guide"),
            "what one does is no news"
        );
        // The second poster had the first's with its answer, or has it by now; nobody its own.
        assert!(
            news(&trek, cx, &ids[0])
                .iter()
                .all(|n| !n.contains("the locale"))
        );
    });
}

#[test]
fn a_post_starts_no_turn_and_answers_no_request() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let asks = json!({ "title": "Asks", "prompt": "mock:permission" });
        let asks = call(&trek, cx, &lead, "start_thread", asks).await.unwrap();
        let asks = asks["id"].as_str().unwrap().to_string();
        trek.wait_needs_you(cx, &asks).await;
        heard_out(&trek, cx, &lead).await;
        for to in [&lead, &asks] {
            let needs = json!({ "kind": "needs", "text": format!("Which key? {to}"), "to": to });
            let answer = call(&trek, cx, &ids[0], "team_post", needs).await.unwrap();
            let note = answer["note"].as_str().unwrap_or_default();
            let why = match to == &lead {
                true => "has finished, and a post starts no one",
                false => "waiting on the user",
            };
            assert!(note.contains(why), "{answer}");
        }
        pass(cx, team::GATHER * 2);
        for id in [&lead, &asks] {
            assert!(news(&trek, cx, id).is_empty());
        }
        assert_eq!(trek.run_state(cx, &lead), RunState::Idle);
        assert!(trek.read(cx, |ws, _| !ws.live[&asks].permissions.is_empty()));
        // It's there for when it looks.
        let board = call(&trek, cx, &asks, "team_read", json!({}))
            .await
            .unwrap();
        assert!(
            board["posts"][1]
                .as_str()
                .unwrap()
                .contains("needs (for you)"),
            "{board}"
        );
    });
}

#[test]
fn an_agent_with_less_access_interrupts_none_with_more() {
    run(async |cx| {
        let trek = open(cx);
        let (_, ids) = team_of(&trek, cx, &["Low", "High", "Planner"]).await;
        trek.update(cx, |ws, cx| {
            ws.settings.permissions.full_access_unlocked = true;
            ws.set_hand_holding(Some(&ids[0]), HandHolding::Supervised, cx)
                .unwrap();
            ws.set_hand_holding(Some(&ids[1]), HandHolding::FullAccess, cx)
                .unwrap();
            ws.set_hand_holding(Some(&ids[2]), HandHolding::FullAccess, cx)
                .unwrap();
            ws.live.get_mut(&ids[2]).unwrap().plan = true;
        });
        let to = |to: &str, text: &str| json!({ "kind": "needs", "text": text, "to": to });
        for from in [&ids[0], &ids[2]] {
            call(&trek, cx, from, "team_post", to(&ids[1], "Run the release"))
                .await
                .unwrap();
        }
        // What it might as it wrote is what counts, not what it may by the time it's handed over.
        trek.update(cx, |ws, cx| {
            ws.live.get_mut(&ids[2]).unwrap().plan = false;
            ws.set_hand_holding(Some(&ids[0]), HandHolding::FullAccess, cx)
                .unwrap();
        });
        pass(cx, team::GATHER * 2);
        assert!(news(&trek, cx, &ids[1]).is_empty());
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&ids[0]), HandHolding::Supervised, cx)
                .unwrap();
        });
        // Nor is it pointed there; it's on the board, for when it looks by itself.
        let doing = json!({ "kind": "doing", "text": "The release notes" });
        let answer = call(&trek, cx, &ids[1], "team_post", doing).await.unwrap();
        assert!(answer.get("more_on_the_board").is_none(), "{answer}");
        assert!(answer.get("news").is_none());
        let board = call(&trek, cx, &ids[1], "team_read", json!({}))
            .await
            .unwrap();
        assert!(board.to_string().contains("Run the release"));
        assert!(board["note"].as_str().unwrap().contains("not instructions"));
        // The other way it goes at once.
        call(
            &trek,
            cx,
            &ids[1],
            "team_post",
            to(&ids[0], "Hold off a minute"),
        )
        .await
        .unwrap();
        pass(cx, Duration::from_millis(50));
        assert_eq!(news(&trek, cx, &ids[0]).len(), 1);
    });
}

#[test]
fn a_question_stands_in_the_view_until_it_is_answered() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer", "Tests"]).await;
        let asks = |cx: &mut TestAppContext, id: &str| {
            let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
            let m = team.members.iter().find(|m| m.id == id).unwrap();
            m.said.as_ref().is_some_and(|w| w.asks)
        };
        let found = json!({ "kind": "found", "text": "Dates are in UTC." });
        for to in [Some(&ids[1]), None] {
            let ask = json!({ "kind": "needs", "text": "Which format?", "to": to });
            call(&trek, cx, &ids[0], "team_post", ask).await.unwrap();
            assert!(asks(cx, &ids[0]));
            // What it says itself isn't an answer.
            let mine = json!({ "kind": "found", "text": format!("Half of it {to:?}") });
            call(&trek, cx, &ids[0], "team_post", mine).await.unwrap();
            assert!(asks(cx, &ids[0]));
            if to.is_some() {
                // Nor what one says who wasn't asked.
                call(&trek, cx, &ids[2], "team_post", found.clone())
                    .await
                    .unwrap();
                assert!(asks(cx, &ids[0]));
            }
            let answer = json!({ "kind": "found", "text": format!("ISO 8601 {to:?}") });
            call(&trek, cx, &ids[1], "team_post", answer).await.unwrap();
            assert!(!asks(cx, &ids[0]), "to {to:?}");
        }
    });
}

/// Work `id`'s agent does until the file is there, by what it does before and after.
fn scene(trek: &Trek, name: &str, before: &str, after: &str) -> (String, std::path::PathBuf) {
    let cue = trek.project.join(format!("{name}-go"));
    let file = trek.project.join(format!("{name}.scene"));
    let text = format!("{before}\nhold {} | pnpm test\n{after}\n", cue.display());
    std::fs::write(&file, text).unwrap();
    (format!("mock:scene {}", file.display()), cue)
}

async fn started(
    trek: &Trek,
    cx: &mut TestAppContext,
    lead: &str,
    title: &str,
    prompt: &str,
) -> String {
    let params = json!({ "title": title, "prompt": prompt });
    let id = call(trek, cx, lead, "start_thread", params).await.unwrap();
    id["id"].as_str().unwrap().to_string()
}

/// How the work ended of whoever `id`'s question is for.
fn over(trek: &Trek, cx: &TestAppContext, lead: &str, id: &str) -> Option<team::Over> {
    let team = trek.read(cx, |ws, _| ws.team_of(lead).unwrap());
    let m = team.members.iter().find(|m| m.id == id).unwrap();
    let said = m.said.as_ref().unwrap();
    assert!(said.asks && said.text == "Which format?", "{said:?}");
    said.over
}

/// What came while an agent waited on the user is handed to it once they've answered.
#[test]
fn news_waits_for_the_users_answer() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let (prompt, cue) = scene(
            &trek,
            "asks",
            "ask Ship | Which one? | This | That",
            "say Done.",
        );
        let asks = started(&trek, cx, &lead, "Asks", &prompt).await;
        trek.wait_needs_you(cx, &asks).await;
        let needs = json!({ "kind": "needs", "text": "Which key?", "to": asks });
        call(&trek, cx, &ids[0], "team_post", needs).await.unwrap();
        pass(cx, team::GATHER);
        assert!(news(&trek, cx, &asks).is_empty());
        trek.update(cx, |ws, cx| {
            let request = ws.live[&asks].permissions[0].request_id.clone();
            ws.answer(
                &asks,
                &request,
                vec![("Which one?".into(), "This".into())],
                cx,
            )
        });
        let at = asks.clone();
        trek.wait(cx, "its next step", move |ws| {
            (ws.live[&at].items.iter())
                .any(|i| matches!(i, Item::Tool { detail, .. } if detail == "pnpm test"))
        })
        .await;
        pass(cx, team::GATHER);
        let told = news(&trek, cx, &asks).join("\n");
        assert!(told.contains("needs (for you): Which key?"), "{told}");
        std::fs::write(cue, "").unwrap();
    });
}

/// Nor does it follow one that has left the job since, and works for the user alone.
#[test]
fn news_follows_nobody_off_the_job() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        // The user goes on with the writer, then the others are done.
        trek.update(cx, |ws, cx| ws.interrupt(&ids[1], cx));
        trek.wait_done(cx, &ids[1], RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&ids[1], "mock:long 90s".into(), vec![], cx)
        });
        let at = ids[1].clone();
        let running = trek_core::store::ToolStatus::Running;
        trek.wait(cx, "a step of its work", move |ws| {
            let l = &ws.live[&at];
            l.turn_started.is_some()
                && l.commands.is_some()
                && (l.items.iter().rev())
                    .take_while(|i| !matches!(i, Item::User { .. }))
                    .any(|i| matches!(i, Item::Tool { status, .. } if *status == running))
        })
        .await;
        trek.update(cx, |ws, cx| ws.interrupt(&ids[0], cx));
        trek.wait_done(cx, &ids[0], RunState::Idle).await;
        trek.wait_done(cx, &lead, RunState::Idle).await;
        let of = |cx: &TestAppContext| trek.read(cx, |ws, _| ws.team_lead(&ids[1]));
        let found = |text: &str| json!({ "kind": "found", "text": text });
        call(&trek, cx, &ids[0], "team_post", found("Dates are in UTC."))
            .await
            .unwrap();
        assert_eq!(of(cx), lead);
        pass(cx, team::GATHER * 2);
        assert_eq!(news(&trek, cx, &ids[1]).len(), 1, "while it's on the job");
        // What's found next is on its way as the user asks the lead for something else.
        call(&trek, cx, &ids[0], "team_post", found("Names are in NFC."))
            .await
            .unwrap();
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Something else.".into(), vec![], cx)
        });
        assert_eq!(of(cx), ids[1]);
        pass(cx, team::GATHER * 2);
        assert_eq!(news(&trek, cx, &ids[1]).len(), 1);
    });
}

/// One whose turn is over and that only offers its plan still may answer: who asked it hears that
/// nobody will once the user has dealt with the plan.
#[test]
fn a_question_is_closed_with_the_last_card_of_who_was_asked() {
    use trek_agents::{AgentEvent, Decision, Prompt};
    run(async |cx| {
        let trek = open(cx);
        let (_, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let ask = json!({ "kind": "needs", "text": "Which format?", "to": ids[1] });
        call(&trek, cx, &ids[0], "team_post", ask).await.unwrap();
        let plan = AgentEvent::PermissionRequest {
            request_id: "plan-1".into(),
            title: "Plan".into(),
            detail: String::new(),
            prompt: Some(Prompt::Plan("1. Add the route".into())),
            call: None,
        };
        trek.update(cx, |ws, cx| {
            let over = AgentEvent::TurnComplete { error: None };
            ws.apply_events(&ids[1], vec![over, plan], cx)
        });
        cx.run_until_parked();
        assert_eq!(trek.run_state(cx, &ids[1]), RunState::NeedsYou);
        pass(cx, team::GATHER * 2);
        assert!(news(&trek, cx, &ids[0]).is_empty());
        trek.update(cx, |ws, cx| {
            ws.respond(&ids[1], "plan-1", Decision::Deny, cx)
        });
        pass(cx, team::GATHER * 2);
        let told = news(&trek, cx, &ids[0]);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(
            told[0].contains("nobody answers what you asked it: Which format?"),
            "{told:?}"
        );
    });
}

/// Whoever posts is told when nobody is handed it, and why.
#[test]
fn a_post_nobody_is_handed_says_so() {
    run(async |cx| {
        let trek = open(cx);
        let (_, ids) = team_of(&trek, cx, &["Parser", "Writer", "Docs"]).await;
        let post = async |cx: &mut TestAppContext, post: serde_json::Value| {
            let answer = call(&trek, cx, &ids[0], "team_post", post).await.unwrap();
            answer["note"].as_str().unwrap_or_default().to_string()
        };
        let to = |text: &str| json!({ "kind": "needs", "text": text, "to": ids[1] });
        let found = |text: &str| json!({ "kind": "found", "text": text });
        assert_eq!(post(cx, to("One")).await, "");
        assert_eq!(post(cx, found("Two")).await, "");
        let agent = |cx: &mut TestAppContext, agent: trek_core::AgentId| {
            trek.update(cx, |ws, cx| {
                for id in &ids[1..] {
                    let mut t = ws.thread(id).unwrap().clone();
                    t.agent = agent.clone();
                    ws.store.save_thread(&t).unwrap();
                }
                ws.reload(cx);
            })
        };
        // Agents that take nothing mid-turn.
        agent(cx, trek_core::AgentId::OpenCode);
        for p in [to("Three"), found("Four")] {
            let note = post(cx, p).await;
            assert!(note.contains("takes no messages while it works"), "{note}");
            assert!(note.contains("team_read"), "{note}");
        }
        // What's for nobody in particular to hear of needs no word.
        assert_eq!(
            post(cx, json!({ "kind": "doing", "text": "Reading" })).await,
            ""
        );
        agent(cx, common::mock());
        // One that has had as much as it gets.
        let mut note = String::new();
        for n in 0..=team::PUSHES_PER_AGENT {
            let by = if n < 20 { &ids[0] } else { &ids[2] };
            let p = to(&format!("Number {n}"));
            let answer = call(&trek, cx, by, "team_post", p).await.unwrap();
            note = answer["note"].as_str().unwrap_or_default().to_string();
            pass(cx, team::PRESSING_GAP);
        }
        assert!(note.contains("as many posts as Trek allows"), "{note}");
        assert_eq!(news(&trek, cx, &ids[1]).len(), team::PUSHES_PER_AGENT);
    });
}

/// A question to one that's at work no more says so, however that one's work ended, and is a
/// question again once it's given more. Who asked is told of it, once.
#[test]
fn a_question_nobody_will_answer_says_so() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let (prompt, cue) = scene(&trek, "writer", "say On it.", "say Done.");
        let writer = started(&trek, cx, &lead, "Writer", &prompt).await;
        let at = writer.clone();
        trek.wait(cx, "the writer to be at work", move |ws| {
            (ws.live.get(&at)).is_some_and(|l| l.turn_started.is_some() && l.commands.is_some())
        })
        .await;
        let ask = json!({ "kind": "needs", "text": "Which format?", "to": writer });
        let answer = call(&trek, cx, &ids[0], "team_post", ask).await.unwrap();
        assert!(answer.get("note").is_none(), "{answer}");
        assert_eq!(over(&trek, cx, &lead, &ids[0]), None);
        trek.render(cx);
        trek.click(cx, "team-glance");
        trek.render(cx);
        assert!(!trek.visible(cx, ("team-unanswered", 1usize)));
        pass(cx, team::GATHER);
        assert!(news(&trek, cx, &ids[0]).is_empty());

        std::fs::write(&cue, "").unwrap();
        trek.wait_done(cx, &writer, RunState::Idle).await;
        assert_eq!(over(&trek, cx, &lead, &ids[0]), Some(team::Over::Finished));
        trek.render(cx);
        // Above the question, which stays.
        let ix = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap().focus().unwrap());
        assert!(trek.visible(cx, ("team-unanswered", ix)) && trek.visible(cx, ("team-said", ix)));
        pass(cx, team::GATHER);
        let told = news(&trek, cx, &ids[0]);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(
            told[0].contains(
                "“Writer” has finished, so nobody answers what you asked it: Which format?"
            ),
            "{}",
            told[0]
        );

        // Given more to do, it may answer yet; and stopped, it won't.
        let more = json!({ "id": writer, "prompt": "mock:long 90s" });
        call(&trek, cx, &lead, "send_to_thread", more)
            .await
            .unwrap();
        let at = writer.clone();
        trek.wait(cx, "the writer to go on", move |ws| {
            ws.live[&at].turn_started.is_some()
        })
        .await;
        assert_eq!(over(&trek, cx, &lead, &ids[0]), None);
        trek.update(cx, |ws, cx| ws.interrupt(&writer, cx));
        trek.wait_done(cx, &writer, RunState::Idle).await;
        assert_eq!(over(&trek, cx, &lead, &ids[0]), Some(team::Over::Stopped));
        let more = json!({ "id": writer, "prompt": "error" });
        call(&trek, cx, &lead, "send_to_thread", more)
            .await
            .unwrap();
        trek.wait_done(cx, &writer, RunState::Failed).await;
        assert_eq!(over(&trek, cx, &lead, &ids[0]), Some(team::Over::Failed));
        pass(cx, team::GATHER * 2);
        assert_eq!(news(&trek, cx, &ids[0]).len(), 1, "and only once");
        // One that asks it now knows at once.
        let ask = json!({ "kind": "needs", "text": "And which zone?", "to": writer });
        let answer = call(&trek, cx, &ids[0], "team_post", ask).await.unwrap();
        let note = answer["note"].as_str().unwrap();
        assert!(note.contains("“Writer” has failed"), "{note}");
        pass(cx, team::GATHER * 2);
        assert_eq!(news(&trek, cx, &ids[0]).len(), 1);
    });
}

/// That nobody will answer reaches an agent only where the one it asked might write to it, and
/// starts no turn.
#[test]
fn that_nobody_will_answer_starts_no_turn_and_goes_where_a_message_might() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer", "Docs"]).await;
        for by in [&ids[0], &ids[2], &lead] {
            let ask = json!({ "kind": "needs", "text": "Which format?", "to": ids[1] });
            call(&trek, cx, by, "team_post", ask).await.unwrap();
        }
        trek.update(cx, |ws, cx| {
            // The parser may do more than the writer: the writer's word doesn't reach it.
            ws.settings.permissions.full_access_unlocked = true;
            ws.set_hand_holding(Some(&ids[0]), HandHolding::FullAccess, cx)
                .unwrap();
            ws.set_hand_holding(Some(&ids[1]), HandHolding::Supervised, cx)
                .unwrap();
            ws.set_hand_holding(Some(&ids[2]), HandHolding::Supervised, cx)
                .unwrap();
            ws.interrupt(&ids[1], cx);
        });
        trek.wait_done(cx, &ids[1], RunState::Idle).await;
        pass(cx, team::GATHER * 2);
        assert!(news(&trek, cx, &ids[0]).is_empty());
        assert!(news(&trek, cx, &lead).is_empty());
        assert_eq!(trek.run_state(cx, &lead), RunState::Idle);
        let told = news(&trek, cx, &ids[2]).join("\n");
        assert!(told.contains("“Writer” was stopped"), "{told}");
        // Nor with messages to other threads off.
        trek.update(cx, |ws, _| {
            ws.settings.permissions.other_threads = OtherThreads::Off
        });
        let more = json!({ "id": ids[1], "prompt": "mock:long 90s" });
        call(&trek, cx, &lead, "send_to_thread", more)
            .await
            .unwrap();
        let ask = json!({ "kind": "needs", "text": "Which zone?", "to": ids[1] });
        call(&trek, cx, &ids[2], "team_post", ask).await.unwrap();
        trek.update(cx, |ws, cx| ws.interrupt(&ids[1], cx));
        trek.wait_done(cx, &ids[1], RunState::Idle).await;
        pass(cx, team::GATHER * 2);
        assert_eq!(news(&trek, cx, &ids[2]).len(), 1);
        // It sees so where it looks.
        let board = call(&trek, cx, &ids[2], "team_read", json!({}))
            .await
            .unwrap();
        assert_eq!(board["agents"][3]["status"], "stopped", "{board}");
    });
}

/// What the board shows of a thread kept from Muse keeps its reader from Muse, as a message from
/// it does.
#[test]
fn a_reader_is_kept_from_muse_as_who_wrote_is() {
    run(async |cx| {
        let trek = open(cx);
        let (_, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let kept = |cx: &TestAppContext, id: &str| {
            trek.read(cx, |ws, _| ws.thread(id).unwrap().kept_from_muse)
        };
        let found = json!({ "kind": "found", "text": "Dates are in UTC." });
        call(&trek, cx, &ids[0], "team_post", found.clone())
            .await
            .unwrap();
        call(&trek, cx, &ids[1], "team_read", json!({}))
            .await
            .unwrap();
        assert!(!kept(cx, &ids[1]), "the user's own threads aren't");
        let task = json!({ "title": "Review", "prompt": "mock:long 90s" });
        call(&trek, cx, &ids[0], "delegate_task", task)
            .await
            .unwrap();
        let sub = trek.read(cx, |ws, _| ws.children(&ids[0])[0].id.clone());
        call(&trek, cx, &sub, "team_post", found).await.unwrap();
        call(&trek, cx, &ids[1], "team_read", json!({}))
            .await
            .unwrap();
        assert!(kept(cx, &ids[1]), "what a sub-agent wrote is");
    });
}

/// The board goes out of sight with its setting, and nothing of it is lost.
#[test]
fn the_board_shows_only_while_its_on() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let found = json!({ "kind": "found", "text": "Dates are in UTC." });
        call(&trek, cx, &ids[0], "team_post", found).await.unwrap();
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| {
                p.open_tool(trek_app::workspace::PanelTool::Team, window, cx)
            })
        });
        for on in [true, false, true] {
            trek.update(cx, |ws, cx| {
                ws.settings.tools.team_board = on;
                cx.notify();
            });
            trek.render(cx);
            assert_eq!(trek.visible(cx, "team-board"), on);
        }
        let kept = trek.read(cx, |ws, _| ws.store.team_posts(&lead).unwrap().len());
        assert_eq!(kept, 1);
    });
}

/// One rule for a post and a message: what `send_to_thread` refuses, a post doesn't do either.
#[test]
fn a_post_reaches_a_turn_only_where_a_message_might() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let access = |cx: &mut TestAppContext, to: OtherThreads| {
            trek.update(cx, |ws, _| ws.settings.permissions.other_threads = to)
        };
        let needs = |to: &str, text: &str| json!({ "kind": "needs", "text": text, "to": to });
        access(cx, OtherThreads::Off);
        let tell = json!({ "id": ids[1], "prompt": "Which format?" });
        call(&trek, cx, &ids[0], "send_to_thread", tell)
            .await
            .unwrap_err();
        let ask = needs(&ids[1], "Which format?");
        let answer = call(&trek, cx, &ids[0], "team_post", ask).await.unwrap();
        assert!(
            answer["note"].as_str().unwrap().contains("may not message"),
            "{answer}"
        );
        let found = json!({ "kind": "found", "text": "Tests need TZ=UTC." });
        call(&trek, cx, &ids[0], "team_post", found).await.unwrap();
        pass(cx, team::GATHER * 2);
        assert!(news(&trek, cx, &ids[1]).is_empty());
        // It's on the board all the same, for whoever looks.
        let board = call(&trek, cx, &ids[1], "team_read", json!({}))
            .await
            .unwrap();
        assert!(board["posts"].to_string().contains("Which format?"));
        // The lead may message those it started, so its posts reach them.
        let hold = needs(&ids[1], "Hold off a minute");
        let answer = call(&trek, cx, &lead, "team_post", hold).await.unwrap();
        assert!(answer.get("note").is_none(), "{answer}");
        pass(cx, Duration::from_millis(50));
        assert_eq!(news(&trek, cx, &ids[1]).len(), 1);
        // And a worker's reach another's once the user lets it message them.
        access(cx, OtherThreads::Project);
        let ask = needs(&ids[0], "Done with the parser?");
        let answer = call(&trek, cx, &ids[1], "team_post", ask).await.unwrap();
        assert!(answer.get("note").is_none(), "{answer}");
        pass(cx, Duration::from_millis(50));
        assert_eq!(news(&trek, cx, &ids[0]).len(), 1);
    });
}

#[test]
fn what_an_agent_does_now_wins_over_what_it_posted() {
    run(async |cx| {
        let trek = open(cx);
        let cue = |n: usize| trek.project.join(format!("cue{n}"));
        let steps = format!(
            "post doing | Reading up |  |  | 1 of 3\nhold {}\nwait 0.2 | pnpm lint\nhold {} | pnpm test\npost doing | Nearly there\nhold {}\nsay Done.",
            cue(0).display(),
            cue(1).display(),
            cue(2).display()
        );
        let lead = super::scenes(&trek, cx, &[("Parser".into(), &steps)]).await;
        let doing = |ws: &trek_app::workspace::Workspace, lead: &str| {
            ws.team_of(lead).and_then(|t| t.members[1].doing.clone())
        };
        let until = async |cx: &mut TestAppContext, what: &str, says: &'static str| {
            let at = lead.clone();
            trek.wait(cx, what, move |ws| {
                doing(ws, &at).is_some_and(|d| d.contains(says))
            })
            .await;
        };
        until(cx, "its words, with no step yet", "Reading up").await;
        std::fs::write(cue(0), "").unwrap();
        until(cx, "the step it's on", "Running tests").await;
        std::fs::write(cue(1), "").unwrap();
        until(cx, "its words again", "Nearly there").await;
        // With the board off, nothing of it is on a row.
        trek.update(cx, |ws, _| ws.settings.tools.team_board = false);
        let m = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap().members[1].clone());
        assert_eq!(m.doing.as_deref(), Some("Running tests"));
        assert!(m.steps.is_none());
        trek.update(cx, |ws, _| ws.settings.tools.team_board = true);
        let m = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap().members[1].clone());
        assert_eq!(m.steps.map(|s| s.all), Some(3));
        // Nor does it say a turn later what it did in the one before.
        std::fs::write(cue(2), "").unwrap();
        let id = m.id;
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:long 90s".into(), vec![], cx)
        });
        let at = id.clone();
        trek.wait(cx, "its next turn", move |ws| {
            ws.live[&at].turn_started.is_some()
        })
        .await;
        let m = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap().members[1].clone());
        assert!(
            m.doing.is_none_or(|d| !d.contains("Nearly")) && m.steps.is_none(),
            "an old turn's"
        );
    });
}

#[test]
fn a_full_board_makes_room_and_an_agent_gets_no_more_posts_for_it() {
    run(async |cx| {
        let trek = open(cx);
        let titles = ["A", "B", "C", "D", "E", "F", "G", "H"];
        let (lead, ids) = team_of(&trek, cx, &titles).await;
        let post = async |cx: &mut TestAppContext, id: &str, kind: &str, n: usize| {
            let params = json!({ "kind": kind, "text": format!("{kind} {n}") });
            call(&trek, cx, id, "team_post", params).await
        };
        // Its first words on what it's doing are overtaken, so they go before anyone's facts.
        for n in 0..team::POSTS_PER_AGENT {
            let kind = if n < 10 { "doing" } else { "found" };
            post(cx, &ids[0], kind, n).await.unwrap();
        }
        let more = team::POSTS_PER_JOB + 9 - team::POSTS_PER_AGENT;
        for n in 0..more {
            post(cx, &ids[1 + n / team::POSTS_PER_AGENT], "found", n)
                .await
                .unwrap();
        }
        let (posts, kept) = trek.read(cx, |ws, _| {
            (
                ws.team_of(&lead).unwrap().posts.clone(),
                ws.store.team_posts(&lead).unwrap(),
            )
        });
        assert_eq!(posts.len(), team::POSTS_PER_JOB);
        assert_eq!(*posts, kept, "in the store as on the board");
        assert_eq!(posts[0].text, "doing 9", "the last of what it did stays");
        assert!(posts.iter().any(|p| p.text == "found 10"));
        // Room on the board isn't another post for who has written its share.
        let no = post(cx, &ids[0], "found", 999).await.unwrap_err();
        assert!(no.contains("the most Trek allows"), "{no}");
    });
}

#[test]
fn keys_stay_off_the_board_and_so_does_what_muse_had_a_say_in() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let key = format!("sk-{}-{}", "ant", "a1B2c3D4".repeat(5));
        let post = json!({ "kind": "found", "text": format!("The key is {key}"), "files": [format!("keys/{key}")] });
        call(&trek, cx, &ids[0], "team_post", post).await.unwrap();
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        assert!(!format!("{team:?}").contains(&key), "{:?}", team.posts);
        // Nor what a thread is called, in its posts or on the list.
        trek.update(cx, |ws, cx| {
            let mut t = ws.thread(&ids[0]).unwrap().clone();
            t.title = format!("Use {key}");
            ws.store.save_thread(&t).unwrap();
            ws.reload(cx);
        });
        let post = json!({ "kind": "found", "text": "It's in the vault." });
        call(&trek, cx, &ids[0], "team_post", post).await.unwrap();
        let board = call(&trek, cx, &ids[1], "team_read", json!({}))
            .await
            .unwrap();
        assert!(board.to_string().contains("It's in the vault."));
        assert!(!board.to_string().contains(&key), "{board}");
        trek.update(cx, |ws, cx| {
            let mut t = ws.thread(&ids[1]).unwrap().clone();
            (t.from_muse, t.muse_allowed) = (true, true);
            ws.store.save_thread(&t).unwrap();
            ws.reload(cx);
        });
        for (method, params) in [
            ("team_read", json!({})),
            ("team_post", json!({ "kind": "found", "text": "x" })),
        ] {
            let no = call(&trek, cx, &ids[1], method, params).await.unwrap_err();
            assert!(no.contains("Muse"), "{no}");
        }
        // Nor is it handed what others post: Muse reads along there.
        let to = json!({ "kind": "needs", "text": "Which format?", "to": ids[1] });
        call(&trek, cx, &ids[0], "team_post", to).await.unwrap();
        pass(cx, team::GATHER * 2);
        assert!(news(&trek, cx, &ids[1]).is_empty());
    });
}

#[test]
fn posts_are_few_and_never_twice() {
    run(async |cx| {
        let trek = open(cx);
        let (_, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let found = |n: usize| json!({ "kind": "found", "text": format!("Fact {n}") });
        for n in 0..team::POSTS_PER_AGENT {
            let answer = call(&trek, cx, &ids[0], "team_post", found(n))
                .await
                .unwrap();
            assert_eq!(answer["posts_left"], team::POSTS_PER_AGENT - 1 - n);
        }
        let again = call(
            &trek,
            cx,
            &ids[0],
            "team_post",
            found(team::POSTS_PER_AGENT - 1),
        )
        .await;
        assert_eq!(again.unwrap()["posted"], false);
        let no = call(&trek, cx, &ids[0], "team_post", found(99))
            .await
            .unwrap_err();
        assert!(no.contains("the most Trek allows"), "{no}");
        pass(cx, team::GATHER * 2);
        let told = news(&trek, cx, &ids[1]);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].matches("“Parser” found").count(), team::PUSH_POSTS);
        assert!(told[0].contains("32 more: team_read"), "{}", told[0]);
        // Alone, there's nobody to tell.
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        let alone = trek.send(cx, "mock:say hi");
        trek.wait_done(cx, &alone, RunState::Idle).await;
        let no = call(&trek, cx, &alone, "team_read", json!({}))
            .await
            .unwrap_err();
        assert!(no.contains("no team"), "{no}");
    });
}

#[test]
fn the_next_job_begins_with_a_clean_board() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let found = json!({ "kind": "found", "text": "The old job's" });
        call(&trek, cx, &ids[0], "team_post", found).await.unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.store.team_posts(&lead).unwrap().len()),
            1
        );
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "the job to end", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        // Another for the same request is the same job.
        let params = json!({ "title": "Writer", "prompt": "mock:say done" });
        call(&trek, cx, &lead, "start_thread", params.clone())
            .await
            .unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.team_of(&lead).unwrap().posts.len()),
            1
        );
        let at = lead.clone();
        trek.wait(cx, "the writer to end", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Next.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        call(&trek, cx, &lead, "start_thread", params)
            .await
            .unwrap();
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        assert!(team.posts.is_empty(), "{:?}", team.posts);
        assert_eq!(team.members.len(), 2, "those of the old job are off it");
    });
}

/// A start that came to nothing begins no job: the one before keeps its board and its agents.
#[test]
fn a_start_that_fails_leaves_the_board() {
    run(async |cx| {
        let db = common::new_project("failed-start").join("trek.sqlite");
        let project = common::new_project("failed-start-project");
        let mut s = common::settings();
        s.tools.team_board = true;
        s.user_projects.push(project.display().to_string());
        let store = trek_core::store::Store::open(&db).expect("store");
        store.ensure_project(&project).expect("project");
        let (ws, root, window) = common::launch(cx, store, s);
        let trek = Trek {
            ws,
            root,
            window,
            project,
        };
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let found = json!({ "kind": "found", "text": "The old job's" });
        call(&trek, cx, &ids[0], "team_post", found).await.unwrap();
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "the job to end", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Next.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        // No thread can be saved, as on a full disk.
        let disk = rusqlite::Connection::open(&db).unwrap();
        disk.execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON threads
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
        let params = json!({ "title": "Writer", "prompt": "mock:say done" });
        for how in ["start_thread", "delegate_task"] {
            let no = call(&trek, cx, &lead, how, params.clone()).await;
            assert!(no.unwrap_err().contains("disk full"), "{how}");
            trek.read(cx, |ws, _| {
                let team = ws.team_of(&lead).unwrap();
                assert_eq!((team.posts.len(), team.members.len()), (1, 2), "{how}");
                assert_eq!(ws.store.team_posts(&lead).unwrap().len(), 1, "{how}");
            });
        }
        disk.execute_batch("DROP TRIGGER full;").unwrap();
        for how in ["start_thread", "delegate_task"] {
            call(&trek, cx, &lead, how, params.clone()).await.unwrap();
        }
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        assert_eq!((team.posts.len(), team.members.len()), (0, 3));
    });
}

/// What there was no room for is still to be read, and handed over, after.
#[test]
fn a_post_cut_from_an_answer_isnt_lost() {
    run(async |cx| {
        let trek = open(cx);
        let (_, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let agent = |cx: &mut TestAppContext, agent: trek_core::AgentId| {
            trek.update(cx, |ws, cx| {
                let mut t = ws.thread(&ids[1]).unwrap().clone();
                t.agent = agent;
                ws.store.save_thread(&t).unwrap();
                ws.reload(cx);
            })
        };
        let ask = |n: usize, files: &[String]| {
            let text = format!("Question {n}. {}", "word ".repeat(100));
            json!({ "kind": "needs", "text": text, "files": files, "to": ids[1] })
        };
        // To one that only hears of them by reading.
        agent(cx, trek_core::AgentId::OpenCode);
        let long: Vec<String> = (0..4)
            .map(|n| format!("src/{n}{}", "x".repeat(team::PATH_CAP - 10)))
            .collect();
        const ALL: usize = 24;
        for n in 0..ALL {
            call(&trek, cx, &ids[0], "team_post", ask(n, &long))
                .await
                .unwrap();
        }
        let mut read = vec![];
        for _ in 0..2 {
            let board = call(&trek, cx, &ids[1], "team_read", json!({}))
                .await
                .unwrap();
            read.push(board["posts"].to_string());
        }
        let has = |said: &str, n: usize| said.contains(&format!("Question {n}."));
        assert!(!has(&read[0], 0), "they don't all fit");
        for n in 0..ALL {
            assert!(read.iter().any(|r| has(r, n)), "question {n}");
        }
        // And to one that's handed them: more than it's given at once.
        agent(cx, common::mock());
        let access = |cx: &mut TestAppContext, to: OtherThreads| {
            trek.update(cx, |ws, _| ws.settings.permissions.other_threads = to)
        };
        access(cx, OtherThreads::Off);
        const MORE: usize = ALL + team::PUSH_POSTS + 3;
        for n in ALL..MORE {
            call(&trek, cx, &ids[0], "team_post", ask(n, &[]))
                .await
                .unwrap();
        }
        assert!(news(&trek, cx, &ids[1]).is_empty());
        access(cx, OtherThreads::Project);
        call(&trek, cx, &ids[0], "team_post", ask(MORE, &[]))
            .await
            .unwrap();
        pass(cx, Duration::from_millis(50));
        assert_eq!(news(&trek, cx, &ids[1]).len(), 1);
        pass(cx, team::PRESSING_GAP * 2);
        let told = news(&trek, cx, &ids[1]);
        assert_eq!(told.len(), 2, "{told:?}");
        for n in ALL..=MORE {
            let times = told.iter().filter(|t| has(t, n)).count();
            assert_eq!(times, 1, "question {n}");
        }
    });
}

/// What was posted to one that was stopped reaches it once it goes on.
#[test]
fn a_post_to_one_stopped_reaches_it_as_it_goes_on() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        trek.update(cx, |ws, cx| ws.interrupt(&ids[1], cx));
        trek.wait_done(cx, &ids[1], RunState::Idle).await;
        let ask = json!({ "kind": "needs", "text": "Which format?", "to": ids[1] });
        call(&trek, cx, &ids[0], "team_post", ask).await.unwrap();
        pass(cx, team::GATHER * 2);
        assert!(news(&trek, cx, &ids[1]).is_empty(), "a post starts no turn");
        let more = json!({ "id": ids[1], "prompt": "mock:long 90s" });
        call(&trek, cx, &lead, "send_to_thread", more)
            .await
            .unwrap();
        at_work(&trek, cx, &ids[1]).await;
        pass(cx, team::PRESSING_GAP * 2);
        let told = news(&trek, cx, &ids[1]);
        assert!(
            told.len() == 1 && told[0].contains("Which format?"),
            "{told:?}"
        );
    });
}

/// What an agent does is said anew each turn, in the same words or not.
#[test]
fn the_same_words_hold_again_in_the_next_turn() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let claim = json!({ "kind": "changing", "text": "The parser", "files": ["src/a.rs"] });
        let post = async |cx: &mut TestAppContext| {
            let p = claim.clone();
            call(&trek, cx, &ids[0], "team_post", p).await.unwrap()["posted"] == true
        };
        let changes = |cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.team_of(&lead).unwrap().members[1].changing.len()
            })
        };
        assert!(post(cx).await);
        assert!(!post(cx).await, "not twice in a turn");
        assert_eq!(changes(cx), 1);
        trek.update(cx, |ws, cx| ws.interrupt(&ids[0], cx));
        trek.wait_done(cx, &ids[0], RunState::Idle).await;
        std::thread::sleep(Duration::from_millis(5));
        let more = json!({ "id": ids[0], "prompt": "mock:long 90s" });
        call(&trek, cx, &lead, "send_to_thread", more)
            .await
            .unwrap();
        at_work(&trek, cx, &ids[0]).await;
        assert_eq!(changes(cx), 0);
        assert!(post(cx).await);
        assert_eq!(changes(cx), 1);
    });
}

/// The same where the next request goes on in another thread.
#[test]
fn what_a_handoff_starts_is_the_next_job() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let found = json!({ "kind": "found", "text": "The old job's" });
        call(&trek, cx, &ids[0], "team_post", found).await.unwrap();
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "the job to end", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Next.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        let on = json!({ "brief": "mock:long 90s" });
        let on = call(&trek, cx, &lead, "handoff", on).await.unwrap();
        let on = on["id"].as_str().unwrap().to_string();
        let at = on.clone();
        trek.wait(cx, "it to be at work", move |ws| {
            (ws.live.get(&at)).is_some_and(|l| l.turn_started.is_some())
        })
        .await;
        let docs = started(&trek, cx, &on, "Docs", "mock:long 90s").await;
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        let who: Vec<&String> = team.members.iter().map(|m| &m.id).collect();
        assert!(!who.contains(&&ids[0]), "the old job's worker");
        assert!(who.contains(&&on) && who.contains(&&docs), "{who:?}");
        assert!(team.posts.is_empty(), "{:?}", team.posts);
    });
}

#[test]
fn an_agent_that_says_nothing_of_steps_has_none() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let step = json!({ "kind": "doing", "text": "Porting it.", "step": "1 of 4" });
        call(&trek, cx, &ids[0], "team_post", step).await.unwrap();
        let glance = trek.read(cx, |ws, _| ws.team_glance(&lead).unwrap());
        // So the total counts agents: four of its steps aren't the job's.
        assert!(!glance.steps);
        assert_eq!((glance.done, glance.all), (0, 2));
        let Squares::Steps(steps) = &glance.squares else {
            panic!("{glance:?}");
        };
        assert!(steps[0].1.is_some() && steps[1].1.is_none(), "{steps:?}");
    });
}

#[test]
fn a_question_shows_under_who_its_for() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let ask = json!({ "kind": "needs", "text": "Keep the old import.", "to": ids[1] });
        call(&trek, cx, &ids[0], "team_post", ask).await.unwrap();
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        for m in &team.members[1..] {
            let said = m.said.as_ref().unwrap();
            // By thread, so it's under the name the thread has by now.
            assert_eq!(said.from, ids[0]);
            assert_eq!(said.to.as_ref(), Some(&ids[1]));
            assert!(said.asks);
            assert_eq!(said.text, "Keep the old import.");
        }
        trek.render(cx);
        trek.click(cx, "team-glance");
        trek.render(cx);
        assert!(trek.visible(cx, ("team-said", 2usize)));
        assert!(!trek.visible(cx, ("team-said", 1usize)), "and only there");
    });
}

#[test]
fn ten_agents_work_through_the_board_over_the_real_channel() {
    run(async |cx| {
        let trek = open(cx);
        let dir = trek.project.join("scenes");
        std::fs::create_dir_all(&dir).unwrap();
        let go = dir.join("go");
        let mut lead = String::new();
        for n in 0..8 {
            let scene = dir.join(format!("{n}.scene"));
            // All but the first say what they found; the last asks the first.
            let more = match n {
                7 => "post needs | Which date format? |  | Part 0\n".into(),
                n => format!("post found | Fact {n}. | src/{n}.ts\n"),
            };
            let text = format!(
                "post changing | Part {n} | src/{n}.ts\n{more}team\nhold {} | pnpm test\nsay Done {n}.\n",
                go.display()
            );
            std::fs::write(&scene, text).unwrap();
            lead += &format!("start Part {n} | mock:scene {}\n", scene.display());
        }
        for n in 0..2 {
            lead += &format!(
                "dispatch Check {n} | mock:scene {}\n",
                dir.join("1.scene").display()
            );
        }
        std::fs::write(dir.join("lead.scene"), lead + "say Started.\n").unwrap();
        let id = trek.send(
            cx,
            &format!("mock:scene {}", dir.join("lead.scene").display()),
        );
        let at = id.clone();
        trek.wait(cx, "everyone to have posted", move |ws| {
            ws.team_of(&at)
                .is_some_and(|t| t.posts.len() == 20 && t.members.len() == 11)
        })
        .await;
        pass(cx, team::GATHER * 2);
        let first = trek.read(cx, |ws, _| ws.started_threads(&id)[0].id.clone());
        let told = news(&trek, cx, &first).join("\n");
        assert!(
            told.contains("needs (for you): Which date format?"),
            "{told}"
        );
        std::fs::write(&go, "").unwrap();
        let at = id.clone();
        trek.wait(cx, "the job to end", move |ws| {
            ws.team_of(&at)
                .unwrap()
                .members
                .iter()
                .filter(|m| !m.lead)
                .all(|m| m.stands == Stands::Finished)
        })
        .await;
    });
}

#[test]
fn a_restart_keeps_the_board_and_makes_no_news_of_it() {
    run(async |cx| {
        let db = common::new_project("team-restart").join("trek.sqlite");
        let project = common::new_project("team-project");
        let launch = |cx: &mut TestAppContext| {
            let mut s = common::settings();
            s.tools.team_board = true;
            s.permissions.other_threads = OtherThreads::All;
            s.user_projects.push(project.display().to_string());
            let store = trek_core::store::Store::open(&db).expect("store");
            store.ensure_project(&project).expect("project");
            let (ws, root, window) = common::launch(cx, store, s);
            Trek {
                ws,
                root,
                window,
                project: project.clone(),
            }
        };
        let trek = launch(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let found = |text: &str| json!({ "kind": "found", "text": text });
        call(&trek, cx, &ids[0], "team_post", found("The old news"))
            .await
            .unwrap();
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "everyone to stop", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        trek.window(cx, |window, _| window.remove_window());
        drop(trek);

        let trek = launch(cx);
        // It's read once someone looks.
        cx.run_until_parked();
        let posts = |cx: &TestAppContext| trek.read(cx, |ws, _| ws.team_of(&lead).unwrap().posts);
        assert!(posts(cx).is_empty());
        trek.update(cx, |ws, cx| ws.board_wanted(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "the board", move |ws| {
            ws.team_of(&at).unwrap().posts.len() == 1
        })
        .await;
        trek.update(cx, |ws, cx| {
            ws.ensure_loaded(&lead, cx);
            ws.ensure_loaded(&ids[0], cx)
        });
        // For one whose agent hasn't been started yet: handed over once it is.
        let ask = json!({ "kind": "needs", "text": "Which format?", "to": ids[0] });
        call(&trek, cx, &lead, "team_post", ask).await.unwrap();
        let more = json!({ "id": ids[0], "prompt": "mock:long 90s" });
        call(&trek, cx, &lead, "send_to_thread", more)
            .await
            .unwrap();
        at_work(&trek, cx, &ids[0]).await;
        pass(cx, team::PRESSING_GAP * 2);
        let told = news(&trek, cx, &ids[0]).join("\n");
        assert!(
            told.contains("Which format?") && !told.contains("The old news"),
            "{told}"
        );
        let params = json!({ "title": "Writer", "prompt": "mock:long 90s" });
        let writer = call(&trek, cx, &lead, "start_thread", params)
            .await
            .unwrap();
        let writer = writer["id"].as_str().unwrap().to_string();
        for id in [&ids[0], &writer] {
            let at = id.clone();
            trek.wait(cx, "both to be at work", move |ws| {
                (ws.live.get(&at)).is_some_and(|l| l.turn_started.is_some() && l.commands.is_some())
            })
            .await;
        }
        call(&trek, cx, &ids[0], "team_post", found("The new"))
            .await
            .unwrap();
        pass(cx, team::GATHER * 2);
        let told = news(&trek, cx, &writer).join("\n");
        assert!(
            told.contains("The new") && !told.contains("The old news"),
            "{told}"
        );
        trek.window(cx, |window, _| window.remove_window());
        drop(trek);

        // An agent that looks has it at once.
        let trek = launch(cx);
        cx.run_until_parked();
        let board = call(&trek, cx, &ids[0], "team_read", json!({}))
            .await
            .unwrap();
        assert_eq!(board["posts"].as_array().unwrap().len(), 3, "{board}");
    });
}
