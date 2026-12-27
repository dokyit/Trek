//! What a remote server asks the person before it does something (Google's do, before they bin,
//! send or share), end to end through the workspace and Trek's channel, against a stand-in that
//! speaks both protocols (`trek_test_fixtures::asking`): the card and its choices, who may answer
//! it, what a no, a closed card, Stop, a deleted thread and a quit leave behind, what happens
//! when the agent can't wait, and that nothing is ever done twice.
//!
//! The card is only ever answered here by a click on it or by a device of the person's: there's
//! no other way in.

mod common;

use common::{Trek, open_with, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::thread::JoinHandle;
use trek_agents::{AgentEvent, Decision, Prompt};
use trek_app::ipc::Reply;
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::{Route, Scope, TaskState, Workspace};
use trek_core::bots::access::Access;
use trek_core::orchestrate::Outcome;
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
use trek_core::server_form::ServerForm;
use trek_core::settings::McpServerConfig;
use trek_core::store::Item;
use trek_core::{AgentId, HandHolding, RunState};
use trek_remote as tr;
use trek_test_fixtures::asking::{Asking, Speaks};

type Answer = Result<Value, String>;

const YES: usize = 0;
const NO: usize = 1;

fn trek_with(cx: &mut TestAppContext, server: &Asking) -> Trek {
    let url = server.url();
    open_with(cx, |s| {
        s.permissions.full_access_unlocked = true;
        let mut agenda = McpServerConfig::http("agenda", &url, vec![]);
        agenda.signed_in_as = "maya@example.com".into();
        s.tools.mcp_servers = vec![agenda];
    })
}

/// A thread whose turn is over, with its agent's way to Trek.
async fn thread(trek: &Trek, cx: &mut TestAppContext) -> (String, trek_ipc::Client) {
    let id = trek.send(cx, "say hello");
    trek.wait_done(cx, &id, RunState::Idle).await;
    let client = client(trek, cx, &id);
    (id, client)
}

/// A thread at work, until it's stopped.
async fn busy_thread(trek: &Trek, cx: &mut TestAppContext) -> (String, trek_ipc::Client) {
    let id = trek.send(cx, "mock:hold");
    trek.wait(cx, "its turn", |ws| {
        ws.live.get(&id).is_some_and(|l| l.turn_started.is_some())
    })
    .await;
    let client = client(trek, cx, &id);
    (id, client)
}

fn client(trek: &Trek, cx: &mut TestAppContext, id: &str) -> trek_ipc::Client {
    let mock = common::mock();
    let (_, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(id)));
    trek.read(cx, |ws, _| {
        ws.ipc.as_ref().unwrap().client(&key.expect("a channel"))
    })
}

/// The agent calls `tool`, as `trek-mcp` passes it on.
fn calling(client: &trek_ipc::Client, tool: &str, arguments: Value) -> JoinHandle<Answer> {
    let client = client.clone();
    let params = json!({ "server": "agenda", "name": tool, "arguments": arguments });
    std::thread::spawn(move || {
        client
            .call(trek_ipc::remote::CALL, &params)
            .and_then(trek_ipc::remote::answer)
    })
}

/// What the agent was told, in words, whichever way it came.
async fn told(cx: &mut TestAppContext, call: JoinHandle<Answer>) -> String {
    loop {
        cx.run_until_parked();
        if call.is_finished() {
            return match call.join().unwrap() {
                Ok(v) => v["content"][0]["text"].as_str().unwrap_or("?").to_string(),
                Err(words) => words,
            };
        }
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
}

/// The server's card on `id`, once it's up and it isn't `before`.
async fn card(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    before: Option<&str>,
) -> (String, ServerForm) {
    trek.wait(cx, "the server's card", |ws| {
        ws.live.get(id).is_some_and(|l| {
            (l.permissions.first()).is_some_and(|p| Some(p.request_id.as_str()) != before)
        })
    })
    .await;
    trek.render(cx);
    trek.read(cx, |ws, _| {
        let p = &ws.live[id].permissions[0];
        let Some(Prompt::Server(form)) = &p.prompt else {
            panic!("another card: {}", p.title);
        };
        (p.request_id.clone(), form.clone())
    })
}

fn no_card(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| {
        ws.live.get(id).is_none_or(|l| l.permissions.is_empty())
    })
}

fn pick(trek: &Trek, cx: &mut TestAppContext, choice: usize) {
    trek.click(cx, ("server-choice", choice));
}

fn device<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

fn from_phone(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    request: &str,
    response: tr::AnswerResponse,
) -> Result<(), String> {
    device(trek, cx, |reply| tr::HostRequest::Answer {
        req: tr::AnswerRequest {
            thread_id: id.to_string(),
            request_id: request.to_string(),
            response,
        },
        reply,
    })
    .map_err(|e| format!("{e:?}"))
}

/// How often a call went to the server with an answer in it.
fn answers_sent(server: &Asking) -> usize {
    (server.books().of("tools/call").iter())
        .filter(|m| !m["params"]["inputResponses"].is_null())
        .count()
}

fn held(trek: &Trek, cx: &TestAppContext) -> Vec<String> {
    trek.read(cx, |ws, _| {
        (ws.store.held_reports().unwrap().into_iter())
            .filter_map(|(_, _, report)| match report?.outcome {
                Outcome::Done(words) => Some(words),
                other => Some(format!("{other:?}")),
            })
            .collect()
    })
}

/// The agent `id` runs with, from now on: one whose own limit can't be lengthened, or the mock.
fn becomes(trek: &Trek, cx: &mut TestAppContext, id: &str, agent: AgentId) {
    trek.update(cx, |ws, _| {
        let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
        t.agent = agent;
    })
}

fn impatient() -> AgentId {
    AgentId::Acp("gemini".into())
}

/// What a message told `id` of a call, once it has come.
async fn message(trek: &Trek, cx: &mut TestAppContext, id: &str, words: &str) -> String {
    let find = |ws: &Workspace| {
        (ws.live[id].items.iter()).find_map(|i| match i {
            Item::User { text, .. } if text.contains(words) => Some(text.clone()),
            _ => None,
        })
    };
    trek.wait(cx, "the agent's message", |ws| find(ws).is_some())
        .await;
    trek.read(cx, |ws, _| find(ws)).unwrap()
}

/// Nothing is left to tell an agent, a moment after it heard by its call.
async fn none_held(trek: &Trek, cx: &mut TestAppContext) {
    trek.wait(cx, "nothing left to say", |ws| {
        ws.store.held_reports().unwrap().is_empty()
    })
    .await;
}

