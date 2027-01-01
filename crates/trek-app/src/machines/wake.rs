//! Waking a paired computer that's asleep (docs/MULTI-MACHINE.md, "Waking a computer"). While one
//! is connected Trek keeps what it says of its adapters, and introduces the others to it, so each
//! can wake the rest when asked. Wake sends the packet from here when this computer is on the
//! sleeping one's network, and asks every connected one that says it can; then the computer is
//! dialled again and again until it answers or its time is up.

use super::{Machine, Reach};
use crate::workspace::Workspace;
use gpui_kit::{Context, Task};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use trek_core::store::now_ms;
use trek_i18n::{Said, said, t};
use trek_remote as tr;
use trek_remote::client::{Client, ClientError};

/// How long a computer has to answer once it was asked to wake, and how often it's dialled.
const WAIT: Duration = Duration::from_secs(90);
const REDIAL: Duration = Duration::from_secs(8);

/// How long a computer is out of reach before Wake is offered: a connection that drops for a
/// moment comes back by itself, and at launch each takes a moment to answer.
const AWAY: Duration = if cfg!(any(test, feature = "test-support")) {
    Duration::ZERO
} else {
    Duration::from_secs(5)
};

/// A computer that says it's going to sleep is left alone this long after: what it had under way
/// still comes.
const LEAVE: Duration = Duration::from_secs(2);

/// How long one that sleeps is looked for when this computer wakes up or somebody opens a thread
/// of that one, before it's left alone again.
const LOOK: Duration = Duration::from_secs(20);

/// A computer that says it's going to sleep has by now.
const SLEEPS_WITHIN: Duration = Duration::from_secs(5);

/// A connection lost this long after its computer said it was going to sleep was lost to
/// something else.
const SLEPT_LATELY_MS: i64 = 180_000;

/// How long another computer has to say it sent the packet.
const ASK: Duration = Duration::from_secs(12);

/// The others are introduced this long after the last computer came or went: several connect at
/// once at launch.
const INTRODUCE: Duration = Duration::from_millis(if cfg!(any(test, feature = "test-support")) {
    50
} else {
    1000
});

/// One that nobody here can wake is introduced again as Trek comes to the front, this long after the
/// last time: another computer may have come to its network since.
const AGAIN: Duration = if cfg!(any(test, feature = "test-support")) {
    Duration::ZERO
} else {
    Duration::from_secs(300)
};

/// What's known of waking a machine, while Trek runs (what it said of its adapters is kept with
/// its entry).
pub struct Wake {
    /// Since when it hasn't answered.
    away: Option<Instant>,
    /// When it said its system was going to sleep (ms), if that's the last it said.
    pub slept_at: Option<i64>,
    /// Somebody here asked for it while it slept (woke it, opened a thread of it): it's told so as
    /// it answers, to stay up.
    asked: bool,
    /// Being woken now.
    waking: Option<Task<()>>,
    /// Why the last try didn't wake it, until it's back or tried again.
    pub failed: Option<Said>,
    /// The computers it says it could wake, by host id: for asking it while it's connected.
    can: Vec<String>,
    /// The last time it was introduced to the others: an answer to one before is out of date.
    introduced: u64,
    /// Its threads and projects came since it connected: a message can start there.
    pub ready: bool,
}

impl Default for Wake {
    fn default() -> Self {
        Self {
            away: Some(Instant::now()),
            slept_at: None,
            asked: false,
            waking: None,
            failed: None,
            can: vec![],
            introduced: 0,
            ready: false,
        }
    }
}

impl Wake {
    /// It said it's going to sleep, and hasn't said otherwise.
    pub(super) fn falls_asleep(&self) -> bool {
        self.slept_at.is_some()
    }

    /// It said something: if it said it was going to sleep a while ago, it didn't. (What it had
    /// under way still comes in the second it takes to.)
    pub(super) fn heard(&mut self) {
        let a_while = SLEEPS_WITHIN.as_millis() as i64;
        if self.slept_at.is_some_and(|at| now_ms() - at > a_while) {
            self.slept_at = None;
        }
    }
}

impl Machine {
    pub fn waking(&self) -> bool {
        self.wake.waking.is_some()
    }

    /// It said it sleeps, and is left alone since.
    pub(crate) fn sleeps(&self) -> bool {
        self.reach == Reach::Connecting && self.wake.slept_at.is_some()
    }

    /// Out of reach for longer than a dropped connection takes to come back.
    fn away(&self) -> bool {
        self.reach == Reach::Connecting
            && (self.wake.slept_at.is_some()
                || self.wake.away.is_some_and(|at| at.elapsed() >= AWAY))
    }

