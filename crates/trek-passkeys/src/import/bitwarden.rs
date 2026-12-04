//! Bitwarden's JSON export (`bitwarden/clients`, `libs/tools/export-vault-core`): the one export
//! of any password manager that carries passkeys with their private keys.
//!
//! - Unencrypted: `{"encrypted": false, "folders": [...], "items": [...]}`; a login (`type` 1)
//!   has `login.uris[].uri`, `username`, `password` and `fido2Credentials[]`, each passkey's
//!   `keyValue` its P-256 key as PKCS#8 (base64url), `credentialId` a GUID (16 bytes, written
//!   8-4-4-4-12) or `b64.` and base64url, `userHandle` base64url, `counter` a number in a string.
//! - Password protected: `{"encrypted": true, "passwordProtected": true, "salt", "kdfType",
//!   "kdfIterations", "kdfMemory", "kdfParallelism", "encKeyValidation_DO_NOT_EDIT", "data"}`.
//!   The key is PBKDF2-SHA256 (`kdfType` 0) or Argon2id (1, over the salt's SHA-256) of the
//!   password with the salt's text as it is, stretched by HKDF-Expand-SHA256 into an AES key
//!   (`"enc"`) and an HMAC key (`"mac"`); `data` is the unencrypted export as an EncString,
//!   `2.<iv>|<ciphertext>|<mac>`: AES-256-CBC, with HMAC-SHA256 over iv ‖ ciphertext checked
//!   (in constant time) before anything is decrypted.
//! - Account restricted (`encrypted` with no `passwordProtected`): encrypted with the account's
//!   own key, which only Bitwarden can read.

use super::{ImportError, Imported, Passkey, Skip, Source};
use crate::wire::unb64;
use base64::Engine as _;
use serde_json::Value;
use zeroize::Zeroizing;

/// Bitwarden's own bounds on an export's KDF (`password-protected-kdf-config.ts`): a file
/// asking for more is refused before any work, as a file asking for an hour of PBKDF2 or a
/// gigabyte and more of memory would otherwise get it.
const PBKDF2_ITERATIONS: std::ops::RangeInclusive<u64> = 5_000..=2_000_000;
const ARGON2_ITERATIONS: std::ops::RangeInclusive<u64> = 2..=10;
const ARGON2_MEMORY_MIB: std::ops::RangeInclusive<u64> = 16..=1024;
const ARGON2_PARALLELISM: std::ops::RangeInclusive<u64> = 1..=16;

fn malformed(what: &str) -> ImportError {
    ImportError::Malformed(what.to_string())
}

pub(super) fn read(text: &str, password: Option<&str>) -> Result<Imported, ImportError> {
    // serde_json's own errors quote what they found ("invalid type: string \"…\""), which could
    // be a password: only its position is said.
    let doc: Value = serde_json::from_str(text).map_err(|e| {
        ImportError::Malformed(format!(
            "it isn't valid JSON (line {}, column {})",
            e.line(),
            e.column()
        ))
    })?;
    read_value(&doc, password)
}

fn read_value(doc: &Value, password: Option<&str>) -> Result<Imported, ImportError> {
    let Some(obj) = doc.as_object() else {
        return Err(ImportError::Unrecognized);
    };
    match obj.get("encrypted").and_then(Value::as_bool) {
        Some(true) if obj.get("passwordProtected").and_then(Value::as_bool) == Some(true) => {
            let password = password.ok_or(ImportError::NeedsPassword)?;
            let plain = decrypt_export(obj, password)?;
            let inner: Value = serde_json::from_slice(&plain)
                .map_err(|_| malformed("its decrypted contents aren't Bitwarden's JSON"))?;
            // The inner document is the unencrypted export; one that says it is encrypted again
            // is refused rather than followed.
            if inner.get("encrypted").and_then(Value::as_bool) != Some(false) {
                return Err(malformed(
                    "its decrypted contents aren't an unencrypted export",
                ));
            }
            read_value(&inner, None)
        }
        Some(true) => Err(ImportError::AccountRestricted),
        Some(false) => read_items(obj),
        None if obj.contains_key("items") => read_items(obj),
        None => Err(ImportError::Unrecognized),
    }
}

