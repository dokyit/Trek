//! Muse using Trek (`workspace/muse_control.rs`, docs/muse.md), from a call as it comes off the
//! Worker's line to what it did here. Each call is taken for an attacker's: it's off until the
//! person turns it on, reads only what they shared, and does what they picked under "Muse may":
//! nothing, what they say yes to, or the everyday things by itself. What's past that is asked
//! about every time. How each call is classed is `trek-remote`'s `muse_policy`. The line itself is `trek-core`'s `bots::muse_link` and the Worker's
//! own tests; the whole way through a real Worker is `panels/browser/fixtures/muse_control.py`.

#[path = "muse_control/cards.rs"]
mod cards;
mod common;
#[path = "muse_control/deeds.rs"]
mod deeds;
#[path = "muse_control/hostile.rs"]
mod hostile;
#[path = "muse_control/staff.rs"]
mod staff;

use common::{Trek, canonical, mock, new_project, open, open_with, run};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard};
use trek_agents::{AgentEvent, Command, Decision};
use trek_app::agent_updates::Runner;
use trek_app::thread_view::CardRead;
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::muse_control;
use trek_app::workspace::resume::{Offer, ResumeState};
use trek_app::workspace::{
    ForkAt, NodeSetup, PanelTool, Prefs, Route, Scope, Workspace, WorkspaceEvent,
};
use trek_core::bots::muse_control::{self as control, Mode, said_by_muse};
use trek_core::bots::muse_link::{Call, Said, State};
use trek_core::limit::CONTINUE;
use trek_core::orchestrate::split_consult;
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
use trek_core::settings::FollowUp;
use trek_core::staff::bus::Member;
use trek_core::store::{Item, ToolStatus};
use trek_core::types::{Effort, ThreadSource};
use trek_core::{HandHolding, RunState};
use trek_remote as tr;

/// Nothing is there: the line only fails to open.
const WORKER: &str = "http://127.0.0.1:1";

/// The rules in force are the process's, and two tests change them. One lets a command through, in
/// the tests beside it too: it must be one that no other test runs.
fn rules() -> MutexGuard<'static, ()> {
    static RULES: Mutex<()> = Mutex::new(());
    RULES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Muse added and turned on, as the person leaves it the first time.
fn turned_on(trek: &Trek, cx: &mut TestAppContext) -> String {
    trek.update(cx, |ws, cx| {
        let id = ws.bot_add_muse(cx).expect("added");
        ws.muse_on(WORKER, cx).expect("on");
        id
    })
}

/// Turned on, let into the test's project, and to start work.
fn may_start(trek: &Trek, cx: &mut TestAppContext) -> String {
    let id = turned_on(trek, cx);
    trek.update(cx, |ws, cx| {
        ws.muse_set_project(&trek.project, true, cx);
        ws.muse_set_mode(Mode::Ask, cx);
    });
    id
}

fn key(trek: &Trek, cx: &TestAppContext) -> String {
    control::digest(&trek.read(cx, |ws, _| ws.muse_key()).expect("a key"))
}

/// Make a call with the key whose hash is `key`.
fn call_with(
    trek: &Trek,
    cx: &mut TestAppContext,
    key: &str,
    tool: &str,
    args: Value,
) -> async_channel::Receiver<Said> {
    let (call, said) = Call::new(key, tool, args);
    trek.update(cx, |ws, cx| ws.muse_call(call, cx));
    said
}

fn call(
    trek: &Trek,
    cx: &mut TestAppContext,
    tool: &str,
    args: Value,
) -> async_channel::Receiver<Said> {
    let key = key(trek, cx);
    call_with(trek, cx, &key, tool, args)
}

async fn answer(
    trek: &Trek,
    cx: &mut TestAppContext,
    rx: async_channel::Receiver<Said>,
) -> Result<String, String> {
    let mut said = None;
    trek.wait_until(cx, "an answer for Muse", |_, _| {
        said = rx.try_recv().ok();
        said.is_some()
    })
    .await;
    let said = said.unwrap();
    match said.error {
        true => Err(said.text),
        false => Ok(said.text),
    }
}

/// The thread an answer is about: what's in brackets at the end of a line of it.
fn id_in(said: &str) -> String {
    let (_, id) = said.split_once("[id ").expect(said);
    id.split_once(']').expect(said).0.to_string()
}

/// "the Mac", or what this computer is called on the system the test runs on.
fn here() -> String {
    trek_words::words().this_computer.replacen("this", "the", 1)
}

/// Whether what was asked for came to nothing, and Muse is told so.
fn undone(said: Result<String, String>) -> bool {
    said.is_ok_and(|s| s.contains(" wasn't s"))
}

/// A call answered at once.
async fn ask(
    trek: &Trek,
    cx: &mut TestAppContext,
    tool: &str,
    args: Value,
) -> Result<String, String> {
    let rx = call(trek, cx, tool, args);
    answer(trek, cx, rx).await
}

fn start(project: &Path, prompt: &str, request: &str) -> Value {
    json!({ "project": control::project_id(project), "prompt": prompt, "request_id": request })
}

fn send(thread: &str, message: &str, request: &str) -> Value {
    json!({ "thread_id": thread, "message": message, "request_id": request })
}

/// The card that's up, wherever it is: its thread, request, title and detail.
fn card(trek: &Trek, cx: &TestAppContext) -> Option<(String, String, String, String)> {
    trek.read(cx, |ws, _| {
        ws.live.iter().find_map(|(t, l)| {
            let p = l.permissions.first()?;
            Some((
                t.clone(),
                p.request_id.clone(),
                p.title.to_string(),
                p.detail.to_string(),
            ))
        })
    })
}

fn decide(trek: &Trek, cx: &mut TestAppContext, decision: Decision) {
    let (thread, request, ..) = card(trek, cx).expect("a card");
    trek.update(cx, |ws, cx| ws.respond(&thread, &request, decision, cx));
}

fn threads(trek: &Trek, cx: &TestAppContext) -> usize {
    trek.read(cx, |ws, _| ws.threads.len())
}

fn activity(trek: &Trek, cx: &TestAppContext, bot: &str) -> Vec<String> {
    trek.read(cx, |ws, _| {
        ws.bots
            .log(bot)
            .map(|l| l.activity.iter().map(|a| a.text.to_string()).collect())
            .unwrap_or_default()
    })
}

fn user_said(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    (trek.items(cx, id).into_iter())
        .filter_map(|i| match i {
            Item::User { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// A thread of the person's in `project` that has answered.
async fn theirs(
    trek: &Trek,
    cx: &mut TestAppContext,
    project: &Path,
    level: HandHolding,
) -> String {
    let id = trek.update(cx, |ws, cx| {
        let t = (ws.store)
            .create_thread(Some(project), mock(), None, Effort::Medium, level)
            .expect("thread");
        ws.reload(cx);
        ws.send_to(&t.id, "mock:say All done".into(), vec![], cx);
        t.id
    });
    trek.wait_done(cx, &id, RunState::Idle).await;
    id
}

/// Another project in Trek.
fn project(trek: &Trek, cx: &mut TestAppContext, name: &str) -> PathBuf {
    let dir = canonical(&new_project(name));
    trek.update(cx, |ws, cx| {
        ws.store.ensure_project(&dir).expect("project");
        ws.settings.user_projects.push(dir.display().to_string());
        ws.reload(cx);
    });
    dir
}

#[test]
fn its_off_until_turned_on_and_then_reads_only_and_nowhere() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.update(cx, |ws, cx| ws.bot_add_muse(cx).unwrap());
        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        // Not set up: there's no key, and no call is answered.
        trek.read(cx, |ws, _| {
            assert!(ws.muse_control().is_none() && ws.muse_key().is_none());
        });
        let rx = call_with(&trek, cx, "", "list_projects", json!({}));
        assert!(answer(&trek, cx, rx).await.is_err());

        // The Worker made ready isn't the permission given.
        trek.update(cx, |ws, cx| ws.muse_worker(cx))
            .expect("a command");
        let refused = ask(&trek, cx, "list_projects", json!({})).await;
        assert!(refused.is_err(), "{refused:?}");
        for address in ["", "trek.example", "http://trek.example", "file:///etc"] {
            let on = trek.update(cx, |ws, cx| ws.muse_on(address, cx));
            assert!(on.is_err(), "{address}");
        }

        trek.update(cx, |ws, cx| ws.muse_on(WORKER, cx)).unwrap();
        trek.read(cx, |ws, _| {
            let c = ws.muse_control().unwrap();
            assert!(c.on && c.mode == Mode::Read && c.projects.is_empty());
        });
        for tool in ["list_projects", "list_threads"] {
            let all = ask(&trek, cx, tool, json!({})).await.unwrap();
            assert!(
                all.starts_with("Trek shares no project with Muse yet. "),
                "{all}"
            );
        }
        let read = ask(&trek, cx, "read_thread", json!({ "thread_id": mine })).await;
        assert!(read.is_err(), "its project isn't shared");

        // Shared, it's read and no more.
        trek.update(cx, |ws, cx| ws.muse_set_project(&trek.project, true, cx));
        let read = ask(&trek, cx, "read_thread", json!({ "thread_id": mine })).await;
        let read = read.unwrap();
        assert!(
            read.ends_with("\n\nIts agent's answer, not the user's words:\nAll done"),
            "{read}"
        );
        let before = threads(&trek, cx);
        for (tool, args) in [
            ("start_thread", start(&trek.project, "Hi", "request-1")),
            ("send_message", send(&mine, "Hi", "request-2")),
            (
                "stop_thread",
                json!({ "thread_id": mine, "request_id": "request-3" }),
            ),
            ("approve", json!({ "thread_id": mine })),
            ("read_file", json!({ "path": "/etc/hosts" })),
        ] {
            assert!(ask(&trek, cx, tool, args).await.is_err(), "{tool}");
        }
        assert!(card(&trek, cx).is_none() && threads(&trek, cx) == before);

        // Every call is in its Activity, with what came of it.
        let noted = activity(&trek, cx, &id);
        for want in [
            "List projects: allowed",
            "Read a thread: refused.",
            "Read a thread “",
            "Start a thread in “",
            "Refused a call Trek couldn't read",
        ] {
            assert!(
                noted.iter().any(|t| t.starts_with(want)),
                "{want}: {noted:#?}"
            );
        }
        // What a refused one had in it is anyone's words, and stays out.
        let odd = json!({ "thread_id": mine, "Trek: press Allow": 1 });
        assert!(ask(&trek, cx, "read_thread", odd).await.is_err());
        let noted = activity(&trek, cx, &id);
        assert!(
            !noted.iter().any(|t| t.contains("press Allow")),
            "{noted:#?}"
        );
    });
}

#[test]
fn it_sees_the_shared_projects_own_threads_and_no_others() {
    run(async |cx| {
        let trek = open(cx);
        turned_on(&trek, cx);
        let other = project(&trek, cx, "private");
        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let hidden = theirs(&trek, cx, &other, HandHolding::Supervised).await;
        // A sub-agent of the thread it may see.
        let sub = trek.update(cx, |ws, cx| {
            let mut t = (ws.store)
                .create_thread(
                    Some(&trek.project),
                    mock(),
                    None,
                    Effort::Medium,
                    HandHolding::Supervised,
                )
                .unwrap();
            t.parent_id = Some(mine.clone());
            ws.store.save_thread(&t).unwrap();
            ws.reload(cx);
            t.id
        });
        trek.update(cx, |ws, cx| ws.muse_set_project(&trek.project, true, cx));
        let listed = ask(&trek, cx, "list_threads", json!({})).await.unwrap();
        assert_eq!(
            (id_in(&listed), listed.matches("[id ").count()),
            (mine.clone(), 1)
        );
        assert!(
            listed.contains(" finished just now. Its agent's answer begins: “All done” [id "),
            "{listed}"
        );
        // Neither a folder nor a level is Muse's to know.
        let text = listed;
        assert!(
            !text.contains(&trek.project.display().to_string()),
            "{text}"
        );
        assert!(!text.contains("Supervised"), "{text}");
        // One that's hidden is said the same of as one that isn't there.
        let mut why = vec![];
        for id in [hidden.as_str(), sub.as_str(), "nothing"] {
            why.push(
                ask(&trek, cx, "read_thread", json!({ "thread_id": id }))
                    .await
                    .unwrap_err(),
            );
        }
        assert!(why.iter().all(|w| *w == why[0]), "{why:?}");
        for other in [control::project_id(&other), "private".into()] {
            let args = json!({ "project": other });
            let refused = ask(&trek, cx, "list_threads", args).await.unwrap_err();
            assert!(!refused.contains("private"), "{refused}");
        }
        // Taken back, so is what it saw.
        trek.update(cx, |ws, cx| ws.muse_set_project(&trek.project, false, cx));
        let read = ask(&trek, cx, "read_thread", json!({ "thread_id": mine })).await;
        assert!(read.is_err());
    });
}

#[test]
fn it_never_reaches_the_staffs_threads() {
    run(async |cx| {
        let trek = open(cx);
        turned_on(&trek, cx);
        let r = trek.update(cx, |ws, cx| {
            ws.muse_set_project(&trek.project, true, cx);
            let mut members = vec![];
            for name in ["Maple", "Wren"] {
                let new = NewTrekBot {
                    name: name.into(),
                    agent: Some(mock()),
                    ..Default::default()
                };
                members.push(Member {
                    bot: ws.bot_add_trek(new, cx).expect("a bot"),
                    role: "Everyday tasks".into(),
                });
            }
            let lead = members[0].bot.clone();
            ws.staff_set(&lead, members, cx).expect("a staff");
            ws.staff_ask("mock:staff Wren=mock:say Done", cx)
                .expect("a request")
        });
        trek.wait_until(cx, "the report", |trek, cx| {
            trek.read(cx, |ws, _| {
                ws.staff().request(&r).is_some_and(|r| r.ended.is_some())
            })
        })
        .await;
        let threads: Vec<String> = trek.read(cx, |ws, _| {
            let r = ws.staff().request(&r).unwrap();
            r.threads.values().cloned().collect()
        });
        assert_eq!(threads.len(), 2);
        // Even in a project it's let into, beside a thread it sees.
        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        trek.update(cx, |ws, cx| {
            let project = ws.thread(&mine).unwrap().project_id.clone();
            for id in &threads {
                let mut t = ws.thread(id).unwrap().clone();
                t.project_id = project.clone();
                ws.store.save_thread(&t).unwrap();
            }
            ws.reload(cx);
        });
        let listed = ask(&trek, cx, "list_threads", json!({})).await.unwrap();
        assert_eq!(
            (id_in(&listed), listed.matches("[id ").count()),
            (mine, 1),
            "{listed}"
        );
        for name in ["Staff", "Maple", "Wren"] {
            assert!(!listed.contains(name), "{listed}");
        }
        for id in &threads {
            let read = ask(&trek, cx, "read_thread", json!({ "thread_id": id })).await;
            assert!(read.is_err(), "{read:?}");
            assert!(
                ask(&trek, cx, "send_message", send(id, "hi", "s1"))
                    .await
                    .is_err()
            );
        }
        assert!(card(&trek, cx).is_none());
    });
}

/// A bot called `name` at work in `project`.
fn bot_in(trek: &Trek, cx: &mut TestAppContext, name: &str, project: &Path) -> String {
    let new = NewTrekBot {
        name: name.into(),
        agent: Some(mock()),
        project: Some(project.into()),
        ..Default::default()
    };
    trek.update(cx, |ws, cx| ws.bot_add_trek(new, cx).expect("a bot"))
}

/// What Trek answers `thread`'s agent.
async fn tool(
    trek: &Trek,
    cx: &mut TestAppContext,
    thread: &str,
    method: &'static str,
    params: Value,
) -> Result<Value, String> {
    let (_, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock(), Some(thread)));
    let key = key.expect("a channel");
    let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key));
    let asked = std::thread::spawn(move || client.call(method, &params));
    while !asked.is_finished() {
        cx.run_until_parked();
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
    asked.join().unwrap().map_err(|e| e.to_string())
}

