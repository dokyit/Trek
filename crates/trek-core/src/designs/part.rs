//! One part of a page changed, and nothing else (P).
//!
//! The agent never writes the page. It's given the part's own HTML and writes that again, with
//! rules for it alone; Trek puts both in the page's text where the old part was (`put`), and then
//! looks whether anything else on the page is different (`Around::moved`, `outside`). Asked to
//! edit the page itself, agents moved something elsewhere on it nearly every time.
//!
//! Which part of the text a thing on screen is: every element of the text is given its number
//! before the page is run (`number`), and what's pointed at (`PARTS_JS`) says the number it has. A
//! thing the page's own script made has none, and stands for the nearest one round it that does.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::ops::Range;
use trek_i18n::Said;

/// What can be pointed at on a page that was numbered, as JSON (`Part::read`).
pub const PARTS_JS: &str = include_str!("parts.js");
/// Where everything stands round the part called `KEY`, as JSON (`Around::read`).
const AROUND_JS: &str = include_str!("around.js");

/// The number an element of the text has while it's being looked for.
const NUMBER: &str = "data-trek-n";
/// The name a part has in the page once it was changed, which its own rules go by.
const NAME: &str = "data-part";
/// What the agent is given, and what it writes.
pub const PART: &str = "part.html";
pub const PART_CSS: &str = "part.css";
pub const NEW: &str = "new-part.html";
pub const NEW_CSS: &str = "new-part.css";
/// A part and its rules weigh this much at most.
pub const CAP: u64 = 512 * 1024;
/// How far something may be from where it was and still be there: a rounding.
const NEAR: f32 = 1.;
/// A colour is another when one of its three is this far off, and a page when so many pixels are.
const OFF: u8 = 24;
const SPECKS: usize = 100;
/// How far outside its own edge a part may still be seen: an outline, a small shadow.
const EDGE: f32 = 4.;

/// Elements that have no end tag.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];
/// What's inside these is text, whatever it looks like.
const RAW: &[&str] = &[
    "script", "style", "textarea", "title", "iframe", "noscript", "xmp",
];
/// Not things on a page: they have no number.
const UNSEEN: &[&str] = &[
    "html", "head", "body", "script", "style", "link", "meta", "title", "base", "template",
    "noscript",
];
/// What a part may not bring to a page.
const NEVER: &[&str] = &[
    "html", "head", "body", "script", "style", "link", "meta", "title", "base", "template",
    "noscript", "iframe", "object", "embed",
];

/// A tag in the text.
pub(super) struct Tag<'a> {
    pub name: String,
    pub at: Range<usize>,
    pub kind: Kind,
    /// Between its name and its `>`.
    pub attrs: &'a str,
}

#[derive(PartialEq, Clone, Copy)]
pub(super) enum Kind {
    Open,
    /// `<br>`, or `<path/>` in a drawing.
    Whole,
    Close,
}

/// Where `find` is in `text` from `at` on, whatever the case of its letters.
pub(super) fn find(text: &str, find: &str, at: usize) -> Option<usize> {
    let (text, find) = (text.as_bytes(), find.as_bytes());
    (at..=text.len().checked_sub(find.len())?)
        .find(|n| text[*n..*n + find.len()].eq_ignore_ascii_case(find))
}

