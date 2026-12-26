//! Trek's secrets (API keys, MCP server tokens, added agents' variables) in the platform's
//! secret store, read without ever asking the user unbidden.
//!
//! On macOS an item saved by another build of Trek (one with a different code signature: an
//! older install, a local build) can't be read without the user's login password; reading it
//! the usual way pops "Trek wants to access key "dev.trek.Trek" in your keychain". So every read
//! here is quiet: user interaction is off for the call, and such an item comes back
//! [`Lookup::Locked`] at once for Settings to show. Only [`unlock`] (an Allow access button,
//! after Trek has said what's coming) lets macOS show its prompt.
//!
//! macOS won't let Trek delete or take over that item either (only its data can be overwritten,
//! which leaves it as unreadable as before), so a value saved while a locked item holds its name
//! goes to the next free slot of that name ([`slot_account`]), created by this Trek and readable
//! by it from then on; reads take the first slot that reads.
//!
//! Trek's releases, beta and stable alike, are signed with its Developer ID, so to the Keychain
//! each is the same app: what one saved, the next reads quietly, update after update. Only a
//! build signed some other way (a local one, or one from before the Developer ID) finds them
//! locked, and asks for nothing until the user allows it.
//!
//! Every secret is kept under [`SERVICE`]: AI providers' API keys, an MCP connection's
//! credentials ([`is_mcp`]: its sign-in, its tokens, the OAuth client it signs in with), agents'
//! and bots' secrets, and the keys that guard the Browser's saved passwords, passkeys and plugin
//! permissions. Builds 0.4.79 to 0.4.82 kept a connection's credentials under [`SHARED_SERVICE`]
//! instead. A release moves what's still there into [`SERVICE`] as it starts ([`move_in_from`]),
//! item by item, each one deleted there only once it reads back here; one that can't move yet
//! stays whole and is read from there until it does. A build signed some other way reads them
//! where they are and moves nothing ([`moves`]). Trek saves nothing new there.
//!
//! What Trek checks its own files and grants by ([`guards`]) is kept apart from all of that on a
//! released macOS build: in the data protection keychain, where macOS lets only a program with
//! Trek's own app identity read, change or delete an item ([`Guarded`]). In the login keychain
//! another program can't read an item, but it can put other data in it or delete it without being
//! asked, so a check kept there holds only against what doesn't try.
//!
//! Windows' Credential Manager and Linux's secret service never prompt: there a read is a read.
//! They have one store each, and nothing to move. An isolated process (tests, the verify app)
//! keeps everything in memory and never reaches the user's store (the verify app may be given
//! services of its own: `test_stores`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

pub mod copy;
pub mod later;
#[cfg(any(test, debug_assertions, feature = "test-support"))]
pub mod watch;

/// What may call the store on the window's thread ([`watch`]), and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stays {
    /// The key plugins' permissions are sealed with, as Trek starts, when a plugin asks for any.
    /// No window is open yet, and what a plugin brings is there when the first one is.
    PluginsAtLaunch,
    /// What only checks do: the shot driver's own commands and demos, and a test's bare workspace.
    /// A check waits for what it asked for, and the store is the isolated process's memory.
    Driver,
}

/// Do `f`, whose calls to the store may stay on the window's thread for the reason `_why` gives.
pub fn stays<T>(_why: Stays, f: impl FnOnce() -> T) -> T {
    #[cfg(any(test, debug_assertions, feature = "test-support"))]
    return watch::staying(f);
    #[cfg(not(any(test, debug_assertions, feature = "test-support")))]
    f()
}

/// Say that the store is about to be called (`watch`); nothing in a release.
fn called(what: &str, account: &str) {
    #[cfg(any(test, debug_assertions, feature = "test-support"))]
    watch::called(what, account);
    #[cfg(not(any(test, debug_assertions, feature = "test-support")))]
    let _ = (what, account);
}

/// The service every Trek secret is saved under.
pub const SERVICE: &str = "dev.trek.Trek";

/// The account for the key the Browser's saved passwords are sealed under (`trek_passkeys::vault`).
/// Here rather than there so a reset can name it on every platform: Windows has no vault yet,
/// and removing an account nothing wrote does nothing.
pub const BROWSER_PASSWORDS_KEY: &str = "browser passwords key";

/// Where builds 0.4.79 to 0.4.82 kept an MCP connection's credentials (macOS). Only read now, for
/// what's there to move into [`SERVICE`].
pub const SHARED_SERVICE: &str = "dev.trek.Trek.shared";

/// The names of an MCP connection's credentials: its sign-in (in parts), its header and
/// environment tokens, and the secret of the OAuth client it signs in with.
pub const MCP_PREFIXES: &[&str] = &["mcp-oauth:", "mcp-header:", "mcp-env:", "oauth-client:"];

/// Whether `account` is one of an MCP connection's credentials ([`MCP_PREFIXES`]), not an AI
/// provider's key or any other secret.
pub fn is_mcp(account: &str) -> bool {
    MCP_PREFIXES.iter().any(|p| account.starts_with(p))
}

/// Whether `account` is something Trek checks its own files, grants or limits by, rather than a
/// secret it uses: the seal over who may approve and what a bot may do (`crate::seal`), the keys
/// saved secret grants and plugin permissions are sealed with, the logs' last hashes, spending and
/// its limits, and the keys Muse signs with. Kept where no other program can write, on a macOS
/// build that can ([`Guarded`]).
pub fn guards(account: &str) -> bool {
    [
        crate::secrets::grants::KEY_ACCOUNT,
        crate::plugins::grant::KEY_ACCOUNT,
    ]
    .contains(&account)
        || ["audit:", "bot-muse:"]
            .iter()
            .any(|p| account.starts_with(p))
        || never_elsewhere(account)
}

/// Of those, the ones no Trek kept anywhere else before: nothing under these names in the login
/// keychain is ever taken for Trek's.
fn never_elsewhere(account: &str) -> bool {
    account.starts_with(crate::seal::PREFIX)
}

/// How many names one secret may take: its own, then `name (2)` … for each locked item in the way.
const SLOTS: usize = 8;

/// What reading a secret found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    Found(String),
    /// Nothing saved under that name.
    Missing,
    /// Saved, but macOS wants the user's permission before Trek may read it (an item another
    /// build of Trek saved). Reading it quietly found that out without asking.
    Locked,
}

impl Lookup {
    pub fn found(self) -> Option<String> {
        match self {
            Lookup::Found(v) => Some(v),
            _ => None,
        }
    }

    pub fn is_locked(&self) -> bool {
        matches!(self, Lookup::Locked)
    }
}

/// Whether a read may let macOS ask the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Never: a locked item reads as locked.
    Quiet,
    /// The user asked (Allow access): macOS may show its password prompt.
    Ask,
}

/// What reading one item found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Value(String),
    Missing,
    Locked,
}

/// The name slot `n` of `account` is saved under: the account itself, then `account (2)`, …
/// (HTTP header and environment variable names have no spaces, so no real account ends so.)
pub fn slot_account(account: &str, n: usize) -> String {
    if n == 0 {
        account.to_string()
    } else {
        format!("{account} ({})", n + 1)
    }
}

/// A secret store, as the decisions below see it.
pub trait Store {
    /// The accounts saved under [`SERVICE`] (their names only: never a prompt); `None` from a
    /// store that can't list (or couldn't), where a secret is only ever its own account.
    fn accounts(&self) -> Option<BTreeSet<String>>;
    fn read(&self, account: &str, access: Access) -> Read;
    /// Save a new item, owned by this app. A store that can't list replaces one that's there.
    fn add(&self, account: &str, value: &str) -> anyhow::Result<()>;
    /// Delete an item; fails for one this app may not delete (another build's).
    fn delete(&self, account: &str) -> anyhow::Result<()>;
    /// Replace an existing item's data, leaving who may read it as it was (macOS allows this
    /// quietly even for another build's item).
    fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()>;
}

/// `account`'s slots that exist, in order.
fn present_slots(store: &dyn Store, account: &str) -> Vec<String> {
    let Some(present) = store.accounts() else {
        return vec![account.to_string()];
    };
    (0..SLOTS)
        .map(|n| slot_account(account, n))
        .filter(|a| present.contains(a))
        .collect()
}

/// Read `account`: the first of its slots that reads. Quiet reads never prompt; `Ask` reads the
/// slots quietly first and asks only for a locked one, and what it gets is saved again in a
/// slot of this app's own, so the next read is quiet.
pub fn read_in(store: &dyn Store, account: &str, access: Access) -> Lookup {
    let slots = present_slots(store, account);
    let mut locked = vec![];
    for a in &slots {
        match store.read(a, Access::Quiet) {
            // Empty: a slot `clear_slots` couldn't delete, so it emptied it.
            Read::Value(v) if v.is_empty() => {}
            Read::Value(v) => return Lookup::Found(v),
            Read::Locked => locked.push(a.clone()),
            Read::Missing => {}
        }
    }
    if locked.is_empty() {
        return Lookup::Missing;
    }
    if access == Access::Quiet {
        return Lookup::Locked;
    }
    for a in &locked {
        if let Read::Value(v) = store.read(a, Access::Ask)
            && !v.is_empty()
        {
            // Copied into a slot of its own: allowed once, it isn't asked for again.
            if let Err(e) = write_in(store, account, &v) {
                tracing::warn!("couldn't save {account} again after it was unlocked: {e:#}");
            }
            return Lookup::Found(v);
        }
    }
    Lookup::Locked
}

/// Save `value` as `account`. What was saved before stays until the new value is in: a slot that
/// reads quietly has its data replaced in one step, else the value is added in the first free
/// slot (the account's own name unless a locked item holds it). So a save that fails (no file
/// can be opened just then, say) loses nothing. Only then do the other slots go (one this app
/// may not delete gets `value` as its data, so it can't hold on to an old key should it ever be
/// allowed).
pub fn write_in(store: &dyn Store, account: &str, value: &str) -> anyhow::Result<()> {
    let Some(present) = store.accounts() else {
        // Nothing to step around: `add` replaces the account's own item in place.
        return store.add(account, value);
    };
    let (taken, free): (Vec<String>, Vec<String>) = (0..SLOTS)
        .map(|n| slot_account(account, n))
        .partition(|a| present.contains(a));
    let reads =
        |a: &&String| matches!(store.read(a, Access::Quiet), Read::Value(v) if !v.is_empty());
    let target = if let Some(own) = taken.iter().find(reads) {
        store.overwrite(own, value)?;
        own.clone()
    } else if let Some(free) = free.into_iter().next() {
        store.add(&free, value)?;
        free
    } else {
        // Every slot is taken and none reads: nothing here is Trek's to lose.
        let freed = clear_slots(store, account, value).into_iter().next();
        let target = freed.ok_or_else(|| {
            anyhow::anyhow!(
                "{SLOTS} locked items named {account} are in the way: remove them in Keychain Access"
            )
        })?;
        return store.add(&target, value);
    };
    for other in taken.iter().filter(|a| **a != target) {
        if store.delete(other).is_err() {
            let _ = store.overwrite(other, value);
        }
    }
    Ok(())
}

/// Delete `account`'s slots that can be deleted, emptying those that can't. A locked one stays
/// (only Keychain Access can remove it) and the account then reads as locked, not missing.
pub fn delete_in(store: &dyn Store, account: &str) {
    clear_slots(store, account, "");
}

/// Delete what can be deleted of `account`'s slots and set the rest's data to `value`; the
/// free slots after that, in order.
fn clear_slots(store: &dyn Store, account: &str, value: &str) -> Vec<String> {
    let Some(mut present) = store.accounts() else {
        // Nothing to step around: the account's own item is replaced in place.
        let _ = store.delete(account);
        return vec![account.to_string()];
    };
    for n in 0..SLOTS {
        let a = slot_account(account, n);
        if !present.contains(&a) {
            continue;
        }
        if store.delete(&a).is_ok() {
            present.remove(&a);
        } else {
            let _ = store.overwrite(&a, value);
        }
    }
    (0..SLOTS)
        .map(|n| slot_account(account, n))
        .filter(|a| !present.contains(a))
        .collect()
}

// ---------- what builds 0.4.79 to 0.4.82 kept apart, moved into the build's own ----------

/// What [`move_in_from`] did, and what's known since of what's still in the older store.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Moved {
    /// Items now kept in the build's own store, and gone from the older one.
    pub moved: usize,
    /// Names still in the older store: read from there until a later try moves them.
    pub left: BTreeSet<String>,
    /// Whether the older store said what it holds. Until it does, nothing is read from there,
    /// and what's there stays whole for a later try.
    pub listed: bool,
}

