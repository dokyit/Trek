//! What the server needs from the app: the [`RemoteHost`] trait, the [`HostEvent`]s the app pushes,
//! and [`ChannelHost`], an adapter that turns trait calls into messages for a GPUI-style app to
//! drain on its own executor.

use std::future::Future;
use std::sync::Arc;

use tokio::sync::oneshot;

use crate::protocol::Power;
use crate::protocol::{
    AddNoteImageRequest, DesignBoard, DesignBoards, DesignPicture, DesignPictureRequest,
    DesignRequest, NoteAsset, NoteAssetRequest, NoteFileChunk, NoteFileRequest, NoteImage,
};
use crate::protocol::{AgentSendRequest, AgentSent, AgentThreadRequest};
use crate::protocol::{
    AlwaysAllowRequest, RuleActionRequest, RuleTest, RuleTestRequest, RulesList, SetViewedRequest,
    SwitchPreview,
};
use crate::protocol::{
    AnswerRequest, Attachment, AttachmentRequest, BackgroundOutput, Basecamp, BasecampRange,
    CommandInfo, ErrorCode, GitBranches, GitCommitRequest, GitDiff, GitDiffRequest, GitStatus,
    GitSwitchRequest, GitTarget, Icon, IconRequest, Item, MacSettings, NewThreadRequest, Note,
    NoteSummary, Open, PrefsRequest, QueueActionRequest, SaveNoteRequest, SearchRequest,
    SearchResults, SendRequest, SettingsChange, Snapshot, ThreadActionRequest, ThreadSummary,
    Transcript, TranscriptPage, TurnActionDone, TurnActionRequest, Usage, WorktreeRemoveRequest,
};
use crate::protocol::{
    BotActionRequest, BotAddRequest, BotChat, BotChatRequest, BotCheck, BotCheckRequest,
    BotEditRequest, BotHireRequest, BotKinds, BotPage, BotSeenRequest, BotSendRequest, BotsList,
    ConnectionActionRequest, ConnectionCatalog, ConnectionsList, PhoneSignIn, PhoneSignInRequest,
};
use crate::protocol::{
    CardActionRequest, CloneProjectRequest, FileUpload, MachineInfo, PhoneUpdate, ServerMessage,
    UpdatePhoneRequest,
};
use crate::protocol::{CarryAsk, CarryBytes, CarryMove, CarryPack, CarryPiece, CarryTake};
use crate::protocol::{ContextCard, Media, MediaRequest, TurnPreview, TurnPreviewRequest};
use crate::protocol::{PullRequests, PullRequestsChanged, PullRequestsRequest};
use crate::protocol::{ScheduleReply, ScheduleRequest};
use crate::protocol::{SideChat, SideChatRequest, UploadPart, UploadProgress};
use crate::protocol::{SubAgentActionRequest, SubAgentRequest, SubAgentView};
use crate::protocol::{ToolOutput, ToolOutputRequest, TurnDiffRequest};
use crate::protocol::{WakeInfo, WakePeersRequest, WakeRequest};
use crate::staff::{StaffActionRequest, StaffInfo};

pub type HostResult<T> = Result<T, HostError>;

/// A failed host call; the phone receives it as `error {code, message}`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct HostError {
    pub code: ErrorCode,
    pub message: String,
}

impl HostError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// No such thread, project, agent or request.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    /// The request conflicts with the current state (e.g. it was already answered).
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message)
    }

    /// The request is malformed for this host (e.g. an answer of the wrong kind).
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::BadRequest, message)
    }

    /// Anything else that went wrong on the Mac.
    pub fn other(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::HostError, message)
    }

    /// `clone_project`: git couldn't clone; `detail` is what it said.
    pub fn clone_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::CloneFailed, detail)
    }
}

/// Where [`RemoteHost::clone_project`] reports git's progress: each line reaches the machine that
/// asked as `clone_progress {folder, line}`, ahead of the reply. Cheap to clone; lines sent after
/// the connection went away are dropped.
#[derive(Clone)]
pub struct CloneProgress {
    folder: String,
    sink: Arc<dyn Fn(ServerMessage) + Send + Sync>,
}

impl CloneProgress {
    /// Progress for a clone into `folder`, handed to `sink` as `clone_progress` messages (the
    /// server makes these; tests and other drivers may too).
    pub fn new(
        folder: impl Into<String>,
        sink: impl Fn(ServerMessage) + Send + Sync + 'static,
    ) -> Self {
        Self {
            folder: folder.into(),
            sink: Arc::new(sink),
        }
    }

    /// The folder being cloned into, as the request named it.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// One line of git's output (`Receiving objects:  42% (420/1000)`).
    pub fn line(&self, line: impl Into<String>) {
        (self.sink)(ServerMessage::CloneProgress {
            folder: self.folder.clone(),
            line: line.into(),
        });
    }
}

