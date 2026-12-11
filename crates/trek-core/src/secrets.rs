//! Secret references: an agent names where a secret lives (`op://Dev/Stripe/test-key`,
//! `keychain://GITHUB_TOKEN`) and Trek fetches it when it's used, after the user's yes on the
//! thread's card (docs/connections-secrets-payments.md, Phase 1).
//!
//! The value never goes back to the agent. Trek runs the command itself with the value in that
//! process's environment (`run`), or writes it to a private file that goes when the turn ends
//! (`session_secrets::save_for_turn`). Every value Trek fetches is registered for scrubbing, in
//! the forms a command is likely to print it in (`remember_value`).
//!
//! - [`reference`]: the reference syntax of each provider, and the patterns grants use.
//! - [`providers`]: Trek's own Keychain store, 1Password (`op`), Bitwarden (`bw`) and Bitwarden
//!   Secrets Manager (`bws`): where each stands, and fetching a value.
//! - [`grants`]: the user's yes ahead of time, for one project; "always" ones sealed with a key
//!   in the Keychain, so a grant an agent writes into the settings file counts for nothing.
//! - [`hosts`]: which hosts a command reaches, for grants that name them.
//! - [`run`]: running a command with secrets in its environment, its output scrubbed.
//! - [`audit`]: every request and answer, one JSON line each, chained by SHA-256.

pub mod audit;
pub mod grants;
pub mod hosts;
pub mod providers;
pub mod reference;
pub mod run;

pub use reference::{Provider, Reference};

use base64::Engine as _;

/// How a secret reaches what uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Trek runs the agent's command with the value in its environment (`run_with_secrets`).
    Run,
    /// A private file the agent is given the path of, gone when the turn ends (`use_secret`).
    File,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Run => "run",
            Mode::File => "file",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Run => "Trek runs the command",
            Mode::File => "A file for this turn",
        }
    }
}

/// The forms a command is likely to print `value` in: as it is, base64 (standard and URL-safe,
/// with and without padding), percent-encoded, JSON-escaped and shell-quoted. Each one Trek
/// takes out of what it shows or keeps.
pub fn encodings(value: &str) -> Vec<String> {
    let mut out = vec![value.to_string()];
    let b = value.as_bytes();
    let engines = [
        base64::engine::general_purpose::STANDARD.encode(b),
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(b),
        base64::engine::general_purpose::URL_SAFE.encode(b),
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b),
    ];
    out.extend(engines);
    out.push(percent_encode(value));
    if let Ok(json) = serde_json::to_string(value) {
        out.push(json.trim_matches('"').to_string());
    }
    out.push(value.replace('\'', "'\\''"));
    let mut seen = std::collections::HashSet::new();
    out.retain(|v| !v.is_empty() && seen.insert(v.clone()));
    out
}

/// Every byte outside `A-Z a-z 0-9 - _ . ~` as `%XX`, as a URL's query would carry it.
fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `value` (fetched for `name`) and its other forms, registered so that transcripts, logs, crash
/// reports and anything a paired device is sent have it taken out (`session_secrets::scrub`).
pub fn remember_value(name: &str, value: &str) {
    for form in encodings(value) {
        crate::session_secrets::remember(name, &form);
    }
}

/// Whether `value` is too short to take out of text by its value alone (a PIN, mostly).
pub fn too_short_to_scrub(value: &str) -> bool {
    value.len() < crate::session_secrets::MIN_SCRUBBED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_known_in_the_forms_commands_print_it() {
        let forms = encodings("a+b/c?d=é'x");
        assert!(forms.contains(&"a+b/c?d=é'x".to_string()));
        assert!(forms.contains(&"YStiL2M/ZD3DqSd4".to_string()), "{forms:?}");
        assert!(
            forms.contains(&"YStiL2M_ZD3DqSd4".to_string()),
            "url-safe: {forms:?}"
        );
        assert!(
            forms.contains(&"a%2Bb%2Fc%3Fd%3D%C3%A9%27x".to_string()),
            "{forms:?}"
        );
        assert!(forms.contains(&"a+b/c?d=é'\\''x".to_string()), "{forms:?}");
        let plain = encodings("token123");
        assert_eq!(
            plain.iter().filter(|f| f.as_str() == "token123").count(),
            1,
            "each form once: {plain:?}"
        );
    }

    #[test]
    fn every_form_of_a_value_comes_out_of_text() {
        let value = "Zq9-unit-test-value-7";
        let known: Vec<(String, String)> = encodings(value)
            .into_iter()
            .map(|f| ("UNIT_VALUE".to_string(), f))
            .collect();
        let b64 = base64::engine::general_purpose::STANDARD.encode(value);
        let text = format!("raw {value} and b64 {b64}");
        let clean = crate::session_secrets::scrub(&text, &known);
        assert!(!clean.contains(value) && !clean.contains(&b64), "{clean}");
    }
}
