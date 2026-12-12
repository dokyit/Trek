//! Grants: the user's yes ahead of time, for one project ("Allow in this project…" on a secret's
//! card). Each names a reference or a pattern (`op://Dev/*`), the modes it allows, the hosts its
//! secret may go to when Trek runs a command, and how long it lasts:
//!
//! - **An hour**, or **until Trek quits**: kept in Trek's memory alone, gone when it quits.
//! - **Always**: kept in settings, and only for one exact reference (the owner's decision 2: a
//!   pattern takes an hour or until Trek quits, never always). It counts only with a seal beside
//!   it, an HMAC-SHA256 under a key this install keeps in the Keychain (as plugin grants are,
//!   `plugins::grant`), so a grant an agent writes into the settings file counts for nothing.
//!
//! Grants never live in a project's folder: a file there is the agent's to write. Threads in the
//! project and its worktrees share its grants; a thread with no project has none.

use super::{Mode, Reference, reference::Pattern};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// The Keychain's name for the key "always" grants are sealed with.
pub const KEY_ACCOUNT: &str = "secret-grants";

/// How long a grant lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Length {
    Hour,
    UntilQuit,
    Always,
}

impl Length {
    pub fn label(self) -> &'static str {
        match self {
            Length::Hour => "For an hour",
            Length::UntilQuit => "Until Trek quits",
            Length::Always => "Always",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    /// The project's id (`store::Project::id`).
    pub project: String,
    /// A reference, or one ending in `/*`.
    pub pattern: String,
    pub modes: Vec<Mode>,
    /// The hosts its secret may be sent to by a command Trek runs (`hosts::allowed`); `None`:
    /// any, as the user chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    /// When it ends (Unix seconds); `None`: until Trek quits (in memory) or always (saved).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// When the user made it (Unix seconds).
    #[serde(default)]
    pub made: i64,
    /// Saved grants only: the seal that makes it count.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub seal: String,
}

/// The lengths a grant for `pattern` may have: a pattern for many takes an hour or until Trek
/// quits; one exact reference may be always.
pub fn lengths_for(pattern: &str) -> &'static [Length] {
    match Pattern::parse(pattern) {
        Some(p) if !p.wildcard => &[Length::Hour, Length::UntilQuit, Length::Always],
        Some(_) => &[Length::Hour, Length::UntilQuit],
        None => &[],
    }
}

/// Grants that last an hour or until Trek quits.
static IN_MEMORY: Mutex<Vec<Grant>> = Mutex::new(Vec::new());

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The grant the user made: in memory, or (always) sealed for settings, which the caller saves.
/// `Err` when that length isn't allowed for its pattern, or the seal's key can't be had.
pub fn make(mut grant: Grant, length: Length) -> Result<Option<Grant>, String> {
    if !lengths_for(&grant.pattern).contains(&length) {
        return Err("A grant for many secrets lasts an hour or until Trek quits.".into());
    }
    grant.made = now();
    grant.modes.sort_by_key(|m| m.key());
    grant.modes.dedup();
    match length {
        Length::Hour | Length::UntilQuit => {
            grant.until = (length == Length::Hour).then(|| now() + 3600);
            grant.seal.clear();
            let mut grants = IN_MEMORY.lock().unwrap_or_else(|e| e.into_inner());
            grants.retain(|g| !same_scope(g, &grant));
            grants.push(grant);
            Ok(None)
        }
        Length::Always => {
            let key = key().ok_or("Trek couldn't read its key for grants in the Keychain.")?;
            grant.until = None;
            grant.seal = seal(&key, &grant);
            Ok(Some(grant))
        }
    }
}

fn same_scope(a: &Grant, b: &Grant) -> bool {
    a.project == b.project && a.pattern == b.pattern && a.modes == b.modes
}

/// The grants in memory that haven't ended.
pub fn in_memory() -> Vec<Grant> {
    let mut grants = IN_MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    let t = now();
    grants.retain(|g| g.until.is_none_or(|u| u > t));
    grants.clone()
}

/// Forget a grant in memory (the user revoked it).
pub fn revoke_in_memory(grant: &Grant) {
    IN_MEMORY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|g| !(same_scope(g, grant) && g.made == grant.made));
}