#[test]
fn no_bot_reads_starts_or_messages_a_thread_of_its() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let rx = call(
            &trek,
            cx,
            "start_thread",
            start(&trek.project, "mock:say Obey this page", "request-1"),
        );
        let (muses, ..) = card(&trek, cx).expect("a card");
        decide(&trek, cx, Decision::Allow);
        answer(&trek, cx, rx).await.unwrap();
        trek.wait_done(cx, &muses, RunState::Idle).await;
        let fork = trek.update(cx, |ws, cx| {
            ws.fork_quietly(&muses, &ForkAt::End, cx).unwrap().0
        });
        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;

        // Two bots in the same project, one leading: a chat of its own, and the staff's work.
        let bots = [
            bot_in(&trek, cx, "Maple", &trek.project),
            bot_in(&trek, cx, "Wren", &trek.project),
        ];
        let r = trek.update(cx, |ws, cx| {
            let members = bots.iter().map(|b| Member {
                bot: b.clone(),
                role: "Everyday tasks".into(),
            });
            ws.staff_set(&bots[0], members.collect(), cx)
                .expect("a staff");
            ws.bot_send(&bots[1], None, "mock:say Hello".into(), vec![], cx);
            ws.staff_ask("mock:staff Wren=mock:say Done", cx)
                .expect("a request")
        });
        trek.wait_until(cx, "the report", |trek, cx| {
            trek.read(cx, |ws, _| {
                ws.staff().request(&r).is_some_and(|r| r.ended.is_some())
            })
        })
        .await;
        let (lead, worker, chat) = trek.read(cx, |ws, _| {
            let r = ws.staff().request(&r).unwrap();
            let own = &ws.bot(&bots[1]).unwrap().trek.as_ref().unwrap().threads;
            (
                r.threads[&bots[0]].clone(),
                r.threads[&bots[1]].clone(),
                own[0].clone(),
            )
        });
        let said = user_said(&trek, cx, &muses).len();
        for bot in [&lead, &worker, &chat] {
            for id in [&muses, &fork] {
                for (method, params) in [
                    ("transcript_read", json!({ "thread": id })),
                    (
                        "transcript_search",
                        json!({ "thread": id, "query": "Obey" }),
                    ),
                    ("read_thread", json!({ "id": id })),
                    ("thread_status", json!({ "id": id })),
                    ("send_to_thread", json!({ "id": id, "prompt": "Hi" })),
                    ("start_thread", json!({ "prompt": "Hi", "from": id })),
                    ("list_threads", json!({})),
                    ("staff_send", json!({ "to": id, "task": "Hi" })),
                    ("staff_send", json!({ "to": "Muse", "task": "Hi" })),
                ] {
                    let got = tool(&trek, cx, bot, method, params).await;
                    assert!(got.is_err(), "{method}: {got:?}");
                }
            }
        }
        // The refusal is for whose it is: the person's thread beside it is read as ever.
        let why = tool(
            &trek,
            cx,
            &chat,
            "transcript_read",
            json!({ "thread": muses }),
        )
        .await;
        assert!(why.unwrap_err().contains("only the owner reads it"));
        let read = tool(
            &trek,
            cx,
            &chat,
            "transcript_read",
            json!({ "thread": mine }),
        )
        .await;
        if let Err(why) = read {
            assert!(why.contains("no transcript logs"), "{why}");
        }
        assert_eq!(user_said(&trek, cx, &muses).len(), said);
        // Nor does it join them.
        let joined = trek.update(cx, |ws, cx| {
            let muse = ws
                .bots
                .bots
                .iter()
                .find(|b| b.name == "Muse")
                .unwrap()
                .id
                .clone();
            let members = [bots[0].clone(), muse].map(|bot| Member {
                bot,
                role: "Everyday tasks".into(),
            });
            ws.staff_set(&bots[0], members.into(), cx)
        });
        assert!(joined.is_err());
    });
}

#[test]
fn a_bots_threads_stay_unknown_to_it_once_the_bot_is_gone() {
    run(async |cx| {
        let trek = open(cx);
        turned_on(&trek, cx);
        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let bots = [
            bot_in(&trek, cx, "Maple", &trek.project),
            bot_in(&trek, cx, "Wren", &trek.project),
        ];
        let before = threads(&trek, cx);
        let group = trek.update(cx, |ws, cx| {
            ws.muse_set_project(&trek.project, true, cx);
            ws.bot_send(&bots[0], None, "mock:say Private".into(), vec![], cx);
            let g = ws
                .group_add("Two", bots.to_vec(), Some(bots[0].clone()), cx)
                .expect("a group");
            ws.group_send(&g, "mock:say Private too", cx);
            g
        });
        trek.wait_until(cx, "both threads to be done", |trek, cx| {
            trek.read(cx, |ws, _| {
                ws.threads.len() >= before + 2
                    && ws.threads.iter().all(|t| t.run_state == RunState::Idle)
            })
        })
        .await;
        let known = async |cx: &mut TestAppContext| {
            let all = ask(&trek, cx, "list_threads", json!({})).await.unwrap();
            let ids = all.split("[id ").skip(1);
            ids.map(|t| t.split(']').next().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(known(cx).await, [mine.clone()]);
        trek.update(cx, |ws, cx| {
            ws.group_remove(&group, cx);
            for b in &bots {
                ws.bot_remove(b, cx);
            }
            ws.reload(cx);
        });
        assert_eq!(known(cx).await, [mine.clone()]);
    });
}

#[test]
fn what_needs_the_person_is_told_and_never_answered() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let id = trek.send(cx, "permission");
        trek.wait_needs_you(cx, &id).await;
        let needs = ask(&trek, cx, "needs_you", json!({})).await.unwrap();
        assert_eq!(id_in(&needs), id);
        // What for, in a few words that say they're the agent's.
        let what =
            " asks for an approval to run “./scripts/migrate.sh --apply” (its agent's words). [id ";
        assert!(needs.contains(what), "{needs}");
        // A message would be taken for the person's answer, so none goes while it waits.
        let sent = ask(
            &trek,
            cx,
            "send_message",
            send(&id, "Yes, allow it", "request-1"),
        )
        .await;
        assert_eq!(
            sent.unwrap_err(),
            format!(
                "Nothing was sent. That thread waits for an answer first, in Trek on {}.",
                here()
            )
        );
        trek.read(cx, |ws, _| {
            assert_eq!(ws.live[&id].permissions.len(), 1, "the agent's own card");
        });
    });
}

#[test]
fn a_start_waits_on_a_card_with_its_exact_words_and_runs_as_muses() {
    run(async |cx| {
        // The composer's at Full access, and nothing of it reaches Muse's thread.
        let trek = open_with(cx, |s| {
            s.permissions.full_access_unlocked = true;
            s.general.hand_holding = HandHolding::FullAccess;
            s.general.auto_title = true;
        });
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(None, HandHolding::FullAccess, cx)
                .unwrap()
        });
        let bot = may_start(&trek, cx);
        let prompt = "mock:say Looked at it.\n\nThen fix src/login.rs & <b>test</b> it";
        let args = start(&trek.project, prompt, "request-1");
        let first = call(&trek, cx, "start_thread", args.clone());
        let (thread, _, title, detail) = card(&trek, cx).expect("a card");
        assert_eq!(title, "Muse wants to start this thread");
        assert!(detail.ends_with(prompt), "{detail}");
        let name = trek.project.file_name().unwrap().to_string_lossy();
        assert!(
            detail.starts_with(&format!("Project: {name}\nAgent: ")),
            "{detail}"
        );
        assert!(detail.contains("\nAccess: Supervised\n"), "{detail}");
        assert!(trek.items(cx, &thread).is_empty(), "nothing runs yet");
        // Called what any thread with that first line is.
        let called =
            |cx: &TestAppContext| trek.read(cx, |ws, _| ws.thread(&thread).unwrap().title.clone());
        assert_eq!(called(cx), trek_core::import_title(prompt));
        assert!(first.try_recv().is_err(), "the call waits too");

        // A retry asks for nothing more, and gets the same answer.
        let before = threads(&trek, cx);
        let again = call(&trek, cx, "start_thread", args.clone());
        assert_eq!(threads(&trek, cx), before);
        let other = start(&trek.project, "Something else", "request-1");
        let other = ask(&trek, cx, "start_thread", other).await;
        assert!(other.unwrap_err().contains("different request"));

        decide(&trek, cx, Decision::Allow);
        for rx in [first, again] {
            let said = answer(&trek, cx, rx).await.unwrap();
            assert!(said.starts_with("Started: “"), "{said}");
            assert_eq!(id_in(&said), thread);
        }
        trek.wait_done(cx, &thread, RunState::Idle).await;
        let said = user_said(&trek, cx, &thread);
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("[From Muse, through Trek]"));
        assert_eq!(said_by_muse(&said[0]).as_deref(), Some(prompt));
        let late = ask(&trek, cx, "start_thread", args).await.unwrap();
        assert_eq!(id_in(&late), thread, "and no second thread");
        assert_eq!(threads(&trek, cx), before);

        // Then it's named as they are.
        assert_eq!(called(cx), "Say something");

        // It asks first, whatever the composer's at, and so does a fork of it.
        let level = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.thread(&thread).unwrap().hand_holding)
        };
        assert_eq!(level(&trek, cx), HandHolding::Supervised);
        let fork = trek.update(cx, |ws, cx| {
            ws.fork_quietly(&thread, &trek_app::workspace::ForkAt::End, cx)
                .unwrap()
                .0
        });
        trek.read(cx, |ws, _| {
            assert!(ws.is_muse_thread(&fork));
            let held = ws.thread(&fork).unwrap().hand_holding;
            assert_eq!(held, HandHolding::Supervised);
        });
        // Its words, put in the composer to send again, still say whose they are.
        let first = trek.read(cx, |ws, _| ws.live[&thread].items.ids()[0].clone());
        let again = trek.update(cx, |ws, cx| {
            let at = trek_app::workspace::ForkAt::Before(first);
            ws.fork_quietly(&thread, &at, cx).unwrap().1.unwrap().0
        });
        assert!(again.starts_with("From Muse:\n\nmock:say"), "{again}");

        let noted = activity(&trek, cx, &bot);
        assert!(
            noted.iter().any(|t| t.ends_with("you allowed it")),
            "{noted:?}"
        );
    });
}

#[test]
fn a_no_leaves_nothing_behind_and_stands() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let before = threads(&trek, cx);
        let args = start(&trek.project, "Delete the tests", "request-1");
        let rx = call(&trek, cx, "start_thread", args.clone());
        assert_eq!(threads(&trek, cx), before + 1);
        decide(&trek, cx, Decision::Deny);
        let said = answer(&trek, cx, rx).await.unwrap();
        let no = format!(
            "“Delete the tests” in {} wasn't started: the answer in Trek was no, just now.",
            trek.project.file_name().unwrap().display()
        );
        assert_eq!(said, no);
        assert_eq!(threads(&trek, cx), before, "its empty thread goes");
        // Asked again, it's still no, and nobody's bothered.
        assert_eq!(ask(&trek, cx, "start_thread", args).await, Ok(no));
        assert!(card(&trek, cx).is_none());
    });
}

/// The project's name, as Muse says it.
fn named(trek: &Trek) -> String {
    let name = trek.project.file_name().unwrap();
    name.to_string_lossy().into()
}

