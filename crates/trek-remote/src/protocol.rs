//! Wire protocol v1: the JSON messages exchanged with the phone (see `docs/MOBILE.md`).
//!
//! Every message is a JSON object with a `"type"`. Client requests may carry an `"id"`; the reply
//! carries `"re"` with the same value. Keys are `snake_case`, timestamps are unix milliseconds.
//! Optional fields serialize as `null` and may be missing when deserializing.

use serde::{Deserialize, Serialize};
use trek_i18n::Said;

mod agent_threads;
mod bot_chats;
mod bot_setup;
mod cards;
mod carry;
mod catch_up;
mod composer_bars;
mod designs;
mod device_kind;
mod from_here;
mod integrations;
mod look;
mod machines;
mod paper;
mod parity;
mod phone_sign_in;
mod phone_update;
mod pull_requests;
mod rules;
mod schedules;
mod side_chat;
mod sub_agent_view;
mod thread_parity;
mod thread_truth;
mod uploads;
mod viewed;
mod wake;
pub use agent_threads::*;
pub use bot_chats::*;
pub use bot_setup::*;
pub use cards::*;
pub use carry::*;
pub use catch_up::*;
pub use composer_bars::*;
pub use designs::*;
pub use device_kind::*;
pub use from_here::*;
pub use integrations::*;
pub use look::*;
pub use machines::*;
pub use paper::*;
pub use parity::*;
pub use phone_sign_in::*;
pub use phone_update::*;
pub use pull_requests::*;
pub use rules::*;
pub use schedules::*;
pub use side_chat::*;
pub use sub_agent_view::*;
pub use thread_parity::*;
pub use thread_truth::*;
pub use uploads::*;
pub use viewed::*;
pub use wake::*;

/// The protocol version this crate speaks (`hello`/`pair` carry the phone's, `welcome`/`paired`
/// the Mac's).
pub const PROTOCOL_VERSION: u32 = 1;

// ---------------------------------------------------------------------------------------------
// Envelopes
// ---------------------------------------------------------------------------------------------

/// A message from the phone, with its optional request id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientEnvelope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(flatten)]
    pub msg: ClientMessage,
}

/// A message to the phone, with the id of the request it answers (if any).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerEnvelope {
    #[serde(flatten)]
    pub msg: ServerMessage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub re: Option<String>,
}

impl ServerEnvelope {
    /// An unsolicited message (no `re`).
    pub fn push(msg: ServerMessage) -> Self {
        Self { msg, re: None }
    }

    /// A reply to the request with id `re`.
    pub fn reply(re: Option<String>, msg: ServerMessage) -> Self {
        Self { msg, re }
    }

    /// The JSON text of this message.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("protocol messages always serialize")
    }
}

// ---------------------------------------------------------------------------------------------
// Phone -> Mac
// ---------------------------------------------------------------------------------------------

/// Messages the phone sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// First message of a new device: trade a pairing code for a device token.
    Pair {
        protocol: u32,
        code: String,
        device_id: String,
        device_name: String,
        #[serde(default)]
        app_version: Option<String>,
        /// What the app runs on: `ios` for the iPhone app, `std::env::consts::OS` for a machine.
        /// The Mac keeps it with the device (the phone updater looks for the iPhone by it).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        platform: Option<String>,
        /// What this app can do that an older one couldn't ([`can`]).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        can: Vec<String>,
    },
    /// First message of a paired device.
    Hello {
        protocol: u32,
        device_id: String,
        token: String,
        #[serde(default)]
        app_version: Option<String>,
        /// As in `Pair`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        platform: Option<String>,
        /// As in `Pair`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        can: Vec<String>,
    },
    /// In place of `hello`, from a computer that isn't paired: what this one's adapters are, for
    /// one that device `device_id`, which is paired, vouches for with its `ticket`
    /// (`crate::wake::ticket`). Answered with `wake_card`, and the connection closes.
    WakeCard {
        device_id: String,
        ticket: String,
    },
    /// Start receiving a thread's transcript.
    Subscribe {
        thread_id: String,
        #[serde(default)]
        after_seq: Option<u64>,
        /// A full transcript (`reset`) holds only the last `limit` items (`i…`), with the cards
        /// that follow them (`c…`) and every open request (`r…`); `more` says earlier ones were
        /// left out (`transcript_before` pages them in).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// Stop receiving a thread's transcript.
    Unsubscribe {
        thread_id: String,
    },
    /// The items just before `before` (an item id, `i340`), at most `limit` of them (the Mac
    /// caps it at [`MAX_PAGE`]); answered with `transcript_page`.
    TranscriptBefore {
        thread_id: String,
        before: String,
        limit: u32,
    },
    /// Undo, retry, fork or rewind, as a turn's footer and a message's actions do on the Mac.
    TurnAction(TurnActionRequest),
    /// A follow-up message to a thread.
    Send(SendRequest),
    /// Start a new thread.
    NewThread(NewThreadRequest),
    /// Answer an approval, question or plan.
    Answer(AnswerRequest),
    /// Stop a running turn.
    Interrupt {
        thread_id: String,
    },
    /// The user has seen the thread.
    MarkSeen {
        thread_id: String,
    },
    /// The user is typing a message for the thread ([`feature::TYPING`]): its agent starts now, so
    /// the message finds it ready. None of what they type goes with it.
    Typing {
        thread_id: String,
    },
    /// Change a thread's agent, model, effort, access or plan mode (as the Mac's composer does).
    SetPrefs(PrefsRequest),
    /// Pin, settle or archive a thread, or rename it.
    ThreadAction(ThreadActionRequest),
    /// Plan limits of every agent that reports them (answered with `usage`).
    Usage,
    /// The Basecamp recap (answered with `basecamp`).
    Basecamp {
        #[serde(default)]
        range: BasecampRange,
    },
    /// Every note, newest first (answered with `notes`).
    Notes,
    /// One note, whole (answered with `note`).
    Note {
        note_id: String,
    },
    /// A new note (answered with `note`).
    CreateNote {
        #[serde(default)]
        body: String,
    },
    /// Write a note (answered with `note`).
    SaveNote(SaveNoteRequest),
    /// Move a note to the notes folder's `Deleted/`.
    DeleteNote {
        note_id: String,
    },
    /// A thread's or project's git status (answered with `git_status`).
    GitStatus(GitTarget),
    /// One changed file's diff (answered with `git_diff`).
    GitDiff(GitDiffRequest),
    /// What a turn did to one of its changed files (answered with `git_diff`).
    TurnDiff(TurnDiffRequest),
    /// A tool call's output, more of it than its item carries (answered with `tool_output`).
    ToolOutput(ToolOutputRequest),
    /// Commit every change, with a message.
    GitCommit(GitCommitRequest),
    GitPush(GitTarget),
    /// Local branches (answered with `git_branches`).
    GitBranches(GitTarget),
    /// Check out another branch (not in a worktree thread, nor while the thread works).
    GitSwitch(GitSwitchRequest),
    /// Merge a worktree thread's branch into its base, in the project folder.
    WorktreeMerge {
        thread_id: String,
    },
    /// Remove a worktree thread's worktree; the thread carries on in the project folder.
    WorktreeRemove(WorktreeRemoveRequest),
    /// The slash commands a thread offers (answered with `commands`).
    Commands {
        thread_id: String,
    },
    /// The Mac's settings the phone may see and change (answered with `settings`).
    Settings,
    /// Change some of them (answered with `settings`, as they are now).
    SetSettings(SettingsChange),
    /// Application-level ping (answered with `pong`).
    Ping,
    /// Threads whose title or messages match, as the Mac's own search finds them (answered with
    /// `search_results`).
    Search(SearchRequest),
    // Parity with the Mac (`parity.rs`; the Mac lists them in `features`, see [`feature`]).
    /// Spend a granted rate-limit reset (answered with `ack` once spent).
    UseReset {
        credit_id: String,
    },
    QueueAction(QueueActionRequest),
    /// A message's image (answered with `attachment`).
    Attachment(AttachmentRequest),
    /// The end of a background task's output (answered with `background_output`).
    BackgroundOutput {
        thread_id: String,
        task_id: String,
    },
    StopBackground {
        thread_id: String,
        task_id: String,
    },
    /// An added agent's or a project's icon (answered with `icon`).
    Icon(IconRequest),
    /// One of a note's pictures (answered with `note_asset`).
    NoteAsset(NoteAssetRequest),
    /// Keep a photo with the notes (answered with `note_image`, its link).
    AddNoteImage(AddNoteImageRequest),
    /// A piece of a file kept with the notes, as it is (answered with `note_file_chunk`).
    NoteFile(NoteFileRequest),
    // One Trek driving another (`machines.rs`; the Mac lists `machines` in `features`).
    /// What this machine is (answered with `machine_info`).
    MachineInfo,
    /// `git clone` a repo into a new project (answered with `ack {project_id}`, after
    /// `clone_progress` pushes; `error {code: "clone_failed"}` when git fails).
    CloneProject(CloneProjectRequest),
    /// Write files under a project's folder (answered with `ack`).
    PutFiles(PutFilesRequest),
    /// Press one of a card's buttons (the Mac lists `card_actions` in `features`).
    CardAction(CardActionRequest),
    /// Build Trek for the iPhone on the Mac and install it (`phone_update.rs`; the Mac lists
    /// `update_phone` in `features`). Answered with `ack` once it starts, then `phone_update`
    /// pushes.
    UpdatePhone(UpdatePhoneRequest),
    // Showing a thread as the Mac does (`thread_parity.rs`; the Mac lists each in `features`).
    /// A file one of the thread's items names (answered with `media`; feature `media`).
    Media(MediaRequest),
    /// The context ring's card (answered with `context_card`; feature `context_card`).
    ContextCard {
        thread_id: String,
    },
    /// What the confirmation before an undo, retry or rewind says (answered with `turn_preview`;
    /// feature `turn_preview`).
    TurnPreview(TurnPreviewRequest),
    /// A piece of a file sent with a message (answered with `upload_progress`; feature
    /// `uploads`, `uploads.rs`).
    UploadPart(UploadPart),
    /// The side chat beside a thread: the one there is, or a new one started with its first
    /// message (answered with `side_chat`; feature `side_chat`, `side_chat.rs`).
    SideChat(SideChatRequest),
    /// What one of the agent's own sub-agents has done so far (answered with `sub_agent`;
    /// feature `sub_agent_view`, `sub_agent_view.rs`).
    SubAgent(SubAgentRequest),
    /// Stop one of the agent's own sub-agents, or send it a message (answered with `sub_agent`;
    /// feature `sub_agent_view`).
    SubAgentAction(SubAgentActionRequest),
    // What the Mac's composer and Settings gained since (`composer_bars.rs`, `rules.rs`,
    // `viewed.rs`; the Mac lists each in `features`).
    /// What a move to another agent waiting for the next message carries (answered with
    /// `switch_preview`; feature `switch_preview`).
    SwitchPreview {
        thread_id: String,
    },
    /// The user's permission rules (answered with `rules`; feature `rules`).
    Rules,
    /// Add a rule or remove one (answered with `rules`; feature `rules`).
    RuleAction(RuleActionRequest),
    /// What the rules say about a call (answered with `rule_test`; feature `rules`).
    RuleTest(RuleTestRequest),
    /// An approval card's "Add rule and allow" (answered with `ack`; feature `rules`).
    AlwaysAllow(AlwaysAllowRequest),
    /// Mark a changed file viewed, or not (answered with its folder's status; feature
    /// `diff_viewed`).
    SetViewed(SetViewedRequest),
    /// The web remote's notifications: this computer's key to subscribe with, and handing over
    /// (or taking back) the browser's subscription (answered with `web_push`; feature `web_push`).
    WebPush(WebPushRequest),
    // Bots and Connections (`integrations.rs`; features `bots` and `connections`).
    /// Every bot, and what Add offers (answered with `bots`).
    Bots,
    /// Pause, resume, remove a bot, give it its key again, take it over (answered with `bots`).
    BotAction(BotActionRequest),
    /// Check a bot's credential, or how a check that waits stands (answered with `bot_check`).
    BotCheck(BotCheckRequest),
    /// Add the bots a check found (answered with `bots`).
    BotAdd(BotAddRequest),
    /// Make one of Trek's own bots (answered with `bots`).
    BotHire(BotHireRequest),
    /// Every kind New bot offers, with what each needs (answered with `bot_kinds`).
    BotKinds,
    /// Change one of Trek's own bots (answered with `bot_page`).
    BotEdit(BotEditRequest),
    // Bots as chats (`bot_chats.rs`; feature `bot_chats`).
    /// A page of a conversation with another platform's bot (answered with `bot_chat`).
    BotChat(BotChatRequest),
    /// A message to a bot (answered with `ack`, and its thread for one of Trek's own).
    BotSend(BotSendRequest),
    /// The user is looking at a bot's chat (answered with `ack`).
    BotSeen(BotSeenRequest),
    /// A bot's page, to read (answered with `bot_page`).
    BotPage {
        bot_id: String,
    },
    /// The user's MCP servers (answered with `connections`).
    Connections,
    /// Every listed server to add (answered with `connection_catalog`).
    ConnectionCatalog,
    /// Add, remove, switch, sign in or out of a server (answered with `connections`).
    ConnectionAction(ConnectionActionRequest),
    /// Sign in to a connection on this phone (answered with `phone_sign_in`; feature
    /// `phone_sign_in`).
    PhoneSignIn(PhoneSignInRequest),
    // Another Trek's agents (`agent_threads.rs`; feature `agent_threads`).
    /// Start a thread for an agent on the computer that asks (answered with `ack {thread_id}`).
    AgentThread(AgentThreadRequest),
    /// A message from an agent on the computer that asks (answered with `agent_sent`).
    AgentSend(AgentSendRequest),
    /// How this computer can be woken over the network (feature `wake`).
    WakeInfo,
    /// The computers the sender is paired with, for this one to wake when asked (feature `wake`).
    WakePeers(WakePeersRequest),
    /// Wake one of them (feature `wake`).
    Wake(WakeRequest),
    /// Somebody at the device woke this computer just now: it stays up for them (feature `wake`;
    /// [`ClientMessage::is_use`]).
    InUse,
    // A thread carried here from another of the user's computers, and back (`carry.rs`; feature
    // `carry`).
    /// Which of these commits a project has (answered with `carry_ready`).
    CarryAsk(CarryAsk),
    /// Take a thread over (answered with `ack {thread_id}`).
    CarryTake(CarryTake),
    /// Whether a thread was taken, when the answer to `carry_take` was lost (answered with
    /// `ack {thread_id}`; `not_found`: it wasn't, and now won't be; `conflict`: it's being taken).
    CarryState(CarryMove),
    /// Stop the thread here and pack what it did (answered with `carry_pack`).
    CarryBack(CarryMove),
    /// A piece of what was packed (answered with `carry_bytes`).
    CarryPiece(CarryPiece),
    /// It's in place on the other computer, which has the thread now (answered with `ack`;
    /// `conflict`: the person had this one keep it meanwhile).
    CarryDone(CarryMove),
    /// It couldn't be put in place there: the thread goes on here (answered with `ack`).
    CarryStay(CarryMove),
    /// The thread goes on at the other computer without this one's work: it's closed here until
    /// the person has it go on here too (answered with `ack`; `not_found`: it isn't here, and
    /// won't be; `conflict`: it's being taken now, ask again).
    CarryApart(CarryMove),
    /// A bot's schedule from another of the user's computers (answered with `schedule`;
    /// `schedules.rs`, feature `schedules`).
    Schedule(ScheduleRequest),
    /// Start an agent's own sign-in on this computer, where its page or terminal opens and where
    /// what it gives stays (answered with `ack`; feature `agent_sign_in`).
    AgentSignIn {
        /// The agent's key (`claude-code`, `acp:cursor`…).
        agent: String,
    },
    // Designs, to look at (`designs.rs`; feature `designs`).
    /// Every board (answered with `designs`).
    Designs,
    /// One board (answered with `design`).
    Design(DesignRequest),
    /// A picture on a board (answered with `design_picture`).
    DesignPicture(DesignPictureRequest),
    // Pull requests, to look at (`pull_requests.rs`; feature `pull_requests`).
    /// Open the page on this connection, or look again (answered with `pull_requests`).
    PullRequests(PullRequestsRequest),
    /// Close it: no more changes come (answered with `ack`).
    PullRequestsClose,
}

