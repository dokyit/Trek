//! This computer's half of waking (docs/MULTI-MACHINE.md, "Waking a computer"), as another Trek or
//! a phone asks: how this one can be woken (`wake_info`), the computers a paired device introduces
//! (`wake_peers`, each met once on the local network and kept in `mobile/wake.json`), and the
//! packet sent for one of them (`wake`). And what the network waking this one asks of it: to stay up
//! while a device it woke for is connected.

use crate::wake;
use crate::workspace::Workspace;
use gpui_kit::Context;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use trek_remote as tr;
use trek_remote::wake::{Here, Met};

/// A computer asked for again this soon had its packet a moment ago.
const JUST_SENT: Duration = Duration::from_secs(10);
/// How many wakes a device may ask for in a minute.
const A_MINUTE: usize = 6;
/// How long this computer stays up for a device after it woke, whether or not a turn runs.
const STAY: Duration = Duration::from_secs(120);

/// A computer met: how to wake it, for the device that introduced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Card {
    from: String,
    id: String,
    name: String,
    fingerprint: String,
    adapters: Vec<tr::WakeAdapter>,
}

#[derive(Default)]
pub struct WakeHost {
    /// Where the cards are kept (`None`: nowhere, in tests).
    file: Option<PathBuf>,
    cards: Vec<Card>,
    /// When a packet last went out for each computer.
    sent: HashMap<String, Instant>,
    /// When each device last asked.
    asked: HashMap<String, Vec<Instant>>,
    naps: wake::Naps,
    /// The devices that connected since this computer last slept: a connection from before may be
    /// dead without anyone having noticed.
    here: HashSet<String>,
    woke: Option<Instant>,
    staying: bool,
    #[cfg(target_os = "macos")]
    serving: Option<wake::Serving>,
}

impl WakeHost {
    /// With the cards kept before, of the devices still `paired`.
    pub(super) fn load(paired: &[tr::DeviceInfo]) -> Self {
        let file = super::mobile_dir().join("wake.json");
        let cards = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut host = Self {
            file: Some(file),
            cards,
            ..Self::default()
        };
        host.keep_paired(paired);
        host
    }

    fn save(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let saved = match self.cards.is_empty() {
            true => match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            false => serde_json::to_vec(&self.cards)
                .map_err(std::io::Error::other)
                .and_then(|bytes| trek_private::write(file, &bytes)),
        };
        if let Err(e) = saved {
            tracing::warn!("save wake.json: {e}");
        }
    }

    /// What device `from` introduced, met just now: replaces what it introduced before, but for a
    /// computer that didn't answer (it may be asleep, which is when it's wanted). The ids of those
    /// this computer can send to from the networks it's on (`here`).
    fn met(&mut self, from: &str, met: Vec<(tr::WakePeer, Met)>, here: &[Here]) -> Vec<String> {
        let before = std::mem::take(&mut self.cards);
        let mut kept: Vec<Card> = met
            .into_iter()
            .filter_map(|(peer, met)| {
                let adapters = match met {
                    Met::Adapters(adapters) => adapters,
                    Met::Refused => return None,
                    Met::Away => before
                        .iter()
                        .find(|c| {
                            c.from == from
                                && c.id == peer.id
                                && c.fingerprint.eq_ignore_ascii_case(&peer.fingerprint)
                        })?
                        .adapters
                        .clone(),
                };
                Some(Card {
                    from: from.to_string(),
                    id: peer.id,
                    name: peer.name.chars().take(80).collect(),
                    fingerprint: peer.fingerprint,
                    adapters,
                })
            })
            .collect();
        let can = (kept.iter())
            .filter(|c| tr::wake::reaches(&c.adapters, here))
            .map(|c| c.id.clone())
            .collect();
        kept.extend(before.iter().filter(|c| c.from != from).cloned());
        let changed = kept != before;
        self.cards = kept;
        if changed {
            self.save();
        }
        can
    }

    /// Forget what devices not among `paired` introduced.
    pub(super) fn keep_paired(&mut self, paired: &[tr::DeviceInfo]) {
        let before = self.cards.len();
        self.cards
            .retain(|c| paired.iter().any(|d| d.device_id == c.from));
        if self.cards.len() != before {
            self.save();
        }
    }