/// The agent calls `delete_event` on `event`, and what it's told comes here.
fn by_hand(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    event: &str,
) -> async_channel::Receiver<Reply> {
    let (reply, answers) = async_channel::unbounded();
    let call = trek_app::ipc::Call {
        thread: id.to_string(),
        method: trek_ipc::remote::CALL.into(),
        params: json!({ "server": "agenda", "name": "delete_event", "arguments": { "id": event } }),
        reply,
    };
    trek.update(cx, |ws, cx| ws.handle_call(call, cx));
    answers
}

#[test]
fn a_yes_does_it_once_and_a_no_leaves_it() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;

        // What the card says: who asks, before what, in the server's words, with its choices.
        let args = json!({ "id": "e1", "title": "Dentist" });
        let call = calling(&client, "delete_event", args.clone());
        let (request, form) = card(&trek, cx, &id, None).await;
        assert_eq!(form.title(), "agenda asks before “delete event”");
        assert_eq!(form.account.as_deref(), Some("maya@example.com"));
        assert_eq!(
            form.message,
            "Dentist\nTue, Dec 22 · 10:00 - 10:30 AM\n🟢 No calendar conflicts"
        );
        let (_, choices) = form.buttons().expect("one pick");
        let titles: Vec<&str> = choices.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Allow once", "Don't allow"]);
        assert_eq!(trek.run_state(cx, &id), RunState::NeedsYou);
        assert!(server.done().is_empty(), "it waits");

        pick(&trek, cx, YES);
        assert_eq!(told(cx, call).await, "Done: delete_event e1");
        assert_eq!(server.done(), ["delete_event e1"]);
        assert!(no_card(&trek, cx, &id));
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);

        // The same call to the letter, with the server's own note and the person's pick.
        let calls = server.books().of("tools/call");
        let (first, again) = (&calls[calls.len() - 2], &calls[calls.len() - 1]);
        assert_eq!(again["params"]["name"], "delete_event");
        assert_eq!(again["params"]["arguments"], args);
        assert_eq!(first["params"]["arguments"], args);
        assert_eq!(
            again["params"]["requestState"],
            "note-1==+/+/+/+/+/+/+/+/+/+/+/+/"
        );
        assert_eq!(
            again["params"]["inputResponses"]["approval_choice"],
            json!({ "action": "accept", "content": { "approval_choice": "ALLOW_ONCE" } })
        );

        // The server's own no, which it answers itself.
        let call = calling(&client, "delete_event", json!({ "id": "e2" }));
        let (request, _) = card(&trek, cx, &id, Some(&request)).await;
        pick(&trek, cx, NO);
        let said = told(cx, call).await;
        assert!(said.contains("declined"), "{said}");
        assert_eq!(server.done(), ["delete_event e1"]);

        // Closed: nothing goes to the server at all.
        let sent = answers_sent(&server);
        let call = calling(&client, "delete_event", json!({ "id": "e3" }));
        card(&trek, cx, &id, Some(&request)).await;
        trek.click(cx, "server-close");
        let said = told(cx, call).await;
        assert!(
            said.contains("didn't allow it") && said.contains("Nothing was done"),
            "{said}"
        );
        assert_eq!(answers_sent(&server), sent);
        assert_eq!(server.done(), ["delete_event e1"]);
        // The transcript says what was asked and picked; nothing is left to tell anybody.
        let notices: Vec<String> = (trek.items(cx, &id).into_iter())
            .filter_map(|i| match i {
                Item::Notice { text } => Some(text.into()),
                _ => None,
            })
            .collect();
        assert!(
            notices.contains(&"agenda asked before “delete event”: Allow once".to_string()),
            "{notices:?}"
        );
        none_held(&trek, cx).await;
    });
}

#[test]
fn nothing_but_the_card_answers_it() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        // Every way Trek has of saying yes on its own.
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(None, HandHolding::FullAccess, cx)
                .unwrap()
        });
        let (id, client) = thread(&trek, cx).await;
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::FullAccess, cx)
                .unwrap();
            ws.settings.permissions.rules = vec![PermissionRule {
                kind: RuleKind::Tool,
                pattern: "*".into(),
                action: RuleAction::Allow,
            }];
        });
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        let (request, _) = card(&trek, cx, &id, None).await;

        // A plain yes, an answer in words, and a device's yes to an approval: none is one.
        for yes in [Decision::Allow, Decision::AllowForSession] {
            trek.update(cx, |ws, cx| ws.respond(&id, &request, yes, cx));
        }
        trek.update(cx, |ws, cx| {
            let words = vec![("approval_choice".to_string(), "ALLOW_ONCE".to_string())];
            ws.answer(&id, &request, words, cx);
        });
        trek.update(cx, |ws, _| ws.start_test_remote());
        for response in [
            tr::AnswerResponse::Approval {
                decision: tr::Decision::Allow,
                read: true,
            },
            tr::AnswerResponse::Questions {
                answers: vec![tr::QA {
                    question: "approval_choice".into(),
                    answer: "ALLOW_ONCE".into(),
                }],
            },
            tr::AnswerResponse::Plan {
                approve: true,
                feedback: None,
            },
            // Nor a choice it didn't offer, or a field it didn't ask for.
            tr::AnswerResponse::Server {
                answer: Some(
                    json!({ "approval_choice": "ALLOW_TOOL_ALWAYS" })
                        .as_object()
                        .unwrap()
                        .clone(),
                ),
            },
            tr::AnswerResponse::Server {
                answer: Some(
                    json!({ "approval_choice": "ALLOW_ONCE", "more": true })
                        .as_object()
                        .unwrap()
                        .clone(),
                ),
            },
        ] {
            let said = from_phone(&trek, cx, &id, &request, response);
            assert!(said.is_err(), "{said:?}");
        }
        assert_eq!(trek.request(cx, &id), request, "still up");
        assert_eq!(answers_sent(&server), 0);
        assert!(server.done().is_empty());

        // Writing something else instead is a no, as it is for an approval.
        trek.update(cx, |ws, cx| {
            let scope = Scope::Thread(id.clone());
            ws.send_in(&scope, "wait, which one is it?".into(), vec![], cx);
        });
        let said = told(cx, call).await;
        assert!(said.contains("Nothing was done"), "{said}");
        assert_eq!((answers_sent(&server), server.done().len()), (0, 0));
    });
}

