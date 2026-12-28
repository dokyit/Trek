//! Grants: the user's yes ahead of time, for one project ("Allow in this project…" on a secret's
//! card) or for one of their bots ("Allow for this bot…"). Each names a reference or a pattern
//! (`op://Dev/*`), the modes it allows, the hosts its secret may go to when Trek runs a command,
//! and how long it lasts:
//!
//! - **An hour**, or **until Trek quits**: kept in Trek's memory alone, gone when it quits.
//! - **Always**: kept in settings, and only for one exact reference (a pattern takes an hour or
//!   until Trek quits, never always). It counts only with a seal beside it, an HMAC-SHA256 under a
//!   key this install keeps in the Keychain (as plugin grants are, `plugins::grant`), so a grant an
//!   agent writes into the settings file counts for nothing.
//!
//! A grant for filling a page (`Mode::Fill`) names where in `hosts`: [`fill_target`], a site and
//! the kind of field. It covers that site and that kind alone, and never a page that isn't public
//! https: the agent may be what serves one on this computer.
//!
//! Grants never live in a project's folder: a file there is the agent's to write. Threads in the
//! project and its worktrees share its grants; a thread with no project has none. A project's
//! grant never answers for a bot, and a bot's answers for that bot alone, in whatever project it
//! works ([`Whose`]). A bot's may be for one exact command ([`Exact`]), where the bot's level
//! would have asked about the command itself.

use super::{Mode, Reference, reference::Pattern};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use trek_i18n::{Said, said};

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
    /// It, within a sentence.
    pub fn words(self) -> Said {
        match self {
            Length::Hour => said!("secret-an-hour"),
            Length::UntilQuit => said!("secret-until-quit"),
            Length::Always => said!("secret-always"),
        }
    }
}

/// Whom a grant is for, and who asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose<'a> {
    /// The user's own threads in a project, by its id.
    Project(&'a str),
    /// One of the user's bots, by its id.
    Bot(&'a str),
}

/// One command, to the letter, the variable the secret is in there, and the folder it runs in
/// (empty: a thread's own new folder, for work in no project).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exact {
    pub command: String,
    #[serde(default)]
    pub variable: String,
    #[serde(default)]
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    /// The project's id (`store::Project::id`); empty for a bot's (and written so: a Trek from
    /// before bots had grants can't read one without it).
    pub project: String,
    /// The bot's id, for a grant that is a bot's and no project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    /// A reference, or one ending in `/*`.
    pub pattern: String,
    pub modes: Vec<Mode>,
    /// The hosts its secret may be sent to by a command Trek runs (`hosts::allowed`); `None`:
    /// any, as the user chose. For a fill, what it may go into ([`fill_target`]), never `None`.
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
    /// The one command it's for. `None`: any that sends the secret only to `hosts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact: Option<Exact>,
}

impl Grant {
    pub fn is(&self, whose: Whose) -> bool {
        match whose {
            Whose::Project(p) => self.bot.is_none() && self.project == p,
            Whose::Bot(b) => !b.is_empty() && self.bot.as_deref() == Some(b),
        }
    }

    /// Whether the two are for the same thing, so the newer one stands in for the other.
    pub fn same_scope(&self, other: &Grant) -> bool {
        self.project == other.project
            && self.bot == other.bot
            && self.pattern == other.pattern
            && self.modes == other.modes
            && self.exact == other.exact
    }

    /// Whether `other` is this very grant, as it's revoked by.
    pub fn same(&self, other: &Grant) -> bool {
        self.same_scope(other) && self.made == other.made
    }

    /// How long it lasts.
    pub fn length(&self) -> Length {
        match (self.until, self.seal.is_empty()) {
            (Some(_), _) => Length::Hour,
            (None, true) => Length::UntilQuit,
            (None, false) => Length::Always,
        }
    }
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
            grants.retain(|g| !g.same_scope(&grant));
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
        .retain(|g| !g.same(grant));
}

/// Every grant, for tests.
#[cfg(test)]
pub fn clear_in_memory() {
    IN_MEMORY.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    hex::decode(text.trim()).ok()?.try_into().ok()
}

