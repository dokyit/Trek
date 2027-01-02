//! A custom OpenAI-compatible endpoint, from adding it to a thread's answer: its models listed
//! (and typed), its row in Settings › Models, a thread on it streamed from a stand-in server on
//! this computer, and its removal. The endpoints are registered process-wide
//! (`trek_core::custom_endpoint`), so the tests here take turns: two at once would take each
//! other's away.

mod common;

use common::{Trek, open, run};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use trek_app::idle_sessions::{self, Keep};
use trek_app::settings_view::shown;
use trek_app::workspace::custom_endpoints::EndpointStatus;
use trek_app::workspace::{Route, Scope, SettingsSection};
use trek_core::{AgentId, RunState};
use trek_i18n::{said, t};

/// Held by a test for as long as it runs. One that failed doesn't fail the next.
static TURN: Mutex<()> = Mutex::new(());

/// What the stand-in server was asked: each request's line and its `Authorization` header.
type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// What the last chat request carried.
static LAST_CHAT: Mutex<String> = Mutex::new(String::new());

/// A server on this computer that lists two models and answers a chat as a streamed reply.
fn stand_in() -> (u16, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Seen = Arc::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let log = log.clone();
            std::thread::spawn(move || answer(stream, &log));
        }
    });
    (port, seen)
}

fn answer(mut stream: TcpStream, log: &Seen) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let (mut length, mut auth) = (0usize, None);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
            break;
        }
        let lower = header.to_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
        if lower.starts_with("authorization:") {
            auth = Some(header["authorization:".len()..].trim().to_string());
        }
    }
    let mut body = vec![0u8; length];
    let _ = reader.read_exact(&mut body);
    let line = line.trim().to_string();
    log.lock().unwrap().push((line.clone(), auth));
    let (status, kind, body) = if line.starts_with("GET /v1/models") {
        (
            200,
            "application/json",
            r#"{"data":[{"id":"m1"},{"id":"m2"}]}"#.to_string(),
        )
    } else if line.starts_with("POST /v1/chat/completions") {
        *LAST_CHAT.lock().unwrap() = String::from_utf8_lossy(&body).into_owned();
        let chunk = |delta: &str, finish: &str| {
            format!(
                "data: {}\n\n",
                serde_json::json!({ "choices": [{ "delta": { "content": delta }, "finish_reason": if finish.is_empty() { serde_json::Value::Null } else { finish.into() } }] })
            )
        };
        (
            200,
            "text/event-stream",
            format!(
                "{}{}data: [DONE]\n\n",
                chunk("Hello from ", ""),
                chunk("the stand-in.", "stop")
            ),
        )
    } else {
        (404, "text/plain", "404 page not found".to_string())
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
}

async fn status_is(trek: &Trek, cx: &mut gpui_kit::TestAppContext, id: &str, want: EndpointStatus) {
    let id = id.to_string();
    trek.wait(cx, "the endpoint to say what it found", move |ws| {
        ws.custom_status.get(&id) == Some(&want)
    })
    .await;
}

