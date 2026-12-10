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
//! Every build has a code signature of its own (Trek is signed without an Apple team, so macOS
//! ties each item to the exact build that saved it: its partition is `cdhash:…`), which made
//! every update, and every switch between nightly and stable, lock all of Trek's secrets: MCP
//! sign-ins read as missing and had to be made again. So on macOS an MCP connection's
//! credentials ([`follows_builds`]: its sign-in, its tokens, the OAuth client it signs in with)
//! are kept under [`SHARED_SERVICE`] instead, saved and read through Apple's `/usr/bin/security`
//! tool: the item belongs to that tool (partition `apple-tool:`), and every build of Trek reads it
//! through the tool without a prompt, as command-line tools keep their sign-ins. A value only an
//! older build saved under [`SERVICE`] moves over the first time it reads (quietly when it can,
//! else after Allow access).
//!
//! Everything else stays tied to the build, out of other programs' reach: AI providers' API keys
//! (one Allow access after each update), agents' and bots' secrets, and the keys that guard the
//! Browser's saved passwords, passkeys and plugin permissions. The shared stores refuse those
//! names outright, and one a build of this change had put there moves back ([`reclaim_in`]).
//!
//! Windows' Credential Manager and Linux's secret service never prompt: there a read is a read.
//! An isolated process (tests, the verify app) keeps everything in memory and never reaches the
//! user's store.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The service every Trek secret is saved under.
pub const SERVICE: &str = "dev.trek.Trek";

/// The account for the key the Browser's saved passwords are sealed under (`trek_passkeys::vault`).
/// Here rather than there so a reset can name it on every platform: the vault is the Mac's alone,
/// and removing an account nothing wrote does nothing.
pub const BROWSER_PASSWORDS_KEY: &str = "browser passwords key";

/// The service of the secrets every build of Trek reads (macOS): saved through `/usr/bin/security`.
pub const SHARED_SERVICE: &str = "dev.trek.Trek.shared";

/// The names of an MCP connection's credentials: its sign-in (in parts), its header and
/// environment tokens, and the secret of the OAuth client it signs in with.
pub const SHARED_PREFIXES: &[&str] = &["mcp-oauth:", "mcp-header:", "mcp-env:", "oauth-client:"];

/// Names that never go where every build reads, whatever [`SHARED_PREFIXES`] comes to say: any
/// program the user runs, an agent's shell included, can read the shared store through
/// `/usr/bin/security` (docs/connections-secrets-payments.md, "A gap found on main"). They are
/// the secrets agents name by reference (`ref:`, for `keychain://NAME`), the tokens Trek holds
/// for secret and payment providers (`provider-token:`: a 1Password service account,
/// `BWS_ACCESS_TOKEN`, Link's and Shop's sign-ins) and the audit log's chain hash (`audit:`).
pub const BUILD_ONLY_PREFIXES: &[&str] = &["ref:", "provider-token:", "audit:"];