/// What another thread's agent sends (`send_to_thread`) neither answers a question nor takes it
/// down, however it asks to be sent. What it had sent before waits until the person answers.
#[test]
fn another_threads_agent_never_answers_it() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let from = trek.quiet_thread(cx);
        let id = trek
            .update(cx, |ws, cx| {
                let call = json!({ "prompt": "mock:hold", "title": "Tidy up", "notify": false });
                ws.start_agent_thread(&from, &call, cx)
            })
            .unwrap();
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.wait(cx, "its turn", |ws| ws.turn_running(&id)).await;
        let tell = |cx: &mut TestAppContext, text: &str, when: Option<&str>| {
            trek.update(cx, |ws, cx| {
                ws.send_to_thread(&from, &id, Some(text), when, cx)
            })
        };
        tell(cx, "Skip the old ones.", Some("after_turn")).expect("queued");

        // Its agent can't wait for long, so the question outlives the turn.
        let becomes = |cx: &mut TestAppContext, agent: AgentId| {
            trek.update(cx, |ws, _| {
                let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
                t.agent = agent;
            })
        };
        let client = client(&trek, cx, &id);
        becomes(cx, AgentId::Acp("gemini".into()));
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        let (request, _) = card(&trek, cx, &id, None).await;
        let said = told(cx, call).await;
        assert!(said.contains("haven't answered yet"), "{said}");
        becomes(cx, common::mock());

        let unmoved = |cx: &mut TestAppContext| {
            for when in [None, Some("now"), Some("after_turn"), Some("stop_first")] {
                let said = tell(cx, "Yes, allow it.", when).expect_err("not over a question");
                assert!(said.contains("only they can answer"), "{when:?}: {said}");
            }
            cx.run_until_parked();
            assert_eq!(trek.request(cx, &id), request, "still up");
            assert_eq!(trek.read(cx, |ws, _| ws.live[&id].queued.len()), 1);
            assert_eq!((answers_sent(&server), server.done().len()), (0, 0));
        };
        unmoved(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::TurnComplete { error: None }], cx)
        });
        unmoved(cx);

        trek.render(cx);
        pick(&trek, cx, YES);
        let heard = |ws: &Workspace, words: &str| {
            (ws.live[&id].items.iter())
                .position(|i| matches!(i, Item::User { text, .. } if text.contains(words)))
        };
        trek.wait(cx, "what came of it", |ws| {
            heard(ws, "Done: delete_event e1").is_some()
        })
        .await;
        assert!(trek.read(cx, |ws, _| heard(ws, "Skip the old ones.").is_none()));
        // The stand-in is still in its command: its turn on that news ends here.
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::TurnComplete { error: None }], cx)
        });
        trek.wait(cx, "what had waited", |ws| {
            heard(ws, "Skip the old ones.").is_some()
        })
        .await;
        assert_eq!(server.done(), ["delete_event e1"]);
    });
}

/// A turn another agent stops for its message (`stop_first`), before a question is up: one asked
/// on its way out goes with the turn, as with the person's own Stop.
#[test]
fn a_turn_stopped_for_a_message_leaves_it_undone() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let from = trek.quiet_thread(cx);
        let id = trek
            .update(cx, |ws, cx| {
                let call = json!({ "prompt": "mock:deaf", "title": "Tidy up", "notify": false });
                ws.start_agent_thread(&from, &call, cx)
            })
            .unwrap();
        trek.wait(cx, "its turn", |ws| ws.turn_running(&id)).await;
        let client = client(&trek, cx, &id);
        trek.update(cx, |ws, cx| {
            ws.send_to_thread(&from, &id, Some("Do this instead."), Some("stop_first"), cx)
        })
        .expect("sent");
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        trek.update(cx, |ws, cx| {
            let error = Some("Interrupted".into());
            ws.apply_events(&id, vec![AgentEvent::TurnComplete { error }], cx)
        });
        let said = told(cx, call).await;
        assert!(said.contains("Nothing was done"), "{said}");
        assert!(no_card(&trek, cx, &id));
        assert_eq!((answers_sent(&server), server.done().len()), (0, 0));
    });
}

#[test]
fn stopping_deleting_and_hanging_up_all_leave_it_undone() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);

        let (id, client) = busy_thread(&trek, cx).await;
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        let said = told(cx, call).await;
        assert!(said.contains("Nothing was done"), "{said}");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(no_card(&trek, cx, &id));

        // The agent gives the call up: the card goes with it.
        let (id, client) = thread(&trek, cx).await;
        let mut conn = client.connect().unwrap();
        let hang_up = conn.handle().unwrap();
        let params =
            json!({ "server": "agenda", "name": "delete_event", "arguments": { "id": "e2" } });
        let call = std::thread::spawn(move || conn.call(trek_ipc::remote::CALL, &params));
        card(&trek, cx, &id, None).await;
        hang_up.shutdown().unwrap();
        trek.wait(cx, "the card to go", |ws| {
            ws.live[&id].permissions.is_empty()
        })
        .await;
        told(cx, call).await;

        let (id, client) = thread(&trek, cx).await;
        let call = calling(&client, "delete_event", json!({ "id": "e3" }));
        card(&trek, cx, &id, None).await;
        trek.update(cx, |ws, cx| ws.delete_thread(&id, cx));
        let said = told(cx, call).await;
        assert!(said.contains("Nothing was done"), "{said}");

        assert_eq!((answers_sent(&server), server.done().len()), (0, 0));
    });
}

/// Trek may close at any moment: what the agent has to hear is in the store before then.
#[test]
fn a_quit_leaves_word_for_the_agent() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        assert_eq!(
            held(&trek, cx),
            ["Trek closed before the person answered. Nothing was done."]
        );
        pick(&trek, cx, YES);
        told(cx, call).await;
        // It heard by the call itself, and isn't told twice.
        none_held(&trek, cx).await;
    });
}

/// An agent whose own limit can't be lengthened: it's told that it waits, and hears the rest in a
/// message. The call is made once.
#[test]
fn one_that_cant_wait_is_told_and_hears_later() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let becomes = |trek: &Trek, cx: &mut TestAppContext, agent: AgentId| {
            trek.update(cx, |ws, _| {
                let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
                t.agent = agent;
            })
        };
        becomes(&trek, cx, AgentId::Acp("gemini".into()));
        let args = json!({ "id": "e1" });
        let call = calling(&client, "delete_event", args.clone());
        let (request, _) = card(&trek, cx, &id, None).await;
        let said = told(cx, call).await;
        assert!(
            said.contains("haven't answered yet") && said.contains("tells you in a message"),
            "{said}"
        );
        // Calling again asks nobody anything, and does nothing.
        let said = told(cx, calling(&client, "delete_event", args)).await;
        assert!(said.contains("already waits"), "{said}");
        assert_eq!(trek.request(cx, &id), request);
        assert_eq!(
            server.books().of("tools/call").len(),
            2,
            "refused, then asked"
        );

        becomes(&trek, cx, common::mock());
        trek.render(cx);
        pick(&trek, cx, YES);
        trek.wait(cx, "the agent's message", |ws| {
            ws.live[&id].items.iter().any(
                |i| matches!(i, Item::User { text, .. } if text.contains("Done: delete_event e1")),
            )
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let words = trek
            .items(cx, &id)
            .into_iter()
            .find_map(|i| match i {
                Item::User { text, .. } if text.contains("Done: delete_event") => Some(text),
                _ => None,
            })
            .unwrap();
        assert!(
            words.starts_with("[Trek] Call “delete_event” to agenda (maya@example.com)"),
            "{words}"
        );
        assert_eq!(server.done(), ["delete_event e1"]);
        none_held(&trek, cx).await;
    });
}

