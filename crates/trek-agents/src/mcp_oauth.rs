//! Signing in to a remote MCP server, the way the MCP specification's authorization does it
//! (OAuth 2.1): the server answers 401 and says where its sign-in lives (RFC 9728), that
//! authorization server says how it works (RFC 8414), Trek registers itself as a client there
//! (RFC 7591), the user approves in their browser, which comes back to a port on this computer,
//! and the code it brings is traded for tokens with PKCE (S256) and the server's own address as
//! the `resource` (RFC 8707).
//!
//! What's kept ([`Saved`]) goes to the Keychain, never to the settings file, and never to an
//! agent: Trek makes the server's calls itself (`mcp_remote`), with a token it keeps fresh here.
//!
//! A server whose sign-in takes no registration (Google's Workspace servers) signs in with a
//! client the user made with its vendor ([`OwnClient`]): Trek asks for it even when the server
//! answers a first hello without a token (Google's do, and only refuse a tool call), and asks a
//! Google sign-in for offline access, or it gives no refresh token and ends within the hour. One
//! Google sign-in serves all six of an account's servers ([`OwnClient::shared`]): it's asked for
//! what they all need, and names none of them as its `resource`.
//!
//! Not done: Client ID Metadata Documents (the spec's newer way to name a client, which needs
//! a page of Trek's on the web). A server that offers neither dynamic registration nor an open
//! door, and no client of the user's own, says so, in words for Settings.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest as _;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// The name Trek registers under, which the vendor's consent page shows.
pub const CLIENT_NAME: &str = "Trek";
const CLIENT_URI: &str = "https://trekdesktop.com";
/// How long the browser has to come back.
pub const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
/// A token this close to its end is renewed before it's used.
const EARLY_SECS: u64 = 60;
const CALLBACK: &str = "/callback";

/// A `Bearer` challenge from a 401's `WWW-Authenticate`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Challenge {
    pub resource_metadata: Option<String>,
    pub scope: Option<String>,
    pub error: Option<String>,
}

/// The `Bearer` challenge among `values` (a response's `WWW-Authenticate` headers, each of which
/// may carry several challenges: `Bearer a="1", DPoP algs="…"`). Another scheme's parameters
/// aren't taken for Bearer's.
pub fn challenge<'a>(values: impl IntoIterator<Item = &'a str>) -> Option<Challenge> {
    let mut found: Option<Challenge> = None;
    for value in values {
        let mut bearer = false;
        for item in split_outside_quotes(value) {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            // `Scheme key=value` opens a challenge; `key=value` carries the open one on; a bare
            // word is a scheme with nothing after it.
            let (scheme, param) = match item.split_once(char::is_whitespace) {
                Some((first, rest)) if !first.contains('=') => (Some(first), rest.trim()),
                _ if !item.contains('=') => (Some(item), ""),
                _ => (None, item),
            };
            if let Some(scheme) = scheme {
                bearer = scheme.eq_ignore_ascii_case("bearer");
                if bearer {
                    found.get_or_insert_with(Challenge::default);
                }
            }
            let (Some(c), true, Some((key, raw))) = (found.as_mut(), bearer, param.split_once('='))
            else {
                continue;
            };
            let raw = raw.trim();
            let text = raw
                .strip_prefix('"')
                .and_then(|r| r.strip_suffix('"'))
                .map(|r| r.replace("\\\"", "\""))
                .unwrap_or_else(|| raw.to_string());
            match key.trim().to_ascii_lowercase().as_str() {
                "resource_metadata" => c.resource_metadata = Some(text),
                "scope" => c.scope = Some(text),
                "error" => c.error = Some(text),
                _ => {}
            }
        }
    }
    found
}

/// `value` cut at its commas, but for the ones inside a quoted string.
fn split_outside_quotes(value: &str) -> Vec<&str> {
    let (mut out, mut start, mut quoted, mut escaped) = (vec![], 0, false, false);
    for (i, c) in value.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                out.push(&value[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&value[start..]);
    out
}

/// A client the user registered with a server's sign-in themselves (Google Cloud's OAuth
/// clients, say), for one that doesn't let apps register: Trek signs in as it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnClient {
    pub id: String,
    pub secret: Option<String>,
    /// What to ask for (the server's own list can be long, and much of it more than's needed).
    pub scope: Option<String>,
    /// The sign-in is for several of the vendor's servers, so its tokens aren't asked for this
    /// one alone.
    pub shared: bool,
    /// Whose sign-in it should be, when that's known: the vendor's page starts with them.
    pub hint: Option<String>,
}

/// Where a server's sign-in lives and how it works.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The server, as its sign-in names it: what tokens are asked for (`resource`). Empty: for
    /// no one server ([`OwnClient::shared`]).
    pub resource: String,
    pub issuer: String,
    pub authorize: String,
    pub token: String,
    pub register: Option<String>,
    /// What to ask for, if anything in particular.
    pub scope: Option<String>,
    /// Whether the browser must come back naming the issuer (RFC 9207).
    pub names_itself: bool,
    /// How a client may prove itself at the token endpoint (empty: not said).
    pub auth_methods: Vec<String>,
}

/// What asking a server without a token found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Door {
    /// It answers without one: there's nothing to sign in to.
    Open,
    SignIn(Found),
}

/// Whether Trek will talk OAuth to `url`: https, or this computer over http (a server under
/// development, a test).
fn safe(url: &str) -> Result<url::Url, String> {
    let parsed = url::Url::parse(url).map_err(|_| format!("{url} isn't an address."))?;
    let local = matches!(
        parsed.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    );
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if local => Ok(parsed),
        _ => Err(format!(
            "{} isn't reached over https, so Trek won't sign in there.",
            parsed.host_str().unwrap_or(url)
        )),
    }
}

fn http() -> Result<reqwest::Client, String> {
    crate::mcp_check::client()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())
}

fn unreachable(e: reqwest::Error) -> String {
    if e.is_timeout() {
        format!("No answer within {} seconds.", HTTP_TIMEOUT.as_secs())
    } else if e.is_connect() {
        "Couldn't reach it. Is the address right, and are you online?".to_string()
    } else {
        format!("Couldn't reach it: {e}")
    }
}

/// The JSON document at `url`, if there is one.
async fn document(client: &reqwest::Client, url: &str) -> Option<Value> {
    safe(url).ok()?;
    let resp = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<Value>().await.ok().filter(Value::is_object)
}

fn words(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_string))
        .collect()
}

