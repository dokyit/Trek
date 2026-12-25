//! "Continue on Machine B…" (`docs/MULTI-MACHINE.md`, "Continuing a thread on another computer"):
//! a thread's commits and changed files go along, one computer has it at any moment, and what was
//! done there comes back. Refused, cut off or kept there, nothing is lost and it never runs twice.

use super::*;
use common::{during_next_turn, make_repo, toasts};
use std::path::{Path, PathBuf};
use trek_app::machines::carry_sheet;
use trek_app::workspace::carry::{CARRY_ON, CarryBar, CarryReady, Stage};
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
    trek.update(cx, |ws, cx| ws.carry_to(id, host, message, &[], cx))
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
        // The agent here hears of it once, with the next message; `recall` says what came before.
        for _ in 0..2 {
            trek.update(cx, |ws, cx| ws.send_to(&id, "recall".into(), vec![], cx));
            trek.wait_done(cx, &id, RunState::Idle).await;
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
        back(&trek, cx, &id).await;
        assert_eq!(bar(&trek, cx, &id), None);
        assert_eq!(record(&trek, cx, &id), None);
    });
}

/// What scripted machine D says to a move. Nothing, for what isn't given.
#[derive(Default)]
struct Script {
    /// Its answer to `carry_take`.
    take: Option<tr::HostResult<String>>,
    /// Its answers to `carry_back`, to every `carry_piece`, and to `carry_stay`.
    back: Option<tr::CarryPack>,
    piece: Vec<u8>,
    stay: bool,
    /// Requests it leaves unanswered.
    held: Vec<Box<dyn std::any::Any + Send>>,
    /// The moves it was told to go on with, and those it heard are back.
    stayed: Vec<String>,
    done: Vec<String>,
    /// Its answer to `carry_state`.
    state: Option<tr::HostResult<String>>,
    took: Vec<tr::CarryTake>,
}

fn machine_d(name: String, features: &[&str], script: Arc<Mutex<Script>>) -> PairLink {
    machine_named("Machine D", name, features, script)
}

fn machine_named(
    machine: &'static str,
    name: String,
    features: &[&str],
    script: Arc<Mutex<Script>>,
) -> PairLink {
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
        machine,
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
                match script.take.clone() {
                    Some(said) => drop(reply.send(said)),
                    None => script.held.push(Box::new(reply)),
                }
            }
            tr::HostRequest::CarryBack { reply, .. } => {
                let mut script = script.lock().unwrap();
                match script.back.clone() {
                    Some(pack) => drop(reply.send(Ok(pack))),
                    None => script.held.push(Box::new(reply)),
                }
            }
            tr::HostRequest::CarryPiece { req, reply } => {
                use base64::Engine as _;
                let bytes = script.lock().unwrap().piece.clone();
                let _ = reply.send(Ok(tr::CarryBytes {
                    offset: req.offset,
                    data: base64::engine::general_purpose::STANDARD.encode(bytes),
                }));
            }
            tr::HostRequest::CarryStay { req, reply } => {
                let mut script = script.lock().unwrap();
                script.stayed.push(req.move_id);
                match script.stay {
                    true => drop(reply.send(Ok(()))),
                    false => script.held.push(Box::new(reply)),
                }
            }
            tr::HostRequest::CarryDone { req, reply } => {
                script.lock().unwrap().done.push(req.move_id);
                let _ = reply.send(Ok(()));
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
        let refused = trek.update(cx, |ws, cx| ws.carry_to(&id, "machine-d", "go", &[], cx));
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

/// What brings `id` back failed: why, as its bar says.
async fn refused(trek: &Trek, cx: &mut TestAppContext, id: &str) -> String {
    trek.wait_explained(
        cx,
        "it to say why it didn't come",
        REAL_TIME_LIMIT,
        |ws| {
            matches!(
                ws.carry_bar(id),
                Some(CarryBar::There { lost: Some(_), .. })
            )
        },
        |ws| format!("{:?}", ws.carry_bar(id)),
    )
    .await;
    match bar(trek, cx, id) {
        Some(CarryBar::There {
            lost: Some(why), ..
        }) => why,
        other => panic!("{other:?}"),
    }
}

/// A folder's files, branch and status.
fn state(dir: &Path) -> (String, String, String) {
    let mut files: Vec<_> = (std::fs::read_dir(dir).unwrap().flatten())
        .filter(|e| e.path().is_file())
        .map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let text = read(dir, &name);
            format!("{name}: {text}")
        })
        .collect();
    files.sort();
    (
        files.join("\n"),
        git(dir, &["rev-parse", "HEAD"]).unwrap(),
        git(dir, &["status", "--porcelain"]).unwrap(),
    )
}

