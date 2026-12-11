//! A Trek bot's Access in its settings (`bot-access`): its own level, the connections it's
//! given, and rules for its threads alone (`trek_core::bots::access`). A bot moved to the safe
//! set shows what changed until the owner says they've seen it.

use super::{BotsView, caption, section};
use crate::scale::{radius, text};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::Bot;
use trek_core::bots::access::{self, Access};
use trek_core::permission_rules::{self as rules, PermissionRule, RuleAction, RuleKind};

/// A rule as typed for one bot: `[command|edit|fetch|tool] <pattern>`, a tool unless it says.
pub fn parse_rule(typed: &str, action: RuleAction) -> Result<PermissionRule, String> {
    let typed = typed.trim();
    let (kind, pattern) = match typed.split_once(char::is_whitespace) {
        Some((k, rest)) => match k.to_ascii_lowercase().as_str() {
            "command" => (RuleKind::Command, rest.trim()),
            "edit" => (RuleKind::Edit, rest.trim()),
            "fetch" => (RuleKind::Fetch, rest.trim()),
            "tool" => (RuleKind::Tool, rest.trim()),
            _ => (RuleKind::Tool, typed),
        },
        None => (RuleKind::Tool, typed),
    };
    if pattern.is_empty() {
        return Err(
            "Type what the rule is about, e.g. tool mcp__github__* or command git push".into(),
        );
    }
    if let Some(problem) = rules::problem(kind, pattern) {
        return Err(problem.to_string());
    }
    Ok(PermissionRule::new(kind, pattern, action))
}

