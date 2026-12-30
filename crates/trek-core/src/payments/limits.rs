//! Trek's own spending limits: per purchase, per day and per 30 days, in one currency. They're
//! checked before Link is asked, and there are none until the user sets them: a purchase can't be
//! made before then (payment rule 4).
//!
//! They're kept in settings with a seal beside them, an HMAC-SHA256 under the key secret grants
//! are sealed with (`secrets::grants::key`, in the Keychain), so limits an agent writes into the
//! settings file count for nothing: Trek then treats them as not set, and refuses. When the newest
//! were set is kept in the Keychain too ([`NEWEST_ACCOUNT`]), so limits saved before, copied back
//! into the file, count for nothing either.
//!
//! What's spent is Trek's own record ([`Ledger`], in the Keychain): every purchase Trek approved,
//! at the amount it approved (Link's ceiling when there's a buffer), whether or not it went
//! through, until Link ends it without money moving. Not the audit log, a file in the data folder
//! that an agent's shell can delete or edit, and that refused requests add lines to without end.

use crate::keychain::{self, Lookup, copy};
use crate::secrets::audit;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use trek_i18n::{Said, said};

const DAY_MS: i64 = 86_400_000;

/// The Keychain's name (build-tied, beside the audit log's last hash) for Trek's record of what it
/// approved ([`Ledger`]).
pub const LEDGER_ACCOUNT: &str = "audit:payment-spend";

/// The Keychain's name for when the newest limits were set (their `made`).
pub const NEWEST_ACCOUNT: &str = "audit:payment-limits";

fn no_key() -> Said {
    said!("link-limits-no-key")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// ISO code the amounts are in (`USD`, `CAD`).
    pub currency: String,
    /// Minor units (cents).
    pub per_purchase: i64,
    pub per_day: i64,
    pub per_30_days: i64,
    /// When the user set them (Unix seconds).
    #[serde(default)]
    pub made: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub seal: String,
}

fn message(l: &Limits) -> String {
    format!(
        "trek-payment-limits-v1\0{}\0{}\0{}\0{}\0{}",
        l.currency.to_ascii_uppercase(),
        l.per_purchase,
        l.per_day,
        l.per_30_days,
        l.made
    )
}

fn seal_with(key: &[u8; 32], l: &Limits) -> String {
    crate::secrets::grants::seal_bytes(key, message(l).as_bytes())
}

/// Limits the user set, sealed for settings, and newer than any set before. `Err` when they don't
/// make sense, or the key can't be had.
pub fn make(
    currency: &str,
    per_purchase: i64,
    per_day: i64,
    per_30_days: i64,
) -> Result<Limits, Said> {
    let newest = match copy::read_again(NEWEST_ACCOUNT) {
        Lookup::Found(t) => t.trim().parse().unwrap_or(0),
        Lookup::Missing => 0,
        Lookup::Locked => return Err(no_key()),
    };
    let l = make_after(
        crate::secrets::grants::key().as_ref(),
        newest,
        currency,
        per_purchase,
        per_day,
        per_30_days,
    )?;
    keychain::write(NEWEST_ACCOUNT, &l.made.to_string()).map_err(|_| no_key())?;
    Ok(l)
}

pub fn make_with(
    key: Option<&[u8; 32]>,
    currency: &str,
    per_purchase: i64,
    per_day: i64,
    per_30_days: i64,
) -> Result<Limits, Said> {
    make_after(key, 0, currency, per_purchase, per_day, per_30_days)
}

/// Limits made later than `newest` (Unix seconds), even in the same second or with the clock
/// turned back.
fn make_after(
    key: Option<&[u8; 32]>,
    newest: i64,
    currency: &str,
    per_purchase: i64,
    per_day: i64,
    per_30_days: i64,
) -> Result<Limits, Said> {
    let currency = currency.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err("Pick the currency the limits are in.".into());
    }
    if per_purchase <= 0 || per_day <= 0 || per_30_days <= 0 {
        return Err(said!("link-limits-zero"));
    }
    if per_purchase > per_day || per_day > per_30_days {
        return Err(said!("link-limits-order"));
    }
    let key = key.ok_or_else(no_key)?;
    let mut l = Limits {
        currency,
        per_purchase,
        per_day,
        per_30_days,
        made: chrono::Utc::now().timestamp().max(newest + 1),
        seal: String::new(),
    };
    l.seal = seal_with(key, &l);
    Ok(l)
}

