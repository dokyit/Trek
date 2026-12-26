//! Which computer runs a Trek bot's schedule, in its settings ("Runs on"): this one, or a paired
//! one that has the project and the bot's agent. While another has it, what's here says how that
//! stands. Also the question on the computer that's asked to run one, and the one before a
//! computer that runs some is forgotten. `crate::workspace::schedules` does the work.

use super::{BotsView, caption, field_row, next_words};
use crate::machines::sheets::capitalized;
use crate::scale::text;
use crate::ui;
use crate::workspace::Workspace;
use crate::workspace::schedules::{RunsOn, There, there::Question};
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{Sizable as _, WindowExt as _, h_flex};
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use trek_core::bots::Bot;
use trek_core::store::now_ms;

/// "This Mac", to start a line.
fn here() -> String {
    capitalized(crate::words::words().this_computer)
}

/// What the row says under a schedule that runs on another computer.
fn there_words(t: &There, now: i64) -> String {
    let name = &t.name;
    if let Some(why) = &t.problem {
        return format!("{name}: {why}");
    }
    match (t.telling, t.paused, t.reachable, t.next) {
        (true, _, true, _) => format!("Telling {name}…"),
        (true, true, false, _) => {
            format!("{name} isn't reachable. It pauses there once it's back.")
        }
        (true, false, false, _) => {
            format!("{name} isn't reachable. It resumes there once it's back.")
        }
        (_, true, ..) if t.held => format!("Paused on {name}. Resume it there."),
        (_, true, ..) => format!("Paused on {name}."),
        (_, _, false, Some(next)) if next <= now => {
            format!(
                "The run {} waits for {name}, and happens once when it's back.",
                next_words(next)
            )
        }
        (_, _, true, Some(next)) if next <= now => format!("Starting on {name}…"),
        (_, _, _, Some(next)) => format!(
            "Next run {}. If {name} is off, it waits and runs there later.",
            next_words(next)
        ),
        (_, _, _, None) => format!("Runs {}.", t.when),
    }
}

/// What the row says of a schedule that isn't simply here. `None`: it is.
fn words(on: &RunsOn, now: i64) -> Option<String> {
    Some(match on {
        RunsOn::Here => return None,
        RunsOn::Asking { name } => {
            format!("Waiting for a yes on {name}. Until then it runs here.")
        }
        RunsOn::Going { name, stuck } => match stuck {
            false => format!("Moving to {name}…"),
            true => format!("{name} hasn't answered yet. Nothing runs until it does."),
        },
        RunsOn::There(t) => there_words(t, now),
        RunsOn::Returning {
            name,
            stuck,
            problem,
        } => match (problem, stuck) {
            (Some(why), _) => format!("{name}: {why}"),
            (None, false) => format!("Coming back from {name}…"),
            (None, true) => {
                format!("It comes back once {name} answers. Nothing runs here until then.")
            }
        },
        RunsOn::Lost { name, may_run } => match may_run {
            true => format!(
                "This computer can't connect to {name} any more, which may still run it. Pick {} to run it here.",
                here()
            ),
            false => format!(
                "{name} doesn't run it any more, so nothing does. Pick {} to run it here.",
                here()
            ),
        },
        RunsOn::From {
            name,
            going,
            ending,
            next,
            when,
        } => match (going, next) {
            _ if *ending => "It goes once its last run is over.".into(),
            (true, _) => format!("Going back to {name}."),
            (_, Some(next)) => format!("From {name}. Next run {}.", next_words(*next)),
            _ => format!("From {name}. Runs {when}."),
        },
        RunsOn::Unknown { .. } => "Trek can't read where this runs, so nothing runs it.".into(),
    })
}

impl BotsView {
    /// "Runs on" for a schedule that runs here, once there's another computer to pick.
    pub(super) fn runs_on_here(&self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.read(cx);
        let scheduled = bot.trek.as_ref().is_some_and(|t| t.schedule.is_some());
        if !scheduled || ws.machines.list.is_empty() {
            return vec![];
        }
        // Said once here rather than after each computer in the list.
        if let Some(why) = ws.schedule_stays(bot) {
            return vec![
                field_row("Runs on", plain(here()), cx),
                said("bot-runs-on-stays", why, cx),
            ];
        }
        vec![field_row("Runs on", self.runs_on_picker(bot, cx), cx)]
    }

