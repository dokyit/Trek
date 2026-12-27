//! Settings › Connections' integrations: a few cards on the page, and the sheet with every
//! well-known server (`trek_core::mcp_catalog`) by category, searched as the user types, each
//! added the way the page adds one, and each card saying where its server stands.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use std::sync::{Mutex, MutexGuard};
use trek_app::settings_view::shown;
use trek_app::workspace::{McpCheck, McpSignIn, Route, SettingsPage};
use trek_core::mcp_accounts::Family;
use trek_core::mcp_catalog::{self, Category};
use trek_core::settings::secrets;

/// The secret of the user's Google client is kept under one name in the process's secret store:
/// the tests that keep or forget it go one at a time. Each also waits for what it last did to the
/// secret, which Trek does off the main thread, so nothing of it lands in the next test.
fn one_google_client_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Settings › Connections in a window the sheet fits in, with its integrations on screen.
fn connections(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::Connections), cx)
    });
    // Tall enough for the whole page without scrolling.
    cx.simulate_window_resize(
        trek.window,
        gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(3600.)),
    );
    trek.render(cx);
}

/// Open the sheet from the page's Browse button, and wait until it's drawn.
async fn browse(trek: &Trek, cx: &mut TestAppContext) {
    assert!(trek.visible(cx, "mcp-browse"), "the page offers the sheet");
    trek.click(cx, "mcp-browse");
    trek.wait_until(cx, "the integrations sheet", |trek, cx| {
        trek.render(cx);
        trek.visible(cx, "integrations-sheet")
    })
    .await;
}

#[test]
fn the_sheet_opens_from_connections_with_every_integration_by_category() {
    run(async |cx| {
        let trek = open(cx);
        connections(&trek, cx);
        // The page shows a few, with their logos' cards and an Add each.
        assert!(trek.visible(cx, "mcp-listed-card-linear"));
        assert!(trek.visible(cx, "mcp-listed-add-linear"));
        browse(&trek, cx).await;
        // All of them, under their categories, with the categories beside them.
        assert!(trek.visible(cx, "mkt-scope-all"));
        assert!(trek.visible(cx, "mkt-card-github"));
        let said = shown::take();
        for c in Category::ALL {
            assert!(
                said.iter().any(|s| s == c.name()),
                "{} is a section",
                c.name()
            );
        }
        // A category shows its own alone.
        let monitoring = Category::ALL
            .iter()
            .position(|c| *c == Category::Monitoring)
            .unwrap();
        trek.click(
            cx,
            gpui_kit::SharedString::from(format!("mkt-scope-{monitoring}")),
        );
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-card-datadog"));
        assert!(!trek.visible(cx, "mkt-card-github"));
        // A card opens its page: what it does, how it signs in, its address and its maker's page.
        trek.click(cx, "mkt-card-datadog");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-detail"));
        assert!(trek.visible(cx, "mkt-detail-docs"));
        assert!(trek.visible(cx, "mkt-detail-add"));
        trek.click(cx, "mkt-back");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-card-datadog"));
        // Esc closes it.
        trek.press(cx, "escape");
        trek.wait_until(cx, "the sheet closed", |trek, cx| {
            trek.render(cx);
            !trek.visible(cx, "integrations-sheet")
        })
        .await;
    });
}

#[test]
fn typing_searches_and_an_empty_search_says_so() {
    run(async |cx| {
        let trek = open(cx);
        connections(&trek, cx);
        browse(&trek, cx).await;
        // The search has the keys as the sheet opens.
        trek.type_live(cx, "stripe");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-card-stripe"));
        assert!(!trek.visible(cx, "mkt-card-linear"));
        assert!(!trek.visible(cx, "mkt-empty"));
        // ↓ moves into the cards; typing there goes back to the search.
        trek.press_live(cx, "down");
        trek.render(cx);
        trek.type_live(cx, "zzq");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-empty"), "stripezzq matches nothing");
        assert!(!trek.visible(cx, "mkt-card-stripe"));
        assert!(
            shown::take()
                .iter()
                .any(|s| s == "No integration matches “stripezzq”."),
            "it says what matched nothing"
        );
        // By what a server does, not only its name.
        let flags = mcp_catalog::search("feature flags");
        assert!(!flags.is_empty());
        trek.click(cx, "mkt-scope-all");
        trek.render(cx);
        trek.click(cx, "mkt-search");
        trek.type_live(cx, "feature flags");
        trek.render(cx);
        for e in &flags {
            assert!(
                trek.visible(
                    cx,
                    gpui_kit::SharedString::from(format!("mkt-card-{}", e.id))
                ),
                "{}",
                e.id
            );
        }
    });
}