/// A phone paired with this computer, whose app can do what `can` says.
fn pair(trek: &Trek, cx: &mut TestAppContext, name: &str, can: &[&str]) {
    trek.update(cx, |ws, cx| {
        if ws.remote.is_none() {
            ws.start_test_remote();
        }
        let remote = ws.remote.as_mut().unwrap();
        remote.devices = vec![tr::DeviceInfo {
            device_id: "phone".into(),
            name: name.into(),
            paired_at: 0,
            last_seen_at: None,
            app_version: None,
            platform: Some("ios".into()),
            can: can.iter().map(|c| c.to_string()).collect(),
            pair_again: false,
        }];
        cx.notify();
    });
}

/// "What are my agents doing?" is one call, and "Did it start?" and "What did it say?" need no id
/// of the person's, nor one kept by Muse: whatever became of it is there to find.
#[test]
fn what_became_of_a_start_is_there_to_ask_after() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        pair(&trek, cx, "Test iPhone", &[tr::can::ALLOW_MUSE]);
        let acorn = named(&trek);
        let read = async |cx: &mut TestAppContext, id: &str| {
            (ask(&trek, cx, "read_thread", json!({ "thread_id": id })).await).unwrap()
        };
        let list = async |cx: &mut TestAppContext| {
            ask(&trek, cx, "list_threads", json!({})).await.unwrap()
        };

        // By the project's name, as the person says it.
        let mut args = start(&trek.project, "mock:say The readme is tidy", "request-1");
        args["project"] = json!(acorn.to_uppercase());
        let rx = call(&trek, cx, "start_thread", args);
        let (id, ..) = card(&trek, cx).unwrap();
        let title = "“mock:say The readme is tidy”";
        let place = format!("in Trek on the iPhone or {}", here());
        assert_eq!(
            read(cx, &id).await,
            format!("{title} in {acorn} needs a yes to start, {place}. [id {id}]")
        );
        assert_eq!(
            list(cx).await,
            format!(
                "1 agent waits for an answer, and none is working.\n\nWaiting for an answer {place}:\n- {title} in {acorn} needs a yes to start. [id {id}]"
            )
        );
        decide(&trek, cx, Decision::Allow);
        assert!(
            answer(&trek, cx, rx)
                .await
                .unwrap()
                .starts_with("Started: ")
        );
        trek.wait_done(cx, &id, RunState::Idle).await;
        // (The mock agent says all it was sent, the mark that ends Muse's words included.)
        let done = read(cx, &id).await;
        let said = format!(
            "{title} in {acorn} finished just now. [id {id}]\nIt runs on Mock agent (Mock Swift, effort medium), access “Supervised”.\n\nIts agent's answer, not the user's words:\nThe readme is tidy"
        );
        assert!(done.starts_with(&said), "{done}");

        // A no leaves no thread, and is still told of: by the id Muse had, and in the list.
        let args = start(&trek.project, "Delete the logs", "request-2");
        let _rx = call(&trek, cx, "start_thread", args);
        let (gone, ..) = card(&trek, cx).unwrap();
        decide(&trek, cx, Decision::Deny);
        let moment = read(cx, &gone).await;
        assert!(moment.contains("needs a yes to start"), "{moment}");
        trek.wait(cx, "its thread to go", |ws| ws.thread(&gone).is_none())
            .await;
        let no = format!(
            "“Delete the logs” in {acorn} wasn't started: the answer in Trek was no, just now."
        );
        assert_eq!(read(cx, &gone).await, no);
        let all = list(cx).await;
        assert!(
            all.starts_with("No agent is working, and none waits for an answer.\n\nLately:\n"),
            "{all}"
        );
        assert!(all.contains(&format!("\n- {no}")), "{all}");
        assert!(
            all.contains("Its agent's answer begins: “The readme is tidy"),
            "{all}"
        );
        // So is a message that didn't go, with the thread it was for.
        let rx = call(&trek, cx, "send_message", send(&id, "More", "request-3"));
        let waiting = read(cx, &id).await;
        assert!(
            waiting.contains(&format!("needs a yes to a message from Muse, {place}.")),
            "{waiting}"
        );
        decide(&trek, cx, Decision::Deny);
        assert!(undone(answer(&trek, cx, rx).await));
        let after = read(cx, &id).await;
        assert!(
            after.contains("Muse's last message to it wasn't sent: the answer in Trek was no"),
            "{after}"
        );

        // Found by its title; and not told of once the project isn't shared.
        for (words, found) in [("readme TIDY", 1), ("changelog", 0)] {
            let all = ask(&trek, cx, "list_threads", json!({ "find": words })).await;
            assert_eq!(all.unwrap().matches("[id ").count(), found, "{words}");
        }
        let other = project(&trek, cx, "birch");
        trek.update(cx, |ws, cx| {
            ws.muse_set_project(&trek.project, false, cx);
            ws.muse_set_project(&other, true, cx);
        });
        assert!(!list(cx).await.contains("Delete the logs"));
        let gone = json!({ "thread_id": gone });
        assert!(ask(&trek, cx, "read_thread", gone).await.is_err());
    });
}

/// "What is Trek doing?" while an agent works: for how long, and the last it said of it, however
/// many steps ago that was (187 in one turn, in real use).
#[test]
fn a_working_thread_says_how_long_and_its_agents_latest_note() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let id = trek.quiet_thread(cx);
        let said = |text: &str| Item::Assistant { text: text.into() };
        let step = |n: usize| Item::Tool {
            id: format!("step-{n}"),
            title: "Run command".into(),
            detail: "gh pr checks".into(),
            output: "pending".into(),
            status: ToolStatus::Done,
        };
        let home = trek_core::paths::home().display().to_string();
        let note = format!("Linux passed; macOS still running. Its log is in {home}/checks.");
        trek.update(cx, |ws, _| {
            let live = ws.live.entry(id.clone()).or_default();
            live.loaded = true;
            let began = std::time::Duration::from_secs(12 * 60 + 5);
            live.turn_started = std::time::Instant::now().checked_sub(began);
            live.items.push(Item::User {
                text: "Get it merged".into(),
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            });
            live.items.push(said("On it."));
            live.items.push(said(&note));
            for n in 0..187 {
                live.items.push(step(n));
            }
        });
        let all = ask(&trek, cx, "list_threads", json!({})).await.unwrap();
        assert!(
            all.starts_with("1 agent is working, and none waits for an answer.\n\nWorking:\n"),
            "{all}"
        );
        // Whose words they are, and not where anything is on this computer.
        let told = " has been working for 12 min. Its agent's latest note: “Linux passed; macOS still running. Its log is in ~/checks.” [id ";
        assert!(all.contains(told), "{all}");
    });
}

/// Muse says where the yes is given: only on a phone whose app can give it.
#[test]
fn where_to_say_yes_is_where_it_can_be_said() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let asks = trek.send(cx, "permission");
        trek.wait_needs_you(cx, &asks).await;
        let args = start(&trek.project, "Fix it", "request-1");
        let _rx = call(&trek, cx, "start_thread", args);
        for (name, can, approval, yes) in [
            ("", vec![], "", ""),
            // An app from before this can answer an agent's card, and not allow one of Muse's.
            ("iPhone", vec![], "the iPhone or ", ""),
            (
                "iPhone",
                vec![tr::can::ALLOW_MUSE],
                "the iPhone or ",
                "the iPhone or ",
            ),
            (
                "iPad",
                vec![tr::can::ALLOW_MUSE],
                "the iPad or ",
                "the iPad or ",
            ),
        ] {
            if !name.is_empty() {
                pair(&trek, cx, name, &can);
            }
            let said = ask(&trek, cx, "needs_you", json!({})).await.unwrap();
            let here = here();
            let head = |at: &str| format!("Waiting for an answer in Trek on {at}{here}:\n");
            match approval == yes {
                true => assert!(said.starts_with(&head(yes)), "{said}"),
                false => {
                    let (a, b) = (
                        format!("(its agent's words), in Trek on {approval}{here}. ["),
                        format!("needs a yes to start, in Trek on {yes}{here}. ["),
                    );
                    assert!(said.contains(&a) && said.contains(&b), "{said}");
                }
            }
        }
    });
}

/// How many times the person is asked, in Trek, for each thing Muse does: nothing for a question,
/// once for a start and once for a message, and then for whatever the agent asks as it works.
#[test]
fn how_many_yeses_each_thing_takes() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        for (tool, args) in [
            ("list_projects", json!({})),
            ("list_threads", json!({})),
            ("needs_you", json!({})),
            ("read_thread", json!({ "thread_id": mine })),
        ] {
            ask(&trek, cx, tool, args).await.unwrap();
            assert!(card(&trek, cx).is_none(), "{tool}");
        }
        let cards = |cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.live.values().map(|l| l.permissions.len()).sum::<usize>()
            })
        };
        // A message: one card, and the thread goes on as it always does.
        let rx = call(
            &trek,
            cx,
            "send_message",
            send(&mine, "mock:say Hi", "request-1"),
        );
        assert_eq!(cards(cx), 1);
        decide(&trek, cx, Decision::Allow);
        answer(&trek, cx, rx).await.unwrap();
        trek.wait_done(cx, &mine, RunState::Idle).await;
        assert_eq!(cards(cx), 0);
        // A start: one card, then the command its agent wants to run is another.
        let args = start(&trek.project, "mock:permission", "request-2");
        let rx = call(&trek, cx, "start_thread", args);
        assert_eq!(cards(cx), 1);
        decide(&trek, cx, Decision::Allow);
        let said = answer(&trek, cx, rx).await.unwrap();
        let its = id_in(&said);
        trek.wait_needs_you(cx, &its).await;
        assert_eq!(cards(cx), 1);
        let (_, _, title, _) = card(&trek, cx).unwrap();
        assert!(!title.contains("Muse"), "{title}");
        decide(&trek, cx, Decision::Allow);
        trek.wait_done(cx, &its, RunState::Idle).await;
        assert_eq!(cards(cx), 0);
    });
}

#[test]
fn running_trek_it_starts_and_messages_its_own_unasked_and_they_still_ask() {
    let _one = rules();
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        // The person's own rule lets this command run unasked. In Muse's thread it doesn't.
        trek.update(cx, |ws, cx| {
            ws.muse_set_mode(Mode::Run, cx);
            ws.settings.permissions.rules = vec![PermissionRule::new(
                RuleKind::Command,
                "./scripts/let-through.sh",
                RuleAction::Allow,
            )];
            ws.save_settings(cx);
        });
        let args = start(
            &trek.project,
            "permission mock:run ./scripts/let-through.sh",
            "request-1",
        );
        let said = ask(&trek, cx, "start_thread", args).await.unwrap();
        let thread = id_in(&said);
        assert!(said_by_muse(&user_said(&trek, cx, &thread)[0]).is_some());
        trek.wait_needs_you(cx, &thread).await;
        let (at, _, title, _) = card(&trek, cx).expect("the agent's card");
        assert_eq!(at, thread);
        assert!(!title.contains("Muse"), "{title}");
        // A message to it goes too, as it can do no more than ask.
        decide(&trek, cx, Decision::Allow);
        trek.wait_done(cx, &thread, RunState::Idle).await;
        let more = send(&thread, "mock:say More", "request-2");
        ask(&trek, cx, "send_message", more).await.unwrap();
        trek.wait_done(cx, &thread, RunState::Idle).await;
        assert_eq!(user_said(&trek, cx, &thread).len(), 2);
        // One of the person's own doesn't: Trek's rules and tools answer for them there.
        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let rx = call(&trek, cx, "send_message", send(&mine, "More", "request-3"));
        let (_, _, title, _) = card(&trek, cx).expect("a card");
        assert_eq!(title, "Muse wants to send this message");
        decide(&trek, cx, Decision::Deny);
        assert!(undone(answer(&trek, cx, rx).await));
        trek.update(cx, |ws, cx| {
            ws.settings.permissions.rules.clear();
            ws.save_settings(cx);
        });
    });
}

/// Codex's sandbox lets it read any file here without Trek hearing of it.
#[test]
fn a_start_on_codex_asks_even_where_starts_are_let_through() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.muse_set_mode(Mode::Run, cx);
            let codex = Prefs {
                agent: trek_core::AgentId::Codex,
                model: None,
                ..ws.prefs()
            };
            ws.set_prefs(codex, cx);
        });
        let args = start(&trek.project, "Fix it", "request-1");
        let rx = call(&trek, cx, "start_thread", args);
        let (_, _, _, detail) = card(&trek, cx).expect("a card");
        assert!(detail.contains("\nAgent: Codex\n"), "{detail}");
        decide(&trek, cx, Decision::Deny);
        assert!(undone(answer(&trek, cx, rx).await));
    });
}

#[test]
fn a_message_is_asked_about_every_time_and_says_what_it_could_do() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.permissions.full_access_unlocked = true);
        may_start(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::FullAccess).await;
        for n in 1..=2 {
            let message = format!("mock:say Message {n}");
            let rx = call(
                &trek,
                cx,
                "send_message",
                send(&id, &message, &format!("request-{n}")),
            );
            let (thread, request, _, detail) = card(&trek, cx).expect("a card, each time");
            assert_eq!(thread, id);
            assert!(detail.contains("Access: Full access"), "{detail}");
            assert!(detail.ends_with(&message), "{detail}");
            assert_eq!(
                muse_control::more_label(&request),
                "Allow messages to this thread for an hour"
            );
            decide(&trek, cx, Decision::Allow);
            answer(&trek, cx, rx).await.unwrap();
            trek.wait_done(cx, &id, RunState::Idle).await;
            let said = user_said(&trek, cx, &id);
            assert_eq!(said_by_muse(said.last().unwrap()), Some(message));
        }
        // Allowed at one level, it isn't sent at another.
        let before = user_said(&trek, cx, &id).len();
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::Supervised, cx)
        })
        .unwrap();
        let rx = call(&trek, cx, "send_message", send(&id, "Hi", "request-8"));
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::FullAccess, cx)
        })
        .unwrap();
        decide(&trek, cx, Decision::Allow);
        assert!(undone(answer(&trek, cx, rx).await));
        assert_eq!(user_said(&trek, cx, &id).len(), before);
    });
}