#[test]
fn a_custom_endpoint_is_added_listed_used_and_removed() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    run(async |cx| {
        let (port, seen) = stand_in();
        let trek = open(cx);
        // A key made now: nothing in this test is a real one.
        let key = format!("test-{}", uuid::Uuid::new_v4().simple());

        // An address that isn't safe is refused, with why, and adds nothing.
        let refused = trek.update(cx, |ws, cx| {
            ws.add_custom_endpoint("Public", "http://example.com/v1", "", "", cx)
        });
        assert!(refused.unwrap_err().contains("needs https://"));
        assert!(trek.read(cx, |ws, _| ws.custom_endpoints().is_empty()));

        // Added as it'd be typed: no scheme, no path.
        let id = trek
            .update(cx, |ws, cx| {
                ws.add_custom_endpoint("Stand-in", &format!("127.0.0.1:{port}"), &key, "", cx)
            })
            .unwrap();
        assert!(id.starts_with("custom-"), "{id}");
        assert_eq!(
            trek.read(cx, |ws, _| ws.custom_endpoints()[0].base_url.clone()),
            format!("http://127.0.0.1:{port}/v1")
        );
        status_is(&trek, cx, &id, EndpointStatus::Works(2)).await;
        // Asked with the key it was given.
        assert!(seen.lock().unwrap().iter().any(|(line, auth)| {
            line.starts_with("GET /v1/models") && auth.as_deref() == Some(&format!("Bearer {key}"))
        }));

        // Its models are on offer, and so is the endpoint, under its own name.
        let agent = AgentId::Direct(id.clone());
        let listed = |trek: &Trek, cx: &mut gpui_kit::TestAppContext| -> Vec<String> {
            trek.read(cx, |ws, _| {
                ws.models_for(&AgentId::Direct(id.clone()))
                    .into_iter()
                    .map(|m| m.id)
                    .collect()
            })
        };
        assert_eq!(listed(&trek, cx), ["m1", "m2"]);
        assert!(trek.read(cx, |ws, _| ws.ready_agents().contains(&agent)));
        assert_eq!(agent.display_name(), "Stand-in");

        // A model typed for a server that doesn't list it joins the list.
        trek.update(cx, |ws, cx| {
            ws.edit_custom_endpoint(&id, "Stand-in", "m3, m1", cx)
        });
        assert_eq!(listed(&trek, cx), ["m1", "m2", "m3"]);

        // Settings says so beside its name. (Tall enough for the form without scrolling.)
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(2400.)),
        );
        trek.update(cx, |ws, cx| {
            ws.open_settings(SettingsSection::CustomEndpoints, cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, format!("endpoint-{id}-status")));
        assert!(trek.visible(cx, format!("endpoint-{id}-edit")));
        assert!(trek.visible(cx, "endpoint-add"));
        trek.click(cx, "endpoint-add");
        trek.render(cx);
        assert!(trek.visible(cx, "endpoint-save"));
        trek.click(cx, "endpoint-cancel");
        trek.render(cx);
        assert!(!trek.visible(cx, "endpoint-save"));

        // A thread on it: its words stream in, from the server on this computer.
        trek.update(cx, |ws, _| {
            ws.draft_prefs.agent = AgentId::Direct(id.clone());
            ws.draft_prefs.model = Some("m1".into());
        });
        trek.update(cx, |ws, cx| {
            ws.navigate(trek_app::workspace::Route::Draft { project: None }, cx)
        });
        trek.render(cx);
        let thread = trek.send(cx, "hi");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        assert!(
            trek.answers(cx, &thread)
                .contains("Hello from the stand-in."),
            "{}",
            trek.answers(cx, &thread)
        );
        assert!(seen.lock().unwrap().iter().any(|(line, auth)| {
            line.starts_with("POST /v1/chat/completions")
                && auth.as_deref() == Some(&format!("Bearer {key}"))
        }));

        // The key is kept for the place it was saved for, not for the id alone.
        let account =
            trek_core::custom_endpoint::key_account(&id, &format!("http://127.0.0.1:{port}/v1"));
        assert_eq!(
            trek_core::settings::secrets::stored_api_key(&account).as_deref(),
            Some(key.as_str())
        );
        assert!(trek_core::settings::secrets::stored_api_key(&id).is_none());

        // An address changed in the settings file finds no key, and none is sent there.
        let (other_port, other_seen) = stand_in();
        trek.update(cx, |ws, cx| {
            ws.settings.custom_endpoints[0].base_url = format!("http://127.0.0.1:{other_port}/v1");
            trek_core::custom_endpoint::sync(&ws.settings.custom_endpoints);
            ws.check_custom_endpoint(&id, None, cx);
        });
        let watched = other_seen.clone();
        trek.wait(cx, "the new address to be asked", move |_| {
            watched
                .lock()
                .unwrap()
                .iter()
                .any(|(line, _)| line.starts_with("GET /v1/models"))
        })
        .await;
        assert!(
            other_seen
                .lock()
                .unwrap()
                .iter()
                .all(|(_, auth)| auth.is_none()),
            "{:?}",
            other_seen.lock().unwrap()
        );
        // Put back, its key is found again.
        trek.update(cx, |ws, _| {
            ws.settings.custom_endpoints[0].base_url = format!("http://127.0.0.1:{port}/v1");
            trek_core::custom_endpoint::sync(&ws.settings.custom_endpoints);
        });

        // Removing the key takes it from the store, and the thread on the endpoint ends.
        assert!(trek.read(cx, |ws, _| ws.live[&thread].commands.is_some()));
        trek.update(cx, |ws, cx| ws.remove_custom_key(&id, cx).detach());
        let gone_key = account.clone();
        trek.wait(cx, "the key to go", move |ws| {
            trek_core::settings::secrets::stored_api_key(&gone_key).is_none()
                && ws.live.values().all(|l| l.commands.is_none())
        })
        .await;

        // Removed: it's no provider, and the thread says where it went.
        trek.update(cx, |ws, _| {
            ws.settings.general.default_agent = AgentId::Direct(id.clone()).key();
        });
        trek.update(cx, |ws, cx| ws.remove_custom_endpoint(&id, cx).detach());
        let gone = id.clone();
        trek.wait(cx, "the endpoint to go", move |ws| {
            ws.custom_endpoints().is_empty() && trek_core::catalog::direct_provider(&gone).is_none()
        })
        .await;
        assert!(!trek.read(cx, |ws, _| ws.ready_agents().contains(&agent)));
        assert!(trek_core::settings::secrets::stored_api_key(&account).is_none());
        // New threads aren't left pointing at it.
        assert_ne!(
            trek.read(cx, |ws, _| ws.settings.general.default_agent.clone()),
            AgentId::Direct(id.clone()).key()
        );
    });
}

