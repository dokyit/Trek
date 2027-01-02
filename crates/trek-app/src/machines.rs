//! Other machines running Trek that this one drives (`docs/MULTI-MACHINE.md`). A machine pairs the
//! way a phone does (its `trek://pair?…` link, or its address, code and fingerprint typed) and is
//! kept in `machines.json` in the data folder: the token it gave, the certificate it's pinned to,
//! its name and routes, when it was last seen, and which of this Mac's projects it has a copy of.
//! While Trek runs each paired machine has a connection of its own (`trek_remote::client::Client`),
//! which says whether it's reachable and brings its snapshot, thread rows and transcripts.
//!
//! A machine's threads show in the sidebar under its name and open in the normal thread view. Its
//! rows and transcripts are mapped to Trek's own types (`Thread`, `Item`, `PendingPermission`) and
//! held in memory only, under ids of their own (`machine:<host id>:<thread id>`): the thread view,
//! working bar and composer draw them as they draw any thread, and what the user does in them goes
//! to the machine as protocol messages (`send`, `interrupt`, `answer`, `set_prefs`, `thread_action`).
//! Nothing of theirs is ever written to the local store; the machine owns the thread.

pub mod asleep;
pub mod carry_sheet;
pub mod clone;
pub mod earlier;
pub mod files;
pub mod media;
pub mod parts;
pub mod prefs;
pub mod sheets;
pub mod sub_agents;
pub mod truth;
pub mod turns;
pub mod wake;

use crate::workspace::permission_requests::error_text;
use crate::workspace::{PendingPermission, Route, Scope, Workspace, WorkspaceEvent};
use gpui_kit::{Context, Task};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_core::store::{Item, Thread, ToolStatus, now_ms};
use trek_core::transcript::Transcript;
use trek_core::unread_file;
use trek_core::{AgentId, Effort, HandHolding, RunState, ThreadSource};
use trek_i18n::{Said, said, t};
use trek_remote as tr;
use trek_remote::client::{Auth, Client, Event, Paired, State};

/// How a machine's threads are told apart from this Mac's: their ids start with this.
pub const ID_PREFIX: &str = "machine:";

/// How long pairing waits for the machine to take the code before it gives up.
const PAIR_WAIT: Duration = Duration::from_secs(30);

/// How many items a thread opens with (earlier ones stay on the machine).
const OPEN_LIMIT: u32 = 300;

/// How often this computer's network is looked at while machines are paired: a new one (another
/// Wi-Fi, Tailscale coming up) has every machine dialled again at once.
const NETWORK_EVERY: Duration = Duration::from_secs(5);

/// How often Tailscale is asked who's in the tailnet while a machine can't be reached, the
/// network unchanged: a machine that just joined it is found without waiting for a change here.
const TAILNET_EVERY: Duration = Duration::from_secs(60);

/// The id a thread of machine `host` goes by here.
pub fn local_id(host: &str, thread: &str) -> String {
    format!("{ID_PREFIX}{host}:{thread}")
}

/// The machine and its own thread id, for an id made by `local_id`.
pub fn split_id(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(ID_PREFIX)?.rsplit_once(':')
}

/// Whether `id` is a thread living on another machine.
pub fn is_remote(id: &str) -> bool {
    id.starts_with(ID_PREFIX)
}

// ---------------------------------------------------------------------------------------------
// Pairing links
// ---------------------------------------------------------------------------------------------

/// Where to reach a machine to pair with it, and the one-time code it shows: what its pairing link
/// (`trek://pair?host&code&name&hid&fp&alt`, the QR code's text) carries, or what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairLink {
    /// `host:port`, the one the link names first.
    pub routes: Vec<String>,
    pub code: String,
    /// The SHA-256 of its certificate, 64 lowercase hex characters.
    pub fingerprint: String,
    pub name: Option<String>,
    pub host_id: Option<String>,
}

impl PairLink {
    /// A pairing link as copied from the other machine's Settings › Phone & Machines.
    pub fn parse(text: &str) -> Result<Self, Said> {
        let text = text.trim();
        let query = ["trek://pair?", "trek://pair/?"]
            .iter()
            .find_map(|p| {
                text.get(..p.len())
                    .filter(|head| head.eq_ignore_ascii_case(p))
                    .map(|_| &text[p.len()..])
            })
            .ok_or_else(|| said!("machine-link-not-one"))?;
        let (mut host, mut code, mut fp, mut name, mut hid, mut alt) =
            (None, None, None, None, None, vec![]);
        for part in query.split('&') {
            let (key, raw) = part.split_once('=').unwrap_or((part, ""));
            match key {
                "host" => host = Some(percent_decode(raw)),
                "code" => code = Some(percent_decode(raw)),
                "fp" => fp = Some(percent_decode(raw)),
                "name" => name = Some(percent_decode(raw)).filter(|n| !n.trim().is_empty()),
                "hid" => hid = Some(percent_decode(raw)).filter(|n| !n.trim().is_empty()),
                // Routes are separated by bare commas; a comma inside one would be encoded.
                "alt" => {
                    alt = raw
                        .split(',')
                        .map(percent_decode)
                        .map(|r| r.trim().to_string())
                        .filter(|r| !r.is_empty())
                        .collect()
                }
                _ => {}
            }
        }
        let host = host
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .ok_or_else(|| said!("machine-link-no-address"))?;
        let code = code
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .ok_or_else(|| said!("machine-link-no-code"))?;
        let fingerprint =
            full_fingerprint(&fp.ok_or_else(|| said!("machine-link-no-fingerprint"))?)?;
        let mut routes = vec![with_port(&host)];
        for r in alt.iter().map(|r| with_port(r)) {
            if !routes.contains(&r) {
                routes.push(r);
            }
        }
        Ok(Self {
            routes,
            code,
            fingerprint,
            name,
            host_id: hid,
        })
    }

    /// What was typed instead of a link: the address (`192.168.1.20` or `studio.local:7420`), the
    /// code, and the whole fingerprint.
    pub fn typed(host: &str, code: &str, fingerprint: &str) -> Result<Self, Said> {
        let host = host.trim();
        if host.is_empty() {
            return Err(said!("machine-pair-type-address"));
        }
        let code = code.trim();
        if code.is_empty() {
            return Err(said!("machine-pair-type-code"));
        }
        Ok(Self {
            routes: vec![with_port(host)],
            code: code.to_string(),
            fingerprint: full_fingerprint(fingerprint)?,
            name: None,
            host_id: None,
        })
    }
}

/// A fingerprint as typed or linked (any case, spaces, colons or dashes between), as the client
/// pins it.
fn full_fingerprint(text: &str) -> Result<String, Said> {
    let hex: String = text
        .chars()
        .filter(|c| !matches!(c, ' ' | ':' | '-'))
        .collect::<String>()
        .to_ascii_lowercase();
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(hex);
    }
    if hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(said!("machine-pair-fingerprint-short"));
    }
    Err(said!("machine-pair-fingerprint-wrong"))
}

/// `host` with the phone server's usual port when it names none.
fn with_port(host: &str) -> String {
    let host = host.trim().trim_end_matches('/');
    let host = ["wss://", "ws://", "https://", "http://"]
        .iter()
        .find_map(|s| host.strip_prefix(s))
        .unwrap_or(host);
    let has_port = match host.rsplit_once(':') {
        // `[fd7a::1]:7420`, or `host:7420`; a bare IPv6 address has colons but no port.
        Some((left, port)) => {
            port.parse::<u16>().is_ok() && (left.ends_with(']') || !left.contains(':'))
        }
        None => false,
    };
    if has_port {
        host.to_string()
    } else {
        format!("{host}:{}", tr::DEFAULT_PORT)
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (b'+', _, _) => {
                out.push(b' ');
                i += 1;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------------------------
// machines.json
// ---------------------------------------------------------------------------------------------

/// What `machines.json` keeps of a paired machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineEntry {
    /// Its token (a secret), certificate pin, host and routes.
    pub paired: Paired,
    /// What it's called here: its own name, as it last said.
    pub name: String,
    /// When it was last connected (ms).
    #[serde(default)]
    pub last_seen: Option<i64>,
    /// This Mac's project folders and the project each was cloned to there (its id there).
    #[serde(default)]
    pub projects: BTreeMap<String, String>,
    /// Which file here each copy this computer sent it is, newest last (`files::SENT_KEPT`): the
    /// transcript shows the file here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sent: Vec<files::SentCopy>,
    /// Its threads an agent here started (`start_thread` with `machine`), by their ids there: the
    /// agent follows them as it does the threads it starts here (`workspace::lineage`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub started: BTreeMap<String, StartedHere>,
    /// How it said it can be woken, last time it was awake (`wake`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake: Option<tr::WakeInfo>,
    /// What its sleep does to Trek there, as it last said (`asleep`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<tr::Power>,
}

/// A thread on a machine that an agent here started: whose agent, whether it hears how the
/// thread does (`notify`), and when it was started (ms).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartedHere {
    pub by: String,
    #[serde(default)]
    pub notify: bool,
    pub at: i64,
}

/// The most threads started there that `machines.json` keeps for a machine: the oldest go first.
pub const STARTED_KEPT: usize = 200;

impl MachineEntry {
    /// The machine's lasting id (its host id).
    pub fn id(&self) -> &str {
        &self.paired.host.id
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct MachinesFile {
    /// Who this Mac is to the machines it paired with (each lists it as a device by this id).
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    machines: Vec<MachineEntry>,
}

/// Whose file it is, for the user, where it can't be read whole (`unread_file`).
const YOURS: &str = "your other computers";

pub fn machines_file() -> PathBuf {
    trek_core::paths::data_dir().join("machines.json")
}

/// The machines paired before, and this Mac's device id (made the first time). An entry that
/// can't be read is left out, not the rest with it, and the file as it was is kept beside this one.
pub fn load() -> (String, Vec<MachineEntry>) {
    let bytes = unread_file::open(&machines_file(), YOURS).unwrap_or_default();
    let file: MachinesFile = match serde_json::from_slice(&bytes) {
        Ok(file) => file,
        Err(_) if bytes.trim_ascii().is_empty() => MachinesFile::default(),
        Err(e) => {
            tracing::warn!("machines.json: {e}; keeping the entries that read");
            unread_file::keep(&machines_file(), &bytes, YOURS);
            let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
            MachinesFile {
                device_id: value["device_id"].as_str().map(str::to_string),
                machines: unread_file::readable(&bytes, Some("machines")),
            }
        }
    };
    let device_id = file
        .device_id
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    (device_id, file.machines)
}

/// Write `machines.json` (only its owner may read it: it holds tokens).
pub fn save(device_id: &str, machines: &[MachineEntry]) -> std::io::Result<()> {
    let path = machines_file();
    unread_file::may_save(&path)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = MachinesFile {
        device_id: Some(device_id.to_string()),
        machines: machines.to_vec(),
    };
    let text = serde_json::to_string_pretty(&file).map_err(std::io::Error::other)?;
    // The user's alone from the moment it exists, on both platforms (trek-private).
    trek_private::write(&path, text.as_bytes())
}

// ---------------------------------------------------------------------------------------------
// The registry, while Trek runs
// ---------------------------------------------------------------------------------------------

/// Whether a machine can be reached now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    Connecting,
    Connected,
    /// For good, until it's paired again: why.
    Stopped(Said),
}

/// Whether a machine's row is of a thread whose turn is over while work it started is still out:
/// as the machine says (`busy_in_background`, its sidebar's "Waiting"), or for a machine too old
/// to say, while it has sub-agents out.
pub(crate) fn waits(r: &tr::ThreadSummary) -> bool {
    r.run_state == tr::RunState::Idle
        && r.needs.is_none()
        && r.busy_in_background
            .unwrap_or_else(|| !r.sub_agents.is_empty())
}

/// What a machine's row moving from `was` to `now` calls the user for, as a thread of this
/// computer does when its turn ends or a card goes up: it waits on them now (and didn't, or for
/// something else), its turn failed, or it finished and hasn't been looked at. `None` for a row
/// first heard of (a snapshot's worth of old news isn't news) and for one that's just changed.
pub fn row_alert(
    was: Option<&tr::ThreadSummary>,
    now: &tr::ThreadSummary,
) -> Option<crate::workspace::attention::Why> {
    use crate::workspace::attention::Why;
    let was = was?;
    let asks = |r: &tr::ThreadSummary| {
        r.needs
            .as_ref()
            .filter(|n| {
                matches!(
                    n.kind,
                    tr::NeedsKind::Approval | tr::NeedsKind::Question | tr::NeedsKind::Plan
                )
            })
            .map(|n| n.text.clone())
    };
    if let Some(text) = asks(now) {
        return (asks(was).as_deref() != Some(text.as_str()))
            .then(|| Why::Waiting(Some(text.into())));
    }
    if was.run_state != tr::RunState::Working {
        return None;
    }
    match now.run_state {
        tr::RunState::Failed => Some(Why::Failed(None)),
        tr::RunState::Idle if now.unseen && now.needs.is_none() && !waits(now) => {
            Some(Why::Finished)
        }
        _ => None,
    }
}

/// A transcript open here: B's items as last sent, in order.
#[derive(Default)]
struct Followed {
    items: Vec<tr::Item>,
    loaded: bool,
    /// It was rewritten on its machine, and is as it was here until it comes again.
    rewritten: bool,
    /// Earlier items stayed on the machine: read a page at a time once it's open (`earlier`).
    more: bool,
    /// Followed for an agent here (`follow_machine_thread_quietly`), not opened by the user: the
    /// machine isn't told it was seen until they open it.
    quiet: bool,
    /// The page before what's here, on its way.
    paging: Option<Task<()>>,
    /// The thread being opened on its machine's connection (`follow_machine_thread`). It goes
    /// with this: what a connection since replaced (the machine paired again) or closed (the
    /// machine forgotten) answers isn't said of a thread open on another, or on none.
    _opening: Option<Task<()>>,
}

/// A paired machine and its connection.
pub struct Machine {
    pub entry: MachineEntry,
    pub reach: Reach,
    /// When the connection that was up was lost: its threads show as they last were, none of
    /// them running, until it's back. `None` while connected, and before it ever was.
    pub offline_since: Option<i64>,
    /// Whether it said it's going to sleep, and hasn't been heard awake since.
    asleep: asleep::Asleep,
    /// Where this computer's Tailscale says the machine is (`tailnet_routes`), as last given to
    /// the client.
    hints: Vec<String>,
    pub client: Option<Arc<Client>>,
    /// Whether it's asleep, being woken, or can wake others (`wake`).
    pub wake: wake::Wake,
    /// What it said it is (`machine_info`): its home folder above all.
    pub info: Option<tr::MachineInfo>,
    /// Its projects and agents, as its last snapshot listed them.
    pub projects: Vec<tr::ProjectSummary>,
    pub agents: Vec<tr::AgentOption>,
    /// They came since it connected: what it has now, not what it had.
    pub listed: bool,
    /// It lets threads run with Full access (unlocked in its own Permissions settings). Only it
    /// can change that: the lock is there so nothing reaching it over a network can lift it.
    pub full_access: bool,
    /// Its thread rows, as it sent them.
    pub(crate) rows: Vec<tr::ThreadSummary>,
    /// The rows as Trek's threads, under local ids (`local_id`).
    pub threads: Vec<Thread>,
    followed: HashMap<String, Followed>,
    /// Files sent ahead of the message being sent now, by their path here (`files`).
    pending: HashMap<PathBuf, files::Sent>,
    _pump: Option<Task<()>>,
}

impl Machine {
    pub fn id(&self) -> &str {
        self.entry.id()
    }

    pub fn reachable(&self) -> bool {
        self.reach == Reach::Connected && !self.asleep.is()
    }

    /// Why it serves this computer as it does a phone, and what to do: the two were paired before
    /// a device said what it is (`trek_remote::protocol::feature::PAIR_AGAIN`).
    pub fn pair_again(&self) -> Option<Said> {
        (self.entry.paired.serves(tr::feature::PAIR_AGAIN))
            .then(|| said!("machine-pair-again", machine = &self.entry.name))
    }

    /// Its rows as Trek's threads. A machine that can't be reached can't say what its threads
    /// are doing: each shows as it last was, but none as running (no spinner, no turn clock).
    fn refresh_threads(&mut self) {
        let host = self.id().to_string();
        let offline = !self.reachable();
        let started = &self.entry.started;
        self.threads = self
            .rows
            .iter()
            .map(|r| {
                let mut t = thread_of(&host, r);
                if offline && t.run_state == RunState::Working {
                    t.run_state = RunState::Idle;
                }
                // One an agent here started is that agent's to follow, as one it starts here is;
                // so is one that took its work over there (`machine_handoffs`).
                if let Some(s) = started.get(&r.id) {
                    t.started_by = Some(s.by.clone());
                    t.notify_starter = s.notify;
                    t.continued_from = (r.continued_from.as_deref())
                        .filter(|from| started.contains_key(*from))
                        .map(|from| local_id(&host, from));
                }
                t
            })
            .collect();
    }

    /// Its row for its own thread `tid`, as last sent (also while it can't be reached).
    pub(crate) fn row_of(&self, tid: &str) -> Option<&tr::ThreadSummary> {
        self.rows.iter().find(|r| r.id == tid)
    }

    /// Whether its thread `tid`'s transcript is here: followed, and come in.
    pub(crate) fn transcript_here(&self, tid: &str) -> bool {
        self.followed.get(tid).is_some_and(|f| f.loaded)
    }

    /// A row to show for its thread `tid` until its own comes (a start's reply may come first).
    pub(crate) fn expect_row(&mut self, row: tr::ThreadSummary) {
        if !self.rows.iter().any(|r| r.id == row.id) {
            self.rows.push(row);
        }
        self.refresh_threads();
    }

    /// Keep that an agent here started its thread `tid`.
    pub(crate) fn note_started(&mut self, tid: &str, started: StartedHere) {
        self.entry.started.insert(tid.to_string(), started);
        while self.entry.started.len() > STARTED_KEPT {
            let Some(oldest) = (self.entry.started.iter())
                .min_by_key(|(_, s)| s.at)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            self.entry.started.remove(&oldest);
        }
        self.refresh_threads();
    }

    /// The threads the sidebar lists under its name: those not settled, and settled ones still
    /// at work (a turn running, or sub-agents out), newest first.
    pub fn listed(&self) -> Vec<&Thread> {
        let mut out: Vec<&Thread> = self
            .threads
            .iter()
            .filter(|t| t.archived_at.is_none() && t.parent_id.is_none())
            .filter(|t| t.settled_at.is_none() || self.busy(&t.id))
            .collect();
        out.sort_by(|a, b| {
            b.needs_you()
                .cmp(&a.needs_you())
                .then(b.updated_at.cmp(&a.updated_at))
        });
        out
    }

    /// Its row for the thread of local id `id`.
    fn row(&self, id: &str) -> Option<&tr::ThreadSummary> {
        let (_, tid) = split_id(id)?;
        self.rows.iter().find(|r| r.id == tid)
    }

    /// Whether its thread `id` is at work as far as here can see: its turn runs, or sub-agents or
    /// background work it started are still out. Nothing is, while the machine can't be reached.
    fn busy(&self, id: &str) -> bool {
        self.reachable()
            && self.row(id).is_some_and(|r| {
                r.run_state == tr::RunState::Working
                    || !r.sub_agents.is_empty()
                    || !r.background.is_empty()
            })
    }

    /// Its copy of this Mac's project at `path` that Trek cloned there ("Add to another
    /// machine…"), if Trek did: one of the same name may be another project.
    pub fn copied_there(&self, path: &Path) -> Option<String> {
        self.entry
            .projects
            .get(&path.display().to_string())
            .cloned()
    }

    /// Its copy of this Mac's project at `path`: the one cloned there (its snapshot may not list
    /// it yet), or one of the same name.
    pub fn project_for(&self, path: &Path, name: &str) -> Option<String> {
        if let Some(id) = self.entry.projects.get(&path.display().to_string()) {
            return Some(id.clone());
        }
        let folder = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        self.projects
            .iter()
            .find(|p| p.name == name)
            .or_else(|| self.projects.iter().find(|p| p.name == folder))
            .map(|p| p.id.clone())
    }
}

/// Where pairing from "Add a machine…" stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pairing {
    Busy,
    Failed(Said),
    /// Paired with the machine of this name.
    Done(String),
}

/// A clone to another machine under way (or just over), as its sheet shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneRun {
    pub host: String,
    /// The folder on the machine, as asked for (its progress lines name it).
    pub folder: String,
    /// What git said, last lines last.
    pub lines: Vec<String>,
    pub stage: CloneStage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneStage {
    Cloning,
    Copying { files: usize },
    Done { project_id: String },
    Failed(Said),
}

/// Every paired machine, and what pairing and cloning are doing.
#[derive(Default)]
pub struct Machines {
    pub list: Vec<Machine>,
    /// This Mac's device id to them.
    pub device_id: String,
    pub pairing: Option<Pairing>,
    pub clone: Option<CloneRun>,
    /// This computer's addresses and tailnet, as last found (`follow_network`).
    pub here: crate::remote::Addresses,
    /// The local networks this computer is on: where it can wake another from.
    pub nets: Vec<tr::wake::Here>,
    /// What agents here have going on the machines' threads they started
    /// (`workspace::lineage::on_machines`).
    pub(crate) agents: AgentCalls,
    _network: Option<Task<()>>,
    /// The machines about to be introduced to each other (`wake`).
    introducing: Option<Task<()>>,
    /// When they last were.
    introduced: Option<std::time::Instant>,
}

/// Agents' calls about threads on machines that wait on a machine, and what's to tell them.
#[derive(Default)]
pub(crate) struct AgentCalls {
    /// Starts asked of a machine and not answered yet, by the thread whose agent asked: they
    /// count against its caps as the threads they become will.
    pub starting: HashMap<String, usize>,
    /// Calls that wait for a thread's transcript to come from its machine.
    pub reads: Vec<PendingRead>,
    /// Threads whose turn just ended there (or that now wait on the user), with whether the user
    /// stopped it from here: told of once what it said has come too.
    pub ending: HashMap<String, Ending>,
    /// Threads the user stopped from here: their end isn't news to the agent that started them.
    pub stopped_here: std::collections::HashSet<String>,
    /// Threads just started or sent a message, by the `updated_at` their row had before: the
    /// first row since that isn't at work says the turn is over, though none said it was at work
    /// (a short turn can be over before its machine sends a row).
    pub expecting: HashMap<String, i64>,
    /// Threads here that an agent on another computer started, with what came with each: how
    /// many levels down its chain of started threads each sits there (the chain goes on here
    /// under the same cap, `lineage_depth`) and that computer's rules (`rules_from_machines`).
    /// Kept in the store (`load_machine_starts`).
    pub from_machines: HashMap<String, crate::workspace::MachineStart>,
    /// Machines whose threads came since Trek started here (`machine_agents_back`).
    pub heard_from: std::collections::HashSet<String>,
    /// Machine threads whose news is of while Trek was closed here: it's told with the user's next
    /// message to the agent, unless threads go on by themselves at launch.
    pub away: std::collections::HashSet<String>,
    /// Machine threads sent a message whose machine dropped the connection before it answered:
    /// whether it went is known once the machine is back (`machine_sends_settled`).
    pub unsure: std::collections::HashSet<String>,
}

/// A call (`thread_status`, `read_thread`) waiting for a machine thread's transcript.
pub(crate) struct PendingRead {
    pub id: String,
    pub caller: String,
    /// `read_thread` (its answer in full), else `thread_status`.
    pub full: bool,
    pub reply: async_channel::Sender<crate::ipc::Reply>,
    /// When it was made: it waits `READ_WAIT` at most.
    pub since: Instant,
}

/// A machine thread's turn that ended there, to be told of.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ending {
    pub interrupted: bool,
    /// Not before: what it said comes after its row (`push_remote_changes` sends rows first).
    pub due: Instant,
}

