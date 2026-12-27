//! Settings › Permissions: the user's permission rules (`trek_core::permission_rules`), a tester
//! that shows which rule decides a call at each level, and what rules can and can't reach.

use super::SettingsView;
use crate::palette;
use crate::scale::text;
use crate::ui;
use crate::workspace::Scope;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::HandHolding;
use trek_core::permission_rules::{
    self as rules, Call, Outcome, PermissionRule, RuleAction, RuleKind,
};
use trek_i18n::{Said, said, t};

/// The page's fields, and what's picked next to them.
pub(super) struct RulesForm {
    pattern: Entity<InputState>,
    kind: RuleKind,
    action: RuleAction,
    /// Why Add didn't take what's typed.
    problem: Option<String>,
    test: Entity<InputState>,
    test_kind: RuleKind,
    _subscriptions: Vec<Subscription>,
}

impl RulesForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsView>) -> Self {
        let pattern = cx.new(|cx| InputState::new(window, cx));
        let test = cx.new(|cx| InputState::new(window, cx));
        let on_pattern = cx.subscribe_in(
            &pattern,
            window,
            |this: &mut SettingsView, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.add_rule(window, cx),
                InputEvent::Change => {
                    this.rules.problem = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        let on_test = cx.subscribe_in(
            &test,
            window,
            |_: &mut SettingsView, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        RulesForm {
            pattern,
            kind: RuleKind::Command,
            action: RuleAction::Deny,
            problem: None,
            test,
            test_kind: RuleKind::Command,
            _subscriptions: vec![on_pattern, on_test],
        }
    }

    /// The fields' hints, for the kinds picked and in the language shown.
    pub(super) fn keep_hints(&self, window: &mut Window, cx: &mut App) {
        ui::keep_placeholder(&self.pattern, placeholder(self.kind), window, cx);
        ui::keep_placeholder(&self.test, test_placeholder(self.test_kind), window, cx);
    }
}

fn placeholder(kind: RuleKind) -> String {
    match kind {
        RuleKind::Command => t!("rules-command-hint"),
        RuleKind::Edit => t!("rules-edit-hint"),
        RuleKind::Fetch => t!("rules-fetch-hint"),
        RuleKind::Tool => t!("rules-tool-hint"),
    }
}

fn test_placeholder(kind: RuleKind) -> String {
    match kind {
        RuleKind::Command => t!("rules-command-try"),
        RuleKind::Edit => t!("rules-edit-try"),
        RuleKind::Fetch => t!("rules-fetch-try"),
        RuleKind::Tool => t!("rules-tool-try"),
    }
}

/// Why `rules::problem` doesn't take `pattern`, in the user's language.
fn problem_words(pattern: &str) -> String {
    if pattern.is_empty() {
        t!("rules-problem-empty")
    } else if pattern.starts_with('-') {
        t!("rules-problem-option")
    } else {
        t!("rules-problem-several")
    }
}

fn action_name(action: RuleAction) -> String {
    match action {
        RuleAction::Allow => t!("rules-allow"),
        RuleAction::Ask => t!("rules-ask"),
        RuleAction::Deny => t!("rules-deny"),
    }
}

fn kind_name(kind: RuleKind) -> String {
    match kind {
        RuleKind::Command => t!("rules-kind-command"),
        RuleKind::Edit => t!("rules-kind-edit"),
        RuleKind::Fetch => t!("rules-kind-fetch"),
        RuleKind::Tool => t!("rules-kind-tool"),
    }
}

fn outcome_name(outcome: Outcome) -> String {
    match outcome {
        Outcome::Refused => t!("rules-refused"),
        Outcome::Asks => t!("rules-asks"),
        Outcome::Runs => t!("rules-runs"),
    }
}

fn level_name(level: HandHolding) -> String {
    match level {
        HandHolding::Supervised => t!("palette-supervised"),
        HandHolding::AutoAcceptEdits => t!("palette-edits"),
        HandHolding::Auto => t!("palette-auto"),
        HandHolding::FullAccess => t!("palette-full"),
    }
}

fn action_tint(action: RuleAction, cx: &App) -> Hsla {
    match action {
        RuleAction::Deny => palette::red(cx),
        RuleAction::Ask => palette::caution(cx),
        RuleAction::Allow => palette::emerald(cx),
    }
}

fn outcome_tint(outcome: Outcome, cx: &App) -> Hsla {
    match outcome {
        Outcome::Refused => palette::red(cx),
        Outcome::Asks => palette::caution(cx),
        Outcome::Runs => palette::emerald(cx),
    }
}

/// The call the tester tries.
pub(crate) fn test_call(kind: RuleKind, text: &str) -> Call {
    match kind {
        RuleKind::Command => Call::command("Bash", text),
        RuleKind::Edit => Call::edit("Write", text),
        RuleKind::Fetch => Call::fetch("WebFetch", text),
        RuleKind::Tool => Call::tool(text),
    }
}

/// Which rule decides what the tester holds, in words: here and on a phone that tries one.
pub(crate) fn decided_by(rule: &PermissionRule, verdict: &rules::Verdict, whole: &str) -> Said {
    let named = rule.named();
    if let Some(why) = &verdict.unreadable {
        return said!("rules-decides-unreadable", rule = named, why = why);
    }
    match verdict.part.as_deref().filter(|p| *p != whole) {
        Some(part) => said!("rules-decides-part", rule = named, part = part),
        None => said!("rules-decides", rule = named),
    }
}

impl SettingsView {
    fn add_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, action) = (self.rules.kind, self.rules.action);
        let pattern = self.rules.pattern.read(cx).value().trim().to_string();
        if rules::problem(kind, &pattern).is_some() {
            self.rules.problem = Some(problem_words(&pattern));
            cx.notify();
            return;
        }
        self.workspace.update(cx, |ws, cx| {
            ws.add_permission_rule(PermissionRule::new(kind, pattern, action), cx)
        });
        self.rules
            .pattern
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.rules.problem = None;
        cx.notify();
    }

