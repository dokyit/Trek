//! The CSV exports, told apart by their headers:
//!
//! - Apple Passwords: `Title,URL,Username,Password,Notes,OTPAuth`
//! - Chrome, Edge, Brave (and so Microsoft Authenticator's passwords, which moved to Edge in
//!   2025): `name,url,username,password,note` (`note` from Chrome 120 on)
//! - Firefox: `url,username,password,httpRealm,formActionOrigin,guid,…`
//! - 1Password: `Title,Website,Username,Password,One-time password,Favorite,Archived,Tags,Notes`
//!   (older exports `Url` for `Website`, `OTPAuth`, `notesPlain`)
//! - Bitwarden: `folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,
//!   login_password,login_totp`
//!
//! Matched by name, in any order and any case, so a column added later doesn't break a file.
//! One-time-code columns are not read: Trek keeps passwords, not codes.

use super::csv::{self, CsvError};
use super::{ImportError, Imported, Skip, Source};

/// Which column holds what, by the header's names.
struct Columns {
    url: usize,
    username: usize,
    password: usize,
    title: Option<usize>,
    note: Option<usize>,
    archived: Option<usize>,
    /// Bitwarden's `type` (`login`, `note`).
    kind: Option<usize>,
}

fn find(header: &[String], names: &[&str]) -> Option<usize> {
    header.iter().position(|h| {
        let h = h.trim().to_ascii_lowercase();
        names.iter().any(|n| h == *n)
    })
}

fn columns(header: &[String]) -> Option<(Columns, Source)> {
    let has = |n: &str| find(header, &[n]).is_some();
    let source = if has("login_password") {
        Source::Bitwarden
    } else if has("otpauth") && has("title") && has("url") && !has("website") {
        Source::ApplePasswords
    } else if has("httprealm") || has("formactionorigin") {
        Source::Firefox
    } else if has("website") || (has("title") && (has("archived") || has("favorite"))) {
        Source::OnePassword
    } else if has("name") && has("url") {
        Source::Chromium
    } else {
        Source::Csv
    };
    let cols = Columns {
        url: find(
            header,
            &[
                "url",
                "login_uri",
                "website",
                "uri",
                "login url",
                "web site",
                "address",
            ],
        )?,
        username: find(
            header,
            &[
                "username",
                "login_username",
                "user name",
                "login",
                "email",
                "user",
            ],
        )?,
        password: find(header, &["password", "login_password"])?,
        title: find(header, &["title", "name"]),
        note: find(header, &["notes", "note", "notesplain", "comments"]),
        archived: find(header, &["archived"]),
        kind: (source == Source::Bitwarden)
            .then(|| find(header, &["type"]))
            .flatten(),
    };
    Some((cols, source))
}