/// `limits`, if their seal is good (compared without stopping at the first difference) and
/// they're the newest the user set. It asks the Keychain: off the window's thread.
pub fn verified(limits: Option<&Limits>) -> Option<Limits> {
    // With none set there's nothing to check, and no key to make for it.
    limits?;
    let key = crate::secrets::grants::key();
    let (l, newer) = checked(limits, key.as_ref(), copy::read_again(NEWEST_ACCOUNT))?;
    if newer {
        let _ = keychain::write(NEWEST_ACCOUNT, &l.made.to_string());
    }
    Some(l)
}

/// [`verified`], from what's in memory since the last time it ran: for what the window shows.
/// `None` until it has run.
pub fn verified_at_hand(limits: Option<&Limits>) -> Option<Limits> {
    let key = crate::secrets::grants::key_at_hand();
    checked(limits, key.as_ref(), copy::at_hand(NEWEST_ACCOUNT)?).map(|(l, _)| l)
}

/// `limits` if they're good, and whether they're newer than Trek's note of the newest.
fn checked(
    limits: Option<&Limits>,
    key: Option<&[u8; 32]>,
    newest: Lookup,
) -> Option<(Limits, bool)> {
    let l = verified_with(limits, key)?;
    let newest = match newest {
        Lookup::Found(t) => Some(t.trim().parse::<i64>().ok()?),
        // Set before Trek kept when: these are the newest it knows of from now on.
        Lookup::Missing => None,
        Lookup::Locked => return None,
    };
    let newer = newest.is_none_or(|n| l.made > n);
    current(&l, newest).then_some((l, newer))
}

/// Whether limits are the newest the user set (`newest`, their `made`; `None` when Trek doesn't
/// know): older ones, put back into the settings file, would raise what the user lowered.
pub fn current(l: &Limits, newest: Option<i64>) -> bool {
    newest.is_none_or(|n| l.made >= n)
}

pub fn verified_with(limits: Option<&Limits>, key: Option<&[u8; 32]>) -> Option<Limits> {
    let (l, key) = (limits?, key?);
    let want = seal_with(key, l);
    let (a, b) = (want.as_bytes(), l.seal.trim().as_bytes());
    (a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0)
        .then(|| l.clone())
}

/// What audit lines `events` say Trek approved in `currency` in the last day and the last 30 days,
/// before `now` (Unix ms).
pub fn spent(events: &[audit::Event], currency: &str, now: i64) -> (i64, i64) {
    Ledger::from_events(events).spent(currency, now)
}

/// Trek's record of what it approved: each purchase of the last 30 days, kept in the Keychain
/// ([`LEDGER_ACCOUNT`]). Only an approval adds to it; a refused request never touches it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    #[serde(default)]
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Trek's id for the purchase.
    pub id: String,
    /// When Trek approved it (Unix ms).
    pub at: i64,
    /// Minor units.
    pub amount: i64,
    pub currency: String,
    /// Link ended it before money moved (denied in its app, expired, canceled, declined, or left
    /// needing the user): its amount is given back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub released: bool,
    /// Money may have moved (filled into a checkout, or Link said it went through): it counts,
    /// whatever is said of it after.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}

impl Ledger {
    pub fn approve(&mut self, id: &str, at: i64, amount: i64, currency: &str) {
        self.entries.push(Entry {
            id: id.to_string(),
            at,
            amount,
            currency: currency.to_ascii_uppercase(),
            ..Default::default()
        });
    }

    fn each(&mut self, id: &str) -> impl Iterator<Item = &mut Entry> {
        let id = id.to_string();
        self.entries
            .iter_mut()
            .filter(move |e| !id.is_empty() && e.id == id)
    }

    /// Link ended purchase `id` with `status`.
    pub fn ended(&mut self, id: &str, status: &str) {
        let moved = matches!(status, "succeeded" | "submitted");
        for e in self.each(id) {
            if moved {
                e.kept = true;
                e.released = false;
            } else if !e.kept {
                e.released = true;
            }
        }
    }

    /// Purchase `id`'s card went into a checkout.
    pub fn filled(&mut self, id: &str) {
        for e in self.each(id) {
            e.kept = true;
            e.released = false;
        }
    }