    /// The Rules, tester and "where rules reach" sections of the page.
    pub(super) fn rules_sections(
        &mut self,
        list: &[PermissionRule],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mono = theme.mono_font_family.clone();
        // In the order they're tried: what's on screen is how it's read.
        let mut order: Vec<usize> = (0..list.len()).collect();
        order.sort_by_key(|&i| {
            RuleAction::ALL
                .iter()
                .position(|a| *a == list[i].action)
                .unwrap_or(0)
        });
        let rows: Vec<AnyElement> = order
            .into_iter()
            .map(|i| {
                let rule = &list[i];
                h_flex()
                    .id(SharedString::from(format!("rule-{i}")))
                    .h(px(40.))
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(44.))
                            .flex_none()
                            .text_size(px(text::BODY))
                            .font_medium()
                            .text_color(action_tint(rule.action, cx))
                            .child(action_name(rule.action)),
                    )
                    .child(
                        div()
                            .w(px(68.))
                            .flex_none()
                            .text_size(px(text::BODY))
                            .text_color(theme.muted_foreground)
                            .child(kind_name(rule.kind)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(mono.clone())
                            .text_size(px(text::LABEL))
                            .child(rule.pattern.clone()),
                    )
                    .child(
                        ui::icon_button(
                            SharedString::from(format!("rule-del-{i}")),
                            IconName::Delete,
                            t!("settings-remove"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.remove_permission_rule(i, cx))
                        })),
                    )
                    .into_any_element()
            })
            .collect();

        let me = cx.entity().downgrade();
        let pick_kind = move |kind: RuleKind, _: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| {
                this.rules.kind = kind;
                cx.notify();
            });
        };
        let me = cx.entity().downgrade();
        let pick_action = move |action: RuleAction, _: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| {
                this.rules.action = action;
                cx.notify();
            });
        };
        let adding = v_flex()
            .pt(px(12.))
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(ui::segmented(
                        "rule-action",
                        RuleAction::ALL
                            .iter()
                            .map(|a| (*a, action_name(*a)))
                            .collect(),
                        self.rules.action,
                        pick_action,
                        cx,
                    ))
                    .child(ui::segmented(
                        "rule-kind",
                        RuleKind::ALL.iter().map(|k| (*k, kind_name(*k))).collect(),
                        self.rules.kind,
                        pick_kind,
                        cx,
                    )),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    // Typed in the monospace the list above shows rules in.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(mono.clone())
                            .child(Input::new(&self.rules.pattern).id("rule-pattern").small()),
                    )
                    .child(
                        Button::new("rule-add")
                            .small()
                            .outline()
                            .label(t!("rules-add"))
                            .on_click(cx.listener(|this, _, window, cx| this.add_rule(window, cx))),
                    ),
            )
            .when_some(self.rules.problem.clone(), |el, problem| {
                el.child(
                    div()
                        .text_size(px(text::BODY))
                        .text_color(palette::failed(cx))
                        .child(problem),
                )
            })
            .into_any_element();

        // The tester.
        let cwd = self.workspace.read(cx).cwd_in(&Scope::Main);
        let tried = self.rules.test.read(cx).value().trim().to_string();
        let call = test_call(self.rules.test_kind, &tried);
        // Trek's own rules too: what agents are held to.
        let held_to = rules::with_built_in(list);
        let verdict = (!tried.is_empty())
            .then(|| rules::decide(&held_to, &call, cwd.as_deref()))
            .flatten();
        let cwd_for_level = cwd.clone().unwrap_or_else(trek_core::paths::home);
        let level_cells: Vec<AnyElement> = HandHolding::ALL
            .into_iter()
            .map(|level| {
                let outcome = Outcome::of(
                    verdict.as_ref(),
                    trek_agents::level_would_ask(&call, &cwd_for_level, level),
                );
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(level_name(level)),
                    )
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_medium()
                            .text_color(outcome_tint(outcome, cx))
                            .child(outcome_name(outcome)),
                    )
                    .into_any_element()
            })
            .collect();
        let parts = (self.rules.test_kind == RuleKind::Command && !tried.is_empty()).then(|| {
            let line = rules::parse_line(&tried);
            let mut said: Vec<String> = line
                .parts
                .iter()
                .filter(|p| !p.transparent)
                .map(|p| t!("rules-quoted", part = p.display()))
                .collect();
            said.dedup();
            (said, line.opaque)
        });
        let result: AnyElement = if tried.is_empty() {
            div()
                .py(px(12.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(t!("rules-test-empty"))
                .into_any_element()
        } else {
            let decided = match &verdict {
                Some(v) => decided_by(&held_to[v.rule], v, &tried).shown().into_owned(),
                None => t!("rules-test-no-rule"),
            };
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(&decided);
            v_flex()
                .py(px(12.))
                .gap(px(8.))
                .child(div().text_size(px(text::BODY)).child(decided))
                .when_some(parts, |el, (said, opaque)| {
                    el.when(said.len() > 1, |el| {
                        el.child(
                            div()
                                .text_size(px(text::BODY))
                                .text_color(theme.muted_foreground)
                                .child(t!("rules-read-as", parts = said.join(", "))),
                        )
                    })
                    .when_some(
                        opaque.filter(|_| verdict.is_none()),
                        |el, why| {
                            el.child(
                                div()
                                    .text_size(px(text::BODY))
                                    .text_color(theme.muted_foreground)
                                    .child(t!("rules-opaque", why = why.said().shown())),
                            )
                        },
                    )
                })
                .child(h_flex().gap(px(12.)).children(level_cells))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .text_color(theme.muted_foreground)
                        .child(if verdict.is_none() {
                            t!("rules-test-direct")
                        } else {
                            t!("rules-test-first")
                        }),
                )
                .into_any_element()
        };
        let me = cx.entity().downgrade();
        let pick_test_kind = move |kind: RuleKind, _: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| {
                this.rules.test_kind = kind;
                cx.notify();
            });
        };
        let tester = v_flex()
            .gap(px(8.))
            .child(h_flex().child(ui::segmented(
                "rule-test-kind",
                RuleKind::ALL.iter().map(|k| (*k, kind_name(*k))).collect(),
                self.rules.test_kind,
                pick_test_kind,
                cx,
            )))
            .child(
                div()
                    .font_family(mono.clone())
                    .child(Input::new(&self.rules.test).id("rule-test").small()),
            )
            .child(result)
            .into_any_element();

        // Where rules reach. Each line was checked against the real agent; see `claude.rs` and
        // `codex.rs` on how.
        let reach = |agent: String, what: String| {
            h_flex()
                .py(px(8.))
                .gap(px(12.))
                .items_start()
                .child(
                    div()
                        .w(px(110.))
                        .flex_none()
                        .text_size(px(text::BODY))
                        .child(agent),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::BODY))
                        .line_height(relative(1.5))
                        .text_color(theme.muted_foreground)
                        .child(what),
                )
                .into_any_element()
        };
        let mut out = vec![
            Self::heading(&t!("rules-title"), cx),
            Self::note(&t!("rules-note"), cx),
        ];
        if rows.is_empty() {
            out.push(
                div()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!("rules-none"))
                    .into_any_element(),
            );
        } else {
            out.push(ui::group(rows, cx));
        }
        out.push(adding);
        out.push(
            div()
                .pt(px(12.))
                .max_w(px(560.))
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                .text_color(theme.muted_foreground)
                .child(t!("rules-reading"))
                .into_any_element(),
        );
        out.push(Self::heading(&t!("rules-test"), cx));
        out.push(tester);
        out.push(Self::heading(&t!("rules-reach"), cx));
        out.push(ui::group(
            vec![
                reach("Direct".into(), t!("rules-reach-direct")),
                reach("Claude Code".into(), t!("rules-reach-claude")),
                reach("Codex".into(), t!("rules-reach-codex")),
                reach(t!("rules-reach-acp-agents"), t!("rules-reach-acp")),
            ],
            cx,
        ));
        out.push(
            div()
                .pt(px(12.))
                .max_w(px(560.))
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                .text_color(theme.muted_foreground)
                .child(t!("rules-limits"))
                .into_any_element(),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    // By name: `gpui_kit::*` brings a `test` of its own.
    use super::{decided_by, test_call};
    use trek_core::permission_rules::{self as rules, Call, PermissionRule, RuleAction, RuleKind};

    #[test]
    fn the_tester_says_which_rule_and_why() {
        let rule = PermissionRule::new(RuleKind::Command, "rm", RuleAction::Deny);
        let list = [rule.clone()];
        let on = |line: &str| {
            let v = rules::decide(&list, &Call::command("Bash", line), None).unwrap();
            decided_by(&rule, &v, line)
        };
        assert_eq!(on("rm x"), "Deny command “rm” decides.");
        assert_eq!(
            on("echo y; rm x"),
            "Deny command “rm” decides, because this line runs “rm x”."
        );
        assert!(on("echo 'x").contains("A quote never closes. That counts as matching."));
    }

    #[test]
    fn the_tester_tries_the_kind_that_is_picked() {
        assert_eq!(test_call(RuleKind::Command, "ls").kind, RuleKind::Command);
        assert_eq!(test_call(RuleKind::Edit, "a").kind, RuleKind::Edit);
        assert_eq!(test_call(RuleKind::Fetch, "a").kind, RuleKind::Fetch);
        let tool = test_call(RuleKind::Tool, "mcp__x__y");
        assert_eq!(
            (tool.kind, tool.tool.as_str()),
            (RuleKind::Tool, "mcp__x__y")
        );
    }
}
