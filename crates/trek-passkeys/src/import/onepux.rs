//! 1Password's 1PUX export (support.1password.com/1pux-format): a zip holding `export.data`,
//! JSON of `accounts[].vaults[].items[]`. A login (`categoryUuid` "001") has its address in
//! `overview.url` (or `overview.urls[]`) and its user name and password in
//! `details.loginFields[]` by `designation`. 1Password leaves passkeys out of 1PUX.
//!
//! A zip is a container anyone can pack: only `export.data` is read, the archive may list no
//! more than [`MAX_ENTRIES_IN_ZIP`] files, and `export.data` is unpacked no further than
//! [`super::MAX_FILE`] whatever its header claims, so a zip bomb stops at the limit.

use super::{ImportError, Imported, Skip, Source};
use serde_json::Value;
use std::io::Read as _;
use zeroize::Zeroizing;

const MAX_ENTRIES_IN_ZIP: usize = 100_000;

pub(super) fn read(bytes: &[u8]) -> Result<Imported, ImportError> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| ImportError::Malformed("the zip archive can't be opened".into()))?;
    if zip.len() > MAX_ENTRIES_IN_ZIP {
        return Err(ImportError::Malformed(
            "the zip archive lists too many files".into(),
        ));
    }
    let mut data = Zeroizing::new(Vec::new());
    {
        let entry = zip
            .by_name("export.data")
            .map_err(|_| ImportError::Unrecognized)?;
        entry
            .take(super::MAX_FILE + 1)
            .read_to_end(&mut data)
            .map_err(|_| ImportError::Malformed("export.data can't be unpacked".into()))?;
    }
    if data.len() as u64 > super::MAX_FILE {
        return Err(ImportError::TooLarge);
    }
    let doc: Value = serde_json::from_slice(&data).map_err(|e| {
        ImportError::Malformed(format!(
            "export.data isn't valid JSON (line {}, column {})",
            e.line(),
            e.column()
        ))
    })?;
    let accounts = doc
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or(ImportError::Unrecognized)?;
    let mut out = Imported {
        source: Some(Source::OnePassword),
        ..Imported::default()
    };
    fn text(v: Option<&Value>) -> &str {
        v.and_then(Value::as_str).unwrap_or_default()
    }
    let items = accounts
        .iter()
        .filter_map(|a| a.get("vaults")?.as_array())
        .flatten()
        .filter_map(|v| v.get("items")?.as_array())
        .flatten();
    for item in items {
        if text(item.get("state")) == "archived" {
            out.skip(Skip::Archived);
            continue;
        }
        if text(item.get("categoryUuid")) != "001" {
            out.skip(Skip::NotALogin);
            continue;
        }
        let overview = item.get("overview");
        let url = overview
            .and_then(|o| o.get("url"))
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty())
            .or_else(|| {
                overview?
                    .get("urls")?
                    .as_array()?
                    .iter()
                    .filter_map(|u| u.get("url")?.as_str())
                    .find(|u| super::web_origin(u).is_some())
            })
            .unwrap_or_default();
        let title = text(overview.and_then(|o| o.get("title")));
        let details = item.get("details");
        let field = |designation: &str| {
            details
                .and_then(|d| d.get("loginFields"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|f| f.get("designation").and_then(Value::as_str) == Some(designation))
                .and_then(|f| f.get("value"))
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let note = text(details.and_then(|d| d.get("notesPlain")));
        out.take_password(url, field("username"), field("password"), title, note);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::tests::fake_secret;
    use super::*;
    use serde_json::json;
    use std::io::Write as _;

    pub fn onepux(data: &[u8]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("export.attributes", opts).unwrap();
            zip.write_all(
                br#"{"version":3,"description":"1Password Unencrypted Export","createdAt":1}"#,
            )
            .unwrap();
            zip.start_file("export.data", opts).unwrap();
            zip.write_all(data).unwrap();
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn logins_are_read_and_the_rest_counted() {
        let pw = fake_secret("pw");
        let item = |uuid: &str, cat: &str, state: &str, url: &str| {
            json!({
                "uuid": uuid, "favIndex": 0, "state": state, "categoryUuid": cat,
                "overview": {"title": "Example", "url": url, "urls": [{"label": "website", "url": "https://alt.example.com"}], "tags": []},
                "details": {"loginFields": [
                    {"value": "alice", "name": "username", "designation": "username", "fieldType": "T"},
                    {"value": pw, "name": "password", "designation": "password", "fieldType": "P"}
                ], "notesPlain": "", "sections": []}
            })
        };
        let data = json!({"accounts": [{"attrs": {"accountName": "x", "uuid": "A"}, "vaults": [
            {"attrs": {"uuid": "V", "name": "Personal"}, "items": [
                item("1", "001", "active", "https://example.com/login"),
                item("2", "001", "active", ""),
                item("3", "001", "archived", "https://example.com"),
                item("4", "003", "active", ""),
            ]}
        ]}]});
        let got = super::super::read(&onepux(data.to_string().as_bytes()), None).unwrap();
        assert_eq!(got.source, Some(Source::OnePassword));
        assert_eq!(got.passwords.len(), 2);
        assert_eq!(got.passwords[0].origin, "https://example.com");
        assert_eq!(got.passwords[1].origin, "https://alt.example.com");
        assert_eq!(got.passwords[0].password.as_str(), pw);
        assert_eq!(got.skipped.get(&Skip::Archived), Some(&1));
        assert_eq!(got.skipped.get(&Skip::NotALogin), Some(&1));
        assert_eq!(got.skipped.get(&Skip::NoPassword), None);
    }

    #[test]
    fn a_zip_without_export_data_or_with_a_bomb_is_refused() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            zip.start_file("other.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"hello").unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(
            super::super::read(&buf.into_inner(), None).unwrap_err(),
            ImportError::Unrecognized
        );
        // Highly compressible: well past the limit unpacked, small packed. Read only to the
        // limit, then refused.
        let big = vec![b' '; (super::super::MAX_FILE + 10) as usize];
        let packed = {
            let mut buf = std::io::Cursor::new(Vec::new());
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("export.data", opts).unwrap();
            zip.write_all(&big).unwrap();
            zip.finish().unwrap();
            buf.into_inner()
        };
        assert!(packed.len() < 1024 * 1024);
        assert_eq!(
            super::super::read(&packed, None).unwrap_err(),
            ImportError::TooLarge
        );
        assert!(matches!(
            super::super::read(b"PK\x03\x04garbage", None).unwrap_err(),
            ImportError::Malformed(_)
        ));
    }
}
