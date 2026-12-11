//! The text of a saved password as Trek keeps and writes it: the origin an address is kept
//! under ([`web_origin`]), a name as one line ([`one_line`]), and the CSV of an export
//! ([`csv`]).

use crate::rp::Origin;

/// The longest password, user name or address kept, in bytes.
pub const MAX_VALUE: usize = 4096;

/// The origin to keep a password under, from an address: `https://` and `http://` pages only
/// (an address with no scheme is taken as `https://`, as people write `example.com`), lower
/// case, with no path. `None` for an app's id (`androidapp://`), a browser's own page, a file,
/// or anything that doesn't parse as an address.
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

/// Write `records` as CSV (RFC 4180): every field quoted, quotes doubled, lines ending in LF.
/// A field that starts with `=`, `+`, `-` or `@` is written as it is: Trek's export is for
/// password managers to read, which take text as text.
pub fn csv(records: &[Vec<&str>]) -> zeroize::Zeroizing<String> {
    let mut out = zeroize::Zeroizing::new(String::new());
    for record in records {
        for (i, field) in record.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('"');
            for c in field.chars() {
                if c == '"' {
                    out.push('"');
                }
                out.push(c);
            }
            out.push('"');
        }
        out.push('\n');
    }
    out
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
    fn a_name_is_one_line_with_nothing_hidden() {
        assert_eq!(one_line("  alice\r\n\tsmith  "), "alice smith");
        assert_eq!(one_line("al\u{202E}ice\u{200B}"), "alice");
        let long = "é".repeat(MAX_VALUE);
        assert_eq!(one_line(&long).len(), MAX_VALUE);
    }

    #[test]
    fn csv_quotes_every_field_and_doubles_quotes() {
        let text = csv(&[
            vec![
                "plain",
                "comma, inside",
                "quote \" inside",
                "line\nbreak",
                "",
            ],
            vec!["a", "=b"],
        ]);
        assert_eq!(
            text.as_str(),
            "\"plain\",\"comma, inside\",\"quote \"\" inside\",\"line\nbreak\",\"\"\n\"a\",\"=b\"\n"
        );
    }

    /// A value made at run time, so no test holds anything shaped like a real secret.
    pub fn fake_secret(tag: &str) -> String {
        let mut bytes = [0u8; 9];
        getrandom::fill(&mut bytes).unwrap();
        format!("{tag}-{}", crate::wire::b64(&bytes))
    }
}
