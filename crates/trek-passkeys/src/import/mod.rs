//! Reading other password managers' exports: passwords from every one that writes them to a
//! file, and passkeys from the one that writes their private keys to a file at all (Bitwarden).
//!
//! | Source | File | Passwords | Passkeys |
//! |---|---|---|---|
//! | Apple Passwords | CSV (`Title,URL,Username,Password,Notes,OTPAuth`) | yes | no: Apple moves them only app to app (CXP) |
//! | 1Password | 1PUX (a zip) or CSV | yes | no: 1Password moves them only app to app, from its phone apps |
//! | Bitwarden | JSON, plain or password-protected; CSV | yes | yes, from the JSON (`fido2Credentials`) |
//! | Microsoft Authenticator | its passwords live in Edge now: Edge's CSV | yes | no |
//! | Chrome, Edge, Brave, Firefox | CSV | yes | no |
//!
//! Every file is the user's to choose and anyone's to have written, so it is read as hostile:
//! a size limit before anything is read ([`MAX_FILE`]), limits on records, fields and
//! (for the zip) entries and their unpacked size, no recursion on what the file says, and the
//! KDF's cost checked against Bitwarden's own bounds before any key is derived. Errors say what
//! was wrong and where, never what a field held: a password must not end up in a log or on
//! screen because the file around it was malformed. Every secret read is wiped from memory
//! when it's dropped.

pub mod bitwarden;
pub mod csv;
mod csv_sources;
mod onepux;

use crate::rp::Origin;
use zeroize::{Zeroize as _, Zeroizing};

/// The largest file read, in bytes. A vault of 20,000 logins exported as JSON is ~15 MB.
pub const MAX_FILE: u64 = 64 * 1024 * 1024;
/// The most entries (passwords and passkeys together) one import takes.
pub const MAX_ENTRIES: usize = 50_000;
/// The longest password, user name or address kept, in bytes.
pub const MAX_VALUE: usize = 4096;
/// The longest note kept, in bytes (a longer one is cut at a character boundary).
pub const MAX_NOTE: usize = 16 * 1024;

/// Which manager wrote the file, as far as its shape says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    ApplePasswords,
    Bitwarden,
    OnePassword,
    /// Chrome, Edge (where Microsoft Authenticator's passwords went), Brave and other
    /// Chromium browsers: `name,url,username,password,note`.
    Chromium,
    Firefox,
    /// A CSV with a URL, a user name and a password column whose header is no one's in
    /// particular.
    Csv,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::ApplePasswords => "Apple Passwords",
            Source::Bitwarden => "Bitwarden",
            Source::OnePassword => "1Password",
            Source::Chromium => "Chrome or Edge",
            Source::Firefox => "Firefox",
            Source::Csv => "a CSV file",
        }
    }
}

/// A password read from a file.
#[derive(Clone)]
pub struct Password {
    /// The site's origin (`https://example.com`): where it may be filled.
    pub origin: String,
    pub username: String,
    pub password: Zeroizing<String>,
    pub title: String,
    pub note: Zeroizing<String>,
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Password")
            .field("origin", &self.origin)
            .field("username", &self.username)
            .field("password", &"<hidden>")
            .finish_non_exhaustive()
    }
}

/// A passkey read from a file: its private key with what a site knows it by.
#[derive(Clone)]
pub struct Passkey {
    pub credential_id: Vec<u8>,
    pub rp_id: String,
    pub rp_name: String,
    pub user_handle: Vec<u8>,
    pub user_name: String,
    pub user_display_name: String,
    /// The P-256 private key as a PKCS#8 document (with its public key: `keys::SoftKey`
    /// checks it reads before anything is kept).
    pub pkcs8: Zeroizing<Vec<u8>>,
    /// The signature counter the passkey had reached (0 for most: synced passkeys keep none).
    pub counter: u32,
    /// Seconds since 1970, when the file says.
    pub created: Option<u64>,
}

impl std::fmt::Debug for Passkey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Passkey")
            .field("rp_id", &self.rp_id)
            .field("user_name", &self.user_name)
            .field("pkcs8", &"<hidden>")
            .finish_non_exhaustive()
    }
}

