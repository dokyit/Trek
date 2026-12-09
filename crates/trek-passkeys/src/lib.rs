//! Trek's own passkey authenticator, for the Browser on a Mac.
//!
//! WebKit gives a page passkeys only in an app that carries Apple's managed web-browser
//! entitlement, which needs an Apple-issued provisioning profile; Trek, signed with its own
//! certificate, can't have it, and `navigator.credentials` there fails every request. So the
//! Browser answers those requests itself: the page's request goes over a narrow bridge to native
//! code (`trek-app`'s `panels/browser/passkeys.rs`), which takes the page's origin from WebKit,
//! checks the request against it here ([`ceremony::parse`], [`rp`]), asks the user, and has an
//! [`Authenticator`] verify them (Touch ID) and sign with a key that never leaves the Mac's
//! Secure Enclave.
//!
//! These passkeys are Trek's: they are not the ones in iCloud Keychain or a password manager, and
//! they stay on this computer ([`store`]). A site gets one when the user adds a passkey to their
//! account from Trek's Browser, and takes it at sign-in from then on.
//!
//! The Browser also keeps passwords ([`vault`]: sealed in the data folder under a key in the
//! system's secret store) and reads other managers' exports ([`import`]): passwords from all of
//! them, passkeys with their private keys from Bitwarden's JSON, the one export that has them.
//! An imported passkey's key can't go into the Secure Enclave (it holds only keys it made), so
//! it is kept in the login Keychain, and Touch ID or the password comes before every use.
//!
//! What is here needs no web view and is tested against the specifications' own vectors: the
//! rpId and origin rules ([`rp`]), CBOR and COSE ([`cbor`], [`wire`]), `clientDataJSON` and the
//! authenticator data ([`wire`]), and the two ceremonies end to end as a relying party checks
//! them ([`ceremony`]).

pub mod cbor;
pub mod ceremony;
#[cfg(target_os = "macos")]
mod enclave;
pub mod import;
pub mod keys;
pub mod rp;
pub mod store;
pub mod vault;
pub mod wire;

pub use ceremony::{Create, Error, Get, Request, parse};
pub use keys::{Authenticator, KeyError, platform, set_stand_in};
pub use rp::Origin;
pub use store::{Passkey, Store};

/// Where a passkey's key is kept, in words, for the list in Settings.
pub fn kept_in(passkey: &Passkey) -> &'static str {
    match passkey.key.split_once(':').map(|(kind, _)| kind) {
        Some("se") => "Secure Enclave",
        Some("keychain") if passkey.imported_from.is_some() => "Keychain (imported)",
        Some("keychain") => "Keychain",
        Some("plain") => "Test profile",
        _ => "Unknown",
    }
}

/// Delete passkey `id` from `store`, and what's kept for its key. The site still lists it until
/// it's removed from the account there.
pub fn delete(store: &Store, id: &str) -> Result<Option<Passkey>, String> {
    let removed = store.remove(id)?;
    if let (Some(passkey), Some(auth)) = (&removed, platform()) {
        auth.forget(&passkey.key);
    }
    Ok(removed)
}

/// What importing passkeys did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PasskeysMerged {
    pub added: usize,
    /// Trek has a passkey with that credential, or one for that account on that site, already:
    /// the one it has stays.
    pub already: usize,
    /// The key couldn't be kept (the Keychain refused it).
    pub failed: usize,
}

/// Keep passkeys read from an export (`import::read`), from manager `source`. The user was
/// verified for the import as a whole ([`Authenticator::verify`]); each key goes to `auth`'s
/// keeping for imported keys ([`Authenticator::import`]).
pub fn import_passkeys(
    passkeys: &[import::Passkey],
    source: &str,
    auth: &dyn Authenticator,
    store: &Store,
    now: u64,
) -> Result<PasskeysMerged, String> {
    let mut merged = PasskeysMerged::default();
    for p in passkeys {
        let id = wire::b64(&p.credential_id);
        let user_handle = wire::b64(&p.user_handle);
        let kept = store.for_site(&p.rp_id)?;
        if kept
            .iter()
            .any(|k| k.id == id || (!user_handle.is_empty() && k.user_handle == user_handle))
        {
            merged.already += 1;
            continue;
        }
        let key = match auth.import(&p.pkcs8) {
            Ok(key) => key,
            Err(e) => {
                tracing::warn!("passkeys: an imported key couldn't be kept: {e:?}");
                merged.failed += 1;
                continue;
            }
        };
        let passkey = Passkey {
            id,
            rp_id: p.rp_id.clone(),
            rp_name: p.rp_name.clone(),
            user_handle,
            user_name: p.user_name.clone(),
            user_display_name: p.user_display_name.clone(),
            public_key: wire::b64(&key.point),
            key: key.handle.clone(),
            created: p.created.unwrap_or(now),
            last_used: None,
            counter: p.counter,
            imported_from: Some(source.to_string()),
            extra: Default::default(),
        };
        if let Err(e) = store.add(passkey) {
            auth.forget(&key.handle);
            return Err(e);
        }
        merged.added += 1;
    }
    Ok(merged)
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
