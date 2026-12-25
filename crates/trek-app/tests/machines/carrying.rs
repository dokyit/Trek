//! "Continue on Machine B…" (`docs/MULTI-MACHINE.md`, "Continuing a thread on another computer"):
//! a thread's commits and changed files go along, one computer has it at any moment, and what was
//! done there comes back. Refused, cut off or kept there, nothing is lost and it never runs twice.

use super::*;
use common::{during_next_turn, make_repo, toasts};
use std::path::{Path, PathBuf};
use trek_app::machines::carry_sheet;
use trek_app::workspace::carry::{CARRY_ON, CarryBar, CarryReady};
use trek_core::HandHolding;
use trek_core::worktree::git;

const B: &str = "machine-b";

fn write(dir: &Path, file: &str, text: &str) {
    std::fs::write(dir.join(file), text).unwrap();
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_else(|_| "(none)".into())
}

fn record(trek: &Trek, cx: &TestAppContext, id: &str) -> Option<serde_json::Value> {
    trek.read(cx, |ws, _| ws.store.carried().unwrap())
        .into_iter()
        .find(|(t, _)| t == id)
        .map(|(_, data)| serde_json::from_str(&data).unwrap())
}

fn bar(trek: &Trek, cx: &TestAppContext, id: &str) -> Option<CarryBar> {
    trek.read(cx, |ws, _| ws.carry_bar(id))
}

fn cwd(trek: &Trek, cx: &TestAppContext, id: &str) -> PathBuf {
    trek.read(cx, |ws, _| ws.thread(id).unwrap().cwd.clone().unwrap())
}

/// A thread in a repository whose first turn is over.
async fn worked(trek: &Trek, cx: &mut TestAppContext) -> String {
    make_repo(trek, cx);
    let id = trek.send(cx, "tidy the readme");
    trek.wait_done(cx, &id, RunState::Idle).await;
    id
}