fn read_items(obj: &serde_json::Map<String, Value>) -> Result<Imported, ImportError> {
    let items = obj
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| malformed("it has no list of items"))?;
    let mut out = Imported {
        source: Some(Source::Bitwarden),
        ..Imported::default()
    };
    let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or_default().to_string();
    for item in items {
        let login = match (item.get("type").and_then(Value::as_u64), item.get("login")) {
            (Some(1), Some(login)) if login.is_object() => login,
            _ => {
                out.skip(Skip::NotALogin);
                continue;
            }
        };
        let name = text(item.get("name"));
        let uris: Vec<String> = login
            .get("uris")
            .and_then(Value::as_array)
            .map(|u| {
                u.iter()
                    .filter_map(|u| u.get("uri").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        // The first address that is a web page's.
        let url = uris
            .iter()
            .find(|u| super::web_origin(u).is_some())
            .cloned()
            .unwrap_or_default();
        let password = Zeroizing::new(text(login.get("password")));
        let creds = login.get("fido2Credentials").and_then(Value::as_array);
        if !password.is_empty() {
            let note = Zeroizing::new(text(item.get("notes")));
            out.take_password(&url, &text(login.get("username")), &password, &name, &note);
        } else if creds.is_none_or(|c| c.is_empty()) {
            // A login that holds neither (only a one-time code, say).
            out.skip(Skip::NoPassword);
        }
        for cred in creds.into_iter().flatten() {
            if out.full() {
                out.skip(Skip::OverLimit);
                continue;
            }
            match passkey(cred) {
                Some(p) => out.passkeys.push(p),
                None => out.skip(Skip::UnusablePasskey),
            }
        }
    }
    Ok(out)
}

/// A passkey from one of a login's `fido2Credentials`, or `None` when it isn't one Trek can
/// use: an algorithm or curve other than ECDSA P-256, a key that doesn't read as one, a site
/// that isn't a domain.
fn passkey(cred: &Value) -> Option<Passkey> {
    let field = |k: &str| cred.get(k).and_then(Value::as_str).unwrap_or_default();
    let key_type = field("keyType");
    if !(key_type.is_empty() || key_type == "public-key")
        || field("keyAlgorithm") != "ECDSA"
        || field("keyCurve") != "P-256"
    {
        return None;
    }
    let rp_id = field("rpId").to_ascii_lowercase();
    if !valid_rp_id(&rp_id) {
        return None;
    }
    let credential_id = credential_id(field("credentialId"))?;
    let pkcs8 = Zeroizing::new(unb64(field("keyValue").trim_end_matches('='))?);
    if pkcs8.len() > 512 || !crate::keys::readable_p256(&pkcs8) {
        return None;
    }
    let user_handle = match field("userHandle") {
        "" => vec![],
        h => unb64(h.trim_end_matches('='))?,
    };
    if user_handle.len() > 64 || credential_id.len() > 1023 {
        return None;
    }
    let short = |s: &str| super::one_line(super::clip(s, 256));
    Some(Passkey {
        credential_id,
        rp_id,
        rp_name: short(field("rpName")),
        user_handle,
        user_name: short(field("userName")),
        user_display_name: short(field("userDisplayName")),
        pkcs8,
        counter: field("counter").trim().parse().unwrap_or(0),
        created: iso_seconds(field("creationDate")),
    })
}

/// A relying party id: a domain, lower case, that isn't a public suffix; or `localhost`, which
/// pages on this computer use as browsers allow (Trek makes passkeys for it too).
pub(crate) fn valid_rp_id(rp_id: &str) -> bool {
    let origin = crate::rp::Origin::new("https", rp_id, 0);
    crate::rp::relying_party(&origin, None).is_ok()
        && (crate::rp::registrable(rp_id) || rp_id == "localhost")
}

/// A credential id as Bitwarden writes it: `b64.` and base64url, or a GUID's 16 bytes.
fn credential_id(text: &str) -> Option<Vec<u8>> {
    if let Some(b64) = text.strip_prefix("b64.") {
        return unb64(b64.trim_end_matches('=')).filter(|id| !id.is_empty());
    }
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    let dashes = text.chars().filter(|c| *c == '-').count();
    if hex.len() != 32 || dashes != 4 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..16)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// `2026-01-31T12:00:00.000Z` as seconds since 1970 (UTC only; `None` for anything else).
fn iso_seconds(text: &str) -> Option<u64> {
    let b = text.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| text.get(r)?.parse::<u64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from 1970 to the date (the civil-from-days algorithm run backwards).
    let (y, m) = if mo <= 2 {
        (y - 1, mo + 9)
    } else {
        (y, mo - 3)
    };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe;
    Some((days.checked_sub(719_468)?) * 86_400 + h * 3600 + mi * 60 + s)
}

/// The 64-byte key (AES ‖ HMAC) for a password-protected export.
fn export_key(
    obj: &serde_json::Map<String, Value>,
    password: &str,
) -> Result<Zeroizing<[u8; 64]>, ImportError> {
    let num = |k: &str| obj.get(k).and_then(Value::as_u64);
    let salt = obj
        .get("salt")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .ok_or_else(|| malformed("its salt is missing"))?;
    let iterations = num("kdfIterations").ok_or_else(|| malformed("its KDF has no iterations"))?;
    let mut master = Zeroizing::new([0u8; 32]);
    match num("kdfType") {
        Some(0) => {
            if !PBKDF2_ITERATIONS.contains(&iterations) {
                return Err(malformed(
                    "its PBKDF2 iterations are outside Bitwarden's bounds",
                ));
            }
            ring::pbkdf2::derive(
                ring::pbkdf2::PBKDF2_HMAC_SHA256,
                std::num::NonZeroU32::new(iterations as u32).expect("in bounds"),
                salt.as_bytes(),
                password.as_bytes(),
                master.as_mut(),
            );
        }
        Some(1) => {
            let memory = num("kdfMemory").ok_or_else(|| malformed("its Argon2 has no memory"))?;
            let lanes =
                num("kdfParallelism").ok_or_else(|| malformed("its Argon2 has no parallelism"))?;
            if !ARGON2_ITERATIONS.contains(&iterations)
                || !ARGON2_MEMORY_MIB.contains(&memory)
                || !ARGON2_PARALLELISM.contains(&lanes)
            {
                return Err(malformed(
                    "its Argon2 settings are outside Bitwarden's bounds",
                ));
            }
            let params = argon2::Params::new(
                (memory * 1024) as u32,
                iterations as u32,
                lanes as u32,
                Some(32),
            )
            .map_err(|_| malformed("its Argon2 settings can't be used"))?;
            let argon =
                argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
            let salt = crate::wire::sha256(salt.as_bytes());
            argon
                .hash_password_into(password.as_bytes(), &salt, master.as_mut())
                .map_err(|_| malformed("its Argon2 settings can't be used"))?;
        }
        _ => return Err(malformed("its KDF isn't one Bitwarden uses")),
    }
    // HKDF-Expand-SHA256 with the master key as the PRK: one block each for "enc" and "mac".
    let prk = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, master.as_ref());
    let mut key = Zeroizing::new([0u8; 64]);
    for (i, info) in [b"enc".as_slice(), b"mac".as_slice()].iter().enumerate() {
        let mut block = info.to_vec();
        block.push(1);
        key[i * 32..i * 32 + 32].copy_from_slice(ring::hmac::sign(&prk, &block).as_ref());
    }
    Ok(key)
}

/// An EncString of type 2 decrypted with `key`: `Err(WrongPassword)` when its MAC doesn't
/// check (the wrong key; or a changed file, which can't be told apart).
pub(super) fn decrypt(enc: &str, key: &[u8; 64]) -> Result<Zeroizing<Vec<u8>>, ImportError> {
    use aes::cipher::{BlockDecryptMut as _, KeyIvInit as _, block_padding::Pkcs7};
    let std64 = base64::engine::general_purpose::STANDARD;
    let body = enc
        .strip_prefix("2.")
        .ok_or_else(|| malformed("it isn't encrypted the way Bitwarden encrypts exports"))?;
    let mut parts = body.split('|');
    let (Some(iv), Some(ct), Some(mac), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(malformed(
            "an encrypted field has the wrong number of parts",
        ));
    };
    let bad = |_| malformed("an encrypted field isn't base64");
    let (iv, ct, mac) = (
        std64.decode(iv).map_err(bad)?,
        std64.decode(ct).map_err(bad)?,
        std64.decode(mac).map_err(bad)?,
    );
    if iv.len() != 16 || mac.len() != 32 || ct.is_empty() || ct.len() % 16 != 0 {
        return Err(malformed("an encrypted field has the wrong sizes"));
    }
    let mac_key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &key[32..]);
    let mut signed = iv.clone();
    signed.extend_from_slice(&ct);
    ring::hmac::verify(&mac_key, &signed, &mac).map_err(|_| ImportError::WrongPassword)?;
    let mut buf = Zeroizing::new(ct);
    let cipher = cbc::Decryptor::<aes::Aes256>::new_from_slices(&key[..32], &iv)
        .map_err(|_| malformed("an encrypted field has the wrong sizes"))?;
    let n = cipher
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|_| malformed("an encrypted field's padding is wrong"))?
        .len();
    buf.truncate(n);
    Ok(buf)
}

