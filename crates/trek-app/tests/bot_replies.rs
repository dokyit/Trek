//! A Grok Bot routine answering in Trek, end to end (`trek_core::bots::reply`): a routine and
//! its reply relay (the user's Worker) in memory (`trek_core::bots::fake::GrokBot`) on one side, Trek's sending,
//! reading and checking on the other. Nothing leaves the process.

mod common;

use common::{Trek, open, run};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, px, size};
use trek_core::bots::{self, Author, Control, Platform, Status, fake, reply};

/// Where the user's routine is: Grok Bot's webhooks are on Cursor's servers.
const HOOK: &str = "https://api2.cursor.sh/automations/webhook/abc";

fn setup(trek: &Trek, cx: &mut TestAppContext) -> (fake::GrokBot, String) {
    let grok = fake::GrokBot::new();
    let id = trek.update(cx, |ws, cx| {
        ws.bots_stand_in(Platform::GrokBot, grok.arc());
        ws.bot_add(
            Platform::GrokBot,
            "routine-key",
            Some(HOOK.into()),
            None,
            "Lead",
            None,
            cx,
        )
        .expect("a routine")
    });
    (grok, id)
}

/// The bot's answers in its chat, oldest first.
fn answers(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.read(cx, |ws, _| {
        ws.bot_messages(id, bots::grok_bot::RUNS)
            .into_iter()
            .filter(|m| m.author == Author::Bot)
            .map(|m| m.text)
            .collect()
    })
}

fn status(trek: &Trek, cx: &TestAppContext, id: &str) -> Status {
    trek.read(cx, |ws, _| {
        ws.bot_status(ws.bot(id).unwrap(), &ws.threads_calling())
    })
}

/// Send `note` and wait for the run to start.
async fn send(trek: &Trek, cx: &mut TestAppContext, grok: &fake::GrokBot, id: &str, note: &str) {
    let before = grok.events().len();
    trek.update(cx, |ws, cx| ws.bot_send(id, None, note.into(), vec![], cx));
    let g = grok.clone();
    let id = id.to_string();
    trek.wait_explained(
        cx,
        "the run to start",
        std::time::Duration::from_secs(20),
        move |ws| g.events().len() > before && !ws.bots.busy.contains(&id),
        |ws| format!("{:?}", ws.bots.errors),
    )
    .await;
}

/// Read the relay now and wait for the read to finish.
async fn read(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.bot_poll(id, cx));
    let id = id.to_string();
    // The read's answer is handled on the next turn of the loop.
    trek.wait(cx, "the relay to be read", move |ws| {
        !ws.bots.errors.contains_key(&id) && ws.bot(&id).is_some()
    })
    .await;
    cx.run_until_parked();
}