async fn arrived(trek: &Trek, cx: &mut TestAppContext, id: &str) -> String {
    trek.wait_explained(
        cx,
        "machine B to have it",
        REAL_TIME_LIMIT,
        |ws| {
            matches!(
                ws.carry_bar(id),
                Some(CarryBar::There { open: Some(_), .. })
            )
        },
        |ws| format!("{:?}", ws.carry_bar(id)),
    )
    .await;
    record(trek, cx, id).unwrap()["there"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn back(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.wait_explained(
        cx,
        "it to be back",
        REAL_TIME_LIMIT,
        |ws| !ws.carry_closed(id),
        |ws| format!("{:?}", ws.carry_bar(id)),
    )
    .await;
}

fn carry(trek: &Trek, cx: &mut TestAppContext, id: &str, host: &str, message: &str) {
    trek.update(cx, |ws, cx| ws.carry_to(id, host, message, cx))
        .expect("it goes");
}

#[test]
fn a_thread_goes_to_another_computer_with_its_files_and_comes_back_with_what_was_done() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        write(&trek.project, "README.md", "hello\nhalf done\n");
        write(&trek.project, "new.txt", "not added yet\n");

        let ws = trek.ws.clone();
        let sent = id.clone();
        trek.window(cx, |window, cx| carry_sheet::open(ws, &sent, B, window, cx));
        trek.wait_until(cx, "the sheet to say what goes", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, "carry-goes")
        })
        .await;
        for part in ["carry-stays", "carry-access", "carry-message"] {
            assert!(trek.visible(cx, part), "{part}");
        }
        trek.click(cx, "carry-go");
        assert!(
            trek.read(cx, |ws, _| ws.carry_closed(&id)),
            "closed here from the click on"
        );
        let there = arrived(&trek, cx, &id).await;
        trek.render(cx);
        assert!(trek.visible(cx, "carry-bar") && trek.visible(cx, "carry-bring-back"));

        // B has the files as they were here, in a folder of its own, uncommitted still.
        let theirs = cwd(&trek, cx, &there);
        assert_ne!(theirs, trek.project);
        assert_eq!(read(&theirs, "README.md"), "hello\nhalf done\n");
        assert_eq!(read(&theirs, "new.txt"), "not added yet\n");
        assert_eq!(
            git(&theirs, &["rev-parse", "HEAD"]).unwrap(),
            git(&trek.project, &["rev-parse", "HEAD"]).unwrap()
        );
        assert!(said(&trek.items(cx, &there), CARRY_ON));

        let rows = trek.items(cx, &id);
        let row = trek.read(cx, |ws, _| {
            rows.iter().find_map(|i| match i {
                Item::Tool { id, detail, .. } => {
                    trek_app::workspace::LineageRow::read(ws, id, detail)
                }
                _ => None,
            })
        });
        let row = row.expect("a row that opens it there");
        assert_eq!(
            (row.label, row.title.as_str()),
            ("Continued on", "Machine B")
        );

        // Nothing runs here meanwhile, whoever asks.
        let seen = toasts(&trek, cx);
        let before = trek.items(cx, &id).len();
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "and here too".into(), vec![], cx)
        });
        cx.run_until_parked();
        assert_eq!(trek.items(cx, &id).len(), before);
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        assert!(
            (seen.borrow().iter()).any(|(m, _)| m.contains("on Machine B now")),
            "{:?}",
            seen.borrow()
        );

        // Work goes on there: a commit, and more that isn't committed.
        trek.wait_done(cx, &there, RunState::Idle).await;
        git(&theirs, &["add", "new.txt"]).unwrap();
        git(&theirs, &["commit", "-qm", "Add new.txt"]).unwrap();
        write(&theirs, "README.md", "hello\ndone\n");
        write(&theirs, "more.txt", "made there\n");
        trek.render(cx);
        trek.click(cx, "carry-bring-back");
        back(&trek, cx, &id).await;

        assert_eq!(cwd(&trek, cx, &id), trek.project, "in the folder it left");
        assert_eq!(read(&trek.project, "README.md"), "hello\ndone\n");
        assert_eq!(read(&trek.project, "more.txt"), "made there\n");
        assert_eq!(read(&trek.project, ".env"), "TOKEN=1\n");
        assert_eq!(
            git(&trek.project, &["log", "-1", "--format=%s"])
                .unwrap()
                .trim(),
            "Add new.txt"
        );
        let status = git(&trek.project, &["status", "--porcelain"]).unwrap();
        assert!(
            status.contains(" M README.md") && status.contains("?? more.txt"),
            "uncommitted still: {status}"
        );
        assert_eq!(
            git(&trek.project, &["branch", "--show-current"])
                .unwrap()
                .trim(),
            "main"
        );

        // It's closed there now, and that computer knows.
        trek.wait(cx, "B to hear that it's back", |ws| {
            matches!(ws.carry_bar(&there), Some(CarryBar::BackThere { .. }))
        })
        .await;
        // The agent here hears of it once, with the next message. The mock takes "error", a word
        // of what it's told then, for its cue to fail; `recall` says what came before it.
        for ends in [RunState::Failed, RunState::Idle] {
            trek.update(cx, |ws, cx| ws.send_to(&id, "recall".into(), vec![], cx));
            trek.wait_done(cx, &id, ends).await;
        }
        let items = trek.items(cx, &id);
        let told = items.iter().rev().find_map(|i| match i {
            Item::Assistant { text } => Some(text.matches("went on for a while").count()),
            _ => None,
        });
        assert_eq!(told, Some(1), "{items:?}");
        assert_eq!(record(&trek, cx, &id).unwrap()["told"], true);
        // Nothing of the move stays in the repository.
        let refs = git(&trek.project, &["for-each-ref", "refs/trek/carry"]).unwrap();
        assert_eq!(refs.trim(), "", "{refs}");
    });
}

#[test]
fn a_folder_changed_meanwhile_is_left_alone() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        trek.wait_done(cx, &there, RunState::Idle).await;
        write(&cwd(&trek, cx, &there), "README.md", "from there\n");
        write(&trek.project, "README.md", "typed here meanwhile\n");
        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        back(&trek, cx, &id).await;
        let now = cwd(&trek, cx, &id);
        assert_ne!(now, trek.project, "a worktree of its own");
        assert_eq!(read(&now, "README.md"), "from there\n");
        assert_eq!(read(&trek.project, "README.md"), "typed here meanwhile\n");
    });
}