/// `web_push`. Neither field: only what's set now.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WebPushRequest {
    /// Send this device's notifications here from now on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscribe: Option<crate::webpush::PushSubscription>,
    /// Stop sending this device notifications.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsubscribe: bool,
}

/// The reply to `web_push`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPushState {
    /// This computer's public key (VAPID, base64url): `applicationServerKey` for
    /// `pushManager.subscribe`.
    pub key: String,
    /// Whether this device's notifications have somewhere to go.
    pub subscribed: bool,
    /// Whether the computer sends phone notifications at all (Settings › Phone & Machines).
    pub enabled: bool,
}

impl ClientMessage {
    /// The `type` tag of this message.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Pair { .. } => "pair",
            Self::Hello { .. } => "hello",
            Self::Subscribe { .. } => "subscribe",
            Self::Unsubscribe { .. } => "unsubscribe",
            Self::TranscriptBefore { .. } => "transcript_before",
            Self::TurnAction(_) => "turn_action",
            Self::Send(_) => "send",
            Self::NewThread(_) => "new_thread",
            Self::Answer(_) => "answer",
            Self::Interrupt { .. } => "interrupt",
            Self::MarkSeen { .. } => "mark_seen",
            Self::Typing { .. } => "typing",
            Self::SetPrefs(_) => "set_prefs",
            Self::ThreadAction(_) => "thread_action",
            Self::Usage => "usage",
            Self::Basecamp { .. } => "basecamp",
            Self::Notes => "notes",
            Self::Note { .. } => "note",
            Self::CreateNote { .. } => "create_note",
            Self::SaveNote(_) => "save_note",
            Self::DeleteNote { .. } => "delete_note",
            Self::GitStatus(_) => "git_status",
            Self::GitDiff(_) => "git_diff",
            Self::TurnDiff(_) => "turn_diff",
            Self::ToolOutput(_) => "tool_output",
            Self::GitCommit(_) => "git_commit",
            Self::GitPush(_) => "git_push",
            Self::GitBranches(_) => "git_branches",
            Self::GitSwitch(_) => "git_switch",
            Self::WorktreeMerge { .. } => "worktree_merge",
            Self::WorktreeRemove(_) => "worktree_remove",
            Self::Commands { .. } => "commands",
            Self::Settings => "settings",
            Self::SetSettings(_) => "set_settings",
            Self::Ping => "ping",
            Self::Search(_) => "search",
            Self::UseReset { .. } => "use_reset",
            Self::QueueAction(_) => "queue_action",
            Self::Attachment(_) => "attachment",
            Self::BackgroundOutput { .. } => "background_output",
            Self::StopBackground { .. } => "stop_background",
            Self::Icon(_) => "icon",
            Self::NoteAsset(_) => "note_asset",
            Self::AddNoteImage(_) => "add_note_image",
            Self::NoteFile(_) => "note_file",
            Self::MachineInfo => "machine_info",
            Self::CloneProject(_) => "clone_project",
            Self::PutFiles(_) => "put_files",
            Self::CardAction(_) => "card_action",
            Self::UpdatePhone(_) => "update_phone",
            Self::Media(_) => "media",
            Self::ContextCard { .. } => "context_card",
            Self::TurnPreview(_) => "turn_preview",
            Self::UploadPart(_) => "upload_part",
            Self::SideChat(_) => "side_chat",
            Self::SubAgent(_) => "sub_agent",
            Self::SubAgentAction(_) => "sub_agent_action",
            Self::SwitchPreview { .. } => "switch_preview",
            Self::Rules => "rules",
            Self::RuleAction(_) => "rule_action",
            Self::RuleTest(_) => "rule_test",
            Self::AlwaysAllow(_) => "always_allow",
            Self::SetViewed(_) => "set_viewed",
            Self::WebPush(_) => "web_push",
            Self::Bots => "bots",
            Self::BotAction(_) => "bot_action",
            Self::BotCheck(_) => "bot_check",
            Self::BotAdd(_) => "bot_add",
            Self::BotHire(_) => "bot_hire",
            Self::BotKinds => "bot_kinds",
            Self::BotEdit(_) => "bot_edit",
            Self::BotChat(_) => "bot_chat",
            Self::BotSend(_) => "bot_send",
            Self::BotSeen(_) => "bot_seen",
            Self::BotPage { .. } => "bot_page",
            Self::Connections => "connections",
            Self::ConnectionCatalog => "connection_catalog",
            Self::ConnectionAction(_) => "connection_action",
            Self::PhoneSignIn(_) => "phone_sign_in",
            Self::AgentThread(_) => "agent_thread",
            Self::AgentSend(_) => "agent_send",
            Self::WakeCard { .. } => "wake_card",
            Self::WakeInfo => "wake_info",
            Self::WakePeers(_) => "wake_peers",
            Self::Wake(_) => "wake",
            Self::InUse => "in_use",
            Self::CarryAsk(_) => "carry_ask",
            Self::CarryTake(_) => "carry_take",
            Self::CarryState(_) => "carry_state",
            Self::CarryBack(_) => "carry_back",
            Self::CarryPiece(_) => "carry_piece",
            Self::CarryDone(_) => "carry_done",
            Self::CarryStay(_) => "carry_stay",
            Self::CarryApart(_) => "carry_apart",
            Self::Schedule(_) => "schedule",
            Self::AgentSignIn { .. } => "agent_sign_in",
            Self::Designs => "designs",
            Self::Design(_) => "design",
            Self::DesignPicture(_) => "design_picture",
            Self::PullRequests(_) => "pull_requests",
            Self::PullRequestsClose => "pull_requests_close",
        }
    }
}

impl ClientMessage {
    /// It only reads: it may be answered out of order with what the phone sends after it.
    pub fn is_query(&self) -> bool {
        matches!(
            self,
            Self::Usage
                | Self::Basecamp { .. }
                | Self::Notes
                | Self::Note { .. }
                | Self::GitStatus(_)
                | Self::GitDiff(_)
                | Self::TurnDiff(_)
                | Self::ToolOutput(_)
                | Self::GitBranches(_)
                | Self::Commands { .. }
                | Self::Settings
                | Self::TranscriptBefore { .. }
                | Self::Search(_)
                | Self::Attachment(_)
                | Self::BackgroundOutput { .. }
                | Self::Icon(_)
                | Self::NoteAsset(_)
                | Self::NoteFile(_)
                | Self::MachineInfo
                | Self::Media(_)
                | Self::ContextCard { .. }
                | Self::TurnPreview(_)
                | Self::SwitchPreview { .. }
                | Self::Rules
                | Self::RuleTest(_)
                | Self::Bots
                | Self::BotChat(_)
                | Self::BotPage { .. }
                | Self::BotKinds
                | Self::Connections
                | Self::ConnectionCatalog
                | Self::WakeInfo
                // Meeting computers that don't answer takes seconds.
                | Self::WakePeers(_)
                | Self::CarryAsk(_)
                | Self::CarryPiece(_)
                | Self::Designs
                | Self::Design(_)
                | Self::DesignPicture(_)
                | Self::PullRequests(_)
        )
    }
}

/// The most items one `transcript_before` returns.
pub const MAX_PAGE: u32 = 500;

/// The most items a device following a thread is told of one by one, at a time or catching up:
/// past it, it reads the thread's end again (`transcript_reset`, or a `transcript` sent whole).
/// Just under what the server holds for a slow connection (1,024 events), which would miss some.
pub const MAX_CATCH_UP: usize = 1_000;

/// About how many bytes of items one answer about a thread carries, whatever was asked for. A
/// socket takes 16 MB in one message (`client::MAX_INBOUND`, and the phones' the same) and a write
/// has ten seconds: a larger one ends the connection. What's left out is asked for as a page. A
/// single item is sent whatever its size (the host cuts its text to about this much).
pub const MAX_ANSWER: usize = 2 << 20;

/// How far over [`MAX_ANSWER`] the requests waiting for an answer may take it: without them the
/// user isn't asked.
const MAX_ANSWER_WITH_REQUESTS: usize = 8 << 20;

/// How many bytes `item` is on the wire.
fn encoded_len(item: &Item) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 += buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    // The comma after it too.
    serde_json::to_writer(&mut count, item).map_or(0, |()| count.0 + 1)
}

/// `items` are more than a device is told of one by one when it catches up.
pub(crate) fn too_much_to_catch_up<'a>(items: impl Iterator<Item = &'a Item>) -> bool {
    let (mut count, mut bytes) = (0, 0);
    for item in items {
        count += 1;
        bytes += encoded_len(item);
        if count > MAX_CATCH_UP || bytes > MAX_ANSWER {
            return true;
        }
    }
    false
}

