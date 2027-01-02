//! The hand-built settings pages: General, Appearance, Notifications, Shortcuts, Models' API keys,
//! Permissions, Updates and About. The rest live in settings_view.rs.

use super::connections::Tone;
use super::{ModelTitle, SavedKey, SettingsView};
use crate::palette;
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::ui::Tip as _;
use crate::workspace::{Route, SettingsPage, SettingsSection, UpdateAction};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
    WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::catalog::DIRECT_PROVIDERS;
use trek_core::settings::{
    Channel, FollowUp, NotifyMode, OnUsageLimit, OpenLinks, OtherThreads, RunIn, Settings,
    ThemeChoice, secrets,
};
use trek_core::{AgentId, Effort, HandHolding};
use trek_i18n::{Said, t};

fn channel_name(channel: Channel) -> String {
    match channel {
        Channel::Stable => t!("settings-updates-stable"),
        Channel::Beta => t!("settings-updates-beta"),
        Channel::Nightly => t!("settings-updates-nightly"),
    }
}

impl SettingsView {
    /// The sites the user allowed every page an agent writes ("Always allow" on a page's card,
    /// "Always from this site" on a video), each with a button that forgets it. Nothing while
    /// there are none.
    fn artifact_sites(&self, s: &Settings, cx: &App) -> Option<AnyElement> {
        let hosts = trek_core::artifact::net::clean_hosts(&s.general.artifact_hosts);
        if hosts.is_empty() {
            return None;
        }
        let forget = self.setter::<String>(|s, host| {
            s.general
                .artifact_hosts
                .retain(|h| !h.eq_ignore_ascii_case(&host))
        });
        let list = v_flex()
            .mt(px(4.))
            .gap(px(6.))
            .children(hosts.into_iter().enumerate().map(|(i, host)| {
                let (forget, gone) = (forget.clone(), host.clone());
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(text::BODY))
                            .child(host),
                    )
                    .child(
                        Button::new(SharedString::from(format!("artifact-site-remove-{i}")))
                            .small()
                            .outline()
                            .label(t!("settings-remove"))
                            .on_click(move |_, window, cx| forget(gone.clone(), window, cx)),
                    )
            }));
        Some(Self::row_with(
            t!("settings-general-artifact-sites"),
            t!("settings-general-artifact-sites-note"),
            Some(list.into_any_element()),
            div(),
            cx,
        ))
    }
}

/// A compact dropdown button that shows the current choice.
fn picker<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    leading: Option<AnyElement>,
    current_label: impl Into<SharedString>,
    options: Vec<(T, String)>,
    current: Option<T>,
    on_pick: impl Fn(T, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    Button::new(id)
        .small()
        .outline()
        .child(
            h_flex()
                .gap(px(6.))
                .max_w(px(220.))
                .children(leading)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(text::BODY))
                        .child(current_label.into()),
                )
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(px(12.))
                        .text_color(theme.muted_foreground),
                ),
        )
        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
            menu = menu.min_w(px(200.)).max_h(px(340.)).scrollable(true);
            for (value, label) in options.clone() {
                let on_pick = on_pick.clone();
                let checked = current.as_ref() == Some(&value);
                menu = menu.item(
                    PopupMenuItem::new(label)
                        .checked(checked)
                        .on_click(move |_, _, cx| on_pick(value.clone(), cx)),
                );
            }
            menu
        })
        .into_any_element()
}

/// A key, e.g. ⌘ or N.
pub(super) fn key(label: &str, cx: &App) -> AnyElement {
    div()
        .text_size(px(text::BODY))
        .text_color(cx.theme().foreground)
        .child(label.to_string())
        .into_any_element()
}

/// A hand-holding level's name.
pub(crate) fn level_name(level: HandHolding) -> String {
    match level {
        HandHolding::Supervised => t!("palette-supervised"),
        HandHolding::AutoAcceptEdits => t!("palette-edits"),
        HandHolding::Auto => t!("palette-auto"),
        HandHolding::FullAccess => t!("palette-full"),
    }
}

/// What a hand-holding level does, in a line.
pub(crate) fn level_note(level: HandHolding) -> String {
    match level {
        HandHolding::Supervised => t!("level-supervised"),
        HandHolding::AutoAcceptEdits => t!("level-edits"),
        HandHolding::Auto => t!("level-auto"),
        HandHolding::FullAccess => t!("level-full"),
    }
}

/// How a session of the desktop's takes snapshots, in a sentence.
fn desktop_snapshots_note(session: crate::screenclip::desktop::Session) -> String {
    if session.portal {
        t!("settings-snapshots-portal")
    } else if session.x11 {
        t!("settings-snapshots-x11")
    } else {
        t!("composer-snapshot-impossible")
    }
}

/// The heading over the skills from `source`.
fn skill_source_name(source: &trek_core::skills::SkillSource) -> String {
    use trek_core::skills::SkillSource;
    match source {
        SkillSource::ClaudeCode => "Claude Code".into(),
        SkillSource::Codex => "Codex".into(),
        SkillSource::Shared => t!("settings-skills-shared"),
        SkillSource::Project => t!("settings-skills-project"),
        SkillSource::Synced => t!("settings-skills-synced"),
        SkillSource::CodexSystem => t!("settings-skills-codex"),
        SkillSource::Plugin(plugin) => t!("settings-skills-plugin", plugin = plugin),
        SkillSource::Trek => t!("settings-skills-trek"),
    }
}

/// What a suggested skill does.
fn suggestion_note(s: &trek_core::skills::Suggestion) -> String {
    match s.name {
        "anatomy" => t!("settings-skills-anatomy"),
        _ => s.description.to_string(),
    }
}

/// The name of one of `ui::PROJECT_ICONS`, by its key.
fn project_icon_name(key: &str) -> String {
    match key {
        "rocket" => t!("settings-icon-rocket"),
        "star" => t!("settings-icon-star"),
        "heart" => t!("settings-icon-heart"),
        "flame" => t!("settings-icon-flame"),
        "zap" => t!("settings-icon-zap"),
        "leaf" => t!("settings-icon-leaf"),
        "mountain" => t!("settings-icon-mountain"),
        "tent" => t!("settings-icon-tent"),
        "compass" => t!("settings-icon-compass"),
        "map" => t!("settings-icon-map"),
        "globe" => t!("settings-icon-globe"),
        "cloud" => t!("settings-icon-cloud"),
        "sun" => t!("settings-icon-sun"),
        "moon" => t!("settings-icon-moon"),
        "code" => t!("settings-icon-code"),
        "terminal" => t!("settings-icon-terminal"),
        "database" => t!("settings-icon-database"),
        "server" => t!("settings-icon-server"),
        "smartphone" => t!("settings-icon-smartphone"),
        "gamepad" => t!("settings-icon-gamepad"),
        "music" => t!("settings-icon-music"),
        "camera" => t!("settings-icon-camera"),
        "book" => t!("settings-icon-book"),
        "box" => t!("settings-icon-box"),
        "package" => t!("settings-icon-package"),
        "bug" => t!("settings-icon-bug"),
        "flask" => t!("settings-icon-flask"),
        "brain" => t!("settings-icon-brain"),
        "lightbulb" => t!("settings-icon-lightbulb"),
        "hammer" => t!("settings-icon-hammer"),
        "wrench" => t!("settings-icon-wrench"),
        "shield" => t!("settings-icon-shield"),
        "key" => t!("settings-icon-key"),
        other => other.to_string(),
    }
}

/// One of `ui::PROJECT_COLORS` in the user's language, by its name there.
fn project_color_name(name: &str) -> String {
    match name {
        "Green" => t!("settings-color-green"),
        "Teal" => t!("settings-color-teal"),
        "Sky" => t!("settings-color-sky"),
        "Blue" => t!("settings-color-blue"),
        "Violet" => t!("settings-color-violet"),
        "Magenta" => t!("settings-color-magenta"),
        "Rose" => t!("settings-color-rose"),
        other => other.to_string(),
    }
}

fn effort_label(e: Effort) -> String {
    match e {
        Effort::Off => t!("effort-off"),
        Effort::Minimal => t!("effort-minimal"),
        Effort::Low => t!("effort-low"),
        Effort::Medium => t!("effort-medium"),
        Effort::High => t!("effort-high"),
        Effort::XHigh => t!("effort-xhigh"),
        Effort::Max => t!("effort-max"),
    }
}

impl SettingsView {
    /// General's first row: the language Trek's words are in. Same as system, or each language in
    /// its own name. Shown once there's a language besides English to choose.
    fn language_row(&self, s: &Settings, cx: &App) -> Option<AnyElement> {
        if !crate::i18n::offered() {
            return None;
        }
        let listed = crate::i18n::listed();
        let chosen = s
            .general
            .language
            .as_deref()
            .and_then(crate::i18n::by_code)
            .filter(|l| listed.contains(l));
        let system = crate::i18n::from_system(crate::i18n::system_languages());
        let mut options: Vec<(Option<String>, String)> = vec![(
            None,
            t!(
                "settings-general-language-system-is",
                language = system.name
            ),
        )];
        options.extend(
            listed
                .iter()
                .map(|l| (Some(l.code.to_string()), l.name.to_string())),
        );
        let w = self.workspace.clone();
        let control = picker(
            "language",
            None,
            match chosen {
                Some(l) => l.name.to_string(),
                None => t!("settings-general-language-system"),
            },
            options,
            Some(chosen.map(|l| l.code.to_string())),
            move |choice: Option<String>, cx| {
                w.update(cx, |ws, cx| {
                    ws.settings.general.language = choice;
                    ws.save_settings(cx);
                })
            },
            cx,
        );
        Some(Self::row(
            t!("settings-general-language"),
            t!("settings-general-language-note"),
            control,
            cx,
        ))
    }