#[test]
fn adding_from_the_sheet_adds_the_server_and_its_card_says_so() {
    run(async |cx| {
        let trek = open(cx);
        connections(&trek, cx);
        browse(&trek, cx).await;
        // The arrows and Return reach a card's page, and Return there adds it.
        trek.type_live(cx, "context7");
        trek.render(cx);
        trek.press_live(cx, "down");
        trek.press_live(cx, "enter");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-detail"));
        assert!(trek.visible(cx, "mkt-detail-add"));
        trek.press_live(cx, "enter");
        trek.render(cx);
        let added = |trek: &Trek, cx: &mut TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.settings
                    .tools
                    .mcp_servers
                    .iter()
                    .filter(|s| s.name == "context7")
                    .count()
            })
        };
        assert_eq!(added(&trek, cx), 1, "Return added it");
        assert!(!trek.visible(cx, "mkt-detail-add"), "it's added now");
        trek.press_live(cx, "backspace");
        trek.render(cx);
        assert!(!trek.visible(cx, "mkt-add-context7"));
        // A card's + adds another, the same way: saved, and its card is never offered again.
        trek.click(cx, "mkt-search");
        trek.press(cx, "secondary-a");
        trek.type_live(cx, "deepwiki");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-add-deepwiki"));
        trek.click(cx, "mkt-add-deepwiki");
        trek.render(cx);
        assert!(!trek.visible(cx, "mkt-add-deepwiki"));
        let saved = trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.clone());
        let deepwiki = saved.iter().find(|s| s.name == "deepwiki").expect("added");
        assert_eq!(
            deepwiki.url.as_deref(),
            Some("https://mcp.deepwiki.com/mcp")
        );
        assert!(deepwiki.enabled);
        // Adding twice is a no-op.
        let entry = mcp_catalog::by_id("deepwiki").unwrap();
        trek.update(cx, |ws, cx| ws.add_listed_mcp_server(entry, cx));
        assert_eq!(
            trek.read(cx, |ws, _| ws
                .settings
                .tools
                .mcp_servers
                .iter()
                .filter(|s| s.name == "deepwiki")
                .count()),
            1
        );
        // It's among the added ones.
        trek.click(cx, "mkt-scope-added");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-card-deepwiki"));
        assert!(trek.visible(cx, "mkt-card-context7"));
        assert!(!trek.visible(cx, "mkt-card-linear"));
        assert_eq!(added(&trek, cx), 1);
    });
}

#[test]
fn each_card_says_where_its_server_stands() {
    run(async |cx| {
        let trek = open(cx);
        // Linear works; Notion's sign-in was declined; Sentry's is waiting for the browser.
        trek.update(cx, |ws, cx| {
            for id in ["linear", "notion", "sentry"] {
                let entry = mcp_catalog::by_id(id).unwrap();
                ws.settings.tools.mcp_servers.push(entry.server());
            }
            ws.mcp_checks
                .insert("linear".into(), McpCheck::Works(vec!["list_issues".into()]));
            ws.mcp_sign_ins.insert(
                "notion".into(),
                McpSignIn::Failed("It was declined in the browser.".into()),
            );
            ws.mcp_sign_ins.insert(
                "sentry".into(),
                McpSignIn::Waiting {
                    id: 1,
                    url: "https://mcp.sentry.dev/oauth/authorize".into(),
                },
            );
            ws.save_settings(cx);
        });
        connections(&trek, cx);
        // The page offers only what isn't added.
        assert!(!trek.visible(cx, "mcp-listed-add-linear"));
        assert!(trek.visible(cx, "mcp-listed-add-github"));
        browse(&trek, cx).await;
        // Not added: an add.
        assert!(trek.visible(cx, "mkt-add-github"));
        // The added ones, together.
        trek.click(cx, "mkt-scope-added");
        shown::take();
        trek.render(cx);
        // Added and working: a check. Signing in: a spinner and where it's got.
        assert!(trek.visible(cx, "mkt-added-linear"));
        assert!(!trek.visible(cx, "mkt-add-linear"));
        assert!(trek.visible(cx, "mkt-signing-in-sentry"));
        // Failed: why, and another go.
        assert!(trek.visible(cx, "mkt-retry-notion"));
        let said = shown::take();
        assert!(
            said.iter().any(|s| s == "It was declined in the browser."),
            "{said:?}"
        );
        assert!(
            said.iter().any(|s| s == "Waiting for your browser"),
            "{said:?}"
        );
        // A working one's page says how it is and lists its tools.
        trek.click(cx, "mkt-card-linear");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-detail-added"));
        assert!(trek.visible(cx, "mkt-detail-status"));
        assert!(!trek.visible(cx, "mkt-detail-add"));
    });
}

