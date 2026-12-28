//! Trek's line to the person's own Worker, where Muse's calls come in (`super::muse_control`,
//! docs/muse.md): one WebSocket that Trek opens outwards and opens again when it drops. Nothing
//! listens on this computer.
//!
//! Frames are JSON. Trek says `hello` with the hashes of the two keys the Worker is to take from
//! then on, and hears `ready`. Muse's call comes as `call`; Trek says `take` and begins only on
//! `go`. A call the Worker gave up on (this computer slept on it) gets `gone`, and is dropped:
//! Muse was told that nothing was done, and nothing is.

use super::http::{Method, Request, Transport};
use super::muse_control::{Keys, digest};
use futures::{SinkExt as _, StreamExt as _};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use trek_i18n::said;

/// How long connecting, and the Worker's `ready`, may take.
const CONNECT_WITHIN: Duration = Duration::from_secs(15);
/// How often the line is tried while it's quiet, and how long its answer may take.
const PING_EVERY: Duration = Duration::from_secs(25);
const PONG_WITHIN: Duration = Duration::from_secs(10);
/// How often the clock is looked at: one that jumped means this computer slept.
const TICK: Duration = Duration::from_secs(5);
const SLEPT: Duration = Duration::from_secs(20);
/// Waits between tries; the last repeats.
const AGAIN: [u64; 6] = [1, 2, 5, 10, 30, 60];
/// The Worker takes another Trek with these keys first (a copied data folder): this one waits.
const REPLACED_WAIT: Duration = Duration::from_secs(300);
const MAX_FRAME: usize = 256 * 1024;
/// A `go` later than this is for a call Muse has been told about by now: this computer slept on it.
const GO_WITHIN: Duration = Duration::from_secs(10);
/// Calls taken and not yet begun: the Worker lets eight through at once.
const MAX_HELD: usize = 32;

/// How the line stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Connecting,
    Connected,
    /// The Worker doesn't take Trek's key: it was deployed for another Trek, or an older key.
    Refused,
    /// macOS keeps Trek's keys from this build of it until the person says otherwise
    /// (`muse_control::unlock_keys`).
    Locked,
    /// What's at that address isn't Trek's Worker.
    NotThere,
    /// It can't be reached: why.
    Unreachable(trek_i18n::Said),
    /// Another Trek connected with the same keys.
    Replaced,
}

/// One of Muse's calls, to be answered within a few seconds.
pub struct Call {
    /// The hash of the key it came with, for Trek to check itself.
    pub key: String,
    pub tool: String,
    pub args: Value,
    pub answer: Answer,
}

impl Call {
    /// Call `tool` with the key whose hash is `key`, and where its answer comes.
    pub fn new(key: &str, tool: &str, args: Value) -> (Call, async_channel::Receiver<Said>) {
        let (out, said) = async_channel::bounded(1);
        let call = Call {
            key: key.into(),
            tool: tool.into(),
            args,
            answer: Answer {
                id: String::new(),
                out,
            },
        };
        (call, said)
    }
}

/// What a call was answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    id: String,
    pub text: String,
    /// It wasn't done.
    pub error: bool,
}

impl Said {
    fn frame(&self) -> Message {
        let v = json!({ "type": "answer", "id": self.id, "text": self.text, "error": self.error });
        Message::text(v.to_string())
    }
}

/// Where a call's answer goes: once, and to the line it came on.
pub struct Answer {
    id: String,
    out: async_channel::Sender<Said>,
}

impl Answer {
    /// Say `text` to Muse; `error`: that it wasn't done.
    pub fn send(self, text: String, error: bool) {
        let _ = self.out.try_send(Said {
            id: self.id,
            text,
            error,
        });
    }
}

pub enum Event {
    State(State),
    /// The Worker has the newest keys: the old one of Trek's can go.
    KeysTaken,
    Call(Call),
}

/// An open line: dropped, it closes and stays closed.
pub struct Link(tokio::task::AbortHandle);

