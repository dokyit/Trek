//! The passwords Trek's Browser keeps: one file in the data folder,
//! `passwords/passwords.vault`, sealed with AES-256-GCM under a key that lives in the system's
//! secret store (the login Keychain on a Mac, Credential Manager on Windows, the Secret Service
//! on Linux; `trek_core::keychain`), never beside the file. A copy of the data folder (a backup,
//! a stolen disk image without the keychain, a sync folder) is ciphertext; another program of
//! the user's can't read the key without macOS asking them first, because the Keychain item
//! trusts Trek's own code signature only.
//!
//! What may fill where ([`fills`]), the rule every offer in the Browser goes through:
//!
//! - **Exact origin**: a password saved for `https://example.com` fills on
//!   `https://example.com` (scheme, host and port all equal).
//! - **Same site, https only**: one saved for `https://example.com` is also offered on
//!   `https://login.example.com`, and the other way round, because both are the site
//!   `example.com` (the registrable domain, "eTLD+1", by the Public Suffix List compiled into
//!   Trek). Never across a public suffix: `alice.github.io` and `bob.github.io` are different
//!   sites, as are `a.co.uk` and `b.co.uk`. Never with a port other than 443 on either side.
//!   Such an offer names the origin the password was saved for, so the user sees it is a
//!   neighbour's.
//! - **Never** from https to http (a password saved on a secure page doesn't go to an
//!   insecure one of the same name), never for an IP address or `localhost` except on its
//!   exact origin, and never into a frame: the Browser fills the top page only.

use crate::import;
use crate::rp::{Origin, site};
use crate::wire::{b64, unb64};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zeroize::{Zeroize as _, Zeroizing};

/// The secret store's name for the vault's key.
pub const KEY_ACCOUNT: &str = trek_core::keychain::BROWSER_PASSWORDS_KEY;
/// Bound into every seal: the file is Trek's password list, version 1.
const AAD: &[u8] = b"trek-passwords-1";

/// One saved password.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Login {
    pub id: String,
    /// Where it fills: `https://example.com` (`import::web_origin`'s form).
    pub origin: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub note: String,
    /// Seconds since 1970.
    pub created: u64,
    pub updated: u64,
    #[serde(default)]
    pub last_used: Option<u64>,
    /// Where it came from: "Saved in Trek", or the manager it was imported from.
    #[serde(default)]
    pub source: String,
}

impl Drop for Login {
    fn drop(&mut self) {
        self.password.zeroize();
        self.note.zeroize();
    }
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login")
            .field("id", &self.id)
            .field("origin", &self.origin)
            .field("username", &self.username)
            .field("password", &"<hidden>")
            .finish_non_exhaustive()
    }
}

/// A saved password without the password: what lists and offers show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub origin: String,
    pub username: String,
    pub title: String,
    pub has_note: bool,
    pub created: u64,
    pub updated: u64,
    pub last_used: Option<u64>,
    pub source: String,
}

impl Entry {
    fn of(l: &Login) -> Entry {
        Entry {
            id: l.id.clone(),
            origin: l.origin.clone(),
            username: l.username.clone(),
            title: l.title.clone(),
            has_note: !l.note.is_empty(),
            created: l.created,
            updated: l.updated,
            last_used: l.last_used,
            source: l.source.clone(),
        }
    }

    /// The site's name as shown: the origin's host (and port), without `https://`.
    pub fn site(&self) -> &str {
        self.origin.strip_prefix("https://").unwrap_or(&self.origin)
    }
}

/// How a saved password's origin stands to a page's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fill {
    Exact,
    SameSite,
}

/// Whether a password saved for `saved` may be offered on a page at `page` (both origins), and
/// how: the rule in this module's documentation.
pub fn fills(saved: &str, page: &str) -> Option<Fill> {
    let (Some(s), Some(p)) = (Origin::parse(saved), Origin::parse(page)) else {
        return None;
    };
    if !matches!(p.scheme.as_str(), "https" | "http") {
        return None;
    }
    if s.serialize() == p.serialize() {
        return Some(Fill::Exact);
    }
    let both_https = s.scheme == "https" && p.scheme == "https";
    let default_ports = s.port.is_none() && p.port.is_none();
    match (site(&s.host), site(&p.host)) {
        (Some(a), Some(b)) if both_https && default_ports && a == b => Some(Fill::SameSite),
        _ => None,
    }
}

