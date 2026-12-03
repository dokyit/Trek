//! Settings › Connections: the apps and MCP servers agents are handed. Paper's row says where
//! Paper stands and offers the next step, its sheet walks through connecting it, and what's
//! switched on reaches new sessions.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use trek_app::settings_view::shown;
use trek_app::workspace::{Route, SettingsPage};
use trek_core::RunState;
use trek_core::paper::{Paper, SERVER as PAPER_SERVER, URL as PAPER_URL, force as force_paper};
use trek_core::settings::{FIGMA_DESKTOP_SERVER, FIGMA_DESKTOP_URL};

/// What's found of Paper is forced for the whole process (`trek_core::paper::force`): the tests
/// that force it take turns, so one's Paper isn't another's when they run side by side.
static PAPER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_paper_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    PAPER.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `mock:mcp` lists in a new thread: the servers a session started now is handed.
async fn listed(trek: &Trek, cx: &mut TestAppContext) -> String {
    trek.update(cx, |ws, cx| {
        ws.navigate(
            Route::Draft {
                project: Some(trek.project.clone()),
            },
            cx,
        )
    });
    trek.render(cx);
    let id = trek.send(cx, "mock:mcp");
    trek.wait_done(cx, &id, RunState::Idle).await;
    trek.answers(cx, &id)
}

/// Open Settings › Connections afresh with Paper in `state`, and wait until its row has read
/// it (`shows` says what the row looks like then).
async fn connections(
    trek: &Trek,
    cx: &mut TestAppContext,
    state: Paper,
    shows: impl Fn(&Trek, &mut TestAppContext) -> bool,
) {
    force_paper(Some(state));
    // Leaving the page drops what it read: coming back reads Paper again.
    trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
    trek.render(cx);
    trek.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::Connections), cx)
    });
    trek.wait_until(cx, "Paper's row", |trek, cx| {
        trek.render(cx);
        trek.visible(cx, "paper-status") && shows(trek, cx)
    })
    .await;
}

/// Paper's server reaches new sessions while Paper is open, and stops when its switch is off.
/// Something else on its port is never handed over.
#[test]
fn paper_reaches_new_sessions_while_it_is_open() {
    run(async |cx| {
        let _paper = one_paper_at_a_time();
        let trek = open(cx);
        let paper = format!("{PAPER_SERVER} (http: {PAPER_URL})");
        // Installed but closed, or its port taken by another program: a session isn't handed a
        // server that would only fail, or one that isn't Paper's.
        for state in [Paper::Closed, Paper::NotInstalled, Paper::Foreign] {
            force_paper(Some(state));
            let without = listed(&trek, cx).await;
            assert!(!without.contains(&paper), "{state:?}: {without}");
        }
        // Open: every new session has it, as a remote (HTTP) server, beside Trek's own tools.
        force_paper(Some(Paper::Running));
        let open = listed(&trek, cx).await;
        assert!(open.contains(&paper), "{open}");
        assert!(open.contains("trek-orchestrate (stdio:"), "{open}");
        // Its switch (Settings › Connections › Paper) turns it off.
        trek.update(cx, |ws, cx| {
            ws.settings.tools.paper = false;
            ws.save_settings(cx);
        });
        let off = listed(&trek, cx).await;
        assert!(!off.contains(&paper), "{off}");
        force_paper(None);
    });
}

/// Paper's row: one status, and the next step where its control is. Get Paper until it's
/// installed, Open Paper while it's closed, then its switch alone.
#[test]
fn papers_row_says_where_it_stands_and_offers_the_next_step() {
    run(async |cx| {
        let _paper = one_paper_at_a_time();
        let trek = open(cx);
        connections(&trek, cx, Paper::NotInstalled, |trek, cx| {
            trek.visible(cx, "paper-step")
        })
        .await;
        assert!(
            !trek.visible(cx, "paper"),
            "nothing to switch before Paper is here"
        );
        assert!(trek.visible(cx, "paper-setup"));

        connections(&trek, cx, Paper::Closed, |trek, cx| {
            trek.visible(cx, "paper")
        })
        .await;
        assert!(trek.visible(cx, "paper-step"), "Open Paper is offered");

        connections(&trek, cx, Paper::Running, |trek, cx| {
            trek.visible(cx, "paper") && !trek.visible(cx, "paper-step")
        })
        .await;
        // Its switch is the setting sessions are started by.
        assert!(trek.read(cx, |ws, _| ws.settings.tools.paper));
        trek.click(cx, "paper");
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.settings.tools.paper));
        force_paper(None);
    });
}

