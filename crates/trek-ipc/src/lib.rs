//! The local channel between a running Trek and the `trek-mcp orchestrate` servers its agents
//! start, so an agent can hand work to other agents (`delegate_task` and friends).
//!
//! Trek listens on a Unix socket of its own (one per process, in a folder only its user can
//! open) and hands each agent session the socket's path, a token and a session key through the
//! environment (`ENV_*`). A connection opens with a hello carrying both; Trek checks the peer is
//! the same user, the token matches and the session is one it started, then answers requests.
//!
//! Frames are single lines of JSON, at most [`MAX_FRAME`] bytes:
//!
//! ```text
//! → {"hello":{"version":1,"token":"…","session":"…"}}
//! ← {"ok":true}                      or {"error":"…"} and the connection closes
//! → {"id":1,"method":"delegate_task","params":{…}}
//! ← {"id":1,"result":{…}}            or {"id":1,"error":"…"}
//! ← {"id":2,"result":{…},"ack":true}  an answer Trek has to know arrived
//! → {"ack":2}                        it has: said once it's read
//! ```
//!
//! Prompts and results travel only over this socket: nothing here logs them.
//!
//! On Windows the socket is a named pipe instead, `\\.\pipe\trek-<pid>-<n>-<random>`
//! (`pipe_name`; in `ENV_SOCKET` like a socket's path), with the same guarantees by other means.
//! There is no folder: the pipe's own security descriptor lets only this user open it or add an
//! instance to it (one allow entry, for the user's SID, who also owns it), it refuses clients
//! from other machines, and Trek creates its first instance exclusively, so no other process can
//! have claimed the name first. Each connection is then checked like a socket's: the client
//! process's token must belong to the same user (`client_is_me`), and the hello must carry the
//! token and a session key. A pipe's name, unlike a socket's folder, isn't private, and a process
//! of the same user could add an instance of its own (as on Unix it could replace the socket), so
//! before sending the token the client checks the pipe is served by its own user and by the very
//! process whose id the name carries. Pipes vanish with their process, so there's nothing to sweep.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;

pub mod args;
pub mod browser;
pub mod instance;
pub mod phone;
pub mod remote;
#[cfg(any(feature = "server", test))]
pub mod server;
pub mod simtest;
pub mod staff;
pub mod team;
#[cfg(windows)]
mod windows;

/// The client's end of a connection to Trek: a Unix socket, or a named pipe on Windows. Both
/// have `connect(address)` and `try_clone()`, and read and write.
#[cfg(unix)]
pub use std::os::unix::net::UnixStream as Stream;
#[cfg(windows)]
pub use windows::{Handle, PipeSecurity, PipeStream as Stream, client_is_me, pipe_name};

/// A connection's stream as another thread holds it, to shut the connection down (which gives
/// up on a call in progress: its read ends at once).
#[cfg(unix)]
pub struct Handle(UnixStream);

#[cfg(unix)]
impl Handle {
    pub fn shutdown(&self) -> std::io::Result<()> {
        self.0.shutdown(std::net::Shutdown::Both)
    }
}

#[cfg(unix)]
fn handle_of(stream: &UnixStream) -> std::io::Result<Handle> {
    stream.try_clone().map(Handle)
}
#[cfg(windows)]
use windows::handle_of;

/// Where Trek listens: a socket's path, or on Windows a named pipe's name (`\\.\pipe\…`).
pub const ENV_SOCKET: &str = "TREK_IPC_SOCKET";
/// The token of the Trek process that started the session.
pub const ENV_TOKEN: &str = "TREK_IPC_TOKEN";
/// Which session is asking (Trek maps it to the thread the session belongs to).
pub const ENV_SESSION: &str = "TREK_IPC_SESSION";
/// Which of the tools `trek-mcp orchestrate` offers: [`TRANSCRIPT_ONLY`] for the transcript
/// tools alone (sub-agent tools are off in Trek's settings), [`staff::TOOLS`] for a lead bot's,
/// [`team::TOOLS`] for the usual ones and the team's board, anything else (or nothing) for the
/// usual ones.
pub const ENV_TOOLS: &str = "TREK_MCP_TOOLS";
pub const TRANSCRIPT_ONLY: &str = "transcript";
/// The tools every agent Trek runs gets, whatever its settings: its thread's transcript.
pub const TRANSCRIPT_TOOLS: [&str; 2] = ["transcript_search", "transcript_read"];

/// Asking the user for a secret through a card: every session has it, whatever the settings say
/// about sub-agents, so that no agent has to ask for one in chat.
pub const SECRET_TOOL: &str = "request_secret";

/// Secrets by reference (`op://…`, `keychain://…`, `bw://…`, `bws://…`), which Trek fetches after
/// the user's yes on a card and never hands back: every session has them, as `request_secret`.
pub const LIST_SECRETS: &str = "list_secrets";
pub const RUN_WITH_SECRETS: &str = "run_with_secrets";
pub const USE_SECRET: &str = "use_secret";
pub const REFERENCE_TOOLS: [&str; 3] = [LIST_SECRETS, RUN_WITH_SECRETS, USE_SECRET];

/// Whether `name` is one of the secret tools every session has, whatever the settings say.
pub fn always_offered(name: &str) -> bool {
    name == SECRET_TOOL || REFERENCE_TOOLS.contains(&name) || TRANSCRIPT_TOOLS.contains(&name)
}