impl Moved {
    /// Whether `account`, a connection's, is still in the older store, as far as it said.
    pub fn holds(&self, account: &str) -> bool {
        is_mcp(account) && self.left.contains(account)
    }

    /// Whether `account`, a connection's, may be in the older store unseen: it couldn't say what
    /// it holds.
    pub fn unseen(&self, account: &str) -> bool {
        is_mcp(account) && !self.listed
    }

    /// `account` isn't to be looked for in the older store again this run.
    pub fn settle(&mut self, account: &str) {
        self.left.remove(account);
    }
}

/// What `old` holds of a connection's credentials ([`is_mcp`]), all of it left where it is: what
/// a build that doesn't move them ([`moves`]) reads from there.
pub fn left_in(old: &dyn Store) -> Moved {
    match old.accounts() {
        Some(names) => Moved {
            left: names.into_iter().filter(|a| is_mcp(a)).collect(),
            listed: true,
            ..Moved::default()
        },
        None => Moved::default(),
    }
}

/// Move a connection's credentials ([`is_mcp`]) from `old` into `own`, item by item: each value
/// is saved in `own` and read back, and only then deleted from `old` ([`settle`]). Anything that
/// fails leaves the item in `old` as it was, for the next try. Nothing else there is touched.
pub fn move_in_from(old: &dyn Store, own: &dyn Store) -> Moved {
    let mut done = left_in(old);
    for account in std::mem::take(&mut done.left) {
        let settled = match old.read(&account, Access::Quiet) {
            Read::Value(v) => settle(old, own, &account, &v).ok(),
            // Listed and not read (the tool failed, or the item isn't Trek's): it stays.
            Read::Missing | Read::Locked => None,
        };
        match settled {
            Some(Settled {
                out_of_old: true,
                holds,
            }) => done.moved += usize::from(holds.is_some()),
            _ => {
                done.left.insert(account);
            }
        }
    }
    done
}

/// Read `account` from `own`, or, when `own` has none, from `old`, where the caller knows it may
/// still be ([`Moved::holds`]): moved into `own` on the way if this build `moves` them. The `bool`
/// says it's settled, not to be looked for in `old` again this run. `Ask` lets macOS ask only for
/// an item of `own` that's locked.
pub fn read_moving(
    own: &dyn Store,
    old: &dyn Store,
    moves: bool,
    account: &str,
    access: Access,
) -> (Lookup, bool) {
    let found = read_in(own, account, Access::Quiet);
    if let Lookup::Found(_) = found {
        return (found, false);
    }
    let mut settled = false;
    if is_mcp(account) {
        match old.read(account, Access::Quiet) {
            Read::Missing => settled = true,
            Read::Locked => {}
            // Removed since, by this build: it stays removed.
            Read::Value(_) if !moves && removed_in(own, account) => {}
            Read::Value(value) if !moves => {
                if !value.is_empty() {
                    return (Lookup::Found(value), false);
                }
            }
            Read::Value(value) => match settle(old, own, account, &value) {
                Ok(done) => {
                    settled = done.out_of_old;
                    if let Some(kept) = done.holds {
                        return (Lookup::Found(kept), settled);
                    }
                }
                Err(_) if value.is_empty() => {}
                Err(_) => {
                    tracing::warn!("keychain: one item is still read from the older store");
                    return (Lookup::Found(value), false);
                }
            },
        }
    }
    let found = match (found, access) {
        (Lookup::Locked, Access::Ask) => read_in(own, account, Access::Ask),
        (found, _) => found,
    };
    (found, settled)
}

/// Remove `account` from `own` and from `old`. When `old`'s copy can't go yet, `own` marks it
/// removed ([`removed_in`]), so it reads as removed and isn't moved back in; a later try takes it
/// out. Whether it's gone from `old`.
pub fn remove_from(own: &dyn Store, old: &dyn Store, account: &str) -> bool {
    delete_in(own, account);
    if old.delete(account).is_ok() {
        return true;
    }
    tracing::warn!("keychain: an item couldn't be taken out of the older store yet");
    mark_removed(own, account);
    false
}

/// Mark `account` removed in `own` ([`removed_in`]): it reads as removed and isn't moved back in
/// from the older store, and the move that takes the older copy out takes the mark too.
pub fn mark_removed(own: &dyn Store, account: &str) {
    if write_in(own, account, "").is_err() {
        tracing::warn!("keychain: an item couldn't be marked removed");
    }
}

/// What `own` holds of `account` once its value in `old` is settled ([`settle`]), and whether
/// it's gone from `old`.
#[derive(Debug, PartialEq, Eq)]
struct Settled {
    holds: Option<String>,
    out_of_old: bool,
}

/// `value`, read from `old` as `account`, kept in `own`, then deleted from `old`. A value `own`
/// has had saved since is newer, and the one kept; one removed from `own` since stays removed,
/// and its mark goes with the older copy. Fails, keeping nothing in `own`, when the value
/// doesn't read back.
fn settle(old: &dyn Store, own: &dyn Store, account: &str, value: &str) -> anyhow::Result<Settled> {
    let removed = removed_in(own, account);
    let holds = match read_in(own, account, Access::Quiet) {
        Lookup::Found(newer) => Some(newer),
        _ if removed || value.is_empty() => None,
        _ => {
            write_in(own, account, value)?;
            if read_in(own, account, Access::Quiet) != Lookup::Found(value.to_string()) {
                // Nothing of it stays here to be taken for a newer value next time.
                delete_in(own, account);
                anyhow::bail!("it didn't read back");
            }
            Some(value.to_string())
        }
    };
    let out_of_old = old.delete(account).is_ok();
    if out_of_old && removed && holds.is_none() {
        unmark(own, account);
    }
    Ok(Settled { holds, out_of_old })
}

/// Whether `own` marks `account` removed: a slot of it it can read is empty ([`remove_from`]).
fn removed_in(own: &dyn Store, account: &str) -> bool {
    present_slots(own, account)
        .iter()
        .any(|a| own.read(a, Access::Quiet) == Read::Value(String::new()))
}

/// Take away `own`'s mark that `account` was removed.
fn unmark(own: &dyn Store, account: &str) {
    for a in present_slots(own, account) {
        if own.read(&a, Access::Quiet) == Read::Value(String::new()) {
            let _ = own.delete(&a);
        }
    }
}

// ---------- what Trek checks by ----------

/// In the protected store, that what Trek checks by has been moved there, and the names it
/// couldn't move then (locked: another build's), one a line after the first.
const MOVED_ACCOUNT: &str = "moved";

/// What [`guards`], in a store only Trek can write (`protected`), moved there once from the login
/// keychain (`login`). What it's given there is also kept in the login keychain, where a Trek from
/// before this looks, so going back to one finds its logs and grants as they were; but nothing is
/// read from there again once moved, whatever has been put there since.
pub struct Guarded<'a> {
    pub protected: &'a dyn Store,
    pub login: &'a dyn Store,
    /// What couldn't be moved the first time ([`MOVED_ACCOUNT`]).
    locked: BTreeSet<String>,
}

/// What a [`Guarded`] store's protected keychain says when this build may not use it at all.
#[derive(Debug)]
pub struct NotEntitled;

impl std::fmt::Display for NotEntitled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("this build has no protected keychain")
    }
}

impl std::error::Error for NotEntitled {}

/// Why there's no [`Guarded`] store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoGuard {
    /// This build has no protected keychain: it isn't signed with Trek's app identity.
    Unsigned,
    /// It has, and it can't be used just now (nobody has unlocked this Mac since it started).
    NotNow,
}

impl NoGuard {
    fn why(e: &anyhow::Error) -> NoGuard {
        match e.is::<NotEntitled>() {
            true => NoGuard::Unsigned,
            false => NoGuard::NotNow,
        }
    }
}

impl<'a> Guarded<'a> {
    /// The store, with what Trek checks by moved over if it never was.
    pub fn open(protected: &'a dyn Store, login: &'a dyn Store) -> Result<Self, NoGuard> {
        match protected.read(MOVED_ACCOUNT, Access::Quiet) {
            Read::Value(v) => Ok(Guarded {
                protected,
                login,
                locked: v.lines().skip(1).map(str::to_string).collect(),
            }),
            Read::Locked => Err(NoGuard::NotNow),
            Read::Missing => {
                let mut locked = BTreeSet::new();
                // Not listed isn't empty: what's there is moved another time.
                for account in login.accounts().ok_or(NoGuard::NotNow)? {
                    if !guards(&account) || never_elsewhere(&account) {
                        continue;
                    }
                    match read_in(login, &account, Access::Quiet) {
                        Lookup::Found(v) => {
                            protected.add(&account, &v).map_err(|e| NoGuard::why(&e))?;
                        }
                        Lookup::Locked => {
                            locked.insert(account);
                        }
                        Lookup::Missing => {}
                    }
                }
                let mut said = String::from("1");
                for a in &locked {
                    said.push('\n');
                    said.push_str(a);
                }
                protected
                    .add(MOVED_ACCOUNT, &said)
                    .map_err(|e| NoGuard::why(&e))?;
                Ok(Guarded {
                    protected,
                    login,
                    locked,
                })
            }
        }
    }

    /// Whether `account` was there and unreadable when the rest moved: the login keychain's is
    /// still asked for, and the owner may allow it.
    fn left(&self, account: &str) -> bool {
        self.locked.contains(account) && !never_elsewhere(account)
    }
}

impl Store for Guarded<'_> {
    /// None: each name has one item here, never a slot beside a locked one.
    fn accounts(&self) -> Option<BTreeSet<String>> {
        None
    }

    fn read(&self, account: &str, access: Access) -> Read {
        match self.protected.read(account, Access::Quiet) {
            Read::Missing if self.left(account) => match read_in(self.login, account, access) {
                Lookup::Found(v) => {
                    if let Err(e) = self.protected.add(account, &v) {
                        tracing::warn!("couldn't move {account}: {e:#}");
                    }
                    Read::Value(v)
                }
                Lookup::Locked => Read::Locked,
                Lookup::Missing => Read::Missing,
            },
            read => read,
        }
    }

    fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
        self.protected.add(account, value)?;
        if !never_elsewhere(account) {
            let _ = write_in(self.login, account, value);
        }
        Ok(())
    }

    fn delete(&self, account: &str) -> anyhow::Result<()> {
        if !never_elsewhere(account) {
            delete_in(self.login, account);
        }
        self.protected.delete(account)
    }

    fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
        self.add(account, value)
    }
}

/// Save `value` as `account` over what's there, in one step where the store has one: unlike
/// [`write_in`], there's no moment at which nothing is saved, which would read as someone having
/// deleted it should Trek be cut off just then.
pub fn replace_in(store: &dyn Store, account: &str, value: &str) -> anyhow::Result<()> {
    if store.accounts().is_none() {
        return store.add(account, value);
    }
    match store.read(account, Access::Quiet) {
        Read::Value(_) => store.overwrite(account, value),
        _ => write_in(store, account, value),
    }
}

// ---------- the process's store ----------

/// How the last call to the store left an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Saved,
    Missing,
    Locked,
}

/// Each account's, for what's on screen to say so without calling the store again.
static SEEN: Mutex<BTreeMap<String, Seen>> = Mutex::new(BTreeMap::new());

fn seen_map() -> MutexGuard<'static, BTreeMap<String, Seen>> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How the last call to the store left `account`; `None` before the first.
pub fn seen(account: &str) -> Option<Seen> {
    seen_map().get(account).copied()
}

fn noted(account: &str, found: Lookup) -> Lookup {
    let seen = match &found {
        Lookup::Found(_) => Seen::Saved,
        Lookup::Missing => Seen::Missing,
        Lookup::Locked => Seen::Locked,
    };
    seen_map().insert(account.to_string(), seen);
    found
}

/// The store `account` lives in. A connection's credentials wait for what an older build kept
/// apart to have moved into the build's own first ([`move_in`]).
fn with_store<T>(account: &str, f: impl FnOnce(&dyn Store) -> T) -> T {
    #[cfg(target_os = "macos")]
    if guards(account) && !crate::paths::isolated() {
        return match guarded() {
            Ok(store) => f(&store),
            Err(NoGuard::Unsigned) => f(own_store()),
            Err(NoGuard::NotNow) => f(&NotNow),
        };
    }
    if !is_mcp(account) {
        return f(own_store());
    }
    move_in();
    let _moving = MOVING.read().unwrap_or_else(PoisonError::into_inner);
    f(own_store())
}

