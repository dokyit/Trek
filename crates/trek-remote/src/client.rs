//! The other end of the protocol: one Trek talking to another as the iPhone app does
//! (`ios/Trek/Net/TrekClient.swift`, `docs/MULTI-MACHINE.md`).
//!
//! It dials every route the machine has (and any [`Client::also_try`] suggests) at once, the
//! earlier ones a moment ahead, and keeps the first that answers, over TLS pinned to the SHA-256
//! of the machine's certificate (nothing else is trusted, and nothing is sent before the pin
//! matched), then `pair`s with a one-time code the first time or says `hello` with its device
//! token after. Requests are matched to their replies by `id`; everything else the machine sends
//! (snapshots, rows, transcript items, request cards, clone progress) comes out of
//! [`Client::events`]. It pings every 25 s and drops a connection silent for 62 s, reconnects with
//! a backoff doubling up to 30 s (at once after [`Client::network_changed`]), subscribes again to the threads that were open once `welcome`
//! is in (not before: the machine would refuse them), and stops for good when the machine
//! refuses the token or the code, answers with another certificate on every route, or speaks
//! another protocol version.
//!
//! ```ignore
//! let client = Client::connect(routes, &fingerprint, Auth::Pair { code, device_id, device_name })?;
//! let mut events = client.events().unwrap();
//! while let Some(event) = events.recv().await {
//!     match event {
//!         Event::Connected { paired, .. } => save(paired),        // token, fingerprint, routes
//!         Event::Message(ServerMessage::Item { thread_id, item }) => { /* … */ }
//!         _ => {}
//!     }
//! }
//! let info = client.machine_info().await?;
//! client.subscribe(&thread_id, Some(200)).await?; // its `transcript` is among the events by now
//! ```
//!
//! Its futures and channels are tokio's `sync` ones, which any executor can await (GPUI's
//! included); the connection itself runs on the tokio runtime `connect` is called in, or on a
//! small one of its own when there is none.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::crypto::{
    CryptoProvider, verify_tls12_signature, verify_tls13_signature,
};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{DigitallySignedStruct, SignatureScheme};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use trek_i18n::{Said, said};

use crate::protocol::{
    CarryAsk, CarryFile, CarryMove, CarryPack, CarryPiece, CarryTake, ClientEnvelope,
    ClientMessage, CloneProjectRequest, ErrorCode, FileUpload, HostInfo, MachineInfo,
    PROTOCOL_VERSION, PutFile, PutFilesRequest, ScheduleReply, ScheduleRequest, ScheduleWhat,
    ServerEnvelope, ServerMessage, WakeInfo, WakePeer, WakePeersRequest, WakeRequest,
};

/// The largest message taken from the machine: one over it ends the connection. It's above anything
/// a machine sends ([`crate::MAX_ANSWER`]).
pub const MAX_INBOUND: usize = 16 << 20;
/// The largest message sent: the machine's own limit for what it takes.
pub const MAX_OUTBOUND: usize = 8 << 20;

const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// How a client times what it does. The defaults are the phone's.
#[derive(Debug, Clone)]
pub struct ClientOptions {
    /// How often it pings (`ping`, answered with `pong`).
    pub ping_every: Duration,
    /// A connection the machine has said nothing on for this long is dropped and made again.
    pub silence: Duration,
    /// The wait after the first failed attempt; it doubles with each one after, up to `backoff_max`.
    pub backoff_first: Duration,
    pub backoff_max: Duration,
    /// A connection that lasted this long worked. One that ended sooner, after another that did,
    /// is made again after a longer and longer wait, as after failed attempts.
    pub works_after: Duration,
    /// How long a route has to answer (TCP, TLS and the WebSocket upgrade), and the machine to
    /// answer `pair` or `hello`.
    pub connect_timeout: Duration,
    /// How far each route is dialled behind the one before it: every route is tried at once,
    /// the one that answered last a little ahead, so a dead one costs no more than this.
    pub stagger: Duration,
    /// After [`Client::network_changed`], how long a connection that was up has to answer a ping
    /// before it's taken for gone (it may have left with the old network).
    pub probe: Duration,
    /// How long a machine that rests is looked for by [`Client::look`], or when its old connection
    /// ends; and how long after such a look another may come.
    pub look: Duration,
    pub look_again: Duration,
    /// Sent with `pair` and `hello`.
    pub app_version: Option<String>,
    /// What it says it runs on, with `pair` and `hello`: this computer's OS (`macos`,
    /// `windows`), so the machine lists it as a machine; `ios` is the iPhone app's, which a
    /// stand-in phone says (Trek's capture harness, `pair-phone`).
    pub platform: Option<String>,
    /// What it says it can do, with `pair` and `hello` (`protocol::can`).
    pub can: Vec<String>,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            ping_every: Duration::from_secs(25),
            silence: Duration::from_secs(62),
            backoff_first: Duration::from_millis(500),
            backoff_max: Duration::from_secs(30),
            works_after: Duration::from_secs(10),
            connect_timeout: Duration::from_secs(10),
            stagger: Duration::from_millis(300),
            probe: Duration::from_secs(5),
            look: Duration::from_secs(20),
            look_again: Duration::from_secs(300),
            app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
            platform: Some(std::env::consts::OS.to_string()),
            can: vec![],
        }
    }
}

/// How the client authenticates.
#[derive(Clone, PartialEq, Eq)]
pub enum Auth {
    /// The first time: the code the machine shows (`ABCD-1234`), and who this is.
    Pair {
        code: String,
        device_id: String,
        device_name: String,
    },
    /// After: the device token `pair` gave.
    Hello { device_id: String, token: String },
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pair {
                device_id,
                device_name,
                ..
            } => f
                .debug_struct("Pair")
                .field("device_id", device_id)
                .field("device_name", device_name)
                .finish_non_exhaustive(),
            Self::Hello { device_id, .. } => f
                .debug_struct("Hello")
                .field("device_id", device_id)
                .finish_non_exhaustive(),
        }
    }
}

/// What to keep of a paired machine to connect to it again ([`Client::resume`]). Every
/// [`Event::Connected`] carries it as it is then (the machine's routes and features may change).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paired {
    pub device_id: String,
    /// The device token: a secret.
    pub token: String,
    /// The SHA-256 of the machine's certificate, 64 lowercase hex characters.
    pub fingerprint: String,
    pub host: HostInfo,
    /// Every `host:port` the machine answers on, the one that answered last first.
    pub routes: Vec<String>,
    /// The optional requests it serves ([`crate::protocol::feature`]).
    #[serde(default)]
    pub features: Vec<String>,
}

impl Paired {
    /// `hello` with this token.
    pub fn auth(&self) -> Auth {
        Auth::Hello {
            device_id: self.device_id.clone(),
            token: self.token.clone(),
        }
    }

    /// What shows the machine that this computer vouches for another (`crate::wake::ticket`).
    pub fn wake_ticket(&self) -> String {
        crate::wake::ticket(&crate::pairing::hash_token(&self.token))
    }

    /// Whether the machine serves `feature`.
    pub fn serves(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }
}

impl std::fmt::Debug for Paired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Paired")
            .field("device_id", &self.device_id)
            .field("fingerprint", &self.fingerprint)
            .field("host", &self.host)
            .field("routes", &self.routes)
            .field("features", &self.features)
            .finish_non_exhaustive()
    }
}

/// Where the connection stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Dialling, authenticating, or waiting to try again.
    Connecting,
    Connected,
    /// For good: a new [`Client`] is needed (after pairing again, for most reasons).
    Stopped(StopReason),
}

/// Why a client stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// The machine doesn't know the token (never paired, or revoked).
    Unauthorized(String),
    /// The pairing code was refused.
    PairingFailed(String),
    /// Every route answered with a certificate other than the pinned one.
    FingerprintMismatch { expected: String, seen: String },
    /// It speaks another protocol version.
    ProtocolMismatch(Said),
    /// [`Client::close`], or every [`Client`] dropped.
    Closed,
}