/// The tags of `html`, one after the other, as a browser finds them.
pub(super) fn tags(html: &str) -> Vec<Tag<'_>> {
    let bytes = html.as_bytes();
    let mut out: Vec<Tag> = vec![];
    let mut drawing = 0;
    let mut n = 0;
    while let Some(at) = bytes[n..].iter().position(|b| *b == b'<').map(|p| n + p) {
        let rest = &html[at..];
        if rest.starts_with("<!--") {
            n = find(html, "-->", at + 4).map_or(bytes.len(), |e| e + 3);
            continue;
        }
        let close = rest.starts_with("</");
        let from = at + 1 + usize::from(close);
        if !bytes.get(from).is_some_and(u8::is_ascii_alphabetic) {
            // `<!doctype …>`, or a sign on its own.
            n = at + 1;
            continue;
        }
        let ends = |b: &u8| b.is_ascii_whitespace() || matches!(b, b'/' | b'>');
        let to = (bytes[from..].iter().position(ends)).map_or(bytes.len(), |p| from + p);
        let name = html[from..to].to_ascii_lowercase();
        let Some(end) = tag_end(bytes, to) else { break };
        let attrs = &html[to..end];
        let whole = VOID.contains(&&*name) || (drawing > 0 && attrs.ends_with('/'));
        let kind = match (close, whole) {
            (true, _) => Kind::Close,
            (_, true) => Kind::Whole,
            _ => Kind::Open,
        };
        match (&*name, kind) {
            ("svg", Kind::Open) => drawing += 1,
            ("svg", Kind::Close) => drawing = (drawing - 1).max(0),
            _ => {}
        }
        n = end + 1;
        if kind == Kind::Open && RAW.contains(&&*name) {
            n = find(html, &format!("</{name}"), n).unwrap_or(bytes.len());
        }
        out.push(Tag {
            name,
            at: at..end + 1,
            kind,
            attrs,
        });
    }
    out
}

/// The `>` that ends a tag whose name ended at `n`: not one inside a value.
fn tag_end(bytes: &[u8], mut n: usize) -> Option<usize> {
    let mut before = b' ';
    while let Some(b) = bytes.get(n) {
        match b {
            b'>' => return Some(n),
            b'"' | b'\'' if before == b'=' => {
                n += 1 + bytes[n + 1..].iter().position(|c| c == b)?;
            }
            _ => {}
        }
        if !b.is_ascii_whitespace() {
            before = bytes[n];
        }
        n += 1;
    }
    None
}

/// The attributes of a tag: each name in small letters, and its value as it's written.
pub(super) fn attrs(of: &str) -> Vec<(String, &str)> {
    let mut out = vec![];
    let mut rest = of.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
    while !rest.is_empty() {
        let to = (rest.char_indices().skip(1))
            .find(|(_, c)| c.is_whitespace() || matches!(c, '=' | '/'))
            .map_or(rest.len(), |(n, _)| n);
        let name = rest[..to].to_ascii_lowercase();
        rest = rest[to..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            (value, rest) = match quote {
                Some(q) => after[1..].split_once(q).unwrap_or((&after[1..], "")),
                None => {
                    let to = after.find(char::is_whitespace).unwrap_or(after.len());
                    after.split_at(to)
                }
            };
        }
        out.push((name, value));
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
    }
    out
}

/// Where each element that has a start and an end in the text is, in the order they begin.
fn elements(html: &str) -> Vec<Range<usize>> {
    let mut open: Vec<(String, usize)> = vec![];
    let mut out: Vec<Range<usize>> = vec![];
    for tag in tags(html) {
        match tag.kind {
            Kind::Whole if !UNSEEN.contains(&&*tag.name) => out.push(tag.at),
            Kind::Whole => {}
            Kind::Open => open.push((tag.name, tag.at.start)),
            // One that was never closed has no end of its own, and isn't given one.
            Kind::Close => {
                if let Some(n) = open.iter().rposition(|(name, _)| *name == tag.name) {
                    let (name, from) = open.swap_remove(n);
                    open.truncate(n);
                    if !UNSEEN.contains(&&*name) {
                        out.push(from..tag.at.end);
                    }
                }
            }
        }
    }
    out.sort_by_key(|r| r.start);
    out
}

/// Where a tag's name ends in `html`, for one that begins at `at`.
fn after_name(html: &str, at: usize) -> usize {
    let ends = |c: char| c.is_whitespace() || matches!(c, '/' | '>');
    html[at..].find(ends).map_or(html.len(), |n| at + n)
}

/// `html` with every element's number on it, for `PARTS_JS`.
pub fn number(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 4);
    let mut from = 0;
    for (n, at) in elements(html).into_iter().enumerate() {
        let to = after_name(html, at.start);
        out += &html[from..to];
        out += &format!(" {NUMBER}=\"{n}\"");
        from = to;
    }
    out + &html[from..]
}

/// Something on a page that a person would call one thing.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Part {
    /// Its number in the page's text.
    pub n: usize,
    /// `Button`, `Text`: what a person would say it is.
    pub kind: String,
    /// What it says, or a little of it.
    pub words: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// How far its letters stand out over its top and its foot.
    #[serde(default)]
    pub over: [f32; 2],
}