/// Whether `account` is kept where every build of Trek reads it: only an MCP connection's
/// credentials ([`SHARED_PREFIXES`]), and never a name in [`BUILD_ONLY_PREFIXES`]. An AI
/// provider's API key, an agent's or a bot's secret, a secret reference's value, a provider's
/// token and the keys that guard the Browser's saved passwords, passkeys or plugin permissions
/// stay with the build that saved them.
pub fn follows_builds(account: &str) -> bool {
    SHARED_PREFIXES.iter().any(|p| account.starts_with(p))
        && !BUILD_ONLY_PREFIXES.iter().any(|p| account.starts_with(p))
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
    /// Save a new item, owned by this app.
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

/// Save `value` as `account`: every slot this app may delete goes (one it may not gets `value`
/// as its data, so it can't hold on to an old key should it ever be allowed), then the value is
/// saved, new, in the first free slot (the account's own name unless a locked item holds it).
pub fn write_in(store: &dyn Store, account: &str, value: &str) -> anyhow::Result<()> {
    let target = clear_slots(store, account, value)
        .into_iter()
        .next()
        .ok_or_else(|| {
            anyhow::anyhow!(
                "{SLOTS} locked items named {account} are in the way: remove them in Keychain Access"
            )
        })?;
    store.add(&target, value)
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

// ---------- one store every build reads, over the build's own ----------

/// Read `account` from `shared` (every build's), else from `own` (where builds before it saved
/// it, each its own): a value found there moves over to `shared`, so the next read, by this
/// build or any later one, is quiet. `Ask` lets macOS ask only for an `own` item that's locked.
pub fn read_layered(shared: &dyn Store, own: &dyn Store, account: &str, access: Access) -> Lookup {
    if !follows_builds(account) {
        return read_in(own, account, access);
    }
    if let Read::Value(v) = shared.read(account, Access::Quiet)
        && !v.is_empty()
    {
        return Lookup::Found(v);
    }
    let found = read_in(own, account, access);
    if let Lookup::Found(v) = &found {
        match shared.add(account, v) {
            // Its old items go: the one that holds it now is every build's.
            Ok(()) => delete_in(own, account),
            Err(e) => tracing::warn!("couldn't keep {account} for every build of Trek: {e:#}"),
        }
    }
    found
}

/// Save `value` as `account` in `shared`; what older builds kept of it under their own goes.
pub fn write_layered(
    shared: &dyn Store,
    own: &dyn Store,
    account: &str,
    value: &str,
) -> anyhow::Result<()> {
    anyhow::ensure!(follows_builds(account), "{account} stays with this build");
    shared.add(account, value)?;
    if own
        .accounts()
        .is_none_or(|a| (0..SLOTS).any(|n| a.contains(&slot_account(account, n))))
    {
        delete_in(own, account);
    }
    Ok(())
}

/// Delete `account` from both; a locked item an older build saved stays (it reads as locked).
pub fn delete_layered(shared: &dyn Store, own: &dyn Store, account: &str) {
    let _ = shared.delete(account);
    delete_in(own, account);
}

/// Move back to `own` what `shared` holds that doesn't [`follows_builds`] (a provider's API key,
/// say, which a build of this change, before it was narrowed, kept for every build): the build's
/// own copy wins when one reads, else the shared one is saved as the build's own. Each goes from
/// `shared` once it's safely saved; those that couldn't be saved stay, and are returned.
pub fn reclaim_in(shared: &dyn Store, own: &dyn Store) -> Vec<String> {
    let mut stranded = Vec::new();
    for account in shared.accounts().unwrap_or_default() {
        if follows_builds(&account) {
            continue;
        }
        let kept = match shared.read(&account, Access::Quiet) {
            Read::Value(v) if !v.is_empty() => match read_in(own, &account, Access::Quiet) {
                Lookup::Found(_) => Ok(()),
                _ => write_in(own, &account, &v),
            },
            _ => Ok(()),
        };
        match kept {
            Ok(()) => {
                if let Err(e) = shared.delete(&account) {
                    tracing::warn!("couldn't take {account} out of every build's store: {e:#}");
                }
            }
            Err(e) => {
                tracing::warn!("couldn't move {account} back to this build: {e:#}");
                stranded.push(account);
            }
        }
    }
    stranded
}

// ---------- the process's store ----------

/// Accounts the last read found locked (for Settings to say so without reading again).
static LOCKED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn locked_set() -> MutexGuard<'static, BTreeSet<String>> {
    LOCKED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn noted(account: &str, found: Lookup) -> Lookup {
    if found.is_locked() {
        locked_set().insert(account.to_string());
    } else {
        locked_set().remove(account);
    }
    found
}

/// The stores `account` lives in: the build's own, and (on macOS, and in an isolated process
/// that stands for it) the one every build reads, for an account that [`follows_builds`].
fn with_stores<T>(account: &str, f: impl FnOnce(&dyn Store, Option<&dyn Store>) -> T) -> T {
    let own: &dyn Store = if crate::paths::isolated() {
        &memory::Memory::OWN
    } else {
        &platform::Platform(SERVICE)
    };
    match every_builds_store() {
        Some(shared) if follows_builds(account) => f(own, Some(shared)),
        Some(shared) => {
            reclaim(shared, own);
            f(own, None)
        }
        None => f(own, None),
    }
}

/// The store every build reads, where there is one (macOS, and an isolated process standing
/// for it).
fn every_builds_store() -> Option<&'static dyn Store> {
    if crate::paths::isolated() {
        return Some(&memory::Memory::SHARED);
    }
    #[cfg(target_os = "macos")]
    {
        static SHARED: platform::Shared = platform::Shared(SHARED_SERVICE);
        Some(&SHARED)
    }
    #[cfg(not(target_os = "macos"))]
    None
}

/// What [`reclaim_in`] couldn't move back: read from where it is until it can.
static STRANDED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn stranded() -> MutexGuard<'static, BTreeSet<String>> {
    STRANDED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Before the first secret that stays with the build is used, move back any the shared store
/// holds: once a run on macOS (listing it is one call), every time in an isolated process
/// (tests plant them as they go, and memory is cheap).
fn reclaim(shared: &dyn Store, own: &dyn Store) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let run = || {
        let left = reclaim_in(shared, own);
        let mut stranded = stranded();
        stranded.clear();
        stranded.extend(left);
    };
    if crate::paths::isolated() {
        run();
    } else {
        ONCE.call_once(run);
    }
}

