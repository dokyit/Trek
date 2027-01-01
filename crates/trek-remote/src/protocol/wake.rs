//! Waking a computer that's asleep (feature `wake`, docs/MULTI-MACHINE.md, "Waking a computer").
//!
//! Machine A, paired with B, asks B while it's awake what its network adapters are (`wake_info`)
//! and keeps that. Once B is asleep, A sends the packet that wakes it, or asks another machine it's
//! paired with, C, that is awake on B's network (`wake`). C knows B's adapters because B told it:
//! A introduces B to C while all three are awake (`wake_peers`), and C asks B itself, over a
//! connection pinned to B's certificate, with a ticket only a device B has paired can make
//! (`wake_card`, `crate::wake::ticket`). C is never given an address to send to.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

use super::ClientMessage;

/// The most computers one `wake_peers` introduces, and the most routes tried for each.
pub const MAX_WAKE_PEERS: usize = 16;
pub const MAX_WAKE_ROUTES: usize = 8;
/// The most adapters kept of one computer.
pub const MAX_WAKE_ADAPTERS: usize = 8;

/// A network adapter of a computer, and the local network it's on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeAdapter {
    /// Its hardware address, `a4:83:e7:00:11:22`.
    pub mac: String,
    pub ip: Ipv4Addr,
    /// The network's prefix length: 24 for 255.255.255.0.
    pub prefix: u8,
    /// A cable, not Wi-Fi.
    #[serde(default)]
    pub wired: bool,
}

/// Whether a computer is set to be woken over the network, as far as its system says (a PC's
/// firmware setting can't be read).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeCan {
    Yes,
    /// While it's plugged in, not on battery.
    PluggedIn,
    No,
    /// It can't be told (Wi-Fi, most of Linux), or something newer than this Trek.
    #[default]
    #[serde(other)]
    Unsure,
}

/// The reply to `wake_info`: how to wake the computer that answers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WakeInfo {
    /// The adapters it's on a local network with now, never a tunnel's or a virtual one's.
    #[serde(default)]
    pub adapters: Vec<WakeAdapter>,
    #[serde(default)]
    pub can: WakeCan,
    /// What to turn on there so it can be woken, in one line, when there's something to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_on: Option<String>,
}

/// A computer the sender is paired with, introduced to another (`wake_peers`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakePeer {
    /// Its host id.
    pub id: String,
    pub name: String,
    /// The SHA-256 of its certificate, 64 hex characters.
    pub fingerprint: String,
    /// Every `host:port` it answers on.
    pub routes: Vec<String>,
    /// What shows it that the sender is paired with it (`crate::wake::ticket`).
    pub ticket: String,
    /// It said it's asleep: not to be dialled now, which could wake it. What's known of it stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asleep: bool,
}

impl std::fmt::Debug for WakePeer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WakePeer")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("routes", &self.routes)
            .finish_non_exhaustive()
    }
}

/// `wake_peers`: the computers the sender is paired with, which it may ask to have woken later.
/// It replaces what the sender introduced before. Answered with `wake_peers {can}`: the ids of
/// those this computer could send to now.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WakePeersRequest {
    pub peers: Vec<WakePeer>,
    /// The device that asks: the server's word, never the message's.
    #[serde(skip)]
    pub from: String,
}

/// `wake`: send the packet that wakes the computer `host_id`. `ack` once it has gone out
/// (whether it woke, only the computer can say), or went out a moment ago for another asker. `not_found` when the sender hasn't introduced it
/// or this computer hasn't met it, `conflict` when it isn't on its network now, `rate_limited`
/// when the sender asks too often. The message is a clause: "Couldn't wake Studio: …".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeRequest {
    /// Not `id`: that's the request's own, in the envelope.
    pub host_id: String,
    /// As in [`WakePeersRequest`].
    #[serde(skip)]
    pub from: String,
}

impl ClientMessage {
    /// Whether this is somebody at the device (or an agent of theirs) using the computer, which is
    /// what a computer the network woke stays up for. A connection alone isn't, nor what a device
    /// asks by itself: pings, what it reads on connecting, the threads it had open followed again.
    ///
    /// A list of what is, so that a message added later keeps no computer up until it's put here.
    /// `phone`: a phone's app follows a thread only while it's in front of somebody.
    pub fn is_use(&self, phone: bool) -> bool {
        match self {
            Self::Subscribe { after_seq, .. } => phone || after_seq.is_none(),
            Self::InUse
            | Self::Send(_)
            | Self::NewThread(_)
            | Self::Answer(_)
            | Self::Interrupt { .. }
            | Self::TurnAction(_)
            | Self::ThreadAction(_)
            | Self::QueueAction(_)
            | Self::CardAction(_)
            | Self::SetPrefs(_)
            | Self::StopBackground { .. }
            | Self::SideChat(_)
            | Self::SubAgentAction(_)
            | Self::AlwaysAllow(_)
            | Self::AgentThread(_)
            | Self::AgentSend(_)
            | Self::GitCommit(_)
            | Self::GitPush(_)
            | Self::GitSwitch(_)
            | Self::WorktreeMerge { .. }
            | Self::WorktreeRemove(_)
            | Self::CloneProject(_)
            | Self::PutFiles(_)
            | Self::UploadPart(_)
            | Self::AddNoteImage(_)
            | Self::CarryPiece(_)
            | Self::CarryTake(_)
            | Self::Search(_)
            | Self::CreateNote { .. }
            | Self::SaveNote(_)
            | Self::DeleteNote { .. }
            | Self::SetSettings(_)
            | Self::RuleAction(_)
            | Self::BotAction(_)
            | Self::BotAdd(_)
            | Self::BotHire(_)
            | Self::BotEdit(_)
            | Self::BotSend(_)
            | Self::ConnectionAction(_)
            | Self::PhoneSignIn(_) => true,
            _ => false,
        }
    }
}
