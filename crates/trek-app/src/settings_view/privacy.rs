//! Settings › Privacy: whether anonymous usage data is shared (the answer to the card at
//! launch), what is and never is, the install id and a way to make a new one, and what went out
//! last (exactly, as it was sent). Sending feedback, which works either way, is in About.

use super::SettingsView;
use crate::scale::{radius, text};
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex};
use gpui_kit::*;
use std::sync::atomic::{AtomicBool, Ordering};
use trek_i18n::t;
use trek_telemetry::{Blocked, Consent};

/// What was last sent is on show.
static SHOWING_SENT: AtomicBool = AtomicBool::new(false);

impl SettingsView {
    pub(super) fn privacy_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let status = trek_telemetry::status();
        let on = status.as_ref().is_some_and(|s| s.consent == Consent::Yes);
        let blocked = status.as_ref().and_then(|s| s.blocked);
        let keyless = status.as_ref().is_none_or(|s| s.key.is_none());
        let share_line = match (blocked, keyless) {
            (Some(Blocked::DoNotTrack), _) => {
                t!("settings-privacy-share-do-not-track")
            }
            (Some(Blocked::Isolated), _) => {
                t!("settings-privacy-share-test-profile")
            }
            (None, true) => {
                t!("settings-privacy-share-nowhere")
            }
            (None, false) => t!("settings-privacy-share-note"),
        };
        let consent = Switch::new("privacy-consent")
            .checked(on && blocked != Some(Blocked::DoNotTrack))
            .disabled(status.is_none() || blocked == Some(Blocked::DoNotTrack))
            .on_click(|yes: &bool, _, cx| {
                trek_telemetry::set_shared(*yes);
                cx.refresh_windows();
            });
        let totals_on = on && status.as_ref().is_some_and(|s| s.totals == Consent::Yes);
        let totals = Switch::new("privacy-totals")
            .checked(totals_on && blocked != Some(Blocked::DoNotTrack))
            .disabled(!on || blocked == Some(Blocked::DoNotTrack))
            .on_click(|yes: &bool, _, cx| {
                trek_telemetry::set_totals(*yes);
                cx.refresh_windows();
            });
        // An earlier yes covers what it did then: say that, and what's new, by the switch.
        let grew = totals_on && status.as_ref().is_some_and(|s| s.totals_grew);
        let covered = if grew {
            t!("privacy-totals-before")
        } else {
            t!("privacy-totals")
        };
        let new = grew.then(|| {
            div()
                .id("privacy-totals-new")
                .test_support()
                .text_size(px(text::BODY))
                .line_height(relative(1.45))
                .child(t!("privacy-totals-new"))
                .into_any_element()
        });
        let mut out = vec![ui::group(
            vec![
                Self::row(t!("settings-privacy-share"), share_line, consent, cx),
                Self::row(
                    t!("settings-privacy-shared"),
                    t!("privacy-shared"),
                    div(),
                    cx,
                ),
                Self::row_with(t!("settings-privacy-totals"), covered, new, totals, cx),
                Self::row(t!("settings-privacy-never"), t!("privacy-never"), div(), cx),
            ],
            cx,
        )];

        out.push(Self::heading(&t!("settings-privacy-install"), cx));
        let id = status.as_ref().and_then(|s| s.install_id.clone());
        let id_line = match &id {
            Some(id) => t!("settings-privacy-install-id-note", id = id),
            None => t!("settings-privacy-install-id-none"),
        };
        let reset = Button::new("privacy-reset")
            .small()
            .outline()
            .label(t!("settings-reset"))
            .disabled(id.is_none())
            .on_click(|_, _, cx| {
                trek_telemetry::reset_install_id();
                cx.refresh_windows();
            });
        let destination = match status.as_ref().and_then(|s| s.key.as_ref()) {
            Some(key) => match &key.file {
                Some(file) => t!(
                    "settings-privacy-destination-key",
                    host = key.host_name(),
                    path = trek_core::paths::tildify(file)
                ),
                None => t!("settings-privacy-destination", host = key.host_name()),
            },
            None => t!("settings-privacy-destination-none"),
        };
        let mut rows = vec![
            Self::row(t!("settings-privacy-install-id"), id_line, reset, cx),
            Self::row(
                t!("settings-privacy-destination-title"),
                destination,
                div(),
                cx,
            ),
            Self::row(
                t!("settings-privacy-crashes"),
                t!("settings-privacy-crashes-note"),
                div(),
                cx,
            ),
        ];
        if let Some(s) = status.as_ref().filter(|s| s.waiting > 0) {
            let mut line = t!("settings-privacy-waiting-count", count = s.waiting);
            if let Some(why) = &s.last_error {
                line.push(' ');
                line.push_str(&t!("settings-privacy-waiting-failed", why = why.shown()));
            }
            rows.push(Self::row(t!("settings-privacy-waiting"), line, div(), cx));
        }
        out.push(ui::group(rows, cx));