pub const VERSION: u64 = 1;

/// How `trek-mcp computer` works: [`COMPUTER_BACKGROUND`] to act in the agent's own window behind
/// the user's (macOS), anything else (or nothing) in front, with the real pointer and keyboard.
pub const ENV_COMPUTER_MODE: &str = "TREK_COMPUTER_MODE";
pub const COMPUTER_BACKGROUND: &str = "background";
/// Apps `trek-mcp computer` keeps off, by the names the system shows, with a `/` between them
/// (no app's name has one): a bot's session is kept off Messages, terminals and
/// more (`workspace::bot_access::KEPT_OFF`).
pub const ENV_COMPUTER_KEEP_OFF: &str = "TREK_COMPUTER_KEEP_OFF";
/// What `trek-mcp computer` tells Trek it is doing in the background, after each tool call, so
/// Trek can show it (its picture-in-picture window): `{action, detail, window: {id, pid, app,
/// title, x, y, width, height}, point?: {x, y}, from?: {x, y}}`, points in the window's own
/// coordinates (screen points, origin at its top-left). Answered with `{}`.
pub const COMPUTER_ACTIVITY: &str = "computer_activity";
/// What `trek-mcp computer` asks Trek before each call in the background: whether the user has
/// taken the computer back from this thread (Stop on that window). Answered `{"stopped": bool}`.
pub const COMPUTER_STOPPED: &str = "computer_stopped";
/// What the agent is told then. The rest of its work goes on.
pub const COMPUTER_TAKEN_BACK: &str = "The user stopped you using the computer: nothing was done. Don't look at, click or type in any app, by this tool or another way, until they write to you again. Go on with the work that doesn't need it, and say in your answer what's left undone.";
/// What it's told when Trek didn't say in time whether the user has.
pub const COMPUTER_UNKNOWN: &str = "Trek didn't answer in time, so nothing was done: the user may have stopped you using the computer. Try once more.";

/// The longest frame either side accepts. Requests are small; results are capped well below.
pub const MAX_FRAME: usize = 1 << 20;

/// Read one frame (a line, without its newline). `Ok(None)` at the end of the stream; an error
/// for a frame longer than `max` (the rest of the stream is then unusable).
pub fn read_frame(r: &mut impl BufRead, max: usize) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    let n = r.take(max as u64 + 1).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
    } else if buf.len() > max {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("frame longer than {max} bytes"),
        ));
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "frame isn't UTF-8"))
}

/// A frame as written: the JSON on one line, then a newline.
pub fn encode(v: &Value) -> String {
    let mut s = v.to_string();
    s.push('\n');
    s
}

pub fn hello(token: &str, session: &str) -> Value {
    json!({ "hello": { "version": VERSION, "token": token, "session": session } })
}

/// `(version, token, session)` from a hello frame.
pub fn parse_hello(v: &Value) -> Option<(u64, &str, &str)> {
    let h = v.get("hello")?;
    Some((
        h.get("version")?.as_u64()?,
        h.get("token")?.as_str()?,
        h.get("session")?.as_str()?,
    ))
}

pub fn request(id: u64, method: &str, params: &Value) -> Value {
    json!({ "id": id, "method": method, "params": params })
}

pub fn reply(id: &Value, result: Result<Value, String>) -> Value {
    match result {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(error) => json!({ "id": id, "error": error }),
    }
}

/// [`reply`], for an answer Trek has to know arrived: its caller says so with [`ack`]. That it
/// was written says nothing, as a socket or a pipe takes what nobody reads.
pub fn reply_to_acknowledge(id: &Value, result: Result<Value, String>) -> Value {
    let mut frame = reply(id, result);
    frame["ack"] = true.into();
    frame
}

/// The caller has the answer to its request `id`.
pub fn ack(id: &Value) -> Value {
    json!({ "ack": id })
}

/// A fresh random token: 32 bytes from the system's generator, as hex.
pub fn token() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compare secrets in time that doesn't depend on where they differ.
pub fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The user id of the process at the other end of a connected Unix socket.
#[cfg(all(unix, not(target_os = "linux")))]
pub fn peer_uid(fd: std::os::fd::RawFd) -> std::io::Result<u32> {
    let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
    // SAFETY: getpeereid only writes the two ids it's given; `fd` is the caller's open socket.
    if unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(uid)
}

/// Linux has no getpeereid: the kernel's credentials for the peer (SO_PEERCRED).
#[cfg(target_os = "linux")]
pub fn peer_uid(fd: std::os::fd::RawFd) -> std::io::Result<u32> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt writes at most `len` bytes into `cred`; `fd` is the caller's open socket.
    let ok = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &raw mut len,
        )
    };
    if ok != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(cred.uid)
}

/// This process's effective user id.
#[cfg(unix)]
pub fn my_uid() -> u32 {
    // SAFETY: no arguments, can't fail.
    unsafe { libc::geteuid() }
}

/// Where a Trek process keeps its socket: `preferred` (in its data folder) when the path fits a
/// socket address, else a folder of this user's own under /tmp. Made only its user can enter.
#[cfg(unix)]
pub fn socket_dir(preferred: &Path, name: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, PermissionsExt as _};
    // sockaddr_un holds 104 bytes on macOS, the terminating NUL included.
    let fits = |dir: &Path| dir.join(name).as_os_str().len() < 100;
    let dir = if fits(preferred) {
        preferred.to_path_buf()
    } else {
        PathBuf::from(format!("/tmp/trek-{}", my_uid()))
    };
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let meta = std::fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || meta.uid() != my_uid() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("{} isn't a folder of this user's", dir.display()),
        ));
    }
    if meta.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

