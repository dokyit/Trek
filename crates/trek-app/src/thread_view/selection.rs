//! Selection actions belong to the pane where the gesture started. Keep a copy
//! until click, since GPUI clears the selection on the button's mouse-down.
use super::*;
use crate::composer::look;
use gpui_kit::base::TextSelection;

#[derive(Default)]
pub(super) struct Selection {
    keys: Option<Subscription>,
    pending: bool,
    bar: Option<Bar>,
}

struct Bar {
    quote: String,
    span: Option<crate::quotes::Span>,
    position: Point<Pixels>,
    viewport: Bounds<Pixels>,
    scroll: Pixels,
}

const HEIGHT: f32 = 36.;

fn position(view: Bounds<Pixels>, start: Point<Pixels>, bottom: Pixels) -> Option<Point<Pixels>> {
    let gap = px(6.);
    let above = start.y - gap - px(HEIGHT);
    let below = bottom + gap;
    let y = if above >= view.top() {
        above
    } else if below + px(HEIGHT) <= view.bottom() {
        below
    } else {
        return None;
    };
    Some(point(start.x.max(view.left()), y))
}

impl ThreadView {
    fn dismiss_quote(&mut self, cx: &mut Context<Self>) {
        self.selection.pending = false;
        self.selection.keys = None;
        if self.selection.bar.take().is_some() {
            cx.notify();
        }
    }

    // Ending a gesture invalidates the plain-text copy cache. Wait for the
    // selected runs to paint before reading the same projection as Copy.
    pub(super) fn selection_finished(&mut self, cx: &mut Context<Self>) {
        self.selection.pending = true;
        cx.notify();
    }

    // Read the ranges before mouse-down clears the highlight. Row offsets put
    // split messages back together, in document order even for a reversed drag.
    fn quote_span(&self, window: &Window, cx: &mut Context<Self>) -> Option<crate::quotes::Span> {
        let plain = TextSelection::selected_plain_ranges(window, cx);
        let list = self.scroller.read(cx).list_state();
        let rows = self.rows(cx);
        let items = &self
            .workspace
            .read(cx)
            .live
            .get(self.current.as_ref()?)?
            .items;
        let mut span: Option<crate::quotes::Span> = None;
        for (i, row) in rows
            .rows
            .iter()
            .enumerate()
            .skip(list.logical_scroll_top().item_ix)
        {
            let Some(bounds) = list.bounds_for_item(i) else {
                continue;
            };
            if bounds.top() >= list.viewport_bounds().bottom() {
                break;
            }
            let (ix, offset, range) = match row {
                Row::User { ix, key, part, .. } => {
                    let Some((_, range)) =
                        plain.iter().find(|(run, _)| bounds.contains(&run.center()))
                    else {
                        continue;
                    };
                    let Item::User { text, .. } = items.get(*ix)? else {
                        continue;
                    };
                    let said = self.said(*ix, key, cx);
                    let offset = if *part == 0 {
                        0
                    } else {
                        let at = *said.cuts(text).get(part - 1)?;
                        said::one_break_each(&said.words(text)[..at]).len()
                    };
                    (*ix, offset, range.clone())
                }
                Row::Assistant { ix, key, part, .. } => {
                    let Some(doc) = self.md.peek(&part_key(key, *part)) else {
                        continue;
                    };
                    let state = doc.state.read(cx);
                    let Some(range) = state.selected_source_range().or_else(|| {
                        let text = state.selected_text();
                        if text.trim().is_empty() {
                            return None;
                        }
                        let mut matches = doc.text.match_indices(&text);
                        let (at, _) = matches.next()?;
                        matches.next().is_none().then_some(at..at + text.len())
                    }) else {
                        continue;
                    };
                    let Item::Assistant { text } = items.get(*ix)? else {
                        continue;
                    };
                    let offset = if *part == 0 {
                        0
                    } else {
                        *answer_parts(text).get(part - 1)?
                    };
                    (*ix, offset, range)
                }
                _ => continue,
            };
            let end = (ix, offset + range.end);
            span.get_or_insert(crate::quotes::Span {
                start: (ix, offset + range.start),
                end,
            })
            .end = end;
        }
        span
    }

