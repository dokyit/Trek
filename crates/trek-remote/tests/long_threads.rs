//! Very long threads: no answer about one is larger than a phone's socket takes, and a computer
//! following one gets out of a connection that ends each time it catches up.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use trek_remote::client::{Auth, Client, ClientOptions, Event, MAX_INBOUND};
use trek_remote::*;

const PHONE: &str = "W-Desk";

fn item(ix: usize, seq: u64, bytes: usize) -> Item {
    Item {
        id: format!("i{ix}"),
        seq,
        at: None,
        body: ItemBody::Tool {
            call_id: format!("call-{ix}"),
            tool: ToolKind::from_title("Run command"),
            title: "Run command".into(),
            detail: "cargo test -p parser".into(),
            status: ToolStatus::Done,
            output: "ok\n".repeat(bytes / 3),
            added: None,
            removed: None,
            watch: None,
            sub_agent: None,
            interrupted: false,
            output_len: None,
        },
    }
}

fn open_request(seq: u64) -> Item {
    Item {
        id: "rask".into(),
        seq,
        at: None,
        body: ItemBody::Approval {
            request_id: "ask".into(),
            title: "Run command".into(),
            detail: "make".into(),
            state: ApprovalState::Pending,
            asked_by: None,
            asked_by_trek: false,
            session_label: None,
            always_allow: None,
            about: None,
        },
    }
}

/// `days`: 13,000 ordinary items. `heavy`: 300 items of 200 KB and a request waiting. `moved`: ten
/// items, found to have changed (very many at once) as they're read.
#[derive(Default)]
struct Host(OnceLock<RemoteHandle>);