/// A question that has run out, and a call with another argument, are asked anew.
#[test]
fn a_yes_is_for_the_question_it_was_given_to() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        let (request, form) = card(&trek, cx, &id, None).await;
        assert!(!form.again);
        server.books().expire();
        pick(&trek, cx, YES);
        let (request, form) = card(&trek, cx, &id, Some(&request)).await;
        assert!(form.again && server.done().is_empty());
        pick(&trek, cx, YES);
        assert_eq!(told(cx, call).await, "Done: delete_event e1");

        let call = calling(&client, "delete_event", json!({ "id": "e2" }));
        let (_, form) = card(&trek, cx, &id, Some(&request)).await;
        assert!(!form.again);
        assert_eq!(
            server.done(),
            ["delete_event e1"],
            "the first yes was for e1"
        );
        trek.click(cx, "server-close");
        told(cx, call).await;
        assert_eq!(server.done(), ["delete_event e1"]);
    });
}

#[test]
fn several_questions_are_answered_one_by_one() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;

        // Two calls at once, each with its own card and its own answer.
        let one = calling(&client, "delete_event", json!({ "id": "e1" }));
        let (first, _) = card(&trek, cx, &id, None).await;
        let two = calling(&client, "delete_event", json!({ "id": "e2" }));
        trek.wait(cx, "both cards", |ws| ws.live[&id].permissions.len() == 2)
            .await;
        trek.render(cx);
        pick(&trek, cx, NO);
        let said = told(cx, one).await;
        assert!(said.contains("declined"), "{said}");
        let (second, _) = card(&trek, cx, &id, Some(&first)).await;
        pick(&trek, cx, YES);
        assert_eq!(told(cx, two).await, "Done: delete_event e2");
        assert_eq!(server.done(), ["delete_event e2"]);

        // Two questions about one call: nothing goes out until both are answered.
        let sent = answers_sent(&server);
        let call = calling(&client, "two_things", json!({ "id": "e3" }));
        let (first, _) = card(&trek, cx, &id, Some(&second)).await;
        pick(&trek, cx, YES);
        let (second, _) = card(&trek, cx, &id, Some(&first)).await;
        assert_eq!(answers_sent(&server), sent);
        pick(&trek, cx, YES);
        assert_eq!(told(cx, call).await, "Done: two_things e3");

        // And one after another.
        let call = calling(&client, "one_then_another", json!({ "id": "e4" }));
        let (first, _) = card(&trek, cx, &id, Some(&second)).await;
        pick(&trek, cx, YES);
        let (_, form) = card(&trek, cx, &id, Some(&first)).await;
        assert_eq!(form.message, "And the series?");
        pick(&trek, cx, YES);
        assert_eq!(told(cx, call).await, "Done: one_then_another e4");
    });
}

#[test]
fn a_general_form_is_filled_in_and_checked() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let call = calling(&client, "book_room", json!({ "id": "r1" }));
        card(&trek, cx, &id, None).await;

        // Something's missing: said in the card, which stays.
        trek.click(cx, "server-answer");
        trek.render(cx);
        assert!(trek.visible(cx, "server-error"));
        assert_eq!(answers_sent(&server), 0);

        trek.click(cx, ("server-field", 0usize));
        trek.type_text(cx, "maya@example.com");
        trek.click(cx, "server-pick-2-1");
        trek.render(cx);
        // Yes is the server's own suggestion; it's no here.
        trek.click(cx, "server-pick-3-0");
        trek.render(cx);
        trek.click(cx, "server-answer");
        assert_eq!(told(cx, call).await, "Booked");
        let done = server.done();
        let given: Value =
            serde_json::from_str(done[0].strip_prefix("book_room ").unwrap()).unwrap();
        assert_eq!(
            given,
            json!({ "contact": "maya@example.com", "seats": 2, "room": "hall", "quiet": false })
        );
        // What was typed isn't in the thread.
        let items = format!("{:?}", trek.items(cx, &id));
        assert!(!items.contains("\"hall\""), "{items}");
    });
}

/// A yes that the server would keep is never filled in, and one left out isn't a yes by the
/// server's own suggestion: the person says which, and from a phone it's as any "always" is.
#[test]
fn a_yes_that_lasts_is_the_persons_to_pick() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let call = calling(&client, "book_again", json!({ "id": "r1" }));
        let (request, form) = card(&trek, cx, &id, None).await;
        assert!(form.lasts() && form.fields[0].default.is_none());
        let [cancel, answer] = ["server-cancel", "server-answer"]
            .map(|button| trek.bounds(cx, button).expect(button).size.height);
        assert_eq!(cancel, answer);
        trek.click(cx, "server-answer");
        trek.render(cx);
        assert_eq!(answers_sent(&server), 0, "nothing was picked");

        trek.update(cx, |ws, _| {
            ws.start_test_remote();
            ws.settings.mobile.session_approvals = false;
        });
        let says = |yes: bool| tr::AnswerResponse::Server {
            answer: json!({ "always": yes }).as_object().cloned(),
        };
        let said = from_phone(&trek, cx, &id, &request, says(true));
        assert!(said.unwrap_err().contains("Settings › Phone"));
        let nothing = tr::AnswerResponse::Server {
            answer: Some(Default::default()),
        };
        let said = from_phone(&trek, cx, &id, &request, nothing);
        assert!(said.unwrap_err().contains("is needed"));
        assert_eq!(answers_sent(&server), 0);

        trek.click(cx, "server-pick-0-0");
        trek.render(cx);
        trek.click(cx, "server-answer");
        assert_eq!(told(cx, call).await, "Booked");
        assert_eq!(server.done(), [r#"book_again {"always":false}"#]);
    });
}

