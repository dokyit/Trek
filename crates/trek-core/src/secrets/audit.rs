//! The audit log: `<data>/audit/connections.jsonl`, one JSON line for each request for a secret,
//! each answer and each outcome. It's private (0600 in a 0700 folder, `trek_private`), never sent
//! anywhere, and holds references, never values.
//!
//! Each line carries the SHA-256 of the line before it, and the newest line's hash is kept in the
//! Keychain (`audit:connections`, build-tied). An edit breaks the chain; cutting lines off the end
//! no longer matches the kept hash. Neither stops a program running as the user from deleting the
//! file, but Trek then says the log was tampered with instead of showing a clean slate.
//!
//! Lines older than a year go, from the front (`RETENTION_DAYS`): the chain still holds from the
//! first line kept.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;

/// The Keychain's name for the newest line's hash.
pub const HEAD_ACCOUNT: &str = "audit:connections";

/// How long lines are kept.
pub const RETENTION_DAYS: i64 = 365;

/// The most lines `read` hands back.
pub const MAX_READ: usize = 2000;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// An agent asked to use a secret.
    Requested,
    /// The user allowed it (once, or with a grant), or a grant did.
    Allowed,
    Denied,
    /// Nobody answered in time, or the turn ended first.
    Unanswered,
    /// Trek fetched the value and used it.
    Used,
    /// The provider refused, or the command couldn't run.
    Failed,
    /// Trek refused before asking (a deny rule, a provider switched off).
    Refused,
    /// The user made or revoked a grant.
    Granted,
    Revoked,
    /// A payment (`crate::payments`): an agent asked to buy something.
    PurchaseRequested,
    /// The user approved it on Trek's card, with their presence (Touch ID).
    PurchaseApproved,
    /// The provider's own approval came (Link's app).
    ProviderApproved,
    /// The provider issued the credential (brand and last four only are kept).
    CredentialIssued,
    /// Trek filled it into the checkout.
    Filled,
    /// How the purchase ended: denied, expired, failed, canceled, or done.
    PurchaseOutcome,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Requested => "Asked",
            Kind::Allowed => "Allowed",
            Kind::Denied => "Denied",
            Kind::Unanswered => "Not answered",
            Kind::Used => "Used",
            Kind::Failed => "Failed",
            Kind::Refused => "Refused",
            Kind::Granted => "Granted",
            Kind::Revoked => "Revoked",
            Kind::PurchaseRequested => "Purchase asked",
            Kind::PurchaseApproved => "Purchase approved",
            Kind::ProviderApproved => "Approved in Link",
            Kind::CredentialIssued => "Card issued",
            Kind::Filled => "Filled",
            Kind::PurchaseOutcome => "Purchase ended",
        }
    }
}

/// One line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Unix milliseconds.
    pub at: i64,
    pub kind: Option<Kind>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thread: String,
    /// The thread's title, as it was.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thread_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    /// The computer the thread runs on.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub machine: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    /// `run` or `file`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mode: String,
    /// The command as the card showed it, values taken out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// Who decided: this computer, a paired device by name, or a grant.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// Anything else worth keeping (an exit code, a provider's error, a grant's length).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// A purchase's merchant, amount and provider ids (`crate::payments`); never card details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase: Option<crate::payments::AuditPurchase>,
    /// The SHA-256 of the line before (hex), empty for the first.
    #[serde(default)]
    pub prev: String,
}

pub fn dir() -> PathBuf {
    crate::paths::data_dir().join("audit")
}

pub fn file() -> PathBuf {
    dir().join("connections.jsonl")
}

/// One writer at a time, in this process.
static WRITING: Mutex<()> = Mutex::new(());

fn hash(line: &str) -> String {
    hex::encode(Sha256::digest(line.as_bytes()))
}

/// Add `event` (its `at` and `prev` are filled in). Values in its text are taken out first.
pub fn append(mut event: Event) -> std::io::Result<()> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = file();
    trek_private::create_dir(&dir())?;
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let last = existing.lines().rfind(|l| !l.trim().is_empty());
    event.prev = last.map(hash).unwrap_or_default();
    if event.at == 0 {
        event.at = chrono::Utc::now().timestamp_millis();
    }
    let known = crate::session_secrets::known();
    for text in [&mut event.command, &mut event.detail] {
        crate::session_secrets::scrub_string(text, &known);
    }
    let line = serde_json::to_string(&event).map_err(std::io::Error::other)?;
    let cutoff = event.at - RETENTION_DAYS * 86_400_000;
    let stale = existing
        .lines()
        .take_while(|l| serde_json::from_str::<Event>(l).is_ok_and(|e| e.at < cutoff))
        .count();
    if existing.is_empty() || stale > 0 {
        // A new file, or the oldest lines go: written whole, privately.
        let mut kept: Vec<&str> = existing
            .lines()
            .skip(stale)
            .filter(|l| !l.trim().is_empty())
            .collect();
        kept.push(&line);
        let mut all = kept.join("\n");
        all.push('\n');
        trek_private::write(&path, all.as_bytes())?;
    } else {
        let mut f = std::fs::OpenOptions::new().append(true).open(&path)?;
        f.write_all(line.as_bytes())?;
        f.write_all(b"\n")?;
    }
    let _ = crate::keychain::write(HEAD_ACCOUNT, &hash(&line));
    Ok(())
}