/// A page's answer for its parts: no more of them, no longer, and none that isn't somewhere.
const MOST: usize = 400;
const WORDS: usize = 60;

/// What a part can be, with the message that says it.
const KINDS: [(&str, &str); 6] = [
    ("Button", "designs-part-button"),
    ("Link", "designs-part-link"),
    ("Field", "designs-part-field"),
    ("Picture", "designs-part-picture"),
    ("Heading", "designs-part-heading"),
    ("Text", "designs-part-text"),
];

/// Between what a part is and what it says.
const IS: &str = " · ";

/// The part's `name` ([`Part::name`]) as the person reads it: agents and boards have it in
/// English.
pub fn said(name: &str) -> Said {
    let (kind, words) = match name.split_once(IS) {
        Some((kind, words)) => (kind, Some(words)),
        None => (name, None),
    };
    let Some((_, key)) = KINDS.iter().find(|(k, _)| *k == kind) else {
        return name.into();
    };
    let kind = Said::message(key, []);
    match words {
        Some(words) => kind.and(IS, words),
        None => kind,
    }
}

impl Part {
    pub fn read(answer: &str) -> Vec<Part> {
        let parts: Vec<Part> = serde_json::from_str(answer).unwrap_or_default();
        let sound = |p: &Part| {
            [p.x, p.y, p.w, p.h, p.over[0], p.over[1]]
                .iter()
                .all(|v| v.is_finite() && v.abs() < 1e5)
                && p.over.iter().all(|v| *v >= 0.)
                && p.w >= 1.
                && p.h >= 1.
                && KINDS.iter().any(|(k, _)| *k == p.kind)
        };
        let mut parts: Vec<Part> = parts.into_iter().filter(sound).take(MOST).collect();
        for p in &mut parts {
            let line = p.words.split_whitespace().collect::<Vec<_>>().join(" ");
            p.words = line.chars().take(WORDS).collect();
        }
        parts
    }

    /// `Button · Book a time`.
    pub fn name(&self) -> String {
        match self.words.is_empty() {
            true => self.kind.clone(),
            false => format!("{}{IS}{}", self.kind, self.words),
        }
    }
}

/// A part as it is in the page's text.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub html: String,
    /// The rules it was given the last time it was changed.
    pub css: String,
    at: Range<usize>,
    /// How many elements are in it, itself too.
    holds: usize,
}

impl Piece {
    /// The part with the number `n` in `html`.
    pub fn of(html: &str, n: usize) -> Option<Piece> {
        let all = elements(html);
        let at = all.get(n)?.clone();
        let own = html[at.clone()].to_string();
        let css = (named(&own)).and_then(|key| Some(rules(html, &key)?.1.trim().to_string()));
        Some(Piece {
            css: css.unwrap_or_default(),
            holds: all.iter().filter(|o| at.contains(&o.start)).count(),
            html: own,
            at,
        })
    }

    pub fn weighs(&self) -> usize {
        self.html.len() + self.css.len()
    }
}

/// The name the part `html` has from when it was changed before.
fn named(html: &str) -> Option<String> {
    let first = tags(html).into_iter().next()?;
    let (_, key) = attrs(first.attrs).into_iter().find(|(n, _)| n == NAME)?;
    let sound =
        !key.is_empty() && key.len() <= 32 && key.bytes().all(|b| b.is_ascii_alphanumeric());
    sound.then(|| key.to_string())
}

fn scope(key: &str) -> (String, &'static str) {
    let open = format!("<style {NAME}-rules=\"{key}\">\n@scope ([{NAME}=\"{key}\"]) {{\n");
    (open, "\n}\n</style>\n")
}

/// Where the rules of the part called `key` are in `html`, and what they say.
fn rules<'a>(html: &'a str, key: &str) -> Option<(Range<usize>, &'a str)> {
    let (open, close) = scope(key);
    let from = html.find(&open)?;
    let inside = from + open.len();
    let to = inside + html[inside..].find(close)?;
    Some((from..to + close.len(), &html[inside..to]))
}