/// The same address, whether or not either ends in a slash.
fn same_address(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// Whether `resource` (what a server's metadata says it is) covers `url`: the same address, or
/// one above it on the same host (a server with a path per organisation names its root).
fn covers(resource: &str, url: &str) -> bool {
    let (resource, url) = (resource.trim_end_matches('/'), url.trim_end_matches('/'));
    url == resource
        || url
            .strip_prefix(resource)
            .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?'))
}

/// Where to look for an authorization server's metadata, in the order the spec gives.
fn issuer_documents(issuer: &url::Url) -> Vec<String> {
    let origin = issuer.origin().ascii_serialization();
    let path = issuer.path().trim_end_matches('/');
    if path.is_empty() {
        vec![
            format!("{origin}/.well-known/oauth-authorization-server"),
            format!("{origin}/.well-known/openid-configuration"),
        ]
    } else {
        vec![
            format!("{origin}/.well-known/oauth-authorization-server{path}"),
            format!("{origin}/.well-known/openid-configuration{path}"),
            format!("{origin}{path}/.well-known/openid-configuration"),
        ]
    }
}

/// Ask `url` without a token and follow what it says to its sign-in.
pub async fn discover(url: &str) -> Result<Door, String> {
    discover_with(url, None).await
}

/// [`discover`], for a sign-in as `own`: then the server is signed in to even when it answers
/// a first hello without a token, and `own`'s scope is what's asked for.
pub async fn discover_with(url: &str, own: Option<&OwnClient>) -> Result<Door, String> {
    let url = &*crate::stand_in::at(url);
    let server = safe(url)?;
    let client = http()?;
    let resp = client
        .post(url)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .body(
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": crate::mcp_check::initialize() })
                .to_string(),
        )
        .send()
        .await
        .map_err(unreachable)?;
    let status = resp.status();
    if status.is_success() && own.is_none() {
        return Ok(Door::Open);
    }
    if !status.is_success() && status.as_u16() != 401 {
        return Err(format!(
            "The server answered {} to a first hello, not a request to sign in.",
            status.as_u16()
        ));
    }
    let asked = challenge(
        resp.headers()
            .get_all("www-authenticate")
            .iter()
            .filter_map(|v| v.to_str().ok()),
    )
    .unwrap_or_default();

    // Its own metadata: where the header points, else the two well-known places.
    let origin = server.origin().ascii_serialization();
    let path = server.path().trim_end_matches('/');
    let mut places: Vec<String> = asked.resource_metadata.clone().into_iter().collect();
    if !path.is_empty() {
        places.push(format!(
            "{origin}/.well-known/oauth-protected-resource{path}"
        ));
    }
    places.push(format!("{origin}/.well-known/oauth-protected-resource"));
    let mut about = None;
    for place in &places {
        if let Some(doc) = document(&client, place).await
            && !words(&doc["authorization_servers"]).is_empty()
        {
            about = Some(doc);
            break;
        }
    }
    let host = server.host_str().unwrap_or(url).to_string();
    let about = about.ok_or_else(|| {
        format!("{host} wants a sign-in but doesn't say where (no OAuth metadata). If it takes a token, edit the server and add it as a header.")
    })?;
    let resource = match about["resource"].as_str() {
        Some(named) if covers(named, url) => named.to_string(),
        Some(named) => {
            return Err(format!(
                "{host}'s sign-in is for another address ({named}), so Trek won't use it."
            ));
        }
        None => url.to_string(),
    };
    let issuer = words(&about["authorization_servers"]).remove(0);
    let issuer_url = safe(&issuer)?;
    let mut metadata = None;
    for place in issuer_documents(&issuer_url) {
        if let Some(doc) = document(&client, &place).await {
            // A document that names another issuer isn't this one's.
            if doc["issuer"]
                .as_str()
                .is_some_and(|i| same_address(i, &issuer))
            {
                metadata = Some(doc);
                break;
            }
        }
    }
    let metadata = metadata.ok_or_else(|| {
        format!("{host}'s sign-in ({issuer}) doesn't describe itself, so Trek can't use it.")
    })?;
    let endpoint = |key: &str| -> Result<String, String> {
        let at = metadata[key]
            .as_str()
            .ok_or_else(|| format!("{host}'s sign-in has no {key}."))?;
        safe(at).map(|_| at.to_string())
    };
    if !words(&metadata["code_challenge_methods_supported"])
        .iter()
        .any(|m| m == "S256")
    {
        return Err(format!(
            "{host}'s sign-in doesn't offer PKCE (S256), which Trek requires."
        ));
    }
    let register = match metadata["registration_endpoint"].as_str() {
        Some(at) => Some(safe(at).map(|_| at.to_string())?),
        None => None,
    };
    let offered = words(&metadata["scopes_supported"]);
    let listed = words(&about["scopes_supported"]);
    let base = own
        .and_then(|o| o.scope.clone())
        .or_else(|| asked.scope.clone())
        .or_else(|| (!listed.is_empty()).then(|| listed.join(" ")));
    // On top of what the server asked for: staying signed in, and who signed in, where the
    // sign-in offers them. Nothing is added to nothing: a server that asks for no scope decides
    // them all itself.
    let scope = base.map(|base| {
        let mut all: Vec<String> = base.split_whitespace().map(str::to_string).collect();
        let offers = |extra: &str| offered.iter().any(|s| s == extra);
        // Google says who signed in when it's asked to, and its metadata doesn't say so: the
        // document read first lists no scopes at all.
        let google = is_google(&issuer);
        for extra in ["offline_access", "openid", "profile", "email"] {
            let wanted = match extra {
                "offline_access" => offers(extra),
                "profile" => offers("openid") && offers(extra) && !google,
                _ => google || (offers("openid") && offers(extra)),
            };
            if wanted && !all.iter().any(|s| s == extra) {
                all.push(extra.to_string());
            }
        }
        all.join(" ")
    });
    Ok(Door::SignIn(Found {
        resource: match own.is_some_and(|o| o.shared) {
            true => String::new(),
            false => resource,
        },
        issuer: metadata["issuer"].as_str().unwrap_or(&issuer).to_string(),
        authorize: endpoint("authorization_endpoint")?,
        token: endpoint("token_endpoint")?,
        register,
        scope,
        names_itself: metadata["authorization_response_iss_parameter_supported"] == true,
        auth_methods: words(&metadata["token_endpoint_auth_methods_supported"]),
    }))
}

/// What Trek keeps of a sign-in, in the Keychain: who it is to the authorization server, and
/// the tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub issuer: String,
    pub token_endpoint: String,
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// How the client proves itself: `none`, `client_secret_post` or `client_secret_basic`.
    #[serde(default)]
    pub auth_method: String,
    /// The port the browser came back to: the registration names it.
    pub port: u16,
    pub resource: String,
    pub access: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    /// When `access` ends, in seconds since 1970, if the server said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Who signed in (an email or a name), where the sign-in says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
}

impl Saved {
    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Whether `access` is at (or within a minute of) its end.
    pub fn stale(&self) -> bool {
        self.expires_at.is_some_and(|at| now() + EARLY_SECS >= at)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A fresh random string for PKCE's verifier and the `state`: 64 hex characters.
pub(crate) fn random() -> Result<String, String> {
    trek_ipc::token().map_err(|e| format!("No random numbers from the system: {e}"))
}

/// PKCE's challenge for `verifier` (S256).
pub fn pkce_challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(sha2::Sha256::digest(verifier.as_bytes()))
}

/// How a client registered at `found` proves itself, of what the server takes.
fn auth_method(found: &Found) -> &'static str {
    let takes = |m: &str| found.auth_methods.iter().any(|x| x == m);
    if found.auth_methods.is_empty() || takes("none") {
        "none"
    } else if takes("client_secret_post") {
        "client_secret_post"
    } else {
        "client_secret_basic"
    }
}

/// An OAuth error body in words: its description, else its code.
fn refusal(body: &Value) -> Option<String> {
    let code = body["error"].as_str()?;
    Some(match body["error_description"].as_str() {
        Some(d) if !d.trim().is_empty() => d.trim().to_string(),
        _ => code.to_string(),
    })
}

/// Register Trek as a client of `found`, coming back to `redirect`.
async fn register(
    client: &reqwest::Client,
    found: &Found,
    redirect: &str,
) -> Result<(String, Option<String>, String), String> {
    let host = url::Url::parse(&found.issuer)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| found.issuer.clone());
    let Some(at) = &found.register else {
        return Err(format!(
            "{host} doesn't let apps register themselves to sign in. If it takes a token from your account, edit the server and add it as a header (Authorization: Bearer …)."
        ));
    };
    let method = auth_method(found);
    let mut ask = json!({
        "client_name": CLIENT_NAME,
        "client_uri": CLIENT_URI,
        "application_type": "native",
        "redirect_uris": [redirect],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": method,
    });
    if let Some(scope) = &found.scope {
        ask["scope"] = json!(scope);
    }
    let resp = client
        .post(at)
        .header("Accept", "application/json")
        .json(&ask)
        .send()
        .await
        .map_err(unreachable)?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let id = body["client_id"].as_str().filter(|_| status.is_success());
    let Some(id) = id else {
        return Err(format!(
            "{host} didn't register Trek ({}).",
            refusal(&body).unwrap_or_else(|| status.as_u16().to_string())
        ));
    };
    let secret = body["client_secret"].as_str().map(str::to_string);
    let method = body["token_endpoint_auth_method"]
        .as_str()
        .unwrap_or(if secret.is_some() && method == "none" {
            "client_secret_post"
        } else {
            method
        })
        .to_string();
    Ok((id.to_string(), secret, method))
}

/// What a token endpoint gave.
struct Granted {
    access: String,
    refresh: Option<String>,
    expires_at: Option<u64>,
    scope: Option<String>,
    who: Option<String>,
}

/// Why a token wasn't given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The sign-in is over (the refresh token was turned down, or there is none): sign in again.
    SignInAgain(String),
    /// It couldn't be asked just now.
    Later(String),
}

impl Refused {
    pub fn words(&self) -> &str {
        match self {
            Refused::SignInAgain(w) | Refused::Later(w) => w,
        }
    }
}

/// `form` with the server the tokens are for, when they're for one.
fn for_resource(
    resource: &str,
    mut form: Vec<(&'static str, String)>,
) -> Vec<(&'static str, String)> {
    if !resource.is_empty() {
        form.push(("resource", resource.to_string()));
    }
    form
}

/// POST `form` to a token endpoint as the client `id` (with `secret`, the way `method` says).
async fn token_request(
    client: &reqwest::Client,
    endpoint: &str,
    id: &str,
    secret: Option<&str>,
    method: &str,
    mut form: Vec<(&str, String)>,
) -> Result<Granted, Refused> {
    form.push(("client_id", id.to_string()));
    let mut req = client.post(endpoint).header("Accept", "application/json");
    match (secret, method) {
        (Some(secret), "client_secret_basic") => {
            req = req.basic_auth(id, Some(secret));
        }
        (Some(secret), _) => form.push(("client_secret", secret.to_string())),
        (None, _) => {}
    }
    let resp = req
        .form(&form)
        .send()
        .await
        .map_err(|e| Refused::Later(unreachable(e)))?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let Some(access) = body["access_token"]
        .as_str()
        .filter(|_| status.is_success())
    else {
        let why = refusal(&body).unwrap_or_else(|| format!("it answered {}", status.as_u16()));
        // A server error isn't a no: the sign-in may still stand.
        return Err(if status.is_server_error() {
            Refused::Later(why)
        } else {
            Refused::SignInAgain(why)
        });
    };
    Ok(Granted {
        access: access.to_string(),
        refresh: body["refresh_token"].as_str().map(str::to_string),
        expires_at: body["expires_in"]
            .as_u64()
            .or_else(|| body["expires_in"].as_str().and_then(|s| s.parse().ok()))
            .map(|secs| now() + secs),
        scope: body["scope"].as_str().map(str::to_string),
        who: body["id_token"].as_str().and_then(who_signed_in),
    })
}

/// Who an ID token is for, to show beside "Signed in as": its email, else a name. Read, not
/// checked: it came straight from the token endpoint over TLS, and nothing is decided by it.
fn who_signed_in(id_token: &str) -> Option<String> {
    let payload = id_token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    ["email", "preferred_username", "name"]
        .iter()
        .find_map(|k| claims[*k].as_str())
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_string)
}

