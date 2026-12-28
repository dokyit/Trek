//! The one way a bot adapter reaches its platform: a request in, a status and body out. The real
//! transport is reqwest on Trek's I/O runtime; tests hand an adapter a [`Recorded`] one that
//! answers from canned responses and keeps what it was asked, so no adapter test needs an account
//! or the network.
//!
//! What goes wrong is said without the request's address: a Telegram token is part of its URL,
//! so an error that named the URL would carry the token into a toast or a log.

use futures::future::BoxFuture;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use trek_i18n::{Said, said};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// The body and its content type.
    pub body: Option<(String, Vec<u8>)>,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Request {
        Request {
            method: Method::Get,
            url: url.into(),
            headers: vec![],
            body: None,
        }
    }

    pub fn post_json(url: impl Into<String>, body: &serde_json::Value) -> Request {
        Request {
            method: Method::Post,
            url: url.into(),
            headers: vec![],
            body: Some(("application/json".into(), body.to_string().into_bytes())),
        }
    }

    pub fn header(mut self, name: &str, value: impl Into<String>) -> Request {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    pub fn bearer(self, token: &str) -> Request {
        self.header("Authorization", format!("Bearer {token}"))
    }

    /// The body as JSON (tests read what an adapter sent).
    pub fn json(&self) -> Option<serde_json::Value> {
        self.body
            .as_ref()
            .and_then(|(_, b)| serde_json::from_slice(b).ok())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    /// `Retry-After`, in seconds, when the platform sent one.
    pub retry_after: Option<u64>,
}

impl Response {
    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }

    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Reaching a platform failed before it answered (no network, a timeout): in words, never with
/// the address asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreachable(pub Said);

pub trait Transport: Send + Sync {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, Unreachable>>;
}

/// reqwest, on Trek's I/O runtime (the futures it returns may be awaited anywhere).
pub struct Http {
    client: reqwest::Client,
}

impl Http {
    pub fn new() -> Http {
        Http {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(90))
                .connect_timeout(Duration::from_secs(15))
                .user_agent(concat!("Trek/", env!("CARGO_PKG_VERSION")))
                // A bot's platform never needs to send Trek elsewhere; a redirect could carry an
                // Authorization header to a host the user didn't pick.
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap_or_default(),
        }
    }

    pub fn shared() -> Arc<dyn Transport> {
        static HTTP: std::sync::LazyLock<Arc<Http>> =
            std::sync::LazyLock::new(|| Arc::new(Http::new()));
        HTTP.clone()
    }
}

impl Default for Http {
    fn default() -> Self {
        Http::new()
    }
}

impl Transport for Http {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, Unreachable>> {
        let client = self.client.clone();
        let task = crate::runtime().spawn(async move {
            let method = match request.method {
                Method::Get => reqwest::Method::GET,
                Method::Post => reqwest::Method::POST,
                Method::Delete => reqwest::Method::DELETE,
            };
            let mut builder = client.request(method, &request.url);
            for (k, v) in &request.headers {
                builder = builder.header(k, v);
            }
            if let Some((kind, body)) = request.body {
                builder = builder.header("Content-Type", kind).body(body);
            }
            let response = builder.send().await.map_err(words)?;
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse().ok());
            let mut body = Vec::new();
            let mut response = response;
            while let Some(chunk) = response.chunk().await.map_err(words)? {
                body.extend_from_slice(&chunk);
                if body.len() > MAX_BODY {
                    return Err(Unreachable(said!("bot-error-too-large")));
                }
            }
            Ok(Response {
                status,
                body,
                retry_after,
            })
        });
        Box::pin(async move {
            task.await
                .map_err(|e| Unreachable(format!("the request stopped: {e}").into()))?
        })
    }
}

/// The most of an answer read: a file someone sent a bot is at most 20 MB (a page of updates or
/// a reply is far smaller).
const MAX_BODY: usize = 21 << 20;

/// What went wrong, without the URL reqwest would put in it.
pub(super) fn words(e: reqwest::Error) -> Unreachable {
    let e = e.without_url();
    Unreachable(if e.is_timeout() {
        said!("bot-error-too-slow")
    } else if e.is_connect() {
        said!("bot-error-no-connection")
    } else {
        crate::scrub::redact_secrets(&e.to_string()).into()
    })
}

/// A transport that answers from canned responses, for tests: the first route whose method
/// matches and whose path the URL contains answers (routes can be used up, `once`). Every request
/// is kept to look at afterwards.
#[derive(Default, Clone)]
pub struct Recorded {
    routes: Arc<Mutex<Vec<Route>>>,
    pub asked: Arc<Mutex<Vec<Request>>>,
}

struct Route {
    method: Method,
    path: String,
    response: Response,
    once: bool,
}

impl Recorded {
    pub fn new() -> Recorded {
        Recorded::default()
    }

    /// Answer `method` requests whose URL contains `path` with `status` and `body`, every time.
    pub fn on(self, method: Method, path: &str, status: u16, body: &str) -> Recorded {
        self.add(method, path, status, body, false)
    }

    /// As `on`, for the next matching request only.
    pub fn once(self, method: Method, path: &str, status: u16, body: &str) -> Recorded {
        self.add(method, path, status, body, true)
    }

    fn add(self, method: Method, path: &str, status: u16, body: &str, once: bool) -> Recorded {
        self.routes.lock().unwrap().push(Route {
            method,
            path: path.to_string(),
            response: Response {
                status,
                body: body.as_bytes().to_vec(),
                retry_after: None,
            },
            once,
        });
        self
    }

    pub fn arc(&self) -> Arc<dyn Transport> {
        Arc::new(self.clone())
    }

    /// The requests asked so far.
    pub fn requests(&self) -> Vec<Request> {
        self.asked.lock().unwrap().clone()
    }

    /// The last request whose URL contains `path`.
    pub fn last(&self, path: &str) -> Option<Request> {
        self.requests()
            .into_iter()
            .rev()
            .find(|r| r.url.contains(path))
    }
}

impl Transport for Recorded {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, Unreachable>> {
        self.asked.lock().unwrap().push(request.clone());
        let mut routes = self.routes.lock().unwrap();
        let found = routes
            .iter()
            .position(|r| r.method == request.method && request.url.contains(&r.path));
        let answer = match found {
            Some(i) if routes[i].once => Ok(routes.remove(i).response),
            Some(i) => Ok(routes[i].response.clone()),
            None => Err(Unreachable(
                format!("no recorded answer for {:?}", request.method).into(),
            )),
        };
        Box::pin(async move { answer })
    }
}