impl std::fmt::Debug for CloneProgress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloneProgress")
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// The app behind the server. Every method is called from the server's tokio tasks.
pub trait RemoteHost: Send + Sync + 'static {
    /// Every thread (with its section), project and agent.
    fn snapshot(&self) -> impl Future<Output = HostResult<Snapshot>> + Send;
    /// A thread's full transcript, with stable item ids and a monotonic per-thread seq.
    fn transcript(&self, thread_id: &str) -> impl Future<Output = HostResult<Transcript>> + Send;
    /// A follow-up message (steer, queue, or start a turn on an idle thread). `Some` when the
    /// phone carries on by itself (`/new` opens its new-thread sheet).
    fn send(&self, req: SendRequest) -> impl Future<Output = HostResult<Option<Open>>> + Send;
    /// Start a thread; returns its id.
    fn new_thread(&self, req: NewThreadRequest) -> impl Future<Output = HostResult<String>> + Send;
    /// Answer a pending approval, question or plan.
    fn answer(&self, req: AnswerRequest) -> impl Future<Output = HostResult<()>> + Send;
    /// Stop a running turn.
    fn interrupt(&self, thread_id: &str) -> impl Future<Output = HostResult<()>> + Send;
    /// The user saw the thread on the phone.
    fn mark_seen(&self, thread_id: &str) -> impl Future<Output = HostResult<()>> + Send {
        let _ = thread_id;
        async { Ok(()) }
    }
    /// The user is typing a message for the thread: its agent can start.
    fn typing(&self, thread_id: &str) -> impl Future<Output = HostResult<()>> + Send {
        let _ = thread_id;
        async { Ok(()) }
    }
    /// Change a thread's agent, model, effort, access or plan mode.
    fn set_prefs(&self, req: PrefsRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        async {
            Err(HostError::bad_request(
                "This Mac can't change a thread's settings",
            ))
        }
    }
    /// Pin, settle, archive or rename a thread.
    fn thread_action(
        &self,
        req: ThreadActionRequest,
    ) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        async { Err(HostError::bad_request("This Mac can't do that to a thread")) }
    }

    // What follows came after the first phones: a host that doesn't do it says so (an older Mac
    // answers `bad_request` for the unknown type itself).

    /// Plan limits of every agent that reports them.
    fn usage(&self) -> impl Future<Output = HostResult<Usage>> + Send {
        unsupported("show usage")
    }
    /// The Basecamp recap of `range`.
    fn basecamp(&self, range: BasecampRange) -> impl Future<Output = HostResult<Basecamp>> + Send {
        let _ = range;
        unsupported("show Basecamp")
    }
    /// Every note, newest first.
    fn notes(&self) -> impl Future<Output = HostResult<Vec<NoteSummary>>> + Send {
        unsupported("show notes")
    }
    fn note(&self, note_id: &str) -> impl Future<Output = HostResult<Note>> + Send {
        let _ = note_id;
        unsupported("show notes")
    }
    fn create_note(&self, body: String) -> impl Future<Output = HostResult<Note>> + Send {
        let _ = body;
        unsupported("write notes")
    }
    /// Write a note; `conflict` when it changed since the phone's copy.
    fn save_note(&self, req: SaveNoteRequest) -> impl Future<Output = HostResult<Note>> + Send {
        let _ = req;
        unsupported("write notes")
    }
    fn delete_note(&self, note_id: &str) -> impl Future<Output = HostResult<()>> + Send {
        let _ = note_id;
        unsupported("delete notes")
    }
    fn git_status(&self, target: GitTarget) -> impl Future<Output = HostResult<GitStatus>> + Send {
        let _ = target;
        unsupported("show git")
    }
    fn git_diff(&self, req: GitDiffRequest) -> impl Future<Output = HostResult<GitDiff>> + Send {
        let _ = req;
        unsupported("show git")
    }
    fn turn_diff(&self, req: TurnDiffRequest) -> impl Future<Output = HostResult<GitDiff>> + Send {
        let _ = req;
        unsupported("show a turn's diff")
    }
    fn tool_output(
        &self,
        req: ToolOutputRequest,
    ) -> impl Future<Output = HostResult<ToolOutput>> + Send {
        let _ = req;
        unsupported("send a tool's whole output")
    }
    fn git_commit(&self, req: GitCommitRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("commit")
    }
    fn git_push(&self, target: GitTarget) -> impl Future<Output = HostResult<()>> + Send {
        let _ = target;
        unsupported("push")
    }
    fn git_branches(
        &self,
        target: GitTarget,
    ) -> impl Future<Output = HostResult<GitBranches>> + Send {
        let _ = target;
        unsupported("list branches")
    }
    fn git_switch(&self, req: GitSwitchRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("switch branches")
    }
    fn worktree_merge(&self, thread_id: &str) -> impl Future<Output = HostResult<()>> + Send {
        let _ = thread_id;
        unsupported("merge worktrees")
    }
    fn worktree_remove(
        &self,
        req: WorktreeRemoveRequest,
    ) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("remove worktrees")
    }
    /// The slash commands a thread offers.
    fn commands(
        &self,
        thread_id: &str,
    ) -> impl Future<Output = HostResult<Vec<CommandInfo>>> + Send {
        let _ = thread_id;
        unsupported("list commands")
    }
    fn settings(&self) -> impl Future<Output = HostResult<MacSettings>> + Send {
        unsupported("show its settings")
    }
    /// Change the settings a phone may; returns them as they are now.
    fn set_settings(
        &self,
        change: SettingsChange,
    ) -> impl Future<Output = HostResult<MacSettings>> + Send {
        let _ = change;
        unsupported("change its settings")
    }
    /// `transcript` for a phone that has seen up to `after_seq` and wants at most the last
    /// `limit` items of a full one. A host may serve just that (the server cuts it to fit either
    /// way): only items newer than `after_seq` when `base <= after_seq <= seq`, else the last
    /// `limit` items with `more` set when it left any out. By default, the whole transcript.
    fn transcript_for(
        &self,
        thread_id: &str,
        after_seq: Option<u64>,
        limit: Option<u32>,
    ) -> impl Future<Output = HostResult<Transcript>> + Send {
        let _ = (after_seq, limit);
        self.transcript(thread_id)
    }
    /// The items just before item `before` (at most `limit`, already capped at `MAX_PAGE`). By
    /// default cut from the whole transcript.
    fn transcript_before(
        &self,
        thread_id: &str,
        before: &str,
        limit: u32,
    ) -> impl Future<Output = HostResult<TranscriptPage>> + Send {
        async move {
            let transcript = self.transcript(thread_id).await?;
            transcript
                .page_before(before, limit)
                .ok_or_else(|| HostError::not_found("No such item"))
        }
    }
    /// Undo, retry, fork or rewind a turn, as the Mac's buttons do.
    fn turn_action(
        &self,
        req: TurnActionRequest,
    ) -> impl Future<Output = HostResult<TurnActionDone>> + Send {
        let _ = req;
        unsupported("undo, retry or fork turns")
    }
    /// Threads whose title or messages match `req.query`.
    fn search(&self, req: SearchRequest) -> impl Future<Output = HostResult<SearchResults>> + Send {
        let _ = req;
        unsupported("search")
    }
    /// Spend a granted rate-limit reset; done once it's spent.
    fn use_reset(&self, credit_id: &str) -> impl Future<Output = HostResult<()>> + Send {
        let _ = credit_id;
        unsupported("use resets")
    }
    /// Change or drop a queued follow-up; a dropped one's text comes back.
    fn queue_action(
        &self,
        req: QueueActionRequest,
    ) -> impl Future<Output = HostResult<Option<String>>> + Send {
        let _ = req;
        unsupported("change queued messages")
    }
    /// One of a message's images, scaled down.
    fn attachment(
        &self,
        req: AttachmentRequest,
    ) -> impl Future<Output = HostResult<Attachment>> + Send {
        let _ = req;
        unsupported("send images")
    }
    /// The end of a background task's output.
    fn background_output(
        &self,
        thread_id: &str,
        task_id: &str,
    ) -> impl Future<Output = HostResult<BackgroundOutput>> + Send {
        let _ = (thread_id, task_id);
        unsupported("show background tasks")
    }
    fn stop_background(
        &self,
        thread_id: &str,
        task_id: &str,
    ) -> impl Future<Output = HostResult<()>> + Send {
        let _ = (thread_id, task_id);
        unsupported("stop background tasks")
    }
    /// An added agent's or a project's icon.
    fn icon(&self, req: IconRequest) -> impl Future<Output = HostResult<Icon>> + Send {
        let _ = req;
        unsupported("send icons")
    }
    /// One of a note's pictures, scaled down.
    fn note_asset(
        &self,
        req: NoteAssetRequest,
    ) -> impl Future<Output = HostResult<NoteAsset>> + Send {
        let _ = req;
        unsupported("send notes' pictures")
    }
    /// Keep a photo with the notes; its link comes back.
    fn add_note_image(
        &self,
        req: AddNoteImageRequest,
    ) -> impl Future<Output = HostResult<NoteImage>> + Send {
        let _ = req;
        unsupported("add pictures to notes")
    }
    /// A piece of a file kept with the notes, as it is on disk.
    fn note_file(
        &self,
        req: NoteFileRequest,
    ) -> impl Future<Output = HostResult<NoteFileChunk>> + Send {
        let _ = req;
        unsupported("send notes' files")
    }

    // Another Trek driving this one (`docs/MULTI-MACHINE.md`, feature `machines`).

    /// What this machine is: its name, platform, Trek's version and the home folder.
    fn machine_info(&self) -> impl Future<Output = HostResult<MachineInfo>> + Send {
        unsupported("say what machine it is")
    }
    /// `git clone req.url req.folder` (already checked by the server: [`CloneProjectRequest::check`]),
    /// expanding a leading `~/`; refuse (`conflict`) a folder that exists and isn't empty; report
    /// git's output through `progress`; register the folder as a project named `req.name` and
    /// return its id (then push a `Snapshot`). A failed clone is [`HostError::clone_failed`].
    fn clone_project(
        &self,
        req: CloneProjectRequest,
        progress: CloneProgress,
    ) -> impl Future<Output = HostResult<String>> + Send {
        let _ = (req, progress);
        unsupported("clone projects")
    }
    /// Write `files` under the project's folder. The server has checked the paths
    /// ([`crate::protocol::safe_relative_path`]) and the size; the host still writes under the
    /// folder only, creating parent folders, replacing a file but never following a symbolic link
    /// out of it, with each file's `mode`.
    fn put_files(
        &self,
        project_id: &str,
        files: Vec<FileUpload>,
    ) -> impl Future<Output = HostResult<()>> + Send {
        let _ = (project_id, files);
        unsupported("receive files")
    }
    /// A card's button (Merge, Resolve conflicts, Re-run), as the Mac's own does: `not_found`
    /// for a card that isn't there, `conflict` for one that doesn't offer it any more.
    fn card_action(&self, req: CardActionRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("act on cards")
    }

    /// Build Trek for the iPhone and install it (`phone_update.rs`, feature `update_phone`):
    /// return once it has started (a run already going counts), and report how it goes through
    /// [`HostEvent::PhoneUpdate`]. A Mac that can't start it says why, in plain words.
    fn update_phone(&self, req: UpdatePhoneRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("update the iPhone app")
    }

    // Showing a thread as the Mac does (`thread_parity.rs`).

    /// A file the thread's items name (feature `media`): `not_found` for any other ("That file
    /// isn't part of this thread"), whatever the path.
    fn media(&self, req: MediaRequest) -> impl Future<Output = HostResult<Media>> + Send {
        let _ = req;
        unsupported("send a thread's files")
    }
    /// The context ring's card (feature `context_card`): `not_found` while the thread has no
    /// context report.
    fn context_card(
        &self,
        thread_id: &str,
    ) -> impl Future<Output = HostResult<ContextCard>> + Send {
        let _ = thread_id;
        unsupported("show the context card")
    }
    /// What the confirmation before an undo, retry or rewind says (feature `turn_preview`):
    /// `conflict` while a turn runs.
    fn turn_preview(
        &self,
        req: TurnPreviewRequest,
    ) -> impl Future<Output = HostResult<TurnPreview>> + Send {
        let _ = req;
        unsupported("preview a turn's undo")
    }

    /// A piece of a file the phone sends with a message (feature `uploads`), already checked
    /// ([`UploadPart::check`]): decode it ([`UploadPart::decode`]) and write it after the pieces
    /// before it, off the thread that answers the rest; refuse (`bad_request`, ending the upload)
    /// one that doesn't start where the last ended. Once the whole file is in, keep it under its
    /// name and remember its id for `send.files` and `new_thread.files`.
    fn upload_part(
        &self,
        req: UploadPart,
    ) -> impl Future<Output = HostResult<UploadProgress>> + Send {
        let _ = req;
        unsupported("receive files from the phone")
    }

    /// The side chat beside a thread (feature `side_chat`): without `text` the newest one it has
    /// (no `side` when it has none), with `text` a new one started with that message, without
    /// moving anything on the Mac's own screen. `not_found` for a thread that's gone,
    /// `bad_request` for a side chat (it has none of its own).
    fn side_chat(&self, req: SideChatRequest) -> impl Future<Output = HostResult<SideChat>> + Send {
        let _ = req;
        unsupported("open a side chat")
    }

    /// What one of the agent's own sub-agents has done so far (feature `sub_agent_view`).
    /// `not_found` for a thread that's gone or a call that started no sub-agent.
    fn sub_agent(
        &self,
        req: SubAgentRequest,
    ) -> impl Future<Output = HostResult<SubAgentView>> + Send {
        let _ = req;
        unsupported("show a sub-agent")
    }

    /// Stop one of the agent's own sub-agents, or send it a message (feature `sub_agent_view`);
    /// `bad_request` when its agent can't take that now.
    fn sub_agent_action(
        &self,
        req: SubAgentActionRequest,
    ) -> impl Future<Output = HostResult<SubAgentView>> + Send {
        let _ = req;
        unsupported("steer a sub-agent")
    }

    /// What a move to another agent waiting for `thread_id`'s next message carries (feature
    /// `switch_preview`); `not_found` when no move waits.
    fn switch_preview(
        &self,
        thread_id: &str,
    ) -> impl Future<Output = HostResult<SwitchPreview>> + Send {
        let _ = thread_id;
        unsupported("preview a switch")
    }

    /// The user's permission rules (feature `rules`).
    fn rules(&self) -> impl Future<Output = HostResult<RulesList>> + Send {
        unsupported("show your rules")
    }

    /// Add a rule or remove one (feature `rules`); refused unless the Mac lets phones write rules.
    fn rule_action(
        &self,
        req: RuleActionRequest,
    ) -> impl Future<Output = HostResult<RulesList>> + Send {
        let _ = req;
        unsupported("change your rules")
    }

    /// What the rules say about a call, at each level (feature `rules`).
    fn rule_test(&self, req: RuleTestRequest) -> impl Future<Output = HostResult<RuleTest>> + Send {
        let _ = req;
        unsupported("try your rules")
    }

    /// An approval card's "Add rule and allow" (feature `rules`).
    fn always_allow(&self, req: AlwaysAllowRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("add a rule")
    }

    /// Mark a changed file viewed, or not, and the folder's status after (feature `diff_viewed`).
    fn set_viewed(
        &self,
        req: SetViewedRequest,
    ) -> impl Future<Output = HostResult<GitStatus>> + Send {
        let _ = req;
        unsupported("mark files viewed")
    }

    /// Every bot and what Add offers (feature `bots`).
    fn bots(&self) -> impl Future<Output = HostResult<BotsList>> + Send {
        unsupported("show your bots")
    }

    /// Pause, resume or remove a bot, give it its key, take it over (feature `bots`).
    fn bot_action(
        &self,
        req: BotActionRequest,
    ) -> impl Future<Output = HostResult<BotsList>> + Send {
        let _ = req;
        unsupported("change your bots")
    }

    /// Check a bot's credential, or how a check that waits stands (feature `bots`).
    fn bot_check(&self, req: BotCheckRequest) -> impl Future<Output = HostResult<BotCheck>> + Send {
        let _ = req;
        unsupported("check a bot")
    }

    /// Add the bots a check found (feature `bots`).
    fn bot_add(&self, req: BotAddRequest) -> impl Future<Output = HostResult<BotsList>> + Send {
        let _ = req;
        unsupported("add a bot")
    }

    /// Make one of Trek's own bots (feature `bots`).
    fn bot_hire(&self, req: BotHireRequest) -> impl Future<Output = HostResult<BotsList>> + Send {
        let _ = req;
        unsupported("make a bot")
    }

    /// Every kind New bot offers (feature `bot_setup`).
    fn bot_kinds(&self) -> impl Future<Output = HostResult<BotKinds>> + Send {
        unsupported("list the kinds of bot")
    }

    /// Change one of Trek's own bots (feature `bot_setup`).
    fn bot_edit(&self, req: BotEditRequest) -> impl Future<Output = HostResult<BotPage>> + Send {
        let _ = req;
        unsupported("change a bot")
    }

    /// A page of a conversation with another platform's bot (feature `bot_chats`).
    fn bot_chat(&self, req: BotChatRequest) -> impl Future<Output = HostResult<BotChat>> + Send {
        let _ = req;
        unsupported("read a bot's chat")
    }

    /// A message to a bot (feature `bot_chats`): the thread it went to, for one of Trek's own, and
    /// what `send` answers.
    fn bot_send(
        &self,
        req: BotSendRequest,
    ) -> impl Future<Output = HostResult<(Option<String>, Option<Open>)>> + Send {
        let _ = req;
        unsupported("write to a bot")
    }

    /// The user is looking at a bot's chat (feature `bot_chats`).
    fn bot_seen(&self, req: BotSeenRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("mark a bot's chat as seen")
    }

    /// A bot's page, to read (feature `bot_chats`).
    fn bot_page(&self, bot_id: String) -> impl Future<Output = HostResult<BotPage>> + Send {
        let _ = bot_id;
        unsupported("show a bot's page")
    }

    /// The user's MCP servers (feature `connections`).
    fn connections(&self) -> impl Future<Output = HostResult<ConnectionsList>> + Send {
        unsupported("show your connections")
    }

    /// Every listed server (feature `connections`).
    fn connection_catalog(&self) -> impl Future<Output = HostResult<ConnectionCatalog>> + Send {
        unsupported("list integrations")
    }

    /// Add, remove, switch, sign in or out of a server (feature `connections`).
    fn connection_action(
        &self,
        req: ConnectionActionRequest,
    ) -> impl Future<Output = HostResult<ConnectionsList>> + Send {
        let _ = req;
        unsupported("change your connections")
    }

    /// A connection's sign-in, done on the phone (feature `phone_sign_in`).
    fn phone_sign_in(
        &self,
        req: PhoneSignInRequest,
    ) -> impl Future<Output = HostResult<PhoneSignIn>> + Send {
        let _ = req;
        unsupported("sign in from a phone")
    }

    /// A thread started for an agent on the computer that asks (feature `agent_threads`): its id
    /// here. `not_found` for an agent or project that isn't here, `bad_request` for what the
    /// agent may not start (see [`AgentThreadRequest`]).
    fn agent_thread(
        &self,
        req: AgentThreadRequest,
    ) -> impl Future<Output = HostResult<String>> + Send {
        let _ = req;
        unsupported("start threads for another computer's agents")
    }

    /// A message from an agent on the computer that asks (feature `agent_threads`). `conflict`
    /// while the thread waits on the person.
    fn agent_send(
        &self,
        req: AgentSendRequest,
    ) -> impl Future<Output = HostResult<AgentSent>> + Send {
        let _ = req;
        unsupported("take messages from another computer's agents")
    }

    /// Start the agent's own sign-in on this computer (feature `agent_sign_in`). Answered once
    /// it has started; the agent joins the snapshot's list when the person has finished it.
    fn agent_sign_in(&self, agent: String) -> impl Future<Output = HostResult<()>> + Send {
        let _ = agent;
        unsupported("sign in to an agent")
    }

    /// How this computer can be woken over the network (feature `wake`).
    fn wake_info(&self) -> impl Future<Output = HostResult<WakeInfo>> + Send {
        unsupported("say how to wake it")
    }

    /// Meet the computers a paired device introduces, and keep how to wake each: the ids of those
    /// this one could wake now (feature `wake`).
    fn wake_peers(
        &self,
        req: WakePeersRequest,
    ) -> impl Future<Output = HostResult<Vec<String>>> + Send {
        let _ = req;
        unsupported("wake other computers")
    }

    /// Send the packet that wakes a computer the device introduced (see [`WakeRequest`]).
    fn wake(&self, req: WakeRequest) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("wake other computers")
    }

    /// The boards of designs (feature `designs`).
    fn designs(&self) -> impl Future<Output = HostResult<DesignBoards>> + Send {
        unsupported("show your designs")
    }

    /// One board (feature `designs`).
    fn design(&self, req: DesignRequest) -> impl Future<Output = HostResult<DesignBoard>> + Send {
        let _ = req;
        unsupported("show a board of designs")
    }

    /// A picture on a board (feature `designs`).
    fn design_picture(
        &self,
        req: DesignPictureRequest,
    ) -> impl Future<Output = HostResult<DesignPicture>> + Send {
        let _ = req;
        unsupported("show a design")
    }

    /// The projects' pull requests, as last read, at once (feature `pull_requests`). The device has
    /// the page open from now on: [`crate::RemoteHandle::pull_requests_open`] says for how long any
    /// has, and while one does, what changes is pushed as [`HostEvent::PullRequests`].
    fn pull_requests(
        &self,
        req: PullRequestsRequest,
    ) -> impl Future<Output = HostResult<PullRequests>> + Send {
        let _ = req;
        unsupported("show pull requests")
    }

    // A thread carried here from another of the user's computers, and back (feature `carry`).

    /// Which of the commits the project has.
    fn carry_ask(&self, req: CarryAsk) -> impl Future<Output = HostResult<Vec<String>>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// Take the thread: its id here, once its files are in place and it has started.
    fn carry_take(&self, req: CarryTake) -> impl Future<Output = HostResult<String>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// The thread a move made here (see [`crate::protocol::ClientMessage::CarryState`]).
    fn carry_state(&self, req: CarryMove) -> impl Future<Output = HostResult<String>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// Stop the thread and pack what it did.
    fn carry_back(&self, req: CarryMove) -> impl Future<Output = HostResult<CarryPack>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// A piece of what was packed.
    fn carry_piece(&self, req: CarryPiece) -> impl Future<Output = HostResult<CarryBytes>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// The other computer has the thread now.
    fn carry_done(&self, req: CarryMove) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// The other computer couldn't take it back: it goes on here.
    fn carry_stay(&self, req: CarryMove) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// The other computer went on without what was done here: it's closed here.
    fn carry_apart(&self, req: CarryMove) -> impl Future<Output = HostResult<()>> + Send {
        let _ = req;
        unsupported("carry threads on")
    }

    /// A schedule of another computer's bot (feature `schedules`).
    fn schedule(
        &self,
        req: ScheduleRequest,
    ) -> impl Future<Output = HostResult<ScheduleReply>> + Send {
        let _ = req;
        unsupported("run other computers' schedules")
    }

    /// No phone has `thread_id` open any more (its last subscriber unsubscribed or went away):
    /// the host can stop following its transcript. A `transcript` call for it after this starts
    /// following it again. Called as it happens, in order with the calls that follow.
    fn unwatch(&self, thread_id: &str) {
        let _ = thread_id;
    }
}