    /// Its system is set not to be woken, as it says.
    pub fn never_wakes(&self) -> bool {
        (self.entry.wake.as_ref()).is_some_and(|w| w.can == tr::WakeCan::No)
    }

    /// What to turn on there so that it can be woken, as said from here. Nothing helps one that
    /// Windows pauses (it may have said more before it did).
    pub fn wake_advice(&self) -> Option<String> {
        if self.pauses() {
            return None;
        }
        let line = self.entry.wake.as_ref()?.turn_on.as_deref()?;
        let mut rest = line.chars();
        let first = rest.next()?.to_lowercase();
        let line = format!("{first}{}", rest.as_str());
        Some(t!(
            "wake-advice",
            computer = self.entry.name.as_str(),
            line = line
        ))
    }
}

impl Workspace {
    /// Whether machine `host` is out of reach and somebody could send the packet that wakes it.
    /// Whether it's asleep, only it could say. One that Windows pauses as it sleeps (`asleep`) no
    /// packet brings back.
    pub fn can_wake(&self, host: &str) -> bool {
        self.machines
            .get(host)
            .is_some_and(|m| m.away() && !m.waking() && !m.pauses())
            && (self.wakes_from_here(host).is_some() || !self.wakers(host).is_empty())
    }

    /// Its adapters, when this computer is on its network.
    fn wakes_from_here(&self, host: &str) -> Option<Vec<tr::WakeAdapter>> {
        let info = self.machines.get(host)?.entry.wake.as_ref()?;
        tr::wake::reaches(&info.adapters, &self.machines.nets).then(|| info.adapters.clone())
    }

    /// The connected machines that say they can wake `host`.
    fn wakers(&self, host: &str) -> Vec<Arc<Client>> {
        (self.machines.list.iter())
            .filter(|m| m.reachable() && m.wake.can.iter().any(|id| id == host))
            .filter_map(|m| m.client.clone())
            .collect()
    }

