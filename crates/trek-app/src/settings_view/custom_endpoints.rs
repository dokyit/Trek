//! Settings › Models, its third part: servers the user added themselves, anything that speaks
//! OpenAI's Chat Completions (a company's gateway, LiteLLM, vLLM, Ollama on another computer).
//! One row each, with what asking it for its models found; a form to add one or change its name,
//! key and typed models. Its address stays (a key saved for one address never goes to another), so
//! a new address is a new endpoint. The work is `workspace::custom_endpoints`.

use super::SettingsView;
use super::connections::Tone;
use crate::ui;
use crate::workspace::SettingsSection;
use crate::workspace::custom_endpoints::EndpointStatus;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::AgentId;
use trek_core::custom_endpoint as ce;
use trek_i18n::{Said, t};

/// The form that adds an endpoint or changes one, while it's open.
pub(super) struct EndpointForm {
    /// The endpoint being changed; `None` while a new one is added.
    pub id: Option<String>,
    /// What the last Save or Add said was wrong, in a sentence.
    pub error: Option<Said>,
}

/// The form's fields, made each time the form opens.
pub(super) struct EndpointInputs {
    pub name: Entity<InputState>,
    pub address: Entity<InputState>,
    pub key: Entity<InputState>,
    pub models: Entity<InputState>,
    /// Return in any field saves the form.
    _enter: Vec<Subscription>,
}

impl EndpointInputs {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsView>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let address = cx.new(|cx| InputState::new(window, cx));
        let key = cx.new(|cx| InputState::new(window, cx).masked(true));
        let models = cx.new(|cx| InputState::new(window, cx));
        let _enter = [&name, &address, &key, &models]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(
                    input,
                    window,
                    |this: &mut SettingsView, _, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::PressEnter { .. }) {
                            this.save_endpoint(window, cx);
                        }
                    },
                )
            })
            .collect();
        Self {
            name,
            address,
            key,
            models,
            _enter,
        }
    }

    /// The fields' placeholders in the language of now: the form stays open while another page of
    /// Settings changes it.
    pub(super) fn keep_hints(&self, window: &mut Window, cx: &mut App) {
        for (input, text) in [
            (&self.name, t!("endpoint-name-example")),
            (&self.address, t!("endpoint-address-example")),
            (&self.key, t!("endpoint-key-hint")),
            (&self.models, t!("endpoint-models-example")),
        ] {
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(&text);
            ui::keep_placeholder(input, text, window, cx);
        }
    }
}

