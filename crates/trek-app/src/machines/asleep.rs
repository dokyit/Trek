//! A machine that Windows pauses while it sleeps (Modern Standby): Trek there answers nobody until
//! somebody is at it, and no other computer can change that (docs/MULTI-MACHINE.md, "Asleep, or
//! paused"). It says so in its snapshots, before it sleeps. Plugged in it may go on answering for a
//! while, or all through its sleep, so it's asleep here once it doesn't.

use super::Reach;
use crate::workspace::Workspace;
use gpui_kit::*;
use std::time::Duration;
use trek_core::store::now_ms;
use trek_i18n::t;
use trek_remote as tr;

/// Windows may let Trek run for some seconds in the middle of a sleep. One that's back after a sleep
/// counts as awake once it has been for this long, and then still answers.
const SETTLED: Duration = Duration::from_secs(8);
/// How long its answer may take (the client's own `probe`, and a moment).
const ANSWERS: Duration = Duration::from_secs(6);
/// One that said it would sleep on battery, and whose connection holds, is asked after this.
const STILL_HERE: &[Duration] = &[Duration::from_secs(45)];
/// Plugged in, sooner too: nothing else here tells that it went quiet.
const STILL_HERE_PLUGGED_IN: &[Duration] = &[SETTLED, Duration::from_secs(31)];

#[derive(Default)]
pub struct Asleep {
    /// When it said it was going to sleep (ms), until it's known to be awake.
    at: Option<i64>,
    /// It said so plugged in, and has answered since.
    answers: bool,
    /// Finding out whether it is.
    _asking: Option<Task<()>>,
}

impl Asleep {
    pub fn is(&self) -> bool {
        self.at.is_some() && !self.answers
    }
}

impl super::Machine {
    /// Windows pauses Trek on it as it sleeps, as it last said of itself.
    pub fn pauses(&self) -> bool {
        self.entry.power.is_some_and(|p| p.pauses)
    }

    fn on_battery(&self) -> bool {
        self.entry.power.is_some_and(|p| p.on_battery)
    }

    /// It said it was going to sleep, and isn't known to be awake since.
    pub fn is_asleep(&self) -> bool {
        self.asleep.is()
    }

    /// What to say of one that doesn't answer, when a sleep would explain it.
    pub(super) fn paused_note(&self) -> Option<String> {
        if !self.pauses() || matches!(self.reach, Reach::Stopped(_)) {
            return None;
        }
        let battery = self.on_battery();
        if let Some(at) = self.asleep.at.filter(|_| self.asleep.is()) {
            let when = crate::time::clock(at);
            return Some(match battery {
                true => t!("machine-asleep-battery", when = when),
                false => t!("machine-asleep", when = when),
            });
        }
        // Off, asleep and out of reach look the same from here.
        let since = (self.reach == Reach::Connecting)
            .then(|| self.offline_since.or(self.entry.last_seen))??;
        let when = crate::time::clock(since);
        Some(match battery {
            true => t!("machine-maybe-asleep-battery", when = when),
            false => t!("machine-maybe-asleep", when = when),
        })
    }
}

impl Workspace {
    /// Machine `host` said it's going to sleep. One that isn't paused by it goes on answering, or
    /// its connection drops.
    pub(super) fn machine_sleeps(
        &mut self,
        host: &str,
        power: Option<tr::Power>,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        let changed = m.entry.power != power;
        m.entry.power = power;
        let pauses = m.pauses();
        let plugged_in = !m.on_battery();
        if pauses {
            m.asleep.at = Some(now_ms());
            m.asleep.answers = plugged_in && m.reach == Reach::Connected;
        }
        if changed {
            self.machines.save();
        }
        if !pauses {
            return self.machine_may_sleep(host, cx);
        }
        self.machine_changed_reach(host, cx);
        let after = match plugged_in {
            true => STILL_HERE_PLUGGED_IN,
            false => STILL_HERE,
        };
        self.machine_asked_awake(host, after, cx);
    }

    /// Machine `host` has the connection up again, or said more: whether it's awake for good.
    pub(super) fn machine_back(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get(host).filter(|m| m.asleep.is()) else {
            return;
        };
        match m.pauses() {
            true => self.machine_asked_awake(host, &[SETTLED], cx),
            false => self.machine_woke(host, cx),
        }
    }

    /// Its connection is gone: nothing to find out until it's back.
    pub(super) fn machine_not_back(&mut self, host: &str) {
        if let Some(m) = self.machines.get_mut(host) {
            m.asleep._asking = None;
            m.asleep.answers = false;
        }
    }

    /// Ask machine `host` after each of `after`: answering them all, it's awake.
    fn machine_asked_awake(
        &mut self,
        host: &str,
        after: &'static [Duration],
        cx: &mut Context<Self>,
    ) {
        let id = host.to_string();
        let asking = cx.spawn(async move |this, cx| {
            for wait in after {
                cx.background_executor().timer(*wait).await;
                let asked = this.update(cx, |ws, _| {
                    let client = ws.machines.get(&id).and_then(|m| m.client.clone());
                    client.map(|c| c.network_changed()).is_some()
                });
                if !matches!(asked, Ok(true)) {
                    return;
                }
                // One that doesn't answer is disconnected by its client, which ends this.
                cx.background_executor().timer(ANSWERS).await;
            }
            let _ = this.update(cx, |ws, cx| {
                let up = (ws.machines.get(&id)).is_some_and(|m| m.reach == Reach::Connected);
                if up {
                    ws.machine_woke(&id, cx);
                }
            });
        });
        if let Some(m) = self.machines.get_mut(host) {
            m.asleep._asking = Some(asking);
        }
    }

    fn machine_woke(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        m.asleep = Asleep::default();
        let listed = m.listed;
        self.machine_changed_reach(host, cx);
        // It was passed over while it wasn't known to be awake.
        self.introduce_machines(cx);
        // What waited for it to be back (`machine_event`, `machine_message`).
        self.carry_settle(host, cx);
        if listed {
            self.schedules_settle(host, cx);
        }
    }

    fn machine_changed_reach(&mut self, host: &str, cx: &mut Context<Self>) {
        if let Some(m) = self.machines.get_mut(host) {
            m.refresh_threads();
        }
        self.machine_threads_changed(host, cx);
        cx.notify();
    }
}