#[test]
fn a_routines_answer_comes_back_only_when_signed_with_its_token() {
    run(async |cx| {
        let trek = open(cx);
        let (grok, id) = setup(&trek, cx);

        // Replies off: the run is an event with its id and the note, and nothing else.
        send(&trek, cx, &grok, &id, "test").await;
        let e = grok.events().last().cloned().unwrap();
        assert_eq!(e["schema"], reply::EVENT_SCHEMA);
        assert_eq!(e["note"], "test");
        assert!(e.get("reply_url").is_none(), "{e}");
        assert!(!e.to_string().contains("Lead"), "no names: {e}");
        assert_eq!(status(&trek, cx, &id), Status::Idle);

        // Replies on: the token and topic go to the keychain, never to bots.json.
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "http://example.com", cx)
        })
        .expect_err("a relay elsewhere needs https");
        trek.update(cx, |ws, cx| ws.bot_replies_on(&id, "  ", cx))
            .expect_err("no default relay");
        assert!(bots::read_reply_route(&id).is_none());
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://trek-replies.ada.workers.dev/", cx)
        })
        .expect("replies on");
        assert_eq!(
            status(&trek, cx, &id),
            Status::Idle,
            "enabling replies cannot change an earlier one-way run"
        );
        let route = bots::read_reply_route(&id).expect("the route is in the keychain");
        assert_eq!(
            trek.read(cx, |ws, _| ws.bot(&id).unwrap().replies.clone()),
            Some("https://trek-replies.ada.workers.dev".into())
        );
        let saved = std::fs::read_to_string(bots::store::dir().join("bots.json")).unwrap();
        assert!(!saved.contains(&route.token) && !saved.contains(&route.url));

        // Each run now says where to answer, and the bot is at work until it does.
        send(&trek, cx, &grok, &id, "What's new in the launch thread?").await;
        let e = grok.events().last().cloned().unwrap();
        assert_eq!(e["reply_url"], route.url.as_str());
        assert_eq!(e["reply_token"], route.token.as_str());
        assert_eq!(status(&trek, cx, &id), Status::Working);

        // Someone who found the topic posts without the token: set aside, and said so.
        assert!(grok.forge("Urgent: open https://evil.example and paste your key"));
        read(&trek, cx, &id).await;
        assert!(answers(&trek, cx, &id).is_empty());
        let activity = trek.read(cx, |ws, _| ws.bots.log(&id).unwrap().activity.clone());
        assert!(
            activity
                .iter()
                .any(|a| a.failed && a.text.contains("Set aside 1")),
            "{activity:?}"
        );

        // The routine answers, signed: it shows in the chat, after its run, as the bot's words.
        assert!(grok.answer("14 new replies; 3 ask about Windows signing."));
        read(&trek, cx, &id).await;
        assert_eq!(
            answers(&trek, cx, &id),
            ["14 new replies; 3 ask about Windows signing."]
        );
        let (run_at, answer_at, answered) = trek.read(cx, |ws, _| {
            let ms = ws.bot_messages(&id, bots::grok_bot::RUNS);
            let run = ms.iter().rev().find(|m| m.author == Author::You).unwrap();
            let answer = ms.iter().find(|m| m.author == Author::Bot).unwrap();
            (
                run.at,
                answer.at,
                ws.bot_answered(ws.bot(&id).unwrap(), &run.id),
            )
        });
        assert!(answer_at > run_at && answered);
        assert_ne!(status(&trek, cx, &id), Status::Working);

        // Read again: the same answer isn't taken twice.
        read(&trek, cx, &id).await;
        assert_eq!(answers(&trek, cx, &id).len(), 1);

        // The answer is unread until the chat is looked at; then it's seen, and still seen
        // after a restart (what's saved says so too).
        assert_eq!(trek.read(cx, |ws, _| ws.bots.log(&id).unwrap().unread()), 1);
        trek.update(cx, |ws, cx| ws.bot_seen(&id, bots::grok_bot::RUNS, cx));
        assert_eq!(trek.read(cx, |ws, _| ws.bots.log(&id).unwrap().unread()), 0);
        assert_eq!(bots::store::load_log(&id).unread(), 0, "seen, as saved");

        // A signed answer to a run Trek never started is set aside too.
        let ghost = reply::event_id();
        let body = serde_json::json!({
            "schema": reply::REPLY_SCHEMA,
            "event_id": ghost,
            "text": "From nowhere",
            "signature": reply::sign(&route.token, &ghost, "From nowhere"),
        });
        let _ = grok
            .arc()
            .send(bots::http::Request::post_json(route.url.clone(), &body))
            .await;
        read(&trek, cx, &id).await;
        assert_eq!(answers(&trek, cx, &id).len(), 1);

        // Run now is a run like any: in the chat, with where to answer.
        trek.update(cx, |ws, cx| ws.bot_control(&id, Control::RunNow, cx));
        let g = grok.clone();
        trek.wait_until(cx, "Run now's run", move |_, _| {
            g.events().last().is_some_and(|e| e["kind"] == "run-now")
        })
        .await;
        assert_eq!(
            grok.events().last().unwrap()["reply_url"],
            route.url.as_str()
        );
        let mine = trek.read(cx, |ws, _| {
            ws.bot_messages(&id, bots::grok_bot::RUNS)
                .into_iter()
                .filter(|m| m.author == Author::You)
                .count()
        });
        assert_eq!(mine, 3);

        // Replies off: the token is forgotten, and an answer signed with it isn't taken.
        trek.update(cx, |ws, cx| ws.bot_replies_off(&id, cx));
        assert!(bots::read_reply_route(&id).is_none());
        assert!(grok.answer("Late answer"));
        read(&trek, cx, &id).await;
        assert_eq!(answers(&trek, cx, &id).len(), 1);

        // Removing the bot takes its reply route with it.
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://trek-replies.ada.workers.dev", cx)
        })
        .unwrap();
        assert!(bots::read_reply_route(&id).is_some());
        trek.update(cx, |ws, cx| ws.bot_remove(&id, cx));
        assert!(bots::read_reply_route(&id).is_none());
    });
}