impl RemoteHost for Host {
    async fn snapshot(&self) -> HostResult<Snapshot> {
        Ok(Snapshot::default())
    }
    async fn transcript(&self, thread_id: &str) -> HostResult<Transcript> {
        let (count, bytes) = match thread_id {
            "days" => (13_000, 1_500),
            "moved" => (10, 30),
            _ => (300, 200_000),
        };
        let mut items: Vec<Item> = (0..count)
            .map(|ix| item(ix, ix as u64 + 1, bytes))
            .collect();
        let seq = items.len() as u64 + 1;
        items.push(open_request(seq));
        if thread_id == "moved" {
            let thread_id = thread_id.into();
            let handle = self.0.get().expect("started");
            handle.push(HostEvent::ManyItems { thread_id, seq });
        }
        Ok(Transcript {
            seq,
            items,
            ..Default::default()
        })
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
}

/// The next message that isn't a snapshot, and its size on the wire.
async fn recv(c: &mut WebSocketStream<TcpStream>) -> (Value, usize) {
    loop {
        let next = tokio::time::timeout(Duration::from_secs(20), c.next());
        let message = next.await.expect("no answer in time");
        if let Message::Text(text) = message.expect("the connection ended").unwrap() {
            let v: Value = serde_json::from_str(&text).unwrap();
            if v["type"] != "snapshot" {
                return (v, text.len());
            }
        }
    }
}

fn ids(v: &Value) -> Vec<&str> {
    let items = v["items"].as_array().unwrap();
    items.iter().map(|i| i["id"].as_str().unwrap()).collect()
}

/// The server with `Host`, and a paired phone's connection that takes any message, to see what is
/// sent.
async fn paired() -> (RemoteHandle, WebSocketStream<TcpStream>) {
    let mut config = ServerConfig::new(HostInfo {
        id: "desk".into(),
        name: PHONE.into(),
        version: "0".into(),
    });
    config.bind = "127.0.0.1:0".parse().unwrap();
    let host = Arc::new(Host::default());
    let handle = RemoteServer::start(config, host.clone()).await.unwrap();
    assert!(host.0.set(handle.clone()).is_ok());
    let addr = handle.local_addr();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let any = WebSocketConfig::default()
        .max_message_size(None)
        .max_frame_size(None);
    let (mut c, _) =
        tokio_tungstenite::client_async_with_config(format!("ws://{addr}/"), tcp, Some(any))
            .await
            .unwrap();
    let code = handle.pairing_offer().code;
    let pair = json!({"type": "pair", "id": "1", "protocol": 1, "code": code, "device_id": "d", "device_name": PHONE});
    assert_eq!(ask(&mut c, pair).await.0["type"], "paired");
    (handle, c)
}

async fn ask(c: &mut WebSocketStream<TcpStream>, msg: Value) -> (Value, usize) {
    c.send(Message::text(msg.to_string())).await.unwrap();
    recv(c).await
}

#[tokio::test]
async fn an_answer_that_holds_what_changed_isnt_followed_by_word_to_read_it_again() {
    let (handle, mut c) = paired().await;
    let (answer, _) = ask(
        &mut c,
        json!({"type": "subscribe", "id": "a", "thread_id": "moved", "after_seq": null, "limit": 60}),
    )
    .await;
    assert_eq!(answer["type"], "transcript");
    let seq = answer["seq"].as_u64().unwrap();
    // The host found the change as it read the thread for this answer.
    handle.push(HostEvent::ManyItems {
        thread_id: "moved".into(),
        seq,
    });
    let ping = json!({"type": "ping", "id": "b"});
    assert_eq!(ask(&mut c, ping).await.0["type"], "pong");
    // A later one is news.
    handle.push(HostEvent::ManyItems {
        thread_id: "moved".into(),
        seq: seq + 1,
    });
    assert_eq!(recv(&mut c).await.0["type"], "transcript_reset");
}

#[tokio::test]
async fn no_answer_about_a_thread_is_larger_than_a_phone_takes() {
    let (_handle, mut c) = paired().await;
    let mut sizes = vec![];
    let mut over = vec![];
    for (what, msg) in [
        (
            "catching up",
            json!({"type": "subscribe", "id": "a", "thread_id": "days", "after_seq": 0, "limit": 60}),
        ),
        (
            "catching up, heavy",
            json!({"type": "subscribe", "id": "b", "thread_id": "heavy", "after_seq": 100, "limit": 60}),
        ),
        (
            "the end",
            json!({"type": "subscribe", "id": "c", "thread_id": "heavy", "after_seq": null, "limit": 200}),
        ),
        (
            "all of it",
            json!({"type": "subscribe", "id": "d", "thread_id": "days", "after_seq": null}),
        ),
        (
            "a page",
            json!({"type": "transcript_before", "id": "e", "thread_id": "heavy", "before": "i299", "limit": 200}),
        ),
    ] {
        let (answer, size) = ask(&mut c, msg).await;
        eprintln!("{what}: {} items, {size} bytes", ids(&answer).len());
        sizes.push((what, answer));
        if size > MAX_INBOUND / 4 {
            over.push(format!("{what}: {size}"));
        }
    }
    assert!(
        over.is_empty(),
        "a socket takes {MAX_INBOUND} bytes: {over:?}"
    );
    for (what, answer) in &sizes {
        // Cut short, it's the thread's end as it is now, with what's before it to be asked for.
        assert_eq!(answer["more"], true, "{what}");
        let got = ids(answer);
        let last = match *what {
            "a page" => "i298",
            "catching up" | "all of it" => "i12999",
            _ => "i299",
        };
        let places: Vec<&str> = got.iter().copied().filter(|i| *i != "rask").collect();
        assert_eq!(places.last(), Some(&last), "{what}");
        let at = |id: &str| id[1..].parse::<usize>().unwrap();
        assert!(
            places.windows(2).all(|w| at(w[1]) == at(w[0]) + 1),
            "{what}: nothing missing between"
        );
        if *what != "a page" {
            assert_eq!(answer["reset"], true, "{what}");
            assert_eq!(got.last(), Some(&"rask"), "{what}: the request waiting");
        }
    }
    // What fits is still only what changed.
    let few = json!({"type": "subscribe", "id": "f", "thread_id": "days", "after_seq": 12_990, "limit": 5});
    let (answer, _) = ask(&mut c, few).await;
    assert_eq!(
        (answer["reset"].as_bool(), ids(&answer).len()),
        (Some(false), 11)
    );
    // One item is sent however large it is.
    let one = json!({"type": "transcript_before", "id": "g", "thread_id": "heavy", "before": "i1", "limit": 1});
    assert_eq!(ids(&ask(&mut c, one).await.0), ["i0"]);
}

/// What a machine does once it has said welcome.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    /// It answers a `subscribe` after a seq with everything since, however much that is.
    AnswersAll,
    /// It ends the connection at once.
    HangsUp,
    /// It answers only the first `subscribe`; the third ends the connection.
    LeavesUnanswered,
}