    /// What's counted in `currency` in the last day and the last 30 days, before `now` (Unix ms).
    pub fn spent(&self, currency: &str, now: i64) -> (i64, i64) {
        let (mut day, mut month) = (0, 0);
        for e in &self.entries {
            if e.released || !e.currency.eq_ignore_ascii_case(currency) || e.at > now {
                continue;
            }
            if e.at > now - 30 * DAY_MS {
                month += e.amount;
                if e.at > now - DAY_MS {
                    day += e.amount;
                }
            }
        }
        (day, month)
    }

    /// The record as audit lines tell it (in any order).
    pub fn from_events(events: &[audit::Event]) -> Ledger {
        let mut events: Vec<&audit::Event> = events.iter().collect();
        events.sort_by_key(|e| e.at);
        let mut l = Ledger::default();
        for e in events {
            let Some(p) = &e.purchase else { continue };
            match e.kind {
                Some(audit::Kind::PurchaseApproved) => {
                    l.approve(&p.id, e.at, p.amount, &p.currency)
                }
                Some(audit::Kind::PurchaseOutcome) => l.ended(&p.id, &e.detail),
                Some(audit::Kind::Filled) => l.filled(&p.id),
                _ => {}
            }
        }
        l
    }

    fn prune(&mut self, now: i64) {
        self.entries.retain(|e| e.at > now - 30 * DAY_MS);
    }
}

/// One reader or writer of the record at a time.
static BOOKS: Mutex<()> = Mutex::new(());

/// The record, from the Keychain. The first time (Trek kept none before), made from the audit log,
/// if the log holds together.
fn load(now: i64) -> Result<Ledger, String> {
    match keychain::read(LEDGER_ACCOUNT) {
        Lookup::Found(text) => serde_json::from_str(&text).map_err(|_| {
            "Trek's record of what's been spent can't be read, so no purchase can be made.".into()
        }),
        Lookup::Locked => Err("Trek can't read its record of what's been spent until the user allows it (Settings › Connections › Link, Allow access), so no purchase can be made yet.".into()),
        Lookup::Missing => {
            let (events, integrity) = audit::since(now - 30 * DAY_MS);
            from_log(&events, &integrity).and_then(|l| save(&l).map(|_| l))
        }
    }
}

/// The record from the audit log's lines, unless the log was changed outside Trek: counting from
/// what's left would give back what was spent.
pub fn from_log(events: &[audit::Event], integrity: &audit::Integrity) -> Result<Ledger, String> {
    match integrity {
        audit::Integrity::Broken(_) | audit::Integrity::Truncated => Err("Trek's audit log was changed outside Trek, so Trek can't tell what's been spent against its limits, and no purchase can be made. The user can see the log in Settings › Passwords & Keys › Activity.".into()),
        _ => Ok(Ledger::from_events(events)),
    }
}

fn save(l: &Ledger) -> Result<(), String> {
    let text = serde_json::to_string(l).map_err(|e| e.to_string())?;
    keychain::write(LEDGER_ACCOUNT, &text).map_err(|_| {
        "Trek couldn't keep its record of what's been spent in the Keychain.".to_string()
    })
}

/// What Trek approved in `currency` in the last day and the last 30 days, from its own record.
pub fn spent_now(currency: &str) -> Result<(i64, i64), String> {
    let _one = BOOKS.lock().unwrap_or_else(|e| e.into_inner());
    let now = chrono::Utc::now().timestamp_millis();
    Ok(load(now)?.spent(currency, now))
}

/// Change Trek's record (a purchase approved, how one ended), then keep it.
pub fn record(change: impl FnOnce(&mut Ledger)) -> Result<(), String> {
    let _one = BOOKS.lock().unwrap_or_else(|e| e.into_inner());
    let now = chrono::Utc::now().timestamp_millis();
    let mut l = load(now)?;
    change(&mut l);
    l.prune(now);
    save(&l)
}