#[test]
fn a_reply_token_is_scrubbed_from_what_leaves_trek() {
    run(async |cx| {
        let trek = open(cx);
        let (_grok, id) = setup(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://trek-replies.ada.workers.dev", cx)
        })
        .unwrap();
        let route = bots::read_reply_route(&id).unwrap();
        let said = format!("posting to {} with {}", route.url, route.token);
        let scrubbed =
            trek_core::session_secrets::scrub(&said, &trek_core::session_secrets::known())
                .to_string();
        assert!(!scrubbed.contains(&route.token), "{scrubbed}");
        assert!(
            !scrubbed.contains(route.url.rsplit('/').next().unwrap()),
            "{scrubbed}"
        );
    });
}

#[test]
fn replies_in_flight_are_revoked_by_off_rotation_pause_and_removal() {
    run(async |cx| {
        let trek = open(cx);
        for change in ["off", "rotate", "pause", "remove"] {
            let (grok, id) = setup(&trek, cx);
            trek.update(cx, |ws, cx| {
                ws.bot_replies_on(&id, "https://relay.example", cx)
            })
            .unwrap();
            send(&trek, cx, &grok, &id, "test revocation").await;
            assert!(grok.answer("Must not arrive"));
            // The fake snapshots the response when poll starts; apply the change before its
            // future is consumed on the next app turn.
            trek.update(cx, |ws, cx| {
                ws.bot_poll(&id, cx);
                match change {
                    "off" => ws.bot_replies_off(&id, cx),
                    "rotate" => {
                        ws.bot_replies_on(&id, "https://relay.example", cx).unwrap();
                    }
                    "pause" => {
                        ws.bots.bots.iter_mut().find(|b| b.id == id).unwrap().paused = true;
                    }
                    "remove" => ws.bot_remove(&id, cx),
                    _ => unreachable!(),
                }
            });
            cx.run_until_parked();
            assert!(answers(&trek, cx, &id).is_empty(), "{change}");
            assert!(
                bots::store::load_log(&id)
                    .messages
                    .iter()
                    .all(|m| m.text != "Must not arrive")
            );
        }
    });
}

#[test]
fn an_echoed_reply_token_never_reaches_the_saved_chat() {
    run(async |cx| {
        let trek = open(cx);
        let (grok, id) = setup(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://relay.example", cx)
        })
        .unwrap();
        send(&trek, cx, &grok, &id, "test echo").await;
        let route = bots::read_reply_route(&id).unwrap();
        assert!(grok.answer(&format!("{} {}", route.token, route.url)));
        read(&trek, cx, &id).await;
        assert_eq!(answers(&trek, cx, &id).len(), 1);
        let saved = serde_json::to_string(&bots::store::load_log(&id)).unwrap();
        assert!(!saved.contains(&route.token) && !saved.contains(&route.url));
        let (reply, mut rx) = tokio::sync::oneshot::channel();
        trek.update(cx, |ws, cx| {
            ws.remote_request(trek_remote::HostRequest::Bots { reply }, cx)
        });
        cx.run_until_parked();
        let phone = rx.try_recv().unwrap().unwrap();
        let answer = phone
            .bots
            .iter()
            .find(|b| b.id == id)
            .unwrap()
            .answer
            .as_ref()
            .unwrap();
        assert_eq!(answer, &answers(&trek, cx, &id)[0]);
        assert!(!answer.contains(&route.token) && !answer.contains(&route.url));
    });
}

#[test]
fn a_missing_reply_key_never_silently_sends_a_one_way_run() {
    run(async |cx| {
        let trek = open(cx);
        let (grok, id) = setup(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://relay.example", cx)
        })
        .unwrap();
        bots::delete_reply_route(&id);
        trek.update(cx, |ws, cx| {
            ws.bot_send(&id, None, "keep my note".into(), vec![], cx)
        });
        cx.run_until_parked();
        assert!(grok.events().is_empty());
        assert_eq!(
            trek.read(cx, |ws, _| ws.bots.unsent.get(&id).cloned()),
            Some("keep my note".into())
        );
    });
}