    /// The whole of "Schedule" but what it does each time, for one that isn't simply here.
    pub(super) fn runs_on_away(&self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.read(cx);
        let on = ws.runs_on(&bot.id);
        let Some(line) = words(&on, now_ms()) else {
            return vec![];
        };
        let when = ws.schedule_times(bot).0;
        let picker = match on {
            // Another computer's: that one says where it runs.
            RunsOn::From { .. } => Some(plain(here())),
            // Nothing can be picked until Trek can read more.
            RunsOn::Unknown { mine: false } => None,
            _ => Some(self.runs_on_picker(bot, cx)),
        };
        let mut rows = vec![];
        if let Some(when) = when {
            rows.push(field_row("When", plain(capitalized(&when)), cx));
        }
        rows.extend(picker.map(|p| field_row("Runs on", p, cx)));
        rows.push(said("bot-runs-on-note", line, cx));
        let without = match &on {
            RunsOn::Going { name, stuck } | RunsOn::Returning { name, stuck, .. } if *stuck => {
                Some(Some(name.clone()))
            }
            RunsOn::Unknown { mine: true } => Some(None),
            _ => None,
        };
        if let Some(name) = without {
            let (ws, id) = (self.workspace.clone(), bot.id.clone());
            rows.push(
                h_flex()
                    .child(
                        Button::new("bot-runs-on-without")
                            .small()
                            .outline()
                            .label("Run it here now")
                            .on_click(move |_, window, cx| {
                                without_it(&ws, &id, name.as_deref(), window, cx)
                            }),
                    )
                    .into_any_element(),
            );
        }
        rows
    }

    fn runs_on_picker(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.workspace.read(cx);
        let on = ws.runs_on(&bot.id);
        let now = match &on {
            // Until the other one says yes, it's this one.
            RunsOn::Here | RunsOn::Asking { .. } => None,
            RunsOn::Unknown { .. } | RunsOn::Lost { .. } => Some("Pick a computer".to_string()),
            on => on.name().map(str::to_string),
        };
        let picked = on.name().map(str::to_string);
        let simply = on == RunsOn::Here;
        let hosts = ws.schedule_hosts(&bot.id);
        let (workspace, id) = (self.workspace.clone(), bot.id.clone());
        Button::new("bot-runs-on")
            .small()
            .outline()
            .label(now.unwrap_or_else(here))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let home = {
                    let (ws, id) = (workspace.clone(), id.clone());
                    // `Some`: another may run it all the same, and it's the one named, if any.
                    let without = match &on {
                        RunsOn::Unknown { .. } => Some(None),
                        RunsOn::Lost {
                            name,
                            may_run: true,
                        } => Some(Some(name.clone())),
                        _ => None,
                    };
                    PopupMenuItem::new(here())
                        .checked(simply)
                        .on_click(move |_, window, cx| match &without {
                            Some(name) => without_it(&ws, &id, name.as_deref(), window, cx),
                            None => ws.update(cx, |ws, cx| ws.schedule_home(&id, cx)),
                        })
                };
                hosts
                    .iter()
                    .fold(menu.item(home), |menu, (host, name, why)| {
                        let on_it = !matches!(on, RunsOn::Lost { .. })
                            && picked.as_deref() == Some(name.as_str());
                        let why = match (on_it, simply) {
                            (true, _) => None,
                            (_, false) => Some("Bring it back first".to_string()),
                            (_, true) => why.clone(),
                        };
                        let label = match &why {
                            Some(why) => format!("{name}: {why}"),
                            None => name.clone(),
                        };
                        let (ws, id) = (workspace.clone(), id.clone());
                        let (host, name) = (host.clone(), name.clone());
                        menu.item(
                            PopupMenuItem::new(label)
                                .checked(on_it)
                                .disabled(why.is_some())
                                .on_click(move |_, window, cx| {
                                    if !on_it {
                                        send(&ws, &id, &host, &name, window, cx)
                                    }
                                }),
                        )
                    })
            })
            .into_any_element()
    }
}