impl Machines {
    pub fn get(&self, host: &str) -> Option<&Machine> {
        self.list.iter().find(|m| m.id() == host)
    }

    pub(crate) fn get_mut(&mut self, host: &str) -> Option<&mut Machine> {
        self.list.iter_mut().find(|m| m.id() == host)
    }

    /// The name of the machine of thread `id`, for one on another computer.
    pub(crate) fn name_of(&self, id: &str) -> Option<&str> {
        let (host, _) = split_id(id).filter(|_| is_remote(id))?;
        self.get(host).map(|m| m.entry.name.as_str())
    }

    /// Whether an agent here started machine thread `id`, as `machines.json` keeps it.
    pub(crate) fn started_here(&self, id: &str) -> bool {
        split_id(id)
            .and_then(|(host, tid)| Some(self.get(host)?.entry.started.contains_key(tid)))
            .unwrap_or(false)
    }

    /// Machine thread `id`'s row as last sent, also while its machine can't be reached.
    pub(crate) fn row_any(&self, id: &str) -> Option<&tr::ThreadSummary> {
        let (host, _) = split_id(id)?;
        self.get(host)?.row(id)
    }

    /// A machine's thread by its local id.
    pub fn thread(&self, id: &str) -> Option<&Thread> {
        if !is_remote(id) {
            return None;
        }
        let (host, _) = split_id(id)?;
        self.get(host)?.threads.iter().find(|t| t.id == id)
    }

    /// The machine of thread `id` and its row there, while the machine can be reached: a row
    /// from before it went says nothing of what runs now.
    pub(crate) fn reachable_row(&self, id: &str) -> Option<&tr::ThreadSummary> {
        let (host, _) = split_id(id)?;
        self.get(host).filter(|m| m.reachable())?.row(id)
    }

    /// Whether machine thread `id`'s turn is over while work it started is still out, as its
    /// machine's sidebar says "Waiting" (`waiting`).
    pub fn waiting_one(&self, id: &str) -> bool {
        self.reachable_row(id).is_some_and(waits)
    }

    /// Whether machine `host` (of thread `id`, or the machine's id) serves `feature`.
    pub fn serves(&self, id: &str, feature: &str) -> bool {
        let host = split_id(id).map_or(id, |(h, _)| h);
        self.get(host)
            .is_some_and(|m| m.entry.paired.serves(feature))
    }

    /// What machine thread `id`'s row says it waits for, while the machine can be reached.
    pub fn needs_text(&self, id: &str) -> Option<&str> {
        let row = self.reachable_row(id)?;
        // A secret that can be given from here reads as one asked for here does (its name), not
        // as the machine's "Enter it on <the machine>".
        if let Some(ask) = &row.secret
            && self.serves(id, tr::feature::SECRET_ANSWER)
        {
            return Some(ask.name.as_str());
        }
        let text = row.needs.as_ref()?.text.as_str();
        // Likewise what a server asks: without where to answer it.
        if row.server.is_some() && self.serves(id, tr::feature::SERVER_ANSWER) {
            return Some(
                text.split_once(". Answer it on ")
                    .map_or(text, |(asks, _)| asks),
            );
        }
        (!text.is_empty()).then_some(text)
    }

    /// What machine thread `id`'s agent runs in the background there, by title, as its row says.
    /// Nothing while it can't be reached.
    pub fn background(&self, id: &str) -> &[String] {
        self.reachable_row(id).map_or(&[], |row| &row.background)
    }

    /// `background`, each with its kind and since when. Empty from a machine too old to say.
    pub fn background_tasks(&self, id: &str) -> &[tr::BackgroundTask] {
        self.reachable_row(id)
            .map_or(&[], |row| &row.background_tasks)
    }

    /// How long machine thread `id`'s turn has run, while it works there.
    pub fn working_for(&self, id: &str) -> Option<Duration> {
        let row = self
            .reachable_row(id)
            .filter(|r| r.run_state == tr::RunState::Working)?;
        Some(Duration::from_millis(
            (now_ms() - row.working_since?).max(0) as u64,
        ))
    }

    /// How long machine thread `id` has waited on its longest-running sub-agent, while its own
    /// turn is over and they're still out (`waiting`).
    pub fn waited_for(&self, id: &str) -> Option<Duration> {
        let since = self
            .reachable_row(id)?
            .sub_agents
            .iter()
            .filter_map(|k| k.since)
            .min()?;
        Some(Duration::from_millis((now_ms() - since).max(0) as u64))
    }

    /// Machine threads a sub-agent under which waits on the user (the row's `needs_thread`):
    /// their cards say so, as a thread's here do (`Workspace::waiting_on_sub_agents`).
    pub fn sub_agents_need_you(&self) -> std::collections::HashSet<String> {
        self.list
            .iter()
            .flat_map(|m| {
                let host = m.id();
                m.rows
                    .iter()
                    .filter(|r| r.needs_thread.is_some())
                    .map(move |r| local_id(host, &r.id))
            })
            .collect()
    }

    /// Machine threads whose turn is over while sub-agents they started are still out: at work,
    /// waiting on them (`Workspace::waiting_threads`).
    pub fn waiting(&self) -> std::collections::HashSet<String> {
        self.list
            .iter()
            .filter(|m| m.reachable())
            .flat_map(|m| {
                let host = m.id();
                m.rows
                    .iter()
                    .filter(|r| r.parent_id.is_none() && waits(r))
                    .map(move |r| local_id(host, &r.id))
            })
            .collect()
    }

    /// Whether a thread on a machine that can be reached has a turn running or sub-agents out:
    /// the sidebar's clocks count by the second meanwhile.
    pub fn any_at_work(&self) -> bool {
        self.list.iter().filter(|m| m.reachable()).any(|m| {
            m.rows.iter().any(|r| {
                r.parent_id.is_none()
                    && (r.run_state == tr::RunState::Working || !r.sub_agents.is_empty())
            })
        })
    }

    /// Where machine thread `id` is, as the sidebar names it out of its machine's group: its
    /// project there and the machine ("trek on W-Desk").
    pub fn place(&self, id: &str) -> Option<String> {
        let (host, _) = split_id(id)?;
        let m = self.get(host)?;
        let name = &m.entry.name;
        Some(match m.row(id).map(|r| r.project.name.as_str()) {
            Some(project) if !project.is_empty() => {
                t!("machine-place", project = project, machine = name)
            }
            _ => name.clone(),
        })
    }

    /// The model machine thread `id` runs, as the machine names it ("Opus 5.5").
    pub fn model_label(&self, id: &str) -> Option<String> {
        let (host, _) = split_id(id)?;
        self.get(host)?.row(id)?.model_label.clone()
    }

    /// The run of the clone of `folder` to `host`, if it's still the one the sheet shows.
    fn clone_run(&mut self, host: &str, folder: &str) -> Option<&mut CloneRun> {
        self.clone
            .as_mut()
            .filter(|r| r.host == host && r.folder == folder)
    }

    pub fn entries(&self) -> Vec<MachineEntry> {
        self.list.iter().map(|m| m.entry.clone()).collect()
    }