/// The last of `items` (a transcript's end or a page, in order) that one answer carries
/// ([`MAX_ANSWER`]), and whether earlier ones were left out. Requests waiting for an answer come
/// first, then whole items from the newest back, each with what's attached to it.
pub(crate) fn last_that_fit(items: Vec<Item>) -> (Vec<Item>, bool) {
    let sizes: Vec<usize> = items.iter().map(encoded_len).collect();
    if sizes.iter().sum::<usize>() <= MAX_ANSWER {
        return (items, false);
    }
    let mut keep = vec![false; items.len()];
    let mut used = 0;
    for ix in (0..items.len()).rev() {
        if items[ix].body.is_open_request() && used + sizes[ix] <= MAX_ANSWER_WITH_REQUESTS {
            keep[ix] = true;
            used += sizes[ix];
        }
    }
    let rest: Vec<usize> = (0..items.len())
        .filter(|ix| !items[*ix].body.is_open_request())
        .collect();
    let (mut end, mut cut) = (rest.len(), false);
    while end > 0 {
        // An item, and what's attached to it after it.
        let start = rest[..end]
            .iter()
            .rposition(|ix| !items[*ix].body.is_attached())
            .unwrap_or(0);
        let group = &rest[start..end];
        let size: usize = group.iter().map(|ix| sizes[*ix]).sum();
        if used + size <= MAX_ANSWER {
            group.iter().for_each(|ix| keep[*ix] = true);
            used += size;
        } else if end == rest.len() {
            // The newest goes however large it is, with what of its own there's room for.
            for (n, ix) in group.iter().enumerate() {
                if n == 0 || used + sizes[*ix] <= MAX_ANSWER_WITH_REQUESTS {
                    keep[*ix] = true;
                    used += sizes[*ix];
                }
            }
        } else {
            cut = true;
            break;
        }
        end = start;
    }
    let mut keep = keep.into_iter();
    let kept = items
        .into_iter()
        .filter(|_| keep.next().unwrap_or(false))
        .collect();
    (kept, cut)
}

/// `turn_action`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnActionRequest {
    pub thread_id: String,
    /// For `undo`, `retry` and `fork`: the item that ends the turn (its `turn_end`; a turn that
    /// failed, hit a limit or was interrupted ends with that item instead). For `rewind`, and a
    /// `fork` from just before a message: one of the user's messages (`user`).
    pub item_id: String,
    pub action: TurnAction,
    /// `retry` with this model (one of the thread's agent's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Put the files back as they were when the message was sent (when Trek has them).
    #[serde(default = "yes")]
    pub restore_files: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnAction {
    /// Take back the turn (and everything after it); its message comes back in `ack.text`.
    Undo,
    /// Take back the turn and send its message again (with `model`, if given).
    Retry,
    /// A new thread with the conversation up to the end of the turn, or up to just before the
    /// message; `ack.thread_id` is the new thread (and `ack.text` the message, for a message).
    Fork,
    /// Take back the message and everything after it; it comes back in `ack.text`.
    Rewind,
}

/// What a `turn_action` did, for its `ack`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TurnActionDone {
    /// The new thread, for a fork.
    pub thread_id: Option<String>,
    /// The message taken back (for the phone's composer).
    pub text: Option<String>,
}

/// `send`: a follow-up to a thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendRequest {
    pub thread_id: String,
    pub text: String,
    /// Steer the running turn or queue after it; `None` = the Mac's follow-up setting.
    #[serde(default)]
    pub mode: Option<SendMode>,
    /// Photos attached to the message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageUpload>,
    /// Send it with consultants, as the Mac's composer does (feature `consult`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consult: Option<ConsultRequest>,
    /// Files sent up first (`upload_part`, feature `uploads`), by their upload ids: the Mac
    /// mentions each after the text (`@path`), as its composer mentions a file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Whoever sends this shows what waits in the row's `steers`, from the start: a message sent
    /// into a running turn is only there until it's read. Else it's in the transcript at once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shows_steers: bool,
}

/// A photo sent from the phone: JPEG or PNG, base64. The Mac saves it with its snapshots and
/// attaches it as the composer's photos are. Phones keep each one under about a megabyte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageUpload {
    /// `image/jpeg` or `image/png`.
    pub mime: String,
    pub data: String,
}

impl ImageUpload {
    /// The image's bytes, and the file extension it takes, if it really is a JPEG or a PNG.
    pub fn decode(&self) -> Result<(Vec<u8>, &'static str), String> {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(self.data.trim())
            .map_err(|e| format!("not base64: {e}"))?;
        // What the bytes are, not what the phone says: only photos are kept.
        let ext = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "jpg"
        } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            "png"
        } else {
            return Err("not a JPEG or PNG".into());
        };
        Ok((bytes, ext))
    }
}

/// How much a thread's agent may do without asking (the Mac's hand-holding levels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Supervised,
    AutoAcceptEdits,
    Auto,
    FullAccess,
}

/// `set_prefs`: what to change about a thread; `None` leaves it as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PrefsRequest {
    pub thread_id: String,
    /// Another agent (its key): the thread carries on with it from a recap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// `low`, `medium`, `high`, `xhigh`, `max`… as the model offers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<Access>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<bool>,
    /// Fast mode, for a model that has it ([`ModelOption::fast`]; `bad_request` for one that
    /// doesn't). Feature `fast`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast: Option<bool>,
    /// Another `agent` (or account) waits for the thread's next message, as the Mac's composer
    /// holds its pick, instead of moving now: the row's `pending_switch` says so, and the next
    /// `send` makes the move (feature `switch_preview`). A thread nothing was said in yet moves now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
}

/// `thread_action`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadActionRequest {
    pub thread_id: String,
    pub action: ThreadAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ThreadAction {
    Pin,
    Unpin,
    /// Done with it: out of the inbox.
    Settle,
    /// Back into the inbox.
    Unsettle,
    Archive,
    Rename {
        title: String,
    },
    /// Out of the inbox until `until` (ms), or until one of the Mac's presets (worked out on the
    /// Mac, in its time zone). Anything that needs the user wakes it early.
    Snooze {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preset: Option<SnoozePreset>,
    },
    /// Back from its snooze now.
    Wake,
    MarkUnread,
    /// Delete it from Trek, its sub-agents with it. Unconfirmed, the Mac refuses (`conflict`)
    /// with what its own confirmation says; sent again `confirmed`, it's gone.
    Delete {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        confirmed: bool,
    },
    /// A new title, written as the Mac's "Regenerate title" writes it.
    RegenerateTitle,
    // The limit bar over a paused thread's composer (feature `limit_actions`); `conflict` for a
    // thread that isn't paused.
    /// "Resume at reset": it carries on by itself once the limit resets.
    ResumeAtReset,
    /// Call the scheduled resume off (what was queued for it comes back to the Mac's composer).
    CancelResume,
    /// "Try again": the pause ends and what was queued for the reset goes now.
    TryAgain,
    /// Snooze the thread until the limit resets.
    SnoozeUntilReset,
    /// The context card's Compact now: the agent's own `/compact` (feature `context_card`);
    /// `conflict` while a turn runs or the thread is paused.
    Compact,
    /// A turn cut off when Trek closed (`ThreadSummary::cut_short`, feature
    /// `resume_interrupted`): Resume, or Retry after one failed. `conflict` with no offer open.
    ResumeInterrupted,
    /// Leave it as it is: it stays stopped and the offer goes.
    DismissInterrupted,
    // The failing-checks bar (feature `failed_checks`); `conflict` with nothing failing.
    /// "Send to agent": the failing checks and the useful end of their logs go to the thread, as
    /// a message queued behind a turn under way.
    SendFailedChecks,
    /// "Dismiss": quiet until a new commit fails.
    DismissFailedChecks,
    /// The limit bar's "Continue on <account>" (feature `continue_on_account`): the paused thread
    /// moves to `account` (`None`: the normal login) and carries on now, from a recap. `conflict`
    /// when it isn't paused or that account isn't the one with room any more.
    ContinueOnAccount {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    /// "Stay on …": the move waiting for the next message is dropped (feature `switch_preview`).
    StayOnAgent,
    /// Muse asks again before each message there ([`ThreadSummary::muse_until`]).
    EndMuseHour,
}

/// The Mac's snooze menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnoozePreset {
    /// For 1 hour.
    Hour,
    /// For 3 hours.
    ThreeHours,
    /// Until tomorrow morning (9:00; before 5:00, the morning of the same day).
    Tomorrow,
    /// Until next week (9:00 a week from the day).
    NextWeek,
}

/// `search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchRequest {
    pub query: String,
    /// At most this many threads (the Mac caps it at [`MAX_SEARCH`]; 50 when missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// The most threads one `search` returns.
pub const MAX_SEARCH: u32 = 200;

/// A certificate of the web remote's series (`trek_remote::web`): its SHA-256 as a page names it in
/// `serverCertificateHashes`, and when it's valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebCertHash {
    /// SHA-256 of the DER certificate, base64.
    pub hash: String,
    /// When it starts and stops being valid (unix ms).
    pub from: i64,
    pub to: i64,
}

/// What an app says it can do, in `pair` and `hello`, where the computer has to know.
pub mod can {
    /// Show one of Muse's requests whole and allow it ([`super::AnswerResponse::Approval`]'s
    /// `read`). An app that doesn't say so can only turn one down.
    pub const ALLOW_MUSE: &str = "allow_muse";
}