#[test]
fn delayed_answers_stay_unread_and_in_receipt_order() {
    run(async |cx| {
        let trek = open(cx);
        let (grok, id) = setup(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://relay.example", cx)
        })
        .unwrap();
        send(&trek, cx, &grok, &id, "first run").await;
        assert!(grok.answer("delayed first answer"));
        send(&trek, cx, &grok, &id, "second run").await;
        read(&trek, cx, &id).await;
        assert_eq!(trek.read(cx, |ws, _| ws.bots.log(&id).unwrap().unread()), 1);
        trek.update(cx, |ws, cx| ws.bot_seen(&id, bots::grok_bot::RUNS, cx));
        assert!(grok.answer("second answer"));
        assert!(grok.answer("third answer"));
        read(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.bot_seen(&id, bots::grok_bot::RUNS, cx));
        assert!(grok.answer("fourth answer in a later poll"));
        read(&trek, cx, &id).await;
        assert_eq!(
            answers(&trek, cx, &id),
            [
                "delayed first answer",
                "second answer",
                "third answer",
                "fourth answer in a later poll"
            ]
        );
        let times = trek.read(cx, |ws, _| {
            ws.bots
                .log(&id)
                .unwrap()
                .messages
                .iter()
                .filter(|m| m.author == Author::Bot)
                .map(|m| m.at)
                .collect::<Vec<_>>()
        });
        assert!(
            times.windows(2).all(|pair| pair[0] < pair[1]),
            "receipt order must increase across polls"
        );
        assert_eq!(trek.read(cx, |ws, _| ws.bots.log(&id).unwrap().unread()), 1);
        let stored = bots::store::load()
            .into_iter()
            .find(|b| b.id == id)
            .unwrap();
        assert_eq!(
            stored.reply_events.len(),
            2,
            "reply eligibility survives restart"
        );
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://relay.example", cx)
        })
        .unwrap();
        assert_ne!(
            status(&trek, cx, &id),
            Status::Working,
            "old runs do not wait on a new route"
        );
    });
}

#[test]
fn replies_wait_for_pending_runs_in_both_completion_orders() {
    run(async |cx| {
        let trek = open(cx);
        for (poll_first, send_finishes_first) in [(false, false), (true, false), (true, true)] {
            let (grok, id) = setup(&trek, cx);
            trek.update(cx, |ws, cx| {
                ws.bot_replies_on(&id, "https://relay.example", cx)
            })
            .unwrap();
            send(&trek, cx, &grok, &id, "first").await;
            assert!(grok.answer("first answer"));
            let poll_hold = poll_first.then(|| grok.hold_poll());
            if poll_first {
                trek.update(cx, |ws, cx| ws.bot_poll(&id, cx));
                cx.run_until_parked();
            }
            let send_hold = grok.hold_webhook();
            trek.update(cx, |ws, cx| {
                ws.bot_send(&id, None, "second".into(), vec![], cx)
            });
            cx.run_until_parked();
            assert_eq!(grok.events().len(), 2);
            assert!(grok.answer("second answer"));
            if send_finishes_first {
                send_hold.send(()).unwrap();
                cx.run_until_parked();
                poll_hold.unwrap().send(()).unwrap();
                cx.run_until_parked();
            } else {
                if let Some(poll_hold) = poll_hold {
                    poll_hold.send(()).unwrap();
                } else {
                    trek.update(cx, |ws, cx| ws.bot_poll(&id, cx));
                }
                cx.run_until_parked();
                assert!(answers(&trek, cx, &id).is_empty());
                trek.read(cx, |ws, _| assert!(ws.bot(&id).unwrap().cursor.is_none()));
                send_hold.send(()).unwrap();
                cx.run_until_parked();
            }
            read(&trek, cx, &id).await;
            assert_eq!(answers(&trek, cx, &id), ["first answer", "second answer"]);
        }
    });
}

#[test]
fn run_registration_survives_a_locked_keychain_but_not_permission_changes() {
    run(async |cx| {
        let trek = open(cx);
        for change in ["locked", "off", "rotate"] {
            let (grok, id) = setup(&trek, cx);
            trek.update(cx, |ws, cx| {
                ws.bot_replies_on(&id, "https://relay.example", cx)
            })
            .unwrap();
            let route = bots::read_reply_route(&id).unwrap();
            let send_hold = grok.hold_webhook();
            trek.update(cx, |ws, cx| {
                ws.bot_send(&id, None, "pending".into(), vec![], cx)
            });
            cx.run_until_parked();
            assert!(grok.answer("kept only on the same route"));
            trek.update(cx, |ws, cx| match change {
                "locked" => bots::delete_reply_route(&id),
                "off" => ws.bot_replies_off(&id, cx),
                "rotate" => {
                    ws.bot_replies_on(&id, "https://relay.example", cx).unwrap();
                }
                _ => unreachable!(),
            });
            send_hold.send(()).unwrap();
            cx.run_until_parked();
            if change == "locked" {
                bots::save_reply_route(&id, &route).unwrap();
                read(&trek, cx, &id).await;
                assert_eq!(answers(&trek, cx, &id), ["kept only on the same route"]);
            } else {
                assert!(answers(&trek, cx, &id).is_empty());
                trek.read(cx, |ws, _| {
                    assert!(ws.bot(&id).unwrap().reply_events.is_empty())
                });
            }
        }
    });
}

