//! Password managers (Settings › Connections): agents name a secret by reference
//! (`op://vault/item/field`), Trek asks on the thread's card, fetches the value with the
//! provider's own CLI, runs the command itself and takes the value out of what comes back. A
//! grant in a project skips the card for what it covers (the same hosts, at Auto or Full
//! access); everything is in the audit log. The rows and the integrations sheet show them.
//!
//! The provider here is a stand-in `op` (`TREK_SECRETS_BIN`), written at run time with a value
//! made at run time: no secret is in this file.
#![cfg(unix)]

mod common;

use common::{Trek, open_with, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use trek_agents::Decision;
use trek_app::ipc::{Call, Reply};
use trek_app::workspace::{Route, SettingsPage};
use trek_core::secrets::audit;
use trek_core::secrets::grants::Length;
use trek_core::{HandHolding, RunState};

/// The stand-in CLI and the grants are the process's: one test at a time.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A value nobody wrote down: the process, the time, and a counter.
fn made_up_value() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    format!("sv{}n{nanos}z", std::process::id())
}

/// A stand-in `op` that has one account and gives `value` for any reference, in a folder of
/// its own that Trek looks in first.
fn stand_in_op(value: &str) -> PathBuf {
    let dir = common::data_dir().join(format!("secrets-bin-{}", made_up_value()));
    std::fs::create_dir_all(&dir).unwrap();
    let op = dir.join("op");
    std::fs::write(
        &op,
        format!(
            "#!/bin/sh\ncase \"$1\" in\n  account) echo '[{{\"email\":\"pat@example.com\",\"url\":\"my.1password.com\"}}]' ;;\n  read) printf '%s' '{value}' ;;\n  *) echo \"[ERROR] 2026/12/10 10:00:00 unknown command\" >&2; exit 1 ;;\nesac\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&op, std::fs::Permissions::from_mode(0o755)).unwrap();
    // SAFETY: tests here run one at a time (`one_at_a_time`), and nothing reads it elsewhere.
    unsafe { std::env::set_var(trek_core::secrets::providers::TEST_BIN_ENV, &dir) };
    dir
}

/// `method` from `thread`'s agent, as `trek-mcp` sends it: its answer's channel.
fn call(
    trek: &Trek,
    cx: &mut TestAppContext,
    thread: &str,
    method: &str,
    params: Value,
) -> async_channel::Receiver<Reply> {
    let (reply, answer) = async_channel::unbounded();
    let call = Call {
        thread: thread.to_string(),
        method: method.into(),
        params,
        reply,
    };
    trek.update(cx, |ws, cx| ws.handle_call(call, cx));
    answer
}

/// The answer, once Trek has one (fetching and running happen off the main thread).
async fn answer(
    cx: &mut TestAppContext,
    rx: &async_channel::Receiver<Reply>,
) -> Result<String, String> {
    let started = std::time::Instant::now();
    loop {
        cx.run_until_parked();
        if let Ok(reply) = rx.try_recv() {
            return match reply {
                Reply::Done(Ok(v)) => Ok(v["text"].as_str().unwrap_or_default().to_string()),
                Reply::Done(Err(e)) => Err(e),
                #[allow(unreachable_patterns)]
                other => panic!("{other:?}"),
            };
        }
        assert!(started.elapsed() < Duration::from_secs(30), "no answer");
        cx.background_executor
            .timer(Duration::from_millis(10))
            .await;
    }
}

/// The card waiting on `id`: its request, title and detail.
async fn card(trek: &Trek, cx: &mut TestAppContext, id: &str) -> (String, String, String) {
    trek.wait(cx, "the card", |ws| {
        ws.live.get(id).is_some_and(|l| !l.permissions.is_empty())
    })
    .await;
    trek.read(cx, |ws, _| {
        let p = &ws.live[id].permissions[0];
        (p.request_id.clone(), p.title.clone(), p.detail.clone())
    })
}

fn no_card(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| ws.live[id].permissions.is_empty())
}

const REFERENCE: &str = "op://Dev/Stripe/credential";

fn run_params(command: &str) -> Value {
    json!({
        "command": command,
        "env": { "STRIPE_KEY": REFERENCE },
        "why": "check the test key works",
    })
}

#[test]
fn a_secret_is_used_by_reference_after_the_card_and_never_shown() {
    let _one = one_at_a_time();
    run(async |cx| {
        let value = made_up_value();
        stand_in_op(&value);
        let trek = open_with(cx, |s| {
            s.secrets.one_password = true;
            s.permissions.full_access_unlocked = true;
        });
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;

        // What the agent can use: providers and shapes, never a value.
        let listed = call(&trek, cx, &id, trek_ipc::LIST_SECRETS, json!({}));
        let listed = answer(cx, &listed).await.unwrap();
        assert!(listed.contains("1Password: op://"), "{listed}");
        assert!(!listed.contains(&value));

        // A use asks on the card: the command, the reference, where it goes, and why.
        let command = "printf 'key=%s\\n' \"$STRIPE_KEY\"";
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            run_params(command),
        );
        let (request, title, detail) = card(&trek, cx, &id).await;
        assert_eq!(title, format!("Use a secret: {REFERENCE}"));
        assert!(detail.contains(command), "{detail}");
        assert!(
            detail.contains("STRIPE_KEY ← op://Dev/Stripe/credential (1Password)"),
            "{detail}"
        );
        assert!(detail.contains("Why: check the test key works"), "{detail}");
        assert!(!detail.contains(&value));
        assert_eq!(trek.run_state(cx, &id), RunState::NeedsYou);
        // Asked at every level, and the session's yes becomes a grant in the project.
        assert!(trek.read(cx, |ws, _| ws.session_approval_offered(&id, &request)));
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
        let out = answer(cx, &rx).await.unwrap();
        assert!(out.contains("Exit code 0") && out.contains("key="), "{out}");
        assert!(!out.contains(&value), "the value came back: {out}");
        // The thread says it was used, without the value.
        let said = format!("{:?}", trek.items(cx, &id));
        assert!(
            said.contains(&format!("Used {REFERENCE} · allowed once")),
            "{said}"
        );
        assert!(!said.contains(&value));

        // Declined: nothing is fetched, and the agent is told not to try another way.
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            run_params(command),
        );
        let (request, ..) = card(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Deny, cx));
        let no = answer(cx, &rx).await.unwrap_err();
        assert!(
            no.contains("didn't allow") && no.contains("another way"),
            "{no}"
        );

        // Allowed in this project for an hour: at Full access, the same command to the same
        // hosts (none) doesn't ask again.
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::FullAccess, cx)
        })
        .unwrap();
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            run_params(command),
        );
        let (request, ..) = card(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| {
            ws.secret_allow_in_project(&id, &request, Length::Hour, cx)
        });
        assert!(answer(cx, &rx).await.unwrap().contains("key="));
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            run_params(command),
        );
        let out = answer(cx, &rx).await.unwrap();
        assert!(out.contains("key=") && !out.contains(&value), "{out}");
        assert!(no_card(&trek, cx, &id), "the grant answered it");

        // A command that sends it somewhere new asks again, grant or not.
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            run_params("curl -H \"Authorization: Bearer $STRIPE_KEY\" https://api.example.net/v1"),
        );
        let (request, _, detail) = card(&trek, cx, &id).await;
        assert!(detail.contains("Sends to: api.example.net"), "{detail}");
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Deny, cx));
        answer(cx, &rx).await.unwrap_err();

        // Below Auto, a grant doesn't answer: the card asks.
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::Supervised, cx)
        })
        .unwrap();
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            run_params(command),
        );
        let (request, ..) = card(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Deny, cx));
        answer(cx, &rx).await.unwrap_err();

        // The grant is listed for the agent, still without the value.
        let listed = call(&trek, cx, &id, trek_ipc::LIST_SECRETS, json!({}));
        let listed = answer(cx, &listed).await.unwrap();
        assert!(
            listed.contains(&format!("{REFERENCE} (granted)")),
            "{listed}"
        );

        // A file for the turn: only the user can read it, and it goes when the turn ends.
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::USE_SECRET,
            json!({ "reference": REFERENCE, "why": "a config needs it" }),
        );
        let (request, ..) = card(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
        let told = answer(cx, &rx).await.unwrap();
        assert!(!told.contains(&value));
        let path = told
            .split("the file ")
            .nth(1)
            .and_then(|r| r.split(" until").next())
            .map(PathBuf::from)
            .expect("a path");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), value);
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(trek_core::session_secrets::forget_turn(&id));
        assert!(!path.exists());

        // Off in Settings, it isn't fetched.
        trek.update(cx, |ws, cx| {
            ws.settings.secrets.one_password = false;
            ws.save_settings(cx);
        });
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            run_params(command),
        );
        let off = answer(cx, &rx).await.unwrap_err();
        assert!(off.contains("1Password is off in Trek"), "{off}");

        // A reason is required.
        let rx = call(
            &trek,
            cx,
            &id,
            trek_ipc::RUN_WITH_SECRETS,
            json!({ "command": command, "env": { "STRIPE_KEY": REFERENCE } }),
        );
        assert!(
            answer(cx, &rx)
                .await
                .unwrap_err()
                .contains("why is required")
        );

        // Everything is in the log, which holds together and never has the value.
        let (events, integrity) = audit::read(500);
        assert_eq!(integrity, audit::Integrity::Intact);
        let kinds: Vec<audit::Kind> = events.iter().rev().filter_map(|e| e.kind).collect();
        for kind in [
            audit::Kind::Requested,
            audit::Kind::Allowed,
            audit::Kind::Used,
            audit::Kind::Denied,
            audit::Kind::Granted,
        ] {
            assert!(kinds.contains(&kind), "{kind:?} in {kinds:?}");
        }
        assert!(
            events
                .iter()
                .any(|e| e.kind == Some(audit::Kind::Allowed) && e.by.starts_with("grant op://")),
            "the grant is named as what allowed it"
        );
        assert!(!audit::csv().contains(&value));
        // Grants made here don't outlive the test.
        for g in trek_core::secrets::grants::in_memory() {
            trek.update(cx, |ws, cx| ws.secret_revoke(&g, cx));
        }
    });
}