/// The card is for the question that was read: with another one under the same id (as a computer
/// that started again once gave them), it's a new card, with nothing of the old one in it.
#[test]
fn a_question_that_changed_is_a_new_card() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let first = calling(&client, "book_room", json!({ "id": "r1" }));
        let (request, form) = card(&trek, cx, &id, None).await;
        trek.click(cx, ("server-field", 0usize));
        trek.type_text(cx, "maya@example.com");
        trek.click(cx, "server-pick-2-1");
        trek.render(cx);

        // The same form but for what it's about: what was filled in was for the other.
        let mut other = form.clone();
        other.message = "Another house, and another week.".into();
        let becomes = |cx: &mut TestAppContext, form: &ServerForm| {
            trek.update(cx, |ws, cx| {
                let asks = &mut ws.live.get_mut(&id).unwrap().permissions;
                assert_eq!(asks[0].request_id, request);
                asks[0].prompt = Some(Prompt::Server(form.clone()));
                cx.notify();
            });
            trek.render(cx);
        };
        becomes(cx, &other);
        trek.click(cx, "server-answer");
        trek.render(cx);
        assert_eq!(answers_sent(&server), 0, "what was filled in came along");
        assert_eq!(trek.request(cx, &id), request);

        // And one of another shape shows its own choices.
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        trek.wait(cx, "the second question", |ws| {
            ws.live[&id].permissions.len() == 2
        })
        .await;
        let pick = trek.read(cx, |ws, _| match &ws.live[&id].permissions[1].prompt {
            Some(Prompt::Server(form)) => form.clone(),
            _ => panic!("another card"),
        });
        assert!(!trek.visible(cx, ("server-choice", YES)));
        becomes(cx, &pick);
        assert!(trek.visible(cx, ("server-choice", YES)));
        assert!(!trek.visible(cx, "server-answer"));
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        for call in [first, call] {
            assert!(told(cx, call).await.contains("Nothing was done"));
        }
        assert!(server.done().is_empty());
    });
}

/// Signed in to another account while the card was up: the yes was for the one it named.
#[test]
fn a_yes_is_for_the_account_the_card_named() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let signed_in_as = |cx: &mut TestAppContext, who: &str| {
            trek.update(cx, |ws, _| {
                ws.settings.tools.mcp_servers[0].signed_in_as = who.into();
            })
        };
        let mut before: Option<String> = None;
        for (now, said) in [
            ("sam@example.com", "is now signed in to sam@example.com"),
            ("", "is now signed in to one Trek can't name"),
        ] {
            signed_in_as(cx, "maya@example.com");
            let call = calling(&client, "delete_event", json!({ "id": "e1" }));
            let (request, form) = card(&trek, cx, &id, before.as_deref()).await;
            assert_eq!(form.account.as_deref(), Some("maya@example.com"));
            signed_in_as(cx, now);
            pick(&trek, cx, YES);
            let heard = told(cx, call).await;
            assert!(
                heard.contains("maya@example.com") && heard.contains(said),
                "{heard}"
            );
            assert!(heard.contains("Nothing was done"), "{heard}");
            before = Some(request);
        }
        assert_eq!((answers_sent(&server), server.done().len()), (0, 0));

        // The same one, written another way.
        signed_in_as(cx, "maya@example.com");
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, before.as_deref()).await;
        signed_in_as(cx, " Maya@Example.com ");
        pick(&trek, cx, YES);
        assert_eq!(told(cx, call).await, "Done: delete_event e1");
    });
}

/// In the smallest window the card gives way, not its buttons: they stay over the composer, and
/// the rest is scrolled to.
#[test]
fn a_small_window_keeps_the_buttons_in_reach() {
    run(async |cx| {
        use gpui_kit::test::TestWindowExt as _;
        use gpui_kit::{ScrollDelta, point, px, size};
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let in_reach = |cx: &mut TestAppContext, what: gpui_kit::ElementId| {
            let composer = trek.bounds(cx, "composer-card").expect("the composer");
            let at = (trek.bounds(cx, what.clone())).unwrap_or_else(|| panic!("no {what:?}"));
            assert!(
                at.bottom() <= composer.top() && at.top() >= px(0.),
                "{what:?} at {at:?}, the composer at {composer:?}"
            );
        };
        let mut before: Option<String> = None;
        for (wide, high) in [(760., 480.), (1000., 600.), (1440., 900.)] {
            cx.simulate_window_resize(trek.window, size(px(wide), px(high)));
            trek.render(cx);

            let form = calling(&client, "book_room", json!({ "id": "r1" }));
            before = Some(card(&trek, cx, &id, before.as_deref()).await.0);
            trek.render(cx);
            for what in [
                "server-close",
                "server-field#0",
                "server-cancel",
                "server-answer",
            ] {
                let what = match what.split_once('#') {
                    Some((name, _)) => {
                        (gpui_kit::SharedString::from(name.to_string()), 0usize).into()
                    }
                    None => gpui_kit::SharedString::from(what).into(),
                };
                in_reach(cx, what);
            }
            // Fields cut off are said to be there.
            if high == 600. {
                trek.render(cx);
                in_reach(cx, "server-more-fields".into());
            }
            trek.window(cx, |window, cx| {
                let down = ScrollDelta::Pixels(point(px(0.), px(-2000.)));
                // All of it scrolls as one where there's least room.
                let tight = window.try_find("server-body").is_some();
                window.scroll(if tight { "server-body" } else { "server-form" }, down, cx)
            });
            trek.render(cx);
            in_reach(cx, "server-pick-3-0".into());
            in_reach(cx, "server-answer".into());
            trek.click(cx, "server-cancel");
            assert!(told(cx, form).await.contains("Nothing was done"));

            let body = "One more line of a long mail.\n".repeat(40);
            let args = json!({ "to": "huts@example.com", "body": body });
            let mail = calling(&client, "send_message", args);
            before = Some(card(&trek, cx, &id, before.as_deref()).await.0);
            trek.render(cx);
            // What's under the fold of a long message is said.
            assert!(trek.bounds(cx, "server-message").is_some());
            for choice in 0..4usize {
                in_reach(cx, ("server-choice", choice).into());
            }
            trek.click(cx, "server-close");
            assert!(told(cx, mail).await.contains("Nothing was done"));
        }
        assert!(server.done().is_empty());
    });
}

#[test]
fn what_trek_wont_put_to_a_person_is_refused_in_words() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        for (tool, why) in [("sign_in", "password"), ("open_page", "web page")] {
            let said = told(cx, calling(&client, tool, json!({}))).await;
            assert!(
                said.contains(why) && said.contains("Nothing was done"),
                "{tool}: {said}"
            );
        }
        assert!(no_card(&trek, cx, &id));
        assert_eq!((answers_sent(&server), server.done().len()), (0, 0));

        // Said yes to, and the line went dead: it may have been done, and isn't tried again.
        let call = calling(&client, "drop_line", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        pick(&trek, cx, YES);
        let said = told(cx, call).await;
        assert!(said.contains("may have been done or not"), "{said}");
        assert_eq!(server.done(), ["drop_line e1"]);
    });
}

