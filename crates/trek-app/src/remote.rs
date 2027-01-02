//! Trek on your iPhone, the Mac side: the phone server (`trek-remote`) answered from the
//! workspace. Off until Settings › Phone turns it on. Phones pair with a one-time code shown as
//! a QR code, then connect with their own token over TLS pinned to this Mac's certificate.
//!
//! What a phone can do is what the Mac's own controls do: read threads, send a follow-up (steered
//! or queued as the user's setting says), start a thread, answer an approval, a question or a
//! plan, stop a turn; read usage, Basecamp and notes; review, commit and merge git work; change
//! some settings. Trek's own commands run as typed on the Mac, except that Full access stays
//! locked until the Mac unlocks it (whichever way it's asked for), and commands that move the
//! Mac's window (`/new`) open the phone's sheet instead. Nothing is ever answered on the phone's
//! behalf.
//!
//! Changes go out on a short tick while the server runs: thread rows that changed, and the
//! transcript items of threads a phone has open (by index; each change takes the next `seq` of
//! that thread, as the protocol asks). A tick looks only at what can have changed: nothing for a
//! thread whose transcript didn't move, and from the first item edited (or the one streaming)
//! on for one that did. A thread no phone has open any more isn't followed (the server says
//! when, `unwatch`); one opened again carries on from where it was. Long transcripts open at
//! their end (`subscribe` with a `limit`) and are paged in (`transcript_before`); items no phone
//! has been sent aren't followed either.

use crate::workspace::permission_requests::EveryTime;
use crate::workspace::{
    ForkAt, LineageRow, LiveThread, Route, ThreadState, Workspace, WorkspaceEvent,
};
use gpui_kit::{AsyncApp, Context, Task, WeakEntity};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash as _, Hasher as _};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use trek_core::store::{Item, Section, Thread, ToolStatus, now_ms};
use trek_core::{AgentId, RunState};
use trek_i18n::{Said, t};
use trek_remote as tr;

mod agent_sign_in;
mod attachments;
mod background;
mod bars;
mod basecamp;
pub mod bonjour;
mod bot_chats;
mod bot_setup;
mod cards;
mod catch_up;
mod commands;
mod designs;
pub mod firewall;
pub(crate) mod git;
mod icons;
mod integrations;
pub mod link;
mod look;
pub(crate) mod machines;
mod media;
mod muse;
pub(crate) mod notes;
pub mod phone_update;
mod pull_requests;
mod queue;
mod rules;
pub mod search;
mod settings;
mod side_chat;
mod staff;
pub mod step;
mod sub_agent_view;
mod sub_agents;
mod thread_actions;
mod thread_parity;
mod thread_truth;
pub mod uploads;
mod usage;
pub mod wake;

/// How often changes go out to phones.
const TICK: Duration = Duration::from_millis(250);
/// A phone server that couldn't start is tried again after this long.
pub const RETRY: Duration = Duration::from_secs(10);
/// How often this Mac's network interfaces are looked at while the server runs, so a new address
/// (another network, DHCP, Wi-Fi back after sleep) is the one phones are told to dial. The server
/// listens on every interface, so it carries on as it is meanwhile.
const ADDRESSES_EVERY: Duration = Duration::from_secs(5);
/// Settled threads beyond this many (newest first) stay off the phone.
const SETTLED_ON_PHONE: usize = 150;

/// The running phone server and what's been sent through it.
pub struct Remote {
    pub handle: tr::RemoteHandle,
    /// The pairing code on screen, if any.
    pub offer: Option<tr::PairingOffer>,
    /// This Mac's addresses as last found (`follow_addresses`).
    pub addresses: Addresses,
    /// Where the pairing code points phones (`host:port`).
    pub advertise: String,
    /// Every address phones may dial, `advertise` first (it listens on every interface).
    pub routes: Vec<String>,
    /// The port and reach it started with: a change restarts it.
    started_with: (u16, trek_core::settings::Reach),
    /// Whether it serves the web remote (`settings.mobile.web` when it started): a change
    /// restarts it. `None` for a server started some other way (a test's), which the setting
    /// leaves as it is.
    pub web: Option<bool>,
    /// Paired devices and which are connected, refreshed from the server's notices.
    pub devices: Vec<tr::DeviceInfo>,
    /// Devices that wait for the owner's word (`workspace::seals`).
    pub held: Vec<tr::DeviceInfo>,
    pub connected: HashSet<String>,
    /// Thread rows as last sent.
    pub sent: HashMap<String, tr::ThreadSummary>,
    /// Rows of threads the list leaves out (sub-agents, threads opened from a search), as last sent.
    pub unlisted: HashMap<String, tr::ThreadSummary>,
    /// How phones answered requests, by thread and request id, so their cards close saying so.
    pub answered: HashMap<(String, String), tr::AnswerResponse>,
    /// Transcripts phones have open: followed every tick.
    pub watched: HashMap<String, Watched>,
    /// Transcripts no phone has open any more, as they were last sent: nothing is done for them
    /// each tick, and a phone opening one again carries on where they left off (seq, and what
    /// changed since).
    pub dormant: HashMap<String, Watched>,
    /// The requests of each thread answered from a device, for one that reads it afresh.
    pub told: HashMap<String, Vec<thread_truth::Told>>,
    /// What the thread rows were last built from (`push_remote_changes`).
    rows_key: Option<(u64, u64, i64)>,
    /// Each open transcript as the rows last saw it (`row_mark`): only the rows of those that
    /// moved are built again.
    rows_marks: HashMap<String, (u64, usize)>,
    /// The projects, agents (with their models) and Full access phones were last sent, hashed:
    /// only a snapshot carries them, so one goes out when they change (`push_remote_changes`).
    pub snapshot_key: Option<u64>,
    /// The server announced on the local network, on Wi-Fi (`bonjour`).
    advert: Option<bonjour::Advert>,
    /// What Bonjour announces it as: this Mac's name and lasting id. `None`: never announced
    /// (tests).
    pub announce: Option<(String, String)>,
    /// Which connections the server takes; the server reads it as each one comes, and
    /// `follow_addresses` keeps the tailnet address in it current.
    pub policy: Arc<std::sync::Mutex<link::LinkPolicy>>,
    /// Waking other computers for the paired devices, and staying up once woken (`wake`).
    pub wake: wake::WakeHost,
    _tasks: Vec<Task<()>>,
}

impl Remote {
    /// What to install so a phone finds this computer again by itself, where that's missing.
    #[cfg(target_os = "linux")]
    pub fn finds_note(&self) -> Option<String> {
        let unheard = self.advert.as_ref()?.unheard();
        unheard.then(|| t!("mobile-no-avahi"))
    }

    /// Take the paired devices from the server again.
    pub fn read_devices(&mut self) {
        self.devices = self.handle.devices();
        self.held = self.handle.held_devices();
    }

    /// A server just started, with nothing sent through it yet. Its paired devices and the
    /// phones connected already are read from it: call this after subscribing to its notices
    /// (`hear_notices`), as a phone that connected before then was announced to no one.
    pub fn new(
        handle: tr::RemoteHandle,
        addresses: Addresses,
        advertise: String,
        routes: Vec<String>,
        started_with: (u16, trek_core::settings::Reach),
        advert: Option<bonjour::Advert>,
        tasks: Vec<Task<()>>,
    ) -> Self {
        let devices = handle.devices();
        let held = handle.held_devices();
        let connected = handle.connected_devices().into_iter().collect();
        // One that's held is still paired.
        let wake = wake::WakeHost::load(&[&devices[..], &held[..]].concat());
        Remote {
            handle,
            offer: None,
            addresses,
            advertise,
            routes,
            started_with,
            web: None,
            devices,
            held,
            connected,
            sent: HashMap::new(),
            unlisted: HashMap::new(),
            answered: HashMap::new(),
            watched: HashMap::new(),
            dormant: HashMap::new(),
            told: HashMap::new(),
            rows_key: None,
            rows_marks: HashMap::new(),
            snapshot_key: None,
            advert,
            announce: None,
            policy: Arc::new(std::sync::Mutex::new(link::LinkPolicy {
                reach: started_with.1,
                tailscale: None,
            })),
            wake,
            _tasks: tasks,
        }
    }

    /// Send a listed thread's row, if it isn't as last sent.
    fn send_row(&mut self, row: tr::ThreadSummary) {
        if self.sent.get(&row.id) != Some(&row) {
            self.sent.insert(row.id.clone(), row.clone());
            #[cfg(any(test, feature = "test-support"))]
            tests::ROWS_PUSHED.with(|r| r.borrow_mut().push(row.clone()));
            self.handle.push(tr::HostEvent::Thread(row));
        }
    }

    // Read by `phone_link`, which Settings › Phone is yet to show.
    #[allow(dead_code)]
    fn policy(&self) -> link::LinkPolicy {
        *self.policy.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What of an open transcript its row is built from can have changed when this has: its revision,
/// and its background tasks being stopped, which change no transcript (the phone's strip says
/// "Stopping…" at once).
fn row_mark(live: &crate::workspace::LiveThread) -> (u64, usize) {
    let stopping = live.background.iter().filter(|b| b.stopping).count();
    (live.revision, stopping)
}

/// A transcript phones follow: what each item looked like when last sent.
pub struct Watched {
    /// The last seq handed out.
    pub seq: u64,
    /// Phones that saw less than this get the whole transcript again (`tr::Transcript::base`).
    base: u64,
    /// Each item, by index: its seq, and the hash of what was sent.
    items: Vec<Sent>,
    /// Items before this one haven't gone to any phone (a subscribe with a `limit` left them
    /// out): changes to them aren't sent, and a page of them brings them as they are.
    from: usize,
    /// Requests shown as cards, by id, as last sent, with their seq.
    requests: Vec<(String, tr::ItemBody, u64)>,
    /// Requests closed since, as their resolved cards, with the seq they closed at (the last
    /// [`CLOSED_KEPT`]): a phone catching up gets those it missed (`remote_transcript`).
    closed: Vec<(String, tr::ItemBody, u64)>,
    /// The files each turn changed, by the index of its turn end, as last sent.
    changes: HashMap<usize, Sent>,
    /// What the transcript was last looked at with: its revision, the item streaming, the
    /// thread's folder (tool rows name paths in it).
    revision: u64,
    streaming: Option<usize>,
    cwd: Option<PathBuf>,
    /// Turns' changed files are looked at again on the next tick (one was counted, or waits).
    recount: bool,
    /// When the item streaming was last sent, and whether it has changed since but was held
    /// back (`STREAM_STEP`): it goes on a later tick, whether or not more of it comes.
    stream_sent: Option<std::time::Instant>,
    held: bool,
    /// It had sub-agents at work at the last tick: their rows change while nothing else in the
    /// transcript does (one of Trek's works in a thread of its own), so they're looked at every
    /// tick meanwhile, and once more after the last is done.
    subs_live: bool,
}

/// An answer still streaming is sent whole each time it grows: every tick while it's shorter
/// than this, and that much less often for each time it's longer (a megabyte: every four
/// seconds). Sent every tick whatever its length, a long answer cost its length squared, in
/// bytes to the phone and in work on this Mac's main thread.
const STREAM_STEP: usize = 64 << 10;

/// Thread rows are built and compared at least this often (the times they show move on), and
/// otherwise only when something of the threads has changed (`Workspace::threads_gen`): with
/// hundreds of threads and nothing happening, a tick does nothing. While an answer streams, only
/// its own thread's row and those of the threads above it are (`push_moved_rows`).
const ROWS_AT_LEAST_MS: i64 = 4_000;
/// What only a snapshot carries (projects, agents and their models, how the Mac looks) is built and
/// compared every so many ticks: once a second. It's a copy of every model of every agent.
const CHOICES_EVERY: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Sent {
    seq: u64,
    /// `None`: not sent yet.
    hash: Option<u64>,
}

impl Watched {
    /// Nothing sent yet, `len` items numbered. Seqs start at the time (in µs) so a phone holding
    /// seqs from before Trek last started can't take them for this run's.
    fn fresh(len: usize) -> Self {
        let seq = now_ms().max(0) as u64 * 1000;
        Watched {
            seq,
            base: seq,
            items: vec![Sent { seq, hash: None }; len],
            from: len,
            requests: vec![],
            closed: vec![],
            changes: HashMap::new(),
            revision: 0,
            streaming: None,
            cwd: None,
            recount: false,
            stream_sent: None,
            held: false,
            subs_live: false,
        }
    }

    /// The transcript went shorter (a rewind, a rewrite): numbered afresh, nothing sent, and
    /// phones that saw it before read it whole again.
    fn restart(&mut self, len: usize) {
        self.seq += 1;
        self.base = self.seq;
        self.items = vec![
            Sent {
                seq: self.seq,
                hash: None
            };
            len
        ];
        self.from = len;
        self.requests.clear();
        self.closed.clear();
        self.changes.clear();
    }
}

/// How many closed requests a followed thread remembers for phones catching up.
const CLOSED_KEPT: usize = 32;

/// This Mac's IPv4 addresses a phone could reach.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Addresses {
    pub lan: Option<Ipv4Addr>,
    pub tailscale: Option<Ipv4Addr>,
    /// What Tailscale says of the tailnet, when it's up: whether a phone could reach this Mac
    /// over it at all.
    pub tailnet: Option<Tailnet>,
}

/// The tailnet as Tailscale reports it (`tailscale status --json`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tailnet {
    /// The account this Mac is signed in with ("dokyit@").
    pub account: Option<String>,
    /// iPhones and iPads in it, and how many of them are online now.
    pub phones: usize,
    pub phones_online: usize,
    /// Every other device in it: where a paired machine may be found once it's on the tailnet
    /// too (`machines::tailnet_routes`).
    pub peers: Vec<TailnetPeer>,
}

/// Another device in the tailnet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TailnetPeer {
    /// Its own name for itself (`W-Desk`).
    pub host_name: String,
    /// Its MagicDNS name (`w-desk.tail1234.ts.net.`).
    pub dns_name: String,
    pub ips: Vec<IpAddr>,
    pub online: bool,
}

impl Tailnet {
    /// Read from `tailscale status --json`.
    pub fn parse(json: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        let user = v.get("Self")?.get("UserID")?.as_i64()?;
        let account = v
            .get("User")
            .and_then(|u| u.get(user.to_string()))
            .and_then(|u| u.get("LoginName"))
            .and_then(|n| n.as_str())
            .map(str::to_string);
        let phones: Vec<&serde_json::Value> = v
            .get("Peer")
            .and_then(|p| p.as_object())
            .map(|peers| {
                peers
                    .values()
                    .filter(|p| p.get("OS").and_then(|o| o.as_str()) == Some("iOS"))
                    .collect()
            })
            .unwrap_or_default();
        let phones_online = phones
            .iter()
            .filter(|p| p.get("Online").and_then(|o| o.as_bool()) == Some(true))
            .count();
        let text = |p: &serde_json::Value, key: &str| {
            p.get(key)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let peers = v
            .get("Peer")
            .and_then(|p| p.as_object())
            .map(|peers| {
                peers
                    .values()
                    .map(|p| TailnetPeer {
                        host_name: text(p, "HostName"),
                        dns_name: text(p, "DNSName"),
                        ips: p
                            .get("TailscaleIPs")
                            .and_then(|ips| ips.as_array())
                            .into_iter()
                            .flatten()
                            .filter_map(|ip| ip.as_str()?.parse().ok())
                            .collect(),
                        online: p.get("Online").and_then(|o| o.as_bool()) == Some(true),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            account,
            phones: phones.len(),
            phones_online,
            peers,
        })
    }
}

impl Addresses {
    /// This computer's addresses, from a fresh network snapshot. Off the main thread: it may ask
    /// Tailscale.
    pub(crate) fn find_in(input: &AddressInputs) -> Self {
        let mut out = Self::from_interfaces_preferring(
            &input.interfaces,
            tailscale_ip(),
            input.default_route,
        );
        if out.tailscale.is_some() {
            out.tailnet = tailscale(&["status", "--json"])
                .as_deref()
                .and_then(Tailnet::parse);
        }
        out
    }

    /// Which of `interfaces` (name, address) phones reach this Mac at. Tailscale's is the one its
    /// CLI names (`asked`), else a 100.64/10 address on a tunnel (`utun…`): that range alone is
    /// also carrier-grade NAT, which hotspots and some ISPs hand out on Wi-Fi.
    #[cfg(any(test, feature = "test-support"))]
    pub fn from_interfaces(interfaces: &[(String, Ipv4Addr)], asked: Option<Ipv4Addr>) -> Self {
        Self::from_interfaces_preferring(interfaces, asked, None)
    }

    /// [`Self::from_interfaces`], preferring the address the default route actually leaves from.
    /// Interface enumeration order is not meaningful: on Windows in particular a VirtualBox or
    /// Hyper-V adapter can otherwise come before Wi-Fi and put its host-only address in the
    /// pairing link.
    pub fn from_interfaces_preferring(
        interfaces: &[(String, Ipv4Addr)],
        asked: Option<Ipv4Addr>,
        default_route: Option<Ipv4Addr>,
    ) -> Self {
        let shared = |ip: &Ipv4Addr| {
            let [a, b, ..] = ip.octets();
            a == 100 && (64..128).contains(&b)
        };
        let tailscale = asked
            .filter(|ip| interfaces.iter().any(|(_, a)| a == ip))
            .or_else(|| {
                interfaces
                    .iter()
                    .find(|(name, ip)| {
                        (is_tailscale(name) || name.starts_with("utun")) && shared(ip)
                    })
                    .map(|(_, ip)| *ip)
            });
        let lan_candidate =
            |(name, ip): &&(String, Ipv4Addr)| !is_virtual_or_tunnel(name) && ip.is_private();
        let lan = default_route
            .and_then(|preferred| {
                interfaces
                    .iter()
                    .find(|entry| lan_candidate(entry) && entry.1 == preferred)
            })
            .or_else(|| interfaces.iter().find(lan_candidate))
            .map(|(_, ip)| *ip);
        Self {
            lan,
            tailscale,
            tailnet: None,
        }
    }
}

fn is_tailscale(name: &str) -> bool {
    name.get(..9)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("tailscale"))
}

/// Interfaces whose private addresses belong to a tunnel, VM, or local virtual switch rather
/// than the LAN a second physical computer shares. Friendly names vary by platform and client.
pub(crate) fn is_virtual_or_tunnel(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let compact: String = lower
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    lower.starts_with("utun")
        || lower.starts_with("tun")
        || lower.starts_with("tap")
        || lower.starts_with("wg")
        || [
            "tailscale",
            "openvpn",
            "wireguard",
            "wintun",
            "zerotier",
            "vpn",
            "virtualbox",
            "vmware",
            "vethernet",
            "hyperv",
            "docker",
            "wsl",
            "loopback",
            "parallels",
        ]
        .iter()
        .any(|kind| compact.contains(kind))
}

/// The network facts that decide the address put in pairing links. The default route belongs in
/// the snapshot too: a VPN or adapter metric can change it without adding or removing an address.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AddressInputs {
    interfaces: Vec<(String, Ipv4Addr)>,
    default_route: Option<Ipv4Addr>,
}

impl AddressInputs {
    pub(crate) fn read() -> Self {
        Self {
            interfaces: interface_addresses(),
            default_route: default_route_ipv4().unwrap_or_default(),
        }
    }

    /// [`read`](Self::read), to compare with an earlier one: `None` when it can't be told now (no
    /// socket can be opened), which is no change of network.
    pub(crate) fn look() -> Option<Self> {
        Some(Self {
            default_route: default_route_ipv4().ok()?,
            interfaces: interface_addresses(),
        })
    }
}

/// How many looks in a row a computer that had a default route goes without one before its other
/// addresses are taken for it.
const ROUTELESS_LOOKS: u32 = 12;

/// A computer whose network isn't up yet (just woken, say) has no default route, and an adapter
/// that leads to no other computer (a VM's own network) may be the only one with an address. Phones
/// keep the address they have through that. Looks are counted, not time: a computer that sleeps
/// again meanwhile hasn't looked.
#[derive(Default)]
struct Routeless(u32);

impl Routeless {
    /// Whether `now`, which isn't `seen`, is a network still coming up.
    fn waits(&mut self, seen: &AddressInputs, now: &AddressInputs) -> bool {
        if seen.default_route.is_none() || now.default_route.is_some() {
            self.0 = 0;
            return false;
        }
        self.0 += 1;
        self.0 < ROUTELESS_LOOKS
    }
}

/// The IPv4 address the operating system would use for its default route, `None` without one. UDP
/// `connect` only asks the routing table for a source address; it sends no packet. An error is
/// having no socket to ask with.
fn default_route_ipv4() -> std::io::Result<Option<Ipv4Addr>> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0")?;
    let address = (socket.connect("1.1.1.1:9")).and_then(|()| socket.local_addr());
    Ok(address.ok().and_then(|address| match address.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() => Some(ip),
        _ => None,
    }))
}

/// This Mac's tailnet address as Tailscale gives it (`tailscale ip -4`), when it's running.
/// Waits two seconds at most.
fn tailscale_ip() -> Option<Ipv4Addr> {
    first_ipv4(&tailscale(&["ip", "-4"])?)
}