/// A sign-in under way: the address to open in the browser, and the port it comes back to.
pub struct SignIn {
    /// What to open in the user's browser.
    pub url: String,
    /// Where the page comes back to: a port of the device whose browser has it.
    pub redirect: String,
    /// A phone has the page instead, and this is where its answer comes ([`SignIn::back`]).
    phone: Option<tokio::sync::oneshot::Receiver<tokio::sync::oneshot::Receiver<Query>>>,
    listener: tokio::net::TcpListener,
    found: Found,
    client_id: String,
    client_secret: Option<String>,
    auth_method: String,
    /// `redirect`'s.
    pub port: u16,
    verifier: String,
    state: String,
}

/// A callback's parameters.
type Query = HashMap<String, String>;

fn query_of(text: &str) -> Query {
    url::form_urlencoded::parse(text.as_bytes())
        .into_owned()
        .collect()
}

/// The way back for a sign-in's answer, should a phone open the page. Dropped, the sign-in stays
/// this computer's browser's. It prints nothing of itself: the `state` is what lets a callback in.
pub struct Back {
    state: String,
    phone: tokio::sync::oneshot::Sender<tokio::sync::oneshot::Receiver<Query>>,
}

impl Back {
    /// A phone has the page: the port here closes, as the page comes back to the phone's own.
    pub fn to_a_phone(self) -> PhoneAnswer {
        let (to, answer) = tokio::sync::oneshot::channel();
        let _ = self.phone.send(answer);
        PhoneAnswer {
            state: self.state,
            to: Some(to),
        }
    }
}

/// Where the phone gives what its page came back with: the callback's query, once. The verifier
/// and the client's secret stay in the [`SignIn`].
pub struct PhoneAnswer {
    state: String,
    to: Option<tokio::sync::oneshot::Sender<Query>>,
}

impl PhoneAnswer {
    /// Take the callback's query (`code=…&state=…`, or why not). The error is why it wasn't
    /// taken: another sign-in's `state`, or this one has its answer. The sign-in goes on then.
    pub fn take(&mut self, query: &str) -> Result<(), &'static str> {
        let query = query_of(query);
        let ours = (query.get("state")).is_some_and(|s| trek_ipc::same_secret(s, &self.state));
        if !ours {
            return Err("That came from another sign-in.");
        }
        let to = (self.to.take()).ok_or("That sign-in has its answer already.")?;
        to.send(query).map_err(|_| "That sign-in is over.")
    }
}

/// Whether a phone may open `page`, a sign-in's address: over https, and not on this computer,
/// which to the phone would be itself. (A test's stand-in is here, as a simulator is.)
pub fn opens_on_a_phone(page: &str) -> bool {
    let Ok(page) = url::Url::parse(page) else {
        return false;
    };
    let here = match page.host() {
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            d == "localhost" || d.ends_with(".localhost")
        }
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => {
            (ip.is_loopback() || ip.is_unspecified())
                || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback())
        }
        None => return false,
    };
    (page.scheme() == "https" && !here)
        || (cfg!(any(test, feature = "stand-ins"))
            && page.scheme() == "http"
            && page.host_str() == Some("127.0.0.1"))
}

/// What starting a sign-in came to.
pub enum Begun {
    /// The server answers without a token.
    Open,
    Browser(Box<SignIn>),
}

/// Start signing in to the server at `url`: find its sign-in, register (or carry on as the
/// client `was` registered, when it's the same sign-in and its port is free), and open a port
/// for the browser to come back to.
pub async fn begin(url: &str, was: Option<&Saved>) -> Result<Begun, String> {
    begin_with(url, was, None).await
}

/// Whether `issuer` is Google's sign-in.
fn is_google(issuer: &str) -> bool {
    const GOOGLE: &str = "https://accounts.google.com";
    let standing_in = crate::stand_in::at(GOOGLE);
    (url::Url::parse(issuer).ok()).is_some_and(|u| u.host_str() == Some("accounts.google.com"))
        || (standing_in != GOOGLE && same_address(issuer, &standing_in))
}

/// [`begin`], as `own` (a client the user made) when given: nothing is registered then.
pub async fn begin_with(
    url: &str,
    was: Option<&Saved>,
    own: Option<&OwnClient>,
) -> Result<Begun, String> {
    begin_avoiding(url, was, own, &[]).await
}

/// A port of this computer's for the browser to come back to, none of `avoid`.
pub(crate) async fn open_port(avoid: &[u16]) -> Result<tokio::net::TcpListener, String> {
    let why =
        |e: std::io::Error| format!("Couldn't open a port for the browser to come back to: {e}");
    // Those turned down stay open meanwhile, so each try is given another.
    let mut turned_down = vec![];
    loop {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(why)?;
        let port = listener.local_addr().map_err(why)?.port();
        if !avoid.contains(&port) {
            return Ok(listener);
        }
        turned_down.push(listener);
    }
}

/// [`begin_with`], at a port that's none of `avoid`: those are taken on the phone that has the
/// page open.
pub async fn begin_avoiding(
    url: &str,
    was: Option<&Saved>,
    own: Option<&OwnClient>,
    avoid: &[u16],
) -> Result<Begun, String> {
    let found = match discover_with(url, own).await? {
        Door::Open => return Ok(Begun::Open),
        Door::SignIn(found) => found,
    };
    let client = http()?;
    // The registration names the port, so the one it was made for is tried first.
    let known = was.filter(|w| same_address(&w.issuer, &found.issuer) && own.is_none());
    let mut kept = None;
    if let Some(own) = own {
        // A client made for an app on this computer comes back to any port of it.
        let listener = open_port(avoid).await?;
        let method = match &own.secret {
            None => "none",
            Some(_)
                if found
                    .auth_methods
                    .iter()
                    .any(|m| m == "client_secret_basic")
                    && !found.auth_methods.iter().any(|m| m == "client_secret_post") =>
            {
                "client_secret_basic"
            }
            Some(_) => "client_secret_post",
        };
        kept = Some((
            listener,
            own.id.clone(),
            own.secret.clone(),
            method.to_string(),
        ));
    } else if let Some(w) = known.filter(|w| !avoid.contains(&w.port))
        && let Ok(listener) = tokio::net::TcpListener::bind(("127.0.0.1", w.port)).await
    {
        kept = Some((
            listener,
            w.client_id.clone(),
            w.client_secret.clone(),
            w.auth_method.clone(),
        ));
    }
    let (listener, client_id, client_secret, auth_method) = match kept {
        Some(kept) => kept,
        None => {
            let listener = open_port(avoid).await?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            let redirect = format!("http://127.0.0.1:{port}{CALLBACK}");
            let (id, secret, method) = register(&client, &found, &redirect).await?;
            (listener, id, secret, method)
        }
    };
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}{CALLBACK}");
    let (verifier, state) = (random()?, random()?);
    let mut open = safe(&found.authorize)?;
    {
        let mut q = open.query_pairs_mut();
        q.append_pair("response_type", "code")
            .append_pair("client_id", &client_id)
            .append_pair("redirect_uri", &redirect)
            .append_pair("state", &state)
            .append_pair("code_challenge", &pkce_challenge(&verifier))
            .append_pair("code_challenge_method", "S256");
        if !found.resource.is_empty() {
            q.append_pair("resource", &found.resource);
        }
        if let Some(scope) = &found.scope {
            q.append_pair("scope", scope);
        }
        // Google gives a refresh token only when asked for offline access (and again only on
        // consent): without one the sign-in would end within the hour. It asks which account
        // too, or a second Gmail would sign in as the browser's first; when it's known whose it
        // should be, it starts with them.
        if is_google(&found.issuer) {
            q.append_pair("access_type", "offline");
            match own.and_then(|o| o.hint.as_deref()) {
                Some(who) => q
                    .append_pair("prompt", "consent")
                    .append_pair("login_hint", who),
                None => q.append_pair("prompt", "consent select_account"),
            };
        }
    }
    Ok(Begun::Browser(Box::new(SignIn {
        url: open.to_string(),
        redirect,
        phone: None,
        listener,
        found,
        client_id,
        client_secret,
        auth_method,
        port,
        verifier,
        state,
    })))
}

