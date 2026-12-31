//! "Start free": a key for OpenRouter's free models, made at OpenRouter's own sign-in (OAuth
//! with PKCE, <https://openrouter.ai/docs/guides/overview/auth/oauth>), so nobody has to know
//! what a key is or copy one. Trek opens OpenRouter's page in the browser; the person signs up or
//! in there and approves; the browser comes back to a port on this computer with a one-time code,
//! which is traded here for the key.
//!
//! The key goes where every API key goes (the app's `save_api_key`: the Keychain entry of the
//! build that saved it), never to the settings file, a log or an agent's environment.
//!
//! The model is one that costs nothing: OpenRouter's public list, read when the sign-in ends
//! ([`free_model`]), a `:free` model priced 0 for everything it charges for that can call tools,
//! or OpenRouter's own router of free models when the list can't be read. Nothing is spent unless
//! the person picks a paid model themselves.

use serde_json::{Value, json};
use std::cmp::Reverse;
use std::time::Duration;
use trek_i18n::{Said, said};

/// Where OpenRouter's sign-in page and API are.
pub const OPENROUTER: &str = "https://openrouter.ai";
/// What the key is called on OpenRouter's keys page (the person can rename it there).
const KEY_LABEL: &str = "Trek";
/// OpenRouter's router of free models: free too, for when its list can't be read.
pub const FREE_ROUTER: &str = "openrouter/free";
/// How long OpenRouter's answers may take.
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// The free models that code best, by family, best first. Which free models OpenRouter has
/// changes month to month: any free model that can call tools is taken when none of these is
/// listed, the one with the most context first.
const FREE_FAMILIES: &[&str] = &[
    "z-ai/glm",
    "~z-ai/glm",
    "qwen/",
    "deepseek/",
    "moonshotai/",
    "openai/gpt-oss",
    "nvidia/nemotron-3-ultra",
    "google/gemma",
];

/// A sign-in under way: the page to open, and the port the browser comes back to. Dropping it
/// gives the sign-in up and closes the port.
pub struct FreeSignIn {
    /// OpenRouter's page, for the browser.
    pub url: String,
    listener: tokio::net::TcpListener,
    verifier: String,
    state: String,
    base: String,
}

/// Start the sign-in: a port for the browser to come back to, and OpenRouter's page.
pub async fn begin() -> Result<FreeSignIn, Said> {
    begin_at(OPENROUTER).await
}

/// [`begin`], with OpenRouter at `base` (a stand-in's address in tests).
pub async fn begin_at(base: &str) -> Result<FreeSignIn, Said> {
    let base = base.trim_end_matches('/').to_string();
    let listener = crate::mcp_oauth::open_port(&[]).await?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (verifier, state) = (crate::mcp_oauth::random()?, crate::mcp_oauth::random()?);
    let mut url = url::Url::parse(&format!("{base}/auth")).map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        // OpenRouter takes a callback on this computer at any port, as `localhost`.
        .append_pair("callback_url", &format!("http://localhost:{port}/callback"))
        .append_pair(
            "code_challenge",
            &crate::mcp_oauth::pkce_challenge(&verifier),
        )
        .append_pair("code_challenge_method", "S256")
        .append_pair("key_label", KEY_LABEL)
        .append_pair("state", &state);
    Ok(FreeSignIn {
        url: url.to_string(),
        listener,
        verifier,
        state,
        base,
    })
}

impl FreeSignIn {
    /// Wait for the browser to come back (five minutes at most), then trade its code for the
    /// key. What goes wrong is said in words for the panel, never with the key in them.
    pub async fn finish(self) -> Result<String, Said> {
        let code = tokio::time::timeout(
            crate::mcp_oauth::SIGN_IN_TIMEOUT,
            crate::mcp_oauth::code_from_browser(self.listener, &self.state),
        )
        .await
        .map_err(|_| said!("mcp-why-browser-late"))??;
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        let res = client
            .post(format!("{}/api/v1/auth/keys", self.base))
            .json(&json!({
                "code": code,
                "code_verifier": self.verifier,
                "code_challenge_method": "S256",
            }))
            .send()
            .await
            .map_err(|e| said!("free-unreached", error = e.without_url().to_string()))?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let words = body["error"]["message"].as_str().or(body["error"].as_str());
            let status = status.as_u16();
            return Err(match words {
                Some(words) => said!("free-refused-saying", status = status, words = words),
                None => said!("free-refused", status = status),
            });
        }
        body["key"]
            .as_str()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string)
            .ok_or_else(|| said!("free-no-key"))
    }
}

/// The free model to start with: [`pick_free_model`] of OpenRouter's list, or its router of free
/// models when the list can't be read. Asks with no key: the list is public.
pub async fn free_model() -> String {
    free_model_at(OPENROUTER).await
}

