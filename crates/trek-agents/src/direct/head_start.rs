//! What a session gets ready while the user types, so their message finds it done: the connection
//! to a hosted provider, or a local model in memory with the part of the prompt that's the same
//! for every message already read. (The session itself starts then too: its key, the project's
//! instructions, `git`'s branch.)
//!
//! Nothing here has a word of the draft or of the thread in it, and nothing costs anything:
//! - a hosted provider gets a `HEAD` with no key and no body, which only opens the connection the
//!   message goes on (its name looked up, TCP, TLS). It's asked for no answer;
//! - Ollama on the user's own computer or network loads the model, and in a session with no
//!   message yet reads Trek's system prompt and tools. Never for a model Ollama passes on to its
//!   cloud (`runs_here`);
//! - any other server, the user's own endpoints among them, hears nothing: behind one may be a
//!   paid API, or a machine that's started, and billed, by whatever reaches it.

use super::{Command, keep_command};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use trek_core::catalog::DirectProvider;
use trek_core::custom_endpoint::is_private_host;

/// A connection unused for this long is asked for again: `reqwest` keeps one for 90 s, a server
/// may keep it for less.
const CONNECTION_FRESH: Duration = Duration::from_secs(45);
/// Ollama lets go of a model after 5 minutes without a request.
const MODEL_FRESH: Duration = Duration::from_secs(4 * 60);
/// The longest a message waits for a model that's still loading before it's sent all the same.
const LOAD_LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Connection,
    /// A model Ollama runs.
    Model,
    Nothing,
}

pub(super) struct HeadStart {
    kind: Kind,
    /// When the connection or the model was last used, or made ready.
    used: Option<Instant>,
    /// The model that was for: another picked since has had nothing done for it.
    model: String,
    under_way: Option<tokio::task::JoinHandle<()>>,
}

impl HeadStart {
    /// For a session with `provider` at `url`. `connect`: open connections (`None`: to the hosted
    /// providers Trek knows, not to an address or an endpoint of the user's own).
    pub(super) fn new(provider: &DirectProvider, url: &str, connect: Option<bool>) -> Self {
        let own = reqwest::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(is_private_host))
            .unwrap_or(true);
        let kind = match connect {
            Some(false) => Kind::Nothing,
            Some(true) => Kind::Connection,
            None if provider.id == "ollama" && own => Kind::Model,
            None if own || provider.local || provider.is_custom() => Kind::Nothing,
            None => Kind::Connection,
        };
        HeadStart {
            kind,
            used: None,
            model: String::new(),
            under_way: None,
        }
    }

    /// The user is typing. `first`: the request a first message would make, without the message,
    /// asked for only when it's of use (a session with messages has its own words in the model's
    /// cache: reading another prompt would push them out).
    pub(super) fn begin(
        &mut self,
        client: &reqwest::Client,
        url: &str,
        model: &str,
        first: impl FnOnce() -> Option<Value>,
    ) {
        let fresh = match self.kind {
            Kind::Connection => CONNECTION_FRESH,
            Kind::Model => MODEL_FRESH,
            Kind::Nothing => return,
        };
        let same = self.kind != Kind::Model || self.model == model;
        if same && self.used.is_some_and(|at| at.elapsed() < fresh) {
            return;
        }
        self.used(model);
        let (client, url, model) = (client.clone(), url.to_string(), model.to_string());
        let work = match self.kind {
            Kind::Model => {
                let first = first();
                tokio::spawn(async move {
                    let _ =
                        tokio::time::timeout(LOAD_LIMIT, load(&client, &url, &model, first)).await;
                })
            }
            _ => tokio::spawn(async move {
                let ask = client.head(url).timeout(Duration::from_secs(10));
                let _ = ask.send().await;
            }),
        };
        if let Some(before) = self.under_way.replace(work) {
            before.abort();
        }
    }

    /// A turn with `model` ended: what it used is fresh.
    pub(super) fn used(&mut self, model: &str) {
        self.used = Some(Instant::now());
        self.model = model.to_string();
    }

    /// Before a message goes to `model`: a model still loading is waited for, as the message would wait for
    /// it itself (sent now, a server with room for two would read the same prompt twice). A
    /// connection isn't: the request opens its own if this one isn't up first.
    pub(super) async fn finish(
        &mut self,
        model: &str,
        commands: &async_channel::Receiver<Command>,
        kept: &mut VecDeque<Command>,
        shutdown: &mut bool,
    ) -> Result<()> {
        if self.kind != Kind::Model {
            return Ok(());
        }
        if self.model != model
            && let Some(other) = self.under_way.take()
        {
            other.abort();
        }
        while let Some(work) = &mut self.under_way {
            tokio::select! {
                biased;
                cmd = commands.recv() => keep_command(cmd, kept, shutdown)?,
                _ = work => self.under_way = None,
            }
        }
        Ok(())
    }
}