fn decrypt_export(
    obj: &serde_json::Map<String, Value>,
    password: &str,
) -> Result<Zeroizing<Vec<u8>>, ImportError> {
    let key = export_key(obj, password)?;
    let field = |k: &str| {
        obj.get(k)
            .and_then(Value::as_str)
            .ok_or_else(|| malformed("it is missing an encrypted part"))
    };
    // The check value first: the wrong password fails here, before the large `data` is touched.
    decrypt(field("encKeyValidation_DO_NOT_EDIT")?, &key)?;
    decrypt(field("data")?, &key)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::fake_secret;
    use super::*;
    use crate::wire::b64;
    use serde_json::json;

    /// A P-256 key as Bitwarden exports it (PKCS#8, base64url), made now.
    pub fn new_key() -> String {
        let doc = ring::signature::EcdsaKeyPair::generate_pkcs8(
            &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            &ring::rand::SystemRandom::new(),
        )
        .unwrap();
        b64(doc.as_ref())
    }

    pub fn export(password: &str, key: &str) -> Value {
        json!({
            "encrypted": false,
            "folders": [],
            "items": [
                {
                    "id": "00000000-0000-4000-8000-000000000001", "type": 1, "name": "Example",
                    "notes": null, "favorite": false, "reprompt": 0,
                    "login": {
                        "username": "alice", "password": password, "totp": null,
                        "uris": [{"uri": "androidapp://com.example", "match": null},
                                 {"uri": "https://www.example.com/login", "match": null}],
                        "fido2Credentials": [{
                            "credentialId": "6f3c1a2e-8b4d-4c5e-9a7f-0123456789ab",
                            "keyType": "public-key", "keyAlgorithm": "ECDSA", "keyCurve": "P-256",
                            "keyValue": key, "rpId": "example.com",
                            "userHandle": b64(b"user-1"), "userName": "alice", "counter": "7",
                            "rpName": "Example", "userDisplayName": "Alice",
                            "discoverable": "true", "creationDate": "2026-01-31T12:00:00.000Z"
                        }]
                    }
                },
                {"id": "2", "type": 2, "name": "A note", "secureNote": {"type": 0}},
                {"id": "3", "type": 1, "name": "Passkey only", "login": {
                    "username": "bob", "password": null, "uris": [],
                    "fido2Credentials": [{
                        "credentialId": format!("b64.{}", b64(&[9u8; 32])),
                        "keyType": "public-key", "keyAlgorithm": "ECDSA", "keyCurve": "P-256",
                        "keyValue": new_key(), "rpId": "login.example.org",
                        "userHandle": b64(b"user-2"), "userName": "bob", "counter": "0",
                        "discoverable": "true", "creationDate": "bad date"
                    }]
                }}
            ]
        })
    }

    /// `doc` encrypted as Bitwarden's password-protected export, with PBKDF2 at its minimum
    /// iterations (the test's speed; the bounds are tested apart).
    pub fn protect(doc: &Value, password: &str) -> Value {
        use aes::cipher::{BlockEncryptMut as _, KeyIvInit as _, block_padding::Pkcs7};
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).unwrap();
        let salt = base64::engine::general_purpose::STANDARD.encode(salt);
        let shell = json!({"salt": salt, "kdfType": 0, "kdfIterations": 5000});
        let key = export_key(shell.as_object().unwrap(), password).unwrap();
        let enc = |plain: &[u8]| {
            let mut iv = [0u8; 16];
            getrandom::fill(&mut iv).unwrap();
            let mut ct = plain.to_vec();
            ct.extend_from_slice(&[0u8; 16]);
            let n = cbc::Encryptor::<aes::Aes256>::new_from_slices(&key[..32], &iv)
                .unwrap()
                .encrypt_padded_mut::<Pkcs7>(&mut ct, plain.len())
                .unwrap()
                .len();
            ct.truncate(n);
            let mut signed = iv.to_vec();
            signed.extend_from_slice(&ct);
            let mac = ring::hmac::sign(
                &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &key[32..]),
                &signed,
            );
            let s = base64::engine::general_purpose::STANDARD;
            format!(
                "2.{}|{}|{}",
                s.encode(iv),
                s.encode(ct),
                s.encode(mac.as_ref())
            )
        };
        json!({
            "encrypted": true, "passwordProtected": true, "salt": salt, "kdfType": 0,
            "kdfIterations": 5000,
            "encKeyValidation_DO_NOT_EDIT": enc(b"6f3c1a2e-0000-4000-8000-000000000000"),
            "data": enc(doc.to_string().as_bytes()),
        })
    }

    #[test]
    fn an_unencrypted_export_gives_its_passwords_and_passkeys() {
        let (pw, key) = (fake_secret("pw"), new_key());
        let got = super::super::read(export(&pw, &key).to_string().as_bytes(), None).unwrap();
        assert_eq!(got.source, Some(Source::Bitwarden));
        assert_eq!(got.passwords.len(), 1);
        let p = &got.passwords[0];
        assert_eq!(p.origin, "https://www.example.com");
        assert_eq!(
            (p.username.as_str(), p.password.as_str()),
            ("alice", pw.as_str())
        );
        assert_eq!(got.passkeys.len(), 2);
        let k = &got.passkeys[0];
        assert_eq!(k.rp_id, "example.com");
        assert_eq!(
            k.credential_id,
            crate::wire::tests::unhex("6f3c1a2e8b4d4c5e9a7f0123456789ab")
        );
        assert_eq!(k.user_handle, b"user-1");
        assert_eq!(k.counter, 7);
        assert_eq!(k.created, Some(1_769_860_800));
        assert_eq!(b64(&k.pkcs8), key);
        assert_eq!(got.passkeys[1].credential_id, vec![9u8; 32]);
        assert_eq!(got.passkeys[1].created, None);
        // The secure note.
        assert_eq!(got.skipped.get(&Skip::NotALogin), Some(&1));
        assert_eq!(got.skipped.get(&Skip::NoPassword), None);
    }

    #[test]
    fn a_password_protected_export_needs_its_password_and_only_that() {
        let (pw, key, file_pw) = (fake_secret("pw"), new_key(), fake_secret("file"));
        let file = protect(&export(&pw, &key), &file_pw).to_string();
        let read = |p: Option<&str>| super::super::read(file.as_bytes(), p);
        assert_eq!(read(None).unwrap_err(), ImportError::NeedsPassword);
        assert_eq!(
            read(Some("not it")).unwrap_err(),
            ImportError::WrongPassword
        );
        let got = read(Some(&file_pw)).unwrap();
        assert_eq!(got.passwords[0].password.as_str(), pw);
        assert_eq!(got.passkeys.len(), 2);
        // A changed ciphertext fails its MAC: nothing is decrypted from it.
        let mut doc: Value = serde_json::from_str(&file).unwrap();
        let data = doc["data"].as_str().unwrap().to_string();
        let mut parts: Vec<String> = data.split('|').map(String::from).collect();
        let mut ct = base64::engine::general_purpose::STANDARD
            .decode(&parts[1])
            .unwrap();
        ct[0] ^= 1;
        parts[1] = base64::engine::general_purpose::STANDARD.encode(ct);
        doc["data"] = json!(parts.join("|"));
        assert_eq!(
            super::super::read(doc.to_string().as_bytes(), Some(&file_pw)).unwrap_err(),
            ImportError::WrongPassword
        );
    }

    #[test]
    fn a_kdf_outside_bitwardens_bounds_is_refused_before_any_work() {
        for shell in [
            json!({"salt": "c2FsdA==", "kdfType": 0, "kdfIterations": 4_000_000_000u64}),
            json!({"salt": "c2FsdA==", "kdfType": 0, "kdfIterations": 1}),
            json!({"salt": "c2FsdA==", "kdfType": 1, "kdfIterations": 3, "kdfMemory": 65536, "kdfParallelism": 4}),
            json!({"salt": "c2FsdA==", "kdfType": 1, "kdfIterations": 1000, "kdfMemory": 64, "kdfParallelism": 4}),
            json!({"salt": "c2FsdA==", "kdfType": 1, "kdfIterations": 3, "kdfMemory": 64, "kdfParallelism": 400}),
            json!({"salt": "c2FsdA==", "kdfType": 7, "kdfIterations": 3}),
            json!({"salt": "", "kdfType": 0, "kdfIterations": 5000}),
        ] {
            let started = std::time::Instant::now();
            assert!(matches!(
                export_key(shell.as_object().unwrap(), "x"),
                Err(ImportError::Malformed(_))
            ));
            assert!(started.elapsed() < std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn argon2id_exports_derive_their_key() {
        let shell = json!({"salt": "c2FsdHNhbHRzYWx0c2FsdA==", "kdfType": 1, "kdfIterations": 2, "kdfMemory": 16, "kdfParallelism": 1});
        let a = export_key(shell.as_object().unwrap(), "pw").unwrap();
        let b = export_key(shell.as_object().unwrap(), "pw").unwrap();
        let c = export_key(shell.as_object().unwrap(), "other").unwrap();
        assert_eq!(a.as_ref(), b.as_ref());
        assert_ne!(a.as_ref(), c.as_ref());
    }

    #[test]
    fn account_restricted_and_foreign_json_say_what_they_are() {
        let restricted =
            json!({"encrypted": true, "encKeyValidation_DO_NOT_EDIT": "2.a|b|c", "items": []});
        assert_eq!(
            super::super::read(restricted.to_string().as_bytes(), None).unwrap_err(),
            ImportError::AccountRestricted
        );
        assert_eq!(
            super::super::read(b"{\"hello\": 1}", None).unwrap_err(),
            ImportError::Unrecognized
        );
        let e = super::super::read(b"{\"encrypted\": false, \"items\": [", None).unwrap_err();
        assert!(matches!(e, ImportError::Malformed(_)));
    }

    #[test]
    fn passkeys_trek_cant_use_are_counted_and_left() {
        let key = new_key();
        let mut doc = export(&fake_secret("pw"), &key);
        let base = doc["items"][0]["login"]["fido2Credentials"][0].clone();
        let variant = |k: &str, v: Value| {
            let mut c = base.clone();
            c[k] = v;
            c
        };
        let bad = vec![
            variant("keyCurve", json!("P-384")),
            variant("keyAlgorithm", json!("EdDSA")),
            variant("keyValue", json!("bm90IGEga2V5")),
            variant("keyValue", json!(b64(&[0u8; 2000]))),
            variant("rpId", json!("co.uk")),
            variant("rpId", json!("192.168.1.1")),
            variant("rpId", json!("")),
            variant("credentialId", json!("not-a-guid")),
            variant("credentialId", json!("b64.")),
            variant("userHandle", json!(b64(&[1u8; 65]))),
        ];
        let n = bad.len();
        doc["items"][0]["login"]["fido2Credentials"] = json!(bad);
        let got = super::super::read(doc.to_string().as_bytes(), None).unwrap();
        assert_eq!(got.passkeys.len(), 1, "only the passkey-only item's");
        assert_eq!(got.skipped.get(&Skip::UnusablePasskey), Some(&n));
    }

    /// Fuzz-style: the export, cut short at every length and with bytes flipped, never panics.
    #[test]
    fn broken_exports_never_panic() {
        let text = export(&fake_secret("pw"), &new_key()).to_string();
        let bytes = text.as_bytes();
        for cut in (0..bytes.len()).step_by(7) {
            let _ = super::super::read(&bytes[..cut], None);
        }
        let mut seed = 0x2545f4914f6cdd1du64;
        for _ in 0..2000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let mut b = bytes.to_vec();
            let at = (seed as usize) % b.len();
            b[at] = (seed >> 32) as u8;
            let _ = super::super::read(&b, None);
        }
    }

    #[test]
    fn iso_dates() {
        assert_eq!(iso_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso_seconds("2000-03-01T00:00:00.000Z"), Some(951_868_800));
        assert_eq!(iso_seconds("1969-12-31T00:00:00Z"), None);
        assert_eq!(iso_seconds("2026-13-01T00:00:00Z"), None);
        assert_eq!(iso_seconds("x"), None);
    }
}