fn unsupported<T>(what: &str) -> std::future::Ready<HostResult<T>> {
    std::future::ready(Err(HostError::bad_request(format!(
        "This Mac can't {what}"
    ))))
}

/// A change the app pushes to connected phones through [`crate::RemoteHandle::push`].
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)] // short-lived: one per change, straight to the phones
pub enum HostEvent {
    /// Replace everything (to every authenticated phone).
    Snapshot(Snapshot),
    /// Upsert one thread (to every authenticated phone).
    Thread(ThreadSummary),
    /// Upsert one thread the list leaves out (a sub-agent's, one opened from a search), as
    /// `unlisted` (to every authenticated phone).
    Unlisted(ThreadSummary),
    /// A thread is gone, by id (to every authenticated phone).
    ThreadRemoved(String),
    /// Upsert one transcript item (to phones subscribed to the thread).
    Item { thread_id: String, item: Item },
    /// The thread was rewound or rewritten; subscribers re-subscribe (to phones subscribed to it).
    TranscriptReset(String),
    /// More of the thread changed at once than is told item by item ([`crate::MAX_CATCH_UP`]), up to
    /// `seq`: subscribers re-subscribe, unless they've had an answer that reaches that far.
    ManyItems { thread_id: String, seq: u64 },
    /// How an iPhone update is going, as `phone_update` (to every authenticated phone).
    PhoneUpdate(PhoneUpdate),
    /// The system is about to sleep, as `going_to_sleep` (to every authenticated phone).
    GoingToSleep { power: Option<Power> },
    /// It's awake after all, or again, as `awake` (to every authenticated phone).
    Awake,
    /// What changed in the list of pull requests (to devices with its page open).
    PullRequests(PullRequestsChanged),
}