/// A machine: each connection it took, and each `subscribe` with its `after_seq`.
struct Machine {
    route: String,
    fingerprint: String,
    connections: Arc<AtomicUsize>,
    asked: Arc<Mutex<Vec<Value>>>,
}

async fn machine(how: Does) -> Machine {
    let identity = TlsIdentity::generate(PHONE).unwrap();
    let acceptor = identity.acceptor().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let machine = Machine {
        route: listener.local_addr().unwrap().to_string(),
        fingerprint: identity.fingerprint.clone(),
        connections: Default::default(),
        asked: Default::default(),
    };
    let (connections, asked) = (machine.connections.clone(), machine.asked.clone());
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, connections, asked) =
                (acceptor.clone(), connections.clone(), asked.clone());
            tokio::spawn(async move {
                let tls = acceptor.accept(tcp).await.ok()?;
                let mut ws = tokio_tungstenite::accept_async(tls).await.ok()?;
                while let Some(Ok(Message::Text(text))) = ws.next().await {
                    let v: Value = serde_json::from_str(&text).ok()?;
                    let host = HostInfo {
                        id: "desk".into(),
                        name: PHONE.into(),
                        version: "0".into(),
                    };
                    let msg = match v["type"].as_str()? {
                        "pair" | "hello" => {
                            connections.fetch_add(1, Ordering::SeqCst);
                            ServerMessage::Paired {
                                protocol: 1,
                                token: "made-up".into(),
                                host,
                                features: vec![],
                                routes: vec![],
                                web_certs: vec![],
                            }
                        }
                        "subscribe" => {
                            let after = v["after_seq"].as_u64();
                            let nth = {
                                let mut asked = asked.lock().unwrap();
                                asked.push(v["after_seq"].clone());
                                asked.len()
                            };
                            if how == Does::LeavesUnanswered && nth > 1 {
                                if nth == 3 {
                                    return None;
                                }
                                continue;
                            }
                            let everything = 13_000;
                            let count = if after.is_some() { everything } else { 60 };
                            let whole = after.is_none();
                            ServerMessage::Transcript {
                                thread_id: "days".into(),
                                reset: whole,
                                seq: 20_000,
                                items: (everything - count..everything)
                                    .map(|ix| item(ix, 20_000, 1_500))
                                    .collect(),
                                more: whole,
                            }
                        }
                        _ => continue,
                    };
                    let re = v["id"].as_str().map(str::to_string);
                    let reply = ServerEnvelope::reply(re, msg).to_json();
                    let first = asked.lock().unwrap().len() == 1 && v["type"] == "subscribe";
                    if ws.send(Message::text(reply)).await.is_err() {
                        return None;
                    }
                    // Its first transcript is in; then the connection goes, as any may.
                    if how == Does::HangsUp || first {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        return None;
                    }
                }
                Some(())
            });
        }
    });
    machine
}

fn client(m: &Machine, backoff_max: Duration) -> (Client, mpsc::UnboundedReceiver<Event>) {
    client_with(
        m,
        ClientOptions {
            backoff_first: Duration::from_millis(50),
            backoff_max,
            ..ClientOptions::default()
        },
    )
}

fn client_with(m: &Machine, options: ClientOptions) -> (Client, mpsc::UnboundedReceiver<Event>) {
    let client = Client::connect_with(
        vec![m.route.clone()],
        &m.fingerprint,
        Auth::Pair {
            code: "CODE".into(),
            device_id: "d".into(),
            device_name: PHONE.into(),
        },
        options,
    )
    .unwrap();
    let events = client.events().unwrap();
    (client, events)
}

#[tokio::test]
async fn a_catch_up_that_ends_the_connection_isnt_asked_for_again() {
    let m = machine(Does::AnswersAll).await;
    let (client, mut events) = client(&m, Duration::from_millis(200));
    client.subscribe("days", Some(60)).await.unwrap();
    let mut transcripts = 0;
    let mut reasons = vec![];
    let caught_up = async {
        while transcripts < 2 {
            match events.recv().await.expect("the client's events ended") {
                Event::Message(ServerMessage::Transcript { .. }) => transcripts += 1,
                Event::Disconnected { reason } => reasons.push(reason),
                _ => {}
            }
        }
    };
    let done = tokio::time::timeout(Duration::from_secs(20), caught_up).await;
    let asked = m.asked.lock().unwrap().clone();
    eprintln!("asked after {asked:?}; the connection ended: {reasons:?}");
    assert!(
        done.is_ok(),
        "still going round after {} connections, the last ended with {:?}",
        m.connections.load(Ordering::SeqCst),
        reasons.last()
    );
    // First whole, then from there (too much), then whole again.
    assert_eq!(asked, [Value::Null, json!(20_000), Value::Null]);
}