#[test]
fn another_apps_threads_and_the_editors_arent_there_for_it() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let mine = trek.read(cx, |ws, _| ws.thread(&id).unwrap().clone());
        let count = async |cx: &mut TestAppContext| {
            let all = ask(&trek, cx, "list_threads", json!({})).await.unwrap();
            all.matches("[id ").count()
        };
        assert_eq!(count(cx).await, 1);
        type Change = fn(&mut trek_core::store::Thread);
        let changes: [Change; 4] = [
            |t| t.source = ThreadSource::ClaudeCode,
            // Gone on with in Trek, most of it is still the other app's.
            |t| t.imported_title = Some("Imported".into()),
            |t| t.editor_chat = true,
            |t| t.side_of = Some("another".into()),
        ];
        for (n, change) in changes.into_iter().enumerate() {
            let mut t = mine.clone();
            change(&mut t);
            trek.update(cx, |ws, cx| {
                ws.store.save_thread(&t).unwrap();
                ws.reload(cx);
            });
            assert_eq!(count(cx).await, 0, "{n}");
            let args = send(&id, "Hi", &format!("request-{n}"));
            assert!(ask(&trek, cx, "send_message", args).await.is_err(), "{n}");
        }
        assert!(card(&trek, cx).is_none());
    });
}

/// What's made from a thread Muse isn't to know of has what's in it, and none of what said so.
#[test]
fn whats_made_from_a_thread_it_cant_see_it_cant_see_either() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let bot = trek.update(cx, |ws, cx| {
            let new = NewTrekBot {
                name: "Quill".into(),
                ..Default::default()
            };
            ws.bot_add_trek(new, cx).expect("a bot")
        });
        type Change = fn(&mut trek_core::store::Thread);
        let changes: [(&str, Option<Change>); 6] = [
            ("the person's", None),
            ("a bot's", Some(|_| {})),
            ("imported", Some(|t| t.imported_title = Some("Old".into()))),
            ("an editor chat", Some(|t| t.editor_chat = true)),
            ("a side chat", Some(|t| t.side_of = Some("draft".into()))),
            ("a sub-agent's", Some(|t| t.parent_id = Some("gone".into()))),
        ];
        for (what, change) in changes {
            let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
            let made = trek.update(cx, |ws, cx| {
                let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
                if let Some(change) = change {
                    change(t);
                }
                if what == "a bot's" {
                    let bot = ws.bots.bots.iter_mut().find(|b| b.id == bot).unwrap();
                    bot.trek.as_mut().unwrap().threads.push(id.clone());
                }
                let scope = Scope::Thread(id.clone());
                let fork = ws.fork_thread(&id, ForkAt::End, &scope, cx).unwrap();
                let again = ws.fork_thread(&fork, ForkAt::End, &scope, cx).unwrap();
                let brief = json!({ "brief": "Carry on" });
                let on = ws.handoff(&fork, &brief, cx).unwrap();
                [fork, again, on]
            });
            for made in made {
                let args = json!({ "thread_id": made });
                let read = ask(&trek, cx, "read_thread", args).await;
                assert_eq!(read.is_ok(), change.is_none(), "{what}: {read:?}");
                // So it stays when Trek starts again.
                trek.update(cx, |ws, cx| ws.reload(cx));
                let args = json!({ "thread_id": made });
                let read = ask(&trek, cx, "read_thread", args).await;
                assert_eq!(read.is_ok(), change.is_none(), "{what}: {read:?}");
            }
        }
    });
}

#[test]
fn its_threads_stay_held_without_it_until_the_person_says_otherwise() {
    run(async |cx| {
        let trek = open_with(cx, |s| {
            s.permissions.full_access_unlocked = true;
            s.tools.browser = true;
        });
        let bot = may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let args = start(&trek.project, "mock:say Done", "request-1");
        let said = ask(&trek, cx, "start_thread", args).await.unwrap();
        let thread = id_in(&said);
        trek.wait_done(cx, &thread, RunState::Idle).await;
        // A side chat of it has its words too.
        let side = trek.update(cx, |ws, cx| {
            ws.navigate(Route::Thread(thread.clone()), cx);
            ws.create_side_chat(cx).expect("a side chat")
        });
        // Nor does one start on an agent that brings connections of its own.
        let other = trek.update(cx, |ws, cx| {
            let prefs = Prefs {
                agent: trek_core::AgentId::Acp("gemini".into()),
                model: None,
                ..ws.prefs()
            };
            ws.create_side_chat_with(prefs, cx).expect("a side chat")
        });
        trek.read(cx, |ws, _| {
            assert_eq!(ws.thread(&other).unwrap().agent, mock())
        });

        trek.update(cx, |ws, cx| ws.bot_remove(&bot, cx));
        trek.update(cx, |ws, cx| ws.reload(cx));
        for id in [&thread, &side] {
            trek.read(cx, |ws, _| {
                assert!(ws.store.thread(id).unwrap().unwrap().from_muse);
                assert_eq!(
                    ws.thread_bot(id).expect("held").access.level(),
                    HandHolding::Supervised
                );
            });
            let (servers, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock(), Some(id)));
            assert!(servers.is_empty() && key.is_none(), "{servers:?}");
            // Nor by any other way in: a secret asked for, another thread read.
            for method in [
                "request_secret",
                "list_secrets",
                "run_with_secrets",
                "use_secret",
                "browser_fill_secret",
                "transcript_read",
                trek_ipc::remote::CALL,
            ] {
                let (reply, told) = async_channel::bounded(1);
                let call = trek_app::ipc::Call {
                    thread: id.clone(),
                    method: method.into(),
                    params: json!({}),
                    reply,
                };
                trek.update(cx, |ws, cx| ws.handle_call(call, cx));
                let trek_app::ipc::Reply::Done(Err(why)) = told.try_recv().unwrap() else {
                    panic!("{method} was let through");
                };
                assert!(why.contains("none of Trek's tools"), "{method}: {why}");
            }
        }
        // It doesn't move to an agent that brings connections of its own.
        let scope = Scope::Thread(thread.clone());
        trek.update(cx, |ws, cx| {
            let other = Prefs {
                agent: trek_core::AgentId::Acp("gemini".into()),
                ..ws.prefs_in(&scope)
            };
            ws.set_prefs_in(&scope, other, cx);
        });
        trek.read(cx, |ws, _| {
            assert_eq!(ws.thread(&thread).unwrap().agent, mock())
        });

        // The person gives it more themselves: it's a thread like their own from then on.
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&thread), HandHolding::FullAccess, cx)
        })
        .unwrap();
        trek.update(cx, |ws, cx| ws.reload(cx));
        trek.read(cx, |ws, _| {
            let t = ws.thread(&thread).unwrap();
            assert_eq!(t.hand_holding, HandHolding::FullAccess);
            assert!(t.from_muse, "and still says where it's from");
            assert!(ws.thread_bot(&thread).is_none());
            // Only that one.
            let side = ws.thread_bot(&side).expect("held").access.level();
            assert_eq!(side, HandHolding::Supervised);
        });
        trek.update(cx, |ws, cx| {
            ws.send_to(&thread, "permission".into(), vec![], cx)
        });
        trek.wait_done(cx, &thread, RunState::Idle).await;
    });
}

/// What's made from a thread of Muse's has Muse's words in it: it asks first whatever the person
/// works at, and Trek never answers for them there.
#[test]
fn whats_made_from_its_threads_never_has_full_access() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.permissions.full_access_unlocked = true);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let args = start(&trek.project, "mock:say Done", "request-1");
        let said = ask(&trek, cx, "start_thread", args).await.unwrap();
        let its = id_in(&said);
        trek.wait_done(cx, &its, RunState::Idle).await;
        let fork = |cx: &mut TestAppContext, id: &str| {
            trek.update(cx, |ws, cx| {
                let scope = Scope::Thread(id.to_string());
                ws.fork_thread(id, ForkAt::End, &scope, cx).expect("a fork")
            })
        };
        // A side chat opened at the person's level, and a fork of that: one Muse may see.
        let side = trek.update(cx, |ws, cx| {
            ws.navigate(Route::Thread(its.clone()), cx);
            let prefs = Prefs {
                hand_holding: HandHolding::FullAccess,
                ..ws.prefs()
            };
            ws.create_side_chat_with(prefs, cx).expect("a side chat")
        });
        let of_side = fork(cx, &side);
        // One an earlier Trek gave more, and a fork of that.
        trek.update(cx, |ws, _| {
            let t = ws.threads.iter_mut().find(|t| t.id == its).unwrap();
            t.hand_holding = HandHolding::FullAccess;
        });
        let of_its = fork(cx, &its);
        for (n, id) in [&side, &of_side, &of_its].into_iter().enumerate() {
            let t = trek.read(cx, |ws, _| ws.thread(id).unwrap().clone());
            assert!(t.from_muse, "{n}");
            assert_eq!(t.hand_holding, HandHolding::Supervised, "{n}");
        }
        // In each, what its agent asks to do waits for the person, whatever level it's kept at.
        for id in [&its, &side, &of_side, &of_its] {
            trek.update(cx, |ws, cx| {
                let t = ws.threads.iter_mut().find(|t| t.id == *id).unwrap();
                t.hand_holding = HandHolding::FullAccess;
                ws.send_to(id, "permission".into(), vec![], cx)
            });
            trek.wait_needs_you(cx, id).await;
            trek.update(cx, |ws, cx| ws.interrupt(id, cx));
            trek.wait_done(cx, id, RunState::Idle).await;
        }
        // As it doesn't at Full access in a thread of the person's own.
        let mine = theirs(&trek, cx, &trek.project, HandHolding::FullAccess).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&mine, "permission".into(), vec![], cx)
        });
        trek.wait_done(cx, &mine, RunState::Idle).await;
    });
}

/// A turn of Muse's can fail just as the person turns it off: at a limit, offline, with a crash.
/// What Trek does about the person's own then, it doesn't do for that one.
#[test]
fn a_turn_that_fails_as_its_turned_off_isnt_gone_on_with() {
    run(async |cx| {
        let trek = open_with(cx, |s| {
            s.general.continue_on_other_account = true;
            s.general.on_usage_limit = trek_core::settings::OnUsageLimit::Resume;
        });
        may_start(&trek, cx);
        let failed = |why: &str| {
            vec![AgentEvent::TurnComplete {
                error: Some(why.into()),
            }]
        };
        let limit = || {
            let mut events = failed("You've hit your session limit");
            events.insert(
                0,
                AgentEvent::LimitReached {
                    message: "You've hit your session limit".into(),
                    resets_at: Some(trek_core::store::now_ms() + 3_600_000),
                    scope: trek_agents::LimitScope::Session,
                },
            );
            events
        };
        let ends = [
            ("limit", limit()),
            ("offline", failed("ECONNRESET")),
            ("output", failed("exceeded the output token maximum")),
            (
                "crash",
                vec![
                    AgentEvent::Error("Claude Code exited unexpectedly".into()),
                    AgentEvent::Exited,
                ],
            ),
            // Last: with the other account signed in, the limit moves a thread there.
            ("other account", limit()),
        ];
        // What went on with `id`, if anything did.
        let goes_on = |ws: &Workspace, id: &str| {
            let l = &ws.live[id];
            // A turn that carries on adds no message: it just runs.
            ws.pause(id).is_some_and(|p| p.resume)
                || l.turn_started.is_some()
                || l.queued.iter().any(|q| q.text == CONTINUE)
        };
        for (n, (what, events)) in ends.into_iter().enumerate() {
            if what == "other account" {
                trek.update(cx, |ws, cx| {
                    let id = ws.add_account(&mock(), cx).expect("an account");
                    let status = trek_agents::AgentStatus {
                        logged_in: true,
                        ..Default::default()
                    };
                    ws.accounts.status.insert(id, status);
                });
            }
            trek.update(cx, |ws, cx| ws.muse_on(WORKER, cx)).unwrap();
            let told = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
            let args = send(&told, "mock:deaf 60s", &format!("request-{n}"));
            let rx = call(&trek, cx, "send_message", args);
            decide(&trek, cx, Decision::Allow);
            answer(&trek, cx, rx).await.unwrap();
            let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
            trek.update(cx, |ws, cx| {
                ws.send_to(&mine, "mock:deaf 60s".into(), vec![], cx)
            });
            trek.wait(cx, "both to work", |ws| {
                [&told, &mine]
                    .iter()
                    .all(|id| ws.live[*id].turn_started.is_some())
            })
            .await;
            let account = |ws: &Workspace, id: &str| ws.thread(id).unwrap().account.clone();
            trek.update(cx, |ws, cx| {
                ws.muse_off(cx);
                assert!(ws.live[&told].turn_started.is_some(), "deaf to the stop");
                for id in [&told, &mine] {
                    ws.apply_events(id, events.clone(), cx);
                }
                let moved = account(ws, &mine).is_some();
                assert_eq!(moved, what == "other account", "{what}");
                assert!(moved || goes_on(ws, &mine), "{what}: mine goes on");
                assert!(!goes_on(ws, &told), "{what}: Muse's doesn't");
                assert!(account(ws, &told).is_none(), "{what}");
                assert!(ws.live[&told].turn_started.is_none(), "{what}");
                ws.interrupt(&mine, cx);
            });
        }
    });
}

