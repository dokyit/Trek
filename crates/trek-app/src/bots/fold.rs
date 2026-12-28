//! Bots where the list of bots and a page don't both fit (a narrow window, a tool docked beside
//! it): the page has all of the room, and **Bots** in its header shows the list in its place,
//! until something in it is picked.

use super::BotsView;
use crate::ui;
use gpui_kit::*;
use trek_i18n::t;

/// The list of bots' width beside a page.
pub(super) const LIST_W: f32 = 300.;
/// The narrowest a page gets beside the list of bots (or Muse's page beside its settings).
pub(super) const PAGE_LEAST: f32 = 380.;

#[derive(Default)]
pub(super) struct Fold {
    /// The width Bots is drawn at.
    whole: Pixels,
    /// The list was asked for, where it has no room beside the page.
    pub(super) list: bool,
}

impl Fold {
    pub(super) fn width(&self) -> Pixels {
        self.whole
    }
}

/// Whether the list and a page don't both fit in `whole` (none measured yet: they do).
fn crowded(whole: Pixels) -> bool {
    whole > px(0.) && whole < px(LIST_W + PAGE_LEAST)
}

impl BotsView {
    /// Whether the list or a page is shown, not both.
    pub(super) fn narrow(&self) -> bool {
        crowded(self.fold.whole)
    }

    /// What a form (New bot, Connect, a group's, the staff's) keeps clear at its sides.
    pub(super) fn form_margin(&self) -> Pixels {
        px(if self.narrow() { 18. } else { 28. })
    }

    /// What's in Bots, built once its width is known. Measured as it was drawn, the first frame
    /// in a narrower window would squeeze a page beside the list, and a terminal in it would
    /// break its lines to that width for good.
    pub(super) fn fitted(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        canvas(
            move |bounds, window, cx| {
                let mut shown = view.update(cx, |this, cx| {
                    this.fold.whole = bounds.size.width;
                    this.shown(window, cx)
                });
                shown.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                shown
            },
            |_, mut shown, window, cx| shown.paint(window, cx),
        )
        .size_full()
    }

    /// The way back to the list, first in a page's header. None where the list is beside it.
    pub(super) fn list_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let none = self.workspace.read(cx).bots.bots.is_empty();
        (self.narrow() && !none).then(|| {
            ui::icon_button(
                "bot-list-open",
                crate::assets::Lucide::List,
                t!("sidebar-bots"),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.fold.list = true;
                cx.notify();
            }))
            .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{crowded, px};

    #[test]
    fn the_list_makes_way_for_the_page_in_a_narrow_window() {
        assert!(!crowded(px(0.)), "nothing measured yet");
        assert!(!crowded(px(1000.)));
        assert!(crowded(px(520.)));
    }
}