    fn read_quote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.selection.pending) {
            return;
        }
        let list = self.scroller.read(cx).list_state();
        let view = list.viewport_bounds();
        let scroll = list.scroll_px_offset_for_scrollbar().y;
        let pos = TextSelection::selected_lines(window, cx)
            .and_then(|(start, bottom)| position(view, start, bottom));
        self.selection.bar = pos.and_then(|position| {
            let quote = TextSelection::selected_text(window, cx);
            (!quote.trim().is_empty()).then_some(Bar {
                quote,
                span: self.quote_span(window, cx),
                position,
                viewport: view,
                scroll,
            })
        });
        cx.notify();
    }

    pub(super) fn listen_for_selection_keys(&mut self, window: &Window, cx: &mut Context<Self>) {
        let owner = window.window_handle().window_id();
        let view = cx.entity().downgrade();
        self.selection.keys = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() != owner {
                return;
            }
            let k = &event.keystroke;
            if k.modifiers.platform || k.modifiers.control || k.key == "tab" {
                return;
            }
            let _ = view.update(cx, |this, cx| {
                if k.modifiers.shift
                    && matches!(k.key.as_str(), "left" | "right" | "up" | "down")
                    && TextSelection::extend_by_key(&k.key, window, cx)
                {
                    cx.stop_propagation();
                    this.selection_finished(cx);
                } else if k.key == "escape"
                    || k.key_char.is_some()
                    || matches!(k.key.as_str(), "backspace" | "delete")
                {
                    if k.key == "escape" && this.selection.bar.is_some() {
                        cx.stop_propagation();
                    }
                    this.dismiss_quote(cx);
                    TextSelection::clear(window, cx);
                }
            });
        }));
    }

    pub(super) fn selection_bar(
        &mut self,
        thread: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Resizing, dragging a scrollbar and following a streaming answer
        // can all move the selection without a wheel event.
        if self.selection.bar.as_ref().is_some_and(|bar| {
            let list = self.scroller.read(cx).list_state();
            bar.viewport != list.viewport_bounds()
                || bar.scroll != list.scroll_px_offset_for_scrollbar().y
        }) {
            self.selection = Selection::default();
        }
        let ws = self.workspace.read(cx);
        let t = ws.thread(thread)?;
        if crate::machines::is_remote(thread) || t.archived_at.is_some() {
            return None;
        }
        let view = cx.entity().downgrade();
        let pending = self.selection.pending;
        let watch = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                if pending {
                    let view = view.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = view.update(cx, |this, cx| this.read_quote(window, cx));
                    });
                }
                let down = view.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                    if phase.capture()
                        && (e.button != MouseButton::Left || !bounds.contains(&e.position))
                    {
                        // The bar reaches past a narrow pane, and tells a press on itself from
                        // one outside.
                        let _ = down.update(cx, |this, cx| {
                            if this.selection.bar.is_none() {
                                this.dismiss_quote(cx)
                            }
                        });
                    }
                });
                let wheel = view.clone();
                window.on_mouse_event(move |_: &ScrollWheelEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = wheel.update(cx, |this, cx| this.dismiss_quote(cx));
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if !phase.capture()
                        || e.button != MouseButton::Left
                        || !bounds.contains(&e.position)
                    {
                        return;
                    }
                    let view = view.clone();
                    let word = e.click_count == 2;
                    window.defer(cx, move |window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            // Both mouse-ups can arrive before the first deferred
                            // read. The second one supersedes the first.
                            if word {
                                this.dismiss_quote(cx);
                            } else if TextSelection::has_selection(window, cx) {
                                this.selection_finished(cx);
                            }
                            this.listen_for_selection_keys(window, cx);
                        });
                    });
                });
            },
        )
        .absolute()
        .inset_0();
        let mut layer = div().absolute().inset_0().child(watch);
        if let Some(bar) = &self.selection.bar {
            let agent = ws.chosen_prefs_in(&self.scope).agent;
            let consult = ws.consult_unavailable(&agent).is_none();
            let action = |id: &'static str, label: String, icon: crate::assets::Lucide, consult| {
                look::row(id, false, cx)
                    .test_support()
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .text_size(px(text::LABEL))
                    .gap(px(6.))
                    .whitespace_nowrap()
                    .child(Icon::new(icon).size(px(14.)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let Some(bar) = this.selection.bar.take() else {
                            return;
                        };
                        this.selection.keys = None;
                        TextSelection::clear(window, cx);
                        let items = this
                            .current
                            .as_ref()
                            .and_then(|id| this.workspace.read(cx).live.get(id))
                            .map_or(&[][..], |l| &l.items[..]);
                        let quote = crate::quotes::contextual(bar.quote, bar.span, items);
                        this.composer
                            .update(cx, |c, cx| c.add_quote(quote, consult, window, cx));
                        cx.notify();
                    }))
            };
            let menu = look::surface(cx)
                .id("selection-actions")
                .test_support()
                .flex_row()
                .items_center()
                .h(px(HEIGHT))
                .p(px(3.))
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_quote(cx)))
                .child(action(
                    "quote-add",
                    trek_i18n::t!("quote-add").to_string(),
                    crate::assets::Lucide::Quote,
                    false,
                ))
                .when(consult, |el| {
                    el.child(div().w(px(1.)).h(px(15.)).bg(cx.theme().border))
                        .child(action(
                            "quote-consult",
                            trek_i18n::t!("quote-consult").to_string(),
                            crate::assets::Lucide::MessagesSquare,
                            true,
                        ))
                });
            layer = layer.child(deferred(
                anchored()
                    .position(bar.position)
                    .snap_to_window_with_margin(px(6.))
                    .child(menu),
            ));
        }
        Some(layer.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::position;
    use gpui_kit::{Bounds, point, px, size};
    #[test]
    fn above_or_below_the_whole_selection_or_hidden() {
        let view = Bounds::new(point(px(40.), px(60.)), size(px(300.), px(240.)));
        let place = |top, bottom| position(view, point(px(50.), px(top)), px(bottom)).map(|p| p.y);
        assert_eq!(place(110., 190.), Some(px(68.)));
        assert_eq!(place(70., 165.), Some(px(171.)));
        assert_eq!(place(70., 280.), None);
    }
}