// ---------------------------------------------------------------------------------------------
// ChannelHost
// ---------------------------------------------------------------------------------------------

/// A reply slot for one [`HostRequest`].
pub type Reply<T> = oneshot::Sender<HostResult<T>>;

/// One [`RemoteHost`] call, made into a message. Answer it by sending on `reply` (dropping the
/// reply sends `host_error` to the phone).
#[derive(Debug)]
pub enum HostRequest {
    Snapshot {
        reply: Reply<Snapshot>,
    },
    /// See [`RemoteHost::transcript_for`].
    Transcript {
        thread_id: String,
        after_seq: Option<u64>,
        limit: Option<u32>,
        reply: Reply<Transcript>,
    },
    TranscriptBefore {
        thread_id: String,
        before: String,
        limit: u32,
        reply: Reply<TranscriptPage>,
    },
    TurnAction {
        req: TurnActionRequest,
        reply: Reply<TurnActionDone>,
    },
    /// No phone has the thread open any more (nothing to reply).
    Unwatch {
        thread_id: String,
    },
    Send {
        req: SendRequest,
        reply: Reply<Option<Open>>,
    },
    NewThread {
        req: NewThreadRequest,
        reply: Reply<String>,
    },
    Answer {
        req: AnswerRequest,
        reply: Reply<()>,
    },
    Interrupt {
        thread_id: String,
        reply: Reply<()>,
    },
    MarkSeen {
        thread_id: String,
        reply: Reply<()>,
    },
    Typing {
        thread_id: String,
        reply: Reply<()>,
    },
    SetPrefs {
        req: PrefsRequest,
        reply: Reply<()>,
    },
    ThreadAction {
        req: ThreadActionRequest,
        reply: Reply<()>,
    },
    Usage {
        reply: Reply<Usage>,
    },
    Basecamp {
        range: BasecampRange,
        reply: Reply<Basecamp>,
    },
    Notes {
        reply: Reply<Vec<NoteSummary>>,
    },
    Note {
        note_id: String,
        reply: Reply<Note>,
    },
    CreateNote {
        body: String,
        reply: Reply<Note>,
    },
    SaveNote {
        req: SaveNoteRequest,
        reply: Reply<Note>,
    },
    DeleteNote {
        note_id: String,
        reply: Reply<()>,
    },
    GitStatus {
        target: GitTarget,
        reply: Reply<GitStatus>,
    },
    GitDiff {
        req: GitDiffRequest,
        reply: Reply<GitDiff>,
    },
    TurnDiff {
        req: TurnDiffRequest,
        reply: Reply<GitDiff>,
    },
    ToolOutput {
        req: ToolOutputRequest,
        reply: Reply<ToolOutput>,
    },
    GitCommit {
        req: GitCommitRequest,
        reply: Reply<()>,
    },
    GitPush {
        target: GitTarget,
        reply: Reply<()>,
    },
    GitBranches {
        target: GitTarget,
        reply: Reply<GitBranches>,
    },
    GitSwitch {
        req: GitSwitchRequest,
        reply: Reply<()>,
    },
    WorktreeMerge {
        thread_id: String,
        reply: Reply<()>,
    },
    WorktreeRemove {
        req: WorktreeRemoveRequest,
        reply: Reply<()>,
    },
    Commands {
        thread_id: String,
        reply: Reply<Vec<CommandInfo>>,
    },
    Settings {
        reply: Reply<MacSettings>,
    },
    SetSettings {
        change: SettingsChange,
        reply: Reply<MacSettings>,
    },
    Search {
        req: SearchRequest,
        reply: Reply<SearchResults>,
    },
    UseReset {
        credit_id: String,
        reply: Reply<()>,
    },
    QueueAction {
        req: QueueActionRequest,
        reply: Reply<Option<String>>,
    },
    Attachment {
        req: AttachmentRequest,
        reply: Reply<Attachment>,
    },
    BackgroundOutput {
        thread_id: String,
        task_id: String,
        reply: Reply<BackgroundOutput>,
    },
    StopBackground {
        thread_id: String,
        task_id: String,
        reply: Reply<()>,
    },
    Icon {
        req: IconRequest,
        reply: Reply<Icon>,
    },
    NoteAsset {
        req: NoteAssetRequest,
        reply: Reply<NoteAsset>,
    },
    AddNoteImage {
        req: AddNoteImageRequest,
        reply: Reply<NoteImage>,
    },
    NoteFile {
        req: NoteFileRequest,
        reply: Reply<NoteFileChunk>,
    },
    /// See [`RemoteHost::machine_info`].
    MachineInfo {
        reply: Reply<MachineInfo>,
    },
    /// See [`RemoteHost::clone_project`]: git's output goes to `progress` while it runs; the
    /// reply is the new project's id.
    CloneProject {
        req: CloneProjectRequest,
        progress: CloneProgress,
        reply: Reply<String>,
    },
    /// See [`RemoteHost::put_files`].
    PutFiles {
        project_id: String,
        files: Vec<FileUpload>,
        reply: Reply<()>,
    },
    /// See [`RemoteHost::card_action`].
    CardAction {
        req: CardActionRequest,
        reply: Reply<()>,
    },
    /// See [`RemoteHost::update_phone`].
    UpdatePhone {
        req: UpdatePhoneRequest,
        reply: Reply<()>,
    },
    /// See [`RemoteHost::media`].
    Media {
        req: MediaRequest,
        reply: Reply<Media>,
    },
    /// See [`RemoteHost::context_card`].
    ContextCard {
        thread_id: String,
        reply: Reply<ContextCard>,
    },
    /// See [`RemoteHost::turn_preview`].
    TurnPreview {
        req: TurnPreviewRequest,
        reply: Reply<TurnPreview>,
    },
    /// See [`RemoteHost::upload_part`].
    UploadPart {
        req: UploadPart,
        reply: Reply<UploadProgress>,
    },
    /// See [`RemoteHost::side_chat`].
    SideChat {
        req: SideChatRequest,
        reply: Reply<SideChat>,
    },
    /// See [`RemoteHost::sub_agent`].
    SubAgent {
        req: SubAgentRequest,
        reply: Reply<SubAgentView>,
    },
    /// See [`RemoteHost::sub_agent_action`].
    SubAgentAction {
        req: SubAgentActionRequest,
        reply: Reply<SubAgentView>,
    },
    SwitchPreview {
        thread_id: String,
        reply: Reply<SwitchPreview>,
    },
    Rules {
        reply: Reply<RulesList>,
    },
    RuleAction {
        req: RuleActionRequest,
        reply: Reply<RulesList>,
    },
    RuleTest {
        req: RuleTestRequest,
        reply: Reply<RuleTest>,
    },
    AlwaysAllow {
        req: AlwaysAllowRequest,
        reply: Reply<()>,
    },
    SetViewed {
        req: SetViewedRequest,
        reply: Reply<GitStatus>,
    },
    Bots {
        reply: Reply<BotsList>,
    },
    BotAction {
        req: BotActionRequest,
        reply: Reply<BotsList>,
    },
    BotCheck {
        req: BotCheckRequest,
        reply: Reply<BotCheck>,
    },
    BotAdd {
        req: BotAddRequest,
        reply: Reply<BotsList>,
    },
    BotHire {
        req: BotHireRequest,
        reply: Reply<BotsList>,
    },
    BotKinds {
        reply: Reply<BotKinds>,
    },
    BotEdit {
        req: BotEditRequest,
        reply: Reply<BotPage>,
    },
    BotChat {
        req: BotChatRequest,
        reply: Reply<BotChat>,
    },
    BotSend {
        req: BotSendRequest,
        reply: Reply<(Option<String>, Option<Open>)>,
    },
    BotSeen {
        req: BotSeenRequest,
        reply: Reply<()>,
    },
    BotPage {
        bot_id: String,
        reply: Reply<BotPage>,
    },
    Connections {
        reply: Reply<ConnectionsList>,
    },
    ConnectionCatalog {
        reply: Reply<ConnectionCatalog>,
    },
    ConnectionAction {
        req: ConnectionActionRequest,
        reply: Reply<ConnectionsList>,
    },
    PhoneSignIn {
        req: PhoneSignInRequest,
        reply: Reply<PhoneSignIn>,
    },
    /// See [`RemoteHost::agent_thread`].
    AgentThread {
        req: AgentThreadRequest,
        reply: Reply<String>,
    },
    /// See [`RemoteHost::agent_send`].
    AgentSend {
        req: AgentSendRequest,
        reply: Reply<AgentSent>,
    },
    AgentSignIn {
        agent: String,
        reply: Reply<()>,
    },
    /// See [`RemoteHost::wake_info`].
    WakeInfo {
        reply: Reply<WakeInfo>,
    },
    /// See [`RemoteHost::wake_peers`].
    WakePeers {
        req: WakePeersRequest,
        reply: Reply<Vec<String>>,
    },
    /// See [`RemoteHost::wake`].
    Wake {
        req: WakeRequest,
        reply: Reply<()>,
    },
    Designs {
        reply: Reply<DesignBoards>,
    },
    Design {
        req: DesignRequest,
        reply: Reply<DesignBoard>,
    },
    DesignPicture {
        req: DesignPictureRequest,
        reply: Reply<DesignPicture>,
    },
    /// See [`RemoteHost::pull_requests`].
    PullRequests {
        req: PullRequestsRequest,
        reply: Reply<PullRequests>,
    },
    /// See [`RemoteHost::carry_ask`].
    CarryAsk {
        req: CarryAsk,
        reply: Reply<Vec<String>>,
    },
    /// See [`RemoteHost::carry_take`].
    CarryTake {
        req: CarryTake,
        reply: Reply<String>,
    },
    /// See [`RemoteHost::carry_state`].
    CarryState {
        req: CarryMove,
        reply: Reply<String>,
    },
    /// See [`RemoteHost::carry_back`].
    CarryBack {
        req: CarryMove,
        reply: Reply<CarryPack>,
    },
    /// See [`RemoteHost::carry_piece`].
    CarryPiece {
        req: CarryPiece,
        reply: Reply<CarryBytes>,
    },
    /// See [`RemoteHost::carry_done`].
    CarryDone {
        req: CarryMove,
        reply: Reply<()>,
    },
    /// See [`RemoteHost::carry_stay`].
    CarryStay {
        req: CarryMove,
        reply: Reply<()>,
    },
    /// See [`RemoteHost::carry_apart`].
    CarryApart {
        req: CarryMove,
        reply: Reply<()>,
    },
    /// See [`RemoteHost::schedule`].
    Schedule {
        req: ScheduleRequest,
        reply: Reply<ScheduleReply>,
    },
    /// No phone's: see [`crate::staff`].
    Staff {
        reply: Reply<StaffInfo>,
    },
    StaffAction {
        req: StaffActionRequest,
        reply: Reply<StaffInfo>,
    },
}