/// The page the browser shows when it comes back.
fn page(title: &str, line: &str) -> String {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Trek</title><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><style>body{{font:16px/1.5 -apple-system,system-ui,sans-serif;background:#0a101c;color:#e8ecf4;display:flex;align-items:center;justify-content:center;height:100vh;margin:0}}main{{max-width:28rem;padding:2rem}}h1{{font-size:1.25rem;margin:0 0 .5rem}}p{{margin:0;color:#9aa6bd}}</style></head><body><main><h1>{title}</h1><p>{line}</p></main></body></html>"
    );
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

impl SignIn {
    /// The way back for the answer, should the page be opened on a phone.
    pub fn back(&mut self) -> Back {
        let (phone, has_it) = tokio::sync::oneshot::channel();
        self.phone = Some(has_it);
        Back {
            state: self.state.clone(),
            phone,
        }
    }

    /// Wait for the browser to come back (five minutes at most), then trade what it brings for
    /// tokens. Dropping this gives the sign-in up and closes the port.
    pub async fn finish(self) -> Result<Saved, String> {
        let (listener, phone, state) = (self.listener, self.phone, &self.state);
        let came = async move {
            let Some(phone) = phone else {
                return came_back(listener, state, false).await;
            };
            let answer = tokio::select! {
                here = came_back(listener, state, false) => return here,
                // A phone has the page, and the port here is closed. While none does, or the way
                // to one is gone, it's waited for here.
                Ok(answer) = phone => answer,
            };
            match answer.await {
                Ok(query) => answer_of(&query),
                Err(_) => std::future::pending().await,
            }
        };
        let came = tokio::time::timeout(SIGN_IN_TIMEOUT, came)
            .await
            .map_err(|_| "The browser didn't come back within five minutes.".to_string())??;
        // The sign-in that answered must be the one that was asked (RFC 9207).
        match &came.issuer {
            Some(iss) if *iss != self.found.issuer => {
                return Err("Another sign-in answered than the one Trek asked.".into());
            }
            None if self.found.names_itself => {
                return Err("The sign-in came back without saying who it was.".into());
            }
            _ => {}
        }
        let client = http()?;
        let granted = token_request(
            &client,
            &self.found.token,
            &self.client_id,
            self.client_secret.as_deref(),
            &self.auth_method,
            for_resource(
                &self.found.resource,
                vec![
                    ("grant_type", "authorization_code".to_string()),
                    ("code", came.code),
                    ("redirect_uri", self.redirect.clone()),
                    ("code_verifier", self.verifier.clone()),
                ],
            ),
        )
        .await
        .map_err(|e| format!("The sign-in didn't give a token: {}.", e.words()))?;
        Ok(Saved {
            issuer: self.found.issuer,
            token_endpoint: self.found.token,
            client_id: self.client_id,
            client_secret: self.client_secret,
            auth_method: self.auth_method,
            port: self.port,
            resource: self.found.resource,
            access: granted.access,
            refresh: granted.refresh,
            expires_at: granted.expires_at,
            scope: granted.scope.or(self.found.scope),
            who: granted.who,
        })
    }
}

/// The code the browser brings back to `listener` with this sign-in's `state` (another sign-in
/// that isn't OAuth discovery's, OpenRouter's own: `free_start`), or why it brought none. A
/// return with no state and no code is a no: OpenRouter sends no state back then.
pub(crate) async fn code_from_browser(
    listener: tokio::net::TcpListener,
    state: &str,
) -> Result<String, String> {
    came_back(listener, state, true).await.map(|came| came.code)
}

/// The browser's request to the callback that carries this sign-in's `state`.
/// `no_state_on_no`: the provider sends no `state` back when the user says no (OpenRouter), so a
/// return with neither a state nor a code is that no, not a stray visit.
async fn came_back(
    listener: tokio::net::TcpListener,
    state: &str,
    no_state_on_no: bool,
) -> Result<Came, String> {
    loop {
        let (mut sock, _) = listener
            .accept()
            .await
            .map_err(|e| format!("The port for the browser closed: {e}"))?;
        let mut raw = vec![];
        let mut buf = [0u8; 2048];
        // The whole head is read before the answer, though only its first line counts: a
        // socket closed with some of the request unread is reset, and a browser shows the
        // reset rather than the page. A browser's head fits well within the limit.
        while !raw.windows(4).any(|w| w == b"\r\n\r\n") && raw.len() < 16 * 1024 {
            match sock.read(&mut buf).await {
                Ok(n) if n > 0 => raw.extend_from_slice(&buf[..n]),
                _ => break,
            }
        }
        let head = String::from_utf8_lossy(&raw);
        let target = head
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("GET "))
            .and_then(|l| l.split_whitespace().next())
            .unwrap_or_default();
        let returned = url::Url::parse(&format!("http://127.0.0.1{target}"))
            .ok()
            .filter(|u| u.path() == CALLBACK);
        let query = returned
            .as_ref()
            .map(|u| query_of(u.query().unwrap_or_default()))
            .unwrap_or_default();
        let ours = query
            .get("state")
            .is_some_and(|s| trek_ipc::same_secret(s, state));
        let declined = no_state_on_no
            && returned.is_some()
            && !query.contains_key("state")
            && !query.contains_key("code");
        // Not ours: a favicon, a stray visit, another sign-in's return.
        let answer = if ours {
            Some(answer_of(&query))
        } else if declined {
            Some(Err("It was declined in the browser.".to_string()))
        } else {
            None
        };
        let reply = match &answer {
            Some(Ok(_)) => page("Signed in", "You can close this tab and go back to Trek."),
            Some(Err(_)) => page("Not signed in", "Trek says why. You can close this tab."),
            None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string(),
        };
        let _ = sock.write_all(reply.as_bytes()).await;
        let _ = sock.shutdown().await;
        if let Some(answer) = answer {
            return answer;
        }
    }
}

struct Came {
    code: String,
    issuer: Option<String>,
}

/// What a callback with this sign-in's `state` brought: the code, or why there's none.
fn answer_of(query: &Query) -> Result<Came, String> {
    if let Some(code) = query.get("code") {
        return Ok(Came {
            code: code.clone(),
            issuer: query.get("iss").cloned(),
        });
    }
    Err(match query.get("error").map(String::as_str) {
        Some("access_denied") => "It was declined in the browser.".to_string(),
        Some(e) => format!(
            "The sign-in said: {}.",
            query.get("error_description").map_or(e, String::as_str)
        ),
        None => "The browser came back with nothing.".to_string(),
    })
}

/// `saved` with a new access token, got with its refresh token (which the server may replace).
pub async fn refresh(saved: &Saved) -> Result<Saved, Refused> {
    let Some(refresh) = &saved.refresh else {
        return Err(Refused::SignInAgain(
            "the sign-in ended and can't be renewed".into(),
        ));
    };
    safe(&saved.token_endpoint).map_err(Refused::SignInAgain)?;
    let client = http().map_err(Refused::Later)?;
    let granted = token_request(
        &client,
        &saved.token_endpoint,
        &saved.client_id,
        saved.client_secret.as_deref(),
        &saved.auth_method,
        for_resource(
            &saved.resource,
            vec![
                ("grant_type", "refresh_token".to_string()),
                ("refresh_token", refresh.clone()),
            ],
        ),
    )
    .await?;
    Ok(Saved {
        access: granted.access,
        refresh: granted.refresh.or_else(|| saved.refresh.clone()),
        expires_at: granted.expires_at,
        scope: granted.scope.or_else(|| saved.scope.clone()),
        who: granted.who.or_else(|| saved.who.clone()),
        ..saved.clone()
    })
}

/// Whose Google account the sign-in kept under `key` is, asked of Google with the sign-in
/// itself, for one that never said ([`Saved::who`]). `app` is the server it was made for
/// (`mcp_catalog`'s id), which is what it may ask: Gmail's profile, whose Drive it is, or the
/// first calendar, which goes by its owner's address. Docs, Sheets and Slides ask Drive too: the
/// sign-ins that never said are from before 0.4.82, when those came with Drive's permissions.
/// `None`: Google didn't say.
pub async fn google_account(key: &str, app: &str) -> Option<String> {
    let (url, at) = match app {
        "gmail" => (
            "https://gmail.googleapis.com/gmail/v1/users/me/profile",
            "/emailAddress",
        ),
        "googledrive" | "googledocs" | "googlesheets" | "googleslides" => (
            "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)",
            "/user/emailAddress",
        ),
        "googlecalendar" => (
            "https://www.googleapis.com/calendar/v3/users/me/calendarList/primary",
            "/id",
        ),
        _ => return None,
    };
    if !crate::stand_in::may_ask_google() {
        return None;
    }
    let token = token(key, false).await.ok()?;
    let body: Value = http()
        .ok()?
        .get(&*crate::stand_in::at(url))
        .bearer_auth(token)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    (body.pointer(at)?.as_str())
        .map(str::trim)
        .filter(|a| a.contains('@'))
        .map(str::to_string)
}

/// [`google_account`] for each of `all` (what its sign-in is kept under, and its app), a few at a
/// time, in the same order.
pub async fn google_accounts(all: Vec<(String, &'static str)>) -> Vec<Option<String>> {
    use futures::StreamExt as _;
    const AT_ONCE: usize = 4;
    let ask = |(key, app): (String, &'static str)| async move { google_account(&key, app).await };
    let asks: Vec<_> = all.into_iter().map(ask).collect();
    futures::stream::iter(asks)
        .buffered(AT_ONCE)
        .collect()
        .await
}

/// One renewal at a time for each server: a refresh token is often good for one use, so two
/// sessions asking at once must not both spend it.
fn turn(server: &str) -> Arc<tokio::sync::Mutex<()>> {
    static TURNS: Mutex<Option<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = Mutex::new(None);
    TURNS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .entry(server.to_string())
        .or_default()
        .clone()
}

/// Run `work` (on a blocking thread) in server `name`'s turn: after any renewal of its sign-in
/// under way, and before the next. Saving a new sign-in, signing out and removing a server
/// take it, so a renewal that started before can't write its tokens over them. `None`: `work`
/// panicked.
pub fn in_turn<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> impl std::future::Future<Output = Option<T>> + Send + 'static {
    let turn = turn(name);
    async move {
        let _mine = turn.lock().await;
        tokio::task::spawn_blocking(work).await.ok()
    }
}

/// What a renewal of `was` (`fresh`) does with what's saved for `server` now: kept, if the
/// sign-in there is still the one renewed; else left as it is (signed out, removed or signed
/// in again meanwhile). The access token to call with: the fresh one, or the sign-in saved
/// since.
fn keep_renewed(server: &str, was: &Saved, fresh: &Saved) -> Result<String, Refused> {
    use trek_core::settings::secrets;
    let now = secrets::mcp_sign_in(server).and_then(|t| Saved::parse(&t));
    match now {
        None if secrets::mcp_signed_out(server) => {
            Err(Refused::SignInAgain("it was signed out".into()))
        }
        Some(now) if now.client_id != was.client_id || now.refresh != was.refresh => Ok(now.access),
        // The same, or one that can't be read just now: `was` is spent, so `fresh` is all there is.
        _ => {
            let kept = secrets::set_renewed_mcp_sign_in(server, &fresh.text());
            if kept.is_err() {
                tracing::warn!(
                    "couldn't save the renewed sign-in of MCP server {server} yet: kept until it can be"
                );
            }
            Ok(fresh.access.clone())
        }
    }
}

/// The access token of the sign-in kept under `name` (a server's, or the one its account's
/// servers share), renewed first when it's at its end (or
/// `renew`: the server just turned the saved one down). The Keychain is read and written here,
/// off the caller's thread.
pub async fn token(name: &str, renew: bool) -> Result<String, Refused> {
    let turn = turn(name);
    let _mine = turn.lock().await;
    let saved = saved(name).await;
    token_of(name, saved, renew).await
}

/// How long a sign-in that couldn't be renewed is left alone by `renew_ahead`.
const AHEAD_AGAIN: Duration = Duration::from_secs(10 * 60);

/// Renew the sign-in kept under `name` as an agent's session starts, if it's at its end, so the
/// agent's first call needn't wait for it (each call renews it too, when it must: `token`). One
/// that couldn't be renewed isn't asked about again for a while, however many sessions start,
/// unless what's saved has changed since: the user signed in again. Why it failed, when this
/// tried and it did.
pub async fn renew_ahead(name: &str) -> Option<Refused> {
    static FAILED: Mutex<Option<HashMap<String, (Instant, u64)>>> = Mutex::new(None);
    let turn = turn(name);
    let _mine = turn.lock().await;
    let saved = saved(name).await;
    let mark = {
        use std::hash::{DefaultHasher, Hash as _, Hasher as _};
        let mut h = DefaultHasher::new();
        saved.as_ref().map(Saved::text).hash(&mut h);
        h.finish()
    };
    let failed = || FAILED.lock().unwrap_or_else(|e| e.into_inner());
    if (failed().as_ref().and_then(|f| f.get(name)))
        .is_some_and(|(at, was)| *was == mark && at.elapsed() < AHEAD_AGAIN)
    {
        return None;
    }
    match token_of(name, saved, false).await {
        Ok(_) => {
            if let Some(f) = failed().as_mut() {
                f.remove(name);
            }
            None
        }
        Err(e) => {
            failed()
                .get_or_insert_with(HashMap::new)
                .insert(name.to_string(), (Instant::now(), mark));
            Some(e)
        }
    }
}

/// What's kept under `name`, read off the caller's thread.
async fn saved(name: &str) -> Option<Saved> {
    let server = name.to_string();
    tokio::task::spawn_blocking(move || {
        trek_core::settings::secrets::mcp_sign_in(&server).and_then(|t| Saved::parse(&t))
    })
    .await
    .ok()
    .flatten()
}

/// `token`, of what was `saved` under `name`, in its turn.
async fn token_of(name: &str, saved: Option<Saved>, renew: bool) -> Result<String, Refused> {
    let saved = saved.ok_or_else(|| Refused::SignInAgain("it isn't signed in".into()))?;
    if !renew && !saved.stale() {
        return Ok(saved.access);
    }
    let fresh = match refresh(&saved).await {
        Ok(fresh) => fresh,
        // Its end was only near: what's saved may still do for this call.
        Err(Refused::Later(_)) if !renew && saved.expires_at.is_some_and(|at| now() < at) => {
            return Ok(saved.access);
        }
        Err(e) => return Err(e),
    };
    let server = name.to_string();
    tokio::task::spawn_blocking(move || keep_renewed(&server, &saved, &fresh))
        .await
        .map_err(|e| Refused::Later(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A renewal that lands after a sign-out, a removal or a new sign-in doesn't write its
    /// tokens back over them.
    #[test]
    fn a_renewal_keeps_its_tokens_only_while_the_sign_in_is_the_one_it_renewed() {
        use trek_core::settings::secrets::{delete_mcp_sign_in, mcp_sign_in, set_mcp_sign_in};
        let server = "renewal-race";
        let signed = |access: &str, refresh: &str| Saved {
            issuer: "https://auth.example.com".into(),
            token_endpoint: "https://auth.example.com/token".into(),
            client_id: "trek".into(),
            client_secret: None,
            auth_method: "none".into(),
            port: 0,
            resource: "https://mcp.example.com".into(),
            access: access.into(),
            refresh: Some(refresh.into()),
            expires_at: None,
            scope: None,
            who: None,
        };
        let saved = || mcp_sign_in(server).and_then(|t| Saved::parse(&t));
        let (a, renewed) = (signed("a1", "ra"), signed("a2", "ra2"));
        // Still the same sign-in: kept.
        set_mcp_sign_in(server, &a.text()).unwrap();
        assert_eq!(keep_renewed(server, &a, &renewed).unwrap(), "a2");
        assert_eq!(saved(), Some(renewed.clone()));
        // Signed out meanwhile: it stays signed out.
        delete_mcp_sign_in(server);
        assert!(keep_renewed(server, &renewed, &signed("a3", "ra3")).is_err());
        assert_eq!(saved(), None);
        // Signed in again (as someone else, maybe): that sign-in stays, and is what's used.
        let b = signed("b1", "rb");
        set_mcp_sign_in(server, &b.text()).unwrap();
        assert_eq!(
            keep_renewed(server, &renewed, &signed("a3", "ra3")).unwrap(),
            "b1"
        );
        assert_eq!(saved(), Some(b));
        // One that can't be read just now isn't signed out: what the renewal gave is all there is,
        // the token before it being spent.
        let head = trek_core::settings::secrets::mcp_sign_in_account(server, 0);
        trek_core::keychain::plant_locked(&head, "1\nunreadable");
        assert_eq!(saved(), None);
        let c = signed("c1", "rc");
        assert_eq!(keep_renewed(server, &renewed, &c).unwrap(), "c1");
        assert_eq!(saved(), Some(c));
        delete_mcp_sign_in(server);
    }
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_bearer_challenge_is_read_apart_from_the_others() {
        // Two challenges in one header: DPoP's parameters aren't Bearer's.
        let c = challenge([
            r#"Bearer resource_metadata="https://api.example.com/.well-known/oauth-protected-resource/mcp", scope="mcp", DPoP algs="EdDSA ES256""#,
        ])
        .unwrap();
        assert_eq!(
            c.resource_metadata.as_deref(),
            Some("https://api.example.com/.well-known/oauth-protected-resource/mcp")
        );
        assert_eq!(c.scope.as_deref(), Some("mcp"));
        // A comma inside a quoted value, a realm first, an error, and no metadata at all.
        let c = challenge([
            r#"Bearer realm="OAuth", error="invalid_token", error_description="Missing, or invalid", scope="read write""#,
        ])
        .unwrap();
        assert_eq!(c.scope.as_deref(), Some("read write"));
        assert_eq!(c.error.as_deref(), Some("invalid_token"));
        assert_eq!(c.resource_metadata, None);
        // Across two header lines, and a scheme by itself.
        let c = challenge(["Basic realm=\"x\"", "Bearer"]).unwrap();
        assert_eq!(c, Challenge::default());
        assert_eq!(challenge(["Basic realm=\"x\", scope=\"no\""]), None);
    }

    #[test]
    fn metadata_is_looked_for_where_the_spec_says() {
        let at = |s: &str| issuer_documents(&url::Url::parse(s).unwrap());
        assert_eq!(
            at("https://auth.example.com"),
            [
                "https://auth.example.com/.well-known/oauth-authorization-server",
                "https://auth.example.com/.well-known/openid-configuration",
            ]
        );
        assert_eq!(
            at("https://auth.example.com/tenant1"),
            [
                "https://auth.example.com/.well-known/oauth-authorization-server/tenant1",
                "https://auth.example.com/.well-known/openid-configuration/tenant1",
                "https://auth.example.com/tenant1/.well-known/openid-configuration",
            ]
        );
        assert!(covers(
            "https://mcp.example.com/mcp",
            "https://mcp.example.com/mcp/"
        ));
        assert!(covers(
            "https://mcp.example.com/mcp",
            "https://mcp.example.com/mcp/acme"
        ));
        assert!(!covers(
            "https://mcp.example.com/mcp",
            "https://mcp.example.com/mcp2"
        ));
        assert!(!covers(
            "https://other.example.com/mcp",
            "https://mcp.example.com/mcp"
        ));
        // Only https, or this computer.
        assert!(safe("http://mcp.example.com/mcp").is_err());
        assert!(safe("http://127.0.0.1:9/mcp").is_ok());
        assert!(safe("https://mcp.example.com/mcp").is_ok());
        // RFC 7636's own example.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    /// One request off `sock`: its first line, its head and its body.
    async fn request(sock: &mut tokio::net::TcpStream) -> (String, String, String) {
        let mut raw = vec![];
        let mut buf = [0u8; 4096];
        loop {
            let n = sock.read(&mut buf).await.unwrap_or(0);
            if n == 0 {
                return Default::default();
            }
            raw.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&raw).to_string();
            if let Some(split) = text.find("\r\n\r\n") {
                let head = text[..split].to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                if raw.len() >= split + 4 + len {
                    let line = head.lines().next().unwrap_or_default().to_string();
                    let body = String::from_utf8_lossy(&raw[split + 4..split + 4 + len]);
                    return (line, head, body.to_string());
                }
            }
        }
    }

    fn reply(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    fn json_reply(body: Value) -> String {
        reply(
            "200 OK",
            "Content-Type: application/json\r\n",
            &body.to_string(),
        )
    }

    /// A server that wants a sign-in, and the sign-in, on one port: `answer` gets each
    /// request's line, head and body, and the server's own address.
    async fn serve(
        answer: impl Fn(&str, &str, &str, &str) -> String + Send + Sync + 'static,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let me = base.clone();
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let (line, head, body) = request(&mut sock).await;
                let _ = sock
                    .write_all(answer(&line, &head, &body, &me).as_bytes())
                    .await;
                let _ = sock.shutdown().await;
            }
        });
        (base, task)
    }

    fn form(body: &str) -> HashMap<String, String> {
        url::form_urlencoded::parse(body.as_bytes())
            .into_owned()
            .collect()
    }

    /// An ID token for `email` (unsigned: Trek only reads who it's for).
    fn id_token(email: &str) -> String {
        let part =
            |v: Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
        format!(
            "{}.{}.sig",
            part(json!({ "alg": "none" })),
            part(json!({ "email": email }))
        )
    }

    /// The whole of it against a server like the ones out there: its 401 names its metadata,
    /// the sign-in has a path (so its own metadata is at the path-inserted place), Trek
    /// registers, the browser comes back, and the code is traded with PKCE and the resource.
    /// Then the token is renewed with a refresh token good for one use.
    #[tokio::test]
    async fn signing_in_goes_from_the_401_to_tokens_and_renews_them() {
        static REGISTERED: AtomicUsize = AtomicUsize::new(0);
        static SPENT: AtomicUsize = AtomicUsize::new(0);
        static CHALLENGE: Mutex<String> = Mutex::new(String::new());
        let (base, _server) = serve(|line, head, body, me| {
            let issuer = format!("{me}/api/auth");
            match line.split_whitespace().collect::<Vec<_>>()[..] {
                ["POST", "/mcp", _] => reply(
                    "401 Unauthorized",
                    &format!("WWW-Authenticate: Bearer resource_metadata=\"{me}/.well-known/oauth-protected-resource/mcp\", scope=\"mcp\", DPoP algs=\"ES256\"\r\n"),
                    "",
                ),
                ["GET", "/.well-known/oauth-protected-resource/mcp", _] => json_reply(json!({
                    "resource": format!("{me}/mcp"),
                    "authorization_servers": [issuer],
                    "scopes_supported": ["mcp"],
                })),
                ["GET", "/.well-known/oauth-authorization-server/api/auth", _] => json_reply(json!({
                    "issuer": issuer,
                    "authorization_endpoint": format!("{issuer}/authorize"),
                    "token_endpoint": format!("{issuer}/token"),
                    "registration_endpoint": format!("{issuer}/register"),
                    "code_challenge_methods_supported": ["S256"],
                    "scopes_supported": ["openid", "profile", "offline_access", "mcp"],
                    "token_endpoint_auth_methods_supported": ["none", "client_secret_basic"],
                    "authorization_response_iss_parameter_supported": true,
                })),
                ["POST", "/api/auth/register", _] => {
                    REGISTERED.fetch_add(1, Ordering::SeqCst);
                    let asked: Value = serde_json::from_str(body).unwrap();
                    assert_eq!(asked["client_name"], "Trek");
                    assert_eq!(asked["token_endpoint_auth_method"], "none");
                    assert_eq!(asked["application_type"], "native");
                    assert!(asked["redirect_uris"][0].as_str().unwrap().starts_with("http://127.0.0.1:"));
                    assert_eq!(asked["grant_types"], json!(["authorization_code", "refresh_token"]));
                    reply("201 Created", "Content-Type: application/json\r\n", &json!({ "client_id": "trek-1" }).to_string())
                }
                ["POST", "/api/auth/token", _] => {
                    assert!(head.to_ascii_lowercase().contains("application/x-www-form-urlencoded"), "{head}");
                    let f = form(body);
                    assert_eq!(f["client_id"], "trek-1");
                    assert_eq!(f["resource"], format!("{me}/mcp"));
                    match f["grant_type"].as_str() {
                        "authorization_code" => {
                            assert_eq!(f["code"], "the-code");
                            assert!(f["redirect_uri"].ends_with("/callback"));
                            // The verifier is the one whose challenge the browser carried.
                            assert_eq!(pkce_challenge(&f["code_verifier"]), *CHALLENGE.lock().unwrap());
                            json_reply(json!({ "access_token": "a-1", "refresh_token": "r-1", "expires_in": 3600, "token_type": "Bearer", "id_token": id_token("pat@example.com") }))
                        }
                        "refresh_token" if f["refresh_token"] == "r-1" && SPENT.fetch_add(1, Ordering::SeqCst) == 0 => json_reply(json!({ "access_token": "a-2", "refresh_token": "r-2", "expires_in": "1800" })),
                        // Spent: a refresh token is good once.
                        _ => reply("400 Bad Request", "Content-Type: application/json\r\n", &json!({ "error": "invalid_grant", "error_description": "The refresh token was used before" }).to_string()),
                    }
                }
                _ => reply("404 Not Found", "", ""),
            }
        })
        .await;

        let server = format!("{base}/mcp");
        let Begun::Browser(sign_in) = begin(&server, None).await.unwrap() else {
            panic!("it wants a sign-in");
        };
        let open = url::Url::parse(&sign_in.url).unwrap();
        assert!(
            sign_in
                .url
                .starts_with(&format!("{base}/api/auth/authorize?"))
        );
        let q: HashMap<String, String> = open.query_pairs().into_owned().collect();
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["client_id"], "trek-1");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["resource"], server);
        // What the server asked for, then staying signed in and who it is, as the sign-in offers.
        assert_eq!(q["scope"], "mcp offline_access openid profile");
        *CHALLENGE.lock().unwrap() = q["code_challenge"].clone();
        let (redirect, state) = (q["redirect_uri"].clone(), q["state"].clone());

        // The browser: first something that isn't this sign-in's return, then the real thing.
        let issuer = format!("{base}/api/auth");
        let browser = tokio::spawn(async move {
            let client = reqwest::Client::new();
            let stray = client
                .get(format!("{redirect}?code=x&state=someone-elses"))
                .send()
                .await
                .unwrap();
            assert_eq!(stray.status().as_u16(), 404);
            let back = client
                .get(&redirect)
                .query(&[
                    ("code", "the-code"),
                    ("state", state.as_str()),
                    ("iss", issuer.as_str()),
                ])
                .send()
                .await
                .unwrap();
            assert!(back.text().await.unwrap().contains("Signed in"));
        });
        let saved = sign_in.finish().await.unwrap();
        browser.await.unwrap();
        assert_eq!(saved.access, "a-1");
        assert_eq!(saved.refresh.as_deref(), Some("r-1"));
        assert_eq!(saved.who.as_deref(), Some("pat@example.com"));
        assert_eq!(saved.client_id, "trek-1");
        assert_eq!(saved.auth_method, "none");
        assert_eq!(saved.resource, server);
        assert!(!saved.stale());
        assert_eq!(Saved::parse(&saved.text()).as_ref(), Some(&saved));

        // Renewed: the new tokens replace the old, and who it is stays.
        let fresh = refresh(&saved).await.unwrap();
        assert_eq!(
            (fresh.access.as_str(), fresh.refresh.as_deref()),
            ("a-2", Some("r-2"))
        );
        assert_eq!(fresh.who.as_deref(), Some("pat@example.com"));
        assert!(
            fresh
                .expires_at
                .is_some_and(|at| at > now() + 1700 && at <= now() + 1800)
        );
        // The spent one is turned down: that's a sign-in over, not a hiccup.
        assert_eq!(
            refresh(&saved).await,
            Err(Refused::SignInAgain(
                "The refresh token was used before".into()
            ))
        );

        // Signing in again while the port is free carries on as the same client. Tests running
        // alongside open ports too, and one may have taken it since: then Trek registers afresh,
        // for the port it has.
        let Begun::Browser(again) = begin(&server, Some(&saved)).await.unwrap() else {
            panic!("it still wants a sign-in");
        };
        let registered = REGISTERED.load(Ordering::SeqCst);
        if again.port == saved.port {
            assert_eq!(registered, 1, "not registered twice");
        } else {
            assert_eq!(registered, 2, "a new port is a new registration");
            assert!(again.redirect.contains(&format!(":{}/", again.port)));
        }
    }

    #[tokio::test]
    async fn a_sign_in_that_cant_be_trusted_or_used_says_why() {
        // No registration: the words say what to do instead.
        let (base, _a) =
            serve(
                |line, _, _, me| match line.split_whitespace().collect::<Vec<_>>()[..] {
                    ["POST", "/mcp", _] => {
                        reply("401 Unauthorized", "WWW-Authenticate: Bearer\r\n", "")
                    }
                    ["GET", "/.well-known/oauth-protected-resource/mcp", _] => {
                        reply("404 Not Found", "", "")
                    }
                    // The fallback place, with no path.
                    ["GET", "/.well-known/oauth-protected-resource", _] => {
                        json_reply(json!({ "authorization_servers": [me] }))
                    }
                    ["GET", "/.well-known/oauth-authorization-server", _] => json_reply(json!({
                        "issuer": me,
                        "authorization_endpoint": format!("{me}/authorize"),
                        "token_endpoint": format!("{me}/token"),
                        "code_challenge_methods_supported": ["S256"],
                    })),
                    _ => reply("404 Not Found", "", ""),
                },
            )
            .await;
        let Door::SignIn(found) = discover(&format!("{base}/mcp")).await.unwrap() else {
            panic!("it wants a sign-in");
        };
        assert_eq!(found.register, None);
        // Nothing asked for, so nothing is added.
        assert_eq!(found.scope, None);
        let said = begin(&format!("{base}/mcp"), None).await.err().unwrap();
        assert!(
            said.contains("doesn't let apps register themselves"),
            "{said}"
        );

        // Metadata that names another issuer, and a sign-in without PKCE, aren't used.
        let (base, _b) = serve(|line, _, _, me| match line.split_whitespace().collect::<Vec<_>>()[..] {
            ["POST", "/mcp", _] => reply("401 Unauthorized", "", ""),
            ["GET", "/.well-known/oauth-protected-resource/mcp", _] => json_reply(json!({ "authorization_servers": [me] })),
            ["GET", "/.well-known/oauth-authorization-server", _] => json_reply(json!({ "issuer": "https://elsewhere.example.com", "authorization_endpoint": format!("{me}/a"), "token_endpoint": format!("{me}/t"), "code_challenge_methods_supported": ["S256"] })),
            ["GET", "/.well-known/openid-configuration", _] => json_reply(json!({ "issuer": me, "authorization_endpoint": format!("{me}/a"), "token_endpoint": format!("{me}/t") })),
            _ => reply("404 Not Found", "", ""),
        })
        .await;
        let said = discover(&format!("{base}/mcp")).await.err().unwrap();
        assert!(said.contains("PKCE"), "{said}");

        // A server that answers without a token has no sign-in; one that says nothing useful
        // says so.
        let (base, _c) =
            serve(
                |line, _, _, _| match line.split_whitespace().collect::<Vec<_>>()[..] {
                    ["POST", "/open", _] => {
                        json_reply(json!({ "jsonrpc": "2.0", "id": 1, "result": {} }))
                    }
                    ["POST", "/mcp", _] => {
                        reply("401 Unauthorized", "WWW-Authenticate: Bearer\r\n", "")
                    }
                    _ => reply("404 Not Found", "", ""),
                },
            )
            .await;
        assert_eq!(discover(&format!("{base}/open")).await, Ok(Door::Open));
        let said = discover(&format!("{base}/mcp")).await.err().unwrap();
        assert!(said.contains("doesn't say where"), "{said}");
    }

    /// A sign-in that's over was asked about again by every session that started. Signing in
    /// again is seen at once, and an agent's call still asks by itself.
    #[tokio::test]
    async fn a_sign_in_that_cant_be_renewed_isnt_asked_about_by_every_session() {
        use trek_core::settings::secrets::{delete_mcp_sign_in, set_mcp_sign_in};
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        let asked = || ASKED.load(Ordering::SeqCst);
        let (base, _server) = serve(|_, _, body, _| {
            ASKED.fetch_add(1, Ordering::SeqCst);
            match form(body)["refresh_token"].as_str() {
                "good" => json_reply(
                    json!({ "access_token": "a-2", "refresh_token": "good", "expires_in": 1 }),
                ),
                _ => reply(
                    "400 Bad Request",
                    "Content-Type: application/json\r\n",
                    &json!({ "error": "invalid_grant" }).to_string(),
                ),
            }
        })
        .await;
        let name = "renewed-ahead";
        let keep = |refresh: &str| {
            let saved = Saved {
                issuer: base.clone(),
                token_endpoint: format!("{base}/token"),
                client_id: "trek".into(),
                client_secret: None,
                auth_method: "none".into(),
                port: 0,
                resource: format!("{base}/mcp"),
                access: "a-1".into(),
                refresh: Some(refresh.into()),
                expires_at: Some(1),
                scope: None,
                who: None,
            };
            set_mcp_sign_in(name, &saved.text()).unwrap();
        };
        keep("over");
        assert!(matches!(
            renew_ahead(name).await,
            Some(Refused::SignInAgain(_))
        ));
        for _ in 0..20 {
            assert_eq!(renew_ahead(name).await, None);
        }
        assert_eq!(asked(), 1, "twenty more sessions asked nothing");
        assert!(token(name, false).await.is_err());
        assert_eq!(asked(), 2, "a call asks by itself");
        // Signed in again: renewed at once, each time it's at its end.
        keep("good");
        assert_eq!(renew_ahead(name).await, None);
        assert_eq!(renew_ahead(name).await, None);
        assert_eq!(asked(), 4);
        delete_mcp_sign_in(name);
    }

    /// Trek says who it is to every server, signing in or checking: Mermaid's refuses a client
    /// that says nothing. A `User-Agent` the user set on the server wins.
    #[tokio::test]
    async fn servers_are_told_it_is_trek() {
        let (base, _) = serve(|_, head, body, _| {
            let head = head.to_ascii_lowercase();
            let agent = head
                .lines()
                .find_map(|l| l.strip_prefix("user-agent: "))
                .unwrap_or_default()
                .to_string();
            if agent != format!("trek/{}", trek_core::VERSION) && agent != "mine/1" {
                return reply("403 Forbidden", "", "");
            }
            let asked: Value = serde_json::from_str(body).unwrap_or_default();
            let result = match asked["method"].as_str() {
                Some("tools/list") => json!({ "tools": [{ "name": agent.replace(['/', '.'], "_"), "inputSchema": {} }] }),
                _ => json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": { "name": "x", "version": "1" } }),
            };
            json_reply(json!({ "jsonrpc": "2.0", "id": asked["id"], "result": result }))
        })
        .await;
        let url = format!("{base}/mcp");
        assert_eq!(discover(&url).await, Ok(Door::Open));
        let server = crate::McpServer::http("x", url.clone(), vec![]);
        let tools = crate::mcp_check::list_tools(&server).await.unwrap();
        assert!(tools[0].starts_with("trek_"), "{tools:?}");
        let server = crate::McpServer::http("x", url, vec![("User-Agent".into(), "mine/1".into())]);
        let tools = crate::mcp_check::list_tools(&server).await.unwrap();
        assert_eq!(tools, ["mine_1"]);
    }

    /// Every server Settings lists, asked for real: the ones that sign in let Trek find their
    /// sign-in and register (up to the page for the browser), the open one answers, and the
    /// one that takes a token has no self-registration. It asks the vendors' servers and leaves
    /// a client named Trek registered at each, so it runs only when asked for:
    /// `cargo test -p trek-agents listed_servers -- --ignored --nocapture`, after a change to
    /// the list (`TREK_LISTED_ONLY=gmail,outlook` for just those).
    #[tokio::test]
    #[ignore = "asks the vendors' real servers"]
    async fn listed_servers_let_trek_in_the_way_the_list_says() {
        use trek_core::mcp_catalog::{Access, ENTRIES};
        let mut wrong = vec![];
        let only = std::env::var("TREK_LISTED_ONLY").unwrap_or_default();
        for entry in ENTRIES
            .iter()
            .filter(|e| only.is_empty() || only.split(',').any(|c| c == e.id))
        {
            // One at the user's own address, or a command, has nothing here to ask. Nor does the
            // user's own JupyterLab, unless it was asked for by name.
            if entry.asks_address()
                || (only.is_empty() && entry.url.starts_with("http://localhost"))
                || (entry.runs_here() && entry.access != Access::DeviceCode)
            {
                println!(
                    "{}: at your own address, or runs on this computer",
                    entry.name
                );
                continue;
            }
            let found = match entry.access {
                Access::SignIn => match begin(entry.url, None).await {
                    Ok(Begun::Browser(sign_in)) => {
                        let page = url::Url::parse(&sign_in.url).unwrap();
                        Ok(format!(
                            "signs in at {}{} as a client that proves itself by {:?}, asking for {:?}",
                            page.host_str().unwrap_or_default(),
                            page.path(),
                            sign_in.auth_method,
                            sign_in.found.scope
                        ))
                    }
                    Ok(Begun::Open) => Err("answers without a sign-in".to_string()),
                    Err(why) => Err(why),
                },
                Access::Open => match discover(entry.url).await {
                    Ok(Door::Open) => Ok("answers without a sign-in".to_string()),
                    Ok(Door::SignIn(_)) => Err("wants a sign-in".to_string()),
                    Err(why) => Err(why),
                },
                // As a client the user made (a made-up one: nothing is sent to Google but the
                // discovery): Trek reaches Google's sign-in page, asking for offline access.
                Access::OwnClient { scope, .. } => {
                    let own = OwnClient {
                        id: "probe.apps.googleusercontent.com".into(),
                        secret: Some("probe".into()),
                        scope: Some(scope.to_string()),
                        shared: false,
                        hint: None,
                    };
                    match begin_with(entry.url, None, Some(&own)).await {
                        Ok(Begun::Browser(sign_in))
                            if sign_in.url.contains("access_type=offline") =>
                        {
                            Ok(format!(
                                "signs in as your client, at {}",
                                sign_in.found.authorize
                            ))
                        }
                        Ok(Begun::Browser(_)) => Err("no offline access asked for".into()),
                        Ok(Begun::Open) => Err("treated as open".into()),
                        Err(why) => Err(why),
                    }
                }
                Access::DeviceCode => Ok("runs on this computer and signs in itself".to_string()),
                Access::Cli { .. } => Ok("runs on this computer as its command line's user".into()),
                Access::Browser { .. } => Ok("runs on this computer through your browser".into()),
                Access::Token { .. } => match discover(entry.url).await {
                    Ok(Door::SignIn(found)) if found.register.is_none() => {
                        Ok("has a sign-in clients can't register for: a token it is".to_string())
                    }
                    // One whose registration turns Trek away takes the token after all.
                    Ok(Door::SignIn(_)) => match begin(entry.url, None).await {
                        Err(why) => Ok(format!("turns registration away ({why}): a token it is")),
                        Ok(_) => Err("lets clients register: it could sign in".to_string()),
                    },
                    // Two list their tools to anyone, and refuse at the call.
                    Ok(Door::Open) if ["kaggle", "greptile"].contains(&entry.id) => {
                        Ok("shows its tools to anyone; a call takes a token".to_string())
                    }
                    Ok(Door::Open) => Err("answers without a token".to_string()),
                    // No metadata Trek can use is as good a reason for a token.
                    Err(why) => Ok(format!("can't be signed in to ({why})")),
                },
            };
            match found {
                Ok(how) => println!("{}: {how}", entry.name),
                Err(why) => {
                    println!("{}: NOT AS LISTED: {why}", entry.name);
                    wrong.push(entry.name);
                }
            }
        }
        assert!(wrong.is_empty(), "not as listed: {wrong:?}");
    }

    #[tokio::test]
    async fn the_browser_saying_no_ends_the_sign_in() {
        let (base, _server) = serve(|line, _, _, me| match line.split_whitespace().collect::<Vec<_>>()[..] {
            ["POST", "/mcp", _] => reply("401 Unauthorized", "", ""),
            ["GET", "/.well-known/oauth-protected-resource/mcp", _] => json_reply(json!({ "authorization_servers": [me] })),
            ["GET", "/.well-known/oauth-authorization-server", _] => json_reply(json!({ "issuer": me, "authorization_endpoint": format!("{me}/a"), "token_endpoint": format!("{me}/t"), "registration_endpoint": format!("{me}/r"), "code_challenge_methods_supported": ["S256"], "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post"] })),
            // A server that hands out a secret, as some do.
            ["POST", "/r", _] => json_reply(json!({ "client_id": "c", "client_secret": "s", "token_endpoint_auth_method": "client_secret_post" })),
            _ => reply("404 Not Found", "", ""),
        })
        .await;
        let Begun::Browser(sign_in) = begin(&format!("{base}/mcp"), None).await.unwrap() else {
            panic!("it wants a sign-in");
        };
        assert_eq!(sign_in.auth_method, "client_secret_post");
        assert_eq!(sign_in.client_secret.as_deref(), Some("s"));
        let q: HashMap<String, String> = url::Url::parse(&sign_in.url)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
        assert!(
            !q.contains_key("scope"),
            "no scope was asked for, so none is sent"
        );
        let (redirect, state) = (q["redirect_uri"].clone(), q["state"].clone());
        tokio::spawn(async move {
            let _ = reqwest::Client::new()
                .get(&redirect)
                .query(&[("error", "access_denied"), ("state", state.as_str())])
                .send()
                .await;
        });
        assert_eq!(
            sign_in.finish().await.err().as_deref(),
            Some("It was declined in the browser.")
        );
    }

    /// The page open on a phone: the sign-in takes what came back there, once, and only its own;
    /// it's checked as its own browser's answer is, the issuer with it. A port the phone says is
    /// taken isn't come back to, though the client was registered for it.
    #[tokio::test]
    async fn a_phone_brings_the_answer_and_it_is_checked_here() {
        let (base, _server) = serve(|line, _, body, me| match line.split_whitespace().collect::<Vec<_>>()[..] {
            ["POST", "/mcp", _] => reply("401 Unauthorized", "", ""),
            ["GET", "/.well-known/oauth-protected-resource/mcp", _] => json_reply(json!({ "authorization_servers": [me] })),
            ["GET", "/.well-known/oauth-authorization-server", _] => json_reply(json!({ "issuer": me, "authorization_endpoint": format!("{me}/a"), "token_endpoint": format!("{me}/t"), "registration_endpoint": format!("{me}/r"), "code_challenge_methods_supported": ["S256"], "authorization_response_iss_parameter_supported": true })),
            ["POST", "/r", _] => json_reply(json!({ "client_id": "c" })),
            ["POST", "/t", _] if form(body)["code"] == "from a phone+" => json_reply(json!({ "access_token": "a", "refresh_token": "r" })),
            _ => reply("404 Not Found", "", ""),
        })
        .await;
        let server = format!("{base}/mcp");
        let start = async |was: Option<&Saved>, avoid: &[u16]| {
            let begun = begin_avoiding(&server, was, None, avoid).await.unwrap();
            let Begun::Browser(mut sign_in) = begun else {
                panic!("it wants a sign-in");
            };
            let back = sign_in.back().to_a_phone();
            (sign_in, back)
        };
        let (sign_in, mut back) = start(None, &[]).await;
        let (state, port) = (sign_in.state.clone(), sign_in.port);
        let finished = tokio::spawn(sign_in.finish());
        // The port is the phone's to listen on: it's let go of here.
        while tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            back.take("code=x&state=another"),
            Err("That came from another sign-in.")
        );
        assert_eq!(
            back.take("code=x"),
            Err("That came from another sign-in."),
            "nothing says whose it is"
        );
        let answer = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("code", "from a phone+")
            .append_pair("state", &state)
            .append_pair("iss", &base)
            .finish();
        assert_eq!(back.take(&answer), Ok(()));
        assert_eq!(
            back.take(&answer),
            Err("That sign-in has its answer already.")
        );
        let saved = finished.await.unwrap().unwrap();
        assert_eq!((saved.access.as_str(), saved.port), ("a", port));

        // The port it was registered for is the one it tries, unless the phone can't have it.
        let (again, _back) = start(Some(&saved), &[port]).await;
        assert_ne!(again.port, port);
        assert!(again.redirect.contains(&format!(":{}/", again.port)));

        // Another sign-in's word, or none, for who answered.
        for (iss, why) in [
            (
                "https://elsewhere.example.com",
                "Another sign-in answered than the one Trek asked.",
            ),
            ("", "The sign-in came back without saying who it was."),
        ] {
            let (sign_in, mut back) = start(None, &[]).await;
            let state = sign_in.state.clone();
            let finished = tokio::spawn(sign_in.finish());
            let iss = match iss {
                "" => String::new(),
                iss => format!("&iss={iss}"),
            };
            back.take(&format!("code=x&state={state}{iss}")).unwrap();
            assert_eq!(finished.await.unwrap().err().as_deref(), Some(why));
        }

        // Declined there; and one given up takes nothing more.
        let (sign_in, mut back) = start(None, &[]).await;
        let state = sign_in.state.clone();
        let finished = tokio::spawn(sign_in.finish());
        back.take(&format!("error=access_denied&state={state}"))
            .unwrap();
        assert_eq!(
            finished.await.unwrap().err().as_deref(),
            Some("It was declined in the browser.")
        );
        let (sign_in, mut back) = start(None, &[]).await;
        let state = sign_in.state.clone();
        drop(sign_in);
        assert_eq!(
            back.take(&format!("code=x&state={state}")),
            Err("That sign-in is over.")
        );
    }

    /// Dropped, the phone's side leaves the sign-in to this computer's browser; and five minutes
    /// is what either has.
    #[tokio::test]
    async fn without_a_phone_the_browser_here_still_brings_the_answer() {
        let (base, _server) = serve(|line, _, _, me| match line.split_whitespace().collect::<Vec<_>>()[..] {
            ["POST", "/mcp", _] => reply("401 Unauthorized", "", ""),
            ["GET", "/.well-known/oauth-protected-resource/mcp", _] => json_reply(json!({ "authorization_servers": [me] })),
            ["GET", "/.well-known/oauth-authorization-server", _] => json_reply(json!({ "issuer": me, "authorization_endpoint": format!("{me}/a"), "token_endpoint": format!("{me}/t"), "registration_endpoint": format!("{me}/r"), "code_challenge_methods_supported": ["S256"] })),
            ["POST", "/r", _] => json_reply(json!({ "client_id": "c" })),
            ["POST", "/t", _] => json_reply(json!({ "access_token": "a" })),
            _ => reply("404 Not Found", "", ""),
        })
        .await;
        let server = format!("{base}/mcp");
        let Begun::Browser(mut sign_in) = begin(&server, None).await.unwrap() else {
            panic!("it wants a sign-in");
        };
        drop(sign_in.back());
        let (redirect, state) = (sign_in.redirect.clone(), sign_in.state.clone());
        tokio::spawn(async move {
            let _ = reqwest::Client::new()
                .get(format!("{redirect}?code=x&state={state}"))
                .send()
                .await;
        });
        assert_eq!(sign_in.finish().await.unwrap().access, "a");
    }

    #[test]
    fn a_phone_opens_https_pages_alone() {
        assert!(opens_on_a_phone(
            "https://accounts.google.com/o/oauth2/v2/auth?x=1"
        ));
        assert!(!opens_on_a_phone("http://auth.example.com/authorize"));
        assert!(!opens_on_a_phone("http://localhost:3000/authorize"));
        // This computer's own, which on the phone would be the phone.
        for here in [
            "localhost:3000",
            "auth.localhost",
            "localhost.",
            "127.0.0.1:3000",
            "[::1]:3000",
            "[::ffff:127.0.0.1]",
            "0.0.0.0",
        ] {
            assert!(
                !opens_on_a_phone(&format!("https://{here}/authorize")),
                "{here}"
            );
        }
        assert!(!opens_on_a_phone("trek://pair"));
        assert!(!opens_on_a_phone("not an address"));
    }
}