#[test]
fn a_turn_at_work_stops_here_and_what_was_queued_goes_along() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        make_repo(&trek, cx);
        pair(&trek, cx, link).await;
        let id = trek.send(cx, "mock:hold");
        trek.wait(cx, "the turn", |ws| {
            ws.thread(&id)
                .is_some_and(|t| t.run_state == RunState::Working)
        })
        .await;
        trek.update(cx, |ws, cx| {
            ws.send_as(
                &id,
                "then the tests".into(),
                vec![],
                Some(trek_core::settings::FollowUp::Queue),
                cx,
            )
        });
        let message = trek.read(cx, |ws, _| ws.carry_message(&id));
        assert_eq!(message, "then the tests");
        carry(&trek, cx, &id, B, &message);
        let there = arrived(&trek, cx, &id).await;
        assert!(said(&trek.items(cx, &there), "then the tests"));
        assert!(!said(&trek.items(cx, &id), "then the tests"));
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        assert!(
            !(trek.items(cx, &id).iter()).any(|i| matches!(i, Item::Error { .. })),
            "stopped, not failed"
        );
        assert!(trek.read(cx, |ws, _| ws.live[&id].queued.is_empty()));
    });
}

#[test]
fn full_access_goes_along_only_where_that_computer_allows_it() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        trek.update(cx, |ws, _| {
            let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
            t.hand_holding = HandHolding::FullAccess;
        });
        let ready = trek.read(cx, |ws, _| ws.carry_ready(&id, B));
        assert!(
            matches!(
                ready,
                CarryReady::Ready {
                    access: HandHolding::AutoAcceptEdits,
                    lowered: true,
                    ..
                }
            ),
            "{ready:?}"
        );
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&there).unwrap().hand_holding),
            HandHolding::AutoAcceptEdits
        );
    });
}

/// Ask this Trek, as machine B, what the other computer would of the move that made `there`.
fn asked<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    req: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tokio::sync::oneshot::Receiver<tr::HostResult<T>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(req(tx), cx));
    rx
}

#[test]
fn kept_there_it_cant_be_brought_back_and_goes_on_apart() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        trek.wait_done(cx, &there, RunState::Idle).await;
        let visit = record(&trek, cx, &there).unwrap();
        // It can't go on to a third computer: the first could never ask for it again.
        let onward = trek.read(cx, |ws, _| ws.carry_ready(&there, B));
        assert!(
            matches!(&onward, CarryReady::Not(why) if why.starts_with("It came from")),
            "{onward:?}"
        );
        let mv = |from: &str| tr::CarryMove {
            move_id: visit["move_id"].as_str().unwrap().into(),
            from: from.into(),
        };
        // Another device can't ask for it, whatever it knows.
        let mut other = asked(&trek, cx, |reply| tr::HostRequest::CarryBack {
            req: mv("someone-elses-phone"),
            reply,
        });
        cx.run_until_parked();
        assert!(matches!(other.try_recv(), Ok(Err(_))));
        assert!(!trek.read(cx, |ws, _| ws.carry_closed(&there)));

        // The one that sent it asks, and never comes for it.
        let mine = asked(&trek, cx, |reply| tr::HostRequest::CarryBack {
            req: mv(visit["from"].as_str().unwrap()),
            reply,
        });
        trek.wait(cx, "it to be on its way back", |ws| {
            matches!(ws.carry_bar(&there), Some(CarryBar::GoingBack { .. }))
        })
        .await;
        drop(mine);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(there.clone()), cx));
        trek.render(cx);
        assert!(trek.visible(cx, "carry-keep"));
        trek.click(cx, "carry-keep");
        assert!(!trek.read(cx, |ws, _| ws.carry_closed(&there)));

        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        trek.wait(cx, "it to say why it can't come", |ws| {
            matches!(
                ws.carry_bar(&id),
                Some(CarryBar::There { lost: Some(_), .. })
            )
        })
        .await;
        trek.update(cx, |ws, cx| ws.carry_take_back(&id, cx));
        assert_eq!(bar(&trek, cx, &id), None);
        assert_eq!(record(&trek, cx, &id), None);
    });
}

/// What scripted machine D says to a move.
#[derive(Default)]
struct Script {
    /// Its answer to `carry_take`.
    take: Option<tr::HostResult<String>>,
    /// Its answer to `carry_state`.
    state: Option<tr::HostResult<String>>,
    took: Vec<tr::CarryTake>,
}