/// A [`RemoteHost`] that forwards every call as a [`HostRequest`] over an `async_channel`.
///
/// ```ignore
/// let (host, requests) = ChannelHost::new();
/// let handle = RemoteServer::start(config, Arc::new(host)).await?;
/// cx.spawn(async move |cx| {
///     while let Ok(req) = requests.recv().await {
///         // answer each request from the Workspace/Store, then reply.send(result)
///     }
/// });
/// ```
#[derive(Debug, Clone)]
pub struct ChannelHost {
    tx: async_channel::Sender<HostRequest>,
}

impl ChannelHost {
    pub fn new() -> (Self, async_channel::Receiver<HostRequest>) {
        let (tx, rx) = async_channel::unbounded();
        (Self { tx }, rx)
    }

    async fn call<T>(&self, make: impl FnOnce(Reply<T>) -> HostRequest) -> HostResult<T> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(make(reply))
            .await
            .map_err(|_| HostError::other("Trek isn't answering remote requests"))?;
        rx.await
            .map_err(|_| HostError::other("Trek dropped the request"))?
    }
}

impl RemoteHost for ChannelHost {
    async fn snapshot(&self) -> HostResult<Snapshot> {
        self.call(|reply| HostRequest::Snapshot { reply }).await
    }

    async fn transcript(&self, thread_id: &str) -> HostResult<Transcript> {
        self.transcript_for(thread_id, None, None).await
    }