/// [`free_model`], with OpenRouter at `base`.
pub async fn free_model_at(base: &str) -> String {
    let base = base.trim_end_matches('/');
    let listing = async {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .ok()?;
        let res = client
            .get(format!("{base}/api/v1/models"))
            .send()
            .await
            .ok()?;
        if !res.status().is_success() {
            return None;
        }
        res.json::<Value>().await.ok()
    };
    listing
        .await
        .and_then(|l| pick_free_model(&l))
        .unwrap_or_else(|| FREE_ROUTER.to_string())
}

/// Whether a price OpenRouter lists (a string of dollars, `"0"`) is nothing.
fn nothing(price: &Value) -> bool {
    match price {
        Value::String(s) => s.trim().parse::<f64>().is_ok_and(|p| p == 0.0),
        Value::Number(n) => n.as_f64() == Some(0.0),
        _ => false,
    }
}

/// Whether the model `m` of OpenRouter's list costs nothing to use: a `:free` model that lists
/// its prompt and completion prices, with those and every other price it lists at 0.
pub fn costs_nothing(m: &Value) -> bool {
    let pricing = &m["pricing"];
    m["id"].as_str().is_some_and(|id| id.ends_with(":free"))
        && nothing(&pricing["prompt"])
        && nothing(&pricing["completion"])
        && pricing
            .as_object()
            .is_some_and(|p| p.values().all(|v| v.is_null() || nothing(v)))
}

