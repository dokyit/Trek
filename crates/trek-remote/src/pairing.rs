//! Pairing codes, device tokens and the registry of paired devices.
//!
//! - A pairing code is 8 Crockford base32 characters (40 bits) shown as `XXXX-XXXX`: one use,
//!   short-lived. Each address that types a wrong one waits before its next try, longer each
//!   time ([`backoff`]); the code is burned after [`MAX_PAIRING_ATTEMPTS`] wrong attempts from
//!   everyone together, a safety net no single device can reach quickly.
//! - A device token is 32 random bytes, base64url without padding. Only its SHA-256 is stored, and
//!   tokens are compared in constant time.

use std::collections::HashMap;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use rand::RngExt as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::protocol::is_phone_platform;

/// Crockford base32 (no I, L, O, U).
pub const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Characters in a pairing code (without the dash).
pub const CODE_LEN: usize = 8;
/// Wrong attempts (from everyone together) before a pairing code is burned. Each address backs
/// off on its own first ([`backoff`]): one device reaches about ten in a code's ten minutes.
pub const MAX_PAIRING_ATTEMPTS: u32 = 100;
/// The longest an address waits between wrong attempts.
pub const MAX_BACKOFF: Duration = Duration::from_secs(5 * 60);
/// An address's wrong attempts are forgotten after this long without one.
const FORGET_AFTER: Duration = Duration::from_secs(15 * 60);
/// Addresses with wrong attempts remembered, at most.
const MAX_TRACKED: usize = 1024;

/// Longest device id / device name accepted from a phone.
pub(crate) const MAX_DEVICE_FIELD: usize = 128;

/// Unix time in milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// Codes
// ---------------------------------------------------------------------------------------------

/// A fresh random pairing code, formatted `XXXX-XXXX`.
pub fn generate_code() -> String {
    let mut rng = rand::rng();
    let raw: String = (0..CODE_LEN)
        .map(|_| CODE_ALPHABET[rng.random_range(0..32)] as char)
        .collect();
    format_code(&raw)
}

fn format_code(raw: &str) -> String {
    format!("{}-{}", &raw[..4], &raw[4..])
}

/// The canonical form of a typed code: uppercase, without dashes and spaces, with the letters
/// people confuse mapped (O → 0, I/L → 1). `None` unless it's 8 characters of the alphabet.
pub fn normalize_code(input: &str) -> Option<String> {
    let mut out = String::with_capacity(CODE_LEN);
    for c in input.chars() {
        let c = match c.to_ascii_uppercase() {
            '-' | ' ' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if !c.is_ascii() || !CODE_ALPHABET.contains(&(c as u8)) {
            return None;
        }
        out.push(c);
    }
    (out.len() == CODE_LEN).then_some(out)
}

/// Why a pairing code was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PairingError {
    #[error("No pairing code is active on this Mac")]
    NoOffer,
    #[error("The pairing code has expired")]
    Expired,
    #[error("Wrong pairing code")]
    Wrong,
    #[error("Too many wrong attempts; show a new pairing code")]
    Burned,
    /// This address typed a wrong code moments ago; it may try again in this many seconds.
    #[error("Too many wrong attempts from this device; try again in {0} s")]
    Backoff(u64),
}

/// How long an address waits after its `wrong`th wrong attempt: 1 s, doubling, up to
/// [`MAX_BACKOFF`].
pub fn backoff(wrong: u32) -> Duration {
    Duration::from_secs(1u64 << wrong.saturating_sub(1).min(16)).min(MAX_BACKOFF)
}

/// Who an attempt or a connection counts against: the address, an IPv6 one by its /64 (one
/// device has many of those), an IPv4-mapped one as IPv4.
pub(crate) fn source(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6((u128::from(v6) & !((1u128 << 64) - 1)).into()),
        },
        v4 => v4,
    }
}

/// A pairing code being shown on the Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingOffer {
    /// `XXXX-XXXX`.
    pub code: String,
    /// When it stops working (unix ms).
    pub expires_at: i64,
    /// `trek://pair?host=…&code=…&name=…&hid=…&fp=…`, for the QR code.
    pub url: String,
    /// The web remote's link (`https://trekdesktop.com/remote/#p=…`), for a phone without the
    /// iPhone app, when the server serves it ([`crate::web`]).
    pub web_url: Option<String>,
    /// The certificate's short fingerprint (`ABCD-1234-EF56-7890`), to type with the code when
    /// there's no camera; `None` without TLS.
    pub fingerprint: Option<String>,
}

#[derive(Debug)]
struct ActiveCode {
    normalized: String,
    expires: Instant,
    wrong: u32,
}

/// An address's wrong attempts.
#[derive(Debug, Clone, Copy)]
struct Strikes {
    wrong: u32,
    /// No attempt from it counts before this.
    until: Instant,
    last: Instant,
}

/// The one active pairing code (single use, expiring, attempt-limited), and the addresses
/// backing off after wrong ones (kept across codes).
#[derive(Debug, Default)]
pub struct Pairing {
    active: Option<ActiveCode>,
    strikes: HashMap<IpAddr, Strikes>,
}

impl Pairing {
    /// Activate `code` (replacing any active one) until `ttl` from now.
    pub fn activate(&mut self, code: &str, ttl: Duration) -> Result<(), PairingError> {
        let normalized = normalize_code(code).ok_or(PairingError::Wrong)?;
        self.active = Some(ActiveCode {
            normalized,
            expires: Instant::now() + ttl,
            wrong: 0,
        });
        Ok(())
    }