/// Held to read while a connection's credential is saved, read quietly or removed, and to write
/// while what an older build kept apart moves in ([`move_in`]): a move never finds one missing,
/// then saves the older value over one saved in between. A read that may prompt takes none.
static MOVING: RwLock<()> = RwLock::new(());

/// Whether this build moves what's in the older store into its own: a release, beta or stable,
/// signed with Trek's Developer ID (what one saves, the next reads without asking), or an
/// isolated process. Any other build reads those items where they are: what it saved, a release
/// would find locked.
fn moves() -> bool {
    #[cfg(target_os = "macos")]
    return crate::paths::isolated() || platform::released();
    #[cfg(not(target_os = "macos"))]
    crate::paths::isolated()
}

/// The build's own store: the Keychain under [`SERVICE`], or an isolated process's.
fn own_store() -> &'static dyn Store {
    if crate::paths::isolated() {
        #[cfg(all(target_os = "macos", feature = "stand-ins"))]
        if let Some((own, _)) = test_stores() {
            return own;
        }
        return &memory::Memory::OWN;
    }
    static OWN: platform::Platform = platform::Platform(SERVICE);
    &OWN
}

/// Where builds 0.4.79 to 0.4.82 kept a connection's credentials ([`SHARED_SERVICE`]), on macOS
/// and in an isolated process standing for it; nowhere else had one.
fn older_store() -> Option<&'static dyn Store> {
    if crate::paths::isolated() {
        #[cfg(all(target_os = "macos", feature = "stand-ins"))]
        if let Some((_, old)) = test_stores() {
            return Some(old);
        }
        return Some(&memory::Memory::SHARED);
    }
    #[cfg(target_os = "macos")]
    {
        static OLD: platform::Shared = platform::Shared(SHARED_SERVICE);
        Some(&OLD)
    }
    #[cfg(not(target_os = "macos"))]
    None
}

/// The verify app's own services in the login keychain, `dev.trek.Trek.test-<id>` and the same
/// with `.shared`, when it's started with `TREK_TEST_KEYCHAIN=<id>` (letters, digits and dashes):
/// a check of the real Keychain that never comes near Trek's own items. Only in a build with the
/// stand-ins, and only in an isolated process; otherwise it keeps everything in memory.
#[cfg(all(target_os = "macos", feature = "stand-ins"))]
fn test_stores() -> Option<(&'static dyn Store, &'static dyn Store)> {
    static STORES: std::sync::OnceLock<Option<(platform::Platform, platform::Shared)>> =
        std::sync::OnceLock::new();
    if !crate::paths::isolated() {
        return None;
    }
    let (own, old) = STORES
        .get_or_init(|| {
            let id = std::env::var("TREK_TEST_KEYCHAIN").ok()?;
            let fits = !id.is_empty()
                && id.len() <= 40
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            if !fits {
                tracing::warn!("TREK_TEST_KEYCHAIN takes letters, digits and dashes: in memory");
                return None;
            }
            let own: &'static str = format!("{SERVICE}.test-{id}").leak();
            let old: &'static str = format!("{own}.shared").leak();
            let stores = (platform::Platform(own), platform::Shared(old));
            let count = |s: &dyn Store| s.accounts().map_or(-1, |a| a.len() as i64);
            tracing::info!(
                "keychain: the test's own services hold {} items, and {} in the older one",
                count(&stores.0),
                count(&stores.1)
            );
            Some(stores)
        })
        .as_ref()?;
    Some((own, old))
}

/// What's still in the older store after this run's move: read from there, and moved then.
static LEFT: Mutex<Option<Moved>> = Mutex::new(None);

fn left() -> MutexGuard<'static, Option<Moved>> {
    LEFT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `account` may still be in the older store ([`Moved::holds`]).
fn maybe_left(account: &str) -> bool {
    left().as_ref().is_some_and(|m| m.holds(account))
}

/// `account` isn't to be looked for in the older store again this run.
fn settled(account: &str) {
    if let Some(m) = left().as_mut() {
        m.settle(account);
    }
}

/// The older store, while `account` may still be in it.
fn old_for(account: &str) -> Option<&'static dyn Store> {
    older_store().filter(|_| maybe_left(account))
}

/// Whether the older store may hold `account` unseen ([`Moved::unseen`]).
fn unseen(account: &str) -> bool {
    older_store().is_some() && left().as_ref().is_some_and(|m| m.unseen(account))
}

/// Move into the build's own store what an older build kept apart, before a run first uses a
/// connection's credentials: once a run, and every time in an isolated process (tests plant as
/// they go, and memory is cheap). Whoever comes for one meanwhile waits for it, rather than read
/// it on its way. The app starts it as it opens, off the window's thread. A build that doesn't
/// move them ([`moves`]) only notes what's there. When the older store can't say what it holds
/// (the keychain locked, say), it's asked again a minute later at the soonest.
pub fn move_in() {
    // When it was last tried, and whether the older store said what it holds then.
    static TRIED: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);
    let Some(old) = older_store() else {
        return;
    };
    let mut tried = TRIED.lock().unwrap_or_else(PoisonError::into_inner);
    let again = match *tried {
        None => true,
        Some(_) if crate::paths::isolated() => true,
        Some((_, true)) => false,
        Some((at, false)) => at.elapsed() >= std::time::Duration::from_secs(60),
    };
    if !again {
        return;
    }
    let _moving = MOVING.write().unwrap_or_else(PoisonError::into_inner);
    let moves = moves();
    let moved = match moves {
        true => move_in_from(old, own_store()),
        false => left_in(old),
    };
    if moved.moved > 0 || !moved.left.is_empty() || !moved.listed {
        tracing::info!(
            "keychain: moved {} items into Trek's own store, {} still in the older one{}",
            moved.moved,
            moved.left.len(),
            match (moved.listed, moves) {
                (false, _) => " (it couldn't be listed)",
                (true, false) => " (this build reads them there)",
                (true, true) => "",
            }
        );
    }
    *tried = Some((std::time::Instant::now(), moved.listed));
    *left() = Some(moved);
}

/// What Trek checks by, on a build that has the protected keychain: opened once, and looked for
/// again while it can't be read yet.
#[cfg(target_os = "macos")]
fn guarded() -> Result<Guarded<'static>, NoGuard> {
    static LOGIN: platform::Platform = platform::Platform(SERVICE);
    static PROTECTED: platform::Protected = platform::Protected(SERVICE);
    // What was left behind in the login keychain, once that's known.
    static OPEN: Mutex<Option<Result<BTreeSet<String>, NoGuard>>> = Mutex::new(None);
    let with = |locked| Guarded {
        protected: &PROTECTED,
        login: &LOGIN,
        locked,
    };
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = &*open {
        return known.clone().map(with);
    }
    let found = Guarded::open(&PROTECTED, &LOGIN);
    match &found {
        Ok(_) => tracing::info!("seals: in the protected keychain"),
        Err(e) => tracing::info!("seals: no protected keychain ({e:?})"),
    }
    let found = found.map(|g| g.locked);
    if found != Err(NoGuard::NotNow) {
        *open = Some(found.clone());
    }
    found.map(with)
}

/// The protected keychain while it can't be read: everything in it is locked, and nothing is
/// saved elsewhere in its place.
#[cfg(target_os = "macos")]
struct NotNow;

#[cfg(target_os = "macos")]
impl Store for NotNow {
    fn accounts(&self) -> Option<BTreeSet<String>> {
        None
    }
    fn read(&self, _: &str, _: Access) -> Read {
        Read::Locked
    }
    fn add(&self, account: &str, _: &str) -> anyhow::Result<()> {
        anyhow::bail!("{account} can't be saved until this Mac is unlocked")
    }
    fn delete(&self, account: &str) -> anyhow::Result<()> {
        anyhow::bail!("{account} can't be deleted until this Mac is unlocked")
    }
    fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
        self.add(account, value)
    }
}

/// Forget everything kept in the protected keychain, for "Delete all Trek data": `also` names
/// what isn't in the login keychain beside it. The names of those that are still there.
pub fn forget_guards(also: &[String]) -> Vec<String> {
    #[cfg(target_os = "macos")]
    if !crate::paths::isolated() {
        let all = || also.iter().map(String::as_str).chain([MOVED_ACCOUNT]);
        return match guarded() {
            Ok(g) => all()
                .filter(|a| {
                    let _ = g.protected.delete(a);
                    !matches!(g.protected.read(a, Access::Quiet), Read::Missing)
                })
                .map(str::to_string)
                .collect(),
            Err(NoGuard::Unsigned) => vec![],
            Err(NoGuard::NotNow) => all().map(str::to_string).collect(),
        };
    }
    let _ = also;
    vec![]
}

/// Whether what [`guards`] is out of other programs' reach here, to read and to write: only a
/// macOS build signed with Trek's app identity can say so. `None`: it has such a place, which
/// can't be opened just now. Not on the main thread.
pub fn out_of_reach() -> Option<bool> {
    #[cfg(target_os = "macos")]
    if !crate::paths::isolated() {
        return match guarded() {
            Ok(_) => Some(true),
            Err(NoGuard::Unsigned) => Some(false),
            Err(NoGuard::NotNow) => None,
        };
    }
    Some(false)
}

fn read_with(account: &str, access: Access) -> Lookup {
    if access == Access::Ask && is_mcp(account) {
        // A prompt may be up a long while: it reads Trek's own store alone, and holds up no move
        // ([`MOVING`]).
        move_in();
        return read_in(own_store(), account, access);
    }
    with_store(account, |own| {
        // Asking comes after a quiet read (`unlock`), which looked in the older store already;
        // what it couldn't take is no prompt's to settle, and nothing else's meanwhile.
        let Some(old) = old_for(account).filter(|_| access == Access::Quiet) else {
            return read_in(own, account, access);
        };
        let (found, done) = read_moving(own, old, moves(), account, access);
        if done {
            settled(account);
        }
        found
    })
}

/// `f` with `account` to itself in this process. Saving a secret takes more than one step (its
/// old item is deleted, then the new one added; a read may move it between stores), and a read
/// between two of them would find nothing saved: Link's session, saved again after every call,
/// then read as signed out. One turn for each account: a slow one holds up no other secret.
/// Not to be nested.
fn in_turn<T>(account: &str, f: impl FnOnce() -> T) -> T {
    static TURNS: Mutex<BTreeMap<String, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());
    let turn = TURNS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(account.to_string())
        .or_default()
        .clone();
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    f()
}

/// Read `account` without ever prompting.
pub fn read(account: &str) -> Lookup {
    called("read", account);
    in_turn(account, || {
        noted(account, read_with(account, Access::Quiet))
    })
}

/// Whether this computer has somewhere to keep a secret now: a Linux session without a keyring has
/// nowhere. Finds out by a read, which puts up no question; not for the main thread.
pub fn has_place() -> bool {
    #[cfg(target_os = "linux")]
    if !crate::paths::isolated() {
        return platform::answers();
    }
    true
}

/// Whether reading `account` now would have the desktop ask for the keyring's password (Linux, whose
/// keyring is one for every program and may be locked). Not for the main thread.
pub fn would_ask(_account: &str) -> bool {
    #[cfg(target_os = "linux")]
    if !crate::paths::isolated() {
        return platform::shut(_account);
    }
    false
}

/// Whether the keyring new secrets go to is locked (Linux), so that writing one, or reading one,
/// would have the desktop ask for its password. Not for the main thread.
pub fn is_shut() -> bool {
    #[cfg(target_os = "linux")]
    if !crate::paths::isolated() {
        return platform::all_shut();
    }
    false
}

/// Whether saving `account` now would have the desktop ask for the keyring's password (Linux): what
/// Trek saves by itself, with nobody waiting for it, is left for later then. Not for the main thread.
pub fn save_would_ask(account: &str) -> bool {
    #[cfg(test)]
    if memory::shut(account) {
        return true;
    }
    is_shut() || would_ask(account)
}

/// Whether [`read`] truly asks the owner nothing, also when the store is locked. Linux's keyrings
/// may put up their own question for a locked one.
pub fn reads_quietly() -> bool {
    crate::paths::isolated() || cfg!(not(target_os = "linux"))
}

/// Read `account`, letting macOS ask the user for a locked one. Only for a user's explicit
/// action, after Trek has said a prompt is coming; it blocks until they answer, so call it off
/// the main thread.
pub fn unlock(account: &str) -> Lookup {
    called("unlocking", account);
    // Only a locked one needs asking for, and that takes no turn: its prompt, however long it's
    // up, holds up no quiet read of the same secret (the main thread's).
    match read(account) {
        Lookup::Locked => {
            let found = noted(account, read_with(account, Access::Ask));
            copy::follow(account, found.clone());
            found
        }
        found => found,
    }
}