/// What saving a password did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Added,
    Updated,
    /// The same password was saved already.
    Unchanged,
}

/// What an import added to the list.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Merged {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
}

#[derive(Default, Serialize, Deserialize)]
struct Plain {
    #[serde(default)]
    logins: Vec<Login>,
}

#[derive(Serialize, Deserialize)]
struct Sealed {
    version: u32,
    nonce: String,
    sealed: String,
}

/// One writer at a time (the Browser's save offer, Settings, an import).
static LOCK: Mutex<()> = Mutex::new(());

/// Trek's password list, at its place in the data folder.
#[derive(Debug, Clone)]
pub struct Vault {
    path: PathBuf,
    key_account: String,
}

impl Default for Vault {
    fn default() -> Self {
        Vault::at(trek_core::paths::data_dir().join("passwords"))
    }
}

/// Why the list can't be read or saved. Never says what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultError {
    /// The file is there and its key isn't in the secret store (deleted, or another user's).
    KeyMissing,
    /// macOS holds the key for another build of Trek: reading it needs the user's yes
    /// (`trek_core::keychain::unlock`).
    KeyLocked,
    /// The file doesn't open with the key: changed, cut short, or sealed with another key.
    Unreadable,
    Io(String),
}

impl std::fmt::Display for VaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VaultError::KeyMissing => write!(
                f,
                "Trek's saved passwords can't be opened: their key is no longer in the system's keychain."
            ),
            VaultError::KeyLocked => write!(
                f,
                "The system's keychain holds the key to Trek's saved passwords for another copy of Trek. Allow access to use them here."
            ),
            VaultError::Unreadable => write!(
                f,
                "Trek's saved passwords can't be opened: the file was changed or cut short."
            ),
            VaultError::Io(e) => write!(f, "Trek's saved passwords can't be saved: {e}"),
        }
    }
}

impl Vault {
    /// The list kept in folder `dir`, its key under the secret store's usual name.
    pub fn at(dir: impl AsRef<Path>) -> Vault {
        Vault {
            path: dir.as_ref().join("passwords.vault"),
            key_account: KEY_ACCOUNT.to_string(),
        }
    }

    /// For tests that run side by side in one process (whose secret store is shared): a key
    /// of the list's own.
    #[cfg(test)]
    fn with_key_name(mut self, name: &str) -> Vault {
        self.key_account = format!("{KEY_ACCOUNT} {name}");
        self
    }

    fn backup(&self) -> PathBuf {
        self.path.with_extension("vault.bak")
    }

    /// The key, if one is saved.
    fn key(&self) -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> {
        use trek_core::keychain::{self, Lookup};
        match keychain::read(&self.key_account) {
            Lookup::Found(text) => {
                let text = Zeroizing::new(text);
                match unb64(&text) {
                    Some(k) if k.len() == 32 => Ok(Some(Zeroizing::new(k))),
                    _ => Err(VaultError::Unreadable),
                }
            }
            Lookup::Missing => Ok(None),
            Lookup::Locked => Err(VaultError::KeyLocked),
        }
    }