/// `html` with `part` and the rules `css` in place of `piece`, and nothing else touched; `key` is
/// its name if it has none. Second: how many elements more it holds than it did.
pub fn put(html: &str, piece: &Piece, part: &str, css: &str, key: &str) -> (String, isize) {
    let part = part.trim();
    let key = named(&piece.html).unwrap_or_else(|| key.to_string());
    let to = after_name(part, 0);
    // Its name is said once, whatever the agent left of the one it had.
    let part = match named(part) {
        Some(had) if had == key => part.to_string(),
        _ => format!("{} {NAME}=\"{key}\"{}", &part[..to], &part[to..]),
    };
    let holds = elements(&part).len() as isize - piece.holds as isize;
    let mut out = format!("{}{part}{}", &html[..piece.at.start], &html[piece.at.end..]);
    if let Some((at, _)) = rules(&out, &key) {
        out.replace_range(at, "");
    }
    if !css.trim().is_empty() {
        let (open, close) = scope(&key);
        let all = tags(&out);
        // At the end of the head, after the page's own; before all there is in a page without.
        let end = all
            .iter()
            .find(|t| t.name == "head" && t.kind == Kind::Close);
        let seen = |t: &&Tag| !UNSEEN.contains(&&*t.name) || t.name == "body";
        let at = (end.or_else(|| all.iter().find(seen))).map_or(0, |t| t.at.start);
        out.insert_str(at, &format!("{open}{}{close}", css.trim()));
    }
    (out, holds)
}

/// Why `part` and its rules can't take the place of `was`, in words for the agent.
pub fn wrong(was: &str, part: &str, css: &str) -> Vec<String> {
    let mut out = vec![];
    let all = tags(part.trim());
    let whole = elements(part.trim());
    let one = whole.first().is_some_and(|r| *r == (0..part.trim().len()));
    let (Some(first), Some(old)) = (all.first(), tags(was).into_iter().next()) else {
        return vec![format!("{NEW} has to be the part: one element.")];
    };
    if !one {
        return vec![format!(
            "{NEW} has to be one element, the part itself, with nothing before or after it."
        )];
    }
    if first.name != old.name {
        out.push(format!(
            "The part is a <{}>; {NEW} is a <{}>.",
            old.name, first.name
        ));
    }
    let (had, has) = (attrs(old.attrs), attrs(first.attrs));
    let value = |of: &[(String, &str)], name: &str| {
        (of.iter().find(|(n, _)| n == name)).map_or(String::new(), |(_, v)| v.to_string())
    };
    if value(&had, "id") != value(&has, "id") {
        out.push(format!("Its id is \"{}\": keep it.", value(&had, "id")));
    }
    let classes = value(&has, "class");
    for class in value(&had, "class").split_whitespace() {
        if !classes.split_whitespace().any(|c| c == class) {
            out.push(format!("It has the class \"{class}\": keep it."));
        }
    }
    let mut bad: Vec<_> = (all.iter())
        .filter(|t| t.kind != Kind::Close && NEVER.contains(&&*t.name))
        .map(|t| format!("<{}>", t.name))
        .collect();
    bad.sort();
    bad.dedup();
    if !bad.is_empty() {
        out.push(format!("It may not have {} in it.", bad.join(", ")));
    }
    // What runs on a press stays as it was: none is added.
    let runs = |html: &str| -> BTreeMap<(String, String), usize> {
        let mut out = BTreeMap::new();
        for tag in tags(html) {
            for (name, value) in attrs(tag.attrs) {
                if name.starts_with("on") {
                    *out.entry((name, value.to_string())).or_default() += 1;
                }
            }
        }
        out
    };
    let had = runs(was);
    if (runs(part).iter()).any(|(k, n)| had.get(k).copied().unwrap_or(0) < *n) {
        out.push("It may not run code that the part didn’t.".into());
    }
    let low = css.to_ascii_lowercase();
    if low.contains('<')
        || ["@import", "@font-face", "@layer", "@scope"]
            .iter()
            .any(|w| low.contains(w))
    {
        out.push(format!("{NEW_CSS} may have rules for the part only."));
    }
    if !closes(css) {
        out.push(format!(
            "{NEW_CSS} has a brace or a quote too many, or one too few."
        ));
    }
    let close: String = (low + &part.to_ascii_lowercase())
        .split_whitespace()
        .collect();
    if close.contains("position:fixed") {
        out.push("It may not be fixed to the window.".into());
    }
    out
}

