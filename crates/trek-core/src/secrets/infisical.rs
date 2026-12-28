//! Infisical (`infisical://<project id>/<environment>/[<folder>/…]<NAME>`), through its
//! `infisical` CLI and a machine identity (universal auth: a client ID and secret). The identity
//! and the server it's for are one Keychain item, so no file on disk says where it's sent.
//!
//! Trek trades the identity for an access token, kept in memory for half an hour at most, and
//! reads one secret at a time with it. It never runs `infisical run`, `export` or `agent`, nor a
//! person's own `login`, which leaves their session on disk. Infisical's CLI has no way to list
//! names without their values, so Trek lists none.

use super::providers::{Alone, FETCH_TIMEOUT, STATUS_TIMEOUT, held, program, server, value_of};
use super::{Provider, Reference};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use trek_i18n::{Said, said};
use zeroize::Zeroizing;

/// The Keychain's name for the machine identity.
pub const ACCOUNT: &str = "provider-token:infisical";
/// Infisical's US and EU clouds.
pub const US: &str = "https://app.infisical.com";
pub const EU: &str = "https://eu.infisical.com";

/// How long an access token is used before Trek signs in again. Infisical's own default is 30
/// days; a shorter one that ran out is refused, and Trek then signs in again once.
const SESSION: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Infisical {
    NotInstalled,
    NoIdentity,
    IdentityLocked,
    /// The server it's for, and whether Infisical took the identity.
    Identity(String, Result<(), Said>),
}

#[derive(Serialize, Deserialize)]
struct Identity {
    server: String,
    client_id: String,
    client_secret: String,
}

impl Drop for Identity {
    fn drop(&mut self) {
        use zeroize::Zeroize as _;
        self.client_secret.zeroize();
    }
}

/// The access token under way: which identity and server it's for (`fingerprint`), when Trek got
/// it, and the token. A sign-in that ends after the user connected another is never sent there.
static TOKEN: Mutex<Option<(String, Instant, Zeroizing<String>)>> = Mutex::new(None);

impl Identity {
    fn fingerprint(&self) -> String {
        super::fingerprint(&[&self.server, &self.client_id, &self.client_secret])
    }
}

fn run(
    infisical: &Path,
    server: &str,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Zeroizing<String>, Said> {
    let alone = Alone::new("infisical")?;
    let mut env = env.to_vec();
    env.extend([
        ("INFISICAL_DOMAIN", server),
        ("INFISICAL_DISABLE_TELEMETRY", "1"),
        ("INFISICAL_DISABLE_UPDATE_CHECK", "true"),
        ("DO_NOT_TRACK", "1"),
        ("NO_COLOR", "1"),
    ]);
    alone.run(infisical, "INFISICAL_", args, &env, timeout)
}

/// Trade the identity for an access token. The client secret goes in the environment, never on
/// the command line.
fn sign_in(infisical: &Path, identity: &Identity) -> Result<Zeroizing<String>, Said> {
    super::remember_value("INFISICAL_CLIENT_SECRET", &identity.client_secret);
    let out = run(
        infisical,
        &identity.server,
        &["login", "--method", "universal-auth", "--plain", "--silent"],
        &[
            ("INFISICAL_UNIVERSAL_AUTH_CLIENT_ID", &identity.client_id),
            (
                "INFISICAL_UNIVERSAL_AUTH_CLIENT_SECRET",
                &identity.client_secret,
            ),
        ],
        STATUS_TIMEOUT,
    )
    .map_err(|e| {
        if e.contains("status-code=401") || e.contains("Invalid credentials") {
            said!("managers-err-infisical-unknown")
        } else {
            e
        }
    })?;
    let token = Zeroizing::new(out.trim().to_string());
    if token.is_empty() || token.contains(char::is_whitespace) {
        return Err(said!("managers-err-infisical-no-token"));
    }
    super::remember_value("INFISICAL_TOKEN", &token);
    *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((identity.fingerprint(), Instant::now(), token.clone()));
    Ok(token)
}

fn kept_token(of: &Identity) -> Option<Zeroizing<String>> {
    TOKEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(who, at, _)| *who == of.fingerprint() && at.elapsed() < SESSION)
        .map(|(.., t)| t.clone())
}

fn forget_token() {
    TOKEN.lock().unwrap_or_else(|e| e.into_inner()).take();
}

fn identity(kept: &str) -> Result<Identity, Said> {
    serde_json::from_str(kept).map_err(|_| said!("managers-err-infisical-copy"))
}