/// What a `trek-mcp` server needs to reach the Trek that started its agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    /// The socket's path, or the pipe's name on Windows.
    pub socket: PathBuf,
    pub token: String,
    pub session: String,
}

impl Client {
    /// From `ENV_*`, as Trek sets them for the session.
    pub fn from_env() -> Option<Client> {
        let var = |k| std::env::var(k).ok().filter(|v| !v.is_empty());
        Some(Client {
            socket: var(ENV_SOCKET)?.into(),
            token: var(ENV_TOKEN)?,
            session: var(ENV_SESSION)?,
        })
    }

    /// From an MCP server's environment as Trek hands it to a session (`(name, value)` pairs).
    pub fn from_pairs(env: &[(String, String)]) -> Option<Client> {
        let var = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        Some(Client {
            socket: var(ENV_SOCKET)?.into(),
            token: var(ENV_TOKEN)?,
            session: var(ENV_SESSION)?,
        })
    }

    /// Connect and introduce ourselves. The stream can be shut down from another thread (a
    /// clone of it) to give up on a call.
    pub fn connect(&self) -> Result<Connection, String> {
        let stream = Stream::connect(&self.socket).map_err(|e| {
            // On Windows, a pipe the client won't trust with the token (see `PipeStream::connect`).
            if cfg!(windows)
                && matches!(
                    e.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::InvalidInput
                )
            {
                format!("Didn't connect to Trek: {e}.")
            } else {
                format!("Trek isn't reachable ({e}). Is it still running?")
            }
        })?;
        let mut conn = Connection {
            reader: BufReader::new(stream.try_clone().map_err(|e| e.to_string())?),
            writer: stream,
            next: 0,
        };
        conn.send(&hello(&self.token, &self.session))?;
        let answer = conn.receive()?;
        match answer.get("error").and_then(Value::as_str) {
            Some(e) => Err(e.to_string()),
            None if answer.get("ok") == Some(&Value::Bool(true)) => Ok(conn),
            None => Err("Trek answered the hello with something unexpected".into()),
        }
    }

    /// One request on a connection of its own.
    pub fn call(&self, method: &str, params: &Value) -> Result<Value, String> {
        self.connect()?.call(method, params)
    }
}

/// What a wait that `trek-mcp` polls for itself (for a simulator's screen, an app's window) asks
/// Trek as it goes: whether the user has sent the thread a message its agent hasn't read yet.
/// Answered `{"wrote": bool}`.
pub const USER_WROTE: &str = "user_wrote";

/// What an agent is told of a wait of Trek's that ended because the user wrote.
pub const WAIT_CUT: &str = "The user has sent you a message, so this wait ended early. It comes next: read it first, then wait again if you still need to.";

/// Whether the user has written to the thread this server works for ([`USER_WROTE`]): a wait asks
/// between two looks, and ends if so. One with no way to ask (no channel, or Trek has gone) is
/// told no, and waits as long as it would have.
#[derive(Default)]
pub struct UserWrote {
    trek: Option<Client>,
    conn: Option<Connection>,
    /// After an ask that failed: when Trek is next asked.
    not_before: Option<std::time::Instant>,
}

impl UserWrote {
    /// How often a wait asks at the most.
    const EVERY: std::time::Duration = std::time::Duration::from_millis(500);
    /// How long Trek has to answer. It answers at once; a Trek that took the connection and says
    /// nothing mustn't hold a wait past its own end.
    const ANSWER: std::time::Duration = std::time::Duration::from_secs(2);
    /// How long after an ask that failed the next is made: a wait mustn't spend its time on a
    /// Trek that isn't there, or that doesn't answer.
    const AFTER_FAILING: std::time::Duration = std::time::Duration::from_secs(5);

    pub fn new(trek: Option<Client>) -> Self {
        Self {
            trek,
            conn: None,
            not_before: None,
        }
    }

    pub fn from_env() -> Self {
        Self::new(Client::from_env())
    }

    pub fn wrote(&mut self) -> bool {
        self.ask()
    }