fn read_with(account: &str, access: Access) -> Lookup {
    with_stores(account, |own, shared| match shared {
        Some(shared) => read_layered(shared, own, account, access),
        None => match read_in(own, account, access) {
            // One that couldn't be moved back reads from where it is.
            Lookup::Missing if stranded().contains(account) => {
                match every_builds_store().map(|s| s.read(account, Access::Quiet)) {
                    Some(Read::Value(v)) if !v.is_empty() => Lookup::Found(v),
                    _ => Lookup::Missing,
                }
            }
            found => found,
        },
    })
}

/// Read `account` without ever prompting.
pub fn read(account: &str) -> Lookup {
    noted(account, read_with(account, Access::Quiet))
}

/// Read `account`, letting macOS ask the user for a locked one. Only for a user's explicit
/// action, after Trek has said a prompt is coming; it blocks until they answer, so call it off
/// the main thread.
pub fn unlock(account: &str) -> Lookup {
    noted(account, read_with(account, Access::Ask))
}

pub fn write(account: &str, value: &str) -> anyhow::Result<()> {
    with_stores(account, |own, shared| match shared {
        Some(shared) => write_layered(shared, own, account, value),
        None => write_in(own, account, value),
    })?;
    locked_set().remove(account);
    Ok(())
}

pub fn delete(account: &str) -> anyhow::Result<()> {
    with_stores(account, |own, shared| match shared {
        Some(shared) => delete_layered(shared, own, account),
        None => delete_in(own, account),
    });
    if stranded().remove(account)
        && let Some(shared) = every_builds_store()
    {
        let _ = shared.delete(account);
    }
    noted(account, read_with(account, Access::Quiet));
    Ok(())
}

/// Every account saved under [`SERVICE`] (their names only, never a prompt): the Keychain lists
/// them, as does an isolated process's memory; `None` where the store can't list (Windows'
/// Credential Manager, Linux's secret service), so a caller names what it knows of instead.
pub fn accounts() -> Option<Vec<String>> {
    // An MCP connection's name, so both stores come.
    with_stores(SHARED_PREFIXES[0], |own, shared| {
        let mut all = own.accounts()?;
        all.extend(shared.and_then(|s| s.accounts()).unwrap_or_default());
        Some(all.into_iter().collect())
    })
}

/// Whether the last read of `account` found it locked.
pub fn is_locked(account: &str) -> bool {
    locked_set().contains(account)
}

/// The accounts reads have found locked, for an "Allow access" that unlocks them all.
pub fn locked() -> Vec<String> {
    locked_set().iter().cloned().collect()
}