    /// The adapters to send to for `req`, or `None` when its packet just went. Counts the asking.
    fn asked(
        &mut self,
        req: &tr::WakeRequest,
        now: Instant,
    ) -> tr::HostResult<Option<(String, Vec<tr::WakeAdapter>)>> {
        let asks = self.asked.entry(req.from.clone()).or_default();
        asks.retain(|at| now.duration_since(*at) < Duration::from_secs(60));
        if asks.len() >= A_MINUTE {
            return Err(tr::HostError::new(
                tr::ErrorCode::RateLimited,
                "asked too often, try again in a minute",
            ));
        }
        asks.push(now);
        let card = (self.cards.iter())
            .find(|c| c.from == req.from && c.id == req.host_id)
            .cloned()
            .ok_or_else(|| tr::HostError::not_found("they haven't met on the same network"))?;
        let just = (self.sent.get(&card.id)).is_some_and(|at| now.duration_since(*at) < JUST_SENT);
        if just {
            return Ok(None);
        }
        self.sent.insert(card.id.clone(), now);
        Ok(Some((card.name, card.adapters)))
    }

    /// Whether to stay up now: it woke a moment ago, or a turn has run since then, and a
    /// device is connected. True when the answer changed.
    fn stay(&mut self, slept: bool, running: bool, now: Instant) -> bool {
        if slept {
            self.woke = Some(now);
            self.here.clear();
        }
        let connected = !self.here.is_empty();
        let fresh = self.just_woke(now);
        if !fresh && !(connected && running) {
            self.woke = None;
        }
        let staying = self.woke.is_some() && connected;
        std::mem::replace(&mut self.staying, staying) != staying
    }

    /// The system says it woke. Whether that's news: it may say so well after the wake was noticed,
    /// when a device may be connected already. With `standby` (Windows) it also says so as a Modern
    /// Standby begins, or after one that never stopped Trek: only what `naps` saw counts there.
    fn told_awake(&mut self, standby: bool, now: Instant) -> bool {
        self.naps.slept() || (!standby && !self.just_woke(now))
    }

    fn just_woke(&self, now: Instant) -> bool {
        (self.woke).is_some_and(|at| now.duration_since(at) < STAY)
    }

    /// Device `id` connected, or left.
    pub(super) fn device(&mut self, id: &str, connected: bool) {
        match connected {
            true => self.here.insert(id.to_string()),
            false => self.here.remove(id),
        };
    }

    /// Up for a device that's connected, after the computer slept.
    pub fn staying(&self) -> bool {
        self.staying
    }
}

impl Workspace {
    /// `wake_info`.
    pub(super) fn remote_wake_info(&self, reply: tr::Reply<tr::WakeInfo>, cx: &mut Context<Self>) {
        cx.background_executor()
            .spawn(async move {
                let _ = reply.send(Ok(wake::info()));
            })
            .detach();
    }