/// Optional requests and actions a Mac serves, as `welcome` and `paired` list them in `features`.
/// A phone hides what its Mac doesn't list: an older Mac simply doesn't show it.
pub mod feature {
    /// `search`.
    pub const SEARCH: &str = "search";
    /// Sub-agents' threads: `unlisted` rows, [`super::SubAgent::thread_id`] and
    /// [`super::ThreadSummary::needs_thread`].
    pub const SUB_AGENTS: &str = "sub_agents";
    /// `thread_action` `snooze` and `wake`.
    pub const SNOOZE: &str = "snooze";
    /// `thread_action` `mark_unread`.
    pub const MARK_UNREAD: &str = "mark_unread";
    /// `typing`: a thread's agent started while its next message is typed.
    pub const TYPING: &str = "typing";
    /// `pull_requests` and `pull_requests_close`, with `pull_requests_changed` pushes: the projects'
    /// pull requests, looked at (`pull_requests.rs`).
    pub const PULL_REQUESTS: &str = "pull_requests";
    /// `thread_action` `delete`.
    pub const DELETE: &str = "delete";
    /// `thread_action` `regenerate_title`.
    pub const REGENERATE_TITLE: &str = "regenerate_title";
    /// `use_reset`: Codex's "Use reset" (Usage card).
    pub const USE_RESET: &str = "use_reset";
    /// `queue_action`: change or drop a queued follow-up.
    pub const QUEUE_ACTION: &str = "queue_action";
    /// `queue_action` `send`, and who sent a queued message (`queued[].from`).
    pub const QUEUE_SEND: &str = "queue_send";
    /// `attachment`: a message's images.
    pub const ATTACHMENT: &str = "attachment";
    /// `background_output` and `stop_background`.
    pub const BACKGROUND: &str = "background";
    /// `icon`: an added agent's or a project's icon.
    pub const ICON: &str = "icon";
    /// Basecamp as the Mac draws it now: `basecamp` carries [`super::Basecamp::totals`],
    /// `chart`, `projects` and `models`, and review rows say which are [`super::ReviewRow::needs_you`].
    pub const BASECAMP_V2: &str = "basecamp_v2";
    /// `note_asset` and `add_note_image`: a note's pictures, and adding one.
    pub const NOTE_IMAGES: &str = "note_images";
    /// `note_file`: any file kept with the notes (a PDF, a video), as it is, in pieces.
    pub const NOTE_FILES: &str = "note_files";
    /// `machine_info`, `clone_project` (with `clone_progress`) and `put_files`: another Trek
    /// may run threads here (`docs/MULTI-MACHINE.md`).
    pub const MACHINES: &str = "machines";
    /// `card_action`: a card's Merge, Resolve conflicts and Re-run (`card` items).
    pub const CARD_ACTIONS: &str = "card_actions";
    /// `update_phone` with `phone_update` pushes, and the snapshot's `release`: the Mac builds and
    /// installs Trek on the iPhone when the phone asks (`phone_update.rs`).
    pub const UPDATE_PHONE: &str = "update_phone";
    /// `media`: the files a thread's items name (an answer's images and links, a message's
    /// videos, what `watch_video` saw), fetched by path.
    pub const MEDIA: &str = "media";
    /// `thread_action` `resume_at_reset`, `cancel_resume`, `try_again` and
    /// `snooze_until_reset`: the limit bar's buttons (rows carry `pause`).
    pub const LIMIT_ACTIONS: &str = "limit_actions";
    /// `context_card`, and `thread_action` `compact`: the context ring's card and Compact now.
    pub const CONTEXT_CARD: &str = "context_card";
    /// `turn_preview`: the confirmation's file list before an undo, retry or rewind.
    pub const TURN_PREVIEW: &str = "turn_preview";
    /// `send.consult`: sending with consultants, as the Mac's composer does.
    pub const CONSULT: &str = "consult";
    /// `ThreadSummary::cut_short` and `thread_action` `resume_interrupted`, `dismiss_interrupted`.
    pub const RESUME_INTERRUPTED: &str = "resume_interrupted";
    /// `upload_part`, and `send.files` / `new_thread.files`: videos and other files from the
    /// phone, sent in pieces, mentioned in the message.
    pub const UPLOADS: &str = "uploads";
    /// `side_chat`: a thread's side chat found, or one started beside it; its row then follows as
    /// `unlisted` while a phone has it open.
    pub const SIDE_CHAT: &str = "side_chat";
    /// Tool items carry `sub_agent` (the sub-agent a row stands for), and `sub_agent` and
    /// `sub_agent_action` read, stop and message the agent's own sub-agents (`sub_agent_view.rs`).
    pub const SUB_AGENT_VIEW: &str = "sub_agent_view";
    /// `ThreadSummary::checks` (the failing-checks bar), `thread_action` `send_failed_checks` and
    /// `dismiss_failed_checks`, and the projects' `send_failed_checks` in `settings`
    /// (`composer_bars.rs`).
    pub const FAILED_CHECKS: &str = "failed_checks";
    /// `rules`, `rule_action`, `rule_test` and `always_allow`, an approval's `always_allow` draft
    /// and `settings.phone_rules` (`rules.rs`).
    pub const RULES: &str = "rules";
    /// `LimitPause::other_account` and `thread_action` `continue_on_account`.
    pub const CONTINUE_ON_ACCOUNT: &str = "continue_on_account";
    /// `ThreadSummary::compact_offer`: the Compact chip (it compacts with `thread_action`
    /// `compact`).
    pub const COMPACT_OFFER: &str = "compact_offer";
    /// `set_prefs.hold`, `ThreadSummary::pending_switch`, `switch_preview` and `thread_action`
    /// `stay_on_agent`: a move to another agent waits for the next message.
    pub const SWITCH_PREVIEW: &str = "switch_preview";
    /// `GitStatus::viewed` and `set_viewed`: files marked viewed in review (`viewed.rs`).
    pub const DIFF_VIEWED: &str = "diff_viewed";
    /// `web_push`: notifications to the web remote through its browser's push service
    /// (`crate::webpush`). Served over WebTransport alone.
    pub const WEB_PUSH: &str = "web_push";
    /// Nothing it serves: this device says it's a computer, and it paired before devices said
    /// what they are, so it's served as a phone until it pairs again. Told to that device alone,
    /// for it to say so and how (`docs/MULTI-MACHINE.md`).
    pub const PAIR_AGAIN: &str = "pair_again";
    /// Another Trek's composer attachments (Trek 0.4.61): `upload_part.from` and `.image`,
    /// `upload_progress.path`, an `image` upload named in `send.files` / `new_thread.files` going
    /// as an image, and user items' `image_paths` (`uploads.rs`). A machine without it can't be
    /// sent files: the sender says which Trek it needs ([`super::MACHINE_FILES_SINCE`]).
    pub const MACHINE_FILES: &str = "machine_files";
    /// A secret given from another computer (Trek 0.4.68): rows carry
    /// [`super::ThreadSummary::secret`] while a thread waits for one, and `answer` takes a
    /// `secret` response with its value, or none to decline (`from_here.rs`). A machine without
    /// it shows the request as a notice, and the other computer says which Trek it needs
    /// ([`super::FROM_HERE_SINCE`]).
    pub const SECRET_ANSWER: &str = "secret_answer";
    /// `bots`, `bot_action`, `bot_check`, `bot_add` and `bot_hire`, and `icon {bot}` / `icon
    /// {pal}`: the Mac's Bots in the phone's Settings (`integrations.rs`).
    pub const BOTS: &str = "bots";
    /// `connections`, `connection_catalog` and `connection_action`, and `icon {integration}`:
    /// Settings › Connections and its catalog in the phone's Settings (`integrations.rs`).
    pub const CONNECTIONS: &str = "connections";
    /// `phone_sign_in`: a connection's sign-in page opened and finished on the phone, the
    /// sign-in itself kept on the computer (`phone_sign_in.rs`). Announced to the phone app over
    /// an encrypted link alone.
    pub const PHONE_SIGN_IN: &str = "phone_sign_in";
    /// `new_thread.study`: a study session started from the phone's composer, as the Mac's Study
    /// screen starts one. Its question cards come in answers as `trek-html` pages that send
    /// their answer as the user's next message.
    pub const STUDY: &str = "study";
    /// `ThreadSummary.server` and a `server` answer: what a remote server asks the person before
    /// it does something (`from_here.rs`). An app without it shows the words that say to answer
    /// on the computer.
    pub const SERVER_ANSWER: &str = "server_answer";
    /// `attachment`, `note_asset` and `media` take `long`: the part of a long picture to send
    /// ([`super::LongPicture`]).
    pub const LONG_PICTURES: &str = "long_pictures";
    /// `agent_thread` and `agent_send` (answered with `agent_sent`): another Trek's agents start
    /// threads here and message them, as its `start_thread` and `send_to_thread` do at home
    /// (Trek 0.4.84, `agent_threads.rs`). A machine without it starts none: the other computer
    /// says which Trek it needs ([`super::AGENT_THREADS_SINCE`]).
    pub const AGENT_THREADS: &str = "agent_threads";
    /// `agent_sign_in`: an agent's sign-in started on the computer from the phone, for the person
    /// to finish there. Nothing of it but "started" comes back.
    pub const AGENT_SIGN_IN: &str = "agent_sign_in";
    /// `bot_chat`, `bot_send`, `bot_seen` and `bot_page`, and what a row of `bots` says beside its
    /// state: Bots as chats (`bot_chats.rs`).
    pub const BOT_CHATS: &str = "bot_chats";
    /// `bot_kinds`, `bot_edit`, what a bot's page says for a form to change it, and `bot_hire`'s
    /// `project_id`, `gives`, `people` and `about` (`bot_setup.rs`).
    pub const BOT_SETUP: &str = "bot_setup";
    /// `turn_diff`: what a turn did to one of its changed files (`thread_truth.rs`).
    pub const TURN_DIFF: &str = "turn_diff";
    /// `tool_output`, and a tool item's `output_len`: a call's output beyond the end its item
    /// carries (`thread_truth.rs`).
    pub const TOOL_OUTPUT: &str = "tool_output";
    /// `wake_info`, `wake_peers`, `wake` and `wake_card`: waking a computer that's asleep over its
    /// local network (`wake.rs`).
    pub const WAKE: &str = "wake";
    /// `carry_ask`, `carry_take`, `carry_state`, `carry_back`, `carry_piece`, `carry_done`,
    /// `carry_stay` and `carry_apart`: another Trek's thread goes on here, files and all, and back
    /// (`carry.rs`).
    pub const CARRY: &str = "carry";
    /// `schedule`: another Trek's bot runs on its schedule here (`schedules.rs`).
    pub const SCHEDULES: &str = "schedules";
    /// An approval's `about`: what its agent says the command is for (`catch_up.rs`, as the rest
    /// down to `last_selected`).
    pub const APPROVAL_ABOUT: &str = "approval_about";
    /// [`super::ProviderUsage::accounts`]: the plan and limits of each account of an agent.
    pub const USAGE_ACCOUNTS: &str = "usage_accounts";
    /// `settings.stay_reachable`, and changing it: the computer's own sleep held off for its
    /// paired devices while it's plugged in.
    pub const STAY_REACHABLE: &str = "stay_reachable";
    /// [`super::ThreadSummary::sign_in`]: a turn failed because its agent's login is gone.
    pub const TURN_SIGN_IN: &str = "turn_sign_in";
    /// Fast mode: [`super::ModelOption::fast`], a row's `fast`, and `fast` in `set_prefs` and
    /// `new_thread`.
    pub const FAST: &str = "fast";
    /// [`super::Basecamp::waits`]: how long agents waited on the user, and which threads did.
    pub const BASECAMP_WAITS: &str = "basecamp_waits";
    /// `settings.last_selected`, and changing it: new threads start with what was last selected.
    pub const LAST_SELECTED: &str = "last_selected";
    /// `designs`, `design` and `design_picture`: the boards of designs, to look at (`designs.rs`).
    pub const DESIGNS: &str = "designs";

    /// Every feature above, for a Mac that serves them all.
    pub const ALL: &[&str] = &[
        SEARCH,
        SUB_AGENTS,
        SNOOZE,
        MARK_UNREAD,
        DELETE,
        REGENERATE_TITLE,
        USE_RESET,
        QUEUE_ACTION,
        ATTACHMENT,
        BACKGROUND,
        ICON,
        BASECAMP_V2,
        NOTE_IMAGES,
        MACHINES,
        NOTE_FILES,
        CARD_ACTIONS,
        UPDATE_PHONE,
        MEDIA,
        LIMIT_ACTIONS,
        CONTEXT_CARD,
        TURN_PREVIEW,
        CONSULT,
        RESUME_INTERRUPTED,
        UPLOADS,
        SIDE_CHAT,
        SUB_AGENT_VIEW,
        FAILED_CHECKS,
        RULES,
        CONTINUE_ON_ACCOUNT,
        COMPACT_OFFER,
        SWITCH_PREVIEW,
        DIFF_VIEWED,
        MACHINE_FILES,
        SECRET_ANSWER,
        BOTS,
        CONNECTIONS,
        PHONE_SIGN_IN,
        STUDY,
        SERVER_ANSWER,
        QUEUE_SEND,
        LONG_PICTURES,
        AGENT_THREADS,
        AGENT_SIGN_IN,
        BOT_CHATS,
        BOT_SETUP,
        TURN_DIFF,
        TOOL_OUTPUT,
        WAKE,
        CARRY,
        SCHEDULES,
        APPROVAL_ABOUT,
        USAGE_ACCOUNTS,
        STAY_REACHABLE,
        TURN_SIGN_IN,
        FAST,
        BASECAMP_WAITS,
        LAST_SELECTED,
        DESIGNS,
        TYPING,
        PULL_REQUESTS,
    ];
}

/// The first Trek whose machines take files from another Trek (`feature::MACHINE_FILES`).
pub const MACHINE_FILES_SINCE: &str = "0.4.61";

/// The most one `note_file` piece carries (a mebibyte: well under a frame once in base64).
pub const MAX_NOTE_FILE_CHUNK: u64 = 1 << 20;

/// `note_file`: `length` bytes from `offset` of a file kept with the notes (`attachments/<name>`,
/// as a note links it), as they are on disk, for a PDF or a video the phone keeps to open. Only
/// files in the notes' `attachments/` folder are sent, as for `note_asset`. `length` is capped at
/// [`MAX_NOTE_FILE_CHUNK`] (and is that when missing); the phone asks for the next piece at
/// `offset + length` until it has `total`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFileRequest {
    pub path: String,
    #[serde(default)]
    pub offset: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
}

/// The reply to `note_file`: the piece, and how long the whole file is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFileChunk {
    pub path: String,
    pub offset: u64,
    /// The whole file's length in bytes.
    pub total: u64,
    /// Base64 of the piece (empty past the end).
    pub bytes_b64: String,
    /// What the file is, from its extension (`application/pdf`, `video/mp4`, …).
    pub mime: String,
}

impl NoteFileChunk {
    /// The piece's bytes.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD
            .decode(self.bytes_b64.trim())
            .map_err(|e| format!("not base64: {e}"))
    }
}

/// `save_note`: a note's new text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveNoteRequest {
    pub note_id: String,
    pub body: String,
    /// The `modified` of the copy the phone edited: if the note changed on the Mac since, nothing
    /// is written and the phone gets `conflict`. `None` writes it regardless.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<i64>,
}

/// Whose folder a git request is about: a thread's (its worktree, for one in a worktree), else a
/// project's.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GitTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

impl GitTarget {
    pub fn thread(id: impl Into<String>) -> Self {
        Self {
            thread_id: Some(id.into()),
            project_id: None,
        }
    }