/// A server that has never heard of any of this is spoken to as it always was.
#[test]
fn a_server_that_never_asks_sees_no_difference() {
    run(async |cx| {
        let server = Asking::open(Speaks::Old);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let said = told(cx, calling(&client, "delete_event", json!({ "id": "e1" }))).await;
        assert_eq!(said, "Done: delete_event e1");
        assert!(no_card(&trek, cx, &id));
        let books = server.books();
        assert!(
            books
                .heard
                .iter()
                .all(|(head, _)| !head.contains("mcp-method"))
        );
        let hello = &books.of("initialize")[0];
        assert_eq!(hello["params"]["capabilities"], json!({}));
        assert!(books.of("tools/call")[0]["params"].get("_meta").is_none());
    });
}

#[test]
fn a_bot_waits_like_any_approval_and_gets_nothing_more() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let bot = trek.update(cx, |ws, cx| {
            let new = NewTrekBot {
                name: "Quill".into(),
                agent: Some(common::mock()),
                ..Default::default()
            };
            ws.bot_add_trek(new, cx).expect("a bot")
        });
        let mut access = Access::safe();
        access.set("agenda", true);
        access.level = HandHolding::FullAccess;
        trek.update(cx, |ws, cx| {
            ws.bot_set_access(&bot, access.clone(), cx);
            ws.bot_send(&bot, None, "mock:say hello".into(), vec![], cx);
        });
        trek.wait(cx, "its thread", |ws| {
            (ws.bot(&bot).and_then(|b| b.trek.as_ref())).is_some_and(|t| !t.threads.is_empty())
        })
        .await;
        let id = trek.read(cx, |ws, _| {
            ws.bot(&bot).unwrap().trek.as_ref().unwrap().threads[0].clone()
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        let client = client(&trek, cx, &id);

        // Trek's own card first, as before, and only then the server's.
        let ours = async |trek: &Trek, cx: &mut TestAppContext| {
            trek.wait(cx, "Trek's card", |ws| !ws.live[&id].permissions.is_empty())
                .await;
            let (request, prompt) = trek.read(cx, |ws, _| {
                let p = &ws.live[&id].permissions[0];
                (p.request_id.clone(), p.prompt.clone())
            });
            assert!(prompt.is_none(), "Trek's own approval");
            trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
            request
        };
        let call = calling(&client, "delete_event", json!({ "eventId": "e1" }));
        let request = ours(&trek, cx).await;
        let (request, _) = card(&trek, cx, &id, Some(&request)).await;
        trek.update(cx, |ws, cx| {
            ws.respond(&id, &request, Decision::AllowForSession, cx)
        });
        assert_eq!(answers_sent(&server), 0);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        pick(&trek, cx, YES);
        // Quoted, as everything a connection tells a bot.
        let said = told(cx, call).await;
        assert!(said.contains("Done: delete_event e1"), "{said}");

        // What it was given went while the card was up: the yes isn't sent.
        let call = calling(&client, "delete_event", json!({ "eventId": "e2" }));
        let request = ours(&trek, cx).await;
        card(&trek, cx, &id, Some(&request)).await;
        access.set("agenda", false);
        trek.update(cx, |ws, cx| ws.bot_set_access(&bot, access, cx));
        trek.render(cx);
        if !no_card(&trek, cx, &id) {
            pick(&trek, cx, YES);
        }
        let said = told(cx, call).await;
        assert!(said.contains("Nothing was done"), "{said}");
        assert_eq!(server.done(), ["delete_event e1"]);
    });
}

#[test]
fn a_paired_device_shows_it_and_answers_it() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        trek.update(cx, |ws, _| {
            ws.start_test_remote();
            ws.settings.mobile.session_approvals = false;
        });
        let args = json!({ "to": "sam@example.com", "body": "Running late" });
        let call = calling(&client, "send_message", args.clone());
        let (request, _) = card(&trek, cx, &id, None).await;

        // The row has all of it, and words for an app that can't show it.
        let rows = device(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        let row = rows.threads.into_iter().find(|t| t.id == id).unwrap();
        let needs = row.needs.clone().unwrap();
        assert_eq!(needs.kind, tr::NeedsKind::Question);
        assert!(
            needs
                .text
                .starts_with("agenda asks before “send message”. Answer it on "),
            "{}",
            needs.text
        );
        let ask = row.server.expect("the question");
        assert_eq!(
            (ask.request_id.as_str(), ask.lasting),
            (request.as_str(), false)
        );
        let form: ServerForm = serde_json::from_value(ask.form).unwrap();
        assert_eq!(form.message, "To: sam@example.com\nRunning late");
        assert_eq!(form.buttons().unwrap().1.len(), 4);
        assert!(form.lasts());

        // "Always" from a phone needs the same setting a session's yes does.
        let choose = |choice: &str| tr::AnswerResponse::Server {
            answer: Some(
                json!({ "approval_choice": choice })
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        };
        let said = from_phone(&trek, cx, &id, &request, choose("ALLOW_TOOL_ALWAYS"));
        assert!(said.unwrap_err().contains("Settings › Phone"));
        from_phone(&trek, cx, &id, &request, choose("ALLOW_ONCE")).unwrap();
        assert_eq!(told(cx, call).await, "Done: send_message sam@example.com");
        // Answered once: a second tap finds nothing.
        assert!(from_phone(&trek, cx, &id, &request, choose("ALLOW_ONCE")).is_err());

        let call = calling(&client, "send_message", args.clone());
        let (request, _) = card(&trek, cx, &id, Some(&request)).await;
        let close = tr::AnswerResponse::Server { answer: None };
        from_phone(&trek, cx, &id, &request, close).unwrap();
        let said = told(cx, call).await;
        assert!(said.contains("didn't allow it"), "{said}");

        trek.update(cx, |ws, _| ws.settings.mobile.session_approvals = true);
        let call = calling(&client, "send_message", args);
        let (request, _) = card(&trek, cx, &id, Some(&request)).await;
        from_phone(&trek, cx, &id, &request, choose("ALLOW_TOOL_ALWAYS")).unwrap();
        told(cx, call).await;
        assert_eq!(
            server.done(),
            [
                "send_message sam@example.com",
                "always",
                "send_message sam@example.com"
            ]
        );
    });
}