/// Unlock every account found locked (one macOS prompt each, unless the user picks Always
/// Allow); how many of them read now. Off the main thread, as [`unlock`].
pub fn unlock_all() -> usize {
    locked()
        .iter()
        .filter(|a| matches!(unlock(a), Lookup::Found(_)))
        .count()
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
    /// What stands for the items every build reads (`SHARED_SERVICE`).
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

    /// Put `value` in the shared store as a build of this change did before it was narrowed,
    /// past the check that now refuses names that stay with the build.
    #[cfg(test)]
    pub(super) fn plant_shared(account: &str, value: &str) {
        shared()
            .get_or_insert_default()
            .insert(account.to_string(), Item::Ours(value.to_string()));
    }

    /// One of the two: the build's own items, or every build's.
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
            match self.items().iter().flatten().find(|(k, _)| *k == account) {
                None => Read::Missing,
                Some((_, Item::Ours(v))) => Read::Value(v.clone()),
                // Asking stands for the user allowing it.
                Some((_, Item::Theirs(v))) if access == Access::Ask => Read::Value(v.clone()),
                Some((_, Item::Theirs(_))) => Read::Locked,
            }
        }

        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            let mut items = self.items();
            let items = items.get_or_insert_default();
            // The shared store replaces (as `security add-generic-password -U`); a build's own
            // refuses, as SecItemAdd does.
            anyhow::ensure!(self.shared || !items.contains_key(account), "already saved");
            anyhow::ensure!(
                !self.shared || super::follows_builds(account),
                "{account} stays with this build"
            );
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
            let mut items = self.items();
            match items.get_or_insert_default().get_mut(account) {
                Some(Item::Ours(v) | Item::Theirs(v)) => *v = value.to_string(),
                None => anyhow::bail!("not saved"),
            }
            Ok(())
        }
    }
}

/// In an isolated process, stand for Trek after an update (or a switch of channel): every item
/// this build saved under its own service is now another build's, locked; what's kept for every
/// build reads as before. Only the accounts that start with `prefix` (tests run side by side in
/// one process). Does nothing outside one.
pub fn simulate_new_build(prefix: &str) {
    if crate::paths::isolated() {
        for (account, item) in memory::items().get_or_insert_default().iter_mut() {
            if let memory::Item::Ours(v) = item
                && account.starts_with(prefix)
            {
                *item = memory::Item::Theirs(std::mem::take(v));
            }
        }
        locked_set().retain(|a| !a.starts_with(prefix));
    }
}