fn plain(s: String) -> AnyElement {
    div().text_size(px(text::BODY)).child(s).into_any_element()
}

fn said(id: &'static str, s: String, cx: &App) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .child(caption(s, cx))
        .into_any_element()
}

/// Before a schedule goes to computer `host`: what goes along.
fn send(
    ws: &Entity<Workspace>,
    id: &str,
    host: &str,
    name: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let (ws, id, host, name) = (
        ws.clone(),
        id.to_string(),
        host.to_string(),
        name.to_string(),
    );
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (ws, id, host) = (ws.clone(), id.clone(), host.clone());
        alert
            .title(format!("Run it on {name}?"))
            .description(format!(
                "Its instructions, notes and permission rules go along, and its runs are threads on {name}. If {name} is off, a run waits and happens there later."
            ))
            .confirm()
            .ok_text(format!("Run on {name}"))
            .on_ok(move |_, _, cx| {
                ws.update(cx, |ws, cx| {
                    if let Err(message) = ws.schedule_send(&id, &host, cx) {
                        cx.emit(crate::workspace::WorkspaceEvent::Failure { message });
                    }
                });
                true
            })
    });
}

/// Before it runs here while the other computer can't be asked. `name`: `None` when nothing
/// says which one that is.
fn without_it(
    ws: &Entity<Workspace>,
    id: &str,
    name: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let (ws, id) = (ws.clone(), id.to_string());
    let name = name.unwrap_or("Another computer").to_string();
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (ws, id) = (ws.clone(), id.clone());
        alert
            .title("Run it here now?")
            .description(format!(
                "{name} may still run it too, until it hears that it's here."
            ))
            .confirm()
            .ok_text("Run it here")
            .on_ok(move |_, _, cx| {
                ws.update(cx, |ws, cx| ws.schedule_home_now(&id, cx));
                true
            })
    });
}

/// Forget computer `host`, saying first which schedules go on there.
pub(crate) fn forget(ws: &Entity<Workspace>, host: &str, window: &mut Window, cx: &mut App) {
    let bots = ws.read(cx).schedules_on(host);
    if bots.is_empty() {
        return ws.update(cx, |ws, cx| ws.forget_machine(host, cx));
    }
    let name = (ws.read(cx).machines.get(host))
        .map(|m| m.entry.name.clone())
        .unwrap_or_default();
    let (ws, host) = (ws.clone(), host.to_string());
    let bots = crate::workspace::carry::named(&bots, 3);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (ws, host) = (ws.clone(), host.clone());
        alert
            .title(format!("Forget {name}?"))
            .description(format!(
                "It runs the schedule of {bots}, and goes on until this computer is removed there. Bring it back first to run it here."
            ))
            .confirm()
            .ok_text("Forget")
            .ok_variant(ButtonVariant::Danger)
            .on_ok(move |_, _, cx| {
                ws.update(cx, |ws, cx| ws.forget_machine(&host, cx));
                true
            })
    });
}

/// Ask the person here whether schedules of another computer's may run on this one, each time
/// one asks and Trek is quiet.
pub(crate) fn ask(ws: &Entity<Workspace>, cx: &mut App) {
    let asking = Rc::new(Cell::new(false));
    cx.observe(ws, move |ws, cx| {
        if asking.get() || ws.read(cx).schedule_question().is_none() {
            return;
        }
        asking.set(true);
        let asked = crate::privacy::when_quiet(
            &ws,
            |ws, cx| ws.read(cx).schedule_question().is_some(),
            |ws, window, cx| {
                if let Some(q) = ws.read(cx).schedule_question() {
                    question(ws, q, window, cx)
                }
            },
            cx,
        );
        let asking = asking.clone();
        let ws = ws.downgrade();
        cx.spawn(async move |cx| {
            asked.await;
            asking.set(false);
            // Another one may wait behind it.
            let _ = ws.update(cx, |_, cx| cx.notify());
        })
        .detach();
    })
    .detach();
}

