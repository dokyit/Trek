//! Settings › Import Threads, "Coming from another app": what Conductor, T3 Code or Orca left on
//! this computer, when they left anything. Shown only then.

use super::SettingsView;
use crate::scale::text;
use crate::ui;
use crate::worktree_apps_ui;
use gpui_kit::component::button::Button;
use gpui_kit::component::{Sizable as _, StyledExt as _, h_flex};
use gpui_kit::*;
use trek_i18n::t;

impl SettingsView {
    pub(super) fn coming_from_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let offers = worktree_apps_ui::offers(self.workspace.read(cx));
        if offers.is_empty() {
            return vec![];
        }
        let busy = self.workspace.read(cx).worktree_apps.adopting;
        let heading = match offers.as_slice() {
            [(app, ..)] => t!("settings-coming-from", app = app.name()),
            _ => t!("settings-coming-from-any"),
        };
        let rows = offers
            .into_iter()
            .map(|(app, folder, counts)| {
                let ws = self.workspace.clone();
                Self::row(
                    h_flex().gap(px(8.)).child(
                        div()
                            .text_size(px(text::BODY))
                            .font_medium()
                            .child(app.name()),
                    ),
                    t!(
                        "settings-coming-from-found",
                        counts = counts,
                        folder = folder
                    ),
                    Button::new(SharedString::from(format!("worktree-app-{}", app.key())))
                        .small()
                        .outline()
                        .loading(busy == Some(app))
                        .label(t!("settings-review-ask"))
                        .on_click(move |_, window, cx| {
                            worktree_apps_ui::review(ws.clone(), app, window, cx)
                        }),
                    cx,
                )
            })
            .collect();
        vec![
            Self::heading(&heading, cx),
            Self::note(&t!("settings-coming-from-note"), cx),
            ui::group(rows, cx),
        ]
    }
}
