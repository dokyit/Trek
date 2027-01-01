//! What a hosted provider hears while a message is typed (`direct/head_start.rs`), seen from the
//! network: sessions run as Trek runs them, through a proxy on this computer that keeps every byte
//! and passes nothing on. Nothing reaches a provider.
//!
//! One test: the proxy is set in the process's environment, before anything reads it.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use trek_agents::direct_harness::{DirectOptions, run_with};
use trek_agents::{AgentEvent, Command, SessionConfig};
use trek_core::catalog::{DIRECT_PROVIDERS, DirectProvider, direct_provider};
use trek_core::{AgentId, Effort, HandHolding};

const DRAFT: &str = "the words of an unsent draft";

/// What each connection to the proxy sent, as it came.
type Heard = Arc<Mutex<Vec<Vec<u8>>>>;

/// Answers a plain request with 400 (which no session tries again), and says yes to a tunnel, so
/// that what the client sends into it is seen too.
fn proxy() -> (String, Heard) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let heard = Heard::default();
    let all = heard.clone();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let mut all_now = all.lock().unwrap();
            all_now.push(vec![]);
            let (at, all) = (all_now.len() - 1, all.clone());
            std::thread::spawn(move || keep(socket.unwrap(), at, all));
        }
    });
    (url, heard)
}

fn keep(mut socket: TcpStream, at: usize, all: Heard) {
    let mut buf = [0u8; 65536];
    let mut answered = 0;
    while let Ok(n) = socket.read(&mut buf)
        && n > 0
    {
        let so_far = {
            let mut all = all.lock().unwrap();
            all[at].extend_from_slice(&buf[..n]);
            String::from_utf8_lossy(&all[at]).to_string()
        };
        let requests = so_far.matches("\r\n\r\n").count();
        let answer: &[u8] = match so_far.starts_with("CONNECT ") {
            true => b"HTTP/1.1 200 Connected\r\n\r\n",
            false => b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n",
        };
        // A tunnel is said yes to once; what comes after is the client's TLS.
        while answered < requests && !(answered == 1 && so_far.starts_with("CONNECT ")) {
            socket.write_all(answer).unwrap();
            answered += 1;
        }
    }
}

fn texts(heard: &Heard) -> Vec<String> {
    let heard = heard.lock().unwrap();
    (heard.iter())
        .map(|b| String::from_utf8_lossy(b).to_string())
        .collect()
}