/// A key saved for an address the endpoint no longer has is not left behind when the endpoint is
/// removed: nothing under its id stays in a store that lists what it holds.
#[test]
fn removing_an_endpoint_leaves_no_key_under_its_id() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    run(async |cx| {
        let (port, _) = stand_in();
        let (other_port, _) = stand_in();
        let trek = open(cx);
        let key = format!("test-{}", uuid::Uuid::new_v4().simple());
        let id = trek
            .update(cx, |ws, cx| {
                ws.add_custom_endpoint("Stand-in", &format!("127.0.0.1:{port}"), &key, "", cx)
            })
            .unwrap();
        let saved_for =
            trek_core::custom_endpoint::key_account(&id, &format!("http://127.0.0.1:{port}/v1"));
        let waited = saved_for.clone();
        trek.wait(cx, "the key to be saved", move |_| {
            trek_core::settings::secrets::stored_api_key(&waited).is_some()
        })
        .await;
        // A key an earlier build saved under the bare id is swept too.
        trek_core::settings::secrets::set_api_key(&id, &key).unwrap();

        // The address is changed in the settings file, then the endpoint is removed.
        trek.update(cx, |ws, _| {
            ws.settings.custom_endpoints[0].base_url = format!("http://127.0.0.1:{other_port}/v1");
            trek_core::custom_endpoint::sync(&ws.settings.custom_endpoints);
        });
        trek.update(cx, |ws, cx| ws.remove_custom_endpoint(&id, cx).detach());
        let gone = id.clone();
        trek.wait(cx, "its keys to go", move |ws| {
            ws.custom_endpoints().is_empty()
                && trek_core::keychain::accounts().is_some_and(|all| {
                    !all.iter()
                        .any(|a| a == &gone || a.starts_with(&format!("{gone}@")))
                })
        })
        .await;
    });
}

/// What the form's fields suggest, why it refused what's typed and what's wrong with an endpoint,
/// with the form left open while the language changes.
#[test]
fn an_endpoint_and_its_form_follow_a_change_of_language() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    run(async |cx| {
        let (port, _) = stand_in();
        let trek = open(cx);
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("en"));
        let id = trek
            .update(cx, |ws, cx| {
                ws.add_custom_endpoint("Stand-in", &format!("127.0.0.1:{port}"), "", "", cx)
            })
            .unwrap();
        status_is(&trek, cx, &id, EndpointStatus::Works(2)).await;
        let failed = said!("endpoint-key-refused", place = "127.0.0.1");
        trek.update(cx, |ws, _| {
            let failed = EndpointStatus::Failed(failed.clone());
            ws.custom_status.insert(id.clone(), failed);
        });
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(2400.)),
        );
        trek.update(cx, |ws, cx| {
            ws.open_settings(SettingsSection::CustomEndpoints, cx)
        });
        trek.render(cx);
        trek.click(cx, "endpoint-add");
        trek.render(cx);
        trek.click(cx, "endpoint-save");
        let mut english = vec![];
        for code in ["en", "it"] {
            trek_i18n::apply(Some(code));
            shown::take();
            trek.update(cx, |_, cx| cx.notify());
            trek.render(cx);
            let said = shown::take();
            let wanted = vec![
                t!("endpoint-address-example"),
                said!("endpoint-address-missing").shown().into_owned(),
                failed.shown().into_owned(),
            ];
            for words in &wanted {
                assert!(said.contains(words), "{code}: no {words:?} in {said:?}");
                assert!(!english.contains(words), "{code}: {words:?} is English");
            }
            english = wanted;
        }
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
        trek.update(cx, |ws, cx| ws.remove_custom_endpoint(&id, cx).detach());
        trek.wait(cx, "it to go", |ws| ws.custom_endpoints().is_empty())
            .await;
    });
}