    pub(crate) fn save(&self) {
        if let Err(e) = save(&self.device_id, &self.entries()) {
            tracing::warn!("save machines.json: {e}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Mapping the machine's rows and items to Trek's own
// ---------------------------------------------------------------------------------------------

/// A thread row of machine `host` as one of Trek's threads (in memory only).
pub fn thread_of(host: &str, s: &tr::ThreadSummary) -> Thread {
    let run_state = match s.run_state {
        tr::RunState::Idle => RunState::Idle,
        tr::RunState::Working => RunState::Working,
        tr::RunState::NeedsYou => RunState::NeedsYou,
        tr::RunState::Failed => RunState::Failed,
    };
    let at = s.updated_at;
    Thread {
        id: local_id(host, &s.id),
        // Not one of this Mac's projects: the machine's own strip of tabs, and no local folder.
        project_id: Some(format!("{ID_PREFIX}{host}")),
        title: s.title.clone(),
        agent: AgentId::from_key(&s.agent.key),
        model: s.model.clone(),
        effort: s
            .effort
            .as_deref()
            .and_then(Effort::parse)
            .unwrap_or_default(),
        hand_holding: s
            .access
            .map(hand_holding_of)
            .unwrap_or(HandHolding::Supervised),
        source: ThreadSource::Trek,
        native_id: None,
        cwd: None,
        branch: s.branch.clone(),
        created_at: at,
        updated_at: at,
        last_seen_at: if s.unseen { 0 } else { at },
        settled_at: (s.section == tr::Section::Settled).then_some(at),
        pinned_at: s.pinned.then_some(at),
        snoozed_until: s.snoozed_until,
        archived_at: None,
        run_state,
        additions: s.additions as i64,
        deletions: s.deletions as i64,
        side_of: None,
        never_settle: false,
        imported_title: None,
        import_hidden: None,
        import_kept: false,
        worktree: None,
        native_at: None,
        reopen: None,
        paused: None,
        parent_id: s.parent_id.as_ref().map(|p| local_id(host, p)),
        started_by: None,
        continued_from: None,
        notify_starter: false,
        editor_chat: false,
        for_board: false,
        account: None,
        from_muse: false,
        kept_from_muse: false,
        muse_allowed: false,
    }
}

fn hand_holding_of(access: tr::Access) -> HandHolding {
    match access {
        tr::Access::Supervised => HandHolding::Supervised,
        tr::Access::AutoAcceptEdits => HandHolding::AutoAcceptEdits,
        tr::Access::Auto => HandHolding::Auto,
        tr::Access::FullAccess => HandHolding::FullAccess,
    }
}

pub(crate) fn access_of(h: HandHolding) -> tr::Access {
    match h {
        HandHolding::Supervised => tr::Access::Supervised,
        HandHolding::AutoAcceptEdits => tr::Access::AutoAcceptEdits,
        HandHolding::Auto => tr::Access::Auto,
        HandHolding::FullAccess => tr::Access::FullAccess,
    }
}

/// The first message of a thread continued on another machine: the conversation so far
/// (`markdown`), said to come from computer `from`.
pub fn continuing_text(from: &str, markdown: &str) -> String {
    format!(
        "Continuing this conversation from {from}:\n\n{}",
        markdown.trim()
    )
}

/// A transcript as the thread view takes it: rows (the machine's item ids, Trek's items), the
/// cards waiting on the user, and the answer streaming in, if one is.
pub struct Mapped {
    pub rows: Vec<(String, Item)>,
    pub requests: Vec<PendingPermission>,
    pub streaming: Option<usize>,
    /// Its sub-agents' rows as the machine reads them, by the row each stands for (the call the
    /// agent's own works under, `orchestrate::task_row` of Trek's).
    pub subs: HashMap<String, tr::SubAgentLink>,
    /// What its cards, turns, messages and edits need beside their rows.
    pub parts: parts::Parts,
}

/// Whose items are mapped, and what of theirs can be shown here.
#[derive(Debug, Clone, Copy, Default)]
pub struct Source<'a> {
    /// The machine's id: a link to another of its threads opens that one here.
    pub host: &'a str,
    /// What this computer sent it, shown as the files here: a message mentions them by their
    /// paths here, and the pictures it sent are its images again.
    pub sent: &'a [files::SentCopy],
    /// It sends a message's pictures when asked (feature `attachment`). A Trek from before that
    /// has them counted in words.
    pub pictures: bool,
    /// It says when a call's output is only its end (feature `tool_output`).
    pub says_cut: bool,
}

/// A row the machine worded from one of Trek's own spawning calls (`activity::op` words them
/// all as their failure would read): the call again, so it hides as a call here does, its
/// sub-agent's or thread's row standing for it, unless it failed.
fn spawn_call(title: &str) -> Option<String> {
    let tool = match title {
        "Couldn't start a sub-agent" => "delegate_task",
        "Couldn't start a thread" => "start_thread",
        "Couldn't hand off" => "handoff",
        _ => return None,
    };
    Some(format!("mcp__{}__{tool}", trek_core::orchestrate::SERVER))
}

/// A tool call that was running when its machine went out of reach: nothing here can say it
/// still is, so it shows as cut off (as a local call left running by a turn that ended does)
/// until the machine is back and says.
pub fn settle_running_tools(rows: &mut [(String, Item)]) {
    for (_, item) in rows {
        if let Item::Tool { status, .. } = item
            && *status == ToolStatus::Running
        {
            *status = ToolStatus::Interrupted;
        }
    }
}

/// The machine's items as Trek's, each a row of the kind the same thing has here, so the thread
/// view draws it as it draws this computer's; what a row needs beside its item is in
/// `Mapped::parts`. A card this Trek can't draw (a kind from a newer one) is said in a notice.
pub fn map_items(items: &[tr::Item], from: Source) -> Mapped {
    let sent = from.sent;
    let mut out = Mapped {
        rows: Vec::with_capacity(items.len()),
        requests: vec![],
        streaming: None,
        subs: HashMap::new(),
        parts: parts::Parts::default(),
    };
    for it in items {
        let item = match &it.body {
            tr::ItemBody::User {
                text,
                images,
                aside,
                image_paths,
                videos,
                from: writer,
            } => {
                // An agent's in another thread there: as one of this computer's reads, and nothing
                // in it taken for a file sent along.
                let theirs = writer.as_ref().map(|name| {
                    let words = text.split_once("\n\n").map_or(&**text, |(_, words)| words);
                    trek_core::queue::by_peer_there(name, words)
                });
                let named = theirs.as_ref().map_or(&**text, |_| "");
                let mut message = parts::message(named, *images, image_paths, videos, sent);
                let here: Vec<String> = message
                    .pictures
                    .iter()
                    .filter_map(|p| match p {
                        parts::Attached::Here(path) => Some(path.display().to_string()),
                        parts::Attached::There(_) => None,
                    })
                    .collect();
                if !from.pictures {
                    message.untold = images.saturating_sub(here.len() as u32);
                    message
                        .pictures
                        .retain(|p| matches!(p, parts::Attached::Here(_)));
                }
                if message != parts::Message::default() {
                    out.parts.messages.insert(it.id.clone(), message);
                }
                Item::User {
                    text: theirs.unwrap_or_else(|| files::shown_here(text, sent)),
                    images: here,
                    at: it.at,
                    resume: None,
                    aside: *aside,
                }
            }
            tr::ItemBody::Assistant { text, streaming } => {
                if *streaming {
                    out.streaming = Some(out.rows.len());
                }
                Item::Assistant { text: text.clone() }
            }
            tr::ItemBody::Reasoning { text } => Item::Reasoning { text: text.clone() },
            tr::ItemBody::Tool {
                call_id,
                tool,
                title,
                detail,
                status,
                output,
                sub_agent,
                added,
                removed,
                watch,
                interrupted,
                output_len,
            } => {
                // An id that would make a call read as a card or link of Trek's own isn't kept:
                // those come as items of their own kinds, which are checked.
                let id = match call_id.is_empty() || parts::poses(call_id) {
                    false => call_id.clone(),
                    true if parts::poses(&it.id) => format!("item:{}", it.id),
                    true => it.id.clone(),
                };
                let trek_own = trek_core::orchestrate::task_of_row(&id).is_some();
                // A sub-agent's row is one here too: the agent's own is titled as its call is
                // here (`Subagent`), and each reads what the machine says of it (`machine_subs`).
                let (title, detail) = match sub_agent {
                    Some(link) => {
                        out.subs.insert(id.clone(), link.clone());
                        let title = if trek_own {
                            title.clone()
                        } else {
                            "Subagent".to_string()
                        };
                        (title, link.label.clone())
                    }
                    // A machine before `sub_agent_view` says only that it's one.
                    None if *tool == tr::ToolKind::Agent && !trek_own => {
                        ("Subagent".to_string(), detail.clone())
                    }
                    None => (
                        spawn_call(title)
                            .or_else(|| parts::title(*tool, title, watch.is_some()))
                            .unwrap_or_else(|| title.clone()),
                        detail.clone(),
                    ),
                };
                if added.is_some() || removed.is_some() {
                    let lines = (added.unwrap_or(0), removed.unwrap_or(0));
                    out.parts.lines.insert(id.clone(), lines);
                }
                if let Some(watch) = watch {
                    out.parts.watched.insert(id.clone(), watch.clone());
                }
                // Read by its own id alone: a call that has none, or was given another here, can't
                // be asked for.
                if id == *call_id && (output_len.is_some() || truth::likely_cut(output)) {
                    let cut = output_len.filter(|n| *n > output.len() as u64);
                    if cut.is_some() || !from.says_cut {
                        out.parts.cut.insert(id.clone(), cut);
                    }
                }
                Item::Tool {
                    id,
                    title,
                    detail,
                    output: output.clone(),
                    status: match status {
                        tr::ToolStatus::Running => ToolStatus::Running,
                        tr::ToolStatus::Done => ToolStatus::Done,
                        tr::ToolStatus::Failed if *interrupted => ToolStatus::Interrupted,
                        tr::ToolStatus::Failed => ToolStatus::Failed,
                        tr::ToolStatus::Denied => ToolStatus::Denied,
                    },
                }
            }
            tr::ItemBody::TurnEnd {
                took_secs,
                verified,
            } => {
                if let Some(v) = verified {
                    let verdict = trek_core::verification::Verdict {
                        passed: v.passed,
                        commands: v.commands.clone(),
                    };
                    out.parts.verified.insert(it.id.clone(), verdict);
                }
                Item::TurnEnd {
                    at: it.at.unwrap_or_else(now_ms),
                    took_secs: *took_secs,
                }
            }
            tr::ItemBody::Notice { text, paper } => {
                match paper.as_ref().and_then(|p| parts::paper(&it.id, p)) {
                    Some((row, detail)) => parts::row(row, "Paper", detail),
                    None => Item::Notice { text: text.clone() },
                }
            }
            tr::ItemBody::Error { text } => Item::Error {
                text: error_text(text.clone()),
            },
            tr::ItemBody::Limit { text, resets_at } => Item::Limit {
                text: text.clone(),
                resets_at: *resets_at,
                scope: Default::default(),
            },
            tr::ItemBody::Handoff {
                from,
                to,
                from_agent,
                to_agent,
            } => match (from_agent, to_agent) {
                (Some(a), Some(b)) => Item::Handoff {
                    from: a.key.clone(),
                    from_model: None,
                    to: b.key.clone(),
                    to_model: None,
                    from_name: Some(from.clone()),
                    to_name: Some(to.clone()),
                },
                _ => Item::Notice {
                    text: said!("notice-handed-over", from = from, to = to),
                },
            },
            tr::ItemBody::ThreadLink {
                link,
                thread_id,
                title,
                ..
            } => {
                // An agent's thread on a third computer isn't one of that machine's: its id
                // stays as it is, and the row says where it is.
                let thread = if crate::workspace::sent_from_another_computer(thread_id) {
                    thread_id.clone()
                } else {
                    local_id(from.host, thread_id)
                };
                parts::link(*link, &thread, title)
            }
            // The files of the turn that ended just before it (`c12` is of `i12`): part of that
            // turn's row, as here.
            tr::ItemBody::Changes { files, .. } => {
                let end = match it.id.strip_prefix('c') {
                    Some(n) => format!("i{n}"),
                    None => continue,
                };
                if !files.is_empty() {
                    let changes = Arc::new(parts::changes(files));
                    out.parts.changes.insert(end, changes);
                }
                continue;
            }
            // Another machine's card stays its own: its buttons and its `gh` run there
            // (`machine_card_action`).
            tr::ItemBody::Card { card } => match parts::card(card) {
                Some((row, detail)) => {
                    out.parts.actions.insert(row.clone(), card.actions.clone());
                    parts::row(row, "Pull request", detail)
                }
                None => Item::Notice {
                    text: card.summary().into(),
                },
            },
            tr::ItemBody::Approval {
                request_id,
                title,
                detail,
                state,
                ..
            } => {
                if *state == tr::ApprovalState::Pending {
                    out.requests.push(PendingPermission {
                        request_id: request_id.clone(),
                        title: title.into(),
                        detail: detail.into(),
                        prompt: None,
                        after_turn: false,
                        call: None,
                    });
                }
                continue;
            }
            tr::ItemBody::Question {
                request_id,
                questions,
                state,
                ..
            } => {
                if *state == tr::QuestionState::Pending {
                    let questions = questions
                        .iter()
                        .map(|q| trek_agents::Question {
                            question: q.question.clone(),
                            header: q.header.clone(),
                            options: q
                                .options
                                .iter()
                                .map(|o| (o.label.clone(), o.description.clone()))
                                .collect(),
                            multi: q.multi,
                            secret: q.secret,
                        })
                        .collect();
                    out.requests.push(PendingPermission {
                        request_id: request_id.clone(),
                        title: "Questions".into(),
                        detail: Said::default(),
                        prompt: Some(trek_agents::Prompt::Questions(questions)),
                        after_turn: false,
                        call: None,
                    });
                }
                continue;
            }
            tr::ItemBody::Plan {
                request_id,
                markdown,
                state,
            } => {
                if *state == tr::PlanState::Pending {
                    out.requests.push(PendingPermission {
                        request_id: request_id.clone(),
                        title: "Plan".into(),
                        detail: Said::default(),
                        prompt: Some(trek_agents::Prompt::Plan(markdown.clone())),
                        after_turn: false,
                        call: None,
                    });
                }
                continue;
            }
        };
        out.rows.push((it.id.clone(), item));
    }
    out
}

/// What a machine's thread runs in the background (its row's `background_tasks`), as the strip
/// above the composer takes it here (`was`: as it took it last). Each task's last line stands for
/// its output until the end of the output has been read from the machine (`read_background`),
/// which then stays until it's read again; the clock runs from when the machine first heard of it.
pub fn background_of(
    tasks: &[tr::BackgroundTask],
    was: &[crate::workspace::Background],
) -> Vec<crate::workspace::Background> {
    tasks
        .iter()
        .map(|t| {
            let before = was.iter().find(|b| b.task.id == t.id);
            let started = before.map(|b| b.started).unwrap_or_else(|| {
                let ago = t.since.map_or(0, |s| (now_ms() - s).max(0) as u64);
                Instant::now()
                    .checked_sub(Duration::from_millis(ago))
                    .unwrap_or_else(Instant::now)
            });
            let (output, output_rev) = match before {
                Some(b) if b.output_rev > 0 => (b.output.clone(), b.output_rev),
                _ => (t.line.clone(), 0),
            };
            crate::workspace::Background {
                task: trek_agents::BackgroundTask {
                    id: t.id.clone(),
                    kind: match t.kind {
                        tr::BackgroundKind::Shell => trek_agents::BackgroundKind::Shell,
                        tr::BackgroundKind::Monitor => trek_agents::BackgroundKind::Monitor,
                        tr::BackgroundKind::Other => trek_agents::BackgroundKind::Other,
                    },
                    title: t.title.clone(),
                    // Its call's output names a file there, which can't be opened here.
                    call: None,
                    readable: t.readable,
                    stoppable: t.stoppable,
                },
                started,
                output,
                output_rev,
                // For keeping the computer awake, which is that machine's to do.
                serves: false,
                stopping: t.stopping,
                muse: false,
            }
        })
        .collect()
}

/// Whether a transcript sent again (`new`) is another conversation than the one held (`old`)
/// under the same item ids. A machine's ids are positions (`i200`), so after a rewind there
/// `i200` may be another message: an id both hold that names another kind of item or another
/// message of the user's (its words or what it attaches), or an item held that lies past where
/// the new one ends. A transcript sent again as it was (a reconnect), or longer, or starting later
/// (its earlier part is read in pages), is the same one.
pub(crate) fn rewritten(old: &[tr::Item], new: &[tr::Item]) -> bool {
    let place = |id: &str| id.strip_prefix('i').and_then(|n| n.parse::<u64>().ok());
    let now: HashMap<&str, &tr::Item> = new.iter().map(|i| (i.id.as_str(), i)).collect();
    let Some(end) = new.iter().filter_map(|i| place(&i.id)).max() else {
        // Nothing left of it: whatever was held is gone.
        return old.iter().any(|i| place(&i.id).is_some());
    };
    old.iter().any(|was| match now.get(was.id.as_str()) {
        Some(is) => match (&was.body, &is.body) {
            (tr::ItemBody::User { .. }, tr::ItemBody::User { .. }) => was.body != is.body,
            (a, b) => std::mem::discriminant(a) != std::mem::discriminant(b),
        },
        None => place(&was.id).is_some_and(|n| n > end),
    })
}

/// The words a machine's notice about a secret's request starts and goes on with (`remote.rs`
/// `secret_elsewhere`: "Needs GITHUB_TOKEN. Enter it on this PC.").
fn secret_notice(text: &str) -> bool {
    text.starts_with("Needs ") && text.contains(". Enter it on ")
}

/// `notice` of a machine's says to answer there: which Trek it needs to be answered from here.
fn too_old(notice: &mut Said, machine: &str, version: &str) {
    let needs = said!(
        "notice-machine-too-old",
        machine = machine,
        version = version
    );
    *notice = std::mem::take(notice).and(" ", needs);
}

/// A machine's thread waits for a secret (`row.secret`): its card goes with the cards waiting
/// here, in place of the machine's notice that says to enter it there. A machine that can't take
/// one from here (`serves` false: a Trek before `secret_answer`) keeps its notice, which then
/// says which Trek it needs.
fn secret_card(mapped: &mut Mapped, row: Option<&tr::ThreadSummary>, serves: bool, name: &str) {
    // A request that's closed ("Asked for GITHUB_TOKEN on this PC.", the machine's words for
    // devices that couldn't answer it): the notice that follows says what became of it.
    if serves {
        mapped.rows.retain(|(id, item)| {
            !(id.starts_with('r')
                && matches!(item, Item::Notice { text } if text.starts_with("Asked for ")))
        });
    }
    let ask = row.and_then(|r| r.secret.as_ref()).filter(|_| serves);
    let Some(ask) = ask else {
        if !serves {
            for (_, item) in &mut mapped.rows {
                if let Item::Notice { text } = item
                    && secret_notice(text)
                {
                    too_old(text, name, tr::FROM_HERE_SINCE);
                }
            }
        }
        return;
    };
    let notice = format!("r{}", ask.request_id);
    mapped.rows.retain(|(id, _)| *id != notice);
    mapped.requests.push(PendingPermission {
        request_id: ask.request_id.clone(),
        title: said!("secret-card-name", name = &ask.name),
        detail: Said::default(),
        prompt: Some(trek_agents::Prompt::Secret {
            name: ask.name.clone(),
            why: ask.why.clone(),
        }),
        after_turn: false,
        call: None,
    });
}

/// What a server asks in a machine's thread (`row.server`): its card, in place of the machine's
/// notice that says to answer it there.
fn server_card(mapped: &mut Mapped, row: Option<&tr::ThreadSummary>, serves: bool, name: &str) {
    if !serves {
        for (_, item) in &mut mapped.rows {
            if let Item::Notice { text } = item
                && text.contains(" asks before ")
                && text.contains(". Answer it on ")
            {
                too_old(text, name, tr::SERVER_ANSWER_SINCE);
            }
        }
        return;
    }
    // The notice of one that's closed: the transcript's own line says what came of it.
    mapped.rows.retain(|(id, item)| {
        !(id.starts_with('r')
            && matches!(item, Item::Notice { text } if text.contains(" asked before ")))
    });
    let Some(ask) = row.and_then(|r| r.server.as_ref()) else {
        return;
    };
    let Ok(form) = serde_json::from_value::<trek_core::server_form::ServerForm>(ask.form.clone())
    else {
        return;
    };
    let notice = format!("r{}", ask.request_id);
    mapped.rows.retain(|(id, _)| *id != notice);
    mapped.requests.push(PendingPermission {
        request_id: ask.request_id.clone(),
        title: form.title(),
        detail: Said::default(),
        prompt: Some(trek_agents::Prompt::Server(form)),
        after_turn: false,
        call: None,
    });
}

/// Put `item` in `items`: in its place when its id is there, else at the end.
/// Put `item` in by its id. True when it's another one than was held under it: what that one
/// showed isn't this one's.
fn upsert(items: &mut Vec<tr::Item>, item: tr::Item) -> bool {
    match items.iter_mut().find(|i| i.id == item.id) {
        Some(slot) => {
            let was = std::mem::replace(slot, item);
            rewritten(std::slice::from_ref(&was), std::slice::from_ref(slot))
        }
        None => {
            items.push(item);
            false
        }
    }
}

/// This computer's name, as the machines it pairs with list it among their devices: the one the
/// iPhone app pairs with too (`remote::computer_name`), so the two never name it apart (Windows'
/// `COMPUTERNAME` is the upper-case NetBIOS name, "W-DESK" for the PC called "W-Desk").
pub(crate) fn this_name() -> String {
    // A picture names no one's real computer.
    #[cfg(feature = "shots")]
    if let Ok(name) = std::env::var("TREK_SHOTS_COMPUTER") {
        return name;
    }
    crate::remote::computer_name()
}

// ---------------------------------------------------------------------------------------------
// Reaching a machine from another network
// ---------------------------------------------------------------------------------------------

/// The host of a `host:port` route, without brackets or port.
fn route_host(route: &str) -> &str {
    let route = route.trim();
    if let Some(rest) = route.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest);
    }
    match route.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') && port.parse::<u16>().is_ok() => host,
        _ => route,
    }
}