/// Whether the log is as Trek left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Integrity {
    /// Every line follows from the one before, and the last is the one Trek wrote.
    Intact,
    /// Nothing has been written.
    Empty,
    /// Line `n` (from 1) doesn't follow from the one before: something was changed or taken out.
    Broken(usize),
    /// The last line isn't the one Trek wrote last: lines were cut off the end, or the file was
    /// replaced or deleted.
    Truncated,
    /// The Keychain's hash couldn't be read (another build wrote it): the chain was checked, the
    /// end couldn't be.
    Unchecked,
}

/// The newest `limit` events, newest first, and whether the log holds together.
pub fn read(limit: usize) -> (Vec<Event>, Integrity) {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let head = crate::keychain::read(HEAD_ACCOUNT);
    let integrity = check(&lines, &head);
    let events = lines
        .iter()
        .rev()
        .take(limit.min(MAX_READ))
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
        .collect();
    (events, integrity)
}

/// Every event from `at` (Unix ms) on, oldest first, however many lines that is, and whether the
/// log holds together: what Trek's record of spending starts from (`payments::limits`), which
/// mustn't stop at [`MAX_READ`] lines.
pub fn since(at: i64) -> (Vec<Event>, Integrity) {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let integrity = check(&lines, &crate::keychain::read(HEAD_ACCOUNT));
    let events = lines
        .iter()
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
        .filter(|e| e.at >= at)
        .collect();
    (events, integrity)
}

fn check(lines: &[&str], head: &crate::keychain::Lookup) -> Integrity {
    for (i, pair) in lines.windows(2).enumerate() {
        let prev = serde_json::from_str::<Event>(pair[1]).ok().map(|e| e.prev);
        if prev.as_deref() != Some(hash(pair[0]).as_str()) {
            return Integrity::Broken(i + 2);
        }
    }
    match (lines.last(), head) {
        (None, crate::keychain::Lookup::Missing) => Integrity::Empty,
        (None, _) => Integrity::Truncated,
        (Some(_), crate::keychain::Lookup::Locked) => Integrity::Unchecked,
        (Some(last), crate::keychain::Lookup::Found(h)) if hash(last) == *h => Integrity::Intact,
        (Some(_), _) => Integrity::Truncated,
    }
}

/// Every event as CSV, oldest first, for the user to keep.
pub fn csv() -> String {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let mut out = String::from(
        "time,event,project,thread,agent,machine,references,mode,command,by,detail,merchant,merchant_url,amount,currency,provider_request_id,card\n",
    );
    let cell = |s: &str| csv_cell(s);
    for e in text
        .lines()
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
    {
        let time = chrono::DateTime::from_timestamp_millis(e.at)
            .map(|t| t.to_rfc3339())
            .unwrap_or_default();
        let p = e.purchase.clone().unwrap_or_default();
        let amount = if p.currency.is_empty() {
            String::new()
        } else {
            crate::payments::money(p.amount, &p.currency)
        };
        let card = match (p.card_brand.as_str(), p.card_last4.as_str()) {
            ("", "") => String::new(),
            (b, l) => format!("{b} {l}").trim().to_string(),
        };
        let row = [
            time.as_str(),
            e.kind.map(Kind::label).unwrap_or_default(),
            &e.project,
            &e.thread_title,
            &e.agent,
            &e.machine,
            &e.references.join(" "),
            &e.mode,
            &e.command,
            &e.by,
            &e.detail,
            &p.merchant,
            &p.merchant_url,
            &amount,
            &p.currency,
            &p.provider_request_id,
            &card,
        ]
        .map(cell)
        .join(",");
        out.push_str(&row);
        out.push('\n');
    }
    out
}

/// One CSV cell, quoted. A cell a spreadsheet would run as a formula starts with a quote.
fn csv_cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    format!("\"{}\"", s.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::Lookup;

    fn line(at: i64, prev: &str) -> String {
        serde_json::to_string(&Event {
            at,
            kind: Some(Kind::Used),
            references: vec!["keychain://T".into()],
            prev: prev.into(),
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn the_chain_shows_an_edit_and_a_cut() {
        let a = line(1, "");
        let b = line(2, &hash(&a));
        let c = line(3, &hash(&b));
        let lines = [a.as_str(), b.as_str(), c.as_str()];
        assert_eq!(check(&lines, &Lookup::Found(hash(&c))), Integrity::Intact);
        assert_eq!(check(&lines, &Lookup::Locked), Integrity::Unchecked);
        // Cut off the end.
        assert_eq!(
            check(&lines[..2], &Lookup::Found(hash(&c))),
            Integrity::Truncated
        );
        // An edit in the middle.
        let edited = b.replace("keychain://T", "keychain://X");
        assert_eq!(
            check(
                &[a.as_str(), edited.as_str(), c.as_str()],
                &Lookup::Found(hash(&c))
            ),
            Integrity::Broken(3)
        );
        // Deleted, though Trek wrote some.
        assert_eq!(check(&[], &Lookup::Found(hash(&c))), Integrity::Truncated);
        assert_eq!(check(&[], &Lookup::Missing), Integrity::Empty);
    }

    #[test]
    fn a_csv_cell_never_runs_as_a_formula() {
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(csv_cell("op://Dev/a"), "\"op://Dev/a\"");
    }
}