impl Drop for Link {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Keep a line open to the Worker at `worker`. What comes of it arrives on the channel.
pub fn open(worker: String, keys: Keys) -> (Link, async_channel::Receiver<Event>) {
    let (tx, rx) = async_channel::unbounded();
    let task = crate::runtime().spawn(keep_open(worker, keys, tx));
    (Link(task.abort_handle()), rx)
}

async fn keep_open(worker: String, mut keys: Keys, events: async_channel::Sender<Event>) {
    let mut tries = 0;
    loop {
        let began = Instant::now();
        let ended = once(&worker, &mut keys, &events).await;
        // A line that held is started again at once; one that won't, ever more slowly.
        if began.elapsed() > Duration::from_secs(60) {
            tries = 0;
        }
        let wait = match &ended {
            State::Replaced => REPLACED_WAIT,
            _ => Duration::from_secs(AGAIN[tries.min(AGAIN.len() - 1)]),
        };
        tries += 1;
        if events.send(Event::State(ended)).await.is_err() {
            return;
        }
        sleep_awake(wait).await;
    }
}

/// Wait `wait`, or less when this computer slept meanwhile: awake again, it connects at once.
async fn sleep_awake(wait: Duration) {
    let until = Instant::now() + wait;
    let mut clock = Clock::new();
    while Instant::now() < until {
        tokio::time::sleep(TICK.min(until.saturating_duration_since(Instant::now()))).await;
        if clock.slept() {
            return;
        }
    }
}

/// Notices a sleep: the wall clock went on and Trek didn't.
struct Clock(SystemTime);

impl Clock {
    fn new() -> Clock {
        Clock(SystemTime::now())
    }

