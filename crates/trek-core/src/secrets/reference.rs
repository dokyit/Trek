//! What a reference looks like for each provider. A reference names where a secret lives and is
//! never the secret itself, so it may be in the transcript and the audit log (it never goes to
//! telemetry: vault and item names can say something).
//!
//! | Scheme | Provider | Shape |
//! |---|---|---|
//! | `keychain://` | Trek's own Keychain items | `keychain://NAME` |
//! | `op://` | 1Password | `op://vault/item/[section/]field`, `?attribute=otp` (1Password's own) |
//! | `bw://` | Bitwarden Password Manager | `bw://<item id or name>/<password\|username\|totp\|notes\|uri\|field name>` |
//! | `bws://` | Bitwarden Secrets Manager | `bws://<secret id>` |
//!
//! A grant may name a pattern: a reference, or one ending in `/*` for everything under it (a
//! whole vault or item).

use serde::{Deserialize, Serialize};

/// The longest reference Trek takes.
pub const MAX_LEN: usize = 400;

/// Where secrets come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    /// Trek's own items in the Keychain (Credential Manager on Windows, the Secret Service on
    /// Linux), kept with the build that saved them. Its references are `keychain://NAME`.
    #[serde(rename = "keychain")]
    Trek,
    /// 1Password, through its `op` CLI: its desktop app (Touch ID) or a service account.
    OnePassword,
    /// Bitwarden Password Manager, through its `bw` CLI, unlocked for this run of Trek.
    Bitwarden,
    /// Bitwarden Secrets Manager, through its `bws` CLI and a machine account's access token.
    BitwardenSecrets,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::Trek,
        Provider::OnePassword,
        Provider::Bitwarden,
        Provider::BitwardenSecrets,
    ];

    /// The reference's scheme, without `://`.
    pub fn scheme(self) -> &'static str {
        match self {
            Provider::Trek => "keychain",
            Provider::OnePassword => "op",
            Provider::Bitwarden => "bw",
            Provider::BitwardenSecrets => "bws",
        }
    }

    /// Its key in settings, the audit log and element ids.
    pub fn key(self) -> &'static str {
        match self {
            Provider::Trek => "keychain",
            Provider::OnePassword => "1password",
            Provider::Bitwarden => "bitwarden",
            Provider::BitwardenSecrets => "bitwarden-secrets",
        }
    }

    pub fn from_key(key: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.key() == key)
    }

    /// Its name, as Settings and the card show it.
    pub fn name(self) -> &'static str {
        match self {
            Provider::Trek if cfg!(windows) => "Trek's Credential Manager",
            Provider::Trek if cfg!(target_os = "macos") => "Trek's Keychain",
            Provider::Trek => "Trek's keyring",
            Provider::OnePassword => "1Password",
            Provider::Bitwarden => "Bitwarden",
            Provider::BitwardenSecrets => "Bitwarden Secrets Manager",
        }
    }

    /// The program Trek runs to fetch a value, if any.
    pub fn program(self) -> Option<&'static str> {
        match self {
            Provider::Trek => None,
            Provider::OnePassword => Some("op"),
            Provider::Bitwarden => Some("bw"),
            Provider::BitwardenSecrets => Some("bws"),
        }
    }

    /// What a reference to it looks like, for agents (`list_secrets`).
    pub fn shape(self) -> &'static str {
        match self {
            Provider::Trek => "keychain://NAME",
            Provider::OnePassword => {
                "op://vault/item/[section/]field (add ?attribute=otp for a one-time code)"
            }
            Provider::Bitwarden => {
                "bw://<item name or id>/<password|username|totp|notes|uri|custom field name>"
            }
            Provider::BitwardenSecrets => "bws://<secret id>",
        }
    }

    /// Whether its references compare without case: 1Password's do (its own rule).
    fn any_case(self) -> bool {
        self == Provider::OnePassword
    }
}

/// A reference as an agent wrote it, checked.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Reference {
    pub provider: Provider,
    /// As written (trimmed): 1Password's are passed to `op` verbatim.
    pub text: String,
}

