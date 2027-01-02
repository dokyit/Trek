//! Loopback tests: a real server on 127.0.0.1 with a fake host, driven by tokio-tungstenite clients.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt as _;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use trek_remote::*;

// ---------------------------------------------------------------------------------------------
// Fake host
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeHost {
    calls: Mutex<Vec<String>>,
}

fn thread(id: &str) -> ThreadSummary {
    ThreadSummary {
        id: id.into(),
        title: format!("Thread {id}"),
        project: ProjectRef {
            id: "p1".into(),
            name: "trek-api".into(),
            hue: 212,
            monogram: "TA".into(),
            icon: None,
        },
        agent: AgentRef::new("claude-code", "Claude Code", Some("claude-code")),
        updated_at: 1,
        ..Default::default()
    }
}

fn note(id: &str, body: &str) -> Note {
    Note {
        id: id.into(),
        title: body.lines().next().unwrap_or("Untitled").into(),
        body: body.into(),
        modified: 5,
    }
}

fn settings() -> MacSettings {
    MacSettings {
        default_agent: "claude-code".into(),
        default_model: None,
        default_effort: "high".into(),
        default_access: Access::AutoAcceptEdits,
        follow_up: SendMode::Steer,
        notifications: NotifyMode::BannerAndSound,
        push: PushSettings {
            enabled: false,
            when: PushWhen::Away,
            server: "https://ntfy.sh".into(),
            topic: String::new(),
            topic_url: None,
            subscribe_url: None,
        },
        auto_settle_days: 3,
        theme: Theme::System,
        full_access: false,
        session_approvals: false,
        resume_interrupted: None,
        continue_on_other_account: None,
        phone_rules: None,
        send_failed_checks: None,
        stay_reachable: None,
        stay_refused: false,
        last_selected: None,
    }
}

fn item(id: &str, seq: u64, text: &str) -> Item {
    Item {
        id: id.into(),
        seq,
        at: None,
        body: ItemBody::Assistant {
            text: text.into(),
            streaming: false,
        },
    }
}

/// Ten items, `i0`…`i9`, with the files `i4`'s turn changed after it and an approval open.
fn long_transcript() -> Transcript {
    let mut items: Vec<Item> = (0..10)
        .map(|n| item(&format!("i{n}"), n + 1, &format!("item {n}")))
        .collect();
    let changes = ItemBody::Changes {
        files: vec![],
        added: 1,
        removed: 0,
    };
    items.insert(
        5,
        Item {
            id: "c4".into(),
            seq: 11,
            at: None,
            body: changes,
        },
    );
    let approval = ItemBody::Approval {
        request_id: "req".into(),
        title: "Run command".into(),
        detail: "make".into(),
        state: ApprovalState::Pending,
        asked_by: None,
        asked_by_trek: false,
        session_label: None,
        always_allow: None,
        about: None,
    };
    items.push(Item {
        id: "rreq".into(),
        seq: 12,
        at: None,
        body: approval,
    });
    Transcript {
        seq: 12,
        items,
        ..Default::default()
    }
}

fn ids(v: &Value) -> Vec<&str> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect()
}

impl FakeHost {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl RemoteHost for FakeHost {
    async fn snapshot(&self) -> HostResult<Snapshot> {
        Ok(Snapshot {
            threads: vec![thread("t1"), thread("t2")],
            ..Default::default()
        })
    }

    async fn transcript(&self, thread_id: &str) -> HostResult<Transcript> {
        match thread_id {
            "t1" => Ok(Transcript {
                seq: 3,
                items: vec![
                    item("a", 1, "one"),
                    item("b", 2, "two"),
                    item("c", 3, "three"),
                ],
                ..Default::default()
            }),
            "t2" => Ok(Transcript::default()),
            "slow" => {
                tokio::time::sleep(Duration::from_millis(300)).await;
                Ok(Transcript {
                    seq: 3,
                    items: vec![item("a", 3, "one")],
                    ..Default::default()
                })
            }
            "long" => Ok(long_transcript()),
            other => Err(HostError::not_found(format!("No thread {other}"))),
        }
    }