    pub fn project(id: impl Into<String>) -> Self {
        Self {
            thread_id: None,
            project_id: Some(id.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitDiffRequest {
    #[serde(flatten)]
    pub target: GitTarget,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCommitRequest {
    #[serde(flatten)]
    pub target: GitTarget,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitSwitchRequest {
    #[serde(flatten)]
    pub target: GitTarget,
    pub branch: String,
}

/// `worktree_remove`. Without `force`, the Mac refuses when something would be lost: uncommitted
/// changes (they go with the folder), or, with `delete_branch`, commits its base doesn't have. The
/// refusal (`conflict`) says what, as the Mac's confirmation does; sending it again with `force`
/// is the user agreeing to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeRemoveRequest {
    pub thread_id: String,
    /// Delete the branch too (it's kept otherwise, unless its base has all of it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delete_branch: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
}

/// `set_settings`: what to change; `None` leaves it as it is. Only these can be changed from a
/// phone: never Full access's unlock, API keys, or who may connect and how.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SettingsChange {
    /// New threads' agent (its key), model, effort and access.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_agent: Option<String>,
    /// `""` goes back to the agent's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_access: Option<Access>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up: Option<SendMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notifications: Option<NotifyMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_when: Option<PushWhen>,
    /// The ntfy server, `https://…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_server: Option<String>,
    /// Make a new random topic (the old one stops getting notes).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_push_topic: bool,
    /// Send a test notification, once the rest is changed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub push_test: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_settle_days: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// At launch, resume by itself each thread a quit or crash cut off while it worked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_interrupted: Option<bool>,
    /// A thread its usage limit stops carries on by itself on another account of its agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_on_other_account: Option<bool>,
    /// A project's pull requests' failing checks go back to the thread that opened them without
    /// asking, up to two tries a pull request (feature `failed_checks`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_failed_checks: Option<ProjectSwitch>,
    /// Hold the computer's own sleep off for its paired devices, while it's plugged in and no
    /// longer (feature `stay_reachable`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stay_reachable: Option<bool>,
    /// New threads start with the agent, model and effort last selected; `false` keeps to what
    /// they are now. Not together with a `default_agent`, `default_model` or `default_effort`,
    /// which fix them (feature `last_selected`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_selected: Option<bool>,
}

/// How a follow-up reaches a working thread. On an idle thread both just start a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SendMode {
    /// Inject into the running turn.
    Steer,
    /// Deliver after the running turn.
    Queue,
}

/// `new_thread`: start a thread in a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewThreadRequest {
    pub project_id: String,
    /// The agent's key (`claude-code`, `codex`, `acp:cursor`…).
    pub agent: String,
    /// `None` = the project's or agent's default.
    #[serde(default)]
    pub model: Option<String>,
    pub text: String,
    /// Run in a new worktree (a request: a project that isn't a git repo runs locally).
    #[serde(default)]
    pub worktree: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<Access>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plan: bool,
    /// Fast mode, as in `set_prefs`. Not said: off, whatever the computer's own composer is on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageUpload>,
    /// As in `send` (feature `uploads`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// A study session of this kind (`learn`, `practice`, `quiz`, `solve`…; feature `study`)
    /// instead of an ordinary thread: started as the Mac's Study screen starts one, in the
    /// learner's study folder, so `project_id`, `worktree`, `access` and `plan` don't apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub study: Option<String>,
}

/// `answer`: respond to a pending approval, question or plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerRequest {
    pub thread_id: String,
    pub request_id: String,
    pub response: AnswerResponse,
}

/// The user's response to a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnswerResponse {
    Approval {
        decision: Decision,
        /// The whole request was there to read when it was answered. Allowing one of Muse's
        /// needs it: an app that doesn't say so may have shown only its start.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        read: bool,
    },
    Questions {
        answers: Vec<QA>,
    },
    Plan {
        approve: bool,
        #[serde(default)]
        feedback: Option<String>,
    },
    /// A secret the thread's agent asked for (feature `secret_answer`): its value, or none to
    /// decline. It goes to the thread's private file on the computer that asked, never into the
    /// conversation, and is in no reply, item or log.
    Secret {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<SecretValue>,
    },
    /// What the person picked or filled in on a server's card (feature `server_answer`), by the
    /// server's own names; none closes the card, and nothing is done.
    Server {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer: Option<serde_json::Map<String, serde_json::Value>>,
    },
}

/// An approval decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    AllowForSession,
    Deny,
}

/// One answered question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QA {
    pub question: String,
    pub answer: String,
}

// ---------------------------------------------------------------------------------------------
// Mac -> phone
// ---------------------------------------------------------------------------------------------

/// Messages the Mac sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Pairing succeeded; the connection is authenticated.
    Paired {
        protocol: u32,
        token: String,
        host: HostInfo,
        /// The optional requests it serves (see [`feature`]).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        features: Vec<String>,
        /// Every `host:port` the Mac answers on, the one its pairing code names first (its Wi-Fi
        /// and tailnet addresses): the phone keeps them and tries the next when one doesn't
        /// answer, so pairing at home still reaches the Mac over Tailscale.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        routes: Vec<String>,
        /// Over WebTransport alone (the web remote): every certificate of the series it's served
        /// with, for the page to pin the ones it will meet (`trek_remote::web`).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        web_certs: Vec<WebCertHash>,
    },
    /// `hello` succeeded.
    Welcome {
        protocol: u32,
        host: HostInfo,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        features: Vec<String>,
        /// As in `Paired`, as they are now (an address may have changed since).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        routes: Vec<String>,
        /// As in `Paired`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        web_certs: Vec<WebCertHash>,
    },
    /// Everything the phone shows in its inbox (replaces its copy).
    Snapshot(Snapshot),
    /// Upsert of one thread.
    Thread { thread: ThreadSummary },
    /// A thread is gone.
    ThreadRemoved { thread_id: String },
    /// The reply to `subscribe`.
    Transcript {
        thread_id: String,
        /// `true` replaces the phone's copy; `false` appends to it.
        reset: bool,
        seq: u64,
        items: Vec<Item>,
        /// Earlier items were left out (a `subscribe` with a `limit`).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        more: bool,
    },
    /// The reply to `transcript_before`: the items just before the one asked about, in order.
    TranscriptPage {
        thread_id: String,
        items: Vec<Item>,
        /// Still earlier ones exist.
        more: bool,
    },
    /// Upsert of one transcript item (by `id`).
    Item { thread_id: String, item: Item },
    /// The phone should `subscribe` again (the thread was rewound or rewritten).
    TranscriptReset { thread_id: String },
    /// A request succeeded.
    Ack {
        /// Set for `new_thread`: the id of the new thread.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread_id: Option<String>,
        /// Set when the phone carries on by itself: `/new` sent to a thread asks it to open its
        /// new-thread sheet (the Mac's own screen stays where it is).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open: Option<Open>,
        /// Set for `turn_action` when a message was taken back (`undo`, `rewind`, a `fork` from
        /// a message): its text, for the phone's composer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        /// Set for `clone_project`: the id of the new project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_id: Option<String>,
    },
    /// The reply to `ping`.
    Pong,
    /// The reply to `usage`.
    Usage(Usage),
    /// The reply to `basecamp`.
    Basecamp(Basecamp),
    /// The reply to `notes`.
    Notes { notes: Vec<NoteSummary> },
    /// The reply to `note`, `create_note` and `save_note`.
    Note { note: Note },
    /// The reply to `git_status`.
    GitStatus(GitStatus),
    /// The reply to `git_diff` and `turn_diff`.
    GitDiff(GitDiff),
    /// The reply to `tool_output`.
    ToolOutput(ToolOutput),
    /// The reply to `git_branches`.
    GitBranches(GitBranches),
    /// The reply to `commands`.
    Commands {
        thread_id: String,
        commands: Vec<CommandInfo>,
    },
    /// The reply to `settings` and `set_settings`.
    Settings(MacSettings),
    /// The reply to `attachment`.
    Attachment(Attachment),
    /// The reply to `background_output`.
    BackgroundOutput(BackgroundOutput),
    /// The reply to `icon`.
    Icon(Icon),
    /// The reply to `note_asset`.
    NoteAsset(NoteAsset),
    /// The reply to `add_note_image`.
    NoteImage(NoteImage),
    /// The reply to `note_file`.
    NoteFileChunk(NoteFileChunk),
    /// A request failed.
    Error { code: ErrorCode, message: String },
    /// Upsert of a thread the list leaves out: a sub-agent's (its parent's row names it), or one a
    /// phone has open from a search. Older phones ignore it.
    Unlisted { thread: ThreadSummary },
    /// The reply to `search`.
    SearchResults(SearchResults),
    /// The reply to `machine_info`.
    MachineInfo(MachineInfo),
    /// A line of git's output while a `clone_project` runs, to the machine that asked (`folder`
    /// as it asked for it).
    CloneProgress { folder: String, line: String },
    /// How an iPhone update is going (`update_phone`), to every phone. Older phones ignore it.
    PhoneUpdate(PhoneUpdate),
    /// The system is about to sleep: the connection goes quiet because of that, not a network.
    /// `power` as in the snapshot, as it is now.
    GoingToSleep {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        power: Option<Power>,
    },
    /// The system is awake, after `going_to_sleep` (feature `wake`). Not said of a wake the network
    /// or the system's upkeep brought, which ends by itself.
    Awake,
    /// The reply to `media`.
    Media(Media),
    /// The reply to `context_card`.
    ContextCard(ContextCard),
    /// The reply to `turn_preview`.
    TurnPreview(TurnPreview),
    /// The reply to `upload_part`.
    UploadProgress(UploadProgress),
    /// The reply to `side_chat`.
    SideChat(SideChat),
    /// The reply to `sub_agent` and `sub_agent_action`.
    SubAgent(SubAgentView),
    /// The reply to `switch_preview`.
    SwitchPreview(SwitchPreview),
    /// The reply to `rules` and `rule_action`.
    Rules(RulesList),
    /// The reply to `rule_test`.
    RuleTest(RuleTest),
    /// The reply to `web_push`.
    WebPush(WebPushState),
    /// The reply to `bots`, `bot_action`, `bot_add` and `bot_hire`.
    Bots(BotsList),
    /// The reply to `bot_check`.
    BotCheck(BotCheck),
    /// The reply to `bot_chat`.
    BotChat(BotChat),
    /// The reply to `bot_page` and `bot_edit`.
    BotPage(BotPage),
    /// The reply to `bot_kinds`.
    BotKinds(BotKinds),
    /// The reply to `connections` and `connection_action`.
    Connections(ConnectionsList),
    /// The reply to `connection_catalog`.
    ConnectionCatalog(ConnectionCatalog),
    /// The reply to `phone_sign_in`.
    PhoneSignIn(PhoneSignIn),
    /// The reply to `agent_send`.
    AgentSent(AgentSent),
    /// The reply to `wake_info`.
    WakeInfo(WakeInfo),
    /// The reply to `wake_card`: this computer's host id and adapters.
    WakeCard {
        host_id: String,
        adapters: Vec<WakeAdapter>,
    },
    /// The reply to `wake_peers`: the ids of the computers this one could wake now.
    WakePeers { can: Vec<String> },
    /// The reply to `carry_ask`: those of the commits the project has, all their history with them.
    CarryReady { known: Vec<String> },
    /// The reply to `carry_back`.
    CarryPack(CarryPack),
    /// The reply to `carry_piece`.
    CarryBytes(CarryBytes),
    /// The reply to `schedule`.
    Schedule(ScheduleReply),
    /// The reply to `designs`.
    Designs(DesignBoards),
    /// The reply to `design`.
    Design(DesignBoard),
    /// The reply to `design_picture`.
    DesignPicture(DesignPicture),
    /// The reply to `pull_requests`.
    PullRequests(PullRequests),
    /// What changed in the list of pull requests, to the devices that have its page open.
    PullRequestsChanged(PullRequestsChanged),
}

/// The reply to `search`: title matches first (best first), then message matches.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SearchResults {
    pub query: String,
    #[serde(default)]
    pub results: Vec<SearchResult>,
}

/// A thread that matched, whole (it may not be in the snapshot: settled long ago, a sub-agent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub thread: ThreadSummary,
    /// For a message match: an excerpt of the message, on one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    /// The matched words in `snippet`, as `[start, end)` in characters (Unicode scalar values).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<[u32; 2]>,
}

/// Error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BadRequest,
    Unauthorized,
    PairingFailed,
    RateLimited,
    UnsupportedProtocol,
    NotFound,
    /// E.g. the request was already answered.
    Conflict,
    HostError,
    /// `clone_project`: git couldn't clone (the message says what git said).
    CloneFailed,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BadRequest => "bad_request",
            Self::Unauthorized => "unauthorized",
            Self::PairingFailed => "pairing_failed",
            Self::RateLimited => "rate_limited",
            Self::UnsupportedProtocol => "unsupported_protocol",
            Self::NotFound => "not_found",
            Self::Conflict => "conflict",
            Self::HostError => "host_error",
            Self::CloneFailed => "clone_failed",
        }
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A screen the phone should open for the user, as an `ack` asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "screen", rename_all = "snake_case")]
pub enum Open {
    /// The new-thread sheet, in this project (none: no project).
    NewThread {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_id: Option<String>,
    },
}