/// What Tailscale's CLI prints for `args`, when it's installed and answers within two seconds.
fn tailscale(args: &[&str]) -> Option<String> {
    use std::io::Read as _;
    use std::process::Stdio;
    #[cfg(windows)]
    let (app, name) = (
        PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe"),
        "tailscale.exe",
    );
    #[cfg(not(windows))]
    let (app, name) = (
        PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale"),
        "tailscale",
    );
    // On Windows the installer's own copy first: a `tailscale` further down PATH may be another
    // tailnet's (a second install, a build) rather than the one whose adapter is up.
    let installed = app.is_file().then_some(app);
    let cli = if cfg!(windows) {
        installed.or_else(|| trek_core::detect::which(name))
    } else {
        trek_core::detect::which(name).or(installed)
    }?;
    let mut command = trek_core::procs::command(cli);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().ok()?;
    // Read as it comes: a whole tailnet's status is more than a pipe holds, and the CLI would
    // wait on us to read it while we waited on it to finish.
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        stdout.read_to_string(&mut out).ok().map(|_| out)
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Ok(Some(_)) => return None,
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.join().ok().flatten()
}

/// The first IPv4 address on a line of `tailscale ip -4`'s output (one per line, CRLF on Windows).
pub fn first_ipv4(output: &str) -> Option<Ipv4Addr> {
    output.lines().find_map(|l| l.trim().parse().ok())
}

/// What the pairing code tells phones to dial first. The server listens on every interface
/// whatever this says; the `reach` setting decides per connection which it serves
/// (`link::LinkPolicy`).
pub fn remote_endpoint(
    addresses: &Addresses,
    reach: trek_core::settings::Reach,
    port: u16,
) -> std::io::Result<(SocketAddr, String)> {
    let ip = match reach {
        trek_core::settings::Reach::Tailscale => addresses.tailscale.ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AddrNotAvailable,
                "Tailscale isn't connected; choose Wi-Fi or connect Tailscale",
            )
        })?,
        trek_core::settings::Reach::Wifi => addresses
            .lan
            .or(addresses.tailscale)
            .unwrap_or(Ipv4Addr::LOCALHOST),
    };
    Ok((SocketAddr::from((ip, port)), format!("{ip}:{port}")))
}

/// Where else phones reach the server, besides `remote_endpoint`'s: on Wi-Fi, the tailnet too
/// when Tailscale is up, so a phone paired at home still finds this Mac away from it (the
/// tailnet is the user's own network). "Tailscale" is the tailnet alone: whoever chose it may
/// not want Trek answering on the Wi-Fi it's on (and it doesn't: `link::LinkPolicy`).
pub fn other_endpoint(
    addresses: &Addresses,
    reach: trek_core::settings::Reach,
    port: u16,
) -> Option<SocketAddr> {
    match reach {
        trek_core::settings::Reach::Wifi => addresses
            .lan
            .and(addresses.tailscale)
            .map(|ip| SocketAddr::from((ip, port))),
        trek_core::settings::Reach::Tailscale => None,
    }
}

/// Every `host:port` phones may dial, the pairing code's first.
pub fn remote_routes(
    addresses: &Addresses,
    reach: trek_core::settings::Reach,
    port: u16,
) -> std::io::Result<Vec<String>> {
    let (_, first) = remote_endpoint(addresses, reach, port)?;
    Ok(std::iter::once(first)
        .chain(other_endpoint(addresses, reach, port).map(|a| a.to_string()))
        .collect())
}

/// The interface this Mac's address `local` is on (`en0`, `en7`, `utun4`), for the log: a
/// link-local IPv6 address names it in its scope, another is looked up among the interfaces.
fn interface_of(local: SocketAddr) -> Option<String> {
    if let SocketAddr::V6(v6) = local
        && v6.scope_id() != 0
    {
        return interface_name(v6.scope_id());
    }
    let IpAddr::V4(ip) = local.ip() else {
        return None;
    };
    interface_addresses()
        .into_iter()
        .find(|(_, a)| *a == ip)
        .map(|(name, _)| name)
}

/// The name of the interface with index `index`.
fn interface_name(index: u32) -> Option<String> {
    #[cfg(unix)]
    {
        let mut buf = [0 as libc::c_char; libc::IF_NAMESIZE];
        // SAFETY: `buf` is IF_NAMESIZE long, as if_indextoname asks; it writes a C string there.
        let name = unsafe { libc::if_indextoname(index, buf.as_mut_ptr()) };
        if name.is_null() {
            return None;
        }
        // SAFETY: if_indextoname succeeded, so `buf` holds a NUL-terminated name.
        let name = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        Some(name.to_string_lossy().into_owned())
    }
    #[cfg(not(unix))]
    {
        Some(format!("interface {index}"))
    }
}

/// The IPv4 addresses of the interfaces that are up (not loopback), with the interfaces' names.
#[cfg(windows)]
fn interface_addresses() -> Vec<(String, Ipv4Addr)> {
    // Keep tunnels in the snapshot: `from_interfaces_preferring` excludes them from the LAN but
    // still needs Tailscale's adapter to discover the tailnet address when its CLI is unavailable.
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        // One that's down can keep the address it last had.
        .filter(|i| i.is_oper_up())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(a) if !a.ip.is_loopback() => Some((i.name, a.ip)),
            _ => None,
        })
        .collect()
}

/// The IPv4 addresses of the interfaces that are up (not loopback), with the interfaces' names.
#[cfg(not(windows))]
fn interface_addresses() -> Vec<(String, Ipv4Addr)> {
    let mut out = vec![];
    // SAFETY: getifaddrs hands back a list we only read, then free with freeifaddrs.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return out;
        }
        let mut cur = list;
        while !cur.is_null() {
            let ifa = &*cur;
            let up = ifa.ifa_flags & libc::IFF_UP as u32 != 0
                && ifa.ifa_flags & libc::IFF_LOOPBACK as u32 == 0;
            if up && !ifa.ifa_addr.is_null() && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET {
                let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let name = std::ffi::CStr::from_ptr(ifa.ifa_name)
                    .to_string_lossy()
                    .into_owned();
                out.push((name, Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr))));
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    out
}

/// What this computer's phone server offers phones: all of it, but updating the iPhone app, which
/// builds on a Mac alone (Xcode).
fn server_features() -> Vec<String> {
    tr::feature::ALL
        .iter()
        .filter(|f| cfg!(target_os = "macos") || **f != tr::feature::UPDATE_PHONE)
        .map(|f| f.to_string())
        .collect()
}

fn mobile_dir() -> PathBuf {
    trek_core::paths::data_dir().join("mobile")
}

/// The paired devices' file, which the phone server keeps (`ServerConfig::devices_path`).
fn devices_file() -> PathBuf {
    mobile_dir().join("devices.json")
}

/// The phones and machines in the devices file, whoever put them there: what a first run starts
/// from (`workspace::seals`).
pub(crate) fn phones_on_file() -> Vec<trek_core::seal::facts::Phone> {
    tr::DeviceRegistry::load(devices_file())
        .map(|r| r.known())
        .unwrap_or_default()
        .into_iter()
        .map(|(id, token)| trek_core::seal::facts::Phone { id, token })
        .collect()
}

/// The phone server's private keys, kept where no other program can read them, on a build that
/// has such a place (`keychain::out_of_reach`): with the key, one could answer in Trek's place and
/// be handed a phone's token.
#[derive(Debug)]
struct PhoneKeys;

impl PhoneKeys {
    fn account(name: &str) -> String {
        format!("{}phone-server:{name}", trek_core::seal::PREFIX)
    }
}

impl tr::KeySafe for PhoneKeys {
    fn read(&self, name: &str) -> std::io::Result<Option<String>> {
        use trek_core::keychain::Lookup;
        match trek_core::keychain::read(&Self::account(name)) {
            Lookup::Found(v) => Ok(Some(v)),
            Lookup::Missing => Ok(None),
            Lookup::Locked => Err(std::io::Error::other(format!(
                "{} is locked, and the phone server's key is in it",
                crate::words::words().your_credential_store
            ))),
        }
    }

    fn write(&self, name: &str, value: &str) -> std::io::Result<()> {
        trek_core::keychain::replace(&Self::account(name), value).map_err(std::io::Error::other)
    }
}

/// The names [`PhoneKeys`] are kept under, for "Delete all Trek data".
pub(crate) fn phone_key_accounts() -> Vec<String> {
    ["identity", "web-certs"].map(PhoneKeys::account).to_vec()
}

/// The web remote's side of the phone server: its certificates beside the server's own, and the
/// page at trekdesktop.com/remote, or the copy `TREK_WEB_REMOTE_PAGE` names
/// (`http://localhost:8080/remote/`, one served on this machine while it's worked on or checked),
/// whose origin is then the one let in.
fn web_config() -> tr::web::WebConfig {
    let mut config = tr::web::WebConfig::new(Some(mobile_dir().join("web-certs.json")));
    // Its pages may ask for notifications, sent through their browser's push service.
    if let Some(key) = crate::push::vapid_key() {
        config = config.with_push_key(key.public_key());
    }
    match std::env::var("TREK_WEB_REMOTE_PAGE")
        .ok()
        .filter(|p| !p.trim().is_empty())
    {
        Some(page) => config.serving_from(page.trim()),
        None => config,
    }
}