pub fn write(account: &str, value: &str) -> anyhow::Result<()> {
    called("writing", account);
    in_turn(account, || {
        with_store(account, |own| write_in(own, account, value))?;
        saved(account);
        now_holds(account, value);
        Ok(())
    })
}

/// [`write`], never leaving `account` without a value on the way ([`replace_in`]).
pub fn replace(account: &str, value: &str) -> anyhow::Result<()> {
    called("writing", account);
    in_turn(account, || {
        with_store(account, |own| replace_in(own, account, value))?;
        saved(account);
        now_holds(account, value);
        Ok(())
    })
}

/// `account` was just saved in the build's own store: a build that moves them takes its older
/// copy out. One that can't go yet does no harm: the newer value is read first, and kept when the
/// older one moves.
fn saved(account: &str) {
    if let Some(old) = old_for(account).filter(|_| moves())
        && old.delete(account).is_ok()
    {
        settled(account);
    }
}

/// The store took `value` as `account`.
fn now_holds(account: &str, value: &str) {
    // An empty one reads as none (`read_in`).
    let now = match value {
        "" => Lookup::Missing,
        v => Lookup::Found(v.to_string()),
    };
    copy::follow(account, noted(account, now));
}

pub fn delete(account: &str) -> anyhow::Result<()> {
    called("deleting", account);
    in_turn(account, || delete_now(account))
}

fn delete_now(account: &str) -> anyhow::Result<()> {
    with_store(account, |own| match old_for(account) {
        // Out of the older store too, whichever build removes it.
        Some(old) => {
            if remove_from(own, old, account) {
                settled(account);
            }
        }
        // Whether it's there can't be told yet, and asking it now might prompt: marked removed,
        // it isn't moved back in, and the move takes it out once the older store can say.
        None if unseen(account) => mark_removed(own, account),
        None => delete_in(own, account),
    });
    let left = noted(account, read_with(account, Access::Quiet));
    copy::follow(account, left);
    Ok(())
}

/// Every account saved under [`SERVICE`] (their names only, never a prompt): the Keychain lists
/// them, as does an isolated process's memory; `None` where the store can't list (Windows'
/// Credential Manager, Linux's secret service), so a caller names what it knows of instead.
pub fn accounts() -> Option<Vec<String>> {
    called("listing", SERVICE);
    // An MCP connection's name: the build's own store, after what an older build kept apart has
    // moved in. What couldn't move yet is still Trek's, and named too.
    with_store(MCP_PREFIXES[0], |own| {
        let mut all = own.accounts()?;
        all.extend(left().iter().flat_map(|m| m.left.iter().cloned()));
        Some(all.into_iter().collect())
    })
}

/// Whether the last read of `account` found it locked.
pub fn is_locked(account: &str) -> bool {
    seen(account) == Some(Seen::Locked)
}

/// The accounts reads have found locked, for an "Allow access" that unlocks them all.
pub fn locked() -> Vec<String> {
    (seen_map().iter())
        .filter(|(_, seen)| **seen == Seen::Locked)
        .map(|(account, _)| account.clone())
        .collect()
}

/// The in-memory store of an isolated process. `TREK_TEST_LOCKED_KEYS` (comma-separated
/// accounts) starts it with those saved by "another build" for the verify app to show; tests
/// plant them with [`plant_locked`].
mod memory {
    use super::{Access, Read, Store};
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    #[derive(Clone)]
    pub(super) enum Item {
        Ours(String),
        /// Saved by another build: unreadable without asking, never deletable.
        Theirs(String),
    }

    static ITEMS: Mutex<Option<BTreeMap<String, Item>>> = Mutex::new(None);
    /// Accounts nothing can be saved as just now (`refuse_saves`).
    #[cfg(test)]
    pub(super) static REFUSED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

    /// What was asked of an account a test follows (`follow_keyring`).
    #[cfg(test)]
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct Followed {
        /// It's in a locked keyring.
        pub shut: bool,
        /// How often the desktop would have put up its window.
        pub windows: usize,
        pub saves: usize,
    }

    #[cfg(test)]
    pub(super) static FOLLOWED: Mutex<BTreeMap<String, Followed>> = Mutex::new(BTreeMap::new());

    #[cfg(test)]
    pub(super) fn shut(account: &str) -> bool {
        let followed = FOLLOWED.lock().unwrap_or_else(PoisonError::into_inner);
        followed.get(account).is_some_and(|f| f.shut)
    }

    /// Whether a locked keyring keeps `_account` from being read or saved (`save`), counting it.
    fn stopped(_account: &str, _save: bool) -> bool {
        #[cfg(test)]
        if let Some(f) = FOLLOWED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(_account)
        {
            f.windows += usize::from(f.shut);
            f.saves += usize::from(_save);
            return f.shut;
        }
        false
    }

    fn refused(_account: &str) -> anyhow::Result<()> {
        anyhow::ensure!(!stopped(_account, true), "the keyring is locked");
        #[cfg(test)]
        anyhow::ensure!(
            !(REFUSED.lock().unwrap_or_else(PoisonError::into_inner)).contains(_account),
            "Too many open files"
        );
        Ok(())
    }
    /// What stands for the older store (`SHARED_SERVICE`).
    static SHARED: Mutex<Option<BTreeMap<String, Item>>> = Mutex::new(None);

    pub(super) fn items() -> MutexGuard<'static, Option<BTreeMap<String, Item>>> {
        let mut items = ITEMS.lock().unwrap_or_else(PoisonError::into_inner);
        items.get_or_insert_with(|| {
            std::env::var("TREK_TEST_LOCKED_KEYS")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(|a| (a.to_string(), Item::Theirs(format!("{a}-from-before"))))
                .collect()
        });
        items
    }

    fn shared() -> MutexGuard<'static, Option<BTreeMap<String, Item>>> {
        SHARED.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Put `value` in the older store as builds 0.4.79 to 0.4.82 did, past the check that now
    /// refuses anything new there.
    pub(super) fn plant_shared(account: &str, value: &str) {
        shared()
            .get_or_insert_default()
            .insert(account.to_string(), Item::Ours(value.to_string()));
    }

    /// One of the two: the build's own items, or the older store's.
    pub(super) struct Memory {
        shared: bool,
    }

    impl Memory {
        pub(super) const OWN: Memory = Memory { shared: false };
        pub(super) const SHARED: Memory = Memory { shared: true };

        fn items(&self) -> MutexGuard<'static, Option<BTreeMap<String, Item>>> {
            if self.shared { shared() } else { items() }
        }
    }

    impl Store for Memory {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            Some(
                self.items()
                    .iter()
                    .flatten()
                    .map(|(k, _)| k.clone())
                    .collect(),
            )
        }

        fn read(&self, account: &str, access: Access) -> Read {
            if stopped(account, false) {
                return Read::Locked;
            }
            match self.items().iter().flatten().find(|(k, _)| *k == account) {
                None => Read::Missing,
                Some((_, Item::Ours(v))) => Read::Value(v.clone()),
                // Asking stands for the user allowing it.
                Some((_, Item::Theirs(v))) if access == Access::Ask => Read::Value(v.clone()),
                Some((_, Item::Theirs(_))) => Read::Locked,
            }
        }

        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            // The older store takes nothing new.
            anyhow::ensure!(!self.shared, "{account} goes in Trek's own store");
            refused(account)?;
            let mut items = self.items();
            let items = items.get_or_insert_default();
            // As SecItemAdd does.
            anyhow::ensure!(!items.contains_key(account), "already saved");
            items.insert(account.to_string(), Item::Ours(value.to_string()));
            Ok(())
        }

        fn delete(&self, account: &str) -> anyhow::Result<()> {
            let mut items = self.items();
            let items = items.get_or_insert_default();
            match items.get(account) {
                Some(Item::Theirs(_)) => anyhow::bail!("not this app's to delete"),
                _ => {
                    items.remove(account);
                    Ok(())
                }
            }
        }

        fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
            anyhow::ensure!(!self.shared, "{account} goes in Trek's own store");
            refused(account)?;
            let mut items = self.items();
            match items.get_or_insert_default().get_mut(account) {
                Some(Item::Ours(v) | Item::Theirs(v)) => *v = value.to_string(),
                None => anyhow::bail!("not saved"),
            }
            Ok(())
        }
    }
}

/// In an isolated process, stand for a build of Trek signed some other way (a local one, or one
/// from before the Developer ID): every item this build saved is now another build's, locked.
/// Only the accounts that start with `prefix` (tests run side by side in one process). Does
/// nothing outside one.
pub fn simulate_new_build(prefix: &str) {
    if crate::paths::isolated() {
        for (account, item) in memory::items().get_or_insert_default().iter_mut() {
            if let memory::Item::Ours(v) = item
                && account.starts_with(prefix)
            {
                *item = memory::Item::Theirs(std::mem::take(v));
            }
        }
        seen_map().retain(|a, _| !a.starts_with(prefix));
        copy::forget(prefix);
    }
}

/// In an isolated process, save `value` as `account` the way another build of Trek would have:
/// it reads as locked until unlocked. Does nothing outside one.
pub fn plant_locked(account: &str, value: &str) {
    if crate::paths::isolated() {
        memory::items()
            .get_or_insert_default()
            .insert(account.to_string(), memory::Item::Theirs(value.to_string()));
        seen_map().remove(account);
        copy::forget(account);
    }
}

/// In an isolated process, save `value` as `account` where builds 0.4.79 to 0.4.82 kept a
/// connection's credentials, as they did. Does nothing outside one.
pub fn plant_shared(account: &str, value: &str) {
    if crate::paths::isolated() {
        memory::plant_shared(account, value);
        seen_map().remove(account);
        copy::forget(account);
    }
}

/// In an isolated process, whether `account` is still where builds 0.4.79 to 0.4.82 kept a
/// connection's credentials.
#[cfg(test)]
pub(crate) fn in_older_store(account: &str) -> bool {
    memory::Memory::SHARED
        .accounts()
        .is_some_and(|a| a.contains(account))
}

/// In a test, whether saving `account` fails from now on, as it does while Trek can open no file.
#[cfg(test)]
pub(crate) fn refuse_saves(account: &str, refuse: bool) {
    let mut refused = (memory::REFUSED.lock()).unwrap_or_else(PoisonError::into_inner);
    match refuse {
        true => refused.insert(account.to_string()),
        false => refused.remove(account),
    };
}

/// In a test, put `account` in a keyring that is locked (`shut`) or open, and say what was asked of it
/// since the last call.
#[cfg(test)]
pub(crate) fn follow_keyring(account: &str, shut: bool) -> memory::Followed {
    let mut followed = (memory::FOLLOWED.lock()).unwrap_or_else(PoisonError::into_inner);
    let now = memory::Followed {
        shut,
        ..Default::default()
    };
    followed
        .insert(account.to_string(), now)
        .unwrap_or_default()
}

/// In an isolated process, let Trek read `account` from now on, without telling it: what allowing
/// it in Keychain Access, or unlocking the login keychain, does. Does nothing outside one.
pub fn allow_outside_trek(account: &str) {
    if crate::paths::isolated()
        && let Some(item) = memory::items().get_or_insert_default().get_mut(account)
        && let memory::Item::Theirs(v) = item
    {
        *item = memory::Item::Ours(std::mem::take(v));
    }
}