    /// Whether the user has taken the computer back ([`COMPUTER_STOPPED`]). `None`: Trek is there
    /// and didn't say in time, so it isn't known. Unlike a wait's, this ask is made every time:
    /// a click mustn't go through because an earlier one went unanswered.
    pub fn took_computer(&mut self) -> Option<bool> {
        let Some(trek) = self.trek.clone() else {
            return Some(false);
        };
        let conn = self.conn.take();
        let (said, hears) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let ask = |conn: &mut Connection| conn.call(COMPUTER_STOPPED, &serde_json::json!({}));
            // A connection kept from before may be one Trek has closed: then a new one is asked.
            if let Some(mut conn) = conn
                && let Ok(v) = ask(&mut conn)
            {
                let _ = said.send(Some((conn, v)));
                return;
            }
            let answer =
                (trek.connect().ok()).and_then(|mut conn| ask(&mut conn).ok().map(|v| (conn, v)));
            let _ = said.send(answer);
        });
        match hears.recv_timeout(Self::ANSWER) {
            Ok(Some((conn, v))) => {
                self.conn = Some(conn);
                Some(v["stopped"] == Value::Bool(true))
            }
            // Trek has gone, and with it what was stopped.
            Ok(None) => Some(false),
            Err(_) => None,
        }
    }

    fn ask(&mut self) -> bool {
        let Some(trek) = self.trek.clone() else {
            return false;
        };
        let now = std::time::Instant::now();
        if self.not_before.is_some_and(|at| now < at) {
            return false;
        }
        let conn = self.conn.take();
        // Asked on a thread of its own, so that an answer that never comes can be given up on.
        let (said, hears) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let Some(mut conn) = conn.or_else(|| trek.connect().ok()) else {
                return;
            };
            let wrote = conn.call(USER_WROTE, &serde_json::json!({}));
            let _ = said.send((conn, wrote));
        });
        match hears.recv_timeout(Self::ANSWER) {
            Ok((conn, Ok(v))) => {
                self.conn = Some(conn);
                v["wrote"] == Value::Bool(true)
            }
            // The connection is dropped, and another made later.
            _ => {
                self.not_before = Some(std::time::Instant::now() + Self::AFTER_FAILING);
                false
            }
        }
    }

    /// Sleep for `time`, or until the user writes. True: they did.
    pub fn sleep(&mut self, time: std::time::Duration) -> bool {
        let until = std::time::Instant::now() + time;
        loop {
            if self.wrote() {
                return true;
            }
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return false;
            }
            std::thread::sleep(left.min(Self::EVERY));
        }
    }
}

pub struct Connection {
    reader: BufReader<Stream>,
    writer: Stream,
    next: u64,
}

impl Connection {
    /// A handle to the same connection, to shut it down from elsewhere.
    pub fn handle(&self) -> std::io::Result<Handle> {
        handle_of(&self.writer)
    }

    fn send(&mut self, v: &Value) -> Result<(), String> {
        self.writer
            .write_all(encode(v).as_bytes())
            .map_err(|e| format!("Lost the connection to Trek: {e}"))
    }

    fn receive(&mut self) -> Result<Value, String> {
        let line = read_frame(&mut self.reader, MAX_FRAME)
            .map_err(|e| format!("Lost the connection to Trek: {e}"))?;
        let line = line.ok_or("Trek closed the connection")?;
        serde_json::from_str(&line).map_err(|e| format!("Trek sent something that isn't JSON: {e}"))
    }

    pub fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        self.send(&request(id, method, params))?;
        let mut answer = self.receive()?;
        if answer.get("id").and_then(Value::as_u64) != Some(id) {
            return Err("Trek answered another request".into());
        }
        // Trek wants to hear that this one arrived. Where it can't be told, it tells the agent
        // again in a message, which is the better of the two mistakes.
        if answer.get("ack") == Some(&Value::Bool(true)) {
            let _ = self.send(&ack(&id.into()));
        }
        if let Some(e) = answer.get("error") {
            return Err(e
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| e.to_string()));
        }
        // Moved out, not copied: a page's text or a thread's transcript can be large.
        match answer.get_mut("result") {
            Some(r) => Ok(r.take()),
            None => Err("Trek's answer has no result".into()),
        }
    }
}

/// How an agent picks the effort for work it hands out: by the job, since its own was picked for
/// another one.
const EFFORT: &str = "Pick it for this job, not from your own: low for lookups and mechanical edits, medium for most work, high or xhigh for hard debugging, design or careful review. Default: this thread's.";

