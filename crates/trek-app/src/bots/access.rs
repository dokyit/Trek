//! A Trek bot's Access in its settings (`bot-access`): its own level, the connections it's
//! given, rules for its threads alone (`trek_core::bots::access`), and the secrets a card let it
//! use without asking, each to take back (`crate::workspace::secret_use`). A bot moved to the safe
//! set shows what changed until the owner says they've seen it.

use super::{BotsView, caption, section};
use crate::scale::{radius, text};
use crate::workspace::bot_access::Offered;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::Bot;
use trek_core::bots::access::{self, Access, Conn, Grant};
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
        // Those of the owner's day have rows of their own, below (`day_section`).
        // And so do their CV, profile and looking for work (`desk_section`).
        let day =
            |name: &str| trek_core::ground::is_server(name) || trek_core::desk::is_server(name);
        // With any of those, or a mailbox, it asks about every edit and command.
        let (held, level_now) = {
            let ws = self.workspace.read(cx);
            (ws.bot_held(&a), ws.bot_level(&a))
        };
        let mut offered = self.workspace.read(cx).bot_connections_offered();
        offered.retain(|o| !day(&o.name));
        let mut out: Vec<AnyElement> = vec![section("Access", cx)];
        out.push(caption(
            format!(
                "What {0} may do, whatever the composer is set to. Sending, submitting, deleting, spending, sharing and changing a calendar ask you every time, at any level. A tool Trek can't tell the purpose of is blocked.",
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
                    .p(px(12.))
                    .rounded(px(crate::fluent::surface(radius::CARD)))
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
                        if level_now == level {
                            b.primary()
                        } else {
                            b.outline()
                        }
                    })
                    .label(level.label())
                    .disabled(held && level != level_now)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_access(&bid, cx, |a| a.level = level);
                    })),
            );
        }
        out.push(
            v_flex()
                .gap(px(4.))
                .child(levels)
                .child(caption(
                    match held {
                        true if bot.trek.as_ref().is_some_and(|t| t.has_career()) => {
                            "A bot that can read your mail, CV or profile asks before every edit and command.".to_string()
                        }
                        true => "A bot that can read your mail asks before every edit and command.".to_string(),
                        false => format!(
                            "{} Full access isn't offered to bots.",
                            level_now.description()
                        ),
                    },
                    cx,
                ))
                .into_any_element(),
        );
        // Its connections: Trek's tools, then the owner's, accounts of one kind together.
        // One it was given that's off or gone now still shows, to take away.
        for g in &a.connections {
            if let Grant::Connection(c) = g
                && !day(c)
                && !offered.iter().any(|o| &o.name == c)
            {
                offered.push(Offered {
                    name: c.clone(),
                    shown: access::shown_name(c),
                    trek: access::is_trek_tool(c),
                    kind: None,
                    account: None,
                    mail: false,
                });
            }
        }
        let mut specs: Vec<RowSpec> = vec![];
        let was = |name: &str| {
            a.before
                .as_ref()
                .is_some_and(|b| b.connections.iter().any(|c| c == name))
        };
        let account_row = |o: &Offered, grouped: bool, every: bool| {
            let on = every || a.has(Conn::named(&o.name));
            // What the iPhone means is said whatever else there is to say of it.
            let note = if o.name == access::PHONE {
                access::PHONE_MEANS.to_string()
            } else if was(&o.name) && !on {
                "It had this before. Give it back here.".to_string()
            } else if o.trek {
                "Trek's tool, with its own approvals".to_string()
            } else if o.mail {
                match &o.account {
                    Some(acct) if !grouped => {
                        format!("{acct} · reads mail and writes drafts, never sends")
                    }
                    _ => "Reads mail and writes drafts, never sends".to_string(),
                }
            } else if grouped {
                format!("{}: every call is read first", o.name)
            } else {
                match &o.account {
                    Some(acct) => format!("{acct} · through Trek: every call is read first"),
                    None => "Your connection, through Trek: every call is read first".to_string(),
                }
            };
            RowSpec {
                title: match (&o.account, grouped) {
                    (Some(acct), true) => acct.clone(),
                    _ => o.shown.clone(),
                },
                note,
                on,
                locked: every,
                indent: grouped,
                toggle: Toggle::One(o.name.clone()),
            }
        };
        for o in offered.iter().filter(|o| o.trek) {
            specs.push(account_row(o, false, false));
        }
        let mut kinds: Vec<(&'static str, &'static str)> = vec![];
        for o in offered.iter().filter(|o| !o.trek) {
            if let Some(k) = o.kind
                && !kinds.contains(&k)
            {
                kinds.push(k);
            }
        }
        let mut done: Vec<String> = vec![];
        for o in offered.iter().filter(|o| !o.trek) {
            if done.contains(&o.name) {
                continue;
            }
            let group: Vec<&Offered> = match o.kind {
                Some(k) => offered
                    .iter()
                    .filter(|x| !x.trek && x.kind == Some(k))
                    .collect(),
                None => vec![o],
            };
            // Several accounts of a kind, or a kind given whole: a row for every account of it,
            // the ones added later too, then each account.
            match o.kind {
                Some((id, kind_name)) if group.len() > 1 || a.has_kind(id) => {
                    let every = a.has_kind(id);
                    specs.push(RowSpec {
                        title: format!("Every {kind_name} account"),
                        note: format!(
                            "{} now, and any you add later",
                            match group.len() {
                                1 => "1 account".to_string(),
                                n => format!("{n} accounts"),
                            }
                        ),
                        on: every,
                        locked: false,
                        indent: false,
                        toggle: Toggle::Kind(id.to_string()),
                    });
                    for x in &group {
                        specs.push(account_row(x, true, every));
                        done.push(x.name.clone());
                    }
                }
                _ => {
                    specs.push(account_row(o, false, false));
                    done.push(o.name.clone());
                }
            }
        }
        // A kind given whole that has no account here now.
        for g in &a.connections {
            if let Grant::Kind { kind } = g
                && !kinds.iter().any(|(id, _)| id.eq_ignore_ascii_case(kind))
            {
                let shown = trek_core::mcp_catalog::by_id(kind).map_or(kind.as_str(), |e| e.name);
                specs.push(RowSpec {
                    title: format!("Every {shown} account"),
                    note: "None added now; any you add later".to_string(),
                    on: true,
                    locked: false,
                    indent: false,
                    toggle: Toggle::Kind(kind.clone()),
                });
            }
        }
        let mut rows: Vec<AnyElement> = vec![];
        if specs.is_empty() {
            rows.push(caption(
                "No tools or connections are on in Trek yet (Settings › Connections).",
                cx,
            ));
        }
        let (mut one, mut whole) = (0usize, 0usize);
        for (i, spec) in specs.into_iter().enumerate() {
            let (row_id, switch_id): (ElementId, ElementId) = match &spec.toggle {
                Toggle::One(_) => {
                    one += 1;
                    (
                        ("bot-connection-row", one - 1).into(),
                        ("bot-connection", one - 1).into(),
                    )
                }
                Toggle::Kind(_) => {
                    whole += 1;
                    (
                        ("bot-kind-row", whole - 1).into(),
                        ("bot-kind", whole - 1).into(),
                    )
                }
            };
            let bid = bot.id.clone();
            let toggle = spec.toggle.clone();
            rows.push(
                h_flex()
                    .id(row_id)
                    .test_support()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .when(spec.indent, |el| el.pl(px(24.)))
                    .when(i > 0, |el| {
                        el.border_t_1().border_color(theme.foreground.opacity(0.06))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(text::BODY)).child(spec.title))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(spec.note),
                            ),
                    )
                    .child(
                        Switch::new(switch_id)
                            .checked(spec.on)
                            .disabled(spec.locked)
                            .small()
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                let on = *on;
                                let toggle = toggle.clone();
                                this.change_access(&bid, cx, move |a| match &toggle {
                                    Toggle::One(n) => a.set(n, on),
                                    Toggle::Kind(k) => a.set_kind(k, on),
                                });
                            })),
                    )
                    .into_any_element(),
            );
        }
        out.push(
            v_flex()
                .gap(px(4.))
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
                        .rounded(px(crate::fluent::surface(radius::CARD)))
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
        out.extend(self.day_section(bot, &a, cx));
        out.extend(self.desk_section(bot, &a, cx));
        // Rules for its threads alone, before yours.
        let mut rule_rows: Vec<AnyElement> = vec![];
        for (i, r) in a.rules.iter().enumerate() {
            let bid = bot.id.clone();
            rule_rows.push(
                h_flex()
                    .id(("bot-rule", i))
                    .test_support()
                    .gap(px(8.))
                    .px(px(12.))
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
        let add = h_flex().flex_wrap().gap(px(6.)).child(
            div()
                .id("bot-rule-input")
                .test_support()
                .flex_1()
                // Less than its example needs, and the buttons go below it.
                .flex_basis(px(262.))
                .min_w_0()
                .child(Input::new(&self.fields.bot_rule).small()),
        );
        let mut answers = h_flex().flex_none().gap(px(6.));
        for (key, action) in [
            ("bot-rule-deny", RuleAction::Deny),
            ("bot-rule-ask", RuleAction::Ask),
            ("bot-rule-allow", RuleAction::Allow),
        ] {
            let bid = bot.id.clone();
            answers = answers.child(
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
                .gap(px(4.))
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
                            .rounded(px(crate::fluent::surface(radius::CARD)))
                            .border_1()
                            .border_color(theme.foreground.opacity(0.08))
                            .children(rule_rows),
                    )
                })
                .child(add.child(answers))
                .child(caption(
                    "Tried before your rules in Settings › Permissions, for its threads only. A deny holds at every level; an allow never gets past the always-ask list.",
                    cx,
                ))
                .into_any_element(),
        );
        out.extend(self.secrets_allowed(bot, cx));
        out
    }

    /// The secrets a card's "Allow for this bot…" lets `bot` use unasked, each with its Revoke;
    /// nothing where it has none.
    fn secrets_allowed(&mut self, bot: &Bot, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let its: Vec<_> = (ws.secret_grants(Some(&bot.id)).into_iter())
            .map(|g| (ws.secret_grant_line(&g, false), g))
            .collect();
        if its.is_empty() {
            return None;
        }
        let mut rows: Vec<AnyElement> = vec![];
        for (i, (line, grant)) in its.into_iter().enumerate() {
            rows.push(
                h_flex()
                    .id(("bot-secret", i))
                    .test_support()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(6.))
                    .when(i > 0, |el| {
                        el.border_t_1().border_color(theme.foreground.opacity(0.06))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(text::LABEL))
                            .child(line),
                    )
                    .child(
                        Button::new(("bot-secret-revoke", i))
                            .xsmall()
                            .ghost()
                            .label("Revoke")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.secret_revoke(&grant, cx));
                            })),
                    )
                    .into_any_element(),
            );
        }
        Some(
            v_flex()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child("Secrets it may use without asking"),
                )
                .child(
                    v_flex()
                        .id("bot-secrets")
                        .test_support()
                        .rounded(px(crate::fluent::surface(radius::CARD)))
                        .border_1()
                        .border_color(theme.foreground.opacity(0.08))
                        .children(rows),
                )
                .child(caption(
                    "In your chats with it and on its schedule. In groups, the staff's work, work Muse asked for, and chats where a chat app or a plugin wrote, Trek asks each time.",
                    cx,
                ))
                .into_any_element(),
        )
    }

    /// Change bot `id`'s access with `f`.
    pub(super) fn change_access(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Access),
    ) {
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

/// A row of a bot's connections.
struct RowSpec {
    title: String,
    note: String,
    on: bool,
    /// On because its whole kind is given: changed from the kind's row.
    locked: bool,
    /// An account under its kind's row.
    indent: bool,
    toggle: Toggle,
}

/// What a row's switch gives or takes.
#[derive(Clone)]
enum Toggle {
    One(String),
    Kind(String),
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