    /// The Usage card's providers: automatic, or up to three picked (a fourth is offered
    /// disabled until one is unchecked).
    fn usage_shown_picker(&self, cx: &App) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let shown = ws.usage_shown();
        let names = shown
            .iter()
            .map(AgentId::display_name)
            .collect::<Vec<_>>()
            .join(", ");
        let label = match (ws.usage_picked(), names.is_empty()) {
            (false, true) => t!("settings-general-usage-automatic"),
            (false, false) => t!("settings-general-usage-automatic-with", names = &names),
            (true, true) => t!("settings-general-usage-none"),
            (true, false) => names,
        };
        let workspace = self.workspace.clone();
        Button::new("usage-shown")
            .small()
            .outline()
            .child(
                h_flex()
                    .gap(px(6.))
                    .max_w(px(260.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::BODY))
                            .child(label),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(px(12.))
                            .text_color(theme.muted_foreground),
                    ),
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, cx| {
                // Read as the menu opens: what's shown may have changed since the button drew.
                let ws = workspace.read(cx);
                let shown = ws.usage_shown();
                let full = shown.len() >= trek_core::settings::USAGE_SHOWN_MAX;
                let w = workspace.clone();
                menu = menu
                    .min_w(px(220.))
                    .max_h(px(360.))
                    .scrollable(true)
                    .label(if full {
                        t!("settings-general-usage-up-to-three-full")
                    } else {
                        t!("settings-general-usage-up-to-three")
                    })
                    .item(
                        PopupMenuItem::new(t!("settings-general-usage-automatic"))
                            .checked(!ws.usage_picked())
                            .on_click(move |_, _, cx| {
                                w.update(cx, |ws, cx| ws.show_usage_automatically(cx))
                            }),
                    )
                    .separator();
                for agent in ws.usage_providers() {
                    let on = shown.contains(&agent);
                    let w = workspace.clone();
                    menu = menu.item(
                        PopupMenuItem::new(agent.display_name())
                            .checked(on)
                            .disabled(full && !on)
                            .on_click(move |_, _, cx| {
                                w.update(cx, |ws, cx| {
                                    ws.toggle_usage_shown(&agent, cx);
                                })
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    /// The language dictation listens for. Whisper (Windows and Linux) works it out unless one is
    /// chosen; Apple's and Windows' own recognizers take one language, the system's unless another
    /// is chosen, and only what they know is listed.
    fn dictation_language_row(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::dictate::{Recognizer, tongues};
        let recognizer = crate::dictate::recognizer()?;
        let known = if recognizer == Recognizer::Whisper {
            tongues::ALL.to_vec()
        } else {
            self.probe(
                |this| &mut this.dictation_languages,
                crate::dictate::languages,
                cx,
            );
            self.dictation_languages.value.clone().unwrap_or_default()
        };
        let system = crate::i18n::system_languages();
        let (unchosen, first, note) = match recognizer {
            Recognizer::Whisper => (
                t!("settings-general-dictation-detect"),
                t!("settings-general-dictation-detect"),
                t!("settings-general-dictation-language-note"),
            ),
            Recognizer::Apple => (
                t!("settings-general-language-system"),
                match system.first().and_then(|tag| tongues::by_tag(tag)) {
                    Some(own) => t!("settings-general-language-system-is", language = own.name),
                    None => t!("settings-general-language-system"),
                },
                t!("settings-general-dictation-language-note-apple"),
            ),
            // Windows' speech language is a setting of its own, not always its display language.
            Recognizer::Windows => (
                t!("settings-general-language-system"),
                t!("settings-general-language-system"),
                t!("settings-general-dictation-language-note-windows"),
            ),
        };
        let general = &self.workspace.read(cx).settings.general;
        let chosen = general
            .dictation_language
            .as_deref()
            .and_then(tongues::by_tag);
        let mut options: Vec<(Option<String>, String)> = vec![(None, first)];
        options.extend(
            tongues::listed(known, &system)
                .into_iter()
                .map(|t| (Some(t.code.to_string()), t.name.to_string())),
        );
        let w = self.workspace.clone();
        let control = picker(
            "dictation-language",
            None,
            chosen.map_or(unchosen, |t| t.name.to_string()),
            options,
            Some(chosen.map(|t| t.code.to_string())),
            move |choice: Option<String>, cx| {
                w.update(cx, |ws, cx| {
                    ws.settings.general.dictation_language = choice;
                    ws.save_settings(cx);
                })
            },
            cx,
        );
        Some(Self::row(
            t!("settings-general-dictation-language"),
            note,
            control,
            cx,
        ))
    }

    /// Where dictation runs a speech model of its own (Windows and Linux, on the computer): which
    /// one, whether it's downloaded, and a way to remove it (the mic downloads it again when it's
    /// next used).
    fn dictation_row(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = crate::dictate::model()?;
        let size = format!("{} MB", crate::dictate::megabytes(model.bytes, false));
        let downloading = crate::dictate::getting_ready();
        let description = match downloading {
            Some(progress) => t!(
                "settings-general-dictation-downloading-note",
                model = model.name.shown(),
                progress = progress.said().shown()
            ),
            None if model.on_disk => t!(
                "settings-general-dictation-on-disk-note",
                model = model.name.shown(),
                size = &size
            ),
            None => t!(
                "settings-general-dictation-not-downloaded-note",
                model = model.name.shown(),
                size = &size
            ),
        };
        let control = if model.on_disk && downloading.is_none() {
            Button::new("dictation-model-remove")
                .small()
                .outline()
                .label(t!("settings-remove"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Err(message) = crate::dictate::remove_model() {
                        this.workspace.update(cx, |_, cx| {
                            cx.emit(crate::workspace::WorkspaceEvent::Toast {
                                message: message.shown().into_owned(),
                                undo: None,
                            })
                        });
                    }
                    cx.notify();
                }))
                .into_any_element()
        } else {
            div()
                .id("dictation-model-state")
                .text_size(to_rems(text::META))
                .text_color(cx.theme().muted_foreground)
                .child(if downloading.is_some() {
                    t!("settings-general-dictation-downloading")
                } else {
                    t!("settings-general-dictation-not-downloaded")
                })
                .into_any_element()
        };
        Some(Self::row(
            t!("settings-general-dictation"),
            description,
            control,
            cx,
        ))
    }

    /// General › Composer: the prediction after the caret. What it does, which model on this
    /// computer writes it, and with none that can, why it's off.
    fn prediction_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use crate::workspace::predicting::Source;
        let ws = self.workspace.read(cx);
        // What the switch is about, on or off. Its words name it, and turning it on is a yes to
        // that alone (`Workspace::set_predictions`).
        let source = ws.prediction_offer();
        let on = ws.predictions_on();
        // The textarea's own next-word key takes it too: ⌥→ on a Mac, Ctrl+→ elsewhere (not the
        // Alt that a Mac's ⌥ is written as there).
        let word = if crate::keys::is_mac() {
            crate::keys::localize("⌥→").into_owned()
        } else {
            "Ctrl+→".to_string()
        };
        let what = t!("settings-general-predict-what", word = &word);
        let whose = match &source {
            Some(Source::OnDevice) => t!("settings-general-predict-on-device"),
            Some(Source::Local {
                name,
                model,
                here: true,
                ..
            }) => t!(
                "settings-general-predict-local",
                model = model,
                server = name
            ),
            // A server somewhere else: the words say where the text goes, by its address.
            Some(Source::Local {
                name, model, url, ..
            }) => {
                let at = source
                    .as_ref()
                    .and_then(Source::elsewhere)
                    .unwrap_or_else(|| url.clone());
                t!(
                    "settings-general-predict-remote",
                    model = model,
                    server = name,
                    at = &at
                )
            }
            None => t!(
                "settings-general-predict-none",
                why = ws.predictions_off_because().unwrap_or_default()
            ),
        };
        // Several models to write it: which one, beside the switch.
        let models = match &source {
            Some(Source::Local { .. }) => ws.prediction_models(),
            _ => Vec::new(),
        };
        let chosen = source.as_ref().and_then(Source::key);
        let w = self.workspace.clone();
        let model_picker = (models.len() > 1).then(|| {
            picker(
                "predict-model",
                None,
                match &source {
                    Some(Source::Local { model, .. }) => model.clone(),
                    _ => String::new(),
                },
                models
                    .iter()
                    .filter_map(|m| match m {
                        Source::Local { model, name, .. } => {
                            Some((m.key()?, format!("{model} · {name}")))
                        }
                        Source::OnDevice => None,
                    })
                    .collect(),
                Some(chosen.clone().unwrap_or_default()),
                move |key: String, cx| w.update(cx, |ws, cx| ws.choose_prediction_model(&key, cx)),
                cx,
            )
        });
        let w = self.workspace.clone();
        let switch = Switch::new("predict-next")
            .checked(on)
            .disabled(source.is_none())
            .on_click(move |on: &bool, _, cx| w.update(cx, |ws, cx| ws.set_predictions(*on, cx)));
        Self::row(
            t!("settings-general-predict"),
            format!("{what} {whose}"),
            h_flex().gap_2().children(model_picker).child(switch),
            cx,
        )
    }

    pub(super) fn general_page(&mut self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.read(cx);
        let agents = ws.offered_agents();
        let current = ws.shown_agent(&AgentId::from_key(&s.general.default_agent));
        // With the one set, which may be an older one the list leaves out.
        let models = ws.models_with(&current, s.general.default_model.as_deref());
        let model_id = s
            .general
            .default_model
            .clone()
            .filter(|m| models.iter().any(|i| crate::composer::same_model(m, &i.id)));
        let model_label = model_id
            .as_ref()
            .and_then(|m| {
                models
                    .iter()
                    .find(|i| crate::composer::same_model(m, &i.id))
            })
            .map(|m| m.name.clone())
            .unwrap_or_else(|| t!("settings-general-model-default"));
        let efforts: Vec<Effort> = {
            // What OpenCode starts on isn't the first it lists.
            let default = match current == AgentId::OpenCode {
                true => ws.default_model_for(&current),
                false => models.first().cloned(),
            };
            let info = model_id
                .as_ref()
                .and_then(|m| {
                    models
                        .iter()
                        .find(|i| crate::composer::same_model(m, &i.id))
                })
                .or(default.as_ref());
            match info.map(|i| i.efforts.clone()).filter(|e| !e.is_empty()) {
                Some(e) => e,
                None => vec![
                    Effort::Low,
                    Effort::Medium,
                    Effort::High,
                    Effort::XHigh,
                    Effort::Max,
                ],
            }
        };
        let w = self.workspace.clone();
        let last_selected = s.general.last_selected;
        // `None`: the last selected in the composer.
        let mut agent_options: Vec<(Option<AgentId>, String)> =
            vec![(None, t!("settings-general-agent-last"))];
        agent_options.extend(agents.iter().map(|a| (Some(a.clone()), a.display_name())));
        let agent_picker = picker(
            "def-agent",
            (!last_selected).then(|| ui::agent_logo(&current, px(14.), cx)),
            if last_selected {
                t!("settings-general-agent-last")
            } else {
                current.display_name()
            },
            agent_options,
            Some((!last_selected).then(|| current.clone())),
            move |a: Option<AgentId>, cx| {
                w.update(cx, |ws, cx| {
                    let Some(a) = a else {
                        ws.settings.general.last_selected = true;
                        return ws.save_settings(cx);
                    };
                    ws.settings.general.fix_default();
                    ws.settings.general.default_agent = a.key();
                    ws.settings.general.default_model = None;
                    if matches!(ws.route, Route::Draft { .. }) {
                        ws.draft_prefs.agent = a;
                        ws.draft_prefs.model = None;
                    }
                    ws.save_settings(cx);
                })
            },
            cx,
        );
        let w = self.workspace.clone();
        let mut model_options: Vec<(Option<String>, String)> =
            vec![(None, t!("settings-general-model-default"))];
        model_options.extend(models.iter().map(|m| (Some(m.id.clone()), m.name.clone())));
        let model_picker = picker(
            "def-model",
            None,
            model_label,
            model_options,
            Some(model_id.clone()),
            move |m: Option<String>, cx| {
                w.update(cx, |ws, cx| {
                    if let Some(m) = &m {
                        let agent = AgentId::from_key(&ws.settings.general.default_agent);
                        ws.chose_model(&agent, m, cx);
                    }
                    ws.settings.general.default_model = m.clone();
                    if matches!(ws.route, Route::Draft { .. }) {
                        ws.draft_prefs.model = m;
                    }
                    ws.save_settings(cx);
                })
            },
            cx,
        );
        let w = self.workspace.clone();
        let effort_picker = picker(
            "def-effort",
            None,
            effort_label(s.general.default_effort),
            efforts.iter().map(|e| (*e, effort_label(*e))).collect(),
            Some(s.general.default_effort),
            move |e: Effort, cx| {
                w.update(cx, |ws, cx| {
                    ws.settings.general.default_effort = e;
                    if matches!(ws.route, Route::Draft { .. }) {
                        ws.draft_prefs.effort = e;
                    }
                    ws.save_settings(cx);
                })
            },
            cx,
        );

        // With "Last selected", the model and effort come from the composer with the agent.
        let fixed = if last_selected {
            vec![]
        } else {
            vec![
                Self::row(
                    t!("settings-general-model"),
                    t!("settings-general-model-note"),
                    model_picker,
                    cx,
                ),
                Self::row(
                    t!("settings-general-effort"),
                    t!("settings-general-effort-note"),
                    effort_picker,
                    cx,
                ),
            ]
        };
        let language_row = self.language_row(s, cx);

        vec![
            ui::group(
                language_row
                    .into_iter()
                    .chain(std::iter::once(Self::row(
                        t!("settings-general-agent"),
                        if last_selected {
                            t!("settings-general-agent-last-note")
                        } else {
                            t!("settings-general-agent-note")
                        },
                        agent_picker,
                        cx,
                    )))
                    .chain(fixed)
                    .chain(vec![
                        Self::row(
                            t!("settings-general-recap"),
                            t!("settings-general-recap-note"),
                            self.switch("ask-recap", s.general.ask_recap, |s, v| {
                                s.general.ask_recap = v
                            }),
                            cx,
                        ),
                        Self::row(
                            t!("settings-general-artifacts"),
                            t!("settings-general-artifacts-note"),
                            self.switch(
                                "interactive-artifacts",
                                s.general.interactive_artifacts,
                                |s, v| s.general.interactive_artifacts = v,
                            ),
                            cx,
                        ),
                    ])
                    .chain(self.artifact_sites(s, cx))
                    .collect(),
                cx,
            ),
            Self::heading(&t!("settings-general-composer"), cx),
            ui::group(
                vec![
                    Self::row(
                        t!("settings-general-send-with"),
                        crate::keys::shared(&if s.general.send_with_cmd_enter {
                            t!("settings-general-send-with-command") // keys::shared
                        } else {
                            t!("settings-general-send-with-return") // keys::shared
                        }),
                        ui::segmented(
                            "send-key",
                            // Windows has no Command key: its second key is Ctrl.
                            if crate::keys::is_mac() {
                                vec![
                                    (false, t!("settings-general-send-return")), // keys::is_mac picks this branch
                                    (true, t!("settings-general-send-command")), // keys::is_mac picks this branch
                                ]
                            } else {
                                vec![
                                    (false, t!("settings-general-send-enter")),
                                    (true, t!("settings-general-send-ctrl-enter")),
                                ]
                            },
                            s.general.send_with_cmd_enter,
                            self.setter(|s, v| s.general.send_with_cmd_enter = v),
                            cx,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-follow-up"),
                        crate::keys::shared(&t!("settings-general-follow-up-note")),
                        ui::segmented(
                            "follow-up",
                            vec![
                                (FollowUp::Steer, t!("settings-general-steer")),
                                (FollowUp::Queue, t!("settings-general-queue")),
                            ],
                            s.general.follow_up,
                            self.setter(|s, v| s.general.follow_up = v),
                            cx,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-voice-send"),
                        t!("settings-general-voice-send-note"),
                        self.switch("voice-send", s.general.voice_send, |s, v| {
                            s.general.voice_send = v
                        }),
                        cx,
                    ),
                ]
                .into_iter()
                .chain(self.dictation_language_row(cx))
                .chain(self.dictation_row(cx))
                .chain([
                    self.prediction_row(cx),
                    Self::row(
                        t!("settings-general-compact"),
                        t!("settings-general-compact-note"),
                        ui::segmented(
                            "compact-claude-at",
                            vec![
                                (0u64, t!("settings-off")),
                                (200_000, "200K".into()),
                                (400_000, "400K".into()),
                                (600_000, "600K".into()),
                                (800_000, "800K".into()),
                            ],
                            s.general.compact_claude_at,
                            self.setter(|s, v| s.general.compact_claude_at = v),
                            cx,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-usage-limit"),
                        match s.general.on_usage_limit {
                            OnUsageLimit::Ask => t!("settings-general-usage-limit-ask"),
                            OnUsageLimit::Resume => t!("settings-general-usage-limit-resume"),
                        },
                        ui::segmented(
                            "on-usage-limit",
                            vec![
                                (
                                    OnUsageLimit::Ask,
                                    t!("settings-general-usage-limit-ask-option"),
                                ),
                                (
                                    OnUsageLimit::Resume,
                                    t!("settings-general-usage-limit-resume-option"),
                                ),
                            ],
                            s.general.on_usage_limit,
                            self.setter(|s, v| s.general.on_usage_limit = v),
                            cx,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-wrap-up"),
                        t!("settings-general-wrap-up-note"),
                        self.switch(
                            "wrap-up-near-limit",
                            s.general.wrap_up_near_limit,
                            |s, v| s.general.wrap_up_near_limit = v,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-resume"),
                        t!("settings-general-resume-note"),
                        self.switch(
                            "resume-interrupted",
                            s.general.resume_interrupted,
                            |s, v| s.general.resume_interrupted = v,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-resume-message"),
                        t!("settings-general-resume-message-note"),
                        div().w(px(220.)).child(
                            Input::new(&self.resume_message)
                                .id("resume-message")
                                .small(),
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-usage-card"),
                        t!("settings-general-usage-card-note"),
                        self.usage_shown_picker(cx),
                        cx,
                    ),
                ])
                .collect(),
                cx,
            ),
            Self::heading(&t!("settings-general-inbox"), cx),
            ui::group(
                vec![
                    Self::row(
                        t!("settings-general-auto-title"),
                        t!("settings-general-auto-title-note"),
                        self.switch("auto-title", s.general.auto_title, |s, v| {
                            s.general.auto_title = v
                        }),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-settle"),
                        t!("settings-general-settle-note"),
                        ui::segmented(
                            "auto-settle",
                            vec![
                                (0, t!("settings-general-settle-never")),
                                (1, t!("settings-general-settle-days", days = 1)),
                                (3, t!("settings-general-settle-days", days = 3)),
                                (7, t!("settings-general-settle-week")),
                            ],
                            s.inbox.auto_settle_days,
                            self.setter(|s, v| s.inbox.auto_settle_days = v),
                            cx,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-general-settle-on-merge"),
                        t!("settings-general-settle-on-merge-note"),
                        self.switch("settle-on-merge", s.inbox.auto_settle_on_merge, |s, v| {
                            s.inbox.auto_settle_on_merge = v
                        }),
                        cx,
                    ),
                ],
                cx,
            ),
            Self::heading(&t!("settings-general-terminal"), cx),
            ui::group(
                vec![Self::row(
                    t!("settings-general-open-links"),
                    match s.terminal.open_links {
                        OpenLinks::Ask => {
                            crate::keys::shared(&t!("settings-general-open-links-ask"))
                        }
                        OpenLinks::BuiltIn => {
                            crate::keys::shared(&t!("settings-general-open-links-built-in"))
                        }
                        OpenLinks::Default => {
                            crate::keys::shared(&t!("settings-general-open-links-default"))
                        }
                    },
                    ui::segmented(
                        "terminal-open-links",
                        vec![
                            (OpenLinks::Ask, t!("settings-general-open-links-ask-option")),
                            (
                                OpenLinks::BuiltIn,
                                t!("settings-general-open-links-built-in-option"),
                            ),
                            (
                                OpenLinks::Default,
                                t!("settings-general-open-links-default-option"),
                            ),
                        ],
                        s.terminal.open_links,
                        self.setter(|s, v| s.terminal.open_links = v),
                        cx,
                    ),
                    cx,
                )],
                cx,
            ),
            Self::heading(&t!("settings-general-system"), cx),
            ui::group(
                [
                    Some(Self::row(
                        t!("settings-general-keep-awake"),
                        t!("settings-general-keep-awake-note"),
                        self.switch(
                            "prevent-sleep",
                            s.general.prevent_sleep_while_running,
                            |s, v| s.general.prevent_sleep_while_running = v,
                        ),
                        cx,
                    )),
                    // Where closing the window would end Trek: stay in the tray instead, which
                    // needs the tray icon to come back through.
                    crate::words::words().stay_in_tray.map(|_| {
                        let note = t!("settings-general-stay-in-tray-note");
                        let note = if s.notifications.menu_bar_icon {
                            note
                        } else {
                            format!("{note} {}", t!("settings-general-stay-in-tray-needs-icon"))
                        };
                        Self::row(
                            t!("settings-general-stay-in-tray"),
                            note,
                            self.switch("stay-in-tray", s.general.stay_in_tray, |s, v| {
                                s.general.stay_in_tray = v
                            }),
                            cx,
                        )
                    }),
                    Some(Self::row(
                        t!("settings-general-setup"),
                        t!("settings-general-setup-note"),
                        Button::new("show-setup")
                            .small()
                            .outline()
                            .label(t!("settings-general-setup-again"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.open_settings(SettingsPage::GetSetUp, cx)
                                })
                            })),
                        cx,
                    )),
                    Some(Self::row(
                        t!("settings-general-delete-all"),
                        t!("settings-general-delete-all-note"),
                        Button::new("delete-all-data")
                            .small()
                            .outline()
                            .destructive()
                            .label(t!("settings-general-delete-all-button"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                crate::wipe::confirm(this.workspace.clone(), window, cx)
                            })),
                        cx,
                    )),
                ]
                .into_iter()
                .flatten()
                .collect(),
                cx,
            ),
        ]
    }

    /// Three small window previews instead of a word list.
    /// The Dock icon: the bundle's own (Night), or one of its alternatives.
    fn app_icon_tiles(
        &self,
        current: trek_core::settings::AppIcon,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use trek_core::settings::AppIcon;
        let theme = cx.theme().clone();
        let set = self.setter(|s, v| s.appearance.app_icon = v);
        h_flex()
            .gap(px(16.))
            .children(
                // The signpost on navy, on lavender, and in glass at dusk. The ids keep the
                // names the settings file stores (`paper` was a cream tile once).
                [
                    (AppIcon::Night, "Night", t!("settings-app-icon-night")),
                    (AppIcon::Paper, "Paper", t!("settings-app-icon-lavender")),
                    (AppIcon::Glass, "Glass", t!("settings-app-icon-glass")),
                ]
                .into_iter()
                .map(|(choice, key, label)| {
                    let selected = choice == current;
                    let set = set.clone();
                    v_flex()
                        .id(SharedString::from(format!("app-icon-{key}")))
                        .test_support()
                        .items_center()
                        .gap(px(6.))
                        .cursor_pointer()
                        .child(
                            div()
                                .p(px(4.))
                                // scale: ok, a ring round the app icon's own corners
                                .rounded(px(crate::fluent::control(18.)))
                                .border_1()
                                .border_color(if selected {
                                    theme.foreground.opacity(0.9)
                                } else {
                                    gpui_kit::transparent_black()
                                })
                                .child(img(crate::system::app_icon_image(choice)).size(px(72.))),
                        )
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .text_color(if selected {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground
                                })
                                .child(label),
                        )
                        .on_click(move |_, window, cx| set(choice, window, cx))
                }),
            )
            .into_any_element()
    }

    fn theme_tiles(&self, current: ThemeChoice, cx: &mut Context<Self>) -> AnyElement {
        theme_tiles(current, self.setter(|s, v| s.appearance.theme = v), cx)
    }

    pub(super) fn appearance_page(
        &mut self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let glass = s.appearance.glass;
        let covered = crate::backgrounds::placement(&s.appearance)
            == trek_core::settings::BackgroundPlacement::Everywhere
            && s.appearance.background.is_some();
        let mut page = vec![
            // Trek themes: a whole look each (`themes`); then the light or dark it's shown in.
            crate::themes::gallery(&self.workspace, cx),
            Self::heading(&t!("settings-appearance-mode"), cx),
            self.theme_tiles(s.appearance.theme, cx),
            Self::heading(&t!("settings-app-icon"), cx),
            Self::note(&t!("platform-app-icon-note"), cx),
            self.app_icon_tiles(s.appearance.app_icon, cx),
        ];

        page.extend([
            Self::heading(&t!("settings-material"), cx),
            ui::group(
                vec![
                    Self::row(
                        t!("settings-glass"),
                        if covered {
                            t!("settings-glass-covered")
                        } else {
                            t!("platform-glass-note")
                        },
                        self.switch("glass", glass, |s, v| s.appearance.glass = v),
                        cx,
                    ),
                    Self::row(
                        t!("settings-glass-frost"),
                        t!("settings-glass-frost-note"),
                        h_flex()
                            .id("glass-frost")
                            .test_support()
                            .w(px(280.))
                            .gap(px(8.))
                            .when(!glass, |el| el.opacity(0.45))
                            .child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(t!("settings-glass-clear")),
                            )
                            .child(
                                div().flex_1().child(
                                    gpui_kit::component::slider::Slider::new(&self.glass_slider)
                                        .disabled(!glass),
                                ),
                            )
                            .child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(t!("settings-glass-frosted")),
                            )
                            .child(
                                div()
                                    .w(px(34.))
                                    .text_size(to_rems(text::META))
                                    .text_right()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .child(format!(
                                        "{:.0}%",
                                        super::frost_of(s.appearance.glass_tint)
                                    )),
                            )
                            .into_any_element(),
                        cx,
                    ),
                ],
                cx,
            ),
        ]);

        page.extend(self.text_size_section(s, cx));
        page.extend(self.background_section(s, cx));
        page.extend([
            Self::heading(&t!("settings-motion"), cx),
            ui::group(
                vec![Self::row(
                    t!("settings-motion-reduce"),
                    t!("settings-motion-reduce-note"),
                    self.switch("reduce-motion", s.appearance.reduce_motion, |s, v| {
                        s.appearance.reduce_motion = v
                    }),
                    cx,
                )],
                cx,
            ),
        ]);
        page
    }

    pub(super) fn notifications_page(
        &mut self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let n = &s.notifications;
        // Banners asked for, and the system turned them off: say so, and where to turn them on.
        let banners = matches!(n.mode, NotifyMode::BannerAndSound | NotifyMode::Banner);
        let refused = banners
            && crate::permissions::status(crate::permissions::Permission::Notifications)
                == crate::permissions::Status::Denied;
        let refused_row = refused.then(|| {
            Self::row(
                t!("settings-notify-refused"),
                t!("platform-banners-off"),
                Button::new("open-notification-settings")
                    .small()
                    .outline()
                    .label(t!("toast-open-settings"))
                    .on_click(|_, _, cx| {
                        crate::permissions::open_pane(
                            crate::permissions::Permission::Notifications,
                            cx,
                        )
                    }),
                cx,
            )
        });
        [
            ui::group(
                refused_row
                    .into_iter()
                    .chain([
                        Self::row(
                            t!("settings-notify"),
                            t!("settings-notify-note"),
                            ui::segmented(
                                "notify-mode",
                                vec![
                                    (
                                        NotifyMode::BannerAndSound,
                                        t!("settings-notify-banner-sound"),
                                    ),
                                    (NotifyMode::Banner, t!("settings-notify-banner")),
                                    (NotifyMode::Sound, t!("settings-notify-sound")),
                                    (NotifyMode::Off, t!("settings-notify-off")),
                                ],
                                n.mode,
                                self.setter(|s, v| s.notifications.mode = v),
                                cx,
                            ),
                            cx,
                        ),
                        Self::row(
                            t!("settings-notify-unfocused"),
                            t!("settings-notify-unfocused-note"),
                            // With alerts off there's no banner or sound for it to hold back.
                            self.switch("notify-unfocused", n.only_when_unfocused, |s, v| {
                                s.notifications.only_when_unfocused = v
                            })
                            .disabled(n.mode == NotifyMode::Off),
                            cx,
                        ),
                    ])
                    .collect(),
                cx,
            ),
            Self::heading(&t!("settings-notify-badges"), cx),
            ui::group(
                vec![
                    Self::row(
                        t!("platform-badge"),
                        t!("platform-badge-note"),
                        self.switch("dock-badge", n.dock_badge, |s, v| {
                            s.notifications.dock_badge = v
                        }),
                        cx,
                    ),
                    Self::row(
                        t!("platform-tray"),
                        t!("settings-notify-tray-note"),
                        self.switch("menu-bar-icon", n.menu_bar_icon, |s, v| {
                            s.notifications.menu_bar_icon = v
                        }),
                        cx,
                    ),
                ],
                cx,
            ),
        ]
        .into_iter()
        .chain(self.push_section(s, cx))
        .collect()
    }

    /// A model provider's side of its row (Settings › Models): its logo, its name, and how it
    /// stands.
    pub(super) fn model_title(
        agent: &AgentId,
        name: impl Into<SharedString>,
        status: AnyElement,
        cx: &App,
    ) -> ModelTitle {
        let name = name.into();
        let drawn = h_flex()
            .w_full()
            .gap(px(12.))
            .child(
                div()
                    .flex_none()
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ui::agent_logo(agent, px(20.), cx)),
            )
            .child(
                // Wraps, rather than running under the controls (a locked key's line is long).
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_medium()
                            .child(name.clone()),
                    )
                    .child(status),
            )
            .into_any_element();
        ModelTitle {
            id: agent.key().into(),
            name,
            drawn,
        }
    }

    /// Where `id`'s saved key can be found outside Trek, for its status line's tip.
    fn key_kept_at(id: &str) -> String {
        // Keychain Access lists it by its service name, not "Trek"; Credential Manager under
        // Windows Credentials by its target name, which the keyring crate makes
        // `<account>.<service>`; the Secret Service under the attributes the keyring crate gives
        // it: what Passwords and Keys (Seahorse) or `secret-tool search service …` find.
        t!(
            "settings-keys-kept-at",
            service = trek_core::keychain::SERVICE,
            id = id
        )
    }

    /// Settings › Models, its first half: the providers paid by the key. The ones in use come
    /// first, then the best known; the rest are one row until asked for.
    pub(super) fn api_keys_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        /// Best-known providers shown before "Show all", whatever's set.
        const SHOWN: usize = 4;
        let muted = cx.theme().muted_foreground;
        // The ones in use as the page was opened: a row stays where it is while its key is saved
        // or removed, rather than moving from under the pointer.
        let first = match &self.keys_first {
            Some(first) => first.clone(),
            None => {
                let in_use = |p: &&trek_core::catalog::DirectProvider| {
                    self.saved_keys
                        .get(p.id)
                        .is_some_and(|s| !matches!(s, SavedKey::None | SavedKey::Reading))
                        || p.env_key
                            .is_some_and(|k| std::env::var(k).is_ok_and(|v| !v.is_empty()))
                };
                let first: Vec<&'static str> = DIRECT_PROVIDERS
                    .iter()
                    .filter(|p| !p.local)
                    .filter(in_use)
                    .map(|p| p.id)
                    .collect();
                if self.saved_keys.values().all(|s| *s != SavedKey::Reading) {
                    self.keys_first = Some(first.clone());
                }
                first
            }
        };
        let mut listed: Vec<&'static trek_core::catalog::DirectProvider> =
            DIRECT_PROVIDERS.iter().filter(|p| !p.local).collect();
        listed.sort_by_key(|p| !first.contains(&p.id));
        let show = if self.all_api_keys {
            listed.len()
        } else {
            SHOWN.max(first.len() + 1).min(listed.len())
        };
        // One left over is a row either way: its own.
        let show = if listed.len() - show == 1 {
            listed.len()
        } else {
            show
        };
        let folded = listed.split_off(show);
        let mut rows: Vec<AnyElement> = vec![];
        for p in listed {
            let Some(input) = self.key_inputs.get(p.id).cloned() else {
                continue;
            };
            let state = self.saved_keys.get(p.id).copied().unwrap_or(SavedKey::None);
            let saved = state == SavedKey::Saved;
            let from_env = p
                .env_key
                .filter(|k| std::env::var(k).is_ok_and(|v| !v.is_empty()));
            let id = p.id;
            // What asking the provider about a key just saved found.
            let check = self.workspace.read(cx).key_check_note(id).filter(|_| saved);
            let wants_workspace =
                id == "anthropic" && self.workspace.read(cx).anthropic_wants_workspace;
            let (tone, status): (Tone, SharedString) = match (state, from_env) {
                (SavedKey::Saved, _) => match &check {
                    Some((note, true)) => (Tone::Bad, note.clone().into()),
                    Some((note, false)) if wants_workspace && !self.anthropic_workspace_saved => {
                        (Tone::NeedsYou, note.clone().into())
                    }
                    Some((note, false)) => (Tone::Good, note.clone().into()),
                    None => (Tone::Good, t!("settings-keys-saved").into()),
                },
                (SavedKey::Locked, _) => (Tone::NeedsYou, t!("settings-keys-saved-locked").into()),
                (SavedKey::Unlocking, _) => (Tone::NeedsYou, t!("settings-keys-unlocking").into()),
                (SavedKey::None, Some(k)) => (
                    Tone::Good,
                    t!("settings-keys-from-shell", variable = k).into(),
                ),
                (SavedKey::Reading, _) => (Tone::Quiet, t!("connections-checking").into()),
                (SavedKey::Saving, _) => (Tone::Quiet, t!("connections-saving").into()),
                (SavedKey::Removing, _) => (Tone::Quiet, t!("settings-keys-removing").into()),
                (SavedKey::None, None) => (Tone::Quiet, t!("settings-keys-not-set").into()),
            };
            let status: AnyElement = if state == SavedKey::None && from_env.is_none() {
                #[cfg(any(test, feature = "test-support"))]
                super::shown::text(&status);
                // Nothing to have a state: where to get one is what helps.
                h_flex()
                    .gap(px(6.))
                    .text_size(px(text::BODY))
                    .line_height(relative(1.5))
                    .text_color(muted)
                    .child(status)
                    .children(crate::onboarding::key_page(id).map(|url| {
                        h_flex().gap(px(6.)).child("·").child(ui::web_link(
                            SharedString::from(format!("key-page-{id}")),
                            t!("settings-keys-get"),
                            url.to_string(),
                            cx,
                        ))
                    }))
                    .into_any_element()
            } else {
                let kept = saved.then(|| Self::key_kept_at(id));
                #[cfg(any(test, feature = "test-support"))]
                super::shown::text(kept.as_deref().unwrap_or_default());
                div()
                    .id(SharedString::from(format!("key-kept-{id}")))
                    .when_some(kept, |el, kept| el.tip(kept))
                    .child(Self::status_line(
                        SharedString::from(format!("key-check-{id}")),
                        tone,
                        status,
                        None,
                        cx,
                    ))
                    .into_any_element()
            };
            let title = Self::model_title(
                &AgentId::Direct(p.id.to_string()),
                // "Anthropic API": on this page they all are.
                p.name.trim_end_matches(" API").to_string(),
                status,
                cx,
            );
            let control = if saved {
                h_flex()
                    .gap(px(6.))
                    .child(
                        // A quiet read, as everywhere: a key another copy of Trek saved says so
                        // instead of bringing up macOS's prompt.
                        Button::new(SharedString::from(format!("copy-{id}")))
                            .small()
                            .ghost()
                            .label(t!("connections-copy"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.copy_key(id, window, cx)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("del-{id}")))
                            .small()
                            .ghost()
                            .destructive()
                            .label(t!("settings-remove"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_key(id, window, cx)
                            })),
                    )
                    .into_any_element()
            } else {
                h_flex()
                    .gap(px(6.))
                    .w(px(300.))
                    .child(div().flex_1().child(Input::new(&input).small()))
                    .child(
                        Button::new(SharedString::from(format!("save-{id}")))
                            .small()
                            .outline()
                            .label(t!("connections-save"))
                            .disabled(matches!(state, SavedKey::Saving | SavedKey::Removing))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.save_key(id, window, cx)
                            })),
                    )
                    .when(
                        matches!(state, SavedKey::Locked | SavedKey::Unlocking),
                        |el| {
                            el.w(px(380.)).child(
                                Button::new(SharedString::from(format!("allow-{id}")))
                                    .small()
                                    .ghost()
                                    .label(t!("managers-allow-access"))
                                    .loading(state == SavedKey::Unlocking)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.allow_key_access(id, cx)
                                    })),
                            )
                        },
                    )
                    .into_any_element()
            };
            rows.push(Self::row(title, "", control, cx));
            // Only an organization's key needs one: asked for once Anthropic says so, and shown
            // while one is saved.
            if id == "anthropic"
                && (saved || from_env.is_some())
                && (wants_workspace || self.anthropic_workspace_saved)
            {
                let input = self.anthropic_workspace.clone();
                let has = self.anthropic_workspace_saved;
                let control = h_flex()
                    .gap(px(6.))
                    .w(px(380.))
                    .child(div().flex_1().child(Input::new(&input).small()))
                    .child(
                        Button::new("save-anthropic-workspace")
                            .small()
                            .outline()
                            .label(t!("connections-save"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_anthropic_workspace(window, cx)
                            })),
                    )
                    .when(has, |el| {
                        el.child(
                            Button::new("del-anthropic-workspace")
                                .small()
                                .ghost()
                                .destructive()
                                .label(t!("settings-remove"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.remove_anthropic_workspace(window, cx)
                                })),
                        )
                    })
                    .into_any_element();
                rows.push(Self::row(
                    t!("settings-keys-workspace"),
                    t!("settings-keys-workspace-note"),
                    control,
                    cx,
                ));
            }
        }
        if !folded.is_empty() {
            let names: Vec<&str> = folded.iter().map(|p| p.name).collect();
            rows.push(Self::row(
                h_flex()
                    .w_full()
                    .gap(px(12.))
                    .child(h_flex().flex_none().gap(px(8.)).children(
                        folded.iter().map(|p| {
                            ui::agent_logo(&AgentId::Direct(p.id.to_string()), px(18.), cx)
                        }),
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .font_medium()
                                    .child(t!("settings-keys-more", count = folded.len())),
                            )
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.5))
                                    .text_color(muted)
                                    .child(crate::agent_updates::and_list(&names)),
                            ),
                    ),
                "",
                Button::new("api-keys-all")
                    .small()
                    .outline()
                    .label(t!("settings-keys-show-all"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.all_api_keys = true;
                        cx.notify();
                    })),
                cx,
            ));
        }
        let mut out = vec![self.first_section(
            Some(SettingsSection::ApiKeys),
            &t!("settings-keys"),
            &t!("platform-api-keys-note"),
            cx,
        )];
        // Said before macOS asks anything: why, and what Allow access will bring up.
        if self
            .saved_keys
            .values()
            .any(|s| matches!(s, SavedKey::Locked | SavedKey::Unlocking))
        {
            out.push(Self::note(&t!("settings-keys-locked"), cx));
        }
        out.push(ui::group(rows, cx));
        out
    }

    /// Save the workspace typed under the Anthropic key, then ask Anthropic again.
    pub(super) fn save_anthropic_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.anthropic_workspace.read(cx).value().trim().to_string();
        if id.is_empty() {
            crate::toast::push(window, t!("settings-keys-workspace-empty"), cx);
            return;
        }
        let saved = self
            .workspace
            .update(cx, |ws, cx| ws.save_anthropic_workspace(&id, cx));
        cx.spawn_in(window, async move |this, cx| {
            let saved = saved.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match saved {
                    Ok(()) => {
                        this.anthropic_workspace_saved = true;
                        crate::toast::push(window, t!("settings-keys-workspace-saved"), cx)
                    }
                    Err(e) => {
                        let error = Said::of(&*e);
                        let why = t!("settings-keys-workspace-not-saved", error = error.shown());
                        crate::toast::push(window, why, cx)
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_anthropic_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let delete = self
            .workspace
            .update(cx, |ws, cx| ws.remove_anthropic_workspace(cx));
        cx.spawn_in(window, async move |this, cx| {
            let deleted = delete.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match deleted {
                    Ok(()) => {
                        this.anthropic_workspace_saved = false;
                        this.anthropic_workspace
                            .update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    Err(e) => {
                        let error = Said::of(&*e);
                        let why = t!("settings-keys-workspace-not-removed", error = error.shown());
                        crate::toast::push(window, why, cx)
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Read what the Keychain holds, off the main thread: a call for each provider, which macOS
    /// can take seconds to answer, and the window waited for them all. It's what is saved there,
    /// not a shell variable (Remove can only remove the former), and the reads are quiet: a key an
    /// earlier copy of Trek saved shows as locked, with no prompt. A key saved, removed or
    /// unlocked meanwhile keeps what that said.
    pub(super) fn read_saved_keys(window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async {
            let keys: Vec<(&'static str, SavedKey)> = DIRECT_PROVIDERS
                .iter()
                .filter(|p| !p.local)
                .map(|p| (p.id, SavedKey::of(&secrets::stored_api_key_lookup(p.id))))
                .collect();
            (keys, secrets::anthropic_workspace())
        });
        cx.spawn_in(window, async move |this, cx| {
            let (keys, workspace) = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                for (id, found) in keys {
                    if let Some(state) = this.saved_keys.get_mut(id)
                        && *state == SavedKey::Reading
                    {
                        *state = found;
                    }
                }
                if let Some(id) = workspace {
                    this.anthropic_workspace_saved = true;
                    this.anthropic_workspace.update(cx, |s, cx| {
                        if s.value().is_empty() {
                            s.set_value(id, window, cx)
                        }
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Copy `id`'s saved key. A quiet read, as everywhere: a key another copy of Trek saved says
    /// so instead of bringing up macOS's prompt.
    fn copy_key(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        use trek_core::keychain::Lookup;
        let read = cx.background_spawn(async move { secrets::stored_api_key_lookup(id) });
        cx.spawn_in(window, async move |this, cx| {
            let found = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.saved_keys.insert(id, SavedKey::of(&found));
                let said = match found {
                    Lookup::Found(key) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(key));
                        t!("settings-keys-copied")
                    }
                    Lookup::Locked => t!("settings-keys-copy-locked"),
                    Lookup::Missing => t!("settings-keys-copy-none"),
                };
                crate::toast::push(window, said, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Remove `id`'s saved key. An earlier copy's locked key can't be removed by this one: it
    /// shows again as locked (Keychain Access can remove it).
    fn remove_key(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.saved_keys.insert(id, SavedKey::Removing);
        cx.notify();
        let removed = self
            .workspace
            .update(cx, |ws, cx| ws.remove_api_key(id, cx));
        cx.spawn_in(window, async move |this, cx| {
            let removed = removed.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let now = match removed {
                    Ok(left) => {
                        if id == "anthropic" {
                            this.anthropic_workspace_saved = false;
                            this.anthropic_workspace
                                .update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        SavedKey::of(&left)
                    }
                    Err(e) => {
                        let why = t!("settings-keys-not-removed", error = Said::of(&*e).shown());
                        crate::toast::push(window, why, cx);
                        SavedKey::Saved
                    }
                };
                this.saved_keys.insert(id, now);
                cx.notify();
            });
        })
        .detach();
    }

    /// Save the key typed for `id` (Save, or Return in the field): into the platform's secret
    /// store, then the provider is asked whether it is valid (`Workspace::save_api_key`).
    pub(super) fn save_key(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.key_inputs.get(id).cloned() else {
            return;
        };
        let key = input.read(cx).value().trim().to_string();
        if key.is_empty() {
            crate::toast::push(window, t!("settings-keys-empty"), cx);
            return;
        }
        let before = self.saved_keys.get(id).copied();
        // Return in the field while the last one is still being saved, or removed.
        if matches!(before, Some(SavedKey::Saving | SavedKey::Removing)) {
            return;
        }
        self.saved_keys.insert(id, SavedKey::Saving);
        cx.notify();
        let saved = self
            .workspace
            .update(cx, |ws, cx| ws.save_api_key(id, &key, cx));
        cx.spawn_in(window, async move |this, cx| {
            let saved = saved.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match saved {
                    Ok(()) => {
                        this.saved_keys.insert(id, SavedKey::Saved);
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                        crate::toast::push(window, t!("settings-keys-saved-to"), cx);
                    }
                    Err(e) => {
                        // What was there before, or nothing known if it hadn't been read yet.
                        let was = before.filter(|s| *s != SavedKey::Reading);
                        this.saved_keys.insert(id, was.unwrap_or(SavedKey::None));
                        crate::toast::push(
                            window,
                            t!("settings-keys-not-saved", error = Said::of(&*e).shown()),
                            cx,
                        )
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Allow access to `id`'s locked key: macOS asks the user's login password (Trek's note
    /// above the keys has said so), on a thread of its own as it waits for them. Allowed, Trek
    /// saves its own copy and won't need to ask again.
    pub(super) fn allow_key_access(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.saved_keys.insert(id, SavedKey::Unlocking);
        cx.notify();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(secrets::unlock_api_key(id));
        });
        cx.spawn(async move |this, cx| {
            let Ok(found) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                let now = SavedKey::of(&found);
                this.saved_keys.insert(id, now);
                if now == SavedKey::Saved {
                    this.workspace.update(cx, |ws, cx| ws.api_key_added(id, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn permissions_page(
        &mut self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let unlocked = s.permissions.full_access_unlocked;
        let current = s.general.hand_holding;
        let levels = HandHolding::ALL
            .into_iter()
            .map(|h| {
                let locked = h == HandHolding::FullAccess && !unlocked;
                let selected = h == current;
                let ws = self.workspace.clone();
                h_flex()
                    .id(SharedString::from(format!("level-{h:?}")))
                    .py(px(12.))
                    .gap(px(12.))
                    .items_start()
                    .when(!locked, |el| el.cursor_pointer())
                    .group("level")
                    .child(
                        ui::radio_mark(selected, (!locked).then_some("level"), cx)
                            .mt(px(2.))
                            .when(locked, |el| el.opacity(0.5)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .font_medium()
                                    // How to turn it on, under it, stays easy to read.
                                    .when(locked, |el| el.opacity(0.5))
                                    .child(level_name(h)),
                            )
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.5))
                                    .text_color(theme.muted_foreground)
                                    .child(if locked {
                                        t!("settings-level-locked")
                                    } else {
                                        level_note(h)
                                    }),
                            ),
                    )
                    .on_click(move |_, _, cx| {
                        if !locked {
                            ws.update(cx, |ws, cx| {
                                ws.settings.general.hand_holding = h;
                                ws.save_settings(cx);
                            })
                        }
                    })
                    .into_any_element()
            })
            .collect();

        let view = cx.entity().downgrade();
        let full_switch =
            Switch::new("full-access")
                .checked(unlocked)
                .on_click(move |v: &bool, window, cx| {
                    let view = view.clone();
                    if !*v {
                        let _ = view.update(cx, |this, cx| {
                            this.workspace.update(cx, |ws, cx| {
                                ws.settings.permissions.full_access_unlocked = false;
                                if ws.settings.general.hand_holding == HandHolding::FullAccess {
                                    ws.settings.general.hand_holding = HandHolding::Auto;
                                }
                                ws.save_settings(cx);
                            })
                        });
                        return;
                    }
                    window.open_alert_dialog(cx, move |alert, _, _| {
                        let view = view.clone();
                        alert
                            .title(t!("settings-full-access-title"))
                            .description(t!("settings-full-access-warning"))
                            .confirm()
                            .ok_text(t!("settings-full-access"))
                            .ok_variant(gpui_kit::component::button::ButtonVariant::Danger)
                            .on_ok(move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.workspace.update(cx, |ws, cx| {
                                        ws.settings.permissions.full_access_unlocked = true;
                                        ws.save_settings(cx);
                                    })
                                });
                                true
                            })
                    });
                });

        // What each level means to each agent, as a table rather than run-on sentences.
        let mono = theme.mono_font_family.clone();
        let cell = |t: String, head: bool| {
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(text::LABEL))
                .when(head, |el| {
                    el.text_color(theme.muted_foreground).font_medium()
                })
                .when(!head, |el| {
                    el.font_family(mono.clone())
                        .text_color(theme.foreground.opacity(0.85))
                })
                .child(t)
        };
        let mut table = vec![
            h_flex()
                .h(px(36.))
                .child(
                    div()
                        .w(px(150.))
                        .text_size(px(text::LABEL))
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .child(t!("settings-level-column")),
                )
                .child(cell("Claude Code".into(), true))
                .child(cell("Codex".into(), true))
                .into_any_element(),
        ];
        for h in HandHolding::ALL {
            let (sb, ap, _) = h.codex_policy();
            table.push(
                h_flex()
                    .h(px(38.))
                    .child(
                        div()
                            .w(px(150.))
                            .text_size(px(text::BODY))
                            .child(level_name(h)),
                    )
                    .child(cell(h.claude_mode().to_string(), false))
                    .child(cell(format!("{sb} · {ap}"), false))
                    .into_any_element(),
            );
        }

        let rules = self.rules_sections(&s.permissions.rules, cx);
        let mut page = vec![
            div()
                .pb(px(12.))
                .text_size(px(text::TITLE))
                .font_semibold()
                .child(t!("settings-level-default"))
                .into_any_element(),
            ui::group(levels, cx),
            div()
                .pt(px(12.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(t!("settings-level-default-note"))
                .into_any_element(),
            Self::heading(&t!("palette-full"), cx),
            ui::group(
                vec![Self::row(
                    t!("settings-full-access"),
                    t!("settings-full-access-note"),
                    full_switch,
                    cx,
                )],
                cx,
            ),
            Self::heading(&t!("settings-other-threads"), cx),
            ui::group(
                vec![Self::row(
                    t!("settings-other-threads-access"),
                    t!("settings-other-threads-access-note"),
                    ui::segmented(
                        "other-threads",
                        vec![
                            (OtherThreads::Off, t!("settings-off")),
                            (OtherThreads::Project, t!("settings-other-threads-project")),
                            (OtherThreads::All, t!("settings-other-threads-all")),
                        ],
                        s.permissions.other_threads,
                        self.setter(|s, v| s.permissions.other_threads = v),
                        cx,
                    ),
                    cx,
                )],
                cx,
            ),
        ];
        page.extend(rules);
        page.extend([
            Self::heading(&t!("settings-level-table"), cx),
            Self::note(&t!("settings-level-table-note"), cx),
            ui::group(table, cx),
        ]);
        page
    }

    pub(super) fn updates_page(&mut self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let view = ws.update_view(cx);
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&view.line);
        let pending = ws.pending_changes();
        // The release history: what this channel has published up to the update on offer, and
        // the release that's installed even when the channel wouldn't offer it (a beta on Stable).
        let current = trek_core::update::current_version();
        let ceiling = ws
            .updater
            .offer
            .as_ref()
            .map(|o| o.version.clone())
            .filter(|_| pending.is_some())
            .unwrap_or_else(|| current.clone());
        let history: Vec<trek_core::changelog::Release> = ws
            .updater
            .changelog
            .iter()
            .filter(|r| {
                r.version <= ceiling
                    && (r.version == current
                        || trek_core::changelog::on_channel(r, s.updates.channel))
            })
            .filter(|r| {
                pending
                    .as_ref()
                    .is_none_or(|p| !p.releases.iter().any(|q| q.version == r.version))
            })
            .take(8)
            .cloned()
            .collect();
        let repo = trek_core::changelog::github_repo(&s.updates);
        let action = view.action.map(|action| {
            Button::new("update-action")
                .small()
                .when(action.is_primary(), |b| b.primary())
                .when(!action.is_primary(), |b| b.outline())
                .loading(view.busy)
                .label(action.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.run_update_action(action, cx))
                }))
        });
        // A quiet step beside it (Check now, next to the move): the page's ghost button.
        let secondary = view.secondary.map(|action| {
            Button::new("update-secondary")
                .small()
                .ghost()
                .label(action.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.run_update_action(action, cx))
                }))
        });
        // Work running: waiting is the default, and says for what.
        let wait_label = view
            .choices
            .as_ref()
            .filter(|c| !c.waiting)
            .map(|c| SharedString::from(c.wait.clone()));
        let action = action.map(|b| match wait_label {
            Some(label) => b.primary().label(label),
            None => b,
        });
        let later = view.choices.as_ref().filter(|c| c.later).map(|_| {
            Button::new("update-later")
                .small()
                .ghost()
                .label(UpdateAction::Later.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.run_update_action(UpdateAction::Later, cx))
                }))
        });
        let cost = view.choices.as_ref().and_then(|c| c.now.clone());
        // The update card, where there's something for it to say.
        let details = ws.update_has_details().then(|| {
            Button::new("update-details")
                .small()
                .ghost()
                .label(t!("updater-card-details"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace.update(cx, |_, cx| {
                        cx.emit(crate::workspace::WorkspaceEvent::OpenUpdateCard {
                            whats_new: false,
                        })
                    })
                }))
        });
        // The old copy Trek left when it moved: a row of its own, so an update on offer keeps its button.
        let old_copy = ws.old_copy_view().map(|old| {
            let button =
                |id: &'static str, action: UpdateAction, primary: bool, cx: &mut Context<Self>| {
                    Button::new(id)
                        .small()
                        .when(primary, |b| b.outline())
                        .when(!primary, |b| b.ghost())
                        .when(matches!(action, UpdateAction::RemoveOldCopy), |b| {
                            b.destructive()
                        })
                        .label(action.label())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.run_update_action(action, cx))
                        }))
                };
            let controls = h_flex()
                .gap(px(6.))
                .children(
                    old.secondary
                        .map(|a| button("old-copy-secondary", a, false, cx)),
                )
                .children(old.action.map(|a| button("old-copy-action", a, true, cx)));
            ui::group(
                vec![Self::row(
                    t!("settings-updates-old-copy"),
                    old.line,
                    controls,
                    cx,
                )],
                cx,
            )
        });
        let header = h_flex()
            .gap(px(12.))
            .pb(px(24.))
            .child(div().flex_none().child(crate::brand::logo_mark(px(36.))))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::HEADING))
                            .font_semibold()
                            .child(format!("Trek {}", trek_core::VERSION)),
                    )
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .line_height(relative(1.5))
                            .text_color(theme.muted_foreground)
                            .child(view.line),
                    )
                    .when_some(cost, |el, cost| {
                        el.child(
                            div()
                                .id("update-cost")
                                .test_support()
                                .text_size(px(text::BODY))
                                .line_height(relative(1.5))
                                .text_color(theme.muted_foreground)
                                .child(cost),
                        )
                    })
                    .when_some(view.progress, |el, p| {
                        el.child(
                            div()
                                .mt(px(6.))
                                .h(px(4.))
                                .max_w(px(280.))
                                .rounded_full()
                                .bg(theme.foreground.opacity(0.08))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .bg(palette::accent(cx))
                                        .w(relative(p)),
                                ),
                        )
                    }),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(6.))
                    .children(details)
                    .children(later)
                    .children(secondary)
                    .children(action),
            )
            .into_any_element();
        let mut page = vec![];
        if let Some(old_copy) = old_copy {
            page.push(div().pb(px(24.)).child(old_copy).into_any_element());
        }
        page.push(header);
        if let Some(changes) = pending {
            let title = match changes.releases.as_slice() {
                [one] => t!(
                    "updater-whats-new-in-trek",
                    version = one.version.to_string()
                ),
                many => t!("updater-changes", count = many.len()),
            };
            page.push(
                h_flex()
                    .pb(px(8.))
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_semibold()
                            .child(title),
                    )
                    .child(div().flex_1())
                    .when_some(changes.compare, |el, url| {
                        el.child(ui::web_link("compare-link", t!("updater-compare"), url, cx))
                    })
                    .into_any_element(),
            );
            page.push(
                div()
                    .pb(px(32.))
                    .max_w(px(560.))
                    .child(ui::releases_notes(
                        "update-notes",
                        &changes.releases,
                        px(360.),
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        let by_hand = self.workspace.read(cx).updates_by_hand();
        page.push(ui::group(
            vec![
                Self::row(
                    t!("settings-updates-channel"),
                    t!("settings-updates-channel-note"),
                    ui::segmented(
                        "channel",
                        [Channel::Stable, Channel::Beta, Channel::Nightly]
                            .map(|channel| (channel, channel_name(channel)))
                            .to_vec(),
                        s.updates.channel,
                        self.setter(|s, v| s.updates.channel = v),
                        cx,
                    ),
                    cx,
                ),
                Self::row(
                    t!("settings-updates-check"),
                    t!("settings-updates-check-note"),
                    self.switch("auto-check", s.updates.auto_check, |s, v| {
                        s.updates.auto_check = v
                    }),
                    cx,
                ),
            ]
            .into_iter()
            // Not for a .deb or the tarball, which nothing is downloaded for.
            .chain((!by_hand).then(|| {
                Self::row(
                    t!("settings-updates-download"),
                    t!("settings-updates-download-note"),
                    self.switch("auto-dl", s.updates.auto_download, |s, v| {
                        s.updates.auto_download = v
                    }),
                    cx,
                )
            }))
            .chain(cfg!(windows).then(|| {
                Self::row(
                    t!("settings-updates-closed"),
                    t!("settings-updates-closed-note"),
                    self.switch("update-while-closed", s.updates.while_closed, |s, v| {
                        s.updates.while_closed = v
                    }),
                    cx,
                )
            }))
            .collect(),
            cx,
        ));
        if !history.is_empty() {
            page.push(
                h_flex()
                    .pt(px(32.))
                    .pb(px(8.))
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_semibold()
                            .child(t!("settings-updates-history")),
                    )
                    .child(div().flex_1())
                    .when_some(repo, |el, repo| {
                        el.child(ui::web_link(
                            "all-releases",
                            t!("settings-updates-all"),
                            format!("https://github.com/{repo}/releases"),
                            cx,
                        ))
                    })
                    .into_any_element(),
            );
            page.push(
                div()
                    .pb(px(32.))
                    .max_w(px(560.))
                    .child(ui::releases_notes(
                        "release-history",
                        &history,
                        px(420.),
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        page
    }

    pub(super) fn about_page(&mut self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let data_dir = self.data_dir.clone();
        let settings_file = data_dir.join("settings.toml");
        let channel = channel_name(s.updates.channel);
        let header = h_flex()
            .gap(px(16.))
            .pb(px(32.))
            .child(img("brand/icon.png").size(px(64.)).flex_none())
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::DISPLAY_S))
                            .font_semibold()
                            .child("Trek"),
                    )
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .text_color(theme.muted_foreground)
                            .child(t!(
                                "settings-about-version",
                                version = trek_core::VERSION,
                                channel = channel
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .text_color(theme.muted_foreground)
                            .child(t!("settings-about-motto")),
                    ),
            )
            .into_any_element();
        let reveal = {
            let d = data_dir.clone();
            Button::new("reveal-data")
                .small()
                .outline()
                .label(t!("platform-show-in-file-manager"))
                .on_click(move |_, _, cx| cx.reveal_path(&d))
        };
        let open_settings = {
            let f = settings_file.clone();
            Button::new("open-settings-file")
                .small()
                .outline()
                .label(t!("settings-open"))
                .on_click(move |_, _, cx| cx.open_with_system(&f))
        };
        let shown_settings = settings_file.clone();
        let copy = Button::new("copy-diag")
            .small()
            .outline()
            .label(t!("connections-copy"))
            .on_click(cx.listener(move |this, _, window, cx| {
                let ws = this.workspace.read(cx);
                let agents: Vec<String> = ws
                    .agents
                    .iter()
                    .map(|a| {
                        format!(
                            "{}: {:?}{}",
                            a.name,
                            a.availability,
                            a.version
                                .as_deref()
                                .map(|v| format!(" ({v})"))
                                .unwrap_or_default()
                        )
                    })
                    .collect();
                let settings = shown_settings.clone();
                // The OS version is asked for off the main thread (`sw_vers`, the registry); the copy
                // lands when it's answered.
                cx.spawn_in(window, async move |_, cx| {
                    #[cfg(windows)]
                    let os = cx
                        .background_executor()
                        .spawn(async { Some(crate::system::windows_version()) })
                        .await;
                    #[cfg(not(windows))]
                    let os = cx
                        .background_executor()
                        .spawn(async {
                            trek_core::procs::command("sw_vers")
                                .arg("-productVersion")
                                .output()
                                .ok()
                                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                        })
                        .await
                        .map(|v| format!("macOS {v}"));
                    let mut lines = vec![format!("Trek {}", trek_core::VERSION)];
                    lines.extend(os);
                    lines.extend(agents);
                    lines.push(format!("Settings: {}", settings.display()));
                    let _ = cx.update(|window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
                        crate::toast::push(window, t!("settings-about-diagnostics-copied"), cx);
                    });
                })
                .detach();
            }));
        let trademarks = div()
            .text_size(px(text::LABEL))
            .text_color(theme.muted_foreground)
            .pt(px(16.))
            .child(t!("settings-about-legal"))
            .into_any_element();
        vec![
            header,
            ui::group(
                vec![
                    Self::row(
                        t!("settings-about-data"),
                        trek_core::paths::tildify(&data_dir),
                        reveal,
                        cx,
                    ),
                    Self::row(
                        t!("settings-about-settings"),
                        trek_core::paths::tildify(&settings_file),
                        open_settings,
                        cx,
                    ),
                    Self::row(
                        t!("settings-about-diagnostics"),
                        t!("settings-about-diagnostics-note"),
                        copy,
                        cx,
                    ),
                    Self::row(
                        t!("settings-about-links"),
                        "",
                        h_flex()
                            .gap(px(12.))
                            .child(ui::web_link(
                                "about-website",
                                t!("settings-agents-website"),
                                "https://trekdesktop.com".into(),
                                cx,
                            ))
                            .child(ui::web_link(
                                "about-source",
                                t!("settings-about-source"),
                                "https://github.com/dokyit/Trek".into(),
                                cx,
                            ))
                            .child(ui::web_link(
                                "about-licenses",
                                t!("settings-about-licenses"),
                                "https://github.com/dokyit/Trek/blob/main/NOTICE".into(),
                                cx,
                            ))
                            .child(ui::web_link(
                                "about-support",
                                t!("settings-about-support"),
                                "mailto:support@trekdesktop.com".into(),
                                cx,
                            )),
                        cx,
                    ),
                    Self::row(
                        t!("settings-about-feedback"),
                        t!("settings-about-feedback-note"),
                        Button::new("about-feedback")
                            .small()
                            .outline()
                            .label(t!("palette-feedback"))
                            .on_click(|_, _, cx| crate::feedback::open_in_main(cx)),
                        cx,
                    ),
                ],
                cx,
            ),
            trademarks,
        ]
    }
}