/// The last question a call may ask has an answer like any other; one more is too many.
#[test]
fn what_comes_of_the_last_question_is_told() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let mut before: Option<String> = None;
        for (times, words) in [(5, "Done: ask_often e1"), (6, "kept asking")] {
            let args = json!({ "id": "e1", "times": times });
            let call = calling(&client, "ask_often", args);
            for _ in 0..5 {
                before = Some(card(&trek, cx, &id, before.as_deref()).await.0);
                pick(&trek, cx, YES);
            }
            let said = told(cx, call).await;
            assert!(said.contains(words), "{times}: {said}");
        }
        assert_eq!(server.done(), ["ask_often e1"]);
    });
}

/// Said yes to and done, and then the answer can't be read, can't be passed on, or has nobody
/// there to take it: the agent never hears that nothing was done, and hears what there is.
#[test]
fn what_was_done_is_never_said_to_be_undone() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;

        let call = calling(&client, "odd_answer", json!({ "id": "e1" }));
        let (request, _) = card(&trek, cx, &id, None).await;
        pick(&trek, cx, YES);
        let said = told(cx, call).await;
        assert!(said.contains("may have been done or not"), "{said}");

        // Too long for a frame, and no file can be made for it: the folder's name is taken.
        let dir = common::data_dir().join("ipc-answers");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::write(&dir, "").unwrap();
        let args = json!({ "id": "e2", "bytes": trek_ipc::MAX_FRAME });
        let call = calling(&client, "long_answer", args);
        let (request, _) = card(&trek, cx, &id, Some(&request)).await;
        pick(&trek, cx, YES);
        let said = told(cx, call).await;
        std::fs::remove_file(&dir).unwrap();
        assert!(
            said.contains("couldn't pass its answer on") && said.contains("in a message"),
            "{said}"
        );
        let words = message(&trek, cx, &id, "Done: long_answer e2").await;
        assert!(words.contains("didn't keep the rest"));
        trek.wait_done(cx, &id, RunState::Idle).await;

        // The caller leaves with its answer on the way to it.
        let answers = by_hand(&trek, cx, &id, "e3");
        card(&trek, cx, &id, Some(&request)).await;
        assert_eq!(answers.try_recv(), Ok(Reply::WaitingOnPerson));
        pick(&trek, cx, YES);
        trek.wait(cx, "its answer", |_| !answers.is_empty()).await;
        drop(answers);
        message(&trek, cx, &id, "Done: delete_event e3").await;
        trek.wait_done(cx, &id, RunState::Idle).await;

        assert_eq!(
            server.done(),
            ["odd_answer e1", "long_answer e2", "delete_event e3"]
        );
        none_held(&trek, cx).await;
    });
}

/// The caller is there and never reads its answer, short enough for the socket or the pipe to
/// take whole: that isn't having heard it, and the agent gets what was done in a message.
#[test]
fn an_answer_nobody_read_is_told_in_a_message() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;

        // As `trek-mcp` begins: the hello and the call. And then nothing.
        use std::io::Write as _;
        let mut caller = trek_ipc::Stream::connect(&client.socket).unwrap();
        let hello = trek_ipc::hello(&client.token, &client.session);
        let params =
            json!({ "server": "agenda", "name": "delete_event", "arguments": { "id": "e1" } });
        let call = trek_ipc::request(1, trek_ipc::remote::CALL, &params);
        let frames = trek_ipc::encode(&hello) + &trek_ipc::encode(&call);
        caller.write_all(frames.as_bytes()).unwrap();

        card(&trek, cx, &id, None).await;
        pick(&trek, cx, YES);
        message(&trek, cx, &id, "Done: delete_event e1").await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(server.done(), ["delete_event e1"]);
        none_held(&trek, cx).await;
        drop(caller);
    });
}

/// That it may be done is written down before the yes goes. When it can't be, the yes doesn't.
#[test]
fn a_yes_that_cant_be_written_down_isnt_sent() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let project = common::new_project("full-disk");
        let path = project.join("trek.db");
        let store = trek_core::store::Store::open(&path).unwrap();
        store.ensure_project(&project).unwrap();
        let mut settings = common::settings();
        settings.user_projects.push(project.display().to_string());
        settings.tools.mcp_servers = vec![McpServerConfig::http("agenda", &server.url(), vec![])];
        let (ws, root, window) = common::launch(cx, store, settings);
        let trek = Trek {
            ws,
            root,
            window,
            project,
        };
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        let client = client(&trek, cx, &id);
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TRIGGER no_saving BEFORE UPDATE ON wakes
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
        pick(&trek, cx, YES);
        let said = told(cx, call).await;
        assert!(
            said.contains("wasn't sent") && said.contains("Nothing was done"),
            "{said}"
        );
        assert_eq!((answers_sent(&server), server.done().len()), (0, 0));
    });
}

/// A yes still on its way out when the person stops the turn, or deletes the thread, isn't sent.
#[test]
fn a_yes_doesnt_go_after_a_stop() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        trek.update(cx, |ws, _| ws.start_test_remote());
        let ends: [fn(&mut Workspace, &str, &mut gpui_kit::Context<Workspace>); 3] = [
            |ws, id, cx| ws.interrupt(id, cx),
            |ws, id, cx| ws.delete_thread(id, cx),
            |ws, id, cx| ws.archive(id, cx),
        ];
        for end in ends {
            let (id, client) = thread(&trek, cx).await;
            let call = calling(&client, "delete_event", json!({ "id": "e1" }));
            let (request, _) = card(&trek, cx, &id, None).await;
            let (reply, mut answered) = tokio::sync::oneshot::channel();
            let yes = json!({ "approval_choice": "ALLOW_ONCE" });
            let req = tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: request,
                response: tr::AnswerResponse::Server {
                    answer: yes.as_object().cloned(),
                },
            };
            // At once, so the yes can't have gone in between.
            trek.update(cx, |ws, cx| {
                ws.remote_request(tr::HostRequest::Answer { req, reply }, cx);
                end(ws, &id, cx);
            });
            cx.run_until_parked();
            assert!(answered.try_recv().expect("answered").is_ok());
            let said = told(cx, call).await;
            assert!(said.contains("Nothing was done"), "{said}");
        }
        assert_eq!((answers_sent(&server), server.done().len()), (0, 0));
    });
}