/// In an isolated process, save `value` as `account` the way another build of Trek would have:
/// it reads as locked until unlocked. Does nothing outside one.
pub fn plant_locked(account: &str, value: &str) {
    if crate::paths::isolated() {
        memory::items()
            .get_or_insert_default()
            .insert(account.to_string(), memory::Item::Theirs(value.to_string()));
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
    /// The items every build of Trek reads (`SHARED_SERVICE`), saved and read through Apple's
    /// `/usr/bin/security`: the item is that tool's (partition `apple-tool:`), so it reads
    /// without a prompt whichever build of Trek runs the tool. Values go to it on its standard
    /// input (`security -i`), never on a command line other programs can see, and are kept as
    /// base64, which `find-generic-password -w` prints as it is (it prints other bytes as hex).
    pub(super) struct Shared(pub &'static str);

    const TOOL: &str = "/usr/bin/security";

    /// `s` as one quoted word for `security -i`.
    fn quoted(s: &str) -> String {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    }

    /// What the tool said, without the value.
    fn said(out: &std::process::Output) -> String {
        String::from_utf8_lossy(&out.stderr).trim().to_string()
    }

    /// errSecItemNotFound's exit status.
    const NOT_FOUND: i32 = 44;

    impl Store for Shared {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            // Names are no secret: listed through Security.framework, as Trek's own are.
            Platform(self.0).accounts()
        }

        fn read(&self, account: &str, _: Access) -> Read {
            if account.contains('\n') {
                return Read::Missing;
            }
            let out = match crate::procs::command(TOOL)
                .args(["find-generic-password", "-s", self.0, "-a", account, "-w"])
                .stdin(std::process::Stdio::null())
                .output()
            {
                Ok(out) => out,
                Err(e) => {
                    tracing::warn!("couldn't run {TOOL} to read {account}: {e}");
                    return Read::Missing;
                }
            };
            if !out.status.success() {
                if out.status.code() != Some(NOT_FOUND) {
                    tracing::warn!("{TOOL} couldn't read {account}: {}", said(&out));
                }
                return Read::Missing;
            }
            let text = String::from_utf8_lossy(&out.stdout);
            use base64::Engine as _;
            match base64::engine::general_purpose::STANDARD
                .decode(text.trim_end_matches(['\n', '\r']))
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
            {
                Some(v) => Read::Value(v),
                None => {
                    tracing::warn!("{account}'s saved value isn't Trek's to read");
                    Read::Missing
                }
            }
        }

        fn add(&self, account: &str, value: &str) -> anyhow::Result<()> {
            use std::io::Write as _;
            anyhow::ensure!(!account.contains('\n'), "a name on two lines");
            anyhow::ensure!(
                super::follows_builds(account),
                "{account} stays with this build"
            );
            use base64::Engine as _;
            let value = base64::engine::general_purpose::STANDARD.encode(value);
            let mut child = crate::procs::command(TOOL)
                .arg("-i")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()?;
            let line = format!(
                "add-generic-password -U -s {} -a {} -w {}\n",
                quoted(self.0),
                quoted(account),
                quoted(&value)
            );
            let wrote = child.stdin.take().map(|mut i| i.write_all(line.as_bytes()));
            let out = child.wait_with_output()?;
            anyhow::ensure!(
                matches!(wrote, Some(Ok(()))) && out.status.success(),
                "the Keychain didn't take {account}: {}",
                said(&out)
            );
            Ok(())
        }

        fn delete(&self, account: &str) -> anyhow::Result<()> {
            let out = crate::procs::command(TOOL)
                .args(["delete-generic-password", "-s", self.0, "-a", account])
                .stdin(std::process::Stdio::null())
                .output()?;
            anyhow::ensure!(out.status.success(), "{}", said(&out));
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

    /// The store of one service (`SERVICE`).
    pub(super) struct Platform(pub &'static str);

    impl Store for Platform {
        fn accounts(&self) -> Option<BTreeSet<String>> {
            None
        }

        fn read(&self, account: &str, _: Access) -> Read {
            match keyring::Entry::new(self.0, account).and_then(|e| e.get_password()) {
                Ok(v) => Read::Value(v),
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
/// but not readable now. Anything else is treated as nothing to read.
pub fn classify(status: i32) -> Read {
    match status {
        -25300 => Read::Missing,
        -25293 | -25308 | -128 => Read::Locked,
        other => {
            tracing::warn!("keychain read failed with status {other}");
            Read::Missing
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
        /// Trek updated (or switched channel): what this build saved is another build's now.
        fn new_build(&self) {
            for item in self.items.borrow_mut().values_mut() {
                item.1 = true;
            }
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

    /// The bug: Trek is signed without an Apple team, so macOS ties a Keychain item to the
    /// build that saved it, and the next build (an update, nightly to stable) found every
    /// sign-in locked. Saved for every build, it reads after the update as before, quietly.
    #[test]
    fn a_new_build_reads_what_the_old_build_saved_without_a_prompt() {
        let sign_in = r#"1
{"access":"a-1","refresh":"r-1"}"#;
        // Before: each build's own item.
        let own = Fake::default();
        write_in(&own, "mcp-oauth:posthog", sign_in).unwrap();
        own.new_build();
        assert_eq!(
            read_in(&own, "mcp-oauth:posthog", Access::Quiet),
            Lookup::Locked
        );

        // Now: kept where every build reads it.
        let (shared, own) = (Fake::default(), Fake::default());
        write_layered(&shared, &own, "mcp-oauth:posthog", sign_in).unwrap();
        own.new_build();
        assert_eq!(
            read_layered(&shared, &own, "mcp-oauth:posthog", Access::Quiet),
            Lookup::Found(sign_in.into())
        );
        // And again after the next one, and back the other way.
        own.new_build();
        assert_eq!(
            read_layered(&shared, &own, "mcp-oauth:posthog", Access::Quiet),
            Lookup::Found(sign_in.into())
        );
        assert_eq!(own.prompts.get() + shared.prompts.get(), 0);
        assert!(own.names().is_empty(), "nothing tied to one build");
    }

    #[test]
    fn what_an_older_build_saved_moves_over_the_first_time_it_reads() {
        let key = "mcp-env:brave:BRAVE_API_KEY";
        let (shared, own) = (Fake::default(), Fake::default().ours(key, "sk-1"));
        assert_eq!(
            read_layered(&shared, &own, key, Access::Quiet),
            Lookup::Found("sk-1".into())
        );
        assert_eq!(shared.names(), [key]);
        assert!(own.names().is_empty(), "the old item went");
        own.new_build();
        assert_eq!(
            read_layered(&shared, &own, key, Access::Quiet),
            Lookup::Found("sk-1".into())
        );
    }

    #[test]
    fn a_locked_older_item_moves_over_after_allow_access_and_never_asks_again() {
        let shared = Fake::default();
        let own = Fake {
            allow: true,
            ..Fake::default()
        }
        .theirs("mcp-oauth:sentry", "1\nkept");
        assert_eq!(
            read_layered(&shared, &own, "mcp-oauth:sentry", Access::Quiet),
            Lookup::Locked
        );
        assert_eq!(own.prompts.get(), 0);
        assert_eq!(
            read_layered(&shared, &own, "mcp-oauth:sentry", Access::Ask),
            Lookup::Found("1\nkept".into())
        );
        assert_eq!(own.prompts.get(), 1);
        assert_eq!(shared.names(), ["mcp-oauth:sentry"]);
        // The locked item can't be deleted, only emptied: it holds nothing now.
        assert_eq!(own.items.borrow()["mcp-oauth:sentry"].0, "");
        own.new_build();
        assert_eq!(
            read_layered(&shared, &own, "mcp-oauth:sentry", Access::Ask),
            Lookup::Found("1\nkept".into())
        );
        assert_eq!(own.prompts.get(), 1, "asked once, ever");
    }

    #[test]
    fn saving_again_replaces_and_deleting_deletes_everywhere() {
        let x = "mcp-header:x:authorization";
        let (shared, own) = (Fake::default(), Fake::default().ours(x, "old"));
        write_layered(&shared, &own, x, "new").unwrap();
        write_layered(&shared, &own, x, "newer").unwrap();
        assert!(own.names().is_empty());
        assert_eq!(
            read_layered(&shared, &own, x, Access::Quiet),
            Lookup::Found("newer".into())
        );
        delete_layered(&shared, &own, x);
        assert_eq!(
            read_layered(&shared, &own, x, Access::Quiet),
            Lookup::Missing
        );
        assert!(shared.names().is_empty());
    }

    /// Only an MCP connection's credentials are every build's. Each name is built the way the
    /// code that saves it builds it, so a renamed prefix can't slip one across.
    #[test]
    fn only_mcp_connections_credentials_follow_builds() {
        use crate::settings::secrets;
        for a in [
            secrets::mcp_sign_in_account("posthog", 0),
            secrets::mcp_sign_in_account("posthog", 1),
            secrets::mcp_account("github", "Authorization"),
            secrets::mcp_env_account("brave", "BRAVE_API_KEY"),
            secrets::oauth_client_account("google"),
        ] {
            assert!(follows_builds(&a), "{a}");
        }
        let providers = crate::catalog::DIRECT_PROVIDERS
            .iter()
            .map(|p| p.id.to_string());
        for a in providers.chain([
            "anthropic".into(),
            "openai".into(),
            "anthropic-workspace".into(),
            "mcp".into(),
            "my-mcp-oauth:x".into(),
            crate::registry::secret_account("a", "B"),
            crate::bots::secret_account("t"),
            BROWSER_PASSWORDS_KEY.into(),
            crate::plugins::grant::KEY_ACCOUNT.into(),
            "passkey abc".into(),
        ]) {
            assert!(!follows_builds(&a), "{a} stays with its build");
        }
    }

    /// Secrets agents name by reference, providers' tokens and the audit chain never go where an
    /// agent's shell reads: neither list can grow into the other, and every shared store refuses
    /// them, as it refuses an AI provider's key.
    #[test]
    fn secrets_and_provider_tokens_never_land_in_the_shared_store() {
        for build_only in BUILD_ONLY_PREFIXES {
            for shared in SHARED_PREFIXES {
                assert!(
                    !shared.starts_with(build_only) && !build_only.starts_with(shared),
                    "{shared} and {build_only} overlap"
                );
            }
        }
        for account in [
            "ref:GITHUB_TOKEN",
            "ref:op-service-account",
            "provider-token:1password",
            "provider-token:bitwarden-secrets",
            "provider-token:link",
            "provider-token:shop",
            "audit:connections",
        ] {
            assert!(!follows_builds(account), "{account} stays with its build");
            let (shared, own) = (Fake::default(), Fake::default());
            assert!(
                write_layered(&shared, &own, account, "v").is_err(),
                "{account}"
            );
            assert!(shared.names().is_empty(), "{account}");
            assert!(
                memory::Memory::SHARED.add(account, "v").is_err(),
                "{account} refused by the shared store"
            );
            #[cfg(target_os = "macos")]
            assert!(
                platform::Shared("dev.trek.Trek.never")
                    .add(account, "v")
                    .is_err(),
                "{account} refused before the tool runs"
            );
        }
        // A value saved under one, read layered, stays in the build's own store.
        let (shared, own) = (Fake::default(), Fake::default().ours("ref:X", "v"));
        assert_eq!(
            read_layered(&shared, &own, "ref:X", Access::Quiet),
            Lookup::Found("v".into())
        );
        assert!(shared.names().is_empty(), "not moved over");
    }

    /// A provider's API key can't land in the store every build reads, by any path: the layered
    /// calls keep it in the build's own, and the shared stores refuse it.
    #[test]
    fn a_provider_key_never_lands_in_the_shared_store() {
        let (shared, own) = (Fake::default(), Fake::default());
        assert!(write_layered(&shared, &own, "anthropic", "sk-1").is_err());
        assert!(shared.names().is_empty() && own.names().is_empty());
        let own = Fake::default().ours("openai", "sk-2");
        assert_eq!(
            read_layered(&shared, &own, "openai", Access::Quiet),
            Lookup::Found("sk-2".into())
        );
        assert!(shared.names().is_empty(), "not moved over");
        assert_eq!(own.names(), ["openai"]);
        assert!(memory::Memory::SHARED.add("anthropic", "sk-1").is_err());
        #[cfg(target_os = "macos")]
        assert!(
            platform::Shared("dev.trek.Trek.never")
                .add("anthropic", "sk-1")
                .is_err(),
            "refused before the tool runs"
        );

        // Through the process's store, the way Settings saves one.
        assert!(crate::paths::isolated());
        let provider = format!("provider-{}", uuid::Uuid::new_v4());
        crate::settings::secrets::set_api_key(&provider, "sk-3").unwrap();
        let in_shared = || {
            memory::Memory::SHARED
                .accounts()
                .unwrap()
                .contains(&provider)
        };
        assert!(!in_shared());
        // After an update it's locked: one Allow access, as before.
        simulate_new_build(&provider);
        assert_eq!(read(&provider), Lookup::Locked);
        assert_eq!(unlock(&provider), Lookup::Found("sk-3".into()));
        assert!(!in_shared(), "unlocking doesn't move it either");
        delete(&provider).unwrap();
    }

    /// A build of this change kept everything for every build before it was narrowed: an MCP
    /// sign-in it saved there still reads, quietly; a provider's key it saved there moves back
    /// to the build's own and goes from the shared store.
    #[test]
    fn what_the_wider_build_kept_for_every_build_still_reads() {
        assert!(crate::paths::isolated());
        let id = uuid::Uuid::new_v4();
        let sign_in = format!("mcp-oauth:wider-{id}");
        let provider = format!("provider-wider-{id}");
        memory::plant_shared(&sign_in, "1\n{\"access\":\"a\"}");
        memory::plant_shared(&provider, "sk-wider");
        assert_eq!(
            read(&sign_in),
            Lookup::Found("1\n{\"access\":\"a\"}".into())
        );
        assert_eq!(read(&provider), Lookup::Found("sk-wider".into()));
        let shared = memory::Memory::SHARED.accounts().unwrap();
        assert!(shared.contains(&sign_in), "the sign-in stays every build's");
        assert!(!shared.contains(&provider), "the key moved back");
        assert_eq!(
            memory::Memory::OWN.read(&provider, Access::Quiet),
            Read::Value("sk-wider".into())
        );
        simulate_new_build(&sign_in);
        assert_eq!(
            read(&sign_in),
            Lookup::Found("1\n{\"access\":\"a\"}".into())
        );
        let _ = delete(&sign_in);
        let _ = delete(&provider);
    }

    #[test]
    fn reclaiming_keeps_the_builds_newer_copy_and_saves_beside_a_locked_one() {
        let shared = Fake::default()
            .ours("mcp-oauth:p", "kept")
            .ours("anthropic", "old")
            .ours("openai", "moved");
        let own = Fake::default()
            .ours("anthropic", "newer")
            .theirs("openai", "locked");
        assert!(reclaim_in(&shared, &own).is_empty());
        assert_eq!(shared.names(), ["mcp-oauth:p"]);
        assert_eq!(
            read_in(&own, "anthropic", Access::Quiet),
            Lookup::Found("newer".into())
        );
        assert_eq!(
            read_in(&own, "openai", Access::Quiet),
            Lookup::Found("moved".into()),
            "beside the locked item, in the next slot"
        );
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
        assert_eq!(classify(-50), Read::Missing);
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
        // Moved to where every build reads it: still there after an update.
        simulate_new_build(&account);
        assert_eq!(read(&account), Lookup::Found("from-before".into()));
        write(&account, "new").unwrap();
        simulate_new_build(&account);
        assert_eq!(read(&account), Lookup::Found("new".into()));
        delete(&account).unwrap();
        assert_eq!(read(&account), Lookup::Locked, "the planted item stays");
    }

    /// The real login keychain, under a service of the test's own: what the shared store saves
    /// reads back through `/usr/bin/security` without a prompt, from any program (as it will
    /// from every later build of Trek). Run by hand: `cargo test -p trek-core keychain -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "uses the login keychain (a throwaway service), run by hand"]
    fn the_shared_store_round_trips_through_the_security_tool() {
        const TEST_SERVICE: &str = "dev.trek.Trek.sharedtest";
        let kc = platform::Shared(TEST_SERVICE);
        let _ = kc.delete("mcp-oauth:probe \"q\"");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let kc = platform::Shared(TEST_SERVICE);
            let value = "2\n{\"access\":\"ä-1\"} with spaces";
            kc.add("mcp-oauth:probe \"q\"", value).unwrap();
            kc.add("mcp-oauth:probe \"q\"", value).unwrap();
            let read = kc.read("mcp-oauth:probe \"q\"", Access::Quiet);
            let names = kc.accounts();
            kc.delete("mcp-oauth:probe \"q\"").unwrap();
            let gone = kc.read("mcp-oauth:probe \"q\"", Access::Quiet);
            let _ = tx.send((read, names, gone, value));
        });
        let (read, names, gone, value) = rx
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("a keychain call waited for the user: it prompted");
        assert_eq!(read, Read::Value(value.into()));
        assert!(names.unwrap().contains("mcp-oauth:probe \"q\""));
        assert_eq!(gone, Read::Missing);
    }
}