/// Where it stands. Blocking (signs in, unless Trek did in the last half hour).
pub fn status() -> Infisical {
    let Some(infisical) = program(Provider::Infisical) else {
        return Infisical::NotInstalled;
    };
    let kept = match crate::keychain::read(ACCOUNT) {
        crate::keychain::Lookup::Found(t) => Zeroizing::new(t),
        crate::keychain::Lookup::Locked => return Infisical::IdentityLocked,
        crate::keychain::Lookup::Missing => return Infisical::NoIdentity,
    };
    match identity(&kept) {
        Err(why) => Infisical::Identity(String::new(), Err(why)),
        Ok(who) => {
            let took = match kept_token(&who) {
                Some(_) => Ok(()),
                None => sign_in(&infisical, &who).map(|_| ()),
            };
            Infisical::Identity(who.server.clone(), took)
        }
    }
}

/// Keep a machine identity for `at` (a server's address; empty: Infisical's US cloud), after
/// Infisical takes it.
pub fn save(client_id: &str, client_secret: &str, at: &str) -> Result<(), Said> {
    let (client_id, client_secret) = (client_id.trim(), client_secret.trim());
    if client_id.is_empty() || client_secret.is_empty() {
        return Err(said!("managers-err-infisical-empty"));
    }
    if [client_id, client_secret]
        .iter()
        .any(|v| v.contains(char::is_whitespace))
    {
        return Err(said!("managers-err-infisical-spaces"));
    }
    let identity = Identity {
        server: match at.trim() {
            "" => US.into(),
            at => server(at)?,
        },
        client_id: client_id.into(),
        client_secret: client_secret.into(),
    };
    let infisical = program(Provider::Infisical)
        .ok_or_else(|| said!("managers-err-no-cli", name = "Infisical"))?;
    forget_token();
    sign_in(&infisical, &identity)
        .map_err(|e| said!("managers-err-infisical-not-taken", why = e))?;
    let kept = Zeroizing::new(serde_json::to_string(&identity).map_err(|e| e.to_string())?);
    crate::keychain::write(ACCOUNT, &kept).map_err(|e| Said::of(&*e))
}

pub fn forget() {
    let _ = crate::keychain::delete(ACCOUNT);
    forget_token();
}

/// The value `reference` names. Blocking (runs `infisical`).
pub(super) fn fetch(reference: &Reference) -> Result<Zeroizing<String>, String> {
    let (project, env, folder, name) = reference
        .infisical_parts()
        .ok_or("That isn't an Infisical reference.")?;
    let infisical =
        program(Provider::Infisical).ok_or("Infisical's CLI isn't installed on this computer.")?;
    let identity = identity(&held(ACCOUNT, Provider::Infisical)?)?;
    let get = |token: &str| {
        run(
            &infisical,
            &identity.server,
            &[
                "secrets-manager",
                "secrets",
                "get",
                name,
                "--projectId",
                project,
                "--env",
                env,
                "--path",
                &folder,
                "--plain",
                "--silent",
            ],
            &[("INFISICAL_TOKEN", token)],
            FETCH_TIMEOUT,
        )
    };
    let signed_in = || sign_in(&infisical, &identity).map_err(|e| format!("Infisical: {e}."));
    let out = match kept_token(&identity) {
        // One that ran out, or was revoked: once more, signed in afresh.
        Some(token) => match get(&token) {
            Err(_) => get(&signed_in()?),
            ok => ok,
        },
        None => get(&signed_in()?),
    }
    .map_err(|e| format!("Infisical: {e}"))?;
    let value = value_of(out);
    // The CLI says nothing, and that all is well, for a name that isn't there.
    if value.is_empty() || value.as_str() == "*not found*" {
        return Err(format!(
            "Infisical has no secret called {name} in {env}{folder}, or it's empty."
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_is_used_for_the_identity_it_was_for_alone() {
        let identity = |server: &str, secret: &str| Identity {
            server: server.into(),
            client_id: "client".into(),
            client_secret: secret.into(),
        };
        let first = identity("https://eu.infisical.com", "a");
        *TOKEN.lock().unwrap() = Some((
            first.fingerprint(),
            Instant::now(),
            Zeroizing::new("session".into()),
        ));
        assert!(kept_token(&first).is_some());
        // Another server, or another identity there: a token from before isn't sent.
        assert!(kept_token(&identity("https://secrets.example.com", "a")).is_none());
        assert!(kept_token(&identity("https://eu.infisical.com", "b")).is_none());
        forget_token();
        assert!(kept_token(&first).is_none());
    }
}