/// The Mac, as the phone sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInfo {
    pub id: String,
    pub name: String,
    pub version: String,
}

// ---------------------------------------------------------------------------------------------
// Snapshot
// ---------------------------------------------------------------------------------------------

/// Threads, projects and agents: everything the phone's inbox and new-session sheet need.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub threads: Vec<ThreadSummary>,
    #[serde(default)]
    pub projects: Vec<ProjectSummary>,
    #[serde(default)]
    pub agents: Vec<AgentOption>,
    /// The Mac lets threads run with Full access (it's unlocked in its settings).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_access: bool,
    /// Threads the list leaves out that phones may open: the listed threads' sub-agents, and
    /// threads phones have open (see `unlisted`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlisted: Vec<ThreadSummary>,
    /// The newest Trek this Mac knows of, for the phone to offer an update when it's older
    /// (`phone_update.rs`). Missing from an older Mac: the phone compares with `host.version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<TrekRelease>,
    /// How the Mac looks (its theme and background art), for a phone that matches it. Missing
    /// from an older Mac: the phone draws Trek's own look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<MacLook>,
    /// What this computer's sleep does to Trek, from one where it matters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<Power>,
}

/// What a computer's sleep does to Trek there. The others know it from before it sleeps: asleep, it
/// may say nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Power {
    /// The system pauses Trek until somebody is at the computer (Windows' Modern Standby).
    #[serde(default)]
    pub pauses: bool,
    #[serde(default)]
    pub on_battery: bool,
}

/// One thread's row.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ThreadSummary {
    pub id: String,
    pub title: String,
    pub project: ProjectRef,
    pub agent: AgentRef,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub model_label: Option<String>,
    pub run_state: RunState,
    /// Present when the thread waits on the user.
    #[serde(default)]
    pub needs: Option<Needs>,
    pub section: Section,
    #[serde(default)]
    pub unseen: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub worktree: bool,
    /// What a working thread is doing now ("Editing src/auth.rs").
    #[serde(default)]
    pub activity: Option<String>,
    /// The same in plain words for a glance ("Running the trek-remote tests", "Editing
    /// auth.rs", "Waiting for CI"): never a command or a folder. Between calls, the agent's
    /// latest reasoning headline or "Thinking". The iPhone's Live Activity shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// How far through its plan a working thread is, when its agent keeps one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_progress: Option<StepProgress>,
    /// When the current turn started (ms).
    #[serde(default)]
    pub working_since: Option<i64>,
    /// Last activity (ms).
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    /// The thread's effort, access and plan mode, as its composer shows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<Access>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plan: bool,
    /// The effort as the Mac labels it ("Extra high").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort_label: Option<String>,
    /// How full its context window is, as the composer's ring shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextUse>,
    /// What it cost, as the line under the composer says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
    /// Its sub-agents at work: Trek's, and its agent's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_agents: Vec<SubAgent>,
    /// What its agent runs in the background (dev servers, watchers), by title.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub background: Vec<String>,
    /// For a thread in a worktree: the branch it started from and merges back into (`branch`
    /// is the worktree's own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Its folder's git state, as last read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitSummary>,
    /// For a sub-agent: the thread that started it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// For a thread another thread's agent started (`start_thread`): that thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// For a thread that took another's work over (`handoff`): that thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continued_from: Option<String>,
    /// For a snoozed thread: when it wakes (ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<i64>,
    /// `needs` is a sub-agent's (at any depth): its thread, opened to answer it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_thread: Option<String>,
    /// Follow-ups waiting to go, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<QueuedMessage>,
    /// What was sent into the running turn and waits there for the agent to read it, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steers: Vec<Steer>,
    /// `background`, in full: what each is, its last line, Stop.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub background_tasks: Vec<BackgroundTask>,
    /// Its turn is over but it still waits on work it started (its sub-agents, its agent's own
    /// in the background, their reports on the way): the sidebar keeps it at work ("Waiting").
    /// The Mac always says (`false` too), so a phone tells "no" from a Mac too old to say, whose
    /// rows it works out from `sub_agents` instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy_in_background: Option<bool>,
    /// Another thread is at work in the same folder (the composer's "Another thread is also
    /// editing this folder").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shares_folder: bool,
    /// Paused at a usage limit: the limit bar's state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause: Option<LimitPause>,
    /// The network failed its turn and Trek is trying again by itself: the Mac's offline bar.
    /// `thread_action` `try_again` goes at once, `cancel_resume` stops the wait (feature
    /// `limit_actions`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline_wait: Option<OfflineWait>,
    /// `needs` is an approval of this thread's own: what answering it from outside the thread
    /// takes (the phone's Live Activity).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<RowAsk>,
    /// Its last turn was cut off when the Mac's Trek closed, and that isn't dealt with yet: the
    /// offer the Mac's sidebar and composer make (feature `resume_interrupted`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_short: Option<CutShort>,
    /// Its last turn was cut off when Trek closed, the offer to resume it was dismissed, and it
    /// hasn't gone on since: it's still interrupted, not finished. `interrupted` is set with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut_left: bool,
    /// Its last turn was stopped (Stop, on the Mac or from a phone) and it hasn't taken another:
    /// another computer whose agent started it tells that from a turn that finished.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub interrupted: bool,
    /// A pull request it opened is failing, and that isn't dealt with yet: the Mac's
    /// failing-checks bar (feature `failed_checks`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks: Option<FailingChecks>,
    /// Large and idle on an agent that can compact: the Compact chip, once `lapses_at` has
    /// passed (feature `compact_offer`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_offer: Option<CompactOffer>,
    /// A move to another agent waits for its next message (feature `switch_preview`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_switch: Option<PendingSwitch>,
    /// Till when (ms) Muse may message it without a card each time, as a yes to "for an hour" on
    /// one let it ([`ThreadAction::EndMuseHour`] ends it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muse_until: Option<i64>,
    /// It waits for a secret its agent asked for (feature `secret_answer`): what a `secret`
    /// answer takes. `needs` says so in words too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<SecretAsk>,
    /// A server its agent called asks the person something first (feature `server_answer`): what
    /// a `server` answer is for. `needs` says so in words too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerAsk>,
    /// Fast mode is on, for a model that has it (feature `fast`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
    /// Its last turn failed because its agent's login is gone: the sign-in to offer under the
    /// error, until the agent is signed in or the thread goes on (feature `turn_sign_in`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<TurnSignIn>,
}

/// Steps of a plan done, of all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepProgress {
    pub done: u32,
    pub total: u32,
}

/// A context window's use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextUse {
    /// Tokens in it.
    pub used: u64,
    /// Its size.
    pub window: u64,
    /// 0–100.
    pub percent: u8,
}

/// What a thread's tokens cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cost {
    /// "$1.24" (billed per token), "≈ $1.24 at API prices · included in plan" (a plan covers
    /// it), "12.3K tokens · price unknown", "202K tokens · free".
    pub label: String,
    /// How its session is billed, once its agent has said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub billing: Option<Billing>,
    /// The plan's name ("Claude Max") when billed through one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// "Included in your Claude Max plan", "Billed per token by your API provider".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// How much of its prompts the prompt cache served: "92% cached", and in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Billing {
    /// A subscription covers it: the figure is what it would cost at API prices.
    Plan,
    /// Billed per token.
    Metered,
    /// A model on the Mac: nothing is billed.
    Local,
}

/// A sub-agent at work for a thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubAgent {
    /// Whose logo it wears.
    pub agent: AgentRef,
    /// The model it runs ("Sol"), for one Trek runs; `None` for the agent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// What it was given to do.
    pub title: String,
    pub state: SubAgentState,
    /// When it started (ms; working time so far is now minus this).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    /// Its thread, for one Trek runs: opened like any other (`subscribe`); its row comes as
    /// `unlisted`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    /// For one of the agent's own: the call that started it, which `sub_agent` opens (feature
    /// `sub_agent_view`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubAgentState {
    Running,
    /// Waits on an approval (in its own thread).
    NeedsYou,
    Done,
    Failed,
    Stopped,
}

/// A folder's git state in a row.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GitSummary {
    /// Files with changes not committed (untracked ones included).
    #[serde(default)]
    pub changed: u32,
    /// Commits not pushed to its upstream, and the upstream's not pulled.
    #[serde(default)]
    pub ahead: u32,
    #[serde(default)]
    pub behind: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
}

/// A project, as referenced from a thread row.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    /// Degrees 0–359.
    pub hue: u16,
    pub monogram: String,
    /// The icon chosen for it on the Mac, by hash (`icon` fetches it); none shows the monogram.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// A project, as listed in the snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub hue: u16,
    pub monogram: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub is_repo: bool,
    /// As in [`ProjectRef::icon`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl ProjectSummary {
    /// The reference a thread row carries.
    pub fn to_ref(&self) -> ProjectRef {
        ProjectRef {
            id: self.id.clone(),
            name: self.name.clone(),
            hue: self.hue,
            monogram: self.monogram.clone(),
            icon: self.icon.clone(),
        }
    }
}

/// An agent, as referenced from a thread row.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AgentRef {
    /// Trek's `AgentId::key()`.
    pub key: String,
    pub name: String,
    /// The logo the Mac draws for it (`claude-code`, `codex`, `gemini`, `openai`…: its
    /// `assets/logos/{dark,light}/<logo>.svg` (or `.png`)); `None` draws a neutral glyph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// An agent without a `logo` that has an icon of its own (an added agent's registry icon),
    /// by hash: `icon` fetches it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl AgentRef {
    pub fn new(key: impl Into<String>, name: impl Into<String>, logo: Option<&str>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            logo: logo.map(str::to_string),
            icon: None,
        }
    }
}

/// An agent the phone can start threads with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentOption {
    pub key: String,
    pub name: String,
    /// As in [`AgentRef::logo`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub models: Vec<ModelOption>,
    /// As in [`AgentRef::icon`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// A model an agent offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    /// The efforts it takes (`low`, `medium`, `high`…), lowest first; empty when it has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<String>,
    /// It has a fast mode (feature `fast`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
}

/// Why a thread waits on the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Needs {
    pub kind: NeedsKind,
    /// One-line summary for the row.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedsKind {
    Approval,
    Question,
    Plan,
    Failed,
    Limit,
}

/// Trek's `RunState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    #[default]
    Idle,
    Working,
    NeedsYou,
    Failed,
}

/// Trek's sidebar `Section`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Pinned,
    #[default]
    Inbox,
    Working,
    Snoozed,
    Settled,
}

// ---------------------------------------------------------------------------------------------
// Transcripts
// ---------------------------------------------------------------------------------------------

/// A thread's transcript as the host serves it: its items, and the highest seq handed out so far.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Transcript {
    pub seq: u64,
    pub items: Vec<Item>,
    /// Phones that saw a seq below this can't be brought up to date by what changed since: they
    /// get it all again (items went away, or numbering started over). 0: any seq will do.
    #[serde(default)]
    pub base: u64,
    /// The host left out earlier items (it served a `limit` itself).
    #[serde(default)]
    pub more: bool,
}

/// Items just before one, as `transcript_before` asks.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TranscriptPage {
    pub items: Vec<Item>,
    /// Still earlier ones exist.
    pub more: bool,
}

impl Transcript {
    /// The page of up to `limit` items just before the item `before`, from a whole transcript:
    /// open requests aside, and what's attached (changed files, answered requests) counted with
    /// the item it follows. `None` when there's no such item.
    pub fn page_before(&self, before: &str, limit: u32) -> Option<TranscriptPage> {
        let items: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| !i.body.is_open_request())
            .collect();
        let end = items.iter().position(|i| i.id == before)?;
        let limit = limit.min(MAX_PAGE);
        let (mut kept, mut start) = (0, end);
        for (ix, item) in items[..end].iter().enumerate().rev() {
            if kept == limit {
                break;
            }
            if !item.body.is_attached() {
                kept += 1;
            }
            start = ix;
        }
        // What follows an item of the next page goes with it.
        while start < end && items[start].body.is_attached() {
            start += 1;
        }
        Some(TranscriptPage {
            items: items[start..end].iter().map(|i| (*i).clone()).collect(),
            more: start > 0,
        })
    }
}

impl ItemBody {
    /// An approval, question or plan card (an `r…` item).
    pub fn is_request(&self) -> bool {
        matches!(
            self,
            Self::Approval { .. } | Self::Question { .. } | Self::Plan { .. }
        )
    }

    /// A request that still waits for its answer. An answered one is part of the transcript, and
    /// stays where it was asked.
    pub fn is_open_request(&self) -> bool {
        match self {
            Self::Approval { state, .. } => *state == ApprovalState::Pending,
            Self::Question { state, .. } => *state == QuestionState::Pending,
            Self::Plan { state, .. } => *state == PlanState::Pending,
            _ => false,
        }
    }

