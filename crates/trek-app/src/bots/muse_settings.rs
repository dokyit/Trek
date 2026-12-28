//! Muse using Trek, in Muse's settings: the steps that connect it, how the line stands, and what
//! it may do (`workspace::muse_control`, docs/muse.md).

use super::{BotsView, caption, control_row, section};
use crate::scale::{radius, text};
use crate::ui;
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::muse_control::{self as control, Control, Mode};
use trek_core::bots::{Bot, muse_link::State, reply};
use trek_i18n::{Said, said, t};

/// Put Muse's key on the clipboard, and clear it after a minute if it's still there. On macOS it's
/// kept from clipboard history too.
fn copy_key(key: String, cx: &mut App) {
    #[cfg(target_os = "macos")]
    crate::settings_view::passwords::copy_concealed(&key, cx);
    #[cfg(not(target_os = "macos"))]
    crate::settings_view::copy_for_a_minute(&key, cx);
}

/// Over a message Muse sent, where the user's have nothing.
pub(crate) fn from_muse(ws: &Workspace, ix: usize, cx: &App) -> AnyElement {
    h_flex()
        .id(("from-muse", ix))
        .test_support()
        .gap(px(6.))
        .text_size(px(text::LABEL))
        .text_color(cx.theme().muted_foreground)
        .children(ws.muse_bot().map(|b| super::avatar(b, 16.)))
        .child(t!("bot-from-muse"))
        .into_any_element()
}

/// How the line stands, in words, and whether that's good, wrong, or on its way.
pub(crate) fn words(state: &State) -> (Said, Option<bool>) {
    match state {
        State::Connecting => (said!("bot-muse-connecting"), None),
        State::Connected => (said!("connections-connected"), Some(true)),
        State::Refused => (said!("bot-muse-refused"), Some(false)),
        State::Locked => (said!("bot-muse-locked"), None),
        State::NotThere => (said!("bot-muse-not-there"), Some(false)),
        State::Unreachable(why) => (said!("bot-muse-unreachable", why = why), Some(false)),
        State::Replaced => (said!("bot-muse-replaced"), Some(false)),
    }
}

impl BotsView {
    /// Muse's part of its settings: Trek, as Muse's tool.
    pub(super) fn muse_control_section(
        &self,
        bot: &Bot,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = vec![section(t!("bot-muse-control"), cx)];
        match bot.control.as_ref().filter(|c| c.on) {
            None => out.extend(self.muse_steps(cx)),
            Some(c) => {
                out.extend(self.muse_line(c, cx));
                out.extend(self.muse_access(c, cx));
            }
        }
        out
    }