#[test]
fn the_rows_say_where_each_stands_and_the_catalog_finds_them() {
    use trek_app::settings_view::shown;
    let _one = one_at_a_time();
    run(async |cx| {
        stand_in_op(&made_up_value());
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
        // 1Password is there and off; Bitwarden's CLIs aren't; no Apple Passwords row.
        trek.wait_until(cx, "the rows' read", |trek, cx| {
            said(trek, cx)
                .iter()
                .any(|t| t.contains("pat@example.com on my.1password.com"))
        })
        .await;
        let all = said(&trek, cx);
        for name in trek_core::secrets::reference::Provider::ALL.map(|p| p.name()) {
            assert!(all.iter().any(|t| t == name), "{name} in {all:?}");
        }
        assert!(!all.iter().any(|t| t.contains("Apple Passwords")));
        assert!(trek.visible(cx, "secrets-1password-switch"));
        // Install where a package manager can fetch the CLI (Homebrew, winget), else a link.
        assert!(
            trek.visible(cx, "secrets-bitwarden-install")
                || trek.visible(cx, "secrets-bitwarden-get")
        );
        trek.click(cx, "secrets-1password-switch");
        trek.wait(cx, "on", |ws| ws.settings.secrets.one_password)
            .await;

        // Its sheet: installed, connected through the app, given to agents.
        trek.click(cx, "secrets-1password-setup");
        let sheet = said(&trek, cx);
        assert!(trek.visible(cx, "secrets-sheet"));
        assert!(trek.visible(cx, "connect-step-1-done") && trek.visible(cx, "connect-step-3-done"));
        // How it unlocks: Touch ID on a Mac, Windows Hello on Windows, the system's unlock elsewhere.
        assert!(
            sheet.iter().any(|t| t.contains("asks you to unlock it")),
            "{sheet:?}"
        );
        trek.click(cx, "secrets-sheet-done");

        // Activity: the log and the grants.
        trek.click(cx, "secrets-activity");
        assert!(trek.visible(cx, "secrets-activity-sheet"));
        trek.click(cx, "secrets-activity-done");

        // The integrations sheet finds them under a search, and a card opens the manager's sheet.
        trek.click(cx, "mcp-browse");
        trek.render(cx);
        trek.type_text(cx, "password");
        trek.render(cx);
        cx.run_until_parked();
        assert!(trek.visible(cx, "mkt-manager-1password"));
        assert!(trek.visible(cx, "mkt-manager-bitwarden-secrets"));
        trek.click(cx, "mkt-manager-bitwarden");
        cx.run_until_parked();
        trek.render(cx);
        assert!(trek.visible(cx, "secrets-sheet"));
        assert!(
            trek.visible(cx, "secrets-sheet-get"),
            "Bitwarden's CLI: how to install"
        );
    });
}