    /// What follows another item rather than standing on its own: a turn's changed files, and a
    /// request (the call or answer it came with is its own item).
    pub fn is_attached(&self) -> bool {
        matches!(self, Self::Changes { .. }) || self.is_request()
    }
}

/// One transcript item. `id` is stable; `seq` is per thread and grows on every update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub seq: u64,
    #[serde(default)]
    pub at: Option<i64>,
    #[serde(flatten)]
    pub body: ItemBody,
}

/// What an item is, tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemBody {
    User {
        text: String,
        #[serde(default)]
        images: u32,
        /// Not a prompt (a command Trek answered itself, a typed answer to a question): nothing
        /// to rewind to or fork from.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aside: bool,
        /// The videos it attaches (`@path`), on the Mac, absolute: played with `media`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        videos: Vec<String>,
        /// The images it attaches, on the Mac, absolute (feature `machine_files`): another Trek
        /// shows its own copy of each one it sent.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        image_paths: Vec<String>,
        /// An agent in another thread wrote it, not the user: that thread's title. `text` has a
        /// line saying so, and an empty one, ahead of the words.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    Assistant {
        text: String,
        #[serde(default)]
        streaming: bool,
    },
    Reasoning {
        text: String,
    },
    Tool {
        call_id: String,
        tool: ToolKind,
        title: String,
        #[serde(default)]
        detail: String,
        status: ToolStatus,
        /// The last 4 KiB of output (see [`truncate_output`]).
        #[serde(default)]
        output: String,
        #[serde(default)]
        added: Option<u32>,
        #[serde(default)]
        removed: Option<u32>,
        /// For a finished `watch_video` call: what it watched.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        watch: Option<WatchedVideo>,
        /// The row stands for a sub-agent: which, and how it opens (feature `sub_agent_view`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sub_agent: Option<SubAgentLink>,
        /// `status` is `failed` only for want of a better word: the call was cut off (its turn
        /// was stopped, or Trek closed) before it could end.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        interrupted: bool,
        /// The whole output's length in bytes, when `output` is only its end: `tool_output`
        /// gives more. Absent from a Mac before it, which says nothing of a cut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output_len: Option<u64>,
    },
    Approval {
        request_id: String,
        title: String,
        #[serde(default)]
        detail: String,
        state: ApprovalState,
        /// The user's rule that asks about this every time, as the Mac's Settings shows it: there's
        /// no "Allow for session" for it (the Mac refuses one). Absent from a Mac before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asked_by: Option<String>,
        /// It's Trek that always asks, and no rule of the user's: `asked_by` says about what
        /// ("what Muse does here"). Absent from a Mac before it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        asked_by_trek: bool,
        /// What a yes to more than this alone is called here, where that isn't "for this
        /// session": "Allow messages to this thread for an hour". It's offered whatever the Mac
        /// says of sessions. Absent from a Mac before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session_label: Option<String>,
        /// The rule "Always allow…" would add for it (none: a rule asks about it, or no allow
        /// could cover it). Feature `rules`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        always_allow: Option<RuleDraft>,
        /// What its agent says the command is for, as the computer's card says it under the
        /// command: "Claude Code says: Run the auth tests". The agent's words, so never drawn as
        /// the command or as Trek's. Feature `approval_about`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<String>,
    },
    Question {
        request_id: String,
        questions: Vec<Question>,
        state: QuestionState,
        #[serde(default)]
        answers: Option<Vec<QA>>,
    },
    Plan {
        request_id: String,
        markdown: String,
        state: PlanState,
    },
    TurnEnd {
        took_secs: u32,
        /// The turn ran the project's verification CLI: the Mac's "Verified" / "Verification
        /// failed" badge.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verified: Option<TurnVerified>,
    },
    Notice {
        #[serde(flatten)]
        text: Said,
        /// The line stands for a card of what the turn made in Paper: what's on it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paper: Option<PaperShown>,
    },
    Error {
        #[serde(flatten)]
        text: Said,
    },
    Limit {
        text: String,
        #[serde(default)]
        resets_at: Option<i64>,
    },
    Handoff {
        from: String,
        to: String,
        /// The two agents, as rows name them (`from`/`to` are their names as the handoff said).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_agent: Option<AgentRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_agent: Option<AgentRef>,
    },
    /// A link to another thread (an agent started it or handed its work over to it, or it
    /// started or handed over to this one): a row that opens that thread. Older phones leave it
    /// out, as any kind they don't know.
    ThreadLink {
        link: ThreadLinkKind,
        thread_id: String,
        /// Its title (now, or as it was when it went from Trek).
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentRef>,
        /// For a thread this one started or handed over to: how it's doing, as last sent (the
        /// thread's own row is fresher, when the phone has it).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<LinkedThreadState>,
        /// `state` is `finished` only for want of a better word: a quit or a crash cut the thread
        /// off, and nobody has picked it up.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        interrupted: bool,
        /// It's still in Trek (not archived or deleted): the row opens it.
        #[serde(default = "yes")]
        open: bool,
    },
    /// A live card for work the agent pushed out (a pull request, a workflow run, a release),
    /// sent again under the same id as it moves on. Older phones leave it out, as any kind they
    /// don't know.
    Card {
        card: RemoteCard,
    },
    /// The files a turn changed, after its `turn_end`.
    Changes {
        files: Vec<ChangedFile>,
        /// Lines added and removed in all.
        #[serde(default)]
        added: u32,
        #[serde(default)]
        removed: u32,
    },
}

/// A changed file: in a turn's `changes`, or in a folder's `git_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    /// Relative to the folder.
    pub path: String,
    pub status: FileStatus,
    /// A renamed file's old path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default)]
    pub added: u32,
    #[serde(default)]
    pub removed: u32,
    /// No line counts: it isn't text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub binary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    /// New and not added to git yet (`git_status` only; a turn's `changes` says `added`).
    Untracked,
}

impl ItemBody {
    /// The `kind` tag of this item.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::User { .. } => "user",
            Self::Assistant { .. } => "assistant",
            Self::Reasoning { .. } => "reasoning",
            Self::Tool { .. } => "tool",
            Self::Approval { .. } => "approval",
            Self::Question { .. } => "question",
            Self::Plan { .. } => "plan",
            Self::TurnEnd { .. } => "turn_end",
            Self::Notice { .. } => "notice",
            Self::Error { .. } => "error",
            Self::Limit { .. } => "limit",
            Self::Handoff { .. } => "handoff",
            Self::ThreadLink { .. } => "thread_link",
            Self::Changes { .. } => "changes",
            Self::Card { .. } => "card",
        }
    }
}

/// A tool row's kind, from its title (like the desktop's `tool_kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    Command,
    Read,
    Edit,
    Search,
    Web,
    Agent,
    #[default]
    Other,
}