/// Why an entry of the file wasn't taken: counted, and said in a sentence, never with its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Skip {
    /// No address, or one that isn't a web page's (an app's id, `chrome://`, a file).
    NotAWebsite,
    /// A login with no password (one that only holds a one-time code, or an empty one).
    NoPassword,
    /// Not a login at all: a note, a card, an identity (1Password, Bitwarden).
    NotALogin,
    /// In the source's archive or trash.
    Archived,
    /// A field longer than Trek keeps.
    TooLong,
    /// A passkey whose key isn't a P-256 one Trek can sign with, or whose site isn't one.
    UnusablePasskey,
    /// More than [`MAX_ENTRIES`].
    OverLimit,
}

impl Skip {
    pub fn words(self, n: usize) -> String {
        let s = |one: &str, many: &str| {
            if n == 1 {
                one.to_string()
            } else {
                many.to_string()
            }
        };
        match self {
            Skip::NotAWebsite => format!("{n} {} no website address", s("had", "had")),
            Skip::NoPassword => format!("{n} {} no password", s("had", "had")),
            Skip::NotALogin => format!("{n} {} not a login", s("was", "were")),
            Skip::Archived => format!("{n} {} archived", s("was", "were")),
            Skip::TooLong => format!("{n} {} too long a field", s("had", "had")),
            Skip::UnusablePasskey => format!(
                "{n} {} a key Trek can't use",
                s("passkey had", "passkeys had")
            ),
            Skip::OverLimit => format!("{n} {} past the limit of {MAX_ENTRIES}", s("was", "were")),
        }
    }
}

/// What a file held.
#[derive(Debug, Default)]
pub struct Imported {
    pub source: Option<Source>,
    pub passwords: Vec<Password>,
    pub passkeys: Vec<Passkey>,
    pub skipped: std::collections::BTreeMap<Skip, usize>,
}

impl Imported {
    fn skip(&mut self, why: Skip) {
        *self.skipped.entry(why).or_default() += 1;
    }

    fn full(&self) -> bool {
        self.passwords.len() + self.passkeys.len() >= MAX_ENTRIES
    }

    /// Take `password` if there's room and it fits Trek's limits.
    fn take_password(
        &mut self,
        url: &str,
        username: &str,
        password: &str,
        title: &str,
        note: &str,
    ) {
        if password.is_empty() {
            return self.skip(Skip::NoPassword);
        }
        let Some(origin) = web_origin(url) else {
            return self.skip(Skip::NotAWebsite);
        };
        if [url, username, password, title]
            .iter()
            .any(|v| v.len() > MAX_VALUE)
        {
            return self.skip(Skip::TooLong);
        }
        if self.full() {
            return self.skip(Skip::OverLimit);
        }
        self.passwords.push(Password {
            origin,
            username: one_line(username),
            password: Zeroizing::new(password.to_string()),
            title: one_line(title),
            note: Zeroizing::new(clip(note, MAX_NOTE).to_string()),
        });
    }
}

/// Why a file couldn't be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    TooLarge,
    /// Bitwarden's password-protected export: ask for its password and read it again.
    NeedsPassword,
    WrongPassword,
    /// Bitwarden's "account restricted" export, encrypted with the account's own key, which
    /// only Bitwarden signed in to that account can read.
    AccountRestricted,
    /// Not a format Trek knows, or not one of a password manager's exports.
    Unrecognized,
    /// The right kind of file, broken: what and where, never a value.
    Malformed(String),
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::TooLarge => write!(
                f,
                "The file is larger than {} MB, more than any password export.",
                MAX_FILE / 1024 / 1024
            ),
            ImportError::NeedsPassword => write!(f, "This export is protected by a password."),
            ImportError::WrongPassword => {
                write!(f, "That isn't the password this export was protected with.")
            }
            ImportError::AccountRestricted => write!(
                f,
                "This Bitwarden export is locked to the Bitwarden account (\"Account restricted\"). Export again in Bitwarden as \"Password protected\" or unencrypted JSON."
            ),
            ImportError::Unrecognized => write!(
                f,
                "Trek doesn't recognise this file. It reads CSV exports (Apple Passwords, Chrome, Edge, Firefox, 1Password, Bitwarden), 1Password's .1pux and Bitwarden's .json."
            ),
            ImportError::Malformed(what) => write!(f, "The file can't be read: {what}."),
        }
    }
}