    async fn transcript_for(
        &self,
        thread_id: &str,
        after_seq: Option<u64>,
        limit: Option<u32>,
    ) -> HostResult<Transcript> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::Transcript {
            thread_id,
            after_seq,
            limit,
            reply,
        })
        .await
    }

    async fn transcript_before(
        &self,
        thread_id: &str,
        before: &str,
        limit: u32,
    ) -> HostResult<TranscriptPage> {
        let (thread_id, before) = (thread_id.to_string(), before.to_string());
        self.call(|reply| HostRequest::TranscriptBefore {
            thread_id,
            before,
            limit,
            reply,
        })
        .await
    }

    async fn turn_action(&self, req: TurnActionRequest) -> HostResult<TurnActionDone> {
        self.call(|reply| HostRequest::TurnAction { req, reply })
            .await
    }

    fn unwatch(&self, thread_id: &str) {
        // Unbounded: queued at once, ahead of any request made after it.
        let _ = self.tx.try_send(HostRequest::Unwatch {
            thread_id: thread_id.to_string(),
        });
    }

    async fn send(&self, req: SendRequest) -> HostResult<Option<Open>> {
        self.call(|reply| HostRequest::Send { req, reply }).await
    }

    async fn new_thread(&self, req: NewThreadRequest) -> HostResult<String> {
        self.call(|reply| HostRequest::NewThread { req, reply })
            .await
    }

    async fn answer(&self, req: AnswerRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::Answer { req, reply }).await
    }

    async fn interrupt(&self, thread_id: &str) -> HostResult<()> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::Interrupt { thread_id, reply })
            .await
    }

    async fn mark_seen(&self, thread_id: &str) -> HostResult<()> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::MarkSeen { thread_id, reply })
            .await
    }

    async fn typing(&self, thread_id: &str) -> HostResult<()> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::Typing { thread_id, reply })
            .await
    }

    async fn set_prefs(&self, req: PrefsRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::SetPrefs { req, reply })
            .await
    }

    async fn thread_action(&self, req: ThreadActionRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::ThreadAction { req, reply })
            .await
    }

    async fn usage(&self) -> HostResult<Usage> {
        self.call(|reply| HostRequest::Usage { reply }).await
    }

    async fn basecamp(&self, range: BasecampRange) -> HostResult<Basecamp> {
        self.call(|reply| HostRequest::Basecamp { range, reply })
            .await
    }

    async fn notes(&self) -> HostResult<Vec<NoteSummary>> {
        self.call(|reply| HostRequest::Notes { reply }).await
    }

    async fn note(&self, note_id: &str) -> HostResult<Note> {
        let note_id = note_id.to_string();
        self.call(|reply| HostRequest::Note { note_id, reply })
            .await
    }

    async fn create_note(&self, body: String) -> HostResult<Note> {
        self.call(|reply| HostRequest::CreateNote { body, reply })
            .await
    }

    async fn save_note(&self, req: SaveNoteRequest) -> HostResult<Note> {
        self.call(|reply| HostRequest::SaveNote { req, reply })
            .await
    }

    async fn delete_note(&self, note_id: &str) -> HostResult<()> {
        let note_id = note_id.to_string();
        self.call(|reply| HostRequest::DeleteNote { note_id, reply })
            .await
    }

    async fn git_status(&self, target: GitTarget) -> HostResult<GitStatus> {
        self.call(|reply| HostRequest::GitStatus { target, reply })
            .await
    }

    async fn git_diff(&self, req: GitDiffRequest) -> HostResult<GitDiff> {
        self.call(|reply| HostRequest::GitDiff { req, reply }).await
    }

    async fn turn_diff(&self, req: TurnDiffRequest) -> HostResult<GitDiff> {
        self.call(|reply| HostRequest::TurnDiff { req, reply })
            .await
    }

    async fn tool_output(&self, req: ToolOutputRequest) -> HostResult<ToolOutput> {
        self.call(|reply| HostRequest::ToolOutput { req, reply })
            .await
    }

    async fn git_commit(&self, req: GitCommitRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::GitCommit { req, reply })
            .await
    }

    async fn git_push(&self, target: GitTarget) -> HostResult<()> {
        self.call(|reply| HostRequest::GitPush { target, reply })
            .await
    }

    async fn git_branches(&self, target: GitTarget) -> HostResult<GitBranches> {
        self.call(|reply| HostRequest::GitBranches { target, reply })
            .await
    }

    async fn git_switch(&self, req: GitSwitchRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::GitSwitch { req, reply })
            .await
    }

    async fn worktree_merge(&self, thread_id: &str) -> HostResult<()> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::WorktreeMerge { thread_id, reply })
            .await
    }

    async fn worktree_remove(&self, req: WorktreeRemoveRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::WorktreeRemove { req, reply })
            .await
    }

    async fn commands(&self, thread_id: &str) -> HostResult<Vec<CommandInfo>> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::Commands { thread_id, reply })
            .await
    }

    async fn settings(&self) -> HostResult<MacSettings> {
        self.call(|reply| HostRequest::Settings { reply }).await
    }

    async fn set_settings(&self, change: SettingsChange) -> HostResult<MacSettings> {
        self.call(|reply| HostRequest::SetSettings { change, reply })
            .await
    }

    async fn search(&self, req: SearchRequest) -> HostResult<SearchResults> {
        self.call(|reply| HostRequest::Search { req, reply }).await
    }

    async fn use_reset(&self, credit_id: &str) -> HostResult<()> {
        let credit_id = credit_id.to_string();
        self.call(|reply| HostRequest::UseReset { credit_id, reply })
            .await
    }

    async fn queue_action(&self, req: QueueActionRequest) -> HostResult<Option<String>> {
        self.call(|reply| HostRequest::QueueAction { req, reply })
            .await
    }

    async fn attachment(&self, req: AttachmentRequest) -> HostResult<Attachment> {
        self.call(|reply| HostRequest::Attachment { req, reply })
            .await
    }

    async fn background_output(
        &self,
        thread_id: &str,
        task_id: &str,
    ) -> HostResult<BackgroundOutput> {
        let (thread_id, task_id) = (thread_id.to_string(), task_id.to_string());
        self.call(|reply| HostRequest::BackgroundOutput {
            thread_id,
            task_id,
            reply,
        })
        .await
    }

    async fn stop_background(&self, thread_id: &str, task_id: &str) -> HostResult<()> {
        let (thread_id, task_id) = (thread_id.to_string(), task_id.to_string());
        self.call(|reply| HostRequest::StopBackground {
            thread_id,
            task_id,
            reply,
        })
        .await
    }

    async fn icon(&self, req: IconRequest) -> HostResult<Icon> {
        self.call(|reply| HostRequest::Icon { req, reply }).await
    }

    async fn note_asset(&self, req: NoteAssetRequest) -> HostResult<NoteAsset> {
        self.call(|reply| HostRequest::NoteAsset { req, reply })
            .await
    }

    async fn add_note_image(&self, req: AddNoteImageRequest) -> HostResult<NoteImage> {
        self.call(|reply| HostRequest::AddNoteImage { req, reply })
            .await
    }

    async fn note_file(&self, req: NoteFileRequest) -> HostResult<NoteFileChunk> {
        self.call(|reply| HostRequest::NoteFile { req, reply })
            .await
    }

    async fn machine_info(&self) -> HostResult<MachineInfo> {
        self.call(|reply| HostRequest::MachineInfo { reply }).await
    }

    async fn clone_project(
        &self,
        req: CloneProjectRequest,
        progress: CloneProgress,
    ) -> HostResult<String> {
        self.call(|reply| HostRequest::CloneProject {
            req,
            progress,
            reply,
        })
        .await
    }

    async fn put_files(&self, project_id: &str, files: Vec<FileUpload>) -> HostResult<()> {
        let project_id = project_id.to_string();
        self.call(|reply| HostRequest::PutFiles {
            project_id,
            files,
            reply,
        })
        .await
    }

    async fn card_action(&self, req: CardActionRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::CardAction { req, reply })
            .await
    }

    async fn update_phone(&self, req: UpdatePhoneRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::UpdatePhone { req, reply })
            .await
    }

    async fn media(&self, req: MediaRequest) -> HostResult<Media> {
        self.call(|reply| HostRequest::Media { req, reply }).await
    }

    async fn context_card(&self, thread_id: &str) -> HostResult<ContextCard> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::ContextCard { thread_id, reply })
            .await
    }

    async fn turn_preview(&self, req: TurnPreviewRequest) -> HostResult<TurnPreview> {
        self.call(|reply| HostRequest::TurnPreview { req, reply })
            .await
    }

    async fn upload_part(&self, req: UploadPart) -> HostResult<UploadProgress> {
        self.call(|reply| HostRequest::UploadPart { req, reply })
            .await
    }

    async fn side_chat(&self, req: SideChatRequest) -> HostResult<SideChat> {
        self.call(|reply| HostRequest::SideChat { req, reply })
            .await
    }

    async fn sub_agent(&self, req: SubAgentRequest) -> HostResult<SubAgentView> {
        self.call(|reply| HostRequest::SubAgent { req, reply })
            .await
    }

    async fn sub_agent_action(&self, req: SubAgentActionRequest) -> HostResult<SubAgentView> {
        self.call(|reply| HostRequest::SubAgentAction { req, reply })
            .await
    }

    async fn switch_preview(&self, thread_id: &str) -> HostResult<SwitchPreview> {
        let thread_id = thread_id.to_string();
        self.call(|reply| HostRequest::SwitchPreview { thread_id, reply })
            .await
    }

    async fn rules(&self) -> HostResult<RulesList> {
        self.call(|reply| HostRequest::Rules { reply }).await
    }

    async fn rule_action(&self, req: RuleActionRequest) -> HostResult<RulesList> {
        self.call(|reply| HostRequest::RuleAction { req, reply })
            .await
    }

    async fn rule_test(&self, req: RuleTestRequest) -> HostResult<RuleTest> {
        self.call(|reply| HostRequest::RuleTest { req, reply })
            .await
    }

    async fn always_allow(&self, req: AlwaysAllowRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::AlwaysAllow { req, reply })
            .await
    }

    async fn set_viewed(&self, req: SetViewedRequest) -> HostResult<GitStatus> {
        self.call(|reply| HostRequest::SetViewed { req, reply })
            .await
    }

    async fn bots(&self) -> HostResult<BotsList> {
        self.call(|reply| HostRequest::Bots { reply }).await
    }

    async fn bot_action(&self, req: BotActionRequest) -> HostResult<BotsList> {
        self.call(|reply| HostRequest::BotAction { req, reply })
            .await
    }

    async fn bot_check(&self, req: BotCheckRequest) -> HostResult<BotCheck> {
        self.call(|reply| HostRequest::BotCheck { req, reply })
            .await
    }

    async fn bot_add(&self, req: BotAddRequest) -> HostResult<BotsList> {
        self.call(|reply| HostRequest::BotAdd { req, reply }).await
    }

    async fn bot_hire(&self, req: BotHireRequest) -> HostResult<BotsList> {
        self.call(|reply| HostRequest::BotHire { req, reply }).await
    }

    async fn bot_kinds(&self) -> HostResult<BotKinds> {
        self.call(|reply| HostRequest::BotKinds { reply }).await
    }

    async fn bot_edit(&self, req: BotEditRequest) -> HostResult<BotPage> {
        self.call(|reply| HostRequest::BotEdit { req, reply }).await
    }

    async fn bot_chat(&self, req: BotChatRequest) -> HostResult<BotChat> {
        self.call(|reply| HostRequest::BotChat { req, reply }).await
    }

    async fn bot_send(&self, req: BotSendRequest) -> HostResult<(Option<String>, Option<Open>)> {
        self.call(|reply| HostRequest::BotSend { req, reply }).await
    }

    async fn bot_seen(&self, req: BotSeenRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::BotSeen { req, reply }).await
    }

    async fn bot_page(&self, bot_id: String) -> HostResult<BotPage> {
        self.call(|reply| HostRequest::BotPage { bot_id, reply })
            .await
    }

    async fn connections(&self) -> HostResult<ConnectionsList> {
        self.call(|reply| HostRequest::Connections { reply }).await
    }

    async fn connection_catalog(&self) -> HostResult<ConnectionCatalog> {
        self.call(|reply| HostRequest::ConnectionCatalog { reply })
            .await
    }

    async fn connection_action(&self, req: ConnectionActionRequest) -> HostResult<ConnectionsList> {
        self.call(|reply| HostRequest::ConnectionAction { req, reply })
            .await
    }

    async fn phone_sign_in(&self, req: PhoneSignInRequest) -> HostResult<PhoneSignIn> {
        self.call(|reply| HostRequest::PhoneSignIn { req, reply })
            .await
    }

    async fn agent_thread(&self, req: AgentThreadRequest) -> HostResult<String> {
        self.call(|reply| HostRequest::AgentThread { req, reply })
            .await
    }

    async fn agent_send(&self, req: AgentSendRequest) -> HostResult<AgentSent> {
        self.call(|reply| HostRequest::AgentSend { req, reply })
            .await
    }

    async fn wake_info(&self) -> HostResult<WakeInfo> {
        self.call(|reply| HostRequest::WakeInfo { reply }).await
    }

    async fn wake_peers(&self, req: WakePeersRequest) -> HostResult<Vec<String>> {
        self.call(|reply| HostRequest::WakePeers { req, reply })
            .await
    }

    async fn wake(&self, req: WakeRequest) -> HostResult<()> {
        self.call(|reply| HostRequest::Wake { req, reply }).await
    }

    async fn carry_ask(&self, req: CarryAsk) -> HostResult<Vec<String>> {
        self.call(|reply| HostRequest::CarryAsk { req, reply })
            .await
    }

    async fn carry_take(&self, req: CarryTake) -> HostResult<String> {
        self.call(|reply| HostRequest::CarryTake { req, reply })
            .await
    }

    async fn carry_state(&self, req: CarryMove) -> HostResult<String> {
        self.call(|reply| HostRequest::CarryState { req, reply })
            .await
    }

    async fn carry_back(&self, req: CarryMove) -> HostResult<CarryPack> {
        self.call(|reply| HostRequest::CarryBack { req, reply })
            .await
    }

    async fn carry_piece(&self, req: CarryPiece) -> HostResult<CarryBytes> {
        self.call(|reply| HostRequest::CarryPiece { req, reply })
            .await
    }

    async fn carry_done(&self, req: CarryMove) -> HostResult<()> {
        self.call(|reply| HostRequest::CarryDone { req, reply })
            .await
    }

    async fn carry_stay(&self, req: CarryMove) -> HostResult<()> {
        self.call(|reply| HostRequest::CarryStay { req, reply })
            .await
    }

    async fn carry_apart(&self, req: CarryMove) -> HostResult<()> {
        self.call(|reply| HostRequest::CarryApart { req, reply })
            .await
    }

    async fn schedule(&self, req: ScheduleRequest) -> HostResult<ScheduleReply> {
        self.call(|reply| HostRequest::Schedule { req, reply })
            .await
    }

    async fn agent_sign_in(&self, agent: String) -> HostResult<()> {
        self.call(|reply| HostRequest::AgentSignIn { agent, reply })
            .await
    }

    async fn designs(&self) -> HostResult<DesignBoards> {
        self.call(|reply| HostRequest::Designs { reply }).await
    }

    async fn design(&self, req: DesignRequest) -> HostResult<DesignBoard> {
        self.call(|reply| HostRequest::Design { req, reply }).await
    }

    async fn design_picture(&self, req: DesignPictureRequest) -> HostResult<DesignPicture> {
        self.call(|reply| HostRequest::DesignPicture { req, reply })
            .await
    }

    async fn pull_requests(&self, req: PullRequestsRequest) -> HostResult<PullRequests> {
        self.call(|reply| HostRequest::PullRequests { req, reply })
            .await
    }
}