pub(super) fn read(bytes: &[u8]) -> Result<Imported, ImportError> {
    let records = csv::parse(bytes).map_err(|e| match e {
        CsvError::NotText => ImportError::Unrecognized,
        other => ImportError::Malformed(other.to_string()),
    })?;
    let Some((header, rows)) = records.0.split_first() else {
        return Err(ImportError::Unrecognized);
    };
    let (cols, source) = columns(header).ok_or(ImportError::Unrecognized)?;
    let mut out = Imported {
        source: Some(source),
        ..Imported::default()
    };
    let empty = String::new();
    for row in rows {
        let at = |i: usize| row.get(i).unwrap_or(&empty).as_str();
        let maybe = |i: Option<usize>| i.map_or("", at);
        if cols
            .kind
            .is_some_and(|k| !at(k).eq_ignore_ascii_case("login"))
        {
            out.skip(Skip::NoPassword);
            continue;
        }
        if cols
            .archived
            .is_some_and(|a| matches!(at(a).trim(), "1" | "true" | "TRUE" | "True"))
        {
            out.skip(Skip::Archived);
            continue;
        }
        // Bitwarden writes several addresses into one field, a line each: the first is the
        // site's own.
        let url = at(cols.url).lines().next().unwrap_or_default();
        out.take_password(
            url,
            at(cols.username),
            at(cols.password),
            maybe(cols.title),
            maybe(cols.note),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::tests::fake_secret;
    use super::*;

    fn import(text: &str) -> Imported {
        super::super::read(text.as_bytes(), None).unwrap()
    }

    #[test]
    fn each_managers_csv_is_recognised_and_read() {
        let pw = fake_secret("pw");
        let cases = [
            (
                format!(
                    "Title,URL,Username,Password,Notes,OTPAuth\nExample,https://example.com/login,alice,{pw},a note,\n"
                ),
                Source::ApplePasswords,
            ),
            (
                format!(
                    "name,url,username,password,note\nexample.com,https://example.com/,alice,{pw},\n"
                ),
                Source::Chromium,
            ),
            (
                format!(
                    "name,url,username,password\nexample.com,https://example.com/,alice,{pw}\n"
                ),
                Source::Chromium,
            ),
            (
                format!(
                    "url,username,password,httpRealm,formActionOrigin,guid,timeCreated,timeLastUsed,timePasswordChanged\nhttps://example.com,alice,{pw},,https://example.com,{{x}},1,1,1\n"
                ),
                Source::Firefox,
            ),
            (
                format!(
                    "Title,Website,Username,Password,One-time password,Favorite,Archived,Tags,Notes\nExample,https://example.com,alice,{pw},,false,false,,\n"
                ),
                Source::OnePassword,
            ),
            (
                format!(
                    "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,0,login,Example,,,0,\"https://example.com\nhttps://other.example\",alice,{pw},\n"
                ),
                Source::Bitwarden,
            ),
            (
                format!("Website Name,Address,Email,Password\nx,example.com,alice,{pw}\n"),
                Source::Csv,
            ),
        ];
        for (text, source) in cases {
            let got = import(&text);
            assert_eq!(got.source, Some(source), "{source:?}");
            assert_eq!(got.passwords.len(), 1, "{source:?}");
            let p = &got.passwords[0];
            assert_eq!(p.origin, "https://example.com", "{source:?}");
            assert_eq!(p.username, "alice");
            assert_eq!(p.password.as_str(), pw);
        }
    }

    #[test]
    fn rows_without_a_site_or_password_and_archived_ones_are_counted_not_taken() {
        let pw = fake_secret("pw");
        let got = import(&format!(
            "Title,Website,Username,Password,Archived\n\
             a,https://a.example,u,{pw},false\n\
             b,,u,{pw},false\n\
             c,androidapp://com.example,u,{pw},false\n\
             d,https://d.example,u,,false\n\
             e,https://e.example,u,{pw},true\n\
             short row\n"
        ));
        assert_eq!(got.passwords.len(), 1);
        // A row without a password is counted as that first (the short row too).
        assert_eq!(got.skipped.get(&Skip::NotAWebsite), Some(&2));
        assert_eq!(got.skipped.get(&Skip::NoPassword), Some(&2));
        assert_eq!(got.skipped.get(&Skip::Archived), Some(&1));
        let bw = import(&format!(
            "type,name,login_uri,login_username,login_password\nnote,n,,,\nlogin,l,https://x.example,u,{pw}\n"
        ));
        assert_eq!(bw.passwords.len(), 1);
        assert_eq!(bw.skipped.get(&Skip::NoPassword), Some(&1));
    }

    #[test]
    fn a_csv_without_the_columns_isnt_a_password_export() {
        for text in ["", "a,b,c\n1,2,3\n", "url,username\nhttps://x.example,u\n"] {
            assert_eq!(
                super::super::read(text.as_bytes(), None).unwrap_err(),
                ImportError::Unrecognized,
                "{text}"
            );
        }
        let e = super::super::read(b"url,username,password\n\"never closed", None).unwrap_err();
        assert!(matches!(e, ImportError::Malformed(_)));
    }

    #[test]
    fn names_are_one_line_and_long_values_are_skipped() {
        let pw = fake_secret("pw");
        let got = import(&format!(
            "name,url,username,password\n\"Two\nlines\",https://a.example,\"al\u{7}ice  x\",{pw}\nn,https://b.example,u,{}\n",
            "p".repeat(super::super::MAX_VALUE + 1)
        ));
        assert_eq!(got.passwords.len(), 1);
        assert_eq!(got.passwords[0].title, "Two lines");
        assert_eq!(got.passwords[0].username, "al ice x");
        assert_eq!(got.skipped.get(&Skip::TooLong), Some(&1));
    }
}