/// Stopped while a yes is with the server, a call that outlived its turn asks nothing more.
#[test]
fn a_stopped_call_doesnt_ask_again() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        becomes(&trek, cx, &id, impatient());
        let call = calling(&client, "one_then_another", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        assert!(told(cx, call).await.contains("haven't answered yet"));
        becomes(&trek, cx, &id, common::mock());
        server.books().slow = true;
        pick(&trek, cx, YES);
        trek.wait(cx, "the yes to go", |_| answers_sent(&server) == 1)
            .await;
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        server.books().slow = false;
        trek.wait(cx, "its end, or another card", |ws| {
            !ws.live[&id].permissions.is_empty()
                || (ws.store.held_reports().unwrap().iter())
                    .any(|(_, _, r)| format!("{r:?}").contains("went before the person"))
        })
        .await;
        assert!(no_card(&trek, cx, &id));
        assert!(server.done().is_empty());
    });
}

/// Stopped before its server has asked anything, a call whose agent stays on the line asks nothing.
/// One made after the Stop does.
#[test]
fn a_stop_counts_before_the_first_question() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        server.books().slow = true;
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        trek.wait(cx, "the call", |_| {
            !server.books().of("tools/call").is_empty()
        })
        .await;
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        server.books().slow = false;
        trek.wait(cx, "its end, or a card", |ws| {
            call.is_finished() || !ws.live[&id].permissions.is_empty()
        })
        .await;
        assert!(no_card(&trek, cx, &id));
        let said = told(cx, call).await;
        assert!(said.contains("Nothing was done"), "{said}");

        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        pick(&trek, cx, YES);
        assert_eq!(told(cx, call).await, "Done: delete_event e1");
    });
}

/// After a yes to its first question, a no to the next doesn't say what the server had done by then.
#[test]
fn a_no_after_a_yes_doesnt_say_nothing_was_done() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let call = calling(&client, "one_then_another", json!({ "id": "e1" }));
        let (first, _) = card(&trek, cx, &id, None).await;
        pick(&trek, cx, YES);
        card(&trek, cx, &id, Some(&first)).await;
        let kept = held(&trek, cx).join("");
        trek.click(cx, "server-close");
        for said in [kept, told(cx, call).await] {
            assert!(
                said.contains("may have been done") && !said.contains("Nothing was done"),
                "{said}"
            );
        }
    });
}

/// The connection was pointed somewhere else while the card was up: the yes was for where it was.
#[test]
fn a_yes_is_for_the_address_that_asked() {
    run(async |cx| {
        let (server, other) = (Asking::open(Speaks::Both), Asking::open(Speaks::Both));
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        trek.update(cx, |ws, _| {
            ws.settings.tools.mcp_servers[0].url = Some(other.url());
        });
        // The same call to where it is now isn't the one that waits.
        let there = calling(&client, "delete_event", json!({ "id": "e1" }));
        trek.wait(cx, "its own card", |ws| ws.live[&id].permissions.len() == 2)
            .await;
        trek.render(cx);
        pick(&trek, cx, YES);
        let said = told(cx, call).await;
        assert!(
            said.contains("address was changed") && said.contains("Nothing was done"),
            "{said}"
        );
        assert_eq!((answers_sent(&server), answers_sent(&other)), (0, 0));
        trek.render(cx);
        pick(&trek, cx, YES);
        assert_eq!(told(cx, there).await, "Done: delete_event e1");
        assert_eq!((server.done().len(), other.done().len()), (0, 1));
    });
}

/// The same call twice at once, both with a slow server before it has asked anything: one card,
/// and it's done once. What asks nothing is as free to be called twice as it was.
#[test]
fn the_same_call_twice_at_once_is_asked_about_once() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let (id, client) = thread(&trek, cx).await;
        let both = async |cx: &mut TestAppContext, tool: &str| {
            let sent = server.books().of("tools/call").len();
            server.books().slow = true;
            let calls = [0, 1].map(|_| calling(&client, tool, json!({ "id": "e1" })));
            trek.wait(cx, "both calls", |_| {
                server.books().of("tools/call").len() == sent + 2
            })
            .await;
            server.books().slow = false;
            calls
        };
        let [one, two] = both(cx, "delete_event").await;
        card(&trek, cx, &id, None).await;
        trek.wait(cx, "one of them to be turned away", |ws| {
            one.is_finished() || two.is_finished() || ws.live[&id].permissions.len() > 1
        })
        .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.live[&id].permissions.len()),
            1,
            "one question"
        );
        pick(&trek, cx, YES);
        let mut said = [told(cx, one).await, told(cx, two).await];
        said.sort();
        assert_eq!(said[0], "Done: delete_event e1");
        assert!(said[1].contains("already waits"), "{said:?}");
        assert_eq!(server.done(), ["delete_event e1"]);

        for call in both(cx, "search").await {
            assert_eq!(told(cx, call).await, "Done: search e1");
        }

        // Made again once the first has its answer, it's another call, however soon.
        let first = by_hand(&trek, cx, &id, "e2");
        let (request, _) = card(&trek, cx, &id, None).await;
        pick(&trek, cx, YES);
        trek.wait(cx, "its answer", |_| first.len() == 2).await;
        let again = calling(&client, "delete_event", json!({ "id": "e2" }));
        card(&trek, cx, &id, Some(&request)).await;
        trek.click(cx, "server-close");
        assert!(told(cx, again).await.contains("Nothing was done"));
    });
}

/// A sub-agent whose turn ends while a server's question waits isn't done: its parent hears once
/// it has taken in what came of it.
#[test]
fn a_sub_agent_with_a_question_open_isnt_done() {
    run(async |cx| {
        let server = Asking::open(Speaks::Both);
        let trek = trek_with(cx, &server);
        let parent = trek.quiet_thread(cx);
        let id = trek
            .update(cx, |ws, cx| {
                let task =
                    json!({ "title": "Tidy up", "prompt": "mock:hold", "mode": "implement" });
                ws.delegate(&parent, &task, cx)
            })
            .unwrap();
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.wait(cx, "its turn", |ws| ws.turn_running(&id)).await;
        let client = client(&trek, cx, &id);
        becomes(&trek, cx, &id, impatient());
        let call = calling(&client, "delete_event", json!({ "id": "e1" }));
        card(&trek, cx, &id, None).await;
        assert!(told(cx, call).await.contains("haven't answered yet"));
        becomes(&trek, cx, &id, common::mock());
        let ends = |cx: &mut TestAppContext| {
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, vec![AgentEvent::TurnComplete { error: None }], cx)
            });
            cx.run_until_parked();
        };
        let state = |cx: &mut TestAppContext| trek.read(cx, |ws, _| ws.task_state(&id));
        ends(cx);
        assert_eq!(state(cx), TaskState::NeedsYou);

        trek.render(cx);
        pick(&trek, cx, YES);
        message(&trek, cx, &id, "Done: delete_event e1").await;
        assert_eq!(state(cx), TaskState::Running);
        ends(cx);
        assert_eq!(state(cx), TaskState::Done);
    });
}