/// The Mac as phones see it: a lasting id, its name, Trek's version.
pub fn host_info() -> tr::HostInfo {
    let id_file = mobile_dir().join("host-id");
    let id = std::fs::read_to_string(&id_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let id = uuid_like();
            let _ = std::fs::create_dir_all(mobile_dir());
            let _ = std::fs::write(&id_file, &id);
            id
        });
    tr::HostInfo {
        id,
        name: computer_name(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

fn uuid_like() -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (now_ms(), std::process::id(), trek_core::paths::home()).hash(&mut h);
    format!("{:016x}{:08x}", h.finish(), std::process::id())
}

/// The PC's name: its DNS host name (`COMPUTERNAME` when Windows doesn't answer).
#[cfg(windows)]
pub(crate) fn computer_name() -> String {
    use windows_sys::Win32::System::SystemInformation::{
        ComputerNameDnsHostname, GetComputerNameExW,
    };
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` is `len` wide characters long; on success `len` is how many were written.
    let ok =
        unsafe { GetComputerNameExW(ComputerNameDnsHostname, buf.as_mut_ptr(), &mut len) } != 0;
    let name = if ok {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    };
    if name.trim().is_empty() {
        "PC".to_string()
    } else {
        name
    }
}

/// The computer's pretty name where systemd keeps one ("Jordan's Laptop", `hostnamectl
/// set-hostname --pretty`), else its host name.
#[cfg(target_os = "linux")]
pub(crate) fn computer_name() -> String {
    let pretty = std::fs::read_to_string("/etc/machine-info")
        .ok()
        .and_then(|info| {
            info.lines().find_map(|l| {
                let v = l.strip_prefix("PRETTY_HOSTNAME=")?.trim();
                Some(v.trim_matches(|c| c == '"' || c == '\'').to_string())
            })
        })
        .filter(|s| !s.is_empty());
    pretty
        .or_else(|| {
            std::fs::read_to_string("/proc/sys/kernel/hostname")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| crate::words::words().computer.to_string())
}

/// "Jordan's MacBook Pro", as Sharing settings name it.
#[cfg(not(any(windows, target_os = "linux")))]
pub(crate) fn computer_name() -> String {
    trek_core::procs::command("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| crate::words::words().computer.to_string())
}

impl Workspace {
    /// Start or stop the phone server as the settings say.
    pub fn sync_remote(&mut self, cx: &mut Context<Self>) {
        let want = self.settings.mobile.enabled;
        let wanted_with = (self.settings.mobile.port, self.settings.mobile.reach);
        if !want {
            self.remote_error = None;
            self.remote_retry = None;
        }
        match (&self.remote, want) {
            (None, true) if !self.remote_starting => self.start_remote(cx),
            (Some(_), false) => self.stop_remote(cx),
            // Another port or address: start again with it (paired phones stay paired).
            (Some(r), true)
                if r.started_with != wanted_with
                    || r.web.is_some_and(|web| web != self.settings.mobile.web) =>
            {
                self.stop_remote(cx);
                self.start_remote(cx);
            }
            _ => {}
        }
        // What the web remote is told when it asks about notifications (`web_push`).
        if let Some(r) = &self.remote {
            r.handle.set_push_enabled(self.settings.mobile.push);
        }
    }

    fn start_remote(&mut self, cx: &mut Context<Self>) {
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        self.remote_starting = true;
        self.remote_retry = None;
        let port = self.settings.mobile.port;
        let reach = self.settings.mobile.reach;
        let web = self.settings.mobile.web;
        let seals = self.seals();
        let vouch = self.vouch();
        cx.spawn(async move |this, cx| {
            let started = cx
                .background_executor()
                .spawn(async move {
                    // Who may connect is known once Trek's own list has been looked at.
                    if let Some(seals) = seals {
                        seals.wait();
                    }
                    // Not with the key in the file instead: it isn't the one the phones know.
                    let safe = trek_core::keychain::out_of_reach().ok_or_else(|| {
                        anyhow::anyhow!(
                            "{} can't be opened just now, and the phone server's key is in it",
                            crate::words::words().your_credential_store
                        )
                    })?;
                    let host = host_info();
                    let announce = (host.name.clone(), host.id.clone());
                    let identity = match safe {
                        true => tr::TlsIdentity::load_or_create_in(&mobile_dir(), &host.name, &PhoneKeys)?,
                        false => tr::TlsIdentity::load_or_create(&mobile_dir(), &host.name)?,
                    };
                    // What the addresses were found from is what `follow_addresses` compares with
                    // later: an interface that comes up after this read is a change to act on.
                    let address_inputs = AddressInputs::read();
                    let addresses = Addresses::find_in(&address_inputs);
                    let (_, advertise) = remote_endpoint(&addresses, reach, port)?;
                    let mut config = tr::ServerConfig::new(host);
                    config.advertise = Some(advertise.clone());
                    config.routes = remote_routes(&addresses, reach, port)?;
                    let routes = config.routes.clone();
                    let policy = Arc::new(std::sync::Mutex::new(link::LinkPolicy { reach, tailscale: addresses.tailscale }));
                    config.admit = Some({
                        let policy = policy.clone();
                        let named = policy.clone();
                        tr::Admission::new(move |peer, local| policy.lock().unwrap_or_else(|e| e.into_inner()).admits(peer.ip(), local.ip()))
                            .describing(move |peer, local| {
                                let tailscale = named.lock().unwrap_or_else(|e| e.into_inner()).tailscale;
                                link::describe(peer.ip(), local.ip(), tailscale, interface_of(local).as_deref())
                            })
                    });
                    config.devices_path = Some(devices_file());
                    config.vouch = vouch;
                    // What a Trek that quit mid-upload left of a phone's file.
                    uploads::sweep_stale(&uploads::uploads_dir(), uploads::STALE);
                    config.tls = Some(identity);
                    config.features = server_features();
                    config.web = web.then(web_config);
                    if safe && let Some(web) = config.web.as_mut() {
                        web.safe = Some(Arc::new(PhoneKeys));
                    }
                    #[cfg(target_os = "macos")]
                    phone_update::refresh_agent_copy();
                    let (host, requests) = tr::ChannelHost::new();
                    let host = Arc::new(host);
                    let handle = trek_core::runtime()
                        .spawn(async move {
                            // Every interface, IPv4 too (`[::]` takes both), so a new address
                            // never needs a restart; IPv4 alone where IPv6 is off. A server just
                            // stopped (a new port or setting) lets go of its port a moment later.
                            let mut tries = 0;
                            config.bind = SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, port));
                            loop {
                                match tr::RemoteServer::start(config.clone(), host.clone()).await {
                                    Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && tries < 20 => {
                                        tries += 1;
                                        tokio::time::sleep(Duration::from_millis(100)).await;
                                    }
                                    Err(e) if config.bind.is_ipv6() && e.kind() != std::io::ErrorKind::AddrInUse => {
                                        tracing::info!("phone server: can't listen on IPv6 ({e}); listening on IPv4 alone");
                                        config.bind = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
                                    }
                                    other => break other,
                                }
                            }
                        })
                        .await
                        .map_err(std::io::Error::other)??;
                    anyhow::Ok((handle, requests, addresses, advertise, routes, address_inputs, announce, policy))
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.remote_starting = false;
                match started {
                    Ok((handle, requests, addresses, advertise, routes, address_inputs, (name, id), policy)) if ws.settings.mobile.enabled => {
                        ws.remote_error = None;
                        let advert = announced(&addresses, reach).then(|| bonjour::Advert::new(&name, &id, port)).flatten();
                        tracing::info!("phone server: listening on {:?}; phones are told {routes:?}", handle.listening());
                        let tasks = vec![
                            serve_requests(cx.weak_entity(), requests, cx),
                            push_changes(cx.weak_entity(), cx),
                            hear_notices(cx.weak_entity(), handle.notices(), cx),
                            follow_addresses(cx.weak_entity(), address_inputs, cx),
                            crate::power::follow(cx.weak_entity(), cx),
                        ];
                        // After `hear_notices` subscribed: phones that connected before it did
                        // were announced to no one, and are taken from the server instead.
                        let mut remote = Remote::new(handle, addresses, advertise, routes, (port, reach), advert, tasks);
                        remote.announce = Some((name, id));
                        remote.policy = policy;
                        remote.web = Some(web);
                        // Unpaired from Settings while this server read the devices file.
                        for id in std::mem::take(&mut ws.unpaired_while_starting) {
                            remote.handle.revoke(&id);
                        }
                        // And one the owner let in meanwhile.
                        remote.handle.vouch_again();
                        remote.read_devices();
                        ws.remote = Some(remote);
                        // A port or address changed while it started (`sync_remote` waits for a start
                        // to finish): start again with the new one.
                        ws.sync_remote(cx);
                    }
                    // Turned off while it started.
                    Ok((handle, ..)) => handle.shutdown(),
                    // The switch stays on and it's tried again: a Mac that just woke, or hasn't
                    // joined Wi-Fi or Tailscale yet, gets there in a moment, and a switch that
                    // turned itself off left phones out until someone looked.
                    Err(e) if ws.settings.mobile.enabled => {
                        let message = format!("{e:#}");
                        if ws.remote_error.as_deref() != Some(message.as_str()) {
                            cx.emit(WorkspaceEvent::Failure { message: t!("mobile-start-failed", error = &message) });
                        }
                        ws.remote_error = Some(message);
                        ws.remote_retry = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(RETRY).await;
                            let _ = this.update(cx, |ws, cx| {
                                ws.remote_retry = None;
                                ws.sync_remote(cx);
                            });
                        }));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A phone server on the loopback, plain and in memory, with a phone taken as connected:
    /// what `start_remote` sets up, for tests of what goes out to phones.
    #[cfg(any(test, feature = "test-support"))]
    pub fn start_test_remote(&mut self) {
        let mut config = tr::ServerConfig::new(tr::HostInfo {
            id: "test".into(),
            name: "Test Mac".into(),
            version: "0".into(),
        });
        config.bind = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
        let (host, _requests) = tr::ChannelHost::new();
        let handle = trek_core::runtime()
            .block_on(tr::RemoteServer::start(config, Arc::new(host)))
            .expect("a test server");
        let mut remote = Remote::new(
            handle,
            Addresses::default(),
            String::new(),
            vec![],
            (0, trek_core::settings::Reach::Wifi),
            None,
            vec![],
        );
        remote.connected.insert("phone".to_string());
        self.remote = Some(remote);
    }

    /// The phone server on the network, as Settings starts it for phones, in place of the capture
    /// harness's loopback one (`phone-server network`, on CI's machines alone); `on` false stops it.
    #[cfg(feature = "shots")]
    pub fn network_remote(&mut self, on: bool, cx: &mut Context<Self>) {
        self.stop_remote(cx);
        self.settings.mobile.enabled = on;
        if on {
            self.start_remote(cx);
        }
    }

    /// The phone server for the capture harness's stand-in iPhone (`pair-phone`), as
    /// `start_remote` sets it up (TLS, the paired devices in the data folder, the same tasks), but
    /// on the loopback alone: an isolated run lets nothing outside reach it, and Windows'
    /// firewall has nothing to ask about. On the settings' port.
    #[cfg(feature = "shots")]
    pub fn start_loopback_remote(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.start_harness_remote(None, cx)
    }

    /// The same server for a real iPhone to pair with (`pair-device <port>`): on every interface
    /// at `port`, advertised at this Mac's own address on the local network, under a name that
    /// says what it is (the isolated app has an id of its own, so the phone lists it as one more
    /// machine beside the owner's Trek, whose port and pairing it never touches). Only someone at
    /// the keyboard asks for this: nothing an isolated run does by itself opens it.
    #[cfg(feature = "shots")]
    pub fn start_device_remote(&mut self, port: u16, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.start_harness_remote(Some(port), cx)
    }

    #[cfg(feature = "shots")]
    fn start_harness_remote(
        &mut self,
        device_port: Option<u16>,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        if self.remote.is_some() {
            return Ok(());
        }
        let port = device_port.unwrap_or(self.settings.mobile.port);
        let reach = self.settings.mobile.reach;
        let mut host = host_info();
        let (bind, address) = match device_port {
            None => (
                SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                SocketAddr::from((Ipv4Addr::LOCALHOST, port)).to_string(),
            ),
            Some(_) => {
                host.name = "Trek test (isolated)".into();
                let lan = Addresses::find_in(&AddressInputs::read())
                    .lan
                    .ok_or_else(|| anyhow::anyhow!("no address on a local network to pair over"))?;
                (
                    SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
                    SocketAddr::from((lan, port)).to_string(),
                )
            }
        };
        let identity = tr::TlsIdentity::load_or_create(&mobile_dir(), &host.name)?;
        let mut config = tr::ServerConfig::new(host);
        config.bind = bind;
        config.advertise = Some(address.clone());
        config.routes = vec![address.clone()];
        config.devices_path = Some(devices_file());
        config.tls = Some(identity);
        config.features = server_features();
        config.vouch = self.vouch();
        let web = self.settings.mobile.web;
        config.web = web.then(web_config);
        let routes = config.routes.clone();
        let (host, requests) = tr::ChannelHost::new();
        let handle =
            trek_core::runtime().block_on(tr::RemoteServer::start(config, Arc::new(host)))?;
        tracing::info!("phone server (for the capture harness): {address}");
        let tasks = vec![
            serve_requests(cx.weak_entity(), requests, cx),
            push_changes(cx.weak_entity(), cx),
            hear_notices(cx.weak_entity(), handle.notices(), cx),
        ];
        let mut remote = Remote::new(
            handle,
            Addresses::default(),
            address,
            routes,
            (port, reach),
            None,
            tasks,
        );
        remote.web = Some(web);
        self.remote = Some(remote);
        // On, as its switch would be, so `sync_remote` keeps it rather than stopping it.
        self.settings.mobile.enabled = true;
        cx.notify();
        Ok(())
    }

    /// `pair-self sleep`: this Trek's phone server says its computer is going to sleep, and stops.
    #[cfg(feature = "shots")]
    pub fn loopback_sleeps(&mut self, cx: &mut Context<Self>) {
        self.system_sleeps();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(500))
                .await;
            let _ = this.update(cx, |ws, cx| {
                // Off, as its switch would be: the next change of a setting would start the real one.
                ws.settings.mobile.enabled = false;
                ws.stop_remote(cx);
            });
        })
        .detach();
    }

    fn stop_remote(&mut self, cx: &mut Context<Self>) {
        if let Some(remote) = self.remote.take() {
            remote.handle.shutdown();
        }
        *self.saved_devices.borrow_mut() = None;
        cx.notify();
    }

    /// Show a new pairing code (QR code and text) in Settings › Phone.
    pub fn offer_pairing(&mut self, cx: &mut Context<Self>) {
        if let Some(remote) = self.remote.as_mut() {
            let offer = remote.handle.pairing_offer();
            let expires_at = offer.expires_at;
            remote.offer = Some(offer);
            cx.notify();
            // The server stops taking the code then; Settings stops showing it.
            let wait = std::time::Duration::from_millis(
                (expires_at - trek_core::store::now_ms()).max(0) as u64,
            );
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |ws, cx| {
                    if let Some(remote) = ws.remote.as_mut() {
                        if remote
                            .offer
                            .as_ref()
                            .is_some_and(|o| o.expires_at == expires_at)
                        {
                            remote.offer = None;
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
        }
    }

    pub fn cancel_pairing(&mut self, cx: &mut Context<Self>) {
        if let Some(remote) = self.remote.as_mut() {
            remote.handle.cancel_pairing();
            remote.offer = None;
            cx.notify();
        }
    }

    /// Unpair a phone or machine. With the phone server on, it's dropped and its live connection
    /// told. With it off, nothing can tell the device, so it comes off the devices file instead:
    /// its token's hash goes, and the server turns it away the next time it starts and the device
    /// connects. A server starting just then takes it off too, once it's up.
    pub fn revoke_device(&mut self, device_id: &str, cx: &mut Context<Self>) {
        self.schedules_device_gone(device_id, cx);
        if let Some(remote) = self.remote.as_mut() {
            remote.handle.revoke(device_id);
            remote.read_devices();
            remote.connected.remove(device_id);
            let paired = [&remote.devices[..], &remote.held[..]].concat();
            remote.wake.keep_paired(&paired);
            cx.notify();
            return;
        }
        if self.remote_starting {
            self.unpaired_while_starting.push(device_id.to_string());
        }
        if let Err(e) = tr::DeviceRegistry::revoke_saved(devices_file(), device_id) {
            cx.emit(WorkspaceEvent::Failure {
                message: t!("mobile-unpair-failed", error = e.to_string()),
            });
        }
        if let Some(seals) = self.seals() {
            seals.unpaired(device_id);
        }
        *self.saved_devices.borrow_mut() = None;
        cx.notify();
    }

    /// Phones and machines in the devices file that Trek doesn't know as the owner's
    /// (`workspace::seals`): they can't connect.
    pub fn held_phones(&self) -> Vec<tr::DeviceInfo> {
        match &self.remote {
            Some(remote) => remote.held.clone(),
            None => self.saved().1,
        }
    }

    /// The owner says held device `device_id` is theirs.
    pub(crate) fn admit_phone(&mut self, device_id: &str, cx: &mut Context<Self>) {
        if let Some(remote) = self.remote.as_mut() {
            remote.handle.admit(device_id);
            remote.read_devices();
        } else if let Some(vouch) = self.vouch() {
            match tr::DeviceRegistry::load_vouched(devices_file(), vouch) {
                Ok(mut devices) => {
                    devices.admit(device_id);
                }
                Err(e) => cx.emit(WorkspaceEvent::Failure {
                    message: t!("mobile-phone-not-saved", error = e.to_string()),
                }),
            }
        }
        *self.saved_devices.borrow_mut() = None;
        cx.notify();
    }

    /// The paired phones and machines: the server's list while it runs, else the devices file's
    /// (read once, and again after an unpair or the server stopping).
    pub fn paired_devices(&self) -> Vec<tr::DeviceInfo> {
        if let Some(remote) = &self.remote {
            return remote.devices.clone();
        }
        self.saved().0
    }

    /// The devices file's phones while no server has it open: the owner's, and those held.
    fn saved(&self) -> (Vec<tr::DeviceInfo>, Vec<tr::DeviceInfo>) {
        self.saved_devices
            .borrow_mut()
            .get_or_insert_with(|| {
                let devices = match self.vouch() {
                    Some(vouch) if !self.seal_pending() => {
                        tr::DeviceRegistry::load_vouched(devices_file(), vouch)
                    }
                    _ => tr::DeviceRegistry::load(devices_file()),
                };
                devices.map(|r| (r.list(), r.held())).unwrap_or_default()
            })
            .clone()
    }

    // ---- requests from phones ----

    pub fn remote_request(&mut self, req: tr::HostRequest, cx: &mut Context<Self>) {
        match req {
            tr::HostRequest::Snapshot { reply } => {
                let snapshot = self.remote_snapshot(cx);
                // The first phone's snapshot is what later ones are compared with (not every
                // phone's: one connecting mustn't hide a change from those connected before).
                if let Some(remote) = self.remote.as_mut().filter(|r| r.snapshot_key.is_none()) {
                    remote.snapshot_key = Some(hash(&(
                        &snapshot.projects,
                        &snapshot.agents,
                        snapshot.full_access,
                        &snapshot.release,
                        &snapshot.look,
                        &snapshot.power,
                    )));
                }
                let _ = reply.send(Ok(snapshot));
            }
            tr::HostRequest::Transcript {
                thread_id,
                after_seq,
                limit,
                reply,
            } => {
                let id = thread_id.clone();
                self.when_loaded(thread_id, reply, cx, move |ws, cx| {
                    Ok(ws.remote_transcript(&id, after_seq, limit, cx))
                });
            }
            tr::HostRequest::TranscriptBefore {
                thread_id,
                before,
                limit,
                reply,
            } => {
                let id = thread_id.clone();
                self.when_loaded(thread_id, reply, cx, move |ws, cx| {
                    ws.remote_transcript_before(&id, &before, limit, cx)
                });
            }
            tr::HostRequest::TurnAction { req, reply } => {
                self.when_loaded(req.thread_id.clone(), reply, cx, move |ws, cx| {
                    ws.remote_turn_action(req, cx)
                });
            }
            tr::HostRequest::Unwatch { thread_id } => self.remote_unwatch(&thread_id),
            tr::HostRequest::Send { req, reply } => {
                let _ = reply.send(self.remote_send(req, cx));
            }
            tr::HostRequest::NewThread { req, reply } => {
                let _ = reply.send(self.remote_new_thread(req, cx));
            }
            // Another computer's agent starts or messages a thread here (feature
            // `agent_threads`, `workspace::lineage::from_machines`).
            tr::HostRequest::AgentThread { req, reply } => {
                let started = req
                    .thread
                    .access
                    .map(|a| hand_holding(a, &self.settings))
                    .transpose()
                    .and_then(|access| self.agent_thread_from_machine(req, access, cx));
                let _ = reply.send(started);
            }
            tr::HostRequest::AgentSend { req, reply } => {
                let _ = reply.send(self.agent_send_from_machine(req, cx));
            }
            // A thread carried here from another of the user's computers, and back (feature
            // `carry`, `workspace::carry::here`).
            tr::HostRequest::CarryAsk { req, reply } => self.remote_carry_ask(req, reply, cx),
            tr::HostRequest::CarryTake { req, reply } => {
                match hand_holding(req.access, &self.settings) {
                    Ok(access) => self.remote_carry_take(req, access, reply, cx),
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            tr::HostRequest::CarryState { req, reply } => {
                let _ = reply.send(self.remote_carry_state(req));
            }
            tr::HostRequest::CarryBack { req, reply } => self.remote_carry_back(req, reply, cx),
            tr::HostRequest::CarryPiece { req, reply } => self.remote_carry_piece(req, reply, cx),
            tr::HostRequest::CarryDone { req, reply } => {
                let _ = reply.send(self.remote_carry_done(req, cx));
            }
            tr::HostRequest::CarryStay { req, reply } => {
                let _ = reply.send(self.remote_carry_stay(req, cx));
            }
            tr::HostRequest::CarryApart { req, reply } => {
                let _ = reply.send(self.remote_carry_apart(req, cx));
            }
            // A bot's schedule from another of the user's computers (feature `schedules`,
            // `workspace::schedules::there`).
            tr::HostRequest::Schedule { req, reply } => {
                let _ = reply.send(self.remote_schedule(req, cx));
            }
            tr::HostRequest::Answer { req, reply } => {
                let _ = reply.send(self.remote_answer(req, cx));
            }
            tr::HostRequest::Interrupt { thread_id, reply } => {
                if self.thread(&thread_id).is_none() {
                    let _ = reply.send(Err(tr::HostError::not_found("No such thread")));
                    return;
                }
                self.stop_here(&thread_id, cx);
                let _ = reply.send(Ok(()));
            }
            tr::HostRequest::SetPrefs { req, reply } => {
                let named = self.phone_named(&req);
                let done = self.remote_set_prefs(req, cx);
                if done.is_ok()
                    && let Some((agent, model)) = named
                {
                    self.chose_model(&agent, &model, cx);
                }
                let _ = reply.send(done);
            }
            tr::HostRequest::ThreadAction {
                req:
                    tr::ThreadActionRequest {
                        thread_id,
                        action: tr::ThreadAction::Delete { confirmed },
                    },
                reply,
            } => self.remote_delete(thread_id, confirmed, reply, cx),
            tr::HostRequest::ThreadAction { req, reply } => {
                let _ = reply.send(self.remote_thread_action(req, cx));
            }
            tr::HostRequest::Search { req, reply } => self.remote_search(req, reply, cx),
            tr::HostRequest::MarkSeen { thread_id, reply } => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.last_seen_at = now_ms().max(t.updated_at);
                    let _ = self.store.save_thread(t);
                    self.threads_gen += 1;
                    cx.notify();
                }
                let _ = reply.send(Ok(()));
            }
            tr::HostRequest::Typing { thread_id, reply } => {
                self.warm_thread(&thread_id, cx);
                let _ = reply.send(Ok(()));
            }
            tr::HostRequest::Usage { reply } => self.remote_usage(reply, cx),
            tr::HostRequest::Basecamp { range, reply } => self.remote_basecamp(range, reply, cx),
            tr::HostRequest::Notes { reply } => {
                let _ = reply.send(Ok(notes::list()));
            }
            tr::HostRequest::Note { note_id, reply } => {
                let _ = reply.send(notes::get(&note_id));
            }
            tr::HostRequest::CreateNote { body, reply } => {
                let _ = reply.send(self.remote_create_note(body, cx));
            }
            tr::HostRequest::SaveNote { req, reply } => {
                let _ = reply.send(self.remote_save_note(req, cx));
            }
            tr::HostRequest::DeleteNote { note_id, reply } => {
                let _ = reply.send(self.remote_delete_note(&note_id, cx));
            }
            tr::HostRequest::GitStatus { target, reply } => {
                self.remote_git_status(target, reply, cx)
            }
            tr::HostRequest::GitDiff { req, reply } => self.remote_git_diff(req, reply, cx),
            tr::HostRequest::TurnDiff { req, reply } => self.remote_turn_diff(req, reply, cx),
            tr::HostRequest::ToolOutput { req, reply } => self.remote_tool_output(req, reply, cx),
            tr::HostRequest::GitCommit { req, reply } => self.remote_git_commit(req, reply, cx),
            tr::HostRequest::GitPush { target, reply } => self.remote_git_push(target, reply, cx),
            tr::HostRequest::GitBranches { target, reply } => {
                self.remote_git_branches(target, reply, cx)
            }
            tr::HostRequest::GitSwitch { req, reply } => self.remote_git_switch(req, reply, cx),
            tr::HostRequest::WorktreeMerge { thread_id, reply } => {
                self.remote_worktree_merge(&thread_id, reply, cx)
            }
            tr::HostRequest::WorktreeRemove { req, reply } => {
                self.remote_worktree_remove(req, reply, cx)
            }
            tr::HostRequest::Commands { thread_id, reply } => {
                let _ = reply.send(self.remote_commands(&thread_id));
            }
            tr::HostRequest::Settings { reply } => {
                let _ = reply.send(Ok(self.remote_settings()));
            }
            tr::HostRequest::SetSettings { change, reply } => {
                let model = change.default_model.clone().filter(|m| !m.is_empty());
                let done = self.remote_set_settings(change, cx);
                // The user's choice for OpenCode, as in Settings here: kept for when another agent
                // is the default.
                if done.is_ok()
                    && let Some(model) = model
                {
                    let agent = AgentId::from_key(&self.settings.general.default_agent);
                    self.chose_model(&agent, &model, cx);
                }
                let _ = reply.send(done);
            }
            // Parity with the Mac (`tr::feature`).
            tr::HostRequest::UseReset { credit_id, reply } => {
                self.remote_use_reset(credit_id, reply, cx)
            }
            tr::HostRequest::QueueAction { req, reply } => {
                let _ = reply.send(self.remote_queue_action(req, cx));
            }
            tr::HostRequest::Attachment { req, reply } => self.remote_attachment(req, reply, cx),
            tr::HostRequest::BackgroundOutput {
                thread_id,
                task_id,
                reply,
            } => self.remote_background_output(thread_id, task_id, reply, cx),
            tr::HostRequest::StopBackground {
                thread_id,
                task_id,
                reply,
            } => {
                let _ = reply.send(self.remote_stop_background(&thread_id, &task_id, cx));
            }
            tr::HostRequest::Icon { req, reply } => self.remote_icon(req, reply, cx),
            tr::HostRequest::NoteAsset { req, reply } => notes::asset(req, reply, cx),
            tr::HostRequest::AddNoteImage { req, reply } => {
                let _ = reply.send(notes::add_image(req));
            }
            tr::HostRequest::NoteFile { req, reply } => notes::file(req, reply, cx),
            // Another Trek driving this one (`docs/MULTI-MACHINE.md`).
            tr::HostRequest::MachineInfo { reply } => machines::machine_info(reply, cx),
            // Waking this one, and others for the devices paired here (`wake.rs`).
            tr::HostRequest::WakeInfo { reply } => self.remote_wake_info(reply, cx),
            tr::HostRequest::WakePeers { req, reply } => self.remote_wake_peers(req, reply, cx),
            tr::HostRequest::Wake { req, reply } => self.remote_wake(req, reply, cx),
            tr::HostRequest::CloneProject {
                req,
                progress,
                reply,
            } => self.remote_clone_project(req, progress, reply, cx),
            tr::HostRequest::PutFiles {
                project_id,
                files,
                reply,
            } => self.remote_put_files(&project_id, files, reply, cx),
            tr::HostRequest::CardAction { req, reply } => {
                let _ = reply.send(self.remote_card_action(req, cx));
            }
            tr::HostRequest::UpdatePhone { req, reply } => {
                let _ = reply.send(
                    self.update_phone(req.version, cx)
                        .map_err(tr::HostError::other),
                );
            }
            // A thread as the Mac's thread view shows it (`thread_parity.rs`, `media.rs`).
            tr::HostRequest::Media { req, reply } => self.remote_media(req, reply, cx),
            tr::HostRequest::ContextCard { thread_id, reply } => {
                let id = thread_id.clone();
                self.when_loaded(thread_id, reply, cx, move |ws, _| {
                    ws.remote_context_card(&id)
                });
            }
            tr::HostRequest::TurnPreview { req, reply } => self.remote_turn_preview(req, reply, cx),
            // A video or file from the phone, a piece at a time (`uploads.rs`).
            tr::HostRequest::UploadPart { req, reply } => uploads::part(req, reply, cx),
            // The Side Chat panel's quick question, from a phone's sheet (`side_chat.rs`).
            // A sub-agent of the agent's own, opened from its row (`sub_agent_view.rs`).
            tr::HostRequest::SubAgent { req, reply } => {
                let _ = reply.send(self.remote_sub_agent(&req));
            }
            tr::HostRequest::SubAgentAction { req, reply } => {
                let _ = reply.send(self.remote_sub_agent_action(req, cx));
            }
            tr::HostRequest::SideChat { req, reply } => {
                let _ = reply.send(self.remote_side_chat(req, cx));
            }
            // A move to another agent waiting for the next message (`bars.rs`).
            tr::HostRequest::SwitchPreview { thread_id, reply } => {
                let id = thread_id.clone();
                self.when_loaded(thread_id, reply, cx, move |ws, _| {
                    ws.remote_switch_preview(&id)
                });
            }
            // Settings › Permissions and "Always allow…" (`rules.rs`).
            tr::HostRequest::Rules { reply } => {
                let _ = reply.send(Ok(self.remote_rules()));
            }
            tr::HostRequest::RuleAction { req, reply } => {
                let _ = reply.send(self.remote_rule_action(req, cx));
            }
            tr::HostRequest::RuleTest { req, reply } => {
                let _ = reply.send(self.remote_rule_test(req));
            }
            tr::HostRequest::AlwaysAllow { req, reply } => {
                let _ = reply.send(self.remote_always_allow(req, cx));
            }
            // A changed file marked viewed in review (`git.rs`).
            tr::HostRequest::SetViewed { req, reply } => self.remote_set_viewed(req, reply, cx),
            // Bots and Settings › Connections (`integrations.rs`).
            tr::HostRequest::Bots { reply } => {
                let _ = reply.send(Ok(self.remote_bots(cx)));
            }
            tr::HostRequest::BotAction { req, reply } => {
                let _ = reply.send(self.remote_bot_action(req, cx));
            }
            tr::HostRequest::BotCheck { req, reply } => self.remote_bot_check(req, reply, cx),
            tr::HostRequest::BotAdd { req, reply } => {
                let _ = reply.send(self.remote_bot_add(req, cx));
            }
            tr::HostRequest::BotHire { req, reply } => {
                let _ = reply.send(self.remote_bot_hire(req, cx));
            }
            // A bot set up from a phone (`bot_setup.rs`).
            tr::HostRequest::BotKinds { reply } => {
                let _ = reply.send(Ok(self.remote_bot_kinds(cx)));
            }
            tr::HostRequest::BotEdit { req, reply } => {
                let _ = reply.send(self.remote_bot_edit(req, cx));
            }
            // Bots as chats (`bot_chats.rs`).
            tr::HostRequest::BotChat { req, reply } => {
                let _ = reply.send(self.remote_bot_chat(req, cx));
            }
            tr::HostRequest::BotSend { req, reply } => {
                let _ = reply.send(self.remote_bot_send(req, cx));
            }
            tr::HostRequest::BotSeen { req, reply } => {
                let _ = reply.send(self.remote_bot_seen(req, cx));
            }
            tr::HostRequest::BotPage { bot_id, reply } => {
                let _ = reply.send(self.remote_bot_page(&bot_id, cx));
            }
            // Bots › Staff (`staff.rs`).
            tr::HostRequest::Staff { reply } => {
                let _ = reply.send(Ok(self.remote_staff(cx)));
            }
            tr::HostRequest::StaffAction { req, reply } => {
                let _ = reply.send(self.remote_staff_action(req, cx));
            }
            tr::HostRequest::Connections { reply } => {
                let _ = reply.send(Ok(self.remote_connections(cx)));
            }
            tr::HostRequest::ConnectionCatalog { reply } => {
                let _ = reply.send(Ok(self.remote_connection_catalog()));
            }
            tr::HostRequest::ConnectionAction { req, reply } => {
                self.remote_connection_action(req, reply, cx)
            }
            tr::HostRequest::PhoneSignIn { req, reply } => {
                self.remote_phone_sign_in(req, reply, cx)
            }
            tr::HostRequest::AgentSignIn { agent, reply } => {
                self.remote_agent_sign_in(&agent, reply, cx)
            }
            // Pull requests, to look at (`pull_requests.rs`).
            tr::HostRequest::PullRequests { req, reply } => {
                self.remote_pull_requests(req, reply, cx)
            }
            // Designs, to look at (`designs.rs`).
            tr::HostRequest::Designs { reply } => self.remote_designs(reply, cx),
            tr::HostRequest::Design { req, reply } => self.remote_design(req, reply, cx),
            tr::HostRequest::DesignPicture { req, reply } => {
                self.remote_design_picture(req, reply, cx)
            }
        }
    }

    fn remote_send(
        &mut self,
        req: tr::SendRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<Option<tr::Open>> {
        let Some(t) = self.thread(&req.thread_id).cloned() else {
            return Err(tr::HostError::not_found("No such thread"));
        };
        if let Some(why) = self.carry_closed_why(&t.id) {
            return Err(tr::HostError::conflict(why));
        }
        if self.is_board_chat(&t) {
            return Err(tr::HostError::conflict(
                "Nobody reads this one: ask for a change on its board, in Designs.",
            ));
        }
        // A secret's card is up: what was typed may be the secret, pasted in the wrong place. It
        // goes in the card on this computer, and nowhere from here (not even a queue).
        if self.asks_for_secret(&t.id) {
            return Err(tr::HostError::conflict(
                crate::workspace::permission_requests::secret_waits_here(),
            ));
        }
        // Files sent up first: mentioned after what was typed, as the Mac's composer mentions
        // them (after what a command becomes, for a command). Pictures another Trek sent as
        // images go as images.
        let (files, sent_images) = uploads::finished(&req.files)?;
        let command = req.text.trim_start().starts_with('/');
        let typed = match command {
            true => req.text.clone(),
            false => uploads::mentioning(&req.text, &files),
        };
        // Trek's own commands: `/new` is the phone's to carry out, `/consult` and `/restate` become
        // the message the composer would send, the rest are answered as on the Mac.
        let text = match self.phone_command(&t, &typed)? {
            commands::Phone::Open(open) => return Ok(Some(open)),
            commands::Phone::Send(text) if command => uploads::mentioning(&text, &files),
            commands::Phone::Send(text) => text,
        };
        // Consultants picked in the phone's composer: the message goes as the Mac's composer
        // sends it with them.
        let text = match &req.consult {
            Some(consult) => self.consulted(&t.id, &t.agent, &text, consult)?,
            None => text,
        };
        let mut images = save_uploads(&req.images)?;
        images.extend(sent_images);
        // An explicit choice from the phone wins over the setting, for this message only.
        let follow = req.mode.map(|mode| match mode {
            tr::SendMode::Steer => trek_core::settings::FollowUp::Steer,
            tr::SendMode::Queue => trek_core::settings::FollowUp::Queue,
        });
        // The message goes to the agent the user picked: a move waiting for it happens now, as
        // the Mac's composer makes it (not for a command Trek answers itself, nor `/compact`).
        let scope = crate::workspace::Scope::Thread(req.thread_id.clone());
        self.commit_switch_in(&scope, &req.text, cx);
        // Typed on the phone as on the Mac: waiting on an approval or a plan, the words decline
        // it and go now, rather than wait behind the very card they answer.
        // Another computer has a row for what waits, as this one has; not every phone does.
        self.from_phone = !req.shows_steers;
        self.send_typed_to(&req.thread_id, text, images, follow, cx);
        self.from_phone = false;
        Ok(None)
    }

    /// The model of OpenCode's a phone's user picks for a thread with `req`, for `chose_model`.
    fn phone_named(&self, req: &tr::PrefsRequest) -> Option<(AgentId, String)> {
        let on = || self.thread(&req.thread_id).map(|t| t.agent.clone());
        let agent = req.agent.as_deref().map(AgentId::from_key).or_else(on)?;
        self.phone_picked(&agent, req.model.as_deref())
    }

    /// `model`, when it's the user's pick for `agent` rather than what the phone fills in: it sends
    /// the default as a pick too, and an older one the first listed when there's no default.
    fn phone_picked(&self, agent: &AgentId, model: Option<&str>) -> Option<(AgentId, String)> {
        let model = model.filter(|_| *agent == AgentId::OpenCode)?;
        let filled_in = match self.default_model_for(agent) {
            Some(m) => m.id == model,
            None => (self.models_for(agent).first()).is_none_or(|m| m.id == model),
        };
        (!filled_in).then(|| (agent.clone(), model.to_string()))
    }

    /// A thread's agent, model, effort, access or plan mode, changed as its composer would.
    pub(crate) fn remote_set_prefs(
        &mut self,
        req: tr::PrefsRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        if self.thread(&req.thread_id).is_none() {
            return Err(tr::HostError::not_found("No such thread"));
        }
        let scope = crate::workspace::Scope::Thread(req.thread_id.clone());
        // What its composer is on: a switch waiting for the next message, where there's one.
        let chosen = self.chosen_prefs_in(&scope);
        let moves = req.agent.is_some() || req.model.is_some();
        let own = self.prefs_in(&scope);
        // Held, a change goes on from a waiting switch, effort and account with it, unless it names
        // another agent than the one waited for.
        let agent = req.agent.as_deref().map(AgentId::from_key);
        let mut prefs = match req.hold && agent.as_ref().is_none_or(|a| *a == chosen.agent) {
            true => chosen.clone(),
            false => own.clone(),
        };
        // Turned on for a model since left, it doesn't come back with another by itself. The thread
        // goes on with its own model while a switch waits, so its own is asked as well.
        let has =
            |on: &crate::workspace::Prefs| self.has_fast(&on.agent, on.model.as_deref()).is_ok();
        if moves && !has(&own) && !has(&chosen) {
            prefs.fast = false;
        }
        if let Some(agent) = agent {
            if !self.ready_agents().contains(&agent) {
                return Err(tr::HostError::not_found(format!(
                    "{} isn't set up on {}",
                    agent.display_name(),
                    crate::words::words().this_computer
                )));
            }
            // A bot's thread that can't move there: nothing else of the change is made either.
            if let Some(why) = self.held_from(&req.thread_id, &agent) {
                return Err(tr::HostError::conflict(why));
            }
            if agent != prefs.agent {
                // Another agent starts on its default model, as its model menu shows first.
                // OpenCode may have none it's safe to start on: the user picks one then, and a
                // message sent before that isn't answered on another.
                prefs.model = self.default_model_for(&agent).map(|m| m.id);
                prefs.agent = agent;
            }
        }
        // With the one it runs on, which may be an older one the list leaves out.
        let models = self.models_with(&prefs.agent, prefs.model.as_deref());
        if let Some(model) = &req.model {
            if !models.is_empty() && !models.iter().any(|m| &m.id == model) {
                return Err(tr::HostError::not_found(format!(
                    "{model} isn't one of {}'s models",
                    prefs.agent.display_name()
                )));
            }
            prefs.model = Some(model.clone());
        }
        if let Some(effort) = &req.effort {
            prefs.effort = trek_core::Effort::parse(effort)
                .ok_or_else(|| tr::HostError::bad_request(format!("No effort called {effort}")))?;
        }
        // An effort the model doesn't take becomes the nearest it does (Codex has no "max").
        if let Some(m) = prefs
            .model
            .as_ref()
            .and_then(|id| {
                models
                    .iter()
                    .find(|m| crate::composer::same_model(id, &m.id))
            })
            .filter(|m| !m.efforts.is_empty())
        {
            prefs.effort = prefs.effort.clamp_to(&m.efforts);
        }
        if let Some(access) = req.access {
            prefs.hand_holding = hand_holding(access, &self.settings)?;
        }
        if let Some(plan) = req.plan {
            prefs.plan = plan;
        }
        if let Some(fast) = req.fast {
            if fast {
                let on = if moves { &prefs } else { &chosen };
                self.has_fast(&on.agent, on.model.as_deref())?;
            }
            prefs.fast = fast;
        }
        // Held, as the Mac's composer holds a pick of another agent: it moves with the next
        // message (with nothing said yet, it moves now). Unheld, as phones always moved it: now.
        // Either way it's the user's pick, for one of this computer's threads.
        if req.hold {
            self.pick_prefs_in(&scope, prefs, cx);
            self.threads_gen += 1;
        } else {
            self.pick_prefs_now_in(&scope, prefs, cx);
        }
        Ok(())
    }

    fn remote_thread_action(
        &mut self,
        req: tr::ThreadActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        let Some(t) = self.thread(&req.thread_id).cloned() else {
            return Err(tr::HostError::not_found("No such thread"));
        };
        let id = t.id.as_str();
        match req.action {
            tr::ThreadAction::Pin if t.pinned_at.is_none() => self.toggle_pin(id, cx),
            tr::ThreadAction::Unpin if t.pinned_at.is_some() => self.toggle_pin(id, cx),
            tr::ThreadAction::Pin | tr::ThreadAction::Unpin => {}
            tr::ThreadAction::Settle => self.settle(id, cx),
            tr::ThreadAction::Unsettle => self.unsettle(id, cx),
            tr::ThreadAction::Archive => self.archive(id, cx),
            tr::ThreadAction::Rename { title } => self.rename(id, title, cx),
            action => return self.remote_more_thread_action(id, action, cx),
        }
        Ok(())
    }

    fn remote_new_thread(
        &mut self,
        req: tr::NewThreadRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<String> {
        if let Some(kind) = req.study.clone() {
            return self.remote_new_study(req, &kind, cx);
        }
        let agent = AgentId::from_key(&req.agent);
        // Files sent up first, mentioned (or attached) as in `remote_send`.
        let (files, sent_images) = uploads::finished(&req.files)?;
        let text = match req.text.trim_start().starts_with('/') {
            true => uploads::mentioning(
                &self.phone_first_message(&agent, req.model.as_deref(), &req.text)?,
                &files,
            ),
            false => self.phone_first_message(
                &agent,
                req.model.as_deref(),
                &uploads::mentioning(&req.text, &files),
            )?,
        };
        let project = match req.project_id.as_str() {
            "" => None,
            id => Some(
                self.project(id)
                    .map(|p| p.path.clone())
                    .ok_or_else(|| tr::HostError::not_found("No such project"))?,
            ),
        };
        if !self.ready_agents().contains(&agent) {
            return Err(tr::HostError::not_found(format!(
                "{} isn't set up on {}",
                agent.display_name(),
                crate::words::words().this_computer
            )));
        }
        let hand_holding = req
            .access
            .map(|a| hand_holding(a, &self.settings))
            .transpose()?;
        let effort = req
            .effort
            .as_deref()
            .map(|e| {
                trek_core::Effort::parse(e)
                    .ok_or_else(|| tr::HostError::bad_request(format!("No effort called {e}")))
            })
            .transpose()?;
        if req.fast {
            self.has_fast(&agent, req.model.as_deref())?;
        }
        // Last of what may refuse it: a refused one leaves no pictures behind.
        let mut images = save_uploads(&req.images)?;
        images.extend(sent_images);
        // Started the way the Mac's composer starts one, without taking over the Mac's screen.
        // `draft_became` too: the Mac's own draft didn't become this thread, and the terminal dock
        // would give the draft's shells to it.
        let (route, prefs, picks, tabs, became, split) = (
            self.route.clone(),
            self.draft_prefs.clone(),
            self.draft_picks.clone(),
            self.tabs.clone(),
            self.draft_became.clone(),
            self.split.clone(),
        );
        let picked = self.phone_picked(&agent, req.model.as_deref());
        self.route = Route::Draft { project };
        self.draft_prefs.agent = agent;
        // On the agent's normal login: the phone picks no account, and the Mac's draft may be on
        // one of another agent's, or one the user picked for something else.
        self.draft_prefs.account = None;
        self.draft_prefs.model = req.model.clone();
        self.draft_prefs.worktree = req.worktree;
        self.draft_prefs.plan = req.plan;
        // Only what the phone said: it doesn't show what this computer's composer is on.
        self.draft_prefs.fast = req.fast;
        if let Some(h) = hand_holding {
            self.draft_prefs.hand_holding = h;
        }
        if let Some(e) = effort {
            self.draft_prefs.effort = e;
        }
        self.send(text, images, cx);
        let started = match &self.route {
            Route::Thread(id) => Some(id.clone()),
            _ => None,
        };
        self.route = route;
        self.draft_prefs = prefs;
        self.draft_picks = picks;
        self.tabs = tabs;
        self.draft_became = became;
        // Nor does it take a pane of a split on the Mac.
        if split.is_some() {
            self.split = split;
            self.save_split(cx);
        }
        if started.is_some()
            && let Some((agent, model)) = picked
        {
            self.chose_model(&agent, &model, cx);
        }
        cx.notify();
        started.ok_or_else(|| tr::HostError::other("The thread didn't start"))
    }

    /// `new_thread.study` (feature `study`): a study session of `kind`, started as the Study
    /// screen's composer starts one (`Workspace::begin_study`), on the agent and model the phone
    /// picked when that agent can work with the learner's folder, else on Study's own. It leaves
    /// the Mac's screen as it is.
    fn remote_new_study(
        &mut self,
        req: tr::NewThreadRequest,
        kind: &str,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<String> {
        let kind = trek_core::study::Kind::from_key(kind)
            .ok_or_else(|| tr::HostError::bad_request(format!("No study session called {kind}")))?;
        let (files, sent_images) = uploads::finished(&req.files)?;
        let text = uploads::mentioning(&req.text, &files);
        let mut prefs = self.study_prefs();
        let agent = AgentId::from_key(&req.agent);
        if !req.agent.is_empty() && agent != prefs.agent {
            if !(self.ready_agents().contains(&agent)
                && crate::workspace::study::study_agent_works(&agent))
            {
                return Err(tr::HostError::bad_request(format!(
                    "{} can't work with your study folder. Pick another agent for Study.",
                    agent.display_name()
                )));
            }
            prefs.agent = agent;
            prefs.account = None;
            prefs.model = req.model.clone();
        } else if req.model.is_some() {
            prefs.model = req.model.clone();
        }
        if let Some(e) = req.effort.as_deref() {
            prefs.effort = trek_core::Effort::parse(e)
                .ok_or_else(|| tr::HostError::bad_request(format!("No effort called {e}")))?;
        }
        if req.fast {
            self.has_fast(&prefs.agent, prefs.model.as_deref())?;
        }
        prefs.fast = req.fast;
        let saved = save_uploads(&req.images)?;
        let images = saved.iter().cloned().chain(sent_images).collect();
        let started = self
            .begin_study(kind, &text, None, images, vec![], prefs, false, cx)
            .map_err(tr::HostError::other);
        // Refused, it has no use for the pictures that came with it.
        if started.is_err() {
            forget_uploads(&saved);
        }
        cx.notify();
        started
    }

    fn remote_answer(
        &mut self,
        req: tr::AnswerRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        let id = req.thread_id.clone();
        if self.thread(&id).is_none() {
            return Err(tr::HostError::not_found("No such thread"));
        }
        let pending = self
            .live
            .get(&id)
            .and_then(|l| {
                l.permissions
                    .iter()
                    .find(|p| p.request_id == req.request_id)
            })
            .map(|p| p.prompt.clone());
        let Some(prompt) = pending else {
            return Err(tr::HostError::conflict("Already answered"));
        };
        // A secret from another computer (`secret_answer`): its value goes to the thread's
        // private file, as the card's does here, and nowhere else: not into `answered` (what
        // devices are shown of a closed card), a reply, an item or a log.
        if let tr::AnswerResponse::Secret { value } = &req.response {
            if !matches!(prompt, Some(trek_agents::Prompt::Secret { .. })) {
                return Err(tr::HostError::bad_request(
                    "That answer doesn't fit the request",
                ));
            }
            match value.as_ref().map(|v| v.reveal().trim()) {
                Some("") => {
                    return Err(tr::HostError::bad_request("The secret is empty"));
                }
                Some(value) => {
                    if !self.secret_answer(&id, &req.request_id, value, cx) {
                        return Err(tr::HostError::other(format!(
                            "Trek on {} couldn't save it, so the agent carries on without it.",
                            crate::words::words().this_computer
                        )));
                    }
                }
                // Declined: its agent is told to carry on without it.
                None => self.respond(&id, &req.request_id, trek_agents::Decision::Deny, cx),
            }
            return Ok(());
        }
        // What a server asks the person (`server_answer`): its own choices or nothing, and no
        // other kind of answer reaches it.
        let asks = matches!(prompt, Some(trek_agents::Prompt::Server(_)));
        if asks || matches!(req.response, tr::AnswerResponse::Server { .. }) {
            let tr::AnswerResponse::Server { answer } = req.response else {
                return Err(tr::HostError::bad_request(
                    "That answer doesn't fit the request",
                ));
            };
            if !asks {
                return Err(tr::HostError::bad_request(
                    "That answer doesn't fit the request",
                ));
            }
            let Some(answer) = answer else {
                self.respond(&id, &req.request_id, trek_agents::Decision::Deny, cx);
                return Ok(());
            };
            // "Always allow" is as lasting as a session's yes, and the same setting covers it.
            let lasts = (self.server_form(&id, &req.request_id))
                .is_some_and(|form| form.picks_lasting(&answer));
            if lasts && !self.settings.mobile.session_approvals {
                return Err(tr::HostError::bad_request(format!(
                    "Allowing for longer than once from the phone is off on {} (Settings › Phone). Allow just this once, or turn it on there.",
                    crate::words::words().this_computer
                )));
            }
            return (self.server_answer(&id, &req.request_id, &answer, cx))
                .map_err(tr::HostError::bad_request);
        }
        let phone_response = req.response.clone();
        let mut response = req.response;
        if let (
            tr::AnswerResponse::Questions { answers },
            Some(trek_agents::Prompt::Questions(questions)),
        ) = (&mut response, &prompt)
        {
            restore_phone_answers(answers, questions);
        }
        if let Some(remote) = self.remote.as_mut() {
            remote
                .answered
                .insert((id.clone(), req.request_id.clone()), phone_response);
        }
        match (response, prompt) {
            (tr::AnswerResponse::Approval { decision, read }, None) => {
                if !read
                    && decision != tr::Decision::Deny
                    && crate::workspace::muse_control::is_card(&req.request_id)
                {
                    if let Some(remote) = self.remote.as_mut() {
                        remote
                            .answered
                            .remove(&(id.clone(), req.request_id.clone()));
                    }
                    return Err(tr::HostError::bad_request(
                        "Update Trek on this device to allow this, or allow it on your computer.",
                    ));
                }
                let decision = match decision {
                    tr::Decision::Allow => trek_agents::Decision::Allow,
                    // It's asked about every time: a session's yes would never let it ask again
                    // (a phone from before `asked_by` still offers it).
                    tr::Decision::AllowForSession
                        if !self.session_approval_offered(&id, &req.request_id) =>
                    {
                        if let Some(remote) = self.remote.as_mut() {
                            remote
                                .answered
                                .remove(&(id.clone(), req.request_id.clone()));
                        }
                        let who = match self.rule_asking(&id, &req.request_id) {
                            Some(EveryTime::Rule(_)) => "Your rule asks about this every time.",
                            _ => "Trek always asks about this.",
                        };
                        return Err(tr::HostError::bad_request(format!(
                            "{who} Allow it just this once, or deny it."
                        )));
                    }
                    // Anything that holds the phone's token can say this, whatever the phone's
                    // own check (Face ID) was: only the Mac's setting lets it through.
                    // An hour of Muse's messages to one thread is let through without it: a phone
                    // may send any of them itself.
                    tr::Decision::AllowForSession
                        if !self.settings.mobile.session_approvals
                            && !crate::workspace::muse_control::offers_hour(&req.request_id) =>
                    {
                        if let Some(remote) = self.remote.as_mut() {
                            remote
                                .answered
                                .remove(&(id.clone(), req.request_id.clone()));
                        }
                        return Err(tr::HostError::bad_request(format!(
                            "Allowing for a whole session from the phone is off on {} (Settings › Phone). Allow just this once, or turn it on there.",
                            crate::words::words().this_computer
                        )));
                    }
                    tr::Decision::AllowForSession => trek_agents::Decision::AllowForSession,
                    tr::Decision::Deny => trek_agents::Decision::Deny,
                };
                self.respond(&id, &req.request_id, decision, cx);
            }
            (
                tr::AnswerResponse::Questions { answers },
                Some(trek_agents::Prompt::Questions(_)),
            ) => {
                self.answer(
                    &id,
                    &req.request_id,
                    answers
                        .into_iter()
                        .map(|qa| (qa.question, qa.answer))
                        .collect(),
                    cx,
                );
            }
            (
                tr::AnswerResponse::Plan { approve: true, .. },
                Some(trek_agents::Prompt::Plan(_)),
            ) => self.approve_plan(&id, &req.request_id, cx),
            (
                tr::AnswerResponse::Plan {
                    approve: false,
                    feedback,
                },
                Some(trek_agents::Prompt::Plan(_)),
            ) => {
                // Its feedback is a message, which can't go while a secret's card is up.
                if feedback.as_ref().is_some_and(|f| !f.trim().is_empty())
                    && self.asks_for_secret(&id)
                {
                    if let Some(remote) = self.remote.as_mut() {
                        remote
                            .answered
                            .remove(&(id.clone(), req.request_id.clone()));
                    }
                    return Err(tr::HostError::conflict(
                        crate::workspace::permission_requests::secret_waits_here(),
                    ));
                }
                self.respond(&id, &req.request_id, trek_agents::Decision::Deny, cx);
                // Feedback is a message like any other (`/new` in it opens nothing: it was an answer).
                let thread = self.thread(&id).cloned();
                if let (Some(feedback), Some(t)) =
                    (feedback.filter(|f| !f.trim().is_empty()), thread)
                    && let Ok(commands::Phone::Send(text)) = self.phone_command(&t, &feedback)
                {
                    self.send_own(&id, text, vec![], None, cx);
                }
            }
            _ => {
                return Err(tr::HostError::bad_request(
                    "That answer doesn't fit the request",
                ));
            }
        }
        Ok(())
    }

    /// Answer `reply` with `f` once thread `id` is read in (from the agent's files or the
    /// database), as opening it on the Mac would.
    pub(crate) fn when_loaded<T: 'static>(
        &mut self,
        id: String,
        reply: tr::Reply<T>,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, &mut Context<Self>) -> tr::HostResult<T> + 'static,
    ) {
        if self.thread(&id).is_none() {
            let _ = reply.send(Err(tr::HostError::not_found("No such thread")));
            return;
        }
        if self.live.get(&id).is_some_and(|l| l.loaded && !l.loading) {
            let _ = reply.send(f(self, cx));
            return;
        }
        self.ensure_loaded(&id, cx);
        cx.spawn(async move |this, cx| {
            for _ in 0..200 {
                let loaded = this
                    .read_with(cx, |ws, _| {
                        ws.live.get(&id).is_some_and(|l| l.loaded && !l.loading)
                    })
                    .unwrap_or(true);
                if loaded {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(25))
                    .await;
            }
            let answer = this
                .update(cx, |ws, cx| f(ws, cx))
                .unwrap_or_else(|_| Err(tr::HostError::other("Trek is closing")));
            let _ = reply.send(answer);
        })
        .detach();
    }

    /// Undo, retry, fork or rewind, as the turn footer's and message's buttons do on the Mac
    /// (after its confirmation, files restored when asked and Trek has them), without moving
    /// the Mac's screen.
    fn remote_turn_action(
        &mut self,
        req: tr::TurnActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::TurnActionDone> {
        let id = req.thread_id.as_str();
        let Some(live) = self.live.get(id) else {
            return Err(tr::HostError::not_found("No such thread"));
        };
        let ix = req
            .item_id
            .strip_prefix('i')
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|ix| *ix < live.items.len());
        let Some(ix) = ix else {
            return Err(tr::HostError::not_found("No such item"));
        };
        let item = live.items[ix].clone();
        let key = live.items.id_at(ix).unwrap_or_default().to_string();
        let message = matches!(item, Item::User { aside: false, .. });
        let ends_turn = trek_core::rewind::ends_turn(&item);
        let refuse_busy =
            |what: &str| tr::HostError::bad_request(format!("Stop the running turn to {what}"));
        let busy = self.turn_running(id);
        // Restored as the confirmation does by default: when there's a checkpoint to go back to.
        let restore = |ws: &Self, message: &str| {
            req.restore_files && ws.restorable_checkpoint(id, message).is_some()
        };
        match req.action {
            tr::TurnAction::Undo | tr::TurnAction::Retry => {
                let what = if req.action == tr::TurnAction::Undo {
                    "undo"
                } else {
                    "retry"
                };
                if !ends_turn {
                    return Err(tr::HostError::bad_request("That item doesn't end a turn"));
                }
                if busy {
                    return Err(refuse_busy(what));
                }
                let Some(start) = self.turn_start_item(id, &key) else {
                    return Err(tr::HostError::bad_request(
                        "This turn didn't start from a message of yours",
                    ));
                };
                let restore = restore(self, &start);
                if req.action == tr::TurnAction::Undo {
                    let (text, _) = self
                        .undo_turn(id, &key, restore, cx)
                        .ok_or_else(|| tr::HostError::other("The turn couldn't be undone"))?;
                    return Ok(tr::TurnActionDone {
                        thread_id: None,
                        text: Some(text),
                    });
                }
                if let Some(model) = &req.model
                    && let Some(agent) = self.thread(id).map(|t| t.agent.clone())
                {
                    let models = self.models_for(&agent);
                    if !models.is_empty()
                        && !models
                            .iter()
                            .any(|m| crate::composer::same_model(model, &m.id))
                    {
                        return Err(tr::HostError::not_found(format!(
                            "{model} isn't one of {}'s models",
                            agent.display_name()
                        )));
                    }
                }
                self.retry(id, &key, req.model.clone(), restore, cx);
                Ok(tr::TurnActionDone::default())
            }
            tr::TurnAction::Fork => {
                let at = if message {
                    ForkAt::Before(key)
                } else if ends_turn {
                    ForkAt::After(key)
                } else {
                    return Err(tr::HostError::bad_request(
                        "Fork from one of your messages or the end of a turn",
                    ));
                };
                let (fork, message) = self
                    .fork_quietly(id, &at, cx)
                    .ok_or_else(|| tr::HostError::other("Couldn't fork the thread"))?;
                Ok(tr::TurnActionDone {
                    thread_id: Some(fork),
                    text: message.map(|(text, _)| text),
                })
            }
            tr::TurnAction::Rewind => {
                if !message {
                    return Err(tr::HostError::bad_request(
                        "Only your own messages can be rewound to",
                    ));
                }
                if busy {
                    return Err(refuse_busy("rewind"));
                }
                let restore = restore(self, &key);
                let (text, _) = self
                    .rewind(id, &key, restore, cx)
                    .ok_or_else(|| tr::HostError::other("The thread couldn't be rewound"))?;
                Ok(tr::TurnActionDone {
                    thread_id: None,
                    text: Some(text),
                })
            }
        }
    }

    /// No phone has `id` open any more: it's no longer followed each tick.
    fn remote_unwatch(&mut self, id: &str) {
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        if let Some(w) = remote.watched.remove(id) {
            remote.dormant.insert(id.to_string(), w);
        }
    }

    /// A turn of `id` was counted (or may have moved): phones following it hear on the next tick.
    pub fn remote_turn_changes_moved(&mut self, id: &str) {
        if let Some(remote) = self.remote.as_mut()
            && let Some(w) = remote
                .watched
                .get_mut(id)
                .or_else(|| remote.dormant.get_mut(id))
        {
            w.recount = true;
        }
    }

    // ---- what phones see ----

    fn remote_project(&self, t: &Thread) -> tr::ProjectRef {
        match t.project_id.as_deref().and_then(|p| self.project(p)) {
            Some(p) => {
                let prefs = self.project_prefs(&p.path);
                let (hue, icon) = (
                    tr::project_hue(&p.name, prefs.color),
                    icons::project_icon(prefs.icon.as_deref()),
                );
                tr::ProjectRef {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    hue,
                    monogram: tr::monogram(&p.name),
                    icon,
                }
            }
            None => tr::ProjectRef {
                id: String::new(),
                name: "No project".into(),
                // Violet: a blue badge would sit beside the working blue.
                hue: 272,
                monogram: "··".into(),
                icon: None,
            },
        }
    }

    /// A thread's row on the phone.
    pub(crate) fn remote_summary(&self, t: &Thread, now: i64) -> tr::ThreadSummary {
        #[cfg(any(test, feature = "test-support"))]
        tests::ROWS_BUILT.with(|r| r.borrow_mut().push(t.id.clone()));
        let live = self.live.get(&t.id);
        let needs = live
            .and_then(|l| l.permissions.first())
            .map(|p| match &p.prompt {
                Some(trek_agents::Prompt::Questions(q)) => tr::Needs {
                    kind: tr::NeedsKind::Question,
                    text: q.first().map(|q| q.question.clone()).unwrap_or_default(),
                },
                Some(trek_agents::Prompt::Plan(_)) => tr::Needs {
                    kind: tr::NeedsKind::Plan,
                    text: "Plan ready to review".into(),
                },
                Some(trek_agents::Prompt::Secret { name, .. }) => tr::Needs {
                    kind: tr::NeedsKind::Question,
                    text: secret_elsewhere(name),
                },
                Some(trek_agents::Prompt::Server(form)) => tr::Needs {
                    kind: tr::NeedsKind::Question,
                    text: server_elsewhere(form),
                },
                // The words the Mac's own row says after "Waiting:".
                None => tr::Needs {
                    kind: tr::NeedsKind::Approval,
                    text: asking_words(&p.title, &p.detail),
                },
            });
        let needs = needs
            .or_else(|| {
                // Not one waiting for the connection: nothing is needed of anyone, and Trek
                // goes on by itself (`offline_wait` says so).
                t.paused
                    .as_ref()
                    .filter(|p| !p.offline && t.run_state == RunState::Idle)
                    .map(|p| tr::Needs {
                        kind: tr::NeedsKind::Limit,
                        text: if p.cleared {
                            "Its usage limit has reset"
                        } else if p.wrapped {
                            "Wrapped up before its usage limit"
                        } else {
                            "Paused at its usage limit"
                        }
                        .into(),
                    })
            })
            .or_else(|| {
                (t.run_state == RunState::Failed).then(|| {
                    let last_error = live.and_then(|l| {
                        l.items.iter().rev().find_map(|i| match i {
                            Item::Error { text } => Some(first_line(text)),
                            _ => None,
                        })
                    });
                    tr::Needs {
                        kind: tr::NeedsKind::Failed,
                        text: last_error.unwrap_or_else(|| "The turn failed".into()),
                    }
                })
            })
            // A pull request it opened is failing: the Mac's row says so ("CI failed: clippy"),
            // and an older phone lists it with what failed.
            .or_else(|| self.remote_checks_needs(t));
        // (A snoozed thread that needs you is in the inbox already: it raised its hand.)
        // A sub-agent (sent `unlisted`): where it would sit on its own.
        let section = match t
            .section(now)
            .or_else(|| t.own_section(now))
            .unwrap_or(Section::Settled)
        {
            Section::Pinned => tr::Section::Pinned,
            Section::Inbox => tr::Section::Inbox,
            Section::Working => tr::Section::Working,
            Section::Snoozed => tr::Section::Snoozed,
            Section::Settled => tr::Section::Settled,
        };
        let activity = live
            .filter(|_| t.run_state == RunState::Working)
            .and_then(|l| {
                l.items.iter().rev().find_map(|i| match i {
                    Item::Tool {
                        title,
                        detail,
                        status: ToolStatus::Running,
                        ..
                    } => Some(crate::activity::op(title, detail, t.cwd.as_deref()))
                        .map(|op| format!("{} {}", op.verb, op.text).trim().to_string()),
                    _ => None,
                })
            });
        // The same in words a glance can take, and how far through its plan (the Live Activity).
        let working = live.filter(|_| t.run_state == RunState::Working);
        let step = working.and_then(|l| step::current(&l.items));
        let step_progress = working.and_then(|l| step::progress(&l.items));
        let working_since = live.and_then(|l| l.turn_started).map(instant_ms);
        // The composer's context ring and cost line, once the thread has been opened (here or on
        // the phone): what its session reported.
        let context = live
            .and_then(|l| l.context)
            .filter(|(_, window)| *window > 0)
            .map(|(used, window)| tr::ContextUse {
                used,
                window,
                percent: ((used as f64 / window as f64) * 100.)
                    .round()
                    .clamp(0., 100.) as u8,
            });
        let cost = live.and_then(|l| l.spend.as_ref()).and_then(|spend| {
            let billing = self.billing_of(t);
            let cache = crate::cost::CacheHits::of(spend);
            Some(tr::Cost {
                label: crate::cost::label(billing.as_ref(), spend)?.into(),
                cached: cache.map(|c| c.label().into()),
                cached_detail: cache.map(|c| c.detail().into()),
                detail: crate::cost::billing_note(billing.as_ref()).map(String::from),
                plan: match &billing {
                    Some(trek_agents::Billing::Plan(plan)) => plan.clone(),
                    _ => None,
                },
                billing: billing.map(|b| match b {
                    trek_agents::Billing::Plan(_) => tr::Billing::Plan,
                    trek_agents::Billing::Metered => tr::Billing::Metered,
                    trek_agents::Billing::Local => tr::Billing::Local,
                }),
            })
        });
        let (sub_agents, background) = self.remote_at_work(t);
        // A thread in no project works in a chat folder of its own, which git doesn't serve
        // (`git_place`): no branch or git state, so phones offer no Git sheet for it.
        let own = t.cwd.as_ref().filter(|c| !trek_core::paths::is_chat_dir(c));
        let git = own
            .and_then(|c| self.git_info.get(c))
            .filter(|g| g.is_repo)
            .map(|g| tr::GitSummary {
                changed: g.changed as u32,
                ahead: g.ahead,
                behind: g.behind,
                default_branch: g.default_branch.clone(),
            });
        let mut row = tr::ThreadSummary {
            id: t.id.clone(),
            title: t.title.clone(),
            project: self.remote_project(t),
            agent: agent_ref(&t.agent),
            model: t.model.clone(),
            // The default's name too ("Opus 5.5"), as the composer's model pill shows it.
            model_label: Some(self.model_label(t)),
            run_state: match t.run_state {
                RunState::Idle => tr::RunState::Idle,
                RunState::Working => tr::RunState::Working,
                RunState::NeedsYou => tr::RunState::NeedsYou,
                RunState::Failed => tr::RunState::Failed,
            },
            needs,
            section,
            unseen: t.is_unseen(),
            pinned: t.pinned_at.is_some(),
            branch: t.worktree.as_ref().map(|w| w.branch.clone()).or_else(|| {
                own.and_then(|c| self.git_info.get(c))
                    .and_then(|g| g.branch.clone())
            }),
            worktree: t.worktree.is_some(),
            activity,
            step,
            step_progress,
            working_since,
            updated_at: t.updated_at,
            additions: t.additions.max(0) as u32,
            deletions: t.deletions.max(0) as u32,
            effort: Some(t.effort.as_str().to_string()),
            access: Some(match t.hand_holding {
                trek_core::HandHolding::Supervised => tr::Access::Supervised,
                trek_core::HandHolding::AutoAcceptEdits => tr::Access::AutoAcceptEdits,
                trek_core::HandHolding::Auto => tr::Access::Auto,
                trek_core::HandHolding::FullAccess => tr::Access::FullAccess,
            }),
            plan: live.is_some_and(|l| l.plan),
            effort_label: Some(t.effort.label().to_string()),
            context,
            cost,
            sub_agents,
            background,
            base: t.worktree.as_ref().map(|w| w.base.clone()),
            git,
            parent_id: t.parent_id.clone(),
            started_by: t.started_by.clone(),
            continued_from: t.continued_from.clone(),
            snoozed_until: t.snoozed_until.filter(|at| *at > now),
            needs_thread: None,
            queued: self.remote_queued(t),
            steers: self.remote_steers(t),
            background_tasks: self.remote_background(t),
            // As the sidebar's card says "Waiting" (`waiting_threads`).
            busy_in_background: Some(self.waiting(&t.id)),
            // The composer's "Another thread is also editing this folder".
            shares_folder: self.sharing_folder(&t.id),
            // The limit bar over its composer.
            // One the network has it waiting on is `offline_wait`.
            pause: t
                .paused
                .as_ref()
                .filter(|p| !p.offline)
                .map(|p| tr::LimitPause {
                    resets_at: p.resets_at,
                    resume: p.resume,
                    wrapped: p.wrapped,
                    cleared: p.cleared,
                    // "Continue on <account>": another account of its agent with room.
                    other_account: self.remote_other_account(&t.id),
                }),
            offline_wait: t
                .paused
                .as_ref()
                .filter(|p| p.offline)
                .map(|p| tr::OfflineWait {
                    retries_at: p.resets_at,
                }),
            // Only whole: a one-tap Allow (the Lock Screen's) on a command with its middle cut out
            // to fit would allow what nobody read. That one is answered in the thread.
            ask: live
                .and_then(|l| l.permissions.first())
                .filter(|p| p.prompt.is_none())
                .map(|p| (p, trek_core::approval_text::shown(&p.detail)))
                .filter(|(_, shown)| clip_text_to(shown, tr::MAX_ASK_DETAIL) == *shown)
                .map(|(p, detail)| tr::RowAsk {
                    request_id: p.request_id.clone(),
                    detail,
                }),
            cut_short: self.remote_cut_short(t),
            // Stopped, and nothing since: told from a turn that finished (`Item::Notice`
            // "Interrupted" is what a stopped turn ends with).
            // One left as a quit cut it off reads so to a Trek that doesn't know `cut_left`.
            interrupted: t.run_state != RunState::Working
                && (self.left_cut_off(&t.id)
                    || live.is_some_and(|l| {
                        matches!(l.known().next_back(), Some(Item::Notice { text }) if text == "Interrupted")
                    })),
            cut_left: t.run_state != RunState::Working && self.left_cut_off(&t.id),
            fast: self.remote_fast(t),
            sign_in: self.remote_turn_sign_in(t),
            // The bars over the Mac's composer (`bars.rs`).
            checks: self.remote_checks(t),
            compact_offer: self.remote_compact_offer(t),
            pending_switch: self.remote_pending_switch(t),
            muse_until: self.muse_hour(&t.id).map(|until| {
                let left = until.saturating_duration_since(std::time::Instant::now());
                // To the second, so the row doesn't change with each look at it.
                (now_ms() + left.as_millis() as i64 + 500).div_euclid(1000) * 1000
            }),
            // A secret's request, for another computer's card (`secret_answer`).
            secret: live.and_then(|l| {
                l.permissions.iter().find_map(|p| match &p.prompt {
                    Some(trek_agents::Prompt::Secret { name, why }) => Some(tr::SecretAsk {
                        request_id: p.request_id.clone(),
                        name: name.clone(),
                        why: why.clone(),
                    }),
                    _ => None,
                })
            }),
            server: live.and_then(|l| {
                l.permissions.iter().find_map(|p| match &p.prompt {
                    Some(trek_agents::Prompt::Server(form)) => {
                        let form = serde_json::to_value(form).ok()?;
                        // Whole or not at all: nobody says yes to half a question.
                        (form.to_string().len() <= MAX_SERVER_FORM).then(|| tr::ServerAsk {
                            request_id: p.request_id.clone(),
                            form,
                            lasting: self.settings.mobile.session_approvals,
                        })
                    }
                    _ => None,
                })
            }),
        };
        self.remote_sub_agent_needs(t, &mut row);
        row
    }

    /// The offer to resume `t`'s turn, while the Mac has one open or under way.
    fn remote_cut_short(&self, t: &Thread) -> Option<tr::CutShort> {
        use crate::workspace::resume::{ResumeState, how_it_resumes};
        let offer = self.interrupted_offer(&t.id)?;
        let (state, why) = match &offer.state {
            ResumeState::Offered => (tr::CutShortState::Offered, None),
            ResumeState::Resuming => (tr::CutShortState::Resuming, None),
            ResumeState::Failed(why) => {
                (tr::CutShortState::Failed, Some(clip_text_to(why, 1 << 10)))
            }
            // The agent is back at it: its row says so.
            ResumeState::Going => return None,
        };
        Some(tr::CutShort {
            state,
            how: how_it_resumes(t).into(),
            waiting: offer.turn.waiting,
            asked: offer
                .turn
                .asked
                .as_deref()
                .map(|a| clip_text_to(a, 1 << 10)),
            why,
        })
    }

    /// What `t` has at work, as its sidebar card and its tooltip say: its sub-agents (Trek's, and
    /// its agent's own, in its turn or in the background), then what else its agent runs in the
    /// background, by title.
    fn remote_at_work(&self, t: &Thread) -> (Vec<tr::SubAgent>, Vec<String>) {
        use crate::workspace::TaskState;
        // One list of what's at work, as the Mac's sidebar, working bar and transcript show it.
        let kids = self
            .sub_agents_at_work(&t.id)
            .into_iter()
            .map(|a| tr::SubAgent {
                agent: agent_ref(&a.agent),
                title: match (&a.child, &a.model) {
                    // Trek's own: its thread's title (the phone shows the model beside it).
                    (Some(c), Some(_)) => self
                        .thread(c)
                        .map_or_else(|| a.name.clone(), |c| c.title.clone()),
                    _ => a.name.clone(),
                },
                model: a.model.clone(),
                state: match a.child.as_deref().map(|c| self.task_state(c)) {
                    Some(TaskState::NeedsYou) => tr::SubAgentState::NeedsYou,
                    _ => tr::SubAgentState::Running,
                },
                since: Some(match a.child {
                    // Rounded: what it's worked for is time paused at a limit aside, so this can
                    // drift by the odd millisecond between ticks.
                    Some(_) => (now_ms() - a.elapsed.as_millis() as i64) / 1000 * 1000,
                    None => instant_ms(a.started),
                }),
                thread_id: a.child.clone(),
                call_id: a.child.is_none().then(|| a.row.clone()),
            })
            .collect();
        let background = self
            .live
            .get(&t.id)
            .map(|l| l.background_work().map(|b| b.task.title.clone()).collect())
            .unwrap_or_default();
        (kids, background)
    }

    /// The threads a phone lists: the sidebar's, without side chats and sub-agents, and only the
    /// newest settled ones.
    fn remote_threads(&self) -> Vec<&Thread> {
        let now = now_ms();
        let mut settled = 0;
        let mut out = vec![];
        let mut threads: Vec<&Thread> = self
            .threads
            .iter()
            .filter(|t| t.section(now).is_some() && t.import_hidden.is_none())
            .collect();
        threads.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
        for t in threads {
            if t.section(now) == Some(Section::Settled) {
                settled += 1;
                if settled > SETTLED_ON_PHONE {
                    continue;
                }
            }
            out.push(t);
        }
        out
    }

    fn remote_snapshot(&self, cx: &gpui_kit::App) -> tr::Snapshot {
        let now = now_ms();
        let threads: Vec<tr::ThreadSummary> = self
            .remote_threads()
            .into_iter()
            .map(|t| self.remote_summary(t, now))
            .collect();
        let unlisted = self.remote_unlisted(&threads, now);
        let (projects, agents, full_access) = self.remote_choices();
        tr::Snapshot {
            threads,
            projects,
            agents,
            full_access,
            unlisted,
            release: Some(phone_update::release(&self.updater)),
            look: Some(self.remote_look(cx)),
            power: self.power.and_then(crate::power::Power::told),
        }
    }

    /// Send the rows of threads whose transcript moved since the rows were last built, and of those
    /// above them, whose rows tell of their sub-agents. Nothing else of the list has changed
    /// (`threads_gen`), and an answer streaming moves its transcript at every tick.
    fn push_moved_rows(&mut self, now: i64) {
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let moved: Vec<(String, (u64, usize))> = self
            .live
            .iter()
            .map(|(id, l)| (id, row_mark(l)))
            .filter(|(id, mark)| remote.rows_marks.get(*id) != Some(mark))
            .map(|(id, mark)| (id.clone(), mark))
            .collect();
        if moved.is_empty() {
            return;
        }
        let mut ids: Vec<&str> = vec![];
        for (id, _) in &moved {
            let mut at = Some(id.as_str());
            while let Some(id) = at.filter(|id| !ids.contains(id)) {
                ids.push(id);
                at = self.thread(id).and_then(|t| t.parent_id.as_deref());
            }
        }
        // Only rows phones have: a thread that joins the list has every row built.
        let rows: Vec<(bool, tr::ThreadSummary)> = ids
            .into_iter()
            .filter_map(|id| {
                let listed = remote.sent.contains_key(id);
                let shown = listed || remote.unlisted.contains_key(id);
                let t = self.thread(id).filter(|_| shown)?;
                Some((listed, self.remote_summary(t, now)))
            })
            .collect();
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        remote.rows_marks.extend(moved);
        for (listed, row) in rows {
            if listed {
                remote.send_row(row);
            } else {
                sub_agents::send_unlisted_row(remote, row);
            }
        }
    }

    /// What of a snapshot isn't sent any other way: the projects, the agents a thread can start
    /// with and their models, and whether Full access is unlocked.
    fn remote_choices(&self) -> (Vec<tr::ProjectSummary>, Vec<tr::AgentOption>, bool) {
        let projects = self
            .workspace_projects()
            .into_iter()
            .map(|p| {
                let prefs = self.project_prefs(&p.path);
                tr::ProjectSummary {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    hue: tr::project_hue(&p.name, prefs.color),
                    monogram: tr::monogram(&p.name),
                    branch: self.git_info.get(&p.path).and_then(|g| g.branch.clone()),
                    is_repo: p.is_repo,
                    icon: icons::project_icon(prefs.icon.as_deref()),
                }
            })
            .collect();
        // What the composer's model picker offers: signed-in agents, API keys, local models. And
        // the second id of Grok Build while something is on it: a phone looks a thread's agent up
        // here.
        let old_in_use = self.on_old_grok_build();
        let agents = self
            .ready_agents()
            .into_iter()
            .filter(|a| !self.second_grok_build(a) || old_in_use)
            .map(|agent| {
                let infos = self.models_for(&agent);
                // The one the model menu starts on (the newest Opus for Claude Code, say).
                let default_model = self.default_model_for(&agent).map(|m| m.id);
                let models = infos
                    .into_iter()
                    .map(|m| tr::ModelOption {
                        id: m.id,
                        label: m.name,
                        efforts: m.efforts.iter().map(|e| e.as_str().to_string()).collect(),
                        fast: m.fast.is_some(),
                    })
                    .collect();
                tr::AgentOption {
                    key: agent.key(),
                    name: if self.second_grok_build(&agent) {
                        trek_core::grok_build::beside(&agent)
                    } else {
                        agent.display_name()
                    },
                    logo: crate::ui::logo_key(&agent).map(str::to_string),
                    default_model,
                    models,
                    icon: icons::agent_icon(&agent),
                }
            })
            .collect();
        (
            projects,
            agents,
            self.settings.permissions.full_access_unlocked,
        )
    }

    /// Bring `w` up to date with `id`'s transcript, looking only at what can have changed since
    /// it last was (`Transcript::take_edited_from`, the item streaming then and now): the events
    /// phones following it need, in order. Turns' changed files are looked at again when the
    /// transcript moved or a count came in (`remote_turn_changes_moved`).
    fn sync_watched(
        &mut self,
        id: &str,
        w: &mut Watched,
        cx: &mut Context<Self>,
    ) -> Vec<tr::HostEvent> {
        let cwd = self.thread(id).and_then(|t| t.cwd.clone());
        let probe = self.thread(id).and_then(|t| self.verify_probe(t));
        let at_work = !self.sub_agents_at_work(id).is_empty();
        let subs = at_work || w.subs_live;
        w.subs_live = at_work;
        let Some(live) = self.live.get_mut(id) else {
            return vec![];
        };
        let edited = live.items.take_edited_from();
        let (len, revision, streaming) = (live.items.len(), live.revision, live.streaming);
        let moved = revision != w.revision;
        // Nothing is being written here: rows for other threads are looked at again when that
        // began, or something else moved.
        let links = streaming.is_none() && (moved || w.streaming.is_some());
        // Requests come and go with a revision bump, mostly: looked at whenever they differ too.
        let asks = moved
            || live.permissions.len() != w.requests.len()
            || live
                .permissions
                .iter()
                .zip(&w.requests)
                .any(|(p, (r, ..))| p.request_id != *r);
        if edited.is_none()
            && !asks
            && streaming == w.streaming
            && cwd == w.cwd
            && !w.recount
            && !w.held
            && !subs
        {
            return vec![];
        }
        w.held = false;
        let mut out = vec![];
        // Shorter than sent (a rewind, a rewrite): the phone reads it again.
        if len < w.items.len() {
            w.restart(len);
            (w.revision, w.streaming, w.cwd) = (revision, streaming, cwd);
            out.push(tr::HostEvent::TranscriptReset(id.to_string()));
            return out;
        }
        // Nothing before the first edit changed, nor anything but the item streaming now or
        // before (its flag), unless the folder its paths are shown in did.
        let mut floor = edited.unwrap_or(len).min(w.items.len());
        for s in [w.streaming, streaming].into_iter().flatten() {
            floor = floor.min(s);
        }
        if cwd != w.cwd {
            floor = 0;
        }
        let unsent = Sent {
            seq: w.seq,
            hash: None,
        };
        w.items.resize(len, unsent);
        let live = &self.live[id];
        for ix in floor.max(w.from)..len {
            // A long answer still streaming waits its turn (`STREAM_STEP`); once it stops
            // streaming it's no longer `streaming`, and goes as it ended.
            if Some(ix) == streaming {
                let size = match &live.items[ix] {
                    Item::Assistant { text } | Item::Reasoning { text } => text.len(),
                    _ => 0,
                };
                if w.stream_sent
                    .is_some_and(|at| at.elapsed() < TICK * (size / STREAM_STEP) as u32)
                {
                    w.held = true;
                    continue;
                }
            }
            let body = item_body(self, id, live, cwd.as_deref(), probe.as_ref(), ix);
            let h = hash(&body);
            if w.items[ix].hash == Some(h) {
                continue;
            }
            if Some(ix) == streaming {
                w.stream_sent = Some(std::time::Instant::now());
            }
            w.seq += 1;
            w.items[ix] = Sent {
                seq: w.seq,
                hash: Some(h),
            };
            out.push(item_event(
                id,
                format!("i{ix}"),
                w.seq,
                item_time(&live.items[ix]),
                body,
            ));
        }
        // Sub-agents' rows above what was just looked at: where each stands now (its status
        // line, its steps, its state) when that changed with no change to the item itself. So too
        // the threads this one started or came from, once a turn or an edit here is done.
        if subs || links {
            for ix in w.from..floor.max(w.from).min(len) {
                let look = matches!(&live.items[ix], Item::Tool { id, title, .. }
                    if links && trek_core::lineage::of_row(id).is_some()
                        || subs
                            && (title == "Subagent"
                                || trek_core::orchestrate::task_of_row(id).is_some()));
                if !look {
                    continue;
                }
                let body = item_body(self, id, live, cwd.as_deref(), probe.as_ref(), ix);
                let h = hash(&body);
                if w.items[ix].hash == Some(h) {
                    continue;
                }
                w.seq += 1;
                w.items[ix] = Sent {
                    seq: w.seq,
                    hash: Some(h),
                };
                out.push(item_event(
                    id,
                    format!("i{ix}"),
                    w.seq,
                    item_time(&live.items[ix]),
                    body,
                ));
            }
        }
        if asks {
            // Requests: new or changed ones as they are, answered ones as resolved.
            let requests = request_cards(self, id);
            let open: HashSet<&str> = requests.iter().map(|(r, _)| r.as_str()).collect();
            for (rid, last, _) in w
                .requests
                .iter()
                .filter(|(r, ..)| !open.contains(r.as_str()))
            {
                w.seq += 1;
                let answer = self
                    .remote
                    .as_mut()
                    .and_then(|r| r.answered.remove(&(id.to_string(), rid.clone())));
                let body =
                    (self.closes_as(id, rid)).unwrap_or_else(|| resolved(last.clone(), answer));
                w.closed.retain(|(r, ..)| r != rid);
                w.closed.push((rid.clone(), body.clone(), w.seq));
                out.push(item_event(id, format!("r{rid}"), w.seq, None, body));
            }
            let over = w.closed.len().saturating_sub(CLOSED_KEPT);
            w.closed.drain(..over);
            w.requests.retain(|(r, ..)| open.contains(r.as_str()));
            for (rid, body) in requests {
                if w.requests.iter().any(|(r, x, _)| *r == rid && *x == body) {
                    continue;
                }
                w.seq += 1;
                w.requests.retain(|(r, ..)| *r != rid);
                w.closed.retain(|(r, ..)| *r != rid);
                w.requests.push((rid.clone(), body.clone(), w.seq));
                out.push(item_event(id, format!("r{rid}"), w.seq, None, body));
            }
        }
        // Turns' changed files, new or changed (after the items they follow, so a turn end
        // reaches the phone before its files do): the turns that just ended, or all of them
        // when a count came in.
        let recount = std::mem::take(&mut w.recount);
        if recount || moved {
            let first = if recount { w.from } else { floor.max(w.from) };
            let counted = self.sync_changes(id, w, first..len, cx);
            let live = &self.live[id];
            out.extend(counted.into_iter().map(|(end, seq, body)| {
                item_event(
                    id,
                    format!("c{end}"),
                    seq,
                    item_time(&live.items[end]),
                    body,
                )
            }));
        }
        (w.revision, w.streaming, w.cwd) = (revision, streaming, cwd);
        // A card that came down from far up gives every item after it another place, and so
        // another id: one word to read the thread's end again, not each of thousands.
        if out.len() > tr::MAX_CATCH_UP {
            return vec![tr::HostEvent::ManyItems {
                thread_id: id.to_string(),
                seq: w.seq,
            }];
        }
        out
    }

    /// Have the turns ending in `range` counted (off the main thread, for those counted from
    /// git), and record (and return, by turn end, with their seq) the counts that are in and
    /// changed.
    fn sync_changes(
        &mut self,
        id: &str,
        w: &mut Watched,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<(usize, u64, tr::ItemBody)> {
        let Some(live) = self.live.get(id) else {
            return vec![];
        };
        let range = range.start..range.end.min(live.items.len());
        let ends: Vec<usize> = range
            .filter(|ix| matches!(live.items[*ix], Item::TurnEnd { .. }))
            .collect();
        for &end in &ends {
            self.load_turn_changes(id, end, cx);
        }
        let mut out = vec![];
        for end in ends {
            if self.turn_changes_waiting(id, end) {
                w.recount = true;
            }
            let Some(body) = turn_changes(self, id, end) else {
                continue;
            };
            let h = hash(&body);
            if w.changes.get(&end).and_then(|s| s.hash) == Some(h) {
                continue;
            }
            w.seq += 1;
            w.changes.insert(
                end,
                Sent {
                    seq: w.seq,
                    hash: Some(h),
                },
            );
            out.push((end, w.seq, body));
        }
        out
    }

    /// Phones may hold `id`'s items from `start` on: they're followed from there (their turns'
    /// changed files too). What it converted on the way, to be sent now.
    fn send_from(
        &mut self,
        id: &str,
        w: &mut Watched,
        start: usize,
        cx: &mut Context<Self>,
    ) -> Converted {
        let mut out = Converted::default();
        if start >= w.from {
            return out;
        }
        let cwd = self.thread(id).and_then(|t| t.cwd.clone());
        let probe = self.thread(id).and_then(|t| self.verify_probe(t));
        let Some(live) = self.live.get(id) else {
            return out;
        };
        let old = w.from.min(live.items.len()).min(w.items.len());
        for ix in start..old {
            let body = item_body(self, id, live, cwd.as_deref(), probe.as_ref(), ix);
            w.items[ix].hash = Some(hash(&body));
            out.items.insert(ix, body);
        }
        w.from = start;
        // What's counted now goes out with them; what comes in later, on a tick.
        out.changes = self
            .sync_changes(id, w, start..old, cx)
            .into_iter()
            .map(|(end, _, body)| (end, body))
            .collect();
        out
    }

    /// The reply to a phone's `subscribe`: what changed since `after_seq` when that can be told,
    /// else the last `limit` items (all of them without one), with what follows them, and every
    /// open request. Where more changed than is told one by one (`tr::MAX_CATCH_UP`), its end too.
    /// From then on the thread is followed every tick.
    pub fn remote_transcript(
        &mut self,
        id: &str,
        after_seq: Option<u64>,
        limit: Option<u32>,
        cx: &mut Context<Self>,
    ) -> tr::Transcript {
        let Some(remote) = self.remote.as_mut() else {
            return tr::Transcript::default();
        };
        // A phone opening the thread again carries on where it left off.
        let known = remote
            .watched
            .remove(id)
            .or_else(|| remote.dormant.remove(id));
        let mut w = match known {
            Some(mut w) => {
                let events = self.sync_watched(id, &mut w, cx);
                if let Some(remote) = self.remote.as_ref() {
                    for event in events {
                        remote.handle.push(event);
                    }
                }
                w
            }
            None => {
                let cwd = self.thread(id).and_then(|t| t.cwd.clone());
                let cards = request_cards(self, id);
                let Some(live) = self.live.get_mut(id) else {
                    return tr::Transcript::default();
                };
                let _ = live.items.take_edited_from();
                let mut w = Watched::fresh(live.items.len());
                (w.revision, w.streaming, w.cwd) = (live.revision, live.streaming, cwd);
                for (rid, body) in cards {
                    w.seq += 1;
                    w.requests.push((rid, body, w.seq));
                }
                w
            }
        };
        let len = w.items.len();
        let served = after_seq.filter(|a| w.base <= *a && *a <= w.seq);
        let delta = served.filter(|after| {
            let followed = &w.items[w.from.min(len)..];
            followed.iter().filter(|s| s.seq > *after).count() <= tr::MAX_CATCH_UP
        });
        let too_many = served.is_some() && delta.is_none();
        let limit = limit.or(too_many.then_some(tr::MAX_PAGE));
        let start = limit.map_or(0, |l| len.saturating_sub(l as usize));
        let mut converted = self.send_from(id, &mut w, start, cx);
        let newer = |seq: u64| delta.is_none_or(|after| seq > after);
        let first = if delta.is_some() { w.from } else { start };
        let mut items = vec![];
        if let Some(live) = self.live.get(id) {
            let cwd = self.thread(id).and_then(|t| t.cwd.clone());
            let probe = self.thread(id).and_then(|t| self.verify_probe(t));
            for ix in first..len.min(live.items.len()) {
                let at = item_time(&live.items[ix]);
                if newer(w.items[ix].seq) {
                    let body = converted.items.remove(&ix).unwrap_or_else(|| {
                        item_body(self, id, live, cwd.as_deref(), probe.as_ref(), ix)
                    });
                    items.push(tr::Item {
                        id: format!("i{ix}"),
                        seq: w.items[ix].seq,
                        at,
                        body,
                    });
                }
                if let Some(c) = w.changes.get(&ix).filter(|c| newer(c.seq))
                    && let Some(body) = converted
                        .changes
                        .remove(&ix)
                        .or_else(|| turn_changes(self, id, ix))
                {
                    items.push(tr::Item {
                        id: format!("c{ix}"),
                        seq: c.seq,
                        at,
                        body,
                    });
                }
            }
        }
        for (rid, body, seq) in &w.requests {
            if newer(*seq) {
                items.push(tr::Item {
                    id: format!("r{rid}"),
                    seq: *seq,
                    at: None,
                    body: body.clone(),
                });
            }
        }
        // Requests answered from a device, where they were asked. One reading the thread whole
        // gets those of the items it gets; one catching up, those it hasn't heard of.
        let told = self.told_in(id, first..len);
        if let Some(remote) = self.remote.as_mut() {
            for t in remote.told.get_mut(id).into_iter().flatten() {
                // Asked and answered while no phone followed the thread: news to all of them that
                // hold what's around it.
                if !std::mem::replace(&mut t.noted, true)
                    && !w.closed.iter().any(|(r, ..)| *r == t.rid)
                    && told.iter().any(|(_, r, _)| *r == t.rid)
                {
                    w.seq += 1;
                    w.closed.push((t.rid.clone(), t.card.clone(), w.seq));
                }
            }
        }
        let open = |rid: &str| w.requests.iter().any(|(r, ..)| r == rid);
        let closed_at = |rid: &str| w.closed.iter().find(|(r, ..)| r == rid).map(|c| c.2);
        let told: Vec<(usize, tr::Item)> = told
            .into_iter()
            .filter(|(_, rid, _)| !open(rid))
            .filter(|(_, rid, _)| delta.is_none() || closed_at(rid).is_some_and(newer))
            .map(|(after, rid, body)| {
                let item = tr::Item {
                    id: format!("r{rid}"),
                    seq: closed_at(&rid).unwrap_or(w.base),
                    at: None,
                    body,
                };
                (after, item)
            })
            .collect();
        // Requests closed otherwise since the phone last heard (answered on the Mac, or the turn
        // ended), as resolved cards: they aren't among the open ones above, and their pushes
        // (while the phone was away, or just now while it subscribed, numbered at or before this
        // reply's seq) never reached it, so it went on showing them as waiting. A phone reading
        // the thread whole (no delta) holds no card from before to close.
        if delta.is_some() {
            for (rid, body, seq) in &w.closed {
                let id = format!("r{rid}");
                if newer(*seq) && !told.iter().any(|(_, i)| i.id == id) {
                    items.push(tr::Item {
                        id,
                        seq: *seq,
                        at: None,
                        body: body.clone(),
                    });
                }
            }
        }
        thread_truth::place(&mut items, told);
        let out = tr::Transcript {
            seq: w.seq,
            items,
            // Past what the phone has seen, where it's sent the end whole instead.
            base: if too_many { w.seq } else { w.base },
            more: delta.is_none() && start > 0,
        };
        if let Some(remote) = self.remote.as_mut() {
            remote.watched.insert(id.to_string(), w);
        }
        // Someone looks at its cards there now.
        self.pr_came_back(id, cx);
        out
    }

    /// The reply to `transcript_before`: up to `limit` items just before item `before` (`i…`,
    /// or a turn's `c…`, which follows its turn end), with their turns' changed files.
    pub fn remote_transcript_before(
        &mut self,
        id: &str,
        before: &str,
        limit: u32,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::TranscriptPage> {
        let len = self.live.get(id).map_or(0, |l| l.items.len());
        let index = |n: &str| n.parse::<usize>().ok().filter(|n| *n < len);
        let end = match before.split_at_checked(1) {
            Some(("i", n)) => index(n),
            Some(("c", n)) => index(n).map(|n| n + 1),
            _ => None,
        };
        let Some(end) = end else {
            return Err(tr::HostError::not_found("No such item"));
        };
        let start = end.saturating_sub(limit.min(tr::MAX_PAGE) as usize);
        let mut w = self.remote.as_mut().and_then(|r| r.watched.remove(id));
        let mut converted = Converted::default();
        if let Some(w) = w.as_mut() {
            let events = self.sync_watched(id, w, cx);
            if let Some(remote) = self.remote.as_ref() {
                for event in events {
                    remote.handle.push(event);
                }
            }
            converted = self.send_from(id, w, start, cx);
        }
        let mut items = vec![];
        if let Some(live) = self.live.get(id) {
            let cwd = self.thread(id).and_then(|t| t.cwd.clone());
            let probe = self.thread(id).and_then(|t| self.verify_probe(t));
            // A thread no phone follows (it wasn't subscribed to) pages with no seqs.
            let seq = |ix: usize| {
                w.as_ref()
                    .and_then(|w| w.items.get(ix))
                    .map_or(0, |s| s.seq)
            };
            for ix in start..end.min(live.items.len()) {
                let at = item_time(&live.items[ix]);
                let body = converted.items.remove(&ix).unwrap_or_else(|| {
                    item_body(self, id, live, cwd.as_deref(), probe.as_ref(), ix)
                });
                items.push(tr::Item {
                    id: format!("i{ix}"),
                    seq: seq(ix),
                    at,
                    body,
                });
                // A turn's changed files follow its end (not the files asked to come before).
                if !matches!(live.items[ix], Item::TurnEnd { .. })
                    || (ix + 1 == end && before.starts_with('c'))
                {
                    continue;
                }
                if let Some(body) = converted
                    .changes
                    .remove(&ix)
                    .or_else(|| turn_changes(self, id, ix))
                {
                    let seq = w
                        .as_ref()
                        .and_then(|w| w.changes.get(&ix))
                        .map_or(0, |c| c.seq);
                    items.push(tr::Item {
                        id: format!("c{ix}"),
                        seq,
                        at,
                        body,
                    });
                }
            }
        }
        // And how the requests asked among them were answered from a device.
        let told = self
            .told_in(id, start..end)
            .into_iter()
            .filter(|(_, rid, _)| {
                !w.as_ref()
                    .is_some_and(|w| w.requests.iter().any(|(r, ..)| r == rid))
            })
            .map(|(after, rid, body)| {
                let seq = w.as_ref().and_then(|w| w.items.get(after));
                let item = tr::Item {
                    id: format!("r{rid}"),
                    seq: seq.map_or(0, |s| s.seq),
                    at: None,
                    body,
                };
                (after, item)
            })
            .collect();
        thread_truth::place(&mut items, told);
        if let (Some(w), Some(remote)) = (w, self.remote.as_mut()) {
            remote.watched.insert(id.to_string(), w);
        }
        Ok(tr::TranscriptPage {
            items,
            more: start > 0,
        })
    }

    /// Send phones what changed since the last tick: thread rows, and the transcripts they
    /// follow (only what can have changed in them), and what a snapshot alone carries.
    pub fn push_remote_changes(&mut self, cx: &mut Context<Self>) {
        self.push_remote(true, cx);
    }

    /// `push_remote_changes`, with `choices` (`CHOICES_EVERY`) or without.
    pub fn push_remote(&mut self, choices: bool, cx: &mut Context<Self>) {
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        if remote.connected.is_empty() {
            return;
        }
        let now = now_ms();
        // Every thread's row, when something of them can have changed (or it's been a while, or
        // phones have other transcripts open, which the unlisted rows go by).
        let open = remote.watched.keys().map(hash).fold(0, u64::wrapping_add);
        let key = (self.threads_gen, open, now / ROWS_AT_LEAST_MS);
        let all = remote.rows_key != Some(key) || remote.rows_marks.len() != self.live.len();
        let rows: Option<Vec<tr::ThreadSummary>> = all.then(|| {
            self.remote_threads()
                .into_iter()
                .map(|t| self.remote_summary(t, now))
                .collect()
        });
        if !all {
            self.push_moved_rows(now);
        }
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let unlisted = rows.as_ref().map(|rows| {
            (
                self.remote_unlisted(rows, now),
                self.threads
                    .iter()
                    .map(|t| t.id.clone())
                    .collect::<HashSet<_>>(),
            )
        });
        // Projects, agents and their models, Full access: only a snapshot carries them, so a new
        // one goes when they change (agents found or signed in after a phone connected, models
        // fetched, a project added, Full access unlocked).
        // And the newest Trek this Mac knows of, which phones offer to update to, and how the
        // Mac looks (its theme and art), which phones that match it follow.
        let snapshot = choices
            .then(|| {
                let (projects, agents, full_access) = self.remote_choices();
                let release = Some(phone_update::release(&self.updater));
                let look = Some(self.remote_look(cx));
                let power = self.power.and_then(crate::power::Power::told);
                let key = hash(&(&projects, &agents, full_access, &release, &look, &power));
                (remote.snapshot_key != Some(key)).then(|| {
                    let threads: Vec<tr::ThreadSummary> = self
                        .remote_threads()
                        .into_iter()
                        .map(|t| self.remote_summary(t, now))
                        .collect();
                    let unlisted = self.remote_unlisted(&threads, now);
                    let snapshot = tr::Snapshot {
                        threads,
                        projects,
                        agents,
                        full_access,
                        unlisted,
                        release,
                        look,
                        power,
                    };
                    (key, snapshot)
                })
            })
            .flatten();
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        if let Some((key, snapshot)) = snapshot {
            remote.snapshot_key = Some(key);
            #[cfg(any(test, feature = "test-support"))]
            tests::SNAPSHOTS_PUSHED.with(|n| n.set(n.get() + 1));
            remote.handle.push(tr::HostEvent::Snapshot(snapshot));
        }
        if let Some(rows) = rows {
            remote.rows_key = Some(key);
            remote.rows_marks = self
                .live
                .iter()
                .map(|(id, l)| (id.clone(), row_mark(l)))
                .collect();
            let ids: HashSet<&str> = rows.iter().map(|r| r.id.as_str()).collect();
            let gone: Vec<String> = remote
                .sent
                .keys()
                .filter(|id| !ids.contains(id.as_str()))
                .cloned()
                .collect();
            for id in gone {
                remote.sent.remove(&id);
                // Still open on a phone, it's followed on as an unlisted row.
                if !unlisted
                    .as_ref()
                    .is_some_and(|(u, _)| u.iter().any(|r| r.id == id))
                {
                    remote.watched.remove(&id);
                    remote.dormant.remove(&id);
                    remote.told.remove(&id);
                }
                remote.handle.push(tr::HostEvent::ThreadRemoved(id));
            }
            for row in rows {
                remote.send_row(row);
            }
        }
        if let Some((unlisted, existing)) = unlisted {
            sub_agents::send_unlisted(remote, unlisted, &existing);
        }
        // Open transcripts.
        let watched: Vec<String> = remote.watched.keys().cloned().collect();
        for id in watched {
            let Some(mut w) = self.remote.as_mut().and_then(|r| r.watched.remove(&id)) else {
                continue;
            };
            let events = self.sync_watched(&id, &mut w, cx);
            let Some(remote) = self.remote.as_mut() else {
                return;
            };
            for event in events {
                #[cfg(any(test, feature = "test-support"))]
                tests::EVENTS_PUSHED.with(|e| e.borrow_mut().push(event.clone()));
                remote.handle.push(event);
            }
            remote.watched.insert(id, w);
        }
    }

    /// This Mac's addresses are now `addresses`: tell phones (the routes in the next `welcome`
    /// and pairing code), Bonjour and the reach policy, without stopping the server.
    pub fn remote_addresses_changed(&mut self, addresses: Addresses, cx: &mut Context<Self>) {
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        if (remote.addresses.lan, remote.addresses.tailscale)
            == (addresses.lan, addresses.tailscale)
        {
            // What Tailscale says of the tailnet (its phones online), for Settings alone.
            if remote.addresses != addresses {
                remote.addresses = addresses;
                cx.notify();
            }
            return;
        }
        let reach = remote.started_with.1;
        // What it listens on, not the setting: the same but for tests' servers on port 0.
        let port = remote.handle.local_addr().port();
        // "Tailscale" with Tailscale gone: phones keep the tailnet address they have, which
        // answers again when it's back (it rarely changes).
        let routes =
            remote_routes(&addresses, reach, port).unwrap_or_else(|_| remote.routes.clone());
        tracing::info!(
            "phone server: this machine's addresses are now Wi-Fi {:?}, Tailscale {:?} (were {:?}, {:?}); phones are told {routes:?} (were {:?}); still listening on {:?}",
            addresses.lan,
            addresses.tailscale,
            remote.addresses.lan,
            remote.addresses.tailscale,
            remote.routes,
            remote.handle.listening()
        );
        remote
            .policy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tailscale = addresses.tailscale;
        let routes_changed = routes != remote.routes;
        if routes_changed {
            remote.advertise = routes.first().cloned().unwrap_or_default();
            remote
                .handle
                .set_routes(Some(remote.advertise.clone()), routes.clone());
            remote.routes = routes;
        }
        // Announced again under the new address (or for the first time, or no more).
        let lan_changed = addresses.lan != remote.addresses.lan;
        let announce = announced(&addresses, reach);
        if lan_changed || announce != remote.advert.is_some() {
            remote.advert = None;
            if let Some((name, id)) = remote.announce.as_ref().filter(|_| announce) {
                remote.advert = bonjour::Advert::new(name, id, port);
            }
        }
        remote.addresses = addresses;
        // A pairing code on screen points at the old address: one that points at the new.
        if routes_changed && remote.offer.is_some() {
            self.offer_pairing(cx);
        }
        cx.notify();
    }

    /// The phone link as it stands, for Settings › Phone: where the server listens, what phones
    /// are told to dial, the name Bonjour announces, which connections it takes, and the last
    /// phone that connected (when, and on which of this Mac's addresses). `None` while the
    /// server isn't running.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))] // for Settings › Phone, which is yet to show it
    pub fn phone_link(&self) -> Option<link::PhoneLink> {
        let remote = self.remote.as_ref()?;
        let policy = remote.policy();
        let last_connection = remote
            .handle
            .last_connection()
            .map(|c| link::LastConnection {
                device_name: remote
                    .devices
                    .iter()
                    .find(|d| d.device_id == c.device_id)
                    .map(|d| d.name.clone()),
                device_id: c.device_id,
                at: c.at,
                route: c.local.to_string(),
                via: link::via(c.peer.ip(), c.local.ip(), policy.tailscale),
            });
        Some(link::PhoneLink {
            listening: remote.handle.listening(),
            routes: remote.routes.clone(),
            advertised_name: remote
                .advert
                .as_ref()
                .and(remote.announce.as_ref())
                .map(|(name, _)| name.clone()),
            policy,
            last_connection,
        })
    }

    pub fn remote_notice(&mut self, notice: tr::ServerNotice, cx: &mut Context<Self>) {
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        if let tr::ServerNotice::InUse { device_id } = &notice {
            return self.device_uses(device_id, cx);
        }
        remote.read_devices();
        match notice {
            tr::ServerNotice::InUse { .. } => {}
            tr::ServerNotice::Paired { name, .. } => {
                remote.offer = None;
                cx.emit(WorkspaceEvent::Toast {
                    message: format!("{name} is paired with Trek"),
                    undo: None,
                });
            }
            tr::ServerNotice::Connected { device_id } => {
                (remote.wake).device(&device_id, true, std::time::Instant::now());
                remote.connected.insert(device_id);
            }
            tr::ServerNotice::Disconnected { device_id } => {
                (remote.wake).device(&device_id, false, std::time::Instant::now());
                remote.connected.remove(&device_id);
            }
            tr::ServerNotice::PushChanged { device_id, on } => {
                let name = remote
                    .devices
                    .iter()
                    .find(|d| d.device_id == device_id)
                    .map_or_else(|| "Your phone".to_string(), |d| d.name.clone());
                // Asked for on the phone itself: phone notifications are wanted.
                if on && !self.settings.mobile.push {
                    self.settings.mobile.push = true;
                    self.save_settings(cx);
                }
                cx.emit(WorkspaceEvent::Toast {
                    message: if on {
                        format!("{name} will get notifications when a thread needs you")
                    } else {
                        format!("{name} won't get notifications any more")
                    },
                    undo: None,
                });
            }
        }
        cx.notify();
    }
}

/// Items and turns' changed files converted for the phone, by index.
#[derive(Default)]
struct Converted {
    items: HashMap<usize, tr::ItemBody>,
    changes: HashMap<usize, tr::ItemBody>,
}

const MAX_PHONE_ITEM_TEXT: usize = (2 << 20) - (16 << 10);

fn clip_text(text: &str) -> String {
    clip_text_to(text, MAX_PHONE_ITEM_TEXT)
}

/// A notice or an error with the message it came from, which another Trek shows in its own
/// language, when both fit: else its text alone, cut to fit.
fn clip_said(said: &Said) -> Said {
    match serde_json::to_vec(said) {
        Ok(json) if json.len() <= MAX_PHONE_ITEM_TEXT => said.clone(),
        _ => clip_text(said).into(),
    }
}

/// Keep a string within its JSON budget: escaping quotes, slashes and control characters counts.
fn clip_text_to(text: &str, limit: usize) -> String {
    let encoded = |c: char| match c {
        '"' | '\\' | '\u{8}' | '\t' | '\n' | '\u{c}' | '\r' => 2,
        '\0'..='\u{1f}' => 6,
        _ => c.len_utf8(),
    };
    let encoded_len = |value: &str| value.chars().map(&encoded).sum::<usize>();
    if encoded_len(text) + 2 <= limit {
        return text.to_string();
    }
    let mut omitted = text.len();
    loop {
        let marker = format!("\n\n[{omitted} bytes omitted]\n\n");
        let available = limit.saturating_sub(encoded_len(&marker) + 2);
        let (mut used, mut head) = (0, 0);
        for (at, c) in text.char_indices() {
            let len = encoded(c);
            if used + len > available / 2 {
                break;
            }
            used += len;
            head = at + c.len_utf8();
        }
        let mut tail = text.len();
        for (at, c) in text.char_indices().rev() {
            let len = encoded(c);
            if used + len > available || at < head {
                break;
            }
            used += len;
            tail = at;
        }
        let actual = tail - head;
        if actual == omitted {
            return format!("{}{}{}", &text[..head], marker, &text[tail..]);
        }
        omitted = actual;
    }
}

/// Item `ix` of `live` as the phone shows it (`cwd`: its thread's folder).
fn item_body(
    ws: &Workspace,
    thread: &str,
    live: &LiveThread,
    cwd: Option<&std::path::Path>,
    probe: Option<&trek_core::verification::Probe>,
    ix: usize,
) -> tr::ItemBody {
    match &live.items[ix] {
        Item::User {
            text,
            images,
            aside,
            ..
        } => {
            let peer = trek_core::queue::said_by_peer(text);
            // Only the user attaches one by naming it (`thread_view::said`).
            let own = peer.is_none() && trek_core::bots::muse_control::said_by_muse(text).is_none();
            tr::ItemBody::User {
                text: clip_text(&match peer {
                    Some(peer) => format!(
                        "{}:\n\n{}",
                        t!("composer-queued-from", name = peer.thread),
                        peer.words
                    ),
                    None => trek_core::bots::muse_control::to_compose(text),
                }),
                images: images.len() as u32,
                aside: *aside,
                // What the Mac plays under the message (`video::AttachedVideos`).
                videos: if own && text.contains('@') {
                    trek_core::media::mentioned_videos(text, cwd)
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect()
                } else {
                    vec![]
                },
                // Where they are here: another Trek that sent them shows its own copies.
                image_paths: images.clone(),
                from: peer.map(|p| p.thread.to_string()),
            }
        }
        Item::Assistant { text } => tr::ItemBody::Assistant {
            text: clip_text(text),
            streaming: live.streaming == Some(ix),
        },
        Item::Reasoning { text } => tr::ItemBody::Reasoning {
            text: clip_text(text),
        },
        // A link to another thread (`trek_core::lineage`): a row that opens it, as on the Mac.
        Item::Tool { id, detail, .. } if trek_core::lineage::of_row(id).is_some() => {
            thread_link(ws, id, detail)
        }
        // A run GitHub hasn't named yet shows nowhere. It keeps its place, as ids are positions: a
        // list of no changed files, which the phone apps draw nothing for and don't count as a
        // step (an empty thought reads "Thought once"). Steps around it fold into two rows, as
        // they do around its card.
        Item::Tool { id, detail, .. } if crate::pr_card::nameless_row(id, detail) => {
            tr::ItemBody::Changes {
                files: vec![],
                added: 0,
                removed: 0,
            }
        }
        // A PR, run or release card (`pr_card`): the card itself, or its one-line form when its
        // JSON doesn't read.
        Item::Tool { id, detail, .. } if crate::pr_card::of_row(id).is_some() => {
            match (crate::pr_card::of_row(id), crate::pr_card::read(id, detail)) {
                (Some(key), Some(card)) => tr::ItemBody::Card {
                    card: cards::remote_card(key, &card),
                },
                _ => tr::ItemBody::Notice {
                    text: clip_text(&crate::pr_card::summary(detail)).into(),
                    paper: None,
                },
            }
        }
        // What a turn made in Paper (`paper_card`): its one line, and what the card shows, whose
        // pictures are asked for with `media`.
        Item::Tool { id, detail, .. } if crate::paper_card::of_row(id).is_some() => {
            let card = crate::paper_card::read(id, detail);
            tr::ItemBody::Notice {
                text: clip_text(
                    &card
                        .as_ref()
                        .map(crate::paper_card::summary)
                        .unwrap_or_else(|| "Worked in Paper".to_string()),
                )
                .into(),
                paper: card.as_ref().map(cards::paper_shown),
            }
        }
        Item::Tool {
            id: call,
            title,
            detail,
            output,
            status,
        } => {
            let op = crate::activity::op(title, detail, cwd);
            let lines = live.lines.get(call).copied();
            // What a finished `watch_video` call saw, as the Mac shows it under the row.
            let watch = (trek_core::media::is_watch_call(title) && *status == ToolStatus::Done)
                .then(|| media::watch_of(output))
                .flatten()
                .map(|w| media::remote_watch(&w));
            let (status, interrupted) = thread_truth::status(*status);
            let (output, output_len) = thread_truth::output(output);
            tr::ItemBody::Tool {
                call_id: call.clone(),
                tool: tr::ToolKind::from_title(title),
                title: clip_text_to(if op.verb.is_empty() { title } else { &op.verb }, 64 << 10),
                detail: clip_text_to(
                    // A row that says what it did in words has no more to show than `op` made
                    // of it, which for a call without arguments is nothing.
                    if op.text.is_empty() && !crate::activity::labelled(title) {
                        detail
                    } else {
                        &op.text
                    },
                    256 << 10,
                ),
                status,
                output,
                added: lines.map(|l| l.0),
                removed: lines.map(|l| l.1),
                watch,
                sub_agent: sub_agent_view::link(ws, thread, live, &live.items[ix]),
                interrupted,
                output_len,
            }
        }
        Item::TurnEnd { took_secs, .. } => tr::ItemBody::TurnEnd {
            took_secs: *took_secs,
            verified: thread_parity::verified(&live.items, ix, probe),
        },
        Item::Notice { text } => tr::ItemBody::Notice {
            text: clip_said(text),
            paper: None,
        },
        Item::Error { text } => tr::ItemBody::Error {
            text: clip_said(text),
        },
        Item::Limit {
            text, resets_at, ..
        } => tr::ItemBody::Limit {
            text: clip_text(text),
            resets_at: *resets_at,
        },
        Item::Handoff {
            from,
            to,
            from_name,
            to_name,
            ..
        } => tr::ItemBody::Handoff {
            from: from_name
                .clone()
                .unwrap_or_else(|| AgentId::from_key(from).display_name()),
            to: to_name
                .clone()
                .unwrap_or_else(|| AgentId::from_key(to).display_name()),
            from_agent: Some(agent_ref(&AgentId::from_key(from))),
            to_agent: Some(agent_ref(&AgentId::from_key(to))),
        },
    }
}

/// The lineage row `row_id` (titled `detail` when it was made) as the phone's row for it: the
/// other thread as it is now, while it's in Trek, and how it's doing when this thread started it
/// or handed over to it.
fn thread_link(ws: &Workspace, row_id: &str, detail: &str) -> tr::ItemBody {
    use trek_core::lineage::Link;
    let Some(row) = LineageRow::read(ws, row_id, detail) else {
        return tr::ItemBody::Notice {
            text: clip_text(detail).into(),
            paper: None,
        };
    };
    tr::ItemBody::ThreadLink {
        link: match row.link {
            Link::Started => tr::ThreadLinkKind::Started,
            Link::ContinuedIn => tr::ThreadLinkKind::ContinuedIn,
            Link::StartedBy => tr::ThreadLinkKind::StartedBy,
            Link::ContinuedFrom => tr::ThreadLinkKind::ContinuedFrom,
        },
        thread_id: row.thread,
        title: clip_text_to(&row.title, 1 << 10),
        agent: row.agent.as_ref().map(agent_ref),
        state: row.state.map(|s| match s {
            ThreadState::Working => tr::LinkedThreadState::Working,
            ThreadState::NeedsApproval => tr::LinkedThreadState::NeedsApproval,
            ThreadState::Paused => tr::LinkedThreadState::Paused,
            // Said beside it (`interrupted`): a phone or a Trek from before knows no such state.
            ThreadState::Finished | ThreadState::Interrupted => tr::LinkedThreadState::Finished,
            ThreadState::Failed => tr::LinkedThreadState::Failed,
        }),
        interrupted: row.state == Some(ThreadState::Interrupted),
        open: row.open,
    }
}

/// What the phone says about a secret's card: its name, and where to answer it. English alone, as
/// `server_elsewhere` is: `secret_closed`, `server_closed` and `machines` read them by their words.
fn secret_elsewhere(name: &str) -> String {
    format!(
        "Needs {name}. Enter it on {}.",
        crate::words::words().this_computer
    )
}

/// What the phone's row for a secret's card says once it's closed: it was given or declined on
/// the computer, and either way nothing waits any more.
fn secret_closed(text: &str) -> Option<String> {
    let rest = text.strip_prefix("Needs ")?;
    let name = rest.strip_suffix(&format!(
        ". Enter it on {}.",
        crate::words::words().this_computer
    ))?;
    Some(format!(
        "Asked for {name} on {}.",
        crate::words::words().this_computer
    ))
}

/// The most of a server's question a row carries.
const MAX_SERVER_FORM: usize = 48 << 10;

/// What an app that can't show a server's question says of it: who asks, and where to answer.
fn server_elsewhere(form: &trek_core::server_form::ServerForm) -> String {
    let (title, here) = (form.title(), crate::words::words().this_computer);
    format!("{title}. Answer it on {here}.")
}

/// What that row says once the question is closed.
fn server_closed(text: &str) -> Option<String> {
    let here = crate::words::words().this_computer;
    let title = text.strip_suffix(&format!(". Answer it on {here}."))?;
    let (from, tool) = title.rsplit_once(" asks before ")?;
    Some(format!("{from} asked before {tool} on {here}."))
}

/// What card `p` says on a phone: its detail, and what a yes for longer gives a bot, which the
/// computer's card says beside its buttons.
pub fn detail_for_phone(p: &crate::workspace::PendingPermission) -> String {
    let longer = crate::workspace::secret_use::card_info(&p.request_id).and_then(|i| i.longer);
    match longer {
        Some(words) => format!("{}\n\n{words}", p.detail),
        None => p.detail.to_string(),
    }
}

/// The requests open in thread `id`, as cards, by request id.
fn request_cards(ws: &Workspace, id: &str) -> Vec<(String, tr::ItemBody)> {
    let Some(live) = ws.live.get(id) else {
        return vec![];
    };
    live.permissions
        .iter()
        .map(|p| {
            let asked_by = ws.rule_asking(id, &p.request_id);
            let body = match &p.prompt {
                None => tr::ItemBody::Approval {
                    request_id: p.request_id.clone(),
                    // Drawn as the Mac's card draws them: nothing in them reads as something else.
                    title: clip_text_to(&trek_core::approval_text::shown(&p.title), 64 << 10),
                    detail: clip_text_to(
                        &trek_core::approval_text::shown(&detail_for_phone(p)),
                        MAX_PHONE_ITEM_TEXT - (64 << 10),
                    ),
                    state: tr::ApprovalState::Pending,
                    // No "Allow for session" on the phone for what's asked about every time.
                    asked_by: asked_by.as_ref().map(|r| clip_text_to(r.what(), 1 << 10)),
                    asked_by_trek: matches!(asked_by, Some(EveryTime::Trek(_))),
                    session_label: crate::workspace::muse_control::offers_hour(&p.request_id).then(
                        || crate::workspace::muse_control::more_label(&p.request_id).to_string(),
                    ),
                    // "Always allow…": the rule it would add (`rules.rs`).
                    always_allow: rules::always_allow_draft(ws, id, p),
                    about: catch_up::about(ws, id, p),
                },
                Some(trek_agents::Prompt::Questions(qs)) => tr::ItemBody::Question {
                    request_id: p.request_id.clone(),
                    questions: phone_questions(qs),
                    state: tr::QuestionState::Pending,
                    answers: None,
                },
                Some(trek_agents::Prompt::Plan(markdown)) => tr::ItemBody::Plan {
                    request_id: p.request_id.clone(),
                    markdown: clip_text(markdown),
                    state: tr::PlanState::Pending,
                },
                // Nothing to answer here: a secret is typed on the computer, into its own card.
                Some(trek_agents::Prompt::Secret { name, .. }) => tr::ItemBody::Notice {
                    text: secret_elsewhere(name).into(),
                    paper: None,
                },
                // Its card comes from the thread's row (`ThreadSummary::server`).
                Some(trek_agents::Prompt::Server(form)) => tr::ItemBody::Notice {
                    text: server_elsewhere(form).into(),
                    paper: None,
                },
            };
            (p.request_id.clone(), body)
        })
        .collect()
}

fn phone_questions(questions: &[trek_agents::Question]) -> Vec<tr::Question> {
    let fields = questions
        .iter()
        .map(|q| 2 + q.options.len() * 2)
        .sum::<usize>()
        .max(1);
    // A resolved card also carries its answers; leave half of the body's budget for them.
    let each = (MAX_PHONE_ITEM_TEXT / 2) / fields;
    questions
        .iter()
        .map(|q| tr::Question {
            header: clip_text_to(&q.header, each),
            question: clip_text_to(&q.question, each),
            options: q
                .options
                .iter()
                .map(|(label, description)| tr::QuestionOption {
                    label: clip_text_to(label, each),
                    description: clip_text_to(description, each),
                })
                .collect(),
            multi: q.multi,
            secret: q.secret,
        })
        .collect()
}

fn phone_answers(answers: Vec<tr::QA>) -> Vec<tr::QA> {
    let each = (MAX_PHONE_ITEM_TEXT / 2) / (answers.len() * 2).max(1);
    answers
        .into_iter()
        .map(|qa| tr::QA {
            question: clip_text_to(&qa.question, each),
            answer: clip_text_to(&qa.answer, each),
        })
        .collect()
}

/// Questions and option labels are identities in the phone's answer. Put clipped ones back
/// before the workspace records secrets or hands the answer to the agent.
fn restore_phone_answers(answers: &mut [tr::QA], questions: &[trek_agents::Question]) {
    let shown = phone_questions(questions);
    for (answer_ix, answer) in answers.iter_mut().enumerate() {
        let question_ix = shown
            .get(answer_ix)
            .filter(|q| q.question == answer.question)
            .map(|_| answer_ix)
            .or_else(|| shown.iter().position(|q| q.question == answer.question));
        let Some(question_ix) = question_ix else {
            continue;
        };
        let (shown, original) = (&shown[question_ix], &questions[question_ix]);
        let restore = |part: &str| {
            shown
                .options
                .iter()
                .position(|o| o.label == part)
                .and_then(|ix| original.options.get(ix))
                .map(|o| o.0.as_str())
        };
        if let Some(label) = restore(&answer.answer) {
            answer.answer = label.to_string();
        } else {
            let parts: Vec<&str> = answer.answer.split(", ").collect();
            if let Some(labels) = parts
                .iter()
                .map(|part| restore(part))
                .collect::<Option<Vec<_>>>()
            {
                answer.answer = labels.join(", ");
            }
        }
        answer.question = original.question.clone();
    }
}

/// An approval in a few plain words, as a sentence of its own: "Run cargo test?".
fn asking_words(title: &str, detail: &str) -> String {
    let words = trek_core::approval_text::shown(&crate::workspace::attention::approval_words(
        title, detail,
    ));
    let mut chars = words.trim_end_matches('?').chars();
    match chars.next() {
        Some(first) => format!("{}{}?", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// An item upsert for the phones following thread `id`.
fn item_event(
    id: &str,
    item_id: String,
    seq: u64,
    at: Option<i64>,
    body: tr::ItemBody,
) -> tr::HostEvent {
    tr::HostEvent::Item {
        thread_id: id.to_string(),
        item: tr::Item {
            id: item_id,
            seq,
            at,
            body,
        },
    }
}

/// What the turn ending at `turn_end` changed, as a `changes` item, once the Mac has counted it.
fn turn_changes(ws: &Workspace, id: &str, turn_end: usize) -> Option<tr::ItemBody> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(files) =
        tests::TURN_FILES.with(|f| f.borrow().get(&(id.to_string(), turn_end)).cloned())
    {
        return Some(changes_item(files));
    }
    let changes = ws.turn_changes(id, turn_end)?;
    Some(changes_item(
        changes
            .files
            .into_iter()
            .map(|f| {
                let (status, from) = match f.status {
                    trek_core::changes::FileStatus::Added => (tr::FileStatus::Added, None),
                    trek_core::changes::FileStatus::Modified => (tr::FileStatus::Modified, None),
                    trek_core::changes::FileStatus::Deleted => (tr::FileStatus::Deleted, None),
                    trek_core::changes::FileStatus::Renamed { from } => {
                        (tr::FileStatus::Renamed, Some(from))
                    }
                };
                tr::ChangedFile {
                    path: f.path,
                    status,
                    from,
                    added: f.added,
                    removed: f.removed,
                    binary: f.binary,
                }
            })
            .collect(),
    ))
}

/// A `changes` item for `files`, with their totals.
fn changes_item(files: Vec<tr::ChangedFile>) -> tr::ItemBody {
    let (added, removed) = files
        .iter()
        .fold((0, 0), |(a, r), f| (a + f.added, r + f.removed));
    tr::ItemBody::Changes {
        files,
        added,
        removed,
    }
}

/// An agent as phones see it: its key, name and the logo the Mac draws for it.
pub fn agent_ref(agent: &AgentId) -> tr::AgentRef {
    tr::AgentRef {
        key: agent.key(),
        name: agent.display_name(),
        logo: crate::ui::logo_key(agent).map(str::to_string),
        icon: icons::agent_icon(agent),
    }
}

/// An instant as unix ms, the same each time it's asked: worked out from the clock now and the
/// time since (which, like the Mac's own timers, doesn't count the Mac's sleep: a fixed anchor
/// would put every instant after a wake that much too early), rounded to the second so the
/// time it takes to ask doesn't send an unchanged row again every tick.
fn instant_ms(at: std::time::Instant) -> i64 {
    let ago = std::time::Instant::now().saturating_duration_since(at);
    let ms = now_ms() - ago.as_millis() as i64;
    (ms + 500).div_euclid(1000) * 1000
}

/// What a device is shown of an answer typed as a secret.
const MASKED: &str = "••••••";

/// A request answered: its card as last sent, saying how it was answered, or just closed when
/// nobody did (the agent moved on, or the turn ended).
fn resolved(mut body: tr::ItemBody, answer: Option<tr::AnswerResponse>) -> tr::ItemBody {
    match (&mut body, answer) {
        (
            tr::ItemBody::Approval { state, .. },
            Some(tr::AnswerResponse::Approval { decision, .. }),
        ) => {
            *state = match decision {
                tr::Decision::Allow => tr::ApprovalState::Allowed,
                tr::Decision::AllowForSession => tr::ApprovalState::AllowedForSession,
                tr::Decision::Deny => tr::ApprovalState::Denied,
            }
        }
        (
            tr::ItemBody::Question {
                state,
                answers,
                questions,
                ..
            },
            Some(tr::AnswerResponse::Questions { answers: given }),
        ) => {
            *state = tr::QuestionState::Answered;
            let mut given = phone_answers(given);
            // What was typed as a secret goes to no other device.
            for qa in given.iter_mut().filter(|qa| !qa.answer.is_empty()) {
                if questions
                    .iter()
                    .any(|q| q.secret && q.question == qa.question)
                {
                    qa.answer = MASKED.into();
                }
            }
            *answers = Some(given);
        }
        (tr::ItemBody::Plan { state, .. }, Some(tr::AnswerResponse::Plan { approve, .. })) => {
            *state = if approve {
                tr::PlanState::Approved
            } else {
                tr::PlanState::Rejected
            }
        }
        (tr::ItemBody::Approval { state, .. }, _) => *state = tr::ApprovalState::Resolved,
        (tr::ItemBody::Question { state, .. }, _) => *state = tr::QuestionState::Resolved,
        (tr::ItemBody::Plan { state, .. }, _) => *state = tr::PlanState::Resolved,
        // A secret's card (`secret_elsewhere`): it no longer asks for anything.
        (tr::ItemBody::Notice { text, .. }, _) => {
            if let Some(closed) = secret_closed(text).or_else(|| server_closed(text)) {
                *text = closed.into();
            }
        }
        _ => {}
    }
    body
}

/// When each item happened, as far as the transcript says: a message's time, a turn's end.
fn item_time(item: &Item) -> Option<i64> {
    match item {
        Item::User { at, .. } => *at,
        Item::TurnEnd { at, .. } => Some(*at),
        _ => None,
    }
}

/// What a phone would read of `body`, hashed (its JSON, written straight into the hasher).
fn hash(body: &impl serde::Serialize) -> u64 {
    struct Hashing(std::collections::hash_map::DefaultHasher);
    impl std::io::Write for Hashing {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.write(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut h = Hashing(std::collections::hash_map::DefaultHasher::new());
    let _ = serde_json::to_writer(&mut h, body);
    h.0.finish()
}

fn first_line(s: &str) -> String {
    s.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .chars()
        .take(140)
        .collect()
}

/// The access level a phone asked for, if this Mac allows it: Full access only once it's been
/// unlocked in the Mac's settings.
fn hand_holding(
    access: tr::Access,
    settings: &trek_core::settings::Settings,
) -> tr::HostResult<trek_core::HandHolding> {
    Ok(match access {
        tr::Access::Supervised => trek_core::HandHolding::Supervised,
        tr::Access::AutoAcceptEdits => trek_core::HandHolding::AutoAcceptEdits,
        tr::Access::Auto => trek_core::HandHolding::Auto,
        tr::Access::FullAccess if settings.permissions.full_access_unlocked => {
            trek_core::HandHolding::FullAccess
        }
        tr::Access::FullAccess => {
            return Err(tr::HostError::bad_request(format!(
                "Full access is locked on {}: unlock it in Trek's Permissions settings first.",
                crate::words::words().this_computer
            )));
        }
    })
}

static UPLOADS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Photos from the phone, saved with the composer's snapshots for the agent to read.
fn save_uploads(images: &[tr::ImageUpload]) -> tr::HostResult<Vec<PathBuf>> {
    if images.is_empty() {
        return Ok(vec![]);
    }
    // All of them are read before any is kept: one that can't be leaves none behind.
    let read = images
        .iter()
        .map(|img| {
            let (bytes, ext) = img.decode().map_err(|e| {
                tr::HostError::bad_request(format!("That photo couldn't be read: {e}"))
            })?;
            if bytes.len() > 10 << 20 {
                return Err(tr::HostError::bad_request(
                    "That photo is too big (10 MB at most)",
                ));
            }
            Ok((bytes, ext))
        })
        .collect::<tr::HostResult<Vec<_>>>()?;
    let dir = trek_core::paths::data_dir().join("snapshots");
    std::fs::create_dir_all(&dir)
        .map_err(|e| tr::HostError::other(format!("Couldn't keep the photo: {e}")))?;
    let stamp = chrono::Local::now().format("%Y-%m-%d at %H.%M.%S");
    let mut kept = vec![];
    for (i, (bytes, ext)) in read.into_iter().enumerate() {
        // The stamp is to the second, and two sends can land in one.
        let n = UPLOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        kept.push(dir.join(format!("iPhone {stamp} {}-{n}.{ext}", i + 1)));
        if let Err(e) = std::fs::write(&kept[i], bytes) {
            forget_uploads(&kept);
            return Err(tr::HostError::other(format!(
                "Couldn't keep the photo: {e}"
            )));
        }
    }
    Ok(kept)
}

/// The photos of a message that came to nothing.
fn forget_uploads(kept: &[PathBuf]) {
    for photo in kept {
        let _ = std::fs::remove_file(photo);
    }
}

/// One of Trek's own slash commands, which only the Mac runs.
pub fn is_trek_command(text: &str) -> bool {
    let Some(cmd) = text
        .trim_start()
        .strip_prefix('/')
        .and_then(|c| c.split_whitespace().next())
    else {
        return false;
    };
    let cmd = cmd.to_lowercase();
    crate::workspace::BUILTIN_COMMANDS
        .iter()
        .any(|name| name.split_whitespace().next() == Some(cmd.as_str()))
        || matches!(cmd.as_str(), "clear" | "access" | "mode" | "permissions")
}

/// Answer phones' requests on the main thread, as they come.
fn serve_requests(
    ws: WeakEntity<Workspace>,
    requests: async_channel::Receiver<tr::HostRequest>,
    cx: &mut Context<Workspace>,
) -> Task<()> {
    cx.spawn(async move |_, cx: &mut AsyncApp| {
        while let Ok(req) = requests.recv().await {
            if ws.update(cx, |ws, cx| ws.remote_request(req, cx)).is_err() {
                break;
            }
        }
    })
}

/// Keep what phones are told current as this Mac's addresses change (Trek started before Wi-Fi
/// was up, the network handed out another address, Tailscale came or went): the routes the next
/// `welcome` and pairing code carry, the Bonjour record, the tailnet address the reach policy
/// knows. The server listens on every interface and carries on: no phone is dropped. The
/// interface list is cheap to read and is what changes first; Tailscale is asked only when it does.
///
/// `seen` is the network snapshot the server's addresses were found from (not a fresh read: an
/// address or default route that changed since is a change to act on).
fn follow_addresses(
    ws: WeakEntity<Workspace>,
    mut seen: AddressInputs,
    cx: &mut Context<Workspace>,
) -> Task<()> {
    cx.spawn(async move |_, cx: &mut AsyncApp| {
        let mut routeless = Routeless::default();
        loop {
            cx.background_executor().timer(ADDRESSES_EVERY).await;
            let now = cx
                .background_executor()
                .spawn(async { AddressInputs::look() })
                .await;
            // Can't be told now: neither a change nor the same.
            let Some(now) = now else {
                continue;
            };
            if now == seen {
                routeless = Routeless::default();
                continue;
            }
            if routeless.waits(&seen, &now) {
                continue;
            }
            seen = now;
            let input = seen.clone();
            let found = cx
                .background_executor()
                .spawn(async move { Addresses::find_in(&input) })
                .await;
            if ws
                .update(cx, |ws, cx| ws.remote_addresses_changed(found, cx))
                .is_err()
            {
                break;
            }
        }
    })
}

/// Whether Bonjour announces the server: only on Wi-Fi, where phones on this network can reach
/// it; not this Mac alone, and not the tailnet (a phone there dials the addresses it was given).
fn announced(addresses: &Addresses, reach: trek_core::settings::Reach) -> bool {
    reach == trek_core::settings::Reach::Wifi && addresses.lan.is_some()
}

/// Push what changed, every tick, while the server runs.
fn push_changes(ws: WeakEntity<Workspace>, cx: &mut Context<Workspace>) -> Task<()> {
    cx.spawn(async move |_, cx: &mut AsyncApp| {
        for tick in 0u32.. {
            cx.background_executor().timer(TICK).await;
            let choices = tick % CHOICES_EVERY == 0;
            let pushed = ws.update(cx, |ws, cx| {
                ws.wake_tick(cx);
                ws.push_remote(choices, cx)
            });
            if pushed.is_err() {
                break;
            }
        }
    })
}

/// Pairings and connections: a toast, and the device list in Settings › Phone.
fn hear_notices(
    ws: WeakEntity<Workspace>,
    mut notices: tokio::sync::broadcast::Receiver<tr::ServerNotice>,
    cx: &mut Context<Workspace>,
) -> Task<()> {
    let (tx, rx) = async_channel::unbounded();
    trek_core::runtime().spawn(async move {
        loop {
            match notices.recv().await {
                Ok(n) => {
                    if tx.send(n).await.is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
    cx.spawn(async move |_, cx: &mut AsyncApp| {
        while let Ok(notice) = rx.recv().await {
            let alive = ws.update(cx, |ws, cx| ws.remote_notice(notice, cx));
            if alive.is_err() {
                break;
            }
        }
    })
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    #[cfg(test)]
    use super::{instant_ms, is_trek_command};
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        /// Changed files tests give turns, by (thread, turn end index), until the Mac works
        /// them out itself (`turn_changes`).
        pub static TURN_FILES: RefCell<HashMap<(String, usize), Vec<trek_remote::ChangedFile>>> = RefCell::default();
        /// Snapshots `push_remote_changes` has pushed to phones.
        pub static SNAPSHOTS_PUSHED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// Threads whose rows were built for phones (`remote_summary`), in order.
        pub static ROWS_BUILT: RefCell<Vec<String>> = RefCell::default();
        /// Rows `push_remote_changes` has pushed to phones, in order.
        pub static ROWS_PUSHED: RefCell<Vec<trek_remote::ThreadSummary>> = RefCell::default();
        /// What open transcripts `push_remote_changes` has pushed to phones, in order.
        pub static EVENTS_PUSHED: RefCell<Vec<trek_remote::HostEvent>> = RefCell::default();
    }

    #[test]
    fn trek_commands_are_told_apart_from_the_agent_s() {
        assert!(is_trek_command("/permissions full"));
        assert!(is_trek_command("  /PERMISSIONS full"));
        assert!(is_trek_command("/access full"));
        assert!(is_trek_command("/new"));
        assert!(is_trek_command("/consult opus: hi"));
        assert!(
            !is_trek_command("/compact"),
            "the agent's own commands go through"
        );
        assert!(!is_trek_command("fix the /permissions page"));
        assert!(!is_trek_command("plain words"));
    }

    #[test]
    fn a_network_still_coming_up_is_no_new_address() {
        use super::{AddressInputs, ROUTELESS_LOOKS, Routeless};
        let on = |interfaces: &[(&str, &str)], route: Option<&str>| AddressInputs {
            interfaces: interfaces
                .iter()
                .map(|(name, ip)| (name.to_string(), ip.parse().unwrap()))
                .collect(),
            default_route: route.map(|ip| ip.parse().unwrap()),
        };
        // A VM's own adapter, under a name that doesn't say so.
        let vm = ("Ethernet 3", "192.168.56.1");
        let wifi = on(&[vm, ("Wi-Fi", "192.168.1.20")], Some("192.168.1.20"));
        let woken = on(&[vm], None);
        let elsewhere = on(&[vm, ("Wi-Fi", "10.0.0.7")], Some("10.0.0.7"));
        let mut r = Routeless::default();
        assert!(r.waits(&wifi, &woken));
        assert!(!r.waits(&wifi, &elsewhere), "another network, at once");
        for _ in 1..ROUTELESS_LOOKS {
            assert!(r.waits(&wifi, &woken), "counted from the start again");
        }
        assert!(!r.waits(&wifi, &woken), "a network with no way out of it");
        // Without a route before either, any change is one.
        assert!(!r.waits(&woken, &on(&[vm, ("Wi-Fi", "10.0.0.7")], None)));
    }

    #[test]
    fn an_instant_is_unix_ms_that_holds_still() {
        // Started a whole number of seconds ago on the clock, so asking can't land on the edge
        // between two seconds.
        let ago = 90_000 + trek_core::store::now_ms().rem_euclid(1000) as u64;
        let at = std::time::Instant::now() - std::time::Duration::from_millis(ago);
        let ms = instant_ms(at);
        let expected = trek_core::store::now_ms() - ago as i64;
        assert!((ms - expected).abs() <= 500, "{ms} vs {expected}");
        assert_eq!(ms % 1000, 0, "to the second");
        // Asked again, and again later, the same: nothing changes on a phone's row.
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(instant_ms(at), ms);
    }
}