impl Drop for HeadStart {
    /// The session went with no message sent (another model picked, say): so does its loading.
    fn drop(&mut self) {
        if let Some(work) = &self.under_way {
            work.abort();
        }
    }
}

/// Whether Ollama runs `model` itself, by what `/api/show` said of it: one it passes on names the
/// host it goes to. Anything unclear counts as passed on.
fn runs_here(model: &str, shown: &Value) -> bool {
    let nowhere = |field: &str| shown[field].as_str().is_none_or(str::is_empty);
    let tag = model.rsplit(':').next().unwrap_or_default();
    shown["details"].is_object()
        && nowhere("remote_host")
        && nowhere("remote_model")
        && !tag.ends_with("cloud")
}

async fn load(client: &reqwest::Client, url: &str, model: &str, first: Option<Value>) {
    let root = url.trim_end_matches('/').trim_end_matches("/v1");
    let post = async |path: &str, body: &Value| -> Option<Vec<u8>> {
        let answer = client.post(format!("{root}{path}")).json(body).send().await;
        // Read to its end: the connection is then free for the message.
        answer
            .ok()?
            .error_for_status()
            .ok()?
            .bytes()
            .await
            .ok()
            .map(Vec::from)
    };
    let shown = post("/api/show", &json!({ "model": model })).await;
    let shown = shown.and_then(|b| serde_json::from_slice(&b).ok());
    if !shown.is_some_and(|s: Value| runs_here(model, &s)) {
        return;
    }
    if let Some(first) = &first
        && post("/v1/chat/completions", first).await.is_some()
    {
        return;
    }
    // A request with no prompt loads the model and says nothing.
    post("/api/generate", &json!({ "model": model })).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use trek_core::catalog::direct_provider;

    fn kind(id: &str, url: &str) -> Kind {
        HeadStart::new(direct_provider(id).unwrap(), url, None).kind
    }

    #[test]
    fn only_a_hosted_provider_is_connected_to_and_only_ollama_loads() {
        let api = "https://api.openai.com/v1";
        assert_eq!(kind("openai", api), Kind::Connection);
        assert_eq!(kind("ollama", "http://127.0.0.1:11434/v1"), Kind::Model);
        assert_eq!(kind("ollama", "http://192.168.1.9:11434/v1"), Kind::Model);
        // Somebody else's Ollama may cost something.
        let hosted = "https://ollama.example.com/v1";
        assert_eq!(kind("ollama", hosted), Kind::Nothing);
        assert_eq!(kind("lmstudio", hosted), Kind::Nothing);
        assert_eq!(kind("lmstudio", "http://127.0.0.1:1234/v1"), Kind::Nothing);
        assert_eq!(kind("llamacpp", "http://127.0.0.1:8080/v1"), Kind::Nothing);
        assert_eq!(kind("openai", "http://127.0.0.1:4000/v1"), Kind::Nothing);
        assert_eq!(kind("openai", "not an address"), Kind::Nothing);
    }

    /// Whatever reaches a server of the user's own may start a machine they pay for.
    #[test]
    fn an_endpoint_the_user_added_hears_nothing_early() {
        let theirs = DirectProvider {
            id: "custom-0a1b2c3d",
            local: false,
            ..*direct_provider("deepseek").unwrap()
        };
        let made = HeadStart::new(&theirs, "https://models.example.com/v1", None);
        assert_eq!(made.kind, Kind::Nothing);
    }

    /// A model picked after another began to load doesn't wait for it, and gets its own start.
    #[tokio::test]
    async fn another_model_picked_doesnt_wait_for_the_first() {
        let ollama = direct_provider("ollama").unwrap();
        let mut start = HeadStart::new(ollama, "http://127.0.0.1:11434/v1", None);
        start.used("large");
        start.under_way = Some(tokio::spawn(std::future::pending()));
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let wait = start.finish("small", &commands, &mut kept, &mut shutdown);
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("no wait for the other model")
            .unwrap();
        let asked = std::cell::Cell::new(false);
        // Nothing listens on port 9: what's asked fails at once.
        let client = reqwest::Client::new();
        start.begin(&client, "http://127.0.0.1:9/v1", "small", || {
            asked.set(true);
            None
        });
        assert!(asked.get());
    }

    #[test]
    fn a_model_ollama_passes_on_is_never_loaded() {
        let here = json!({ "details": {}, "remote_host": "" });
        assert!(runs_here("qwen3:8b", &here));
        assert!(!runs_here("gpt-oss:120b-cloud", &here));
        assert!(!runs_here("kimi-k2:cloud", &here));
        let on = json!({ "details": {}, "remote_host": "https://ollama.com:443" });
        assert!(!runs_here("mine", &on));
        assert!(!runs_here(
            "mine",
            &json!({ "details": {}, "remote_model": "gpt-oss:120b" })
        ));
        assert!(!runs_here("mine", &json!({ "error": "model not found" })));
    }
}