        out.push(Self::heading(&t!("settings-privacy-sent"), cx));
        let sent = status.as_ref().and_then(|s| s.last_sent.clone());
        let showing = SHOWING_SENT.load(Ordering::Relaxed) && sent.is_some();
        let sent_line = match &sent {
            Some(s) => t!(
                "settings-privacy-last-sent-what",
                when = crate::time::in_a_sentence(s.at * 1000),
                count = s.events
            ),
            None => t!("settings-privacy-last-sent-none"),
        };
        let show = Button::new("privacy-show-sent")
            .small()
            .outline()
            .label(if showing {
                t!("connections-hide")
            } else {
                t!("connections-show")
            })
            .disabled(sent.is_none())
            .on_click(|_, _, cx| {
                SHOWING_SENT.fetch_xor(true, Ordering::Relaxed);
                cx.refresh_windows();
            });
        out.push(ui::group(
            vec![Self::row(
                t!("settings-privacy-last-sent"),
                sent_line,
                show,
                cx,
            )],
            cx,
        ));
        if let Some(sent) = sent.filter(|_| showing) {
            let body = shown_body(&sent.body);
            let copied = body.clone();
            out.push(
                div()
                    .pt(px(12.))
                    .child(
                        div()
                            .id("privacy-sent-body")
                            .test_support()
                            .max_h(px(320.))
                            .overflow_y_scroll()
                            .p(px(12.))
                            .rounded(px(crate::fluent::control(radius::BUTTON)))
                            .bg(crate::composer::look::chip_fill(cx))
                            .font_family(theme.mono_font_family.clone())
                            .text_size(px(text::LABEL))
                            .line_height(relative(1.45))
                            .child(body),
                    )
                    .child(
                        h_flex()
                            .pt(px(8.))
                            .gap(px(8.))
                            .items_start()
                            .child(
                                Button::new("privacy-copy-sent")
                                    .small()
                                    .ghost()
                                    .icon(IconName::Copy)
                                    .label(t!("connections-copy"))
                                    .on_click(move |_, window, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copied.clone(),
                                        ));
                                        crate::toast::push(
                                            window,
                                            t!("settings-privacy-copied"),
                                            cx,
                                        );
                                    }),
                            )
                            .child(
                                div()
                                    .id("privacy-key-note")
                                    .test_support()
                                    // Wraps within the column, beside Copy.
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(t!("settings-privacy-key-note")),
                            ),
                    )
                    .into_any_element(),
            );
        }

        out.push(
            h_flex()
                .pt(px(12.))
                .child(
                    Button::new("privacy-details")
                        .small()
                        .outline()
                        .icon(IconName::ExternalLink)
                        .label(t!("settings-privacy-details"))
                        .on_click(|_, _, cx| cx.open_url(crate::privacy::DETAILS)),
                )
                .into_any_element(),
        );
        out
    }
}

/// What was sent, for the screen: as it went, but with the project key cut to its ends
/// (`phc_qLaK…3urq`). It's public, being in every copy of Trek, yet a long key in plain sight
/// reads like a leak.
pub fn shown_body(body: &str) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(body) else {
        return body.to_string();
    };
    if let Some(key) = value.get_mut("api_key")
        && let Some(text) = key.as_str()
        && text.chars().count() > 12
    {
        let start: String = text.chars().take(8).collect();
        let end: String = text
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        *key = serde_json::Value::String(format!("{start}…{end}"));
    }
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| body.to_string())
}