// ---------------------------------------------------------------------------------------------
// App Snapshots and Skills

impl SettingsView {
    pub(super) fn snapshots_page(
        &mut self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        use trek_core::settings::{SnapshotFormat, SnapshotMode};
        let theme = cx.theme().clone();
        let p = &s.snapshots;
        // Counted off the main thread when the page opens (`probe_page`).
        let probe = self.snapshots.value.clone();
        let (count, bytes) = probe.as_ref().map_or((0, 0), |p| (p.count, p.bytes));
        let size = match bytes {
            b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
            b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
            b => format!("{} KB", b / 1024),
        };
        let folder = self.data_dir.join("snapshots");
        let reveal = {
            let f = folder.clone();
            Button::new("snap-reveal")
                .small()
                .outline()
                .label(t!("platform-show-in-file-manager"))
                .on_click(move |_, _, cx| {
                    let _ = std::fs::create_dir_all(&f);
                    cx.open_with_system(&f)
                })
        };
        let clear = Button::new("snap-clear")
            .small()
            .ghost()
            .destructive()
            .label(t!("settings-snapshots-clear"))
            .disabled(count == 0)
            .on_click(cx.listener(move |_, _, window, cx| {
                let folder = folder.clone();
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .spawn(async move {
                            for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                                let _ = std::fs::remove_file(e.path());
                            }
                        })
                        .await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.snapshots.invalidate();
                        crate::toast::push(window, t!("settings-snapshots-cleared"), cx);
                        cx.notify();
                    });
                })
                .detach();
            }));
        let status = probe.as_ref().map(|p| p.screen_recording);
        let permission: AnyElement = match status {
            None => div()
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(t!("connections-checking"))
                .into_any_element(),
            Some(crate::permissions::Status::Granted) => {
                Self::status_dot(palette::emerald(cx), t!("settings-allowed"))
            }
            // Replaced under a running Trek: only a restart brings the permission back.
            Some(crate::permissions::Status::Replaced) => {
                let workspace = self.workspace.clone();
                Button::new("snap-perm-restart")
                    .small()
                    .outline()
                    .label(t!("settings-restart-trek"))
                    .on_click(move |_, _, cx| workspace.update(cx, |w, cx| w.restart_trek(cx)))
                    .into_any_element()
            }
            Some(_) => Button::new("snap-perm")
                .small()
                .outline()
                .label(t!("settings-allow-screen-recording"))
                .on_click(|_, _, cx| cx.open_url(crate::integrations::SCREEN_RECORDING_PANE))
                .into_any_element(),
        };
        let replaced = status == Some(crate::permissions::Status::Replaced);
        // A Linux desktop, as far as this session can take a snapshot (a runtime value: its
        // screenshot portal, the X server). Hide Trek and Format apply there; a window's shadow
        // and the shutter sound are `screencapture`'s alone.
        let desktop = match crate::composer::Composer::snapshot_tool() {
            crate::screenclip::Tool::Desktop(session) => Some(session),
            _ => None,
        };
        // Where Snipping Tool does the capturing, it decides the mode and the file's format, and
        // has no shadow, sound or hiding of Trek to set: a sentence says so in place of those rows.
        let capture = match (crate::words::is_windows(), desktop) {
            (true, _) => Self::note(&t!("platform-snipping-tool-note"), cx),
            (false, Some(session)) => {
                use crate::screenclip::desktop::Mode;
                let mut rows = Vec::new();
                // The shortcut's choice, where there is one: the desktop's own picker decides
                // between a window and an area, so the two are one here.
                if session.route(Mode::Pick).is_some() && session.route(Mode::Screen).is_some() {
                    rows.push(Self::row(
                        crate::keys::shared(&t!("settings-snapshots-takes")),
                        t!("settings-snapshots-takes-both"),
                        ui::segmented(
                            "snap-mode",
                            vec![
                                (SnapshotMode::Area, t!("settings-snapshots-pick")),
                                (SnapshotMode::Screen, t!("settings-snapshots-screen")),
                            ],
                            match p.default_mode {
                                SnapshotMode::Screen => SnapshotMode::Screen,
                                SnapshotMode::Window | SnapshotMode::Area => SnapshotMode::Area,
                            },
                            self.setter(|s, v| s.snapshots.default_mode = v),
                            cx,
                        ),
                        cx,
                    ));
                }
                rows.push(Self::row(
                    t!("settings-snapshots-hide"),
                    t!("settings-snapshots-hide-desktop-note"),
                    self.switch("snap-hide", p.hide_trek, |s, v| s.snapshots.hide_trek = v),
                    cx,
                ));
                rows.push(Self::row(
                    t!("settings-snapshots-format"),
                    t!("settings-snapshots-format-note"),
                    ui::segmented(
                        "snap-format",
                        vec![(SnapshotFormat::Png, "PNG"), (SnapshotFormat::Jpg, "JPEG")],
                        p.format,
                        self.setter(|s, v| s.snapshots.format = v),
                        cx,
                    ),
                    cx,
                ));
                v_flex()
                    .child(ui::group(rows, cx))
                    .child(
                        div()
                            .pt(px(12.))
                            .child(Self::note(&desktop_snapshots_note(session), cx)),
                    )
                    .into_any_element()
            }
            (false, None) => ui::group(
                vec![
                    Self::row(
                        crate::keys::shared(&t!("settings-snapshots-takes")),
                        t!("settings-snapshots-takes-all"),
                        ui::segmented(
                            "snap-mode",
                            vec![
                                (SnapshotMode::Window, t!("settings-snapshots-window")),
                                (SnapshotMode::Area, t!("settings-snapshots-area")),
                                (SnapshotMode::Screen, t!("settings-snapshots-screen")),
                            ],
                            p.default_mode,
                            self.setter(|s, v| s.snapshots.default_mode = v),
                            cx,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-snapshots-hide"),
                        t!("settings-snapshots-hide-note"),
                        self.switch("snap-hide", p.hide_trek, |s, v| s.snapshots.hide_trek = v),
                        cx,
                    ),
                    Self::row(
                        t!("settings-snapshots-shadow"),
                        if crate::words::is_mac() {
                            t!("platform-window-shadow-note")
                        } else {
                            String::new()
                        },
                        self.switch("snap-shadow", p.window_shadow, |s, v| {
                            s.snapshots.window_shadow = v
                        }),
                        cx,
                    ),
                    Self::row(
                        t!("settings-snapshots-sound"),
                        "",
                        self.switch("snap-sound", p.sound, |s, v| s.snapshots.sound = v),
                        cx,
                    ),
                    Self::row(
                        t!("settings-snapshots-format"),
                        t!("settings-snapshots-format-note"),
                        ui::segmented(
                            "snap-format",
                            vec![(SnapshotFormat::Png, "PNG"), (SnapshotFormat::Jpg, "JPEG")],
                            p.format,
                            self.setter(|s, v| s.snapshots.format = v),
                            cx,
                        ),
                        cx,
                    ),
                ],
                cx,
            ),
        };
        // The system's permission to capture the screen, where it has one.
        let permission = crate::words::is_mac().then(|| {
            let mut note = t!("platform-screen-recording-note");
            if replaced {
                note = format!("{note} {}", crate::permissions::replaced_note());
            }
            let label = t!("platform-screen-recording");
            [
                Self::heading(&t!("settings-snapshots-permission"), cx),
                ui::group(vec![Self::row(label, note, permission, cx)], cx),
            ]
        });
        let mut page = vec![
            capture,
            Self::heading(&t!("settings-snapshots-storage"), cx),
            ui::group(
                vec![
                    Self::row(
                        t!("settings-snapshots-keep"),
                        t!("settings-snapshots-keep-note"),
                        ui::segmented(
                            "snap-keep",
                            vec![
                                (1u32, t!("settings-general-settle-days", days = 1)),
                                (7, t!("settings-general-settle-week")),
                                (14, t!("settings-snapshots-keep-two-weeks")),
                                (30, t!("settings-snapshots-keep-month")),
                                (0, t!("settings-snapshots-keep-forever")),
                            ],
                            p.keep_days,
                            self.setter(|s, v| s.snapshots.keep_days = v),
                            cx,
                        ),
                        cx,
                    ),
                    Self::row(
                        t!("settings-snapshots-folder"),
                        if probe.is_none() {
                            t!("settings-snapshots-counting")
                        } else if count == 0 {
                            t!("settings-snapshots-empty")
                        } else {
                            t!("settings-snapshots-count", count = count, size = size)
                        },
                        h_flex().gap(px(6.)).child(clear).child(reveal),
                        cx,
                    ),
                ],
                cx,
            ),
        ];
        page.extend(permission.into_iter().flatten());
        page.push(
            div()
                .pt(px(12.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(t!("settings-snapshots-saved-note"))
                .into_any_element(),
        );
        page
    }

    pub(super) fn skills_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use trek_core::skills::{SkillHome, SkillSource};
        let theme = cx.theme().clone();
        // Scanned off the main thread when the page opens (`probe_page`).
        let scanning = self.skills.value.is_none();
        let all = self.skills.value.clone().unwrap_or_default();
        let q = self.skill_filter.read(cx).value().to_lowercase();
        let shown: Vec<_> = all
            .iter()
            .filter(|s| {
                q.is_empty()
                    || s.name.to_lowercase().contains(&q)
                    || s.description.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        let off = all.iter().filter(|s| !s.enabled).count();

        // Toolbar: filter, add from a folder, new skill.
        let view = cx.entity();
        let add = Button::new("skill-add")
            .small()
            .outline()
            .icon(IconName::FolderOpen)
            .label(t!("settings-skills-add"))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let mut menu = menu.min_w(px(220.)).label(t!("settings-skills-copy-into"));
                for (home, label) in [
                    (SkillHome::ClaudeCode, "Claude Code".to_string()),
                    (SkillHome::Codex, "Codex".to_string()),
                    (SkillHome::Shared, t!("settings-skills-shared-folder")),
                ] {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.add_skill_from_folder(home, cx))
                    }));
                }
                menu
            });
        let new = Button::new("skill-new")
            .small()
            .primary()
            .icon(IconName::Plus)
            .label(t!("settings-skills-new"))
            .on_click(cx.listener(|this, _, window, cx| this.open_new_skill(window, cx)));
        let toolbar = h_flex()
            .gap(px(8.))
            .pb(px(24.))
            .child(
                div().flex_1().child(
                    Input::new(&self.skill_filter).small().prefix(
                        Icon::new(IconName::Search)
                            .size(px(14.))
                            .text_color(theme.muted_foreground),
                    ),
                ),
            )
            .child(add)
            .child(new)
            .into_any_element();

        let mut out = vec![toolbar];
        // A test or capture run has a home folder of its own: say so, the skills here aren't the user's.
        if trek_core::paths::isolated() {
            out.push(Self::note(
                &t!(
                    "settings-skills-isolated",
                    folder = trek_core::paths::tildify(&self.data_dir.join("home"))
                ),
                cx,
            ));
        }
        if scanning {
            out.push(
                div()
                    .py(px(24.))
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!("settings-skills-looking"))
                    .into_any_element(),
            );
            return out;
        }
        out.push(
            div()
                .pb(px(4.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(if off > 0 {
                    t!("settings-skills-count-off", count = all.len(), off = off)
                } else {
                    t!("settings-skills-count", count = all.len())
                })
                .into_any_element(),
        );
        // Group by source, editable homes first.
        let mut order: Vec<SkillSource> = vec![
            SkillSource::ClaudeCode,
            SkillSource::Codex,
            SkillSource::Shared,
            SkillSource::Project,
        ];
        for s in &shown {
            if !order.contains(&s.source) {
                order.push(s.source.clone());
            }
        }
        for source in order {
            let group: Vec<_> = shown
                .iter()
                .filter(|s| s.source == source)
                .cloned()
                .collect();
            if group.is_empty() {
                continue;
            }
            out.push(Self::heading(&skill_source_name(&source), cx));
            let rows = group
                .into_iter()
                .enumerate()
                .map(|(i, skill)| self.skill_row(i, skill, cx))
                .collect();
            out.push(ui::group(rows, cx));
        }
        // Skills from elsewhere worth having, until they're installed: Install runs the skill's
        // own installer in a terminal, as an agent install does.
        let suggested: Vec<_> = trek_core::skills::suggestions(&all)
            .into_iter()
            .filter(|s| {
                q.is_empty()
                    || s.title.to_lowercase().contains(&q)
                    || suggestion_note(s).to_lowercase().contains(&q)
            })
            .collect();
        if !suggested.is_empty() {
            out.push(Self::heading(&t!("settings-skills-suggested"), cx));
            let rows = suggested
                .into_iter()
                .map(|s| Self::suggestion_row(s, cx))
                .collect();
            out.push(ui::group(rows, cx));
        }
        if shown.is_empty() {
            out.push(
                div()
                    .py(px(24.))
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(if all.is_empty() {
                        t!("settings-skills-none")
                    } else {
                        t!("settings-skills-no-match")
                    })
                    .into_any_element(),
            );
        }
        out
    }

    fn skill_row(
        &mut self,
        i: usize,
        skill: trek_core::skills::Skill,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let key = format!("{}-{}", skill.source.label(), i);
        let editable = skill.source.editable();
        let title = h_flex().gap(px(8.)).child(
            div()
                .text_size(px(text::BODY))
                .font_medium()
                .when(!skill.enabled, |el| el.text_color(theme.muted_foreground))
                .child(skill.name.clone()),
        );
        let desc: String = skill.description.chars().take(120).collect::<String>()
            + if skill.description.chars().count() > 120 {
                "…"
            } else {
                ""
            };
        let md = skill.skill_md();
        let dir = skill.dir.clone();
        let view = cx.entity();
        let s2 = skill.clone();
        let more = Button::new(SharedString::from(format!("skill-more-{key}")))
            .ghost()
            .small()
            .icon(Icon::new(IconName::Ellipsis).text_color(theme.muted_foreground))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let (md, dir, view, s2) = (md.clone(), dir.clone(), view.clone(), s2.clone());
                let mut menu = menu
                    .min_w(px(190.))
                    .item(
                        PopupMenuItem::new(t!("settings-skills-open"))
                            .on_click(move |_, _, cx| cx.open_with_system(&md)),
                    )
                    .item(
                        PopupMenuItem::new(t!("platform-show-in-file-manager"))
                            .on_click(move |_, _, cx| cx.reveal_path(&dir)),
                    );
                if s2.source.editable() {
                    let trash = t!("platform-trash");
                    menu = menu.separator().item(
                        PopupMenuItem::new(t!("settings-skills-move", trash = &trash))
                            .icon(IconName::Delete)
                            .on_click(move |_, window, cx| {
                                let s3 = s2.clone();
                                let (view, trash) = (view.clone(), trash.clone());
                                window.open_alert_dialog(cx, move |alert, _, _| {
                                    let (s4, view, trash) =
                                        (s3.clone(), view.clone(), trash.clone());
                                    alert
                                        .title(t!(
                                            "settings-skills-move-title",
                                            name = &s3.name,
                                            trash = &trash
                                        ))
                                        .description(t!(
                                            "settings-skills-move-note",
                                            trash = &trash
                                        ))
                                        .confirm()
                                        .ok_text(t!("settings-skills-move", trash = &trash))
                                        .ok_variant(
                                            gpui_kit::component::button::ButtonVariant::Danger,
                                        )
                                        .on_ok(move |_, window, cx| {
                                            match trek_core::skills::trash(&s4) {
                                                Ok(()) => crate::toast::push(
                                                    window,
                                                    t!(
                                                        "settings-skills-moved",
                                                        name = &s4.name,
                                                        trash = &trash
                                                    ),
                                                    cx,
                                                ),
                                                Err(e) => crate::toast::push(
                                                    window,
                                                    Said::of(&*e).shown().into_owned(),
                                                    cx,
                                                ),
                                            }
                                            view.update(cx, |this, cx| this.skills_changed(cx));
                                            true
                                        })
                                });
                            }),
                    );
                }
                menu
            });
        let trailing: AnyElement = if editable {
            let s2 = skill.clone();
            Switch::new(SharedString::from(format!("skill-on-{key}")))
                .checked(skill.enabled)
                .on_click(cx.listener(move |this, v: &bool, window, cx| {
                    if let Err(e) = trek_core::skills::set_enabled(&s2, *v) {
                        crate::toast::push(window, Said::of(&*e).shown().into_owned(), cx);
                    }
                    this.skills_changed(cx);
                }))
                .into_any_element()
        } else {
            div()
                .text_size(px(text::LABEL))
                .text_color(theme.muted_foreground)
                .child(t!("settings-skills-read-only"))
                .into_any_element()
        };
        Self::row(
            title,
            desc,
            h_flex()
                .gap(px(6.))
                .child(more)
                .child(div().pl(px(4.)).child(trailing)),
            cx,
        )
    }

    /// A suggested skill: what it does, who made it, and Install, which runs its command
    /// (`npx skills add …`) in the dock; it's listed among the skills once it's in.
    fn suggestion_row(s: trek_core::skills::Suggestion, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let title = h_flex()
            .gap(px(8.))
            .child(div().text_size(px(text::BODY)).font_medium().child(s.title))
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(t!("plugins-author", author = s.author)),
            );
        let install = Button::new(SharedString::from(format!("skill-suggest-{}", s.name)))
            .small()
            .outline()
            .icon(IconName::ArrowDown)
            .label(t!("connections-install"))
            .tooltip(s.command)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.skills.invalidate();
                this.workspace.update(cx, |_, cx| {
                    cx.emit(crate::workspace::WorkspaceEvent::RunInTerminal {
                        command: s.command.into(),
                        cwd: None,
                    })
                });
            }));
        Self::row(
            title,
            format!(
                "{} {}",
                suggestion_note(&s),
                t!("settings-skills-installs-with", command = s.command)
            ),
            install,
            cx,
        )
    }

    /// Rescan, and have the agents' command lists (the `$` picker) pick the change up.
    fn skills_changed(&mut self, cx: &mut Context<Self>) {
        self.skills.invalidate();
        self.workspace.update(cx, |ws, cx| {
            ws.refresh_commands(cx);
        });
        cx.notify();
    }

    fn add_skill_from_folder(
        &mut self,
        home: trek_core::skills::SkillHome,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some(t!("settings-skills-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let errors: Vec<String> = paths
                .iter()
                .filter_map(|p| {
                    trek_core::skills::install_from(p, home)
                        .err()
                        .map(|e| Said::of(&*e).shown().into_owned())
                })
                .collect();
            let _ = this.update(cx, |this, cx| {
                if let Some(e) = errors.first() {
                    this.workspace.update(cx, |_, cx| {
                        cx.emit(crate::workspace::WorkspaceEvent::Toast {
                            message: e.clone(),
                            undo: None,
                        })
                    });
                }
                this.skills_changed(cx);
            });
        })
        .detach();
    }

    fn open_new_skill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use trek_core::skills::SkillHome;
        let (name, desc) = (self.skill_name.clone(), self.skill_desc.clone());
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let home = view.read(cx).skill_home;
            let (name2, desc2, view2) = (name.clone(), desc.clone(), view.clone());
            let pick = {
                let view = view.clone();
                move |h: SkillHome, _: &mut Window, cx: &mut App| {
                    view.update(cx, |this, cx| {
                        this.skill_home = h;
                        cx.notify();
                    })
                }
            };
            dialog
                .title(t!("settings-skills-new"))
                .w(px(480.))
                .child(
                    v_flex()
                        .gap(px(12.))
                        .child(Input::new(&name))
                        .child(Input::new(&desc))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(text::BODY))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(t!("settings-skills-save-to")),
                                )
                                .child(ui::segmented(
                                    "skill-home",
                                    vec![
                                        (SkillHome::ClaudeCode, "Claude Code".to_string()),
                                        (SkillHome::Codex, "Codex".to_string()),
                                        (SkillHome::Shared, t!("settings-skills-shared")),
                                    ],
                                    home,
                                    pick,
                                    cx,
                                )),
                        ),
                )
                .footer(
                    gpui_kit::component::dialog::DialogFooter::new()
                        .gap_2()
                        .child(
                            gpui_kit::component::dialog::DialogClose::new().child(
                                Button::new("skill-cancel")
                                    .small()
                                    .ghost()
                                    .label(t!("connections-cancel")),
                            ),
                        )
                        .child(
                            gpui_kit::component::dialog::DialogAction::new().child(
                                Button::new("skill-create")
                                    .small()
                                    .primary()
                                    .label(t!("settings-skills-create"))
                                    .on_click(move |_, window, cx| {
                                        let n = name2.read(cx).value().to_string();
                                        let d = desc2.read(cx).value().to_string();
                                        let home = view2.read(cx).skill_home;
                                        match trek_core::skills::create(&n, &d, home) {
                                            Ok(md) => {
                                                cx.open_with_system(&md);
                                                name2.update(cx, |s, cx| {
                                                    s.set_value("", window, cx)
                                                });
                                                desc2.update(cx, |s, cx| {
                                                    s.set_value("", window, cx)
                                                });
                                            }
                                            Err(e) => crate::toast::push(
                                                window,
                                                Said::of(&*e).shown().into_owned(),
                                                cx,
                                            ),
                                        }
                                        view2.update(cx, |this, cx| this.skills_changed(cx));
                                    }),
                            ),
                        ),
                )
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Project