/// Whether a purchase of `amount` in `currency` fits, given what's `spent` (a day, 30 days). The
/// reason when it doesn't, for the agent and the card.
pub fn check(
    limits: Option<&Limits>,
    amount: i64,
    currency: &str,
    spent: (i64, i64),
) -> Result<(), String> {
    let Some(l) = limits else {
        return Err("The user hasn't set Trek's spending limits for Link yet (Settings › Connections › Link › Limits), and no purchase can be made before they do. Ask them to.".into());
    };
    let m = |n| super::money(n, &l.currency);
    if !l.currency.eq_ignore_ascii_case(currency) {
        return Err(format!(
            "Trek's limits are in {}, and this purchase is in {}: Trek can't check it against them, so it won't ask Link.",
            l.currency,
            currency.to_ascii_uppercase()
        ));
    }
    if amount > l.per_purchase {
        return Err(format!(
            "{} is over Trek's limit of {} a purchase. Only the user can raise it, on the computer.",
            m(amount),
            m(l.per_purchase)
        ));
    }
    if spent.0 + amount > l.per_day {
        return Err(format!(
            "That would make {} today, over Trek's daily limit of {} ({} already approved or waiting on the user).",
            m(spent.0 + amount),
            m(l.per_day),
            m(spent.0)
        ));
    }
    if spent.1 + amount > l.per_30_days {
        return Err(format!(
            "That would make {} in 30 days, over Trek's limit of {} ({} already approved or waiting on the user).",
            m(spent.1 + amount),
            m(l.per_30_days),
            m(spent.1)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payments::AuditPurchase;

    const KEY: [u8; 32] = [7; 32];

    #[test]
    fn limits_count_only_with_their_seal() {
        let l = make_with(Some(&KEY), "usd", 5_000, 10_000, 50_000).unwrap();
        assert_eq!(l.currency, "USD");
        assert_eq!(verified_with(Some(&l), Some(&KEY)), Some(l.clone()));
        // Raised in the settings file by hand (or by an agent): no longer Trek's.
        let mut raised = l.clone();
        raised.per_purchase = 500_000;
        assert_eq!(verified_with(Some(&raised), Some(&KEY)), None);
        // Another key, or none: nothing counts.
        assert_eq!(verified_with(Some(&l), Some(&[8; 32])), None);
        assert_eq!(verified_with(Some(&l), None), None);
        assert!(make_with(Some(&KEY), "USD", 0, 1, 1).is_err());
        assert!(make_with(Some(&KEY), "USD", 20, 10, 100).is_err());
        assert!(make_with(None, "USD", 1, 1, 1).is_err());
    }

    fn approved(at: i64, amount: i64, currency: &str) -> audit::Event {
        audit::Event {
            at,
            kind: Some(audit::Kind::PurchaseApproved),
            purchase: Some(AuditPurchase {
                amount,
                currency: currency.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn a_purchase_over_a_limit_is_refused_with_the_reason() {
        let l = make_with(Some(&KEY), "USD", 5_000, 8_000, 20_000).unwrap();
        let now = 100 * DAY_MS;
        let events = vec![
            approved(now - 3_600_000, 4_000, "USD"),
            approved(now - 10 * DAY_MS, 9_000, "USD"),
            approved(now - 40 * DAY_MS, 9_000, "USD"),
            approved(now - 3_600_000, 9_999, "CAD"),
        ];
        let spent = spent(&events, "USD", now);
        assert_eq!(spent, (4_000, 13_000));
        assert!(check(Some(&l), 3_000, "USD", spent).is_ok());
        assert!(
            check(Some(&l), 5_001, "USD", spent)
                .unwrap_err()
                .contains("$50.00 a purchase")
        );
        assert!(
            check(Some(&l), 4_500, "USD", spent)
                .unwrap_err()
                .contains("daily limit")
        );
        assert!(
            check(Some(&l), 3_000, "EUR", spent)
                .unwrap_err()
                .contains("in EUR")
        );
        assert!(
            check(None, 1, "USD", (0, 0))
                .unwrap_err()
                .contains("limits")
        );
        let busy = (0, 18_000);
        assert!(
            check(Some(&l), 3_000, "USD", busy)
                .unwrap_err()
                .contains("30 days")
        );
    }

    #[test]
    fn a_purchase_link_ended_gives_its_amount_back() {
        let now = 100 * DAY_MS;
        let mut kept = approved(now - 1_000, 2_000, "USD");
        let mut denied = approved(now - 1_000, 3_000, "USD");
        kept.purchase.as_mut().unwrap().id = "trek_a".into();
        denied.purchase.as_mut().unwrap().id = "trek_b".into();
        let outcome = |id: &str, status: &str| audit::Event {
            at: now - 500,
            kind: Some(audit::Kind::PurchaseOutcome),
            detail: status.into(),
            purchase: Some(AuditPurchase {
                id: id.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let events = vec![
            kept,
            denied,
            outcome("trek_a", "succeeded"),
            outcome("trek_b", "denied"),
        ];
        assert_eq!(spent(&events, "USD", now), (2_000, 2_000));
    }

    #[test]
    fn money_that_may_have_moved_is_never_given_back() {
        let now = 100 * DAY_MS;
        let purchase = |id: &str| {
            let mut a = approved(now - 3_000, 1_000, "USD");
            a.purchase.as_mut().unwrap().id = id.into();
            a
        };
        let line = |id: &str, kind: audit::Kind, detail: &str| audit::Event {
            at: now - 1_000,
            kind: Some(kind),
            detail: detail.into(),
            purchase: Some(AuditPurchase {
                id: id.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let events = vec![
            // Went through, then a cancel was logged: still spent.
            purchase("trek_a"),
            line("trek_a", audit::Kind::PurchaseOutcome, "succeeded"),
            line("trek_a", audit::Kind::PurchaseOutcome, "canceled"),
            // Filled into a checkout, then canceled: the merchant may have charged it.
            purchase("trek_b"),
            line("trek_b", audit::Kind::Filled, "filled"),
            line("trek_b", audit::Kind::PurchaseOutcome, "canceled"),
            // Denied in Link's app before any card: given back.
            purchase("trek_c"),
            line("trek_c", audit::Kind::PurchaseOutcome, "denied"),
        ];
        assert_eq!(spent(&events, "USD", now), (2_000, 2_000));
    }

    #[test]
    fn trek_s_record_counts_approvals_alone_and_ages_them_out() {
        let now = 100 * DAY_MS;
        let mut l = Ledger::default();
        l.approve("trek_a", now - 3_600_000, 4_000, "usd");
        l.approve("trek_b", now - 10 * DAY_MS, 9_000, "USD");
        l.approve("trek_c", now - 1_000, 2_000, "USD");
        l.ended("trek_c", "expired");
        // Said again after: a "succeeded" for an expired one, a "denied" for a filled one.
        l.approve("trek_d", now - 1_000, 500, "USD");
        l.filled("trek_d");
        l.ended("trek_d", "denied");
        assert_eq!(l.spent("USD", now), (4_500, 13_500));
        assert_eq!(l.spent("CAD", now), (0, 0));
        // It keeps what's in the window, however many lines the log has.
        l.approve("trek_old", now - 31 * DAY_MS, 7_000, "USD");
        l.prune(now);
        assert!(l.entries.iter().all(|e| e.id != "trek_old"));
        let back: Ledger = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back, l);
    }

    #[test]
    fn a_log_changed_outside_trek_is_never_counted_from() {
        let now = 100 * DAY_MS;
        let mut a = approved(now - 1_000, 4_000, "USD");
        a.purchase.as_mut().unwrap().id = "trek_a".into();
        let events = vec![a];
        for ok in [
            audit::Integrity::Intact,
            audit::Integrity::Empty,
            audit::Integrity::Unchecked,
        ] {
            assert_eq!(
                from_log(&events, &ok).unwrap().spent("USD", now),
                (4_000, 4_000)
            );
        }
        for changed in [audit::Integrity::Broken(2), audit::Integrity::Truncated] {
            let why = from_log(&events, &changed).unwrap_err();
            assert!(why.contains("changed outside Trek"), "{why}");
        }
    }

    #[test]
    fn only_the_newest_limits_count() {
        let older = make_after(Some(&KEY), 0, "USD", 50_000, 100_000, 300_000).unwrap();
        let newer = make_after(Some(&KEY), older.made, "USD", 5_000, 10_000, 30_000).unwrap();
        assert!(
            newer.made > older.made,
            "a save in the same second is still newer"
        );
        assert!(current(&newer, Some(newer.made)));
        assert!(
            !current(&older, Some(newer.made)),
            "put back after a newer save"
        );
        assert!(current(&older, None), "before Trek kept when");
    }
}
