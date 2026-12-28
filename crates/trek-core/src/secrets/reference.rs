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
//! | `doppler://` | Doppler | `doppler://<project>/<config>/<NAME>` |
//! | `infisical://` | Infisical | `infisical://<project id>/<env>/[<folder>/…]<NAME>` |
//! | `vault://` | Passwords saved in Trek's Browser | `vault://<site>[/<user name>]` |
//!
//! `vault://` is for `browser_fill_secret` alone: [`Reference::parse`] refuses it, and only
//! [`Reference::parse_fill`] takes it. A saved password goes from the Browser's vault into the page
//! it was saved for and nowhere else, so nothing that runs a command, writes a file or sets up a
//! connection can be handed one.
//!
//! Every part that becomes an argument of a provider's CLI is checked here: none may start with
//! `-`, which the CLI would read as an option of its own. 1Password's are the exception: `op read`
//! gets the whole `op://…`, and `providers::websites` puts its item after a `--`.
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
    /// Doppler, through its `doppler` CLI and a service token for each config.
    Doppler,
    /// Infisical, through its `infisical` CLI and a machine identity.
    Infisical,
    /// The passwords saved in Trek's Browser: filled into a page, never fetched for anything else.
    Vault,
}

impl Provider {
    /// The password managers: the rows in Settings, and what `list_secrets` names. Not
    /// [`Provider::Vault`], which is the Browser's.
    pub const ALL: [Provider; 6] = [
        Provider::Trek,
        Provider::OnePassword,
        Provider::Bitwarden,
        Provider::BitwardenSecrets,
        Provider::Doppler,
        Provider::Infisical,
    ];

    fn from_scheme(scheme: &str) -> Option<Provider> {
        Provider::ALL
            .into_iter()
            .chain([Provider::Vault])
            .find(|p| p.scheme().eq_ignore_ascii_case(scheme))
    }

    /// The provider a reference or a grant's pattern names (`op://Dev/*`), by its scheme alone.
    pub fn named_in(reference: &str) -> Option<Provider> {
        Provider::from_scheme(reference.split_once("://")?.0)
    }

    /// Whether it's where a person keeps their own passwords, rather than a service that holds a
    /// team's or a server's secrets.
    pub fn personal(self) -> bool {
        matches!(self, Provider::OnePassword | Provider::Bitwarden)
    }