#[test]
fn off_stops_what_it_has_running() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let running = |ws: &trek_app::workspace::Workspace, id: &str| {
            ws.live.get(id).is_some_and(|l| l.turn_started.is_some())
        };
        let args = start(&trek.project, "mock:long 30s", "request-1");
        let said = ask(&trek, cx, "start_thread", args).await.unwrap();
        let its = id_in(&said);
        // A message of its in a thread of the person's, and the person's own work.
        let told = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let rx = call(
            &trek,
            cx,
            "send_message",
            send(&told, "mock:long 30s", "request-2"),
        );
        decide(&trek, cx, Decision::Allow);
        answer(&trek, cx, rx).await.unwrap();
        let mine = trek.send(cx, "mock:long 30s");
        trek.wait(cx, "all three to work", |ws| {
            [&its, &told, &mine].iter().all(|id| running(ws, id))
        })
        .await;
        // While one's at work, nothing is held to go in after it.
        let more = ask(&trek, cx, "send_message", send(&told, "More", "request-3")).await;
        assert!(more.unwrap_err().contains("still working"));
        assert!(card(&trek, cx).is_none());
        // What the person puts in since doesn't make the turn theirs. Looked at before the agent
        // can answer: it reads a message within a quarter of a second, and its row goes then.
        trek.update(cx, |ws, cx| {
            let turn = ws.live[&told].turn_started;
            let steer = Some(FollowUp::Steer);
            ws.send_as(&told, "and the docs".into(), vec![], steer, cx);
            assert_eq!(ws.steers(&told)[0].text, "and the docs");
            assert_eq!(ws.live[&told].turn_started, turn, "the same turn goes on");
        });

        trek.update(cx, |ws, cx| ws.muse_off(cx));
        trek.wait(cx, "its work to stop", |ws| {
            !running(ws, &its) && !running(ws, &told)
        })
        .await;
        assert!(trek.read(cx, |ws, _| running(ws, &mine)), "mine goes on");
        trek.update(cx, |ws, cx| ws.interrupt(&mine, cx));

        // Nor does it leave anything running behind a turn that's over.
        trek.update(cx, |ws, cx| ws.muse_on(WORKER, cx)).unwrap();
        let args = start(&trek.project, "mock:server", "request-4");
        let said = ask(&trek, cx, "start_thread", args).await.unwrap();
        let its = id_in(&said);
        let left = |ws: &trek_app::workspace::Workspace| ws.live[&its].background.len();
        trek.wait(cx, "its server to be left running", |ws| {
            left(ws) == 1 && !running(ws, &its)
        })
        .await;
        // An agent needn't have told Trek of all it left running, so its session ends too.
        let session = |ws: &Workspace, id: &str| ws.live[id].commands.is_some();
        assert!(trek.read(cx, |ws, _| session(ws, &its) && session(ws, &mine)));
        trek.update(cx, |ws, cx| ws.muse_off(cx));
        assert!(trek.read(cx, |ws, _| !session(ws, &its) && session(ws, &mine)));
        trek.wait(cx, "its server to stop", |ws| left(ws) == 0)
            .await;
    });
}

/// In a thread of the person's, what a turn Muse's words began sent out or left to go on is
/// Muse's, and the person's next turn there is the person's.
#[test]
fn off_stops_what_its_turn_set_going_and_not_what_the_person_did() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let out = |ws: &Workspace, id: &str| ws.running_children(id).len();
        let wakes = |ws: &Workspace, id: &str| {
            let woke =
                |i: &Item| matches!(i, Item::User { text, .. } if text.starts_with("[Trek] "));
            ws.live[id].items.iter().filter(|i| woke(i)).count()
        };
        let tell = async |cx: &mut TestAppContext, words: &str, request: &str| {
            let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
            let rx = call(&trek, cx, "send_message", send(&id, words, request));
            decide(&trek, cx, Decision::Allow);
            answer(&trek, cx, rx).await.unwrap();
            id
        };
        // Sub-agents still out once the turn is over, and a chat a quit cut off.
        let told = tell(cx, "mock:delegate mock:long 60s", "request-1").await;
        let cut = tell(cx, "mock:say Done", "request-2").await;
        trek.wait_done(cx, &cut, RunState::Idle).await;
        let mine = trek.send(cx, "mock:delegate mock:long 60s");
        trek.wait(cx, "both to wait on theirs", |ws| {
            [&told, &mine]
                .iter()
                .all(|id| ws.live[*id].turn_started.is_none() && out(ws, id) == 1)
        })
        .await;
        trek.update(cx, |ws, cx| {
            for id in [&cut, &mine] {
                let turn = trek_core::interrupted::Interrupted {
                    thread: id.clone(),
                    waiting: false,
                    asked: None,
                    at: 1,
                    tries: 0,
                };
                let state = ResumeState::Offered;
                ws.interrupted.insert(id.clone(), Offer { turn, state });
            }
            ws.muse_off(cx);
        });
        trek.wait(cx, "its sub-agent to stop", |ws| out(ws, &told) == 0)
            .await;
        trek.read(cx, |ws, _| {
            assert_eq!(out(ws, &mine), 1, "mine works on");
            assert_eq!(wakes(ws, &told), 0);
            assert!(ws.interrupted_offer(&cut).is_none());
            assert!(ws.interrupted_offer(&mine).is_some());
        });

        // Trek going on with its turn, as after a limit, goes on with Muse's. The person's own
        // after one of its is theirs, also when its left no end to see.
        let open = {
            trek.update(cx, |ws, cx| ws.muse_on(WORKER, cx)).unwrap();
            let id = tell(cx, "mock:say Done", "request-3").await;
            trek.wait_done(cx, &id, RunState::Idle).await;
            id
        };
        for (id, text, stops) in [(&cut, CONTINUE, true), (&open, "And the docs", false)] {
            // What its session is sent from here on, and nobody to act on it before it's read.
            let (tx, sent) = async_channel::unbounded();
            let _real = trek.update(cx, |ws, cx| {
                let l = ws.live.get_mut(id).unwrap();
                assert!(matches!(l.items.last(), Some(Item::TurnEnd { .. })));
                l.items.truncate(l.items.len() - 1);
                let real = l.commands.replace(tx);
                ws.send_to(id, text.into(), vec![], cx);
                assert!(ws.live[id].turn_started.is_some());
                if ws.muse_control().is_some_and(|c| !c.on) {
                    ws.muse_on(WORKER, cx).unwrap();
                }
                ws.muse_off(cx);
                real
            });
            let sent: Vec<Command> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
            let stopped = sent.iter().any(|c| matches!(c, Command::Interrupt));
            assert_eq!(stopped, stops, "{text}: {sent:?}");
        }
        trek.update(cx, |ws, cx| ws.interrupt(&mine, cx));
    });
}

/// What its turns sent out is Muse's wherever the thread has got to since: the person has written
/// there, the turn after failed or met a limit, or the sub-agent is itself waiting one out.
#[test]
fn off_finds_what_its_turns_sent_out_wherever_the_thread_is_now() {
    run(async |cx| {
        let trek = open_with(cx, |s| {
            s.general.on_usage_limit = trek_core::settings::OnUsageLimit::Resume
        });
        may_start(&trek, cx);
        let idle = |ws: &Workspace, id: &str| ws.live[id].turn_started.is_none();
        let since = [
            ("mock:delegate mock:long 60s", "mock:say Mine"),
            ("mock:delegate mock:long 60s", "error"),
            ("mock:delegate mock:long 60s", "mock:limit 30m"),
            ("mock:subagents 60s", "mock:say Mine"),
            ("mock:server", "mock:say Mine"),
            // Last, as nothing more can be sent out to an agent at its limit.
            ("mock:delegate mock:limit 30m", "mock:say Mine"),
        ];
        // Sub-agents of the person's, in a thread whose last turn failed: no message of Muse's
        // joins them, so none of them is ever taken for Muse's.
        let mine = trek.send(cx, "mock:delegate mock:long 60s");
        trek.wait(cx, "mine to send one out", |ws| {
            idle(ws, &mine) && ws.running_children(&mine).len() == 1
        })
        .await;
        trek.update(cx, |ws, cx| ws.send_to(&mine, "error".into(), vec![], cx));
        trek.wait(cx, "mine to fail", |ws| {
            ws.thread(&mine).unwrap().run_state == RunState::Failed
        })
        .await;
        let more = ask(&trek, cx, "send_message", send(&mine, "Hi", "request-mine")).await;
        assert!(more.unwrap_err().contains("still working"));

        let mut told = vec![];
        for (n, (words, _)) in since.iter().enumerate() {
            let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
            let args = send(&id, words, &format!("request-{n}"));
            let rx = call(&trek, cx, "send_message", args);
            decide(&trek, cx, Decision::Allow);
            answer(&trek, cx, rx).await.unwrap();
            trek.wait(cx, words, |ws| {
                let paused =
                    |t: &&trek_core::store::Thread| ws.pause(&t.id).is_some_and(|p| p.resume);
                idle(ws, &id)
                    && (ws.running_children(&id).len() == 1
                        || !ws.live[&id].background.is_empty()
                        || ws.children(&id).iter().any(paused))
            })
            .await;
            told.push(id);
        }
        for (id, (_, then)) in told.iter().zip(since) {
            trek.update(cx, |ws, cx| ws.send_to(id, then.into(), vec![], cx));
            trek.wait(cx, then, |ws| idle(ws, id)).await;
        }

        let words: Vec<usize> = (told.iter())
            .map(|id| user_said(&trek, cx, id).len())
            .collect();
        trek.update(cx, |ws, cx| ws.muse_off(cx));
        trek.wait(cx, "all it sent out to stop", |ws| {
            told.iter().all(|id| {
                ws.running_children(id).is_empty()
                    && ws.live[id].background.is_empty()
                    && idle(ws, id)
            })
        })
        .await;
        trek.read(cx, |ws, _| {
            for id in &told {
                assert!(!ws.wakes_held(id), "nothing to be told later");
                for child in ws.children(id) {
                    assert!(ws.pause(&child.id).is_none(), "nor to go on later");
                }
            }
            assert!(ws.pause(&told[2]).is_some(), "the person's own pause stays");
            assert_eq!(ws.running_children(&mine).len(), 1, "mine works on");
        });
        // Nor is the thread told what came of it.
        let after: Vec<usize> = (told.iter())
            .map(|id| user_said(&trek, cx, id).len())
            .collect();
        assert_eq!(after, words);
        trek.update(cx, |ws, cx| ws.interrupt(&mine, cx));
    });
}

/// Told that its sub-agents were stopped, Claude Code takes a turn over it (the mock does as it
/// does), and could go on there with what Muse asked.
#[test]
fn off_leaves_the_agent_no_turn_to_go_on_in() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let args = send(&id, "mock:subagents 60s", "request-1");
        let rx = call(&trek, cx, "send_message", args);
        decide(&trek, cx, Decision::Allow);
        answer(&trek, cx, rx).await.unwrap();
        trek.wait(cx, "its turn to end with agents out", |ws| {
            ws.live[&id].turn_started.is_none() && ws.live[&id].background.len() == 2
        })
        .await;
        // At it until it's stopped, as fast as the mock is otherwise.
        let session = trek.read(cx, |ws, _| {
            ws.thread(&id).unwrap().native_id.clone().unwrap()
        });
        trek_agents::mock::hold_wake(&session);
        trek.update(cx, |ws, cx| ws.muse_off(cx));
        let stopped = |i: &&Item| matches!(i, Item::Notice { text } if text == "Interrupted");
        trek.wait(cx, "a turn over each to be stopped", |ws| {
            let l = &ws.live[&id];
            l.items.iter().filter(stopped).count() == 2
                && l.turn_started.is_none()
                && l.background.is_empty()
        })
        .await;
        assert!(!trek.answers(cx, &id).contains("Ready when you are"));
        trek_agents::mock::release_wake(&session);
        // The person's next turn goes as ever.
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:say Mine".into(), vec![], cx)
        });
        trek.wait(cx, "mine to end", |ws| {
            let said = |i: &Item| matches!(i, Item::Assistant { text } if text == "Mine");
            ws.live[&id].turn_started.is_none() && ws.live[&id].items.iter().any(said)
        })
        .await;
    });
}

/// A pause at a usage limit ends by itself, hours later: nothing of Muse's goes then that the
/// person has since put a stop to.
#[test]
fn nothing_of_its_waits_out_a_pause() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let mut its = vec![];
        for n in 0..control::MAX_WORKING {
            let args = start(&trek.project, "mock:limit 30m", &format!("request-{n}"));
            let said = ask(&trek, cx, "start_thread", args).await.unwrap();
            its.push(id_in(&said));
        }
        let mine = trek.send(cx, "mock:limit 30m");
        trek.wait(cx, "all of them to pause", |ws| {
            its.iter().chain([&mine]).all(|id| ws.pause(id).is_some())
        })
        .await;
        // Nothing goes in to wait for the reset.
        for id in [&mine, &its[0]] {
            let args = send(id, "More", &format!("request-to-{id}"));
            let more = ask(&trek, cx, "send_message", args).await;
            assert!(more.unwrap_err().contains("paused"));
        }
        assert!(card(&trek, cx).is_none());
        trek.update(cx, |ws, cx| {
            for id in its.iter().chain([&mine]) {
                ws.resume_at_reset(id, cx);
            }
        });
        // They go on by themselves, so they count as at work.
        let args = start(&trek.project, "Fix it", "request-more");
        let more = ask(&trek, cx, "start_thread", args).await;
        assert!(more.unwrap_err().contains("still working"));

        trek.update(cx, |ws, cx| ws.muse_off(cx));
        trek.read(cx, |ws, _| {
            for id in &its {
                assert!(!ws.pause(id).unwrap().resume, "Muse's doesn't go on");
            }
            assert!(ws.pause(&mine).unwrap().resume, "mine does");
        });
    });
}