impl ToolKind {
    /// A tool call's kind, from the row title agents report ("Run command", "Read", "Edit").
    /// Mirrors the desktop's `activity::tool_kind` (web search and fetch both map to `web`).
    pub fn from_title(title: &str) -> Self {
        match title {
            "Subagent" => Self::Agent,
            "Fetch" => Self::Web,
            t if t.starts_with("Search the web") || t.starts_with("Web") => Self::Web,
            t if t.starts_with("Run") || t.starts_with("Ran") => Self::Command,
            t if t.starts_with("Edit") || t.starts_with("Wr") => Self::Edit,
            t if t.starts_with("Read") => Self::Read,
            t if t.contains("Search") || t.starts_with("List") => Self::Search,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
    Denied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalState {
    Pending,
    Allowed,
    AllowedForSession,
    Denied,
    /// The agent moved on by itself.
    Resolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionState {
    Pending,
    Answered,
    Resolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanState {
    Pending,
    Approved,
    Rejected,
    Resolved,
}

/// One question of a `question` item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    #[serde(default)]
    pub header: String,
    pub question: String,
    #[serde(default)]
    pub options: Vec<QuestionOption>,
    #[serde(default)]
    pub multi: bool,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionOption {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

// ---------------------------------------------------------------------------------------------
// Usage
// ---------------------------------------------------------------------------------------------

/// Plan usage, as the Mac's Usage popover shows it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Usage {
    /// The agents that reported their plan, in the Mac's agent order.
    #[serde(default)]
    pub providers: Vec<ProviderUsage>,
    /// The Mac was still asking an agent when it answered (ask again shortly for the rest).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loading: bool,
    /// The providers are the Mac's Usage card's (three at most): picked there by the user
    /// (`true`), or by Trek (`false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProviderUsage {
    pub agent: AgentRef,
    /// "Claude Max", "ChatGPT Plus".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// 5-hour, weekly and per-model windows. Empty: the plan has none.
    #[serde(default)]
    pub limits: Vec<UsageLimit>,
    /// Something the plan reports besides its limits (Devin's on-demand balance).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Asking it partly failed (what's here may still hold).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// It said it has no plan limits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_limits: bool,
    /// When the oldest of `limits` was read (ms), where that's worth saying: not lately, or in an
    /// earlier run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
    /// With no limits to show: what Trek recorded it using today ("Today in Trek: 12K tokens").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub today: Option<String>,
    /// Granted resets not spent yet (`use_reset`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resets: Vec<ResetCredit>,
    /// What this row's own login is called once the agent has other accounts ("Default").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The agent's other accounts, each with a plan and limits of its own, in the computer's
    /// order (feature `usage_accounts`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<AccountUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageLimit {
    /// "5-hour limit", "Weekly limit", "Weekly · Fable".
    pub label: String,
    /// 0–100 used.
    pub percent: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// The window's length: "5h", "7d".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub window: String,
    /// When this one was read (ms), where that's well before the others: the last answer left it
    /// out. A phone that shows it there leaves out the provider's own `as_of`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
}

// ---------------------------------------------------------------------------------------------
// Basecamp
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BasecampRange {
    #[default]
    Today,
    /// Since Monday.
    Week,
    All,
}

/// The Basecamp recap, worded as the Mac words it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Basecamp {
    pub range: BasecampRange,
    /// "Good evening, Monday 5 October", or "Good evening — on the trail since 3 June".
    pub greeting: String,
    /// "Today's trek", "This week's trek", "Your trek so far".
    pub title: String,
    /// When the recap was worked out (ms).
    pub updated_at: i64,
    /// "Ready for review": what needs the user first, then finished threads not looked at yet.
    #[serde(default)]
    pub review: Vec<ReviewRow>,
    /// Nothing on the trail in the range: `invitation` says so, and there's no recap.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub empty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invitation: Option<String>,
    /// The recap in sentences: text, numbers worth reading first, project and model badges.
    #[serde(default)]
    pub narrative: Vec<Span>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<RecapSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    #[serde(default)]
    pub tiles: Vec<Tile>,
    /// The range's totals, as the row of figures over the Mac's chart (`basecamp_v2`; missing when
    /// nothing happened in the range, as the rest of it below).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totals: Option<BasecampTotals>,
    /// Turns over the range, a bar an hour, day or few weeks (`basecamp_v2`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<BasecampChart>,
    /// The range by project, most tokens first (`basecamp_v2`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<BasecampRow>,
    /// The range by model, most tokens first (`basecamp_v2`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<BasecampRow>,
    /// "Waited on you" (`basecamp_waits`): missing when no agent asked anything in the range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits: Option<BasecampWaits>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRow {
    pub thread_id: String,
    pub title: String,
    pub status: ReviewStatus,
    /// "Approval", "Question", "Plan to review", "Paused until 3 PM", "Failed"; `None` when done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub agent: AgentRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectRef>,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    pub updated_at: i64,
    #[serde(default)]
    pub unseen: bool,
    /// Listed under "Needs you" (a request, a failure, a sub-agent waiting), else under "Needs
    /// review" (`basecamp_v2`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_you: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    NeedsYou,
    Failed,
    /// Stopped at a usage limit, to go on at its reset.
    Paused,
    Done,
}

/// A piece of the narrative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Span {
    Text {
        text: String,
    },
    /// A number worth reading first ("18 prompts").
    Strong {
        text: String,
    },
    /// A project, drawn as its badge.
    Project {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<ProjectRef>,
    },
    /// A model, drawn with its agent's logo.
    Model {
        text: String,
        agent: AgentRef,
    },
}

/// The recap's figures, for laying out a sentence of one's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecapSummary {
    pub prompts: u32,
    pub threads: u32,
    pub turns: u32,
    /// Agent time in seconds, and as the Mac says it ("1h 2m", "under a minute").
    pub agent_secs: u64,
    pub agent_time: String,
    pub tokens: u64,
    /// Turns that failed in the range.
    #[serde(default)]
    pub failed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_project: Option<ProjectShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_model: Option<ModelShare>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectShare {
    pub project: ProjectRef,
    pub prompts: u32,
    #[serde(default)]
    pub tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelShare {
    pub agent: AgentRef,
    /// "Claude Opus 5.5".
    pub label: String,
    #[serde(default)]
    pub tokens: u64,
    #[serde(default)]
    pub turns: u32,
    /// Its share of the reported tokens, in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<u32>,
}

/// The elevation profile: activity drawn as a mountain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Left to right.
    pub buckets: Vec<ProfileBucket>,
    /// The summit (the busiest stretch), if anything happened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summit: Option<usize>,
    /// The stretch "now" falls in, while the range is current (the hiker).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<usize>,
    /// Where "now" is across the range, 0–1.
    #[serde(default)]
    pub now_at: f32,
    /// The line over it: "Peak at 2 PM", "No activity yet".
    pub line: String,
    /// "18 prompts".
    pub total: String,
    /// Axis labels, at fractions of its width.
    #[serde(default)]
    pub ticks: Vec<Tick>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileBucket {
    /// How high it stands: agent minutes when turns were timed, else prompts.
    pub value: f32,
    /// "2–3 PM", "Tue 3–6 PM", "Sep 14", "week of Sep 8".
    pub label: String,
    /// What the Mac says over it when it's hovered: "2–3 PM · 4 prompts · 12m of agent time".
    pub line: String,
    #[serde(default)]
    pub prompts: u32,
    #[serde(default)]
    pub agent_secs: u64,
    #[serde(default)]
    pub tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tick {
    pub at: f32,
    pub label: String,
}

/// A stat tile: a quiet label, the figure, a note under it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub kind: TileKind,
    /// "Your best model", "Left on Claude Max".
    pub label: String,
    /// "Claude Opus 5.5", "182K tokens", "1h 2m", "64%".
    pub figure: String,
    /// "77% of tokens · 9 turns", "Nothing failed today", "5-hour limit · resets in 2h".
    pub note: String,
    /// The logo beside the figure (best model, plan left).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentRef>,
    /// The badge beside the figure (worked most on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectRef>,
    /// Tokens used so far through the range, 0–1, one point a stretch (tokens).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sparkline: Vec<f32>,
    /// How much is left, 0–100 (plan left: the bar).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileKind {
    BestModel,
    WorkedMostOn,
    Tokens,
    /// Agent time, with failed turns in its note.
    AgentTime,
    PlanLeft,
}

/// The range's totals, figures and the words the Mac shows for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasecampTotals {
    /// The user's threads that worked in the range.
    pub threads: u32,
    pub turns: u32,
    pub tokens: u64,
    /// "182K".
    pub tokens_label: String,
    /// What it cost at API prices: "$1.28", "—" when none of it has a price.
    pub cost: String,
    /// Turns that failed (the Mac draws them red when there are any).
    #[serde(default)]
    pub failed: u32,
    pub agent_secs: u64,
    /// "<1m", "42m", "1h 2m".
    pub agent_time: String,
}

/// Turns over the range: hours for today, days for the week, days (weeks past three months) for
/// all time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasecampChart {
    /// What a bar covers: "hour", "day", "week", "4 weeks" (the Mac's "Turns per hour").
    pub step: String,
    /// Left to right.
    pub bars: Vec<BasecampBar>,
    /// Axis labels, each under its bar.
    #[serde(default)]
    pub ticks: Vec<BasecampTick>,
    /// Every bar's turns, and as the Mac says it top right: "18 turns".
    pub turns: u32,
    pub total: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasecampBar {
    /// "2 PM–3 PM", "Tue, Oct 7", "Week of Oct 6".
    pub label: String,
    pub turns: u32,
    #[serde(default)]
    pub tokens: u64,
    /// What the Mac says over it when it's hovered: "2 PM–3 PM · 4 turns · 12K tokens".
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasecampTick {
    /// The bar it sits under.
    pub bar: u32,
    /// "6 AM", "Tue", "Oct 7".
    pub label: String,
}

/// A row of the tables by project and by model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasecampRow {
    /// The project's name ("No project"), or the model's ("Claude Opus 5.5").
    pub label: String,
    /// A project's badge (none: threads in no project).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectRef>,
    /// A model's agent, for its logo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentRef>,
    pub threads: u32,
    pub turns: u32,
    pub tokens: u64,
    /// "182K".
    pub tokens_label: String,
    /// "$1.28", "—".
    pub cost: String,
    #[serde(default)]
    pub failed: u32,
}

// ---------------------------------------------------------------------------------------------
// Notes
// ---------------------------------------------------------------------------------------------

/// A note in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSummary {
    pub id: String,
    /// Its first line with words in it, without markdown; "Untitled".
    pub title: String,
    /// The text after the title, on one line.
    #[serde(default)]
    pub preview: String,
    /// Last changed (ms).
    pub modified: i64,
}

/// A note, whole: markdown (colour and highlights are inline `<span style="color: …">` and
/// `<mark>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    pub modified: i64,
}

// ---------------------------------------------------------------------------------------------
// Git
// ---------------------------------------------------------------------------------------------

/// A folder's git status, as the Mac's Git panel shows it. For a thread in a worktree, its
/// changes against its base (its commits and what isn't committed yet).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GitStatus {
    #[serde(default)]
    pub is_repo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// Against the upstream (`has_upstream`), or for a worktree, against its base.
    #[serde(default)]
    pub ahead: u32,
    #[serde(default)]
    pub behind: u32,
    #[serde(default)]
    pub has_upstream: bool,
    #[serde(default)]
    pub files: Vec<ChangedFile>,
    /// For a worktree thread: what merging and removing it would do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<WorktreeStatus>,
    /// Another branch can be checked out here now; else `switch_blocked` says why.
    #[serde(default)]
    pub can_switch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_blocked: Option<String>,
    /// Of `files`, the paths marked viewed in review that haven't changed since (feature
    /// `diff_viewed`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub viewed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WorktreeStatus {
    pub branch: String,
    pub base: String,
    /// Files with changes not committed.
    #[serde(default)]
    pub uncommitted: u32,
    /// Commits not pushed, when the branch has an upstream.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unpushed: Option<u32>,
    /// Why it can't be merged into its base right now ("The project folder is on main, not
    /// develop…"); `None`: it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_blocked: Option<String>,
    /// Commits its base doesn't have (lost with the branch, if it's deleted).
    #[serde(default)]
    pub unmerged: u32,
    /// The folder is gone already.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitDiff {
    pub path: String,
    /// Unified diff text (an untracked file: all its lines, `+`).
    pub diff: String,
    /// It was longer than the Mac sends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GitBranches {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// Local branches, most recently committed first.
    #[serde(default)]
    pub branches: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

/// A slash command, as the composer's `/` picker lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInfo {
    /// Without the slash: `permissions full`, `compact`, `review`.
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub kind: CommandKind,
    /// One of Trek's own (answered by the Mac, not the agent).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trek: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    Command,
    Skill,
    Agent,
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

/// The Mac's settings a phone may see and change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacSettings {
    /// New threads' agent (its key), model (`None`: the agent's default), effort and access.
    pub default_agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    pub default_effort: String,
    pub default_access: Access,
    /// What a message to a working thread does.
    pub follow_up: SendMode,
    /// The Mac's own notifications.
    pub notifications: NotifyMode,
    pub push: PushSettings,
    /// Settle finished threads after this many idle days (0: never).
    pub auto_settle_days: u32,
    pub theme: Theme,
    /// Full access is unlocked on the Mac (only the Mac can change that).
    #[serde(default)]
    pub full_access: bool,
    /// The phone may allow a request for the rest of a session (only the Mac can change that;
    /// off, `allow_for_session` is refused).
    #[serde(default)]
    pub session_approvals: bool,
    /// At launch, the Mac resumes by itself the threads a quit or crash cut off (off: it offers
    /// them). Missing from an older Mac, which has no such setting to show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_interrupted: Option<bool>,
    /// A thread its usage limit stops carries on by itself on another account of its agent with
    /// room left (off: that's offered). Missing from an older Mac.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_on_other_account: Option<bool>,
    /// The phone may write permission rules: add one, remove one, or "Always allow…" from an
    /// approval card (only the Mac can change that; off, `rule_action` and `always_allow` are
    /// refused). Missing from a Mac before `rules`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone_rules: Option<bool>,
    /// The projects (by id) whose failing checks go back to their threads by themselves. Missing
    /// from a Mac before `failed_checks`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_failed_checks: Option<Vec<String>>,
    /// The computer holds its own sleep off for its paired devices while it's plugged in. Missing
    /// from one before `stay_reachable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stay_reachable: Option<bool>,
    /// Its system wouldn't hold the sleep off when last asked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stay_refused: bool,
    /// New threads start with what was last selected, on the computer or a phone:
    /// `default_agent`, `default_model` and `default_effort` say what that is now. Missing from a
    /// computer before `last_selected`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_selected: Option<bool>,
}

/// Notifications on the phone through ntfy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSettings {
    pub enabled: bool,
    pub when: PushWhen,
    /// The ntfy server, `https://ntfy.sh` or one of the user's own.
    pub server: String,
    /// The topic notes go to (empty until push is first turned on). Anyone who has it can read
    /// them: keep it private.
    #[serde(default)]
    pub topic: String,
    /// The topic on the web (`https://ntfy.sh/<topic>`): it opens in ntfy's web app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_url: Option<String>,
    /// ntfy's subscribe link, `ntfy://<host>/<topic>` (`ntfy://ntfy.sh/trek-…`). ntfy documents it
    /// for its Android app; its iOS app registers no link scheme (as of its 2026 source), so on
    /// an iPhone the topic is added by hand in ntfy (+, then the topic; another server under
    /// "Use another server").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscribe_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyMode {
    Off,
    Banner,
    Sound,
    BannerAndSound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PushWhen {
    /// Only while the user is away from the Mac (two minutes idle, or locked).
    Away,
    Always,
}

/// The Mac's theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follows macOS.
    System,
    Night,
    Paper,
}

/// ntfy's links for `topic` on `server`: the web page, and the `ntfy://` subscribe link.
pub fn ntfy_links(server: &str, topic: &str) -> (Option<String>, Option<String>) {
    if topic.is_empty() {
        return (None, None);
    }
    let server = server.trim().trim_end_matches('/');
    let host = server.split_once("://").map_or(server, |(_, h)| h);
    // `ntfy://` is https; a plain-http server says so (`?secure=false`).
    let insecure = if server.starts_with("http://") {
        "?secure=false"
    } else {
        ""
    };
    (
        Some(format!("{server}/{topic}")),
        Some(format!("ntfy://{host}/{topic}{insecure}")),
    )
}

// ---------------------------------------------------------------------------------------------
// Helpers shared with the desktop
// ---------------------------------------------------------------------------------------------

/// The most tool output an item carries (the Mac keeps the last 4 KiB).
pub const MAX_TOOL_OUTPUT: usize = 4096;

/// The last [`MAX_TOOL_OUTPUT`] bytes of `output`, cut at a char boundary.
pub fn truncate_output(output: &str) -> &str {
    last_bytes(output, MAX_TOOL_OUTPUT)
}

/// The last `most` bytes of `output`, or fewer: cut at a char boundary.
pub fn last_bytes(output: &str, most: usize) -> &str {
    if output.len() <= most {
        return output;
    }
    let mut start = output.len() - most;
    while !output.is_char_boundary(start) {
        start += 1;
    }
    &output[start..]
}

/// The hues (degrees) a project takes from its name when none is chosen: teal, green, magenta,
/// rose, violet, clear of ember, amber, red and the working blue (the desktop's
/// `trek_palette::PROJECT_HUES`, held equal by trek-app's tests).
pub const PROJECT_HUES: [u16; 5] = [175, 145, 300, 335, 272];

/// A project's hue in degrees: the one chosen for it, else one of [`PROJECT_HUES`] picked by its
/// name (the desktop's `ui::project_hue`, in degrees instead of 0–1).
pub fn project_hue(name: &str, chosen: Option<u16>) -> u16 {
    match chosen {
        Some(deg) => deg % 360,
        None => {
            let h = name
                .bytes()
                .fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
            PROJECT_HUES[h as usize % PROJECT_HUES.len()]
        }
    }
}

/// A project's two-letter badge (the desktop's monogram): the first two letters of a one-word
/// name, else the initials of its first two words; `·` for a name without letters.
pub fn monogram(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let letters: String = match words.as_slice() {
        [] => "·".into(),
        [one] => one.chars().take(2).collect(),
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}