/// Every brace, bracket and quote of `css` is closed, and none that wasn't opened: it can't end
/// the rule that it's put in.
fn closes(css: &str) -> bool {
    let mut open = vec![];
    let mut chars = css.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if chars.next().is_none() {
                    return false;
                }
            }
            '"' | '\'' => loop {
                match chars.next() {
                    Some('\\') => {
                        chars.next();
                    }
                    Some(q) if q == c => break,
                    None | Some('\n') => return false,
                    _ => {}
                }
            },
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                loop {
                    match chars.next() {
                        Some('/') if last == '*' => break,
                        Some(c) => last = c,
                        None => return false,
                    }
                }
            }
            '{' => open.push('}'),
            '(' => open.push(')'),
            '[' => open.push(']'),
            '}' | ')' | ']' if open.pop() != Some(c) => return false,
            _ => {}
        }
    }
    open.is_empty()
}

/// A place on the page: x, y, width, height.
pub type Place = [f32; 4];

/// Where things stand on a page round one of its parts.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Around {
    /// Where the part is.
    pub part: Place,
    /// And where its letters are drawn, which may be a little more.
    #[serde(default)]
    ink: Option<Place>,
    /// What it says that goes out over its own edge.
    #[serde(default)]
    spill: Vec<String>,
    /// All that's neither in it nor round it, in the page's order.
    others: Vec<Other>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Other {
    at: Place,
    words: String,
    /// It says or shows something itself.
    seen: bool,
}

/// What `AROUND_JS` is asked with: the part's number, or its name once it was changed.
pub fn around_js(of: &PartIs) -> String {
    let find = match of {
        PartIs::Numbered(n) => format!("[{NUMBER}=\"{n}\"]"),
        PartIs::Named(key) => format!("[{NAME}=\"{key}\"]"),
    };
    AROUND_JS.replace("/*PART*/null", &serde_json::Value::from(find).to_string())
}

pub enum PartIs {
    Numbered(usize),
    Named(String),
}

/// The name the part has after `put`.
pub fn name_after(piece: &Piece, key: &str) -> String {
    named(&piece.html).unwrap_or_else(|| key.to_string())
}

fn over(a: Place, b: Place) -> bool {
    let within = |n: usize| (a[n] + a[n + 2]).min(b[n] + b[n + 2]) - a[n].max(b[n]) > NEAR;
    within(0) && within(1)
}

impl Around {
    pub fn read(answer: &str) -> Option<Around> {
        let mut read: Around = serde_json::from_str(answer).ok()?;
        let sound = |p: &Place| p.iter().all(|v| v.is_finite() && v.abs() < 1e6);
        if !sound(&read.part)
            || !read.ink.iter().all(sound)
            || !read.others.iter().all(|o| sound(&o.at))
        {
            return None;
        }
        let short = |w: &mut String| *w = w.chars().take(40).collect();
        read.others.iter_mut().for_each(|o| short(&mut o.words));
        read.spill.truncate(3);
        read.spill.iter_mut().for_each(short);
        Some(read)
    }

    /// All it's drawn on.
    pub fn ink(&self) -> Place {
        self.ink.unwrap_or(self.part)
    }