fn machine_d(name: String, features: &[&str], script: Arc<Mutex<Script>>) -> PairLink {
    let project = tr::ProjectSummary {
        id: "p-1".into(),
        name,
        hue: 0,
        monogram: String::new(),
        branch: None,
        is_repo: true,
        icon: None,
    };
    let (link, _) = scripted_having(
        "Machine D",
        features,
        vec![project],
        Rows::default(),
        move |req, _| match req {
            tr::HostRequest::CarryAsk { req, reply } => {
                let _ = reply.send(Ok(req.commits));
            }
            tr::HostRequest::UploadPart { req, reply } => {
                use base64::Engine as _;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(&req.data)
                    .unwrap();
                let received = req.offset + bytes.len() as u64;
                let _ = reply.send(Ok(tr::UploadProgress {
                    upload_id: req.upload_id,
                    received,
                    total: req.total,
                    done: received == req.total,
                    path: (received == req.total).then(|| "/uploads/work".to_string()),
                }));
            }
            tr::HostRequest::CarryTake { req, reply } => {
                let mut script = script.lock().unwrap();
                script.took.push(req);
                let _ = reply.send(script.take.clone().unwrap());
            }
            tr::HostRequest::CarryState { reply, .. } => {
                let _ = reply.send(script.lock().unwrap().state.clone().unwrap());
            }
            _ => {}
        },
    );
    link
}

fn folder(trek: &Trek) -> String {
    trek.project
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string()
}

#[test]
fn refused_there_it_opens_again_here_with_what_was_written_for_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = worked(&trek, cx).await;
        let script = Arc::new(Mutex::new(Script {
            take: Some(Err(tr::HostError::other("The disk is full"))),
            ..Default::default()
        }));
        let link = machine_d(folder(&trek), tr::feature::ALL, script.clone());
        pair_scripted(&trek, cx, "machine-d", link).await;
        let seen = toasts(&trek, cx);
        carry(&trek, cx, &id, "machine-d", "finish the docs");
        back(&trek, cx, &id).await;
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "finish the docs");
        assert!(
            (seen.borrow().iter()).any(|(m, _)| m.contains("The disk is full")),
            "{:?}",
            seen.borrow()
        );
        assert_eq!(record(&trek, cx, &id), None);
        let took = script.lock().unwrap().took.clone();
        assert_eq!(took.len(), 1);
        assert_eq!(
            (took[0].message.as_str(), took[0].access),
            ("finish the docs", tr::Access::Supervised)
        );
        // And it works here as before.
        let id2 = trek.send(cx, "");
        assert_eq!(id2, id);
        trek.wait(cx, "a turn here", |ws| {
            ws.live
                .get(&id)
                .is_some_and(|l| said(&l.items, "finish the docs"))
        })
        .await;
    });
}

/// A thread whose move wasn't answered for as Trek quit.
fn unanswered(trek: &Trek) -> String {
    let head = git(&trek.project, &["rev-parse", "HEAD"]).unwrap();
    serde_json::json!({
        "is": "away",
        "move_id": "0b9f3a52-6f0e-4c57-9d1c-2f1f4a7f1e11",
        "host": "machine-d",
        "name": "Machine D",
        "sent": { "head": head.trim(), "files": head.trim(), "branch": "main" },
        "dir": trek.project,
        "went": ["do the rest"],
        "at": 1,
    })
    .to_string()
}

#[test]
fn a_move_cut_off_midway_is_settled_when_the_other_computer_has_it() {
    settled_by_asking(true);
}

#[test]
fn a_move_cut_off_midway_is_settled_when_the_other_computer_hasnt_got_it() {
    settled_by_asking(false);
}

