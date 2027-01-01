//! A message to a computer that doesn't answer, when it may be asleep and can be woken: send
//! leaves the draft as it is, and a line over it asks whether to wake the computer and send then.
//! Once it's awake the message goes by itself. A draft that's changed, put away or cancelled
//! meanwhile isn't sent; the computer is woken all the same.

use super::Composer;
use crate::attachments::Attaching as _;
use crate::scale::{space, text};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use trek_core::settings::FollowUp;
use trek_i18n::t;

/// A message waiting for its computer.
pub(super) struct MachineWake {
    host: String,
    /// Where it was sent from (`Composer::target`), and what it was.
    target: String,
    draft: Draft,
    follow: Option<FollowUp>,
    /// The computer is being woken: it goes once that's ready.
    go: bool,
}

/// The draft as it was when it was sent.
#[derive(PartialEq)]
struct Draft {
    written: String,
    images: Vec<PathBuf>,
}

impl Composer {
    fn draft_now(&self, cx: &App) -> Draft {
        Draft {
            written: self.written(cx),
            images: self.outbox.paths.clone(),
        }
    }

    /// Before a message to another computer goes: true while it waits for that computer to be
    /// woken (or for the word to wake it).
    pub(super) fn machine_wake_first(
        &mut self,
        follow: Option<FollowUp>,
        cx: &mut Context<Self>,
    ) -> bool {
        let ws = self.workspace.read(cx);
        let Some(host) = ws.machine_host_for_send(&self.scope) else {
            return false;
        };
        let waking = ws.machines.get(&host).is_some_and(|m| m.waking());
        if !waking && !ws.can_wake(&host) {
            // Nobody can send the packet. It's looked for all the same.
            (self.workspace).update(cx, |ws, _| ws.ask_for_machine(&host));
            return false;
        }
        let draft = self.draft_now(cx);
        if draft.written.trim().is_empty() && draft.images.is_empty() {
            return false;
        }
        self.machine_wake = Some(MachineWake {
            host,
            target: self.target(cx),
            draft,
            follow,
            go: waking,
        });
        cx.notify();
        true
    }

    /// The computers moved, or the draft did: the message goes, waits on, or is let go of.
    pub(super) fn follow_machine_wake(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(wake) = &self.machine_wake else {
            return;
        };
        let ws = self.workspace.read(cx);
        // A draft's machine can be picked again without the draft changing.
        if wake.target != self.target(cx)
            || wake.draft != self.draft_now(cx)
            || ws.machine_host_for_send(&self.scope).as_ref() != Some(&wake.host)
        {
            self.cancel_machine_wake(cx);
            return;
        }
        // Forgotten, or it won't let this computer in again.
        let Some(m) = (ws.machines.get(&wake.host))
            .filter(|m| !matches!(m.reach, crate::machines::Reach::Stopped(_)))
        else {
            self.cancel_machine_wake(cx);
            return;
        };
        // Woken from the sidebar, it goes as well. Not woken in time, or gone again before the
        // message went, it's asked again: a computer that's back tomorrow isn't sent what was
        // meant for today.
        let go = m.waking() || (wake.go && m.wake.failed.is_none() && m.reachable());
        if go != wake.go {
            if let Some(wake) = self.machine_wake.as_mut() {
                wake.go = go;
            }
            return cx.notify();
        }
        if m.reachable() && m.wake.ready {
            let follow = wake.follow;
            self.machine_wake = None;
            // It came back by itself: sending is for the person to do again.
            if go {
                let input = self.input.clone();
                self.submit_as(input, follow, window, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn cancel_machine_wake(&mut self, cx: &mut Context<Self>) {
        if self.machine_wake.take().is_some() {
            cx.notify();
        }
    }

    /// What the line over the draft says.
    pub fn machine_wake_words(&self, cx: &App) -> Option<String> {
        let wake = self.machine_wake.as_ref()?;
        let ws = self.workspace.read(cx);
        let m = ws.machines.get(&wake.host)?;
        let name = &m.entry.name;
        Some(if m.waking() || m.reachable() {
            t!("wake-waking", computer = name.as_str())
        } else if let Some(failed) = &m.wake.failed {
            failed.shown().into_owned()
        } else if ws.can_wake(&wake.host) {
            match m.sleeps() {
                true => t!("wake-asleep-and-send", computer = name.as_str()),
                false => t!("wake-and-send", computer = name.as_str()),
            }
        } else {
            t!("wake-not-answering", computer = name.as_str())
        })
    }

    /// The line over the draft.
    pub(super) fn machine_wake_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let words = self.machine_wake_words(cx)?;
        let host = &self.machine_wake.as_ref()?.host;
        let can = self.workspace.read(cx).can_wake(host);
        Some(
            h_flex()
                .id("machine-wake")
                .test_support()
                .px(px(super::look::PAD))
                .pt(px(super::look::PAD_Y))
                .gap(px(space::M))
                .items_start()
                .text_size(px(text::LABEL))
                .text_color(cx.theme().muted_foreground)
                // The first line stands level with the buttons; more go on under it.
                .child(div().min_w_0().py(px(space::HAIR)).child(words))
                .child(
                    h_flex()
                        .flex_none()
                        .gap(px(space::HAIR))
                        .when(can, |el| {
                            el.child(
                                Button::new("machine-wake-go")
                                    .small()
                                    .ghost()
                                    .label(t!("wake-button"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let host =
                                            this.machine_wake.as_ref().map(|w| w.host.clone());
                                        if let Some(host) = host {
                                            this.workspace
                                                .update(cx, |ws, cx| ws.wake_machine(&host, cx));
                                            cx.notify();
                                        }
                                    })),
                            )
                        })
                        .child(
                            Button::new("machine-wake-cancel")
                                .small()
                                .ghost()
                                .label(t!("wake-cancel"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.cancel_machine_wake(cx)),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