    /// The key, made and saved now if there is none and no list either.
    fn key_or_new(&self) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        if let Some(k) = self.key()? {
            return Ok(k);
        }
        if self.path.exists() {
            return Err(VaultError::KeyMissing);
        }
        let mut k = Zeroizing::new(vec![0u8; 32]);
        getrandom::fill(&mut k).map_err(|e| VaultError::Io(e.to_string()))?;
        let text = Zeroizing::new(b64(&k));
        trek_core::keychain::write(&self.key_account, &text).map_err(|e| {
            VaultError::Io(format!("the system's keychain didn't take the key ({e})"))
        })?;
        Ok(k)
    }

    fn open(bytes: &[u8], key: &[u8]) -> Result<Plain, VaultError> {
        let sealed: Sealed = serde_json::from_slice(bytes).map_err(|_| VaultError::Unreadable)?;
        let nonce = unb64(&sealed.nonce).ok_or(VaultError::Unreadable)?;
        let nonce = Nonce::try_assume_unique_for_key(&nonce).map_err(|_| VaultError::Unreadable)?;
        let mut buf = Zeroizing::new(unb64(&sealed.sealed).ok_or(VaultError::Unreadable)?);
        let key = LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, key).map_err(|_| VaultError::Unreadable)?,
        );
        let plain = key
            .open_in_place(nonce, Aad::from(AAD), &mut buf)
            .map_err(|_| VaultError::Unreadable)?;
        serde_json::from_slice(plain).map_err(|_| VaultError::Unreadable)
    }

    /// The list as it stands. A missing file is an empty list; one that can't be opened is an
    /// error, never an empty list that a save would write over it. A file cut short falls back
    /// to the copy from before the last change.
    fn read(&self) -> Result<Plain, VaultError> {
        let main = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Plain::default()),
            Err(e) => return Err(VaultError::Io(e.to_string())),
        };
        let key = self.key()?.ok_or(VaultError::KeyMissing)?;
        match Self::open(&main, &key) {
            Ok(plain) => Ok(plain),
            Err(broken) => match std::fs::read(self.backup()).map(|b| Self::open(&b, &key)) {
                Ok(Ok(plain)) => {
                    tracing::warn!(
                        "passwords: the list didn't open; using the copy from before the last change"
                    );
                    Ok(plain)
                }
                _ => Err(broken),
            },
        }
    }

    fn seal(plain: &Plain, key: &[u8]) -> Result<Vec<u8>, VaultError> {
        let mut buf =
            Zeroizing::new(serde_json::to_vec(plain).map_err(|e| VaultError::Io(e.to_string()))?);
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|e| VaultError::Io(e.to_string()))?;
        let key = LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, key).map_err(|_| VaultError::Unreadable)?,
        );
        key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(AAD),
            &mut *buf,
        )
        .map_err(|_| VaultError::Io("couldn't seal the list".into()))?;
        serde_json::to_vec(&Sealed {
            version: 1,
            nonce: b64(&nonce),
            sealed: b64(&buf),
        })
        .map_err(|e| VaultError::Io(e.to_string()))
    }

    /// Seal `plain` and put it in the list's place: a file of the user's alone, synced, then
    /// moved over the list, whose last readable state is kept as the backup.
    fn write(&self, plain: &Plain) -> Result<(), VaultError> {
        let key = self.key_or_new()?;
        let bytes = Self::seal(plain, &key)?;
        write_atomically(&self.path, &self.backup(), &bytes, |b| {
            Self::open(b, &key).is_ok()
        })
        .map_err(VaultError::Io)
    }

    fn update<T>(&self, change: impl FnOnce(&mut Vec<Login>) -> T) -> Result<T, VaultError> {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut plain = self.read()?;
        let out = change(&mut plain.logins);
        self.write(&plain)?;
        Ok(out)
    }

    /// Every saved password, without the passwords, by site and then account.
    pub fn list(&self) -> Result<Vec<Entry>, VaultError> {
        let mut all: Vec<Entry> = self.read()?.logins.iter().map(Entry::of).collect();
        all.sort_by(|a, b| (a.site(), &a.username).cmp(&(b.site(), &b.username)));
        Ok(all)
    }

    /// The passwords that may be offered on a page at `page_origin`: the exact origin's first,
    /// then the same site's (`fills`), each by when it was last used.
    pub fn for_page(&self, page_origin: &str) -> Result<Vec<(Entry, Fill)>, VaultError> {
        let mut found: Vec<(Entry, Fill)> = self
            .read()?
            .logins
            .iter()
            .filter_map(|l| fills(&l.origin, page_origin).map(|f| (Entry::of(l), f)))
            .collect();
        found.sort_by(|(a, fa), (b, fb)| {
            fa.cmp(fb)
                .then(b.last_used.cmp(&a.last_used))
                .then(a.username.cmp(&b.username))
        });
        Ok(found)
    }

    /// The password of entry `id`, for filling it, showing it or copying it: the caller has
    /// verified the user first.
    pub fn password(&self, id: &str) -> Result<Option<Zeroizing<String>>, VaultError> {
        Ok(self
            .read()?
            .logins
            .iter()
            .find(|l| l.id == id)
            .map(|l| Zeroizing::new(l.password.clone())))
    }

    /// The note of entry `id`.
    pub fn note(&self, id: &str) -> Result<Option<Zeroizing<String>>, VaultError> {
        Ok(self
            .read()?
            .logins
            .iter()
            .find(|l| l.id == id)
            .map(|l| Zeroizing::new(l.note.clone())))
    }

    /// Save `password` for `username` at `origin` (a page's, already an origin): a new entry,
    /// or the password of the one for that account and origin.
    pub fn save(
        &self,
        origin: &str,
        username: &str,
        password: &str,
        now: u64,
    ) -> Result<Saved, VaultError> {
        let origin =
            import::web_origin(origin).ok_or_else(|| VaultError::Io("not a web page".into()))?;
        self.update(|all| {
            if let Some(l) = all
                .iter_mut()
                .find(|l| l.origin == origin && l.username == username)
            {
                if l.password == password {
                    return Saved::Unchanged;
                }
                l.password.zeroize();
                l.password = password.to_string();
                l.updated = now;
                return Saved::Updated;
            }
            all.push(Login {
                id: new_id(),
                origin,
                username: username.to_string(),
                password: password.to_string(),
                title: String::new(),
                note: String::new(),
                created: now,
                updated: now,
                last_used: None,
                source: "Saved in Trek".into(),
            });
            Saved::Added
        })
    }

    /// Whether `password` is what's saved for `username` at exactly `origin`: `None` when
    /// nothing is saved for that account there.
    pub fn same_as_saved(
        &self,
        origin: &str,
        username: &str,
        password: &str,
    ) -> Result<Option<bool>, VaultError> {
        Ok(self
            .read()?
            .logins
            .iter()
            .find(|l| l.origin == origin && l.username == username)
            .map(|l| l.password == password))
    }

    /// Change entry `id`: its address, user name, password and note. `false` if it's gone.
    pub fn edit(
        &self,
        id: &str,
        origin: &str,
        username: &str,
        password: &str,
        note: &str,
        now: u64,
    ) -> Result<bool, VaultError> {
        let origin = import::web_origin(origin)
            .ok_or_else(|| VaultError::Io("that isn't a web address".into()))?;
        let username = import::one_line(username);
        let username = username.as_str();
        self.update(|all| {
            let Some(l) = all.iter_mut().find(|l| l.id == id) else {
                return false;
            };
            l.origin = origin;
            l.username = username.to_string();
            if l.password != password {
                l.password.zeroize();
                l.password = password.to_string();
            }
            l.note.zeroize();
            l.note = note.to_string();
            l.updated = now;
            true
        })
    }

    /// Delete entry `id`. `false` if it was gone already.
    pub fn remove(&self, id: &str) -> Result<bool, VaultError> {
        self.update(|all| {
            let before = all.len();
            all.retain(|l| l.id != id);
            all.len() != before
        })
    }

    /// Entry `id` was just filled into a page.
    pub fn used(&self, id: &str, now: u64) -> Result<(), VaultError> {
        self.update(|all| {
            if let Some(l) = all.iter_mut().find(|l| l.id == id) {
                l.last_used = Some(now);
            }
        })
    }

    /// Add what an import read: a password for an account and origin already saved replaces
    /// the saved one only when it differs (counted as updated).
    pub fn merge(
        &self,
        passwords: &[import::Password],
        source: &str,
        now: u64,
    ) -> Result<Merged, VaultError> {
        self.update(|all| {
            let mut merged = Merged::default();
            for p in passwords {
                match all
                    .iter_mut()
                    .find(|l| l.origin == p.origin && l.username == p.username)
                {
                    Some(l) if l.password == *p.password => merged.unchanged += 1,
                    Some(l) => {
                        l.password.zeroize();
                        l.password = p.password.to_string();
                        l.updated = now;
                        merged.updated += 1;
                    }
                    None => {
                        all.push(Login {
                            id: new_id(),
                            origin: p.origin.clone(),
                            username: p.username.clone(),
                            password: p.password.to_string(),
                            title: p.title.clone(),
                            note: p.note.to_string(),
                            created: now,
                            updated: now,
                            last_used: None,
                            source: source.to_string(),
                        });
                        merged.added += 1;
                    }
                }
            }
            merged
        })
    }

    /// Every saved password as CSV, in the header Chrome, Edge, Apple Passwords, 1Password and
    /// Bitwarden all import: `name,url,username,password,note`. Plain text: the caller has
    /// verified the user and tells them so.
    pub fn export_csv(&self) -> Result<Zeroizing<String>, VaultError> {
        let plain = self.read()?;
        let cells: Vec<[std::borrow::Cow<'_, str>; 5]> = plain
            .logins
            .iter()
            .map(|l| {
                let name = if l.title.is_empty() {
                    l.origin.split("://").nth(1).unwrap_or(&l.origin)
                } else {
                    &l.title
                };
                [
                    inert(name),
                    inert(&l.origin),
                    inert(&l.username),
                    std::borrow::Cow::Borrowed(l.password.as_str()),
                    inert(&l.note),
                ]
            })
            .collect();
        let mut rows: Vec<Vec<&str>> = vec![vec!["name", "url", "username", "password", "note"]];
        rows.extend(cells.iter().map(|r| r.iter().map(|c| c.as_ref()).collect()));
        Ok(import::csv::write(&rows))
    }

    /// Delete the list and its key: "Delete all Trek data", or starting over after the key
    /// was lost.
    pub fn destroy(&self) {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(self.backup());
        let _ = trek_core::keychain::delete(&self.key_account);
    }
}