    /// `wake_peers`.
    pub(super) fn remote_wake_peers(
        &mut self,
        req: tr::WakePeersRequest,
        reply: tr::Reply<Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        let from = req.from;
        let mut peers: Vec<tr::WakePeer> = vec![];
        for peer in req.peers.into_iter().take(tr::MAX_WAKE_PEERS) {
            if !peers.iter().any(|p| p.id == peer.id) {
                peers.push(peer);
            }
        }
        let asker = from.clone();
        let meeting = trek_core::runtime().spawn(async move {
            let here = tokio::task::spawn_blocking(wake::here)
                .await
                .unwrap_or_default();
            let mut meeting = tokio::task::JoinSet::new();
            for peer in peers {
                let (here, asker) = (here.clone(), asker.clone());
                meeting.spawn(async move {
                    let met = tr::wake::meet(&peer, &asker, &here).await;
                    (peer, met)
                });
            }
            let mut met = meeting.join_all().await;
            met.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));
            (met, here)
        });
        cx.spawn(async move |this, cx| {
            let Ok((met, here)) = meeting.await else {
                return;
            };
            let can = this.update(cx, |ws, _| {
                let remote = ws.remote.as_mut()?;
                // Unpaired while they met: nothing is kept for it.
                (remote.devices.iter().any(|d| d.device_id == from))
                    .then(|| remote.wake.met(&from, met, &here))
            });
            let _ = reply.send(Ok(can.ok().flatten().unwrap_or_default()));
        })
        .detach();
    }

    /// `wake`: the packet sent for a computer the device introduced.
    pub(super) fn remote_wake(
        &mut self,
        req: tr::WakeRequest,
        reply: tr::Reply<()>,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        let (name, adapters) = match remote.wake.asked(&req, Instant::now()) {
            Ok(Some(found)) => found,
            Ok(None) => {
                let _ = reply.send(Ok(()));
                return;
            }
            Err(e) => {
                let _ = reply.send(Err(e));
                return;
            }
        };
        let by = (remote.devices.iter())
            .find(|d| d.device_id == req.from)
            .map_or_else(|| req.from.clone(), |d| d.name.clone());
        cx.spawn(async move |this, cx| {
            // On its network now? Said apart from what the system refuses.
            let to = adapters.clone();
            let near = cx
                .background_executor()
                .spawn(async move { tr::wake::reaches(&to, &wake::here()) })
                .await;
            let sent = match near {
                true => {
                    (wake::send(adapters).await).map_err(|why| tr::HostError::other(why.as_str()))
                }
                false => Err(tr::HostError::conflict("not on its network now")),
            };
            tracing::info!(
                name,
                by,
                sent = sent.is_ok(),
                "wake: asked to wake a computer"
            );
            if sent.is_err() {
                let _ = this.update(cx, |ws, _| {
                    if let Some(remote) = ws.remote.as_mut() {
                        remote.wake.sent.remove(&req.host_id);
                    }
                });
            }
            let _ = reply.send(sent);
        })
        .detach();
    }

    /// The system says it woke (macOS stays silent when it wakes with the screen off, and Windows
    /// may in Modern Standby, which `naps` notices).
    pub fn system_woke(&mut self, cx: &mut Context<Self>) {
        let news = (self.remote.as_mut())
            .is_some_and(|r| (r.wake).told_awake(wake::INSTANT_COUNTS_SLEEP, Instant::now()));
        self.stay_for_devices(news, cx);
    }

    /// Every tick while the server runs.
    pub(super) fn wake_tick(&mut self, cx: &mut Context<Self>) {
        let slept = (self.remote.as_mut()).is_some_and(|r| r.wake.naps.slept());
        self.stay_for_devices(slept, cx);
    }

    fn stay_for_devices(&mut self, slept: bool, cx: &mut Context<Self>) {
        // No packet wakes one that Windows pauses, and it may run for a moment in its sleep (`power`).
        let slept = slept && !self.power.is_some_and(|p| p.pauses);
        let running = self.settings.general.prevent_sleep_while_running && self.any_turn_running();
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        if slept {
            tracing::info!("wake: this computer slept and is awake again");
            // A Mac the network woke isn't told that it did.
            self.asleep = false;
        }
        if remote.wake.stay(slept, running, Instant::now()) {
            tracing::info!(staying = remote.wake.staying, "wake: up for a device");
            #[cfg(target_os = "macos")]
            {
                remote.wake.serving = remote.wake.staying.then(wake::Serving::start).flatten();
            }
            cx.notify();
        }
    }

    /// Up for a device that's connected, after this computer slept (`system::sync` holds idle
    /// sleep off).
    pub fn stays_for_devices(&self) -> bool {
        self.remote.as_ref().is_some_and(|r| r.wake.staying())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(id: &str) -> tr::WakePeer {
        tr::WakePeer {
            id: id.into(),
            name: id.into(),
            fingerprint: "ab".into(),
            routes: vec![],
            ticket: String::new(),
        }
    }

    fn on(ip: [u8; 4]) -> Met {
        Met::Adapters(vec![tr::WakeAdapter {
            mac: "a4:83:e7:00:11:22".into(),
            ip: ip.into(),
            prefix: 24,
            wired: true,
        }])
    }

    fn ask(host_id: &str, from: &str) -> tr::WakeRequest {
        tr::WakeRequest {
            host_id: host_id.into(),
            from: from.into(),
        }
    }

    #[test]
    fn a_computer_met_is_kept_while_its_away_and_only_for_who_introduced_it() {
        let here = [Here {
            ip: [192, 168, 1, 9].into(),
            prefix: 24,
        }];
        let mut h = WakeHost::default();
        let met = vec![
            (peer("studio"), on([192, 168, 1, 20])),
            (peer("office"), on([10, 0, 0, 20])),
            (peer("never"), Met::Away),
        ];
        assert_eq!(
            h.met("a", met, &here),
            ["studio"],
            "the office is elsewhere"
        );
        // Asleep now: what it said is still known.
        let again = vec![(peer("studio"), Met::Away)];
        assert_eq!(h.met("a", again, &here), ["studio"]);
        let now = Instant::now();
        assert!(h.asked(&ask("studio", "a"), now).unwrap().is_some());
        assert_eq!(
            h.asked(&ask("studio", "b"), now).unwrap_err().code,
            tr::ErrorCode::NotFound,
            "b never introduced it"
        );
        // Another certificate is another computer; one that refuses is forgotten.
        let mut other = peer("studio");
        other.fingerprint = "cd".into();
        assert!(h.met("a", vec![(other, Met::Away)], &here).is_empty());
        h.met("a", vec![(peer("studio"), on([192, 168, 1, 20]))], &here);
        assert!(
            h.met("a", vec![(peer("studio"), Met::Refused)], &here)
                .is_empty()
        );
    }

    #[test]
    fn asking_again_and_again_is_held_back() {
        let mut h = WakeHost::default();
        h.met("a", vec![(peer("studio"), on([192, 168, 1, 20]))], &[]);
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        assert!(h.asked(&ask("studio", "a"), at(0)).unwrap().is_some());
        assert!(
            h.asked(&ask("studio", "a"), at(3)).unwrap().is_none(),
            "just went"
        );
        for s in [11, 22, 33, 44] {
            assert!(h.asked(&ask("studio", "a"), at(s)).unwrap().is_some());
        }
        assert_eq!(
            h.asked(&ask("studio", "a"), at(55)).unwrap_err().code,
            tr::ErrorCode::RateLimited
        );
        assert!(h.asked(&ask("studio", "a"), at(64)).unwrap().is_some());
    }

    #[test]
    fn it_stays_up_for_a_device_after_waking_and_through_its_turn() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.device("a", true);
        assert!(!h.stay(false, true, at(0)), "never slept");
        assert!(!h.stay(true, false, at(1)), "a connection from before");
        h.device("a", true);
        assert!(h.stay(false, false, at(5)) && h.staying());
        assert!(!h.stay(false, true, at(200)) && h.staying(), "a turn");
        assert!(h.stay(false, false, at(300)) && !h.staying());
        assert!(!h.stay(false, true, at(301)), "a later turn is its own");
        h.stay(true, false, at(400));
        h.device("a", true);
        assert!(h.stay(false, false, at(405)) && h.staying());
        h.device("a", false);
        assert!(h.stay(false, false, at(410)) && !h.staying(), "it left");
    }

    #[test]
    fn the_system_saying_late_that_it_woke_doesnt_forget_who_connected() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        assert!(h.told_awake(false, at(0)), "nobody had noticed");
        h.stay(true, false, at(0));
        h.device("a", true);
        let news = h.told_awake(false, at(9));
        assert!(!news, "it's the wake noticed before");
        assert!(h.stay(news, false, at(9)) && h.staying());
        assert!(h.told_awake(false, at(500)), "another wake");
    }

    #[test]
    fn windows_saying_it_woke_isnt_a_wake_when_trek_never_stopped() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        h.device("a", true);
        assert!(!h.told_awake(true, t), "the screen went off, no more");
        assert!(!h.stay(false, true, t) && !h.staying());
        assert!(h.here.contains("a"), "it's connected as it was");
        // Stopped for two minutes: a wake, and said once.
        h.naps = wake::Naps::stopped_for(Duration::from_secs(120));
        assert!(h.told_awake(true, t));
        assert!(!h.told_awake(true, t));
    }
}
