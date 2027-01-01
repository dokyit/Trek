//! This computer's half of waking (docs/MULTI-MACHINE.md, "Waking a computer"), as another Trek or
//! a phone asks: how this one can be woken (`wake_info`), the computers a paired device introduces
//! (`wake_peers`, each met once on the local network and kept in `mobile/wake.json`), and the
//! packet sent for one of them (`wake`). And what the network waking this one asks of it: to stay up
//! while somebody uses it from a device.

use crate::wake;
use crate::workspace::Workspace;
use gpui_kit::Context;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use trek_remote as tr;
use trek_remote::wake::{Here, Met};

/// A computer asked for again this soon had its packet a moment ago.
const JUST_SENT: Duration = Duration::from_secs(10);
/// How many wakes a device may ask for in a minute.
const A_MINUTE: usize = 6;
/// How long this computer stays up after it was last used from a device, whether or not a turn runs.
const STAY: Duration = Duration::from_secs(120);

/// A Mac that woke halfway tells a device that's connected that it's asleep, unless it's used within
/// this long: it may sleep again after ten seconds, and the device's pings alone would wake it anew.
const HALF_AWAKE: Duration = Duration::from_secs(3);
/// It said it's going to sleep, and hasn't after this long awake: it won't. A busy Mac takes a minute
/// to get there: its apps may hold it up for 30 seconds, twice.
const STAYED_UP: Duration = Duration::from_secs(90);
/// macOS wakes halfway, says nothing of it, and nothing of the sleep after it either.
const WAKES_HALFWAY: bool = cfg!(any(target_os = "macos", test, feature = "test-support"));

/// What this computer tells the devices connected of its sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Says {
    Asleep,
    Awake,
    /// It said that it sleeps, and stays up for somebody after all.
    StaysUp,
}

/// What's to be done for a device that asks for a packet.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// Send it, to the computer of this name: the number of this send, for `WakeHost::went`.
    Send(u64, String, Vec<tr::WakeAdapter>),
    /// One goes out now: it's told how that went (`WakeHost::went`).
    Waits,
    /// One just went.
    Went,
}

/// A computer met: how to wake it, for the device that introduced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Card {
    from: String,
    id: String,
    name: String,
    fingerprint: String,
    adapters: Vec<tr::WakeAdapter>,
}

/// A packet going out now.
struct Sending {
    /// Its number: one that began before the phone server started again ends in the new `WakeHost`.
    n: u64,
    /// Who asked for the same computer meanwhile.
    waits: Vec<tr::Reply<()>>,
}

/// The number of the last send, of every `WakeHost` there was.
static SENDS: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub struct WakeHost {
    /// Where the cards are kept (`None`: nowhere, in tests).
    file: Option<PathBuf>,
    cards: Vec<Card>,
    /// When a packet last went out for each computer.
    sent: HashMap<String, Instant>,
    /// Those a packet is going out for now.
    sending: HashMap<String, Sending>,
    /// When each device last asked.
    asked: HashMap<String, Vec<Instant>>,
    /// The last introduction each device made: one that took longer to meet doesn't undo it.
    introduced: HashMap<String, u64>,
    naps: wake::Naps,
    /// The devices connected. One from before a sleep may be gone without anyone having noticed.
    here: HashSet<String>,
    /// When each was last used by somebody (`trek_remote::ClientMessage::is_use`), since this
    /// computer last slept.
    used: HashMap<String, Instant>,
    /// It slept and woke, and is still half awake or hasn't gone unused for long since.
    woke: Option<Instant>,
    staying: bool,
    /// It slept, and isn't known to be awake for somebody at it (`wake::wide_awake`).
    halfway: bool,
    /// Halfway awake: when to tell the devices that it's asleep, unless it's used by then.
    tell_at: Option<Instant>,
    /// It told them that it sleeps, since it last did.
    said_asleep: bool,
    /// When it said it's going to sleep, until it has, or stayed up.
    said_at: Option<Instant>,
    #[cfg(target_os = "macos")]
    serving: Option<wake::Serving>,
}