impl SettingsView {
    pub(super) fn project_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use trek_core::settings::ProjectAction;
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let projects: Vec<trek_core::store::Project> =
            ws.workspace_projects().into_iter().cloned().collect();
        let selected = ws
            .settings_project
            .clone()
            .and_then(|id| projects.iter().find(|p| p.id == id).cloned())
            .or_else(|| projects.first().cloned());
        let Some(project) = selected else {
            return vec![
                v_flex()
                    .py(px(24.))
                    .gap(px(12.))
                    .items_start()
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .text_color(theme.muted_foreground)
                            .child(t!("settings-project-none")),
                    )
                    .child(
                        Button::new("project-add")
                            .small()
                            .outline()
                            .icon(IconName::Plus)
                            .label(t!("settings-project-add"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| ws.open_folder(cx))
                            })),
                    )
                    .into_any_element(),
            ];
        };
        let prefs = ws.project_prefs(&project.path);
        let general = ws.settings.general.clone();
        let icon_there = prefs
            .icon
            .clone()
            .and_then(|spec| self.icon_file_exists(&spec, cx));
        let ws = self.workspace.read(cx);
        let agents = ws.offered_agents();
        let unlocked = ws.settings.permissions.full_access_unlocked;
        let agent = prefs
            .agent
            .as_deref()
            .map(AgentId::from_key)
            .filter(|a| ws.ready_agents().contains(a))
            .map(|a| ws.shown_agent(&a));
        let effective_agent = agent
            .clone()
            .unwrap_or_else(|| AgentId::from_key(&general.default_agent));
        let models = ws.models_with(&effective_agent, prefs.model.as_deref());
        let threads = ws
            .threads
            .iter()
            .filter(|t| t.project_id.as_deref() == Some(project.id.as_str()))
            .count();
        let path = project.path.clone();
        let pid = project.id.clone();

        // Which project these settings apply to.
        let w = self.workspace.clone();
        let chooser = h_flex()
            .gap(px(8.))
            .pb(px(24.))
            .text_size(px(text::BODY))
            .text_color(theme.muted_foreground)
            .child(t!("settings-project-for"))
            .child(picker(
                "project-chooser",
                Some(ui::project_badge(
                    &project.name,
                    &ui::ProjectLook::of(&prefs),
                    cx,
                )),
                project.label(),
                projects.iter().map(|p| (p.id.clone(), p.label())).collect(),
                Some(project.id.clone()),
                move |id: String, cx| {
                    w.update(cx, |ws, cx| {
                        ws.show_settings_project(id, cx);
                    })
                },
                cx,
            ))
            .into_any_element();

        // Icon: monogram, one of Trek's icons, or an image file.
        let w = self.workspace.clone();
        let p2 = path.clone();
        let icon_menu = Button::new("project-icon")
            .small()
            .outline()
            .label(t!("settings-project-icon-choose"))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                menu = menu.min_w(px(190.)).max_h(px(320.)).scrollable(true);
                for (key, icon) in ui::PROJECT_ICONS {
                    let (w, p) = (w.clone(), p2.clone());
                    let label = project_icon_name(key);
                    menu = menu.item(PopupMenuItem::new(label).icon(Icon::new(*icon)).on_click(
                        move |_, _, cx| {
                            let spec = format!("lucide:{key}");
                            w.update(cx, |ws, cx| set_project_icon(ws, &p, Some(spec), cx))
                        },
                    ));
                }
                menu
            });
        let view = cx.entity();
        let p2 = path.clone();
        let icon_file = Button::new("project-icon-file")
            .small()
            .outline()
            .label(t!("settings-choose-image"))
            .on_click(move |_, _, cx| {
                let p = p2.clone();
                view.update(cx, |this, cx| this.pick_project_image(p, cx))
            });
        let w = self.workspace.clone();
        let p2 = path.clone();
        let icon_reset = prefs.icon.is_some().then(|| {
            Button::new("project-icon-reset")
                .small()
                .ghost()
                .label(t!("settings-reset"))
                .on_click(move |_, _, cx| {
                    w.update(cx, |ws, cx| set_project_icon(ws, &p2, None, cx))
                })
        });
        // Colour: automatic (one picked from its name), or one of a few that stay apart.
        let colors = {
            let dark = cx.theme().mode.is_dark();
            let ring = cx.theme().foreground.opacity(0.75);
            let options = std::iter::once((None, t!("settings-project-color-automatic"))).chain(
                ui::PROJECT_COLORS
                    .iter()
                    .map(|(name, hue)| (Some(*hue), project_color_name(name))),
            );
            h_flex().gap(px(4.)).children(options.map(|(hue, name)| {
                let (w, p) = (self.workspace.clone(), path.clone());
                let id = SharedString::from(format!(
                    "project-color-{}",
                    hue.map_or("auto".to_string(), |h| h.to_string())
                ));
                let picked = prefs.color == hue;
                div()
                    .id(id)
                    .test_support()
                    .size(px(22.))
                    .p(px(2.))
                    .rounded_full()
                    .border_2()
                    .border_color(if picked {
                        ring
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .cursor_pointer()
                    .tip(name.clone())
                    .when(hue.is_none(), |el| el.mr(px(4.)))
                    .child({
                        let dot = div().size_full().rounded_full();
                        // Automatic shows the colour the name picks, ringed in the ink so it
                        // doesn't read as one more of the picks.
                        let fill =
                            dot.bg(ui::project_ink(ui::project_hue(&project.name, hue), dark));
                        match hue {
                            None => fill.border_2().border_color(cx.theme().background),
                            Some(_) => fill,
                        }
                    })
                    .on_click(move |_, _, cx| {
                        w.update(cx, |ws, cx| {
                            ws.update_project_prefs(&p, |pr| pr.color = hue, cx)
                        })
                    })
            }))
        };
        let reveal = {
            let p = path.clone();
            Button::new("project-reveal")
                .small()
                .outline()
                .label(t!("platform-show-in-file-manager"))
                .on_click(move |_, _, cx| cx.reveal_path(&p))
        };

        // New-thread defaults; "Trek default" clears the override.
        let w = self.workspace.clone();
        let p2 = path.clone();
        let mut agent_opts: Vec<(Option<AgentId>, String)> = vec![(
            None,
            t!(
                "settings-project-trek-default-is",
                value = AgentId::from_key(&general.default_agent).display_name()
            ),
        )];
        agent_opts.extend(agents.iter().map(|a| (Some(a.clone()), a.display_name())));
        let agent_picker = picker(
            "proj-agent",
            Some(ui::agent_logo(&effective_agent, px(14.), cx)),
            agent
                .as_ref()
                .map(|a| a.display_name())
                .unwrap_or_else(|| t!("settings-project-trek-default").into()),
            agent_opts,
            Some(agent.clone()),
            move |a: Option<AgentId>, cx| {
                w.update(cx, |ws, cx| {
                    ws.update_project_prefs(
                        &p2,
                        |pr| {
                            pr.agent = a.map(|a| a.key());
                            pr.model = None;
                        },
                        cx,
                    )
                })
            },
            cx,
        );
        let w = self.workspace.clone();
        let p2 = path.clone();
        let model_id = prefs
            .model
            .clone()
            .filter(|m| models.iter().any(|i| crate::composer::same_model(m, &i.id)));
        let mut model_opts: Vec<(Option<String>, String)> =
            vec![(None, t!("settings-general-model-default").into())];
        model_opts.extend(models.iter().map(|m| (Some(m.id.clone()), m.name.clone())));
        let model_picker = picker(
            "proj-model",
            None,
            model_id
                .as_ref()
                .and_then(|m| {
                    models
                        .iter()
                        .find(|i| crate::composer::same_model(m, &i.id))
                })
                .map(|m| m.name.clone())
                .unwrap_or_else(|| t!("settings-general-model-default").into()),
            model_opts,
            Some(model_id.clone()),
            move |m: Option<String>, cx| {
                w.update(cx, |ws, cx| {
                    ws.update_project_prefs(&p2, |pr| pr.model = m, cx)
                })
            },
            cx,
        );
        let w = self.workspace.clone();
        let p2 = path.clone();
        let mut effort_opts: Vec<(Option<Effort>, String)> = vec![(
            None,
            t!(
                "settings-project-trek-default-is",
                value = effort_label(general.default_effort)
            ),
        )];
        effort_opts.extend(
            [
                Effort::Low,
                Effort::Medium,
                Effort::High,
                Effort::XHigh,
                Effort::Max,
            ]
            .into_iter()
            .map(|e| (Some(e), effort_label(e))),
        );
        let effort_picker = picker(
            "proj-effort",
            None,
            prefs
                .effort
                .map(|e| effort_label(e))
                .unwrap_or_else(|| t!("settings-project-trek-default").into()),
            effort_opts,
            Some(prefs.effort),
            move |e: Option<Effort>, cx| {
                w.update(cx, |ws, cx| {
                    ws.update_project_prefs(&p2, |pr| pr.effort = e, cx)
                })
            },
            cx,
        );
        let w = self.workspace.clone();
        let p2 = path.clone();
        let mut hh_opts: Vec<(Option<HandHolding>, String)> = vec![(
            None,
            t!(
                "settings-project-trek-default-is",
                value = level_name(general.hand_holding)
            ),
        )];
        hh_opts.extend(
            HandHolding::ALL
                .into_iter()
                .filter(|h| unlocked || *h != HandHolding::FullAccess)
                .map(|h| (Some(h), level_name(h))),
        );
        let hh_picker = picker(
            "proj-hh",
            None,
            prefs
                .hand_holding
                .map(|h| level_name(h))
                .unwrap_or_else(|| t!("settings-project-trek-default").into()),
            hh_opts,
            Some(prefs.hand_holding),
            move |h: Option<HandHolding>, cx| {
                w.update(cx, |ws, cx| {
                    ws.update_project_prefs(&p2, |pr| pr.hand_holding = h, cx)
                })
            },
            cx,
        );

        // Where new threads run; worktrees need git.
        let w = self.workspace.clone();
        let p2 = path.clone();
        let run_in = ui::segmented(
            "proj-run-in",
            vec![
                (RunIn::Local, t!("composer-place-local")),
                (RunIn::Worktree, t!("composer-place-worktree")),
            ],
            prefs.run_in,
            move |r, _, cx| {
                w.update(cx, |ws, cx| {
                    ws.update_project_prefs(&p2, |pr| pr.run_in = r, cx)
                })
            },
            cx,
        );
        let mut new_thread_rows = vec![
            Self::row(t!("settings-general-agent"), "", agent_picker, cx),
            Self::row(t!("settings-general-model"), "", model_picker, cx),
            Self::row(t!("settings-general-effort"), "", effort_picker, cx),
            Self::row(t!("settings-project-level"), "", hh_picker, cx),
        ];
        if project.is_repo {
            new_thread_rows.push(Self::row(
                t!("settings-project-runs-in"),
                t!("settings-project-runs-in-note"),
                run_in,
                cx,
            ));
            new_thread_rows.push(Self::row(
                t!("settings-project-copy"),
                t!("settings-project-copy-note"),
                div()
                    .w(px(240.))
                    .child(Input::new(&self.worktree_copy).small()),
                cx,
            ));
        }
        // Its own Claude Code setup, if it has one: what it would run, and whether it may.
        self.workspace
            .update(cx, |ws, cx| ws.look_at_setup_on_screen(false, cx));
        let own_setup = match crate::project_setup::settings_rows(&self.workspace, &path, cx) {
            Some((says, buttons, lines)) => {
                let mut rows = vec![Self::row(t!("project-setup-row"), says, buttons, cx)];
                rows.extend(lines);
                v_flex()
                    .w_full()
                    .child(Self::heading(&t!("project-setup-heading"), cx))
                    .child(ui::group(rows, cx))
                    .into_any_element()
            }
            None => div().into_any_element(),
        };
        // What happens to a pull request's failing checks; it's about git projects' threads alike,
        // old and new.
        let pull_requests = if project.is_repo {
            let (w, p2) = (self.workspace.clone(), path.clone());
            v_flex()
                .w_full()
                .child(Self::heading(&t!("settings-project-pull-requests"), cx))
                .child(ui::group(
                    vec![Self::row(
                        t!("settings-project-checks"),
                        t!("settings-project-checks-note"),
                        Switch::new("proj-send-failed-checks")
                            .checked(prefs.send_failed_checks)
                            .on_click(move |on: &bool, _, cx| {
                                let on = *on;
                                w.update(cx, |ws, cx| {
                                    ws.update_project_prefs(
                                        &p2,
                                        |pr| pr.send_failed_checks = on,
                                        cx,
                                    )
                                })
                            }),
                        cx,
                    )],
                    cx,
                ))
                .into_any_element()
        } else {
            div().into_any_element()
        };

        // Actions: named commands, run in a terminal tab from the title bar's Run menu.
        let mut action_rows: Vec<AnyElement> = prefs
            .actions
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let (w, p2) = (self.workspace.clone(), path.clone());
                let (w2, cmd, root) = (self.workspace.clone(), a.command.clone(), path.clone());
                let controls = h_flex()
                    .gap(px(6.))
                    .child(
                        Button::new(SharedString::from(format!("action-run-{i}")))
                            .small()
                            .outline()
                            .icon(crate::assets::Lucide::Play)
                            .label(t!("settings-project-action-run"))
                            .on_click(move |_, _, cx| {
                                let (cmd, root) = (cmd.clone(), root.clone());
                                w2.update(cx, |ws, cx| ws.run_project_action(root, cmd, cx))
                            }),
                    )
                    .child(
                        Button::new(SharedString::from(format!("action-del-{i}")))
                            .small()
                            .ghost()
                            .label(t!("settings-remove"))
                            .on_click(move |_, _, cx| {
                                w.update(cx, |ws, cx| {
                                    ws.update_project_prefs(
                                        &p2,
                                        |pr| {
                                            if i < pr.actions.len() {
                                                pr.actions.remove(i);
                                            }
                                        },
                                        cx,
                                    )
                                })
                            }),
                    );
                Self::row(a.name.clone(), a.command.clone(), controls, cx)
            })
            .collect();
        let p2 = path.clone();
        action_rows.push(
            h_flex()
                .w_full()
                .py(px(12.))
                .gap(px(8.))
                .child(
                    div()
                        .w(px(160.))
                        .child(Input::new(&self.action_name).small()),
                )
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&self.action_command).small()),
                )
                .child(
                    Button::new("action-add")
                        .small()
                        .outline()
                        .icon(IconName::Plus)
                        .label(t!("connections-add"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let name = this.action_name.read(cx).value().trim().to_string();
                            let command = this.action_command.read(cx).value().trim().to_string();
                            if name.is_empty() || command.is_empty() {
                                crate::toast::push(window, t!("settings-project-action-empty"), cx);
                                return;
                            }
                            let p = p2.clone();
                            this.workspace.update(cx, |ws, cx| {
                                ws.update_project_prefs(
                                    &p,
                                    |pr| pr.actions.push(ProjectAction { name, command }),
                                    cx,
                                )
                            });
                            this.action_name
                                .update(cx, |s, cx| s.set_value("", window, cx));
                            this.action_command
                                .update(cx, |s, cx| s.set_value("", window, cx));
                        })),
                )
                .into_any_element(),
        );

        // Danger.
        let view = cx.entity().downgrade();
        let name = project.name.clone();
        let remove = Button::new("project-remove")
            .small()
            .outline()
            .icon(crate::assets::Lucide::Trash)
            .label(t!("sidebar-remove-project"))
            .on_click(move |_, window, cx| {
                let (view, pid, name) = (view.clone(), pid.clone(), name.clone());
                window.open_alert_dialog(cx, move |alert, _, _| {
                    let (view, pid) = (view.clone(), pid.clone());
                    alert
                        .title(t!("sidebar-remove-project-title", name = &name))
                        .description(t!("settings-project-remove-note"))
                        .confirm()
                        .ok_text(t!("sidebar-remove-project"))
                        .ok_variant(gpui_kit::component::button::ButtonVariant::Danger)
                        .on_ok(move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.remove_project(&pid, cx))
                            });
                            true
                        })
                });
            });

        vec![
            chooser,
            ui::group(
                vec![
                    Self::row(
                        t!("settings-project-name"),
                        t!("settings-project-name-note"),
                        div()
                            .w(px(240.))
                            .child(Input::new(&self.project_name).small()),
                        cx,
                    ),
                    Self::row(
                        t!("settings-project-icon"),
                        match prefs.icon.as_deref() {
                            None => t!("settings-project-icon-automatic"),
                            Some(s) if s.starts_with("file:") && icon_there == Some(false) => {
                                t!("settings-project-icon-gone")
                            }
                            Some(s) if s.starts_with("file:") => t!("settings-project-icon-yours"),
                            Some(_) => t!("settings-project-icon-trek"),
                        },
                        h_flex()
                            .gap(px(6.))
                            .child(ui::project_badge(
                                &project.name,
                                &ui::ProjectLook::of(&prefs),
                                cx,
                            ))
                            .child(div().w(px(4.)))
                            .children(icon_reset)
                            .child(icon_menu)
                            .child(icon_file),
                        cx,
                    ),
                    Self::row(
                        t!("settings-project-color"),
                        t!("settings-project-color-note"),
                        colors,
                        cx,
                    ),
                    Self::row(
                        t!("settings-project-folder"),
                        trek_core::paths::tildify(&path),
                        reveal,
                        cx,
                    ),
                ],
                cx,
            ),
            Self::heading(&t!("settings-verification"), cx),
            Self::note(&t!("settings-verification-note"), cx),
            ui::group(self.verification_rows(&project, cx), cx),
            Self::heading(&t!("settings-project-new-threads"), cx),
            Self::note(&t!("settings-project-new-threads-note"), cx),
            ui::group(new_thread_rows, cx),
            own_setup,
            pull_requests,
            Self::heading(&t!("settings-project-actions"), cx),
            Self::note(&t!("settings-project-actions-note"), cx),
            ui::group(action_rows, cx),
            Self::heading(&t!("settings-remove"), cx),
            ui::group(
                vec![Self::row(
                    t!("sidebar-remove-project"),
                    t!("settings-project-remove-what", count = threads),
                    remove,
                    cx,
                )],
                cx,
            ),
        ]
    }

    /// The project's verification skill: set it up, or how it stands, with Maintain and the
    /// weekly reminder.
    fn verification_rows(
        &mut self,
        project: &trek_core::store::Project,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let ws = self.workspace.read(cx);
        let path = project.path.clone();
        let now = trek_core::store::now_ms();
        let run = ws.verification_run(&path).map(|(id, maintain)| {
            (
                ws.thread(&id).map(|t| t.title.clone()).unwrap_or_default(),
                id,
                maintain,
            )
        });
        let open_run = |id: String, w: Entity<crate::workspace::Workspace>| {
            Button::new("verify-open-run")
                .small()
                .outline()
                .label(t!("toast-open-thread"))
                .on_click(move |_, _, cx| {
                    w.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx))
                })
        };
        let w = self.workspace.clone();
        let Some(v) = ws.verification(&path) else {
            let (desc, control) = match run {
                Some((title, id, _)) => (
                    t!("settings-verification-under-way", title = title),
                    open_run(id, w).into_any_element(),
                ),
                None => (
                    t!("settings-verification-none"),
                    Button::new("verify-setup")
                        .small()
                        .outline()
                        .icon(crate::assets::Lucide::BadgeCheck)
                        .label(t!("settings-verification-set-up"))
                        .on_click(move |_, _, cx| {
                            w.update(cx, |ws, cx| ws.start_verification(path.clone(), false, cx))
                        })
                        .into_any_element(),
                ),
            };
            return vec![Self::row(
                t!("settings-verification-skill"),
                desc,
                control,
                cx,
            )];
        };
        let due = trek_core::verification::due(&v, now);
        let age = v
            .maintained_at
            .map(|at| {
                let days = (now - at).max(0) / (24 * 60 * 60 * 1000);
                t!("settings-verification-maintained", days = days)
            })
            .unwrap_or_else(|| t!("settings-verification-never-maintained").into());
        let status = h_flex()
            .gap(px(6.))
            .child(div().size(px(6.)).rounded_full().bg(palette::emerald(cx)))
            .child(t!("settings-verification-ready"))
            .child(
                div()
                    .font_normal()
                    .text_color(if due { palette::caution(cx) } else { muted })
                    .child(format!("· {age}")),
            );
        let skill_dir = std::path::PathBuf::from(&v.skill);
        let shown = skill_dir
            .strip_prefix(&path)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| trek_core::paths::tildify(&skill_dir));
        let maintain = match run {
            Some((_, id, _)) => open_run(id, w.clone())
                .label(t!("settings-verification-maintaining"))
                .into_any_element(),
            None => {
                let (w, p) = (w.clone(), path.clone());
                Button::new("verify-maintain")
                    .small()
                    .outline()
                    .icon(IconName::Redo)
                    .label(t!("toast-maintain"))
                    .on_click(move |_, _, cx| {
                        w.update(cx, |ws, cx| ws.start_verification(p.clone(), true, cx))
                    })
                    .into_any_element()
            }
        };
        let reveal = Button::new("verify-reveal")
            .small()
            .ghost()
            .label(t!("connections-show"))
            .on_click(move |_, _, cx| cx.reveal_path(&skill_dir.join("SKILL.md")));
        let mut rows = vec![Self::row(
            status,
            t!(
                "settings-verification-where",
                name = &v.name,
                folder = &shown
            ),
            h_flex().gap(px(6.)).child(reveal).child(maintain),
            cx,
        )];
        if let Some(cli) = v.cli.clone() {
            // One in the skill's folder reads from there (`scripts/app`): the row above says where
            // that is. The whole command is in the tooltip, and copied.
            let short = cli
                .strip_prefix("./")
                .and_then(|c| c.strip_prefix(&format!("{shown}/")))
                .unwrap_or(&cli)
                .to_string();
            let (tip, copied) = (SharedString::from(cli.clone()), cli.clone());
            let chip = div()
                .id("verify-cli")
                .test_support()
                .min_w_0()
                .max_w(px(220.))
                .truncate()
                .px(px(8.))
                .py(px(4.))
                .rounded(px(crate::fluent::control(radius::CONTROL)))
                .bg(theme.foreground.opacity(0.06))
                .font_family(theme.mono_font_family.clone())
                .text_size(px(text::LABEL))
                .tip(tip.clone())
                .child(short);
            let copy = Button::new("verify-cli-copy")
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Copy).text_color(muted))
                .tooltip(t!("settings-verification-copy"))
                .on_click(move |_, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                    crate::toast::push(window, t!("settings-verification-copied"), cx);
                });
            rows.push(Self::row(
                t!("settings-verification-cli"),
                t!("settings-verification-cli-note"),
                h_flex().min_w_0().gap(px(2.)).child(chip).child(copy),
                cx,
            ));
        } else {
            // Without one, no turn can be marked Verified: say why, and what fixes it.
            rows.push(Self::row(
                t!("settings-verification-cli"),
                t!("settings-verification-no-cli-note"),
                div()
                    .id("verify-no-cli")
                    .test_support()
                    .text_size(px(text::BODY))
                    .text_color(muted)
                    .child(t!("settings-verification-no-cli")),
                cx,
            ));
        }
        let (w, p) = (self.workspace.clone(), path.clone());
        rows.push(Self::row(
            t!("settings-verification-remind"),
            t!("settings-verification-remind-note"),
            Switch::new("verify-remind")
                .checked(v.remind_weekly)
                .on_click(move |on: &bool, _, cx| {
                    let on = *on;
                    w.update(cx, |ws, cx| ws.set_verification_reminder(&p, on, cx))
                }),
            cx,
        ));
        rows
    }

    /// The name field follows the selected project (needs the window, so it runs from `render`).
    pub(super) fn sync_project_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let projects = ws.workspace_projects();
        let selected = ws
            .settings_project
            .as_ref()
            .and_then(|id| projects.iter().find(|p| &p.id == id))
            .or(projects.first())
            .map(|p| (p.id.clone(), p.name.clone(), p.path.clone()));
        let Some((id, name, path)) = selected else {
            return;
        };
        let switched = self.project_name_for.as_deref() != Some(id.as_str());
        let field = self.project_name.read(cx).value();
        let focused = self
            .project_name
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        if let Some(show) = name_to_show(&field, &name, focused, switched) {
            self.project_name
                .update(cx, |s, cx| s.set_value(show, window, cx));
        }
        if switched {
            let copy = self
                .workspace
                .read(cx)
                .project_prefs(&path)
                .worktree_copy
                .join(", ");
            self.project_name_for = Some(id);
            self.worktree_copy
                .update(cx, |s, cx| s.set_value(copy, window, cx));
        }
    }

    fn pick_project_image(&mut self, project: std::path::PathBuf, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("settings-project-icon-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(src) = paths.into_iter().next() else {
                return;
            };
            // Keep a copy in Trek's data folder so the icon survives the original moving. The
            // copy can be big, so it happens off the main thread.
            let dir = project_icons_dir();
            let copied = cx
                .background_executor()
                .spawn(async move { copy_icon_image(&src, &dir) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.workspace.update(cx, |ws, cx| match copied {
                    Ok(dest) => {
                        let spec = format!("file:{}", dest.display());
                        set_project_icon(ws, &project, Some(spec), cx);
                    }
                    Err(message) => cx.emit(crate::workspace::WorkspaceEvent::Toast {
                        message,
                        undo: None,
                    }),
                });
            });
        })
        .detach();
    }
}