impl SettingsView {
    pub(super) fn custom_endpoints_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.read(cx);
        let endpoints = ws.custom_endpoints().to_vec();
        let statuses: Vec<Option<EndpointStatus>> = endpoints
            .iter()
            .map(|e| ws.custom_status.get(&e.id).cloned())
            .collect();
        let mut out = vec![self.section(
            Some(SettingsSection::CustomEndpoints),
            &t!("endpoint-title"),
            &t!("endpoint-note"),
            cx,
        )];
        let editing = self.endpoint_form.as_ref().and_then(|f| f.id.clone());
        let adding = self.endpoint_form.as_ref().is_some_and(|f| f.id.is_none());
        let mut rows: Vec<AnyElement> = vec![];
        for (e, status) in endpoints.iter().zip(statuses) {
            let id = e.id.clone();
            let (words, detail, tone) = match &status {
                Some(s) => {
                    let (words, bad) = s.words();
                    let tone = match (s, bad) {
                        (_, true) => Tone::Bad,
                        (EndpointStatus::Works(_), _) => Tone::Good,
                        (EndpointStatus::NoList, _) => Tone::NeedsYou,
                        _ => Tone::Quiet,
                    };
                    (words, Some(ce::place(&e.base_url)), tone)
                }
                None => (ce::place(&e.base_url), None, Tone::Quiet),
            };
            let title = Self::model_title(
                &AgentId::Direct(id.clone()),
                e.name.clone(),
                Self::status_line(
                    SharedString::from(format!("endpoint-{id}-status")),
                    tone,
                    words,
                    detail,
                    cx,
                ),
                cx,
            );
            let open = editing.as_deref() == Some(id.as_str());
            let control = h_flex()
                .gap(px(6.))
                .child(
                    Button::new(SharedString::from(format!("endpoint-{id}-check")))
                        .small()
                        .ghost()
                        .label(t!("endpoint-check"))
                        .on_click({
                            let id = id.clone();
                            cx.listener(move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.check_custom_endpoint(&id, None, cx));
                            })
                        }),
                )
                .child(
                    Button::new(SharedString::from(format!("endpoint-{id}-edit")))
                        .small()
                        .outline()
                        .label(if open {
                            t!("endpoint-close")
                        } else {
                            t!("connections-edit")
                        })
                        .on_click({
                            let id = id.clone();
                            cx.listener(move |this, _, window, cx| {
                                if open {
                                    this.endpoint_form = None;
                                } else {
                                    this.open_endpoint_form(Some(id.clone()), window, cx);
                                }
                                cx.notify();
                            })
                        }),
                );
            rows.push(Self::row(title, "", control, cx));
            if open {
                rows.extend(self.endpoint_form_rows(Some(e), cx));
            }
        }
        if adding {
            rows.extend(self.endpoint_form_rows(None, cx));
        } else if self.endpoint_form.is_none() {
            rows.push(Self::row(
                if endpoints.is_empty() {
                    t!("endpoint-none")
                } else {
                    t!("endpoint-another")
                },
                "",
                Button::new("endpoint-add")
                    .small()
                    .outline()
                    .label(t!("endpoint-add"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_endpoint_form(None, window, cx);
                        cx.notify();
                    })),
                cx,
            ));
        }
        out.push(ui::group(rows, cx));
        out
    }

    /// The form's rows, for a new endpoint (`None`) or `existing`.
    fn endpoint_form_rows(
        &self,
        existing: Option<&trek_core::settings::CustomEndpoint>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(inputs) = self.endpoint_inputs.as_ref() else {
            return vec![];
        };
        let field = |input: &Entity<InputState>| {
            div()
                .w(px(360.))
                .child(Input::new(input).small())
                .into_any_element()
        };
        let mut rows = vec![Self::row(
            t!("managers-key-name"),
            t!("endpoint-name-note"),
            field(&inputs.name),
            cx,
        )];
        rows.push(match existing {
            // A key saved for an address is never sent to another: a new address is a new one.
            Some(e) => Self::row(
                t!("passwords-address"),
                t!("endpoint-address-fixed"),
                div()
                    .w(px(360.))
                    .text_size(px(crate::scale::text::BODY))
                    .child(e.base_url.clone()),
                cx,
            ),
            None => Self::row(
                t!("passwords-address"),
                t!("endpoint-address-note"),
                field(&inputs.address),
                cx,
            ),
        });
        rows.push(Self::row(
            t!("endpoint-key"),
            if existing.is_some() {
                t!("endpoint-key-note-saved")
            } else {
                t!("endpoint-key-note")
            },
            field(&inputs.key),
            cx,
        ));
        rows.push(Self::row(
            t!("endpoint-models"),
            t!("endpoint-models-note"),
            field(&inputs.models),
            cx,
        ));
        let error = self.endpoint_form.as_ref().and_then(|f| f.error.clone());
        let id = existing.map(|e| e.id.clone());
        let buttons = h_flex()
            .gap(px(6.))
            .child(
                Button::new("endpoint-save")
                    .small()
                    .label(if id.is_some() {
                        t!("connections-save")
                    } else {
                        t!("connections-add")
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.save_endpoint(window, cx))),
            )
            .child(
                Button::new("endpoint-cancel")
                    .small()
                    .ghost()
                    .label(t!("connections-cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.endpoint_form = None;
                        cx.notify();
                    })),
            )
            .when_some(id.clone(), |el, id| {
                el.child(
                    Button::new("endpoint-remove-key")
                        .small()
                        .ghost()
                        .destructive()
                        .label(t!("endpoint-remove-key"))
                        .on_click({
                            let id = id.clone();
                            cx.listener(move |this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.remove_custom_key(&id, cx).detach();
                                });
                            })
                        }),
                )
                .child(
                    Button::new("endpoint-remove")
                        .small()
                        .ghost()
                        .destructive()
                        .label(t!("endpoint-remove"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.confirm_remove_endpoint(&id, window, cx);
                        })),
                )
            });
        rows.push(Self::row(
            v_flex().child(match error {
                Some(why) => Self::status_line(
                    "endpoint-error",
                    Tone::Bad,
                    why.shown().into_owned(),
                    None,
                    cx,
                ),
                None => div().into_any_element(),
            }),
            "",
            buttons,
            cx,
        ));
        rows
    }

    /// Ask before removing endpoint `id`: its key goes, and its threads can't continue.
    fn confirm_remove_endpoint(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let ws = self.workspace.clone();
        let view = cx.entity().downgrade();
        let id = id.to_string();
        let name = ws
            .read(cx)
            .custom_endpoints()
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.name.clone())
            .unwrap_or_default();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (ws, view, id) = (ws.clone(), view.clone(), id.clone());
            alert
                .title(t!("endpoint-remove-title", name = &name))
                .description(t!("endpoint-remove-note"))
                .confirm()
                .ok_text(t!("settings-remove"))
                .on_ok(move |_, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.endpoint_form = None;
                        cx.notify();
                    });
                    ws.update(cx, |ws, cx| ws.remove_custom_endpoint(&id, cx).detach());
                    true
                })
        });
    }

    /// Open the form, empty for a new endpoint or filled from endpoint `id`.
    pub(super) fn open_endpoint_form(
        &mut self,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.endpoint_inputs = Some(EndpointInputs::new(window, cx));
        let existing = id.as_deref().and_then(|id| {
            self.workspace
                .read(cx)
                .custom_endpoints()
                .iter()
                .find(|e| e.id == id)
                .cloned()
        });
        let Some(inputs) = self.endpoint_inputs.as_ref() else {
            return;
        };
        let (name, address, models) = match &existing {
            Some(e) => (e.name.clone(), e.base_url.clone(), e.models.join(", ")),
            None => Default::default(),
        };
        inputs
            .name
            .update(cx, |s, cx| s.set_value(name, window, cx));
        inputs
            .address
            .update(cx, |s, cx| s.set_value(address, window, cx));
        inputs
            .models
            .update(cx, |s, cx| s.set_value(models, window, cx));
        // The cursor starts in the name.
        inputs.name.update(cx, |s, cx| s.focus(window, cx));
        self.endpoint_form = Some(EndpointForm { id, error: None });
        cx.notify();
    }

    /// Add the endpoint typed in the form, or save what was changed in the one it holds.
    pub(super) fn save_endpoint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(form), Some(inputs)) =
            (self.endpoint_form.as_ref(), self.endpoint_inputs.as_ref())
        else {
            return;
        };
        let id = form.id.clone();
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let (name, address, key, models) = (
            read(&inputs.name),
            read(&inputs.address),
            read(&inputs.key),
            read(&inputs.models),
        );
        match id {
            None => {
                let added = self.workspace.update(cx, |ws, cx| {
                    ws.add_custom_endpoint(&name, &address, &key, &models, cx)
                });
                match added {
                    Ok(_) => {
                        self.endpoint_form = None;
                        crate::toast::push(window, t!("endpoint-added"), cx);
                    }
                    Err(why) => {
                        if let Some(f) = self.endpoint_form.as_mut() {
                            f.error = Some(why);
                        }
                    }
                }
            }
            Some(id) => {
                self.workspace.update(cx, |ws, cx| {
                    ws.edit_custom_endpoint(&id, &name, &models, cx);
                    if !key.is_empty() {
                        ws.save_custom_key(&id, &key, cx);
                    } else {
                        ws.check_custom_endpoint(&id, None, cx);
                    }
                });
                self.endpoint_form = None;
                crate::toast::push(window, t!("link-saved"), cx);
            }
        }
        cx.notify();
    }
}
