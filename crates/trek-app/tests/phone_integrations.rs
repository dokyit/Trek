//! Bots and Connections from the phone (`remote/integrations.rs`): the rows say what the Mac's
//! pages say, adding and removing works through the same calls, and what the phone types for a
//! credential ends up in the keychain and nowhere else (not in the settings, the bots file, or
//! a reply). A Telegram that lives in memory (`trek_core::bots::fake`) stands in for the real one;
//! no token here was ever a real one.

mod common;

use common::{open, run};
use trek_app::workspace::{McpCheck, McpSignIn};
use trek_core::bots::{Platform, fake};
use trek_core::mcp_catalog;
use trek_remote as tr;

fn ask<T>(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

async fn ask_later<T>(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
    loop {
        cx.run_until_parked();
        if let Ok(answer) = rx.try_recv() {
            return answer;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        cx.background_executor
            .timer(std::time::Duration::from_millis(20))
            .await;
    }
}

fn bots(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext) -> tr::BotsList {
    ask(trek, cx, |reply| tr::HostRequest::Bots { reply }).unwrap()
}

fn connections(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext) -> tr::ConnectionsList {
    ask(trek, cx, |reply| tr::HostRequest::Connections { reply }).unwrap()
}

#[test]
fn the_mac_offers_both_sections_to_phones() {
    let all = tr::feature::ALL;
    assert!(all.contains(&tr::feature::BOTS));
    assert!(all.contains(&tr::feature::CONNECTIONS));
}

#[test]
fn the_phone_makes_pauses_and_removes_a_trek_bot() {
    run(async |cx| {
        let trek = open(cx);
        let list = bots(&trek, cx);
        assert!(list.bots.is_empty());
        // Add offers every platform, Trek's own first, and New bot's roles and characters.
        assert_eq!(list.platforms.first().map(|p| p.key.as_str()), Some("trek"));
        assert!(
            list.platforms.iter().any(|p| p.key == "telegram"
                && p.credential.as_deref() == Some("Bot token from @BotFather"))
        );
        let mausbot = list.platforms.iter().find(|p| p.key == "mausbot").unwrap();
        assert!(mausbot.signs_in && mausbot.credential.is_none() && !mausbot.names_bot);
        assert_eq!(list.roles.first().map(|r| r.name.as_str()), Some("Quill"));
        assert_eq!(list.pals.len(), 8);

        let made = ask(&trek, cx, |reply| tr::HostRequest::BotHire {
            req: tr::BotHireRequest {
                role_key: "docs".into(),
                name: "Quill".into(),
                instructions: "Keep the README current.".into(),
                schedule: "daily 09:00".into(),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        let quill = made.bots.iter().find(|b| b.name == "Quill").expect("made");
        assert_eq!(quill.platform, "trek");
        assert_eq!(
            quill.detail, "Docs and notes",
            "the role's title, as New bot gives it"
        );
        assert!(quill.on && quill.can_pause);
        assert_eq!(quill.state, tr::BotState::Connected);
        assert_eq!(quill.words, "On a timer");
        let id = quill.id.clone();
        let schedule = trek.read(cx, |ws, _| {
            ws.bot(&id)
                .and_then(|b| b.trek.as_ref())
                .and_then(|t| t.schedule)
        });
        assert!(
            schedule.is_some(),
            "its schedule, parsed as the Mac's field parses it"
        );

        // A schedule that isn't one is refused in the field's words.
        let bad = ask(&trek, cx, |reply| tr::HostRequest::BotHire {
            req: tr::BotHireRequest {
                name: "Wren".into(),
                schedule: "whenever".into(),
                ..Default::default()
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(bad.code, tr::ErrorCode::BadRequest);

        let paused = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::Pause { bot_id: id.clone() },
            reply,
        })
        .unwrap();
        let row = paused.bots.iter().find(|b| b.id == id).unwrap();
        assert!(!row.on);
        assert_eq!(row.state, tr::BotState::Paused);
        assert_eq!(row.words, "Paused");

        let gone = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::Remove { bot_id: id.clone() },
            reply,
        })
        .unwrap();
        assert!(gone.bots.iter().all(|b| b.id != id));
        let again = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::Pause { bot_id: id.clone() },
            reply,
        })
        .unwrap_err();
        assert_eq!(again.code, tr::ErrorCode::NotFound);
    });
}

#[test]
fn a_bot_token_from_the_phone_is_checked_once_and_kept_only_in_the_keychain() {
    run(async |cx| {
        let trek = open(cx);
        let tg = fake::Telegram::default();
        trek.update(cx, |ws, _| ws.bots_stand_in(Platform::Telegram, tg.arc()));
        let token = fake::telegram_token();

        // No token: refused before anything is asked.
        let none = ask(&trek, cx, |reply| tr::HostRequest::BotCheck {
            req: tr::BotCheckRequest {
                platform: "telegram".into(),
                ..Default::default()
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(none.code, tr::ErrorCode::BadRequest);

        let check = ask_later(&trek, cx, |reply| tr::HostRequest::BotCheck {
            req: tr::BotCheckRequest {
                platform: "telegram".into(),
                secret: Some(tr::Secret::new(token.clone())),
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap();
        assert_eq!(check.error, None);
        let account = check.account.clone().expect("the account");
        let remote = account.bots.first().expect("its bot").clone();
        assert_eq!(remote.id, fake::BOT_ID.to_string());
        assert!(!remote.added);
        let reply_text =
            tr::ServerEnvelope::push(tr::ServerMessage::BotCheck(check.clone())).to_json();
        assert!(
            !reply_text.contains(&token),
            "the reply carries no credential"
        );

        // Asking again by its id says the same.
        let same = ask(&trek, cx, |reply| tr::HostRequest::BotCheck {
            req: tr::BotCheckRequest {
                check_id: Some(check.check_id.clone()),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        assert_eq!(same.account, check.account);

        // Added by the check's id: the token isn't sent again.
        let added = ask(&trek, cx, |reply| tr::HostRequest::BotAdd {
            req: tr::BotAddRequest {
                check_id: check.check_id.clone(),
                remote_ids: vec![remote.id.clone()],
                name: String::new(),
                model: None,
                remote_id: None,
            },
            reply,
        })
        .unwrap();
        let row = added
            .bots
            .iter()
            .find(|b| b.platform == "telegram")
            .expect("the Telegram bot")
            .clone();
        assert_eq!(row.name, remote.name);
        assert_eq!(
            trek_core::bots::read_secret(&row.id).as_deref(),
            Some(token.as_str())
        );
        let file = std::fs::read_to_string(trek_core::paths::data_dir().join("bots/bots.json"))
            .unwrap_or_default();
        assert!(!file.contains(&token), "not in bots.json");
        // The check is used up.
        let used = ask(&trek, cx, |reply| tr::HostRequest::BotAdd {
            req: tr::BotAddRequest {
                check_id: check.check_id.clone(),
                remote_ids: vec![remote.id.clone()],
                name: String::new(),
                model: None,
                remote_id: None,
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(used.code, tr::ErrorCode::NotFound);

        // Its key gone from the keychain: the row says it needs one, and the phone gives it.
        let id = row.id.clone();
        trek.update(cx, |ws, _| {
            ws.bots.missing_keys.insert(id.clone());
        });
        let row = bots(&trek, cx)
            .bots
            .into_iter()
            .find(|b| b.id == id)
            .unwrap();
        assert_eq!(row.state, tr::BotState::NeedsKey);
        assert_eq!(row.words, "Needs its bot token from @botfather");
        let fixed = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::SetKey {
                bot_id: id.clone(),
                secret: tr::Secret::new(token.clone()),
            },
            reply,
        })
        .unwrap();
        let row = fixed.bots.into_iter().find(|b| b.id == id).unwrap();
        assert_ne!(row.state, tr::BotState::NeedsKey);
    });
}

#[test]
fn the_catalog_has_every_listed_server_with_its_categories_and_logos() {
    run(async |cx| {
        let trek = open(cx);
        let catalog = ask(&trek, cx, |reply| tr::HostRequest::ConnectionCatalog {
            reply,
        })
        .unwrap();
        assert_eq!(catalog.entries.len(), mcp_catalog::ENTRIES.len());
        assert!(catalog.entries.len() > 150);
        assert!(catalog.categories.iter().any(|c| c.name == "Microsoft 365"));
        assert!(
            catalog
                .categories
                .iter()
                .any(|c| c.name == "Google Workspace")
        );
        assert_eq!(catalog.featured.first().map(String::as_str), Some("linear"));
        for e in &catalog.entries {
            assert!(
                catalog.categories.iter().any(|c| c.key == e.category),
                "{}'s category is listed",
                e.id
            );
        }
        let outlook = catalog.entries.iter().find(|e| e.id == "outlook").unwrap();
        assert_eq!(outlook.access, tr::CatalogAccess::DeviceCode);
        let gmail = catalog.entries.iter().find(|e| e.id == "gmail").unwrap();
        assert!(matches!(
            &gmail.access,
            tr::CatalogAccess::OwnClient { vendor, has_client: false, steps, .. }
                if vendor == "google" && !steps.is_empty()
        ));
        let brave = catalog.entries.iter().find(|e| e.id == "brave").unwrap();
        assert!(brave.asks.first().is_some_and(|a| a.secret && !a.optional));
        // The same logo the Mac draws, as a picture in its own colours.
        let with_logo = catalog
            .entries
            .iter()
            .find(|e| e.logo.is_some())
            .expect("a logo");
        let icon = ask_later(&trek, cx, |reply| tr::HostRequest::Icon {
            req: tr::IconRequest {
                integration: Some(with_logo.id.clone()),
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap();
        assert_eq!(Some(&icon.hash), with_logo.logo.as_ref());
        assert!(!icon.template);
        assert!(!icon.png.is_empty());
        // And a character for a bot.
        let pal = ask_later(&trek, cx, |reply| tr::HostRequest::Icon {
            req: tr::IconRequest {
                pal: Some(3),
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap();
        assert!(!pal.png.is_empty());
    });
}

#[test]
fn the_phone_adds_switches_and_removes_a_connection_its_key_in_the_keychain() {
    run(async |cx| {
        let trek = open(cx);
        // A key it asks for must be given.
        let missing = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Add {
                entry_id: "brave".into(),
                values: vec![],
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(missing.code, tr::ErrorCode::BadRequest);
        assert_eq!(missing.message, "Fill in API key first.");

        let key = format!("phone-test-{}", "k".repeat(12));
        let _ = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Add {
                entry_id: "brave".into(),
                values: vec![tr::Secret::new(key.clone())],
            },
            reply,
        })
        .unwrap();
        // Its key goes to the Keychain off the main thread, then it's added.
        trek.wait(cx, "brave to be added", |ws| {
            ws.settings
                .tools
                .mcp_servers
                .iter()
                .any(|s| s.name == "brave")
        })
        .await;
        let saved = trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.clone());
        let brave = saved.iter().find(|s| s.name == "brave").unwrap();
        assert!(brave.env.iter().all(|e| e.value.is_empty() && e.secret));
        assert_eq!(
            trek_core::settings::secrets::mcp_env("brave", "BRAVE_API_KEY").as_deref(),
            Some(key.as_str())
        );
        let settings_text =
            std::fs::read_to_string(trek_core::paths::data_dir().join("settings.json"))
                .unwrap_or_default();
        assert!(!settings_text.contains(&key), "not in the settings file");

        let list = connections(&trek, cx);
        let row = list.servers.iter().find(|s| s.name == "brave").unwrap();
        assert_eq!(row.entry.as_deref(), Some("brave"));
        assert_eq!(row.title, "Brave Search");
        assert!(!row.remote && row.on);

        // Twice is refused.
        let twice = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Add {
                entry_id: "brave".into(),
                values: vec![tr::Secret::new(key.clone())],
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(twice.code, tr::ErrorCode::Conflict);

        let off = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::SetOn {
                name: "brave".into(),
                on: false,
            },
            reply,
        })
        .unwrap();
        assert!(!off.servers.iter().find(|s| s.name == "brave").unwrap().on);

        let gone = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Remove {
                name: "brave".into(),
            },
            reply,
        })
        .unwrap();
        assert!(gone.servers.iter().all(|s| s.name != "brave"));
        assert_eq!(
            trek_core::settings::secrets::mcp_env("brave", "BRAVE_API_KEY"),
            None,
            "its key went with it"
        );
    });
}

#[test]
fn rows_say_what_the_page_says_and_a_code_sign_in_shows_its_code() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            for id in ["linear", "notion", "outlook"] {
                let entry = mcp_catalog::by_id(id).unwrap();
                ws.settings.tools.mcp_servers.push(entry.server());
            }
            ws.mcp_checks
                .insert("linear".into(), McpCheck::Works(vec!["list_issues".into()]));
            ws.mcp_checks.insert(
                "notion".into(),
                McpCheck::NeedsSignIn("Not signed in yet.".into()),
            );
            ws.mcp_sign_ins.insert(
                "outlook".into(),
                McpSignIn::Code {
                    id: 1,
                    url: "https://microsoft.com/devicelogin".into(),
                    code: "ABCD1234".into(),
                },
            );
            ws.save_settings(cx);
        });
        let list = connections(&trek, cx);
        let row = |name: &str| {
            list.servers
                .iter()
                .find(|s| s.name == name)
                .unwrap()
                .clone()
        };
        let linear = row("linear");
        assert_eq!(linear.state, tr::ConnectionState::Connected);
        assert_eq!(linear.words, "Connected");
        assert!(linear.remote);
        let notion = row("notion");
        assert_eq!(notion.state, tr::ConnectionState::NeedsSignIn);
        assert_eq!(notion.words, "Needs sign-in");
        assert_eq!(notion.next, tr::ConnectionStep::SignIn);
        let outlook = row("outlook");
        assert_eq!(outlook.state, tr::ConnectionState::SigningIn);
        assert_eq!(outlook.words, "Enter the code ABCD1234");
        assert_eq!(outlook.next, tr::ConnectionStep::Cancel);
        assert_eq!(
            outlook.sign_in,
            Some(tr::SignInStep {
                url: "https://microsoft.com/devicelogin".into(),
                code: Some("ABCD1234".into()),
            })
        );
        // Cancel from the phone puts it away.
        let after = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::CancelSignIn {
                name: "outlook".into(),
            },
            reply,
        })
        .unwrap();
        assert!(
            after
                .servers
                .iter()
                .find(|s| s.name == "outlook")
                .unwrap()
                .sign_in
                .is_none()
        );

        // A Google client from the phone: its ID in the settings, its secret in the Keychain.
        let secret = format!("phone-client-{}", "s".repeat(10));
        let _ = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::SetClient {
                vendor: "google".into(),
                entry_id: "gmail".into(),
                client_id: "client-id.apps.example".into(),
                client_secret: tr::Secret::new(secret.clone()),
            },
            reply,
        })
        .unwrap();
        trek.wait(cx, "the client to be kept", |ws| {
            ws.settings.tools.oauth_client("google").is_some()
        })
        .await;
        trek.wait(cx, "gmail to be added", |ws| {
            ws.settings
                .tools
                .mcp_servers
                .iter()
                .any(|s| s.name == "gmail")
        })
        .await;
        let kept = trek_core::settings::secrets::oauth_client_secret("google");
        assert_eq!(kept.as_deref(), Some(secret.as_str()));
        // A client for the wrong vendor is refused.
        let wrong = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::SetClient {
                vendor: "microsoft".into(),
                entry_id: "gmail".into(),
                client_id: "x".into(),
                client_secret: tr::Secret::default(),
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(wrong.code, tr::ErrorCode::BadRequest);
    });
}
