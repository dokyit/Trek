//! Settings › Connections › Payments › Shop (`trek_core::payments::shop`): one switch. There's
//! nothing to install or sign in to: while it's on, Trek checks that Shop answers.

use super::connections::Tone;
use super::{Probe, SettingsView};
use crate::workspace::Workspace;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::payments::shop;
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
use trek_i18n::{Said, t};

/// The ask rules Trek adds while Shop is on: Shop's own CLI can pay, so an agent that runs it
/// meets a card.
pub const ASK_RULES: [&str; 2] = ["shop checkout complete*", "shop spend-request*"];

/// The row's status: whether Shop answers.
pub(crate) fn status(
    on: bool,
    answers: Option<&Result<(), Said>>,
) -> (Tone, String, Option<String>) {
    match answers {
        _ if !on => (Tone::Quiet, t!("settings-off"), None),
        None => (Tone::Quiet, t!("connections-checking"), None),
        Some(Ok(())) => (Tone::Good, t!("shop-ready"), Some(t!("shop-ready-note"))),
        Some(Err(why)) => (
            Tone::Bad,
            t!("shop-unreachable"),
            Some(why.shown().into_owned()),
        ),
    }
}

/// Turn Shop on or off for agents, with the ask rules for its CLI (in Settings › Permissions,
/// where the user can take them away).
pub fn set(ws: &mut Workspace, on: bool, cx: &mut Context<Workspace>) {
    ws.settings.payments.shop = on;
    let rules = &mut ws.settings.permissions.rules;
    if on {
        for pattern in ASK_RULES {
            let there = rules
                .iter()
                .any(|r| r.kind == RuleKind::Command && r.pattern == pattern);
            if !there {
                rules.push(PermissionRule::new(
                    RuleKind::Command,
                    pattern,
                    RuleAction::Ask,
                ));
                ws.settings.payments.shop_rules.push(pattern.to_string());
            }
        }
    } else {
        let added = std::mem::take(&mut ws.settings.payments.shop_rules);
        rules.retain(|r| {
            !(r.kind == RuleKind::Command
                && r.action == RuleAction::Ask
                && added.contains(&r.pattern))
        });
    }
    ws.save_settings(cx);
}

/// What the row reads: whether Shop answers.
pub(crate) type ShopProbe = Probe<Result<(), Said>>;

impl SettingsView {
    fn probe_shop(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.shop;
        if p.fresh || p.task.is_some() {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx.try_send(shop::status().await);
        });
        p.task = Some(cx.spawn(async move |this, cx| {
            let Ok(answers) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                this.shop.value = Some(answers);
                this.shop.fresh = true;
                this.shop.task = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn shop_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.workspace.read(cx).settings.payments.shop;
        if on {
            self.probe_shop(cx);
        }
        let failed = matches!(self.shop.value, Some(Err(_)));
        let (tone, words, detail) = status(on, self.shop.value.as_ref());
        let workspace = self.workspace.clone();
        let controls = h_flex()
            .gap_2()
            .when(on && failed, |el| {
                el.child(
                    Button::new("shop-retry")
                        .small()
                        .outline()
                        .loading(self.shop.loading())
                        .label(t!("connections-try-again"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.shop.invalidate();
                            this.probe_shop(cx);
                            cx.notify();
                        })),
                )
            })
            .when(on, |el| {
                el.child(
                    Button::new("shop-activity")
                        .small()
                        .ghost()
                        .label(t!("managers-activity"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_secrets_activity(window, cx)
                        })),
                )
            })
            .child(
                div()
                    .pl_1()
                    .child(Switch::new("shop-switch").checked(on).on_click(
                        move |v: &bool, _, cx| workspace.update(cx, |ws, cx| set(ws, *v, cx)),
                    )),
            );
        Self::integration(
            Self::picture_mark("integrations/shop.png", cx),
            "Shop",
            t!("shop-note"),
            Self::status_line("shop-status", tone, words, detail, cx),
            controls,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{Tone, status};

    #[test]
    fn the_row_says_whether_shop_answers() {
        assert_eq!(status(false, Some(&Ok(()))).1, "Off");
        assert_eq!(status(true, None).1, "Checking…");
        let (tone, words, detail) = status(true, Some(&Ok(())));
        assert!(matches!(tone, Tone::Good));
        assert_eq!(
            (words.as_str(), detail.as_deref()),
            ("Ready", Some("No sign-in needed"))
        );
        let down = Err("Can't reach Shop (HTTP 503).".into());
        assert_eq!(status(true, Some(&down)).1, "Can't reach Shop");
    }
}
