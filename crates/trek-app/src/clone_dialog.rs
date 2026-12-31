//! The Clone from GitHub dialog: one for the sidebar's Add project menu and the draft's project
//! chip. It starts empty with the cursor in its field, Enter clones, and an empty field says what
//! it wants instead of closing. It says which folder the clone goes into, the last one used to
//! start with, and Choose… picks another.

use crate::scale::{text, to_rems};
use crate::ui::Tip as _;
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use trek_i18n::{Said, said, t};

/// Open the dialog over `window`.
pub fn open(workspace: Entity<Workspace>, window: &mut Window, cx: &mut App) {
    let form = cx.new(|cx| CloneForm::new(workspace, window, cx));
    let focus = form.clone();
    window.defer(cx, move |window, cx| {
        focus.update(cx, |f, cx| f.input.update(cx, |i, cx| i.focus(window, cx)))
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title(t!("clone-title")).child(form.clone())
    });
}

struct CloneForm {
    workspace: Entity<Workspace>,
    input: Entity<InputState>,
    /// The folder the clone's own folder is made in.
    into: PathBuf,
    /// Why Clone did nothing; typing again clears it.
    error: Option<Said>,
    _subscription: Subscription,
}

impl CloneForm {
    fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let _subscription = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                InputEvent::Change if this.error.take().is_some() => cx.notify(),
                _ => {}
            },
        );
        let into = workspace.read(cx).clone_folder();
        Self {
            workspace,
            input,
            into,
            error: None,
            _subscription,
        }
    }

    /// Pick another folder to clone into.
    fn choose(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("asc-choose").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.into = folder;
                cx.notify();
            });
        })
        .detach();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = self.input.read(cx).value().trim().to_string();
        if spec.is_empty() {
            self.error = Some(said!("clone-wants"));
            cx.notify();
            return;
        }
        let into = self.into.clone();
        self.workspace
            .update(cx, |ws, cx| ws.clone_repo(spec, into, cx));
        window.close_dialog(cx);
    }
}

/// How many characters of the folder the form shows before it cuts the front by folders.
const CLONE_PATH_CHARS: usize = 44;

impl Render for CloneForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::keep_placeholder(&self.input, t!("clone-repository"), window, cx);
        let theme = cx.theme().clone();
        v_flex()
            .gap_2()
            .child(Input::new(&self.input))
            .when_some(self.error.as_ref(), |el, error| {
                el.child(
                    div()
                        .id("clone-error")
                        .test_support()
                        .text_size(to_rems(text::LABEL))
                        .text_color(theme.danger)
                        .child(error.shown().into_owned()),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .pt_2()
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme.muted_foreground)
                            .child(t!("clone-into")),
                    )
                    .child(
                        div()
                            .id("clone-into")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            // The folder's own name is at the end, so a long path loses its
                            // front: "…/Developer/repositories". Cut by folders, as the palette's
                            // hints are; the start-ellipsis is only for a column still narrower.
                            .text_ellipsis_start()
                            .tip(trek_core::paths::tildify(&self.into))
                            .child(crate::command_palette::path_tail(
                                &trek_core::paths::tildify(&self.into),
                                CLONE_PATH_CHARS,
                            )),
                    )
                    .child(
                        Button::new("choose-clone-folder")
                            .small()
                            .outline()
                            .label(t!("managers-choose"))
                            .on_click(cx.listener(|this, _, _, cx| this.choose(cx))),
                    ),
            )
            .child(
                div()
                    .text_size(to_rems(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(t!("clone-login-note")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .pt_2()
                    .child(
                        Button::new("cancel-clone")
                            .small()
                            .ghost()
                            .label(t!("connections-cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("do-clone")
                            .small()
                            .primary()
                            .label(t!("clone-submit"))
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            )
    }
}
