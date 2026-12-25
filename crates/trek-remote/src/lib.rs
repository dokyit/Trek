//! # trek-remote
//!
//! The Mac side of Trek Mobile: a WebSocket server the iPhone app talks to. It pairs phones with
//! one-time codes, authenticates them with per-device tokens, answers their requests through a
//! [`RemoteHost`] and pushes changes to them. It knows nothing about GPUI or Trek's own types; the
//! protocol and its design live in `docs/MOBILE.md`. [`client::Client`] speaks the same protocol
//! from the other end, for one Trek driving another (`docs/MULTI-MACHINE.md`).
//!
//! ```ignore
//! let config = ServerConfig { advertise: Some("192.168.1.20:7420".into()), ..ServerConfig::new(host_info) };
//! let handle = RemoteServer::start(config, Arc::new(my_host)).await?;
//! let offer = handle.pairing_offer();          // show offer.url as a QR code, offer.code as text
//! handle.push(HostEvent::Thread(summary));      // whenever something changes
//! ```
//!
//! ## Security
//!
//! - Every connection must send `pair` (with the code shown on the Mac) or `hello` (with its
//!   device token) first, within `auth_timeout`; anything else closes it.
//! - Upgrade requests with an `Origin` header (browsers) are refused with 403.
//! - At most [`server::PRE_AUTH_TOTAL`] connections are unauthenticated at once,
//!   [`server::PRE_AUTH_PER_ADDRESS`] from one address, and each may send
//!   [`server::MAX_PRE_AUTH`] (4 KiB) before it has authenticated.
//! - Codes are single use and expire; an address that types a wrong one backs off (1 s, doubling,
//!   up to 5 min), and 100 wrong attempts from everyone burn it. Tokens are 32 random bytes;
//!   only their SHA-256 is stored, compared in constant time; revoking drops live connections.
//! - Messages from authenticated phones are capped at `max_message` (8 MiB). One connection per
//!   device.
//! - The server never answers an approval, question or plan by itself and has no timeouts on them.
//!
//! ## Integrating with Trek
//!
//! trek-app implements [`RemoteHost`] (or uses [`ChannelHost`] and drains its
//! [`HostRequest`]s on the GPUI foreground executor, replying through each request's oneshot):
//!
//! - **`snapshot`**: every thread in the `Store` that the sidebar shows, as a [`ThreadSummary`]:
//!   `section` from the sidebar's `Section` (pinned/inbox/working/snoozed/settled; snoozed threads
//!   that raise their hand are reported as `inbox`), `run_state` from `RunState`, `needs` from the
//!   thread's pending approval/question/plan, failure or usage limit (one-line text), `unseen`,
//!   `pinned`, branch/worktree, current activity line, diff stat and `updated_at`. Projects with
//!   [`project_hue`] (the chosen colour or the name hash) and [`monogram`]; agents with
//!   `AgentId::key()`, display name, default model and model list.
//! - **`transcript`**: the thread's store items mapped to [`Item`]s. Item `id`s must be stable
//!   (Trek's item id), and `seq` must be a **per-thread monotonic counter kept by the host** (not
//!   the store's positional seq): every new item *and every update of an item* takes the next
//!   value, and `Transcript::seq` is the highest one handed out. Tool rows: [`ToolKind::from_title`],
//!   output cut with [`truncate_output`], `added`/`removed` from the file change's line counts.
//!   [`RemoteHost::transcript_for`] may serve a `subscribe`'s `limit` and `after_seq` itself, and
//!   [`RemoteHost::transcript_before`] pages of earlier items (both default to cutting the whole
//!   transcript); [`RemoteHost::unwatch`] says when no phone has a thread open any more.
//! - **`turn_action`**: undo, retry, fork or rewind, as the Mac's buttons do.
//! - **`send`**: the Workspace's send for an idle thread; for a working one, `SendMode::Steer`
//!   injects into the running turn and `SendMode::Queue` queues a follow-up; `None` follows the
//!   user's follow-up setting.
//! - **`new_thread`**: create a thread in the project with the agent (`AgentId` from its key) and
//!   model (or the project's/agent's default), in a worktree when asked and the project is a repo;
//!   send `text` as its first message; return the thread id (then push `HostEvent::Thread`).
//! - **`answer`**: `AnswerResponse::Approval` → `respond(Decision)` on the pending approval
//!   (allow / allow for session / deny); `Questions` and `Plan` → `Command::Answer` for the
//!   request. An already-answered request → `HostError::conflict`; unknown → `HostError::not_found`.
//! - **`interrupt`**: `Command::Interrupt` on the thread's session.
//! - **Cards**: a PR, run or release card goes as [`ItemBody::Card`] (a [`RemoteCard`]), again
//!   under the same item id whenever it changes; **`card_action`** (feature `card_actions`)
//!   presses its Merge, Resolve conflicts or Re-run as the Mac's own buttons do.
//! - **The thread view's extras** (`thread_parity.rs`): `turn_end.verified`, `handoff`'s agents,
//!   `user.videos`, `tool.watch`, and rows' `shares_folder` and `pause`; **`media`** serves only
//!   files the thread's items name; **`context_card`** and `thread_action` `compact`;
//!   **`turn_preview`**; the limit bar's `thread_action`s; `send.consult`.
//! - **`side_chat`** (feature `side_chat`, `side_chat.rs`): the newest side chat beside a thread,
//!   or a new one started with its first message, without moving the Mac's own screen; its row
//!   goes as `HostEvent::Unlisted` while a phone has it open.
//! - **Sub-agents** (feature `sub_agent_view`, `sub_agent_view.rs`): a tool item standing for one
//!   carries `sub_agent` (Trek's own open by `thread_id`); **`sub_agent`** reads what one of the
//!   agent's own has done so far, **`sub_agent_action`** stops it or sends it a message where its
//!   agent can take one.
//! - **`mark_seen`**: clear the thread's unseen flag, as opening it on the desktop does.
//! - **Push** through [`RemoteHandle::push`]: `HostEvent::Thread` whenever a thread's row changes
//!   (state, title, needs, activity, diff stat), `ThreadRemoved` on delete/archive, `Item` for every
//!   new or changed transcript item (streaming text, tool finishing, a request resolving on the Mac:
//!   send the item with its new `state`), `TranscriptReset` after a rewind or rewrite, and a
//!   `Snapshot` when many things change at once (projects or agents added).
//! - **Settings › Mobile**: start the server with [`ServerConfig`] (`devices_path` in Trek's
//!   support folder, `advertise` = the LAN or tailnet address), show [`RemoteHandle::pairing_offer`]
//!   as a QR code, list [`RemoteHandle::devices`] with a Revoke button ([`RemoteHandle::revoke`]),
//!   toast [`ServerNotice`]s from [`RemoteHandle::notices`], and [`RemoteHandle::shutdown`] when
//!   the toggle goes off.
//! - **Machines** (feature `machines`): `machine_info` (name, platform, version, home folder);
//!   `clone_project` (`git clone` into a new folder, git's output through the
//!   [`host::CloneProgress`] it's given, then a new project; [`HostError::clone_failed`] when git
//!   fails); `put_files` (write the checked [`FileUpload`]s under the project's folder).
//! - **Waking** (feature `wake`, [`mod@wake`]): `wake_info` (its adapters), `wake_peers` and `wake`
//!   (computers a paired device introduced, woken when it asks), and `HostEvent::GoingToSleep`.

pub mod client;
pub mod host;
pub mod muse_policy;
pub mod pairing;
pub mod protocol;
pub mod server;
pub mod staff;
pub mod tls;
pub mod wake;
pub mod web;
pub mod webpush;

pub use host::{
    ChannelHost, CloneProgress, HostError, HostEvent, HostRequest, HostResult, RemoteHost, Reply,
};
pub use pairing::{DeviceInfo, DeviceRegistry, PairingError, PairingOffer, Vouch};
pub use protocol::*;
pub use server::{
    Admission, DEFAULT_PORT, LastConnection, RemoteHandle, RemoteServer, ServerConfig,
    ServerNotice, network_of,
};
pub use staff::*;
pub use tls::{KeySafe, TlsIdentity};
