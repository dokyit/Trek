//! Bitwarden Secrets Manager (`bws://<secret id>`), through its `bws` CLI and a machine account's
//! access token. The token and the server it's for (Bitwarden's US or EU cloud, or the user's own)
//! are one Keychain item, so no file on disk says where the token is sent.
//!
//! `bws` is told its server on the command line, so no file it reads says where the token goes. It
//! then signs in afresh on every run and keeps its session under its home, which is a folder made
//! for the run (on Windows it goes by the account's own home, where Trek deletes it after the run).

use super::Provider;
use super::providers::{Alone, FETCH_TIMEOUT, STATUS_TIMEOUT, held, program, server};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use trek_i18n::{Said, said};
use zeroize::Zeroizing;

/// The Keychain's name for the access token.
pub const ACCOUNT: &str = "provider-token:bws-access-token";
/// Bitwarden's EU cloud.
pub const EU: &str = "https://vault.bitwarden.eu";
/// Bitwarden's US cloud, its API and sign-in under one address.
const US: &str = "https://vault.bitwarden.com";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitwardenSecrets {
    NotInstalled,
    NoToken,
    TokenLocked,
    /// Its token, and whether Bitwarden took it: how many projects it reaches, and the server
    /// when it isn't Bitwarden's US one.
    Token(Result<(usize, Option<String>), Said>),
}

/// What the Keychain holds: the token, and the server it's for (empty: Bitwarden's US cloud).
#[derive(Serialize, Deserialize)]
struct Access {
    #[serde(default)]
    server: String,
    token: String,
}

impl Drop for Access {
    fn drop(&mut self) {
        use zeroize::Zeroize as _;
        self.token.zeroize();
    }
}

impl Access {
    /// One saved before there was a choice of server is the token alone.
    fn read(kept: &str) -> Access {
        serde_json::from_str(kept).unwrap_or_else(|_| Access {
            server: String::new(),
            token: kept.trim().to_string(),
        })
    }
}

fn run(
    bws: &Path,
    access: &Access,
    args: &[&str],
    timeout: Duration,
) -> Result<Zeroizing<String>, Said> {
    super::remember_value("BWS_ACCESS_TOKEN", &access.token);
    let alone = Alone::new("bws")?;
    let mut args = args.to_vec();
    let server = if access.server.is_empty() {
        US
    } else {
        &access.server
    };
    args.extend(["--server-url", server, "--output", "json", "--color", "no"]);
    let out = alone.run(
        bws,
        "BWS_",
        &args,
        &[("BWS_ACCESS_TOKEN", &access.token)],
        timeout,
    );
    #[cfg(windows)]
    if let (Some(home), Some(id)) = (std::env::home_dir(), token_id(&access.token)) {
        let _ = std::fs::remove_file(home.join(".config").join("bws").join("state").join(id));
    }
    out
}

/// The id in an access token (`0.<id>.<secret>:<key>`), which `bws` names its session's file by.
#[cfg(any(windows, test))]
fn token_id(token: &str) -> Option<String> {
    let id = token.split('.').nth(1)?;
    uuid::Uuid::parse_str(id).ok().map(|id| id.to_string())
}

fn projects(bws: &Path, access: &Access) -> Result<usize, Said> {
    let out = run(bws, access, &["project", "list"], STATUS_TIMEOUT)?;
    serde_json::from_str::<Vec<serde::de::IgnoredAny>>(&out)
        .map(|p| p.len())
        .map_err(|_| said!("managers-err-not-json", name = "Bitwarden"))
}

/// Where it stands. Blocking (runs `bws`).
pub fn status() -> BitwardenSecrets {
    let Some(bws) = program(Provider::BitwardenSecrets) else {
        return BitwardenSecrets::NotInstalled;
    };
    let kept = match crate::keychain::read(ACCOUNT) {
        crate::keychain::Lookup::Found(t) => Zeroizing::new(t),
        crate::keychain::Lookup::Locked => return BitwardenSecrets::TokenLocked,
        crate::keychain::Lookup::Missing => return BitwardenSecrets::NoToken,
    };
    let access = Access::read(&kept);
    let elsewhere = (!access.server.is_empty()).then(|| access.server.clone());
    BitwardenSecrets::Token(projects(&bws, &access).map(|n| (n, elsewhere)))
}