    /// What's wrong with the page now that the part is in it, `was` being how it stood before.
    pub fn moved(&self, was: &Around) -> Vec<String> {
        let mut out = vec![];
        let say = |w: &Other| match w.words.is_empty() {
            true => "a picture or a line".to_string(),
            false => format!("“{}”", w.words),
        };
        let [_, _, w, h] = was.part.map(f32::round);
        let [_, _, nw, nh] = self.part.map(f32::round);
        let size = format!("The part had {w} × {h} points on the page; now it has {nw} × {nh}");
        let apart = |a: &Place, b: &Place| a.iter().zip(b).any(|(a, b)| (a - b).abs() > NEAR);
        if self.others.len() != was.others.len() {
            out.push("There’s more or less on the page beside the part than there was.".into());
        } else {
            let moved: Vec<&Other> = (self.others.iter().zip(&was.others))
                .filter(|(a, b)| b.seen && apart(&a.at, &b.at))
                .map(|(_, b)| b)
                .collect();
            if let Some(first) = moved.first() {
                let more = match moved.len() {
                    1 => String::new(),
                    n => format!(" and {} more", n - 1),
                };
                out.push(format!(
                    "{size}, and that moves other things: {}{more}. It has to fit where it is.",
                    say(first)
                ));
            } else if let Some((now, _)) = (self.others.iter().zip(&was.others))
                .find(|(a, b)| a.seen && over(a.at, self.part) && !over(b.at, was.part))
            {
                out.push(format!("{size}, and stands over {}.", say(now)));
            }
        }
        if !self.spill.is_empty() && self.spill != was.spill {
            let what: Vec<_> = self.spill.iter().map(|s| format!("“{s}”")).collect();
            out.push(format!(
                "This runs out over the part’s edge: {}.",
                what.join(", ")
            ));
        }
        out
    }
}

/// A picture of a page: how large, and its pixels, four bytes each.
#[derive(Clone, Copy)]
pub struct Shot<'a> {
    pub size: (u32, u32),
    pub rgba: &'a [u8],
}

/// How many pixels are another colour between two pictures of a page, `scale` pixels to a point,
/// outside the two places the part has had. Pictures of two sizes differ all over.
pub fn outside(was: Shot, now: Shot, scale: f32, parts: [Place; 2]) -> usize {
    if was.size != now.size {
        return usize::MAX;
    }
    let inside = parts
        .map(|[x, y, w, h]| [x - EDGE, y - EDGE, x + w + EDGE, y + h + EDGE].map(|v| v * scale));
    let within = |x: f32, y: f32| {
        (inside.iter()).any(|[l, t, r, b]| x >= *l && x <= *r && y >= *t && y <= *b)
    };
    let wide = was.size.0.max(1) as usize;
    (was.rgba.chunks_exact(4))
        .zip(now.rgba.chunks_exact(4))
        .enumerate()
        .filter(|(_, (a, b))| a != b && a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > OFF))
        .filter(|(n, _)| !within((n % wide) as f32 + 0.5, (n / wide) as f32 + 0.5))
        .count()
}