impl StopReason {
    /// The reason in words, to show in the user's language or send on in English.
    pub fn said(&self) -> Said {
        match self {
            Self::Unauthorized(why) => said!("machine-stop-unpaired", why = why),
            Self::PairingFailed(why) => said!("machine-stop-pairing", why = why),
            Self::FingerprintMismatch { expected, seen } => {
                said!("machine-stop-certificate", expected = expected, seen = seen)
            }
            Self::ProtocolMismatch(why) => said!("machine-stop-protocol", why = why),
            Self::Closed => said!("machine-stop-closed"),
        }
    }
}

impl std::fmt::Display for StopReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.said().fmt(f)
    }
}

impl std::error::Error for StopReason {}

/// What comes out of [`Client::events`].
#[derive(Debug, Clone)]
pub enum Event {
    /// Authenticated on `route`: `newly_paired` after `pair` (keep `paired`, it holds the
    /// token), else after `hello` (keep it too: the routes may have changed). Threads open
    /// before are subscribed to again right after.
    Connected {
        route: String,
        paired: Paired,
        newly_paired: bool,
    },
    /// The connection dropped; the client is connecting again. Requests in flight failed with
    /// [`ClientError::Disconnected`].
    Disconnected { reason: String },
    /// Something the machine sent unasked: `snapshot`, `thread`, `unlisted`, `thread_removed`,
    /// `item` (request cards among them), `transcript_reset`, `clone_progress`; and the
    /// `transcript` of a thread opened with [`Client::subscribe`], or answering a subscription
    /// made again after a reconnect.
    Message(ServerMessage),
}

/// A request that didn't get its reply.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientError {
    /// The machine answered `error`.
    Server {
        code: ErrorCode,
        message: String,
    },
    /// The connection dropped before the reply came (the request may or may not have been done).
    Disconnected,
    Stopped(StopReason),
    /// The message would be over [`MAX_OUTBOUND`] bytes: it wasn't sent.
    TooLarge(usize),
    /// A reply of another kind than the request takes.
    Unexpected(Said),
    /// A fingerprint that isn't a SHA-256, or no routes.
    Invalid(Said),
}

impl ClientError {
    /// The error in words, to show in the user's language or send on in English.
    pub fn said(&self) -> Said {
        match self {
            Self::Server { code, message } => format!("{code}: {message}").into(),
            Self::Disconnected => said!("machine-error-dropped"),
            Self::Stopped(why) => said!("machine-error-stopped", why = why.said()),
            Self::TooLarge(bytes) => said!("machine-error-too-large", bytes = *bytes),
            Self::Unexpected(reply) => said!("machine-error-unexpected", reply = reply),
            Self::Invalid(why) => why.clone(),
        }
    }
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.said().fmt(f)
    }
}

impl std::error::Error for ClientError {}

/// Where a request's answer goes.
enum Responder {
    /// To whoever made it ([`Client::request`]).
    Reply(oneshot::Sender<Result<ServerMessage, ClientError>>),
    /// A thread being opened ([`Client::subscribe`]): its `transcript` goes out with the events,
    /// and whoever opened it hears only that it's there, or why not.
    Opened(oneshot::Sender<Result<(), ClientError>>),
}

impl Responder {
    fn fail(self, err: ClientError) {
        match self {
            Self::Reply(tx) => {
                let _ = tx.send(Err(err));
            }
            Self::Opened(tx) => {
                let _ = tx.send(Err(err));
            }
        }
    }
}

enum Cmd {
    Request {
        msg: ClientMessage,
        reply: Responder,
    },
    /// The network changed: dial now, or check the connection that's up.
    NetworkChanged,
    /// More `host:port`s that may reach the machine.
    AlsoTry(Vec<String>),
    /// The machine sleeps: say nothing to it.
    Rest,
    /// Look for the machine for this long, resting or not.
    Rouse(Duration),
    /// Look for one that rests, if it can't say that it's awake.
    Look,
    Close,
}

/// A connection to another Trek, kept up until it's closed or the machine refuses it. Dropping
/// every handle closes it.
pub struct Client {
    cmds: mpsc::UnboundedSender<Cmd>,
    state: watch::Receiver<State>,
    events: Mutex<Option<mpsc::UnboundedReceiver<Event>>>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("state", &*self.state.borrow())
            .finish_non_exhaustive()
    }
}

fn carry_move(id: &str) -> CarryMove {
    CarryMove {
        move_id: id.to_string(),
        from: String::new(),
    }
}

impl Client {
    /// Connect to the machine at the first of `routes` (`host:port`) that answers, accepting only
    /// a certificate whose SHA-256 is `fingerprint`, and authenticate with `auth`. Returns at
    /// once; [`Client::state`] and [`Client::events`] say how it goes.
    pub fn connect(
        routes: Vec<String>,
        fingerprint: &str,
        auth: Auth,
    ) -> Result<Self, ClientError> {
        Self::connect_with(routes, fingerprint, auth, ClientOptions::default())
    }

    /// Connect again to a paired machine.
    pub fn resume(paired: &Paired) -> Result<Self, ClientError> {
        Self::connect(paired.routes.clone(), &paired.fingerprint, paired.auth())
    }

