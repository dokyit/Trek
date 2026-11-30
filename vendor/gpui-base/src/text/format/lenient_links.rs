//! Trek: link and image destinations that are local paths with spaces in them.
//!
//! CommonMark ends a bare destination at the first space, so `![toys](/Users/me/Mobile
//! Documents/com~apple~CloudDocs/A wood (shipped).png)` is no image at all: it reads as text, and
//! GFM's single-tilde strikethrough then strikes `~apple~`. Agents write paths like that all the
//! time (every iCloud Drive path has spaces and `com~apple~CloudDocs`), so a destination that is
//! an absolute path (`/…`, `~/…`, `file://…`, `C:\…`) is read up to the `)` that closes it on its
//! line, nested parentheses and all, with a quoted title at its end still a title.

use std::ops::Range;

/// Where `rest` (the text just after a link's `](`) ends its destination when that is a local
/// path with whitespace in it: the destination's byte range in `rest`. `None` when CommonMark
/// reads it as it is (`<…>`, a URL, a path without spaces) or it has no closing `)` on its line.
pub fn lenient_link_destination(rest: &str) -> Option<Range<usize>> {
    let start = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let dest = &rest[start..];
    if !is_local_path(dest) {
        return None;
    }
    // Up to the `)` that closes the link, on this line; `\` escapes the byte after it.
    let bytes = dest.as_bytes();
    let (mut depth, mut i, mut close) = (0usize, 0, None);
    while i < bytes.len() {
        match bytes[i] {
            b'\n' | b'\r' => return None,
            b'\\' => i += 1,
            b'(' => depth += 1,
            b')' if depth == 0 => {
                close = Some(i);
                break;
            }
            b')' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    let inner = dest[..close?].trim_end_matches([' ', '\t']);
    let end = title_start(inner).unwrap_or(inner.len());
    let path = inner[..end].trim_end_matches([' ', '\t']);
    // Only where CommonMark would have stopped short: whitespace inside, and no `<`/`>`.
    if !path.contains([' ', '\t']) || path.contains(['<', '>']) {
        return None;
    }
    Some(start..start + path.len())
}

/// Where a link's own `"title"` or `'title'` begins in `inner` (all between `(` and `)`), after
/// whitespace: the path is what comes before it.
fn title_start(inner: &str) -> Option<usize> {
    let quote = inner.chars().last().filter(|c| matches!(c, '"' | '\''))?;
    let body = &inner[..inner.len() - 1];
    let open = body.rfind(quote)?;
    body[..open]
        .ends_with([' ', '\t'])
        .then_some(open)
}

fn is_local_path(dest: &str) -> bool {
    let b = dest.as_bytes();
    dest.starts_with('/') && !dest.starts_with("//")
        || dest.starts_with("~/")
        || dest.starts_with("file://")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
}

/// The bytes a destination's whitespace is masked with while Markdown reads the source: one a
/// destination keeps as it is, and which the destination doesn't hold already (so every one in
/// the parsed URL is a masked space).
const FILLS: [u8; 6] = [b'^', b'{', b'}', b'@', b'+', b'='];

/// A destination masked for the parser: its range in the source and the byte its whitespace
/// was swapped for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Masked {
    pub range: Range<usize>,
    pub fill: u8,
    /// The whitespace it held, in order (spaces and tabs).
    pub spaces: Vec<u8>,
}

/// Every link destination in `source` that [`lenient_link_destination`] reads, with its
/// whitespace swapped for a fill byte so the parser takes it whole: the masked source (same
/// length) and what was masked. `skip` holds ranges to leave alone (destinations the parser
/// didn't take as a link's, such as ones in code).
pub(crate) fn mask(source: &str, skip: &[Range<usize>]) -> Option<(String, Vec<Masked>)> {
    let mut bytes = source.as_bytes().to_vec();
    let mut masked = vec![];
    let mut from = 0;
    while let Some(at) = source[from..].find("](") {
        let rest = from + at + 2;
        from = rest;
        let Some(dest) = lenient_link_destination(&source[rest..]) else {
            continue;
        };
        let range = rest + dest.start..rest + dest.end;
        if skip.contains(&range) {
            continue;
        }
        let text = &source.as_bytes()[range.clone()];
        let Some(fill) = FILLS.into_iter().find(|f| !text.contains(f)) else {
            continue;
        };
        let mut spaces = vec![];
        for i in range.clone() {
            if matches!(bytes[i], b' ' | b'\t') {
                spaces.push(bytes[i]);
                bytes[i] = fill;
            }
        }
        from = range.end;
        masked.push(Masked {
            range,
            fill,
            spaces,
        });
    }
    if masked.is_empty() {
        return None;
    }
    // Only ASCII bytes were swapped for ASCII ones.
    Some((String::from_utf8(bytes).ok()?, masked))
}

/// `url` as the source wrote it, for a destination masked as `masked`.
pub(crate) fn unmask(url: &str, masked: &Masked) -> String {
    let mut spaces = masked.spaces.iter();
    let bytes: Vec<u8> = url
        .bytes()
        .map(|b| match b == masked.fill {
            true => spaces.next().copied().unwrap_or(b' '),
            false => b,
        })
        .collect();
    // ASCII for ASCII: still UTF-8.
    String::from_utf8(bytes).unwrap_or_else(|_| url.to_string())
}