    /// Stop accepting the active code.
    pub fn cancel(&mut self) {
        self.active = None;
    }

    pub fn is_active(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|a| a.expires > Instant::now())
    }

    /// Redeem a code typed at `from`. Success consumes the code; a wrong code makes `from` wait
    /// before its next try and counts against the code's budget, burning it when that runs out.
    pub fn redeem(&mut self, input: &str, from: IpAddr) -> Result<(), PairingError> {
        self.check_at(input, from, Instant::now())?;
        self.cancel();
        Ok(())
    }

    pub(crate) fn check(&mut self, input: &str, from: IpAddr) -> Result<(), PairingError> {
        self.check_at(input, from, Instant::now())
    }

    pub(crate) fn check_at(
        &mut self,
        input: &str,
        from: IpAddr,
        now: Instant,
    ) -> Result<(), PairingError> {
        let active = self.active.as_mut().ok_or(PairingError::NoOffer)?;
        if now >= active.expires {
            self.active = None;
            return Err(PairingError::Expired);
        }
        let from = source(from);
        self.strikes
            .retain(|_, s| now.saturating_duration_since(s.last) < FORGET_AFTER);
        if let Some(s) = self.strikes.get(&from).filter(|s| now < s.until) {
            // Not even compared: waiting is the point.
            let wait = s.until - now;
            return Err(PairingError::Backoff(
                wait.as_secs() + u64::from(wait.subsec_nanos() > 0),
            ));
        }
        let matches = normalize_code(input)
            .is_some_and(|typed| bool::from(typed.as_bytes().ct_eq(active.normalized.as_bytes())));
        if matches {
            self.strikes.remove(&from);
            return Ok(());
        }
        active.wrong += 1;
        if active.wrong >= MAX_PAIRING_ATTEMPTS {
            self.active = None;
            return Err(PairingError::Burned);
        }
        if self.strikes.len() >= MAX_TRACKED && !self.strikes.contains_key(&from) {
            let oldest = self
                .strikes
                .iter()
                .min_by_key(|(_, s)| s.last)
                .map(|(ip, _)| *ip);
            oldest.map(|ip| self.strikes.remove(&ip));
        }
        let s = self.strikes.entry(from).or_insert(Strikes {
            wrong: 0,
            until: now,
            last: now,
        });
        s.wrong += 1;
        s.until = now + backoff(s.wrong);
        s.last = now;
        Err(PairingError::Wrong)
    }
}

/// The QR code's URL: `trek://pair?host=<host:port>&code=<code>&name=<host name>&hid=<host id>`,
/// and `&fp=<SHA-256 of the server's certificate>` when it speaks TLS (the phone pins it).
pub fn pairing_url(
    advertise: &str,
    code: &str,
    host_name: &str,
    host_id: &str,
    fingerprint: Option<&str>,
) -> String {
    pairing_url_with_routes(
        &[advertise.to_string()],
        code,
        host_name,
        host_id,
        fingerprint,
    )
}

/// [`pairing_url`] for a Mac that answers at more than one address: the first is `host`, the
/// others follow in `alt`, comma-separated, for a phone that can't reach the first (one off the
/// Wi-Fi, on the tailnet; one on the Wi-Fi without Tailscale).
pub fn pairing_url_with_routes(
    routes: &[String],
    code: &str,
    host_name: &str,
    host_id: &str,
    fingerprint: Option<&str>,
) -> String {
    let first = routes.first().map(String::as_str).unwrap_or_default();
    let mut url = format!(
        "trek://pair?host={}&code={}&name={}&hid={}",
        percent_encode(first, b":[]"),
        percent_encode(code, b""),
        percent_encode(host_name, b""),
        percent_encode(host_id, b""),
    );
    if routes.len() > 1 {
        let alt: Vec<String> = routes[1..]
            .iter()
            .map(|r| percent_encode(r, b":[]"))
            .collect();
        url.push_str(&format!("&alt={}", alt.join(",")));
    }
    if let Some(fp) = fingerprint {
        url.push_str(&format!("&fp={}", percent_encode(fp, b"")));
    }
    url
}

/// Percent-encode everything but RFC 3986 unreserved characters and `keep`.
pub fn percent_encode(s: &str, keep: &[u8]) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) || keep.contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------------------------

/// A fresh device token: 32 random bytes, base64url without padding.
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Lowercase hex SHA-256 of a token.
pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

/// Whether `token` hashes to `stored_hash`, compared in constant time.
pub fn verify_token(token: &str, stored_hash: &str) -> bool {
    let presented = hash_token(token);
    presented.len() == stored_hash.len()
        && bool::from(presented.as_bytes().ct_eq(stored_hash.as_bytes()))
}

// ---------------------------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------------------------