/// Google answers nowhere while this is held: what a test starts can't reach the real one.
struct NoGoogle;

impl NoGoogle {
    fn new() -> Self {
        trek_agents::stand_in::google(Some("http://127.0.0.1:9"));
        NoGoogle
    }
}

impl Drop for NoGoogle {
    fn drop(&mut self) {
        trek_agents::stand_in::google(None);
        mcp_catalog::with_trek_clients_for_tests(false);
    }
}

/// The sheet on Google's apps.
async fn browse_google(trek: &Trek, cx: &mut TestAppContext) {
    connections(trek, cx);
    browse(trek, cx).await;
    let google = Category::ALL
        .iter()
        .position(|c| *c == Category::Google)
        .unwrap();
    trek.click(
        cx,
        gpui_kit::SharedString::from(format!("mkt-scope-{google}")),
    );
    trek.render(cx);
}

/// What the one sign-in to a new Google account asks for, in order.
fn asked(trek: &Trek, cx: &TestAppContext) -> Vec<&'static str> {
    trek.read(cx, |ws, _| {
        let all = ws.new_account_sign_ins(Family::Google);
        assert_eq!(all.len(), 1, "one sign-in");
        all[0].1.asked.iter().map(|e| e.id).collect()
    })
}

const GOOGLES: [&str; 6] = [
    "gmail",
    "googledrive",
    "googledocs",
    "googlesheets",
    "googleslides",
    "googlecalendar",
];

/// In a build with no client of Trek's, Google signs in as one the user makes: an app's + opens
/// Google's page, which says how to make one and takes it; kept (the secret in the Keychain, never
/// the settings), one sign-in for all six starts.
#[test]
fn google_asks_for_your_own_client_then_signs_in_with_it() {
    let _one = one_google_client_at_a_time();
    let _none = NoGoogle::new();
    run(async |cx| {
        let trek = open(cx);
        browse_google(&trek, cx).await;
        for id in GOOGLES {
            assert!(
                trek.visible(cx, gpui_kit::SharedString::from(format!("mkt-card-{id}"))),
                "{id}"
            );
        }
        assert!(
            !trek.visible(cx, "mkt-card-outlook"),
            "Microsoft's are apart"
        );
        // Its + asks for the client first: nothing's added yet.
        trek.click(cx, "mkt-add-gmail");
        trek.render(cx);
        assert!(trek.visible(cx, "mcp-family"));
        assert!(trek.visible(cx, "mkt-client"));
        assert!(trek.visible(cx, "mkt-client-console"));
        assert!(!trek.visible(cx, "mkt-detail-add"), "the form comes first");
        // Pasted and saved.
        trek.click(cx, "mkt-client-id");
        trek.type_live(cx, "123-abc.apps.googleusercontent.com");
        trek.click(cx, "mkt-client-secret");
        trek.type_live(cx, "made-up-secret");
        trek.render(cx);
        trek.click(cx, "mkt-client-save");
        trek.wait_until(cx, "the sign-in to start", |trek, cx| {
            trek.read(cx, |ws, _| {
                !ws.new_account_sign_ins(Family::Google).is_empty()
            })
        })
        .await;
        assert_eq!(asked(&trek, cx), GOOGLES);
        assert_eq!(
            trek.read(cx, |ws, _| ws
                .settings
                .tools
                .oauth_client("google")
                .map(str::to_string))
                .as_deref(),
            Some("123-abc.apps.googleusercontent.com")
        );
        assert_eq!(
            secrets::oauth_client_secret("google").as_deref(),
            Some("made-up-secret")
        );
        let file = trek.read(cx, |ws, _| serde_json::to_string(&ws.settings).unwrap());
        assert!(
            !file.contains("made-up-secret"),
            "the secret isn't in the settings"
        );
        // Its line is on Connections, where the sheet went, with a way out.
        trek.render(cx);
        assert!(!trek.visible(cx, "mcp-family"));
        secrets::delete_oauth_client_secret("google");
    });
}