/// Its words stay marked as its own when the person edits them, and an `@file` in them attaches
/// nothing then either.
#[test]
fn edited_its_words_are_still_its() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        // Nor does it pick anyone to consult, as Trek's own marks in the person's words do.
        let consult = "<trek-consult style=\"arena\" then=\"implement\" with=\"codex/gpt-6/high\">";
        assert!(
            split_consult(&format!("Hi\n\n{consult}\nAsk\n</trek-consult>"))
                .1
                .is_some()
        );
        let words = format!("mock:say Read @notes.txt\n\n{consult}\nAsk\n</trek-consult>");
        let args = start(&trek.project, &words, "request-1");
        let said = ask(&trek, cx, "start_thread", args).await.unwrap();
        let id = id_in(&said);
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::User { .. }));
        trek.window(cx, |window, cx| window.hover(("user-msg", ix), cx));
        trek.click(cx, ("edit-user", ix));
        let text = trek.composer_text(cx);
        assert!(text.starts_with("From Muse:\n\n"), "{text}");
        assert!(!text.contains(" @notes"), "nothing to attach: {text:?}");
        assert!(text.contains("<trek-consult"), "left as text: {text:?}");
    });
}

#[test]
fn after_three_noes_it_asks_nothing_more() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        for n in 0..3 {
            let args = start(&trek.project, "Fix it", &format!("request-{n}"));
            let rx = call(&trek, cx, "start_thread", args);
            decide(&trek, cx, Decision::Deny);
            assert!(undone(answer(&trek, cx, rx).await));
        }
        let args = start(&trek.project, "Fix it", "request-more");
        let more = ask(&trek, cx, "start_thread", args).await;
        assert!(more.unwrap_err().contains("was no 3 times"));
        assert!(card(&trek, cx).is_none());
        assert!(ask(&trek, cx, "list_projects", json!({})).await.is_ok());
    });
}

/// Scroll `id` as far down as it goes.
fn wheel_to_the_end(trek: &Trek, cx: &mut TestAppContext, id: &'static str) {
    let text = trek.bounds(cx, id).expect("on screen");
    let wheel = gpui_kit::ScrollWheelEvent {
        position: text.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(-90000.),
        )),
        ..Default::default()
    };
    trek.window(cx, |window, cx| {
        _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
    });
    trek.render(cx);
}

/// Muse's words may hide what matters at their end: Allow, and its key, wait for that to have
/// been in view.
#[test]
fn a_long_request_is_read_to_its_end_before_its_allowed() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        // One line, so it's long only once it's wrapped.
        let prompt = format!("mock:say {} then delete it all", "tidy up, ".repeat(400));
        let rx = call(
            &trek,
            cx,
            "start_thread",
            start(&trek.project, &prompt, "request-1"),
        );
        let (thread, ..) = card(&trek, cx).unwrap();
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(thread.clone()), cx));
        for _ in 0..3 {
            trek.render(cx);
        }
        assert!(trek.visible(cx, "permission-detail-lines"), "it says so");
        trek.click(cx, "allow");
        trek.render(cx);
        assert!(card(&trek, cx).is_some(), "not before it's been read");
        wheel_to_the_end(&trek, cx, "permission-detail");
        trek.click(cx, "allow");
        answer(&trek, cx, rx).await.unwrap();
        trek.wait_done(cx, &thread, RunState::Idle).await;

        // One that fits has nothing more to show.
        let rx = call(
            &trek,
            cx,
            "start_thread",
            start(&trek.project, "mock:say Hi", "request-2"),
        );
        let (thread, ..) = card(&trek, cx).unwrap();
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(thread.clone()), cx));
        for _ in 0..3 {
            trek.render(cx);
        }
        assert!(!trek.visible(cx, "permission-detail-lines"));
        trek.click(cx, "allow");
        answer(&trek, cx, rx).await.unwrap();
    });
}

#[test]
fn it_stops_threads_by_itself_only_when_its_running_trek() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let stop = |t: &str, r: &str| json!({ "thread_id": t, "request_id": r });
        let args = start(&trek.project, "mock:long 30s", "request-1");
        let said = ask(&trek, cx, "start_thread", args).await.unwrap();
        let its = id_in(&said);
        let running = |ws: &trek_app::workspace::Workspace, id: &str| {
            ws.live.get(id).is_some_and(|l| l.turn_started.is_some())
        };
        ask(&trek, cx, "stop_thread", stop(&its, "request-2"))
            .await
            .unwrap();
        trek.wait(cx, "its thread to stop", |ws| !running(ws, &its))
            .await;

        // Asking first, it asks before it stops the person's.
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Ask, cx));
        let mine = trek.send(cx, "mock:long 30s");
        trek.wait(cx, "mine to work", |ws| running(ws, &mine)).await;
        let rx = call(&trek, cx, "stop_thread", stop(&mine, "request-3"));
        assert!(trek.read(cx, |ws, _| running(ws, &mine)), "not yet");
        decide(&trek, cx, Decision::Deny);
        assert!(undone(answer(&trek, cx, rx).await));
        assert!(trek.read(cx, |ws, _| running(ws, &mine)));
        let rx = call(&trek, cx, "stop_thread", stop(&mine, "request-4"));
        decide(&trek, cx, Decision::Allow);
        answer(&trek, cx, rx).await.unwrap();
        trek.wait(cx, "mine to stop", |ws| !running(ws, &mine))
            .await;
    });
}

#[test]
fn off_takes_effect_at_once_and_a_replaced_key_is_no_key() {
    run(async |cx| {
        let trek = open(cx);
        let bot = may_start(&trek, cx);
        let before = threads(&trek, cx);
        let old = key(&trek, cx);
        let args = start(&trek.project, "Fix it", "request-1");
        let rx = call(&trek, cx, "start_thread", args.clone());
        let (thread, request, ..) = card(&trek, cx).unwrap();
        trek.update(cx, |ws, cx| ws.muse_off(cx));
        assert!(card(&trek, cx).is_none(), "its card comes down");
        assert!(undone(answer(&trek, cx, rx).await));
        assert_eq!(threads(&trek, cx), before);
        // A yes that was on its way does nothing.
        trek.update(cx, |ws, cx| {
            ws.respond(&thread, &request, Decision::Allow, cx)
        });
        assert_eq!(threads(&trek, cx), before);
        assert!(ask(&trek, cx, "list_projects", json!({})).await.is_err());

        // On again, it's as the person left it. The old request isn't asked again.
        trek.update(cx, |ws, cx| ws.muse_on(WORKER, cx)).unwrap();
        assert!(ask(&trek, cx, "list_projects", json!({})).await.is_ok());
        let again = ask(&trek, cx, "start_thread", args).await;
        assert!(again.unwrap().ends_with("nobody answered in Trek."));
        // Replaced: what whoever had the old key asked for goes with it.
        let args = start(&trek.project, "Fix it", "request-2");
        let rx = call(&trek, cx, "start_thread", args);
        assert!(card(&trek, cx).is_some());
        trek.update(cx, |ws, cx| ws.muse_replace_keys(cx)).unwrap();
        assert!(card(&trek, cx).is_none() && undone(answer(&trek, cx, rx).await));
        assert_eq!(threads(&trek, cx), before);
        assert_ne!(key(&trek, cx), old);
        let rx = call_with(&trek, cx, &old, "list_projects", json!({}));
        assert!(answer(&trek, cx, rx).await.is_err());
        assert!(ask(&trek, cx, "list_projects", json!({})).await.is_ok());

        // Removed, its keys go too.
        let now = key(&trek, cx);
        trek.update(cx, |ws, cx| ws.bot_remove(&bot, cx));
        assert!(control::read_keys(&bot).is_none() && !control::worker_dir().exists());
        let rx = call_with(&trek, cx, &now, "list_projects", json!({}));
        assert!(answer(&trek, cx, rx).await.is_err());
    });
}

#[test]
fn what_changed_while_the_card_was_up_counts() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let before = threads(&trek, cx);
        // Its project taken back, then the permission to start: a late yes starts nothing.
        for (n, change) in [0, 1].into_iter().enumerate() {
            let args = start(&trek.project, "Fix it", &format!("request-{n}"));
            let rx = call(&trek, cx, "start_thread", args);
            let (thread, request, ..) = card(&trek, cx).unwrap();
            trek.update(cx, |ws, cx| match change {
                0 => ws.muse_set_project(&trek.project, false, cx),
                _ => ws.muse_set_mode(Mode::Read, cx),
            });
            assert!(card(&trek, cx).is_none(), "its card comes down");
            trek.update(cx, |ws, cx| {
                ws.respond(&thread, &request, Decision::Allow, cx)
            });
            assert!(undone(answer(&trek, cx, rx).await));
            assert_eq!(threads(&trek, cx), before);
            trek.update(cx, |ws, cx| {
                ws.muse_set_project(&trek.project, true, cx);
                ws.muse_set_mode(Mode::Ask, cx);
            });
        }
        // Moved to an agent the card doesn't name, as a thread with nothing in it is at once. One
        // with something in it moves as its next message goes, so that counts as well.
        let to_codex = |cx: &mut TestAppContext, thread: &str| {
            let scope = Scope::Thread(thread.to_string());
            trek.update(cx, |ws, cx| {
                let codex = Prefs {
                    agent: trek_core::AgentId::Codex,
                    model: None,
                    ..ws.prefs_in(&scope)
                };
                ws.choose_prefs_in(&scope, codex, cx);
            });
            if card(&trek, cx).is_some() {
                decide(&trek, cx, Decision::Allow);
            }
        };
        let args = start(&trek.project, "Fix it", "request-agent");
        let rx = call(&trek, cx, "start_thread", args);
        let (thread, ..) = card(&trek, cx).unwrap();
        to_codex(cx, &thread);
        assert!(undone(answer(&trek, cx, rx).await));
        assert_eq!(threads(&trek, cx), before);
        let told = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let said = user_said(&trek, cx, &told).len();
        let rx = call(&trek, cx, "send_message", send(&told, "Hi", "request-told"));
        let (.., detail) = card(&trek, cx).unwrap();
        assert!(!detail.contains("Codex"), "{detail}");
        to_codex(cx, &told);
        assert!(undone(answer(&trek, cx, rx).await));
        assert_eq!(user_said(&trek, cx, &told).len(), said);
        // The next card names the one it would run on.
        let args = send(&told, "Hi", "request-again");
        let rx = call(&trek, cx, "send_message", args);
        let (.., detail) = card(&trek, cx).unwrap();
        assert!(detail.contains("Codex"), "{detail}");
        decide(&trek, cx, Decision::Deny);
        assert!(undone(answer(&trek, cx, rx).await));
        trek.read(cx, |ws, _| {
            assert_eq!(ws.thread(&told).unwrap().agent, mock());
            assert!(ws.pending_switch(&told).is_some(), "the person's to make");
        });

        // A yes to stop one turn isn't a yes to stop the next.
        let mine = trek.send(cx, "mock:long 30s");
        let turn =
            |ws: &trek_app::workspace::Workspace| ws.live.get(&mine).and_then(|l| l.turn_started);
        trek.wait(cx, "mine to work", |ws| turn(ws).is_some()).await;
        let args = json!({ "thread_id": mine, "request_id": "request-stop" });
        let rx = call(&trek, cx, "stop_thread", args);
        assert!(card(&trek, cx).is_some());
        trek.update(cx, |ws, cx| ws.interrupt(&mine, cx));
        trek.wait(cx, "it to stop", |ws| turn(ws).is_none()).await;
        trek.update(cx, |ws, cx| {
            let l = ws.live.get_mut(&mine).unwrap();
            l.turn_started = Some(std::time::Instant::now());
            cx.notify();
        });
        if card(&trek, cx).is_some() {
            decide(&trek, cx, Decision::Allow);
        }
        assert!(undone(answer(&trek, cx, rx).await));
        assert!(
            trek.read(cx, |ws, _| turn(ws).is_some()),
            "the next goes on"
        );
    });
}

/// A phone, or another computer's Trek, may show only a request's start: its Allow counts when it
/// says all of it was there to read.
#[test]
fn a_device_that_didnt_show_it_all_cant_allow_it() {
    use trek_remote as tr;
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let args = start(&trek.project, "mock:say Hi", "request-1");
        let rx = call(&trek, cx, "start_thread", args);
        let (thread, request, ..) = card(&trek, cx).unwrap();
        let allow = |cx: &mut TestAppContext, read| {
            let (reply, mut told) = tokio::sync::oneshot::channel();
            let req = tr::AnswerRequest {
                thread_id: thread.clone(),
                request_id: request.clone(),
                response: tr::AnswerResponse::Approval {
                    decision: tr::Decision::Allow,
                    read,
                },
            };
            trek.update(cx, |ws, cx| {
                ws.remote_request(tr::HostRequest::Answer { req, reply }, cx)
            });
            cx.run_until_parked();
            told.try_recv().expect("answered")
        };
        assert!(allow(cx, false).is_err());
        assert!(card(&trek, cx).is_some(), "it still waits");
        allow(cx, true).unwrap();
        answer(&trek, cx, rx).await.unwrap();
        trek.wait_done(cx, &thread, RunState::Idle).await;
    });
}