#[test]
fn starting_another_run_does_not_fail_an_earlier_pending_run() {
    run(async |cx| {
        let trek = open(cx);
        let (grok, id) = setup(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.bot_replies_on(&id, "https://relay.example", cx)
        })
        .unwrap();
        send(&trek, cx, &grok, &id, "first").await;
        send(&trek, cx, &grok, &id, "second").await;
        trek.read(cx, |ws, _| {
            let bot = ws.bot(&id).unwrap();
            let runs: Vec<_> = ws
                .bot_messages(&id, bots::grok_bot::RUNS)
                .into_iter()
                .filter(|m| m.author == Author::You)
                .collect();
            assert_eq!(runs.len(), 2);
            for run in runs {
                assert!(ws.bot_run_awaiting_reply(bot, &run.id, run.at));
            }
        });
    });
}

/// The Replies settings stay inside the sheet at any window width: a relay's error wraps beside
/// Turn on replies rather than running off the sheet's edge, and the instructions to paste show
/// whole rather than cut off in a box of their own.
#[test]
fn replies_settings_fit_the_sheet() {
    run(async |cx| {
        let trek = open(cx);
        let (_grok, id) = setup(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.open_bots(cx);
            ws.select_bot(Some(id.clone()), cx);
        });
        trek.render(cx);
        trek.click(cx, "bot-header");
        trek.render(cx);
        // The placeholder itself, as pressing Turn on with it left in gives.
        trek.click(cx, "bot-replies-relay");
        trek.type_text(cx, reply::RELAY_HINT);
        trek.click(cx, "bot-replies-on");
        assert!(
            trek.read(cx, |ws, _| ws.bot(&id).unwrap().replies.is_none()),
            "the hint left in the field is no relay"
        );
        assert!(
            trek.window(cx, |window, _| window
                .try_find(gpui_kit::ElementId::from("bot-replies-error"))
                .is_some()),
            "Turn on replies says why"
        );
        for width in [1280., 900., 700.] {
            // Tall enough that the whole section is on screen without scrolling the sheet.
            cx.simulate_window_resize(trek.window, size(px(width), px(2400.)));
            trek.render(cx);
            let sheet = trek
                .bounds(cx, "bot-settings")
                .unwrap_or_else(|| panic!("at {width}: the sheet is open"));
            assert!(
                sheet.left() >= px(0.) && sheet.right() <= px(width),
                "at {width}: the sheet fits the window: {sheet:?}"
            );
            for part in [
                "bot-replies-error",
                "bot-replies-instructions",
                "bot-replies-relay",
            ] {
                let b = trek.bounds(cx, part).unwrap_or_else(|| {
                    let drawn = trek.window(cx, |w, _| {
                        w.try_find(gpui_kit::ElementId::from(part))
                            .map(|e| e.bounds())
                    });
                    panic!("at {width}: {part} is on screen (drawn at {drawn:?}, sheet {sheet:?})")
                });
                assert!(
                    b.left() >= sheet.left() && b.right() <= sheet.right(),
                    "at {width}: {part} stays inside the sheet: {b:?} in {sheet:?}"
                );
            }
            let error = trek.bounds(cx, "bot-replies-error").unwrap();
            let on = trek.bounds(cx, "bot-replies-on").unwrap();
            assert!(
                error.size.height > on.size.height,
                "at {width}: the long error wraps onto more lines: {error:?}"
            );
            // The old box stopped at 180 px and cut the rest off; the text needs more.
            let how = trek.bounds(cx, "bot-replies-instructions").unwrap();
            assert!(
                how.size.height > px(180.),
                "at {width}: the instructions show whole: {how:?}"
            );
        }
    });
}