/// A paired device as stored (`devices.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub device_id: String,
    pub name: String,
    /// Lowercase hex SHA-256 of the device token.
    pub token_sha256: String,
    /// Unix ms.
    pub paired_at: i64,
    /// Unix ms.
    #[serde(default)]
    pub last_seen_at: Option<i64>,
    /// The app's version, as it last said when it connected ("0.4.20").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    /// What it runs on, as it said: `ios` for the iPhone app, `web` for the web remote, `macos` or
    /// `windows` for a machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// What its app can do that an older one couldn't (`protocol::can`), as it last said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub can: Vec<String>,
    /// It says it's a computer, and it paired before devices said what they are: it's taken for a
    /// phone until it pairs again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pair_again: bool,
    /// Connected now. The iPhone app holds its connection only while it's open, so the phone
    /// updater (`ios/scripts/phone-update.sh`) waits for this to clear before it reinstalls.
    /// Cleared when the registry loads: a server starting has no connections.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub connected: bool,
    /// Where its notifications go, when it's the web remote and asked for them (`web_push`).
    /// Pairing it again, unpairing it, or its push service saying it's gone drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<crate::webpush::PushSubscription>,
}

/// A paired device, as the app lists it (no token hash).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    pub paired_at: i64,
    pub last_seen_at: Option<i64>,
    /// The app's version, as it last said ("0.4.20").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    /// `ios` for the iPhone app, `web` for the web remote, `macos` or `windows` for a machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// What its app can do that an older one couldn't (`protocol::can`), as it last said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub can: Vec<String>,
    /// It says it's a computer, but paired before devices said what they are: a phone until it
    /// pairs again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pair_again: bool,
}

impl DeviceInfo {
    /// Whether its app said it can do `what` (`protocol::can`).
    pub fn can(&self, what: &str) -> bool {
        self.can.iter().any(|c| c == what)
    }

    /// A phone: Trek on iPhone (`ios`, or one from before devices said what they are), Trek on
    /// Android (`android`) or the web remote (`web`). A machine that paired with this one to start
    /// threads here isn't one.
    pub fn is_phone(&self) -> bool {
        is_phone_platform(self.platform.as_deref())
    }

    /// The web remote, in a phone's browser.
    pub fn is_web(&self) -> bool {
        self.platform.as_deref() == Some("web")
    }
}

impl From<&DeviceRecord> for DeviceInfo {
    fn from(r: &DeviceRecord) -> Self {
        Self {
            device_id: r.device_id.clone(),
            name: r.name.clone(),
            paired_at: r.paired_at,
            last_seen_at: r.last_seen_at,
            app_version: r.app_version.clone(),
            platform: r.platform.clone(),
            can: r.can.clone(),
            pair_again: r.pair_again,
        }
    }
}

/// A `platform` worth keeping.
fn said_platform(platform: Option<&str>) -> Option<&str> {
    platform.filter(|p| !p.is_empty() && p.len() <= 32)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DevicesFile {
    #[serde(default)]
    devices: Vec<DeviceRecord>,
}

/// The host's own word on who is paired, beside the devices file, which any program of the
/// user's can write: a device in the file that the host doesn't know ([`Vouch::knows`]) is held,
/// not let in, until the owner says it's theirs ([`DeviceRegistry::admit`]).
#[derive(Clone)]
pub struct Vouch {
    knows: std::sync::Arc<dyn Fn(&str, &str) -> bool + Send + Sync>,
    keep: std::sync::Arc<dyn Fn(Vec<(String, String)>) + Send + Sync>,
}

impl Vouch {
    /// `knows` says whether the device of this id, with this token's hash, was paired by the host
    /// itself. `keep` is told every device (id and token hash) that may connect, whenever that
    /// changes; it's called with the server's state locked, so it must be quick.
    pub fn new(
        knows: impl Fn(&str, &str) -> bool + Send + Sync + 'static,
        keep: impl Fn(Vec<(String, String)>) + Send + Sync + 'static,
    ) -> Self {
        Vouch {
            knows: std::sync::Arc::new(knows),
            keep: std::sync::Arc::new(keep),
        }
    }
}

impl std::fmt::Debug for Vouch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Vouch(..)")
    }
}

/// Paired devices, optionally persisted as JSON (saved atomically on every change).
#[derive(Debug, Default)]
pub struct DeviceRegistry {
    path: Option<PathBuf>,
    devices: Vec<DeviceRecord>,
    /// In the file, and not paired by this host as far as it knows: kept there, and let in by
    /// nothing here.
    held: Vec<DeviceRecord>,
    vouch: Option<Vouch>,
}

impl DeviceRegistry {
    /// A registry that isn't saved anywhere.
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// Load from `path` (a missing file is an empty registry). A file that doesn't parse is moved
    /// aside to `<path>.corrupt` and the registry starts empty: those devices pair again.
    pub fn load(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let devices = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<DevicesFile>(&bytes) {
                Ok(file) => file.devices,
                Err(err) => {
                    tracing::warn!(path = %path.display(), %err, "devices file is corrupt; starting empty");
                    let _ = std::fs::rename(&path, path.with_extension("json.corrupt"));
                    Vec::new()
                }
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(err),
        };
        let mut registry = Self {
            path: Some(path),
            devices,
            ..Self::default()
        };
        // Connections are this server's: none yet (one left marked by a server that stopped
        // without saying so would keep the phone updater waiting).
        if registry.devices.iter().any(|d| d.connected) {
            for d in &mut registry.devices {
                d.connected = false;
            }
            registry.save_logged();
        }
        Ok(registry)
    }