fn settled_by_asking(taken: bool) {
    run(async |cx| {
        let trek = open(cx);
        let id = worked(&trek, cx).await;
        let store = trek.read(cx, |ws, _| ws.store.clone());
        store.set_carried(&id, Some(&unanswered(&trek))).unwrap();
        store
            .save_unsent_messages(&[trek_core::store::Unsent {
                key: format!("thread:{id}"),
                text: "do the rest".into(),
                images: vec![],
            }])
            .unwrap();
        // Trek opened again.
        let settings = trek.read(cx, |ws, _| ws.settings.clone());
        let (ws, root, window) = common::launch(cx, store, settings);
        let trek = Trek {
            ws,
            root,
            window,
            project: trek.project.clone(),
        };
        assert!(
            matches!(bar(&trek, cx, &id), Some(CarryBar::Unsure { .. })),
            "nobody knows yet, so it's closed"
        );
        let script = Arc::new(Mutex::new(Script {
            state: Some(match taken {
                true => Ok("t-9".into()),
                false => Err(tr::HostError::not_found("That thread isn't here")),
            }),
            ..Default::default()
        }));
        let link = machine_d(folder(&trek), tr::feature::ALL, script);
        pair_scripted(&trek, cx, "machine-d", link).await;
        trek.wait_explained(
            cx,
            "the move to be settled",
            REAL_TIME_LIMIT,
            |ws| match taken {
                true => matches!(ws.carry_bar(&id), Some(CarryBar::There { .. })),
                false => !ws.carry_closed(&id),
            },
            |ws| format!("{:?}", ws.carry_bar(&id)),
        )
        .await;
        let there = record(&trek, cx, &id).map(|r| r["there"].clone());
        assert_eq!(there, taken.then(|| "t-9".into()));
        // The message that went with it waits here, unless it arrived there.
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        assert_eq!(
            trek.composer_text(cx),
            if taken { "" } else { "do the rest" }
        );
    });
}

#[test]
fn a_record_that_cant_be_read_keeps_the_thread_closed() {
    run(async |cx| {
        let trek = open(cx);
        let id = worked(&trek, cx).await;
        let store = trek.read(cx, |ws, _| ws.store.clone());
        store
            .set_carried(&id, Some(r#"{"is":"lent","to":1}"#))
            .unwrap();
        let settings = trek.read(cx, |ws, _| ws.settings.clone());
        let (ws, _, _) = common::launch(cx, store, settings);
        ws.update(cx, |ws, cx| {
            assert_eq!(ws.carry_bar(&id), Some(CarryBar::Unknown));
            assert!(ws.carry_closed(&id));
            ws.carry_take_back(&id, cx);
            assert!(!ws.carry_closed(&id));
        });
    });
}

#[test]
fn what_cant_go_says_why_and_an_older_trek_gets_the_words_alone() {
    run(async |cx| {
        let trek = open(cx);
        let id = worked(&trek, cx).await;
        let older: Vec<&str> = (tr::feature::ALL.iter().copied())
            .filter(|f| *f != tr::feature::CARRY)
            .collect();
        let link = machine_d(folder(&trek), &older, Default::default());
        pair_scripted(&trek, cx, "machine-d", link).await;
        let ready = trek.read(cx, |ws, _| ws.carry_ready(&id, "machine-d"));
        assert_eq!(
            ready,
            CarryReady::Not("Machine D needs a newer Trek for this.".into())
        );
        let refused = trek.update(cx, |ws, cx| ws.carry_to(&id, "machine-d", "go", cx));
        assert!(refused.is_err());
        assert!(!trek.read(cx, |ws, _| ws.carry_closed(&id)));

        // A sub-agent goes with its parent, never by itself.
        trek.update(cx, |ws, _| {
            let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
            t.parent_id = Some("p".into());
        });
        assert!(!trek.read(cx, |ws, _| ws.can_carry(&id)));
    });
}

#[test]
fn called_off_while_its_packed_it_goes_on_here() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        let threads = trek.read(cx, |ws, _| ws.threads.len());
        carry(&trek, cx, &id, B, "go on");
        trek.render(cx);
        assert!(trek.visible(cx, "carry-call-off"));
        trek.click(cx, "carry-call-off");
        assert_eq!(bar(&trek, cx, &id), None);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "go on", "what was written for it");
        during_next_turn(&trek, cx, |dir| write(dir, "after.txt", "here\n"));
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "never mind".into(), vec![], cx)
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.wait(cx, "the turn's file", |_| {
            trek.project.join("after.txt").is_file()
        })
        .await;
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), threads);
        let refs = git(&trek.project, &["for-each-ref", "refs/trek/carry"]).unwrap();
        assert_eq!(refs.trim(), "", "{refs}");
    });
}
