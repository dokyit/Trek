//! What a job took, and what it costs Trek to show it (`workspace::team::took`).

use super::common::{Trek, mock, open, run};
use super::{call, pass, team_of};
use gpui_kit::TestAppContext;
use serde_json::json;
use std::time::Duration;
use trek_app::workspace::team::{Ask, Stands, Took};
use trek_core::RunState;
use trek_core::store::now_ms;
use trek_core::types::TokenUsage;

fn took(trek: &Trek, cx: &TestAppContext, lead: &str) -> Took {
    trek.read(cx, |ws, _| {
        let team = ws.team_of(lead).unwrap();
        Ask::of(ws, &team).unwrap().read(&ws.store, None)
    })
}

/// `id`'s agent used `n` tokens now.
fn used(trek: &Trek, cx: &TestAppContext, id: &str, n: u64) {
    let tokens = TokenUsage {
        input: n,
        ..Default::default()
    };
    trek.read(cx, |ws, _| {
        (ws.store)
            .record_usage(id, now_ms(), &mock(), None, &tokens, None)
            .unwrap()
    });
}

/// Once each: those whose agents run sub-agents of their own, those put away since, and a
/// sub-agent of Trek's.
#[test]
fn a_job_takes_what_its_threads_took_once_each() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Writer"]).await;
        let params = json!({ "title": "Parser", "prompt": "mock:subagents 60s" });
        let busy = call(&trek, cx, &lead, "start_thread", params)
            .await
            .unwrap();
        let busy = busy["id"].as_str().unwrap().to_string();
        let task = json!({ "title": "Review", "prompt": "mock:long 90s" });
        call(&trek, cx, &ids[0], "delegate_task", task)
            .await
            .unwrap();
        let (at, of) = (lead.clone(), busy.clone());
        trek.wait(cx, "its agent's own sub-agents", move |ws| {
            let team = ws.team_of(&at).unwrap();
            team.members.iter().filter(|m| m.id == of).count() > 2
        })
        .await;
        let under = trek.read(cx, |ws, _| ws.children(&ids[0])[0].id.clone());
        let before = took(&trek, cx, &lead).spend.tokens();
        for (id, n) in [(&lead, 1), (&busy, 10), (&ids[0], 100), (&under, 1_000)] {
            used(&trek, cx, id, n);
        }
        assert_eq!(took(&trek, cx, &lead).spend.tokens() - before, 1_111);
        trek.update(cx, |ws, cx| ws.archive(&ids[0], cx));
        assert_eq!(
            took(&trek, cx, &lead).spend.tokens() - before,
            1_111,
            "what one put away used was used all the same"
        );
        let cost = took(&trek, cx, &lead).cost().unwrap();
        assert!(!cost.contains("this computer"), "{cost}");
    });
}

/// What was read while somebody was still at work doesn't say when the job ended.
#[test]
fn a_job_ended_once_everyone_is_done_and_read_again() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let team = |cx: &TestAppContext| trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say They're at it.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        let before = took(&trek, cx, &lead);
        assert!(before.turns.contains_key(&lead));
        assert_eq!(before.ended(&team(cx)), None);
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "everyone stopped", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        assert_eq!(before.ended(&team(cx)), None, "the lead's own turn's end");
        let after = took(&trek, cx, &lead);
        let last = after.turns.values().flatten().map(|(_, to)| *to).max();
        assert!(last.is_some());
        assert_eq!(after.ended(&team(cx)), last);
    });
}

/// Putting away the one that ended last doesn't move when the job ended.
#[test]
fn a_job_ended_when_it_did_whoever_is_put_away_since() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        for id in &ids {
            stops(&trek, cx, id).await;
        }
        trek.wait_done(cx, &lead, RunState::Idle).await;
        let ended = |cx: &TestAppContext| {
            let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
            took(&trek, cx, &lead).ended(&team)
        };
        let was = ended(cx).expect("it's over");
        let last = took(&trek, cx, &lead).turns[&ids[1]][0].1;
        assert_eq!(was, last, "the writer's was the last turn");
        trek.update(cx, |ws, cx| ws.archive(&ids[1], cx));
        assert_eq!(ended(cx), Some(was));
    });
}