    /// The reference's scheme, without `://`.
    pub fn scheme(self) -> &'static str {
        match self {
            Provider::Trek => "keychain",
            Provider::OnePassword => "op",
            Provider::Bitwarden => "bw",
            Provider::BitwardenSecrets => "bws",
            Provider::Doppler => "doppler",
            Provider::Infisical => "infisical",
            Provider::Vault => "vault",
        }
    }

    /// Its key in settings, the audit log and element ids.
    pub fn key(self) -> &'static str {
        match self {
            Provider::Trek => "keychain",
            Provider::OnePassword => "1password",
            Provider::Bitwarden => "bitwarden",
            Provider::BitwardenSecrets => "bitwarden-secrets",
            Provider::Doppler => "doppler",
            Provider::Infisical => "infisical",
            Provider::Vault => "browser-passwords",
        }
    }

    pub fn from_key(key: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.key() == key)
    }

    /// Its name, as Settings and the card show it.
    pub fn name(self) -> &'static str {
        match self {
            Provider::Trek => "Saved in Trek",
            Provider::OnePassword => "1Password",
            Provider::Bitwarden => "Bitwarden",
            Provider::BitwardenSecrets => "Bitwarden Secrets Manager",
            Provider::Doppler => "Doppler",
            Provider::Infisical => "Infisical",
            Provider::Vault => "Passwords saved in Trek's Browser",
        }
    }

    /// The program Trek runs to fetch a value, if any.
    pub fn program(self) -> Option<&'static str> {
        match self {
            Provider::Trek | Provider::Vault => None,
            Provider::OnePassword => Some("op"),
            Provider::Bitwarden => Some("bw"),
            Provider::BitwardenSecrets => Some("bws"),
            Provider::Doppler => Some("doppler"),
            Provider::Infisical => Some("infisical"),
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
            Provider::Doppler => "doppler://<project>/<config>/<NAME>",
            Provider::Infisical => "infisical://<project id>/<environment>/[<folder>/]<NAME>",
            Provider::Vault => {
                "vault://<site>/<user name>, or vault://<site> when it has one login"
            }
        }
    }

    /// Whether a grant may name everything under a part of its references (`op://Dev/*`).
    fn has_parts(self) -> bool {
        matches!(
            self,
            Provider::OnePassword | Provider::Bitwarden | Provider::Doppler | Provider::Infisical
        )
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

/// One part of a reference that a CLI takes as an argument: letters, digits and `. _ -`, not
/// starting with `-` (an option) and not `.` or `..` (a folder's).
fn plain_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('-')
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Whether `c` draws nothing, or turns the text around it: soft hyphens, zero-width and
/// bidirectional characters, tags.
pub fn invisible(c: char) -> bool {
    matches!(c as u32, 0xAD | 0x61C | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFEFF | 0xE0000..=0xE007F)
}

impl Reference {
    /// A reference an agent may have Trek fetch. A saved password (`vault://`) isn't one: see
    /// [`Reference::parse_fill`].
    pub fn parse(text: &str) -> Result<Reference, String> {
        let r = Reference::parse_fill(text)?;
        if r.provider == Provider::Vault {
            return Err(format!(
                "{} is a password saved in Trek's Browser: Trek only fills one into the page it was saved for (browser_fill_secret).",
                r.text
            ));
        }
        Ok(r)
    }

    /// A reference Trek may fill into a page (`browser_fill_secret`): any of [`Reference::parse`]'s,
    /// or a password saved in the Browser.
    pub fn parse_fill(text: &str) -> Result<Reference, String> {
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
        // What draws nothing, or turns the text around: the card shows the reference as it is,
        // and the user has to be able to read it.
        if text.chars().any(invisible) {
            return Err("A reference can't hold invisible characters.".into());
        }
        let Some((scheme, rest)) = text.split_once("://") else {
            return Err(unknown(text));
        };
        let provider = Provider::from_scheme(scheme).ok_or_else(|| unknown(text))?;
        let bad = |why: &str| {
            Err(format!(
                "{text} isn't a {} reference: {why}",
                provider.name()
            ))
        };
        // A part that is only `*` is how a grant says "everything under": a reference that ended
        // in one would be granted as that.
        if rest.split(['/', '?']).any(|p| p.trim() == "*") {
            return bad("it names one secret, so no part of it is *");
        }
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
                // The item is an argument of `bw get`.
                if item.trim_start().starts_with('-') {
                    return bad("an item's name can't start with - here: use its id");
                }
            }
            Provider::BitwardenSecrets => {
                if uuid::Uuid::parse_str(rest).is_err() {
                    return bad("it's bws://<secret id>, the secret's UUID");
                }
            }
            Provider::Doppler => {
                let parts: Vec<&str> = rest.split('/').collect();
                let [project, config, name] = parts.as_slice() else {
                    return bad("it's doppler://<project>/<config>/<NAME>");
                };
                if !plain_part(project) || !plain_part(config) {
                    return bad("a project or config has letters, digits, - and _");
                }
                if !crate::session_secrets::valid_name(name) {
                    return bad("the name is a variable's (letters, digits and _)");
                }
            }
            Provider::Infisical => {
                let parts: Vec<&str> = rest.split('/').collect();
                if parts.len() < 3 || !parts.iter().all(|p| plain_part(p)) {
                    return bad(
                        "it's infisical://<project id>/<environment>/<NAME>, with any folders before the name",
                    );
                }
            }
            Provider::Vault => {
                // Without a user name: the site's one login, which Trek names on the card.
                let (site, username) = match rest.split_once('/') {
                    Some((site, username)) => (site, Some(username)),
                    None => (rest, None),
                };
                let site_ok = !site.is_empty()
                    && !site.starts_with(['-', '.', ':'])
                    && site
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
                if !site_ok || username.is_some_and(|u| u.trim().is_empty()) {
                    return bad("it's vault://<site>/<user name>, like vault://github.com/alice");
                }
            }
        }
        Ok(Reference {
            provider,
            text: format!("{}://{rest}", provider.scheme()),
        })
    }

    /// Whether a sign-in's `field` (`password`, `username` or `otp`) may take what this names. A
    /// page shows a user name and a code as they're typed, in a field that may be its search box,
    /// so a password never goes into one: only what its reference itself calls a user name, or a
    /// one-time code its manager works out.
    pub fn fits_field(&self, field: &str) -> Result<(), String> {
        // Only 1Password's have a query: a field of Bitwarden's may have a `?` in its name.
        let (path, query) = match self.provider {
            Provider::OnePassword => self.text.split_once('?').unwrap_or((&self.text, "")),
            _ => (self.text.as_str(), ""),
        };
        let last = path.rsplit('/').next().unwrap_or_default();
        match field {
            "password" => Ok(()),
            "otp" => {
                let code = match self.provider {
                    Provider::OnePassword => query.split('&').any(|q| q == "attribute=otp"),
                    Provider::Bitwarden => last == "totp",
                    _ => false,
                };
                code.then_some(()).ok_or_else(|| {
                    format!("{} isn't a one-time code, and a page shows what's in a code's field. A code is op://vault/item/one-time password?attribute=otp or bw://item/totp.", self.text)
                })
            }
            "username" if self.provider == Provider::Vault => Ok(()),
            "username" => {
                // Whole words (`KEYCLOAK_USER` and `SHIPPING_EMAIL` are user names).
                let name = crate::staff::words(last);
                let holds = |words: &[&str]| name.iter().any(|w| words.contains(&w.as_str()));
                let user = holds(&["user", "username", "email", "mail", "login"])
                    && !holds(&[
                        "password",
                        "pass",
                        "passwd",
                        "pwd",
                        "passphrase",
                        "passcode",
                        "secret",
                        "token",
                        "key",
                        "apikey",
                        "pin",
                        "code",
                        "otp",
                    ]);
                user.then_some(()).ok_or_else(|| {
                    format!("{} isn't called a user name, and a page shows what's in a user name's field. Fill a password into the password field, or type a user name that isn't secret with browser_type.", self.text)
                })
            }
            _ => Err("field is password, username or otp.".into()),
        }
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

    /// A Doppler reference's project, config and name.
    pub fn doppler_parts(&self) -> Option<(&str, &str, &str)> {
        if self.provider != Provider::Doppler {
            return None;
        }
        let mut parts = self.rest().split('/');
        Some((parts.next()?, parts.next()?, parts.next()?))
    }

    /// An Infisical reference's project id, environment, folder (`/`, `/backend/api`) and name.
    pub fn infisical_parts(&self) -> Option<(&str, &str, String, &str)> {
        if self.provider != Provider::Infisical {
            return None;
        }
        let parts: Vec<&str> = self.rest().split('/').collect();
        let [project, env, folders @ .., name] = parts.as_slice() else {
            return None;
        };
        Some((project, env, format!("/{}", folders.join("/")), name))
    }

    /// A saved password's site, and its user name when it's given (`vault://github.com/alice`).
    pub fn vault_parts(&self) -> Option<(&str, Option<&str>)> {
        (self.provider == Provider::Vault).then(|| match self.rest().split_once('/') {
            Some((site, username)) => (site, Some(username)),
            None => (self.rest(), None),
        })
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
            let provider = Provider::from_scheme(scheme)?;
            // Only what has parts to hold: a vault or an item, never everything.
            if rest.trim().is_empty() || !provider.has_parts() {
                return None;
            }
            return Some(Pattern {
                provider,
                text: format!("{}://{rest}", provider.scheme()),
                wildcard: true,
            });
        }
        let r = Reference::parse_fill(text).ok()?;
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
        // `get`: the prefix's length may fall inside one of the reference's letters.
        r.text.len() > prefix.len()
            && (r.text.get(..prefix.len())).is_some_and(|start| same(start, &prefix))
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
            ("doppler://backend/dev_api/STRIPE_KEY", Provider::Doppler),
            (
                "infisical://be8e0ad8-d545-4017-a55a-b02f014d4158/dev/STRIPE_KEY",
                Provider::Infisical,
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
            "bw://--session/password",
            "doppler://backend/dev",
            "doppler://backend/dev/a/b",
            "doppler://--api-host=evil/dev/KEY",
            "doppler://backend/-c/KEY",
            "doppler://backend/dev/--help",
            "infisical://proj/dev",
            "infisical://proj/--domain/KEY",
            "infisical://proj/dev/../KEY",
            "infisical://proj/dev//KEY",
            "infisical://proj/dev/KEY --plain",
            "keychain://TOKEN\nrm -rf",
            "op://Dev/Stripe\u{202e}/key",
            "op://Dev/St\u{200b}ripe/key",
        ] {
            assert!(Reference::parse(bad).is_err(), "{bad:?} should be refused");
        }
        assert!(Reference::parse(&format!("keychain://{}", "A".repeat(500))).is_err());
    }

    #[test]
    fn a_pattern_names_its_provider() {
        let named = Provider::named_in;
        assert_eq!(named("bw://GitHub/password"), Some(Provider::Bitwarden));
        assert_eq!(named("bws://*"), Some(Provider::BitwardenSecrets));
        assert_eq!(named("OP://Dev/*"), Some(Provider::OnePassword));
        assert_eq!(named("https://example.com"), None);
        assert_eq!(named("doppler"), None);
    }

    #[test]
    fn a_saved_password_is_only_for_filling() {
        let text = "vault://github.com/alice@example.com";
        let why = Reference::parse(text).unwrap_err();
        assert!(why.contains("browser_fill_secret"), "{why}");
        let r = Reference::parse_fill(text).unwrap();
        assert_eq!(
            r.vault_parts(),
            Some(("github.com", Some("alice@example.com")))
        );
        let one = Reference::parse_fill("vault://github.com").unwrap();
        assert_eq!(one.vault_parts(), Some(("github.com", None)));
        assert!(Reference::parse_fill("vault://localhost:3000/me").is_ok());
        for bad in [
            "vault://",
            "vault:///me",
            "vault://github.com/",
            "vault://a b/me",
            "vault://github.com/ ",
        ] {
            assert!(Reference::parse_fill(bad).is_err(), "{bad}");
        }
        // A grant can name one, never a whole site of them.
        assert!(Pattern::parse(text).is_some());
        assert!(Pattern::parse("vault://github.com/*").is_none());
        assert!(!Provider::ALL.contains(&Provider::Vault));
    }

    #[test]
    fn doppler_and_infisical_references_have_their_parts() {
        let r = |t: &str| Reference::parse(t).unwrap();
        assert_eq!(
            r("doppler://backend/dev/KEY").doppler_parts(),
            Some(("backend", "dev", "KEY"))
        );
        assert_eq!(
            r("infisical://p1/dev/KEY").infisical_parts(),
            Some(("p1", "dev", "/".into(), "KEY"))
        );
        assert_eq!(
            r("infisical://p1/dev/backend/api/KEY").infisical_parts(),
            Some(("p1", "dev", "/backend/api".into(), "KEY"))
        );
        assert!(r("doppler://backend/dev/KEY").matches("doppler://backend/dev/*"));
        assert!(!r("doppler://backend/prd/KEY").matches("doppler://backend/dev/*"));
        assert!(r("infisical://p1/dev/api/KEY").matches("infisical://p1/dev/*"));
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
        // A vault's name in any letters: the prefix may end inside one of them.
        assert!(!r("op://Daté/Item/password").matches("op://Dev/*"));
        assert!(r("op://Daté/Item/password").matches("op://daté/*"));
        assert!(r("op://Daté/Clé/password").matches("op://Daté/Clé/*"));
        assert!(!r("op://Daté/Clé/password").matches("op://Dat/*"));
        assert!(Pattern::parse("op://*").is_none(), "never everything");
        assert!(Pattern::parse("keychain://*").is_none());
        assert!(Pattern::parse("bws://*").is_none());
    }

    #[test]
    fn a_password_goes_into_a_passwords_field_alone() {
        let fits = |r: &str, field: &str| Reference::parse_fill(r).unwrap().fits_field(field);
        for r in [
            "op://Dev/GitHub/password",
            "doppler://app/dev/GITHUB_TOKEN",
            "vault://github.com/alice",
            "bw://GitHub/totp",
        ] {
            assert!(fits(r, "password").is_ok(), "{r}");
        }
        for r in [
            "op://Dev/GitHub/username",
            "op://Dev/GitHub/User Name",
            "bw://GitHub/username",
            "bw://GitHub/Work? Email",
            "doppler://app/dev/LOGIN_EMAIL",
            "doppler://app/dev/KEYCLOAK_USER",
            "doppler://app/dev/SHIPPING_EMAIL",
            "vault://github.com/alice",
        ] {
            assert!(fits(r, "username").is_ok(), "{r}");
        }
        for r in [
            "op://Dev/GitHub/password",
            "op://Dev/GitHub/login password",
            "doppler://app/dev/USER_TOKEN",
            "doppler://app/dev/USERPASSWORD",
            "op://Dev/GitHub/userPassword",
            "keychain://STRIPE_KEY",
            "bws://be8e0ad8-d545-4017-a55a-b02f014d4158",
        ] {
            assert!(fits(r, "username").is_err(), "{r}");
        }
        assert!(fits("op://Dev/GitHub/one-time password?attribute=otp", "otp").is_ok());
        assert!(fits("bw://GitHub/totp", "otp").is_ok());
        for r in [
            "op://Dev/GitHub/password",
            "op://Dev/GitHub/one-time password",
            "op://Dev/GitHub/password?attribute=type",
            "bw://GitHub/totp?x",
            // A field of the user's own with that name may hold the code's seed.
            "bw://GitHub/TOTP",
            "infisical://p1/dev/OTP",
        ] {
            assert!(fits(r, "otp").is_err(), "{r}");
        }
        assert!(fits("op://Dev/GitHub/password", "note").is_err());
    }

    #[test]
    fn a_reference_names_one_secret_never_all_under_a_part() {
        for bad in ["op://Dev/Stripe/*", "bw://GitHub/*", "op://*/Stripe/key"] {
            assert!(Reference::parse(bad).is_err(), "{bad}");
        }
        assert!(Reference::parse("op://Dev/5* stay/password").is_ok());
    }
}