/// The question itself. Closing it is a no, to that schedule only. Enter does nothing: a yes is
/// for all that computer sends from now on, and it comes up by itself. For the same reason its
/// buttons take no click until it has been there a moment.
pub fn question(ws: &Entity<Workspace>, q: Question, window: &mut Window, cx: &mut App) {
    let ws = ws.clone();
    let since = cx.background_executor().now();
    let settled = move |cx: &App| {
        let up = cx.background_executor().now() - since;
        up >= ui::QUESTION_SETTLES
    };
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (yes, no, closed) = (
            (ws.clone(), q.clone()),
            (ws.clone(), q.clone()),
            (ws.clone(), q.clone()),
        );
        alert
            .title(format!("Run schedules from {} here?", q.computer))
            .description(format!(
                "“{}” would run {} in {} with {}. Access: {}. A yes holds for every schedule {} sends with that access or less.",
                q.bot,
                q.when,
                q.project,
                q.agent,
                q.access.label(),
                q.computer
            ))
            .on_ok(|_, _, _| false)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("schedules-not-now")
                            .small()
                            .ghost()
                            .label("Not now")
                            .on_click(move |_, window, cx| {
                                if !settled(cx) {
                                    return;
                                }
                                let (ws, q) = &no;
                                ws.update(cx, |ws, cx| ws.schedule_question_closed(q, cx));
                                window.close_dialog(cx);
                            }),
                    )
                    .child(
                        Button::new("schedules-allow")
                            .small()
                            .primary()
                            .label("Allow")
                            .on_click(move |_, window, cx| {
                                if !settled(cx) {
                                    return;
                                }
                                let (ws, q) = &yes;
                                if ws.update(cx, |ws, cx| ws.schedule_answer(q, true, cx)) {
                                    window.close_dialog(cx);
                                }
                            }),
                    ),
            )
            .on_close(move |_, _, cx| {
                let (ws, q) = &closed;
                ws.update(cx, |ws, cx| ws.schedule_question_closed(q, cx));
            })
    });
}

#[cfg(test)]
mod tests {
    use super::{RunsOn, There, words};

    fn there(next: i64) -> There {
        There {
            name: "Studio".into(),
            next: Some(next),
            when: "every day at 09:00".into(),
            reachable: true,
            since: None,
            paused: false,
            held: false,
            telling: false,
            problem: None,
            runs: vec![],
        }
    }

    #[test]
    fn the_row_says_what_happens_when_the_computer_is_off() {
        let now = 1_000_000_000_000;
        let said = |t: There| words(&RunsOn::There(t), now).unwrap();
        let later = said(there(now + 60_000));
        assert!(later.starts_with("Next run "), "{later}");
        assert!(
            later.ends_with("If Studio is off, it waits and runs there later."),
            "{later}"
        );
        let off = |next| There {
            reachable: false,
            ..there(next)
        };
        let waits = said(off(now - 60_000));
        assert!(
            waits.ends_with("waits for Studio, and happens once when it's back."),
            "{waits}"
        );
        assert_eq!(said(there(now - 60_000)), "Starting on Studio…");
        let paused = There {
            paused: true,
            ..off(now - 60_000)
        };
        assert_eq!(said(paused.clone()), "Paused on Studio.");
        let held = There {
            held: true,
            ..paused.clone()
        };
        assert_eq!(said(held), "Paused on Studio. Resume it there.");
        let telling = There {
            telling: true,
            ..paused
        };
        assert_eq!(
            said(telling),
            "Studio isn't reachable. It pauses there once it's back."
        );
        let failed = There {
            problem: Some("Claude Code can't run there now.".into()),
            ..off(now - 60_000)
        };
        assert_eq!(said(failed), "Studio: Claude Code can't run there now.");
        assert_eq!(words(&RunsOn::Here, now), None);
    }
}