/// Whether `route` is on a tailnet: Tailscale's 100.64/10 or fd7a:115c:a1e0::/48 address, or a
/// MagicDNS name. Only such a route reaches a machine from another network.
pub fn tailnet_route(route: &str) -> bool {
    let host = route_host(route);
    let host = host.split('%').next().unwrap_or(host);
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => {
            let [a, b, ..] = v4.octets();
            a == 100 && (64..128).contains(&b)
        }
        Ok(std::net::IpAddr::V6(v6)) => v6.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
        Err(_) => host
            .trim_end_matches('.')
            .to_ascii_lowercase()
            .ends_with(".ts.net"),
    }
}

/// A name as Tailscale and Trek may each write it: `W-Desk`, `w-desk`, `W DESK` alike.
fn plain_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The peer in this computer's tailnet that is machine `name`, by its host or MagicDNS name.
pub fn tailnet_peer<'a>(
    name: &str,
    tailnet: &'a crate::remote::Tailnet,
) -> Option<&'a crate::remote::TailnetPeer> {
    let name = plain_name(name);
    if name.is_empty() {
        return None;
    }
    tailnet.peers.iter().find(|p| {
        plain_name(&p.host_name) == name
            || plain_name(p.dns_name.split('.').next().unwrap_or_default()) == name
    })
}

/// Where this computer's tailnet says machine `name` is, on the port its routes use: what its
/// client also tries (`Client::also_try`). Only a guess by name: the client takes it only when
/// it answers with the machine's own certificate.
pub fn tailnet_routes(
    name: &str,
    routes: &[String],
    here: &crate::remote::Addresses,
) -> Vec<String> {
    let Some(peer) = here
        .tailnet
        .as_ref()
        .filter(|_| here.tailscale.is_some())
        .and_then(|t| tailnet_peer(name, t))
    else {
        return vec![];
    };
    let port = routes
        .first()
        .and_then(|r| r.rsplit_once(':'))
        .and_then(|(_, p)| p.parse::<u16>().ok())
        .unwrap_or(tr::DEFAULT_PORT);
    let mut ips = peer.ips.clone();
    ips.sort_by_key(|ip| ip.is_ipv6());
    ips.into_iter()
        .map(|ip| std::net::SocketAddr::new(ip, port).to_string())
        .collect()
}

/// Why machine `name`, which isn't connected, can't be reached from here, and what to do about
/// it, when Trek can tell: every route it knows is on a local network (none on the tailnet), or
/// this computer's own Tailscale is off, or the machine is offline in the tailnet.
pub fn reach_advice(
    name: &str,
    routes: &[String],
    here: &crate::remote::Addresses,
) -> Option<String> {
    let tailscale_here = here.tailscale.is_some();
    let tailnet = here.tailnet.as_ref().filter(|_| tailscale_here);
    let peer = tailnet.and_then(|t| tailnet_peer(name, t));
    if peer.is_none() && !routes.iter().any(|r| tailnet_route(r)) {
        let account = tailnet.and_then(|t| t.account.as_deref());
        return Some(match (tailscale_here, account) {
            (true, Some(account)) => {
                t!("machine-local-only-account", name = name, account = account)
            }
            (true, None) => t!("machine-local-only", name = name),
            (false, _) => t!("machine-local-only-both", name = name),
        });
    }
    if !tailscale_here {
        return Some(t!("machine-tailscale-off", name = name));
    }
    match peer {
        Some(p) if !p.online => Some(t!("machine-tailnet-offline", name = name)),
        _ => None,
    }
}

/// What the sidebar and Settings say of a machine that isn't connected: since when (or that it's
/// connecting), then why and what to do when Trek can tell (`reach_advice`). `None` while it's
/// connected.
pub fn offline_note(m: &Machine, here: &crate::remote::Addresses) -> Option<String> {
    if let Some(note) = m.paused_note() {
        return Some(note);
    }
    if m.reach == Reach::Connecting {
        if m.waking() {
            return Some(t!("wake-waking", computer = m.entry.name.as_str()));
        }
        if let Some(failed) = &m.wake.failed {
            return Some(failed.shown().into_owned());
        }
        // The one time Trek knows it's asleep: it said so.
        if let Some(at) = m.wake.slept_at {
            return Some(t!("wake-slept-at", time = crate::time::clock(at)));
        }
    }
    let since = match (&m.reach, m.offline_since.or(m.entry.last_seen)) {
        (Reach::Connected, _) => return None,
        (Reach::Stopped(why), _) => t!("machine-stopped", why = why.shown()),
        (Reach::Connecting, Some(at)) => {
            t!("machine-offline-since", when = crate::time::clock(at))
        }
        (Reach::Connecting, None) => t!("machine-connecting"),
    };
    let advice = match m.reach {
        Reach::Connecting => reach_advice(&m.entry.name, &m.entry.paired.routes, here),
        _ => None,
    };
    Some(match advice {
        Some(advice) if since.ends_with('…') => format!("{since} {advice}"),
        Some(advice) => format!("{since}. {advice}"),
        None => since,
    })
}