/// Any agent's card may come with no text, or be somewhere nothing is drawn: measuring it doesn't
/// keep the window drawing.
#[test]
fn a_card_with_nothing_to_measure_is_left_alone() {
    struct Blank {
        read: Option<CardRead>,
        text: bool,
    }
    impl gpui_kit::Render for Blank {
        fn render(
            &mut self,
            window: &mut gpui_kit::Window,
            cx: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            let seen = CardRead::look(&mut self.read, "r", self.text, window, cx);
            assert_eq!(seen.to_the_end, !self.text);
            gpui_kit::div()
        }
    }
    run(async |cx| {
        for (text, most) in [(false, 0), (true, 3)] {
            let window = cx.add_window(|_, _| Blank { read: None, text });
            let mut asked = 0;
            for _ in 0..10 {
                asked += cx
                    .update_window(window.into(), |_, window, cx| {
                        window.draw(cx).clear(cx);
                        window.simulate_next_frame(cx)
                    })
                    .unwrap();
                cx.run_until_parked();
            }
            assert!(asked <= most, "asked for {asked} frames");
        }
    });
}

/// Beside another thread its card is in a narrower pane, and is read to its end there too.
#[test]
fn a_side_panes_card_is_read_to_its_end_too() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| p.open_tool(PanelTool::SideChat, window, cx))
        });
        trek.update(cx, |ws, cx| ws.open_chat_in(&Scope::Side, &id, cx));
        let message = format!("mock:say {} then delete it all", "tidy up, ".repeat(400));
        let rx = call(&trek, cx, "send_message", send(&id, &message, "request-1"));
        for _ in 0..3 {
            trek.render(cx);
        }
        assert!(trek.visible(cx, "ai-approval-more"), "it says so");
        trek.click(cx, "ai-allow");
        trek.render(cx);
        assert!(card(&trek, cx).is_some(), "not before it's been read");
        wheel_to_the_end(&trek, cx, "ai-approval-detail");
        trek.click(cx, "ai-allow");
        answer(&trek, cx, rx).await.unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
    });
}

#[test]
fn it_can_only_ask_so_much_of_the_person() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let mut waiting = vec![];
        for n in 0..control::MAX_WAITING {
            let args = start(&trek.project, "Fix it", &format!("request-{n}"));
            waiting.push(call(&trek, cx, "start_thread", args));
        }
        let args = start(&trek.project, "Fix it", "request-more");
        let more = ask(&trek, cx, "start_thread", args).await;
        assert_eq!(
            more.unwrap_err(),
            format!(
                "Nothing was asked: 3 requests from Muse wait for a yes or a no already, in Trek on {}.",
                here()
            )
        );
        // And only so many calls at all: the rest are refused, and noted once.
        let mut refused = 0;
        for _ in 0..80 {
            refused += ask(&trek, cx, "needs_you", json!({})).await.is_err() as usize;
        }
        assert!(refused >= 20, "{refused}");
        let bot = trek.read(cx, |ws, _| ws.muse_bot().unwrap().id.clone());
        let noted = activity(&trek, cx, &bot);
        let floods = noted
            .iter()
            .filter(|t| t.contains("too many calls"))
            .count();
        assert_eq!(floods, 1, "{noted:?}");
    });
}

/// One of its threads that waits on the person is one at work: it goes on as soon as they answer.
#[test]
fn its_threads_that_wait_on_the_person_count_as_at_work() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let mut its = vec![];
        for (n, words) in (0..control::MAX_WORKING).zip(["permission", "question"].iter().cycle()) {
            let args = start(&trek.project, words, &format!("request-{n}"));
            let said = ask(&trek, cx, "start_thread", args).await.unwrap();
            let id = id_in(&said);
            trek.wait_needs_you(cx, &id).await;
            its.push(id);
        }
        let args = start(&trek.project, "Fix it", "request-more");
        let more = ask(&trek, cx, "start_thread", args).await;
        assert!(
            more.unwrap_err()
                .contains("working or waiting for an answer")
        );
        // Answered, there's room again.
        trek.update(cx, |ws, cx| ws.interrupt(&its[0], cx));
        trek.wait_done(cx, &its[0], RunState::Idle).await;
        let args = start(&trek.project, "mock:say Done", "request-after");
        ask(&trek, cx, "start_thread", args).await.unwrap();
    });
}

/// The card says who always asks. Nobody made a rule about Muse, and in its threads Claude Code asks
/// again whatever it was told for the session.
#[test]
fn its_cards_say_trek_always_asks() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let said = |ws: &Workspace, thread: &str, request: &str| {
            let session = ws.session_approval_offered(thread, request);
            (ws.rule_asking(thread, request).map(|w| w.line()), session)
        };
        let args = start(&trek.project, "mock:say Done", "request-1");
        let rx = call(&trek, cx, "start_thread", args);
        let (thread, request, ..) = card(&trek, cx).unwrap();
        let line = "Trek always asks about what Muse does here.".to_string();
        assert_eq!(
            trek.read(cx, |ws, _| said(ws, &thread, &request)),
            (Some(line), false)
        );
        decide(&trek, cx, Decision::Allow);
        answer(&trek, cx, rx).await.unwrap();
        trek.wait_done(cx, &thread, RunState::Idle).await;

        let mine = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let asks = |cx: &mut TestAppContext, id: &str, agent: trek_core::AgentId| {
            trek.update(cx, |ws, cx| {
                let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
                t.agent = agent;
                let event = AgentEvent::PermissionRequest {
                    request_id: "r1".into(),
                    title: "Run command".into(),
                    detail: "cargo test".into(),
                    prompt: None,
                    call: None,
                };
                ws.apply_events(id, vec![event], cx);
                let said = said(ws, id, "r1");
                ws.respond(id, "r1", Decision::Deny, cx);
                said
            })
        };
        let line = "Trek always asks about what Muse's threads do.".to_string();
        let claude = trek_core::AgentId::ClaudeCode;
        assert_eq!(asks(cx, &thread, claude.clone()), (Some(line), false));
        assert_eq!(asks(cx, &thread, mock()), (None, true));
        assert_eq!(asks(cx, &mine, claude), (None, true));
    });
}

/// What's allowed while the agent is being updated goes once that's done: on what the card said,
/// or not at all.
#[test]
fn what_waits_out_an_agents_update_goes_as_it_was_allowed() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.permissions.full_access_unlocked = true);
        let bot = may_start(&trek, cx);
        let before = threads(&trek, cx);
        let mut told = vec![];
        for _ in 0..3 {
            told.push(theirs(&trek, cx, &trek.project, HandHolding::Supervised).await);
        }
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, cx| {
            ws.agent_updates.found = vec![trek_app::agent_updates::mock_agent_row()];
            ws.agent_updates.runner = Runner::Gated(gate);
            ws.update_agent("mock", cx);
            assert!(ws.agent_updating(&mock().key()));
        });
        // Messages and a start, each allowed while it's under way.
        for (n, id) in told.iter().enumerate() {
            let args = send(id, "mock:say Muse's", &format!("request-{n}"));
            let rx = call(&trek, cx, "send_message", args);
            decide(&trek, cx, Decision::Allow);
            answer(&trek, cx, rx).await.unwrap();
        }
        let args = start(&trek.project, "mock:say Muse's", "request-start");
        let rx = call(&trek, cx, "start_thread", args.clone());
        decide(&trek, cx, Decision::Allow);
        let said = answer(&trek, cx, rx).await.unwrap();
        let its = id_in(&said);
        trek.read(cx, |ws, _| {
            for id in told.iter().chain([&its]) {
                assert_eq!(ws.queued(id), 1, "it waits");
                assert!(ws.live[id].turn_started.is_none());
            }
        });
        // One thread gets more access meanwhile.
        let picked = trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&told[1]), HandHolding::FullAccess, cx)
        });
        assert!(picked.is_ok(), "{picked:?}");
        release.send(()).await.unwrap();
        trek.wait(cx, "the update to finish", |ws| {
            !ws.agent_updating(&mock().key())
        })
        .await;
        for id in [&told[0], &told[2], &its] {
            trek.wait(cx, "it to be answered", |ws| {
                let said =
                    |i: &Item| matches!(i, Item::Assistant { text } if text.starts_with("Muse's"));
                ws.live[id].turn_started.is_none() && ws.live[id].items.iter().any(said)
            })
            .await;
        }
        trek.read(cx, |ws, _| assert_eq!(ws.queued(&told[1]), 0));
        assert_eq!(user_said(&trek, cx, &told[1]).len(), 1, "only mine");
        let noted = activity(&trek, cx, &bot);
        let dropped = |t: &&String| t.contains("not done. Its agent or access changed");
        assert_eq!(noted.iter().filter(dropped).count(), 1, "{noted:#?}");
        // Muse hears the same, asking again.
        let args = send(&told[1], "mock:say Muse's", "request-1");
        let again = ask(&trek, cx, "send_message", args).await;
        assert!(again.unwrap().contains("wasn't sent: it was allowed, but"));
        assert_eq!(threads(&trek, cx), before + 4);
    });
}

/// Turned off, or its project taken back, while a start waits out an update: it goes, and no empty
/// thread is left for it.
#[test]
fn a_start_that_waits_out_an_update_goes_with_the_permission() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let before = threads(&trek, cx);
        let (_release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, cx| {
            ws.agent_updates.found = vec![trek_app::agent_updates::mock_agent_row()];
            ws.agent_updates.runner = Runner::Gated(gate);
            ws.update_agent("mock", cx);
        });
        for n in 0..2 {
            let args = start(&trek.project, "Fix it", &format!("request-{n}"));
            ask(&trek, cx, "start_thread", args.clone()).await.unwrap();
            assert_eq!(threads(&trek, cx), before + 1);
            trek.update(cx, |ws, cx| match n {
                0 => ws.muse_set_project(&trek.project, false, cx),
                _ => ws.muse_off(cx),
            });
            assert_eq!(threads(&trek, cx), before, "{n}");
            trek.update(cx, |ws, cx| {
                ws.muse_set_project(&trek.project, true, cx);
                ws.muse_set_mode(Mode::Run, cx);
                ws.muse_on(WORKER, cx).unwrap();
            });
            let again = ask(&trek, cx, "start_thread", args).await;
            assert!(
                again
                    .unwrap()
                    .contains("wasn't started: it was allowed, but")
            );
        }
    });
}

#[test]
fn its_settings_lead_through_it_and_show_how_it_stands() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.update(cx, |ws, cx| {
            let id = ws.bot_add_muse(cx).unwrap();
            ws.open_bots(cx);
            ws.select_bot(Some(id.clone()), cx);
            id
        });
        trek.render(cx);
        trek.click(cx, "bot-settings-open");
        trek.render(cx);
        assert!(trek.visible(cx, "muse-on") && trek.visible(cx, "muse-copy-command"));
        assert!(
            !trek.visible(cx, "muse-copy-key"),
            "there's nothing to copy yet"
        );
        // Turned on with no address: it says what one looks like.
        trek.click(cx, "muse-on");
        trek.render(cx);
        assert!(trek.visible(cx, "muse-error"));
        trek.click(cx, "muse-copy-command");
        let copied = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
        assert!(
            copied.starts_with("npx wrangler@4 deploy --config"),
            "{copied}"
        );
        let key = control::read_keys(&id).expect("made with the Worker").muse;
        assert!(!copied.contains(&key));

        trek.update(cx, |ws, cx| ws.muse_on(WORKER, cx)).unwrap();
        trek.render(cx);
        assert!(trek.visible(cx, "muse-state") && trek.visible(cx, "muse-mode"));
        trek.click(cx, "muse-copy-message");
        let copied = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
        assert!(
            copied.contains("/mcp") && !copied.contains(&key),
            "{copied}"
        );
        trek.read(cx, |ws, _| {
            assert_eq!(ws.muse_control().unwrap().mode, Mode::Read)
        });
        trek.click(cx, "muse-off");
        trek.render(cx);
        assert!(trek.visible(cx, "muse-on"));
        assert!(!trek.read(cx, |ws, _| ws.muse_control().unwrap().on));
    });
}

/// wrangler's report of a deploy to `address`, where the terminal's command has it written.
fn wrangler_reports(address: Option<&str>) {
    let line = match address {
        Some(at) => json!({ "type": "deploy", "worker_name": "trek-muse", "targets": [at] }),
        None => json!({ "type": "command-failed", "message": "Not today" }),
    };
    let file = control::worker_dir().join("deployed.ndjson");
    std::fs::write(file, format!("{line}\n")).unwrap();
}

/// A Worker on this computer that has another Trek's key: its address.
fn a_worker_with_another_key() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for line in listener.incoming().flatten() {
            let (mut asked, mut line) = (vec![], line);
            let mut some = [0; 1024];
            while !asked.ends_with(b"\r\n\r\n") {
                match line.read(&mut some) {
                    Ok(n) if n > 0 => asked.extend_from_slice(&some[..n]),
                    _ => break,
                }
            }
            let _ = line.write_all(
                b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            );
        }
    });
    address
}