#[cfg(target_os = "macos")]
mod platform {
    //! The login keychain through Security.framework. Quiet calls run with
    //! `SecKeychainSetUserInteractionAllowed(false)`, the one switch macOS honours for the
    //! access-control prompt of a file-keychain item (`kSecUseAuthenticationUISkip` doesn't
    //! stop it): a locked item then fails with errSecAuthFailed or errSecInteractionNotAllowed
    //! instead of asking.
    use super::{Access, Read, Store};
    use security_framework::access_control::{ProtectionMode, SecAccessControl};
    use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
    use security_framework::os::macos::keychain::{KeychainUserInteractionLock, SecKeychain};
    use security_framework::passwords;
    use std::collections::BTreeSet;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// The store of one keychain service (`SERVICE`; tests use one of their own).
    pub(super) struct Platform(pub &'static str);

    /// The switch is the whole process's, and each quiet call turns it back on when done, so
    /// quiet calls go one at a time. An `Ask` read takes no part: its prompt, however long it's
    /// up, holds up nothing else.
    static QUIET: Mutex<()> = Mutex::new(());

    /// Fields drop in order: interaction is back on before the next quiet call may start.
    struct Quiet {
        _off: Option<KeychainUserInteractionLock>,
        _turn: MutexGuard<'static, ()>,
    }

    fn quiet() -> Quiet {
        let turn = QUIET.lock().unwrap_or_else(PoisonError::into_inner);
        Quiet {
            _off: SecKeychain::disable_user_interaction().ok(),
            _turn: turn,
        }
    }

    impl Store for Platform {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            let _quiet = quiet();
            let found = ItemSearchOptions::new()
                .class(ItemClass::generic_password())
                .service(self.0)
                .load_attributes(true)
                .limit(Limit::All)
                .search();
            match found {
                Ok(items) => Some(
                    items
                        .iter()
                        .filter_map(|i| i.simplify_dict()?.remove("acct"))
                        .collect(),
                ),
                // errSecItemNotFound: nothing saved yet.
                Err(e) if e.code() == -25300 => Some(BTreeSet::new()),
                Err(e) => {
                    tracing::warn!("couldn't list the keychain's Trek items: {e}");
                    None
                }
            }
        }

        fn read(&self, account: &str, access: Access) -> Read {
            let _quiet = match access {
                Access::Quiet => Some(quiet()),
                Access::Ask => {
                    // A quiet call under way has interaction off: let it finish, or macOS
                    // refuses this one without asking.
                    drop(QUIET.lock().unwrap_or_else(PoisonError::into_inner));
                    None
                }
            };
            match passwords::get_generic_password(self.0, account) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(v) => Read::Value(v),
                    Err(_) => Read::Missing,
                },
                Err(e) => super::classify(e.code()),
            }
        }

        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            let _quiet = quiet();
            passwords::set_generic_password(self.0, account, value.as_bytes())?;
            Ok(())
        }

        fn delete(&self, account: &str) -> anyhow::Result<()> {
            let _quiet = quiet();
            passwords::delete_generic_password(self.0, account)?;
            Ok(())
        }

        fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
            // set_generic_password updates an item that's there (SecItemUpdate).
            self.add(account, value)
        }
    }

    /// `errSecMissingEntitlement`.
    const ERR_MISSING_ENTITLEMENT: i32 = -34018;

    /// The same names in the data protection keychain, which macOS opens only to a program whose
    /// signature has Trek's app identity (`script/lib/icloud.entitlements`): nothing is ever
    /// asked there, and another program, or another build, finds nothing and can add nothing.
    pub(super) struct Protected(pub &'static str);

    impl Protected {
        fn options(&self, account: &str) -> passwords::PasswordOptions {
            let mut o = passwords::PasswordOptions::new_generic_password(self.0, account);
            o.use_protected_keychain();
            o
        }
    }

    impl Store for Protected {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            None
        }

        fn read(&self, account: &str, _: Access) -> Read {
            match passwords::generic_password(self.options(account)) {
                Ok(bytes) => String::from_utf8(bytes).map_or(Read::Missing, Read::Value),
                Err(e) if matches!(e.code(), -25300 | ERR_MISSING_ENTITLEMENT) => Read::Missing,
                // Anything else isn't a "no": what's taken for missing here is started anew.
                Err(e) => {
                    tracing::warn!("couldn't read {account}: {e}");
                    Read::Locked
                }
            }
        }

        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            let mut o = self.options(account);
            // Readable with the screen locked, which is when a phone asks, and on this Mac alone.
            o.set_access_control(SecAccessControl::create_with_protection(
                Some(ProtectionMode::AccessibleAfterFirstUnlockThisDeviceOnly),
                0,
            )?);
            match passwords::set_generic_password_options(value.as_bytes(), o) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == ERR_MISSING_ENTITLEMENT => Err(super::NotEntitled.into()),
                // There already: its data alone is replaced.
                Err(_) => Ok(passwords::set_generic_password_options(
                    value.as_bytes(),
                    self.options(account),
                )?),
            }
        }

        fn delete(&self, account: &str) -> anyhow::Result<()> {
            passwords::delete_generic_password_options(self.options(account))?;
            Ok(())
        }

        fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
            self.add(account, value)
        }
    }

    /// Where builds 0.4.79 to 0.4.82 kept a connection's credentials (`SHARED_SERVICE`): read and
    /// deleted the way they saved them, so what's there moves into Trek's own store. It takes
    /// nothing new.
    pub(super) struct Shared(pub &'static str);

    /// A release's designated requirement, beta and stable alike (`script/lib/sign.sh`): Trek's
    /// identifier, signed with the Developer ID of Trek's team.
    pub(super) const RELEASE: &str = "identifier \"dev.trek.Trek\" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = JARVVQ2RK3";

    /// Whether this process is a release of Trek ([`RELEASE`]): what one saves in the login
    /// keychain, the next reads without asking.
    pub(super) fn released() -> bool {
        use security_framework::os::macos::code_signing::{Flags, SecCode, SecRequirement};
        static RELEASED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *RELEASED.get_or_init(|| {
            let Ok(release) = RELEASE.parse::<SecRequirement>() else {
                return false;
            };
            SecCode::for_self(Flags::NONE)
                .and_then(|me| me.check_validity(Flags::NONE, &release))
                .is_ok()
        })
    }

    const TOOL: &str = "/usr/bin/security";

    /// What the tool said, without the value.
    fn said(out: &std::process::Output) -> String {
        String::from_utf8_lossy(&out.stderr).trim().to_string()
    }

    /// errSecItemNotFound's exit status.
    const NOT_FOUND: i32 = 44;

    /// What reading an item of the older store found, by the tool's exit `code` and what it
    /// wrote: nothing there only when it says so; any other failure leaves the item there,
    /// unread for now and tried again ([`Read::Locked`]). One that isn't as Trek saved it is
    /// taken for none.
    pub(super) fn told(code: Option<i32>, out: &[u8]) -> Read {
        match code {
            Some(0) => {}
            Some(NOT_FOUND) => return Read::Missing,
            _ => return Read::Locked,
        }
        let text = String::from_utf8_lossy(out);
        use base64::Engine as _;
        match base64::engine::general_purpose::STANDARD
            .decode(text.trim_end_matches(['\n', '\r']))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
        {
            Some(v) => Read::Value(v),
            None => {
                tracing::warn!("an item there isn't one Trek saved");
                Read::Missing
            }
        }
    }

    impl Store for Shared {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            // Names only, listed through Security.framework as Trek's own are.
            Platform(self.0).accounts()
        }

        fn read(&self, account: &str, _: Access) -> Read {
            if account.contains('\n') {
                return Read::Missing;
            }
            // What's logged names no item: counts and the tool's own words only.
            match crate::procs::command(TOOL)
                .args(["find-generic-password", "-s", self.0, "-a", account, "-w"])
                .stdin(std::process::Stdio::null())
                .output()
            {
                Ok(out) => {
                    if !out.status.success() && out.status.code() != Some(NOT_FOUND) {
                        tracing::warn!("{TOOL} couldn't read an item: {}", said(&out));
                    }
                    told(out.status.code(), &out.stdout)
                }
                Err(e) => {
                    tracing::warn!("couldn't run {TOOL}: {e}");
                    Read::Locked
                }
            }
        }

        fn add(&self, account: &str, _: &str) -> anyhow::Result<()> {
            anyhow::bail!("{account} goes in Trek's own store")
        }

        fn delete(&self, account: &str) -> anyhow::Result<()> {
            let out = crate::procs::command(TOOL)
                .args(["delete-generic-password", "-s", self.0, "-a", account])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .output()?;
            // Gone already is gone.
            anyhow::ensure!(
                out.status.success() || out.status.code() == Some(NOT_FOUND),
                "{}",
                said(&out)
            );
            Ok(())
        }

        fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
            self.add(account, value)
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    //! Credential Manager on Windows, the secret service on Linux: neither prompts, and
    //! neither lists, so a secret is only ever its own account.
    use super::{Access, Read, Store};
    use std::collections::BTreeSet;

    /// What saving a secret says on Linux when no keyring answers.
    #[cfg(target_os = "linux")]
    const NO_KEYRING: &str = "No keyring answered: Trek keeps keys in your desktop's keyring (GNOME Keyring or KWallet, through the Secret Service), and none is running in this session. Start one, or export the key in the shell Trek starts from";

    /// Whether a keyring answers, for a name nothing is kept under.
    #[cfg(target_os = "linux")]
    pub(super) fn answers() -> bool {
        let nothing = keyring::Entry::new(super::SERVICE, "is-there-a-keyring");
        !matches!(
            nothing.and_then(|e| e.get_password()),
            Err(keyring::Error::PlatformFailure(_))
        )
    }

    /// Whether the default collection, where `keyring` puts what it writes, is locked. Opens nothing.
    #[cfg(target_os = "linux")]
    pub(super) fn all_shut() -> bool {
        use dbus_secret_service::{EncryptionType, SecretService};
        SecretService::connect(EncryptionType::Plain).is_ok_and(|keyring| {
            let default = keyring.get_default_collection();
            default.is_ok_and(|c| c.is_locked().unwrap_or(false))
        })
    }

    /// Whether the keyring holds `account` locked. Looks without opening anything, by what `keyring`
    /// files an item under.
    #[cfg(target_os = "linux")]
    pub(super) fn shut(account: &str) -> bool {
        use dbus_secret_service::{EncryptionType, SecretService};
        let its =
            std::collections::HashMap::from([("service", super::SERVICE), ("username", account)]);
        SecretService::connect(EncryptionType::Plain).is_ok_and(|keyring| {
            keyring
                .search_items(its)
                .is_ok_and(|found| found.unlocked.is_empty() && !found.locked.is_empty())
        })
    }

    /// The store of one service (`SERVICE`).
    pub(super) struct Platform(pub &'static str);

    impl Store for Platform {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            None
        }

        fn read(&self, account: &str, _: Access) -> Read {
            match keyring::Entry::new(self.0, account).and_then(|e| e.get_password()) {
                Ok(v) => Read::Value(v),
                // There and locked, or it said no: not the same as nothing saved.
                Err(keyring::Error::NoStorageAccess(_)) => Read::Locked,
                Err(_) => Read::Missing,
            }
        }

        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            let saved = keyring::Entry::new(self.0, account).and_then(|e| e.set_password(value));
            // Linux keeps secrets in the desktop's keyring through the Secret Service; a session
            // without one (a bare window manager, a server) has nowhere to put them. Trek doesn't
            // write them to a file instead: it says what's missing.
            #[cfg(target_os = "linux")]
            if let Err(
                e @ (keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_)),
            ) = saved
            {
                anyhow::bail!("{NO_KEYRING} ({e})");
            }
            saved?;
            Ok(())
        }

        fn delete(&self, account: &str) -> anyhow::Result<()> {
            keyring::Entry::new(self.0, account)?.delete_credential()?;
            Ok(())
        }

        fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
            self.add(account, value)
        }
    }
}