/// A build with Trek's own Google client: one page for any of Google's apps, the six ticked, one
/// Sign in with Google as Trek; the user's own client is the other choice, and picking either
/// keeps both.
#[test]
fn google_signs_in_as_trek_for_the_apps_that_are_ticked() {
    let _one = one_google_client_at_a_time();
    let _none = NoGoogle::new();
    run(async |cx| {
        mcp_catalog::with_trek_clients_for_tests(true);
        let trek = open(cx);
        browse_google(&trek, cx).await;
        trek.click(cx, "mkt-card-googledrive");
        trek.render(cx);
        assert!(trek.visible(cx, "mcp-family"));
        assert!(trek.visible(cx, "mkt-detail-add"));
        assert!(!trek.visible(cx, "mkt-client"), "nothing to make first");
        // Two of them, not six.
        for id in ["googledocs", "googlesheets", "googleslides", "gmail"] {
            trek.click(cx, gpui_kit::SharedString::from(format!("mkt-tick-{id}")));
            trek.render(cx);
        }
        trek.click(cx, "mkt-detail-add");
        trek.render(cx);
        assert_eq!(asked(&trek, cx), ["googledrive", "googlecalendar"]);
        assert!(!trek.visible(cx, "mcp-family"), "back on Connections");

        // The user's own, kept beside Trek's and picked; then Trek's again, with theirs still
        // there to pick.
        trek.update(cx, |ws, cx| {
            ws.use_own_client(Family::Google, "123-mine", "made-up-secret", vec![], cx)
        });
        trek.wait_until(cx, "the user's client picked", |trek, cx| {
            trek.read(cx, |ws, _| ws.settings.tools.own_client_picked("google"))
        })
        .await;
        trek.update(cx, |ws, cx| ws.pick_oauth_client("google", false, cx));
        let (picked, kept) = trek.read(cx, |ws, _| {
            let tools = &ws.settings.tools;
            (
                tools.own_client_picked("google"),
                tools.oauth_client("google").map(str::to_string),
            )
        });
        assert_eq!((picked, kept.as_deref()), (false, Some("123-mine")));
        assert_eq!(
            secrets::oauth_client_secret("google").as_deref(),
            Some("made-up-secret")
        );
        // Another client's secret never outlives it: this one is given none.
        trek.update(cx, |ws, cx| {
            ws.use_own_client(Family::Google, "456-other", "", vec![], cx)
        });
        trek.wait_until(cx, "the older secret gone", |_, _| {
            secrets::oauth_client_secret("google").is_none()
        })
        .await;
        // Google Cloud's servers (the user's own project) use the user's client alone.
        trek.update(cx, |ws, cx| {
            ws.forget_oauth_client("google", cx);
            assert!(
                ws.settings
                    .tools
                    .sign_in_client(&mcp_catalog::GOOGLE_CLOUD)
                    .is_none()
            )
        });
    });
}

/// Microsoft 365's servers run on this computer (Softeria's, each with just its product's
/// tools) and keep their own sign-in: one not signed in offers Sign in, and a sign-in under way
/// says the code to enter.
#[test]
fn microsoft_365_runs_here_and_signs_in_with_a_code() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            for id in ["outlook", "teams"] {
                let entry = mcp_catalog::by_id(id).unwrap();
                ws.settings.tools.mcp_servers.push(entry.server());
            }
            ws.mcp_checks.insert(
                "outlook".into(),
                McpCheck::NeedsSignIn("Not signed in yet.".into()),
            );
            ws.mcp_sign_ins.insert(
                "teams".into(),
                McpSignIn::Code {
                    id: 1,
                    url: "https://login.microsoft.com/device".into(),
                    code: "QWERTY12".into(),
                },
            );
            ws.save_settings(cx);
        });
        let outlook = trek
            .read(cx, |ws, _| {
                ws.settings
                    .tools
                    .mcp_servers
                    .iter()
                    .find(|s| s.name == "outlook")
                    .cloned()
            })
            .unwrap();
        assert_eq!(outlook.command, "npx");
        assert_eq!(
            outlook.args,
            ["-y", "@softeria/ms-365-mcp-server", "--preset", "outlook"]
        );
        connections(&trek, cx);
        browse(&trek, cx).await;
        let microsoft = Category::ALL
            .iter()
            .position(|c| *c == Category::Microsoft)
            .unwrap();
        trek.click(
            cx,
            gpui_kit::SharedString::from(format!("mkt-scope-{microsoft}")),
        );
        shown::take();
        trek.render(cx);
        for id in ["outlook", "onedrive", "excel", "teams", "sharepoint"] {
            assert!(
                trek.visible(cx, gpui_kit::SharedString::from(format!("mkt-card-{id}"))),
                "{id}"
            );
        }
        assert!(trek.visible(cx, "mkt-signing-in-teams"));
        let said = shown::take();
        assert!(
            said.iter().any(|s| s == "Enter the code QWERTY12"),
            "{said:?}"
        );
        // Outlook's page: the command it runs, and Sign in.
        trek.click(cx, "mkt-card-outlook");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-detail-sign-in"));
        assert!(trek.visible(cx, "mkt-detail-status"));
    });
}

