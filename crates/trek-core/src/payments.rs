//! Payment connections (docs/connections-secrets-payments.md, "Payments" and "Phase 2: Link").
//!
//! The rules, enforced here and in the workspace rather than left to an agent's instructions:
//!
//! - Trek never asks for card or bank details. There is no card form anywhere in Trek; payment
//!   methods live in Link's own app.
//! - Each purchase needs its own yes in Trek, with the user's presence (Touch ID, Windows Hello,
//!   polkit), then Link's own approval. No standing grants, no "for this session", at every
//!   access level.
//! - The card shows what Link reports (the spend request read back), never the agent's words.
//! - Trek's own spending limits are checked before Link is asked (`limits`); a purchase can't be
//!   made until the user has set them.
//! - Card details are never stored: fetched into a private file, read into memory, the file
//!   deleted at once, filled into the checkout from the Browser's own world, then dropped.
//!
//! - [`link`]: Stripe's `link-cli`, pinned and run by Trek alone, its sign-in kept in the
//!   Keychain and written out only for one call at a time.
//! - [`limits`]: Trek's limits, sealed so an agent that edits the settings file can't raise them.
//! - [`region`]: where Link is offered (US and Canada).

pub mod limits;
pub mod link;
pub mod region;

use serde::{Deserialize, Serialize};

/// What a purchase adds to an audit line (`secrets::audit::Event::purchase`): never a card
/// number, CVC or expiry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPurchase {
    /// Trek's own id for the purchase (Link's idempotency key).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub merchant: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub merchant_url: String,
    /// Minor units (cents).
    #[serde(default)]
    pub amount: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub currency: String,
    /// Link's spend request id (`lsrq_…`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider_request_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub card_brand: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub card_last4: String,
}

/// An amount in minor units as people read it: `$12.34` for dollars, `12.34 EUR` otherwise. Zero-
/// decimal currencies (JPY, KRW…) have no fraction.
pub fn money(minor: i64, currency: &str) -> String {
    let cur = currency.to_ascii_uppercase();
    let zero_decimal = matches!(
        cur.as_str(),
        "BIF"
            | "CLP"
            | "DJF"
            | "GNF"
            | "JPY"
            | "KMF"
            | "KRW"
            | "MGA"
            | "PYG"
            | "RWF"
            | "UGX"
            | "VND"
            | "VUV"
            | "XAF"
            | "XOF"
            | "XPF"
    );
    let sign = if minor < 0 { "-" } else { "" };
    let n = minor.unsigned_abs();
    let number = if zero_decimal {
        group(n)
    } else {
        format!("{}.{:02}", group(n / 100), n % 100)
    };
    match cur.as_str() {
        "USD" => format!("{sign}${number}"),
        "CAD" => format!("{sign}CA${number}"),
        _ => format!("{sign}{number} {cur}"),
    }
}

/// `1234567` as `1,234,567`.
fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A merchant's address as its card shows it: the host alone, in punycode when it has letters
/// outside ASCII (so a look-alike can't pass for the real one). `None` unless it's https with a
/// host.
pub fn domain(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    // The URL parser hands the host over as ASCII already (IDNA, `xn--`).
    let host = parsed
        .host_str()?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// A merchant URL's origin (`https://shop.example`), as the Browser compares it.
pub fn origin(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    Some(match parsed.port() {
        Some(p) => format!("https://{host}:{p}"),
        None => format!("https://{host}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_as_people_write_them() {
        assert_eq!(money(1234, "usd"), "$12.34");
        assert_eq!(money(123456789, "USD"), "$1,234,567.89");
        assert_eq!(money(500, "CAD"), "CA$5.00");
        assert_eq!(money(1000, "JPY"), "1,000 JPY");
        assert_eq!(money(5, "EUR"), "0.05 EUR");
    }

    #[test]
    fn a_merchant_is_its_host_in_punycode() {
        assert_eq!(
            domain("https://Shop.Example.com/cart?x=1").as_deref(),
            Some("shop.example.com")
        );
        // A Cyrillic "а" in place of the Latin one: shown as what it is.
        assert_eq!(
            domain("https://\u{430}pple.com/").as_deref(),
            Some("xn--pple-43d.com")
        );
        assert_eq!(domain("http://shop.example.com"), None, "https only");
        assert_eq!(domain("not a url"), None);
        assert_eq!(
            origin("https://shop.example.com:8443/a").as_deref(),
            Some("https://shop.example.com:8443")
        );
    }
}