/// Keep a machine account's access token for `at` (a server's address, or empty for Bitwarden's
/// US cloud), after Bitwarden takes it.
pub fn save(token: &str, at: &str) -> Result<(), Said> {
    let token = token.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return Err(said!("managers-err-bws-token"));
    }
    let access = Access {
        server: match at.trim() {
            "" => String::new(),
            at => server(at)?,
        },
        token: token.to_string(),
    };
    let bws = program(Provider::BitwardenSecrets).ok_or_else(|| said!("managers-err-no-bws"))?;
    forget_names();
    projects(&bws, &access)
        .map_err(|e| said!("managers-err-not-taken", name = "Bitwarden", why = e))?;
    let kept = Zeroizing::new(serde_json::to_string(&access).map_err(|e| e.to_string())?);
    crate::keychain::write(ACCOUNT, &kept).map_err(|e| Said::of(&*e))
}

/// Forget the token.
pub fn forget() {
    let _ = crate::keychain::delete(ACCOUNT);
    forget_names();
}

fn forget_names() {
    NAMES.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// A secret's id and its name. `bws` lists the value too: nothing here reads it out of the JSON,
/// and the JSON goes with the call.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Name {
    pub id: String,
    pub key: String,
}

/// How long a list of names is used again: each one is a call that carries every value.
const NAMES_FRESH: Duration = Duration::from_secs(300);
static NAMES: std::sync::Mutex<Option<(String, std::time::Instant, Vec<Name>)>> =
    std::sync::Mutex::new(None);

/// The secrets the machine account reaches, by name. Blocking (runs `bws`).
pub fn names() -> Result<Vec<Name>, String> {
    let access = Access::read(&held(ACCOUNT, Provider::BitwardenSecrets)?);
    let of = super::fingerprint(&[&access.server, &access.token]);
    if let Some((had, at, names)) = &*NAMES.lock().unwrap_or_else(|e| e.into_inner())
        && *had == of
        && at.elapsed() < NAMES_FRESH
    {
        return Ok(names.clone());
    }
    let bws = program(Provider::BitwardenSecrets)
        .ok_or("Bitwarden's Secrets Manager CLI (bws) isn't installed.")?;
    let out = run(&bws, &access, &["secret", "list"], STATUS_TIMEOUT)?;
    let names: Vec<Name> =
        serde_json::from_str(&out).map_err(|_| "Bitwarden's answer wasn't JSON.".to_string())?;
    *NAMES.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((of, std::time::Instant::now(), names.clone()));
    Ok(names)
}

/// The value of secret `id`. Blocking (runs `bws`).
pub(super) fn fetch(id: &str) -> Result<Zeroizing<String>, String> {
    #[derive(Deserialize)]
    struct Secret {
        value: String,
    }
    let bws = program(Provider::BitwardenSecrets)
        .ok_or("Bitwarden's Secrets Manager CLI (bws) isn't installed on this computer.")?;
    let access = Access::read(&held(ACCOUNT, Provider::BitwardenSecrets)?);
    let out = run(&bws, &access, &["secret", "get", id], FETCH_TIMEOUT)
        .map_err(|e| format!("Bitwarden Secrets Manager: {e}"))?;
    serde_json::from_str::<Secret>(&out)
        .map(|s| Zeroizing::new(s.value))
        .map_err(|_| "Bitwarden's answer had no value.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_goes_to_the_server_it_was_saved_with() {
        let old = Access::read("0.id.secret:key\n");
        assert_eq!(
            (old.server.as_str(), old.token.as_str()),
            ("", "0.id.secret:key")
        );
        let kept = serde_json::to_string(&Access {
            server: EU.into(),
            token: "t".into(),
        })
        .unwrap();
        let new = Access::read(&kept);
        assert_eq!((new.server.as_str(), new.token.as_str()), (EU, "t"));

        let id = uuid::Uuid::new_v4().to_string();
        assert_eq!(token_id(&format!("0.{id}.secret:key")), Some(id));
        assert_eq!(token_id("0.../../x.secret:key"), None);
    }

    #[test]
    fn a_list_is_names_alone() {
        let value = format!("v{}", uuid::Uuid::new_v4().simple());
        let json = serde_json::json!([
            { "object": "secret", "id": "1", "key": "STRIPE", "value": value, "note": value }
        ])
        .to_string();
        let names: Vec<Name> = serde_json::from_str(&json).unwrap();
        assert_eq!(names[0].key, "STRIPE");
        assert!(!format!("{names:?}").contains(&value));
    }
}