/// Look at this computer's network every few seconds while machines are paired: a change has
/// each of them dialled again at once, and the tailnet is asked where they are.
fn follow_network(cx: &mut Context<Workspace>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let mut seen: Option<crate::remote::AddressInputs> = None;
        let mut asked_at: Option<Instant> = None;
        loop {
            let now = cx
                .background_executor()
                .spawn(async { crate::remote::AddressInputs::look() })
                .await;
            // What can't be told just now hasn't changed.
            let Some(now) = now else {
                cx.background_executor().timer(NETWORK_EVERY).await;
                if this.upgrade().is_none() {
                    break;
                }
                continue;
            };
            let changed = seen.as_ref() != Some(&now);
            let Ok(waiting) = this.update(cx, |ws, _| {
                ws.machines
                    .list
                    .iter()
                    .any(|m| m.reach == Reach::Connecting)
            }) else {
                break;
            };
            let stale = asked_at.is_none_or(|at| at.elapsed() >= TAILNET_EVERY);
            if changed || (waiting && stale) {
                let first = seen.is_none();
                seen = Some(now.clone());
                asked_at = Some(Instant::now());
                let (found, nets) =
                    cx.background_executor()
                        .spawn(async move {
                            (crate::remote::Addresses::find_in(&now), crate::wake::here())
                        })
                        .await;
                let network_changed = changed && !first;
                if this
                    .update(cx, |ws, cx| {
                        ws.machines.nets = nets;
                        ws.machines_network(found, network_changed, cx);
                        if network_changed {
                            ws.introduce_machines(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
            cx.background_executor().timer(NETWORK_EVERY).await;
        }
    })
}

// ---------------------------------------------------------------------------------------------
// The workspace's side
// ---------------------------------------------------------------------------------------------

impl Workspace {
    /// At launch: the machines paired before, each connected again.
    pub fn start_machines(&mut self, cx: &mut Context<Self>) {
        let (device_id, entries) = load();
        self.machines.device_id = device_id;
        for entry in entries {
            self.add_machine(entry, None, cx);
        }
    }

    /// Watch this computer's network for the machines, once one is paired (not in tests: they
    /// say what the network is with `machines_network`).
    fn follow_machines_network(&mut self, cx: &mut Context<Self>) {
        if self.machines._network.is_none() && !cfg!(any(test, feature = "test-support")) {
            self.machines._network = Some(follow_network(cx));
        }
    }

    /// This computer's network as just found (`network_changed`: another than before): each
    /// machine's client is told where the tailnet says it is, and one that isn't connected (or
    /// may have lost its connection with the old network) dials again now.
    pub fn machines_network(
        &mut self,
        here: crate::remote::Addresses,
        network_changed: bool,
        cx: &mut Context<Self>,
    ) {
        if network_changed {
            tracing::info!(
                "machines: this computer's network changed (Wi-Fi {:?}, Tailscale {:?}); dialling them again",
                here.lan,
                here.tailscale
            );
        }
        for m in &mut self.machines.list {
            let Some(client) = m.client.clone() else {
                continue;
            };
            let hints = tailnet_routes(&m.entry.name, &m.entry.paired.routes, &here);
            let new_hints = hints != m.hints;
            if new_hints {
                tracing::info!(
                    machine = m.entry.name,
                    ?hints,
                    "machines: its tailnet address here"
                );
                client.also_try(hints.clone());
                m.hints = hints;
            }
            let waiting = m.reach == Reach::Connecting;
            if network_changed || (new_hints && waiting && !m.hints.is_empty()) {
                client.network_changed();
            }
        }
        self.machines.here = here;
        cx.notify();
    }

    /// Keep `entry` (in place of one with the same id) and connect to it: on `client` when
    /// pairing just made one, else with its token.
    fn add_machine(
        &mut self,
        entry: MachineEntry,
        client: Option<(Client, tokio::sync::mpsc::UnboundedReceiver<Event>)>,
        cx: &mut Context<Self>,
    ) {
        let host = entry.id().to_string();
        // The threads open here stay open: they're followed again on the new connection. So is
        // one the old connection couldn't open (that connection refused, or dropped as the
        // thread opened, may be why the machine is paired again): it showed why, and would have
        // gone on showing it, hearing nothing, until it was left and opened again.
        let mut reopen: Vec<String> = vec![];
        if let Some(old) = self.machines.list.iter().position(|m| m.id() == host) {
            let old = self.machines.list.remove(old);
            if let Some(c) = &old.client {
                c.close();
            }
            reopen = old.followed.into_keys().collect();
            for id in self.live.keys() {
                if let Some((h, tid)) = split_id(id)
                    && h == host
                    && !reopen.iter().any(|t| t == tid)
                {
                    reopen.push(tid.to_string());
                }
            }
        }
        let connected = client.is_some();
        let made = match client {
            Some(c) => Ok(c),
            None => Client::resume(&entry.paired).map(|c| {
                let events = c.events().expect("a new client's events");
                (c, events)
            }),
        };
        let mut machine = Machine {
            entry,
            reach: if connected {
                Reach::Connected
            } else {
                Reach::Connecting
            },
            offline_since: None,
            hints: vec![],
            client: None,
            wake: wake::Wake::default(),
            info: None,
            projects: vec![],
            agents: vec![],
            listed: false,
            asleep: Default::default(),
            full_access: false,
            rows: vec![],
            threads: vec![],
            followed: HashMap::new(),
            pending: HashMap::new(),
            _pump: None,
        };
        match made {
            Ok((client, events)) => {
                let state = client.state();
                let client = Arc::new(client);
                machine._pump = Some(pump(host.clone(), events, state, cx));
                machine.client = Some(client.clone());
                if connected {
                    self.fetch_machine_info(&host, client, cx);
                }
            }
            Err(e) => machine.reach = Reach::Stopped(e.said()),
        }
        self.machines.list.push(machine);
        match connected {
            true => {
                self.machine_awake(&host, cx);
                self.carry_settle(&host, cx);
            }
            false => self.machine_away(&host, cx),
        }
        for tid in reopen {
            self.follow_machine_thread(&local_id(&host, &tid), cx);
        }
        self.follow_machines_network(cx);
        // What the tailnet says of it, as for the others.
        let here = self.machines.here.clone();
        self.machines_network(here, false, cx);
        cx.notify();
    }

    /// Ask machine `host` what it is (its home folder defaults where clones go).
    fn fetch_machine_info(&mut self, host: &str, client: Arc<Client>, cx: &mut Context<Self>) {
        if self
            .machines
            .get(host)
            .is_some_and(|m| m.info.is_some() || !m.entry.paired.serves(tr::feature::MACHINES))
        {
            return;
        }
        let host = host.to_string();
        cx.spawn(async move |this, cx| {
            let info = client.machine_info().await;
            let _ = this.update(cx, |ws, cx| match info {
                Ok(info) => {
                    if let Some(m) = ws.machines.get_mut(&host) {
                        m.info = Some(info);
                        cx.notify();
                    }
                }
                Err(e) => tracing::info!("machine {host}: machine_info: {e}"),
            });
        })
        .detach();
    }

    /// Something machine `host`'s connection brought.
    pub fn machine_event(&mut self, host: &str, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Connected { paired, .. } => {
                let Some(m) = self.machines.get_mut(host) else {
                    return;
                };
                m.reach = Reach::Connected;
                m.offline_since = None;
                m.refresh_threads();
                self.machine_threads_changed(host, cx);
                let Some(m) = self.machines.get_mut(host) else {
                    return;
                };
                m.entry.name = paired.host.name.clone();
                m.entry.paired = paired;
                m.entry.last_seen = Some(now_ms());
                let client = m.client.clone();
                // What couldn't be fetched while it was away is asked for again.
                media::try_again(host, cx);
                self.machines.save();
                if let Some(client) = client {
                    self.fetch_machine_info(host, client, cx);
                }
                self.machine_awake(host, cx);
                self.machine_back(host, cx);
                self.carry_settle(host, cx);
            }
            Event::Disconnected { .. } => {
                let Some(m) = self.machines.get_mut(host) else {
                    return;
                };
                if m.reach == Reach::Connected {
                    m.entry.last_seen = Some(now_ms());
                    m.offline_since = Some(now_ms());
                    self.machines.save();
                }
                if let Some(m) = self.machines.get_mut(host) {
                    m.reach = Reach::Connecting;
                    m.listed = false;
                    m.refresh_threads();
                }
                self.machine_threads_changed(host, cx);
                self.machine_not_back(host);
                // Agents waiting on its threads hear that it went.
                self.machine_agents_lost(host, cx);
                self.machine_away(host, cx);
            }
            Event::Message(msg) => self.machine_message(host, msg, cx),
        }
        cx.notify();
    }

    /// Machine `host`'s connection ended for good.
    fn machine_stopped(&mut self, host: &str, state: State, cx: &mut Context<Self>) {
        if let Some(m) = self.machines.get_mut(host) {
            if m.reach == Reach::Connected {
                m.offline_since = Some(now_ms());
            }
            m.reach = match &state {
                State::Stopped(reason) => Reach::Stopped(reason.said()),
                _ => Reach::Stopped(tr::client::StopReason::Closed.said()),
            };
            m.wake = wake::Wake::default();
            m.listed = false;
            m.asleep = Default::default();
            m.refresh_threads();
            self.machine_threads_changed(host, cx);
            self.machine_agents_lost(host, cx);
            // It won't let this computer in again (unpaired there, say), not a close here.
            if let State::Stopped(reason) = &state
                && !matches!(reason, tr::client::StopReason::Closed)
            {
                self.machine_agents_shut_out(host, &reason.to_string(), cx);
                self.schedules_shut_out(host, cx);
            }
            cx.notify();
        }
    }

    /// Machine `host`'s threads were mapped again (it came or went): the sidebar lists them
    /// anew, and the thread view's copies follow.
    fn machine_threads_changed(&mut self, host: &str, cx: &mut Context<Self>) {
        self.threads_gen += 1;
        let followed: Vec<String> = self
            .machines
            .get(host)
            .map(|m| m.followed.keys().cloned().collect())
            .unwrap_or_default();
        for tid in followed {
            self.machine_live(host, &tid, cx);
        }
    }

    fn machine_message(&mut self, host: &str, msg: tr::ServerMessage, cx: &mut Context<Self>) {
        if let tr::ServerMessage::GoingToSleep { power } = msg {
            return self.machine_sleeps(host, power, cx);
        }
        if let tr::ServerMessage::Awake = msg {
            return self.machine_stayed_up(host);
        }
        let Some(m) = self.machines.get_mut(host) else {
            return;
        };
        m.wake.heard();
        let mut touched: Vec<String> = vec![];
        // What to tell the user of: (thread, the alert's words).
        let mut alerts: Vec<(String, Said)> = vec![];
        let listed = matches!(msg, tr::ServerMessage::Thread { .. });
        // Transcripts sent again whose items aren't the ones their ids named (`rewritten`).
        let mut replaced: Vec<String> = vec![];
        // Items (thread, item) that are others now under the ids they had.
        let mut others: Vec<(String, String)> = vec![];
        // Transcripts that came without their start: it's read next.
        let mut earlier: Vec<String> = vec![];
        // The rows of threads agents here started, as they were: how they moved is news to those
        // agents (`machine_rows_moved`).
        let snapshot = matches!(msg, tr::ServerMessage::Snapshot(_));
        let mut power_changed = false;
        // What it has is known from here on.
        let first = snapshot && !m.listed;
        let before: Option<Vec<(String, Option<tr::ThreadSummary>)>> = match &msg {
            tr::ServerMessage::Snapshot(_) => Some(
                m.entry
                    .started
                    .keys()
                    .map(|tid| (tid.clone(), m.rows.iter().find(|r| &r.id == tid).cloned()))
                    .collect(),
            ),
            tr::ServerMessage::Thread { thread } if m.entry.started.contains_key(&thread.id) => {
                Some(vec![(
                    thread.id.clone(),
                    m.rows.iter().find(|r| r.id == thread.id).cloned(),
                )])
            }
            tr::ServerMessage::ThreadRemoved { thread_id }
                if m.entry.started.contains_key(thread_id) =>
            {
                Some(vec![(
                    thread_id.clone(),
                    m.rows.iter().find(|r| &r.id == thread_id).cloned(),
                )])
            }
            _ => None,
        };
        // The row that came by itself, and whether it's a new one (`team_there`).
        let row = match &msg {
            tr::ServerMessage::Thread { thread } | tr::ServerMessage::Unlisted { thread } => {
                Some((thread.id.clone(), m.row_of(&thread.id).is_none()))
            }
            _ => None,
        };
        match msg {
            tr::ServerMessage::Snapshot(s) => {
                // Its sub-agents' threads come unlisted (they show under their parent only,
                // there as here): kept, so one opens from its row like any other thread.
                m.rows = s.threads;
                for row in s.unlisted {
                    match m.rows.iter_mut().find(|r| r.id == row.id) {
                        Some(slot) => *slot = row,
                        None => m.rows.push(row),
                    }
                }
                m.projects = s.projects;
                m.agents = s.agents;
                m.full_access = s.full_access;
                m.wake.ready = true;
                m.listed = true;
                power_changed = m.entry.power != s.power;
                m.entry.power = s.power;
                touched.extend(m.followed.keys().cloned());
            }
            tr::ServerMessage::Thread { thread } | tr::ServerMessage::Unlisted { thread } => {
                touched.push(thread.id.clone());
                let was = m.rows.iter().find(|r| r.id == thread.id);
                // A thread of its own list that now waits on the user, finished or failed calls
                // for them here as one of this computer's does (a sub-agent's row doesn't: its
                // parent's says so).
                if listed && let Some(why) = row_alert(was, &thread) {
                    alerts.push((thread.id.clone(), why.alert(&thread.title)));
                }
                match m.rows.iter_mut().find(|r| r.id == thread.id) {
                    Some(row) => *row = thread,
                    None => m.rows.push(thread),
                }
            }
            tr::ServerMessage::ThreadRemoved { thread_id } => {
                m.rows.retain(|r| r.id != thread_id);
                touched.push(thread_id);
            }
            tr::ServerMessage::Transcript {
                thread_id,
                reset,
                items,
                more,
                ..
            } => {
                let f = m.followed.entry(thread_id.clone()).or_default();
                if reset {
                    // Its item ids are positions: if what they name changed (a rewind there,
                    // then other messages), nothing kept here by id stands any more.
                    if rewritten(&f.items, &items) || std::mem::take(&mut f.rewritten) {
                        replaced.push(thread_id.clone());
                    }
                    f.items = items;
                    f.more = more;
                    // A page asked for before this transcript came is of the one it replaced:
                    // let go of, and asked for again from where this one starts.
                    f.paging = None;
                } else {
                    for item in items {
                        let id = item.id.clone();
                        if upsert(&mut f.items, item) {
                            others.push((thread_id.clone(), id));
                        }
                    }
                }
                f.loaded = true;
                if f.more {
                    earlier.push(thread_id.clone());
                }
                touched.push(thread_id);
            }
            tr::ServerMessage::Item { thread_id, item } => {
                if let Some(f) = m.followed.get_mut(&thread_id) {
                    let id = item.id.clone();
                    if upsert(&mut f.items, item) {
                        others.push((thread_id.clone(), id));
                    }
                    touched.push(thread_id);
                }
            }
            tr::ServerMessage::TranscriptReset { thread_id } => {
                if let Some(was) = m.followed.remove(&thread_id) {
                    let local = local_id(host, &thread_id);
                    // Rewound or rewritten there: what's open or asked here by item id (a long
                    // message shown whole, a confirmation) is of items that may be others now.
                    if let Some(live) = self.live.get_mut(&local) {
                        live.replaced += 1;
                        live.revision += 1;
                    }
                    cx.emit(WorkspaceEvent::Transcript {
                        id: local.clone(),
                        appended: false,
                    });
                    self.follow_machine_thread_as(&local, was.quiet, cx);
                    // The rows here are the old ones until its transcript comes. The pictures
                    // go then: asked for again by the old rows meanwhile, they'd come as what
                    // those ids name now, or not at all.
                    let m = self.machines.get_mut(host);
                    match m.and_then(|m| m.followed.get_mut(&thread_id)) {
                        Some(f) => f.rewritten = true,
                        None => media::forget(&local, cx),
                    }
                }
                return;
            }
            tr::ServerMessage::CloneProgress { folder, line } => {
                if let Some(run) = self
                    .machines
                    .clone
                    .as_mut()
                    .filter(|r| r.host == host && r.folder == folder)
                {
                    run.lines.push(line);
                    let extra = run.lines.len().saturating_sub(200);
                    run.lines.drain(..extra);
                    cx.notify();
                }
                return;
            }
            _ => return,
        }
        m.refresh_threads();
        self.threads_gen += 1;
        for tid in replaced {
            let local = local_id(host, &tid);
            if let Some(live) = self.live.get_mut(&local) {
                live.replaced += 1;
            }
            media::forget(&local, cx);
        }
        for (tid, item) in others {
            media::forget_item(&local_id(host, &tid), &item, cx);
        }
        for tid in touched {
            self.machine_live(host, &tid, cx);
        }
        for tid in earlier {
            self.machine_read_earlier(host, &tid, cx);
        }
        for (tid, message) in alerts {
            cx.emit(WorkspaceEvent::Attention {
                message: message.into(),
                thread: local_id(host, &tid),
                button: None,
            });
        }
        // Threads its agent's threads there handed off to: followed as those were.
        let mut before = before;
        let handed = self.machine_handoffs(host);
        if !handed.is_empty() {
            (before.get_or_insert_with(Vec::new)).extend(handed.into_iter().map(|t| (t, None)));
        }
        if snapshot || row.is_some() {
            let row = row.as_ref().map(|(tid, new)| (tid.as_str(), *new));
            self.team_there(host, row, cx);
            if snapshot {
                self.stops_there(host, true, cx);
            }
        }
        if snapshot {
            self.machine_agents_back(host, cx);
        }
        if let Some(before) = before {
            self.machine_rows_moved(host, before, cx);
        }
        if snapshot {
            self.machine_sends_settled(host);
        }
        if power_changed {
            self.machines.save();
        }
        if first {
            self.schedules_settle(host, cx);
        }
        if snapshot {
            self.machine_back(host, cx);
        }
        // Calls waiting on a transcript that's come, and turns over whose last words are in.
        self.machine_agents_heard(host, cx);
        cx.notify();
    }

    /// Bring the thread view's copy of a machine's thread (`live`) in line with what it sent.
    fn machine_live(&mut self, host: &str, tid: &str, cx: &mut Context<Self>) {
        let local = local_id(host, tid);
        let Some(m) = self.machines.get(host) else {
            return;
        };
        let Some(f) = m.followed.get(tid) else { return };
        let row = m.rows.iter().find(|r| r.id == tid);
        // A machine that can't be reached runs nothing that can be seen from here.
        let offline = !m.reachable();
        let working = !offline && row.is_some_and(|r| r.run_state == tr::RunState::Working);
        let since = row.and_then(|r| r.working_since);
        let plan = row.is_some_and(|r| r.plan);
        let context = row
            .and_then(|r| r.context.as_ref())
            .map(|c| (c.used, c.window));
        let mut mapped = map_items(
            &f.items,
            Source {
                host,
                sent: &m.entry.sent,
                pictures: m.entry.paired.serves(tr::feature::ATTACHMENT),
                says_cut: m.entry.paired.serves(tr::feature::TOOL_OUTPUT),
            },
        );
        if offline {
            settle_running_tools(&mut mapped.rows);
        }
        // A secret its agent asked for: the card here takes it (the machine saves it), or says
        // which Trek the machine needs before it can.
        secret_card(
            &mut mapped,
            row.filter(|_| !offline),
            m.entry.paired.serves(tr::feature::SECRET_ANSWER),
            &m.entry.name,
        );
        server_card(
            &mut mapped,
            row.filter(|_| !offline),
            m.entry.paired.serves(tr::feature::SERVER_ANSWER),
            &m.entry.name,
        );
        let loaded = f.loaded;
        // What its agent runs in the background, as the strip above its composer lists it there.
        let background: Vec<tr::BackgroundTask> = row
            .filter(|_| !offline)
            .map(|r| r.background_tasks.clone())
            .unwrap_or_default();
        // What was sent into its turn and waits there to be read.
        let steers = row
            .filter(|_| !offline)
            .map(|r| r.steers.clone())
            .unwrap_or_default();
        let live = self.live.entry(local.clone()).or_default();
        live.machine_steers = steers;
        truth::fill(&mut mapped, &mut live.machine_outputs);
        let reasoning = (working
            && matches!(mapped.rows.last(), Some((_, Item::Reasoning { .. }))))
        .then(|| mapped.rows.len() - 1);
        // A card that moved on, or files counted after their turn, change rows anywhere in it.
        let moved = parts::moved((&live.items, &live.machine), &mapped.rows, &mapped.parts);
        live.items = Transcript::stored(mapped.rows);
        live.lines = std::mem::take(&mut mapped.parts.lines);
        live.machine = mapped.parts;
        live.machine_subs = mapped.subs;
        if offline {
            // Nothing it runs can be seen from here: no sub-agent of its is at work.
            for link in live.machine_subs.values_mut() {
                if matches!(
                    link.state,
                    tr::SubAgentState::Running | tr::SubAgentState::NeedsYou
                ) {
                    link.state = tr::SubAgentState::Stopped;
                    link.activity = None;
                }
            }
        }
        live.background = background_of(&background, &live.background);
        live.permissions = mapped.requests;
        live.streaming = mapped.streaming.filter(|_| !offline);
        live.reasoning = reasoning;
        live.loaded = loaded;
        live.loading = !loaded;
        live.plan = plan;
        live.context = context;
        live.turn_started = match (working, live.turn_started) {
            (false, _) => None,
            (true, Some(at)) => Some(at),
            (true, None) => Some(since.map_or_else(Instant::now, |s| {
                Instant::now()
                    .checked_sub(Duration::from_millis((now_ms() - s).max(0) as u64))
                    .unwrap_or_else(Instant::now)
            })),
        };
        live.revision += 1;
        cx.emit(WorkspaceEvent::Transcript {
            id: local.clone(),
            appended: false,
        });
        for item in moved {
            cx.emit(WorkspaceEvent::CardChanged {
                id: local.clone(),
                item,
            });
        }
        cx.notify();
    }

    /// Press a button of a card (`row`) in machine thread `id`: the machine does it, where the
    /// repository and its `gh` are, if the card still offers it.
    pub(crate) fn machine_card_action(
        &mut self,
        id: &str,
        row: &str,
        action: tr::CardActionKind,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = crate::pr_card::of_row(row).map(str::to_string) else {
            return;
        };
        if !self.machine_card_offers(id, row, action) {
            // The machine went, or the card moved on, as the button was pressed.
            if let Some((host, _)) = split_id(id) {
                let host = host.to_string();
                self.machine_unavailable(&host, cx);
            }
            return;
        }
        let what = match action {
            tr::CardActionKind::Merge => said!("machine-do-merge"),
            tr::CardActionKind::Resolve => said!("machine-do-resolve"),
            tr::CardActionKind::Rerun => said!("machine-do-rerun"),
        };
        self.machine_request(
            id,
            what,
            move |thread_id| {
                tr::ClientMessage::CardAction(tr::CardActionRequest {
                    thread_id,
                    key,
                    action,
                    commit: None,
                })
            },
            cx,
        );
    }

    /// Whether the card `row` of machine thread `id` offers `action` now: the machine says so,
    /// takes it from here, and can be reached.
    pub fn machine_card_offers(&self, id: &str, row: &str, action: tr::CardActionKind) -> bool {
        let offered = self
            .live
            .get(id)
            .and_then(|l| l.machine.actions.get(row))
            .is_some_and(|a| a.contains(&action));
        offered
            && self.machines.serves(id, tr::feature::CARD_ACTIONS)
            && split_id(id).is_some_and(|(host, _)| self.machine_unavailable_why(host).is_none())
    }

    /// Open a machine's thread here: subscribe to its transcript (once; the connection subscribes
    /// again after a reconnect) and tell the machine it's been seen.
    pub fn follow_machine_thread(&mut self, id: &str, cx: &mut Context<Self>) {
        self.follow_machine_thread_as(id, false, cx);
    }

    /// `follow_machine_thread` for an agent here that follows a thread it started there: its
    /// transcript comes, and the machine isn't told the user saw it (they haven't).
    pub(crate) fn follow_machine_thread_quietly(&mut self, id: &str, cx: &mut Context<Self>) {
        self.follow_machine_thread_as(id, true, cx);
    }

    /// Stop following machine thread `id` if only an agent here followed it (quietly): the
    /// machine stops sending its transcript. What came stays here; a later call follows it again.
    pub(crate) fn unfollow_machine_thread_quietly(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some((host, tid)) = split_id(id).map(|(h, t)| (h.to_string(), t.to_string())) else {
            return;
        };
        let Some(m) = self.machines.get_mut(&host) else {
            return;
        };
        if !m.followed.get(&tid).is_some_and(|f| f.quiet && f.loaded) {
            return;
        }
        m.followed.remove(&tid);
        let Some(client) = m.client.clone() else {
            return;
        };
        cx.background_executor()
            .spawn(async move {
                let _ = client
                    .request(tr::ClientMessage::Unsubscribe { thread_id: tid })
                    .await;
            })
            .detach();
    }

    fn follow_machine_thread_as(&mut self, id: &str, quiet: bool, cx: &mut Context<Self>) {
        let Some((host, tid)) = split_id(id).map(|(h, t)| (h.to_string(), t.to_string())) else {
            return;
        };
        let Some(m) = self.machines.get_mut(&host) else {
            return;
        };
        let Some(client) = m.client.clone() else {
            return;
        };
        if let Some(f) = m.followed.get_mut(&tid) {
            // Followed for an agent until now, and opened by the user: now it's been seen.
            if f.quiet && !quiet {
                f.quiet = false;
                cx.background_executor()
                    .spawn(async move {
                        let _ = client
                            .request(tr::ClientMessage::MarkSeen { thread_id: tid })
                            .await;
                    })
                    .detach();
            }
            return;
        }
        let local = id.to_string();
        let thread = tid.clone();
        // Its transcript comes with the machine's events (`machine_message`), in its place among
        // the items the machine sends after it. Taken from the request and put in here, it could
        // land after them (the more so while the machine was still to answer `mark_seen`), and
        // the older transcript then replaced what the machine had said since: a message sent as
        // the thread opened never showed.
        let opening =
            cx.spawn(
                async move |this, cx| match client.subscribe(&tid, Some(OPEN_LIMIT)).await {
                    Ok(()) if quiet => {}
                    Ok(()) => {
                        let _ = client
                            .request(tr::ClientMessage::MarkSeen { thread_id: tid })
                            .await;
                    }
                    // The connection dropped before the transcript came: the client subscribes
                    // again once it's back, and the transcript comes with the events then. Still
                    // followed, so the machine's going offline (`Event::Disconnected`, which
                    // follows this failure) settles the thread here: no clock, nothing running.
                    // Forgotten here, the race went the other way and its turn clock counted on
                    // for a machine that was gone, and it said it couldn't be opened.
                    Err(tr::client::ClientError::Disconnected) => {}
                    Err(e) => {
                        let _ = this.update(cx, |ws, cx| {
                            if let Some(m) = ws.machines.get_mut(&host) {
                                m.followed.remove(&tid);
                            }
                            let live = ws.live.entry(local.clone()).or_default();
                            live.loading = false;
                            live.loaded = true;
                            // Not opened, nothing of it runs here (a row that said it was working
                            // may have started its clock already).
                            live.turn_started = None;
                            live.streaming = None;
                            live.reasoning = None;
                            live.items = Transcript::stored(vec![(
                                "error".into(),
                                Item::Error {
                                    text: error_text(said!(
                                        "error-thread-not-opened",
                                        why = e.to_string()
                                    )),
                                },
                            )]);
                            live.revision += 1;
                            cx.notify();
                        });
                    }
                },
            );
        m.followed.insert(
            thread,
            Followed {
                quiet,
                _opening: Some(opening),
                ..Followed::default()
            },
        );
        let live = self.live.entry(id.to_string()).or_default();
        live.loading = !live.loaded;
    }

    /// Why machine `host` can't be asked anything now (`None`: it can). A request made while it
    /// is out of reach would be held (the client has no timeout) and go whenever it's back, long
    /// after the person has forgotten it.
    pub(crate) fn machine_unavailable_why(&self, host: &str) -> Option<Said> {
        let m = self.machines.get(host)?;
        let name = &m.entry.name;
        if m.client.is_none() {
            Some(said!("machine-not-connected", name = name))
        } else if !m.reachable() {
            Some(said!("machine-offline", name = name))
        } else {
            None
        }
    }

    /// `machine_unavailable_why`, said in a toast. True when it can't be asked (or isn't there).
    fn machine_unavailable(&mut self, host: &str, cx: &mut Context<Self>) -> bool {
        if self.machines.get(host).is_none() {
            return true;
        }
        let Some(why) = self.machine_unavailable_why(host) else {
            return false;
        };
        cx.emit(WorkspaceEvent::Toast {
            message: why.shown().into_owned(),
            undo: None,
        });
        true
    }

    /// Send `msg` (made from the thread's id on its machine) for the machine's thread `id`; a
    /// refusal is said in a toast that names `what` was tried, as a `machine-do-…` message says it.
    pub(crate) fn machine_request(
        &mut self,
        id: &str,
        what: Said,
        msg: impl FnOnce(String) -> tr::ClientMessage,
        cx: &mut Context<Self>,
    ) {
        let Some((host, tid)) = split_id(id) else {
            return;
        };
        let Some(m) = self.machines.get(host) else {
            return;
        };
        let name = m.entry.name.clone();
        if self.machine_unavailable(host, cx) {
            return;
        }
        let Some(client) = self.machines.get(host).and_then(|m| m.client.clone()) else {
            return;
        };
        let msg = msg(tid.to_string());
        cx.spawn(async move |this, cx| {
            if let Err(e) = client.request(msg).await {
                // In the machine's own words; one too old for the request is said to need a
                // newer Trek, never to be gone to.
                let message = turns::refused(&e, &name, &what, None).shown().into_owned();
                let _ = this.update(cx, |_, cx| cx.emit(WorkspaceEvent::Failure { message }));
            }
        })
        .detach();
    }

    /// A message for a machine's thread is being typed: the machine starts its agent now, where it
    /// knows how to. That it couldn't be told is no news to the user.
    pub(crate) fn machine_typing(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.machines.serves(id, tr::feature::TYPING) {
            return;
        }
        let Some((host, tid)) = split_id(id) else {
            return;
        };
        // Out of reach, it would be told once it's back, when nobody may be typing any more. One
        // that just said it's going to sleep is let go to sleep.
        let machine = (self.machines.get(host)).filter(|m| m.reachable() && !m.wake.falls_asleep());
        let Some(client) = machine.and_then(|m| m.client.clone()) else {
            return;
        };
        let thread_id = tid.to_string();
        let now = cx.background_executor().now();
        let live = self.live.entry(id.to_string()).or_default();
        let told = (live.told_typing)
            .is_some_and(|at| now.saturating_duration_since(at) < crate::workspace::TELL_TYPING);
        if told || live.turn_started.is_some() {
            return;
        }
        live.told_typing = Some(now);
        cx.background_executor()
            .spawn(async move {
                let _ = client
                    .request(tr::ClientMessage::Typing { thread_id })
                    .await;
            })
            .detach();
    }

    /// A message to a machine's thread (the composer of a thread on another machine).
    pub fn machine_send(
        &mut self,
        id: &str,
        text: String,
        images: Vec<PathBuf>,
        follow: Option<trek_core::settings::FollowUp>,
        cx: &mut Context<Self>,
    ) {
        if text.trim().is_empty() && images.is_empty() {
            return;
        }
        // Out of reach: the composer let go of the message as it was sent, so it goes back.
        if split_id(id).is_some_and(|(host, _)| self.machine_unavailable(host, cx)) {
            cx.emit(WorkspaceEvent::InsertIntoComposer(text));
            for image in images {
                cx.emit(WorkspaceEvent::AttachImage(image));
            }
            return;
        }
        let mode = follow.map(|f| match f {
            trek_core::settings::FollowUp::Steer => tr::SendMode::Steer,
            trek_core::settings::FollowUp::Queue => tr::SendMode::Queue,
        });
        // As written here, for the composer to have back if the machine doesn't take it.
        let back = (text.clone(), images.clone());
        // Files and pictures sent ahead (`files`): named by their copies there.
        let Some((host, tid)) = split_id(id) else {
            return;
        };
        let host = host.to_string();
        let Some((client, name)) = self.machine_client(&host) else {
            return;
        };
        let (text, files, inline) = self.machine_shaped(&host, &text, &images);
        let (images, left_out) = uploads(&inline);
        if !left_out.is_empty() {
            cx.emit(WorkspaceEvent::Toast {
                message: not_sent(&left_out, &name),
                undo: None,
            });
        }
        let req = tr::ClientMessage::Send(tr::SendRequest {
            thread_id: tid.to_string(),
            text,
            mode,
            images,
            consult: None,
            files,
            shows_steers: true,
        });
        cx.spawn(async move |this, cx| {
            let reply = client.request(req).await;
            let _ = this.update(cx, |ws, cx| match reply {
                // `/new` or `/clear`: the machine asks whoever sent it to open a new thread, as
                // it asks a phone. It opens here, set to start on that machine (0.4.67 dropped
                // the answer: the command did nothing).
                Ok(tr::ServerMessage::Ack { open: Some(_), .. }) => {
                    ws.navigate(Route::Draft { project: None }, cx);
                    ws.set_draft_machine(None, Some(host), cx);
                }
                Ok(_) => {}
                // Refused, or the link dropped: the composer let go of the message as it was
                // sent, so its words and pictures go back there rather than be lost (an edited
                // message most of all: its thread has already been rewound for it).
                Err(e) => {
                    let why = turns::refused(&e, &name, &said!("machine-do-send"), None);
                    cx.emit(WorkspaceEvent::Failure {
                        message: why.shown().into_owned(),
                    });
                    let (text, images) = back;
                    cx.emit(WorkspaceEvent::InsertIntoComposer(text));
                    for image in images {
                        cx.emit(WorkspaceEvent::AttachImage(image));
                    }
                }
            });
        })
        .detach();
    }

    pub fn machine_interrupt(&mut self, id: &str, cx: &mut Context<Self>) {
        // Its turn's end is the user's doing: not news for an agent that started it. (Not while
        // the machine can't be reached: the stop doesn't go then.)
        let reachable =
            split_id(id).is_some_and(|(host, _)| self.machine_unavailable_why(host).is_none());
        if reachable
            && self.machines.row_any(id).is_some_and(|r| {
                split_id(id).is_some_and(|(host, tid)| {
                    self.machines
                        .get(host)
                        .is_some_and(|m| m.entry.started.contains_key(tid))
                }) && r.run_state == tr::RunState::Working
            })
        {
            self.machines.agents.stopped_here.insert(id.to_string());
        }
        self.machine_request(
            id,
            said!("machine-do-stop"),
            |thread_id| tr::ClientMessage::Interrupt { thread_id },
            cx,
        );
    }

    /// Send now, on a message that waits to be read in a machine's thread.
    pub(crate) fn machine_steer_now(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(text) = (self.live.get(id))
            .and_then(|l| l.machine_steers.iter().find(|s| s.send_now))
            .map(|s| s.text.clone())
        else {
            return;
        };
        self.machine_request(
            id,
            said!("machine-do-send-now"),
            |thread_id| {
                tr::ClientMessage::QueueAction(tr::QueueActionRequest {
                    thread_id,
                    index: 0,
                    reset: false,
                    text,
                    action: tr::QueueAction::ReadNow,
                })
            },
            cx,
        );
    }

    /// Answer a card in a machine's thread; it leaves the screen at once (the machine says so too).
    pub fn machine_answer(
        &mut self,
        id: &str,
        request_id: &str,
        response: tr::AnswerResponse,
        cx: &mut Context<Self>,
    ) {
        // Out of reach, the card stays: answered now, it would be sent whenever the machine is back.
        if split_id(id).is_some_and(|(host, _)| self.machine_unavailable(host, cx)) {
            return;
        }
        if let Some(live) = self.live.get_mut(id) {
            live.permissions.retain(|p| p.request_id != request_id);
            live.revision += 1;
        }
        let request_id = request_id.to_string();
        self.machine_request(
            id,
            said!("machine-do-answer"),
            move |thread_id| {
                tr::ClientMessage::Answer(tr::AnswerRequest {
                    thread_id,
                    request_id,
                    response,
                })
            },
            cx,
        );
        cx.notify();
    }

    /// Whether a choice kept at the server may be picked on the card in machine thread `id`.
    pub fn machine_takes_lasting(&self, id: &str) -> bool {
        (self.machines.reachable_row(id))
            .and_then(|r| r.server.as_ref())
            .is_some_and(|ask| ask.lasting)
    }

    /// `respond` in a machine's thread: an approval's decision, or a plan kept planning, or
    /// questions skipped.
    pub fn machine_respond(
        &mut self,
        id: &str,
        request_id: &str,
        decision: trek_agents::Decision,
        cx: &mut Context<Self>,
    ) {
        let prompt = self
            .live
            .get(id)
            .and_then(|l| l.permissions.iter().find(|p| p.request_id == request_id))
            .map(|p| p.prompt.clone());
        let response = match prompt.flatten() {
            Some(trek_agents::Prompt::Plan(_)) => tr::AnswerResponse::Plan {
                approve: decision != trek_agents::Decision::Deny,
                feedback: None,
            },
            Some(trek_agents::Prompt::Questions(_)) => {
                tr::AnswerResponse::Questions { answers: vec![] }
            }
            // Declined: the machine tells its agent to carry on without it.
            Some(trek_agents::Prompt::Secret { .. }) => tr::AnswerResponse::Secret { value: None },
            // Closed, which is the one thing a plain decision does to a server's question.
            Some(trek_agents::Prompt::Server(_)) => match decision {
                trek_agents::Decision::Deny => tr::AnswerResponse::Server { answer: None },
                _ => return,
            },
            None => tr::AnswerResponse::Approval {
                decision: match decision {
                    trek_agents::Decision::Allow => tr::Decision::Allow,
                    trek_agents::Decision::AllowForSession => tr::Decision::AllowForSession,
                    trek_agents::Decision::Deny => tr::Decision::Deny,
                },
                // The card here waits for it too.
                read: true,
            },
        };
        self.machine_answer(id, request_id, response, cx);
    }

    /// The composer's model, effort, access or plan changed on a machine's thread: what changed
    /// goes to the machine (it may refuse an agent or model it doesn't have).
    pub fn machine_set_prefs(
        &mut self,
        id: &str,
        prefs: crate::workspace::Prefs,
        cx: &mut Context<Self>,
    ) {
        let Some(before) = self.thread(id).cloned() else {
            return;
        };
        let plan_before = self.live.get(id).is_some_and(|l| l.plan);
        let req = |thread_id: String| {
            tr::ClientMessage::SetPrefs(tr::PrefsRequest {
                thread_id,
                agent: (prefs.agent != before.agent).then(|| prefs.agent.key()),
                model: (prefs.model != before.model)
                    .then(|| prefs.model.clone())
                    .flatten(),
                effort: (prefs.effort != before.effort).then(|| prefs.effort.as_str().to_string()),
                access: (prefs.hand_holding != before.hand_holding)
                    .then(|| access_of(prefs.hand_holding)),
                plan: (prefs.plan != plan_before).then_some(prefs.plan),
                // Not offered on another machine's threads.
                fast: None,
                // Another machine's thread moves when asked, as it always has.
                hold: false,
            })
        };
        // Shown at once; the machine's row confirms it (or puts it back).
        if let Some((host, _)) = split_id(id)
            && let Some(t) = self
                .machines
                .get_mut(host)
                .and_then(|m| m.threads.iter_mut().find(|t| t.id == id))
        {
            t.agent = prefs.agent.clone();
            t.model = prefs.model.clone();
            t.effort = prefs.effort;
            t.hand_holding = prefs.hand_holding;
        }
        if let Some(live) = self.live.get_mut(id) {
            live.plan = prefs.plan;
        }
        self.machine_request(id, said!("machine-do-change"), req, cx);
        cx.notify();
    }

    /// Pin, settle, archive or rename a machine's thread.
    pub fn machine_thread_action(
        &mut self,
        id: &str,
        action: tr::ThreadAction,
        cx: &mut Context<Self>,
    ) {
        self.machine_request(
            id,
            said!("machine-do-thread-action"),
            move |thread_id| {
                tr::ClientMessage::ThreadAction(tr::ThreadActionRequest { thread_id, action })
            },
            cx,
        );
    }

    /// The machine the main window's draft in `project` (none: no project) starts its thread on
    /// (`None`: this Mac).
    pub fn draft_machine(&self, project: Option<&Path>) -> Option<String> {
        match project {
            Some(project) => self.project_prefs(project).machine,
            None => self.draft_machine_unfiled.clone(),
        }
        .filter(|m| self.machines.get(m).is_some())
    }

    /// The name of the machine a message sent from `scope` goes to, when it isn't this Mac's: the
    /// thread's own machine, or the one the main window's draft starts on.
    pub fn machine_named_for_send(&self, scope: &Scope) -> Option<String> {
        let host = self.machine_host_for_send(scope)?;
        self.machines.get(&host).map(|m| m.entry.name.clone())
    }

    /// Where new threads in `project` (none: no project) start: on machine `host`, or on this
    /// Mac (`None`).
    pub fn set_draft_machine(
        &mut self,
        project: Option<&Path>,
        host: Option<String>,
        cx: &mut Context<Self>,
    ) {
        match project {
            Some(project) => self.update_project_prefs(project, |p| p.machine = host, cx),
            None => self.draft_machine_unfiled = host,
        }
        cx.notify();
    }

    /// Start a thread on machine `host` in its copy of `project` (none: a thread in no project
    /// there), with the draft's choices and `text`, and open it. Said in a toast (and the message goes back to the composer) when the
    /// machine has no copy of the project or refuses.
    pub fn machine_start_thread(
        &mut self,
        host: &str,
        project: Option<PathBuf>,
        text: String,
        images: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let prefs = self.draft_prefs.clone();
        self.start_on_machine(host, project, text, images, prefs, true, cx)
    }

    /// Continue thread `id` on machine `host`: a new thread there whose first message is
    /// `markdown` (the conversation so far), framed as coming from this computer, with the same
    /// agent and model when the machine has them, in its copy of the project when it has one
    /// (else in no project). Said in a toast when the machine can't take it.
    pub fn continue_on_machine(
        &mut self,
        host: &str,
        id: &str,
        markdown: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.machines.get(host) else {
            return;
        };
        let project = self
            .thread(id)
            .and_then(|t| self.project_dir(t))
            .filter(|dir| {
                let name = self
                    .projects
                    .iter()
                    .find(|p| &p.path == dir)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                m.project_for(dir, &name).is_some()
            });
        let mut prefs = self.prefs_in(&Scope::Thread(id.to_string()));
        prefs.worktree = false;
        prefs.plan = false;
        let text = continuing_text(&crate::remote::host_info().name, markdown);
        self.start_on_machine(host, project, text, vec![], prefs, false, cx)
    }

    /// `project`'s name here, as the machine's copy would be called.
    pub(crate) fn project_name(&self, project: &Path) -> String {
        self.projects
            .iter()
            .find(|p| p.path == project)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| {
                project
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
    }

    /// Why a new thread in `project` can't start on machine `host`: it has no copy of it (`None`:
    /// it has one, or the machine isn't known).
    pub fn machine_lacks_project(&self, host: &str, project: &Path) -> Option<String> {
        let m = self.machines.get(host)?;
        let name = self.project_name(project);
        m.project_for(project, &name).is_none().then(|| {
            t!(
                "machine-lacks-project",
                project = &name,
                machine = &m.entry.name
            )
        })
    }

    /// `machine_start_thread` with `prefs` for the agent, model, effort and access; `give_back`:
    /// a message that couldn't start goes back to the composer (one typed there).
    #[allow(clippy::too_many_arguments)]
    fn start_on_machine(
        &mut self,
        host: &str,
        project: Option<PathBuf>,
        text: String,
        images: Vec<PathBuf>,
        prefs: crate::workspace::Prefs,
        give_back: bool,
        cx: &mut Context<Self>,
    ) {
        let text = text.trim().to_string();
        if text.is_empty() && images.is_empty() {
            return;
        }
        // The draft's choices go with it; one that doesn't start leaves them with the draft.
        let picked = project.clone().filter(|_| give_back);
        let picks = picked
            .as_ref()
            .and_then(|p| self.draft_picks.get(p))
            .cloned();
        let give_back = move |ws: &mut Self,
                              why: String,
                              text: String,
                              images: Vec<PathBuf>,
                              cx: &mut Context<Self>| {
            cx.emit(WorkspaceEvent::Toast {
                message: why,
                undo: None,
            });
            if give_back {
                cx.emit(WorkspaceEvent::InsertIntoComposer(text));
                // Its pictures with it, as a message to a thread that is out of reach gets them back.
                for image in images {
                    cx.emit(WorkspaceEvent::AttachImage(image));
                }
            }
            let _ = ws;
        };
        let Some(m) = self.machines.get(host) else {
            return give_back(self, t!("machine-not-paired"), text, images, cx);
        };
        let machine = m.entry.name.clone();
        if let Some(why) = self.machine_unavailable_why(host) {
            return give_back(self, why.shown().into_owned(), text, images, cx);
        }
        let Some(client) = m.client.clone() else {
            return;
        };
        // No project: the machine's own no-project thread (its home folder), named by its id "".
        let (name, project_id) = match &project {
            None => (String::new(), String::new()),
            Some(project) => {
                let name = self.project_name(project);
                let Some(project_id) = m.project_for(project, &name) else {
                    let why = self
                        .machine_lacks_project(host, project)
                        .unwrap_or_default();
                    return give_back(self, why, text, images, cx);
                };
                (name, project_id)
            }
        };
        // The draft's agent and model when the machine has them; its default agent otherwise.
        let agent = m
            .agents
            .iter()
            .find(|a| a.key == prefs.agent.key())
            .or_else(|| m.agents.first());
        let model = prefs.model.clone().filter(|id| {
            agent.is_some_and(|a| {
                a.models
                    .iter()
                    .any(|m| crate::composer::same_model(id, &m.id))
            })
        });
        let agent_key = agent
            .map(|a| a.key.clone())
            .unwrap_or_else(|| prefs.agent.key());
        let agent_ref = tr::AgentRef::new(
            agent_key.clone(),
            agent
                .map(|a| a.name.clone())
                .unwrap_or_else(|| prefs.agent.display_name()),
            agent.and_then(|a| a.logo.as_deref()),
        );
        // Files and pictures sent ahead (`files`): named by their copies there. What goes back to
        // the composer, if it doesn't start, is the message as written here.
        let (sent_text, files, inline) = self.machine_shaped(host, &text, &images);
        let (uploaded, left_out) = uploads(&inline);
        let req = tr::NewThreadRequest {
            project_id: project_id.clone(),
            agent: agent_key,
            model: model.clone(),
            text: sent_text,
            // A thread in no project has no repository to make a worktree of.
            worktree: prefs.worktree && project.is_some(),
            effort: Some(prefs.effort.as_str().to_string()),
            access: Some(access_of(prefs.hand_holding)),
            plan: prefs.plan,
            fast: false,
            images: uploaded,
            files,
            study: None,
        };
        if !left_out.is_empty() {
            cx.emit(WorkspaceEvent::Toast {
                message: not_sent(&left_out, &machine),
                undo: None,
            });
        }
        let host = host.to_string();
        cx.spawn(async move |this, cx| {
            let reply = client.request(tr::ClientMessage::NewThread(req)).await;
            let _ = this.update(cx, |ws, cx| match reply {
                Ok(tr::ServerMessage::Ack {
                    thread_id: Some(tid),
                    ..
                }) => {
                    if let (Some(project), Some(sent)) = (&picked, &picks)
                        && let Some(now) = ws.draft_picks.get_mut(project)
                    {
                        now.started(sent);
                    }
                    // Its row may come after the reply: one to show until it does.
                    if let Some(m) = ws.machines.get_mut(&host)
                        && !m.rows.iter().any(|r| r.id == tid)
                    {
                        m.rows.push(tr::ThreadSummary {
                            id: tid.clone(),
                            title: trek_core::import_title(&text),
                            project: tr::ProjectRef {
                                id: project_id,
                                name: name.clone(),
                                ..Default::default()
                            },
                            agent: agent_ref,
                            model,
                            run_state: tr::RunState::Working,
                            section: tr::Section::Working,
                            updated_at: now_ms(),
                            working_since: Some(now_ms()),
                            ..Default::default()
                        });
                        m.threads = m.rows.iter().map(|r| thread_of(&host, r)).collect();
                        ws.threads_gen += 1;
                    }
                    ws.navigate(Route::Thread(local_id(&host, &tid)), cx);
                }
                Ok(other) => give_back(
                    ws,
                    t!(
                        "machine-start-unexpected",
                        machine = &machine,
                        reply = tr_kind(&other)
                    ),
                    text,
                    images,
                    cx,
                ),
                Err(e) => give_back(
                    ws,
                    t!(
                        "machine-start-failed",
                        machine = &machine,
                        why = e.said().shown()
                    ),
                    text,
                    images,
                    cx,
                ),
            });
        })
        .detach();
    }

    /// Pair with the machine `link` points at; `machines.pairing` says how it went.
    pub fn pair_machine(&mut self, link: PairLink, cx: &mut Context<Self>) {
        if self.machines.pairing == Some(Pairing::Busy) {
            return;
        }
        let auth = Auth::Pair {
            code: link.code.clone(),
            device_id: self.machines.device_id.clone(),
            device_name: this_name(),
        };
        let client = match Client::connect(link.routes.clone(), &link.fingerprint, auth) {
            Ok(c) => c,
            Err(e) => {
                self.machines.pairing = Some(Pairing::Failed(e.said()));
                cx.notify();
                return;
            }
        };
        let Some(events) = client.events() else {
            return;
        };
        self.machines.pairing = Some(Pairing::Busy);
        cx.notify();
        let state = client.state();
        let first = link.routes.first().cloned().unwrap_or_default();
        cx.spawn(async move |this, cx| {
            // The first word from the machine: in (with its token), or why not. A machine that
            // never answers is given up on.
            let waited = trek_core::runtime()
                .spawn(async move {
                    let mut events = events;
                    let outcome = tokio::time::timeout(PAIR_WAIT, async {
                        loop {
                            match events.recv().await {
                                Some(Event::Connected { paired, .. }) => return Some(paired),
                                Some(_) => continue,
                                None => return None,
                            }
                        }
                    })
                    .await;
                    (outcome, events)
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                let (outcome, events) = match waited {
                    Ok(w) => w,
                    Err(e) => {
                        client.close();
                        ws.machines.pairing = Some(Pairing::Failed(e.to_string().into()));
                        cx.notify();
                        return;
                    }
                };
                match outcome {
                    Ok(Some(paired)) => {
                        let name = paired.host.name.clone();
                        // A machine paired again keeps the projects it was known to have.
                        let projects = ws
                            .machines
                            .get(&paired.host.id)
                            .map(|m| m.entry.projects.clone())
                            .unwrap_or_default();
                        let sent = ws
                            .machines
                            .get(&paired.host.id)
                            .map(|m| m.entry.sent.clone())
                            .unwrap_or_default();
                        // And the threads agents here started there, which they still follow.
                        let started = ws
                            .machines
                            .get(&paired.host.id)
                            .map(|m| m.entry.started.clone())
                            .unwrap_or_default();
                        let wake = ws
                            .machines
                            .get(&paired.host.id)
                            .and_then(|m| m.entry.wake.clone());
                        let entry = MachineEntry {
                            paired,
                            name: name.clone(),
                            last_seen: Some(now_ms()),
                            projects,
                            sent,
                            started,
                            wake,
                            power: None,
                        };
                        ws.add_machine(entry, Some((client, events)), cx);
                        ws.machines.save();
                        ws.machines.pairing = Some(Pairing::Done(name.clone()));
                        cx.emit(WorkspaceEvent::Toast {
                            message: t!("machine-pair-done", name = name),
                            undo: None,
                        });
                    }
                    Ok(None) => {
                        let why = match state.borrow().clone() {
                            State::Stopped(reason) => reason.said(),
                            _ => said!("machine-pair-closed"),
                        };
                        ws.machines.pairing = Some(Pairing::Failed(why));
                    }
                    Err(_) => {
                        client.close();
                        ws.machines.pairing = Some(Pairing::Failed(said!(
                            "machine-pair-no-answer",
                            address = first
                        )));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Forget machine `host`: its connection closes, its threads go from here, and it's out of
    /// `machines.json`. (The machine still lists this Mac among its devices until it's unpaired there.)
    pub fn forget_machine(&mut self, host: &str, cx: &mut Context<Self>) {
        if self.machines.get(host).is_none() {
            return;
        }
        // Agents waiting on threads of theirs there hear first, while those can still be read.
        self.machine_agents_forgotten(host, cx);
        let Some(ix) = self.machines.list.iter().position(|m| m.id() == host) else {
            return;
        };
        let m = self.machines.list.remove(ix);
        // Its token may be in the copy of a file that couldn't be read, too.
        unread_file::forget(&machines_file());
        if let Some(c) = &m.client {
            c.close();
        }
        self.schedules_shut_out(host, cx);
        let prefix = local_id(host, "");
        self.live.retain(|id, _| !id.starts_with(&prefix));
        media::forget_machine(host, cx);
        if matches!(&self.route, Route::Thread(id) if id.starts_with(&prefix)) {
            self.route = Route::Draft { project: None };
        }
        for prefs in self.settings.projects.values_mut() {
            if prefs.machine.as_deref() == Some(host) {
                prefs.machine = None;
            }
        }
        // So does a draft in no project.
        if self.draft_machine_unfiled.as_deref() == Some(host) {
            self.draft_machine_unfiled = None;
        }
        self.save_settings(cx);
        self.threads_gen += 1;
        self.machines.save();
        // The others stop being able to wake it, a last one left included.
        self.introduce_machines(cx);
        cx.notify();
    }

    /// Clone this Mac's `project` to machine `host` (`url` into `folder` there), copy `files`
    /// (paths in the project) into the clone, then start new threads in it there.
    pub fn clone_to_machine(
        &mut self,
        host: &str,
        project: PathBuf,
        url: String,
        folder: String,
        files: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.machines.get(host) else {
            return;
        };
        // Out of reach, a clone would wait for the machine, "Cloning…" for as long as that takes,
        // and start whenever it came back. One that takes this computer for a phone takes no files
        // from it: said before the clone is made, not after.
        let no_files = || m.pair_again().filter(|_| !files.is_empty());
        if let Some(why) = self.machine_unavailable_why(host).or_else(no_files) {
            self.machines.clone = Some(CloneRun {
                host: host.into(),
                folder,
                lines: vec![],
                stage: CloneStage::Failed(why),
            });
            cx.notify();
            return;
        }
        let Some(client) = m.client.clone() else {
            return;
        };
        let name = self
            .projects
            .iter()
            .find(|p| p.path == project)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| {
                project
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
        self.machines.clone = Some(CloneRun {
            host: host.into(),
            folder: folder.clone(),
            lines: vec![],
            stage: CloneStage::Cloning,
        });
        cx.notify();
        let host = host.to_string();
        let run_folder = folder.clone();
        cx.spawn(async move |this, cx| {
            // Another clone may have taken the sheet's place by now: what this one does to the
            // run (`clone_run`) is only said while it's still the one shown.
            let fail =
                |this: &gpui_kit::WeakEntity<Workspace>, cx: &mut gpui_kit::AsyncApp, why: Said| {
                    let _ = this.update(cx, |ws, cx| {
                        if let Some(run) = ws.machines.clone_run(&host, &run_folder) {
                            run.stage = CloneStage::Failed(why);
                        }
                        cx.notify();
                    });
                };
            let project_id = match client
                .clone_project(tr::CloneProjectRequest { url, folder, name })
                .await
            {
                Ok(id) => id,
                Err(e) => return fail(&this, cx, e.said()),
            };
            if !files.is_empty() {
                let _ = this.update(cx, |ws, cx| {
                    if let Some(run) = ws.machines.clone_run(&host, &run_folder) {
                        run.stage = CloneStage::Copying { files: files.len() };
                    }
                    cx.notify();
                });
                let root = project.clone();
                let read = cx
                    .background_executor()
                    .spawn(async move { clone::read_uploads(&root, &files) })
                    .await;
                let uploads = match read {
                    Ok(u) => u,
                    Err(e) => {
                        return fail(
                            &this,
                            cx,
                            said!("machine-clone-unread", why = Said::of(e.as_ref())),
                        );
                    }
                };
                if let Err(e) = client.put_files(&project_id, &uploads).await {
                    let again = this
                        .update(cx, |ws, _| {
                            ws.machines.get(&host).and_then(|m| m.pair_again())
                        })
                        .ok()
                        .flatten();
                    let why = again.unwrap_or_else(|| e.said());
                    return fail(&this, cx, said!("machine-clone-not-copied", why = why));
                }
            }
            let _ = this.update(cx, |ws, cx| {
                let Some(m) = ws.machines.get_mut(&host) else {
                    // Forgotten while it cloned: nothing to start there.
                    if let Some(run) = ws.machines.clone_run(&host, &run_folder) {
                        run.stage = CloneStage::Failed(said!("machine-clone-forgotten"));
                    }
                    cx.notify();
                    return;
                };
                m.entry
                    .projects
                    .insert(project.display().to_string(), project_id.clone());
                ws.machines.save();
                if let Some(run) = ws.machines.clone_run(&host, &run_folder) {
                    run.stage = CloneStage::Done { project_id };
                }
                ws.set_draft_machine(Some(&project), Some(host.clone()), cx);
                // What's typed in the draft goes there now: only if that is still the draft on
                // screen, not whatever else is being typed by the time a clone is done.
                if ws.route
                    == (Route::Draft {
                        project: Some(project),
                    })
                {
                    cx.emit(WorkspaceEvent::SendDraft);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The machine's home folder, as it said (`machine_info`). One that takes this computer for a
    /// phone leaves it empty.
    pub fn machine_home(&self, host: &str) -> Option<String> {
        self.machines
            .get(host)
            .and_then(|m| m.info.as_ref())
            .map(|i| i.home.clone())
            .filter(|home| !home.is_empty())
    }

    /// Whether `scope` shows a thread living on another machine.
    pub fn on_machine_in(&self, scope: &Scope) -> Option<String> {
        let id = self.thread_id_in(scope)?;
        let (host, _) = split_id(id)?;
        Some(
            self.machines
                .get(host)
                .map_or_else(|| host.to_string(), |m| m.entry.name.clone()),
        )
    }
}

/// Machine `host`'s events, handed to the workspace as they come; then why it stopped.
fn pump(
    host: String,
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    state: tokio::sync::watch::Receiver<State>,
    cx: &mut Context<Workspace>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(event) = events.recv().await {
            if this
                .update(cx, |ws, cx| ws.machine_event(&host, event, cx))
                .is_err()
            {
                return;
            }
        }
        let state = state.borrow().clone();
        let _ = this.update(cx, |ws, cx| ws.machine_stopped(&host, state, cx));
    })
}

/// Images attached to a message, as the machine takes them (JPEG and PNG; others are left out).
/// The pictures as the protocol takes them (JPEG or PNG: a GIF or WebP goes as a PNG), and the
/// names of the ones that couldn't be read, to say so.
fn uploads(images: &[PathBuf]) -> (Vec<tr::ImageUpload>, Vec<String>) {
    let mut sent = Vec::new();
    let mut left_out = Vec::new();
    for path in images {
        match upload_of(path) {
            Some(upload) => sent.push(upload),
            None => left_out.push(path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().to_string(),
            )),
        }
    }
    (sent, left_out)
}

fn upload_of(path: &Path) -> Option<tr::ImageUpload> {
    let bytes = std::fs::read(path).ok()?;
    let (mime, bytes) = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("image/jpeg", bytes)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        ("image/png", bytes)
    } else {
        let decoded = image::load_from_memory(&bytes).ok()?;
        let mut png = Vec::new();
        decoded
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .ok()?;
        ("image/png", png)
    };
    Some(tr::ImageUpload {
        mime: mime.into(),
        data: tr::base64(&bytes),
    })
}

/// "IMG_1.gif couldn't be sent to Studio."
fn not_sent(names: &[String], machine: &str) -> String {
    match names {
        [one] => t!("machine-picture-not-sent", name = one, machine = machine),
        many => t!(
            "machine-pictures-not-sent",
            count = many.len(),
            machine = machine
        ),
    }
}

fn tr_kind(msg: &tr::ServerMessage) -> String {
    serde_json::to_value(msg)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_string))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_go_to_another_machine_as_jpeg_or_png_and_the_unreadable_are_named() {
        let dir = std::env::temp_dir().join(format!("trek-uploads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbaImage::from_pixel(3, 2, image::Rgba([200, 30, 30, 255]));
        let write = |name: &str, format| {
            let path = dir.join(name);
            image::DynamicImage::ImageRgba8(img.clone())
                .save_with_format(&path, format)
                .unwrap();
            path
        };
        let png = write("a.png", image::ImageFormat::Png);
        let gif = write("b.gif", image::ImageFormat::Gif);
        let webp = write("c.webp", image::ImageFormat::WebP);
        let junk = dir.join("d.gif");
        std::fs::write(&junk, b"not a picture").unwrap();
        let (sent, left_out) = uploads(&[png, gif, webp, junk]);
        // The GIF and the WebP are sent, as PNGs the other Mac accepts.
        assert_eq!(sent.len(), 3);
        for upload in &sent {
            assert!(upload.decode().is_ok(), "{}", upload.mime);
        }
        assert_eq!(left_out, ["d.gif"]);
        assert_eq!(
            not_sent(&left_out, "Studio"),
            "d.gif couldn't be sent to Studio."
        );
        assert_eq!(
            not_sent(&["a".into(), "b".into()], "Studio"),
            "2 pictures couldn't be sent to Studio."
        );
    }

    /// A machine's item ids are positions, so a transcript sent again is another conversation
    /// under the same ids when an id names another kind of item or other words of the user's, or
    /// when what was held runs past its end (a rewind). Sent again as it was, longer, or from a
    /// later start (its earlier part comes in pages), it's the same one.
    #[test]
    fn a_transcript_sent_again_is_told_from_one_rewritten_under_the_same_ids() {
        let user = |ix: usize, text: &str| tr::Item {
            id: format!("i{ix}"),
            seq: 0,
            at: None,
            body: tr::ItemBody::User {
                text: text.into(),
                images: 0,
                aside: false,
                videos: vec![],
                image_paths: vec![],
                from: None,
            },
        };
        let answer = |ix: usize, text: &str| tr::Item {
            id: format!("i{ix}"),
            seq: 0,
            at: None,
            body: tr::ItemBody::Assistant {
                text: text.into(),
                streaming: false,
            },
        };
        let held = vec![
            user(0, "first"),
            answer(1, "one"),
            user(2, "second"),
            answer(3, "two"),
        ];
        assert!(!rewritten(&held, &held), "as it was (a reconnect)");
        let mut longer = held.clone();
        longer[3] = answer(3, "two, and more of it");
        longer.push(user(4, "third"));
        assert!(
            !rewritten(&held, &longer),
            "an answer that grew, a message more"
        );
        assert!(
            !rewritten(&held, &longer[2..]),
            "its last items alone: the rest comes in pages"
        );
        assert!(
            rewritten(&held, &held[..2]),
            "rewound: what was held runs past its end"
        );
        let edited = vec![
            user(0, "first"),
            answer(1, "one"),
            user(2, "second, edited"),
        ];
        assert!(rewritten(&held, &edited), "other words under the same id");
        let mut repictured = held.clone();
        if let tr::ItemBody::User { image_paths, .. } = &mut repictured[2].body {
            image_paths.push("/there/other.png".into());
        }
        assert!(
            rewritten(&held, &repictured),
            "the same words, another picture"
        );
        let other = vec![user(0, "first"), user(1, "another message")];
        assert!(
            rewritten(&held, &other),
            "another kind of item under the same id"
        );
        assert!(rewritten(&held, &[]), "nothing left of it");
        assert!(!rewritten(&[], &held), "nothing was held");
    }

    #[test]
    fn a_tool_running_when_its_machine_went_away_shows_as_ended() {
        let tool = |id: &str, status| {
            (
                id.to_string(),
                Item::Tool {
                    id: id.into(),
                    title: "Bash".into(),
                    detail: String::new(),
                    output: String::new(),
                    status,
                },
            )
        };
        let mut rows = vec![
            tool("a", ToolStatus::Running),
            tool("b", ToolStatus::Done),
            (
                "n".into(),
                Item::Notice {
                    text: "hello".into(),
                },
            ),
        ];
        settle_running_tools(&mut rows);
        let statuses: Vec<_> = rows
            .iter()
            .filter_map(|(_, i)| match i {
                Item::Tool { status, .. } => Some(*status),
                _ => None,
            })
            .collect();
        assert_eq!(statuses, [ToolStatus::Interrupted, ToolStatus::Done]);
    }

    #[test]
    fn machines_json_is_private_from_the_moment_it_exists() {
        let dir = std::env::temp_dir().join(format!("trek-private-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("machines.json");
        // One there already, readable by others, is replaced by one that isn't.
        std::fs::write(&path, "old").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o644))
            .unwrap();
        assert!(!trek_private::is_private(&path).unwrap());
        trek_private::write(&path, b"token").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "token");
        assert!(trek_private::is_private(&path).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn local_ids_round_trip() {
        let id = local_id("7f3c", "019a-thread");
        assert!(is_remote(&id));
        assert_eq!(split_id(&id), Some(("7f3c", "019a-thread")));
        assert_eq!(split_id("019a-thread"), None);
    }
}