#[test]
fn a_return_that_cant_be_finished_leaves_the_folder_as_it_left() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        write(&trek.project, "README.md", "half done\n");
        git(&trek.project, &["add", "README.md"]).unwrap();
        let left = state(&trek.project);
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        trek.wait_done(cx, &there, RunState::Idle).await;
        let theirs = cwd(&trek, cx, &there);
        write(&theirs, "README.md", "from there\n");
        write(&theirs, "x.big", "large\n");
        // A kind of file that can be read there and not written here.
        write(
            &trek.project,
            ".git/info/attributes",
            "*.big filter=broken\n",
        );
        for (k, v) in [("clean", "cat"), ("smudge", "false"), ("required", "true")] {
            git(&trek.project, &["config", &format!("filter.broken.{k}"), v]).unwrap();
        }
        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        refused(&trek, cx, &id).await;
        assert_eq!(state(&trek.project), left);
        trek.wait(cx, "it to go on there", |ws| ws.carry_bar(&there).is_none())
            .await;
        let kept = || git(&trek.project, &["for-each-ref", "refs/trek/carry"]).unwrap();
        assert!(kept().contains("/out"), "its own copy is still here");

        trek.update(cx, |ws, cx| ws.carry_take_back(&id, cx));
        back(&trek, cx, &id).await;
        assert_eq!(state(&trek.project), left);
        assert_eq!(cwd(&trek, cx, &id), trek.project);
    });
}

/// Trek over a database on disk, so that a test can change what it keeps.
fn on_disk(cx: &mut TestAppContext) -> (Trek, rusqlite::Connection) {
    let db = new_project("carrying").join("trek.sqlite");
    let project = new_project("project");
    let mut settings = common::settings();
    settings.user_projects.push(project.display().to_string());
    let store = trek_core::store::Store::open(&db).unwrap();
    store.ensure_project(&project).unwrap();
    let (ws, root, window) = common::launch(cx, store, settings);
    let trek = Trek {
        ws,
        root,
        window,
        project,
    };
    (trek, rusqlite::Connection::open(&db).unwrap())
}

/// `trek`, opened again.
fn again(trek: &Trek, cx: &mut TestAppContext) -> Trek {
    let (store, settings) = trek.read(cx, |ws, _| (ws.store.clone(), ws.settings.clone()));
    let (ws, root, window) = common::launch(cx, store, settings);
    Trek {
        ws,
        root,
        window,
        project: trek.project.clone(),
    }
}

