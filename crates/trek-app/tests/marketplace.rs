//! Settings › Connections' integrations: a few cards on the page, and the sheet with every
//! well-known server (`trek_core::mcp_catalog`) by category, searched as the user types, each
//! added the way the page adds one, and each card saying where its server stands.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use trek_app::settings_view::shown;
use trek_app::workspace::{McpCheck, McpSignIn, Route, SettingsPage};
use trek_core::mcp_catalog::{self, Category};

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
        let data = Category::ALL
            .iter()
            .position(|c| *c == Category::Data)
            .unwrap();
        trek.click(
            cx,
            gpui_kit::SharedString::from(format!("mkt-scope-{data}")),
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