    /// Wake machine `host` and wait for it to answer; `Machine::waking` meanwhile, and
    /// `Wake::failed` says why when it doesn't.
    pub fn wake_machine(&mut self, host: &str, cx: &mut Context<Self>) {
        if !self.can_wake(host) {
            return;
        }
        let here = self.wakes_from_here(host);
        let wakers = self.wakers(host);
        let host_id = host.to_string();
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        let name = m.entry.name.clone();
        let Some(client) = m.client.clone() else {
            return;
        };
        tracing::info!(
            name,
            from_here = here.is_some(),
            others = wakers.len(),
            "wake: waking it"
        );
        m.wake.failed = None;
        m.wake.asked = true;
        m.wake.waking = Some(cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let mut asks = tokio::task::JoinSet::new();
            let unsure = Arc::new(AtomicBool::new(false));
            let rt = trek_core::runtime().handle();
            if let Some(adapters) = here {
                asks.spawn_on(crate::wake::send(adapters), rt);
            }
            for waker in wakers {
                let (id, unsure) = (host_id.clone(), unsure.clone());
                asks.spawn_on(
                    async move {
                        match tokio::time::timeout(ASK, waker.wake(&id)).await {
                            Ok(Err(ClientError::Server { message, .. })) => Err(message.into()),
                            // It may have sent it all the same: its word is what's missing.
                            Ok(Err(ClientError::Disconnected)) | Err(_) => {
                                unsure.store(true, Relaxed);
                                Err(said!("wake-why-no-word"))
                            }
                            Ok(asked) => asked.map_err(|e| e.said()),
                        }
                    },
                    rt,
                );
            }
            // One that went out is enough.
            let mut why = None;
            let mut sent = false;
            while let Some(asked) = asks.join_next().await {
                match asked {
                    Ok(Ok(())) => {
                        sent = true;
                        break;
                    }
                    Ok(Err(e)) => why = why.or(Some(e)),
                    Err(_) => {}
                }
            }
            // The rest go out too.
            asks.detach_all();
            let failed = if sent || unsure.load(Relaxed) {
                while started.elapsed() < WAIT {
                    let left = WAIT.saturating_sub(started.elapsed());
                    client.rouse(left);
                    cx.background_executor().timer(REDIAL.min(left)).await;
                }
                said!("wake-no-answer", computer = name)
            } else {
                let why = why.unwrap_or_else(|| said!("wake-why-nobody"));
                said!("wake-not-sent", computer = name, why = why)
            };
            let _ = this.update(cx, |ws, cx| ws.machine_not_woken(&host_id, failed, cx));
        }));
        cx.notify();
    }

    /// Somebody here wants machine `host` (they open a thread of it, or write to it): one that's
    /// left alone as it sleeps is looked for again. On some networks that alone wakes it.
    pub fn ask_for_machine(&mut self, host: &str) {
        if let Some(m) = self
            .machines
            .get_mut(host)
            .filter(|m| m.sleeps() && !m.waking())
            && let Some(client) = &m.client
        {
            m.wake.asked = true;
            client.rouse(LOOK);
        }
    }

    /// This computer is awake again: those that slept may have woken meanwhile without their word
    /// reaching it. Each is looked for once.
    pub(crate) fn look_for_machines(&self) {
        for m in self
            .machines
            .list
            .iter()
            .filter(|m| m.sleeps() && !m.waking())
        {
            if let Some(client) = &m.client {
                client.rouse(LOOK);
            }
        }
    }

    /// Trek came to the front: a computer that sleeps, and whose word that it's awake may not reach
    /// here, is looked for. One that nobody here can wake is introduced again now and then.
    pub fn look_from_the_front(&mut self, cx: &mut Context<Self>) {
        for m in &self.machines.list {
            self.look_for_machine(m.id());
        }
        let lately = (self.machines.introduced).is_some_and(|at| at.elapsed() < AGAIN);
        let nobody = |m: &Machine| {
            !m.pauses()
                && self.wakes_from_here(m.id()).is_none()
                && self.wakers(m.id()).is_empty()
                && (self.machines.list.iter()).any(|o| o.id() != m.id() && o.reachable())
        };
        if !lately && self.machines.list.iter().any(nobody) {
            self.introduce_machines(cx);
        }
    }

    /// Something here waits for machine `host` (an agent asks for it, or a schedule there is due):
    /// one that sleeps is looked for once, at most every few minutes (`Client::look`). Nothing is
    /// sent to wake it.
    pub(crate) fn look_for_machine(&self, host: &str) {
        if let Some(m) = self.machines.get(host)
            && m.sleeps()
            && !m.waking()
            && let Some(client) = &m.client
        {
            client.look();
        }
    }

    /// `pair-self sleep` and `wont-wake`: what the machine says of being woken. A runner's own
    /// adapter may be a virtual one, which is never offered: there a made-up one stands in, on this
    /// computer's own network (the loopback, when it's on none).
    #[cfg(feature = "shots")]
    pub fn shot_machine_wakes(
        &mut self,
        host: &str,
        can: bool,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let known = self.wakes_from_here(host);
        let here = self.machines.nets.first().copied();
        let m = (self.machines.get_mut(host))
            .ok_or_else(|| anyhow::anyhow!("pair-self first, and wait for it"))?;
        let adapters = known.unwrap_or_else(|| {
            vec![tr::WakeAdapter {
                mac: "a4:83:e7:00:11:22".into(),
                ip: here.map_or(std::net::Ipv4Addr::LOCALHOST, |h| h.ip),
                prefix: here.map_or(8, |h| h.prefix),
                wired: true,
            }]
        });
        m.entry.wake = Some(tr::WakeInfo {
            can: if can {
                tr::WakeCan::Yes
            } else {
                tr::WakeCan::No
            },
            turn_on: (!can).then(|| {
                "Turn on Wake for network access in System Settings › Energy.".to_string()
            }),
            adapters: adapters.clone(),
        });
        if !tr::wake::reaches(&adapters, &self.machines.nets) {
            self.machines.nets.push(tr::wake::Here {
                ip: std::net::Ipv4Addr::LOCALHOST,
                prefix: 8,
            });
        }
        cx.notify();
        Ok(())
    }

    fn machine_not_woken(&mut self, host: &str, failed: Said, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        tracing::info!(
            name = m.entry.name,
            failed = failed.as_str(),
            "wake: it isn't awake"
        );
        m.wake.waking = None;
        m.wake.failed = Some(match m.wake_advice() {
            Some(advice) => failed.and(" ", advice),
            None => failed,
        });
        cx.notify();
    }

    /// Machine `host` answered: what was said of its sleep is over, and what waking it takes is
    /// learned while it's awake.
    pub(super) fn machine_awake(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        m.wake.away = None;
        m.wake.slept_at = None;
        m.wake.waking = None;
        let asked = std::mem::take(&mut m.wake.asked);
        m.wake.failed = None;
        self.introduce_machines(cx);
        let Some(m) = self.machines.get(host) else {
            return;
        };
        let Some(client) = m
            .client
            .clone()
            .filter(|_| m.entry.paired.serves(tr::feature::WAKE))
        else {
            return;
        };
        let host = host.to_string();
        cx.spawn(async move |this, cx| {
            // First: woken by a packet, it goes back to sleep within seconds.
            if asked && let Err(e) = client.in_use().await {
                tracing::info!("machine {host}: in_use: {e}");
            }
            let info = client.wake_info().await;
            let _ = this.update(cx, |ws, cx| match info {
                Ok(info) => {
                    let Some(m) = ws.machines.get_mut(&host) else {
                        return;
                    };
                    // One with no network to be woken on now (on a tunnel alone, say) keeps what
                    // was known of it.
                    if info.adapters.is_empty() || m.entry.wake.as_ref() == Some(&info) {
                        return;
                    }
                    m.entry.wake = Some(info);
                    ws.machines.save();
                    cx.notify();
                }
                Err(e) => tracing::info!("machine {host}: wake_info: {e}"),
            });
        })
        .detach();
    }

    /// Machine `host`, which Windows doesn't pause (`asleep`), said its system is about to sleep.
    /// Its connection goes quiet, not away, so in a moment it's asked whether it's there.
    pub(super) fn machine_may_sleep(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        m.wake.slept_at = Some(now_ms());
        let Some(client) = m.client.clone() else {
            return;
        };
        let host = host.to_string();
        // It says when it's awake: until then nothing is sent to it, which could wake it, or keep
        // it from sleeping. (What it sends in a half-wake doesn't count: `Client::rest`.)
        if m.entry.paired.serves(tr::feature::WAKE) {
            m.wake.asked = false;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LEAVE).await;
                let _ = this.update(cx, |ws, _| {
                    let Some(m) = (ws.machines.get(&host)).filter(|m| m.wake.slept_at.is_some())
                    else {
                        return;
                    };
                    client.rest();
                    // Asked for since, it's looked for, but not for ever. (Waking it dials by itself.)
                    if m.wake.asked && !m.waking() {
                        client.rouse(LOOK);
                    }
                });
            })
            .detach();
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLEEPS_WITHIN).await;
            client.network_changed();
            // Still there after that (it drops one that's silent for 5 seconds), it didn't sleep.
            cx.background_executor().timer(SLEEPS_WITHIN * 2).await;
            let _ = this.update(cx, |ws, _| {
                if let Some(m) = ws.machines.get_mut(&host).filter(|m| m.reachable()) {
                    m.wake.slept_at = None;
                }
            });
        })
        .detach();
    }

    /// Machine `host` says it's awake, before it was left alone.
    pub(super) fn machine_stayed_up(&mut self, host: &str) {
        if let Some(m) = self.machines.get_mut(host) {
            m.wake.slept_at = None;
        }
    }

    /// Machine `host` stopped answering: Wake is offered in a moment, if it stays away.
    pub(super) fn machine_away(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        m.wake.away.get_or_insert_with(Instant::now);
        (m.wake.slept_at).take_if(|at| now_ms() - *at > SLEPT_LATELY_MS);
        m.wake.can.clear();
        m.wake.ready = false;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AWAY).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Introduce the machines to each other, a moment from now: each connected one hears of the
    /// rest, and says which it could wake.
    pub(super) fn introduce_machines(&mut self, cx: &mut Context<Self>) {
        self.machines.introducing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(INTRODUCE).await;
            let _ = this.update(cx, |ws, cx| ws.introduce_now(cx));
        }));
    }

    fn introduce_now(&mut self, cx: &mut Context<Self>) {
        self.machines.introduced = Some(Instant::now());
        let peers: Vec<tr::WakePeer> = (self.machines.list.iter())
            .map(|m| tr::WakePeer {
                id: m.id().to_string(),
                name: m.entry.name.clone(),
                fingerprint: m.entry.paired.fingerprint.clone(),
                routes: (m.entry.paired.routes.iter())
                    .take(tr::MAX_WAKE_ROUTES)
                    .cloned()
                    .collect(),
                ticket: m.entry.paired.wake_ticket(),
                asleep: m.sleeps(),
            })
            .collect();
        for m in self.machines.list.iter_mut().filter(|m| m.reachable()) {
            let Some(client) = m
                .client
                .clone()
                .filter(|_| m.entry.paired.serves(tr::feature::WAKE))
            else {
                continue;
            };
            m.wake.introduced += 1;
            let n = m.wake.introduced;
            let host = m.id().to_string();
            let others: Vec<tr::WakePeer> = (peers.iter())
                .filter(|p| p.id != host)
                .take(tr::MAX_WAKE_PEERS)
                .cloned()
                .collect();
            cx.spawn(async move |this, cx| {
                let can = client.wake_peers(others).await;
                let _ = this.update(cx, |ws, cx| match can {
                    Ok(can) => {
                        if let Some(m) = (ws.machines.get_mut(&host))
                            .filter(|m| m.reachable() && m.wake.introduced == n)
                        {
                            m.wake.can = can;
                            cx.notify();
                        }
                    }
                    Err(e) => tracing::info!("machine {host}: wake_peers: {e}"),
                });
            })
            .detach();
        }
    }
}