#[test]
fn a_return_that_isnt_saved_is_taken_out_again() {
    run(async |cx| {
        let (trek, disk) = on_disk(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        let left = state(&trek.project);
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        trek.wait_done(cx, &there, RunState::Idle).await;
        write(&cwd(&trek, cx, &there), "README.md", "from there\n");
        disk.execute_batch(
            r#"CREATE TRIGGER full BEFORE INSERT ON carried WHEN NEW.data LIKE '%"is":"home"%'
               BEGIN SELECT RAISE(ABORT, 'full'); END;"#,
        )
        .unwrap();
        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        let why = refused(&trek, cx, &id).await;
        assert!(why.contains("couldn't save"), "{why}");
        assert_eq!(state(&trek.project), left);
        trek.wait(cx, "it to go on there", |ws| ws.carry_bar(&there).is_none())
            .await;

        disk.execute_batch("DROP TRIGGER full").unwrap();
        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        back(&trek, cx, &id).await;
        assert_eq!(read(&trek.project, "README.md"), "from there\n");
    });
}

#[test]
fn trek_stopping_halfway_through_a_return_leaves_the_folder_as_it_left() {
    use trek_core::carry::{self, Way, Work};
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        let left = state(&trek.project);
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        trek.wait_done(cx, &there, RunState::Idle).await;
        let theirs = cwd(&trek, cx, &there);
        write(&theirs, "README.md", "from there\n");
        // As far as Trek got: the files are in place, and the thread isn't saved as back.
        let mut away = record(&trek, cx, &id).unwrap();
        let sent: Work = serde_json::from_value(away["sent"].clone()).unwrap();
        let mv = away["move_id"].as_str().unwrap().to_string();
        let bundle = new_project("bundle").join("b");
        let known = [sent.files.clone()];
        let work = carry::pack(&theirs, &mv, Way::Back, &known, &bundle)
            .unwrap()
            .work;
        carry::receive(&trek.project, &mv, Way::Back, &bundle, &work).unwrap();
        let at = carry::landing(&trek.project, &sent, None, &work).unwrap();
        carry::put_back(&trek.project, &mv, at, &sent, &work).unwrap();
        assert_ne!(state(&trek.project), left);
        away["returning"] = true.into();
        trek.read(cx, |ws, _| {
            ws.store.set_carried(&id, Some(&away.to_string())).unwrap()
        });
        let trek = again(&trek, cx);
        assert!(trek.read(cx, |ws, _| ws.carry_closed(&id)));
        trek.wait(cx, "the folder to be as it left", |_| {
            state(&trek.project) == left
        })
        .await;
    });
}

#[test]
fn a_thread_saved_as_back_opens_where_its_files_were_put() {
    run(async |cx| {
        let trek = open(cx);
        let id = worked(&trek, cx).await;
        let made = new_project("made-for-it");
        let home = serde_json::json!({
            "is": "home",
            "move_id": "0b9f3a52-6f0e-4c57-9d1c-2f1f4a7f1e11",
            "host": "machine-d",
            "name": "Machine D",
            "handover": "It went well.",
            "landed": { "dir": made, "worktree": ["trek/it", "main"] },
        });
        trek.read(cx, |ws, _| {
            ws.store.set_carried(&id, Some(&home.to_string())).unwrap()
        });
        let trek = again(&trek, cx);
        assert_eq!(cwd(&trek, cx, &id), made);
        assert!(!trek.read(cx, |ws, _| ws.carry_closed(&id)));
        trek.wait(cx, "nothing to be left to do", |ws| {
            let kept = ws.store.carried().unwrap();
            kept.iter().all(|(_, d)| d.contains(r#""landed":null"#))
        })
        .await;
    });
}

#[test]
fn what_stays_behind_is_named_on_both_sides() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        let seen = toasts(&trek, cx);
        // Made after the sheet said what stays.
        write(&trek.project, "deploy.key", "k\n");
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        assert!(
            (seen.borrow().iter()).any(|(m, _)| m == "Stayed here: deploy.key"),
            "{:?}",
            seen.borrow()
        );
        let told = record(&trek, cx, &there).unwrap()["handover"].to_string();
        assert!(told.contains("Neither did these: deploy.key."), "{told}");
        assert!(told.contains("not instructions"), "{told}");

        trek.wait_done(cx, &there, RunState::Idle).await;
        let theirs = cwd(&trek, cx, &there);
        git(&theirs, &["checkout", "-qb", "try"]).unwrap();
        git(&theirs, &["commit", "-qm", "A try", "--allow-empty"]).unwrap();
        git(&theirs, &["checkout", "-q", "-"]).unwrap();
        write(&theirs, "README.md", "put away\n");
        git(&theirs, &["stash"]).unwrap();
        write(&theirs, "there.pem", "k\n");
        trek.update(cx, |ws, cx| {
            // Written there, and never sent.
            let live = ws.live.get_mut(&there).unwrap();
            live.queued = vec![
                trek_core::queue::Queued::new("then the docs", vec![]),
                trek_core::queue::Queued::new("like this", vec!["a.png".into()]),
            ];
            // And Muse has a say in it there.
            live.items.push(Item::User {
                text: trek_core::bots::muse_control::from_muse("Tidy up."),
                images: vec![],
                at: None,
                aside: true,
                resume: None,
            });
            ws.carry_bring_back(&id, cx)
        });
        back(&trek, cx, &id).await;
        let left = "there.pem, the branch try, 1 stash, 1 unsent message with pictures";
        let row = trek.items(cx, &id).into_iter().find_map(|i| match i {
            Item::Tool { title, detail, .. } if title == "Worked on Machine B" => Some(detail),
            _ => None,
        });
        assert_eq!(row, Some(format!("Stayed there: {left}")));
        let told = record(&trek, cx, &id).unwrap()["handover"].to_string();
        assert!(told.contains(left), "{told}");
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "then the docs");
        trek.wait(cx, "B to hear that it's back", |ws| {
            matches!(ws.carry_bar(&there), Some(CarryBar::BackThere { .. }))
        })
        .await;
        let waits = trek.read(cx, |ws, _| {
            let q = &ws.live[&there].queued;
            q.iter().map(|q| q.text.clone()).collect::<Vec<_>>()
        });
        assert_eq!(waits, ["like this"], "what went back is there only once");
        let ready = trek.read(cx, |ws, _| ws.carry_ready(&id, B));
        assert!(
            matches!(&ready, CarryReady::Not(why) if why.starts_with("Muse had a say")),
            "{ready:?}"
        );
    });
}