/// What the Name field should be set to, if anything: the project's name when another project
/// was selected, or when the field is not being edited and has fallen out of step (a rename
/// done elsewhere, or an empty name that was refused).
fn name_to_show(field: &str, project: &str, focused: bool, switched: bool) -> Option<String> {
    (switched || (!focused && field != project)).then(|| project.to_string())
}

/// Where the copies of chosen project icon images live.
fn project_icons_dir() -> std::path::PathBuf {
    trek_core::paths::data_dir().join("project-icons")
}

/// What a project icon image may be, by extension.
const ICON_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "heic", "svg", "ico", "icns",
];
/// Bigger than this is not an icon.
const ICON_MAX_BYTES: u64 = 20 * 1024 * 1024;

/// Copy `src` into `dir` as the project's icon, if it is an image of a sensible size. The error
/// is what to tell the person.
fn copy_icon_image(
    src: &std::path::Path,
    dir: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| ICON_EXTENSIONS.contains(&e.as_str()))
        .ok_or_else(|| t!("settings-project-icon-not-image"))?;
    let size = std::fs::metadata(src)
        .map_err(|e| t!("settings-project-icon-unreadable", error = e.to_string()))?
        .len();
    if size > ICON_MAX_BYTES {
        return Err(t!("settings-project-icon-too-big").into());
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| t!("settings-project-icon-not-saved", error = e.to_string()))?;
    let dest = dir.join(format!("{}.{ext}", uuid_like()));
    std::fs::copy(src, &dest)
        .map_err(|e| t!("settings-project-icon-not-saved", error = e.to_string()))?;
    Ok(dest)
}