/// `id` is given work by `lead`, or by the user alone (`None`), till it's stopped.
async fn works(trek: &Trek, cx: &mut TestAppContext, by: Option<&str>, id: &str) {
    std::thread::sleep(Duration::from_millis(5));
    let text = "mock:long 90s";
    match by {
        Some(lead) => {
            let more = json!({ "id": id, "prompt": text });
            call(trek, cx, lead, "send_to_thread", more).await.unwrap();
        }
        None => trek.update(cx, |ws, cx| ws.send_to(id, text.into(), vec![], cx)),
    }
    let at = id.to_string();
    trek.wait(cx, "it to be at work", move |ws| {
        ws.live[&at].turn_started.is_some()
    })
    .await;
}

async fn stops(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.interrupt(id, cx));
    trek.wait_done(cx, id, RunState::Idle).await;
    pass(cx, Duration::from_secs(1));
    std::thread::sleep(Duration::from_millis(5));
}

/// What one does with the user alone, before it's given work on a job or between two parts of it,
/// is no part of what the job took.
#[test]
fn a_job_takes_only_what_was_done_on_it() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let parser = &ids[0];
        used(&trek, cx, parser, 10);
        stops(&trek, cx, parser).await;
        let before = took(&trek, cx, &lead);
        let ended = |cx: &TestAppContext, t: &Took| {
            t.ended(&trek.read(cx, |ws, _| ws.team_of(&lead).unwrap()))
        };
        let end = before.turns.values().flatten().map(|(_, to)| *to).max();
        // The user goes on with it alone: the job is over, and was when it ended.
        works(&trek, cx, None, parser).await;
        used(&trek, cx, parser, 1_000);
        stops(&trek, cx, parser).await;
        assert!(trek.read(cx, |ws, _| ws.team_of(&lead)).is_none());
        // Back on the same job: both of its parts are the job's, and what was between isn't.
        works(&trek, cx, Some(&lead), parser).await;
        used(&trek, cx, parser, 100);
        let after = took(&trek, cx, &lead);
        assert_eq!(after.spend.tokens() - before.spend.tokens(), 100);
        assert_eq!(
            after.turns[parser], before.turns[parser],
            "the turn between"
        );
        assert!(ended(cx, &after).is_none() && end.is_some());
        stops(&trek, cx, parser).await;
        assert_eq!(took(&trek, cx, &lead).turns[parser].len(), 2);

        // With another still on the job, its time ends with the job's work, not the user's.
        works(&trek, cx, Some(&lead), parser).await;
        let params = json!({ "title": "Writer", "prompt": "mock:say Done." });
        let writer = call(&trek, cx, &lead, "start_thread", params).await;
        let writer = writer.unwrap()["id"].as_str().unwrap().to_string();
        trek.wait_done(cx, &writer, RunState::Idle).await;
        stops(&trek, cx, parser).await;
        let was = ended(cx, &took(&trek, cx, &lead)).expect("it's over");
        works(&trek, cx, None, parser).await;
        stops(&trek, cx, parser).await;
        assert_eq!(ended(cx, &took(&trek, cx, &lead)), Some(was));
    });
}

/// However many threads there are, the ones on the job are all it looks at; and for a thread
/// with no job, none.
#[test]
fn a_job_is_looked_up_without_going_through_every_thread() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let alone = trek.quiet_thread(cx);
        // The looks it takes once the list has settled.
        let looks = |cx: &TestAppContext, id: &str| {
            trek.read(cx, |ws, _| {
                let ask = || (ws.team_glance(id), ws.team_count(id), ws.in_team(id));
                ask();
                let before = ws.threads_looked_at();
                ask();
                ws.threads_looked_at() - before
            })
        };
        let few = (looks(cx, &lead), looks(cx, &alone));
        trek.update(cx, |ws, cx| {
            for _ in 0..300 {
                (ws.store)
                    .create_thread(
                        Some(&trek.project),
                        mock(),
                        None,
                        trek_core::Effort::Medium,
                        trek_core::HandHolding::Auto,
                    )
                    .unwrap();
            }
            ws.reload(cx);
        });
        assert_eq!((looks(cx, &lead), looks(cx, &alone)), few);
        assert!(few.0 < 60, "{few:?}");
        assert!(few.1 < 10, "{few:?}");
    });
}