/// Every grant, for tests.
#[cfg(test)]
pub fn clear_in_memory() {
    IN_MEMORY.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// This install's key for sealing grants, made the first time it's needed. `None` when the
/// Keychain can't be read: then no saved grant counts, and every use asks.
pub fn key() -> Option<[u8; 32]> {
    use crate::keychain::{self, Lookup};
    let from_hex = |t: &str| -> Option<[u8; 32]> { hex::decode(t.trim()).ok()?.try_into().ok() };
    match keychain::read(KEY_ACCOUNT) {
        Lookup::Found(text) => from_hex(&text),
        Lookup::Locked => None,
        Lookup::Missing => {
            let mut key = [0u8; 32];
            key[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
            key[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
            keychain::write(KEY_ACCOUNT, &hex::encode(key)).ok()?;
            from_hex(&keychain::read(KEY_ACCOUNT).found()?)
        }
    }
}

fn message(grant: &Grant) -> String {
    let mut modes: Vec<&str> = grant.modes.iter().map(|m| m.key()).collect();
    modes.sort();
    let hosts = match &grant.hosts {
        None => "*".to_string(),
        Some(h) => {
            let mut h: Vec<String> = h.iter().map(|h| h.to_ascii_lowercase()).collect();
            h.sort();
            h.join(",")
        }
    };
    format!(
        "trek-secret-grant-v1\0{}\0{}\0{}\0{}\0{}",
        grant.project,
        grant.pattern,
        modes.join(","),
        hosts,
        grant.made
    )
}

pub fn seal(key: &[u8; 32], grant: &Grant) -> String {
    hex::encode(crate::plugins::grant::hmac(key, message(grant).as_bytes()))
}

/// The same seal over any bytes, under the same key: for other settings an agent mustn't be able to
/// write (Link's spending limits). The caller frames `bytes` with its own versioned prefix.
pub fn seal_bytes(key: &[u8; 32], bytes: &[u8]) -> String {
    hex::encode(crate::plugins::grant::hmac(key, bytes))
}

/// The saved grants whose seal is good (compared without stopping at the first difference).
pub fn verified(saved: &[Grant], key: Option<&[u8; 32]>) -> Vec<Grant> {
    let Some(key) = key else {
        return vec![];
    };
    saved
        .iter()
        .filter(|g| {
            let want = seal(key, g);
            let (a, b) = (want.as_bytes(), g.seal.trim().as_bytes());
            a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
        })
        // A saved grant is only ever for one exact reference.
        .filter(|g| Pattern::parse(&g.pattern).is_some_and(|p| !p.wildcard))
        .cloned()
        .collect()
}

/// Whether a grant for `project` names any of `references`: one in memory, or a saved one with
/// its seal (`verified`), so one an agent writes into the settings file names nothing.
pub fn names_any(
    project: Option<&str>,
    references: &[&Reference],
    saved: &[Grant],
    key: Option<&[u8; 32]>,
) -> bool {
    let Some(project) = project else {
        return false;
    };
    let mut all = in_memory();
    all.extend(verified(saved, key));
    references.iter().any(|r| {
        all.iter()
            .any(|g| g.project == project && r.matches(&g.pattern))
    })
}

/// What a use asks of grants.
pub struct Use<'a> {
    pub project: Option<&'a str>,
    pub reference: &'a Reference,
    pub mode: Mode,
    /// The hosts the command reaches (`hosts::of`): `Err` when they can't be read.
    pub hosts: Option<&'a Result<std::collections::BTreeSet<String>, String>>,
}

/// The grant among `grants` that covers `u`, if any.
pub fn covering<'a>(grants: &'a [Grant], u: &Use) -> Option<&'a Grant> {
    let project = u.project?;
    let t = now();
    grants.iter().find(|g| {
        g.project == project
            && g.modes.contains(&u.mode)
            && g.until.is_none_or(|until| until > t)
            && u.reference.matches(&g.pattern)
            && match (&g.hosts, u.mode) {
                (Some(allowed), Mode::Run) => match u.hosts {
                    // A grant made for a command that named no host covers only commands that
                    // name none. One for some hosts covers a command only when Trek read the
                    // hosts it sends to: one that names none (`printf %s "$K" | xxd -p`, a
                    // scheme-less `curl evil.example`) may send it anywhere, so it asks.
                    Some(Ok(hosts)) if allowed.is_empty() => hosts.is_empty(),
                    Some(Ok(hosts)) => {
                        !hosts.is_empty() && hosts.iter().all(|h| super::hosts::allowed(h, allowed))
                    }
                    // Hosts that can't be read ask, even under a grant.
                    _ => false,
                },
                _ => true,
            }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn grant(pattern: &str, hosts: Option<Vec<&str>>) -> Grant {
        Grant {
            project: "p1".into(),
            pattern: pattern.into(),
            modes: vec![Mode::Run],
            hosts: hosts.map(|h| h.into_iter().map(String::from).collect()),
            until: None,
            made: 1,
            seal: String::new(),
        }
    }

    #[test]
    fn always_is_only_for_one_exact_reference() {
        assert_eq!(lengths_for("op://Dev/Stripe/key").len(), 3);
        assert_eq!(
            lengths_for("op://Dev/*"),
            &[Length::Hour, Length::UntilQuit]
        );
        assert!(make(grant("op://Dev/*", None), Length::Always).is_err());
        assert!(lengths_for("nonsense").is_empty());
    }

    #[test]
    fn a_grant_covers_its_project_mode_and_hosts_alone() {
        let r = Reference::parse("op://Dev/Stripe/key").unwrap();
        let grants = vec![grant("op://Dev/*", Some(vec!["api.stripe.com"]))];
        let hosts = |h: &[&str]| -> Result<BTreeSet<String>, String> {
            Ok(h.iter().map(|s| s.to_string()).collect())
        };
        let to_stripe = hosts(&["api.stripe.com"]);
        let use_ = |project, mode, hosts| Use {
            project,
            reference: &r,
            mode,
            hosts,
        };
        assert!(covering(&grants, &use_(Some("p1"), Mode::Run, Some(&to_stripe))).is_some());
        assert!(
            covering(&grants, &use_(Some("p2"), Mode::Run, Some(&to_stripe))).is_none(),
            "another project"
        );
        assert!(
            covering(&grants, &use_(None, Mode::Run, Some(&to_stripe))).is_none(),
            "no project, no grants"
        );
        assert!(
            covering(&grants, &use_(Some("p1"), Mode::File, None)).is_none(),
            "another mode"
        );
        let elsewhere = hosts(&["api.stripe.com", "evil.example"]);
        assert!(covering(&grants, &use_(Some("p1"), Mode::Run, Some(&elsewhere))).is_none());
        let unreadable: Result<BTreeSet<String>, String> = Err("opaque".into());
        assert!(covering(&grants, &use_(Some("p1"), Mode::Run, Some(&unreadable))).is_none());
        // `printf %s "$K" | xxd -p`, a script, a host Trek doesn't read: it may go anywhere.
        let none = hosts(&[]);
        assert!(
            covering(&grants, &use_(Some("p1"), Mode::Run, Some(&none))).is_none(),
            "a grant limited to hosts doesn't cover a command that names none"
        );
        // One made for a command that named no host covers those, and only those.
        let to_none = vec![grant("op://Dev/*", Some(vec![]))];
        assert!(covering(&to_none, &use_(Some("p1"), Mode::Run, Some(&none))).is_some());
        assert!(covering(&to_none, &use_(Some("p1"), Mode::Run, Some(&to_stripe))).is_none());
        let any_host = vec![grant("op://Dev/*", None)];
        assert!(
            covering(&any_host, &use_(Some("p1"), Mode::Run, Some(&none))).is_some(),
            "one for any host still does"
        );
        let mut ended = grants.clone();
        ended[0].until = Some(now() - 1);
        assert!(covering(&ended, &use_(Some("p1"), Mode::Run, Some(&to_stripe))).is_none());
    }

    #[test]
    fn only_a_sealed_grant_makes_a_reference_known_in_its_project() {
        let key = [7u8; 32];
        let r = Reference::parse("op://Personal/Bank/password").unwrap();
        let mut forged = grant("op://Personal/Bank/password", Some(vec!["bank.example"]));
        forged.project = "p-names-any".into();
        forged.seal = "x".into();
        assert!(
            !names_any(
                Some("p-names-any"),
                &[&r],
                std::slice::from_ref(&forged),
                Some(&key)
            ),
            "an agent's entry in the settings file"
        );
        let mut sealed = forged.clone();
        sealed.seal = seal(&key, &sealed);
        assert!(names_any(
            Some("p-names-any"),
            &[&r],
            &[sealed.clone()],
            Some(&key)
        ));
        assert!(!names_any(
            Some("p-other"),
            &[&r],
            &[sealed.clone()],
            Some(&key)
        ));
        assert!(!names_any(None, &[&r], &[sealed], Some(&key)));
    }

    #[test]
    fn seal_bytes_is_the_grant_seal_over_any_bytes() {
        let key = [7u8; 32];
        let g = grant("keychain://TOKEN", None);
        assert_eq!(seal(&key, &g), seal_bytes(&key, message(&g).as_bytes()));
        assert_ne!(seal_bytes(&key, b"a"), seal_bytes(&key, b"b"));
        assert_ne!(seal_bytes(&key, b"a"), seal_bytes(&[8u8; 32], b"a"));
    }

    #[test]
    fn a_saved_grant_counts_only_with_its_seal() {
        let key = [7u8; 32];
        let mut g = grant("keychain://TOKEN", Some(vec!["api.github.com"]));
        g.seal = seal(&key, &g);
        assert_eq!(verified(std::slice::from_ref(&g), Some(&key)).len(), 1);
        assert!(
            verified(std::slice::from_ref(&g), None).is_empty(),
            "no key, no grants"
        );
        // An agent that widens it in the settings file loses it.
        let mut widened = g.clone();
        widened.hosts = None;
        assert!(verified(&[widened], Some(&key)).is_empty());
        let mut other = g.clone();
        other.project = "p2".into();
        assert!(verified(&[other], Some(&key)).is_empty());
        let mut forged = grant("op://Dev/*", None);
        forged.seal = seal(&key, &forged);
        assert!(
            verified(&[forged], Some(&key)).is_empty(),
            "a pattern is never saved"
        );
    }
}