    fn slept(&mut self) -> bool {
        let last = std::mem::replace(&mut self.0, SystemTime::now());
        (self.0.duration_since(last)).is_ok_and(|gap| gap > SLEPT)
    }
}

type Line = WebSocketStream<reqwest::Upgraded>;

/// The line, from connecting to its end: how it ended.
async fn once(worker: &str, keys: &mut Keys, events: &async_channel::Sender<Event>) -> State {
    let _ = events.send(Event::State(State::Connecting)).await;
    let mut line = match connect(worker, &keys.trek).await {
        // The key being replaced may be gone already: the Worker had the next one, and the line
        // dropped before it said so.
        Err(State::Refused) if keys.next.is_some() => match connect(worker, keys.newest()).await {
            Ok(line) => line,
            Err(e) => return e,
        },
        Ok(line) => line,
        Err(e) => return e,
    };
    let hello = json!({
        "type": "hello",
        "v": 1,
        "trek": digest(keys.newest()),
        "muse": digest(&keys.muse),
    });
    if line.send(Message::text(hello.to_string())).await.is_err() {
        return State::Unreachable(said!("bot-line-dropped"));
    }
    match tokio::time::timeout(CONNECT_WITHIN, line.next()).await {
        Ok(Some(Ok(Message::Text(t)))) if matches!(frame(&t), Some(Frame::Ready { v: 1 })) => {}
        Ok(Some(Ok(Message::Close(c)))) => return closed(c.map(|c| c.code.into())),
        _ => return State::NotThere,
    }
    if keys.next.is_some() {
        keys.taken();
        let _ = events.send(Event::KeysTaken).await;
    }
    if events.send(Event::State(State::Connected)).await.is_err() {
        return State::Connecting;
    }
    serve(line, events).await
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Frame {
    Ready {
        v: u32,
    },
    Call {
        id: String,
        key: String,
        tool: String,
        #[serde(default)]
        args: Value,
    },
    Go {
        id: String,
    },
    Gone {
        id: String,
    },
}

fn frame(text: &str) -> Option<Frame> {
    serde_json::from_str(text).ok()
}

/// Pass calls in and answers out until the line ends.
async fn serve(line: Line, events: &async_channel::Sender<Event>) -> State {
    let (mut out, mut inn) = line.split();
    let (tx, answers) = async_channel::bounded::<Said>(64);
    let mut held: HashMap<String, (SystemTime, String, String, Value)> = HashMap::new();
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut clock = Clock::new();
    let mut heard = Instant::now();
    let mut asked: Option<Instant> = None;
    loop {
        let send = tokio::select! {
            got = inn.next() => {
                heard = Instant::now();
                asked = None;
                match got {
                    Some(Ok(Message::Text(t))) => match frame(&t) {
                        Some(Frame::Call { id, key, tool, args }) if held.len() < MAX_HELD => {
                            let take = json!({ "type": "take", "id": id });
                            held.insert(id, (SystemTime::now(), key, tool, args));
                            Some(Message::text(take.to_string()))
                        }
                        Some(Frame::Go { id }) => {
                            let call = held.remove(&id);
                            // By the wall clock, which goes on while this computer sleeps.
                            let late = |at: &SystemTime| {
                                at.elapsed().is_ok_and(|waited| waited > GO_WITHIN)
                            };
                            if let Some((_, key, tool, args)) = call.filter(|c| !late(&c.0)) {
                                let answer = Answer { id, out: tx.clone() };
                                let call = Event::Call(Call { key, tool, args, answer });
                                if events.send(call).await.is_err() {
                                    return State::Connecting;
                                }
                            }
                            None
                        }
                        Some(Frame::Gone { id }) => {
                            held.remove(&id);
                            None
                        }
                        // "pong", and what a later Worker may say.
                        _ => None,
                    },
                    Some(Ok(Message::Close(c))) => return closed(c.map(|c| c.code.into())),
                    Some(Ok(_)) => None,
                    Some(Err(WsError::ConnectionClosed)) | None => return closed(None),
                    Some(Err(_)) => return State::Unreachable(said!("bot-line-dropped")),
                }
            }
            Ok(said) = answers.recv() => Some(said.frame()),
            _ = tick.tick() => {
                // Awake again: the line may look open with nobody at the other end.
                if clock.slept() || asked.is_some_and(|at| at.elapsed() > PONG_WITHIN) {
                    return State::Unreachable(said!("bot-line-quiet"));
                }
                (asked.is_none() && heard.elapsed() >= PING_EVERY).then(|| {
                    asked = Some(Instant::now());
                    Message::text("ping")
                })
            }
        };
        if let Some(m) = send {
            let sent = tokio::time::timeout(PONG_WITHIN, out.send(m)).await;
            if !matches!(sent, Ok(Ok(()))) {
                return State::Unreachable(said!("bot-line-dropped"));
            }
        }
    }
}

fn closed(code: Option<u16>) -> State {
    match code {
        Some(4000) => State::Replaced,
        Some(1008) => State::NotThere,
        _ => State::Unreachable(said!("bot-line-closed")),
    }
}

/// Open a WebSocket to the Worker with `key`, through the same client as Trek's other requests
/// (its certificates and the system's proxy). Never over a redirect: the key goes to the address
/// the person gave, or nowhere.
async fn connect(worker: &str, key: &str) -> Result<Line, State> {
    let nonce = generate_key();
    let request = async {
        reqwest::Client::builder()
            .http1_only()
            .connect_timeout(CONNECT_WITHIN)
            .user_agent(concat!("Trek/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .build()?
            .get(format!("{worker}/trek"))
            .bearer_auth(key)
            .header("Connection", "Upgrade")
            .header("Upgrade", "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", &nonce)
            .send()
            .await
    };
    let response = match tokio::time::timeout(CONNECT_WITHIN, request).await {
        Err(_) => return Err(State::Unreachable(said!("bot-error-too-slow"))),
        Ok(Err(e)) => return Err(State::Unreachable(super::http::words(e).0)),
        Ok(Ok(r)) => r,
    };
    match response.status().as_u16() {
        101 => {}
        401 | 403 => return Err(State::Refused),
        s if s >= 500 && s != 500 => return Err(State::Unreachable(format!("HTTP {s}").into())),
        429 => return Err(State::Unreachable("HTTP 429".into())),
        _ => return Err(State::NotThere),
    }
    let accepted = response.headers().get("sec-websocket-accept");
    if accepted.is_none_or(|a| a.as_bytes() != derive_accept_key(nonce.as_bytes()).as_bytes()) {
        return Err(State::NotThere);
    }
    let upgraded = response
        .upgrade()
        .await
        .map_err(|_| State::Unreachable(said!("bot-line-dropped")))?;
    let limits = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    Ok(WebSocketStream::from_raw_socket(upgraded, Role::Client, Some(limits)).await)
}

/// Tell the Worker to take Muse's key no more and drop every line. Trek has stopped answering
/// already; this closes the door at the other end too.
pub async fn turn_off(http: Arc<dyn Transport>, worker: &str, keys: &Keys) -> bool {
    for key in [Some(&keys.trek), keys.next.as_ref()].into_iter().flatten() {
        let request = Request {
            method: Method::Delete,
            url: format!("{worker}/trek"),
            headers: vec![],
            body: None,
        };
        if matches!(http.send(request.bearer(key)).await, Ok(r) if r.status == 204) {
            return true;
        }
    }
    false
}

/// Call Trek as Muse does, with Muse's key through the Worker and back: whether the whole way
/// works, and how long one call took. What's wrong, in words for the person.
pub async fn test(
    http: Arc<dyn Transport>,
    worker: &str,
    key: &str,
) -> Result<Duration, trek_i18n::Said> {
    let post = async |body: Value| {
        let request = Request::post_json(format!("{worker}/mcp"), &body)
            .bearer(key)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-11-25");
        let r = http.send(request).await.map_err(|e| e.0)?;
        match r.status {
            200 | 202 => Ok(r.json()),
            401 => Err(said!("bot-muse-worker-refused")),
            s => Err(said!("bot-muse-worker-status", status = s)),
        }
    };
    let call = |id: u32, method: &str, params: Value| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    let odd = || said!("bot-muse-worker-odd");
    let hello = json!({
        "protocolVersion": "2025-11-25",
        "capabilities": {},
        "clientInfo": { "name": "trek-test", "version": env!("CARGO_PKG_VERSION") },
    });
    let hello = post(call(1, "initialize", hello)).await?.ok_or_else(odd)?;
    if hello["result"]["serverInfo"]["name"] != "trek" {
        return Err(odd());
    }
    post(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;
    let tools = post(call(2, "tools/list", json!({})))
        .await?
        .ok_or_else(odd)?;
    if tools["result"]["tools"]
        .as_array()
        .is_none_or(Vec::is_empty)
    {
        return Err(odd());
    }
    let began = Instant::now();
    let params = json!({ "name": "list_projects", "arguments": {} });
    let answer = post(call(3, "tools/call", params)).await?.ok_or_else(odd)?;
    let said = &answer["result"];
    match said["isError"].as_bool() {
        Some(false) => Ok(began.elapsed()),
        _ => Err(match said["content"][0]["text"].as_str() {
            Some(why) => super::clip(why).into(),
            None => said!("bot-muse-worker-silent"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    /// A stand-in Worker: takes one key hash, answers the handshake, then does as `script` says
    /// with each line.
    async fn worker<F, Fut>(script: F) -> (String, Arc<Mutex<Vec<String>>>)
    where
        F: Fn(usize, WebSocketStream<tokio::net::TcpStream>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let keys = Arc::new(Mutex::new(vec![]));
        let seen = keys.clone();
        tokio::spawn(async move {
            for n in 0.. {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut head = vec![];
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(s.read_u8().await.unwrap());
                }
                let head = String::from_utf8(head).unwrap();
                let get = |name: &str| {
                    (head.lines())
                        .filter_map(|l| l.split_once(": "))
                        .find(|(k, _)| k.eq_ignore_ascii_case(name))
                        .map(|(_, v)| v.to_string())
                        .unwrap_or_default()
                };
                let key = get("authorization").replace("Bearer ", "");
                seen.lock().unwrap().push(key.clone());
                if key.starts_with("out") {
                    let _ = s
                        .write_all(b"HTTP/1.1 401 x\r\ncontent-length: 0\r\n\r\n")
                        .await;
                    continue;
                }
                let accept = derive_accept_key(get("sec-websocket-key").as_bytes());
                let reply = format!(
                    "HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nupgrade: websocket\r\nsec-websocket-accept: {accept}\r\n\r\n"
                );
                s.write_all(reply.as_bytes()).await.unwrap();
                let ws = WebSocketStream::from_raw_socket(s, Role::Server, None).await;
                tokio::spawn(script(n, ws));
            }
        });
        (at, keys)
    }

    async fn heard(ws: &mut WebSocketStream<tokio::net::TcpStream>) -> Value {
        let Some(Ok(Message::Text(t))) = ws.next().await else {
            return Value::Null;
        };
        serde_json::from_str(&t).unwrap_or_default()
    }

    async fn say(ws: &mut WebSocketStream<tokio::net::TcpStream>, v: Value) {
        ws.send(Message::text(v.to_string())).await.unwrap();
    }

    async fn next_state(rx: &async_channel::Receiver<Event>) -> State {
        loop {
            if let Event::State(s) = rx.recv().await.unwrap()
                && s != State::Connecting
            {
                return s;
            }
        }
    }

    #[test]
    fn a_call_begins_only_when_the_worker_still_wants_it() {
        crate::runtime().block_on(async {
            let (said, heard_back) = async_channel::unbounded::<Value>();
            let (at, _) = worker(move |_, mut ws| {
                let said = said.clone();
                async move {
                    said.send(heard(&mut ws).await).await.unwrap();
                    say(&mut ws, json!({ "type": "ready", "v": 1 })).await;
                    // One given up on while this computer slept, then one that's wanted.
                    for id in ["old", "new"] {
                        say(&mut ws, json!({ "type": "call", "id": id, "key": "k", "tool": "needs_you", "args": {} })).await;
                        assert_eq!(heard(&mut ws).await["type"], "take");
                    }
                    say(&mut ws, json!({ "type": "gone", "id": "old" })).await;
                    say(&mut ws, json!({ "type": "go", "id": "old" })).await;
                    say(&mut ws, json!({ "type": "go", "id": "new" })).await;
                    said.send(heard(&mut ws).await).await.unwrap();
                    // The line stays open, so what's left on the channel could only be a call.
                    heard(&mut ws).await;
                }
            })
            .await;
            let keys = Keys::new();
            let (_link, rx) = open(at, keys.clone());
            let hello = heard_back.recv().await.unwrap();
            assert_eq!(hello["trek"], digest(&keys.trek));
            assert_eq!(hello["muse"], digest(&keys.muse));
            assert!(!hello.to_string().contains(&keys.muse), "only hashes");
            assert_eq!(next_state(&rx).await, State::Connected);
            let Event::Call(call) = rx.recv().await.unwrap() else {
                panic!("a call");
            };
            assert_eq!((&*call.tool, &*call.key), ("needs_you", "k"));
            call.answer.send("none".into(), false);
            let answer = heard_back.recv().await.unwrap();
            assert_eq!(answer, json!({ "type": "answer", "id": "new", "text": "none", "error": false }));
            assert!(rx.try_recv().is_err(), "the old one never begins");
        });
    }

    #[test]
    fn a_replaced_key_is_handed_over_and_found_again_if_the_line_dropped() {
        crate::runtime().block_on(async {
            let (at, seen) = worker(|_, mut ws| async move {
                heard(&mut ws).await;
                say(&mut ws, json!({ "type": "ready", "v": 1 })).await;
                heard(&mut ws).await;
            })
            .await;
            // The Worker refuses the old key: it has the next one already.
            let mut keys = Keys::new();
            keys.replace();
            keys.trek = format!("out{}", &keys.trek[3..]);
            let (_link, rx) = open(at, keys.clone());
            let mut taken = false;
            loop {
                match rx.recv().await.unwrap() {
                    Event::KeysTaken => taken = true,
                    Event::State(State::Connected) => break,
                    _ => {}
                }
            }
            assert!(taken);
            let seen = seen.lock().unwrap().clone();
            assert_eq!(seen, [keys.trek.clone(), keys.newest().to_string()]);
        });
    }

    #[test]
    fn it_says_what_is_wrong_and_comes_back_when_the_line_drops() {
        crate::runtime().block_on(async {
            let (at, _) = worker(|n, mut ws| async move {
                heard(&mut ws).await;
                say(&mut ws, json!({ "type": "ready", "v": 1 })).await;
                if n > 0 {
                    heard(&mut ws).await;
                }
            })
            .await;
            let (_link, rx) = open(at.clone(), Keys::new());
            assert_eq!(next_state(&rx).await, State::Connected);
            assert!(matches!(next_state(&rx).await, State::Unreachable(_)));
            assert_eq!(next_state(&rx).await, State::Connected);

            let mut keys = Keys::new();
            keys.trek = format!("out{}", &keys.trek[3..]);
            let (_link, rx) = open(at, keys);
            assert_eq!(next_state(&rx).await, State::Refused);
            let (_link, rx) = open("http://127.0.0.1:1".into(), Keys::new());
            assert!(matches!(next_state(&rx).await, State::Unreachable(_)));
        });
    }

    #[test]
    fn a_sleep_is_noticed() {
        let mut c = Clock(SystemTime::now() - Duration::from_secs(60));
        assert!(c.slept());
        assert!(!c.slept());
    }
}