/// A cell of the export that a spreadsheet would run as a formula (`=HYPERLINK(…)`, `+SUM(…)`,
/// `@cmd(…)`) put as text, with a `'` before it, as spreadsheets themselves write one. Names,
/// addresses, accounts and notes only: a site wrote some of them. A password is never changed.
fn inert(cell: &str) -> std::borrow::Cow<'_, str> {
    let formula = cell.starts_with('=')
        || cell.starts_with(['\t', '\r'])
        || (cell.starts_with(['+', '-', '@']) && cell.contains('('));
    if formula {
        std::borrow::Cow::Owned(format!("'{cell}"))
    } else {
        std::borrow::Cow::Borrowed(cell)
    }
}

/// A new entry's id: 12 random bytes, base64url.
fn new_id() -> String {
    let mut id = [0u8; 12];
    let _ = getrandom::fill(&mut id);
    b64(&id)
}

/// Write `bytes` to `path` so a crash at any point leaves a whole file: to a file of the user's
/// alone beside it, synced, then moved over it; the old one is kept as `backup` first when it
/// is still `whole` (a broken one would replace the good copy a save may be recovering from).
pub(crate) fn write_atomically(
    path: &Path,
    backup: &Path,
    bytes: &[u8],
    whole: impl Fn(&[u8]) -> bool,
) -> Result<(), String> {
    use std::io::Write as _;
    let fail = |e: std::io::Error| e.to_string();
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(fail)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let written = options.open(&tmp).and_then(|mut out| {
        out.write_all(bytes)?;
        out.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail(e));
    }
    if std::fs::read(path).is_ok_and(|b| whole(&b)) {
        let _ = std::fs::copy(path, backup);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail(e));
    }
    if let Ok(folder) = std::fs::File::open(dir) {
        let _ = folder.sync_all();
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::import::tests::fake_secret;

    pub fn temp_vault(name: &str) -> Vault {
        trek_core::paths::isolate(std::env::temp_dir().join("trek-passkeys-tests"));
        let dir = std::env::temp_dir().join(format!(
            "trek-vault-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let v = Vault::at(dir).with_key_name(&format!("{name} {:?}", std::thread::current().id()));
        let _ = trek_core::keychain::delete(&v.key_account);
        v
    }

    #[test]
    fn an_export_holds_no_formula_a_site_wrote() {
        let vault = temp_vault("formula");
        let pw = fake_secret("pw");
        vault
            .save(
                "https://a.example",
                "=HYPERLINK(\"https://x.example/?\"&D2)",
                &pw,
                1,
            )
            .unwrap();
        vault
            .save("https://b.example", "@toby", &format!("={pw}"), 1)
            .unwrap();
        let csv = vault.export_csv().unwrap();
        assert!(csv.contains("\"'=HYPERLINK("), "{}", csv.as_str());
        assert!(csv.contains("\"@toby\""), "a handle stays as it is");
        assert!(
            csv.contains(&format!("\"={pw}\"")),
            "a password is never changed"
        );
        vault.destroy();
    }

    #[test]
    fn what_may_fill_where() {
        use Fill::*;
        let cases = [
            ("https://example.com", "https://example.com", Some(Exact)),
            (
                "https://example.com",
                "https://login.example.com",
                Some(SameSite),
            ),
            (
                "https://login.example.com",
                "https://example.com",
                Some(SameSite),
            ),
            (
                "https://www.example.co.uk",
                "https://example.co.uk",
                Some(SameSite),
            ),
            // Never from https to http, nor across a public suffix, nor with other ports.
            ("https://example.com", "http://example.com", None),
            ("http://example.com", "https://example.com", None),
            ("http://example.com", "http://example.com", Some(Exact)),
            ("http://example.com", "http://www.example.com", None),
            ("https://alice.github.io", "https://bob.github.io", None),
            ("https://a.co.uk", "https://b.co.uk", None),
            ("https://example.com", "https://example.com.evil.net", None),
            ("https://example.com", "https://evilexample.com", None),
            ("https://example.com:8443", "https://example.com", None),
            (
                "https://example.com",
                "https://login.example.com:8443",
                None,
            ),
            ("http://192.168.1.1", "http://192.168.1.1", Some(Exact)),
            ("http://192.168.1.1", "http://192.168.1.2", None),
            ("http://localhost:3000", "http://localhost:3001", None),
            ("https://example.com", "file:///x", None),
            ("https://example.com", "about:blank", None),
        ];
        for (saved, page, want) in cases {
            assert_eq!(fills(saved, page), want, "{saved} on {page}");
        }
    }

    #[test]
    fn passwords_are_sealed_and_survive_a_reload() {
        let v = temp_vault("reload");
        assert_eq!(v.list().unwrap(), vec![]);
        let pw = fake_secret("pw");
        assert_eq!(
            v.save("https://example.com/login", "alice", &pw, 10)
                .unwrap(),
            Saved::Added
        );
        assert_eq!(
            v.save("https://example.com", "alice", &pw, 11).unwrap(),
            Saved::Unchanged
        );
        let pw2 = fake_secret("pw2");
        assert_eq!(
            v.save("https://example.com", "alice", &pw2, 12).unwrap(),
            Saved::Updated
        );
        // The file on disk holds no password, user name or site in the clear.
        let raw = std::fs::read_to_string(&v.path).unwrap();
        for clear in [pw.as_str(), pw2.as_str(), "alice", "example.com"] {
            assert!(!raw.contains(clear), "{clear} in the clear");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&v.path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let list = Vault::at(v.path.parent().unwrap())
            .with_key_name(&v.key_account[KEY_ACCOUNT.len() + 1..])
            .list()
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].username, "alice");
        assert_eq!(v.password(&list[0].id).unwrap().unwrap().as_str(), pw2);
        assert_eq!(
            v.same_as_saved("https://example.com", "alice", &pw2)
                .unwrap(),
            Some(true)
        );
        assert!(v.remove(&list[0].id).unwrap());
        assert!(!v.remove(&list[0].id).unwrap());
    }

    #[test]
    fn a_list_without_its_key_or_changed_is_an_error_never_empty() {
        let v = temp_vault("nokey");
        v.save("https://example.com", "alice", &fake_secret("pw"), 1)
            .unwrap();
        // Changed on disk: the seal fails, and with no backup that's an error.
        let mut sealed: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&v.path).unwrap()).unwrap();
        let mut bytes = unb64(sealed["sealed"].as_str().unwrap()).unwrap();
        bytes[0] ^= 1;
        sealed["sealed"] = serde_json::json!(b64(&bytes));
        std::fs::write(&v.path, sealed.to_string()).unwrap();
        let _ = std::fs::remove_file(v.backup());
        assert_eq!(v.list().unwrap_err(), VaultError::Unreadable);
        assert!(v.save("https://example.com", "bob", "x", 2).is_err());
        // The key gone: an error, and nothing saved over the file.
        let before = std::fs::read(&v.path).unwrap();
        trek_core::keychain::delete(&v.key_account).unwrap();
        assert_eq!(v.list().unwrap_err(), VaultError::KeyMissing);
        assert_eq!(
            v.save("https://example.com", "bob", "x", 3).unwrap_err(),
            VaultError::KeyMissing
        );
        assert_eq!(std::fs::read(&v.path).unwrap(), before);
        v.destroy();
        assert_eq!(v.list().unwrap(), vec![]);
    }

    #[test]
    fn a_list_cut_short_falls_back_to_the_last_one() {
        let v = temp_vault("cut");
        v.save("https://a.example", "u", &fake_secret("pw"), 1)
            .unwrap();
        v.save("https://b.example", "u", &fake_secret("pw"), 2)
            .unwrap();
        let bytes = std::fs::read(&v.path).unwrap();
        std::fs::write(&v.path, &bytes[..bytes.len() / 2]).unwrap();
        assert_eq!(
            v.list().unwrap().len(),
            1,
            "the copy from before the last save"
        );
    }

    #[test]
    fn offers_for_a_page_put_its_own_origin_first() {
        let v = temp_vault("offers");
        v.save("https://login.example.com", "z-first", "a", 1)
            .unwrap();
        v.save("https://example.com", "b", "b", 1).unwrap();
        v.save("https://other.example", "c", "c", 1).unwrap();
        v.save("http://example.com", "d", "d", 1).unwrap();
        let got = v.for_page("https://login.example.com").unwrap();
        let names: Vec<(&str, Fill)> = got.iter().map(|(e, f)| (e.username.as_str(), *f)).collect();
        assert_eq!(names, vec![("z-first", Fill::Exact), ("b", Fill::SameSite)]);
    }

    #[test]
    fn an_import_merges_by_account_and_exports_back() {
        let v = temp_vault("merge");
        let pw = fake_secret("pw");
        v.save("https://example.com", "alice", &pw, 1).unwrap();
        let file = format!(
            "name,url,username,password,note\nEx,https://example.com,alice,{pw},\nEx,https://example.com,bob,{},n\nNew,https://new.example,carol,{},\"multi\nline\"\n",
            fake_secret("b"),
            fake_secret("c"),
        );
        let read = crate::import::read(file.as_bytes(), None).unwrap();
        let merged = v.merge(&read.passwords, "Chrome or Edge", 5).unwrap();
        assert_eq!(
            merged,
            Merged {
                added: 2,
                updated: 0,
                unchanged: 1
            }
        );
        let again = crate::import::read(v.export_csv().unwrap().as_bytes(), None).unwrap();
        assert_eq!(again.passwords.len(), 3);
        let mut a: Vec<_> = read
            .passwords
            .iter()
            .map(|p| (p.username.clone(), p.password.to_string()))
            .collect();
        let mut b: Vec<_> = again
            .passwords
            .iter()
            .map(|p| (p.username.clone(), p.password.to_string()))
            .collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
        let carol = v
            .list()
            .unwrap()
            .into_iter()
            .find(|e| e.username == "carol")
            .unwrap();
        assert_eq!(v.note(&carol.id).unwrap().unwrap().as_str(), "multi\nline");
        assert_eq!(carol.source, "Chrome or Edge");
    }

    #[test]
    fn edits_check_the_address() {
        let v = temp_vault("edit");
        v.save("https://example.com", "alice", "x", 1).unwrap();
        let id = v.list().unwrap()[0].id.clone();
        assert!(
            v.edit(
                &id,
                "https://login.example.com/path",
                "alice2",
                "y",
                "note",
                2
            )
            .unwrap()
        );
        let e = &v.list().unwrap()[0];
        assert_eq!(
            (e.origin.as_str(), e.username.as_str()),
            ("https://login.example.com", "alice2")
        );
        assert!(v.edit(&id, "javascript:alert(1)", "a", "b", "", 3).is_err());
        assert!(
            !v.edit("gone", "https://x.example", "a", "b", "", 3)
                .unwrap()
        );
    }
}