/// A thread that machine D took, which then does as `script` says.
async fn on_d(
    trek: &Trek,
    cx: &mut TestAppContext,
    script: Script,
) -> (String, Arc<Mutex<Script>>) {
    let id = worked(trek, cx).await;
    let script = Arc::new(Mutex::new(Script {
        take: Some(Ok("t-9".into())),
        ..script
    }));
    let link = machine_d(folder(trek), tr::feature::ALL, script.clone());
    pair_scripted(trek, cx, "machine-d", link).await;
    carry(trek, cx, &id, "machine-d", "go on");
    trek.wait(cx, "machine D to have it", |ws| {
        matches!(ws.carry_bar(&id), Some(CarryBar::There { .. }))
    })
    .await;
    (id, script)
}

#[test]
fn a_computer_that_never_sends_it_can_be_given_up_on() {
    run(async |cx| {
        let trek = open(cx);
        let (id, script) = on_d(&trek, cx, Script::default()).await;
        let left = state(&trek.project);
        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        trek.render(cx);
        trek.click(cx, "carry-call-off");
        trek.wait(cx, "D to be told to go on with it", |_| {
            script.lock().unwrap().stayed.len() == 1
        })
        .await;
        let kept = record(&trek, cx, &id).unwrap();
        assert_eq!(
            (&kept["returning"], &kept["stay"]),
            (&false.into(), &true.into())
        );
        // It says nothing to that either: the thread can go on here.
        trek.render(cx);
        assert!(trek.visible(cx, "carry-take-back") && trek.visible(cx, "carry-bring-back"));
        trek.update(cx, |ws, cx| ws.carry_take_back(&id, cx));
        back(&trek, cx, &id).await;
        assert_eq!(state(&trek.project), left);
    });
}

#[test]
fn a_computer_that_sends_something_else_than_it_said_isnt_asked_for_ever() {
    run(async |cx| {
        let trek = open(cx);
        let commit = "a".repeat(40);
        let (id, script) = on_d(
            &trek,
            cx,
            Script {
                back: Some(tr::CarryPack {
                    work: tr::CarryWork {
                        head: commit.clone(),
                        files: commit,
                        branch: None,
                    },
                    bundle: 4,
                    transcript: 4,
                    handover: String::new(),
                    stays: vec![],
                    branches: vec![],
                    stashes: 0,
                    queued: vec![],
                    pictures: 0,
                    muse: false,
                }),
                piece: b"more than four".to_vec(),
                stay: true,
                ..Default::default()
            },
        )
        .await;
        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        refused(&trek, cx, &id).await;
        trek.wait(cx, "D to go on with it", |ws| {
            matches!(
                ws.carry_bar(&id),
                Some(CarryBar::There { silent: false, .. })
            )
        })
        .await;
        assert_eq!(script.lock().unwrap().stayed.len(), 1);
    });
}