/// Delete the copy a `file:` icon points at, but only one Trek made in `dir`.
fn forget_icon_copy(spec: &str, dir: &std::path::Path) {
    let Some(file) = spec.strip_prefix("file:").map(std::path::Path::new) else {
        return;
    };
    let inside = file.starts_with(dir)
        && !file
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    if inside {
        let _ = std::fs::remove_file(file);
    }
}

/// Set (or with `None`, reset) a project's icon, and delete the image copy it replaces.
fn set_project_icon(
    ws: &mut crate::workspace::Workspace,
    project: &std::path::Path,
    icon: Option<String>,
    cx: &mut Context<crate::workspace::Workspace>,
) {
    let mut old = None;
    ws.update_project_prefs(
        project,
        |pr| old = std::mem::replace(&mut pr.icon, icon),
        cx,
    );
    if let Some(old) = old {
        forget_icon_copy(&old, &project_icons_dir());
    }
}

fn uuid_like() -> String {
    format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    )
}

/// The theme picker: a live preview tile for each theme, the current one ringed. `on_pick` saves
/// the choice; the tile puts the theme up at once (Settings › Appearance, onboarding).
pub(crate) fn theme_tiles(
    current: ThemeChoice,
    set: impl Fn(ThemeChoice, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    const TILE_W: f32 = 132.;
    /// Inside the tile's edge and mat.
    const PICTURE_W: f32 = TILE_W - 2. * (crate::themes::MAT + 1.);
    let mock = |bg: u32, side: u32, line: u32, accent: u32| {
        h_flex()
            .size_full()
            .bg(rgb(bg))
            .child(
                v_flex()
                    .w(px(30.))
                    .h_full()
                    .bg(rgb(side))
                    .p(px(6.))
                    .gap(px(4.))
                    .children(
                        (0..3).map(move |_| div().h(px(3.)).w_full().rounded_full().bg(rgb(line))),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .p(px(8.))
                    .gap(px(4.))
                    .child(div().h(px(3.)).w(px(46.)).rounded_full().bg(rgb(line)))
                    .child(div().h(px(3.)).w(px(34.)).rounded_full().bg(rgb(line)))
                    .child(
                        div()
                            .mt_auto()
                            .h(px(10.))
                            .w_full()
                            // scale: ok, the composer in a theme's miniature
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgb(line))
                            .child(
                                div()
                                    .ml_auto()
                                    .mr(px(2.))
                                    .mt(px(2.))
                                    .size(px(4.))
                                    // scale: ok, Send in a theme's miniature
                                    .rounded(px(1.))
                                    .bg(rgb(accent)),
                            ),
                    ),
            )
            .into_any_element()
    };
    let options = [
        (ThemeChoice::System, t!("platform-match-theme")),
        (ThemeChoice::Night, t!("settings-theme-night")),
        (ThemeChoice::Paper, t!("settings-theme-paper")),
    ];
    h_flex()
        .gap(px(12.))
        .children(options.into_iter().map(|(choice, label)| {
            let selected = choice == current;
            let set = set.clone();
            // A Trek theme's own Night and Paper while one is on screen (`themes`).
            let night = crate::themes::mode_tile(true, cx)
                .unwrap_or((0x0A101C, 0x0E1524, 0x25334C, 0xFF7A3D));
            let paper = crate::themes::mode_tile(false, cx)
                .unwrap_or((0xFAFBFD, 0xEEF1F6, 0xCAD0DB, 0xEE5A24));
            let preview = match choice {
                ThemeChoice::Night => mock(night.0, night.1, night.2, night.3),
                ThemeChoice::Paper => mock(paper.0, paper.1, paper.2, paper.3),
                ThemeChoice::System => h_flex()
                    .size_full()
                    .child(
                        div().w(relative(0.5)).h_full().overflow_hidden().child(
                            div()
                                .w(px(PICTURE_W))
                                .h_full()
                                .child(mock(paper.0, paper.1, paper.2, paper.3)),
                        ),
                    )
                    .child(
                        div().w(relative(0.5)).h_full().overflow_hidden().child(
                            // The same picture's other half, as the theme tiles have it.
                            div()
                                .w(px(PICTURE_W))
                                .h_full()
                                .ml(px(-PICTURE_W / 2.))
                                .child(mock(night.0, night.1, night.2, night.3)),
                        ),
                    )
                    .into_any_element(),
            };
            v_flex()
                .id(SharedString::from(format!("theme-{choice:?}")))
                .gap(px(8.))
                .cursor_pointer()
                .child(
                    div()
                        .w(px(TILE_W))
                        .h(px(84.))
                        .p(px(crate::themes::MAT))
                        .rounded(px(crate::fluent::control(radius::BUTTON)))
                        .overflow_hidden()
                        .border_1()
                        .border_color(if selected {
                            theme.foreground.opacity(0.9)
                        } else {
                            theme.foreground.opacity(0.1)
                        })
                        // Inside the edge: an outer one fills the whole frame, mat and all.
                        .when(selected, |el| {
                            el.shadow(vec![BoxShadow {
                                color: theme.foreground.opacity(0.9),
                                offset: point(px(0.), px(0.)),
                                blur_radius: px(0.),
                                spread_radius: px(2.),
                                inset: true,
                            }])
                        })
                        .child(preview),
                )
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .text_color(if selected {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .child(label),
                )
                .on_click(move |_, window, cx| {
                    set(choice, window, cx);
                    crate::set_theme(choice, window, cx);
                })
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{copy_icon_image, forget_icon_copy, name_to_show};

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trek-icon-{name}-{}-{}",
            std::process::id(),
            super::uuid_like()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_name_field_goes_back_to_the_projects_name_when_it_is_left() {
        // Cleared and left: the rename was refused, so the old name comes back.
        assert_eq!(
            name_to_show("", "Trek", false, false).as_deref(),
            Some("Trek")
        );
        // Renamed elsewhere while the field sat there.
        assert_eq!(
            name_to_show("Old", "New", false, false).as_deref(),
            Some("New")
        );
        // Another project selected.
        assert_eq!(name_to_show("A", "B", true, true).as_deref(), Some("B"));
        // Being typed in, or already right: left alone.
        assert_eq!(name_to_show("", "Trek", true, false), None);
        assert_eq!(name_to_show("Trek", "Trek", false, false), None);
    }

    #[test]
    fn only_images_of_a_sensible_size_are_copied_as_icons() {
        let root = scratch("copy");
        let dir = root.join("project-icons");
        let png = root.join("Badge.PNG");
        std::fs::write(&png, b"not really a png").unwrap();
        let copy = copy_icon_image(&png, &dir).expect("an image is copied");
        assert!(copy.starts_with(&dir));
        assert_eq!(copy.extension().and_then(|e| e.to_str()), Some("png"));
        assert!(copy.exists());

        let video = root.join("clip.mov");
        std::fs::write(&video, b"video").unwrap();
        assert!(copy_icon_image(&video, &dir).is_err(), "not an image");
        let bare = root.join("noextension");
        std::fs::write(&bare, b"x").unwrap();
        assert!(copy_icon_image(&bare, &dir).is_err(), "no extension");

        let big = root.join("big.png");
        let file = std::fs::File::create(&big).unwrap();
        file.set_len(super::ICON_MAX_BYTES + 1).unwrap();
        assert!(copy_icon_image(&big, &dir).is_err(), "over 20 MB");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "only the png");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_replaced_icon_copy_is_deleted_but_only_inside_the_icons_folder() {
        let root = scratch("forget");
        let dir = root.join("project-icons");
        std::fs::create_dir_all(&dir).unwrap();
        let ours = dir.join("1.png");
        let theirs = root.join("photo.png");
        std::fs::write(&ours, b"x").unwrap();
        std::fs::write(&theirs, b"x").unwrap();

        forget_icon_copy(&format!("file:{}", theirs.display()), &dir);
        assert!(theirs.exists(), "a file outside the folder stays");
        let sneaky = dir.join("..").join("photo.png");
        forget_icon_copy(&format!("file:{}", sneaky.display()), &dir);
        assert!(theirs.exists(), "so does one reached through ..");
        forget_icon_copy("lucide:folder", &dir);
        assert!(ours.exists(), "a built-in icon names no file");
        forget_icon_copy(&format!("file:{}", ours.display()), &dir);
        assert!(!ours.exists(), "the copy goes");
        let _ = std::fs::remove_dir_all(&root);
    }
}
