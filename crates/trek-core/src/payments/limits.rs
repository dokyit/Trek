//! Trek's own spending limits: per purchase, per day and per 30 days, in one currency. They're
//! checked before Link is asked, and there are none until the user sets them: a purchase can't be
//! made before then (payment rule 4).
//!
//! They're kept in settings with a seal beside them, an HMAC-SHA256 under the key secret grants
//! are sealed with (`secrets::grants::key`, in the Keychain), so limits an agent writes into the
//! settings file count for nothing: Trek then treats them as not set, and refuses.
//!
//! What's spent is read from the audit log: every purchase Trek approved, at the amount it
//! approved (Link's ceiling when there's a buffer), whether or not it went through.

use crate::secrets::audit;
use serde::{Deserialize, Serialize};

const DAY_MS: i64 = 86_400_000;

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
    hex::encode(crate::plugins::grant::hmac(key, message(l).as_bytes()))
}

/// Limits the user set, sealed for settings. `Err` when they don't make sense, or the key can't
/// be had.
pub fn make(
    currency: &str,
    per_purchase: i64,
    per_day: i64,
    per_30_days: i64,
) -> Result<Limits, String> {
    make_with(
        crate::secrets::grants::key().as_ref(),
        currency,
        per_purchase,
        per_day,
        per_30_days,
    )
}

pub fn make_with(
    key: Option<&[u8; 32]>,
    currency: &str,
    per_purchase: i64,
    per_day: i64,
    per_30_days: i64,
) -> Result<Limits, String> {
    let currency = currency.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err("Pick the currency the limits are in.".into());
    }
    if per_purchase <= 0 || per_day <= 0 || per_30_days <= 0 {
        return Err("Each limit needs an amount above zero.".into());
    }
    if per_purchase > per_day || per_day > per_30_days {
        return Err(
            "A purchase's limit can't be more than a day's, nor a day's more than 30 days'.".into(),
        );
    }
    let key = key.ok_or(
        "Trek couldn't read its key in the Keychain, so it can't keep limits safe from edits.",
    )?;
    let mut l = Limits {
        currency,
        per_purchase,
        per_day,
        per_30_days,
        made: chrono::Utc::now().timestamp(),
        seal: String::new(),
    };
    l.seal = seal_with(key, &l);
    Ok(l)
}

/// `limits`, if their seal is good (compared without stopping at the first difference).
pub fn verified(limits: Option<&Limits>) -> Option<Limits> {
    verified_with(limits, crate::secrets::grants::key().as_ref())
}

pub fn verified_with(limits: Option<&Limits>, key: Option<&[u8; 32]>) -> Option<Limits> {
    let (l, key) = (limits?, key?);
    let want = seal_with(key, l);
    let (a, b) = (want.as_bytes(), l.seal.trim().as_bytes());
    (a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0)
        .then(|| l.clone())
}

/// What Trek approved in `currency` in the last day and the last 30 days, before `now` (Unix ms).
pub fn spent(events: &[audit::Event], currency: &str, now: i64) -> (i64, i64) {
    // A purchase that ended at Link without money moving (denied in its app, expired, canceled,
    // declined, or left needing the user) gives its amount back.
    let released: std::collections::HashSet<&str> = events
        .iter()
        .filter(|e| e.kind == Some(audit::Kind::PurchaseOutcome))
        .filter(|e| !matches!(e.detail.as_str(), "succeeded" | "submitted"))
        .filter_map(|e| e.purchase.as_ref().map(|p| p.id.as_str()))
        .collect();
    let (mut day, mut month) = (0, 0);
    for e in events {
        if e.kind != Some(audit::Kind::PurchaseApproved) {
            continue;
        }
        let Some(p) = &e.purchase else { continue };
        if released.contains(p.id.as_str()) {
            continue;
        }
        if !p.currency.eq_ignore_ascii_case(currency) || e.at > now {
            continue;
        }
        if e.at > now - 30 * DAY_MS {
            month += p.amount;
            if e.at > now - DAY_MS {
                day += p.amount;
            }
        }
    }
    (day, month)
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
            "That would make {} today, over Trek's daily limit of {} ({} approved already).",
            m(spent.0 + amount),
            m(l.per_day),
            m(spent.0)
        ));
    }
    if spent.1 + amount > l.per_30_days {
        return Err(format!(
            "That would make {} in 30 days, over Trek's limit of {} ({} approved already).",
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
}