impl WakeHost {
    /// With the cards kept before, of the devices still `paired` (held ones too).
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

    /// Device `from` introduces computers: the number to ask `is_latest` of once they've been met.
    fn introduces(&mut self, from: &str) -> u64 {
        let n = self.introduced.entry(from.to_string()).or_default();
        *n += 1;
        *n
    }

    fn is_latest(&self, from: &str, n: u64) -> bool {
        self.introduced.get(from) == Some(&n)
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

    /// What to do for `req`. Counts the asking.
    fn asked(&mut self, req: &tr::WakeRequest, now: Instant) -> tr::HostResult<Asked> {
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
            return Ok(Asked::Went);
        }
        if self.sending.contains_key(&card.id) {
            return Ok(Asked::Waits);
        }
        let n = SENDS.fetch_add(1, Ordering::Relaxed) + 1;
        self.sending.insert(card.id, Sending { n, waits: vec![] });
        Ok(Asked::Send(n, card.name, card.adapters))
    }

    /// Send `n`, for `host`, went out, or didn't: everybody who asked for it meanwhile hears.
    fn went(&mut self, n: u64, host: &str, sent: &tr::HostResult<()>, now: Instant) {
        if sent.is_ok() {
            self.sent.insert(host.to_string(), now);
        }
        if self.sending.get(host).is_some_and(|s| s.n == n) {
            for reply in self.sending.remove(host).into_iter().flat_map(|s| s.waits) {
                let _ = reply.send(sent.clone());
            }
        }
    }

    /// Whether to stay up now: it slept, and since then somebody used it from a device that's
    /// connected, a moment ago, or a turn still runs. A turn goes on when the device leaves, as a
    /// phone does once it's locked. True when the answer changed.
    fn stay(&mut self, slept: bool, running: bool, now: Instant) -> bool {
        if slept {
            self.woke = Some(now);
            self.used.clear();
        }
        let lately = |at: &Instant| now.duration_since(*at) < STAY;
        let works = running && !self.used.is_empty();
        let going = self.used.values().any(lately) || works;
        if !going && !self.woke.as_ref().is_some_and(lately) {
            self.used.clear();
            // Half awake, it's about to sleep again however long that has lasted.
            if !self.halfway {
                self.woke = None;
            }
        }
        let connected = self.used.keys().any(|id| self.here.contains(id));
        let staying = self.woke.is_some() && going && (connected || works);
        std::mem::replace(&mut self.staying, staying) != staying
    }

    /// Device `id` connected, or left.
    pub(super) fn device(&mut self, id: &str, connected: bool, now: Instant) {
        match connected {
            true => {
                self.here.insert(id.to_string());
                if self.halfway {
                    self.tell_at = Some(now + HALF_AWAKE);
                }
            }
            false => {
                self.here.remove(id);
            }
        };
    }

    /// The system says it's going to sleep, and the devices were told.
    pub(crate) fn going_to_sleep(&mut self, now: Instant) {
        self.said_at = Some(now);
    }

    /// What to tell the devices now, after `stay`. `slept` as there; `awake`: it's awake for
    /// somebody at it.
    fn says(&mut self, slept: bool, awake: bool, now: Instant) -> Option<Says> {
        if slept {
            self.said_at = None;
            self.said_asleep = false;
            if WAKES_HALFWAY {
                self.halfway = true;
                self.tell_at = Some(now + HALF_AWAKE);
            }
        }
        if self.halfway && awake {
            self.halfway = false;
            self.tell_at = None;
            self.said_asleep = false;
            return Some(Says::Awake);
        }
        if (self.said_at).is_some_and(|at| now.duration_since(at) >= STAYED_UP) {
            self.said_at = None;
            return Some(Says::Awake);
        }
        if !self.halfway {
            return None;
        }
        // Said as soon as it lets go: it sleeps within seconds of that.
        if self.staying {
            self.tell_at = Some(now);
            // Else who uses it would leave it alone in a moment.
            return std::mem::take(&mut self.said_asleep).then_some(Says::StaysUp);
        }
        self.tell_at.take_if(|at| *at <= now)?;
        self.said_asleep = true;
        Some(Says::Asleep)
    }

