//! The bars between the toolbar and the page: a site's question, a passkey or a password to use,
//! an extension that wants more, an agent at work, picking an element. One look for all of them.

use crate::scale::{text, to_rems};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::*;

/// A bar's ground, its line under it and its words' size: what it says and its keys go in it.
pub(crate) fn bar(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .px(px(12.))
        .gap(px(8.))
        .text_size(to_rems(text::META))
        .bg(crate::palette::accent(cx).opacity(0.08))
        .border_b_1()
        .border_color(cx.theme().border)
}

/// The mark a bar opens with, in the browser's own colour: the browser asks, not an agent
/// (docs/COLOUR.md).
pub(crate) fn mark(icon: impl Into<Icon>, cx: &App) -> Icon {
    icon.into().xsmall().text_color(crate::palette::accent(cx))
}
