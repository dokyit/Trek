//! App Store Connect (Settings › Connections): Trek runs asc-mcp itself with the key from the
//! Keychain, and a session gets `trek-mcp remote` for it, which never carries the key. Reads run;
//! the tools that hand out a token are never offered; whatever publishes or can't be undone waits
//! on the thread's card every time, at every access level, on the Mac and on the phone, and a
//! session's yes is never offered for it. The row and its sheet say where it stands.
//!
//! Mac only, as the connection is: asc-mcp is a Swift program Trek builds with Xcode.
#![cfg(target_os = "macos")]

mod common;

use common::{Trek, open_with, run};
use gpui_kit::TestAppContext;
use std::sync::{Mutex, MutexGuard};
use trek_agents::{Decision, McpTransport};
use trek_app::workspace::{Route, SettingsPage, app_store_connect as running};
use trek_core::app_store_connect::{self as asc, Credentials};
use trek_core::{HandHolding, RunState};
use trek_remote as tr;

/// The key, the stand-in server and the running asc-mcp are the process's: one test at a time.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

const KEY_ID: &str = "QZ7XK2M9PA";
const ISSUER: &str = "69a6de8e-1f2b-47e3-e053-5b8c7c11a4d1";
const PRIVATE: &str = "-----BEGIN PRIVATE KEY-----\nMIGTAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBHkwdwIBAQQgTESTONLYKEYBODY\n-----END PRIVATE KEY-----";

/// The stand-in asc-mcp (`fixture fake-mcp asc`), with a key in the Keychain.
fn set_up() {
    running::use_test_server(
        trek_test_fixtures::bin("fixture").display().to_string(),
        vec!["fake-mcp".into(), "asc".into()],
    );
    asc::save(&Credentials::new(ISSUER, KEY_ID, PRIVATE).unwrap()).unwrap();
}

/// Run `work` (a call over Trek's channel, which blocks) on a thread of its own while the
/// workspace carries on.
async fn off_thread<T: Send + 'static>(
    cx: &mut TestAppContext,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let work = std::thread::spawn(work);
    loop {
        cx.run_until_parked();
        if work.is_finished() {
            return work.join().unwrap();
        }
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
}

/// The phone's question to Trek, answered.
fn ask<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

/// The card waiting on `id`: its request and title, once it's up.
async fn card(trek: &Trek, cx: &mut TestAppContext, id: &str) -> (String, String) {
    trek.wait(cx, "the approval card", |ws| {
        ws.live.get(id).is_some_and(|l| !l.permissions.is_empty())
    })
    .await;
    trek.read(cx, |ws, _| {
        let p = &ws.live[id].permissions[0];
        (p.request_id.clone(), p.title.to_string())
    })
}