/// A server at the user's own address (n8n's, on their instance) asks for it and for its token
/// before it's added; the token goes to the Keychain, not the settings.
#[test]
fn a_server_of_your_own_asks_for_its_address_and_token_first() {
    run(async |cx| {
        let trek = open(cx);
        connections(&trek, cx);
        browse(&trek, cx).await;
        trek.click(cx, "mkt-search");
        trek.type_live(cx, "n8n");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-card-n8n"));
        // Its + opens its page: nothing's added until the form is filled.
        trek.click(cx, "mkt-add-n8n");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-asks"));
        assert!(!trek.visible(cx, "mkt-detail-add"), "the form comes first");
        assert!(trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.is_empty()));
        trek.click(cx, "mkt-ask-0");
        trek.type_live(cx, "https://n8n.example.com/mcp-server/http");
        // One field of two: still nothing to add.
        trek.click(cx, "mkt-asks-add");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.is_empty()));
        trek.click(cx, "mkt-ask-1");
        trek.type_live(cx, "n8n-test-token");
        trek.press_live(cx, "enter");
        trek.wait_until(cx, "n8n added", |trek, cx| {
            trek.read(cx, |ws, _| {
                ws.settings
                    .tools
                    .mcp_servers
                    .iter()
                    .any(|s| s.name == "n8n")
            })
        })
        .await;
        let server = trek.read(cx, |ws, _| {
            ws.settings
                .tools
                .mcp_servers
                .iter()
                .find(|s| s.name == "n8n")
                .cloned()
                .unwrap()
        });
        assert_eq!(
            server.url.as_deref(),
            Some("https://n8n.example.com/mcp-server/http")
        );
        assert_eq!(server.headers.len(), 1);
        assert!(server.headers[0].secret && server.headers[0].value.is_empty());
        assert_eq!(
            secrets::mcp_header("n8n", "Authorization").as_deref(),
            Some("Bearer n8n-test-token")
        );
        // It's the listed one, at the user's address, logo and all.
        assert_eq!(mcp_catalog::of(&server).map(|e| e.id), Some("n8n"));
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-detail-status"));
    });
}

/// A command whose runtime isn't installed says what it needs and where to get it, and isn't
/// added.
#[test]
fn a_command_without_its_runtime_says_what_to_install() {
    run(async |cx| {
        *trek_app::settings_view::MISSING_FOR_TESTS.lock().unwrap() = Some(vec!["uvx"]);
        let trek = open(cx);
        connections(&trek, cx);
        browse(&trek, cx).await;
        trek.click(cx, "mkt-search");
        trek.type_live(cx, "time");
        trek.render(cx);
        trek.click(cx, "mkt-add-time");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-detail"));
        assert!(trek.visible(cx, "mkt-runtime"));
        assert!(trek.visible(cx, "mkt-runtime-get"));
        let said = shown::take();
        let here = match std::env::consts::OS {
            "macos" => "this Mac",
            "windows" => "this PC",
            _ => "this computer",
        };
        let missing = format!("uv, which isn't on {here} yet. Install it");
        assert!(said.iter().any(|s| s.contains(&missing)), "{said:?}");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.is_empty()));
        *trek_app::settings_view::MISSING_FOR_TESTS.lock().unwrap() = None;
    });
}

/// The search finds the new ones by name, by what they do and by their category, quickly.
#[test]
fn the_sheet_searches_every_integration() {
    run(async |cx| {
        let trek = open(cx);
        connections(&trek, cx);
        browse(&trek, cx).await;
        trek.click(cx, "mkt-search");
        trek.type_live(cx, "postgres");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-card-postgres"));
        assert!(trek.visible(cx, "mkt-card-neon"));
        trek.press_live(cx, "secondary-a");
        trek.type_live(cx, "devtools");
        trek.render(cx);
        assert!(trek.visible(cx, "mkt-card-chromedevtools"));
        assert!(!trek.visible(cx, "mkt-card-postgres"));
        let started = std::time::Instant::now();
        for _ in 0..50 {
            let _ = mcp_catalog::search("cloud");
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(200),
            "fifty searches of every integration took {:?}",
            started.elapsed()
        );
    });
}