/// The free model of OpenRouter's list (`/api/v1/models`) to start with: one that costs nothing
/// ([`costs_nothing`]) and calls tools (an agent's work is tool calls), of the first family of
/// [`FREE_FAMILIES`] that has one, the most context first. `None` when it lists none.
pub fn pick_free_model(listing: &Value) -> Option<String> {
    let family = |id: &str| {
        FREE_FAMILIES
            .iter()
            .position(|f| id.starts_with(f))
            .unwrap_or(FREE_FAMILIES.len())
    };
    let mut free: Vec<(usize, Reverse<u64>, &str)> = listing["data"]
        .as_array()?
        .iter()
        .filter(|m| costs_nothing(m))
        .filter(|m| {
            m["supported_parameters"]
                .as_array()
                .is_some_and(|p| p.iter().any(|v| v == "tools"))
        })
        .filter_map(|m| {
            let id = m["id"].as_str()?;
            Some((
                family(id),
                Reverse(m["context_length"].as_u64().unwrap_or(0)),
                id,
            ))
        })
        .collect();
    free.sort();
    free.first().map(|(_, _, id)| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    fn model(id: &str, prompt: &str, completion: &str, tools: bool, context: u64) -> Value {
        let params: Vec<&str> = if tools {
            vec!["max_tokens", "tools", "tool_choice"]
        } else {
            vec!["max_tokens"]
        };
        json!({
            "id": id,
            "context_length": context,
            "pricing": { "prompt": prompt, "completion": completion },
            "supported_parameters": params,
        })
    }

    /// Only a model that costs nothing for anything it charges and can call tools is taken: the
    /// best family first, then the most context; none, and there's nothing to take.
    #[test]
    fn the_free_model_costs_nothing_and_calls_tools() {
        let mut charges_per_request = model("z-ai/glm-9:free", "0", "0", true, 900_000);
        charges_per_request["pricing"]["request"] = json!("0.001");
        let listing = json!({ "data": [
            model("anthropic/claude-sonnet", "0.000003", "0.000015", true, 1_000_000),
            model("z-ai/glm-5:paid", "0.0000014", "0.0000044", true, 1_000_000),
            charges_per_request,
            model("qwen/qwen9-coder:free", "0", "0", false, 2_000_000),
            model("google/gemma-4-31b-it:free", "0", "0", true, 262_144),
            model("tiny/model-1b:free", "0", "0", true, 4_000_000),
            model("z-ai/glm-5.3:free", "0", "0", true, 1_048_576),
            model("z-ai/glm-4.5-air:free", "0", "0", true, 131_072),
        ]});
        assert_eq!(
            pick_free_model(&listing).as_deref(),
            Some("z-ai/glm-5.3:free")
        );
        // No preferred family listed: the free tool-calling model with the most context.
        let others = json!({ "data": [
            model("google/gemma-4-31b-it:free", "0", "0", true, 262_144),
            model("tiny/model-1b:free", "0", "0", true, 4_000_000),
            model("big/model:free", "0", "0", false, 9_000_000),
        ]});
        assert_eq!(
            pick_free_model(&others).as_deref(),
            Some("google/gemma-4-31b-it:free")
        );
        let unknown = json!({ "data": [
            model("tiny/model-1b:free", "0", "0", true, 4_000_000),
            model("small/model:free", "0", "0", true, 8_000),
        ]});
        assert_eq!(
            pick_free_model(&unknown).as_deref(),
            Some("tiny/model-1b:free")
        );
        // A price that isn't listed doesn't count as nothing; nor does a `:free` that charges.
        assert!(!costs_nothing(&json!({ "id": "a/b:free", "pricing": {} })));
        assert!(!costs_nothing(&model("a/b:free", "0", "0.1", true, 1)));
        assert!(!costs_nothing(&model("a/b", "0", "0", true, 1)));
        assert!(costs_nothing(&model("a/b:free", "0", "0.0", true, 1)));
        assert_eq!(
            pick_free_model(&json!({ "data": [model("a/b", "1", "1", true, 1)] })),
            None
        );
        assert_eq!(pick_free_model(&json!({ "error": "down" })), None);
    }

    /// A stand-in for OpenRouter's key endpoint: answers one request with `reply` (status, JSON)
    /// and hands back the request's JSON body.
    async fn stand_in(
        status: u16,
        reply: Value,
    ) -> (String, tokio::task::JoinHandle<Option<Value>>) {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let served = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.ok()?;
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let body = loop {
                let n = sock.read(&mut buf).await.ok()?;
                if n == 0 {
                    return None;
                }
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).to_string();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let length: usize = head
                    .lines()
                    .find_map(|l| {
                        let (name, value) = l.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse().ok())?
                    })
                    .unwrap_or(0);
                if body.len() >= length {
                    assert!(head.starts_with("POST /api/v1/auth/keys "), "{head}");
                    break body.to_string();
                }
            };
            let text = reply.to_string();
            let answer = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
            sock.write_all(answer.as_bytes()).await.ok()?;
            serde_json::from_str(&body).ok()
        });
        (base, served)
    }

    /// The browser coming back to the sign-in's port with `query`.
    async fn browser_back(page: &str, query: &str) -> u16 {
        let page = url::Url::parse(page).unwrap();
        let callback = page
            .query_pairs()
            .find(|(k, _)| k == "callback_url")
            .map(|(_, v)| v.into_owned())
            .unwrap();
        let callback = callback.replace("://localhost:", "://127.0.0.1:");
        reqwest::get(format!("{callback}?{query}"))
            .await
            .map(|r| r.status().as_u16())
            .unwrap_or(0)
    }

    fn param(page: &str, name: &str) -> String {
        url::Url::parse(page)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    }

    /// The whole sign-in against a stand-in OpenRouter: the page asks for an S256 challenge and
    /// names a port here; a return with another sign-in's `state` is turned away; the code that
    /// comes back with this one's is traded, with the verifier that matches the challenge, for
    /// the key.
    #[tokio::test]
    async fn the_code_the_browser_brings_back_is_traded_for_a_key() {
        // Made here, at run time: no key-shaped text in the source.
        let key = format!("test-{}", crate::mcp_oauth::random().unwrap());
        let (base, served) = stand_in(200, json!({ "key": key, "user_id": "u" })).await;
        let sign_in = begin_at(&base).await.unwrap();
        let page = sign_in.url.clone();
        assert!(page.starts_with(&format!("{base}/auth?")), "{page}");
        assert_eq!(param(&page, "code_challenge_method"), "S256");
        assert_eq!(param(&page, "key_label"), "Trek");
        assert!(param(&page, "callback_url").starts_with("http://localhost:"));
        let state = param(&page, "state");
        let challenge = param(&page, "code_challenge");
        let finished = tokio::spawn(sign_in.finish());
        assert_eq!(browser_back(&page, "code=stray&state=another").await, 404);
        assert_eq!(
            browser_back(&page, &format!("code=the-code&state={state}")).await,
            200
        );
        assert_eq!(finished.await.unwrap().as_deref(), Ok(key.as_str()));
        let asked = served.await.unwrap().unwrap();
        assert_eq!(asked["code"], "the-code");
        assert_eq!(asked["code_challenge_method"], "S256");
        let verifier = asked["code_verifier"].as_str().unwrap();
        assert_eq!(crate::mcp_oauth::pkce_challenge(verifier), challenge);
    }

    /// A code OpenRouter won't trade says why, in OpenRouter's words.
    #[tokio::test]
    async fn a_refused_code_says_why() {
        let (base, _served) = stand_in(
            400,
            json!({ "error": { "message": "Invalid code", "code": 400 } }),
        )
        .await;
        let sign_in = begin_at(&base).await.unwrap();
        let page = sign_in.url.clone();
        let state = param(&page, "state");
        let finished = tokio::spawn(sign_in.finish());
        browser_back(&page, &format!("code=old&state={state}")).await;
        let why = finished.await.unwrap().unwrap_err();
        assert_eq!(why, "OpenRouter didn't make the key (400): Invalid code");
    }

    /// A no on OpenRouter's page comes back with no state and no code: the sign-in ends at once
    /// and says so, rather than waiting out its five minutes.
    #[tokio::test]
    async fn a_no_in_the_browser_ends_the_sign_in() {
        let (base, _served) = stand_in(200, json!({})).await;
        let sign_in = begin_at(&base).await.unwrap();
        let page = sign_in.url.clone();
        let finished = tokio::spawn(sign_in.finish());
        browser_back(&page, "").await;
        let why = tokio::time::timeout(std::time::Duration::from_secs(10), finished)
            .await
            .expect("it ends without waiting")
            .unwrap()
            .unwrap_err();
        assert_eq!(why, "It was declined in the browser.");
    }
}