#[test]
fn agents_reach_app_store_connect_through_trek_and_what_publishes_asks_every_time() {
    let _one = one_at_a_time();
    run(async |cx| {
        set_up();
        let trek = open_with(cx, |s| {
            s.tools.app_store_connect = true;
            s.permissions.full_access_unlocked = true;
        });
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;

        // The session gets Trek's own server, with its channel and nothing of the key.
        let mock = common::mock();
        let (servers, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(&id)));
        let key = key.expect("a channel");
        let server = servers
            .iter()
            .find(|s| s.name == asc::SERVER)
            .expect("handed over");
        let McpTransport::Stdio { args, env, .. } = &server.transport else {
            panic!("{server:?}");
        };
        assert_eq!(args, &["remote".to_string(), asc::SERVER.to_string()]);
        let all = format!("{servers:?}");
        for part in [KEY_ID, ISSUER, "TESTONLYKEYBODY"] {
            assert!(!all.contains(part), "the session never carries the key");
        }
        assert!(env.iter().all(|(k, _)| !k.starts_with("ASC_")));

        let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key));
        let call = |method: &'static str, params: serde_json::Value| {
            let client = client.clone();
            move || client.call(method, &params)
        };
        let tool = |name: &str, arguments: serde_json::Value| {
            call(
                "remote_call",
                serde_json::json!({ "server": asc::SERVER, "name": name, "arguments": arguments }),
            )
        };

        // Its tools, less those that hand out a token; those that ask say so.
        let listed = off_thread(
            cx,
            call("remote_tools", serde_json::json!({ "server": asc::SERVER })),
        )
        .await
        .unwrap();
        let names: Vec<&str> = listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "apps_list",
                "app_versions_release",
                "app_versions_submit_for_review",
                "subscriptions_update"
            ]
        );
        assert!(
            listed["tools"][1]["description"]
                .as_str()
                .unwrap()
                .contains(asc::ASKS_NOTE)
        );
        assert!(
            !listed["tools"][0]["description"]
                .as_str()
                .unwrap()
                .contains(asc::ASKS_NOTE)
        );

        // A read runs straight away, with the key in asc-mcp's environment alone (and hidden
        // should it come back) and a home of its own.
        let read = off_thread(cx, tool("apps_list", serde_json::json!({})))
            .await
            .unwrap();
        let text = read["content"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("called apps_list"), "{text}");
        assert!(
            !text.contains(KEY_ID) && text.contains("[ASC_KEY_ID hidden]"),
            "{text}"
        );
        assert!(text.ends_with("own home true"), "{text}");
        assert!(trek.read(cx, |ws, _| ws.live[&id].permissions.is_empty()));

        // A token is never handed out, even if asked for by name.
        let refused = off_thread(cx, tool("auth_generate_token", serde_json::json!({})))
            .await
            .unwrap_err();
        assert!(refused.contains("Trek doesn't offer"), "{refused}");

        // Releasing waits on the card; declined, nothing is done.
        let waiting = std::thread::spawn(tool(
            "app_versions_release",
            serde_json::json!({ "version_id": "v1" }),
        ));
        let (request, title) = card(&trek, cx, &id).await;
        assert_eq!(title, "App Store Connect: Release on the App Store");
        assert_eq!(trek.run_state(cx, &id), RunState::NeedsYou);
        let detail = trek.read(cx, |ws, _| ws.live[&id].permissions[0].detail.clone());
        assert!(detail.contains("Tool: app_versions_release") && detail.contains("version_id: v1"));
        // No session's yes for it, on the Mac or the phone, and Full access doesn't answer it.
        assert!(!trek.read(cx, |ws, _| ws.session_approval_offered(&id, &request)));
        assert!(
            trek.read(cx, |ws, _| ws.rule_asking(&id, &request))
                .is_some_and(|r| r
                    .line()
                    .starts_with("Trek always asks about App Store Connect"))
        );
        // A passkey is asked every time too, but may still be allowed for the session.
        let (passkey, _answer) = trek.update(cx, |ws, cx| {
            ws.browser_ask_each_time(&id, "Use a passkey".into(), "example.com".into(), cx)
        });
        assert!(trek.read(cx, |ws, _| ws.session_approval_offered(&id, &passkey)));
        assert!(
            trek.read(cx, |ws, _| ws.rule_asking(&id, &passkey))
                .is_none()
        );
        trek.update(cx, |ws, cx| ws.browser_withdraw(&id, &passkey, cx));
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::FullAccess, cx)
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(card(&trek, cx, &id).await.0, request, "still asked");
        trek.update(cx, |ws, _| ws.start_test_remote());
        let t = ask(&trek, cx, |reply| tr::HostRequest::Transcript {
            thread_id: id.clone(),
            after_seq: None,
            limit: None,
            reply,
        })
        .unwrap();
        let asked_by = t.items.iter().find_map(|i| match &i.body {
            tr::ItemBody::Approval {
                request_id,
                asked_by,
                asked_by_trek: true,
                ..
            } if *request_id == request => Some(asked_by.clone()),
            _ => None,
        });
        assert!(
            asked_by
                .flatten()
                .is_some_and(|r| r.contains("App Store Connect")),
            "the phone offers no session's yes: {t:?}"
        );
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Deny, cx));
        let declined = off_thread(cx, move || waiting.join().unwrap()).await;
        // `trek-mcp remote` hands the agent the reason as the tool's answer.
        let declined = declined.unwrap_err();
        assert!(declined.contains("didn't allow"), "{declined}");

        // Allowed (even "for the session"), it runs: once.
        for _ in 0..2 {
            let waiting = std::thread::spawn(tool(
                "app_versions_submit_for_review",
                serde_json::json!({ "version_id": "v1" }),
            ));
            let (request, title) = card(&trek, cx, &id).await;
            assert_eq!(title, "App Store Connect: Submit to App Review");
            trek.update(cx, |ws, cx| {
                ws.respond(&id, &request, Decision::AllowForSession, cx)
            });
            let done = off_thread(cx, move || waiting.join().unwrap())
                .await
                .unwrap();
            let text = done["content"][0]["text"].as_str().unwrap();
            assert!(
                text.starts_with("called app_versions_submit_for_review"),
                "{text}"
            );
        }

        // One tool both drafts and turns on Family Sharing: its arguments decide.
        let draft = off_thread(
            cx,
            tool("subscriptions_update", serde_json::json!({ "name": "Pro" })),
        )
        .await
        .unwrap();
        assert!(
            draft["content"][0]["text"]
                .as_str()
                .unwrap()
                .starts_with("called")
        );
        let waiting = std::thread::spawn(tool(
            "subscriptions_update",
            serde_json::json!({ "family_sharable": true }),
        ));
        let (request, title) = card(&trek, cx, &id).await;
        assert_eq!(title, "App Store Connect: Turn on Family Sharing");
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Deny, cx));
        off_thread(cx, move || waiting.join().unwrap()).await.ok();

        // Off in Settings, nothing reaches it.
        trek.update(cx, |ws, cx| {
            ws.settings.tools.app_store_connect = false;
            ws.save_settings(cx);
        });
        let off = off_thread(cx, tool("apps_list", serde_json::json!({})))
            .await
            .unwrap_err();
        assert!(off.contains("off in Trek"), "{off}");
        let (servers, _) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(&id)));
        assert!(servers.iter().all(|s| s.name != asc::SERVER));
        running::stop();
        asc::remove().ok();
    });
}