#[tokio::test]
async fn a_machine_that_hangs_up_after_each_welcome_is_dialled_less_and_less() {
    let m = machine(Does::HangsUp).await;
    let (_client, _events) = client(&m, Duration::from_secs(10));
    tokio::time::sleep(Duration::from_secs(5)).await;
    let n = m.connections.load(Ordering::SeqCst);
    eprintln!("{n} connections in 5 s");
    assert!((3..=9).contains(&n), "{n} connections");
}

/// The next `n` times the connection ends.
async fn ended(events: &mut mpsc::UnboundedReceiver<Event>, n: usize) {
    let mut left = n;
    let all = async {
        while left > 0 {
            if let Event::Disconnected { .. } = events.recv().await.expect("the events ended") {
                left -= 1;
            }
        }
    };
    let done = tokio::time::timeout(Duration::from_secs(20), all).await;
    assert!(done.is_ok(), "{left} of {n} connections haven't ended");
}

#[tokio::test]
async fn a_machine_woken_from_its_rest_is_dialled_at_once_however_short_its_connections_were() {
    let m = machine(Does::HangsUp).await;
    let options = ClientOptions {
        backoff_first: Duration::from_millis(200),
        backoff_max: Duration::from_secs(60),
        ..ClientOptions::default()
    };
    let (client, mut events) = client_with(&m, options);
    // The wait is 3.2 s by now.
    ended(&mut events, 5).await;
    client.rest();
    // Past the dial it waited for.
    tokio::time::sleep(Duration::from_millis(4_000)).await;
    assert_eq!(m.connections.load(Ordering::SeqCst), 5, "left alone");

    let woken = std::time::Instant::now();
    client.rouse(Duration::from_secs(30));
    ended(&mut events, 1).await;
    assert!(
        woken.elapsed() < Duration::from_millis(1_500),
        "dialled only after {:?}",
        woken.elapsed()
    );
    // What came before the rest isn't counted: the waits start again from the shortest.
    ended(&mut events, 1).await;
    assert!(
        woken.elapsed() < Duration::from_millis(3_000),
        "dialled again only after {:?}",
        woken.elapsed()
    );
    // And they grow again: at 0, 0.2, 0.6, 1.4 and 3 s, then not before 6.2 s.
    tokio::time::sleep_until((woken + Duration::from_secs(5)).into()).await;
    let n = m.connections.load(Ordering::SeqCst) - 5;
    eprintln!("{n} connections in the 5 s after it was woken");
    assert!((3..=5).contains(&n), "{n} connections");
}

#[tokio::test]
async fn a_catch_up_cut_short_by_sleep_is_asked_for_from_where_it_was() {
    let m = machine(Does::LeavesUnanswered).await;
    let (client, _events) = client(&m, Duration::from_millis(200));
    client.subscribe("days", Some(60)).await.unwrap();
    let asked = async |n: usize| {
        let all = async {
            while m.asked.lock().unwrap().len() < n {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let done = tokio::time::timeout(Duration::from_secs(20), all).await;
        let asked = m.asked.lock().unwrap().clone();
        assert!(done.is_ok(), "asked only after {asked:?}");
        asked
    };
    // The first connection went once the thread was in; what's new since is asked for, unanswered.
    assert_eq!(asked(2).await, [Value::Null, json!(20_000)]);
    client.rest();
    tokio::time::sleep(Duration::from_millis(200)).await;
    client.rouse(Duration::from_secs(30));
    // Whole, it would count as somebody opening the thread, and keep the machine up.
    assert_eq!(
        asked(3).await.last(),
        Some(&json!(20_000)),
        "after the rest"
    );
    // That one the connection itself cut short.
    assert_eq!(asked(4).await.last(), Some(&Value::Null), "after a drop");
}