/// Typing the first message of a chat starts its session, in the folder the thread then has. The
/// server hears nothing until the message goes, and a chat never sent leaves no folder.
#[test]
fn a_chats_session_and_folder_are_ready_before_its_message_goes() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    run(async |cx| {
        let (port, seen) = stand_in();
        let trek = open(cx);
        let id = trek
            .update(cx, |ws, cx| {
                ws.add_custom_endpoint("Stand-in", &format!("127.0.0.1:{port}"), "", "", cx)
            })
            .unwrap();
        status_is(&trek, cx, &id, EndpointStatus::Works(2)).await;
        trek.update(cx, |ws, cx| {
            ws.draft_prefs.agent = AgentId::Direct(id.clone());
            ws.draft_prefs.model = Some("m1".into());
            ws.navigate(Route::Draft { project: None }, cx)
        });
        trek.render(cx);
        let folder = |trek: &Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.warm.as_ref().map(|(key, _, _)| key.1.clone())
            })
        };

        trek.type_text(cx, "hi");
        trek.wait(cx, "a session to start", |ws| ws.warm.is_some())
            .await;
        let unsent = folder(&trek, cx).unwrap();
        assert!(unsent.join(".git").exists(), "{unsent:?}");
        // A program still at work there, as the git its session runs as it starts can be: Windows
        // keeps the folder until it has ended, so the first try to take it away fails.
        let mut at_work = trek_core::procs::command(trek_core::git::git_program())
            .args(["hash-object", "--stdin"])
            .current_dir(&unsent)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // Left for longer than a session is kept: it goes, and so does the folder.
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(95));
        trek.update(cx, |ws, cx| {
            ws.reap_idle_sessions(cx.background_executor().now())
        });
        assert!(folder(&trek, cx).is_none());
        at_work.kill().unwrap();
        at_work.wait().unwrap();
        trek.wait(cx, "its folder to go", |_| !unsent.exists())
            .await;

        trek.type_text(cx, " there");
        trek.wait(cx, "a session to start again", |ws| ws.warm.is_some())
            .await;
        let ready = folder(&trek, cx).unwrap();
        let asked = |what: &str| {
            let seen = seen.lock().unwrap();
            seen.iter()
                .filter(|(line, _)| line.starts_with(what))
                .count()
        };
        assert_eq!(
            (asked("POST"), asked("HEAD")),
            (0, 0),
            "nothing before Send"
        );
        trek.press(cx, "enter");
        let thread = trek.thread_id(cx);
        trek.wait_done(cx, &thread, RunState::Idle).await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&thread).unwrap().cwd.clone()),
            Some(ready)
        );
        assert!(
            trek.answers(cx, &thread)
                .contains("Hello from the stand-in.")
        );
        assert_eq!(asked("POST /v1/chat/completions"), 1);

        // Compacted, it can search what was said, as a session started with its thread can.
        for text in ["/compact", "and then?"] {
            trek.update(cx, |ws, cx| ws.send_to(&thread, text.into(), vec![], cx));
            trek.wait_done(cx, &thread, RunState::Idle).await;
        }
        let last = LAST_CHAT.lock().unwrap().clone();
        assert!(last.contains("and then?"));
        let last: serde_json::Value = serde_json::from_str(&last).unwrap();
        let tools = last["tools"].as_array().unwrap();
        let has = |name: &str| tools.iter().any(|t| t["function"]["name"] == name);
        assert!(has("bash") && has("transcript_search"), "{tools:?}");

        // A key saved while a message is typed: what was started without it goes.
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        trek.render(cx);
        trek.type_text(cx, "more");
        trek.wait(cx, "a session for the next chat", |ws| ws.warm.is_some())
            .await;
        let key = format!("test-{}", uuid::Uuid::new_v4().simple());
        trek.update(cx, |ws, cx| ws.save_custom_key(&id, &key, cx));
        trek.wait(cx, "it to go with the new key", |ws| ws.warm.is_none())
            .await;
        trek.update(cx, |ws, cx| ws.remove_custom_endpoint(&id, cx).detach());
        trek.wait(cx, "the endpoint to go", |ws| {
            ws.custom_endpoints().is_empty()
        })
        .await;
    });
}