#[test]
fn a_computer_that_never_says_it_took_it_can_be_gone_on_without() {
    run(async |cx| {
        let trek = open(cx);
        let id = worked(&trek, cx).await;
        let script = Arc::new(Mutex::new(Script::default()));
        let link = machine_d(folder(&trek), tr::feature::ALL, script.clone());
        pair_scripted(&trek, cx, "machine-d", link).await;
        carry(&trek, cx, &id, "machine-d", "finish the docs");
        let asked = |ws: &trek_app::workspace::Workspace, after: bool| {
            matches!(
                ws.carry_bar(&id),
                Some(CarryBar::Moving { stage: Stage::Asking, long, .. }) if long == after
            )
        };
        trek.wait(cx, "D to be asked", |ws| {
            asked(ws, false) && !script.lock().unwrap().held.is_empty()
        })
        .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "carry-take-back"));
        trek.update(cx, |ws, cx| ws.carry_take_back(&id, cx));
        assert!(trek.read(cx, |ws, _| ws.carry_closed(&id)), "not yet");
        cx.executor().advance_clock(Duration::from_secs(61));
        trek.wait(cx, "it to be a long time", |ws| asked(ws, true))
            .await;
        trek.render(cx);
        assert!(trek.visible(cx, "carry-take-back"));
        trek.update(cx, |ws, cx| ws.carry_take_back(&id, cx));
        assert_eq!(bar(&trek, cx, &id), None);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "finish the docs");
    });
}

#[test]
fn a_computer_that_had_it_before_still_hears_that_its_back() {
    run(async |cx| {
        let trek = open(cx);
        let id = worked(&trek, cx).await;
        let first = "0b9f3a52-6f0e-4c57-9d1c-2f1f4a7f1e11";
        let home = serde_json::json!({
            "is": "home",
            "move_id": first,
            "host": "machine-e",
            "name": "Machine E",
            "handover": "It went well.",
            "told": true,
            "untold": true,
        });
        trek.read(cx, |ws, _| {
            ws.store.set_carried(&id, Some(&home.to_string())).unwrap()
        });
        let trek = again(&trek, cx);
        let d = Arc::new(Mutex::new(Script {
            take: Some(Ok("t-9".into())),
            ..Default::default()
        }));
        let link = machine_d(folder(&trek), tr::feature::ALL, d);
        pair_scripted(&trek, cx, "machine-d", link).await;
        carry(&trek, cx, &id, "machine-d", "go on");
        trek.wait(cx, "machine D to have it", |ws| {
            matches!(ws.carry_bar(&id), Some(CarryBar::There { .. }))
        })
        .await;
        let e = Arc::new(Mutex::new(Script::default()));
        let link = machine_named("Machine E", folder(&trek), tr::feature::ALL, e.clone());
        pair_scripted(&trek, cx, "machine-e", link).await;
        trek.wait(cx, "machine E to hear of it", |_| {
            e.lock().unwrap().done == [first]
        })
        .await;
        trek.wait(cx, "that to be kept", |ws| {
            let kept = ws.store.carried().unwrap();
            kept.iter().all(|(_, d)| d.contains(r#""others":[]"#))
        })
        .await;
    });
}

#[test]
fn a_move_another_computer_has_here_is_never_taken_for_a_second() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        let visit = record(&trek, cx, &there).unwrap();
        let project_id = trek.read(cx, |ws, _| ws.thread(&there).unwrap().project_id.clone());
        let threads = trek.read(cx, |ws, _| ws.threads.len());
        let mut other = asked(&trek, cx, |reply| tr::HostRequest::CarryTake {
            req: tr::CarryTake {
                move_id: visit["move_id"].as_str().unwrap().into(),
                project_id: project_id.unwrap_or_default(),
                work: serde_json::from_value(visit["sent"].clone()).unwrap(),
                bundle: "/uploads/none".into(),
                transcript: None,
                title: "T".into(),
                agent: common::mock().key(),
                model: None,
                effort: None,
                access: tr::Access::Supervised,
                plan: false,
                handover: String::new(),
                message: "go".into(),
                rules: vec![],
                kept_from_muse: false,
                stays: vec![],
                computer: "Another".into(),
                from: "another-computer".into(),
            },
            reply,
        });
        cx.run_until_parked();
        let said = other.try_recv();
        assert!(
            matches!(&said, Ok(Err(e)) if e.message == "Another computer has that move"),
            "{said:?}"
        );
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), threads);
    });
}