    async fn transcript_before(
        &self,
        thread_id: &str,
        before: &str,
        limit: u32,
    ) -> HostResult<TranscriptPage> {
        self.record(format!("transcript_before {thread_id} {before} {limit}"));
        if thread_id == "slow" {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let transcript = if thread_id == "slow" {
            long_transcript()
        } else {
            self.transcript(thread_id).await?
        };
        transcript
            .page_before(before, limit)
            .ok_or_else(|| HostError::not_found("No such item"))
    }

    async fn turn_action(&self, req: TurnActionRequest) -> HostResult<TurnActionDone> {
        self.record(format!(
            "turn_action {} {} {:?} {:?} {}",
            req.thread_id, req.item_id, req.action, req.model, req.restore_files
        ));
        match req.action {
            TurnAction::Undo if req.item_id == "i9" => {
                Err(HostError::bad_request("Stop the running turn to undo"))
            }
            TurnAction::Undo | TurnAction::Rewind => Ok(TurnActionDone {
                thread_id: None,
                text: Some("Fix the parser".into()),
            }),
            TurnAction::Retry => Ok(TurnActionDone::default()),
            TurnAction::Fork => Ok(TurnActionDone {
                thread_id: Some("t-fork".into()),
                text: None,
            }),
        }
    }

    fn unwatch(&self, thread_id: &str) {
        self.record(format!("unwatch {thread_id}"));
    }

    async fn send(&self, req: SendRequest) -> HostResult<Option<Open>> {
        if req.thread_id == "missing" {
            return Err(HostError::not_found("No thread missing"));
        }
        self.record(format!(
            "send {} {} {:?}",
            req.thread_id, req.text, req.mode
        ));
        // `/new` in a thread: the phone opens its own new-thread sheet.
        Ok((req.text == "/new").then(|| Open::NewThread {
            project_id: Some("p1".into()),
        }))
    }

    async fn new_thread(&self, req: NewThreadRequest) -> HostResult<String> {
        self.record(format!(
            "new_thread {} {} {:?} {}",
            req.project_id, req.agent, req.model, req.worktree
        ));
        Ok("t-new".into())
    }

    async fn answer(&self, req: AnswerRequest) -> HostResult<()> {
        if req.request_id == "done" {
            return Err(HostError::conflict("Already answered"));
        }
        self.record(format!(
            "answer {} {} {:?}",
            req.thread_id, req.request_id, req.response
        ));
        Ok(())
    }

    async fn interrupt(&self, thread_id: &str) -> HostResult<()> {
        if thread_id == "boom" {
            return Err(HostError::other("The agent crashed"));
        }
        self.record(format!("interrupt {thread_id}"));
        Ok(())
    }

    async fn mark_seen(&self, thread_id: &str) -> HostResult<()> {
        self.record(format!("mark_seen {thread_id}"));
        Ok(())
    }

    async fn usage(&self) -> HostResult<Usage> {
        self.record("usage".into());
        let limit = UsageLimit {
            label: "5-hour limit".into(),
            percent: 42.0,
            resets_at: Some(9),
            window: "5h".into(),
            as_of: None,
        };
        Ok(Usage {
            providers: vec![ProviderUsage {
                agent: thread("x").agent,
                plan: Some("Claude Max".into()),
                limits: vec![limit],
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    async fn basecamp(&self, range: BasecampRange) -> HostResult<Basecamp> {
        self.record(format!("basecamp {range:?}"));
        if range == BasecampRange::All {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Ok(Basecamp {
            range,
            greeting: "Good evening".into(),
            title: "This week's trek".into(),
            updated_at: 1,
            review: vec![],
            empty: true,
            invitation: Some("Nothing on the trail yet this week — start a thread.".into()),
            narrative: vec![],
            summary: None,
            profile: None,
            tiles: vec![],
            totals: None,
            chart: None,
            projects: vec![],
            models: vec![],
            waits: None,
        })
    }

    async fn notes(&self) -> HostResult<Vec<NoteSummary>> {
        self.record("notes".into());
        Ok(vec![NoteSummary {
            id: "n1".into(),
            title: "Groceries".into(),
            preview: "milk".into(),
            modified: 5,
        }])
    }

    async fn note(&self, note_id: &str) -> HostResult<Note> {
        self.record(format!("note {note_id}"));
        match note_id {
            "n1" => Ok(note("n1", "Groceries\nmilk")),
            other => Err(HostError::not_found(format!("No note {other}"))),
        }
    }

    async fn create_note(&self, body: String) -> HostResult<Note> {
        self.record(format!("create_note {body}"));
        Ok(note("n2", &body))
    }

    async fn save_note(&self, req: SaveNoteRequest) -> HostResult<Note> {
        self.record(format!("save_note {} {:?}", req.note_id, req.modified));
        if req.modified == Some(1) {
            return Err(HostError::conflict("It changed on the Mac"));
        }
        Ok(note(&req.note_id, &req.body))
    }

    async fn delete_note(&self, note_id: &str) -> HostResult<()> {
        self.record(format!("delete_note {note_id}"));
        Ok(())
    }

    async fn git_status(&self, target: GitTarget) -> HostResult<GitStatus> {
        self.record(format!("git_status {target:?}"));
        let file = ChangedFile {
            path: "src/a.rs".into(),
            status: FileStatus::Modified,
            from: None,
            added: 3,
            removed: 1,
            binary: false,
        };
        Ok(GitStatus {
            is_repo: true,
            branch: Some("main".into()),
            files: vec![file],
            can_switch: true,
            ..Default::default()
        })
    }

    async fn git_diff(&self, req: GitDiffRequest) -> HostResult<GitDiff> {
        self.record(format!("git_diff {:?} {}", req.target, req.path));
        Ok(GitDiff {
            path: req.path,
            diff: "@@ -1 +1 @@\n-a\n+b".into(),
            truncated: false,
        })
    }

    async fn git_commit(&self, req: GitCommitRequest) -> HostResult<()> {
        self.record(format!("git_commit {:?} {}", req.target, req.message));
        if req.target.thread_id.as_deref() == Some("slow") {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Ok(())
    }

    async fn git_push(&self, target: GitTarget) -> HostResult<()> {
        self.record(format!("git_push {target:?}"));
        if target.thread_id.as_deref() == Some("slow") {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Ok(())
    }

    async fn git_branches(&self, target: GitTarget) -> HostResult<GitBranches> {
        self.record(format!("git_branches {target:?}"));
        Ok(GitBranches {
            current: Some("main".into()),
            default_branch: Some("main".into()),
            branches: vec!["main".into(), "dev".into()],
        })
    }

    async fn git_switch(&self, req: GitSwitchRequest) -> HostResult<()> {
        self.record(format!("git_switch {:?} {}", req.target, req.branch));
        Ok(())
    }

    async fn worktree_merge(&self, thread_id: &str) -> HostResult<()> {
        self.record(format!("worktree_merge {thread_id}"));
        Ok(())
    }

    async fn worktree_remove(&self, req: WorktreeRemoveRequest) -> HostResult<()> {
        self.record(format!(
            "worktree_remove {} {} {}",
            req.thread_id, req.delete_branch, req.force
        ));
        if !req.force {
            return Err(HostError::conflict(
                "2 uncommitted changes in the worktree would be lost.",
            ));
        }
        Ok(())
    }

    async fn commands(&self, thread_id: &str) -> HostResult<Vec<CommandInfo>> {
        self.record(format!("commands {thread_id}"));
        Ok(vec![CommandInfo {
            name: "usage".into(),
            description: "Show plan usage".into(),
            kind: CommandKind::Command,
            trek: true,
        }])
    }

    /// Only the newer kinds: the first ones are refused, as by a host that has none.
    async fn thread_action(&self, req: ThreadActionRequest) -> HostResult<()> {
        if matches!(
            req.action,
            ThreadAction::Pin
                | ThreadAction::Unpin
                | ThreadAction::Settle
                | ThreadAction::Unsettle
                | ThreadAction::Archive
                | ThreadAction::Rename { .. }
        ) {
            return Err(HostError::bad_request("This Mac can't do that to a thread"));
        }
        self.record(format!("thread_action {} {:?}", req.thread_id, req.action));
        match req.action {
            ThreadAction::Delete { confirmed: false } => Err(HostError::conflict(
                "The thread and its transcript are deleted from Trek. This can't be undone.",
            )),
            _ => Ok(()),
        }
    }

    async fn search(&self, req: SearchRequest) -> HostResult<SearchResults> {
        self.record(format!("search {} {:?}", req.query, req.limit));
        let hit = SearchResult {
            thread: ThreadSummary {
                parent_id: Some("t1".into()),
                ..thread("kid")
            },
            snippet: Some("two refreshes race".into()),
            ranges: vec![[14, 18]],
        };
        Ok(SearchResults {
            query: req.query,
            results: vec![
                SearchResult {
                    thread: thread("t2"),
                    snippet: None,
                    ranges: vec![],
                },
                hit,
            ],
        })
    }

    async fn settings(&self) -> HostResult<MacSettings> {
        self.record("settings".into());
        Ok(settings())
    }

    async fn set_settings(&self, change: SettingsChange) -> HostResult<MacSettings> {
        self.record(format!("set_settings {:?}", change.theme));
        Ok(MacSettings {
            theme: change.theme.unwrap_or(Theme::System),
            ..settings()
        })
    }

    /// Takes any piece; a file named `refused.txt` is refused.
    async fn upload_part(&self, req: UploadPart) -> HostResult<UploadProgress> {
        self.record(format!("upload_part {} {}", req.name, req.offset));
        let piece = req.decode().map_err(HostError::bad_request)?;
        if piece.name == "refused.txt" {
            return Err(HostError::bad_request("Not that one"));
        }
        let received = piece.offset + piece.bytes.len() as u64;
        Ok(UploadProgress {
            upload_id: piece.upload_id,
            received,
            total: piece.total,
            done: received == piece.total,
            path: None,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------------------------

type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn host_info() -> HostInfo {
    HostInfo {
        id: "host-1".into(),
        name: "Test Mac".into(),
        version: "0.3.2".into(),
    }
}

async fn start_with(f: impl FnOnce(&mut ServerConfig)) -> (RemoteHandle, Arc<FakeHost>) {
    let mut config = ServerConfig::new(host_info());
    config.bind = "127.0.0.1:0".parse().unwrap();
    f(&mut config);
    let host = Arc::new(FakeHost::default());
    let handle = RemoteServer::start(config, host.clone()).await.unwrap();
    (handle, host)
}

async fn start() -> (RemoteHandle, Arc<FakeHost>) {
    start_with(|_| {}).await
}

async fn connect(handle: &RemoteHandle) -> Client {
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}", handle.local_addr()))
        .await
        .unwrap();
    ws
}

async fn send(c: &mut Client, v: Value) {
    c.send(Message::text(v.to_string())).await.unwrap();
}

/// The next JSON message (skipping control frames); panics on close or after 5 s.
async fn recv(c: &mut Client) -> Value {
    let next = async {
        loop {
            match c.next().await {
                Some(Ok(Message::Text(text))) => {
                    return serde_json::from_str::<Value>(&text).unwrap();
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                other => panic!("expected a message, got {other:?}"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), next)
        .await
        .expect("timed out waiting for a message")
}

/// Nothing arrives within `ms`.
async fn quiet(c: &mut Client, ms: u64) {
    let next = async {
        loop {
            match c.next().await {
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                other => return other,
            }
        }
    };
    if let Ok(got) = tokio::time::timeout(Duration::from_millis(ms), next).await {
        panic!("expected silence, got {got:?}");
    }
}

/// The socket closes (after any number of non-text frames) within 5 s.
async fn closed(c: &mut Client) {
    let wait = async {
        loop {
            match c.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(Message::Text(text))) => panic!("expected close, got {text}"),
                Some(Ok(_)) => continue,
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("socket didn't close");
}

/// Pair a new device; returns the authenticated client (snapshot consumed) and its token.
async fn pair(handle: &RemoteHandle, device_id: &str) -> (Client, String) {
    let (c, paired) = pair_as(handle, device_id, None).await;
    (c, paired["token"].as_str().unwrap().to_string())
}

/// [`pair`] a device that runs on `platform`; returns the whole `paired`.
async fn pair_as(
    handle: &RemoteHandle,
    device_id: &str,
    platform: Option<&str>,
) -> (Client, Value) {
    let offer = handle.pairing_offer();
    let mut c = connect(handle).await;
    send(
        &mut c,
        json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": device_id, "device_name": "Test iPhone", "app_version": "0.1.0", "platform": platform}),
    )
    .await;
    let paired = recv(&mut c).await;
    assert_eq!(paired["type"], "paired", "{paired}");
    let snapshot = recv(&mut c).await;
    assert_eq!(snapshot["type"], "snapshot");
    (c, paired)
}

async fn hello(handle: &RemoteHandle, device_id: &str, token: &str) -> Client {
    let mut c = connect(handle).await;
    send(
        &mut c,
        json!({"type": "hello", "id": "h", "protocol": 1, "device_id": device_id, "token": token}),
    )
    .await;
    let welcome = recv(&mut c).await;
    assert_eq!(welcome["type"], "welcome", "{welcome}");
    assert_eq!(recv(&mut c).await["type"], "snapshot");
    c
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn hello_with_a_wrong_token_is_refused() {
    let (handle, _) = start().await;
    let (_phone, token) = pair(&handle, "dev-1").await;

    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "hello", "id": "1", "protocol": 1, "device_id": "dev-1", "token": format!("{token}x")})).await;
    let err = recv(&mut c).await;
    assert_eq!(
        err,
        json!({"type": "error", "re": "1", "code": "unauthorized", "message": err["message"]})
    );
    closed(&mut c).await;

    let mut c = connect(&handle).await;
    send(
        &mut c,
        json!({"type": "hello", "protocol": 1, "device_id": "nobody", "token": token}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "unauthorized");
    closed(&mut c).await;
}

#[tokio::test]
async fn only_pair_or_hello_before_authenticating() {
    let (handle, host) = start().await;
    for first in [
        json!({"type": "subscribe", "id": "1", "thread_id": "t1"}),
        json!({"type": "send", "id": "1", "thread_id": "t1", "text": "rm -rf /"}),
        json!({"type": "ping", "id": "1"}),
        json!({"type": "nonsense", "id": "1"}),
    ] {
        let mut c = connect(&handle).await;
        send(&mut c, first).await;
        let err = recv(&mut c).await;
        assert_eq!(err["code"], "unauthorized", "{err}");
        assert_eq!(err["re"], "1");
        closed(&mut c).await;
    }
    // Garbage closes too.
    let mut c = connect(&handle).await;
    c.send(Message::text("{not json")).await.unwrap();
    assert_eq!(recv(&mut c).await["code"], "unauthorized");
    closed(&mut c).await;
    // A malformed pair is a bad request, and still closes.
    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "pair", "id": "2", "protocol": 1})).await;
    let err = recv(&mut c).await;
    assert_eq!(
        (err["code"].as_str(), err["re"].as_str()),
        (Some("bad_request"), Some("2"))
    );
    closed(&mut c).await;
    assert!(host.calls().is_empty());
}

#[tokio::test]
async fn browsers_are_refused() {
    let (handle, _) = start().await;
    let mut req = format!("ws://{}", handle.local_addr())
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("Origin", "http://evil.example".parse().unwrap());
    match tokio_tungstenite::connect_async(req).await {
        Err(tungstenite::Error::Http(resp)) => assert_eq!(resp.status(), 403),
        other => panic!("expected a 403, got {other:?}"),
    }
}

#[tokio::test]
async fn a_second_address_and_the_routes_phones_keep() {
    let routes = vec![
        "192.168.1.2:7420".to_string(),
        "100.101.1.2:7420".to_string(),
    ];
    let (handle, _) = start_with(|c| {
        c.also_bind = vec!["127.0.0.1:0".parse().unwrap()];
        c.advertise = Some(routes[0].clone());
        c.routes = routes.clone();
    })
    .await;
    let listening = handle.listening();
    assert_eq!(listening.len(), 2);
    assert_ne!(listening[0], listening[1]);
    // The pairing code names the first; the rest follow.
    let offer = handle.pairing_offer();
    assert!(
        offer.url.contains("host=192.168.1.2:7420&") && offer.url.contains("&alt=100.101.1.2:7420"),
        "{}",
        offer.url
    );

    // Paired on the second address, the phone hears every route; and again with each hello.
    let (mut c, _) = tokio_tungstenite::connect_async(format!("ws://{}", listening[1]))
        .await
        .unwrap();
    send(&mut c, json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "dev-1", "device_name": "Phone"})).await;
    let paired = recv(&mut c).await;
    assert_eq!(paired["type"], "paired");
    assert_eq!(paired["routes"], json!(routes));
    let token = paired["token"].as_str().unwrap().to_string();
    drop(c);
    let mut c = connect(&handle).await;
    send(
        &mut c,
        json!({"type": "hello", "id": "2", "protocol": 1, "device_id": "dev-1", "token": token}),
    )
    .await;
    let welcome = recv(&mut c).await;
    assert_eq!(
        (welcome["type"].as_str(), &welcome["routes"]),
        (Some("welcome"), &json!(routes))
    );

    // A Mac that names no routes sends none, as before.
    let (plain, _) = start().await;
    let offer = plain.pairing_offer();
    assert!(!offer.url.contains("alt="));
}

#[tokio::test]
async fn routes_change_while_phones_stay_connected() {
    let before = vec![
        "192.168.1.2:7420".to_string(),
        "100.101.1.2:7420".to_string(),
    ];
    let (handle, _) = start_with(|c| {
        c.advertise = Some(before[0].clone());
        c.routes = before.clone();
    })
    .await;
    let (mut phone, token) = pair(&handle, "dev-1").await;
    let last = handle.last_connection().expect("the phone that paired");
    assert_eq!(
        (last.device_id.as_str(), last.local, last.peer.ip()),
        ("dev-1", handle.local_addr(), handle.local_addr().ip())
    );

    // This Mac moved to another network: phones are told the new address, and nothing restarts.
    let after = vec!["10.0.0.7:7420".to_string(), "100.101.1.2:7420".to_string()];
    handle.set_routes(Some(after[0].clone()), after.clone());
    assert_eq!(handle.routes(), after);
    send(&mut phone, json!({"type": "ping", "id": "p"})).await;
    assert_eq!(
        recv(&mut phone).await,
        json!({"type": "pong", "re": "p"}),
        "the phone that was connected still is"
    );
    assert_eq!(handle.connected_devices(), ["dev-1"]);

    // The next welcome and pairing code carry the new routes.
    let mut c = connect(&handle).await;
    send(
        &mut c,
        json!({"type": "hello", "id": "h", "protocol": 1, "device_id": "dev-1", "token": token}),
    )
    .await;
    let welcome = recv(&mut c).await;
    assert_eq!(
        (welcome["type"].as_str(), &welcome["routes"]),
        (Some("welcome"), &json!(after))
    );
    let offer = handle.pairing_offer();
    assert!(
        offer.url.contains("host=10.0.0.7:7420&") && offer.url.contains("&alt=100.101.1.2:7420"),
        "{}",
        offer.url
    );
}

#[tokio::test]
async fn the_admission_decides_per_connection_from_both_addresses() {
    // Listening on every interface (IPv4 too), refusing IPv6: what it's asked with is plain
    // IPv4 for an IPv4 phone, not the IPv4-mapped IPv6 a dual-stack socket sees.
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (handle, _) = start_with(|c| {
        c.bind = "[::]:0".parse().unwrap();
        let asked = asked.clone();
        c.admit = Some(Admission::new(move |peer, local| {
            asked.lock().unwrap().push((peer.ip(), local.ip()));
            peer.is_ipv4()
        }));
    })
    .await;
    let port = handle.local_addr().port();
    let offer = handle.pairing_offer();
    let paired = try_pair(&format!("ws://127.0.0.1:{port}"), &offer.code, "v4").await;
    assert_eq!(paired["type"], "paired", "{paired}");
    let loopback: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    assert_eq!(asked.lock().unwrap()[0], (loopback, loopback));
    assert_eq!(
        handle.last_connection().unwrap().local,
        format!("127.0.0.1:{port}").parse().unwrap()
    );

    // Refused: closed before anything is said, and no place among the unauthenticated taken.
    match tokio_tungstenite::connect_async(format!("ws://[::1]:{port}")).await {
        Err(_) => {}
        Ok((mut c, _)) => closed(&mut c).await,
    }
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert_eq!(handle.last_connection().unwrap().device_id, "v4");
}

#[tokio::test]
async fn a_channel_host_forwards_what_another_machine_asks() {
    let mut config = ServerConfig::new(host_info());
    config.bind = "127.0.0.1:0".parse().unwrap();
    let (host, requests) = ChannelHost::new();
    let handle = RemoteServer::start(config, Arc::new(host)).await.unwrap();
    tokio::spawn(async move {
        while let Ok(req) = requests.recv().await {
            match req {
                HostRequest::Snapshot { reply } => drop(reply.send(Ok(Snapshot::default()))),
                HostRequest::MachineInfo { reply } => {
                    let info = MachineInfo {
                        name: "Studio".into(),
                        platform: "macos".into(),
                        trek_version: "0.4.7".into(),
                        home: "/Users/me".into(),
                    };
                    drop(reply.send(Ok(info)));
                }
                HostRequest::CloneProject {
                    req,
                    progress,
                    reply,
                } => {
                    progress.line(format!("Cloning into '{}'...", req.folder));
                    drop(reply.send(Ok("p-new".into())));
                }
                HostRequest::PutFiles {
                    project_id,
                    files,
                    reply,
                } => {
                    let said = files
                        .iter()
                        .map(|f| {
                            format!(
                                "{} {:o} {}",
                                f.path,
                                f.mode,
                                String::from_utf8_lossy(&f.bytes)
                            )
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(
                        (project_id.as_str(), said),
                        ("p-new", vec![".env 600 KEY=1".to_string()])
                    );
                    drop(reply.send(Ok(())));
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    });
    let (mut c, _) = pair_as(&handle, "mac-a", Some("macos")).await;
    send(&mut c, json!({"type": "machine_info", "id": "1"})).await;
    let info = recv(&mut c).await;
    assert_eq!(
        (
            info["type"].as_str(),
            info["name"].as_str(),
            info["re"].as_str()
        ),
        (Some("machine_info"), Some("Studio"), Some("1"))
    );
    send(&mut c, json!({"type": "clone_project", "id": "2", "url": "https://github.com/dokyit/trek.git", "folder": "~/trek", "name": "trek"})).await;
    assert_eq!(
        recv(&mut c).await,
        json!({"type": "clone_progress", "folder": "~/trek", "line": "Cloning into '~/trek'..."})
    );
    let ack = recv(&mut c).await;
    assert_eq!(
        (
            ack["type"].as_str(),
            ack["re"].as_str(),
            ack["project_id"].as_str()
        ),
        (Some("ack"), Some("2"), Some("p-new"))
    );
    let file = serde_json::to_value(PutFile::new(".env", b"KEY=1", Some(0o600))).unwrap();
    send(
        &mut c,
        json!({"type": "put_files", "id": "3", "project_id": "p-new", "files": [file]}),
    )
    .await;
    assert_eq!(recv(&mut c).await["type"], "ack");
}

#[tokio::test]
async fn a_phone_has_a_few_files_part_way_up_at_once() {
    let (handle, host) = start().await;
    let (mut c, _) = pair(&handle, "uploader").await;
    let id = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
    // The first 2 bytes of a 3-byte file: part-way up.
    let first = |n: u32, name: &str| {
        json!({"type": "upload_part", "id": format!("u{n}"), "upload_id": id(n), "name": name,
               "total": 3, "offset": 0, "data": "AAE="})
    };
    for n in 0..MAX_UPLOADS_IN_FLIGHT as u32 {
        send(&mut c, first(n, "clip.mov")).await;
        let reply = recv(&mut c).await;
        assert_eq!(
            (
                reply["type"].as_str(),
                reply["re"].as_str(),
                reply["received"].as_u64(),
                reply.get("done")
            ),
            (
                Some("upload_progress"),
                Some(format!("u{n}").as_str()),
                Some(2),
                None
            ),
            "{reply}"
        );
    }
    // One more is refused until one of them is in; their next pieces still go.
    let more = MAX_UPLOADS_IN_FLIGHT as u32;
    send(&mut c, first(more, "clip.mov")).await;
    let refused = recv(&mut c).await;
    assert_eq!(
        (refused["code"].as_str(), refused["re"].as_str()),
        (Some("rate_limited"), Some(format!("u{more}").as_str())),
        "{refused}"
    );
    send(
        &mut c,
        json!({"type": "upload_part", "id": "last", "upload_id": id(0), "name": "clip.mov",
               "total": 3, "offset": 2, "data": "Ag=="}),
    )
    .await;
    let done = recv(&mut c).await;
    assert_eq!(
        (done["re"].as_str(), done["done"].as_bool()),
        (Some("last"), Some(true)),
        "{done}"
    );
    send(&mut c, first(more, "clip.mov")).await;
    assert_eq!(recv(&mut c).await["type"], "upload_progress");

    // A refused piece frees its place too; one the server can tell is bad never reaches the host.
    send(&mut c, first(1, "refused.txt")).await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");
    send(&mut c, first(more + 1, "clip.mov")).await;
    assert_eq!(recv(&mut c).await["type"], "upload_progress");
    let calls = host.calls.lock().unwrap().len();
    send(
        &mut c,
        json!({"type": "upload_part", "id": "bad", "upload_id": "../x", "name": "a.txt",
               "total": 3, "offset": 0, "data": "AAE="}),
    )
    .await;
    let bad = recv(&mut c).await;
    assert_eq!(bad["code"], "bad_request", "{bad}");
    assert_eq!(
        host.calls.lock().unwrap().len(),
        calls,
        "checked before the host"
    );
    // Without a request id the phone couldn't tell how it went: refused.
    send(
        &mut c,
        json!({"type": "upload_part", "upload_id": id(9), "name": "a.txt", "total": 3, "offset": 0, "data": "AAE="}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");
}

#[tokio::test]
async fn pairing_then_hello() {
    let (handle, _) = start().await;
    let mut notices = handle.notices();
    let offer = handle.pairing_offer();
    assert_eq!(offer.code.len(), 9);
    assert!(offer.url.starts_with(&format!(
        "trek://pair?host={}&code={}&name=Test%20Mac&hid=host-1",
        handle.local_addr(),
        offer.code
    )));

    // A wrong protocol doesn't burn the code.
    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "pair", "id": "0", "protocol": 2, "code": offer.code, "device_id": "dev-1", "device_name": "Phone"})).await;
    assert_eq!(recv(&mut c).await["code"], "unsupported_protocol");
    closed(&mut c).await;

    // Lowercase, without the dash.
    let typed = offer.code.replace('-', "").to_lowercase();
    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "pair", "id": "1", "protocol": 1, "code": typed, "device_id": "dev-1", "device_name": "Jordan's iPhone"})).await;
    let paired = recv(&mut c).await;
    assert_eq!(paired["type"], "paired");
    assert_eq!(paired["re"], "1");
    assert_eq!(paired["protocol"], 1);
    assert_eq!(
        paired["host"],
        json!({"id": "host-1", "name": "Test Mac", "version": "0.3.2"})
    );
    let token = paired["token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 43);
    let snapshot = recv(&mut c).await;
    assert_eq!(snapshot["type"], "snapshot");
    assert_eq!(snapshot["threads"][0]["id"], "t1");
    assert_eq!(snapshot.get("re"), None);

    assert_eq!(
        notices.recv().await.unwrap(),
        ServerNotice::Paired {
            device_id: "dev-1".into(),
            name: "Jordan's iPhone".into()
        }
    );
    assert_eq!(
        notices.recv().await.unwrap(),
        ServerNotice::Connected {
            device_id: "dev-1".into()
        }
    );
    assert_eq!(handle.connected_devices(), ["dev-1"]);
    let devices = handle.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Jordan's iPhone");

    // The paired connection is live.
    send(&mut c, json!({"type": "ping", "id": "p"})).await;
    assert_eq!(recv(&mut c).await, json!({"type": "pong", "re": "p"}));
    drop(c);
    assert_eq!(
        notices.recv().await.unwrap(),
        ServerNotice::Disconnected {
            device_id: "dev-1".into()
        }
    );

    // Reconnect with the token.
    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "hello", "id": "1", "protocol": 1, "device_id": "dev-1", "token": token, "app_version": "0.1.0"})).await;
    let welcome = recv(&mut c).await;
    assert_eq!(
        welcome,
        json!({"type": "welcome", "re": "1", "protocol": 1, "host": {"id": "host-1", "name": "Test Mac", "version": "0.3.2"}})
    );
    assert_eq!(recv(&mut c).await["type"], "snapshot");

    // The code was single use.
    let mut c2 = connect(&handle).await;
    send(&mut c2, json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "dev-2", "device_name": "Other"})).await;
    let err = recv(&mut c2).await;
    assert_eq!(err["code"], "pairing_failed");
    closed(&mut c2).await;
    assert_eq!(handle.devices().len(), 1);
}

/// Over dual-stack loopback: two addresses, `127.0.0.1` and `::1`.
async fn start_dual_stack() -> (RemoteHandle, String, String) {
    let (handle, _) = start_with(|config| config.bind = "[::]:0".parse().unwrap()).await;
    let port = handle.local_addr().port();
    (
        handle,
        format!("ws://127.0.0.1:{port}"),
        format!("ws://[::1]:{port}"),
    )
}

async fn try_pair(url: &str, code: &str, device_id: &str) -> Value {
    let (mut c, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    send(&mut c, json!({"type": "pair", "protocol": 1, "code": code, "device_id": device_id, "device_name": "x"})).await;
    recv(&mut c).await
}

#[tokio::test]
async fn a_wrong_code_holds_up_only_its_address() {
    let (handle, v4, v6) = start_dual_stack().await;
    handle.pairing_offer_with_code("K7Q2-9XMV");
    let wrong = try_pair(&v6, "AAAA-AAAA", "x").await;
    assert_eq!(
        (wrong["code"].as_str(), wrong["message"].as_str()),
        (Some("pairing_failed"), Some("Wrong pairing code"))
    );
    // That address waits, even with the right code.
    let waits = try_pair(&v6, "K7Q2-9XMV", "x").await;
    assert_eq!(waits["code"], "pairing_failed");
    assert!(
        waits["message"]
            .as_str()
            .unwrap()
            .contains("try again in 1 s"),
        "{waits}"
    );
    // A phone elsewhere pairs at once.
    assert_eq!(try_pair(&v4, "K7Q2-9XMV", "phone").await["type"], "paired");
    assert_eq!(handle.devices().len(), 1);
}

#[tokio::test]
async fn wrong_codes_back_off_then_count_again() {
    let (handle, _) = start().await;
    let url = format!("ws://{}", handle.local_addr());
    handle.pairing_offer_with_code("K7Q2-9XMV");
    assert_eq!(
        try_pair(&url, "AAAA-AAAA", "x").await["message"],
        "Wrong pairing code"
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(
        try_pair(&url, "AAAA-AAAA", "x").await["message"],
        "Wrong pairing code"
    );
    assert!(
        try_pair(&url, "K7Q2-9XMV", "x").await["message"]
            .as_str()
            .unwrap()
            .contains("try again in 2 s")
    );
    tokio::time::sleep(Duration::from_millis(2100)).await;
    assert_eq!(try_pair(&url, "K7Q2-9XMV", "x").await["type"], "paired");
}

#[tokio::test]
async fn replacing_a_connection_does_not_report_the_device_disconnected() {
    let (handle, _) = start().await;
    let mut notices = handle.notices();
    let (old, token) = pair(&handle, "dev-1").await;
    assert!(matches!(
        notices.recv().await.unwrap(),
        ServerNotice::Paired { .. }
    ));
    assert_eq!(
        notices.recv().await.unwrap(),
        ServerNotice::Connected {
            device_id: "dev-1".into()
        }
    );

    let new = hello(&handle, "dev-1", &token).await;
    assert_eq!(
        notices.recv().await.unwrap(),
        ServerNotice::Connected {
            device_id: "dev-1".into()
        }
    );
    drop(old);
    assert!(
        tokio::time::timeout(Duration::from_millis(200), notices.recv())
            .await
            .is_err()
    );
    assert_eq!(handle.connected_devices(), ["dev-1"]);

    drop(new);
    assert_eq!(
        notices.recv().await.unwrap(),
        ServerNotice::Disconnected {
            device_id: "dev-1".into()
        }
    );
}

#[tokio::test]
async fn unauthenticated_connections_are_capped_per_address() {
    let (handle, v4, v6) = start_dual_stack().await;
    let port = handle.local_addr().port();
    let mut held = Vec::new();
    for _ in 0..server::PRE_AUTH_PER_ADDRESS {
        held.push(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut refused = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut byte = [0];
    let read = tokio::time::timeout(Duration::from_secs(1), refused.read(&mut byte))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        read, 0,
        "a fifth unauthenticated socket from one address is closed"
    );
    // Another address still pairs; this one does once a place is free.
    let offer = handle.pairing_offer();
    assert_eq!(try_pair(&v6, &offer.code, "dev-6").await["type"], "paired");
    drop(held.pop());
    tokio::time::sleep(Duration::from_millis(100)).await;
    let offer = handle.pairing_offer();
    assert_eq!(try_pair(&v4, &offer.code, "dev-4").await["type"], "paired");
}

#[tokio::test]
async fn messages_before_authenticating_are_capped() {
    let (handle, host) = start().await;
    let offer = handle.pairing_offer();
    // A pair padded past the cap closes the socket unanswered, and doesn't spend the code.
    let mut c = connect(&handle).await;
    let name = "x".repeat(server::MAX_PRE_AUTH);
    let _ = c.send(Message::text(json!({"type": "pair", "protocol": 1, "code": offer.code, "device_id": "big", "device_name": name}).to_string())).await;
    closed(&mut c).await;
    assert!(handle.devices().is_empty());
    // The longest fields a pair can carry fit.
    let mut c = connect(&handle).await;
    let (id, name) = ("i".repeat(128), "\u{1F4F1}".repeat(128));
    send(&mut c, json!({"type": "pair", "protocol": 1, "code": offer.code, "device_id": id, "device_name": name, "app_version": "1.0.0 (100)"})).await;
    assert_eq!(recv(&mut c).await["type"], "paired");
    assert_eq!(recv(&mut c).await["type"], "snapshot");
    // Once authenticated, messages may be as large as `max_message`.
    let text = "y".repeat(64 << 10);
    send(
        &mut c,
        json!({"type": "send", "id": "1", "thread_id": "t1", "text": text}),
    )
    .await;
    assert_eq!(recv(&mut c).await["type"], "ack");
    assert!(
        host.calls()
            .iter()
            .any(|call| call.starts_with("send t1 yyy"))
    );
}

#[tokio::test]
async fn pairing_keeps_the_offer_when_devices_cannot_be_saved() {
    let dir = std::env::temp_dir().join(format!("trek-remote-pair-save-{}", rand::random::<u64>()));
    let path = dir.join("devices.json");
    let (handle, _) = start_with(|config| config.devices_path = Some(path.clone())).await;
    std::fs::create_dir_all(&path).unwrap();
    let offer = handle.pairing_offer_with_code("K7Q2-9XMV");

    let mut failed = connect(&handle).await;
    send(&mut failed, json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "dev-1", "device_name": "Phone"})).await;
    let err = recv(&mut failed).await;
    assert_eq!(
        (err["code"].as_str(), handle.devices().len()),
        (Some("host_error"), 0)
    );
    closed(&mut failed).await;

    std::fs::remove_dir(&path).unwrap();
    let mut retry = connect(&handle).await;
    send(&mut retry, json!({"type": "pair", "id": "2", "protocol": 1, "code": offer.code, "device_id": "dev-1", "device_name": "Phone"})).await;
    assert_eq!(
        recv(&mut retry).await["type"],
        "paired",
        "the same offer still works"
    );
    assert_eq!(recv(&mut retry).await["type"], "snapshot");
    drop(retry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn subscriptions_route_items() {
    let (handle, _) = start().await;
    let (mut a, _) = pair(&handle, "dev-a").await;
    let (mut b, _) = pair(&handle, "dev-b").await;

    send(
        &mut a,
        json!({"type": "subscribe", "id": "7", "thread_id": "t1", "after_seq": null}),
    )
    .await;
    let t = recv(&mut a).await;
    assert_eq!(t["type"], "transcript");
    assert_eq!(t["re"], "7");
    assert_eq!(t["thread_id"], "t1");
    assert_eq!(t["reset"], true);
    assert_eq!(t["seq"], 3);
    assert_eq!(t["items"].as_array().unwrap().len(), 3);
    assert_eq!(
        t["items"][0],
        json!({"id": "a", "seq": 1, "at": null, "kind": "assistant", "text": "one", "streaming": false})
    );

    handle.push(HostEvent::Item {
        thread_id: "t1".into(),
        item: item("d", 4, "four"),
    });
    let pushed = recv(&mut a).await;
    assert_eq!(pushed["type"], "item");
    assert_eq!(pushed["thread_id"], "t1");
    assert_eq!(pushed["item"]["id"], "d");
    assert_eq!(pushed.get("re"), None);

    // Items for other threads don't reach `a`; nothing reaches the unsubscribed `b`.
    handle.push(HostEvent::Item {
        thread_id: "t2".into(),
        item: item("z", 9, "other"),
    });
    handle.push(HostEvent::TranscriptReset("t2".into()));
    // Thread events reach everyone, in order after the items.
    handle.push(HostEvent::Thread(thread("t9")));
    assert_eq!(recv(&mut a).await["type"], "thread");
    let to_b = recv(&mut b).await;
    assert_eq!(
        to_b["type"], "thread",
        "b only gets the thread upsert: {to_b}"
    );
    assert_eq!(to_b["thread"]["id"], "t9");

    handle.push(HostEvent::TranscriptReset("t1".into()));
    assert_eq!(
        recv(&mut a).await,
        json!({"type": "transcript_reset", "thread_id": "t1"})
    );

    handle.push(HostEvent::ThreadRemoved("t9".into()));
    assert_eq!(
        recv(&mut a).await,
        json!({"type": "thread_removed", "thread_id": "t9"})
    );
    assert_eq!(
        recv(&mut b).await,
        json!({"type": "thread_removed", "thread_id": "t9"})
    );

    handle.push(HostEvent::Snapshot(Snapshot::default()));
    assert_eq!(
        recv(&mut b).await,
        json!({"type": "snapshot", "threads": [], "projects": [], "agents": []})
    );
    assert_eq!(recv(&mut a).await["type"], "snapshot");

    // Incremental and stale resubscribes.
    send(
        &mut a,
        json!({"type": "subscribe", "id": "8", "thread_id": "t1", "after_seq": 1}),
    )
    .await;
    let t = recv(&mut a).await;
    assert_eq!(
        (t["reset"].as_bool(), t["seq"].as_u64()),
        (Some(false), Some(3))
    );
    let seqs: Vec<u64> = t["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["seq"].as_u64().unwrap())
        .collect();
    assert_eq!(seqs, [2, 3]);
    send(
        &mut a,
        json!({"type": "subscribe", "id": "9", "thread_id": "t1", "after_seq": 99}),
    )
    .await;
    let t = recv(&mut a).await;
    assert_eq!(t["reset"], true);
    assert_eq!(t["items"].as_array().unwrap().len(), 3);

    // Unsubscribing stops items.
    send(
        &mut a,
        json!({"type": "unsubscribe", "id": "u", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut a).await, json!({"type": "ack", "re": "u"}));
    handle.push(HostEvent::Item {
        thread_id: "t1".into(),
        item: item("e", 5, "five"),
    });
    quiet(&mut a, 200).await;
    quiet(&mut b, 50).await;

    // Unknown threads.
    send(
        &mut b,
        json!({"type": "subscribe", "id": "x", "thread_id": "nope"}),
    )
    .await;
    assert_eq!(recv(&mut b).await["code"], "not_found");
}

#[tokio::test]
async fn items_pushed_while_a_transcript_loads_follow_it() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    send(
        &mut c,
        json!({"type": "subscribe", "id": "s", "thread_id": "slow"}),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Already in the transcript the host is building (seq <= 3): dropped.
    handle.push(HostEvent::Item {
        thread_id: "slow".into(),
        item: item("a", 2, "stale"),
    });
    // Newer: delivered right after the transcript.
    handle.push(HostEvent::Item {
        thread_id: "slow".into(),
        item: item("b", 4, "new"),
    });
    handle.push(HostEvent::TranscriptReset("slow".into()));
    let t = recv(&mut c).await;
    assert_eq!(
        (t["type"].as_str(), t["re"].as_str()),
        (Some("transcript"), Some("s"))
    );
    let next = recv(&mut c).await;
    assert_eq!(
        (next["type"].as_str(), next["item"]["seq"].as_u64()),
        (Some("item"), Some(4))
    );
    assert_eq!(
        recv(&mut c).await,
        json!({"type": "transcript_reset", "thread_id": "slow"})
    );
    handle.push(HostEvent::Item {
        thread_id: "slow".into(),
        item: item("c", 5, "live"),
    });
    assert_eq!(recv(&mut c).await["item"]["id"], "c");
}

#[tokio::test]
async fn actions_reach_the_host() {
    let (handle, host) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;

    let requests = [
        (
            json!({"type": "send", "id": "9", "thread_id": "t1", "text": "Also add a regression test", "mode": "steer"}),
            json!({"type": "ack", "re": "9"}),
        ),
        (
            json!({"type": "send", "id": "9b", "thread_id": "t1", "text": "later"}),
            json!({"type": "ack", "re": "9b"}),
        ),
        (
            json!({"type": "new_thread", "id": "10", "project_id": "p1", "agent": "codex", "model": "gpt-6", "text": "Add rate limiting", "worktree": true}),
            json!({"type": "ack", "re": "10", "thread_id": "t-new"}),
        ),
        (
            json!({"type": "answer", "id": "11", "thread_id": "t1", "request_id": "r1", "response": {"kind": "approval", "decision": "allow_for_session"}}),
            json!({"type": "ack", "re": "11"}),
        ),
        (
            json!({"type": "answer", "id": "12", "thread_id": "t1", "request_id": "r2", "response": {"kind": "questions", "answers": [{"question": "Q", "answer": "Both"}]}}),
            json!({"type": "ack", "re": "12"}),
        ),
        (
            json!({"type": "answer", "id": "13", "thread_id": "t1", "request_id": "r3", "response": {"kind": "plan", "approve": false, "feedback": "Skip step 3"}}),
            json!({"type": "ack", "re": "13"}),
        ),
        (
            json!({"type": "interrupt", "id": "14", "thread_id": "t1"}),
            json!({"type": "ack", "re": "14"}),
        ),
        (
            json!({"type": "mark_seen", "thread_id": "t1"}),
            json!({"type": "ack"}),
        ),
        (
            json!({"type": "ping", "id": "15"}),
            json!({"type": "pong", "re": "15"}),
        ),
        // Over the wire to the host (which here, like an older Mac, can't do them).
        (
            json!({"type": "set_prefs", "id": "16", "thread_id": "t1", "effort": "low"}),
            json!({"type": "error", "re": "16", "code": "bad_request", "message": "This Mac can't change a thread's settings"}),
        ),
        (
            json!({"type": "thread_action", "id": "17", "thread_id": "t1", "action": {"kind": "pin"}}),
            json!({"type": "error", "re": "17", "code": "bad_request", "message": "This Mac can't do that to a thread"}),
        ),
    ];
    for (request, reply) in requests {
        send(&mut c, request).await;
        assert_eq!(recv(&mut c).await, reply);
    }
    assert_eq!(
        host.calls(),
        [
            "send t1 Also add a regression test Some(Steer)",
            "send t1 later None",
            "new_thread p1 codex Some(\"gpt-6\") true",
            "answer t1 r1 Approval { decision: AllowForSession, read: false }",
            "answer t1 r2 Questions { answers: [QA { question: \"Q\", answer: \"Both\" }] }",
            "answer t1 r3 Plan { approve: false, feedback: Some(\"Skip step 3\") }",
            "interrupt t1",
            "mark_seen t1",
        ]
    );

    // Host errors keep their codes.
    send(
        &mut c,
        json!({"type": "send", "id": "e1", "thread_id": "missing", "text": "x"}),
    )
    .await;
    assert_eq!(
        recv(&mut c).await,
        json!({"type": "error", "re": "e1", "code": "not_found", "message": "No thread missing"})
    );
    send(&mut c, json!({"type": "answer", "id": "e2", "thread_id": "t1", "request_id": "done", "response": {"kind": "approval", "decision": "deny"}})).await;
    assert_eq!(recv(&mut c).await["code"], "conflict");
    send(
        &mut c,
        json!({"type": "interrupt", "id": "e3", "thread_id": "boom"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "host_error");

    // Bad input is answered and the connection stays.
    c.send(Message::text("{oops")).await.unwrap();
    assert_eq!(recv(&mut c).await["code"], "bad_request");
    send(&mut c, json!({"type": "teleport", "id": "b1"})).await;
    let err = recv(&mut c).await;
    assert_eq!(
        (err["code"].as_str(), err["re"].as_str()),
        (Some("bad_request"), Some("b1"))
    );
    send(
        &mut c,
        json!({"type": "send", "id": "b2", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");
    send(
        &mut c,
        json!({"type": "hello", "id": "b3", "protocol": 1, "device_id": "x", "token": "y"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");
    send(&mut c, json!({"type": "ping", "id": "still"})).await;
    assert_eq!(recv(&mut c).await, json!({"type": "pong", "re": "still"}));
}

/// Every request added after the first phones, sent over the wire as the phone sends it: each
/// must get past the server's list of known types and reach the host.
#[tokio::test]
async fn newer_requests_reach_the_host_over_the_wire() {
    let (handle, host) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;

    let requests = [
        (json!({"type": "usage", "id": "u"}), "usage"),
        (
            json!({"type": "basecamp", "id": "b", "range": "week"}),
            "basecamp",
        ),
        (json!({"type": "notes", "id": "n"}), "notes"),
        (json!({"type": "note", "id": "n1", "note_id": "n1"}), "note"),
        (
            json!({"type": "create_note", "id": "n2", "body": "Groceries"}),
            "note",
        ),
        (
            json!({"type": "save_note", "id": "n3", "note_id": "n1", "body": "Groceries\nbread", "modified": 5}),
            "note",
        ),
        (
            json!({"type": "delete_note", "id": "n4", "note_id": "n1"}),
            "ack",
        ),
        (
            json!({"type": "git_status", "id": "g1", "thread_id": "t1"}),
            "git_status",
        ),
        (
            json!({"type": "git_diff", "id": "g2", "project_id": "p1", "path": "src/a.rs"}),
            "git_diff",
        ),
        (
            json!({"type": "git_commit", "id": "g3", "thread_id": "t1", "message": "Fix the race"}),
            "ack",
        ),
        (
            json!({"type": "git_push", "id": "g4", "thread_id": "t1"}),
            "ack",
        ),
        (
            json!({"type": "git_branches", "id": "g5", "project_id": "p1"}),
            "git_branches",
        ),
        (
            json!({"type": "git_switch", "id": "g6", "project_id": "p1", "branch": "dev"}),
            "ack",
        ),
        (
            json!({"type": "worktree_merge", "id": "w1", "thread_id": "t1"}),
            "ack",
        ),
        (
            json!({"type": "worktree_remove", "id": "w2", "thread_id": "t1", "delete_branch": true, "force": true}),
            "ack",
        ),
        (
            json!({"type": "commands", "id": "c", "thread_id": "t1"}),
            "commands",
        ),
        (json!({"type": "settings", "id": "s1"}), "settings"),
        (
            json!({"type": "set_settings", "id": "s2", "theme": "paper"}),
            "settings",
        ),
        (
            json!({"type": "transcript_before", "id": "tb", "thread_id": "long", "before": "i5", "limit": 2}),
            "transcript_page",
        ),
        (
            json!({"type": "turn_action", "id": "ta", "thread_id": "t1", "item_id": "i4", "action": "fork"}),
            "ack",
        ),
    ];
    for (request, kind) in requests {
        let id = request["id"].clone();
        send(&mut c, request.clone()).await;
        let reply = recv(&mut c).await;
        assert_eq!(
            (reply["type"].as_str(), &reply["re"]),
            (Some(kind), &id),
            "{request} → {reply}"
        );
    }
    // What came back is what the host said, whole.
    send(&mut c, json!({"type": "usage", "id": "u2"})).await;
    let usage = recv(&mut c).await;
    assert_eq!(
        usage["providers"][0]["limits"][0],
        json!({"label": "5-hour limit", "percent": 42.0, "resets_at": 9, "window": "5h"})
    );
    assert_eq!(usage["providers"][0]["agent"]["logo"], "claude-code");
    send(
        &mut c,
        json!({"type": "git_status", "id": "g7", "project_id": "p1"}),
    )
    .await;
    let status = recv(&mut c).await;
    assert_eq!(
        status["files"][0],
        json!({"path": "src/a.rs", "status": "modified", "added": 3, "removed": 1})
    );
    send(
        &mut c,
        json!({"type": "commands", "id": "c2", "thread_id": "t9"}),
    )
    .await;
    let commands = recv(&mut c).await;
    assert_eq!(
        (
            commands["thread_id"].as_str(),
            commands["commands"][0]["trek"].as_bool()
        ),
        (Some("t9"), Some(true))
    );
    send(
        &mut c,
        json!({"type": "set_settings", "id": "s3", "theme": "night"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["theme"], "night");

    // Refusals keep their codes: a note changed on the Mac, a worktree with work to lose.
    send(
        &mut c,
        json!({"type": "save_note", "id": "x1", "note_id": "n1", "body": "x", "modified": 1}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "conflict");
    send(
        &mut c,
        json!({"type": "worktree_remove", "id": "x2", "thread_id": "t1"}),
    )
    .await;
    let refused = recv(&mut c).await;
    assert_eq!(
        (refused["code"].as_str(), refused["message"].as_str()),
        (
            Some("conflict"),
            Some("2 uncommitted changes in the worktree would be lost.")
        )
    );
    send(&mut c, json!({"type": "note", "id": "x3", "note_id": "zz"})).await;
    assert_eq!(recv(&mut c).await["code"], "not_found");
    // Malformed ones don't reach it.
    send(
        &mut c,
        json!({"type": "git_diff", "id": "x4", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");
    send(
        &mut c,
        json!({"type": "basecamp", "id": "x5", "range": "decade"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");

    // `/new` sent to a thread asks the phone to open its new-thread sheet.
    send(
        &mut c,
        json!({"type": "send", "id": "o", "thread_id": "t1", "text": "/new"}),
    )
    .await;
    assert_eq!(
        recv(&mut c).await,
        json!({"type": "ack", "re": "o", "open": {"screen": "new_thread", "project_id": "p1"}})
    );

    let calls = host.calls();
    for expected in [
        "usage",
        "basecamp Week",
        "notes",
        "note n1",
        "create_note Groceries",
        "save_note n1 Some(5)",
        "delete_note n1",
        "git_status GitTarget { thread_id: Some(\"t1\"), project_id: None }",
        "git_diff GitTarget { thread_id: None, project_id: Some(\"p1\") } src/a.rs",
        "git_commit GitTarget { thread_id: Some(\"t1\"), project_id: None } Fix the race",
        "git_push GitTarget { thread_id: Some(\"t1\"), project_id: None }",
        "git_branches GitTarget { thread_id: None, project_id: Some(\"p1\") }",
        "git_switch GitTarget { thread_id: None, project_id: Some(\"p1\") } dev",
        "worktree_merge t1",
        "worktree_remove t1 true true",
        "commands t1",
        "settings",
        "set_settings Some(Paper)",
        "transcript_before long i5 2",
        "turn_action t1 i4 Fork None true",
    ] {
        assert!(
            calls.iter().any(|c| c == expected),
            "{expected} not in {calls:?}"
        );
    }
}

/// A list of ten bots asks for ten portraits at once: every one is answered, eight at a time.
#[tokio::test]
async fn queries_past_the_first_eight_wait_their_turn() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    for n in 0..20 {
        send(
            &mut c,
            json!({"type": "basecamp", "id": format!("q{n:02}"), "range": "all"}),
        )
        .await;
    }
    let mut replies = Vec::new();
    for _ in 0..20 {
        let reply = recv(&mut c).await;
        assert_ne!(reply["type"], "error", "{reply}");
        replies.push(reply["re"].as_str().unwrap().to_string());
    }
    replies.sort();
    assert_eq!(
        replies,
        (0..20).map(|n| format!("q{n:02}")).collect::<Vec<_>>()
    );
}

/// Eight at work and 64 waiting is the most one connection can have; the next is refused.
#[tokio::test]
async fn a_connection_can_have_only_so_many_queries_waiting() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    for n in 0..73 {
        send(
            &mut c,
            json!({"type": "basecamp", "id": format!("q{n}"), "range": "all"}),
        )
        .await;
    }
    let mut refused = Vec::new();
    for _ in 0..73 {
        let reply = recv(&mut c).await;
        if reply["type"] == "error" {
            refused.push((
                reply["re"].as_str().unwrap().to_string(),
                reply["code"].as_str().unwrap().to_string(),
            ));
        }
    }
    assert_eq!(refused, [("q72".to_string(), "rate_limited".to_string())]);
}

/// A slow read (usage asks every agent) doesn't hold up what the phone does next.
#[tokio::test]
async fn slow_reads_dont_hold_up_actions() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    send(
        &mut c,
        json!({"type": "basecamp", "id": "slow", "range": "all"}),
    )
    .await;
    send(
        &mut c,
        json!({"type": "interrupt", "id": "fast", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["re"], "fast");
    assert_eq!(recv(&mut c).await["re"], "slow");
    // Paging a long transcript in is a read too.
    send(&mut c, json!({"type": "transcript_before", "id": "page", "thread_id": "slow", "before": "i5", "limit": 2})).await;
    send(
        &mut c,
        json!({"type": "interrupt", "id": "fast2", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["re"], "fast2");
    assert_eq!(recv(&mut c).await["re"], "page");
}

/// A push (or a commit, merge, remove, delete) can take minutes: what the phone sends meanwhile
/// is answered at once, not after it.
#[tokio::test]
async fn slow_actions_dont_hold_up_what_follows() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    send(
        &mut c,
        json!({"type": "git_push", "id": "push", "thread_id": "slow"}),
    )
    .await;
    send(
        &mut c,
        json!({"type": "interrupt", "id": "fast", "thread_id": "t1"}),
    )
    .await;
    send(
        &mut c,
        json!({"type": "subscribe", "id": "sub", "thread_id": "t1"}),
    )
    .await;
    let mut order = Vec::new();
    while !order.contains(&"push".to_string()) {
        let v = recv(&mut c).await;
        if let Some(re) = v["re"].as_str() {
            order.push(re.to_string());
        }
    }
    assert_eq!(order.last().map(String::as_str), Some("push"));
    assert!(order.contains(&"fast".to_string()), "{order:?}");
    assert!(order.contains(&"sub".to_string()), "{order:?}");
}

/// Slow changes leave the connection free, but stay in the order they were sent: a push sent
/// after a commit that's still running waits for it, rather than pushing without it.
#[tokio::test]
async fn a_push_sent_after_a_slow_commit_waits_for_it() {
    let (handle, host) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    send(
        &mut c,
        json!({"type": "git_commit", "id": "commit", "thread_id": "slow", "message": "m"}),
    )
    .await;
    send(
        &mut c,
        json!({"type": "git_push", "id": "push", "thread_id": "slow2"}),
    )
    .await;
    send(
        &mut c,
        json!({"type": "interrupt", "id": "fast", "thread_id": "t1"}),
    )
    .await;
    let mut order = Vec::new();
    while !order.contains(&"push".to_string()) {
        let v = recv(&mut c).await;
        if let Some(re) = v["re"].as_str() {
            order.push(re.to_string());
        }
    }
    let at = |id: &str| order.iter().position(|r| r == id);
    assert!(at("commit") < at("push"), "{order:?}");
    assert!(
        at("fast") < at("commit"),
        "the interrupt isn't held up: {order:?}"
    );
    let calls = host.calls();
    let commit = calls.iter().position(|c| c.starts_with("git_commit"));
    let push = calls.iter().position(|c| c.starts_with("git_push"));
    assert!(commit < push, "{calls:?}");
}

#[tokio::test]
async fn a_limited_subscribe_sends_the_end_and_earlier_items_come_in_pages() {
    let (handle, host) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;

    // The last three items and the open request; more before them.
    send(
        &mut c,
        json!({"type": "subscribe", "id": "s", "thread_id": "long", "limit": 3}),
    )
    .await;
    let t = recv(&mut c).await;
    assert_eq!(
        (
            t["type"].as_str(),
            t["reset"].as_bool(),
            t["more"].as_bool()
        ),
        (Some("transcript"), Some(true), Some(true))
    );
    assert_eq!(ids(&t), ["i7", "i8", "i9", "rreq"]);
    // A turn's files go with the turn end they follow, and only with it.
    send(
        &mut c,
        json!({"type": "subscribe", "id": "s", "thread_id": "long", "limit": 6}),
    )
    .await;
    assert_eq!(
        ids(&recv(&mut c).await),
        ["i4", "c4", "i5", "i6", "i7", "i8", "i9", "rreq"]
    );
    send(
        &mut c,
        json!({"type": "subscribe", "id": "s", "thread_id": "long", "limit": 5}),
    )
    .await;
    assert_eq!(
        ids(&recv(&mut c).await),
        ["i5", "i6", "i7", "i8", "i9", "rreq"]
    );
    // All of it fits: no `more`.
    send(
        &mut c,
        json!({"type": "subscribe", "id": "s", "thread_id": "long", "limit": 10}),
    )
    .await;
    let t = recv(&mut c).await;
    assert_eq!((ids(&t).len(), t.get("more")), (12, None));
    // What changed since a seq is unchanged by a limit.
    send(
        &mut c,
        json!({"type": "subscribe", "id": "s", "thread_id": "long", "after_seq": 9, "limit": 1}),
    )
    .await;
    let t = recv(&mut c).await;
    assert_eq!(
        (t["reset"].as_bool(), t.get("more"), ids(&t)),
        (Some(false), None, vec!["c4", "i9", "rreq"])
    );

    // Pages, back to the start.
    send(&mut c, json!({"type": "transcript_before", "id": "p1", "thread_id": "long", "before": "i7", "limit": 3})).await;
    let page = recv(&mut c).await;
    assert_eq!(
        (
            page["type"].as_str(),
            page["re"].as_str(),
            page["thread_id"].as_str(),
            page["more"].as_bool()
        ),
        (
            Some("transcript_page"),
            Some("p1"),
            Some("long"),
            Some(true)
        )
    );
    assert_eq!(ids(&page), ["i4", "c4", "i5", "i6"]);
    send(&mut c, json!({"type": "transcript_before", "id": "p2", "thread_id": "long", "before": "i4", "limit": 3})).await;
    let page = recv(&mut c).await;
    assert_eq!(
        (ids(&page), page["more"].as_bool()),
        (vec!["i1", "i2", "i3"], Some(true))
    );
    send(&mut c, json!({"type": "transcript_before", "id": "p3", "thread_id": "long", "before": "i1", "limit": 3})).await;
    let page = recv(&mut c).await;
    assert_eq!(
        (ids(&page), page["more"].as_bool()),
        (vec!["i0"], Some(false))
    );
    // The page size is capped on the Mac; unknown items and malformed requests are refused.
    send(&mut c, json!({"type": "transcript_before", "id": "p4", "thread_id": "long", "before": "i9", "limit": 100000})).await;
    assert_eq!(recv(&mut c).await["more"], false);
    assert!(
        host.calls()
            .contains(&"transcript_before long i9 500".to_string())
    );
    send(&mut c, json!({"type": "transcript_before", "id": "p5", "thread_id": "long", "before": "i99", "limit": 3})).await;
    assert_eq!(recv(&mut c).await["code"], "not_found");
    send(
        &mut c,
        json!({"type": "transcript_before", "id": "p6", "thread_id": "long", "before": "i3"}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");
}

#[tokio::test]
async fn turn_actions_reach_the_host() {
    let (handle, host) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    let requests = [
        (
            json!({"type": "turn_action", "id": "1", "thread_id": "t1", "item_id": "i4", "action": "undo"}),
            json!({"type": "ack", "re": "1", "text": "Fix the parser"}),
        ),
        (
            json!({"type": "turn_action", "id": "2", "thread_id": "t1", "item_id": "i4", "action": "retry", "model": "gpt-6", "restore_files": false}),
            json!({"type": "ack", "re": "2"}),
        ),
        (
            json!({"type": "turn_action", "id": "3", "thread_id": "t1", "item_id": "i4", "action": "fork"}),
            json!({"type": "ack", "re": "3", "thread_id": "t-fork"}),
        ),
        (
            json!({"type": "turn_action", "id": "4", "thread_id": "t1", "item_id": "i0", "action": "rewind"}),
            json!({"type": "ack", "re": "4", "text": "Fix the parser"}),
        ),
        (
            json!({"type": "turn_action", "id": "5", "thread_id": "t1", "item_id": "i9", "action": "undo"}),
            json!({"type": "error", "re": "5", "code": "bad_request", "message": "Stop the running turn to undo"}),
        ),
    ];
    for (request, reply) in requests {
        send(&mut c, request).await;
        assert_eq!(recv(&mut c).await, reply);
    }
    send(&mut c, json!({"type": "turn_action", "id": "6", "thread_id": "t1", "item_id": "i4", "action": "explode"})).await;
    assert_eq!(recv(&mut c).await["code"], "bad_request");
    let calls: Vec<String> = host
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("turn_action"))
        .collect();
    assert_eq!(
        calls,
        [
            "turn_action t1 i4 Undo None true",
            "turn_action t1 i4 Retry Some(\"gpt-6\") false",
            "turn_action t1 i4 Fork None true",
            "turn_action t1 i0 Rewind None true",
            "turn_action t1 i9 Undo None true",
        ]
    );
}

#[tokio::test]
async fn the_host_hears_when_no_phone_has_a_thread_open() {
    let (handle, host) = start().await;
    let (mut a, _) = pair(&handle, "dev-a").await;
    let (mut b, _) = pair(&handle, "dev-b").await;
    let unwatched = |host: &FakeHost| {
        host.calls()
            .into_iter()
            .filter(|c| c.starts_with("unwatch"))
            .collect::<Vec<_>>()
    };
    for c in [&mut a, &mut b] {
        send(
            c,
            json!({"type": "subscribe", "id": "s", "thread_id": "t1"}),
        )
        .await;
        assert_eq!(recv(c).await["type"], "transcript");
    }
    // Subscribing twice is still one subscription.
    send(
        &mut a,
        json!({"type": "subscribe", "id": "s2", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut a).await["type"], "transcript");
    send(
        &mut a,
        json!({"type": "unsubscribe", "id": "u", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut a).await["type"], "ack");
    assert!(unwatched(&host).is_empty(), "b still has it open");
    // b goes away: nobody has it open.
    drop(b);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while unwatched(&host).is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the host wasn't told"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(unwatched(&host), ["unwatch t1"]);
    // Opened again, and let go again.
    send(
        &mut a,
        json!({"type": "subscribe", "id": "s3", "thread_id": "t1"}),
    )
    .await;
    assert_eq!(recv(&mut a).await["seq"], 3);
    send(&mut a, json!({"type": "unsubscribe", "thread_id": "t1"})).await;
    // A thread that couldn't be opened was never open.
    send(
        &mut a,
        json!({"type": "subscribe", "id": "x", "thread_id": "nope"}),
    )
    .await;
    assert_eq!(recv(&mut a).await["code"], "not_found");
    send(&mut a, json!({"type": "ping", "id": "p"})).await;
    assert_eq!(recv(&mut a).await["type"], "pong");
    assert_eq!(
        unwatched(&host),
        ["unwatch t1", "unwatch t1", "unwatch nope"]
    );
}

#[tokio::test]
async fn revoking_closes_the_connection() {
    let (handle, _) = start().await;
    let (mut c, token) = pair(&handle, "dev-1").await;
    assert!(handle.revoke("dev-1"));
    let err = recv(&mut c).await;
    assert_eq!(err["code"], "unauthorized");
    closed(&mut c).await;
    assert!(handle.devices().is_empty());
    assert!(!handle.revoke("dev-1"));

    let mut c = connect(&handle).await;
    send(
        &mut c,
        json!({"type": "hello", "id": "1", "protocol": 1, "device_id": "dev-1", "token": token}),
    )
    .await;
    assert_eq!(recv(&mut c).await["code"], "unauthorized");
    closed(&mut c).await;
}

#[tokio::test]
async fn one_connection_per_device() {
    let (handle, _) = start().await;
    let (mut first, token) = pair(&handle, "dev-1").await;
    let mut second = hello(&handle, "dev-1", &token).await;
    closed(&mut first).await;
    send(&mut second, json!({"type": "ping", "id": "p"})).await;
    assert_eq!(recv(&mut second).await["type"], "pong");
    assert_eq!(handle.connected_devices(), ["dev-1"]);
}

#[tokio::test]
async fn silent_sockets_time_out() {
    let (handle, _) = start_with(|c| c.auth_timeout = Duration::from_millis(300)).await;
    let mut c = connect(&handle).await;
    let started = std::time::Instant::now();
    closed(&mut c).await;
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn shutdown_closes_everything() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    handle.shutdown();
    closed(&mut c).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        tokio_tungstenite::connect_async(format!("ws://{}", handle.local_addr()))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn oversized_messages_are_refused() {
    let (handle, host) = start_with(|c| c.max_message = 1024).await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    let text = "x".repeat(4096);
    let _ = c
        .send(Message::text(
            json!({"type": "send", "id": "1", "thread_id": "t1", "text": text}).to_string(),
        ))
        .await;
    closed(&mut c).await;
    assert!(host.calls().is_empty());
}

#[tokio::test]
async fn devices_persist_across_restarts() {
    let dir = std::env::temp_dir().join(format!(
        "trek-remote-it-{}-{}",
        std::process::id(),
        rand_suffix()
    ));
    let path = dir.join("devices.json");
    let (handle, _) = start_with(|c| c.devices_path = Some(path.clone())).await;
    let (_c, token) = pair(&handle, "dev-1").await;
    handle.shutdown();

    let (handle, _) = start_with(|c| c.devices_path = Some(path.clone())).await;
    assert_eq!(handle.devices()[0].device_id, "dev-1");
    let _c = hello(&handle, "dev-1", &token).await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_stopped_server_leaves_devices_json_to_the_one_that_replaced_it() {
    let dir = std::env::temp_dir().join(format!(
        "trek-remote-it-{}-{}",
        std::process::id(),
        rand_suffix()
    ));
    let path = dir.join("devices.json");
    let (handle, _) = start_with(|c| c.devices_path = Some(path.clone())).await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    // The server that replaced this one revoked the device.
    std::fs::write(&path, r#"{"devices":[]}"#).unwrap();
    handle.shutdown();
    closed(&mut c).await;
    drop(c);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let file = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        file, r#"{"devices":[]}"#,
        "the old server's session wrote its stale list back"
    );
}

/// Unique within the run: tests starting at once can read the same nanosecond, and two servers
/// sharing a devices.json forget each other's devices.
fn rand_suffix() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!(
        "{n}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

#[tokio::test]
async fn channel_host_round_trip() {
    let (host, requests) = ChannelHost::new();
    let app = tokio::spawn(async move {
        let mut seen = Vec::new();
        while let Ok(req) = requests.recv().await {
            match req {
                HostRequest::Snapshot { reply } => {
                    let _ = reply.send(Ok(Snapshot {
                        threads: vec![thread("c1")],
                        ..Default::default()
                    }));
                }
                HostRequest::Transcript {
                    thread_id, reply, ..
                } => {
                    let _ = reply.send(Err(HostError::not_found(format!("No thread {thread_id}"))));
                }
                HostRequest::Send { req, reply } => {
                    seen.push(req.text);
                    let _ = reply.send(Ok(None));
                }
                HostRequest::SetPrefs { reply, .. } | HostRequest::ThreadAction { reply, .. } => {
                    let _ = reply.send(Ok(()));
                }
                HostRequest::NewThread { reply, .. } => {
                    let _ = reply.send(Ok("c2".into()));
                }
                // Dropping the reply: the phone gets a host error.
                HostRequest::Answer { .. } => {}
                HostRequest::Interrupt { reply, .. } | HostRequest::MarkSeen { reply, .. } => {
                    let _ = reply.send(Ok(()));
                }
                HostRequest::Notes { reply } => {
                    let _ = reply.send(Ok(vec![NoteSummary {
                        id: "n1".into(),
                        title: "Groceries".into(),
                        preview: String::new(),
                        modified: 1,
                    }]));
                }
                HostRequest::Settings { reply } => {
                    let _ = reply.send(Ok(settings()));
                }
                // The rest go unanswered here (a host error).
                _ => {}
            }
        }
        seen
    });

    assert_eq!(host.snapshot().await.unwrap().threads[0].id, "c1");
    assert_eq!(
        host.transcript("zz").await.unwrap_err().code,
        ErrorCode::NotFound
    );
    host.send(SendRequest {
        thread_id: "c1".into(),
        text: "hi".into(),
        mode: None,
        images: vec![],
        consult: None,
        files: vec![],
        shows_steers: false,
    })
    .await
    .unwrap();
    let req = NewThreadRequest {
        project_id: "p".into(),
        agent: "codex".into(),
        model: None,
        text: "go".into(),
        worktree: false,
        effort: None,
        access: None,
        plan: false,
        fast: false,
        images: vec![],
        files: vec![],
        study: None,
    };
    assert_eq!(host.new_thread(req).await.unwrap(), "c2");
    let answer = AnswerRequest {
        thread_id: "c1".into(),
        request_id: "r".into(),
        response: AnswerResponse::Approval {
            decision: Decision::Deny,
            read: false,
        },
    };
    assert_eq!(
        host.answer(answer).await.unwrap_err().code,
        ErrorCode::HostError
    );
    host.interrupt("c1").await.unwrap();
    host.mark_seen("c1").await.unwrap();
    assert_eq!(host.notes().await.unwrap()[0].title, "Groceries");
    assert_eq!(host.settings().await.unwrap().default_agent, "claude-code");
    assert_eq!(host.usage().await.unwrap_err().code, ErrorCode::HostError);

    // Through the server too.
    let mut config = ServerConfig::new(host_info());
    config.bind = "127.0.0.1:0".parse().unwrap();
    let handle = RemoteServer::start(config, Arc::new(host.clone()))
        .await
        .unwrap();
    let offer = handle.pairing_offer();
    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "d", "device_name": "P"})).await;
    assert_eq!(recv(&mut c).await["type"], "paired");
    assert_eq!(recv(&mut c).await["threads"][0]["id"], "c1");
    send(
        &mut c,
        json!({"type": "send", "id": "2", "thread_id": "c1", "text": "from the phone"}),
    )
    .await;
    assert_eq!(recv(&mut c).await, json!({"type": "ack", "re": "2"}));
    handle.shutdown();
    drop(c);

    drop(host);
    drop(handle);
    // The server's copy of the host lives on in its tasks; the app's loop is still draining.
    app.abort();

    // A host whose receiver is gone answers with host_error.
    let (host, requests) = ChannelHost::new();
    drop(requests);
    assert_eq!(
        host.snapshot().await.unwrap_err().code,
        ErrorCode::HostError
    );
}

/// "Tailscale only" against a real tailnet: run with the Mac on Tailscale and its 100.x address
/// in TAILSCALE_ADDR (`TAILSCALE_ADDR=100.x.y.z cargo test -p trek-remote --test server
/// tailscale_only -- --ignored`). Skips quietly with no tailnet.
#[tokio::test]
#[ignore = "needs a live tailnet: set TAILSCALE_ADDR to this Mac's 100.x address"]
async fn serving_on_the_tailscale_address_only_answers_there() {
    let Ok(ip) = std::env::var("TAILSCALE_ADDR").map(|s| s.parse::<std::net::IpAddr>().unwrap())
    else {
        return;
    };
    let mut config = ServerConfig::new(host_info());
    config.bind = std::net::SocketAddr::from((ip, 0));
    let (handle, _host) = start_with(|c| *c = config).await;
    let addr = handle.local_addr();
    assert_eq!(addr.ip(), ip);

    // A phone on the tailnet reaches it and can pair.
    let offer = handle.pairing_offer();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}"))
        .await
        .unwrap();
    let mut c = ws;
    send(&mut c, json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "ts-1", "device_name": "Tailnet iPhone", "app_version": "0.1.0"})).await;
    assert_eq!(recv(&mut c).await["type"], "paired");

    // Nothing answers on the other interfaces: loopback refuses the same port.
    assert!(
        TcpStream::connect(("127.0.0.1", addr.port()))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_mac_lists_its_features_and_serves_search_sub_agents_and_the_thread_menu() {
    // A Mac that lists nothing (an older one, as far as the phone can tell) sends no list.
    let (plain, _) = start().await;
    let (_, token) = pair(&plain, "dev-0").await;
    let mut c = connect(&plain).await;
    send(
        &mut c,
        json!({"type": "hello", "id": "h", "protocol": 1, "device_id": "dev-0", "token": token}),
    )
    .await;
    let welcome = recv(&mut c).await;
    assert_eq!(
        (welcome["type"].as_str(), welcome.get("features")),
        (Some("welcome"), None),
        "{welcome}"
    );

    let (handle, host) = start_with(|config| {
        config.features = vec![
            feature::SEARCH.into(),
            feature::SUB_AGENTS.into(),
            feature::DELETE.into(),
        ]
    })
    .await;
    let offer = handle.pairing_offer();
    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "dev-1", "device_name": "Test iPhone"})).await;
    let paired = recv(&mut c).await;
    assert_eq!(
        paired["features"],
        json!(["search", "sub_agents", "delete"]),
        "{paired}"
    );
    let token = paired["token"].as_str().unwrap().to_string();
    assert_eq!(recv(&mut c).await["type"], "snapshot");
    drop(c);
    let mut c = connect(&handle).await;
    send(
        &mut c,
        json!({"type": "hello", "id": "h", "protocol": 1, "device_id": "dev-1", "token": token}),
    )
    .await;
    assert_eq!(
        recv(&mut c).await["features"],
        json!(["search", "sub_agents", "delete"])
    );
    assert_eq!(recv(&mut c).await["type"], "snapshot");

    // Search: the host's results, whole.
    send(
        &mut c,
        json!({"type": "search", "id": "s", "query": "race", "limit": 20}),
    )
    .await;
    let found = recv(&mut c).await;
    assert_eq!(
        (
            found["type"].as_str(),
            found["re"].as_str(),
            found["query"].as_str()
        ),
        (Some("search_results"), Some("s"), Some("race")),
        "{found}"
    );
    assert_eq!(found["results"][0]["thread"]["id"], "t2");
    assert_eq!(
        found["results"][0].get("snippet"),
        None,
        "a title match has no excerpt"
    );
    assert_eq!(
        (
            &found["results"][1]["thread"]["parent_id"],
            &found["results"][1]["ranges"]
        ),
        (&json!("t1"), &json!([[14, 18]]))
    );

    // A sub-agent's row comes as `unlisted`.
    handle.push(HostEvent::Unlisted(ThreadSummary {
        parent_id: Some("t1".into()),
        ..thread("kid")
    }));
    let row = recv(&mut c).await;
    assert_eq!(
        (
            row["type"].as_str(),
            row["thread"]["id"].as_str(),
            row["thread"]["parent_id"].as_str()
        ),
        (Some("unlisted"), Some("kid"), Some("t1"))
    );

    // The thread menu: a delete is asked about first, then done.
    send(&mut c, json!({"type": "thread_action", "id": "d1", "thread_id": "t1", "action": {"kind": "delete"}})).await;
    let asked = recv(&mut c).await;
    assert_eq!(
        (asked["type"].as_str(), asked["code"].as_str()),
        (Some("error"), Some("conflict")),
        "{asked}"
    );
    assert!(
        asked["message"]
            .as_str()
            .unwrap()
            .contains("can't be undone")
    );
    send(&mut c, json!({"type": "thread_action", "id": "d2", "thread_id": "t1", "action": {"kind": "delete", "confirmed": true}})).await;
    assert_eq!(recv(&mut c).await["type"], "ack");
    send(&mut c, json!({"type": "thread_action", "id": "z", "thread_id": "t1", "action": {"kind": "snooze", "preset": "tomorrow"}})).await;
    assert_eq!(recv(&mut c).await["type"], "ack");
    let calls = host.calls();
    assert!(
        calls.contains(&"search race Some(20)".to_string()),
        "{calls:?}"
    );
    assert!(
        calls.contains(
            &"thread_action t1 Snooze { until: None, preset: Some(Tomorrow) }".to_string()
        ),
        "{calls:?}"
    );
}

#[tokio::test]
async fn welcome_lists_the_features_and_a_host_without_them_says_so() {
    let (handle, _host) =
        start_with(|c| c.features = feature::ALL.iter().map(|f| f.to_string()).collect()).await;
    let offer = handle.pairing_offer();
    let mut c = connect(&handle).await;
    send(&mut c, json!({"type": "pair", "id": "1", "protocol": 1, "code": offer.code, "device_id": "dev-f", "device_name": "Test Mac", "platform": "macos"})).await;
    let paired = recv(&mut c).await;
    // This link is plain: a sign-in on the phone isn't for it, and asked for is refused.
    let told: Vec<&str> = (feature::ALL.iter().copied())
        .filter(|f| *f != feature::PHONE_SIGN_IN)
        .collect();
    assert_eq!(paired["features"], json!(told), "{paired}");
    assert_eq!(recv(&mut c).await["type"], "snapshot");
    // The fake host does none of them: each is refused, as an older Mac would.
    for (i, req) in [
        json!({"type": "use_reset", "credit_id": "rc"}),
        json!({"type": "icon", "project_id": "p"}),
        json!({"type": "attachment", "thread_id": "t", "item_id": "i1", "index": 0}),
        json!({"type": "queue_action", "thread_id": "t", "index": 0, "text": "x", "action": {"kind": "remove"}}),
        json!({"type": "background_output", "thread_id": "t", "task_id": "b"}),
        json!({"type": "stop_background", "thread_id": "t", "task_id": "b"}),
        json!({"type": "note_asset", "note_id": "n", "path": "attachments/a.png", "max_px": 960}),
        json!({"type": "add_note_image", "note_id": "n", "data": "/9j/", "name": "Whiteboard"}),
        json!({"type": "machine_info"}),
        json!({"type": "clone_project", "url": "https://github.com/dokyit/trek.git", "folder": "~/trek", "name": "trek"}),
        json!({"type": "put_files", "project_id": "p", "files": [{"path": ".env", "bytes_b64": "S0VZPTE=", "mode": 384}]}),
        json!({"type": "side_chat", "thread_id": "t", "text": "What does retry() do?"}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut req = req;
        req["id"] = json!(format!("q{i}"));
        send(&mut c, req).await;
        let reply = recv(&mut c).await;
        assert_eq!((reply["type"].as_str(), reply["code"].as_str(), reply["re"].as_str()), (Some("error"), Some("bad_request"), Some(format!("q{i}").as_str())), "{reply}");
        assert!(reply["message"].as_str().unwrap().starts_with("This Mac can't"), "the server knows the type; the host doesn't do it: {reply}");
    }
    for step in [
        json!({"step": "begin", "ask": {"action": "sign_in", "name": "linear"}}),
        json!({"step": "finish", "attempt": 1, "answer": "code=c&state=s"}),
    ] {
        let mut req = step;
        (req["type"], req["id"]) = (json!("phone_sign_in"), json!("s"));
        send(&mut c, req).await;
        let reply = recv(&mut c).await;
        assert_eq!(
            reply["message"], "This link isn't encrypted. Pair again to sign in from here.",
            "{reply}"
        );
    }
}

/// What's between two computers isn't a phone's to ask for, whatever it says it is when it
/// connects again; what the phone apps do ask for still works.
#[tokio::test]
async fn a_phone_is_served_what_the_phone_apps_ask_for() {
    let mut config = ServerConfig::new(host_info());
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.features = feature::ALL.iter().map(|f| f.to_string()).collect();
    let (host, requests) = ChannelHost::new();
    let handle = RemoteServer::start(config, Arc::new(host)).await.unwrap();
    let asked = Arc::new(std::sync::Mutex::new(Vec::<&str>::new()));
    let heard = asked.clone();
    tokio::spawn(async move {
        while let Ok(req) = requests.recv().await {
            let what = match req {
                HostRequest::Snapshot { reply } => {
                    drop(reply.send(Ok(Snapshot::default())));
                    continue;
                }
                HostRequest::MachineInfo { reply } => {
                    drop(reply.send(Ok(MachineInfo {
                        name: "Studio".into(),
                        platform: "macos".into(),
                        trek_version: "0.4.84".into(),
                        home: "/Users/me".into(),
                    })));
                    "machine_info"
                }
                HostRequest::CloneProject { reply, .. } => {
                    drop(reply.send(Ok("p-new".into())));
                    "clone_project"
                }
                HostRequest::BotKinds { reply } => {
                    drop(reply.send(Ok(BotKinds::default())));
                    "bot_kinds"
                }
                HostRequest::BotHire { req, reply } => {
                    assert_eq!(req.gives, ["mail"]);
                    drop(reply.send(Err(HostError::bad_request("heard"))));
                    "bot_hire"
                }
                HostRequest::BotEdit { req, reply } => {
                    assert_eq!(req.routine.as_deref(), Some("Look again."));
                    drop(reply.send(Err(HostError::bad_request("heard"))));
                    "bot_edit"
                }
                HostRequest::SetSettings { change, reply } => {
                    assert_eq!(change.stay_reachable, Some(true));
                    drop(reply.send(Err(HostError::bad_request("heard"))));
                    "set_settings"
                }
                HostRequest::SetPrefs { req, reply } => {
                    assert_eq!(req.fast, Some(true));
                    drop(reply.send(Err(HostError::bad_request("heard"))));
                    "set_prefs"
                }
                HostRequest::AgentSignIn { reply, .. } => {
                    drop(reply.send(Err(HostError::bad_request("heard"))));
                    "agent_sign_in"
                }
                HostRequest::Answer { reply, .. } => {
                    drop(reply.send(Err(HostError::bad_request("heard"))));
                    "answer"
                }
                HostRequest::PutFiles { reply, .. } => {
                    drop(reply.send(Ok(())));
                    "put_files"
                }
                HostRequest::AgentThread { reply, .. } => {
                    drop(reply.send(Ok("t".into())));
                    "agent_thread"
                }
                _ => "something else",
            };
            heard.lock().unwrap().push(what);
        }
    });
    let from = json!({"thread": "a", "title": "", "computer": "Laptop"});
    let computers = [
        json!({"type": "put_files", "project_id": "p", "files": [{"path": "notes.txt", "bytes_b64": "aGk="}]}),
        // Not read at all: its body isn't one.
        json!({"type": "put_files", "files": "not a list"}),
        json!({"type": "agent_thread", "project_id": "p", "agent": "claude-code", "text": "x", "from": from}),
        json!({"type": "agent_send", "thread_id": "t", "text": "x", "from": from, "when": "now"}),
        json!({"type": "carry_ask", "project_id": "p", "commits": []}),
        json!({"type": "schedule", "do": "list"}),
    ];
    let phones = [
        json!({"type": "bot_hire", "role_key": "assistant", "name": "Quill", "gives": ["mail"], "picked": true, "people": "ana@example.com"}),
        json!({"type": "bot_edit", "bot_id": "b", "routine": "Look again.", "memory": {"kind": "add", "text": "Tea"}}),
        json!({"type": "set_settings", "stay_reachable": true}),
        json!({"type": "agent_sign_in", "agent": "claude-code"}),
        json!({"type": "set_prefs", "thread_id": "t", "fast": true}),
        json!({"type": "answer", "thread_id": "t", "request_id": "r", "response": {"kind": "questions", "answers": []}}),
    ];
    for platform in [Some("ios"), Some("android"), Some("web"), None] {
        let id = format!("phone-{}", platform.unwrap_or("old"));
        let (mut c, paired) = pair_as(&handle, &id, platform).await;
        let told =
            |hello: &Value, f: &str| hello["features"].as_array().unwrap().contains(&json!(f));
        for f in [feature::AGENT_THREADS, feature::CARRY, feature::SCHEDULES] {
            assert!(!told(&paired, f), "{f}: {paired}");
        }
        for f in [
            feature::MACHINES,
            feature::BOT_SETUP,
            feature::STAY_REACHABLE,
            feature::AGENT_SIGN_IN,
            feature::FAST,
        ] {
            assert!(told(&paired, f), "{f}: {paired}");
        }

        // The same device, now saying it's a computer.
        let token = paired["token"].as_str().unwrap();
        let mut again = connect(&handle).await;
        send(&mut again, json!({"type": "hello", "id": "h", "protocol": 1, "device_id": id, "token": token, "platform": "macos"})).await;
        let welcome = recv(&mut again).await;
        assert_eq!(welcome["type"], "welcome", "{welcome}");
        assert!(!told(&welcome, feature::CARRY), "{welcome}");
        // It hears why when it may be a computer: it paired without saying what it is.
        assert_eq!(told(&welcome, feature::PAIR_AGAIN), platform.is_none());
        assert_eq!(recv(&mut again).await["type"], "snapshot");
        closed(&mut c).await;

        for req in &computers {
            let mut req = req.clone();
            req["id"] = json!("q");
            send(&mut again, req).await;
            let reply = recv(&mut again).await;
            assert_eq!(
                (
                    reply["type"].as_str(),
                    reply["code"].as_str(),
                    reply["re"].as_str()
                ),
                (Some("error"), Some("bad_request"), Some("q")),
                "{reply}"
            );
            assert!(
                reply["message"]
                    .as_str()
                    .unwrap()
                    .starts_with("Only a computer"),
                "{reply}"
            );
        }
        assert_eq!(asked.lock().unwrap().as_slice(), [] as [&str; 0]);

        send(&mut again, json!({"type": "machine_info", "id": "m"})).await;
        let info = recv(&mut again).await;
        assert_eq!(
            (info["platform"].as_str(), info["home"].as_str()),
            (Some("macos"), Some("")),
            "{info}"
        );
        send(&mut again, json!({"type": "clone_project", "id": "c", "url": "https://github.com/dokyit/trek.git", "folder": "~/trek", "name": "trek"})).await;
        assert_eq!(recv(&mut again).await["project_id"], "p-new");
        assert_eq!(
            std::mem::take(&mut *asked.lock().unwrap()),
            ["machine_info", "clone_project"]
        );

        // Bots set up, the computer kept reachable, an agent signed in on it, Fast, and answers.
        send(&mut again, json!({"type": "bot_kinds", "id": "k"})).await;
        assert_eq!(recv(&mut again).await["type"], "bot_kinds");
        for req in &phones {
            let mut req = req.clone();
            req["id"] = json!("p");
            send(&mut again, req).await;
            let reply = recv(&mut again).await;
            // The host's own answer: it was read and asked of it.
            assert_eq!(
                (reply["re"].as_str(), reply["message"].as_str()),
                (Some("p"), Some("heard")),
                "{reply}"
            );
        }
        let sent: Vec<&str> = (phones.iter().map(|p| p["type"].as_str().unwrap())).collect();
        let heard = std::mem::take(&mut *asked.lock().unwrap());
        assert_eq!(heard, [&["bot_kinds"][..], &sent].concat());
    }

    // A computer is served all of it, and stays one.
    let (mut mac, paired) = pair_as(&handle, "laptop", Some("macos")).await;
    assert_eq!(
        paired["features"].as_array().unwrap().len(),
        feature::ALL.len() - 1,
        "{paired}"
    );
    send(&mut mac, computers[0].clone()).await;
    assert_eq!(recv(&mut mac).await["type"], "ack");
    send(&mut mac, json!({"type": "machine_info"})).await;
    assert_eq!(recv(&mut mac).await["home"], "/Users/me");
}

/// A phone on a USB cable reaches the Mac at a link-local IPv6 address on the cable's interface
/// (`fe80::…%en7`). Here, the loopback's own link-local address (`fe80::1%lo0`, on every Mac):
/// it's admitted, asked about and described with its scope (the interface) kept, and pairs.
///
/// On a thread of its own with 30 s to finish: it depends on the Mac's network, and a limit inside
/// its runtime wouldn't end a call that blocks.
#[cfg(target_os = "macos")]
#[test]
fn a_link_local_peer_keeps_its_interface_and_pairs() {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    let (done, finished) = channel();
    let test = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(link_local_peer_pairs());
        let _ = done.send(());
    });
    if finished.recv_timeout(Duration::from_secs(30)) == Err(RecvTimeoutError::Timeout) {
        panic!("a_link_local_peer_keeps_its_interface_and_pairs didn't finish in 30 s");
    }
    if let Err(failed) = test.join() {
        std::panic::resume_unwind(failed);
    }
}

#[cfg(target_os = "macos")]
async fn link_local_peer_pairs() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let described = Arc::new(Mutex::new(Vec::new()));
    let (handle, _) = start_with(|c| {
        c.bind = "[::]:0".parse().unwrap();
        let asked = asked.clone();
        let described = described.clone();
        c.admit = Some(
            Admission::new(move |peer, local| {
                asked.lock().unwrap().push((peer, local));
                true
            })
            .describing(move |peer, local| {
                described.lock().unwrap().push((peer, local));
                "link-local on lo0".into()
            }),
        );
    })
    .await;
    let port = handle.local_addr().port();
    let lo0 = {
        let name = std::ffi::CString::new("lo0").unwrap();
        // SAFETY: a NUL-terminated name.
        unsafe { libc_if_nametoindex(name.as_ptr()) }
    };
    assert_ne!(lo0, 0, "lo0 has an index");
    let to = std::net::SocketAddrV6::new("fe80::1".parse().unwrap(), port, 0, lo0);
    let tcp = TcpStream::connect(to).await.unwrap();
    let (mut c, _) =
        tokio_tungstenite::client_async("ws://trek.local/", MaybeTlsStream::Plain(tcp))
            .await
            .unwrap();
    let code = handle.pairing_offer().code;
    send(&mut c, json!({"type": "pair", "protocol": 1, "code": code, "device_id": "usb", "device_name": "x"})).await;
    let paired = recv(&mut c).await;
    assert_eq!(paired["type"], "paired", "{paired}");
    let (peer, local) = asked.lock().unwrap()[0];
    for addr in [peer, local] {
        let std::net::SocketAddr::V6(v6) = addr else {
            panic!("{addr} isn't IPv6");
        };
        assert_eq!(v6.ip().segments()[0], 0xfe80, "{addr}");
        assert_eq!(v6.scope_id(), lo0, "{addr} keeps its interface");
    }
    assert_eq!(described.lock().unwrap()[0], (peer, local));
    assert_eq!(handle.last_connection().unwrap().device_id, "usb");
    assert_eq!(network_of(peer.ip()), "link-local");
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    #[link_name = "if_nametoindex"]
    fn libc_if_nametoindex(name: *const std::ffi::c_char) -> u32;
}

#[tokio::test]
async fn the_iphone_app_is_updated_when_a_phone_asks() {
    let mut config = ServerConfig::new(host_info());
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.features = vec![feature::UPDATE_PHONE.into()];
    let (host, requests) = ChannelHost::new();
    let handle = RemoteServer::start(config, Arc::new(host)).await.unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok(req) = requests.recv().await {
            match req {
                HostRequest::Snapshot { reply } => drop(reply.send(Ok(Snapshot::default()))),
                HostRequest::UpdatePhone { req, reply } => {
                    seen.lock().unwrap().push(req.version);
                    drop(reply.send(Ok(())));
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    });
    let (mut a, _) = pair(&handle, "phone-a").await;
    let (mut b, _) = pair(&handle, "phone-b").await;
    send(
        &mut a,
        json!({"type": "update_phone", "id": "4", "version": "0.4.28"}),
    )
    .await;
    let ack = recv(&mut a).await;
    assert_eq!(
        (ack["type"].as_str(), ack["re"].as_str()),
        (Some("ack"), Some("4"))
    );
    assert_eq!(*asked.lock().unwrap(), vec![Some("0.4.28".to_string())]);

    // Every phone hears how it goes: the one that asked closes when the app is installed over it.
    handle.push(HostEvent::PhoneUpdate(PhoneUpdate {
        state: PhoneUpdateState::Building,
        version: Some("0.4.28".into()),
        message: None,
    }));
    let building = json!({"type": "phone_update", "state": "building", "version": "0.4.28"});
    assert_eq!(recv(&mut a).await, building);
    assert_eq!(recv(&mut b).await, building);
}

#[tokio::test]
async fn a_mac_that_cant_update_the_iphone_app_says_so() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    send(&mut c, json!({"type": "update_phone", "id": "9"})).await;
    let reply = recv(&mut c).await;
    assert_eq!(
        (
            reply["type"].as_str(),
            reply["re"].as_str(),
            reply["code"].as_str()
        ),
        (Some("error"), Some("9"), Some("bad_request"))
    );
    assert_eq!(reply["message"], "This Mac can't update the iPhone app");
}

#[tokio::test]
async fn a_thread_s_files_context_card_and_confirm_card_go_over_the_wire() {
    let mut config = ServerConfig::new(host_info());
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.features = vec![
        feature::MEDIA.into(),
        feature::CONTEXT_CARD.into(),
        feature::TURN_PREVIEW.into(),
    ];
    let (host, requests) = ChannelHost::new();
    let handle = RemoteServer::start(config, Arc::new(host)).await.unwrap();
    tokio::spawn(async move {
        while let Ok(req) = requests.recv().await {
            match req {
                HostRequest::Snapshot { reply } => drop(reply.send(Ok(Snapshot::default()))),
                HostRequest::Media { req, reply } if req.path == "/etc/hosts" => drop(reply.send(
                    Err(HostError::not_found("That file isn't part of this thread")),
                )),
                HostRequest::Media { req, reply } => drop(reply.send(Ok(Media {
                    thread_id: req.thread_id,
                    path: req.path,
                    mime: "video/mp4".into(),
                    offset: req.offset,
                    total: 3,
                    bytes_b64: "AAAA".into(),
                    width: None,
                    height: None,
                    cut: false,
                }))),
                HostRequest::ContextCard { thread_id, reply } => {
                    drop(reply.send(Ok(ContextCard {
                        thread_id,
                        used: 10,
                        window: 100,
                        reserved: 5,
                        parts: vec![],
                        compact: CompactState::Busy,
                    })))
                }
                HostRequest::TurnPreview { req, reply } => drop(reply.send(Ok(TurnPreview {
                    thread_id: req.thread_id,
                    item_id: req.item_id,
                    recap: true,
                    files: Some(vec![]),
                    unavailable: None,
                }))),
                other => panic!("unexpected {other:?}"),
            }
        }
    });
    let (mut c, _) = pair(&handle, "phone").await;
    send(
        &mut c,
        json!({"type": "media", "id": "1", "thread_id": "t", "path": "clip.mp4"}),
    )
    .await;
    let media = recv(&mut c).await;
    assert_eq!(
        (
            media["type"].as_str(),
            media["re"].as_str(),
            media["total"].as_u64()
        ),
        (Some("media"), Some("1"), Some(3))
    );
    send(
        &mut c,
        json!({"type": "media", "id": "2", "thread_id": "t", "path": "/etc/hosts"}),
    )
    .await;
    let refused = recv(&mut c).await;
    assert_eq!(
        (refused["type"].as_str(), refused["code"].as_str()),
        (Some("error"), Some("not_found"))
    );
    send(
        &mut c,
        json!({"type": "context_card", "id": "3", "thread_id": "t"}),
    )
    .await;
    let card = recv(&mut c).await;
    assert_eq!(
        (card["type"].as_str(), card["compact"].as_str()),
        (Some("context_card"), Some("busy"))
    );
    send(
        &mut c,
        json!({"type": "turn_preview", "id": "4", "thread_id": "t", "item_id": "i3", "action": "undo"}),
    )
    .await;
    let preview = recv(&mut c).await;
    assert_eq!(
        (preview["type"].as_str(), preview["recap"].as_bool()),
        (Some("turn_preview"), Some(true))
    );
    assert_eq!(preview["files"], json!([]));
}

#[tokio::test]
async fn a_mac_without_them_says_so() {
    let (handle, _) = start().await;
    let (mut c, _) = pair(&handle, "dev-1").await;
    for (id, msg) in [
        (
            "1",
            json!({"type": "media", "id": "1", "thread_id": "t", "path": "a.png"}),
        ),
        (
            "2",
            json!({"type": "context_card", "id": "2", "thread_id": "t"}),
        ),
        (
            "3",
            json!({"type": "turn_preview", "id": "3", "thread_id": "t", "item_id": "i1", "action": "rewind"}),
        ),
    ] {
        send(&mut c, msg).await;
        let reply = recv(&mut c).await;
        assert_eq!(
            (reply["re"].as_str(), reply["code"].as_str()),
            (Some(id), Some("bad_request"))
        );
    }
}