    /// [`Self::load`], letting in only the devices `vouch` knows.
    pub fn load_vouched(path: impl Into<PathBuf>, vouch: Vouch) -> io::Result<Self> {
        let mut registry = Self::load(path)?;
        let mut seen = std::collections::HashSet::new();
        (registry.devices, registry.held) = std::mem::take(&mut registry.devices)
            .into_iter()
            .partition(|d| {
                (vouch.knows)(&d.device_id, &d.token_sha256) && seen.insert(d.device_id.clone())
            });
        for d in &registry.held {
            tracing::warn!(
                device_id = d.device_id,
                name = d.name,
                "in the devices file, and not paired here: held"
            );
        }
        registry.vouch = Some(vouch);
        // One that was unpaired and is out of the file is no longer vouched for either.
        registry.tell();
        Ok(registry)
    }

    /// Each device that may connect, by id and token hash.
    pub fn known(&self) -> Vec<(String, String)> {
        self.devices
            .iter()
            .map(|d| (d.device_id.clone(), d.token_sha256.clone()))
            .collect()
    }

    /// Tell the host who may connect now.
    fn tell(&self) {
        if let Some(v) = &self.vouch {
            (v.keep)(self.known());
        }
    }

    /// Let in the held devices the host knows by now.
    pub fn vouch_again(&mut self) {
        let Some(vouch) = self.vouch.clone() else {
            return;
        };
        let known: Vec<String> = (self.held.iter())
            .filter(|d| (vouch.knows)(&d.device_id, &d.token_sha256))
            .map(|d| d.device_id.clone())
            .collect();
        for id in known {
            self.admit(&id);
        }
    }

    /// The devices in the file that wait for the owner's word.
    pub fn held(&self) -> Vec<DeviceInfo> {
        self.held.iter().map(DeviceInfo::from).collect()
    }

    /// Whether this is a held device, by its token.
    pub fn is_held(&self, device_id: &str, token: &str) -> bool {
        self.held
            .iter()
            .any(|d| d.device_id == device_id && verify_token(token, &d.token_sha256))
    }

    /// The owner says the held device is theirs: it may connect from now on. Whether there was one.
    pub fn admit(&mut self, device_id: &str) -> bool {
        let Some(i) = self.held.iter().position(|d| d.device_id == device_id) else {
            return false;
        };
        let d = self.held.remove(i);
        self.devices.retain(|o| o.device_id != d.device_id);
        self.devices.push(d);
        self.save_logged();
        self.tell();
        true
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// [`Self::register_as`], for a device that didn't say what it runs on: a phone.
    pub fn register(&mut self, device_id: &str, name: &str, now: i64) -> io::Result<String> {
        self.register_as(device_id, name, None, now)
    }

    /// Pair a device that runs on `platform`: store a fresh token's hash (replacing any earlier
    /// token of the same device) and return the token. Whether it's a phone or a computer is
    /// settled here: what it says when it connects later doesn't change that ([`Self::connected`]).
    pub fn register_as(
        &mut self,
        device_id: &str,
        name: &str,
        platform: Option<&str>,
        now: i64,
    ) -> io::Result<String> {
        let token = generate_token();
        let record = DeviceRecord {
            device_id: device_id.to_string(),
            name: name.to_string(),
            token_sha256: hash_token(&token),
            paired_at: now,
            last_seen_at: Some(now),
            app_version: None,
            platform: said_platform(platform).map(str::to_string),
            can: vec![],
            pair_again: false,
            connected: false,
            push: None,
        };
        let before = (self.devices.clone(), self.held.clone());
        self.held.retain(|d| d.device_id != device_id);
        match self.devices.iter_mut().find(|d| d.device_id == device_id) {
            Some(existing) => *existing = record,
            None => self.devices.push(record),
        }
        if let Err(err) = self.save() {
            (self.devices, self.held) = before;
            return Err(err);
        }
        self.tell();
        Ok(token)
    }

    /// Whether `token` is the current token of `device_id`.
    pub fn verify(&self, device_id: &str, token: &str) -> bool {
        self.devices
            .iter()
            .find(|d| d.device_id == device_id)
            .is_some_and(|d| verify_token(token, &d.token_sha256))
    }

    /// Whether `ticket` is what paired device `device_id` vouches for another computer with.
    pub fn vouches(&self, device_id: &str, ticket: &str) -> bool {
        self.devices
            .iter()
            .find(|d| d.device_id == device_id)
            .is_some_and(|d| crate::wake::ticket_is(ticket, &d.token_sha256))
    }

    /// Record that the device was seen at `now`.
    pub fn touch(&mut self, device_id: &str, now: i64) {
        if let Some(d) = self.devices.iter_mut().find(|d| d.device_id == device_id) {
            d.last_seen_at = Some(now);
            self.save_logged();
        }
    }

    /// The device connected at `now`, saying it runs `app_version` on `platform` and what that
    /// `can` do. A phone that now says it's a computer (or the other way round) stays what it
    /// paired as.
    pub fn connected(
        &mut self,
        device_id: &str,
        now: i64,
        app_version: Option<&str>,
        platform: Option<&str>,
        can: &[String],
    ) {
        if let Some(d) = self.devices.iter_mut().find(|d| d.device_id == device_id) {
            d.last_seen_at = Some(now);
            d.connected = true;
            if let Some(v) = app_version.filter(|v| !v.is_empty() && v.len() <= 64) {
                d.app_version = Some(v.to_string());
            }
            if let Some(p) = said_platform(platform) {
                if is_phone_platform(Some(p)) == is_phone_platform(d.platform.as_deref()) {
                    d.platform = Some(p.to_string());
                    d.pair_again = false;
                } else {
                    d.pair_again = d.platform.is_none();
                    tracing::warn!(
                        device_id,
                        "it says it's another kind of device than it paired as"
                    );
                }
            }
            // As this app says, whatever the one before it did.
            d.can = (can.iter().filter(|c| c.len() <= 32).take(16).cloned()).collect();
            self.save_logged();
        }
    }

    /// The device's connection closed at `now`.
    pub fn disconnected(&mut self, device_id: &str, now: i64) {
        if let Some(d) = self.devices.iter_mut().find(|d| d.device_id == device_id) {
            d.last_seen_at = Some(now);
            d.connected = false;
            self.save_logged();
        }
    }

    /// Forget a device; returns whether it was paired.
    pub fn revoke(&mut self, device_id: &str) -> bool {
        let before = self.devices.len() + self.held.len();
        self.devices.retain(|d| d.device_id != device_id);
        self.held.retain(|d| d.device_id != device_id);
        let removed = self.devices.len() + self.held.len() != before;
        if removed {
            self.tell();
            self.save_logged();
        }
        removed
    }

    /// Unpair `device_id` in the devices file at `path` while no server has it open (the phone
    /// server off): its token's hash goes from the file, so a server started on that file later
    /// turns the device away. Saved before it returns, and an error if it couldn't be; whether it
    /// was paired.
    pub fn revoke_saved(path: impl Into<PathBuf>, device_id: &str) -> io::Result<bool> {
        let mut registry = Self::load(path)?;
        let before = registry.devices.len();
        registry.devices.retain(|d| d.device_id != device_id);
        if registry.devices.len() == before {
            return Ok(false);
        }
        registry.save()?;
        Ok(true)
    }

    /// Send the device's notifications to `push` from now on (`None`: none). Returns whether it's
    /// paired.
    pub fn set_push(
        &mut self,
        device_id: &str,
        push: Option<crate::webpush::PushSubscription>,
    ) -> bool {
        let Some(d) = self.devices.iter_mut().find(|d| d.device_id == device_id) else {
            return false;
        };
        if d.push != push {
            d.push = push;
            self.save_logged();
        }
        true
    }

    /// Whether the device has asked for notifications.
    pub fn has_push(&self, device_id: &str) -> bool {
        self.devices
            .iter()
            .any(|d| d.device_id == device_id && d.push.is_some())
    }

    /// Each device that asked for notifications, with where they go.
    pub fn push_targets(&self) -> Vec<(String, crate::webpush::PushSubscription)> {
        self.devices
            .iter()
            .filter_map(|d| Some((d.device_id.clone(), d.push.clone()?)))
            .collect()
    }

    /// The push service said `endpoint` is gone: forget it, unless the device has subscribed
    /// again meanwhile (a new endpoint).
    pub fn drop_push(&mut self, device_id: &str, endpoint: &str) {
        if let Some(d) = self.devices.iter_mut().find(|d| {
            d.device_id == device_id && d.push.as_ref().is_some_and(|p| p.endpoint == endpoint)
        }) {
            d.push = None;
            self.save_logged();
        }
    }

    pub fn get(&self, device_id: &str) -> Option<DeviceInfo> {
        self.devices
            .iter()
            .find(|d| d.device_id == device_id)
            .map(DeviceInfo::from)
    }

    pub fn list(&self) -> Vec<DeviceInfo> {
        self.devices.iter().map(DeviceInfo::from).collect()
    }

    /// Write to the file (if any): a temp file next to it, then a rename.
    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(&DevicesFile {
            devices: self.devices.iter().chain(&self.held).cloned().collect(),
        })
        .map_err(io::Error::other)?;
        // The user's alone on both platforms: another account that could add a device here would
        // pair a phone of its own without a code. Written beside it and moved over it, each save
        // its own file (two servers in one process, a restart, may save at once).
        trek_private::write(path, &json)
    }