/// What a Security.framework status means for a read. errSecItemNotFound: nothing saved.
/// errSecAuthFailed (a quiet read of an item another build saved), errSecInteractionNotAllowed
/// (the same, or the keychain itself locked) and errSecUserCanceled (Deny at the prompt): saved
/// but not readable now. So is anything else: only errSecItemNotFound says there's nothing (a read that
/// failed for want of a file must not pass for a sign-out).
pub fn classify(status: i32) -> Read {
    match status {
        -25300 => Read::Missing,
        -25293 | -25308 | -128 => Read::Locked,
        other => {
            tracing::warn!("keychain read failed with status {other}");
            Read::Locked
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    /// A keychain as macOS behaves: items another build saved can't be read quietly or deleted,
    /// only overwritten; asking for one is a prompt the user answers with `allow`.
    #[derive(Default)]
    struct Fake {
        /// account → (value, saved by another build, always allowed)
        items: RefCell<BTreeMap<String, (String, bool, bool)>>,
        prompts: Cell<usize>,
        allow: bool,
        /// Credential Manager: no listing.
        cannot_list: bool,
    }

    impl Fake {
        fn theirs(self, account: &str, value: &str) -> Self {
            self.items
                .borrow_mut()
                .insert(account.into(), (value.into(), true, false));
            self
        }
        fn ours(self, account: &str, value: &str) -> Self {
            self.items
                .borrow_mut()
                .insert(account.into(), (value.into(), false, false));
            self
        }
        fn names(&self) -> Vec<String> {
            self.items.borrow().keys().cloned().collect()
        }
    }

    impl Store for Fake {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            (!self.cannot_list).then(|| self.items.borrow().keys().cloned().collect())
        }
        fn read(&self, account: &str, access: Access) -> Read {
            let mut items = self.items.borrow_mut();
            let Some((v, theirs, always)) = items.get_mut(account) else {
                return Read::Missing;
            };
            if !*theirs || *always {
                return Read::Value(v.clone());
            }
            if access == Access::Quiet {
                return Read::Locked;
            }
            self.prompts.set(self.prompts.get() + 1);
            if self.allow {
                Read::Value(v.clone())
            } else {
                Read::Locked
            }
        }
        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            let mut items = self.items.borrow_mut();
            if let Some(item) = items.get_mut(account) {
                item.0 = value.into();
            } else {
                items.insert(account.into(), (value.into(), false, false));
            }
            Ok(())
        }
        fn delete(&self, account: &str) -> anyhow::Result<()> {
            let mut items = self.items.borrow_mut();
            match items.get(account) {
                Some((_, true, _)) => anyhow::bail!("errSecInvalidOwnerEdit"),
                Some(_) => {
                    items.remove(account);
                    Ok(())
                }
                None => anyhow::bail!("errSecItemNotFound"),
            }
        }
        fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
            match self.items.borrow_mut().get_mut(account) {
                Some(item) => item.0 = value.into(),
                None => anyhow::bail!("errSecItemNotFound"),
            }
            Ok(())
        }
    }

    /// The protected keychain, as another program or an unsigned build finds it, or before this
    /// Mac was first unlocked.
    struct Shut(Option<Read>);

    impl Store for Shut {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            None
        }
        fn read(&self, _: &str, _: Access) -> Read {
            self.0.clone().unwrap_or(Read::Missing)
        }
        fn add(&self, _: &str, _: &str) -> anyhow::Result<()> {
            match self.0 {
                None => Err(NotEntitled.into()),
                Some(_) => anyhow::bail!("not now"),
            }
        }
        fn delete(&self, _: &str) -> anyhow::Result<()> {
            anyhow::bail!("no")
        }
        fn overwrite(&self, a: &str, v: &str) -> anyhow::Result<()> {
            self.add(a, v)
        }
    }

    fn protected() -> Fake {
        Fake {
            cannot_list: true,
            ..Fake::default()
        }
    }

    const GRANTS: &str = crate::secrets::grants::KEY_ACCOUNT;

    #[test]
    fn what_trek_checks_by_moves_once_and_is_never_taken_from_outside_again() {
        let (p, login) = (
            protected(),
            Fake::default()
                .ours(GRANTS, "the owner's")
                .ours("seal:list", "planted before the first run")
                .ours("openai", "sk"),
        );
        let g = Guarded::open(&p, &login).unwrap();
        assert_eq!(
            read_in(&g, GRANTS, Access::Quiet),
            Lookup::Found("the owner's".into())
        );
        assert_eq!(read_in(&g, "seal:list", Access::Quiet), Lookup::Missing);
        assert!(!p.names().contains(&"openai".into()));

        // Another program writes over it, or takes it away: Trek's own stands.
        login.overwrite(GRANTS, "another's").unwrap();
        login.add("audit:theirs", "another's").unwrap();
        let g = Guarded::open(&p, &login).unwrap();
        assert_eq!(
            read_in(&g, GRANTS, Access::Quiet),
            Lookup::Found("the owner's".into())
        );
        assert_eq!(read_in(&g, "audit:theirs", Access::Quiet), Lookup::Missing);
        delete_in(&login, GRANTS);
        assert_eq!(
            read_in(&g, GRANTS, Access::Quiet),
            Lookup::Found("the owner's".into())
        );

        // What's saved is where an older Trek looks too, except what it never knew.
        write_in(&g, GRANTS, "now").unwrap();
        replace_in(&g, "seal:list", "mine").unwrap();
        assert_eq!(
            read_in(&login, GRANTS, Access::Quiet),
            Lookup::Found("now".into())
        );
        assert_eq!(
            read_in(&p, "seal:list", Access::Quiet),
            Lookup::Found("mine".into())
        );
        assert_eq!(
            read_in(&login, "seal:list", Access::Quiet),
            Lookup::Found("planted before the first run".into())
        );
        delete_in(&g, GRANTS);
        assert_eq!(read_in(&g, GRANTS, Access::Quiet), Lookup::Missing);
        assert_eq!(read_in(&login, GRANTS, Access::Quiet), Lookup::Missing);
    }

    #[test]
    fn what_was_locked_when_the_rest_moved_is_still_the_owners_to_allow() {
        let (p, login) = (
            protected(),
            Fake {
                allow: true,
                ..Fake::default()
            }
            .theirs(GRANTS, "the owner's"),
        );
        for _ in 0..2 {
            let g = Guarded::open(&p, &login).unwrap();
            assert_eq!(read_in(&g, GRANTS, Access::Quiet), Lookup::Locked);
        }
        assert_eq!(login.prompts.get(), 0, "nothing asks by itself");
        let g = Guarded::open(&p, &login).unwrap();
        // (A store that can't list asks for an item by its one name.)
        assert_eq!(
            read_in(&g, GRANTS, Access::Ask),
            Lookup::Found("the owner's".into())
        );
        assert_eq!(
            read_in(&g, GRANTS, Access::Quiet),
            Lookup::Found("the owner's".into())
        );
        assert_eq!(login.prompts.get(), 1);
    }

    #[test]
    fn a_build_without_the_protected_keychain_says_so_and_one_thats_shut_isnt_taken_for_empty() {
        let login = Fake::default().ours(GRANTS, "the owner's");
        let open = |p: &Shut| Guarded::open(p, &login).map(|_| ()).unwrap_err();
        assert_eq!(open(&Shut(None)), NoGuard::Unsigned);
        assert_eq!(open(&Shut(Some(Read::Locked))), NoGuard::NotNow);
        assert_eq!(login.names(), [GRANTS], "left as it was");
    }

    #[test]
    fn replacing_never_leaves_a_moment_without_a_value() {
        /// Fails any delete: `replace_in` must not need one.
        struct NoDelete(Fake);
        impl Store for NoDelete {
            fn accounts(&self) -> Option<BTreeSet<String>> {
                self.0.accounts()
            }
            fn read(&self, a: &str, how: Access) -> Read {
                self.0.read(a, how)
            }
            fn add(&self, a: &str, v: &str) -> anyhow::Result<()> {
                self.0.add(a, v)
            }
            fn delete(&self, _: &str) -> anyhow::Result<()> {
                panic!("deleted on the way")
            }
            fn overwrite(&self, a: &str, v: &str) -> anyhow::Result<()> {
                self.0.overwrite(a, v)
            }
        }
        for cannot_list in [false, true] {
            let kc = NoDelete(Fake {
                cannot_list,
                ..Fake::default()
            });
            for v in ["1", "2"] {
                replace_in(&kc, "seal:x", v).unwrap();
                assert_eq!(
                    read_in(&kc, "seal:x", Access::Quiet),
                    Lookup::Found(v.into())
                );
            }
        }
    }

    /// A save that fails leaves what was saved, whatever the store: it was deleted first once, and
    /// a sign-in renewed while no file could be opened was gone for good.
    #[test]
    fn a_save_that_fails_keeps_what_was_saved() {
        /// Saves nothing, and deletes as ever.
        struct Full(Fake);
        impl Store for Full {
            fn accounts(&self) -> Option<BTreeSet<String>> {
                self.0.accounts()
            }
            fn read(&self, a: &str, how: Access) -> Read {
                self.0.read(a, how)
            }
            fn add(&self, _: &str, _: &str) -> anyhow::Result<()> {
                anyhow::bail!("Too many open files")
            }
            fn delete(&self, a: &str) -> anyhow::Result<()> {
                self.0.delete(a)
            }
            fn overwrite(&self, a: &str, v: &str) -> anyhow::Result<()> {
                self.add(a, v)
            }
        }
        for cannot_list in [false, true] {
            let fake = Fake {
                cannot_list,
                ..Fake::default()
            };
            let kc = Full(fake.ours("renewed", "old"));
            assert!(write_in(&kc, "renewed", "new").is_err());
            assert_eq!(
                read_in(&kc, "renewed", Access::Quiet),
                Lookup::Found("old".into())
            );
        }
        // Beside another build's, too, where Trek's own is in the second slot.
        let fake = Fake::default().theirs("renewed", "before");
        let kc = Full(fake.ours("renewed (2)", "old"));
        assert!(write_in(&kc, "renewed", "new").is_err());
        assert_eq!(
            read_in(&kc, "renewed", Access::Quiet),
            Lookup::Found("old".into())
        );
    }

    #[test]
    fn a_quiet_read_never_prompts_for_another_builds_key() {
        let kc = Fake::default().theirs("openrouter", "sk-old");
        assert_eq!(read_in(&kc, "openrouter", Access::Quiet), Lookup::Locked);
        assert_eq!(read_in(&kc, "anthropic", Access::Quiet), Lookup::Missing);
        assert_eq!(kc.prompts.get(), 0, "no prompt without the user asking");
    }

    #[test]
    fn allowing_once_saves_a_copy_trek_can_read_from_then_on() {
        let kc = Fake {
            allow: true,
            ..Fake::default()
        }
        .theirs("openrouter", "sk-old");
        assert_eq!(
            read_in(&kc, "openrouter", Access::Ask),
            Lookup::Found("sk-old".into())
        );
        assert_eq!(kc.prompts.get(), 1);
        // The copy is Trek's own, beside the item it can't take over.
        assert_eq!(kc.names(), ["openrouter", "openrouter (2)"]);
        assert_eq!(
            read_in(&kc, "openrouter", Access::Quiet),
            Lookup::Found("sk-old".into())
        );
        // Asking again reads the copy quietly: no second prompt.
        assert_eq!(
            read_in(&kc, "openrouter", Access::Ask),
            Lookup::Found("sk-old".into())
        );
        assert_eq!(kc.prompts.get(), 1);
    }

    #[test]
    fn deny_leaves_it_locked_and_saves_nothing() {
        let kc = Fake::default().theirs("openrouter", "sk-old");
        assert_eq!(read_in(&kc, "openrouter", Access::Ask), Lookup::Locked);
        assert_eq!(kc.prompts.get(), 1);
        assert_eq!(kc.names(), ["openrouter"]);
    }

    #[test]
    fn a_key_entered_again_goes_beside_the_locked_one_and_reads_quietly() {
        let kc = Fake::default().theirs("openrouter", "sk-old");
        write_in(&kc, "openrouter", "sk-new").unwrap();
        assert_eq!(
            read_in(&kc, "openrouter", Access::Quiet),
            Lookup::Found("sk-new".into())
        );
        assert_eq!(kc.prompts.get(), 0);
        // The locked one now holds the new key too: allowed some day, it can't bring back the old.
        assert_eq!(kc.items.borrow()["openrouter"].0, "sk-new");
    }

    #[test]
    fn an_always_allowed_item_trek_cant_delete_doesnt_keep_an_old_key() {
        let kc = Fake::default().theirs("openrouter", "sk-old");
        kc.items.borrow_mut().get_mut("openrouter").unwrap().2 = true;
        write_in(&kc, "openrouter", "sk-new").unwrap();
        assert_eq!(
            read_in(&kc, "openrouter", Access::Quiet),
            Lookup::Found("sk-new".into())
        );
        // And Remove empties it: the key is gone, not back to the old one.
        delete_in(&kc, "openrouter");
        assert_eq!(read_in(&kc, "openrouter", Access::Quiet), Lookup::Missing);
    }

    #[test]
    fn remove_deletes_treks_own_and_says_what_is_still_locked() {
        let kc = Fake::default().ours("mine", "v");
        delete_in(&kc, "mine");
        assert_eq!(read_in(&kc, "mine", Access::Quiet), Lookup::Missing);
        assert!(kc.names().is_empty());

        let kc = Fake::default().theirs("openrouter", "sk-old");
        write_in(&kc, "openrouter", "sk-new").unwrap();
        delete_in(&kc, "openrouter");
        assert_eq!(kc.names(), ["openrouter"], "Trek's copy went");
        assert_eq!(read_in(&kc, "openrouter", Access::Quiet), Lookup::Locked);
    }

    #[test]
    fn a_store_that_cant_list_keeps_one_item_per_secret() {
        let kc = Fake {
            cannot_list: true,
            ..Fake::default()
        };
        assert_eq!(read_in(&kc, "deepseek", Access::Quiet), Lookup::Missing);
        write_in(&kc, "deepseek", "a").unwrap();
        write_in(&kc, "deepseek", "b").unwrap();
        assert_eq!(kc.names(), ["deepseek"]);
        assert_eq!(
            read_in(&kc, "deepseek", Access::Quiet),
            Lookup::Found("b".into())
        );
        delete_in(&kc, "deepseek");
        assert_eq!(read_in(&kc, "deepseek", Access::Quiet), Lookup::Missing);
    }

    /// A made-up value for a test, made as it runs.
    fn made_up(what: &str) -> String {
        format!("{what}-{}", uuid::Uuid::new_v4().simple())
    }

    /// A store that fails what it's told to, for the names it's told: `adds` refuses them, `keeps`
    /// takes them and reads back something else, `deletes` won't let them go, and `reads` lists
    /// them and can't read them now (as when the tool can't run: `platform::told`). The rest is
    /// `Fake`'s.
    #[derive(Default)]
    struct Failing {
        fake: Fake,
        adds: Vec<String>,
        keeps: Vec<String>,
        deletes: Vec<String>,
        reads: Vec<String>,
    }

    impl Failing {
        fn on(list: &[String], account: &str) -> bool {
            list.iter().any(|a| a == account)
        }
    }

    impl Store for Failing {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            self.fake.accounts()
        }
        fn read(&self, account: &str, access: Access) -> Read {
            match self.fake.read(account, access) {
                Read::Value(_) if Self::on(&self.reads, account) => Read::Locked,
                Read::Value(_) if Self::on(&self.keeps, account) => Read::Value("garbled".into()),
                read => read,
            }
        }
        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            anyhow::ensure!(!Self::on(&self.adds, account), "the store is full");
            self.fake.add(account, value)
        }
        fn delete(&self, account: &str) -> anyhow::Result<()> {
            anyhow::ensure!(!Self::on(&self.deletes, account), "errSecInvalidOwnerEdit");
            self.fake.delete(account)
        }
        fn overwrite(&self, account: &str, value: &str) -> anyhow::Result<()> {
            self.fake.overwrite(account, value)
        }
    }

    /// A connection's credentials, named as the code that saves them names them.
    fn connection_names() -> Vec<String> {
        use crate::settings::secrets;
        vec![
            secrets::mcp_sign_in_account("posthog", 0),
            secrets::mcp_sign_in_account("posthog", 1),
            secrets::mcp_account("github", "Authorization"),
            secrets::mcp_env_account("brave", "BRAVE_API_KEY"),
            secrets::oauth_client_account("google"),
        ]
    }

    /// Every credential an older build kept apart moves into Trek's own store, the same value,
    /// and is gone from the older one; one emptied there just goes, and nothing else there is
    /// touched.
    #[test]
    fn connections_credentials_move_into_treks_own_store() {
        let names = connection_names();
        let values: Vec<String> = names.iter().map(|_| made_up("v")).collect();
        let other = made_up("other");
        let old = Fake::default()
            .ours("mcp-env:x:EMPTIED", "")
            .ours("openai", &other);
        for (a, v) in names.iter().zip(&values) {
            old.items
                .borrow_mut()
                .insert(a.clone(), (v.clone(), false, false));
        }
        let own = Fake::default();
        let moved = move_in_from(&old, &own);
        assert_eq!(moved.moved, names.len());
        assert!(moved.left.is_empty() && moved.listed);
        assert_eq!(old.names(), ["openai"], "only a connection's moved");
        assert_eq!(old.items.borrow()["openai"].0, other);
        for (a, v) in names.iter().zip(&values) {
            assert_eq!(
                read_in(&own, a, Access::Quiet),
                Lookup::Found(v.clone()),
                "{a}"
            );
        }
        assert_eq!(own.names().len(), names.len(), "nothing else came in");
        assert_eq!(own.prompts.get() + old.prompts.get(), 0, "nothing asked");
        // Trek's own reads them on the next start, and nothing more moves.
        assert_eq!(
            move_in_from(&old, &own),
            Moved {
                listed: true,
                ..Moved::default()
            }
        );
    }

    /// Whatever step fails, the item stays in the older store as it was and still reads (from
    /// there, moved on the way when it can be); the rest move.
    #[test]
    fn a_step_that_fails_keeps_the_older_copy_and_it_still_reads() {
        let [full, garbled, stuck, unread, fine] = ["full", "garbled", "stuck", "unread", "fine"]
            .map(|n| format!("mcp-header:{n}:authorization"));
        let value = |a: &str| format!("{a}={}", uuid::Uuid::new_v4().simple());
        let values: BTreeMap<String, String> = [&full, &garbled, &stuck, &unread, &fine]
            .into_iter()
            .map(|a| (a.clone(), value(a)))
            .collect();
        let mut old = Failing {
            deletes: vec![stuck.clone()],
            reads: vec![unread.clone()],
            ..Failing::default()
        };
        for (a, v) in &values {
            old.fake = std::mem::take(&mut old.fake).ours(a, v);
        }
        let own = Failing {
            adds: vec![full.clone()],
            keeps: vec![garbled.clone()],
            ..Failing::default()
        };
        let moved = move_in_from(&old, &own);
        assert_eq!(moved.moved, 1);
        assert_eq!(
            moved.left,
            BTreeSet::from([full.clone(), garbled.clone(), stuck.clone(), unread.clone()])
        );
        for (a, v) in &values {
            if *a != fine {
                assert_eq!(
                    old.fake.items.borrow()[a].0,
                    *v,
                    "{a} is whole where it was"
                );
            }
        }
        assert!(!old.fake.names().contains(&fine));
        // What didn't read back isn't kept, so it can't pass for a newer value next time.
        assert!(!own.fake.names().contains(&garbled));
        let again = move_in_from(&old, &own);
        assert_eq!(
            (again.moved, &again.left),
            (0, &moved.left),
            "the same fail the same"
        );
        assert_eq!(old.fake.items.borrow()[&garbled].0, values[&garbled]);

        // Each still reads, nothing lost: from the older store where it can't be kept yet.
        for a in [&full, &garbled, &stuck] {
            assert!(moved.holds(a), "{a}");
            let (found, settled) = read_moving(&own, &old, true, a, Access::Quiet);
            assert_eq!(found, Lookup::Found(values[a].clone()), "{a}");
            assert!(!settled, "{a}");
        }
        // The one the store couldn't read reads as nothing for now, and is still looked for.
        assert!(moved.holds(&unread));
        assert_eq!(
            read_moving(&own, &old, true, &unread, Access::Quiet),
            (Lookup::Missing, false)
        );
        assert_eq!(old.fake.items.borrow()[&unread].0, values[&unread]);
    }

    /// The next try, with nothing failing, moves what was left; a value saved in Trek's own store
    /// since is newer than the older copy and is the one kept.
    #[test]
    fn what_was_left_moves_on_the_next_try_and_a_newer_save_wins() {
        let [later, saved_since] = ["later", "since"].map(|n| format!("mcp-oauth:{n}:0"));
        let (first, newer) = (made_up("first"), made_up("newer"));
        let old = Failing {
            deletes: vec![later.clone(), saved_since.clone()],
            fake: Fake::default()
                .ours(&later, &first)
                .ours(&saved_since, &first),
            ..Failing::default()
        };
        let own = Fake::default();
        let moved = move_in_from(&old, &own);
        assert_eq!(moved.left.len(), 2);
        // Saved again meanwhile, into Trek's own store (taking it out of the older one failed).
        write_in(&own, &saved_since, &newer).unwrap();

        let old = Failing {
            fake: old.fake,
            ..Failing::default()
        };
        let moved = move_in_from(&old, &own);
        assert_eq!((moved.moved, moved.left.len()), (2, 0));
        assert!(old.fake.names().is_empty());
        assert_eq!(read_in(&own, &later, Access::Quiet), Lookup::Found(first));
        assert_eq!(
            read_in(&own, &saved_since, Access::Quiet),
            Lookup::Found(newer)
        );
    }

    /// One left behind moves the moment it's read, when it can. One that isn't there is settled:
    /// not looked for again this run.
    #[test]
    fn one_left_behind_moves_when_its_read() {
        let a = "mcp-env:late:TOKEN";
        let v = made_up("v");
        let old = Fake::default().ours(a, &v);
        let own = Fake::default();
        assert_eq!(
            read_moving(&own, &old, true, a, Access::Quiet),
            (Lookup::Found(v.clone()), true)
        );
        assert!(old.names().is_empty());
        assert_eq!(read_in(&own, a, Access::Quiet), Lookup::Found(v));
        let mut moved = Moved {
            left: BTreeSet::from(["mcp-env:none:TOKEN".to_string()]),
            listed: true,
            ..Moved::default()
        };
        assert!(moved.holds("mcp-env:none:TOKEN"));
        let (found, settled) = read_moving(&own, &old, true, "mcp-env:none:TOKEN", Access::Quiet);
        assert_eq!((found, settled), (Lookup::Missing, true));
        moved.settle("mcp-env:none:TOKEN");
        assert!(!moved.holds("mcp-env:none:TOKEN"));
    }

    /// A build that doesn't move them reads them where they are, and leaves them there.
    #[test]
    fn a_build_that_doesnt_move_them_reads_them_where_they_are() {
        let a = "mcp-header:local:authorization";
        let v = made_up("v");
        let old = Fake::default().ours(a, &v).ours("openai", "k");
        let own = Fake::default();
        let left = left_in(&old);
        assert_eq!(left.left, BTreeSet::from([a.to_string()]));
        assert!(left.holds(a) && !left.holds("openai"));
        assert_eq!(
            read_moving(&own, &old, false, a, Access::Quiet),
            (Lookup::Found(v.clone()), false)
        );
        assert_eq!(old.items.borrow()[a].0, v);
        assert!(own.names().is_empty());
    }

    /// A sign-in removed while its older copy can't go yet stays removed: Trek's own store marks
    /// it, so it's neither read nor moved back in, and the mark goes with the copy.
    #[test]
    fn a_removed_sign_in_stays_removed_while_its_older_copy_cant_go() {
        let a = "mcp-oauth:gone:0";
        let old = Failing {
            deletes: vec![a.to_string()],
            fake: Fake::default().ours(a, &made_up("v")),
            ..Failing::default()
        };
        let own = Fake::default();
        assert!(!remove_from(&own, &old, a));
        for moves in [true, false] {
            assert_eq!(
                read_moving(&own, &old, moves, a, Access::Quiet),
                (Lookup::Missing, false)
            );
        }
        let moved = move_in_from(&old, &own);
        assert_eq!((moved.moved, moved.left.len()), (0, 1));
        assert_eq!(read_in(&own, a, Access::Quiet), Lookup::Missing);

        let old = Failing {
            fake: old.fake,
            ..Failing::default()
        };
        assert_eq!(
            move_in_from(&old, &own),
            Moved {
                listed: true,
                ..Moved::default()
            }
        );
        assert!(old.fake.names().is_empty() && own.names().is_empty());
        // Saved again since: the newer value is the one kept.
        let old = Failing {
            deletes: vec![a.to_string()],
            fake: Fake::default().ours(a, "older"),
            ..Failing::default()
        };
        assert!(!remove_from(&own, &old, a));
        write_in(&own, a, "newer").unwrap();
        assert_eq!(
            read_moving(&own, &old, true, a, Access::Quiet),
            (Lookup::Found("newer".into()), false)
        );
    }

    /// A connection removed while the older store can't say what it holds is marked removed in
    /// Trek's own: it isn't moved back in once that store can say, and the mark goes with the copy.
    #[test]
    fn a_removal_while_the_older_store_cant_list_isnt_moved_back_in() {
        let a = "mcp-header:gone:authorization";
        let unlisted = Fake {
            cannot_list: true,
            ..Fake::default()
        }
        .ours(a, &made_up("v"));
        let own = Fake::default();
        let moved = move_in_from(&unlisted, &own);
        assert!(!moved.listed && !moved.holds(a));
        assert!(moved.unseen(a) && !moved.unseen("openai"));
        mark_removed(&own, a);
        assert_eq!(read_in(&own, a, Access::Quiet), Lookup::Missing);
        let old = Fake {
            cannot_list: false,
            ..unlisted
        };
        let moved = move_in_from(&old, &own);
        assert!(moved.listed && !moved.unseen(a) && !moved.holds(a));
        assert_eq!(read_in(&own, a, Access::Quiet), Lookup::Missing);
        assert!(old.names().is_empty() && own.names().is_empty());
    }

    /// A move waits for a save of a connection's credential that's under way, then keeps the
    /// newer value rather than save the older one over it.
    #[test]
    fn a_move_waits_for_a_save_under_way() {
        let a = format!("mcp-header:during-{}:authorization", uuid::Uuid::new_v4());
        // A save holds what this test holds below.
        with_store(&a, |_| assert!(MOVING.try_write().is_err()));
        plant_shared(&a, &made_up("older"));
        let newer = made_up("newer");
        // Halfway through a save: what was there is gone, the newer value not in yet.
        let saving = MOVING.read().unwrap_or_else(PoisonError::into_inner);
        let mover = std::thread::spawn(move_in);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let waited = !mover.is_finished();
        write_in(&memory::Memory::OWN, &a, &newer).unwrap();
        drop(saving);
        mover.join().unwrap();
        assert!(waited, "the move ran during the save");
        assert_eq!(read(&a), Lookup::Found(newer));
        assert!(!in_older_store(&a));
    }

    /// Nothing there, or a store that can't say what it holds: nothing moves, Trek's own store is
    /// as it was, and nothing is looked for there until it can say.
    #[test]
    fn nothing_to_move_changes_nothing() {
        let v = made_up("v");
        let own = Fake::default().ours("openai", &v);
        let moved = move_in_from(&Fake::default(), &own);
        assert_eq!(
            moved,
            Moved {
                listed: true,
                ..Moved::default()
            }
        );
        assert!(!moved.holds("mcp-oauth:p:0"));
        let unlisted = Fake {
            cannot_list: true,
            ..Fake::default()
        };
        let moved = move_in_from(&unlisted, &own);
        assert_eq!(moved, Moved::default());
        assert!(!moved.holds("mcp-oauth:p:0") && !moved.holds("openai"));
        assert_eq!(own.names(), ["openai"]);
        assert_eq!(read_in(&own, "openai", Access::Quiet), Lookup::Found(v));
    }

    /// A locked item an older build saved for itself under the same name doesn't stop the move:
    /// the value goes beside it, and reads quietly.
    #[test]
    fn moving_beside_a_locked_item_reads_quietly() {
        let a = "mcp-oauth:sentry:0";
        let v = made_up("v");
        let old = Fake::default().ours(a, &v);
        let own = Fake::default().theirs(a, "from before");
        assert_eq!(move_in_from(&old, &own).moved, 1);
        assert_eq!(read_in(&own, a, Access::Quiet), Lookup::Found(v));
        assert_eq!(own.prompts.get(), 0);
    }

    /// Only a connection's credentials are read from the older store, or moved: what Trek checks
    /// by and a provider's key under the same service stay where they are, unread.
    #[test]
    fn only_a_connections_credentials_come_from_the_older_store() {
        let old = Fake::default()
            .ours(GRANTS, "another's")
            .ours("openai", "another's");
        let own = Fake::default();
        for a in [GRANTS, "openai"] {
            assert_eq!(
                read_moving(&own, &old, true, a, Access::Quiet),
                (Lookup::Missing, false)
            );
        }
        assert_eq!(
            move_in_from(&old, &own),
            Moved {
                listed: true,
                ..Moved::default()
            }
        );
        assert_eq!(old.names(), ["openai", GRANTS]);
        assert!(own.names().is_empty());
    }

    /// What the older store answers: an item reads as missing only when it says so; anything else
    /// that goes wrong leaves it there, to be read and moved later.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_older_store_takes_only_not_found_for_missing() {
        use base64::Engine as _;
        let v = made_up("v");
        let said = format!("{}\n", base64::engine::general_purpose::STANDARD.encode(&v));
        assert_eq!(platform::told(Some(0), said.as_bytes()), Read::Value(v));
        assert_eq!(platform::told(Some(44), b""), Read::Missing);
        assert_eq!(platform::told(Some(0), b"not one of Trek's"), Read::Missing);
        for code in [Some(1), Some(36), Some(51), None] {
            assert_eq!(platform::told(code, b""), Read::Locked, "{code:?}");
        }
    }

    /// Only a release moves them: the test binary isn't one, and what tells one is well formed.
    #[cfg(target_os = "macos")]
    #[test]
    fn only_a_release_moves_them() {
        use security_framework::os::macos::code_signing::SecRequirement;
        assert!(platform::RELEASE.parse::<SecRequirement>().is_ok());
        assert!(!platform::released());
        assert!(
            crate::paths::isolated() && moves(),
            "a test moves them, in memory"
        );
    }

    /// A connection's credentials are told apart by name, as the code that saves them names them.
    #[test]
    fn connections_credentials_are_told_apart_by_name() {
        for a in connection_names() {
            assert!(is_mcp(&a), "{a}");
        }
        let providers = crate::catalog::DIRECT_PROVIDERS
            .iter()
            .map(|p| p.id.to_string());
        for a in providers.chain([
            "anthropic".into(),
            "mcp".into(),
            "my-mcp-oauth:x".into(),
            "ref:GITHUB_TOKEN".into(),
            "provider-token:link".into(),
            "audit:connections".into(),
            crate::registry::secret_account("a", "B"),
            crate::bots::secret_account("t"),
            BROWSER_PASSWORDS_KEY.into(),
            crate::plugins::grant::KEY_ACCOUNT.into(),
        ]) {
            assert!(!is_mcp(&a), "{a}");
        }
    }

    /// Nothing new is saved where older builds kept a connection's credentials, whatever its
    /// name: through the process's store a connection's token, a provider's key and a secret
    /// named by reference land in Trek's own.
    #[test]
    fn nothing_new_goes_in_the_older_store() {
        for account in connection_names()
            .into_iter()
            .chain(["anthropic".into(), "ref:X".into()])
        {
            assert!(
                memory::Memory::SHARED.add(&account, "v").is_err(),
                "{account}"
            );
            #[cfg(target_os = "macos")]
            assert!(
                platform::Shared("dev.trek.Trek.never")
                    .add(&account, "v")
                    .is_err(),
                "{account} refused before the tool runs"
            );
        }
        assert!(crate::paths::isolated());
        let account = format!("mcp-header:new-{}:authorization", uuid::Uuid::new_v4());
        let v = made_up("v");
        // An older build's copy, read and taken out when it's saved again.
        plant_shared(&account, &made_up("older"));
        assert!(matches!(read(&account), Lookup::Found(_)));
        write(&account, &v).unwrap();
        assert!(
            !memory::Memory::SHARED
                .accounts()
                .unwrap()
                .contains(&account)
        );
        assert_eq!(
            memory::Memory::OWN.read(&account, Access::Quiet),
            Read::Value(v.clone())
        );
        assert_eq!(read(&account), Lookup::Found(v));
        delete(&account).unwrap();
        assert_eq!(read(&account), Lookup::Missing);
        for account in [
            format!("provider-{}", uuid::Uuid::new_v4().simple()),
            format!("ref:NEW_{}", uuid::Uuid::new_v4().simple()),
        ] {
            let v = made_up("v");
            write(&account, &v).unwrap();
            assert!(
                !memory::Memory::SHARED
                    .accounts()
                    .unwrap()
                    .contains(&account),
                "{account}"
            );
            assert_eq!(
                memory::Memory::OWN.read(&account, Access::Quiet),
                Read::Value(v.clone()),
                "{account}"
            );
            assert_eq!(read(&account), Lookup::Found(v));
            delete(&account).unwrap();
        }
    }

    /// Through the process's store: a sign-in an older build kept apart reads as it was, and is
    /// in Trek's own store from then on; anything else there stays where it is, unread.
    #[test]
    fn what_an_older_build_kept_apart_reads_and_moves_in() {
        assert!(crate::paths::isolated());
        let id = uuid::Uuid::new_v4();
        let sign_in = format!("mcp-oauth:older-{id}:0");
        let provider = format!("provider-older-{id}");
        let (s, k) = (made_up("s"), made_up("k"));
        plant_shared(&sign_in, &s);
        plant_shared(&provider, &k);
        assert_eq!(read(&sign_in), Lookup::Found(s.clone()));
        assert_eq!(read(&provider), Lookup::Missing);
        let shared = memory::Memory::SHARED.accounts().unwrap();
        assert!(!shared.contains(&sign_in) && shared.contains(&provider));
        assert_eq!(
            memory::Memory::OWN.read(&sign_in, Access::Quiet),
            Read::Value(s)
        );
        delete(&sign_in).unwrap();
        assert_eq!(read(&sign_in), Lookup::Missing);
        let _ = memory::Memory::SHARED.delete(&provider);
    }

    /// Link's session is saved again after every call to its CLI, while other threads ask whether
    /// Trek is signed in. Between the old item's delete and the new one's save they read that it
    /// wasn't, and a purchase was refused ("Link isn't connected in Trek").
    #[test]
    fn a_secret_saved_again_never_reads_as_missing_meanwhile() {
        use std::sync::atomic::{AtomicBool, Ordering};
        assert!(crate::paths::isolated());
        let account = format!("provider-token:again-{}", uuid::Uuid::new_v4());
        write(&account, "0").unwrap();
        let done = AtomicBool::new(false);
        let missed = std::thread::scope(|s| {
            let reader = s.spawn(|| {
                let mut missed = 0;
                while !done.load(Ordering::Relaxed) {
                    missed += usize::from(!matches!(read(&account), Lookup::Found(_)));
                }
                missed
            });
            for n in 1..=20_000 {
                write(&account, &n.to_string()).unwrap();
            }
            done.store(true, Ordering::Relaxed);
            reader.join().unwrap()
        });
        assert_eq!(missed, 0, "reads that found nothing while it was saved");
        assert_eq!(read(&account), Lookup::Found("20000".into()));
        delete(&account).unwrap();
        assert_eq!(read(&account), Lookup::Missing);
    }

    #[test]
    fn security_framework_statuses() {
        assert_eq!(classify(-25300), Read::Missing, "errSecItemNotFound");
        assert_eq!(classify(-25293), Read::Locked, "errSecAuthFailed");
        assert_eq!(
            classify(-25308),
            Read::Locked,
            "errSecInteractionNotAllowed"
        );
        assert_eq!(classify(-128), Read::Locked, "errSecUserCanceled");
        assert_eq!(classify(-50), Read::Locked, "a failure isn't a no");
    }

    /// The real login keychain, under a service of the test's own (never Trek's): an item
    /// `/usr/bin/security` saves is one this test binary isn't allowed to read, as an older
    /// build's is for Trek. Run by hand: `cargo test -p trek-core keychain -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "uses the login keychain (a throwaway service), run by hand"]
    fn the_login_keychain_reads_another_apps_item_as_locked_without_a_prompt() {
        const TEST_SERVICE: &str = "dev.trek.Trek.locktest";
        let security = |args: &[&str]| {
            std::process::Command::new("/usr/bin/security")
                .args(args)
                .output()
                .unwrap()
        };
        let clean = || {
            for n in 0..SLOTS {
                let a = slot_account("probe", n);
                while security(&["delete-generic-password", "-s", TEST_SERVICE, "-a", &a])
                    .status
                    .success()
                {}
            }
        };
        clean();
        assert!(
            security(&[
                "add-generic-password",
                "-s",
                TEST_SERVICE,
                "-a",
                "probe",
                "-w",
                "theirs"
            ])
            .status
            .success()
        );
        // On a thread, so a prompt (the bug) fails the test instead of waiting for a click.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let kc = platform::Platform(TEST_SERVICE);
            let first = read_in(&kc, "probe", Access::Quiet);
            write_in(&kc, "probe", "mine").unwrap();
            let after_write = read_in(&kc, "probe", Access::Quiet);
            let names = kc.accounts();
            delete_in(&kc, "probe");
            let after_delete = read_in(&kc, "probe", Access::Quiet);
            let _ = tx.send((first, after_write, names, after_delete));
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(20));
        clean();
        let (first, after_write, names, after_delete) =
            got.expect("a keychain call waited for the user: it prompted");
        assert_eq!(first, Lookup::Locked);
        assert_eq!(after_write, Lookup::Found("mine".into()));
        assert_eq!(
            names.unwrap().into_iter().collect::<Vec<_>>(),
            ["probe", "probe (2)"]
        );
        assert_eq!(after_delete, Lookup::Locked);
    }

    #[test]
    fn the_isolated_store_is_quiet_and_remembers_what_is_locked() {
        assert!(crate::paths::isolated(), "never the user's keychain");
        let account = format!("mcp-env:test-locked:{}", uuid::Uuid::new_v4());
        plant_locked(&account, "from-before");
        assert_eq!(read(&account), Lookup::Locked);
        assert!(is_locked(&account) && locked().contains(&account));
        assert_eq!(unlock(&account), Lookup::Found("from-before".into()));
        assert!(!is_locked(&account));
        assert_eq!(read(&account), Lookup::Found("from-before".into()));
        write(&account, "new").unwrap();
        assert_eq!(read(&account), Lookup::Found("new".into()));
        delete(&account).unwrap();
        assert_eq!(read(&account), Lookup::Locked, "the planted item stays");
    }
}