/// The orchestration tools: `(name, description, input schema)`, as `trek-mcp orchestrate`
/// lists them. Trek checks the arguments itself (`trek-mcp` passes them on as they are).
pub fn tools() -> Vec<(&'static str, &'static str, Value)> {
    let id = json!({ "type": "object", "properties": { "id": { "type": "string", "description": "The sub-agent's id, as delegate_task returned it." } }, "required": ["id"] });
    vec![
        (
            "list_models",
            "The agents, models and reasoning efforts Trek can run now, for delegate_task: every provider the user set up in Trek, not only yours. An agent with many models shows a few and how many `more` it has: `agent` or `find` lists them. Also how deep this thread is among sub-agents and how many it may run at once.",
            json!({
                "type": "object",
                "properties": {
                    "agent": { "type": "string", "description": "Only this agent's, by key or name." },
                    "find": { "type": "string", "description": "Only models with these words in their id or name." }
                }
            }),
        ),
        (
            "delegate_task",
            "Start a sub-agent: a child thread in Trek that does one task with the agent, model and effort you choose (any that list_models offers, from any provider), in this thread's folder. It sees only your prompt, not this conversation: give it the goal, the files that matter, what you know and what you want back. mode \"advise\" (the default) runs it read-only, to review, research or recommend; \"implement\" lets it change files, with this thread's access level. wait=true returns its final answer (after timeout_seconds, its id with status \"running\" instead); wait=false returns its id at once and Trek sends you its result in a message when it finishes, so end your turn rather than polling, or collect it with task_result wait=true. Each call starts a new sub-agent: for another round, call delegate_task again with the brief, the findings so far and any open objections.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "A few words naming the task, shown to the user, e.g. \"Review the cache design\"." },
                    "prompt": { "type": "string", "description": "The complete task for the sub-agent." },
                    "agent": { "type": "string", "description": "Agent key from list_models, e.g. \"codex\" or \"claude-code\". Defaults to this thread's agent." },
                    "model": { "type": "string", "description": "Model id or name from list_models. Defaults to this thread's model (the agent's own default when the sub-agent is another agent)." },
                    "effort": { "type": "string", "enum": ["off", "minimal", "low", "medium", "high", "xhigh", "max"], "description": EFFORT },
                    "mode": { "type": "string", "enum": ["advise", "implement"], "description": "advise: read-only review or research (default). implement: may change files." },
                    "wait": { "type": "boolean", "description": "Wait for the result (true) or return at once and be woken with it (false, the default)." },
                    "timeout_seconds": { "type": "integer", "minimum": 10, "maximum": 1800, "description": "With wait=true, how long to wait before returning \"running\" (default 600; some agents' tool calls can't wait that long, and get \"running\" sooner). The sub-agent keeps going." }
                },
                "required": ["title", "prompt"]
            }),
        ),
        (
            "task_status",
            "How a sub-agent you started is doing (running, needs approval, done, failed or cancelled), how long it has run, and a preview of its answer once done.",
            id.clone(),
        ),
        (
            "task_result",
            "A sub-agent's final answer in full (very long answers are cut short). wait=true blocks until it finishes (after timeout_seconds it returns its status \"running\" instead): start several with delegate_task wait=false, then collect each with task_result wait=true while they run side by side. An answer read here isn't sent to you again.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The sub-agent's id, as delegate_task returned it." },
                    "wait": { "type": "boolean", "description": "Wait for it to finish. Default false: answer at once." },
                    "timeout_seconds": { "type": "integer", "minimum": 10, "maximum": 1800, "description": "With wait=true, how long to wait before returning \"running\" (default 600). The sub-agent keeps going." }
                },
                "required": ["id"]
            }),
        ),
        (
            "cancel_task",
            "Stop a sub-agent you started. Its thread stays, for the user to read.",
            id,
        ),
        (
            "start_thread",
            "Start a new thread of the user's own in Trek: it shows in their sidebar, runs on its own, and is theirs to read, steer and finish. Use it for separate work the user will follow by itself (another feature, a long investigation, work in another project), not for an answer you need back (that's delegate_task). It sees only your prompt, so make it self-contained; it runs with this thread's access level at most. Returns its id. With notify (the default) Trek sends you a message when it finishes, fails or needs the user's approval, so end your turn rather than polling; thread_status / read_thread follow it meanwhile, and send_to_thread sends it more.",
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "description": "The thread's first message: the whole task, complete on its own." },
                    "title": { "type": "string", "description": "A few words naming it in the sidebar, e.g. \"Migrate the billing tests\". Defaults to one written from the prompt." },
                    "agent": { "type": "string", "description": "Agent key from list_models. Defaults to this thread's agent." },
                    "model": { "type": "string", "description": "Model id or name from list_models. Defaults to this thread's model (the agent's own default when it's another agent)." },
                    "effort": { "type": "string", "enum": ["off", "minimal", "low", "medium", "high", "xhigh", "max"], "description": EFFORT },
                    "project": { "type": "string", "description": "Another project Trek knows, by name or folder path (list_threads with projects lists them). Defaults to this thread's project." },
                    "machine": { "type": "string", "description": "Run it on another computer paired with Trek, by name or id (from list_threads); project, worktree, agent and model are then that computer's." },
                    "worktree": { "type": "boolean", "description": "Run it in a new git worktree of its own (on a new branch), so its changes stay apart from this checkout's. Default false: it works in the project's folder." },
                    "notify": { "type": "boolean", "description": "Wake you with a message when it finishes, fails or needs the user (true, the default), and again after each send_to_thread. false: follow it yourself with thread_status / read_thread." }
                },
                "required": ["prompt"]
            }),
        ),
        (
            "handoff",
            "Hand this work over to a fresh thread when this conversation's context is running out (or the rest is better done by another agent or model). Write a short brief: the goal, where things stand and how you checked, decisions made and why, the files that matter, and the next step. The new thread also gets this thread's id and transcript to search, so point to exact errors, outputs and code there rather than copying them. Trek starts the new thread in this thread's folder with the brief as its first message, links the two, and shows the user the new one. After a successful handoff, end your turn: don't carry on with the work here.",
            json!({
                "type": "object",
                "properties": {
                    "brief": { "type": "string", "description": "Goal, state, decisions, files, next step." },
                    "title": { "type": "string", "description": "A few words naming the new thread. Defaults to this thread's title." },
                    "agent": { "type": "string", "description": "Agent key from list_models, to continue with another agent. Defaults to this thread's agent." },
                    "model": { "type": "string", "description": "Model id or name from list_models. Defaults to this thread's model." },
                    "effort": { "type": "string", "enum": ["off", "minimal", "low", "medium", "high", "xhigh", "max"], "description": "Reasoning effort. Defaults to this thread's effort." }
                },
                "required": ["brief"]
            }),
        ),
        (
            "list_threads",
            "The threads you started (start_thread) or handed off to (handoff), and your running sub-agents (`sub_agent`: follow those with task_status). Working ones first, then waiting on the user, paused, interrupted or failed in the last day and the latest finished; `counts` has all, by status; `machines`, the computers paired with Trek.",
            json!({
                "type": "object",
                "properties": {
                    "scope": { "type": "string", "enum": ["mine", "project", "all"], "description": "mine, the default, is as above. If the user allows it, project: every thread of this project, latest first; all: every project's." },
                    "archived": { "type": "boolean", "description": "The archived ones instead." },
                    "status": { "type": "string", "enum": ["live", "working", "waiting", "paused", "interrupted", "failed", "finished", "all"], "description": "Only these. live, the default for mine, is as above." },
                    "find": { "type": "string", "description": "Any, however old, with these words in the title or branch." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "At most this many (default 30). Set, it fills up with finished ones." },
                    "projects": { "type": "boolean", "description": "Also the projects Trek knows, on each computer, for start_thread." }
                }
            }),
        ),
        (
            "thread_status",
            "How a thread is doing: working, waiting_for_approval (on the user), paused (at a usage limit), interrupted (cut off when Trek closed), finished or failed; and a preview of its last answer.",
            json!({ "type": "object", "properties": { "id": { "type": "string", "description": "Its id, from start_thread, handoff or list_threads." } }, "required": ["id"] }),
        ),
        (
            "read_thread",
            "A thread's last answer in full (very long answers are cut short); transcript_read with thread reads what came before. wait=true blocks until it has finished or needs the user (after timeout_seconds it returns its status \"working\" instead).",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Its id, from start_thread, handoff or list_threads." },
                    "wait": { "type": "boolean", "description": "Wait for it to finish. Default false: answer at once." },
                    "timeout_seconds": { "type": "integer", "minimum": 10, "maximum": 1800, "description": "With wait=true, how long to wait (default 600). The thread keeps going." }
                },
                "required": ["id"]
            }),
        ),
        (
            "send_to_thread",
            "Send a message to a thread you started, or, if the user allows it, to another (list_threads' scope) with no more access than this one. If it's working, its agent reads the message at its next step, in the running turn (some agents take none mid-turn: then it waits for the turn's end). The result says what happened. None goes while it waits on the user's approval.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Its id, from start_thread or list_threads." },
                    "prompt": { "type": "string", "description": "The message." },
                    "when": { "type": "string", "enum": ["now", "after_turn", "stop_first"], "description": "If it's working: now (default) joins the running turn; after_turn waits for its end, for separate work to do next; stop_first, for a thread you started, stops the turn, then sends: for \"stop doing that\"." }
                },
                "required": ["id", "prompt"]
            }),
        ),
        (
            SECRET_TOOL,
            "Ask the user for a token, password or API key through a private card in Trek. Use this instead of asking in chat, so the value stays out of the conversation. They type it into a masked field; Trek saves it to a private file and returns only the file's path, and you read it inside a command (`$(cat <path>)`). Never print it or write it into a tracked file. If they decline, carry on without it.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "What it is, as an environment variable would be named, like GITHUB_TOKEN." },
                    "why": { "type": "string", "description": "What you need it for, in a sentence the user can decide on." }
                },
                "required": ["name", "why"],
                "additionalProperties": false
            }),
        ),
        (
            LIST_SECRETS,
            "The password managers the user connected in Trek and the secret references this project used (op://vault/item/field, keychain://NAME, bw://item/field, bws://<id>). Never values.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
        (
            RUN_WITH_SECRETS,
            if cfg!(windows) {
                // What Trek runs goes through cmd.exe there (`trek_core::secrets::run`).
                "Run a cmd.exe command line with secrets in its environment, unseen: after the user's yes, Trek fetches each reference, runs the command and returns its output with the values taken out. Use it whenever a command needs a token or password; write %NAME% in the command."
            } else {
                "Run a shell command with secrets in its environment, unseen: after the user's yes, Trek fetches each reference, runs the command and returns its output with the values taken out. Use it whenever a command needs a token or password; write $NAME in the command."
            },
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "The shell command line." },
                    "env": { "type": "object", "additionalProperties": { "type": "string" }, "description": "NAME → reference, e.g. {\"STRIPE_KEY\": \"op://Dev/Stripe/key\"}." },
                    "why": { "type": "string", "description": "What it's for, for the user." },
                    "cwd": { "type": "string" },
                    "timeout_seconds": { "type": "integer", "minimum": 1, "maximum": 600 }
                },
                "required": ["command", "env", "why"],
                "additionalProperties": false
            }),
        ),
        (
            USE_SECRET,
            "Only where run_with_secrets can't work: after the user's yes, the secret's value in a private file, deleted when this turn ends. You get its path; never print it.",
            json!({
                "type": "object",
                "properties": {
                    "reference": { "type": "string" },
                    "why": { "type": "string", "description": "What it's for, for the user." },
                    "as": { "type": "string", "enum": ["file"] }
                },
                "required": ["reference", "why"],
                "additionalProperties": false
            }),
        ),
        (
            "transcript_search",
            "Search this thread's whole transcript (messages, tool calls, full results, word for word) for lines matching query. Returns the latest matches with line numbers.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words all on one line (any case), or a regex with regex true." },
                    "regex": { "type": "boolean" },
                    "context": { "type": "integer", "description": "Lines around each match (default 2)." },
                    "max": { "type": "integer", "description": "Most matches (default 20)." },
                    "thread": { "type": "string", "description": "Another thread's id: in this project, or any if the user allows it." }
                },
                "required": ["query"]
            }),
        ),
        (
            "transcript_read",
            "Read transcript lines by number (at most 400). Without start, the latest.",
            json!({
                "type": "object",
                "properties": {
                    "start": { "type": "integer" },
                    "end": { "type": "integer" },
                    "thread": { "type": "string", "description": "Another thread's id: in this project, or any if the user allows it." }
                }
            }),
        ),
    ]
}