/// A session started by typing in a thread there already was ends once it's been quiet as long as
/// any other, if nothing was sent. One that was written to stays: only it has what was said.
#[test]
fn a_session_typing_started_in_a_thread_ends_if_nothing_is_sent() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    run(async |cx| {
        let (port, _seen) = stand_in();
        let trek = open(cx);
        let id = trek
            .update(cx, |ws, cx| {
                ws.add_custom_endpoint("Stand-in", &format!("127.0.0.1:{port}"), "", "", cx)
            })
            .unwrap();
        status_is(&trek, cx, &id, EndpointStatus::Works(2)).await;
        trek.update(cx, |ws, cx| {
            ws.draft_prefs.agent = AgentId::Direct(id.clone());
            ws.draft_prefs.model = Some("m1".into());
            ws.navigate(Route::Draft { project: None }, cx)
        });
        trek.render(cx);
        let thread = trek.send(cx, "the first thing said");
        trek.wait_done(cx, &thread, RunState::Idle).await;

        let runs = |trek: &Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| ws.live[&thread].commands.is_some())
        };
        let quiet_spell = |cx: &mut gpui_kit::TestAppContext| {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(95));
            trek.update(cx, |ws, cx| {
                let now = cx.background_executor().now();
                let why = idle_sessions::keep(&ws.quiet(&thread), now);
                ws.reap_idle_sessions(now);
                why
            })
        };
        assert_eq!(quiet_spell(cx), Some(Keep::CantReopen));
        assert!(runs(&trek, cx));

        // A new key ends it, as Trek starting again would. Typing starts the next.
        let key = format!("test-{}", uuid::Uuid::new_v4().simple());
        trek.update(cx, |ws, cx| ws.save_custom_key(&id, &key, cx));
        trek.wait(cx, "it to go with the new key", |ws| {
            ws.live[&thread].commands.is_none()
        })
        .await;
        let typed = |cx: &mut gpui_kit::TestAppContext| {
            trek.update(cx, |ws, cx| {
                ws.warm_up_in(&Scope::Thread(thread.clone()), cx)
            })
        };
        typed(cx);
        assert!(runs(&trek, cx));
        // What it says as it starts may come in late, which counts as not quiet yet.
        let mut why = quiet_spell(cx);
        for _ in 0..100 {
            if why != Some(Keep::Recent) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            why = quiet_spell(cx);
        }
        assert_eq!(why, None);
        assert!(!runs(&trek, cx), "nothing was sent: it ends");

        // Typed in again and sent this time: the thread goes on from what was said, and stays.
        typed(cx);
        assert!(runs(&trek, cx));
        trek.update(cx, |ws, cx| {
            ws.send_to(&thread, "and the next".into(), vec![], cx)
        });
        trek.wait_done(cx, &thread, RunState::Idle).await;
        let last = LAST_CHAT.lock().unwrap().clone();
        assert!(
            last.contains("the first thing said") && last.contains("and the next"),
            "{last}"
        );
        assert_eq!(quiet_spell(cx), Some(Keep::CantReopen));
        assert!(runs(&trek, cx));

        trek.update(cx, |ws, cx| ws.remove_custom_endpoint(&id, cx).detach());
        trek.wait(cx, "the endpoint to go", |ws| {
            ws.custom_endpoints().is_empty()
        })
        .await;
    });
}