    fn save_logged(&self) {
        if let Err(err) = self.save() {
            tracing::warn!(%err, "couldn't save paired devices");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_have_the_right_shape() {
        for _ in 0..200 {
            let code = generate_code();
            assert_eq!(code.len(), 9);
            assert_eq!(&code[4..5], "-");
            assert!(
                code.bytes()
                    .filter(|&b| b != b'-')
                    .all(|b| CODE_ALPHABET.contains(&b))
            );
            assert_eq!(normalize_code(&code).unwrap(), code.replace('-', ""));
        }
    }

    #[test]
    fn normalization_is_forgiving() {
        assert_eq!(normalize_code("K7Q2-9XMV").as_deref(), Some("K7Q29XMV"));
        assert_eq!(normalize_code("k7q2 9xmv").as_deref(), Some("K7Q29XMV"));
        assert_eq!(normalize_code(" k7q29xmv ").as_deref(), Some("K7Q29XMV"));
        assert_eq!(normalize_code("OIL0-1234").as_deref(), Some("01101234"));
        assert_eq!(normalize_code("oil0-1234").as_deref(), Some("01101234"));
        assert_eq!(normalize_code("K7Q2-9XM"), None);
        assert_eq!(normalize_code("K7Q2-9XMVV"), None);
        assert_eq!(normalize_code("K7Q2-9XMU"), None);
        assert_eq!(normalize_code("TREK-DEMO").as_deref(), Some("TREKDEM0"));
        assert_eq!(normalize_code("K7Q2-9XM€"), None);
    }

    fn ip(n: u8) -> IpAddr {
        IpAddr::from([192, 168, 1, n])
    }

    #[test]
    fn a_code_works_once() {
        let mut p = Pairing::default();
        p.activate("K7Q2-9XMV", Duration::from_secs(60)).unwrap();
        assert!(p.is_active());
        assert_eq!(p.redeem("k7q2 9xmv", ip(1)), Ok(()));
        assert_eq!(p.redeem("K7Q2-9XMV", ip(1)), Err(PairingError::NoOffer));
        assert!(!p.is_active());
    }

    #[test]
    fn a_code_expires() {
        let mut p = Pairing::default();
        p.activate("K7Q2-9XMV", Duration::from_secs(60)).unwrap();
        assert_eq!(
            p.check_at("K7Q2-9XMV", ip(1), Instant::now() + Duration::from_secs(61)),
            Err(PairingError::Expired)
        );
        assert_eq!(p.redeem("K7Q2-9XMV", ip(1)), Err(PairingError::NoOffer));
    }

    #[test]
    fn wrong_attempts_back_off_per_address() {
        let mut p = Pairing::default();
        p.activate("K7Q2-9XMV", Duration::from_secs(600)).unwrap();
        let t0 = Instant::now();
        assert_eq!(
            p.check_at("AAAA-AAAA", ip(66), t0),
            Err(PairingError::Wrong)
        );
        // Even the right code waits, uncompared.
        assert_eq!(
            p.check_at("K7Q2-9XMV", ip(66), t0),
            Err(PairingError::Backoff(1))
        );
        // Garbage counts too; each wrong one doubles the wait.
        assert_eq!(
            p.check_at("nope", ip(66), t0 + Duration::from_secs(1)),
            Err(PairingError::Wrong)
        );
        assert_eq!(
            p.check_at("AAAA-AAAA", ip(66), t0 + Duration::from_secs(2)),
            Err(PairingError::Backoff(1))
        );
        assert_eq!(
            p.check_at("AAAA-AAAA", ip(66), t0 + Duration::from_secs(3)),
            Err(PairingError::Wrong)
        );
        assert_eq!(
            p.check_at("AAAA-AAAA", ip(66), t0 + Duration::from_secs(4)),
            Err(PairingError::Backoff(3))
        );
        // Another phone isn't held up by it.
        assert_eq!(
            p.check_at("K7Q2-9XMV", ip(7), t0 + Duration::from_secs(4)),
            Ok(())
        );
        assert_eq!(backoff(1), Duration::from_secs(1));
        assert_eq!(backoff(4), Duration::from_secs(8));
        assert_eq!(backoff(40), MAX_BACKOFF);
    }

    #[test]
    fn backoff_outlasts_a_new_code_and_is_forgotten_later() {
        let mut p = Pairing::default();
        p.activate("K7Q2-9XMV", Duration::from_secs(3600)).unwrap();
        let t0 = Instant::now();
        for at in [0, 1, 3] {
            assert_eq!(
                p.check_at("AAAA-AAAA", ip(66), t0 + Duration::from_secs(at)),
                Err(PairingError::Wrong)
            );
        }
        p.activate("K7Q2-9XMV", Duration::from_secs(3600)).unwrap();
        assert_eq!(
            p.check_at("K7Q2-9XMV", ip(66), t0 + Duration::from_secs(4)),
            Err(PairingError::Backoff(3))
        );
        // Once it's been quiet a while, the next wrong code waits a second again.
        let later = t0 + Duration::from_secs(3) + FORGET_AFTER;
        assert_eq!(
            p.check_at("AAAA-AAAA", ip(66), later),
            Err(PairingError::Wrong)
        );
        assert_eq!(
            p.check_at("K7Q2-9XMV", ip(66), later),
            Err(PairingError::Backoff(1))
        );
    }

    #[test]
    fn many_addresses_together_burn_the_code() {
        let mut p = Pairing::default();
        p.activate("K7Q2-9XMV", Duration::from_secs(60)).unwrap();
        let now = Instant::now();
        for n in 0..MAX_PAIRING_ATTEMPTS - 1 {
            let from = IpAddr::from([10, 0, (n / 256) as u8, (n % 256) as u8]);
            assert_eq!(p.check_at("AAAA-AAAA", from, now), Err(PairingError::Wrong));
        }
        assert_eq!(
            p.check_at("AAAA-AAAA", ip(1), now),
            Err(PairingError::Burned)
        );
        assert_eq!(
            p.check_at("K7Q2-9XMV", ip(2), now),
            Err(PairingError::NoOffer)
        );
    }

    #[test]
    fn a_new_offer_resets_the_code_s_attempts() {
        let mut p = Pairing::default();
        p.activate("K7Q2-9XMV", Duration::from_secs(60)).unwrap();
        let now = Instant::now();
        for n in 0..MAX_PAIRING_ATTEMPTS - 1 {
            let _ = p.check_at("AAAA-AAAA", IpAddr::from([10, 0, 0, n as u8]), now);
        }
        p.activate("K7Q2-9XMV", Duration::from_secs(60)).unwrap();
        assert_eq!(
            p.check_at("AAAA-AAAA", ip(1), now),
            Err(PairingError::Wrong)
        );
        assert_eq!(p.check_at("K7Q2-9XMV", ip(2), now), Ok(()));
    }

    #[test]
    fn an_ipv6_device_is_one_source() {
        let a: IpAddr = "fd00:1:2:3:aaaa::1".parse().unwrap();
        let b: IpAddr = "fd00:1:2:3:bbbb::2".parse().unwrap();
        let other: IpAddr = "fd00:1:2:4::1".parse().unwrap();
        assert_eq!(source(a), source(b));
        assert_ne!(source(a), source(other));
        assert_eq!(source("::ffff:192.168.1.5".parse().unwrap()), ip(5));
        assert_eq!(source(ip(5)), ip(5));
    }

    #[test]
    fn invalid_codes_cannot_be_activated() {
        assert_eq!(
            Pairing::default().activate("TREK-DEMU", Duration::from_secs(1)),
            Err(PairingError::Wrong)
        );
    }

    #[test]
    fn tokens_verify_in_constant_time() {
        let token = generate_token();
        assert_eq!(token.len(), 43);
        assert!(!token.contains(['+', '/', '=']));
        let hash = hash_token(&token);
        assert_eq!(hash.len(), 64);
        assert!(verify_token(&token, &hash));
        assert!(!verify_token("nope", &hash));
        assert!(!verify_token(&token, "short"));
        assert_ne!(generate_token(), token);
        assert_eq!(
            hash_token("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn phones_are_told_from_machines_by_what_they_run_on() {
        let mut r = DeviceRegistry::in_memory();
        for (id, platform) in [
            ("old", None),
            ("iphone", Some("ios")),
            ("android", Some("android")),
            ("browser", Some("web")),
            ("mac", Some("macos")),
            ("pc", Some("windows")),
        ] {
            r.register_as(id, id, platform, 1).unwrap();
        }
        let phone = |id: &str| {
            r.list()
                .iter()
                .find(|d| d.device_id == id)
                .unwrap()
                .is_phone()
        };
        assert!(phone("old"), "one from before devices said what they are");
        assert!(phone("iphone"));
        assert!(phone("android"));
        assert!(phone("browser"));
        assert!(!phone("mac"));
        assert!(!phone("pc"));
    }

    #[test]
    fn a_device_stays_the_kind_it_paired_as() {
        let mut r = DeviceRegistry::in_memory();
        let says = |r: &mut DeviceRegistry, id: &str, platform: &str| {
            r.connected(id, 2, None, Some(platform), &[]);
            let d = r.get(id).unwrap();
            (d.is_phone(), d.platform.unwrap_or_default())
        };
        r.register_as("phone", "iPhone", Some("ios"), 1).unwrap();
        assert_eq!(says(&mut r, "phone", "macos"), (true, "ios".into()));
        assert_eq!(says(&mut r, "phone", "ios"), (true, "ios".into()));
        // From before devices said what they are: a phone, and it says which when it's updated.
        r.register("old", "iPhone", 1).unwrap();
        assert_eq!(says(&mut r, "old", "windows"), (true, String::new()));
        assert!(r.get("old").unwrap().pair_again);
        assert_eq!(says(&mut r, "old", "ios"), (true, "ios".into()));
        assert!(!r.get("old").unwrap().pair_again);
        r.register_as("mac", "Studio", Some("macos"), 1).unwrap();
        assert_eq!(says(&mut r, "mac", "ios"), (false, "macos".into()));
        // A name no computer goes by is a phone's.
        r.register_as("pad", "iPad", Some("ipados"), 1).unwrap();
        assert_eq!(says(&mut r, "pad", "macos"), (true, "ipados".into()));
        // Paired again, it's what it says then.
        r.register_as("phone", "Mac", Some("macos"), 3).unwrap();
        assert!(!r.get("phone").unwrap().is_phone());
    }

    /// A computer that paired before devices said what they are can pair again, and is one then.
    /// A phone that said it was one isn't asked to.
    #[test]
    fn a_computer_from_before_devices_said_what_they_are_pairs_again() {
        let mut r = DeviceRegistry::in_memory();
        r.register("studio", "Studio", 1).unwrap();
        r.connected("studio", 2, None, Some("macos"), &[]);
        let studio = r.get("studio").unwrap();
        assert!(studio.pair_again && studio.is_phone());
        r.register_as("studio", "Studio", Some("macos"), 3).unwrap();
        r.connected("studio", 3, None, Some("macos"), &[]);
        let studio = r.get("studio").unwrap();
        assert!(!studio.pair_again && !studio.is_phone());
        assert_eq!(r.list().len(), 1, "in place of the old pairing");
        r.register_as("phone", "iPhone", Some("ios"), 1).unwrap();
        r.connected("phone", 2, None, Some("macos"), &[]);
        assert!(!r.get("phone").unwrap().pair_again);
    }

    #[test]
    fn registry_pairs_replaces_and_revokes() {
        let mut r = DeviceRegistry::in_memory();
        let t1 = r.register("dev-1", "Jordan's iPhone", 1).unwrap();
        assert!(r.verify("dev-1", &t1));
        assert!(!r.verify("dev-2", &t1));
        let t2 = r.register("dev-1", "Jordan's iPhone", 2).unwrap();
        assert!(!r.verify("dev-1", &t1), "re-pairing replaces the old token");
        assert!(r.verify("dev-1", &t2));
        assert_eq!(r.list().len(), 1);
        r.touch("dev-1", 5);
        assert_eq!(r.get("dev-1").unwrap().last_seen_at, Some(5));
        r.connected(
            "dev-1",
            6,
            Some("0.4.20"),
            Some("ios"),
            &["allow_muse".into()],
        );
        assert!(r.list()[0].can("allow_muse"));
        let d = r.devices.iter().find(|d| d.device_id == "dev-1").unwrap();
        assert_eq!(
            (d.app_version.as_deref(), d.platform.as_deref(), d.connected),
            (Some("0.4.20"), Some("ios"), true)
        );
        r.connected("dev-1", 7, None, None, &[]);
        assert!(!r.list()[0].can("allow_muse"), "an older app put back");
        let d = r.devices.iter().find(|d| d.device_id == "dev-1").unwrap();
        assert_eq!(
            d.app_version.as_deref(),
            Some("0.4.20"),
            "an app that doesn't say keeps what it said before"
        );
        r.disconnected("dev-1", 8);
        assert_eq!(r.get("dev-1").unwrap().last_seen_at, Some(8));
        assert!(!r.devices.iter().any(|d| d.connected));
        assert!(r.revoke("dev-1"));
        assert!(!r.revoke("dev-1"));
        assert!(!r.verify("dev-1", &t2));
    }

    #[test]
    fn registry_persists() {
        let dir = std::env::temp_dir().join(format!(
            "trek-remote-test-{}-{}",
            std::process::id(),
            generate_token()
        ));
        let path = dir.join("devices.json");
        let token = {
            let mut r = DeviceRegistry::load(&path).unwrap();
            assert!(r.list().is_empty());
            r.register("dev-1", "Phone", 10).unwrap()
        };
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains(&token), "the token itself is never stored");
        assert!(raw.contains(&hash_token(&token)));
        // The user's alone on both platforms: no other account can add a phone of its own.
        assert!(trek_private::is_private(&path).unwrap());
        let r = DeviceRegistry::load(&path).unwrap();
        assert!(r.verify("dev-1", &token));
        assert_eq!(r.list()[0].name, "Phone");

        std::fs::write(&path, b"{not json").unwrap();
        let r = DeviceRegistry::load(&path).unwrap();
        assert!(r.list().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn more_routes_go_in_alt() {
        let routes = [
            "192.168.1.20:7420".to_string(),
            "100.101.1.2:7420".to_string(),
            "[fd7a::1]:7420".to_string(),
        ];
        let url = pairing_url_with_routes(&routes, "K7Q2-9XMV", "Mac", "7f3c", Some("ab12"));
        assert_eq!(url, "trek://pair?host=192.168.1.20:7420&code=K7Q2-9XMV&name=Mac&hid=7f3c&alt=100.101.1.2:7420,[fd7a%3A%3A1]:7420&fp=ab12".replace("%3A%3A", "::"));
        assert_eq!(
            pairing_url_with_routes(&routes[..1], "K7Q2-9XMV", "Mac", "7f3c", None),
            pairing_url("192.168.1.20:7420", "K7Q2-9XMV", "Mac", "7f3c", None)
        );
    }

    #[test]
    fn urls_are_encoded() {
        let url = pairing_url(
            "192.168.1.20:7420",
            "K7Q2-9XMV",
            "Jordan\u{2019}s MacBook Pro",
            "7f3c",
            None,
        );
        assert_eq!(
            url,
            "trek://pair?host=192.168.1.20:7420&code=K7Q2-9XMV&name=Jordan%E2%80%99s%20MacBook%20Pro&hid=7f3c"
        );
        let pinned = pairing_url(
            "192.168.1.20:7420",
            "K7Q2-9XMV",
            "Mac",
            "7f3c",
            Some("ab12"),
        );
        assert!(pinned.ends_with("&hid=7f3c&fp=ab12"), "{pinned}");
        assert_eq!(percent_encode("a&b=c/d?", b""), "a%26b%3Dc%2Fd%3F");
    }

    #[test]
    fn a_device_s_notifications_go_with_its_pairing() {
        let dir = std::env::temp_dir().join(format!("trek-push-devices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("devices.json");
        let sub = |endpoint: &str| {
            crate::webpush::PushSubscription {
            endpoint: endpoint.into(),
            p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(),
            auth: "BTBZMqHH6r4Tts7J_aSIgg".into(),
        }
        };
        let mut reg = DeviceRegistry::load(&path).unwrap();
        reg.register("web-1", "Pixel", 1).unwrap();
        reg.register("ios-1", "iPhone", 1).unwrap();
        assert!(!reg.set_push("nobody", Some(sub("https://a.example/1"))));
        assert!(reg.set_push("web-1", Some(sub("https://a.example/1"))));
        assert!(reg.has_push("web-1") && !reg.has_push("ios-1"));
        // Kept across a restart.
        let mut reg = DeviceRegistry::load(&path).unwrap();
        assert_eq!(
            reg.push_targets(),
            vec![("web-1".to_string(), sub("https://a.example/1"))]
        );
        // A 410 for an endpoint it has since replaced leaves the new one.
        reg.set_push("web-1", Some(sub("https://a.example/2")));
        reg.drop_push("web-1", "https://a.example/1");
        assert!(reg.has_push("web-1"));
        reg.drop_push("web-1", "https://a.example/2");
        assert!(reg.push_targets().is_empty());
        // Pairing again starts without; unpairing takes it away.
        reg.set_push("web-1", Some(sub("https://a.example/3")));
        reg.register("web-1", "Pixel", 2).unwrap();
        assert!(!reg.has_push("web-1"));
        reg.set_push("web-1", Some(sub("https://a.example/4")));
        assert!(reg.revoke("web-1"));
        assert!(reg.push_targets().is_empty());
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains("a.example")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