    /// Somebody used this computer from device `id`: it's connected, whenever it did that.
    fn uses(&mut self, id: &str, now: Instant) {
        self.here.insert(id.to_string());
        self.used.insert(id.to_string(), now);
    }

    /// Up for somebody who uses it from a device, after the computer slept.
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
        let Some(n) = self.remote.as_mut().map(|r| r.wake.introduces(&from)) else {
            return;
        };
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
                // Unpaired while they met, or it introduced others since: nothing is kept of this.
                (remote.devices.iter().any(|d| d.device_id == from)
                    && remote.wake.is_latest(&from, n))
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
        let (n, name, adapters) = match remote.wake.asked(&req, Instant::now()) {
            Ok(Asked::Send(n, name, adapters)) => (n, name, adapters),
            Ok(Asked::Waits) => {
                if let Some(sending) = remote.wake.sending.get_mut(&req.host_id) {
                    sending.waits.push(reply);
                }
                return;
            }
            Ok(Asked::Went) => {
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
            let _ = this.update(cx, |ws, _| {
                if let Some(remote) = ws.remote.as_mut() {
                    remote.wake.went(n, &req.host_id, &sent, Instant::now());
                }
            });
            let _ = reply.send(sent);
        })
        .detach();
    }

    /// The system says it woke. Whether it slept is what `naps` sees: it also says so well after the
    /// wake was noticed, and as a Modern Standby begins (Windows).
    pub fn system_woke(&mut self, cx: &mut Context<Self>) {
        self.wake_tick(cx);
        // Only halfway, as a Mac can tell.
        if wake::wide_awake() == Some(false) {
            return;
        }
        if let Some(remote) = self.remote.as_mut() {
            remote.wake.halfway = false;
            remote.wake.tell_at = None;
            remote.wake.said_at = None;
        }
        self.tell_devices(Says::Awake);
    }

    /// Tell the devices connected. Windows pauses Trek as some PCs sleep: what's said of that is
    /// `power`'s.
    fn tell_devices(&self, says: Says) {
        // Awake again, this one looks for those it left alone, too.
        if says == Says::Awake {
            self.look_for_machines();
        }
        if self.power.is_some_and(|p| p.pauses) {
            return;
        }
        tracing::info!(?says, "wake: told the devices connected");
        match says {
            Says::Asleep => self.say_it_sleeps(),
            Says::Awake | Says::StaysUp => {
                if let Some(remote) = &self.remote {
                    remote.handle.push(tr::HostEvent::Awake);
                }
            }
        }
    }

    /// The network woke this computer just now, as `naps` would see.
    #[cfg(any(test, feature = "test-support"))]
    pub fn woken_halfway(&mut self, cx: &mut Context<Self>) {
        self.stay_for_devices(true, cx);
    }

    /// The sleep the system announced hasn't come for so long that it won't.
    #[cfg(any(test, feature = "test-support"))]
    pub fn sleep_didnt_come(&mut self, cx: &mut Context<Self>) {
        if let Some(remote) = self.remote.as_mut() {
            remote.wake.said_at = Instant::now().checked_sub(STAYED_UP);
        }
        self.stay_for_devices(false, cx);
    }

    /// Every tick while the server runs.
    pub(super) fn wake_tick(&mut self, cx: &mut Context<Self>) {
        let slept = (self.remote.as_mut()).is_some_and(|r| r.wake.naps.slept());
        self.stay_for_devices(slept, cx);
    }

    /// Somebody is using this computer from device `id`. Acted on at once, not at the next tick: a
    /// Mac that a packet woke goes back to sleep within ten seconds.
    pub(super) fn device_uses(&mut self, id: &str, cx: &mut Context<Self>) {
        // The sleep before it first, or it would be taken for something from before.
        self.wake_tick(cx);
        if let Some(remote) = self.remote.as_mut() {
            remote.wake.uses(id, Instant::now());
        }
        self.stay_for_devices(false, cx);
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
        let now = Instant::now();
        if remote.wake.stay(slept, running, now) {
            tracing::info!(staying = remote.wake.staying, "wake: up for a device");
            #[cfg(target_os = "macos")]
            {
                let held = remote.wake.serving.take();
                remote.wake.serving = remote.wake.staying.then(wake::Serving::start).flatten();
                // Let go a moment later: the devices hear that it sleeps first.
                if let Some(held) = held {
                    cx.spawn(async move |_, cx| {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        drop(held);
                    })
                    .detach();
                }
            }
            cx.notify();
        }
        let awake = remote.wake.halfway && wake::wide_awake() == Some(true);
        if let Some(says) = remote.wake.says(slept, awake, now) {
            // The sleep it announced is over, or didn't come: unplugging it later says nothing of
            // one. (A PC that pauses may still be held up through its sleep: `power_is`.)
            if says == Says::Awake && !self.power.is_some_and(|p| p.pauses) {
                self.asleep = false;
            }
            self.tell_devices(says);
        }
    }

    /// Up for somebody who uses it from a device, after this computer slept (`system::sync` holds idle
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
            asleep: false,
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

    /// `from` asks for Studio, and a packet goes out for it: that send's number.
    fn sends(h: &mut WakeHost, from: &str, now: Instant) -> u64 {
        match h.asked(&ask("studio", from), now).unwrap() {
            Asked::Send(n, ..) => n,
            other => panic!("{other:?}"),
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
        let asked = h.asked(&ask("studio", "a"), now).unwrap();
        assert!(matches!(asked, Asked::Send(..)));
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
    fn an_introduction_that_took_longer_doesnt_undo_a_later_one() {
        let mut h = WakeHost::default();
        let (first, other) = (h.introduces("a"), h.introduces("b"));
        let second = h.introduces("a");
        assert!(!h.is_latest("a", first) && h.is_latest("a", second));
        assert!(h.is_latest("b", other), "another device's is its own");
    }

    #[test]
    fn asking_again_and_again_is_held_back() {
        let mut h = WakeHost::default();
        h.met("a", vec![(peer("studio"), on([192, 168, 1, 20]))], &[]);
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let sends = |h: &mut WakeHost, s| {
            let asked = h.asked(&ask("studio", "a"), at(s)).unwrap();
            if let Asked::Send(n, ..) = asked {
                h.went(n, "studio", &Ok(()), at(s));
            }
            matches!(asked, Asked::Send(..))
        };
        assert!(sends(&mut h, 0));
        let again = h.asked(&ask("studio", "a"), at(3)).unwrap();
        assert_eq!(again, Asked::Went);
        for s in [11, 22, 33, 44] {
            assert!(sends(&mut h, s));
        }
        assert_eq!(
            h.asked(&ask("studio", "a"), at(55)).unwrap_err().code,
            tr::ErrorCode::RateLimited
        );
        assert!(sends(&mut h, 64));
    }

    #[test]
    fn who_asks_while_a_packet_goes_out_hears_how_that_went() {
        let mut h = WakeHost::default();
        for from in ["a", "b"] {
            h.met(from, vec![(peer("studio"), on([192, 168, 1, 20]))], &[]);
        }
        let now = Instant::now();
        let first = sends(&mut h, "a", now);
        assert_eq!(h.asked(&ask("studio", "b"), now).unwrap(), Asked::Waits);
        let (reply, mut heard) = tokio::sync::oneshot::channel();
        h.sending.get_mut("studio").unwrap().waits.push(reply);
        assert!(heard.try_recv().is_err(), "nothing went yet");
        h.went(first, "studio", &Err(tr::HostError::conflict("no")), now);
        assert!(heard.try_recv().unwrap().is_err());
        // None went: the next one is sent.
        let next = sends(&mut h, "b", now);
        h.went(next, "studio", &Ok(()), now);
        assert_eq!(h.asked(&ask("studio", "a"), now).unwrap(), Asked::Went);
    }

    #[test]
    fn a_send_from_before_a_restart_answers_nobody_who_waits_for_a_later_one() {
        let now = Instant::now();
        let started = || {
            let mut h = WakeHost::default();
            h.met("a", vec![(peer("studio"), on([192, 168, 1, 20]))], &[]);
            h
        };
        let old = sends(&mut started(), "a", now);
        // The phone server started again while that one went out.
        let mut h = started();
        let new = sends(&mut h, "a", now);
        let (reply, mut heard) = tokio::sync::oneshot::channel();
        h.sending.get_mut("studio").unwrap().waits.push(reply);
        h.went(old, "studio", &Err(tr::HostError::conflict("no")), now);
        assert!(heard.try_recv().is_err(), "its own hasn't gone yet");
        let again = h.asked(&ask("studio", "a"), now).unwrap();
        assert_eq!(again, Asked::Waits, "nor does a second one go out");
        h.went(new, "studio", &Ok(()), now);
        assert!(heard.try_recv().unwrap().is_ok());
    }

    #[test]
    fn it_stays_up_while_somebody_uses_it_after_a_sleep() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.device("a", true, t);
        h.uses("a", at(0));
        assert!(!h.stay(false, true, at(0)), "never slept");
        // The connection survives the sleep.
        assert!(!h.stay(true, true, at(1)), "it was used before that");
        assert!(!h.stay(false, true, at(2)), "connected, no more");
        h.uses("a", at(3));
        assert!(h.stay(false, false, at(3)) && h.staying());
        h.uses("a", at(100));
        assert!(!h.stay(false, false, at(200)) && h.staying(), "used again");
        assert!(!h.stay(false, true, at(400)) && h.staying(), "a turn");
        assert!(h.stay(false, false, at(401)) && !h.staying());
        h.uses("a", at(500));
        assert!(!h.stay(false, true, at(500)), "it's up by itself");
        // The next nap, however short.
        h.stay(true, false, at(600));
        h.uses("a", at(601));
        assert!(h.stay(false, false, at(601)) && h.staying());
        h.device("a", false, t);
        assert!(h.stay(false, false, at(602)) && !h.staying(), "it left");
        h.device("a", true, t);
        assert!(h.stay(false, false, at(603)) && h.staying(), "for a moment");
    }

    #[test]
    fn a_turn_it_was_woken_for_goes_on_when_the_device_leaves() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.stay(true, false, at(0));
        h.says(true, false, at(0));
        h.uses("a", at(1));
        assert!(h.stay(false, true, at(1)) && h.staying());
        h.device("a", false, at(5));
        for s in [5, 60, 600] {
            assert!(!h.stay(false, true, at(s)) && h.staying(), "{s}");
            assert_eq!(h.says(false, false, at(s)), None, "{s}");
        }
        assert!(h.stay(false, false, at(601)) && !h.staying(), "it's done");
        assert_eq!(h.says(false, false, at(601)), Some(Says::Asleep));
        // Another turn here isn't the device's.
        assert!(!h.stay(false, true, at(700)) && !h.staying());
    }

    #[test]
    fn a_device_that_connects_and_does_nothing_keeps_nothing_up() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        h.stay(true, true, t);
        h.device("a", true, t);
        assert!(!h.stay(false, true, t + Duration::from_secs(1)) && !h.staying());
    }

    #[test]
    fn a_sleep_ends_what_was_held_before_it() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        h.stay(true, false, t);
        h.uses("a", t);
        assert!(h.stay(false, false, t) && h.staying());
        assert!(
            h.stay(true, false, t) && !h.staying(),
            "somebody chose Sleep"
        );
    }

    #[test]
    fn half_awake_and_unused_it_says_it_sleeps_and_once_only() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.device("a", true, at(0));
        assert_eq!(h.says(false, false, at(1)), None, "it never slept");
        assert_eq!(h.says(true, false, at(10)), None, "somebody may want it");
        assert_eq!(h.says(false, false, at(13)), Some(Says::Asleep));
        assert_eq!(h.says(false, false, at(20)), None, "said");
        // One that connects meanwhile hears it too.
        h.device("b", true, at(21));
        assert_eq!(h.says(false, false, at(22)), None);
        assert_eq!(h.says(false, false, at(24)), Some(Says::Asleep));
        // Somebody at the Mac.
        assert_eq!(h.says(false, true, at(30)), Some(Says::Awake));
        assert_eq!(h.says(false, true, at(31)), None);
        h.device("a", true, at(32));
        assert_eq!(h.says(false, true, at(40)), None, "awake as any other");
    }

    #[test]
    fn used_after_a_half_wake_it_says_it_sleeps_as_it_lets_go() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.stay(true, false, at(0));
        assert_eq!(h.says(true, false, at(0)), None);
        h.uses("a", at(1));
        for s in [1, 5, 60, 120] {
            h.stay(false, false, at(s));
            assert_eq!(h.says(false, false, at(s)), None, "{s}: in use");
        }
        assert!(h.stay(false, false, at(121)) && !h.staying());
        assert_eq!(h.says(false, false, at(121)), Some(Says::Asleep));
    }

    #[test]
    fn used_just_as_it_said_it_sleeps_it_takes_that_back() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.device("a", true, at(0));
        h.stay(true, false, at(0));
        h.says(true, false, at(0));
        assert_eq!(h.says(false, false, at(3)), Some(Says::Asleep));
        h.uses("a", at(4));
        assert!(h.stay(false, false, at(4)) && h.staying());
        assert_eq!(h.says(false, false, at(4)), Some(Says::StaysUp));
        assert_eq!(h.says(false, false, at(5)), None, "once");
        assert!(h.stay(false, false, at(124)) && !h.staying());
        assert_eq!(h.says(false, false, at(124)), Some(Says::Asleep));
    }

    #[test]
    fn used_late_in_a_long_half_wake_it_stays_up() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.device("a", true, at(0));
        h.stay(true, false, at(0));
        h.says(true, false, at(0));
        // macOS can stay half awake for minutes.
        assert!(!h.stay(false, false, at(160)) && !h.staying(), "unused");
        h.uses("a", at(170));
        assert!(h.stay(false, false, at(170)) && h.staying());
        assert!(!h.stay(false, false, at(289)) && h.staying());
        assert!(h.stay(false, false, at(290)) && !h.staying());
        // What was used before doesn't count for a turn that starts later.
        assert!(!h.stay(false, true, at(400)) && !h.staying());
        // Somebody came to it: it's awake as any other.
        h.says(false, true, at(410));
        h.stay(false, false, at(411));
        h.uses("a", at(420));
        assert!(!h.stay(false, false, at(420)) && !h.staying());
    }

    #[test]
    fn a_sleep_that_doesnt_come_is_taken_back() {
        let mut h = WakeHost::default();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        h.going_to_sleep(at(0));
        assert_eq!(h.says(false, false, at(60)), None, "a busy Mac");
        assert_eq!(h.says(false, false, at(90)), Some(Says::Awake));
        assert_eq!(h.says(false, false, at(130)), None);
        // One that does come isn't, a minute later either.
        h.going_to_sleep(at(200));
        assert_eq!(h.says(true, false, at(260)), None);
        assert_eq!(h.says(false, false, at(263)), Some(Says::Asleep));
        assert_eq!(h.says(false, false, at(300)), None);
    }
}