    /// What it takes to connect them.
    fn muse_steps(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ready = self.muse_has_address(cx);
        let mut out = vec![control_row(
            t!("bot-muse-step-deploy"),
            t!("bot-muse-step-deploy-note"),
            self.deploy_buttons(!ready, cx),
            cx,
        )];
        out.extend(self.deploy_view(cx));
        out.extend([
            v_flex()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .child(match ready {
                            true => t!("bot-muse-step-check"),
                            false => t!("bot-muse-step-address"),
                        }),
                )
                .child(
                    div()
                        .id("muse-worker")
                        .test_support()
                        .child(self.fields.worker.view(t!("bot-muse-worker"))),
                )
                .into_any_element(),
            h_flex()
                .w_full()
                .items_start()
                .gap(px(8.))
                .child(
                    Button::new("muse-on")
                        .small()
                        .map(|b| if ready { b.primary() } else { b.outline() })
                        .label(t!("bot-muse-turn-on"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let address = this.fields.worker.value(cx);
                            this.muse_turn_on(&address, cx);
                        })),
                )
                .children(self.muse_error(cx))
                .into_any_element(),
        ]);
        out
    }

    /// What went wrong with the last press, beside the button (it wraps there).
    fn muse_error(&self, cx: &App) -> Option<AnyElement> {
        let error = self.replies_error.clone()?;
        let error = div()
            .id("muse-error")
            .test_support()
            .flex_1()
            .min_w_0()
            .pt(px(2.))
            .text_size(px(text::LABEL))
            .text_color(crate::palette::failed(cx))
            .child(error.shown().into_owned());
        Some(error.into_any_element())
    }

    /// How the line stands, and what to give Muse.
    fn muse_line(&self, c: &Control, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (state, test) = {
            let muse = &self.workspace.read(cx).bots.muse;
            (muse.state.clone(), muse.test.clone())
        };
        let state = state.unwrap_or(State::Connecting);
        let (said, good) = words(&state);
        let muted = cx.theme().muted_foreground;
        let connected = state == State::Connected;
        let tone = match good {
            Some(true) => cx.theme().success,
            Some(false) => crate::palette::failed(cx),
            None => muted,
        };
        let status = h_flex()
            .id("muse-state")
            .test_support()
            .w_full()
            .gap(px(8.))
            .child(div().flex_none().size(px(7.)).rounded_full().bg(tone))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_weight(FontWeight::MEDIUM)
                            .child(said.shown().into_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(muted)
                            .child(reply::host(&c.worker)),
                    ),
            )
            .when(state == State::Refused, |el| {
                el.child(self.deploy_buttons(true, cx))
            })
            .when(state == State::Locked, |el| {
                el.child(
                    Button::new("muse-unlock")
                        .small()
                        .primary()
                        .label(t!("managers-allow-access"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.muse_unlock(cx));
                        })),
                )
            })
            .child(
                Button::new("muse-off")
                    .small()
                    .outline()
                    .label(t!("bot-muse-turn-off"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.replies_error = None;
                        this.deploy = None;
                        this.workspace.update(cx, |ws, cx| ws.muse_off(cx));
                    })),
            )
            .into_any_element();

        let message = control::message_for_muse(&c.worker);
        let give = [
            control_row(
                t!("bot-muse-message"),
                t!("bot-muse-message-note"),
                Button::new("muse-copy-message")
                    .small()
                    .outline()
                    .label(t!("connections-copy"))
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(message.clone()))
                    })
                    .into_any_element(),
                cx,
            ),
            control_row(
                t!("settings-icon-key"),
                t!("bot-muse-key-note"),
                h_flex()
                    .gap(px(6.))
                    .child(
                        Button::new("muse-replace")
                            .small()
                            .ghost()
                            .label(t!("managers-key-replace"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let done =
                                    this.workspace.update(cx, |ws, cx| ws.muse_replace_keys(cx));
                                this.replies_error = done.err();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("muse-copy-key")
                            .small()
                            .outline()
                            .label(t!("connections-copy"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(key) = this.workspace.read(cx).muse_key() {
                                    copy_key(key, cx);
                                }
                            })),
                    )
                    .into_any_element(),
                cx,
            ),
            control_row(
                t!("bot-muse-always"),
                t!("bot-muse-always-note"),
                div()
                    .id("muse-always-allow")
                    .test_support()
                    .into_any_element(),
                cx,
            ),
            control_row(
                t!("bot-muse-test"),
                match &test {
                    None => t!("bot-muse-test-note"),
                    Some(None) => t!("bot-muse-testing"),
                    Some(Some(Ok(took))) => {
                        t!("bot-muse-test-took", ms = took.as_millis() as u64)
                    }
                    Some(Some(Err(why))) => why.shown().into_owned(),
                },
                Button::new("muse-test")
                    .small()
                    .outline()
                    .label(t!("bot-muse-test"))
                    .loading(test == Some(None))
                    .disabled(!connected)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| ws.muse_test(cx));
                    }))
                    .into_any_element(),
                cx,
            ),
        ];
        std::iter::once(status)
            .chain(self.deploy_view(cx))
            .chain(give)
            .chain(self.muse_error(cx))
            .collect()
    }

    /// What it may do, and where.
    fn muse_access(&self, c: &Control, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.clone();
        let modes = Mode::ALL
            .map(|m| (m, m.label().shown().into_owned()))
            .to_vec();
        let mut out = vec![
            section(t!("bot-muse-may"), cx),
            // In a row, so it's as wide as its words.
            h_flex()
                .id("muse-mode")
                .test_support()
                .child(ui::segmented(
                    "muse-mode-pick",
                    modes,
                    c.mode,
                    move |mode, _, cx| ws.update(cx, |ws, cx| ws.muse_set_mode(mode, cx)),
                    cx,
                ))
                .into_any_element(),
            caption(
                match c.mode {
                    Mode::Read => t!("bot-muse-may-read"),
                    Mode::Ask => t!("bot-muse-may-ask"),
                    Mode::Run => {
                        t!("bot-muse-may-run")
                    }
                },
                cx,
            ),
            section(t!("bot-muse-reads"), cx),
            caption(t!("bot-muse-reads-note"), cx),
        ];
        let all = Switch::new("muse-all-projects")
            .checked(c.all_projects)
            .small()
            .on_click(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.workspace
                    .update(cx, |ws, cx| ws.muse_set_all_projects(on, cx));
            }));
        out.push(self.muse_row(
            "muse-all-projects-row",
            t!("sidebar-all-projects"),
            t!("bot-muse-all-projects-note"),
            all,
            cx,
        ));
        let projects: Vec<_> = (self.workspace.read(cx).workspace_projects())
            .into_iter()
            .map(|p| (p.name.clone(), p.path.clone()))
            .collect();
        // With all of them on there's nothing to pick; the picks are kept for when it's off.
        for (n, (name, path)) in projects.into_iter().enumerate() {
            if c.all_projects {
                break;
            }
            let on = Switch::new(("muse-project", n))
                .checked(c.allows(&path))
                .small()
                .on_click(cx.listener({
                    let path = path.clone();
                    move |this, on: &bool, _, cx| {
                        let on = *on;
                        this.workspace
                            .update(cx, |ws, cx| ws.muse_set_project(&path, on, cx));
                    }
                }));
            let place = trek_core::paths::tildify(&path);
            out.push(self.muse_row(("muse-project-row", n), name, place, on, cx));
        }
        let notes = Switch::new("muse-notes")
            .checked(c.notes)
            .small()
            .on_click(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.workspace
                    .update(cx, |ws, cx| ws.muse_set_notes(on, cx));
            }));
        out.push(self.muse_row(
            "muse-notes-row",
            t!("sidebar-notes"),
            t!("bot-muse-notes-note"),
            notes,
            cx,
        ));
        out
    }

    /// Something Muse may be let into, and its switch.
    fn muse_row(
        &self,
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        about: impl Into<SharedString>,
        on: Switch,
        cx: &App,
    ) -> AnyElement {
        v_flex()
            .id(id)
            .test_support()
            .w_full()
            .p(px(12.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(cx.theme().foreground.opacity(0.08))
            .child(control_row(name, about, on.into_any_element(), cx))
            .into_any_element()
    }
}