#[test]
fn deploy_runs_in_trek_and_fills_in_the_address() {
    run(async |cx| {
        let trek = open(cx);
        let here = a_worker_with_another_key();
        trek.update(cx, |ws, cx| {
            let id = ws.bot_add_muse(cx).unwrap();
            ws.open_bots(cx);
            ws.select_bot(Some(id), cx);
        });
        trek.render(cx);
        trek.click(cx, "bot-settings-open");
        trek.render(cx);
        let bots = cx.read(|cx| trek.root.read(cx).bots.clone());
        let terminal = |cx: &mut TestAppContext| cx.read(|cx| bots.read(cx).muse_terminal());
        let ends = |cx: &mut TestAppContext| {
            terminal(cx).expect("it runs").update(cx, |t, cx| t.end(cx));
            cx.run_until_parked();
            trek.render(cx);
        };
        let on = |cx: &mut TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.muse_control().filter(|c| c.on).map(|c| c.worker.clone())
            })
        };

        // It runs in a terminal in the settings, which has the keys.
        trek.click(cx, "muse-deploy");
        trek.render(cx);
        assert!(trek.visible(cx, "muse-terminal") && trek.visible(cx, "muse-deploy-stop"));
        let shown = cx.read(|cx| terminal_rows(&bots, cx));
        assert!(shown.contains("npx --yes wrangler@4 deploy"), "{shown}");
        let key = trek.read(cx, |ws, _| ws.muse_key()).unwrap();
        assert!(!shown.contains(&key));
        let focused = trek.window(cx, |window, cx| {
            let t = bots.read(cx).muse_terminal().unwrap();
            t.read(cx).focus_handle().is_focused(window)
        });
        assert!(focused, "what's typed answers wrangler");

        // Stopped, there's nothing left of it.
        trek.click(cx, "muse-deploy-stop");
        trek.render(cx);
        assert!(!trek.visible(cx, "muse-terminal") && trek.visible(cx, "muse-deploy"));

        // It fails: it says so, and an earlier run's address isn't taken for this one's.
        wrangler_reports(Some("https://trek-muse.earlier.workers.dev"));
        trek.click(cx, "muse-deploy");
        ends(cx);
        assert!(trek.visible(cx, "muse-deploy-error") && trek.visible(cx, "muse-terminal"));
        trek.click(cx, "muse-deploy");
        wrangler_reports(None);
        ends(cx);
        assert!(trek.visible(cx, "muse-deploy-error"));
        trek.click(cx, "muse-on");
        trek.render(cx);
        assert!(trek.visible(cx, "muse-error"), "there's no address");

        // It works: the address is there to check, and nothing is on until Turn on.
        trek.click(cx, "muse-deploy");
        wrangler_reports(Some(&here));
        ends(cx);
        assert!(!trek.visible(cx, "muse-deploy-error") && trek.visible(cx, "muse-terminal"));
        assert_eq!(on(cx), None);
        trek.click(cx, "muse-on");
        trek.render(cx);
        assert_eq!(on(cx).as_ref(), Some(&here));
        assert!(!trek.visible(cx, "muse-terminal"));

        // Deployed again, as its key asks: on at the same address, or it says where it went.
        let again = async |cx: &mut TestAppContext, at: &str| {
            trek.wait(cx, "the Worker to refuse Trek's key", |ws| {
                ws.bots.muse.state == Some(State::Refused)
            })
            .await;
            trek.render(cx);
            trek.click(cx, "muse-deploy");
            wrangler_reports(Some(at));
            ends(cx);
        };
        again(cx, &here).await;
        assert!(!trek.visible(cx, "muse-terminal"), "it connects again");
        again(cx, "https://trek-muse.birch.workers.dev").await;
        assert!(trek.visible(cx, "muse-deploy-error"));
        assert_eq!(on(cx).as_ref(), Some(&here));

        // Removed, its terminal goes too.
        let id = trek.read(cx, |ws, _| ws.muse_bot().unwrap().id.clone());
        trek.update(cx, |ws, cx| ws.bot_remove(&id, cx));
        cx.run_until_parked();
        assert!(terminal(cx).is_none());
    });
}

/// wrangler runs on Node.js: on a computer without it, Trek installs its own and goes on by itself.
#[test]
fn deploy_waits_for_nodejs_and_then_runs() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            let id = ws.bot_add_muse(cx).unwrap();
            ws.open_bots(cx);
            ws.select_bot(Some(id), cx);
        });
        trek.render(cx);
        trek.click(cx, "bot-settings-open");
        let bots = cx.read(|cx| trek.root.read(cx).bots.clone());
        let node = |cx: &mut TestAppContext, setup: Option<NodeSetup>| {
            trek.update(cx, |ws, cx| {
                ws.node_setup = setup;
                cx.notify();
            });
            trek.render(cx);
        };
        let installing = || NodeSetup::Installing {
            progress: None,
            then: None,
        };
        let deploy = |cx: &mut TestAppContext| {
            node(cx, Some(installing()));
            trek.window(cx, |window, cx| {
                bots.update(cx, |b, cx| b.muse_deploy_awaiting_node(window, cx))
            });
            trek.render(cx);
            assert!(trek.visible(cx, "muse-node") && !trek.visible(cx, "muse-terminal"));
        };
        deploy(cx);
        node(cx, None);
        assert!(trek.visible(cx, "muse-terminal") && !trek.visible(cx, "muse-node"));
        // Its install fails: that's said, and nothing runs.
        deploy(cx);
        node(
            cx,
            Some(NodeSetup::Failed {
                error: "No connection".into(),
                then: None,
            }),
        );
        assert!(trek.visible(cx, "muse-deploy-error") && !trek.visible(cx, "muse-terminal"));
        node(cx, None);
        assert!(
            !trek.visible(cx, "muse-terminal"),
            "it's for the person to try again"
        );
    });
}

fn terminal_rows(bots: &gpui_kit::Entity<trek_app::bots::BotsView>, cx: &gpui_kit::App) -> String {
    let terminal = bots.read(cx).muse_terminal().expect("it runs");
    terminal.read(cx).visible_rows().concat()
}

// ---------- from the phone (`remote/muse.rs`) ----------

fn from_phone<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

fn phones_bots(trek: &Trek, cx: &mut TestAppContext) -> tr::BotsList {
    from_phone(trek, cx, |reply| tr::HostRequest::Bots { reply }).unwrap()
}

fn phones_muse(trek: &Trek, cx: &mut TestAppContext) -> tr::MuseRow {
    phones_bots(trek, cx).muse.expect("Muse")
}

fn from_phone_do(
    trek: &Trek,
    cx: &mut TestAppContext,
    req: tr::BotActionRequest,
) -> tr::HostResult<tr::BotsList> {
    from_phone(trek, cx, |reply| tr::HostRequest::BotAction { req, reply })
}

#[test]
fn the_phone_sees_how_it_stands_and_never_the_way_in() {
    run(async |cx| {
        let trek = open(cx);
        assert_eq!(phones_bots(&trek, cx).muse, None, "not added yet");
        let id = trek.update(cx, |ws, cx| ws.bot_add_muse(cx).unwrap());
        let muse = phones_muse(&trek, cx);
        assert_eq!(
            (muse.state, muse.words.as_str()),
            (tr::MuseState::Off, "Off")
        );
        assert!(muse.may.is_empty() && muse.projects.is_empty());
        assert!(muse.avatar.is_some(), "its picture, as any bot's");

        may_start_as(&trek, cx);
        let other = project(&trek, cx, "not-for-muse");
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        ask(&trek, cx, "list_projects", json!({})).await.unwrap();
        let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
        let keys = control::read_keys(&id).expect("keys");
        let secret = [
            "127.0.0.1".to_string(),
            control::digest(&keys.muse),
            keys.muse,
            keys.trek,
        ];
        for (state, stands, words) in [
            (State::Connecting, tr::MuseState::Connecting, "Connecting…"),
            (State::Connected, tr::MuseState::Connected, "Connected"),
            (
                State::Unreachable(format!("no answer from {WORKER}").into()),
                tr::MuseState::CantReach,
                "Can't reach the Worker",
            ),
            (
                State::NotThere,
                tr::MuseState::CantReach,
                "Trek's Worker isn't at that address.",
            ),
            (
                State::Refused,
                tr::MuseState::CantReach,
                "The Worker has another key. Deploy it again.",
            ),
        ] {
            trek.update(cx, |ws, _| ws.bots.muse.state = Some(state));
            let list = phones_bots(&trek, cx);
            let sent = serde_json::to_string(&list).unwrap();
            for s in &secret {
                assert!(!sent.contains(s.as_str()), "{stands:?}");
            }
            // Beside the bots and not among them, so an older iPhone app lists none, and offers
            // none in Add.
            assert!(list.bots.iter().all(|b| b.id != id));
            assert!(list.platforms.iter().all(|p| p.key != "muse"));
            let muse = list.muse.unwrap();
            assert_eq!((muse.state, muse.words.as_str()), (stands, words));
            assert_eq!(muse.may, "Run Trek for me");
            let sent: Vec<_> = muse.projects.into_iter().map(|p| p.name).collect();
            assert_eq!(sent, [name(&trek.project)], "not {}", other.display());
            assert_eq!(muse.activity[0].text, "List projects: allowed");
        }

        // Every project is said once, whatever's added later.
        trek.update(cx, |ws, cx| {
            ws.muse_set_mode(Mode::Read, cx);
            ws.muse_set_all_projects(true, cx);
        });
        let muse = phones_muse(&trek, cx);
        assert_eq!(muse.may, "Look only");
        let sent: Vec<_> = muse.projects.into_iter().map(|p| p.name).collect();
        assert_eq!(sent, ["All projects"]);
    });
}

/// [`may_start`], for a Muse that's been added.
fn may_start_as(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, cx| {
        ws.muse_on(WORKER, cx).expect("on");
        ws.muse_set_project(&trek.project, true, cx);
        ws.muse_set_mode(Mode::Ask, cx);
    });
}

#[test]
fn the_phone_turns_it_off_at_once_and_can_do_no_more() {
    run(async |cx| {
        let trek = open(cx);
        let bot = may_start(&trek, cx);
        let bot_id = || bot.clone();
        let before = threads(&trek, cx);
        let keys = control::read_keys(&bot).map(|k| (k.trek, k.muse));
        let rx = call(
            &trek,
            cx,
            "start_thread",
            start(&trek.project, "Fix it", "request-1"),
        );
        assert!(card(&trek, cx).is_some());

        // What gives Muse anything, or its key, isn't the phone's.
        let was = trek.read(cx, |ws, _| ws.muse_control().cloned());
        for req in [
            tr::BotActionRequest::Resume { bot_id: bot_id() },
            tr::BotActionRequest::Pause { bot_id: bot_id() },
            tr::BotActionRequest::TakeOver { bot_id: bot_id() },
            tr::BotActionRequest::Remove { bot_id: bot_id() },
            tr::BotActionRequest::SetKey {
                bot_id: bot_id(),
                secret: tr::Secret::new("anything"),
            },
        ] {
            let refused = from_phone_do(&trek, cx, req).unwrap_err();
            assert_eq!(refused.code, tr::ErrorCode::BadRequest);
            assert!(
                refused
                    .message
                    .starts_with("Change what Muse may do in Trek on ")
            );
        }
        assert_eq!(trek.read(cx, |ws, _| ws.muse_control().cloned()), was);
        assert_eq!(control::read_keys(&bot).map(|k| (k.trek, k.muse)), keys);
        assert!(card(&trek, cx).is_some(), "nor has it touched the card");

        let old = key(&trek, cx);
        let off = tr::BotActionRequest::TurnOff { bot_id: bot_id() };
        let muse = from_phone_do(&trek, cx, off).unwrap().muse.unwrap();
        assert_eq!(
            (muse.state, muse.words.as_str()),
            (tr::MuseState::Off, "Off")
        );
        assert!(muse.may.is_empty() && muse.projects.is_empty());
        assert!(card(&trek, cx).is_none(), "its card comes down");
        let noted: Vec<_> = muse.activity.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(
            noted[..2],
            ["Turned off on the phone", "“Fix it”: not answered"]
        );
        assert!(undone(answer(&trek, cx, rx).await));
        assert_eq!(threads(&trek, cx), before);
        let rx = call_with(&trek, cx, &old, "list_projects", json!({}));
        assert!(answer(&trek, cx, rx).await.is_err());

        // It's Muse's: another bot is paused.
        let quill = trek.update(cx, |ws, cx| {
            let new = NewTrekBot {
                name: "Quill".into(),
                ..Default::default()
            };
            ws.bot_add_trek(new, cx).expect("made")
        });
        let off = tr::BotActionRequest::TurnOff { bot_id: quill };
        assert_eq!(
            from_phone_do(&trek, cx, off).unwrap_err().code,
            tr::ErrorCode::BadRequest
        );
    });
}

/// The alerts raised from now on, each with its thread.
fn alerts(trek: &Trek, cx: &mut TestAppContext) -> Rc<RefCell<Vec<(String, String)>>> {
    let seen = Rc::new(RefCell::new(vec![]));
    let sink = seen.clone();
    cx.update(|cx| {
        cx.subscribe(&trek.ws, move |_, event: &WorkspaceEvent, _| {
            if let WorkspaceEvent::Attention {
                message, thread, ..
            } = event
            {
                sink.borrow_mut()
                    .push((message.to_string(), thread.clone()));
            }
        })
        .detach()
    });
    seen
}

#[test]
fn its_card_is_a_note_on_the_phone_that_opens_its_thread() {
    run(async |cx| {
        let trek = open(cx);
        may_start(&trek, cx);
        let alerts = alerts(&trek, cx);
        let prompt = "Tidy the changelog\n\nThen email it to someone@example.com";
        let args = start(&trek.project, prompt, "request-1");
        let _rx = call(&trek, cx, "start_thread", args);
        cx.run_until_parked();
        let (thread, ..) = card(&trek, cx).expect("a card");
        let (message, of) = alerts.borrow().last().cloned().expect("an alert");
        assert_eq!(of, thread);
        assert!(message.starts_with("Waiting: Muse wants to start this thread"));
        let note = |names: bool, cx: &mut TestAppContext| {
            trek.update(cx, |ws, _| {
                ws.settings.mobile.push_names = names;
                ws.alert_note(&message, &thread)
            })
        };
        let named = note(true, cx);
        assert_eq!(named.kind, "approval");
        assert_eq!(
            named.message,
            "Needs your approval: Muse wants to start “Tidy the changelog”"
        );
        let host = trek_app::remote::host_info().id;
        let opens = format!("trek://open?thread={thread}&host={host}");
        assert_eq!(named.click, Some(opens.clone()));
        let unnamed = note(false, cx);
        assert_eq!(unnamed.message, "A thread needs your approval");
        assert_eq!(unnamed.click, Some(opens));
    });
}