/// This install's key for sealing grants, made the first time it's needed. `None` when the
/// Keychain can't be read: then no saved grant counts, and every use asks. It's read once and
/// kept in memory (`keychain::copy`), so the first call is off the window's thread.
pub fn key() -> Option<[u8; 32]> {
    use crate::keychain::{self, Lookup};
    // Two of the first calls at once would each make one.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    match keychain::copy::fetch(KEY_ACCOUNT) {
        Lookup::Found(text) => from_hex(&text),
        Lookup::Locked => None,
        Lookup::Missing => {
            let mut key = [0u8; 32];
            key[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
            key[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
            keychain::write(KEY_ACCOUNT, &hex::encode(key)).ok()?;
            from_hex(&keychain::copy::read_again(KEY_ACCOUNT).found()?)
        }
    }
}

/// [`key`] if it's in memory, without asking the Keychain: for the window's thread.
pub fn key_at_hand() -> Option<[u8; 32]> {
    from_hex(&crate::keychain::copy::at_hand(KEY_ACCOUNT)?.found()?)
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
    let said = format!(
        "{}\0{}\0{}\0{}\0{}",
        grant.project,
        grant.pattern,
        modes.join(","),
        hosts,
        grant.made
    );
    // A project's is sealed as it was before bots had any, so those still count.
    if grant.bot.is_none() && grant.exact.is_none() {
        return format!("trek-secret-grant-v1\0{said}");
    }
    // Each with its length, so nothing in one reads as the start of the next.
    let framed = |t: Option<&str>| t.map_or("-".to_string(), |t| format!("{}:{t}", t.len()));
    let exact = grant.exact.as_ref();
    format!(
        "trek-secret-grant-v2\0{}\0{}\0{}\0{}\0{said}",
        framed(grant.bot.as_deref()),
        framed(exact.map(|e| e.command.as_str())),
        framed(exact.map(|e| e.variable.as_str())),
        framed(exact.map(|e| e.folder.as_str())),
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

/// Whether a grant of `whose` names any of `references` (and, for a fill, where it goes: `to`,
/// its [`fill_target`]): one in memory, or a saved one with its seal (`verified`), so one an agent
/// writes into the settings file names nothing.
pub fn names_any(
    whose: Option<Whose>,
    references: &[&Reference],
    to: Option<&str>,
    saved: &[Grant],
    key: Option<&[u8; 32]>,
) -> bool {
    let Some(whose) = whose else {
        return false;
    };
    let mut all = in_memory();
    all.extend(verified(saved, key));
    references.iter().any(|r| {
        all.iter().any(|g| {
            g.is(whose)
                && r.matches(&g.pattern)
                && to.is_none_or(|to| g.hosts.as_ref().is_some_and(|h| h.iter().any(|h| h == to)))
        })
    })
}

/// What a fill's grant names: the page's origin and the kind of field (`password`, `username`,
/// `otp`).
pub fn fill_target(origin: &str, field: &str) -> String {
    format!("{origin} ({field})")
}

/// Whether fills at `origin` may be granted at all: https, and not a page on this computer, which
/// the agent could be serving (it would be handed what's filled in).
pub fn fill_grantable(origin: &str) -> bool {
    let Some(host) = origin.strip_prefix("https://") else {
        return false;
    };
    let host = match host.rsplit_once(':') {
        Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    let host = host.trim_start_matches('[').trim_end_matches([']', '.']);
    !(host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || host.to_ascii_lowercase().ends_with(".localhost")
        || host.parse::<std::net::IpAddr>().is_ok()
        // A name with no dot is this computer's or its network's.
        || !host.contains('.')
        || [".local", ".internal", ".test", ".lan", ".home.arpa"]
            .iter()
            .any(|end| host.to_ascii_lowercase().ends_with(end)))
}

/// What a use asks of grants.
pub struct Use<'a> {
    /// `None`: the user's own work in no project, which has no grants.
    pub whose: Option<Whose<'a>>,
    pub reference: &'a Reference,
    pub mode: Mode,
    /// The hosts the command reaches (`hosts::of`): `Err` when they can't be read. For a fill, its
    /// one [`fill_target`].
    pub hosts: Option<&'a Result<std::collections::BTreeSet<String>, Said>>,
    /// What's run, where a command is.
    pub command: Option<&'a Exact>,
    /// Only a grant for this very command will do: the thread's level would ask about any other.
    pub only_exact: bool,
}

/// The grant among `grants` that covers `u`, if any.
pub fn covering<'a>(grants: &'a [Grant], u: &Use) -> Option<&'a Grant> {
    let whose = u.whose?;
    let t = now();
    grants.iter().find(|g| {
        g.is(whose)
            && match &g.exact {
                Some(one) => u.command == Some(one),
                None => !u.only_exact,
            }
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
                // A fill goes only where its grant says, to the letter.
                (Some(allowed), Mode::Fill) => match u.hosts {
                    Some(Ok(to)) => {
                        !to.is_empty()
                            && to.iter().all(|t| {
                                allowed.contains(t)
                                    && t.split(' ').next().is_some_and(fill_grantable)
                            })
                    }
                    _ => false,
                },
                (None, Mode::Fill) => false,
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
            bot: None,
            exact: None,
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
        let hosts = |h: &[&str]| -> Result<BTreeSet<String>, Said> {
            Ok(h.iter().map(|s| s.to_string()).collect())
        };
        let to_stripe = hosts(&["api.stripe.com"]);
        let use_ = |project: Option<&'static str>, mode, hosts| Use {
            whose: project.map(Whose::Project),
            reference: &r,
            mode,
            hosts,
            command: None,
            only_exact: false,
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
        let unreadable: Result<BTreeSet<String>, Said> = Err("opaque".into());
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
    fn a_fill_is_granted_for_one_site_and_kind_of_field() {
        let r = Reference::parse("op://Dev/GitHub/password").unwrap();
        let mut g = grant(
            "op://Dev/GitHub/password",
            Some(vec!["https://github.com (password)"]),
        );
        g.modes = vec![Mode::Fill];
        let covered = |g: &Grant, origin: &str, field: &str| {
            let to = Ok(BTreeSet::from([fill_target(origin, field)]));
            covering(
                std::slice::from_ref(g),
                &Use {
                    whose: Some(Whose::Project("p1")),
                    reference: &r,
                    mode: Mode::Fill,
                    hosts: Some(&to),
                    command: None,
                    only_exact: false,
                },
            )
            .is_some()
        };
        assert!(covered(&g, "https://github.com", "password"));
        assert!(
            !covered(&g, "https://github.com", "username"),
            "shown on the page"
        );
        assert!(!covered(&g, "https://evil.example", "password"));
        assert!(
            !covered(&g, "https://gist.github.com", "password"),
            "another origin"
        );
        assert!(!covered(&g, "http://github.com", "password"));
        let mut any = g.clone();
        any.hosts = None;
        assert!(
            !covered(&any, "https://github.com", "password"),
            "never anywhere"
        );
        let mut run = g.clone();
        run.modes = vec![Mode::Run, Mode::File];
        assert!(
            !covered(&run, "https://github.com", "password"),
            "another mode"
        );
        let mut local = g.clone();
        local.hosts = Some(vec!["https://localhost:3000 (password)".into()]);
        assert!(!covered(&local, "https://localhost:3000", "password"));
        for no in [
            "http://github.com",
            "https://localhost",
            "https://app.localhost:3000",
            "https://127.0.0.1",
            "https://[::1]:8443",
            "https://192.168.1.4",
            "https://devbox",
            "https://devbox.local",
            "https://",
        ] {
            assert!(!fill_grantable(no), "{no}");
        }
        assert!(fill_grantable("https://github.com") && fill_grantable("https://a.example:8443"));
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
                Some(Whose::Project("p-names-any")),
                &[&r],
                None,
                std::slice::from_ref(&forged),
                Some(&key)
            ),
            "an agent's entry in the settings file"
        );
        let mut sealed = forged.clone();
        sealed.seal = seal(&key, &sealed);
        assert!(names_any(
            Some(Whose::Project("p-names-any")),
            &[&r],
            None,
            &[sealed.clone()],
            Some(&key)
        ));
        // A fill somewhere else than it was allowed for is new.
        for (to, known) in [("bank.example", true), ("bamk.example", false)] {
            assert_eq!(
                names_any(
                    Some(Whose::Project("p-names-any")),
                    &[&r],
                    Some(to),
                    &[sealed.clone()],
                    Some(&key)
                ),
                known,
                "{to}"
            );
        }
        assert!(!names_any(
            Some(Whose::Project("p-other")),
            &[&r],
            None,
            &[sealed.clone()],
            Some(&key)
        ));
        assert!(!names_any(None, &[&r], None, &[sealed], Some(&key)));
    }

    /// A grant for bot `bot`, which is no project's.
    fn bots(bot: &str) -> Grant {
        Grant {
            project: String::new(),
            bot: Some(bot.into()),
            ..grant("op://Dev/Stripe/key", Some(vec!["api.stripe.com"]))
        }
    }

    #[test]
    fn a_bots_grant_is_that_bots_alone_and_a_projects_no_bots() {
        let r = Reference::parse("op://Dev/Stripe/key").unwrap();
        let to: Result<BTreeSet<String>, Said> = Ok(BTreeSet::from(["api.stripe.com".into()]));
        let covered = |g: &Grant, whose| {
            let u = Use {
                whose,
                reference: &r,
                mode: Mode::Run,
                hosts: Some(&to),
                command: None,
                only_exact: false,
            };
            covering(std::slice::from_ref(g), &u).is_some()
        };
        let quill = bots("quill");
        assert!(!covered(&quill, Some(Whose::Bot("scout"))), "another bot");
        assert!(!covered(&quill, Some(Whose::Project("p1"))));
        assert!(!covered(&quill, Some(Whose::Project(""))));
        assert!(!covered(&quill, Some(Whose::Project("quill"))));
        assert!(!covered(&quill, None));
        assert!(covered(&quill, Some(Whose::Bot("quill"))));
        let projects = grant("op://Dev/Stripe/key", Some(vec!["api.stripe.com"]));
        assert!(!covered(&projects, Some(Whose::Bot("p1"))), "a project's");
        assert!(covered(&projects, Some(Whose::Project("p1"))));
        // A bot with no id (one that's gone) has none, whatever a grant says.
        assert!(!covered(&bots(""), Some(Whose::Bot(""))));
        // Nor does a project's make a reference known for a bot, or the other way round.
        let key = [7u8; 32];
        let mut saved = [quill, projects];
        for g in &mut saved {
            g.seal = seal(&key, g);
        }
        let known = |whose| names_any(Some(whose), &[&r], None, &saved[..1], Some(&key));
        assert!(known(Whose::Bot("quill")));
        assert!(!known(Whose::Bot("scout")) && !known(Whose::Project("p1")));
    }

    #[test]
    fn a_grant_for_one_command_covers_that_command_in_that_folder() {
        let r = Reference::parse("op://Dev/Stripe/key").unwrap();
        let to: Result<BTreeSet<String>, Said> = Ok(BTreeSet::from(["api.stripe.com".into()]));
        let run = |command: &str, folder: &str| Exact {
            command: command.into(),
            variable: "KEY".into(),
            folder: folder.into(),
        };
        let covered = |g: &Grant, command: &Exact, only_exact| {
            let u = Use {
                whose: Some(Whose::Bot("quill")),
                reference: &r,
                mode: Mode::Run,
                hosts: Some(&to),
                command: Some(command),
                only_exact,
            };
            covering(std::slice::from_ref(g), &u).is_some()
        };
        let balance = run("curl https://api.stripe.com/v1/balance", "/site");
        let refund = run("curl -XPOST https://api.stripe.com/v1/refunds", "/site");
        let mut g = bots("quill");
        assert!(covered(&g, &refund, false), "any command, to its hosts");
        assert!(
            !covered(&g, &balance, true),
            "one made at a higher level runs nothing the level now asks about"
        );
        g.exact = Some(balance.clone());
        for only_exact in [true, false] {
            assert!(covered(&g, &balance, only_exact));
            assert!(!covered(&g, &refund, only_exact), "another command");
            let elsewhere = run(&balance.command, "/other");
            assert!(!covered(&g, &elsewhere, only_exact), "another folder");
            let mut swapped = balance.clone();
            swapped.variable = "OTHER".into();
            assert!(!covered(&g, &swapped, only_exact), "in another variable");
        }
        // A second command is allowed beside the first; the same one again stands in for it.
        let mut second = g.clone();
        second.exact = Some(refund);
        assert!(!g.same_scope(&second));
        second.exact = Some(balance);
        second.made += 5;
        assert!(g.same_scope(&second) && !g.same(&second));
    }

    #[test]
    fn a_bots_grant_is_sealed_with_whose_it_is_and_the_command_its_for() {
        let key = [7u8; 32];
        let mut g = bots("quill");
        g.exact = Some(Exact {
            command: "curl https://api.stripe.com".into(),
            variable: "KEY".into(),
            folder: "/site".into(),
        });
        g.seal = seal(&key, &g);
        let counts = |g: &Grant| verified(std::slice::from_ref(g), Some(&key)).len() == 1;
        assert!(counts(&g));
        let changed = |f: &dyn Fn(&mut Grant)| {
            let mut g = g.clone();
            f(&mut g);
            counts(&g)
        };
        assert!(!changed(&|g| g.bot = Some("scout".into())));
        assert!(!changed(&|g| g.exact = None), "any command");
        assert!(!changed(&|g| g.exact.as_mut().unwrap().folder = "/".into()));
        assert!(!changed(
            &|g| g.exact.as_mut().unwrap().variable = "K".into()
        ));
        assert!(!changed(&|g| {
            g.bot = None;
            g.project = "p1".into();
        }));
        // A project's doesn't become a bot's, and is sealed as it was before bots had any.
        let mut p = grant("op://Dev/Stripe/key", Some(vec!["api.stripe.com"]));
        p.seal = seal_bytes(
            &key,
            b"trek-secret-grant-v1\0p1\0op://Dev/Stripe/key\0run\0api.stripe.com\x001",
        );
        assert!(counts(&p));
        p.bot = Some("quill".into());
        assert!(!counts(&p));
        // As settings keep it, and one from before.
        let mut settings = crate::settings::Settings::default();
        settings.secrets.grants = vec![g.clone(), p.clone()];
        let text = toml::to_string_pretty(&settings).unwrap();
        let back: crate::settings::Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.secrets.grants, settings.secrets.grants);
        let old = r#"{"project":"p1","pattern":"keychain://T","modes":["run"],"made":1}"#;
        let old: Grant = serde_json::from_str(old).unwrap();
        assert!(old.bot.is_none() && old.exact.is_none());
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