impl BotsView {
    pub(super) fn access_section(&mut self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(t) = &bot.trek else {
            return vec![];
        };
        let a = t.access.clone().unwrap_or_default();
        let offered = self.workspace.read(cx).bot_connections_offered();
        let mut out: Vec<AnyElement> = vec![section("Access", cx)];
        out.push(caption(
            format!(
                "What {0} may do, whatever the composer is set to. Sending, submitting, deleting, spending and sharing ask you every time, at any level. A tool Trek can't tell the purpose of is blocked.",
                bot.name
            ),
            cx,
        ));
        // What changed for a bot from before access was its own.
        if let Some(note) = a.moved_note() {
            let bid = bot.id.clone();
            out.push(
                v_flex()
                    .id("bot-access-changed")
                    .test_support()
                    .gap(px(8.))
                    .p(px(10.))
                    .rounded(px(radius::CARD))
                    .bg(theme.foreground.opacity(0.04))
                    .child(div().text_size(px(text::LABEL)).child(note))
                    .child(
                        h_flex().child(
                            Button::new("bot-access-changed-ok")
                                .xsmall()
                                .outline()
                                .label("Got it")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change_access(&bid, cx, |a| a.before = None);
                                })),
                        ),
                    )
                    .into_any_element(),
            );
        }
        // Its level.
        let mut levels = h_flex().id("bot-level").test_support().gap(px(6.));
        for (i, level) in access::LEVELS.into_iter().enumerate() {
            let bid = bot.id.clone();
            levels = levels.child(
                Button::new(("bot-level", i))
                    .small()
                    .map(|b| {
                        if a.level() == level {
                            b.primary()
                        } else {
                            b.outline()
                        }
                    })
                    .label(level.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_access(&bid, cx, |a| a.level = level);
                    })),
            );
        }
        out.push(
            v_flex()
                .gap(px(5.))
                .child(levels)
                .child(caption(
                    format!(
                        "{} Full access isn't offered to bots.",
                        a.level().description()
                    ),
                    cx,
                ))
                .into_any_element(),
        );
        // Its connections.
        let mut rows: Vec<AnyElement> = vec![];
        let mut names: Vec<(String, String, bool)> = offered;
        // One it was given that's off or gone now still shows, to take away.
        for c in &a.connections {
            if !names.iter().any(|(n, _, _)| n == c) {
                names.push((c.clone(), access::shown_name(c), access::is_trek_tool(c)));
            }
        }
        if names.is_empty() {
            rows.push(caption(
                "No tools or connections are on in Trek yet (Settings › Connections).",
                cx,
            ));
        }
        for (i, (name, shown, own)) in names.iter().enumerate() {
            let on = a.has(name);
            let (bid, n) = (bot.id.clone(), name.clone());
            let was = a
                .before
                .as_ref()
                .is_some_and(|b| b.connections.contains(name));
            rows.push(
                h_flex()
                    .id(("bot-connection-row", i))
                    .test_support()
                    .gap(px(12.))
                    .px(px(10.))
                    .py(px(7.))
                    .when(i > 0, |el| {
                        el.border_t_1().border_color(theme.foreground.opacity(0.06))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(text::BODY)).child(shown.clone()))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(match (own, was && !on) {
                                        (_, true) => "It had this before. Give it back here.",
                                        (true, _) => "Trek's tool, with its own approvals",
                                        (false, _) => "Your connection, through Trek: every call is read first",
                                    }),
                            ),
                    )
                    .child(
                        Switch::new(("bot-connection", i))
                            .checked(on)
                            .small()
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                let on = *on;
                                let n = n.clone();
                                this.change_access(&bid, cx, move |a| a.set(&n, on));
                            })),
                    )
                    .into_any_element(),
            );
        }
        out.push(
            v_flex()
                .gap(px(5.))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child("Connections"),
                )
                .child(
                    v_flex()
                        .id("bot-connections")
                        .test_support()
                        .rounded(px(radius::CARD))
                        .border_1()
                        .border_color(theme.foreground.opacity(0.08))
                        .children(rows),
                )
                .child(caption(
                    "The agent's own connectors (claude.ai's, its MCP config) are never in a bot's threads, nor are sub-agents.",
                    cx,
                ))
                .into_any_element(),
        );
        // Rules for its threads alone, before yours.
        let mut rule_rows: Vec<AnyElement> = vec![];
        for (i, r) in a.rules.iter().enumerate() {
            let bid = bot.id.clone();
            rule_rows.push(
                h_flex()
                    .id(("bot-rule", i))
                    .test_support()
                    .gap(px(8.))
                    .px(px(10.))
                    .py(px(6.))
                    .when(i > 0, |el| {
                        el.border_t_1().border_color(theme.foreground.opacity(0.06))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(text::LABEL))
                            .child(r.shown()),
                    )
                    .child(
                        Button::new(("bot-rule-remove", i))
                            .xsmall()
                            .ghost()
                            .label("Remove")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_access(&bid, cx, move |a| {
                                    if i < a.rules.len() {
                                        a.rules.remove(i);
                                    }
                                });
                            })),
                    )
                    .into_any_element(),
            );
        }
        let mut add = h_flex().gap(px(6.)).child(
            div()
                .id("bot-rule-input")
                .test_support()
                .flex_1()
                .min_w_0()
                .child(Input::new(&self.fields.bot_rule).small()),
        );
        for (key, action) in [
            ("bot-rule-deny", RuleAction::Deny),
            ("bot-rule-ask", RuleAction::Ask),
            ("bot-rule-allow", RuleAction::Allow),
        ] {
            let bid = bot.id.clone();
            add = add.child(
                Button::new(key)
                    .xsmall()
                    .outline()
                    .label(action.label())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let typed = this.fields.bot_rule.read(cx).value().to_string();
                        match parse_rule(&typed, action) {
                            Ok(rule) => {
                                this.change_access(&bid, cx, move |a| {
                                    if !a.rules.contains(&rule) {
                                        a.rules.push(rule);
                                    }
                                });
                                this.fields
                                    .bot_rule
                                    .update(cx, |s, cx| s.set_value(String::new(), window, cx));
                                this.note = None;
                            }
                            Err(e) => this.note = Some((e, true)),
                        }
                        cx.notify();
                    })),
            );
        }
        out.push(
            v_flex()
                .gap(px(5.))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child("Rules for this bot only"),
                )
                .when(!rule_rows.is_empty(), |el| {
                    el.child(
                        v_flex()
                            .id("bot-rules")
                            .test_support()
                            .rounded(px(radius::CARD))
                            .border_1()
                            .border_color(theme.foreground.opacity(0.08))
                            .children(rule_rows),
                    )
                })
                .child(add)
                .child(caption(
                    "Tried before your rules in Settings › Permissions, for its threads only. A deny holds at every level; an allow never gets past the always-ask list.",
                    cx,
                ))
                .into_any_element(),
        );
        out
    }

    /// Change bot `id`'s access with `f`.
    fn change_access(&mut self, id: &str, cx: &mut Context<Self>, f: impl FnOnce(&mut Access)) {
        let Some(mut a) = self
            .workspace
            .read(cx)
            .bot(id)
            .and_then(|b| b.trek.as_ref())
            .map(|t| t.access.clone().unwrap_or_default())
        else {
            return;
        };
        f(&mut a);
        self.workspace
            .update(cx, |ws, cx| ws.bot_set_access(id, a, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{RuleAction, RuleKind, parse_rule};

    #[test]
    fn a_typed_rule_is_a_tool_unless_it_says() {
        let r = parse_rule("mcp__github__*", RuleAction::Deny).unwrap();
        assert_eq!(
            (r.kind, r.pattern.as_str()),
            (RuleKind::Tool, "mcp__github__*")
        );
        let r = parse_rule("command git push", RuleAction::Ask).unwrap();
        assert_eq!(
            (r.kind, r.pattern.as_str()),
            (RuleKind::Command, "git push")
        );
        assert!(parse_rule("  ", RuleAction::Allow).is_err());
        assert!(parse_rule("tool", RuleAction::Allow).is_ok_and(|r| r.pattern == "tool"));
    }
}