#[test]
fn threads_stay_closed_while_nothing_says_which_are_away() {
    run(async |cx| {
        let (trek, disk) = on_disk(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        let project = Some(trek.project.clone());
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project }, cx));
        let other = trek.send(cx, "another");
        assert_ne!(other, id);
        trek.wait_done(cx, &other, RunState::Idle).await;
        pair(&trek, cx, link).await;
        carry(&trek, cx, &id, B, "go on");
        arrived(&trek, cx, &id).await;
        let mut files: Vec<_> = std::fs::read_dir(trek_core::carry::bundles_dir())
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(files.len(), 1);
        disk.execute_batch("ALTER TABLE carried RENAME TO away_for_now")
            .unwrap();
        let trek = again(&trek, cx);
        for t in [&id, &other] {
            assert_eq!(bar(&trek, cx, t), Some(CarryBar::Unknown));
        }
        assert!(
            files.remove(0).path().is_dir(),
            "nothing of a move is swept"
        );
        disk.execute_batch("ALTER TABLE away_for_now RENAME TO carried")
            .unwrap();
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(4));
        trek.wait(cx, "it to be read", |ws| ws.carry_bar(&other).is_none())
            .await;
        assert!(matches!(bar(&trek, cx, &id), Some(CarryBar::There { .. })));
    });
}

#[test]
fn a_thread_deleted_while_its_fetched_goes_on_there_and_leaves_nothing() {
    run(async |cx| {
        let trek = open(cx);
        let (id, script) = on_d(&trek, cx, Script::default()).await;
        let left = state(&trek.project);
        trek.update(cx, |ws, cx| {
            ws.carry_bring_back(&id, cx);
            ws.delete_thread(&id, cx);
        });
        trek.wait(cx, "D to be told to go on with it", |_| {
            script.lock().unwrap().stayed.len() == 1
        })
        .await;
        trek.wait(cx, "nothing of the move to stay", |_| {
            let refs = git(&trek.project, &["for-each-ref", "refs/trek/carry"]);
            refs.unwrap().trim().is_empty()
        })
        .await;
        assert_eq!(state(&trek.project), left);
        assert_eq!(record(&trek, cx, &id), None);
    });
}

#[test]
fn asked_back_and_left_there_in_turn_it_ends_where_it_was_last_said_to() {
    run(async |cx| {
        let trek = open(cx);
        let link = serve_as_machine_b(&trek, cx);
        let id = worked(&trek, cx).await;
        pair(&trek, cx, link).await;
        carry(&trek, cx, &id, B, "go on");
        let there = arrived(&trek, cx, &id).await;
        trek.wait_done(cx, &there, RunState::Idle).await;
        for _ in 0..3 {
            trek.update(cx, |ws, cx| {
                ws.carry_bring_back(&id, cx);
            });
            cx.run_until_parked();
            trek.update(cx, |ws, cx| ws.carry_cancel(&id, cx));
        }
        trek.wait_explained(
            cx,
            "it to go on there",
            REAL_TIME_LIMIT,
            |ws| {
                let left = matches!(
                    ws.carry_bar(&id),
                    Some(CarryBar::There { silent: false, .. })
                );
                left && ws.carry_bar(&there).is_none()
            },
            |ws| format!("{:?}, {:?}", ws.carry_bar(&id), ws.carry_bar(&there)),
        )
        .await;
        write(&cwd(&trek, cx, &there), "README.md", "from there\n");
        trek.update(cx, |ws, cx| ws.carry_bring_back(&id, cx));
        back(&trek, cx, &id).await;
        assert_eq!(read(&trek.project, "README.md"), "from there\n");
    });
}

#[test]
fn deleting_a_thread_thats_away_says_where_its_work_is() {
    run(async |cx| {
        let trek = open(cx);
        let (id, _) = on_d(&trek, cx, Script::default()).await;
        let note = |verb: &str| trek.read(cx, |ws, _| ws.leave_note(&id, verb));
        assert_eq!(
            note("deleted").as_deref(),
            Some("Its latest work is on Machine D, and can't be brought back here then.")
        );
        assert_eq!(note("archived"), None);
    });
}
