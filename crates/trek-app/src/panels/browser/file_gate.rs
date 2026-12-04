//! Which files of this computer (`file:`) each tab may show. Opening one is the user's to allow:
//! they typed it, Trek opened it for them, or they let an agent's `browser_open` have it. A page
//! that is itself a local file could otherwise send its tab to any other file, by a link or by
//! its own script, and an agent reading the tab would read that file too.
//!
//! So each tab keeps the files Trek loaded in it itself (`allow`), and every backend's
//! navigation policy (`webkit.rs`, `webview2.rs`, `webkitgtk.rs`) refuses a `file:` address it
//! doesn't hold (`allows`), whatever started the navigation: a click, a page's script, a
//! redirect, a frame, a popup. A refused one in the page itself puts a bar above it asking the
//! user (`Msg::LocalFile`); a frame's is refused without a word.
//!
//! A tab's files stay allowed while it's open: Back, Forward and Reload go where it already was.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

static ALLOWED: LazyLock<Mutex<HashMap<u64, HashSet<String>>>> = LazyLock::new(Default::default);

/// Whether `url` is a file of this computer's.
pub fn is_file(url: &str) -> bool {
    super::asks::scheme_of(url.trim_start()).is_some_and(|s| s.eq_ignore_ascii_case("file"))
}

/// The file `url` names, as it's compared: its path, percent-decoded, its `.` and `..` steps
/// taken, without the query or fragment (a page's own anchors are the same file). A host other
/// than this machine's (a Windows share) stays in front of the path. On Windows, where paths
/// don't mind case or the slash's direction, folded. `None` for an address that isn't `file:`.
pub fn key(url: &str) -> Option<String> {
    let url = url.trim();
    if !is_file(url) {
        return None;
    }
    let rest = &url["file:".len()..];
    let rest = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
    let (host, path) = match rest.strip_prefix("//") {
        Some(r) => {
            let end = r.find('/').unwrap_or(r.len());
            (&r[..end], &r[end..])
        }
        None => ("", rest),
    };
    let host = if host.eq_ignore_ascii_case("localhost") {
        ""
    } else {
        host
    };
    let path = percent_decode(path);
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let mut out = String::new();
    if !host.is_empty() {
        out.push_str("//");
        out.push_str(&host.to_ascii_lowercase());
    }
    for p in parts {
        out.push('/');
        out.push_str(p);
    }
    if out.is_empty() {
        out.push('/');
    }
    Some(if cfg!(windows) {
        out.to_lowercase()
    } else {
        out
    })
}

/// The file `url` names as the user reads it: its path, decoded.
pub fn shown(url: &str) -> String {
    key(url).unwrap_or_else(|| url.to_string())
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Trek loads `url` in tab `tab` for the user (the address bar, a link from elsewhere in Trek,
/// an agent's `browser_open` the user's access level let through, the user's yes on the bar):
/// the tab may show it from now on. Nothing for an address that isn't a file.
pub fn allow(tab: u64, url: &str) {
    let Some(key) = key(url) else { return };
    if let Ok(mut all) = ALLOWED.lock() {
        all.entry(tab).or_default().insert(key);
    }
}

/// Whether tab `tab` may go to `url`: any address that isn't a file, and a file Trek loaded in it.
pub fn allows(tab: u64, url: &str) -> bool {
    let Some(key) = key(url) else { return true };
    ALLOWED
        .lock()
        .is_ok_and(|all| all.get(&tab).is_some_and(|files| files.contains(&key)))
}

/// Tab `tab` is gone.
pub fn forget(tab: u64) {
    if let Ok(mut all) = ALLOWED.lock() {
        all.remove(&tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_file_addresses_are_gated() {
        for url in [
            "https://example.com/",
            "http://127.0.0.1:3000/a.html",
            "about:blank",
            "data:text/html,hi",
            "trek://newtab/",
            "",
        ] {
            assert!(allows(9001, url), "{url}");
        }
        assert!(is_file("FILE:///tmp/a.html"));
        assert!(!is_file("https://example.com/file:///etc/passwd"));
    }

    #[test]
    fn a_file_page_cannot_send_its_tab_to_another_file() {
        let tab = 9002;
        allow(tab, "file:///Users/me/canary/page.html");
        // The page Trek opened, and its own anchors and queries.
        assert!(allows(tab, "file:///Users/me/canary/page.html"));
        assert!(allows(tab, "file:///Users/me/canary/page.html#next"));
        assert!(allows(
            tab,
            "file://localhost/Users/me/canary/page.html?x=1"
        ));
        // Any other file, in its folder or out of it, by any spelling.
        for other in [
            "file:///Users/me/canary/other.html",
            "file:///Users/me/.ssh/config",
            "file:///Users/me/canary/../.ssh/config",
            "file:///Users/me/canary/%2e%2e/.ssh/config",
            "file://evil.example/Users/me/canary/page.html",
            "file:///Users/me/canary/",
        ] {
            assert!(!allows(tab, other), "{other}");
        }
        // Another tab has none of this one's files.
        assert!(!allows(9003, "file:///Users/me/canary/page.html"));
        forget(tab);
        assert!(!allows(tab, "file:///Users/me/canary/page.html"));
    }

    #[test]
    fn one_file_by_different_spellings_is_one_file() {
        let tab = 9004;
        allow(tab, "file:///Users/me/My%20Docs/./a.html");
        assert!(allows(tab, "file:///Users/me/My Docs/a.html"));
        assert!(allows(tab, "file:///Users/me/x/../My%20Docs/a.html"));
        assert_eq!(
            shown("file:///Users/me/My%20Docs/a.html"),
            if cfg!(windows) {
                "/users/me/my docs/a.html"
            } else {
                "/Users/me/My Docs/a.html"
            }
        );
        forget(tab);
    }
}