/// Read an export file's bytes. `password` is for Bitwarden's password-protected export (asked
/// for after [`ImportError::NeedsPassword`]). Slow for that export (its KDF): never on the main
/// thread.
pub fn read(bytes: &[u8], password: Option<&str>) -> Result<Imported, ImportError> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(ImportError::TooLarge);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return onepux::read(bytes);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::Unrecognized)?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if text.trim_start().starts_with('{') {
        return bitwarden::read(text, password);
    }
    csv_sources::read(text.as_bytes())
}

/// The origin to keep a password under, from the address a manager saved: `https://` and
/// `http://` pages only (an address with no scheme is taken as `https://`, as managers write
/// `example.com`), lower case, with no path. `None` for an app's id (`androidapp://`), a
/// browser's own page, a file, or anything that doesn't parse as an address.
pub fn web_origin(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let with_scheme = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    let origin = Origin::parse(&with_scheme)?;
    if !matches!(origin.scheme.as_str(), "https" | "http") {
        return None;
    }
    let host_ok = !origin.host.is_empty()
        && origin.host.len() <= 253
        && origin
            .host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'));
    host_ok.then(|| origin.serialize())
}

/// A name as one line: control characters and runs of white space become one space, and
/// what draws nothing but can reorder or hide text (bidirectional overrides, zero-width
/// characters) goes.
pub fn one_line(text: &str) -> String {
    let visible: String = clip(text, MAX_VALUE)
        .chars()
        .filter(
            |c| !matches!(*c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF),
        )
        .collect();
    visible
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` cut to at most `max` bytes, at a character boundary.
fn clip(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Bytes wiped when dropped, for a file's contents once read.
pub fn wipe(mut bytes: Vec<u8>) {
    bytes.zeroize();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn origins_are_web_pages_only() {
        assert_eq!(
            web_origin("https://Example.com/login?x=1").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            web_origin("example.com").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            web_origin("http://192.168.1.1:8080/").as_deref(),
            Some("http://192.168.1.1:8080")
        );
        assert_eq!(
            web_origin("https://example.com:443/").as_deref(),
            Some("https://example.com")
        );
        for bad in [
            "",
            "androidapp://com.example",
            "chrome://settings",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "https://exa mple.com",
            "https://example.com\n.evil",
            "https://ex%41mple.com",
            "https://example.com:99999",
        ] {
            assert_eq!(web_origin(bad), None, "{bad}");
        }
    }

    #[test]
    fn unknown_and_oversized_files_are_refused_before_parsing() {
        assert_eq!(
            read(b"\x00\x01\x02", None).unwrap_err(),
            ImportError::Unrecognized
        );
        assert_eq!(
            read(b"just,some,text\n1,2,3", None).unwrap_err(),
            ImportError::Unrecognized
        );
        // (a file over MAX_FILE is refused by its length alone: checked without allocating it
        // in `the_size_limit_is_checked_first` in the app, which reads the file's length first)
    }

    #[test]
    fn a_password_never_appears_in_debug_output() {
        let p = Password {
            origin: "https://example.com".into(),
            username: "alice".into(),
            password: Zeroizing::new(fake_secret("pw")),
            title: String::new(),
            note: Zeroizing::new(String::new()),
        };
        assert!(!format!("{p:?}").contains(p.password.as_str()));
    }

    /// A value made at run time, so no test holds anything shaped like a real secret.
    pub fn fake_secret(tag: &str) -> String {
        let mut bytes = [0u8; 9];
        getrandom::fill(&mut bytes).unwrap();
        format!("{tag}-{}", crate::wire::b64(&bytes))
    }
}
