//! The Rust client against a real server on 127.0.0.1, over TLS pinned to the server's
//! certificate, as one Trek talks to another.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use trek_remote::client::{
    Auth, Client, ClientError, ClientOptions, Event, Paired, State, StopReason,
};
use trek_remote::*;

/// A file sent with `upload_part`, put together: its bytes, name, sender and whether it's an image.
type Kept = (Vec<u8>, String, String, bool);

#[derive(Default)]
struct Host {
    calls: Mutex<Vec<String>>,
    /// Files sent with `upload_part`, put together, by upload id.
    uploads: Mutex<std::collections::HashMap<String, Kept>>,
    /// Who may be woken from here, by the device that introduced them.
    peers: Mutex<Vec<(String, String)>>,
    /// [`SLOW`] was called off.
    off: tokio::sync::Notify,
}

/// A move whose work takes until it's called off to pack.
const SLOW: &str = "5e2f8a10-7c3b-4d6e-8f90-1a2b3c4d5e6f";

impl Host {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

fn thread(id: &str) -> ThreadSummary {
    ThreadSummary {
        id: id.into(),
        title: format!("Thread {id}"),
        project: ProjectRef {
            id: "p1".into(),
            name: "trek".into(),
            hue: 212,
            monogram: "TR".into(),
            icon: None,
        },
        agent: AgentRef::new("claude-code", "Claude Code", Some("claude-code")),
        updated_at: 1,
        ..Default::default()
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

/// What a carried thread's work comes back as.
const PACKED: &[u8] = b"a bundle";

impl RemoteHost for Host {
    async fn snapshot(&self) -> HostResult<Snapshot> {
        Ok(Snapshot {
            threads: vec![thread("t1")],
            ..Default::default()
        })
    }
    async fn transcript(&self, thread_id: &str) -> HostResult<Transcript> {
        self.record(format!("transcript {thread_id}"));
        match thread_id {
            "t1" => Ok(Transcript {
                seq: 2,
                items: vec![item("a", 1, "one"), item("b", 2, "two")],
                ..Default::default()
            }),
            other => Err(HostError::not_found(format!("No thread {other}"))),
        }
    }
    async fn send(&self, _: SendRequest) -> HostResult<Option<Open>> {
        Ok(None)
    }
    async fn new_thread(&self, _: NewThreadRequest) -> HostResult<String> {
        Ok("t-new".into())
    }
    async fn answer(&self, _: AnswerRequest) -> HostResult<()> {
        Ok(())
    }
    async fn interrupt(&self, _: &str) -> HostResult<()> {
        Ok(())
    }
    async fn machine_info(&self) -> HostResult<MachineInfo> {
        Ok(MachineInfo {
            name: "Studio".into(),
            platform: "macos".into(),
            trek_version: "0.4.7".into(),
            home: "/Users/me".into(),
        })
    }
    async fn wake_info(&self) -> HostResult<WakeInfo> {
        Ok(WakeInfo {
            adapters: vec![WakeAdapter {
                mac: "a4:83:e7:00:11:22".into(),
                ip: [127, 0, 0, 1].into(),
                prefix: 8,
                wired: true,
            }],
            can: WakeCan::PluggedIn,
            turn_on: None,
        })
    }
    /// Meets each, as Trek's own host does.
    async fn wake_peers(&self, req: WakePeersRequest) -> HostResult<Vec<String>> {
        let here = [wake::Here {
            ip: [127, 0, 0, 1].into(),
            prefix: 8,
        }];
        let mut can = Vec::new();
        for peer in &req.peers {
            if let wake::Met::Adapters(_) = wake::meet(peer, &req.from, &here).await {
                can.push(peer.id.clone());
            }
        }
        *self.peers.lock().unwrap() = (can.iter())
            .map(|id| (req.from.clone(), id.clone()))
            .collect();
        Ok(can)
    }
    async fn wake(&self, req: WakeRequest) -> HostResult<()> {
        self.record(format!("wake {} for {}", req.host_id, req.from));
        match (self.peers.lock().unwrap()).contains(&(req.from, req.host_id)) {
            true => Ok(()),
            false => Err(HostError::not_found("Not introduced")),
        }
    }
    async fn carry_take(&self, req: CarryTake) -> HostResult<String> {
        self.record(format!("take {} from {}", req.move_id, req.from));
        Ok("t-carried".into())
    }
    async fn carry_back(&self, req: CarryMove) -> HostResult<CarryPack> {
        self.record(format!("back {} from {}", req.move_id, req.from));
        if req.move_id == SLOW {
            self.off.notified().await;
        }
        Ok(CarryPack {
            work: CarryWork {
                head: "a".repeat(40),
                files: "b".repeat(40),
                branch: None,
            },
            bundle: PACKED.len() as u64,
            transcript: 0,
            handover: String::new(),
            stays: vec![],
            branches: vec![],
            stashes: 0,
            queued: vec![],
            pictures: 0,
            keys: false,
            muse: false,
        })
    }
    async fn schedule(&self, req: ScheduleRequest) -> HostResult<ScheduleReply> {
        let ScheduleWhat::Back { move_id } = &req.what else {
            return Ok(ScheduleReply::List { schedules: vec![] });
        };
        self.record(format!("schedule {move_id} back from {}", req.from));
        Ok(ScheduleReply::Done)
    }
    /// Takes as long as `off` does.
    async fn carry_done(&self, req: CarryMove) -> HostResult<()> {
        self.record(format!("done {} from {}", req.move_id, req.from));
        self.off.notified().await;
        Ok(())
    }
    async fn carry_apart(&self, req: CarryMove) -> HostResult<()> {
        self.record(format!("apart {} from {}", req.move_id, req.from));
        Ok(())
    }
    async fn carry_stay(&self, req: CarryMove) -> HostResult<()> {
        self.record(format!("stay {} from {}", req.move_id, req.from));
        if req.move_id == SLOW {
            self.off.notify_one();
        }
        Ok(())
    }
    /// Two bytes at a time.
    async fn carry_piece(&self, req: CarryPiece) -> HostResult<CarryBytes> {
        use base64::Engine as _;
        let from = req.offset as usize;
        let piece = &PACKED[from..(from + 2).min(PACKED.len())];
        Ok(CarryBytes {
            offset: req.offset,
            data: base64::engine::general_purpose::STANDARD.encode(piece),
        })
    }
    async fn clone_project(
        &self,
        req: CloneProjectRequest,
        progress: CloneProgress,
    ) -> HostResult<String> {
        self.record(format!(
            "clone_project {} {} {}",
            req.url, req.folder, req.name
        ));
        progress.line("Cloning into 'trek'...");
        progress.line("Receiving objects: 100% (12/12), done.");
        if req.url.contains("missing") {
            return Err(HostError::clone_failed("fatal: repository not found"));
        }
        Ok("p-new".into())
    }
    async fn put_files(&self, project_id: &str, files: Vec<FileUpload>) -> HostResult<()> {
        for f in files {
            self.record(format!(
                "put_file {project_id} {} {} {:o}",
                f.path,
                String::from_utf8_lossy(&f.bytes),
                f.mode
            ));
        }
        Ok(())
    }
    /// Puts the pieces together in order, as Trek's own host does; a piece out of order is
    /// refused.
    async fn upload_part(&self, req: UploadPart) -> HostResult<UploadProgress> {
        let piece = req.decode().map_err(HostError::bad_request)?;
        self.record(format!("upload_part {} {}", piece.name, piece.offset));
        let mut uploads = self.uploads.lock().unwrap();
        let (bytes, ..) = uploads
            .entry(piece.upload_id.clone())
            .or_insert_with(|| (vec![], piece.name.clone(), piece.from.clone(), piece.image));
        if bytes.len() as u64 != piece.offset {
            return Err(HostError::bad_request("out of order"));
        }
        bytes.extend_from_slice(&piece.bytes);
        let received = bytes.len() as u64;
        let done = received == piece.total;
        Ok(UploadProgress {
            upload_id: piece.upload_id,
            received,
            total: piece.total,
            done,
            path: done.then(|| format!("/kept/{} {}", piece.from, piece.name)),
        })
    }
}

/// A server on 127.0.0.1 with its own certificate and its paired devices in `dir`.
struct Machine {
    handle: RemoteHandle,
    host: Arc<Host>,
    identity: TlsIdentity,
    dir: PathBuf,
}

async fn serve(bind: SocketAddr, identity: TlsIdentity, dir: PathBuf) -> Machine {
    let mut config = ServerConfig::new(HostInfo {
        id: "studio-id".into(),
        name: "Studio".into(),
        version: "0.4.7".into(),
    });
    config.bind = bind;
    config.tls = Some(identity.clone());
    config.devices_path = Some(dir.join("devices.json"));
    config.features = feature::ALL.iter().map(|f| f.to_string()).collect();
    let host = Arc::new(Host::default());
    let handle = RemoteServer::start(config, host.clone()).await.unwrap();
    Machine {
        handle,
        host,
        identity,
        dir,
    }
}

async fn machine() -> Machine {
    let dir = std::env::temp_dir().join(format!(
        "trek-remote-client-{}-{}",
        std::process::id(),
        rand_suffix()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    serve(
        "127.0.0.1:0".parse().unwrap(),
        TlsIdentity::generate("Studio").unwrap(),
        dir,
    )
    .await
}

/// Unique within the run (tests starting at once can read the same nanosecond): each server has
/// its own devices.json, as two sharing one forget each other's devices.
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

impl Machine {
    fn routes(&self) -> Vec<String> {
        vec![self.handle.local_addr().to_string()]
    }

    fn pair_auth(&self, device_id: &str) -> Auth {
        Auth::Pair {
            code: self.handle.pairing_offer().code,
            device_id: device_id.into(),
            device_name: "Machine A".into(),
        }
    }
}

fn quick() -> ClientOptions {
    ClientOptions {
        backoff_first: Duration::from_millis(50),
        backoff_max: Duration::from_millis(200),
        ..ClientOptions::default()
    }
}

/// The next event that `pick` takes, skipping others; panics after 15 s (a hang, not a slow
/// machine: a full test run in parallel kept a 5 s wait from seeing a probe's 500 ms).
async fn next<T>(
    events: &mut mpsc::UnboundedReceiver<Event>,
    mut pick: impl FnMut(Event) -> Option<T>,
) -> T {
    let wait = async {
        loop {
            let event = events.recv().await.expect("the client's events ended");
            if let Some(found) = pick(event) {
                return found;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(15), wait)
        .await
        .expect("timed out waiting for an event")
}

async fn connected(events: &mut mpsc::UnboundedReceiver<Event>) -> (Paired, bool) {
    next(events, |e| match e {
        Event::Connected {
            paired,
            newly_paired,
            ..
        } => Some((paired, newly_paired)),
        _ => None,
    })
    .await
}

async fn state(state: &mut watch::Receiver<State>, want: impl Fn(&State) -> bool) -> State {
    tokio::time::timeout(Duration::from_secs(5), state.wait_for(|s| want(s)))
        .await
        .expect("timed out waiting for a state")
        .expect("the client is gone")
        .clone()
}

/// Pair a client; returns it, its events and what it kept.
async fn paired_client(
    m: &Machine,
    device_id: &str,
) -> (Client, mpsc::UnboundedReceiver<Event>, Paired) {
    let client = Client::connect_with(
        m.routes(),
        &m.identity.fingerprint,
        m.pair_auth(device_id),
        quick(),
    )
    .unwrap();
    let mut events = client.events().unwrap();
    let (paired, newly) = connected(&mut events).await;
    assert!(newly);
    (client, events, paired)
}

#[tokio::test]
async fn pairs_then_says_hello_with_what_it_kept() {
    let m = machine().await;
    let client = Client::connect_with(
        m.routes(),
        &m.identity.fingerprint,
        m.pair_auth("machine-a"),
        quick(),
    )
    .unwrap();
    let mut events = client.events().unwrap();
    assert!(client.events().is_none(), "one receiver");
    let (paired, newly) = connected(&mut events).await;
    assert!(newly);
    assert_eq!(
        (
            paired.device_id.as_str(),
            paired.fingerprint.as_str(),
            paired.host.name.as_str()
        ),
        ("machine-a", m.identity.fingerprint.as_str(), "Studio")
    );
    assert_eq!(paired.token.len(), 43, "32 random bytes, base64url");
    assert_eq!(paired.routes, m.routes());
    assert!(paired.serves(feature::MACHINES));
    let snapshot = next(&mut events, |e| match e {
        Event::Message(ServerMessage::Snapshot(s)) => Some(s),
        _ => None,
    })
    .await;
    assert_eq!(snapshot.threads[0].id, "t1");
    assert_eq!(*client.state().borrow(), State::Connected);
    client.close();
    assert_eq!(
        state(&mut client.state(), |s| matches!(s, State::Stopped(_))).await,
        State::Stopped(StopReason::Closed)
    );
    assert!(matches!(
        client.machine_info().await,
        Err(ClientError::Stopped(StopReason::Closed))
    ));

    // What it kept takes it back in, with `hello`.
    let again = Client::resume(&paired).unwrap();
    let mut events = again.events().unwrap();
    let (kept, newly) = connected(&mut events).await;
    assert!(!newly);
    assert_eq!(kept, paired, "same token, same routes");
    assert!(
        m.handle
            .devices()
            .iter()
            .any(|d| d.device_id == "machine-a" && d.name == "Machine A")
    );
}

#[tokio::test]
async fn a_request_gets_its_typed_reply() {
    let m = machine().await;
    let (client, _events, _) = paired_client(&m, "machine-a").await;
    let info = client.machine_info().await.unwrap();
    assert_eq!(
        info,
        MachineInfo {
            name: "Studio".into(),
            platform: "macos".into(),
            trek_version: "0.4.7".into(),
            home: "/Users/me".into()
        }
    );
    // The machine's `error`, as such.
    let err = client.request(ClientMessage::Usage).await.unwrap_err();
    assert!(
        matches!(err, ClientError::Server { code: ErrorCode::BadRequest, ref message } if message.starts_with("This Mac can't")),
        "{err:?}"
    );
    // Several at once each get their own.
    let (a, b) = tokio::join!(client.machine_info(), client.request(ClientMessage::Ping));
    assert_eq!(a.unwrap().name, "Studio");
    assert_eq!(b.unwrap(), ServerMessage::Pong);
}

/// A file goes up in pieces of at most `MAX_UPLOAD_PART`, in order, and comes out whole on the
/// machine; the reply names where it was kept. An empty file is one empty piece, and one over
/// `MAX_UPLOAD` isn't read at all.
#[tokio::test]
async fn a_file_goes_up_in_pieces_and_comes_out_whole() {
    let m = machine().await;
    let (client, _events, _) = paired_client(&m, "machine-a").await;
    let dir = m.dir.join("files");
    std::fs::create_dir_all(&dir).unwrap();
    // Two whole pieces and a bit: three `upload_part`s.
    let bytes: Vec<u8> = (0..(2 * MAX_UPLOAD_PART as usize + 12_345))
        .map(|i| (i * 31 % 251) as u8)
        .collect();
    let path = dir.join("clip.mov");
    std::fs::write(&path, &bytes).unwrap();
    let mut heard = vec![];
    let up = client
        .upload_file(&path, "W-Desk", false, |done, total| {
            heard.push((done, total))
        })
        .await
        .unwrap();
    assert!(valid_upload_id(&up.upload_id));
    assert_eq!(up.path, "/kept/W-Desk clip.mov");
    let total = bytes.len() as u64;
    assert_eq!(
        heard,
        [
            (MAX_UPLOAD_PART, total),
            (2 * MAX_UPLOAD_PART, total),
            (total, total)
        ]
    );
    let pieces: Vec<String> = m
        .host
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("upload_part"))
        .collect();
    assert_eq!(
        pieces,
        [
            "upload_part clip.mov 0".to_string(),
            format!("upload_part clip.mov {MAX_UPLOAD_PART}"),
            format!("upload_part clip.mov {}", 2 * MAX_UPLOAD_PART),
        ]
    );
    {
        let uploads = m.host.uploads.lock().unwrap();
        let (kept, name, from, image) = &uploads[&up.upload_id];
        assert!(kept == &bytes, "the bytes came out as they went in");
        assert_eq!(
            (name.as_str(), from.as_str(), *image),
            ("clip.mov", "W-Desk", false)
        );
    }

    // A picture says so; an empty file is one empty piece.
    let png = dir.join("shot.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\nrest").unwrap();
    let up = client
        .upload_file(&png, "W-Desk", true, |_, _| {})
        .await
        .unwrap();
    assert!(m.host.uploads.lock().unwrap()[&up.upload_id].3);
    let empty = dir.join("empty.txt");
    std::fs::write(&empty, b"").unwrap();
    let up = client
        .upload_file(&empty, "W-Desk", false, |_, _| {})
        .await
        .unwrap();
    assert!(m.host.uploads.lock().unwrap()[&up.upload_id].0.is_empty());

    // A file that isn't there is said to be unreadable, before anything is sent.
    let gone = client
        .upload_file(&dir.join("gone.mov"), "W-Desk", false, |_, _| {})
        .await
        .unwrap_err();
    assert!(
        matches!(gone, ClientError::Invalid(ref why) if why.contains("couldn't be read")),
        "{gone:?}"
    );
}

#[tokio::test]
async fn pushes_arrive_after_subscribe() {
    let m = machine().await;
    let (client, mut events, _) = paired_client(&m, "machine-a").await;
    let reply = client
        .request(ClientMessage::Subscribe {
            thread_id: "t1".into(),
            after_seq: None,
            limit: None,
        })
        .await
        .unwrap();
    let ServerMessage::Transcript {
        thread_id,
        seq,
        items,
        reset,
        ..
    } = reply
    else {
        panic!("{reply:?}")
    };
    assert_eq!(
        (thread_id.as_str(), seq, items.len(), reset),
        ("t1", 2, 2, true)
    );

    // An item of a thread it doesn't have open doesn't come; one of t1 does, and a row change.
    m.handle.push(HostEvent::Item {
        thread_id: "t9".into(),
        item: item("x", 1, "elsewhere"),
    });
    m.handle.push(HostEvent::Item {
        thread_id: "t1".into(),
        item: item("c", 3, "three"),
    });
    m.handle.push(HostEvent::Thread(ThreadSummary {
        title: "Renamed".into(),
        ..thread("t1")
    }));
    let (thread_id, got) = next(&mut events, |e| match e {
        Event::Message(ServerMessage::Item { thread_id, item }) => Some((thread_id, item)),
        _ => None,
    })
    .await;
    assert_eq!((thread_id.as_str(), got.id.as_str()), ("t1", "c"));
    let row = next(&mut events, |e| match e {
        Event::Message(ServerMessage::Thread { thread }) => Some(thread),
        _ => None,
    })
    .await;
    assert_eq!(row.title, "Renamed");
}

/// A thread opened with `subscribe` has its transcript among the events, ahead of every item the
/// machine sends after it: one reader takes them in the order the machine sent them. (Handed back
/// to the caller, as `request` hands a reply back, the transcript went another way than the items,
/// and an app that read it after an item put the older transcript over the newer item.)
#[tokio::test]
async fn a_thread_opened_has_its_transcript_among_the_events_ahead_of_what_follows() {
    let m = machine().await;
    let (client, mut events, _) = paired_client(&m, "machine-a").await;
    client.subscribe("t1", None).await.unwrap();
    m.handle.push(HostEvent::Item {
        thread_id: "t1".into(),
        item: item("c", 3, "three"),
    });
    // It's there by the time `subscribe` returns: nothing more needs to come in for it.
    let mut order = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Message(ServerMessage::Transcript {
            thread_id,
            seq,
            items,
            reset,
            ..
        }) = event
        {
            assert_eq!(
                (thread_id.as_str(), seq, items.len(), reset),
                ("t1", 2, 2, true)
            );
            order.push("transcript".to_string());
        }
    }
    assert_eq!(order, ["transcript"]);
    let got = next(&mut events, |e| match e {
        Event::Message(ServerMessage::Transcript { .. }) => panic!("the transcript twice"),
        Event::Message(ServerMessage::Item { item, .. }) => Some(item),
        _ => None,
    })
    .await;
    assert_eq!(got.id, "c");

    // One the machine refuses: the caller hears why, nothing comes among the events, and it
    // isn't a thread to subscribe to again.
    let refused = client.subscribe("nope", None).await;
    assert!(
        matches!(
            &refused,
            Err(ClientError::Server {
                code: ErrorCode::NotFound,
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(client.machine_info().await.unwrap().name, "Studio");
    while let Ok(event) = events.try_recv() {
        assert!(
            !matches!(
                event,
                Event::Message(ServerMessage::Transcript { .. } | ServerMessage::Error { .. })
            ),
            "{event:?}"
        );
    }
}

/// A fixed address in front of a server that may go away and come back elsewhere (`None`: nothing
/// answers): the machine's route, as the client sees it, without its port given up meanwhile for
/// anything else on this computer to take.
async fn front(target: Arc<Mutex<Option<SocketAddr>>>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut inbound, _)) = listener.accept().await {
            let Some(to) = *target.lock().unwrap() else {
                continue;
            };
            tokio::spawn(async move {
                if let Ok(mut outbound) = tokio::net::TcpStream::connect(to).await {
                    let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                }
            });
        }
    });
    addr
}

#[tokio::test]
async fn reconnects_after_the_server_drops_and_subscribes_again_after_welcome() {
    let m = machine().await;
    let target = Arc::new(Mutex::new(Some(m.handle.local_addr())));
    let route = front(target.clone()).await.to_string();
    let client = Client::connect_with(
        vec![route],
        &m.identity.fingerprint,
        m.pair_auth("machine-a"),
        quick(),
    )
    .unwrap();
    let mut events = client.events().unwrap();
    let (paired, _) = connected(&mut events).await;
    // Opened as the app opens a thread (its first transcript is among the events passed over
    // on the way to the item below).
    client.subscribe("t1", None).await.unwrap();
    m.handle.push(HostEvent::Item {
        thread_id: "t1".into(),
        item: item("c", 3, "three"),
    });
    next(&mut events, |e| {
        matches!(e, Event::Message(ServerMessage::Item { .. })).then_some(())
    })
    .await;

    // The machine goes away (Trek quits), and comes back.
    *target.lock().unwrap() = None;
    m.handle.shutdown();
    let reason = next(&mut events, |e| match e {
        Event::Disconnected { reason } => Some(reason),
        _ => None,
    })
    .await;
    assert!(!reason.is_empty());
    let mut states = client.state();
    state(&mut states, |s| *s == State::Connecting).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let back = serve(
        "127.0.0.1:0".parse().unwrap(),
        m.identity.clone(),
        m.dir.clone(),
    )
    .await;
    *target.lock().unwrap() = Some(back.handle.local_addr());

    // `welcome` first, then the thread it had open, asked for from where it was (seq 3).
    let mut order = Vec::new();
    let transcript = next(&mut events, |e| match e {
        Event::Connected {
            paired: p,
            newly_paired,
            ..
        } => {
            assert!(!newly_paired);
            assert_eq!(p.token, paired.token);
            order.push("connected");
            None
        }
        Event::Message(ServerMessage::Snapshot(_)) => {
            order.push("snapshot");
            None
        }
        Event::Message(t @ ServerMessage::Transcript { .. }) => Some(t),
        _ => None,
    })
    .await;
    assert_eq!(order.first(), Some(&"connected"), "{order:?}");
    let ServerMessage::Transcript {
        thread_id,
        reset,
        seq,
        ..
    } = transcript
    else {
        unreachable!()
    };
    assert_eq!((thread_id.as_str(), seq), ("t1", 2));
    assert!(
        reset,
        "seq 3 is past what the new host has (2): it sends it whole"
    );
    assert_eq!(
        *client.state().borrow(),
        State::Connected,
        "never refused for subscribing before hello"
    );
    assert!(back.host.calls().contains(&"transcript t1".to_string()));

    // And the subscription is live there.
    back.handle.push(HostEvent::Item {
        thread_id: "t1".into(),
        item: item("d", 3, "again"),
    });
    let got = next(&mut events, |e| match e {
        Event::Message(ServerMessage::Item { item, .. }) => Some(item),
        _ => None,
    })
    .await;
    assert_eq!(got.id, "d");
    // Requests work on the new connection.
    assert_eq!(client.machine_info().await.unwrap().name, "Studio");
}

/// Unpaired while the phone server is off (Settings › Phone & Machines with "Let your phone
/// connect" off): nothing can tell the device then, so its token goes from the devices file, and
/// the server started again on that file turns it away. Another device paired the same way still
/// gets in.
#[tokio::test]
async fn a_device_unpaired_while_the_server_was_off_is_turned_away_when_it_comes_back() {
    let m = machine().await;
    let (lost, _events, lost_paired) = paired_client(&m, "lost-phone").await;
    let (kept, _kept_events, kept_paired) = paired_client(&m, "other-phone").await;
    lost.close();
    kept.close();
    m.handle.shutdown();
    tokio::time::sleep(Duration::from_millis(200)).await;

    let file = m.dir.join("devices.json");
    assert!(DeviceRegistry::revoke_saved(&file, "lost-phone").unwrap());
    assert!(
        !DeviceRegistry::revoke_saved(&file, "lost-phone").unwrap(),
        "already gone"
    );
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(!saved.contains("lost-phone") && saved.contains("other-phone"));

    let back = serve(
        "127.0.0.1:0".parse().unwrap(),
        m.identity.clone(),
        m.dir.clone(),
    )
    .await;
    let lost_again = Paired {
        routes: back.routes(),
        ..lost_paired
    };
    let refused = Client::resume(&lost_again).unwrap();
    let stopped = state(&mut refused.state(), |s| matches!(s, State::Stopped(_))).await;
    assert!(
        matches!(stopped, State::Stopped(StopReason::Unauthorized(_))),
        "{stopped:?}"
    );
    assert!(
        !back
            .handle
            .devices()
            .iter()
            .any(|d| d.device_id == "lost-phone")
    );

    let kept_again = Paired {
        routes: back.routes(),
        ..kept_paired
    };
    let welcome = Client::resume(&kept_again).unwrap();
    let mut events = welcome.events().unwrap();
    let (_, newly) = connected(&mut events).await;
    assert!(!newly, "its own token, as before");
}

#[tokio::test]
async fn stops_on_unauthorized_and_on_another_certificate() {
    let m = machine().await;
    let (client, _events, paired) = paired_client(&m, "machine-a").await;
    // Revoked on the machine: the live connection is told, and the client stops for good.
    assert!(m.handle.revoke("machine-a"));
    let stopped = state(&mut client.state(), |s| matches!(s, State::Stopped(_))).await;
    assert!(
        matches!(stopped, State::Stopped(StopReason::Unauthorized(_))),
        "{stopped:?}"
    );

    // A token it doesn't know.
    let refused =
        Client::connect_with(m.routes(), &paired.fingerprint, paired.auth(), quick()).unwrap();
    let stopped = state(&mut refused.state(), |s| matches!(s, State::Stopped(_))).await;
    assert!(
        matches!(stopped, State::Stopped(StopReason::Unauthorized(_))),
        "{stopped:?}"
    );
    assert!(matches!(
        refused.request(ClientMessage::Ping).await,
        Err(ClientError::Stopped(StopReason::Unauthorized(_)))
    ));

    // A code it didn't show.
    let wrong = Auth::Pair {
        code: "ZZZZ-ZZZZ".into(),
        device_id: "machine-b".into(),
        device_name: "B".into(),
    };
    let refused =
        Client::connect_with(m.routes(), &m.identity.fingerprint, wrong, quick()).unwrap();
    let stopped = state(&mut refused.state(), |s| matches!(s, State::Stopped(_))).await;
    assert!(
        matches!(stopped, State::Stopped(StopReason::PairingFailed(_))),
        "{stopped:?}"
    );

    // Another certificate: nothing is sent, and it stops.
    let other = TlsIdentity::generate("Impostor").unwrap();
    let pinned = Client::connect_with(
        m.routes(),
        &other.fingerprint,
        m.pair_auth("machine-c"),
        quick(),
    )
    .unwrap();
    let stopped = state(&mut pinned.state(), |s| matches!(s, State::Stopped(_))).await;
    assert_eq!(
        stopped,
        State::Stopped(StopReason::FingerprintMismatch {
            expected: other.fingerprint.clone(),
            seen: m.identity.fingerprint.clone()
        })
    );
    assert!(
        !m.handle
            .devices()
            .iter()
            .any(|d| d.device_id == "machine-c"),
        "the code never left"
    );
}

#[tokio::test]
async fn the_first_route_that_answers_wins() {
    let m = machine().await;
    // Nothing listens on the first one.
    let dead = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string();
    let routes = vec![dead.clone(), m.handle.local_addr().to_string()];
    let client = Client::connect_with(
        routes,
        &m.identity.fingerprint,
        m.pair_auth("machine-a"),
        quick(),
    )
    .unwrap();
    let mut events = client.events().unwrap();
    let route = next(&mut events, |e| match e {
        Event::Connected { route, .. } => Some(route),
        _ => None,
    })
    .await;
    assert_eq!(route, m.handle.local_addr().to_string());
}

#[tokio::test]
async fn it_says_what_it_runs_on_and_a_stand_in_phone_says_ios() {
    let m = machine().await;
    let platform = |id: &str| {
        m.handle
            .devices()
            .into_iter()
            .find(|d| d.device_id == id)
            .and_then(|d| d.platform)
    };
    // As itself: this computer's OS, so the machine lists it as a machine.
    let machine = Client::connect_with(
        m.routes(),
        &m.identity.fingerprint,
        m.pair_auth("pc"),
        quick(),
    )
    .unwrap();
    connected(&mut machine.events().unwrap()).await;
    assert_eq!(platform("pc").as_deref(), Some(std::env::consts::OS));
    // As the iPhone app does: a phone, in the machine's list and sidebar.
    let phone = Client::connect_with(
        m.routes(),
        &m.identity.fingerprint,
        m.pair_auth("stand-in"),
        ClientOptions {
            platform: Some("ios".into()),
            ..quick()
        },
    )
    .unwrap();
    connected(&mut phone.events().unwrap()).await;
    assert_eq!(platform("stand-in").as_deref(), Some("ios"));
}

#[tokio::test]
async fn put_files_refuses_paths_outside_the_project() {
    let m = machine().await;
    let (client, _events, _) = paired_client(&m, "machine-a").await;
    for path in ["../x", "a/../../x", "/etc/passwd", ".git/config"] {
        let req = PutFilesRequest {
            project_id: "p1".into(),
            files: vec![PutFile::new(path, b"x", None)],
        };
        let err = client
            .request(ClientMessage::PutFiles(req))
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                ClientError::Server {
                    code: ErrorCode::BadRequest,
                    ..
                }
            ),
            "{path}: {err:?}"
        );
    }
    assert!(
        m.host.calls().is_empty(),
        "none reached the host: {:?}",
        m.host.calls()
    );

    let files = vec![
        FileUpload {
            path: ".env".into(),
            bytes: b"KEY=1".to_vec(),
            mode: 0o600,
        },
        FileUpload {
            path: "config/local.toml".into(),
            bytes: b"a = 1".to_vec(),
            mode: 0o644,
        },
    ];
    client.put_files("p1", &files).await.unwrap();
    assert_eq!(
        m.host.calls(),
        [
            "put_file p1 .env KEY=1 600",
            "put_file p1 config/local.toml a = 1 644"
        ]
    );
}

#[tokio::test]
async fn clone_project_reaches_the_host() {
    let m = machine().await;
    let (client, mut events, _) = paired_client(&m, "machine-a").await;
    let req = CloneProjectRequest {
        url: "git@github.com:dokyit/trek.git".into(),
        folder: "~/trek".into(),
        name: "trek".into(),
    };
    assert_eq!(client.clone_project(req).await.unwrap(), "p-new");
    assert_eq!(
        m.host.calls(),
        ["clone_project git@github.com:dokyit/trek.git ~/trek trek"]
    );
    // Git's output came first.
    let mut lines = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Message(ServerMessage::CloneProgress { folder, line }) = event {
            assert_eq!(folder, "~/trek");
            lines.push(line);
        }
    }
    assert_eq!(
        lines,
        [
            "Cloning into 'trek'...",
            "Receiving objects: 100% (12/12), done."
        ]
    );

    let failing = CloneProjectRequest {
        url: "https://github.com/dokyit/missing.git".into(),
        folder: "~/missing".into(),
        name: "missing".into(),
    };
    let err = client.clone_project(failing).await.unwrap_err();
    assert_eq!(
        err,
        ClientError::Server {
            code: ErrorCode::CloneFailed,
            message: "fatal: repository not found".into()
        }
    );

    // What git could take for an option, or a command, never reaches it.
    let sneaky = CloneProjectRequest {
        url: "ext::sh -c touch% /tmp/pwned".into(),
        folder: "~/x".into(),
        name: "x".into(),
    };
    let err = client.clone_project(sneaky).await.unwrap_err();
    assert!(
        matches!(
            err,
            ClientError::Server {
                code: ErrorCode::BadRequest,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(m.host.calls().len(), 2);
}

#[tokio::test]
async fn messages_over_the_limit_are_not_sent() {
    let m = machine().await;
    let (client, _events, _) = paired_client(&m, "machine-a").await;
    let huge = SendRequest {
        thread_id: "t1".into(),
        text: "x".repeat(client::MAX_OUTBOUND),
        mode: None,
        images: vec![],
        consult: None,
        files: vec![],
        shows_steers: false,
    };
    assert!(matches!(
        client.request(ClientMessage::Send(huge)).await,
        Err(ClientError::TooLarge(_))
    ));
    assert_eq!(
        client.machine_info().await.unwrap().name,
        "Studio",
        "the connection is still up"
    );
}

/// A route that takes the connection and then says nothing (TLS never answers): a machine's old
/// address on a network this computer has left, as the client meets it.
async fn silent_route() -> (tokio::net::TcpListener, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let route = listener.local_addr().unwrap().to_string();
    (listener, route)
}

#[tokio::test]
async fn a_route_that_never_answers_doesnt_hold_up_the_next() {
    let m = machine().await;
    let (_held, silent) = silent_route().await;
    // The silent route is given four times as long as `next` waits: were the machine's dialled only
    // after it, no event would come in time. How long the machine's own takes (TLS, pairing) is
    // up to how busy this computer is, so only `next`'s limit for a hang applies to it.
    let options = ClientOptions {
        connect_timeout: Duration::from_secs(60),
        ..quick()
    };
    assert!(
        options.stagger < Duration::from_secs(1),
        "dialled close behind the silent one: {:?}",
        options.stagger
    );
    let client = Client::connect_with(
        vec![silent.clone(), m.handle.local_addr().to_string()],
        &m.identity.fingerprint,
        m.pair_auth("machine-a"),
        options,
    )
    .unwrap();
    let mut events = client.events().unwrap();
    let route = next(&mut events, |e| match e {
        Event::Connected { route, .. } => Some(route),
        _ => None,
    })
    .await;
    assert_eq!(route, m.handle.local_addr().to_string());
}

#[tokio::test]
async fn a_network_change_dials_at_once_instead_of_waiting_out_the_backoff() {
    let m = machine().await;
    let target = Arc::new(Mutex::new(Some(m.handle.local_addr())));
    let route = front(target.clone()).await.to_string();
    let slow = ClientOptions {
        backoff_first: Duration::from_secs(60),
        backoff_max: Duration::from_secs(60),
        ..ClientOptions::default()
    };
    let client = Client::connect_with(
        vec![route],
        &m.identity.fingerprint,
        m.pair_auth("machine-a"),
        slow,
    )
    .unwrap();
    let mut events = client.events().unwrap();
    connected(&mut events).await;

    // The machine goes away; the client waits a minute before dialling again.
    *target.lock().unwrap() = None;
    m.handle.shutdown();
    next(&mut events, |e| {
        matches!(e, Event::Disconnected { .. }).then_some(())
    })
    .await;
    let back = serve(
        "127.0.0.1:0".parse().unwrap(),
        m.identity.clone(),
        m.dir.clone(),
    )
    .await;
    *target.lock().unwrap() = Some(back.handle.local_addr());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let now = client.state().borrow().clone();
    assert_eq!(now, State::Connecting, "still waiting");

    // This computer joined another network: it dials now.
    client.network_changed();
    let (_, newly) = connected(&mut events).await;
    assert!(!newly);
}

#[tokio::test]
async fn a_connection_lost_with_the_old_network_is_noticed_at_once() {
    let m = machine().await;
    // A route that forwards, then goes quiet without closing (Wi-Fi gone under it).
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let route = listener.local_addr().unwrap().to_string();
    let to = m.handle.local_addr();
    let quiet = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let q = quiet.clone();
    tokio::spawn(async move {
        while let Ok((inbound, _)) = listener.accept().await {
            let q = q.clone();
            tokio::spawn(async move {
                let outbound = tokio::net::TcpStream::connect(to).await.unwrap();
                let (mut ir, mut iw) = inbound.into_split();
                let (mut or, mut ow) = outbound.into_split();
                let q1 = q.clone();
                let up = async move {
                    let mut buf = [0u8; 8192];
                    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
                    while let Ok(n) = ir.read(&mut buf).await {
                        if n == 0 {
                            break;
                        }
                        if !q1.load(std::sync::atomic::Ordering::SeqCst) {
                            let _ = ow.write_all(&buf[..n]).await;
                        }
                    }
                };
                let down = async move {
                    let mut buf = [0u8; 8192];
                    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
                    while let Ok(n) = or.read(&mut buf).await {
                        if n == 0 {
                            break;
                        }
                        if !q.load(std::sync::atomic::Ordering::SeqCst) {
                            let _ = iw.write_all(&buf[..n]).await;
                        }
                    }
                };
                tokio::join!(up, down);
            });
        }
    });
    let options = ClientOptions {
        probe: Duration::from_millis(500),
        ..quick()
    };
    let client = Client::connect_with(
        vec![route],
        &m.identity.fingerprint,
        m.pair_auth("machine-a"),
        options,
    )
    .unwrap();
    let mut events = client.events().unwrap();
    connected(&mut events).await;
    quiet.store(true, std::sync::atomic::Ordering::SeqCst);
    client.network_changed();
    let reason = next(&mut events, |e| match e {
        Event::Disconnected { reason } => Some(reason),
        _ => None,
    })
    .await;
    assert!(reason.contains("network changed"), "{reason}");
}

#[tokio::test]
async fn a_suggested_route_is_dialled_and_kept_once_it_answers_as_the_machine() {
    let m = machine().await;
    let (_m, paired) = {
        let (client, _events, paired) = paired_client(&m, "machine-a").await;
        client.close();
        (client, paired)
    };
    // Only an address it had on another network (nothing answers there now)...
    let dead = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string();
    let mut away = paired.clone();
    away.routes = vec![dead.clone()];
    let client =
        Client::connect_with(away.routes.clone(), &away.fingerprint, away.auth(), quick()).unwrap();
    let mut events = client.events().unwrap();

    // ...and a guess that is another Trek: another certificate there doesn't stop it.
    let impostor = machine().await;
    client.also_try(vec![impostor.handle.local_addr().to_string()]);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(*client.state().borrow(), State::Connecting);

    // The right guess (its tailnet address, say) answers with the pinned certificate.
    let real = m.handle.local_addr().to_string();
    client.also_try(vec![real.clone()]);
    client.network_changed();
    let (kept, newly) = connected(&mut events).await;
    assert!(!newly);
    assert_eq!(kept.routes.first(), Some(&real), "{:?}", kept.routes);
    assert!(
        kept.routes.contains(&dead),
        "the address it had is kept too: {:?}",
        kept.routes
    );
}

/// What `a` (paired with `b`) tells another computer about `b`.
fn introduces(b: &Machine, a: &Paired) -> WakePeer {
    WakePeer {
        id: "studio-id".into(),
        name: "Studio".into(),
        fingerprint: b.identity.fingerprint.clone(),
        routes: b.routes(),
        ticket: a.wake_ticket(),
        asleep: false,
    }
}

#[tokio::test]
async fn a_computer_learns_from_another_how_to_wake_it_only_when_one_it_paired_vouches() {
    let (b, c) = (machine().await, machine().await);
    let (to_b, _events_b, with_b) = paired_client(&b, "machine-a").await;
    let (to_c, _events_c, _) = paired_client(&c, "machine-a").await;
    let info = to_b.wake_info().await.unwrap();
    assert_eq!(info.adapters[0].mac, "a4:83:e7:00:11:22");
    assert_eq!(info.can, WakeCan::PluggedIn);

    // B isn't paired with C, and says how to wake it as A vouches for C.
    let studio = introduces(&b, &with_b);
    assert_eq!(
        to_c.wake_peers(vec![studio.clone()]).await.unwrap(),
        ["studio-id"]
    );
    to_c.wake("studio-id").await.unwrap();
    assert_eq!(
        c.host.calls().last().unwrap(),
        "wake studio-id for machine-a",
        "who asks is the server's word"
    );

    // Another device of C's didn't introduce it.
    let (other, _events, _) = paired_client(&c, "machine-d").await;
    assert!(other.wake("studio-id").await.is_err());

    // A wrong ticket, another certificate, another computer's id, or a route off its networks.
    let wrong = [
        WakePeer {
            ticket: wake::ticket("made up"),
            ..studio.clone()
        },
        WakePeer {
            fingerprint: c.identity.fingerprint.clone(),
            ..studio.clone()
        },
        WakePeer {
            id: "laptop-id".into(),
            ..studio.clone()
        },
        WakePeer {
            routes: vec!["192.0.2.1:7420".into()],
            ..studio.clone()
        },
    ];
    for peer in wrong {
        let can = to_c.wake_peers(vec![peer.clone()]).await.unwrap();
        assert_eq!(can, Vec::<String>::new(), "{peer:?}");
    }

    // Unpaired from B, A vouches for nobody there.
    assert!(b.handle.revoke("machine-a"));
    assert_eq!(
        to_c.wake_peers(vec![studio]).await.unwrap(),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn a_computer_says_it_is_going_to_sleep() {
    let m = machine().await;
    let (_client, mut events, _) = paired_client(&m, "machine-a").await;
    m.handle.push(HostEvent::GoingToSleep { power: None });
    next(&mut events, |e| {
        matches!(
            e,
            Event::Message(ServerMessage::GoingToSleep { power: None })
        )
        .then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_thread_is_taken_and_its_work_comes_back_in_pieces() {
    let b = machine().await;
    let (to_b, _events, _) = paired_client(&b, "machine-a").await;
    let id = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";
    let take = CarryTake {
        move_id: id.into(),
        project_id: "p".into(),
        work: CarryWork {
            head: "a".repeat(40),
            files: "b".repeat(40),
            branch: None,
        },
        bundle: id.into(),
        transcript: None,
        title: "Fix".into(),
        agent: "claude".into(),
        model: None,
        effort: None,
        access: Access::Supervised,
        plan: false,
        handover: String::new(),
        message: "Carry on".into(),
        rules: vec![],
        kept_from_muse: false,
        stays: vec![],
        computer: "Laptop".into(),
        from: "someone else".into(),
    };
    assert_eq!(to_b.carry_take(take.clone()).await.unwrap(), "t-carried");
    let bad = CarryTake {
        move_id: "nope".into(),
        ..take
    };
    assert!(
        to_b.carry_take(bad).await.is_err(),
        "never reaches the host"
    );
    let pack = to_b.carry_back(id).await.unwrap();
    assert_eq!(
        b.host.calls(),
        [
            format!("take {id} from machine-a"),
            format!("back {id} from machine-a")
        ],
        "who asks is the server's word"
    );
    let dir = std::env::temp_dir().join(format!("trek-carry-client-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let into = dir.join("work.bundle");
    let mut seen = vec![];
    to_b.carry_file(id, CarryFile::Bundle, pack.bundle, &into, |n, of| {
        seen.push((n, of))
    })
    .await
    .unwrap();
    assert_eq!(std::fs::read(&into).unwrap(), PACKED);
    assert_eq!(seen, [(2, 8), (4, 8), (6, 8), (8, 8)]);
    // A length other than the one it said is no pack.
    let short = dir.join("short.bundle");
    assert!(
        to_b.carry_file(id, CarryFile::Bundle, 3, &short, |_, _| {})
            .await
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Asked back and then left there: it's left there, however long what was asked before it takes.
#[tokio::test]
async fn a_thread_left_there_isnt_fetched_by_an_older_request() {
    let b = machine().await;
    let to_b = std::sync::Arc::new(
        Client::connect_with(
            b.routes(),
            &b.identity.fingerprint,
            b.pair_auth("machine-a"),
            ClientOptions {
                platform: Some("macos".into()),
                ..quick()
            },
        )
        .unwrap(),
    );
    connected(&mut to_b.events().unwrap()).await;
    let id = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";
    let ask = async |id: &'static str| {
        let to_b = to_b.clone();
        let asked = tokio::spawn(async move { to_b.carry_back(id).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        asked
    };
    let slow = ask(SLOW).await;
    let older = ask(id).await;
    to_b.carry_stay(id).await.unwrap();
    let newer = ask(id).await;
    to_b.carry_stay(SLOW).await.unwrap();
    assert!(slow.await.unwrap().is_ok());
    assert!(older.await.unwrap().is_err());
    assert!(newer.await.unwrap().is_ok());
    let a = "from machine-a";
    assert_eq!(
        b.host.calls(),
        [
            format!("back {SLOW} {a}"),
            format!("stay {id} {a}"),
            format!("stay {SLOW} {a}"),
            format!("back {id} {a}"),
        ]
    );
}

/// As above, when what was asked before it hadn't even had its turn as the connection dropped.
#[tokio::test]
async fn a_request_left_in_a_dropped_connection_is_called_off_too() {
    let b = machine().await;
    let (first, _events, _) = paired_client(&b, "machine-a").await;
    let id = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";
    let first = std::sync::Arc::new(first);
    for back in [false, true] {
        let first = first.clone();
        tokio::spawn(async move {
            match back {
                true => first.carry_back(id).await.map(drop),
                false => first.carry_done(SLOW).await,
            }
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (second, _events, _) = paired_client(&b, "machine-a").await;
    second.carry_stay(id).await.unwrap();
    second.carry_apart(id).await.unwrap();
    b.host.off.notify_one();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let a = "from machine-a";
    assert_eq!(
        b.host.calls(),
        [
            format!("done {SLOW} {a}"),
            format!("stay {id} {a}"),
            format!("apart {id} {a}")
        ]
    );
}

/// Asked back once more after that, it's fetched, though neither had its turn yet.
#[tokio::test]
async fn a_request_made_after_the_thread_was_left_there_holds() {
    let b = machine().await;
    let (to_b, _events, _) = paired_client(&b, "machine-a").await;
    let to_b = std::sync::Arc::new(to_b);
    let id = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";
    let mut asked = vec![];
    for what in ["done", "back", "stay", "back"] {
        let to_b = to_b.clone();
        asked.push(tokio::spawn(async move {
            match what {
                "done" => to_b.carry_done(SLOW).await,
                "stay" => to_b.carry_stay(id).await,
                _ => to_b.carry_back(id).await.map(drop),
            }
        }));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    b.host.off.notify_one();
    let mut went = vec![];
    for a in asked {
        went.push(a.await.unwrap().is_ok());
    }
    assert_eq!(went, [true, false, true, true]);
}

/// Moving work is between computers: a phone's word for it goes nowhere.
#[tokio::test]
async fn a_phone_cant_move_work() {
    let b = machine().await;
    let id = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";
    for platform in [Some("ios"), Some("android"), Some("web"), None] {
        let device = format!("phone-{}", platform.unwrap_or("old"));
        let phone = Client::connect_with(
            b.routes(),
            &b.identity.fingerprint,
            b.pair_auth(&device),
            ClientOptions {
                platform: platform.map(str::to_string),
                ..quick()
            },
        )
        .unwrap();
        connected(&mut phone.events().unwrap()).await;
        assert!(phone.carry_ask("p", vec![]).await.is_err());
        assert!(phone.carry_back(id).await.is_err());
        assert!(phone.carry_state(id).await.is_err());
        assert!(phone.carry_done(id).await.is_err());
        assert!(phone.carry_stay(id).await.is_err());
        assert!(phone.carry_apart(id).await.is_err());
        assert!(phone.schedule(ScheduleWhat::List).await.is_err());
    }
    assert_eq!(b.host.calls(), Vec::<String>::new());
}

/// A route to `to` that counts the connections made through it, and what the client sent on them.
async fn counted(to: SocketAddr) -> (String, Arc<Mutex<(usize, usize)>>) {
    counted_until(to, Arc::default()).await
}

/// `counted`, which hangs up at once when `gone`: Windows takes two seconds to say that nobody
/// listens at `to` any more.
async fn counted_until(
    to: SocketAddr,
    gone: Arc<std::sync::atomic::AtomicBool>,
) -> (String, Arc<Mutex<(usize, usize)>>) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let route = listener.local_addr().unwrap().to_string();
    let seen: Arc<Mutex<(usize, usize)>> = Arc::default();
    let counts = seen.clone();
    tokio::spawn(async move {
        while let Ok((inbound, _)) = listener.accept().await {
            counts.lock().unwrap().0 += 1;
            if gone.load(std::sync::atomic::Ordering::SeqCst) {
                continue;
            }
            let counts = counts.clone();
            tokio::spawn(async move {
                let Ok(outbound) = tokio::net::TcpStream::connect(to).await else {
                    return;
                };
                let (mut ir, mut iw) = inbound.into_split();
                let (mut or, mut ow) = outbound.into_split();
                let up = async move {
                    let mut buf = [0u8; 8192];
                    while let Ok(n @ 1..) = ir.read(&mut buf).await {
                        counts.lock().unwrap().1 += n;
                        if ow.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                };
                tokio::select! {
                    _ = up => {}
                    _ = tokio::io::copy(&mut or, &mut iw) => {}
                }
            });
        }
    });
    (route, seen)
}

#[tokio::test]
async fn a_machine_that_sleeps_is_sent_nothing_until_its_wanted_or_says_its_awake() {
    let m = machine().await;
    let (route, seen) = counted(m.handle.local_addr()).await;
    let options = ClientOptions {
        ping_every: Duration::from_millis(50),
        ..quick()
    };
    let auth = m.pair_auth("machine-a");
    let client = Client::connect_with(vec![route], &m.identity.fingerprint, auth, options).unwrap();
    let mut events = client.events().unwrap();
    connected(&mut events).await;

    let gone = |e| matches!(e, Event::Disconnected { .. }).then_some(());
    client.rest();
    next(&mut events, gone).await;
    assert_eq!(*client.state().borrow(), State::Connecting);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let before = *seen.lock().unwrap();
    // It answers from a half-wake, and this computer's network changes: neither ends the rest.
    m.handle.push(HostEvent::GoingToSleep { power: None });
    m.handle.push(HostEvent::ThreadRemoved("t1".into()));
    client.network_changed();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(*seen.lock().unwrap(), before, "not a byte, nor a dial");

    // Its word that it's awake.
    m.handle.push(HostEvent::Awake);
    // (Heard before it's back: the line that says it sleeps goes, even if dialling fails.)
    let awake = next(&mut events, |e| match e {
        Event::Message(ServerMessage::Awake) => Some(true),
        Event::Connected { .. } => Some(false),
        _ => None,
    });
    assert!(awake.await, "it says so first");
    connected(&mut events).await;
    // Somebody wants it; what was asked meanwhile goes then.
    client.rest();
    next(&mut events, gone).await;
    let (info, ()) = tokio::join!(client.machine_info(), async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        client.rouse(Duration::from_secs(5));
    });
    assert_eq!(info.unwrap().name, "Studio");
    connected(&mut events).await;
}

#[tokio::test]
async fn one_that_doesnt_answer_while_its_looked_for_is_left_alone_again() {
    let m = machine().await;
    let gone = Arc::<std::sync::atomic::AtomicBool>::default();
    let (route, seen) = counted_until(m.handle.local_addr(), gone.clone()).await;
    let auth = m.pair_auth("machine-a");
    let options = ClientOptions {
        look: Duration::from_millis(200),
        ..quick()
    };
    let client = Client::connect_with(vec![route], &m.identity.fingerprint, auth, options).unwrap();
    let mut events = client.events().unwrap();
    connected(&mut events).await;
    client.rest();
    next(&mut events, |e| {
        matches!(e, Event::Disconnected { .. }).then_some(())
    })
    .await;
    // Its end is looked into once, for a moment; the front of the window so soon after, not.
    gone.store(true, std::sync::atomic::Ordering::SeqCst);
    m.handle.shutdown();
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let before = seen.lock().unwrap().0;
    assert!(before > 1, "looked for as the old connection ended");
    client.look();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(seen.lock().unwrap().0, before);
    client.rouse(Duration::from_millis(600));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let looked = seen.lock().unwrap().0;
    assert!(looked > before + 1, "again and again: {before} {looked}");
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(seen.lock().unwrap().0, looked, "then no more");
}

/// A dial half-wakes some: the time it's looked for holds for the waits between the dials, and for
/// a dial under way.
#[tokio::test]
async fn nothing_is_dialled_once_the_time_to_look_is_up() {
    let m = machine().await;
    let gone = Arc::<std::sync::atomic::AtomicBool>::default();
    let (route, seen) = counted_until(m.handle.local_addr(), gone.clone()).await;
    let options = ClientOptions {
        backoff_first: Duration::from_millis(600),
        backoff_max: Duration::from_secs(5),
        look: Duration::ZERO,
        ..ClientOptions::default()
    };
    let auth = m.pair_auth("machine-a");
    let client = Client::connect_with(vec![route], &m.identity.fingerprint, auth, options).unwrap();
    let mut events = client.events().unwrap();
    connected(&mut events).await;
    client.rest();
    next(&mut events, |e| {
        matches!(e, Event::Disconnected { .. }).then_some(())
    })
    .await;
    gone.store(true, std::sync::atomic::Ordering::SeqCst);
    // Dialled at 0 and 0.6 s, and the next time would be 1.8 s.
    client.rouse(Duration::from_millis(1_000));
    tokio::time::sleep(Duration::from_millis(1_000)).await;
    let looked = seen.lock().unwrap().0;
    assert!(looked > 1, "looked for");
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(seen.lock().unwrap().0, looked, "dialled after its time");
}

/// The wait to leave it alone and its word that it's awake can cross.
#[tokio::test]
async fn one_that_stayed_up_after_all_isnt_left_alone_for_a_sleep_it_took_back() {
    let m = machine().await;
    let (client, mut events, _) = paired_client(&m, "machine-a").await;
    m.handle.push(HostEvent::GoingToSleep { power: None });
    m.handle.push(HostEvent::Awake);
    next(&mut events, |e| {
        matches!(e, Event::Message(ServerMessage::Awake)).then_some(())
    })
    .await;
    client.rest();
    let info = tokio::time::timeout(Duration::from_secs(5), client.machine_info()).await;
    assert_eq!(info.expect("it rests").unwrap().name, "Studio");
    assert_eq!(*client.state().borrow(), State::Connected);
    // The next sleep it says is meant.
    m.handle.push(HostEvent::GoingToSleep { power: None });
    next(&mut events, |e| {
        matches!(e, Event::Message(ServerMessage::GoingToSleep { .. })).then_some(())
    })
    .await;
    client.rest();
    next(&mut events, |e| {
        matches!(e, Event::Disconnected { .. }).then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_computer_hears_of_use_and_not_of_a_connection() {
    let m = machine().await;
    let mut notices = m.handle.notices();
    let (client, _events, _) = paired_client(&m, "machine-a").await;
    client.machine_info().await.unwrap();
    client.wake_info().await.unwrap();
    client.in_use().await.unwrap();
    client.subscribe("t1", None).await.unwrap();
    let mut heard = vec![];
    while let Ok(Ok(n)) = tokio::time::timeout(Duration::from_millis(500), notices.recv()).await {
        heard.push(n);
    }
    let id = || "machine-a".to_string();
    let used = ServerNotice::InUse { device_id: id() };
    assert!(heard.contains(&ServerNotice::Connected { device_id: id() }));
    assert_eq!(heard.iter().filter(|n| **n == used).count(), 2, "{heard:?}");
}

#[test]
fn what_a_device_does_by_itself_isnt_use() {
    let again = |after_seq| ClientMessage::Subscribe {
        thread_id: "t".into(),
        after_seq,
        limit: None,
    };
    assert!(again(None).is_use(false), "opened");
    assert!(!again(Some(3)).is_use(false), "followed again");
    assert!(
        again(Some(3)).is_use(true),
        "a phone's is in front of somebody"
    );
    for by_itself in [
        ClientMessage::Ping,
        ClientMessage::WakeInfo,
        ClientMessage::WakePeers(Default::default()),
        ClientMessage::MachineInfo,
        ClientMessage::Settings,
        ClientMessage::Usage,
        // Only said to a computer that's there, and a message follows if it's meant.
        ClientMessage::Typing {
            thread_id: "t".into(),
        },
    ] {
        assert!(!by_itself.is_use(true), "{}", by_itself.kind());
    }
    // A long upload, or a thread's work on its way, is somebody's all the while.
    let part = serde_json::from_value::<ClientMessage>(serde_json::json!({
        "type": "upload_part", "upload_id": "u", "name": "a.mov", "total": 9, "offset": 0, "data": "",
    }));
    assert!(part.unwrap().is_use(false));
}

#[tokio::test]
async fn a_phone_has_one_of_its_computers_wake_another() {
    let (b, c) = (machine().await, machine().await);
    for platform in [Some("ios"), Some("android"), None] {
        let device = format!("phone-{}", platform.unwrap_or("old"));
        let options = || ClientOptions {
            platform: platform.map(str::to_string),
            ..quick()
        };
        let paired = async |m: &Machine| {
            let auth = m.pair_auth(&device);
            let client =
                Client::connect_with(m.routes(), &m.identity.fingerprint, auth, options()).unwrap();
            let (with, _) = connected(&mut client.events().unwrap()).await;
            (client, with)
        };
        let ((to_b, with_b), (to_c, _)) = (paired(&b).await, paired(&c).await);
        let studio = introduces(&b, &with_b);
        assert_eq!(to_c.wake_peers(vec![studio]).await.unwrap(), ["studio-id"]);
        to_c.wake("studio-id").await.unwrap();
        let asked = format!("wake studio-id for {device}");
        assert_eq!(c.host.calls().last().unwrap(), &asked);
        to_b.in_use().await.unwrap();
    }
}

/// A dial would half-wake it: one introduced as asleep isn't met.
#[tokio::test]
async fn a_computer_introduced_as_asleep_isnt_dialled() {
    let (b, c) = (machine().await, machine().await);
    let (_to_b, _events_b, with_b) = paired_client(&b, "machine-a").await;
    let (to_c, _events_c, _) = paired_client(&c, "machine-a").await;
    let (route, seen) = counted(b.handle.local_addr()).await;
    let mut studio = introduces(&b, &with_b);
    studio.routes = vec![route];
    studio.asleep = true;
    assert!(
        to_c.wake_peers(vec![studio.clone()])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(seen.lock().unwrap().0, 0);
    studio.asleep = false;
    assert_eq!(to_c.wake_peers(vec![studio]).await.unwrap(), ["studio-id"]);
    assert_eq!(seen.lock().unwrap().0, 1);
}

/// Its `awake` can't come over a connection that's gone, or that nothing comes over any more.
#[tokio::test]
async fn a_look_finds_a_machine_whose_word_cant_reach_here() {
    for (ends, look_again) in [(true, 300_000), (false, 400)] {
        let m = machine().await;
        let (route, cut) = cuttable(m.handle.local_addr()).await;
        let options = ClientOptions {
            look_again: Duration::from_millis(look_again),
            ..quick()
        };
        let auth = m.pair_auth("machine-a");
        let client =
            Client::connect_with(vec![route], &m.identity.fingerprint, auth, options).unwrap();
        let mut events = client.events().unwrap();
        connected(&mut events).await;
        client.rest();
        next(&mut events, |e| {
            matches!(e, Event::Disconnected { .. }).then_some(())
        })
        .await;
        if ends {
            // The old connection is cut: that alone has it look.
            cut.notify_waiters();
        } else {
            // It's there and was just heard of: no look. Silent for long: one.
            client.look();
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!(*client.state().borrow(), State::Connecting);
            tokio::time::sleep(Duration::from_millis(400)).await;
            client.look();
        }
        connected(&mut events).await;
    }
}

/// A route to `to`, and what ends the connections made through it so far.
async fn cuttable(to: SocketAddr) -> (String, Arc<tokio::sync::Notify>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let route = listener.local_addr().unwrap().to_string();
    let cut = Arc::new(tokio::sync::Notify::new());
    let ends = cut.clone();
    tokio::spawn(async move {
        while let Ok((mut inbound, _)) = listener.accept().await {
            let ends = ends.clone();
            tokio::spawn(async move {
                let Ok(mut outbound) = tokio::net::TcpStream::connect(to).await else {
                    return;
                };
                tokio::select! {
                    _ = ends.notified() => {}
                    _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound) => {}
                }
            });
        }
    });
    (route, cut)
}