/// Bitwarden Password Manager's fields Trek fetches with `bw get <field>`; any other name is a
/// custom field of the item.
pub const BW_FIELDS: [&str; 5] = ["password", "username", "totp", "notes", "uri"];

impl Reference {
    pub fn parse(text: &str) -> Result<Reference, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("No reference was given.".into());
        }
        if text.len() > MAX_LEN {
            return Err(format!("A reference is at most {MAX_LEN} characters."));
        }
        if text.chars().any(|c| c.is_control()) {
            return Err("A reference can't hold line breaks or control characters.".into());
        }
        let Some((scheme, rest)) = text.split_once("://") else {
            return Err(unknown(text));
        };
        let provider = Provider::ALL
            .into_iter()
            .find(|p| p.scheme().eq_ignore_ascii_case(scheme))
            .ok_or_else(|| unknown(text))?;
        let bad = |why: &str| {
            Err(format!(
                "{text} isn't a {} reference: {why}",
                provider.name()
            ))
        };
        match provider {
            Provider::Trek => {
                if !crate::session_secrets::valid_name(rest) {
                    return bad("the name is a variable's (letters, digits and _)");
                }
            }
            Provider::OnePassword => {
                let (path, query) = match rest.split_once('?') {
                    Some((p, q)) => (p, Some(q)),
                    None => (rest, None),
                };
                let parts: Vec<&str> = path.split('/').collect();
                if !(3..=4).contains(&parts.len()) || parts.iter().any(|p| p.trim().is_empty()) {
                    return bad("it's op://vault/item/[section/]field");
                }
                if let Some(q) = query {
                    let ok = q.split('&').all(|kv| {
                        kv.split_once('=').is_some_and(|(k, v)| {
                            matches!(k, "attribute" | "ssh-format")
                                && !v.is_empty()
                                && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                        })
                    });
                    if !ok {
                        return bad("its query is ?attribute=… or ?ssh-format=…");
                    }
                }
            }
            Provider::Bitwarden => {
                let Some((item, field)) = rest.rsplit_once('/') else {
                    return bad("it's bw://<item>/<field>");
                };
                if item.trim().is_empty() || field.trim().is_empty() {
                    return bad("it's bw://<item>/<field>");
                }
            }
            Provider::BitwardenSecrets => {
                if uuid::Uuid::parse_str(rest).is_err() {
                    return bad("it's bws://<secret id>, the secret's UUID");
                }
            }
        }
        Ok(Reference {
            provider,
            text: format!("{}://{rest}", provider.scheme()),
        })
    }

    /// The part after `scheme://`.
    pub fn rest(&self) -> &str {
        self.text
            .split_once("://")
            .map(|(_, r)| r)
            .unwrap_or_default()
    }

    /// A Keychain reference's name (`keychain://NAME`).
    pub fn keychain_name(&self) -> Option<&str> {
        (self.provider == Provider::Trek).then(|| self.rest())
    }

    /// A Bitwarden reference's item and field.
    pub fn bitwarden_parts(&self) -> Option<(&str, &str)> {
        (self.provider == Provider::Bitwarden)
            .then(|| self.rest().rsplit_once('/'))
            .flatten()
    }

    /// Whether `pattern` (a reference, or one ending in `/*`) covers this one.
    pub fn matches(&self, pattern: &str) -> bool {
        let Some(pattern) = Pattern::parse(pattern) else {
            return false;
        };
        pattern.covers(self)
    }
}

fn unknown(text: &str) -> String {
    let shapes: Vec<&str> = Provider::ALL.iter().map(|p| p.shape()).collect();
    format!(
        "Trek doesn't know the reference {text}. References look like: {}.",
        shapes.join("; ")
    )
}

/// A grant's pattern: one reference, or everything under a prefix (`op://Dev/*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub provider: Provider,
    /// The reference, or the prefix without its `/*`.
    pub text: String,
    pub wildcard: bool,
}