    /// [`Client::connect`] with other timings.
    pub fn connect_with(
        routes: Vec<String>,
        fingerprint: &str,
        auth: Auth,
        options: ClientOptions,
    ) -> Result<Self, ClientError> {
        let fingerprint = fingerprint.trim().to_ascii_lowercase();
        if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ClientError::Invalid(said!("machine-error-fingerprint")));
        }
        let mut clean: Vec<String> = Vec::new();
        for route in routes
            .iter()
            .map(|r| bare_route(r))
            .filter(|r| !r.is_empty())
        {
            if !clean.contains(&route) {
                clean.push(route);
            }
        }
        if clean.is_empty() {
            return Err(ClientError::Invalid(said!("machine-error-no-address")));
        }
        // Each dial makes its own; one now says whether it can be made at all.
        connector(fingerprint.clone(), Arc::default())?;
        let (cmds, cmds_rx) = mpsc::unbounded_channel();
        let (state, state_rx) = watch::channel(State::Connecting);
        let (events, events_rx) = mpsc::unbounded_channel();
        let driver = Driver {
            options,
            routes: clean,
            hints: Vec::new(),
            said: HashMap::new(),
            fingerprint,
            auth,
            cmds: cmds_rx,
            state,
            events,
            waiting: VecDeque::new(),
            open: HashMap::new(),
            next_id: 0,
            resting: false,
            look_until: None,
            looked_at: None,
            heard_at: Instant::now(),
            listening: false,
            welcomed: None,
            soon_over: 0,
            stayed_up: false,
        };
        spawn(driver.run());
        Ok(Self {
            cmds,
            state: state_rx,
            events: Mutex::new(Some(events_rx)),
        })
    }

    /// Send `msg` and wait for its reply: the machine's `error` is [`ClientError::Server`].
    /// Made while no connection is up, it goes once one is. `subscribe` and `unsubscribe` also
    /// say which threads to subscribe to again after a reconnect (to open a thread and follow
    /// it, use [`Client::subscribe`]: a `transcript` taken from here isn't in order with the
    /// events). There's no timeout: wrap it in one where it matters.
    pub async fn request(&self, msg: ClientMessage) -> Result<ServerMessage, ClientError> {
        let (reply, rx) = oneshot::channel();
        let reply = Responder::Reply(reply);
        if self.cmds.send(Cmd::Request { msg, reply }).is_err() {
            return Err(self.gone());
        }
        rx.await.unwrap_or_else(|_| Err(self.gone()))
    }

    /// Open `thread_id` and follow it: `subscribe`, for its last `limit` items (all of them
    /// without one). Its `transcript` comes out of [`Client::events`], in its place among the
    /// items the machine sends after it: handed back from here it would reach the caller by
    /// another way than they do, and one read late would be put over items newer than it. This
    /// returns once the transcript is among the events, or says why the machine refused. Made
    /// while no connection is up, it goes once one is; the connection subscribes again after a
    /// reconnect.
    pub async fn subscribe(&self, thread_id: &str, limit: Option<u32>) -> Result<(), ClientError> {
        let (reply, rx) = oneshot::channel();
        let msg = ClientMessage::Subscribe {
            thread_id: thread_id.to_string(),
            after_seq: None,
            limit,
        };
        let reply = Responder::Opened(reply);
        if self.cmds.send(Cmd::Request { msg, reply }).is_err() {
            return Err(self.gone());
        }
        rx.await.unwrap_or_else(|_| Err(self.gone()))
    }

    fn gone(&self) -> ClientError {
        match &*self.state.borrow() {
            State::Stopped(reason) => ClientError::Stopped(reason.clone()),
            _ => ClientError::Disconnected,
        }
    }

    /// Everything the machine sends unasked, and the connection's ups and downs, in order. There
    /// is one receiver: the first call takes it, later ones get `None`.
    pub fn events(&self) -> Option<mpsc::UnboundedReceiver<Event>> {
        self.events.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// Where the connection stands, now and as it changes.
    pub fn state(&self) -> watch::Receiver<State> {
        self.state.clone()
    }

    /// Close the connection for good; requests waiting fail with [`StopReason::Closed`].
    pub fn close(&self) {
        let _ = self.cmds.send(Cmd::Close);
    }

    /// This computer joined another network, or Tailscale came up: a client waiting to dial again
    /// dials now, from the start of its backoff; one dialling starts over (the routes it was
    /// trying may have left with the old network); one connected pings, and takes the connection
    /// for gone if nothing answers within [`ClientOptions::probe`].
    pub fn network_changed(&self) {
        let _ = self.cmds.send(Cmd::NetworkChanged);
    }

    /// The machine said it's going to sleep, and anything sent to it could wake it, or keep it
    /// from sleeping: from here on it isn't pinged or dialled, whatever this computer's network
    /// does. The caller hears [`Event::Disconnected`], and what's asked meanwhile waits. The old
    /// connection is only listened to, for the machine's `awake`, which ends the rest, as
    /// [`Client::rouse`] does.
    pub fn rest(&self) {
        let _ = self.cmds.send(Cmd::Rest);
    }

    /// End a rest and dial now, and again with the usual backoff for `long`; a machine that hasn't
    /// answered by then is left to rest again. A client that wasn't resting does as for
    /// [`Client::network_changed`], and never rests for it.
    pub fn rouse(&self, long: Duration) {
        let _ = self.cmds.send(Cmd::Rouse(long));
    }

    /// Look for a machine that rests, once and not for long, if its word that it's awake may not
    /// reach here: its old connection ended, or nothing came over it for a while (a sleeping Mac on
    /// Wi-Fi is heard from now and then; one that went to another network never is). Nothing
    /// happens soon after another look, as each half-wakes one that does sleep.
    pub fn look(&self) {
        let _ = self.cmds.send(Cmd::Look);
    }

    /// More `host:port`s that may reach the machine (its tailnet address, as this computer's
    /// Tailscale lists it), dialled with its routes from the next attempt on. One kept only once
    /// it answered with the pinned certificate (it then leads the routes [`Event::Connected`]
    /// carries); another certificate there never stops the client.
    pub fn also_try(&self, routes: Vec<String>) {
        let _ = self.cmds.send(Cmd::AlsoTry(routes));
    }

    /// What the machine is: name, platform, Trek's version, home folder.
    pub async fn machine_info(&self) -> Result<MachineInfo, ClientError> {
        match self.request(ClientMessage::MachineInfo).await? {
            ServerMessage::MachineInfo(info) => Ok(info),
            other => Err(unexpected(&other)),
        }
    }

    /// How the machine can be woken over the network (feature `wake`).
    pub async fn wake_info(&self) -> Result<WakeInfo, ClientError> {
        match self.request(ClientMessage::WakeInfo).await? {
            ServerMessage::WakeInfo(info) => Ok(info),
            other => Err(unexpected(&other)),
        }
    }

    /// Introduce computers this one is paired with, for the machine to wake when asked (feature
    /// `wake`): the ids of those it could wake now.
    pub async fn wake_peers(&self, peers: Vec<WakePeer>) -> Result<Vec<String>, ClientError> {
        let from = String::new();
        let req = ClientMessage::WakePeers(WakePeersRequest { peers, from });
        match self.request(req).await? {
            ServerMessage::WakePeers { can } => Ok(can),
            other => Err(unexpected(&other)),
        }
    }

    /// Have the machine wake the computer `host_id`, which [`Client::wake_peers`]
    /// introduced. Done once the packet has gone out.
    pub async fn wake(&self, host_id: &str) -> Result<(), ClientError> {
        let req = WakeRequest {
            host_id: host_id.to_string(),
            from: String::new(),
        };
        match self.request(ClientMessage::Wake(req)).await? {
            ServerMessage::Ack { .. } => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Tell the machine that somebody woke it from here, so that it stays up (feature `wake`).
    pub async fn in_use(&self) -> Result<(), ClientError> {
        match self.request(ClientMessage::InUse).await? {
            ServerMessage::Ack { .. } => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Ask the machine about a bot's schedule (feature `schedules`). Any error but
    /// [`ClientError::Server`] leaves open what it did: ask again.
    pub async fn schedule(&self, what: ScheduleWhat) -> Result<ScheduleReply, ClientError> {
        let from = String::new();
        match self
            .request(ClientMessage::Schedule(ScheduleRequest { what, from }))
            .await?
        {
            ServerMessage::Schedule(reply) => Ok(reply),
            other => Err(unexpected(&other)),
        }
    }

    /// Which of `commits` the machine's project has (feature `carry`).
    pub async fn carry_ask(
        &self,
        project_id: &str,
        commits: Vec<String>,
    ) -> Result<Vec<String>, ClientError> {
        let req = CarryAsk {
            project_id: project_id.to_string(),
            commits,
        };
        match self.request(ClientMessage::CarryAsk(req)).await? {
            ServerMessage::CarryReady { known } => Ok(known),
            other => Err(unexpected(&other)),
        }
    }

    /// Have the machine take a thread over: its id there. Any error but [`ClientError::Server`]
    /// leaves open whether it did ([`Client::carry_state`] says).
    pub async fn carry_take(&self, take: CarryTake) -> Result<String, ClientError> {
        self.thread_id(ClientMessage::CarryTake(take)).await
    }

    /// The thread move `id` made there, if it did.
    pub async fn carry_state(&self, id: &str) -> Result<String, ClientError> {
        self.thread_id(ClientMessage::CarryState(carry_move(id)))
            .await
    }

    /// Have the machine stop move `id`'s thread and pack what it did.
    pub async fn carry_back(&self, id: &str) -> Result<CarryPack, ClientError> {
        match self
            .request(ClientMessage::CarryBack(carry_move(id)))
            .await?
        {
            ServerMessage::CarryPack(pack) => Ok(pack),
            other => Err(unexpected(&other)),
        }
    }

    /// Say that move `id`'s work is in place here, and its thread with it.
    pub async fn carry_done(&self, id: &str) -> Result<(), ClientError> {
        match self
            .request(ClientMessage::CarryDone(carry_move(id)))
            .await?
        {
            ServerMessage::Ack { .. } => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Say that move `id`'s work can't be put in place here: its thread goes on there.
    pub async fn carry_stay(&self, id: &str) -> Result<(), ClientError> {
        match self
            .request(ClientMessage::CarryStay(carry_move(id)))
            .await?
        {
            ServerMessage::Ack { .. } => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Say that move `id`'s thread went on here without its work there.
    pub async fn carry_apart(&self, id: &str) -> Result<(), ClientError> {
        match self
            .request(ClientMessage::CarryApart(carry_move(id)))
            .await?
        {
            ServerMessage::Ack { .. } => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Write `file` of move `id`'s pack, `total` bytes long, to `into` (a new file, its user's
    /// alone; run it where a blocking write is fine). `progress` hears the bytes in after each
    /// piece. A machine that sends more, or stops short, is an error.
    pub async fn carry_file(
        &self,
        id: &str,
        file: CarryFile,
        total: u64,
        into: &std::path::Path,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<(), ClientError> {
        use base64::Engine as _;
        use std::io::Write as _;
        if total > crate::protocol::MAX_UPLOAD {
            return Err(ClientError::TooLarge(total as usize));
        }
        let unwritten = |e: std::io::Error| {
            ClientError::Invalid(said!("machine-error-unwritten", why = e.to_string()))
        };
        let mut out = trek_private::create_new(into).map_err(unwritten)?;
        let mut offset = 0u64;
        while offset < total {
            let piece = ClientMessage::CarryPiece(CarryPiece {
                move_id: id.to_string(),
                file,
                offset,
                from: String::new(),
            });
            let got = match self.request(piece).await? {
                ServerMessage::CarryBytes(got) if got.offset == offset => got,
                other => return Err(unexpected(&other)),
            };
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&got.data)
                .map_err(|e| {
                    ClientError::Unexpected(said!("machine-error-piece", why = e.to_string()))
                })?;
            if bytes.is_empty() || bytes.len() as u64 > total - offset {
                return Err(ClientError::Unexpected(said!("machine-error-length")));
            }
            out.write_all(&bytes).map_err(unwritten)?;
            offset += bytes.len() as u64;
            progress(offset, total);
        }
        out.sync_all().map_err(unwritten)
    }

    async fn thread_id(&self, msg: ClientMessage) -> Result<String, ClientError> {
        match self.request(msg).await? {
            ServerMessage::Ack {
                thread_id: Some(id),
                ..
            } => Ok(id),
            other => Err(unexpected(&other)),
        }
    }

    /// `git clone` on the machine; the new project's id. Git's output comes meanwhile as
    /// `clone_progress` events.
    pub async fn clone_project(&self, req: CloneProjectRequest) -> Result<String, ClientError> {
        match self.request(ClientMessage::CloneProject(req)).await? {
            ServerMessage::Ack {
                project_id: Some(id),
                ..
            } => Ok(id),
            other => Err(unexpected(&other)),
        }
    }

    /// Write `files` under the project's folder on the machine, in as many `put_files` as it
    /// takes to keep each under the size limits.
    pub async fn put_files(
        &self,
        project_id: &str,
        files: &[FileUpload],
    ) -> Result<(), ClientError> {
        // Room for the envelope and the JSON around each file.
        let budget = MAX_OUTBOUND - (64 << 10);
        let mut batch: Vec<PutFile> = Vec::new();
        let (mut size, mut raw) = (0usize, 0usize);
        for file in files {
            let put = PutFile::new(file.path.clone(), &file.bytes, Some(file.mode));
            let cost = put.bytes_b64.len() + put.path.len() * 6 + 64;
            if cost > budget || file.bytes.len() > crate::protocol::MAX_PUT_FILES {
                return Err(ClientError::TooLarge(cost));
            }
            if !batch.is_empty()
                && (size + cost > budget || raw + file.bytes.len() > crate::protocol::MAX_PUT_FILES)
            {
                self.put_batch(project_id, std::mem::take(&mut batch))
                    .await?;
                (size, raw) = (0, 0);
            }
            batch.push(put);
            size += cost;
            raw += file.bytes.len();
        }
        if !batch.is_empty() {
            self.put_batch(project_id, batch).await?;
        }
        Ok(())
    }

    /// Send the file at `path` to the machine to go with a message (feature `machine_files`), in
    /// pieces of [`crate::protocol::MAX_UPLOAD_PART`], one after another, each read from disk as it
    /// goes (run it where a blocking read is fine). `progress` hears the bytes in after each piece.
    /// Returns the upload's id (for `send.files`) and where the machine kept the file. A file over
    /// [`crate::protocol::MAX_UPLOAD`] isn't sent ([`ClientError::TooLarge`]); one that changes
    /// size while it goes stops with [`ClientError::Invalid`].
    pub async fn upload_file(
        &self,
        path: &std::path::Path,
        from: &str,
        image: bool,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<Uploaded, ClientError> {
        use crate::protocol::{MAX_UPLOAD, MAX_UPLOAD_PART, UploadPart, new_upload_id};
        use std::io::Read as _;
        let unreadable = |e: std::io::Error| {
            ClientError::Invalid(said!(
                "machine-error-unreadable",
                path = path.display().to_string(),
                why = e.to_string()
            ))
        };
        let mut file = std::fs::File::open(path).map_err(unreadable)?;
        let total = file.metadata().map_err(unreadable)?.len();
        if total > MAX_UPLOAD {
            return Err(ClientError::TooLarge(total as usize));
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        let id = new_upload_id();
        let mut offset = 0u64;
        let mut buf = vec![0u8; MAX_UPLOAD_PART.min(total.max(1)) as usize];
        loop {
            let want = (total - offset).min(MAX_UPLOAD_PART) as usize;
            file.read_exact(&mut buf[..want]).map_err(|e| {
                ClientError::Invalid(said!(
                    "machine-error-changed",
                    path = path.display().to_string(),
                    why = e.to_string()
                ))
            })?;
            let part =
                UploadPart::piece(&id, &name, total, offset, &buf[..want], Some(from), image);
            let reply = self.request(ClientMessage::UploadPart(part)).await?;
            let ServerMessage::UploadProgress(p) = reply else {
                return Err(unexpected(&reply));
            };
            offset = p.received;
            progress(offset, total);
            if p.done {
                return match p.path {
                    Some(path) => Ok(Uploaded {
                        upload_id: id,
                        path,
                    }),
                    None => Err(ClientError::Unexpected(said!("machine-error-kept-nowhere"))),
                };
            }
            if offset >= total {
                return Err(ClientError::Unexpected(said!("machine-error-not-in")));
            }
        }
    }

    async fn put_batch(&self, project_id: &str, files: Vec<PutFile>) -> Result<(), ClientError> {
        match self
            .request(ClientMessage::PutFiles(PutFilesRequest {
                project_id: project_id.to_string(),
                files,
            }))
            .await?
        {
            ServerMessage::Ack { .. } => Ok(()),
            other => Err(unexpected(&other)),
        }
    }
}

/// A file [`Client::upload_file`] sent whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    /// Its id, for `send.files` / `new_thread.files`.
    pub upload_id: String,
    /// Where the machine keeps it, as that machine writes paths.
    pub path: String,
}

fn unexpected(msg: &ServerMessage) -> ClientError {
    let mut text = serde_json::to_string(msg).unwrap_or_default();
    if text.len() > 200 {
        let mut end = 200;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    }
    ClientError::Unexpected(text.into())
}

/// `host:port` without any scheme or trailing slash typed with it.
fn bare_route(route: &str) -> String {
    let mut r = route.trim();
    for scheme in ["wss://", "ws://", "https://", "http://"] {
        if r.get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
        {
            r = &r[scheme.len()..];
        }
    }
    r.trim_end_matches('/').to_string()
}

/// Run the connection on the caller's tokio runtime, or on one of the client's own.
fn spawn(future: impl Future<Output = ()> + Send + 'static) {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => {
            handle.spawn(future);
        }
        Err(_) => {
            static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
            let runtime = RUNTIME.get_or_init(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .thread_name("trek-remote-client")
                    .enable_all()
                    .build()
                    .expect("a tokio runtime for trek-remote's client")
            });
            runtime.spawn(future);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// TLS
// ---------------------------------------------------------------------------------------------

/// Accepts exactly the certificate whose SHA-256 is `fingerprint`; remembers one it refused.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    provider: Arc<CryptoProvider>,
    rejected: Arc<Mutex<Option<String>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let seen = crate::tls::fingerprint(cert);
        if seen == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            *lock(&self.rejected) = Some(seen);
            Err(rustls::Error::General(
                "not the paired machine's certificate".into(),
            ))
        }
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn connector(
    fingerprint: String,
    rejected: Arc<Mutex<Option<String>>>,
) -> Result<TlsConnector, ClientError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| ClientError::Invalid(e.to_string().into()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned {
            fingerprint,
            provider,
            rejected,
        }))
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

pub(crate) type Ws = WebSocketStream<tokio_rustls::client::TlsStream<TcpStream>>;

/// Why a route didn't answer.
enum Failure {
    /// With another certificate (its fingerprint).
    Mismatch(String),
    Other(String),
}

impl Failure {
    /// As the log says it.
    fn said(&self) -> String {
        match self {
            Self::Mismatch(seen) => {
                format!("another certificate ({}…)", seen.get(..16).unwrap_or(seen))
            }
            Self::Other(why) => why.clone(),
        }
    }
}

/// TCP, TLS (pinned to `fingerprint`) and the WebSocket upgrade, to one route.
async fn open(route: &str, fingerprint: &str) -> Result<Ws, Failure> {
    let rejected = Arc::new(Mutex::new(None));
    let tls = connector(fingerprint.to_string(), rejected.clone())
        .map_err(|e| Failure::Other(e.to_string()))?;
    let tcp = TcpStream::connect(route)
        .await
        .map_err(|e| Failure::Other(e.to_string()))?;
    let _ = tcp.set_nodelay(true);
    let name = ServerName::try_from("trek.local").map_err(|e| Failure::Other(e.to_string()))?;
    let stream = match tls.connect(name, tcp).await {
        Ok(stream) => stream,
        Err(err) => {
            return Err(match lock(&rejected).take() {
                Some(seen) => Failure::Mismatch(seen),
                None => Failure::Other(format!("TLS: {err}")),
            });
        }
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_INBOUND))
        .max_frame_size(Some(MAX_INBOUND));
    let (ws, _) = tokio_tungstenite::client_async_with_config(
        format!("wss://{route}/"),
        stream,
        Some(config),
    )
    .await
    .map_err(|e| Failure::Other(format!("WebSocket: {e}")))?;
    Ok(ws)
}

/// [`open`], for a computer met once (`crate::wake::meet`): `None` when it doesn't answer with that
/// certificate.
pub(crate) async fn open_pinned(route: &str, fingerprint: &str) -> Option<Ws> {
    open(route, fingerprint).await.ok()
}

/// How one route did.
struct Dialled {
    ix: usize,
    /// `None`: it answered.
    failure: Option<Failure>,
    took: Duration,
}

/// Every route at once, each `stagger` behind the one before (the first is the one that
/// answered last): the first that answers (its index), and how each one dialled did. Those
/// still dialling when one answers are dropped.
async fn open_any(
    routes: Vec<String>,
    fingerprint: String,
    timeout: Duration,
    stagger: Duration,
) -> (Option<(usize, Ws)>, Vec<Dialled>) {
    let mut tries: futures_util::stream::FuturesUnordered<_> = routes
        .iter()
        .enumerate()
        .map(|(ix, route)| {
            let fingerprint = fingerprint.as_str();
            async move {
                tokio::time::sleep(stagger.saturating_mul(ix as u32)).await;
                let started = Instant::now();
                let opened = tokio::time::timeout(timeout, open(route, fingerprint))
                    .await
                    .unwrap_or_else(|_| Err(Failure::Other("no answer".into())));
                (ix, opened, started.elapsed())
            }
        })
        .collect();
    let mut dialled = Vec::new();
    while let Some((ix, opened, took)) = tries.next().await {
        match opened {
            Ok(ws) => {
                dialled.push(Dialled {
                    ix,
                    failure: None,
                    took,
                });
                return (Some((ix, ws)), dialled);
            }
            Err(failure) => dialled.push(Dialled {
                ix,
                failure: Some(failure),
                took,
            }),
        }
    }
    (None, dialled)
}

/// Whether `text` is the machine's `Pong` to the ping sent with `id`.
fn answers(text: &str, id: &str) -> bool {
    matches!(
        serde_json::from_str::<ServerEnvelope>(text),
        Ok(ServerEnvelope { msg: ServerMessage::Pong, re: Some(re) }) if re == id
    )
}

/// Whether `text` is the machine's word that it's awake.
fn says_awake(text: &str) -> bool {
    matches!(
        serde_json::from_str::<ServerEnvelope>(text),
        Ok(ServerEnvelope {
            msg: ServerMessage::Awake,
            ..
        })
    )
}

/// Waits until `at`; for ever with none.
async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn write(ws: &mut Ws, message: Message) -> Result<(), String> {
    match tokio::time::timeout(WRITE_TIMEOUT, ws.send(message)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err("writing timed out".into()),
    }
}

// ---------------------------------------------------------------------------------------------
// The connection
// ---------------------------------------------------------------------------------------------

/// A thread the caller has open, to subscribe to again after a reconnect.
#[derive(Debug, Default)]
struct OpenThread {
    /// The newest `seq` seen of it, while it's known (not after a `transcript_reset`).
    seq: Option<u64>,
    limit: Option<u32>,
}

/// A request sent and not answered yet.
struct Pending {
    /// `None` for subscriptions made again after a reconnect: their reply is an event.
    reply: Option<Responder>,
    /// The thread, for a `subscribe`.
    subscribe: Option<String>,
}

enum Ended {
    Dropped(String),
    /// [`Client::rest`].
    Rest,
    Stop(StopReason),
}

enum Authed {
    /// `paired` or `welcome`.
    Ok(ServerMessage),
    Stop(StopReason),
    Retry(String),
}

/// The most routes a client keeps (the machine's own first, then those it said before).
const MAX_ROUTES: usize = 8;

/// What the connection heard from its [`Client`] while it wasn't serving one.
enum Heard {
    Nothing,
    /// The network changed, or the machine is wanted: dial now.
    Now,
    /// [`Client::rest`]: don't.
    Rest,
    Close,
}

struct Driver {
    options: ClientOptions,
    /// The one that answered last first.
    routes: Vec<String>,
    /// [`Client::also_try`]'s, none of them in `routes`.
    hints: Vec<String>,
    /// How each route did when last dialled, as logged: a route doing as before is logged at
    /// debug only, so a machine away for a day doesn't fill the log.
    said: HashMap<String, String>,
    fingerprint: String,
    auth: Auth,
    cmds: mpsc::UnboundedReceiver<Cmd>,
    state: watch::Sender<State>,
    events: mpsc::UnboundedSender<Event>,
    /// Requests made while no connection was up, sent once one is.
    waiting: VecDeque<(ClientMessage, Responder)>,
    open: HashMap<String, OpenThread>,
    next_id: u64,
    /// The machine sleeps ([`Client::rest`]).
    resting: bool,
    /// Roused from a rest: until when to look for the machine before resting again.
    look_until: Option<Instant>,
    /// The last look nobody asked for ([`Client::look`]).
    looked_at: Option<Instant>,
    /// While it rests: when its old connection was last heard from, and whether that's still there.
    heard_at: Instant,
    listening: bool,
    /// When the machine last said welcome; `None` once the network changed since.
    welcomed: Option<Instant>,
    /// Connections in a row that ended soon after the machine's welcome.
    soon_over: u32,
    /// The machine said it was going to sleep, then that it's awake after all: a [`Client::rest`]
    /// asked for the first and heard only now is out of date.
    stayed_up: bool,
}

impl Driver {
    async fn run(mut self) {
        let reason = self.connect_loop().await;
        tracing::info!(%reason, "trek-remote client stopped");
        self.state.send_replace(State::Stopped(reason.clone()));
        for (_, reply) in self.waiting.drain(..) {
            reply.fail(ClientError::Stopped(reason.clone()));
        }
        self.cmds.close();
        while let Ok(cmd) = self.cmds.try_recv() {
            if let Cmd::Request { reply, .. } = cmd {
                reply.fail(ClientError::Stopped(reason.clone()));
            }
        }
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
    }

    /// A command while no connection is up: requests are held for later.
    fn heard(&mut self, cmd: Option<Cmd>) -> Heard {
        match cmd {
            Some(Cmd::Request { msg, reply }) => {
                self.waiting.push_back((msg, reply));
                Heard::Nothing
            }
            Some(Cmd::AlsoTry(routes)) => {
                self.also_try(routes);
                Heard::Nothing
            }
            Some(Cmd::NetworkChanged) if self.resting => Heard::Nothing,
            Some(Cmd::NetworkChanged) => Heard::Now,
            Some(Cmd::Rouse(long)) => {
                if self.resting || self.look_until.is_some() {
                    self.look_until = Some(Instant::now() + long);
                    self.resting = false;
                }
                Heard::Now
            }
            Some(Cmd::Look) => {
                let quiet = self.heard_at.elapsed() >= self.options.look_again;
                if self.resting && (!self.listening || quiet) {
                    self.look_once();
                }
                Heard::Nothing
            }
            Some(Cmd::Rest) if self.stayed_up => Heard::Nothing,
            Some(Cmd::Rest) => {
                self.resting = true;
                self.look_until = None;
                Heard::Rest
            }
            Some(Cmd::Close) | None => Heard::Close,
        }
    }

    /// End the rest for a short look, unless the last one was just now.
    fn look_once(&mut self) {
        if (self.looked_at).is_some_and(|at| at.elapsed() < self.options.look_again) {
            return;
        }
        tracing::info!("trek-remote client: looking once whether the machine is awake");
        self.looked_at = Some(Instant::now());
        self.look_until = Some(Instant::now() + self.options.look);
        self.resting = false;
    }

    /// The time to look for the machine is up.
    fn looked_enough(&self) -> bool {
        self.look_until.is_some_and(|until| Instant::now() >= until)
    }

    /// Say nothing to the machine until it's wanted or says it's awake, on the connection it had
    /// (`ws`), if that's still there. True when the client is closed.
    async fn rest(&mut self, mut ws: Option<Ws>) -> bool {
        tracing::info!("trek-remote client: the machine sleeps; resting");
        self.heard_at = Instant::now();
        self.listening = ws.is_some();
        while self.resting {
            tokio::select! {
                // Its own pings are answered as they're read: it sends them only while it's up.
                frame = async {
                    match ws.as_mut() {
                        Some(ws) => ws.next().await,
                        None => std::future::pending().await,
                    }
                } => match frame {
                    Some(Ok(Message::Text(text))) if says_awake(&text) => {
                        tracing::info!("trek-remote client: the machine is awake; dialling now");
                        self.resting = false;
                        // Told first: however the dialling goes now, it isn't asleep.
                        self.emit(Event::Message(ServerMessage::Awake));
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => {
                        ws = None;
                        self.listening = false;
                        // It may be up, and can't say so any more.
                        self.look_once();
                    }
                    Some(Ok(_)) => self.heard_at = Instant::now(),
                },
                cmd = self.cmds.recv() => if let Heard::Close = self.heard(cmd) {
                    return true;
                },
            }
        }
        false
    }

    /// [`Client::also_try`]: these in place of the ones suggested before.
    fn also_try(&mut self, routes: Vec<String>) {
        self.hints.clear();
        for route in routes.iter().map(|r| bare_route(r)) {
            if !route.is_empty() && !self.routes.contains(&route) && !self.hints.contains(&route) {
                self.hints.push(route);
            }
        }
        self.hints.truncate(MAX_ROUTES);
    }

    /// How each route dialled did, at info when it did otherwise than the last time.
    fn log_dialled(&mut self, candidates: &[String], dialled: &[Dialled]) {
        for d in dialled {
            let route = &candidates[d.ix];
            let result = d
                .failure
                .as_ref()
                .map_or_else(|| "answered".to_string(), Failure::said);
            let took_ms = d.took.as_millis() as u64;
            let hint = d.ix >= self.routes.len();
            if self.said.get(route) != Some(&result) {
                tracing::info!(route, hint, took_ms, result, "trek-remote client: dialled");
                self.said.insert(route.clone(), result);
            } else {
                tracing::debug!(route, hint, took_ms, result, "trek-remote client: dialled");
            }
        }
    }

    async fn connect_loop(&mut self) -> StopReason {
        let mut failures: u32 = 0;
        // The connection to a machine that sleeps.
        let mut kept: Option<Ws> = None;
        loop {
            if self.looked_enough() {
                self.look_until = None;
                self.resting = true;
            }
            if self.resting {
                if self.rest(kept.take()).await {
                    return StopReason::Closed;
                }
                (failures, self.soon_over) = (0, 0);
            }
            if failures > 0 {
                let shift = (failures - 1).min(16);
                let delay = self
                    .options
                    .backoff_first
                    .saturating_mul(1 << shift)
                    .min(self.options.backoff_max);
                let sleep = tokio::time::sleep(delay);
                tokio::pin!(sleep);
                let enough = until(self.look_until);
                tokio::pin!(enough);
                loop {
                    tokio::select! {
                        _ = &mut sleep => break,
                        _ = &mut enough => break,
                        cmd = self.cmds.recv() => match self.heard(cmd) {
                            Heard::Nothing => {}
                            Heard::Now => {
                                tracing::info!("trek-remote client: the network changed; dialling now");
                                (failures, self.soon_over) = (0, 0);
                                break;
                            }
                            Heard::Rest => break,
                            Heard::Close => return StopReason::Closed,
                        },
                    }
                }
            }
            if self.resting || self.looked_enough() {
                continue;
            }
            self.state.send_replace(State::Connecting);
            let candidates: Vec<String> = self.routes.iter().chain(&self.hints).cloned().collect();
            let (opened, dialled) = {
                let attempt = open_any(
                    candidates.clone(),
                    self.fingerprint.clone(),
                    self.options.connect_timeout,
                    self.options.stagger,
                );
                tokio::pin!(attempt);
                // One that answers in time is let say who it is: it's awake, or woken already.
                let enough = until(self.look_until);
                tokio::pin!(enough);
                let done = loop {
                    tokio::select! {
                        done = &mut attempt => break Some(done),
                        _ = &mut enough => break None,
                        cmd = self.cmds.recv() => match self.heard(cmd) {
                            Heard::Nothing => {}
                            // What it was dialling may have gone with the old network.
                            Heard::Now | Heard::Rest => break None,
                            Heard::Close => return StopReason::Closed,
                        },
                    }
                };
                match done {
                    Some(done) => done,
                    None => {
                        if !self.resting && !self.looked_enough() {
                            tracing::info!(
                                "trek-remote client: the network changed; dialling again"
                            );
                        }
                        (failures, self.soon_over) = (0, 0);
                        continue;
                    }
                }
            };
            self.log_dialled(&candidates, &dialled);
            let (ix, mut ws) = match opened {
                Some(opened) => opened,
                None => {
                    // Another certificate on every route of its own: the machine changed, or
                    // something poses as it. Never trust it. (With some routes merely down,
                    // another machine may just have that address on this network now: keep
                    // trying the others. A suggested route is only a guess.)
                    let own = self.routes.len();
                    let seen: Vec<&String> = dialled
                        .iter()
                        .filter(|d| d.ix < own)
                        .filter_map(|d| match &d.failure {
                            Some(Failure::Mismatch(fp)) => Some(fp),
                            _ => None,
                        })
                        .collect();
                    if seen.len() == own
                        && let Some(seen) = seen.first()
                    {
                        return StopReason::FingerprintMismatch {
                            expected: self.fingerprint.clone(),
                            seen: (*seen).clone(),
                        };
                    }
                    failures += 1;
                    continue;
                }
            };
            let route = candidates[ix].clone();
            self.routes.retain(|r| *r != route);
            self.hints.retain(|r| *r != route);
            self.routes.insert(0, route.clone());

            let reply = match authenticate(&mut ws, &self.auth, &self.options).await {
                Authed::Ok(reply) => reply,
                Authed::Stop(reason) => {
                    let _ = tokio::time::timeout(Duration::from_secs(2), ws.close(None)).await;
                    return reason;
                }
                Authed::Retry(why) => {
                    tracing::debug!(route, why, "trek-remote client: not authenticated");
                    failures += 1;
                    continue;
                }
            };
            let (protocol, token, host, features, routes) = match reply {
                ServerMessage::Paired {
                    protocol,
                    token,
                    host,
                    features,
                    routes,
                    ..
                } => (protocol, Some(token), host, features, routes),
                ServerMessage::Welcome {
                    protocol,
                    host,
                    features,
                    routes,
                    ..
                } => (protocol, None, host, features, routes),
                _ => unreachable!("authenticate returns paired or welcome"),
            };
            if protocol != PROTOCOL_VERSION {
                return StopReason::ProtocolMismatch(said!(
                    "machine-stop-protocol-versions",
                    here = PROTOCOL_VERSION,
                    there = protocol
                ));
            }
            let newly_paired = token.is_some();
            let token = match (token, &self.auth) {
                (Some(token), _) => token,
                (None, Auth::Hello { token, .. }) => token.clone(),
                (None, Auth::Pair { .. }) => {
                    return StopReason::ProtocolMismatch("`welcome` in answer to `pair`".into());
                }
            };
            let device_id = match &self.auth {
                Auth::Pair { device_id, .. } | Auth::Hello { device_id, .. } => device_id.clone(),
            };
            self.auth = Auth::Hello {
                device_id: device_id.clone(),
                token: token.clone(),
            };
            // The machine's routes as it says them now, then those it said before: a tailnet
            // address it leaves out while its Tailscale is down still reaches it once it's back.
            let mut merged = vec![route.clone()];
            for r in routes
                .iter()
                .map(|r| bare_route(r))
                .chain(self.routes.iter().cloned())
            {
                if !r.is_empty() && !merged.contains(&r) {
                    merged.push(r);
                }
            }
            merged.truncate(MAX_ROUTES);
            self.hints.retain(|h| !merged.contains(h));
            self.routes = merged;
            let paired = Paired {
                device_id,
                token,
                fingerprint: self.fingerprint.clone(),
                host,
                routes: self.routes.clone(),
                features,
            };
            tracing::info!(route, "trek-remote client connected");
            self.look_until = None;
            self.stayed_up = false;
            self.emit(Event::Connected {
                route,
                paired,
                newly_paired,
            });
            self.state.send_replace(State::Connected);

            self.welcomed = Some(Instant::now());
            match self.session(&mut ws).await {
                Ended::Stop(reason) => return reason,
                Ended::Rest => {
                    self.emit(Event::Disconnected {
                        reason: "the machine went to sleep".into(),
                    });
                    self.state.send_replace(State::Connecting);
                    kept = Some(ws);
                }
                Ended::Dropped(reason) => {
                    tracing::info!(reason, "trek-remote client: connection dropped");
                    self.emit(Event::Disconnected { reason });
                    // Not connected while it waits to dial again.
                    self.state.send_replace(State::Connecting);
                    // Straight back, after a moment; less and less often while each connection
                    // ends as soon as it's made.
                    let soon = self
                        .welcomed
                        .is_some_and(|at| at.elapsed() < self.options.works_after);
                    self.soon_over = if soon {
                        self.soon_over.saturating_add(1)
                    } else {
                        0
                    };
                    failures = self.soon_over.max(1);
                }
            }
        }
    }

    /// One authenticated connection, until it drops or the client stops.
    async fn session(&mut self, ws: &mut Ws) -> Ended {
        let mut pending: HashMap<String, Pending> = HashMap::new();
        let ended = self.serve(ws, &mut pending).await;
        for (_, p) in pending {
            // A `subscribe` that was never answered: what's new since may be more than one message
            // holds, so the next connection asks for the thread's end, whole.
            // (One that went to sleep first is asked as before: whole, it would count as somebody
            // opening the thread, and keep the machine up.)
            if !matches!(ended, Ended::Rest)
                && let Some(t) = p.subscribe.and_then(|id| self.open.get_mut(&id))
            {
                t.seq = None;
            }
            if let Some(reply) = p.reply {
                reply.fail(match &ended {
                    Ended::Stop(reason) => ClientError::Stopped(reason.clone()),
                    Ended::Dropped(_) | Ended::Rest => ClientError::Disconnected,
                });
            }
        }
        ended
    }

    async fn serve(&mut self, ws: &mut Ws, pending: &mut HashMap<String, Pending>) -> Ended {
        // The threads open before, again: now, with `welcome` in (the machine refuses anything
        // before it), and from where they were (or whole: `session`).
        let again: Vec<ClientMessage> = self
            .open
            .iter()
            .map(|(id, t)| ClientMessage::Subscribe {
                thread_id: id.clone(),
                after_seq: t.seq,
                limit: t.limit,
            })
            .collect();
        for msg in again {
            if let Err(err) = self.send(ws, pending, msg, None).await {
                return Ended::Dropped(err);
            }
        }
        // Then what was asked while no connection was up.
        while let Some((msg, reply)) = self.waiting.pop_front() {
            if let Err(err) = self.send(ws, pending, msg, Some(reply)).await {
                return Ended::Dropped(err);
            }
        }

        let every = self.options.ping_every;
        let mut ping = tokio::time::interval_at(Instant::now() + every, every);
        ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut heard = Instant::now();
        // Set by a network change: when the connection must have answered by. Only the answer to
        // the ping the change sent (`probe_id`) clears it: a message the machine sent before the
        // change can still be on its way, and says nothing about the connection now.
        let mut probe: Option<Instant> = None;
        let mut probes = 0u64;
        let mut probe_id = String::new();
        let never = Instant::now() + Duration::from_secs(365 * 24 * 3600);
        loop {
            tokio::select! {
                frame = ws.next() => {
                    heard = Instant::now();
                    if probe.is_some()
                        && let Some(Ok(Message::Text(text))) = &frame
                        && answers(text, &probe_id)
                    {
                        probe = None;
                    }
                    match frame {
                        None => return Ended::Dropped("closed".into()),
                        Some(Err(err)) => return Ended::Dropped(err.to_string()),
                        Some(Ok(Message::Close(frame))) => {
                            return Ended::Dropped(frame.map(|f| f.reason.to_string()).filter(|r| !r.is_empty()).unwrap_or_else(|| "closed".into()));
                        }
                        Some(Ok(Message::Text(text))) => {
                            if let Some(ended) = self.receive(&text, pending) {
                                if let Ended::Stop(_) = ended {
                                    let _ = tokio::time::timeout(Duration::from_secs(2), ws.close(None)).await;
                                }
                                return ended;
                            }
                        }
                        Some(Ok(_)) => {}
                    }
                }
                cmd = self.cmds.recv() => match cmd {
                    Some(Cmd::Request { msg, reply }) => {
                        if let Err(err) = self.send(ws, pending, msg, Some(reply)).await {
                            return Ended::Dropped(err);
                        }
                    }
                    Some(Cmd::AlsoTry(routes)) => self.also_try(routes),
                    Some(Cmd::Look) => {}
                    Some(Cmd::Rest) if self.stayed_up => {}
                    Some(Cmd::Rest) => {
                        self.resting = true;
                        return Ended::Rest;
                    }
                    // The connection may have left with the old network, and a dead one is
                    // otherwise only noticed after `silence`: it has `probe` to answer a ping.
                    Some(Cmd::NetworkChanged | Cmd::Rouse(_)) => {
                        // If it ends now, that's the network's doing: it isn't counted.
                        self.welcomed = None;
                        if probe.is_none() {
                            probe = Some(Instant::now() + self.options.probe);
                            probes += 1;
                            probe_id = format!("network-probe-{probes}");
                            let ping = serde_json::to_string(&ClientEnvelope { id: Some(probe_id.clone()), msg: ClientMessage::Ping }).expect("ping serializes");
                            if let Err(err) = write(ws, Message::text(ping)).await {
                                return Ended::Dropped(err);
                            }
                        }
                    }
                    Some(Cmd::Close) | None => {
                        let _ = tokio::time::timeout(Duration::from_secs(2), ws.close(None)).await;
                        return Ended::Stop(StopReason::Closed);
                    }
                },
                _ = tokio::time::sleep_until(probe.unwrap_or(never)) => {
                    return Ended::Dropped("the machine stopped answering after the network changed".into());
                }
                _ = ping.tick() => {
                    // Writes may still go through to a machine that no longer answers: only
                    // hearing from it says it's there.
                    if heard.elapsed() > self.options.silence {
                        return Ended::Dropped("the machine stopped answering".into());
                    }
                    let ping = serde_json::to_string(&ClientEnvelope { id: None, msg: ClientMessage::Ping }).expect("ping serializes");
                    if let Err(err) = write(ws, Message::text(ping)).await {
                        return Ended::Dropped(err);
                    }
                }
            }
        }
    }

    /// Send a request with a fresh id.
    async fn send(
        &mut self,
        ws: &mut Ws,
        pending: &mut HashMap<String, Pending>,
        msg: ClientMessage,
        reply: Option<Responder>,
    ) -> Result<(), String> {
        self.next_id += 1;
        let id = format!("c{}", self.next_id);
        let (subscribe, limit, unsubscribe) = match &msg {
            ClientMessage::Subscribe {
                thread_id, limit, ..
            } => (Some(thread_id.clone()), *limit, None),
            ClientMessage::Unsubscribe { thread_id } => (None, None, Some(thread_id.clone())),
            _ => (None, None, None),
        };
        let text = serde_json::to_string(&ClientEnvelope {
            id: Some(id.clone()),
            msg,
        })
        .expect("client messages always serialize");
        if text.len() > MAX_OUTBOUND {
            if let Some(reply) = reply {
                reply.fail(ClientError::TooLarge(text.len()));
            }
            return Ok(());
        }
        if let Some(thread_id) = &subscribe {
            self.open.entry(thread_id.clone()).or_default().limit = limit;
        }
        if let Some(thread_id) = unsubscribe {
            self.open.remove(&thread_id);
        }
        pending.insert(id, Pending { reply, subscribe });
        write(ws, Message::text(text)).await
    }

    /// A message from the machine: a reply goes to its request, the rest out as events. (The
    /// `Pong` to a network change's ping has no request waiting: it only ends the probe.)
    fn receive(&mut self, text: &str, pending: &mut HashMap<String, Pending>) -> Option<Ended> {
        let ServerEnvelope { msg, re } = match serde_json::from_str::<ServerEnvelope>(text) {
            Ok(envelope) => envelope,
            Err(err) => {
                // Something newer than this Trek knows: skipped, as the phone skips it.
                tracing::debug!(%err, "trek-remote client: a message it doesn't know");
                return None;
            }
        };
        if let Some(p) = re.as_deref().and_then(|re| pending.remove(re)) {
            if let Some(thread_id) = &p.subscribe {
                match &msg {
                    ServerMessage::Transcript { seq, .. } => {
                        if let Some(t) = self.open.get_mut(thread_id) {
                            t.seq = Some(*seq);
                        }
                    }
                    ServerMessage::Error { .. } => {
                        self.open.remove(thread_id);
                    }
                    _ => {}
                }
            }
            match (p.reply, msg) {
                (Some(reply), ServerMessage::Error { code, message }) => {
                    reply.fail(ClientError::Server { code, message });
                }
                (Some(Responder::Reply(reply)), msg) => {
                    let _ = reply.send(Ok(msg));
                }
                // The transcript first, in its place among the events; then the word that it's
                // there.
                (Some(Responder::Opened(opened)), msg) => {
                    self.emit(Event::Message(msg));
                    let _ = opened.send(Ok(()));
                }
                (None, msg) => self.emit(Event::Message(msg)),
            }
            return None;
        }
        match &msg {
            ServerMessage::Pong => return None,
            // Revoked while connected.
            ServerMessage::Error {
                code: ErrorCode::Unauthorized,
                message,
            } => return Some(Ended::Stop(StopReason::Unauthorized(message.clone()))),
            ServerMessage::Item { thread_id, item } => {
                if let Some(seq) = self.open.get_mut(thread_id).and_then(|t| t.seq.as_mut()) {
                    *seq = (*seq).max(item.seq);
                }
            }
            ServerMessage::TranscriptReset { thread_id } => {
                if let Some(t) = self.open.get_mut(thread_id) {
                    t.seq = None;
                }
            }
            ServerMessage::ThreadRemoved { thread_id } => {
                self.open.remove(thread_id);
            }
            ServerMessage::GoingToSleep { .. } => self.stayed_up = false,
            ServerMessage::Awake => self.stayed_up = true,
            _ => {}
        }
        self.emit(Event::Message(msg));
        None
    }
}

/// Send `pair` or `hello` and wait for `paired` or `welcome`.
async fn authenticate(ws: &mut Ws, auth: &Auth, options: &ClientOptions) -> Authed {
    let msg = match auth.clone() {
        Auth::Pair {
            code,
            device_id,
            device_name,
        } => ClientMessage::Pair {
            protocol: PROTOCOL_VERSION,
            code,
            device_id,
            device_name,
            app_version: options.app_version.clone(),
            platform: options.platform.clone(),
            can: options.can.clone(),
        },
        Auth::Hello { device_id, token } => ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            device_id,
            token,
            app_version: options.app_version.clone(),
            platform: options.platform.clone(),
            can: options.can.clone(),
        },
    };
    let text = serde_json::to_string(&ClientEnvelope {
        id: Some("auth".into()),
        msg,
    })
    .expect("client messages always serialize");
    if let Err(err) = write(ws, Message::text(text)).await {
        return Authed::Retry(err);
    }
    let answer = async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Text(text))) => {
                    let Ok(envelope) = serde_json::from_str::<ServerEnvelope>(&text) else {
                        continue;
                    };
                    match envelope.msg {
                        msg @ (ServerMessage::Paired { .. } | ServerMessage::Welcome { .. }) => {
                            return Authed::Ok(msg);
                        }
                        ServerMessage::Error { code, message } => {
                            return match code {
                                ErrorCode::Unauthorized => {
                                    Authed::Stop(StopReason::Unauthorized(message))
                                }
                                ErrorCode::PairingFailed => {
                                    Authed::Stop(StopReason::PairingFailed(message))
                                }
                                ErrorCode::UnsupportedProtocol => {
                                    Authed::Stop(StopReason::ProtocolMismatch(message.into()))
                                }
                                // Rate limited, a device list the machine couldn't save…: again later.
                                code => Authed::Retry(format!("{code}: {message}")),
                            };
                        }
                        _ => continue,
                    }
                }
                Some(Ok(Message::Close(_))) | None => {
                    return Authed::Retry("closed before answering".into());
                }
                Some(Err(err)) => return Authed::Retry(err.to_string()),
                Some(Ok(_)) => continue,
            }
        }
    };
    tokio::time::timeout(options.connect_timeout, answer)
        .await
        .unwrap_or_else(|_| Authed::Retry("no answer to pair or hello".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_lose_their_scheme() {
        assert_eq!(
            bare_route(" wss://studio.local:7420/ "),
            "studio.local:7420"
        );
        assert_eq!(bare_route("HTTP://10.0.0.2:7420"), "10.0.0.2:7420");
        assert_eq!(bare_route("[fd00::1]:7420"), "[fd00::1]:7420");
        for odd in [
            "ü",
            "ß",
            "İ",
            "u\u{308}",
            "xn--bcher-kva",
            "ש",
            "م",
            "本",
            "🏠",
            "👩‍💻",
        ] {
            for before in 0..12 {
                let name = format!("{}{odd}{odd}.local:7420", "a".repeat(before));
                for scheme in ["", "http://", "wss://", "HTTPS://"] {
                    assert_eq!(bare_route(&format!("{scheme}{name}/")), name);
                }
            }
        }
    }

    #[test]
    fn a_fingerprint_must_be_a_sha256_and_a_route_given() {
        let auth = Auth::Hello {
            device_id: "a".into(),
            token: "t".into(),
        };
        let err = Client::connect(vec!["127.0.0.1:1".into()], "abcd", auth.clone()).unwrap_err();
        assert!(matches!(err, ClientError::Invalid(_)));
        let err = Client::connect(vec![" ".into()], &"a".repeat(64), auth).unwrap_err();
        assert!(matches!(err, ClientError::Invalid(_)));
    }

    #[test]
    fn secrets_stay_out_of_debug() {
        let auth = Auth::Hello {
            device_id: "a".into(),
            token: "s3cret".into(),
        };
        assert!(!format!("{auth:?}").contains("s3cret"));
        let paired = Paired {
            device_id: "a".into(),
            token: "s3cret".into(),
            fingerprint: "f".into(),
            host: HostInfo {
                id: "h".into(),
                name: "Studio".into(),
                version: "0".into(),
            },
            routes: vec![],
            features: vec![],
        };
        assert!(!format!("{paired:?}").contains("s3cret"));
    }
}