struct Session {
    commands: async_channel::Sender<Command>,
    events: async_channel::Receiver<AgentEvent>,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

fn start(provider: DirectProvider, base_url: Option<&str>, key: Option<&str>) -> Session {
    let config = SessionConfig {
        agent: AgentId::Direct(provider.id.into()),
        cwd: std::env::temp_dir(),
        model: Some("m".into()),
        effort: Effort::Off,
        hand_holding: HandHolding::Supervised,
        plan: false,
        read_only: true,
        resume: None,
        resume_at: None,
        fork: false,
        recap: None,
        fast: None,
        mcp_servers: vec![],
        instructions: None,
        read_dirs: vec![],
        claude_extra_tools: false,
        compact_claude_at: None,
        script: false,
        transcript: None,
        bot: None,
        ignore_project_config: true,
    };
    // `connect_early` is left as Trek's own sessions have it: what decides is what's tested.
    let options = DirectOptions {
        api_key: Some(key.map(str::to_string)),
        provider: Some(provider),
        base_url: base_url.map(str::to_string),
        ..Default::default()
    };
    let (commands, commands_rx) = async_channel::unbounded();
    let (events_tx, events) = async_channel::unbounded();
    let task = tokio::spawn(run_with(config, options, commands_rx, events_tx));
    Session {
        commands,
        events,
        task,
    }
}

impl Session {
    /// The user types for a moment: the session is there, and is told so (`Command::Warm`).
    async fn typing(&self) {
        let started = tokio::time::timeout(Duration::from_secs(20), async {
            let next = async || self.events.recv().await.expect("the session is running");
            while !matches!(next().await, AgentEvent::Started { .. }) {}
        });
        started.await.expect("a session started");
        for _ in 0..3 {
            self.commands.send(Command::Warm).await.unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn send_the_draft(&self) {
        let text = DRAFT.to_string();
        let images = vec![];
        let sent = self.commands.send(Command::Prompt { text, images });
        sent.await.unwrap();
    }

    async fn end(self) {
        let _ = self.commands.send(Command::Shutdown).await;
        let ended = tokio::time::timeout(Duration::from_secs(20), self.task).await;
        ended.expect("the session ends").unwrap().unwrap();
    }
}

/// Waits for `what` among everything heard.
async fn wait_for(heard: &Heard, what: impl Fn(&str) -> bool, why: &str) {
    let from = Instant::now();
    while !texts(heard).iter().any(|t| what(t)) {
        assert!(from.elapsed().as_secs() < 20, "{why}: {:?}", texts(heard));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[test]
fn a_provider_hears_no_key_and_no_words_before_send() {
    let (url, heard) = proxy();
    // SAFETY: this process's only test, and no thread of its reads the environment yet.
    unsafe {
        for name in ["ALL_PROXY", "all_proxy", "http_proxy", "https_proxy"] {
            std::env::remove_var(name);
        }
        std::env::remove_var("no_proxy");
        std::env::set_var("HTTP_PROXY", &url);
        std::env::set_var("HTTPS_PROXY", &url);
        std::env::set_var("NO_PROXY", "offline.invalid");
    }
    let data = std::env::temp_dir().join(format!("trek-early-connection-{}", std::process::id()));
    trek_core::paths::isolate(data.clone());
    let key = format!("made-up-{}", std::process::id());
    trek_core::runtime().block_on(async {
        for provider in DIRECT_PROVIDERS.iter().filter(|p| p.needs_key()) {
            // At its real address: a tunnel to it, then TLS's first message, in the clear but for
            // nothing of the user's.
            heard.lock().unwrap().clear();
            let s = start(*provider, None, Some(&key));
            s.typing().await;
            wait_for(&heard, |t| t.contains('\u{16}'), provider.id).await;
            let host = provider.base_url.split('/').nth(2).unwrap();
            for t in texts(&heard) {
                assert!(t.starts_with(&format!("CONNECT {host}:443 ")), "{t}");
                assert!(!t.contains(&key) && !t.contains(DRAFT), "{t}");
            }
            s.end().await;

            // At a hosted address without TLS, where all of it can be read.
            heard.lock().unwrap().clear();
            let s = start(*provider, Some("http://hosted.example.com/v1"), Some(&key));
            s.typing().await;
            wait_for(&heard, |t| t.ends_with("\r\n\r\n"), provider.id).await;
            let early = texts(&heard);
            assert_eq!(early.len(), 1, "one connection: {early:?}");
            assert_eq!(early[0].matches("HTTP/1.1").count(), 1, "{early:?}");
            assert!(early[0].starts_with("HEAD http://hosted.example.com/v1"));
            let mut headers: Vec<&str> = (early[0].lines().skip(1))
                .filter_map(|l| Some(l.split_once(':')?.0))
                .collect();
            headers.sort_unstable();
            assert_eq!(headers, ["accept", "host"], "{early:?}");
            assert!(!early[0].contains(&key));
            // The same session's message does carry both: the proxy would have seen them.
            s.send_the_draft().await;
            wait_for(&heard, |t| t.contains(DRAFT), "the message").await;
            assert!(texts(&heard).iter().any(|t| t.contains(&key)));
            s.end().await;
        }

        // A server the user added, and one on their own network: nothing until the message.
        let deepseek = *direct_provider("deepseek").unwrap();
        let custom = DirectProvider {
            id: "custom-0a1b2c3d",
            base_url: "http://models.example.com/v1",
            ..deepseek
        };
        for (provider, base_url) in [(custom, None), (deepseek, Some("http://10.255.0.9/v1"))] {
            heard.lock().unwrap().clear();
            let s = start(provider, base_url, Some(&key));
            s.typing().await;
            assert!(texts(&heard).is_empty(), "{:?}", texts(&heard));
            s.send_the_draft().await;
            wait_for(&heard, |t| t.contains(DRAFT), "the message").await;
            s.end().await;
        }

        // No key saved: there's no session, and nothing is opened.
        heard.lock().unwrap().clear();
        let s = start(deepseek, Some("http://hosted.example.com/v1"), None);
        assert!(s.task.await.unwrap().is_err());
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(texts(&heard).is_empty(), "{:?}", texts(&heard));

        // Offline, the provider's name leads nowhere: the session is ready all the same, says
        // nothing of it, and ends when asked.
        let s = start(deepseek, Some("http://offline.invalid/v1"), Some(&key));
        s.typing().await;
        while let Ok(e) = s.events.try_recv() {
            assert!(
                !matches!(e, AgentEvent::Error(_) | AgentEvent::Notice(_)),
                "{e:?}"
            );
        }
        s.end().await;
        assert!(texts(&heard).is_empty(), "{:?}", texts(&heard));
    });
    let _ = std::fs::remove_dir_all(data);
}