#[test]
fn the_row_says_where_it_stands_and_its_sheet_sets_it_up() {
    use trek_app::settings_view::shown;
    let _one = one_at_a_time();
    run(async |cx| {
        set_up();
        asc::remove().unwrap();
        let trek = open_with(cx, |_| {});
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4400.)),
        );
        let said = |trek: &Trek, cx: &mut TestAppContext| {
            trek.render(cx);
            cx.run_until_parked();
            shown::take();
            trek.render(cx);
            shown::take()
        };
        // No key yet: it needs one, and has no switch.
        trek.wait_until(cx, "the row's read", |trek, cx| {
            said(trek, cx).iter().any(|t| t == "Needs an API key")
        })
        .await;
        assert!(trek.visible(cx, "asc-setup") && !trek.visible(cx, "app-store-connect"));

        // The sheet: installed, a key to add, what agents get, what's asked every time.
        trek.click(cx, "asc-setup");
        let shown_now = said(&trek, cx);
        assert!(trek.visible(cx, "asc-sheet"));
        assert!(trek.visible(cx, "connect-step-1-done") && trek.visible(cx, "connect-step-2-todo"));
        assert!(trek.visible(cx, "asc-save-key") && trek.visible(cx, "asc-choose-file"));
        assert!(
            shown_now
                .iter()
                .any(|t| t.contains("before each call that submits for review")),
            "{shown_now:?}"
        );

        // A part of App Store Connect turned on goes in the settings.
        trek.click(cx, "asc-area-pricing");
        assert_eq!(
            trek.read(cx, |ws, _| ws
                .settings
                .tools
                .app_store_connect_areas
                .clone()),
            Some(vec![
                "releases".into(),
                "testflight".into(),
                "pricing".into()
            ])
        );

        // With a key it's there to switch on; the sheet shows its ids masked, never the key.
        asc::save(&Credentials::new(ISSUER, KEY_ID, PRIVATE).unwrap()).unwrap();
        trek.update(cx, |ws, cx| {
            ws.settings.tools.app_store_connect = true;
            ws.save_settings(cx);
        });
        // The sheet reads it again as it opens.
        trek.click(cx, "asc-done");
        trek.render(cx);
        trek.click(cx, "asc-setup");
        trek.wait_until(cx, "the key's read", |trek, cx| {
            said(trek, cx).iter().any(|t| t.contains("Key QZ7X••••"))
        })
        .await;
        let everything = said(&trek, cx).join("\n");
        assert!(!everything.contains(KEY_ID) && !everything.contains(ISSUER));
        assert!(trek.visible(cx, "asc-remove-key"));

        // Removed: gone from the Keychain, and off.
        trek.click(cx, "asc-remove-key");
        trek.wait(cx, "off", |ws| !ws.settings.tools.app_store_connect)
            .await;
        trek.wait_until(cx, "the key gone", |_, _| asc::load() == asc::Stored::None)
            .await;
        running::stop();
    });
}

/// The staff's product digest reads reviews through a server of its own, with the same key, and
/// what it makes of them has neither the key nor who wrote them.
#[test]
fn the_digest_reads_reviews_through_it() {
    use trek_app::workspace::bots::NewTrekBot;
    use trek_core::staff::bus::{DIGEST, LEAD_ROLE, Member};
    use trek_core::staff::digest::{Pick, Source};
    let _one = one_at_a_time();
    run(async |cx| {
        set_up();
        let trek = open_with(cx, |s| s.tools.app_store_connect = true);
        trek.update(cx, |ws, cx| {
            let members: Vec<Member> = [("Maple", LEAD_ROLE), ("Wren", DIGEST)]
                .into_iter()
                .map(|(name, role)| Member {
                    bot: ws
                        .bot_add_trek(
                            NewTrekBot {
                                name: name.into(),
                                agent: Some(common::mock()),
                                ..Default::default()
                            },
                            cx,
                        )
                        .expect("a bot"),
                    role: role.into(),
                })
                .collect();
            let lead = members[0].bot.clone();
            ws.staff_set(&lead, members, cx).expect("a staff");
            assert!(ws.digest_connections(Source::Sentry).is_empty());
            let connection = ws.digest_connections(Source::AppStore)[0].clone();
            let pick = Pick {
                connection,
                id: "1".into(),
                label: "Kite".into(),
                region: String::new(),
            };
            ws.digest_pick(Source::AppStore, pick, cx);
            ws.digest_switch(Source::AppStore, true, cx);
            ws.digest_make(cx).expect("a digest");
        });
        trek.wait(cx, "the digest", |ws| {
            !ws.digest_busy() && !ws.staff().requests.is_empty()
        })
        .await;
        let text = trek.read(cx, |ws, _| ws.staff().requests[0].tasks[0].text.clone());
        assert!(
            text.contains("[2 of 5 stars] Widget: It's empty."),
            "{text}"
        );
        for private in ["robin", KEY_ID, ISSUER] {
            assert!(!text.contains(private), "{text}");
        }
        running::stop();
    });
}