/// Paper's sheet: each step checked once it's done, the switch, and a prompt that starts a
/// thread with it written.
#[test]
fn papers_sheet_walks_through_connecting_it() {
    run(async |cx| {
        let _paper = one_paper_at_a_time();
        let trek = open(cx);
        connections(&trek, cx, Paper::Closed, |trek, cx| {
            trek.visible(cx, "paper")
        })
        .await;
        trek.click(cx, "paper-setup");
        trek.wait_until(cx, "the sheet", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, "paper-sheet")
        })
        .await;
        // Installed, not open yet; handed to agents once it is.
        for step in [
            "connect-step-1-done",
            "connect-step-2-todo",
            "connect-step-3-done",
            "connect-step-4-todo",
        ] {
            assert!(trek.visible(cx, step), "{step}");
        }
        assert!(
            trek.visible(cx, "paper-sheet-open"),
            "Open Paper, in its step"
        );
        // The sheet's switch is the row's.
        trek.click(cx, "paper-sheet-switch");
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.settings.tools.paper));
        assert!(trek.visible(cx, "connect-step-3-todo"));
        // How to add it to an agent outside Trek stays folded until asked for.
        assert!(!trek.visible(cx, "paper-by-hand-body"));
        trek.click(cx, "paper-by-hand");
        trek.render(cx);
        assert!(trek.visible(cx, "paper-by-hand-body"));

        // A prompt starts a new thread with it written, ready to send.
        trek.click(cx, "paper-prompt-0");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| matches!(ws.route, Route::Draft { .. })));
        assert_eq!(
            trek.composer_text(cx),
            "Create a basic Hello World frame in Paper"
        );
        force_paper(None);
    });
}

/// Nothing on either page promises what isn't there.
#[test]
fn the_pages_offer_only_what_exists() {
    run(async |cx| {
        let trek = open(cx);
        let mut said = vec![];
        for page in [SettingsPage::Connections, SettingsPage::Tools] {
            trek.update(cx, |ws, cx| ws.navigate(Route::Settings(page), cx));
            shown::take();
            trek.render(cx);
            cx.run_until_parked();
            trek.render(cx);
            said.extend(shown::take());
        }
        for line in &said {
            let lower = line.to_lowercase();
            for placeholder in ["coming soon", "not included", "not yet available"] {
                assert!(!lower.contains(placeholder), "{line}");
            }
        }
        // The page's sections, in order, each once per draw.
        for heading in ["Apps", "MCP servers", "In your agents"] {
            assert!(said.iter().any(|s| s == heading), "{heading}: {said:?}");
        }
        assert!(said.iter().any(|s| s == "Paper") && said.iter().any(|s| s == "Figma"));
    });
}

#[test]
fn the_figma_switch_gives_new_sessions_the_desktop_server() {
    run(async |cx| {
        let trek = open(cx);
        let desktop = format!("{FIGMA_DESKTOP_SERVER} (http: {FIGMA_DESKTOP_URL})");
        // Off until it's turned on: a session gets no Figma server.
        let before = trek.send(cx, "mock:mcp");
        trek.wait_done(cx, &before, RunState::Idle).await;
        assert!(
            !trek.answers(cx, &before).contains(FIGMA_DESKTOP_SERVER),
            "{}",
            trek.answers(cx, &before)
        );

        // Turned on from the Connections page.
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
        trek.render(cx);
        assert!(
            trek.visible(cx, "figma-desktop-status"),
            "the desktop app's state is shown"
        );
        trek.click(cx, "figma-desktop");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.settings.tools.figma_desktop));

        // A new session has it, as a remote (HTTP) server, alongside Trek's own tools.
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(trek.project.clone()),
                },
                cx,
            )
        });
        trek.render(cx);
        let after = trek.send(cx, "mock:mcp");
        assert_ne!(after, before);
        trek.wait_done(cx, &after, RunState::Idle).await;
        let listed = trek.answers(cx, &after);
        assert!(listed.contains(&desktop), "{listed}");
        assert!(listed.contains("trek-orchestrate (stdio:"), "{listed}");
    });
}