/// The tools' names, as `tools` lists them.
pub const TOOL_NAMES: [&str; 17] = [
    "list_models",
    "delegate_task",
    "task_status",
    "task_result",
    "cancel_task",
    "start_thread",
    "handoff",
    "list_threads",
    "thread_status",
    "read_thread",
    "send_to_thread",
    SECRET_TOOL,
    LIST_SECRETS,
    RUN_WITH_SECRETS,
    USE_SECRET,
    "transcript_search",
    "transcript_read",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frames_are_lines_with_a_size_limit() {
        let mut r = Cursor::new(b"{\"a\":1}\n{\"b\":2}\nlast".to_vec());
        assert_eq!(
            read_frame(&mut r, 64).unwrap().as_deref(),
            Some("{\"a\":1}")
        );
        assert_eq!(
            read_frame(&mut r, 64).unwrap().as_deref(),
            Some("{\"b\":2}")
        );
        assert_eq!(
            read_frame(&mut r, 64).unwrap().as_deref(),
            Some("last"),
            "a last frame without its newline still counts"
        );
        assert_eq!(read_frame(&mut r, 64).unwrap(), None);
        let mut long = Cursor::new(vec![b'x'; 100]);
        assert!(read_frame(&mut long, 64).is_err());
        // Exactly the limit, newline after it, is fine.
        let mut edge = Cursor::new([vec![b'y'; 64], vec![b'\n']].concat());
        assert_eq!(
            read_frame(&mut edge, 64).unwrap().map(|l| l.len()),
            Some(64)
        );
        let mut bad = Cursor::new(vec![0xff, 0xfe, b'\n']);
        assert!(read_frame(&mut bad, 64).is_err());
        assert!(
            encode(&json!({"x": "a\nb"})).ends_with("}\n")
                && encode(&json!({"x": "a\nb"})).matches('\n').count() == 1,
            "newlines inside strings are escaped"
        );
    }

    #[test]
    fn hello_round_trips() {
        let h = hello("tok", "ses");
        assert_eq!(parse_hello(&h), Some((VERSION, "tok", "ses")));
        assert_eq!(parse_hello(&json!({"hello": {"token": "t"}})), None);
        assert_eq!(parse_hello(&json!({"id": 1})), None);
    }

    #[test]
    fn tokens_are_random_and_compared_whole() {
        let (a, b) = (token().unwrap(), token().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(same_secret(&a, &a.clone()));
        assert!(!same_secret(&a, &b));
        assert!(!same_secret(&a, &a[..63]));
        assert!(!same_secret("", "x"));
    }

    #[test]
    fn clients_come_from_the_session_environment() {
        let env = vec![
            (ENV_SOCKET.to_string(), "/tmp/s.sock".to_string()),
            (ENV_TOKEN.into(), "t".into()),
            (ENV_SESSION.into(), "s".into()),
        ];
        assert_eq!(
            Client::from_pairs(&env),
            Some(Client {
                socket: "/tmp/s.sock".into(),
                token: "t".into(),
                session: "s".into()
            })
        );
        assert_eq!(Client::from_pairs(&env[..2]), None);
    }

    #[test]
    fn tool_schemas_are_objects_with_their_required_fields() {
        let tools = tools();
        let names: Vec<&str> = tools.iter().map(|t| t.0).collect();
        assert_eq!(names, TOOL_NAMES);
        for (name, description, schema) in &tools {
            assert_eq!(schema["type"], "object", "{name}");
            assert!(description.len() > 40, "{name} says what it does");
            for req in schema["required"].as_array().into_iter().flatten() {
                assert!(
                    schema["properties"].get(req.as_str().unwrap()).is_some(),
                    "{name}: {req} is described"
                );
            }
        }
        let delegate = &tools[1].2;
        assert_eq!(delegate["required"], json!(["title", "prompt"]));
        assert_eq!(
            delegate["properties"]["mode"]["enum"],
            json!(["advise", "implement"])
        );
        let schema = |name: &str| {
            tools
                .iter()
                .find(|t| t.0 == name)
                .map(|t| t.2.clone())
                .unwrap()
        };
        assert_eq!(schema("start_thread")["required"], json!(["prompt"]));
        assert_eq!(
            schema("start_thread")["properties"]["worktree"]["type"],
            "boolean"
        );
        assert_eq!(
            schema("start_thread")["properties"]["notify"]["type"],
            "boolean"
        );
        assert!(
            schema("start_thread")["properties"]
                .get("project")
                .is_some()
        );
        assert_eq!(
            schema("start_thread")["properties"]["machine"]["type"],
            "string"
        );
        assert_eq!(schema("handoff")["required"], json!(["brief"]));
        for name in ["thread_status", "read_thread"] {
            assert_eq!(schema(name)["required"], json!(["id"]), "{name}");
        }
        assert_eq!(
            schema("send_to_thread")["required"],
            json!(["id", "prompt"])
        );
        assert_eq!(
            schema("read_thread")["properties"]["wait"]["type"],
            "boolean"
        );
        assert_eq!(schema("transcript_search")["required"], json!(["query"]));
        assert!(schema("transcript_read").get("required").is_none());
        assert!(TRANSCRIPT_TOOLS.iter().all(|t| TOOL_NAMES.contains(t)));
        // Every agent gets these two: their descriptions stay short.
        for name in TRANSCRIPT_TOOLS {
            let (_, description, schema) = tools.iter().find(|t| t.0 == name).unwrap();
            assert!(
                description.len() + schema.to_string().len() < 1_000,
                "{name}: {}",
                description.len() + schema.to_string().len()
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_pipe_s_name_says_whose_it_is() {
        use std::path::Path;
        let name = pipe_name(3).unwrap();
        assert_eq!(windows::named_for(&name), Some(std::process::id()));
        assert_ne!(name, pipe_name(3).unwrap(), "random in part");
        assert_eq!(
            windows::named_for(Path::new(&windows::name_for(1234, 0, "ab12"))),
            Some(1234)
        );
        for other in [
            r"\\.\pipe\trek-ipc-x-1-ab",
            r"\\.\pipe\trek-12-0-",
            r"\\.\pipe\trek-12-x-ab",
            r"\\.\pipe\other-12-0-ab",
            "/tmp/trek-12-0.sock",
        ] {
            assert_eq!(windows::named_for(Path::new(other)), None, "{other}");
        }
        let err = Stream::connect(r"\\.\pipe\not-trek").err().unwrap();
        assert_eq!(
            err.kind(),
            std::io::ErrorKind::InvalidInput,
            "refused without opening it: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn long_socket_paths_move_to_a_short_private_folder() {
        let deep = std::env::temp_dir()
            .join("trek-ipc-test")
            .join("x".repeat(90));
        let dir = socket_dir(&deep, "trek-1.sock").unwrap();
        assert!(dir.join("trek-1.sock").as_os_str().len() < 100);
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let short = std::env::temp_dir().join(format!("trek-ipc-short-{}", std::process::id()));
        assert_eq!(socket_dir(&short, "t.sock").unwrap(), short);
        let _ = std::fs::remove_dir_all(short);
    }

    #[cfg(unix)]
    #[test]
    fn a_client_talks_to_a_server_over_a_socket() {
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("trek-ipc-c-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                assert_eq!(
                    peer_uid(std::os::fd::AsRawFd::as_raw_fd(&stream)).unwrap(),
                    my_uid()
                );
                let mut r = BufReader::new(stream.try_clone().unwrap());
                let mut w = stream;
                let h: Value =
                    serde_json::from_str(&read_frame(&mut r, MAX_FRAME).unwrap().unwrap()).unwrap();
                let (_, token, _) = parse_hello(&h).unwrap();
                if token != "good" {
                    w.write_all(encode(&json!({"error": "bad token"})).as_bytes())
                        .unwrap();
                    continue;
                }
                w.write_all(encode(&json!({"ok": true})).as_bytes())
                    .unwrap();
                let req: Value =
                    serde_json::from_str(&read_frame(&mut r, MAX_FRAME).unwrap().unwrap()).unwrap();
                let echo = req["params"].clone();
                w.write_all(
                    encode(&reply(
                        &req["id"],
                        if req["method"] == "echo" {
                            Ok(echo)
                        } else {
                            Err("no such method".into())
                        },
                    ))
                    .as_bytes(),
                )
                .unwrap();
            }
        });
        let bad = Client {
            socket: path.clone(),
            token: "bad".into(),
            session: "s".into(),
        };
        assert_eq!(bad.call("echo", &json!({})).unwrap_err(), "bad token");
        let good = Client {
            socket: path.clone(),
            token: "good".into(),
            session: "s".into(),
        };
        assert_eq!(
            good.call("echo", &json!({"x": 1})).unwrap(),
            json!({"x": 1})
        );
        server.join().unwrap();
        let gone = Client {
            socket: dir.join("nothing.sock"),
            token: "t".into(),
            session: "s".into(),
        };
        assert!(
            gone.call("echo", &json!({}))
                .unwrap_err()
                .contains("isn't reachable")
        );

        // A Trek that doesn't answer isn't taken to say the computer may be used; one that has
        // gone can't have been told to stop it.
        let quiet = dir.join("quiet.sock");
        let silent = UnixListener::bind(&quiet).unwrap();
        let mut asks = UserWrote::new(Some(Client {
            socket: quiet.clone(),
            token: "t".into(),
            session: "s".into(),
        }));
        assert_eq!(asks.took_computer(), None);
        assert!(
            asks.not_before.is_none(),
            "the next click is asked about too"
        );
        drop(silent);
        let _ = std::fs::remove_file(quiet);
        assert_eq!(asks.took_computer(), Some(false));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// One ask that fails isn't the last: the watcher asks again, though not at once.
    #[test]
    fn a_failed_ask_doesnt_end_the_asking() {
        let gone = Client {
            socket: std::env::temp_dir().join("trek-nobody-there.sock"),
            token: "t".into(),
            session: "s".into(),
        };
        let mut asks = UserWrote::new(Some(gone));
        assert!(!asks.wrote());
        assert!(asks.trek.is_some(), "it gave up for good");
        assert!(asks.not_before.is_some(), "it would ask again at once");
    }
}