impl Pattern {
    pub fn parse(text: &str) -> Option<Pattern> {
        let text = text.trim();
        if let Some(prefix) = text.strip_suffix("/*") {
            let (scheme, rest) = prefix.split_once("://")?;
            let provider = Provider::ALL
                .into_iter()
                .find(|p| p.scheme().eq_ignore_ascii_case(scheme))?;
            // Only what has parts to hold: a vault or an item, never everything.
            if rest.trim().is_empty()
                || !matches!(provider, Provider::OnePassword | Provider::Bitwarden)
            {
                return None;
            }
            return Some(Pattern {
                provider,
                text: format!("{}://{rest}", provider.scheme()),
                wildcard: true,
            });
        }
        let r = Reference::parse(text).ok()?;
        Some(Pattern {
            provider: r.provider,
            text: r.text,
            wildcard: false,
        })
    }

    pub fn covers(&self, r: &Reference) -> bool {
        if self.provider != r.provider {
            return false;
        }
        let same = |a: &str, b: &str| {
            if r.provider.any_case() {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };
        if !self.wildcard {
            return same(&self.text, &r.text);
        }
        let prefix = format!("{}/", self.text);
        r.text.len() > prefix.len() && same(&r.text[..prefix.len()], &prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_providers_references_parse_and_the_rest_are_refused() {
        let ok = [
            ("keychain://GITHUB_TOKEN", Provider::Trek),
            ("op://Dev/Stripe/test-key", Provider::OnePassword),
            ("op://Dev/Stripe/api/test-key", Provider::OnePassword),
            (
                "op://Dev/GitHub/one-time password?attribute=otp",
                Provider::OnePassword,
            ),
            ("OP://Dev/Stripe/key", Provider::OnePassword),
            ("bw://GitHub/password", Provider::Bitwarden),
            ("bw://Work/GitHub/API key", Provider::Bitwarden),
            (
                "bws://be8e0ad8-d545-4017-a55a-b02f014d4158",
                Provider::BitwardenSecrets,
            ),
        ];
        for (text, provider) in ok {
            let r = Reference::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(r.provider, provider, "{text}");
        }
        assert_eq!(
            Reference::parse("OP://Dev/Stripe/key").unwrap().text,
            "op://Dev/Stripe/key"
        );
        assert_eq!(
            Reference::parse("bw://Work/GitHub/API key")
                .unwrap()
                .bitwarden_parts(),
            Some(("Work/GitHub", "API key"))
        );
        for bad in [
            "",
            "GITHUB_TOKEN",
            "vault://github.com/me",
            "keychain://not a name",
            "keychain://",
            "op://Dev/Stripe",
            "op://Dev//key",
            "op://a/b/c/d/e",
            "op://Dev/Stripe/key?attribute=$(rm)",
            "op://Dev/Stripe/key?evil=1",
            "bw://password",
            "bws://not-a-uuid",
            "keychain://TOKEN\nrm -rf",
        ] {
            assert!(Reference::parse(bad).is_err(), "{bad:?} should be refused");
        }
        assert!(Reference::parse(&format!("keychain://{}", "A".repeat(500))).is_err());
    }

    #[test]
    fn a_grants_pattern_covers_its_reference_or_what_is_under_it() {
        let r = |t: &str| Reference::parse(t).unwrap();
        assert!(
            r("op://Dev/Stripe/key").matches("op://dev/stripe/KEY"),
            "1Password ignores case"
        );
        assert!(
            !r("keychain://TOKEN").matches("keychain://token"),
            "the Keychain doesn't"
        );
        assert!(r("op://Dev/Stripe/key").matches("op://Dev/*"));
        assert!(r("op://Dev/Stripe/key").matches("op://Dev/Stripe/*"));
        assert!(
            !r("op://Dev/Stripe/key").matches("op://Devs/*"),
            "a whole part"
        );
        assert!(!r("op://Personal/Bank/password").matches("op://Dev/*"));
        assert!(
            !r("bw://GitHub/password").matches("op://GitHub/*"),
            "another provider"
        );
        assert!(Pattern::parse("op://*").is_none(), "never everything");
        assert!(Pattern::parse("keychain://*").is_none());
        assert!(Pattern::parse("bws://*").is_none());
    }
}
