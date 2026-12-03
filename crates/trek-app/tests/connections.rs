//! Settings › Tools › Connections: Figma's desktop server reaches new sessions when it's on.

mod common;

use common::{open, run};
use trek_app::workspace::{Route, SettingsPage};
use trek_core::RunState;
use trek_core::settings::{
    FIGMA_DESKTOP_SERVER, FIGMA_DESKTOP_URL, PAPER_SERVER, PAPER_URL, Paper, force_paper,
};

/// What `mock:mcp` lists in a new thread: the servers a session started now is handed.
async fn listed(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext) -> String {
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

/// Paper's server reaches new sessions while Paper is open, and stops when its switch is off.
#[test]
fn paper_reaches_new_sessions_while_it_is_open() {
    run(async |cx| {
        let trek = open(cx);
        let paper = format!("{PAPER_SERVER} (http: {PAPER_URL})");
        // Installed but closed: a session isn't handed a server that would only fail.
        force_paper(Some(Paper::Closed));
        let closed = listed(&trek, cx).await;
        assert!(!closed.contains(&paper), "{closed}");
        // Open: every new session has it, as a remote (HTTP) server, beside Trek's own tools.
        force_paper(Some(Paper::Running));
        let open = listed(&trek, cx).await;
        assert!(open.contains(&paper), "{open}");
        assert!(open.contains("trek-orchestrate (stdio:"), "{open}");
        // Its switch on the Tools page turns it off.
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Tools), cx)
        });
        trek.render(cx);
        trek.click(cx, "paper");
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.settings.tools.paper));
        let off = listed(&trek, cx).await;
        assert!(!off.contains(&paper), "{off}");
        force_paper(None);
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

        // Turned on from the Tools page.
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Tools), cx)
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