/// Whether so many pixels (`outside`) are something, and not how letters were drawn this time.
pub fn differs(pixels: usize, scale: f32) -> bool {
    pixels as f32 > SPECKS as f32 * scale * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<!doctype html>
<html><head><title>A <b> of text</title><style>.x > b { color: red }</style></head>
<body>
<!-- <button>not one</button> -->
<h1 class="big">Hiroshige<br>in rain</h1>
<div class="foot"><p>Until 28 February</p><button id="go" class="main" onclick="book()">Book a time</button></div>
<ul><li>One<li>Two</li></ul>
<svg viewBox="0 0 9 9"><path d="M0 0"/><path d="M1 1"/></svg>
<script>document.write("<button>made</button>")</script>
</body></html>"#;

    fn n(html: &str, begins: &str) -> usize {
        let all = elements(html);
        let is = |r: &Range<usize>| html[r.clone()].starts_with(begins);
        all.iter().position(is).unwrap()
    }

    #[test]
    fn every_element_of_the_text_has_its_own_piece() {
        let all: Vec<&str> = elements(PAGE).into_iter().map(|r| &PAGE[r]).collect();
        assert_eq!(all[0], r#"<h1 class="big">Hiroshige<br>in rain</h1>"#);
        assert_eq!(all[1], "<br>");
        assert!(all[2].starts_with("<div") && all[2].ends_with("</button></div>"));
        // The first of the list was never closed: it has no end to go by, and no number.
        assert!(all.contains(&"<li>Two</li>") && !all.iter().any(|a| a.starts_with("<li>One")));
        assert!(all.contains(&r#"<path d="M1 1"/>"#));
        // What's a comment, a title, a rule or a script isn't an element.
        assert!(
            !all.iter()
                .any(|a| a.contains("not one<") && a.starts_with("<button"))
        );
        assert_eq!(all.iter().filter(|a| a.starts_with("<button")).count(), 1);
        let numbered = number(PAGE);
        assert!(
            numbered.contains(r#"<h1 data-trek-n="0" class="big">Hiroshige<br data-trek-n="1">"#)
        );
        assert_eq!(numbered.matches("data-trek-n").count(), all.len());
    }

    #[test]
    fn odd_text_is_no_trouble() {
        for odd in [
            "",
            "<",
            "</",
            "<a",
            "<a href='",
            "</b></b>",
            "<!-- ",
            "<svg><path/>",
            "<p title=\"a>b\">é</p>",
            "<style>",
            "<a =>x</a>",
            "<İ>",
            "a < b",
            "<b/>x</b>",
        ] {
            let _ = (number(odd), wrong(odd, odd, odd), Piece::of(odd, 0));
        }
        let all = elements("<p title=\"a>b\">é</p>");
        assert_eq!(all, [0..21]);
    }

    #[test]
    fn a_new_part_goes_where_the_old_one_was_and_nowhere_else() {
        let at = n(PAGE, "<button");
        let piece = Piece::of(PAGE, at).unwrap();
        let part =
            r#"<button id="go" class="main" onclick="book()">Book a time, <i>£14</i></button>"#;
        let (once, more) = put(PAGE, &piece, part, "i { font-style: normal }", "k1");
        assert_eq!(more, 1);
        let rules = "<style data-part-rules=\"k1\">\n@scope ([data-part=\"k1\"]) {\n\
                     i { font-style: normal }\n}\n</style>\n";
        let named = part.replacen("<button", "<button data-part=\"k1\"", 1);
        assert_eq!(
            once,
            PAGE.replace(&piece.html, &named)
                .replace("</head>", &format!("{rules}</head>"))
        );
        // Its number is the same: rules have none.
        assert_eq!(n(&once, "<button"), at);
        // Changed again, it's given the rules it has, and they give way to the new ones.
        let piece = Piece::of(&once, at).unwrap();
        assert_eq!(piece.css, "i { font-style: normal }");
        let (twice, more) = put(&once, &piece, part, "", "k2");
        assert_eq!((twice, more), (PAGE.replace(PAGE_BUTTON, &named), 0));
    }

    const PAGE_BUTTON: &str =
        r#"<button id="go" class="main" onclick="book()">Book a time</button>"#;

    #[test]
    fn a_page_without_a_head_gets_the_rules_before_all_else() {
        let page = "<!doctype html>\n<h1>A</h1><p>b</p>";
        let (out, _) = put(page, &Piece::of(page, 1).unwrap(), "<p>c</p>", "a { }", "k");
        assert!(out.starts_with("<!doctype html>\n<style data-part-rules"));
        assert!(out.ends_with("<h1>A</h1><p data-part=\"k\">c</p>"));
    }

    #[test]
    fn what_reaches_past_the_part_is_refused() {
        let ok = |part: &str, css: &str| wrong(PAGE_BUTTON, part, css);
        let part = PAGE_BUTTON.replace("Book a time", "Book, £14");
        assert_eq!(
            ok(
                &part,
                "& { padding: 0 9px } /* } */ i::after { content: '}' }"
            ),
            [""; 0]
        );
        for (part, css) in [
            ("", ""),
            ("Book", ""),
            (&*format!("{part}<p>More</p>"), ""),
            (&format!("{part} and more"), ""),
            ("<a id=\"go\" class=\"main\">Book</a>", ""),
            (&part.replace("id=\"go\"", ""), ""),
            (&part.replace("main", "other"), ""),
            (&part.replace("£14", "<style>p{color:red}</style>"), ""),
            (&part.replace("£14", "<script>1</script>"), ""),
            (&part.replace("£14", "<i onclick=\"x()\">£14</i>"), ""),
            (
                &part.replace("onclick=\"book()\"", "onclick=\"else()\""),
                "",
            ),
            (
                &part.replace("£14", "<i style=\"position : fixed\">£14</i>"),
                "",
            ),
            (&part, "} p { color: red } @media all {"),
            (&part, "i { color: red"),
            (&part, "i { content: \"}\" "),
            (&part, "i { } /* "),
            (&part, "</style><p>"),
            (&part, "@import url(a.css);"),
            (&part, "& { position: fixed }"),
        ] {
            assert!(!ok(part, css).is_empty(), "{part} {css}");
        }
    }

    fn around(part: Place, others: &[(Place, &str)]) -> Around {
        let others: Vec<_> = (others.iter())
            .map(|(at, words)| serde_json::json!({"at": at, "words": words, "seen": true}))
            .collect();
        let said = serde_json::json!({"part": part, "spill": [], "others": others});
        Around::read(&said.to_string()).unwrap()
    }

    #[test]
    fn letters_over_the_edge_of_their_box_are_the_parts_own() {
        let said = r#"{"part":[90,300,470,115],"ink":[90,280,470,150],"others":[]}"#;
        let large = Around::read(said).unwrap();
        assert_eq!(large.ink(), [90., 280., 470., 150.]);
        let plain = around([90., 300., 470., 115.], &[]);
        assert_eq!(plain.ink(), plain.part);
        assert!(Around::read(r#"{"part":[0,0,9,9],"ink":[0,0,1e9,9],"others":[]}"#).is_none());
    }

    #[test]
    fn a_part_may_grow_into_room_nothing_else_has() {
        let beside = ([20., 700., 120., 40.], "Until 28 February");
        let under = ([20., 760., 300., 20.], "Tickets");
        let was = around([200., 700., 100., 44.], &[beside, under]);
        let grown = around([160., 700., 140., 44.], &[beside, under]);
        assert_eq!(grown.moved(&was), [""; 0]);
        // Over what stands beside it, or pushing what's under it, it doesn't fit.
        let over = around([100., 700., 200., 44.], &[beside, under]);
        assert_eq!(
            over.moved(&was),
            [
                "The part had 100 × 44 points on the page; now it has 200 × 44, and stands over \
              “Until 28 February”."
            ]
        );
        let pushed = around(
            [200., 700., 100., 64.],
            &[beside, ([20., 780., 300., 20.], "Tickets")],
        );
        assert!(pushed.moved(&was)[0].contains("moves other things: “Tickets”"));
        assert!(!around(was.part, &[beside]).moved(&was).is_empty());
        for odd in ["", "null", "{}", r#"{"part":[1,2,3,1e9],"others":[]}"#] {
            assert_eq!(Around::read(odd), None);
        }
    }

    #[test]
    fn only_what_is_outside_the_part_is_counted() {
        fn shot(rgba: &[u8], high: u32) -> Shot<'_> {
            Shot {
                size: (100, high),
                rgba,
            }
        }
        let was = vec![255; 100 * 100 * 4];
        let mut now = was.clone();
        let mut paint = |x: usize, y: usize, to: u8| {
            let at = (y * 100 + x) * 4;
            now[at..at + 3].fill(to);
        };
        for (x, y) in (20..40).flat_map(|x| (20..40).map(move |y| (x, y))) {
            paint(x, y, 0);
        }
        paint(80, 80, 0);
        // The same colour, drawn a little lighter.
        paint(81, 80, 250);
        let (was, now) = (shot(&was, 100), shot(&now, 100));
        assert_eq!(outside(was, now, 2., [[10., 10., 10., 10.]; 2]), 1);
        assert!(outside(was, now, 2., [[90., 90., 1., 1.]; 2]) > 300);
        assert!(!differs(1, 2.) && differs(401, 2.));
        assert!(differs(outside(was, shot(&[], 120), 2., [[0.; 4]; 2]), 2.));
    }

    #[test]
    fn parts_are_read_as_a_page_tells_them() {
        let said = serde_json::json!([
            {"n": 4, "kind": "Button", "words": " Book\n a time ", "x": 1, "y": 2, "w": 90, "h": 40},
            {"n": 5, "kind": "Password", "words": "", "x": 1, "y": 2, "w": 90, "h": 40},
            {"n": 6, "kind": "Text", "words": "", "x": 1, "y": 2, "w": 0, "h": 40},
        ]);
        let parts = Part::read(&said.to_string());
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name(), "Button · Book a time");
        assert!(Part::read("no").is_empty());
    }
}
