//! The real page a design starts from: what's there now, before anything is drawn.
//!
//! Trek opens it itself (`crate::designs::real` in the app), out of sight, and keeps with its
//! picture what an agent needs to draw it anew: its words, its measured style, its pictures, its
//! logo and its fonts. An agent has no browser here and needs none.
//!
//! ```text
//! frames/<id>/base.png     the page's picture, as for any frame
//! frames/<id>/real.json    this: its words and style, and which files are its pictures and fonts
//! files/<hash>             those files, shared by the board's pages
//! ```
//!
//! What a page says is someone else's word. It's cut to a length, its files are taken by what's
//! in them and not by their names, and an agent is told that none of it is an instruction.

use super::page;
use super::style::Measured;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Run in Trek's own world of the page; answers what `Real::read` takes.
pub const REAL_JS: &str = include_str!("real.js");

pub(super) const FILE: &str = "real.json";
/// Where an agent finds it in its folder, and what the page it makes may load.
pub const REAL: &str = "real";
pub const PICTURES: &str = "pictures";
const FONTS: &str = "fonts";
const FONTS_CSS: &str = "fonts.css";

const ANSWER_CAP: usize = 4 << 20;
/// How many pictures and fonts of one page are kept, and what one and all of them may weigh.
pub const PICTURES_CAP: usize = 40;
pub const FONTS_CAP: usize = 10;
pub const ONE_CAP: usize = 4 << 20;
pub const ALL_CAP: usize = 20 << 20;

/// One thing that's written on the page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    pub is: String,
    pub words: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
}

/// A picture on the page, and once it's here the file it's kept as.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    /// Its address. `own:` before the name of one that came with the page.
    pub from: String,
    /// `picture`, `ground`, `film` or `logo`.
    pub what: String,
    pub alt: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// What it's called for the agent, and the hash of what's in it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Drawing {
    pub code: String,
    /// The files its shapes are in, until those are put in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub borrows: Vec<String>,
    pub logo: bool,
    pub alt: String,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Face {
    pub family: String,
    pub weight: String,
    pub style: String,
    pub range: String,
    pub src: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
}

/// A page it leads to, by its own menu.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lead {
    pub name: String,
    pub to: String,
    /// It's only at the page's foot.
    pub foot: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Real {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub address: String,
    pub title: String,
    pub about: String,
    /// It asks for a password.
    pub signs: bool,
    /// What its server answered with, where the engine tells: 404, say. 0: it doesn't.
    pub status: u32,
    pub words: Vec<Said>,
    pub pictures: Vec<Picture>,
    pub drawings: Vec<Drawing>,
    pub families: Vec<String>,
    pub faces: Vec<Face>,
    /// Stylesheets it wouldn't let anyone read: its fonts may be named there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sheets: Vec<String>,
    pub leads: Vec<Lead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<Measured>,
    /// Its pictures and fonts have been fetched, whatever came of it.
    pub fetched: bool,
}

/// `words` on one line, `most` characters of it.
fn cut(words: &mut String, most: usize) {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    *words = line.chars().take(most).collect();
}

/// An address without what comes after its path, which can be a key to it.
fn bare(address: &mut String) {
    if let Some(at) = address.find(['?', '#']).filter(|at| *at > 0) {
        address.truncate(at);
    }
}

impl Real {
    /// A page's answer, held to a length and to what it may say.
    pub fn read(answer: &str) -> Option<Real> {
        if answer.len() > ANSWER_CAP {
            return None;
        }
        let mut r: Real = serde_json::from_str(answer).ok()?;
        r.clean();
        // Trek's to say, not the page's.
        (r.address, r.style, r.fetched) = (String::new(), None, false);
        for p in &mut r.pictures {
            (p.name, p.file) = Default::default();
        }
        for f in &mut r.faces {
            (f.name, f.file) = Default::default();
        }
        Some(r)
    }

    fn clean(&mut self) {
        cut(&mut self.title, 200);
        cut(&mut self.about, 400);
        self.words.truncate(700);
        for w in &mut self.words {
            cut(&mut w.is, 10);
            cut(&mut w.words, 620);
            cut(&mut w.to, 200);
            bare(&mut w.to);
        }
        let place = |v: f32| v.is_finite() && v.abs() < 1e6;
        self.pictures.truncate(160);
        self.pictures.retain_mut(|p| {
            cut(&mut p.alt, 160);
            cut(&mut p.what, 10);
            p.from.len() < 4096 && [p.x, p.y, p.w, p.h].iter().all(|v| place(*v))
        });
        self.drawings.truncate(48);
        self.drawings.retain_mut(|d| {
            cut(&mut d.alt, 80);
            d.borrows.truncate(8);
            d.borrows.retain(|b| b.len() < 4096);
            d.code.len() < 200_000 && d.code.trim_start().starts_with("<svg")
        });
        self.families.truncate(20);
        for f in &mut self.families {
            cut(f, 80);
        }
        self.faces.truncate(300);
        for f in &mut self.faces {
            cut(&mut f.family, 80);
            cut(&mut f.weight, 20);
            cut(&mut f.style, 20);
            cut(&mut f.range, 200);
            f.src.truncate(4);
            f.src.retain(|s| s.len() < 4096);
        }
        self.sheets.truncate(12);
        self.leads.truncate(40);
        self.leads.retain_mut(|l| {
            cut(&mut l.name, 40);
            bare(&mut l.to);
            !l.name.is_empty() && l.to.len() < 2048
        });
    }

    /// Whether it's a form for signing in and little else. A page that also has one is a page.
    pub fn only_signs(&self) -> bool {
        let words: usize = self.words.iter().map(|w| w.words.chars().count()).sum();
        self.signs && words < 400
    }

    /// What was kept of the page of the frame `id` on the board in `dir`.
    pub fn kept(dir: &Path, id: &str) -> Option<Real> {
        let path = dir.join("frames").join(id).join(FILE);
        let there = std::fs::symlink_metadata(&path).ok()?;
        if !there.is_file() || there.len() > 2 * ANSWER_CAP as u64 {
            return None;
        }
        let mut r: Real = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        // A board can come from anywhere.
        r.clean();
        cut(&mut r.address, 2048);
        r.style = r
            .style
            .and_then(|s| Measured::read(&serde_json::to_string(&s).ok()?));
        let hash = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
        for (name, file) in (r.pictures.iter_mut().map(|p| (&mut p.name, &mut p.file)))
            .chain(r.faces.iter_mut().map(|f| (&mut f.name, &mut f.file)))
        {
            if !hash(file) || !plain(name) {
                name.clear();
                file.clear();
            }
        }
        Some(r)
    }

    /// Whole or not at all, in the frame's folder.
    pub fn keep(&self, dir: &Path, id: &str) -> anyhow::Result<()> {
        let of = dir.join("frames").join(id);
        crate::durable::make_folder(&of)?;
        let new = of.join(format!("{FILE}.new"));
        super::write_out(&new, &serde_json::to_vec(self)?)?;
        crate::durable::rename(&new, &of.join(FILE))?;
        Ok(())
    }

    /// What to fetch for it, the ones that matter most first: its logo, its largest pictures, and
    /// of its fonts one file for each weight, in the letters most pages are written in.
    pub fn wanted(&self) -> Vec<String> {
        let mut pictures: Vec<&Picture> = (self.pictures.iter())
            .filter(|p| p.file.is_empty() && !p.from.starts_with(OWN) && p.w * p.h >= 400.)
            .collect();
        pictures.sort_by(|a, b| {
            let first = |p: &Picture| (p.what != "logo", p.what == "ground");
            (first(a).cmp(&first(b))).then((b.w * b.h).total_cmp(&(a.w * a.h)))
        });
        let pictures = pictures.into_iter().take(PICTURES_CAP).map(|p| &p.from);
        let mut shapes: Vec<&String> = self.drawings.iter().flat_map(|d| &d.borrows).collect();
        shapes.sort();
        shapes.dedup();
        let shapes = (shapes.into_iter().filter(|s| !s.starts_with(OWN))).take(8);
        let fonts = self.chosen_faces().into_iter();
        let fonts = fonts.filter_map(|n| self.faces[n].best());
        (shapes.chain(pictures).chain(fonts)).cloned().collect()
    }

    /// One face for each family, weight and slant: that with the plain letters, where a font comes
    /// in pieces.
    fn chosen_faces(&self) -> Vec<usize> {
        let mut chosen: BTreeMap<(&str, &str, &str), usize> = BTreeMap::new();
        for (n, f) in self.faces.iter().enumerate() {
            let latin = f.range.is_empty() || {
                let first = f.range.split(',').next().unwrap_or_default().trim();
                ["U+0000", "U+0-", "U+00-", "U+0020", "U+20-"]
                    .iter()
                    .any(|l| first.to_ascii_uppercase().starts_with(l))
            };
            if latin && f.best().is_some() {
                chosen.entry((&f.family, &f.weight, &f.style)).or_insert(n);
            }
        }
        let mut chosen: Vec<usize> = chosen.into_values().collect();
        chosen.sort();
        chosen.truncate(FONTS_CAP);
        chosen
    }

    /// The fonts a stylesheet names that the page itself couldn't be read for.
    pub fn read_sheet(&mut self, css: &str, address: &str) {
        let used: Vec<String> = self.families.iter().map(|f| f.to_lowercase()).collect();
        for face in faces(css, address) {
            if used.contains(&face.family.to_lowercase()) && self.faces.len() < 300 {
                self.faces.push(face);
            }
        }
    }

    /// Those files that came, each by its address, kept in the board in `dir`. What a file is is
    /// read from its first bytes; one that's neither a picture nor a font is left out.
    pub fn take(&mut self, dir: &Path, came: &BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
        let mut names: std::collections::HashSet<String> = (self.pictures.iter())
            .map(|p| p.name.clone())
            .chain(self.faces.iter().map(|f| f.name.clone()))
            .collect();
        let mut weight = 0;
        let mut one = |bytes: &Vec<u8>, wants: &str, said: &str| {
            let end = end_of(bytes)?;
            let font = ["woff2", "woff", "ttf", "otf"].contains(&end);
            if font != (wants == FONTS) || bytes.len() > ONE_CAP {
                return None;
            }
            weight += bytes.len();
            if weight > ALL_CAP {
                return None;
            }
            let stem = match super::letters(said) {
                s if s.is_empty() => wants.trim_end_matches('s').to_string(),
                s => s,
            };
            let name = (1..)
                .map(|n| match n {
                    1 => format!("{stem}.{end}"),
                    n => format!("{stem}-{n}.{end}"),
                })
                .find(|n| !names.contains(n) && page::kind(n).is_some())?;
            names.insert(name.clone());
            Some(name)
        };
        for p in &mut self.pictures {
            let Some(bytes) = came.get(&p.from).filter(|_| p.file.is_empty()) else {
                continue;
            };
            let mut said = stem_of(&p.from);
            if p.what == "logo" && !said.to_lowercase().contains("logo") {
                said = format!("logo {said}");
            }
            if let Some(name) = one(bytes, PICTURES, &said) {
                (p.name, p.file) = (name, page::share(dir, bytes)?);
            }
        }
        for n in self.chosen_faces() {
            let f = &mut self.faces[n];
            let Some(bytes) = f.best().and_then(|a| came.get(a)) else {
                continue;
            };
            let said = format!(
                "{} {} {}",
                f.family,
                f.weight,
                f.style.replace("normal", "")
            );
            if let Some(name) = one(bytes, FONTS, &said) {
                (f.name, f.file) = (name, page::share(dir, bytes)?);
            }
        }
        for d in self.drawings.iter_mut().filter(|d| !d.borrows.is_empty()) {
            d.code = borrowed(&d.code, came);
            d.borrows.clear();
        }
        // They're here, and what comes after a `?` may be a key to them: a board is handed on.
        for p in &mut self.pictures {
            bare(&mut p.from);
        }
        for src in self.faces.iter_mut().flat_map(|f| &mut f.src) {
            bare(src);
        }
        self.sheets.clear();
        self.fetched = true;
        Ok(())
    }

    /// Its words as an agent reads them, in the order they stand on the page.
    pub fn told(&self) -> String {
        let mut out = vec![format!("# {}", self.title)];
        if !self.address.is_empty() {
            out.push(self.address.clone());
        }
        if !self.about.is_empty() {
            out.push(format!("Described as: {}", self.about));
        }
        out.push("\nWhat it says, from the top down:\n".into());
        for w in &self.words {
            let to = match w.to.is_empty() {
                true => String::new(),
                false => format!(" (leads to {})", w.to),
            };
            out.push(match w.is.as_str() {
                h if h.len() == 2 && h.starts_with('h') => {
                    let n: usize = h[1..].parse().unwrap_or(2);
                    format!("\n{} {}{to}", "#".repeat(n.clamp(1, 6)), w.words)
                }
                "button" => format!("[button] {}{to}", w.words),
                "nav" => format!("[menu] {}{to}", w.words),
                "foot" => format!("[foot] {}{to}", w.words),
                "item" => format!("- {}{to}", w.words),
                "quote" => format!("> {}", w.words),
                "code" => format!("[code] {}", w.words),
                _ => format!("{}{to}", w.words),
            });
        }
        let here: Vec<&Picture> = self
            .pictures
            .iter()
            .filter(|p| !p.file.is_empty())
            .collect();
        if !here.is_empty() {
            out.push("\nIts pictures, from the top down:\n".into());
            for p in here {
                let what = match p.what.as_str() {
                    "logo" => "its logo, ",
                    "ground" => "behind other things, ",
                    "film" => "the first picture of a film, ",
                    _ => "",
                };
                let alt = match p.alt.is_empty() {
                    true => String::new(),
                    false => format!(": {}", p.alt),
                };
                out.push(format!(
                    "- {PICTURES}/{} ({what}{} × {} at {} down){alt}",
                    p.name,
                    p.w.round(),
                    p.h.round(),
                    p.y.round()
                ));
            }
        }
        out.join("\n") + "\n"
    }
}

/// Before the name of a file that came with a page.
pub const OWN: &str = "own:";

impl Face {
    /// The file of it to have: the smallest kind there is.
    fn best(&self) -> Option<&String> {
        let is = |end: &str| {
            let of = |s: &&String| s.split(['?', '#']).next().is_some_and(|s| s.ends_with(end));
            self.src.iter().find(of)
        };
        (is(".woff2").or_else(|| is(".woff")).or_else(|| is(".ttf")))
            .or_else(|| is(".otf"))
            .or(self.src.first())
            .filter(|s| !s.starts_with(OWN))
    }
}

/// What a file is, by its first bytes: the end of its name.
fn end_of(bytes: &[u8]) -> Option<&'static str> {
    let starts = |s: &[u8]| bytes.starts_with(s);
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if starts(&[0xff, 0xd8, 0xff]) {
        return Some("jpg");
    }
    if starts(b"GIF8") {
        return Some("gif");
    }
    if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some("webp");
    }
    if bytes.get(4..12) == Some(b"ftypavif") || bytes.get(4..12) == Some(b"ftypavis") {
        return Some("avif");
    }
    if starts(b"wOF2") {
        return Some("woff2");
    }
    if starts(b"wOFF") {
        return Some("woff");
    }
    if starts(b"OTTO") {
        return Some("otf");
    }
    if starts(&[0, 1, 0, 0]) || starts(b"true") {
        return Some("ttf");
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(600)]).to_lowercase();
    let head = head.trim_start_matches('\u{feff}').trim_start();
    let svg = head.starts_with("<svg")
        || ((head.starts_with("<?xml") || head.starts_with("<!--")) && head.contains("<svg"));
    svg.then_some("svg")
}

/// The name of the file an address leads to, without its ending.
/// The drawing `code` with the shapes it borrows from the files that `came` put in, and without
/// those that didn't come.
fn borrowed(code: &str, came: &BTreeMap<String, Vec<u8>>) -> String {
    let mut out = String::new();
    let mut rest = code;
    while let Some(at) = rest.find("<use") {
        let (before, from) = rest.split_at(at);
        out += before;
        let Some(end) = from.find('>') else { break };
        let (tag, after) = from.split_at(end + 1);
        rest = match tag.ends_with("/>") {
            true => after,
            false => after.split_once("</use>").map_or("", |(_, r)| r),
        };
        let of = attribute(tag, "href").replace("&amp;", "&");
        let shape = of.rsplit_once('#').and_then(|(file, id)| {
            let file = came.get(file).filter(|b| b.len() < 1_000_000)?;
            shape(std::str::from_utf8(file).ok()?, id)
        });
        let Some(shape) = shape.filter(|s| s.len() < 60_000 && !s.contains("<script")) else {
            continue;
        };
        let given = ["class", "fill", "stroke", "transform", "style", "opacity"];
        let given = given.iter().map(|a| (a, attribute(tag, a)));
        let given: String = given
            .filter(|(_, v)| !v.is_empty())
            .map(|(a, v)| format!(" {a}=\"{v}\""))
            .collect();
        out += &format!("<g{given}>{shape}</g>");
    }
    out + rest
}

/// What the attribute `name` of `tag` says.
fn attribute<'a>(tag: &'a str, name: &str) -> &'a str {
    let says = |quote: char| {
        let (_, after) = tag.split_once(&format!(" {name}={quote}"))?;
        after.split_once(quote).map(|(says, _)| says)
    };
    says('"').or_else(|| says('\'')).unwrap_or_default()
}

/// The shape called `id` in the file `svg`: itself, or what's in it where it's one to be borrowed
/// whole.
fn shape(svg: &str, id: &str) -> Option<String> {
    let at = [format!(" id=\"{id}\""), format!(" id='{id}'")]
        .iter()
        .find_map(|a| svg.find(a.as_str()))?;
    let from = &svg[svg[..at].rfind('<')?..];
    let name: String = (from[1..].chars())
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    let open = from.find('>')? + 1;
    let tag = &from[..open];
    if name.is_empty() || tag.ends_with("/>") {
        return (!name.is_empty()).then(|| tag.to_string());
    }
    // Its own end, past those of others of its kind inside it.
    let (opens, closes) = (format!("<{name}"), format!("</{name}>"));
    let begins = |at: usize| {
        let tag = &from[at + opens.len()..];
        let end = tag.find('>').unwrap_or_default();
        tag.starts_with([' ', '>', '\n', '\t']) && !tag[..end].ends_with('/')
    };
    let (mut deep, mut to) = (1, open);
    while deep > 0 {
        let close = to + from[to..].find(&closes)?;
        deep += from[to..close]
            .match_indices(&opens)
            .filter(|(n, _)| begins(to + n))
            .count();
        deep -= 1;
        to = close + closes.len();
    }
    if !["symbol", "svg"].contains(&&*name) {
        return Some(from[..to].to_string());
    }
    let inside = &from[open..to - closes.len()];
    Some(match attribute(tag, "viewBox") {
        "" => inside.to_string(),
        view => format!("<svg viewBox=\"{view}\" width=\"100%\" height=\"100%\">{inside}</svg>"),
    })
}

fn stem_of(address: &str) -> String {
    let path = address.split(['?', '#']).next().unwrap_or_default();
    let path = path.split_once("://").map_or(path, |(_, rest)| {
        rest.split_once('/').map_or("", |(_, path)| path)
    });
    let last = path.rsplit('/').find(|p| !p.is_empty()).unwrap_or_default();
    last.rsplit_once('.').map_or(last, |(stem, _)| stem).into()
}

/// The fonts a stylesheet at `address` names.
fn faces(css: &str, address: &str) -> Vec<Face> {
    let base = reqwest::Url::parse(address).ok();
    let mut out = vec![];
    for block in css.split("@font-face").skip(1).take(400) {
        let Some(block) = (block.split_once('{')).and_then(|(_, b)| b.split_once('}')) else {
            continue;
        };
        let mut f = Face::default();
        // An address may have a semicolon in it, but only in quotes, which those that matter lack.
        for line in block.0.split(';') {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            let said = value.trim_matches(['"', '\'']).to_string();
            match name.trim().to_ascii_lowercase().as_str() {
                "font-family" => f.family = said,
                "font-weight" => f.weight = said,
                "font-style" => f.style = said,
                "unicode-range" => f.range = said,
                "src" => {
                    for part in value.split("url(").skip(1).take(4) {
                        let at = part.split(')').next().unwrap_or_default();
                        let at = at.trim().trim_matches(['"', '\'']);
                        let whole = base.as_ref().and_then(|b| b.join(at).ok());
                        f.src.extend(whole.map(|u| u.to_string()));
                    }
                }
                _ => {}
            }
        }
        if !f.family.is_empty() && !f.src.is_empty() {
            out.push(f);
        }
    }
    out
}

/// A real page as it's laid out for an agent: what it's called there, and what's known of it.
pub struct Laid<'a> {
    pub name: String,
    pub real: &'a Real,
}

/// What the nth real page's files are called in the folder `REAL`, before their endings. Never a
/// name an agent takes for a file of its own.
pub fn stem(n: usize, name: &str) -> String {
    match super::letters(name) {
        s if s.is_empty() => format!("{}-page", n + 1),
        s => format!("{}-{s}", n + 1),
    }
}

/// Put what's known of `pages` in the folder `of`, where an agent draws from them: words and
/// style each, and their pictures and fonts once, from the board in `dir`. `theirs`: it's
/// somebody else's page, to be learned from and not taken from.
pub fn lay(dir: &Path, of: &Path, pages: &[Laid], theirs: bool) -> anyhow::Result<()> {
    let mut there: BTreeMap<String, String> = BTreeMap::new();
    let mut css = String::new();
    for (n, page) in pages.iter().enumerate() {
        let mut real = page.real.clone();
        let stem = stem(n, &page.name);
        let mut put = |real_name: &mut String, file: &str, folder: &str| -> anyhow::Result<bool> {
            // Two pages have the same logo, or two pictures of the same name.
            if let Some((name, _)) = there.iter().find(|(_, f)| *f == file) {
                *real_name = name.rsplit('/').next().unwrap_or(name).to_string();
                return Ok(false);
            }
            let mut name = real_name.clone();
            let mut k = 2;
            while there.contains_key(&format!("{folder}/{name}")) {
                let (stem, end) = real_name.rsplit_once('.').unwrap_or((real_name, ""));
                name = format!("{stem}-{}-{k}.{end}", n + 1);
                k += 1;
            }
            let Some(bytes) = page::shared(dir, file) else {
                real_name.clear();
                return Ok(false);
            };
            super::put(of, &format!("{folder}/{name}"), &bytes)?;
            there.insert(format!("{folder}/{name}"), file.to_string());
            *real_name = name;
            Ok(true)
        };
        if theirs {
            for p in &mut real.pictures {
                p.file.clear();
            }
        } else {
            for p in real.pictures.iter_mut().filter(|p| !p.file.is_empty()) {
                put(&mut p.name, &p.file.clone(), PICTURES)?;
                if p.name.is_empty() {
                    p.file.clear();
                }
            }
            for f in real.faces.iter_mut().filter(|f| !f.file.is_empty()) {
                if put(&mut f.name, &f.file.clone(), FONTS)? {
                    let or = |s: &str| if s.is_empty() { "normal" } else { s }.to_string();
                    css += &format!(
                        "@font-face {{ font-family: \"{}\"; font-weight: {}; font-style: {}; \
                         src: url(\"{FONTS}/{}\"); }}\n",
                        f.family.replace(['"', '\\', '\n'], ""),
                        or(&f.weight),
                        or(&f.style),
                        f.name
                    );
                }
            }
        }
        let mut told = real.told();
        if !theirs {
            // The same drawing stands on every page: the first has it.
            for (k, d) in real.drawings.iter().enumerate() {
                let what = if d.logo { "logo" } else { "drawing" };
                let of_it = (there.iter()).find(|(_, f)| **f == d.code);
                let name = match of_it {
                    Some((name, _)) => name.clone(),
                    None => {
                        let called: String = super::letters(&d.alt).chars().take(30).collect();
                        let called = match called.is_empty() {
                            true => String::new(),
                            false => format!("-{called}"),
                        };
                        let name = format!("{PICTURES}/{what}{called}-{}-{}.svg", n + 1, k + 1);
                        super::put(of, &name, d.code.as_bytes())?;
                        there.insert(name.clone(), d.code.clone());
                        name
                    }
                };
                told += &format!(
                    "- {name} ({}, {} × {}) {}\n",
                    if d.logo {
                        "its logo, drawn"
                    } else {
                        "a drawing"
                    },
                    d.w.round(),
                    d.h.round(),
                    d.alt
                );
            }
        }
        super::put(of, &format!("{REAL}/{stem}.md"), told.as_bytes())?;
        if let Some(style) = &real.style {
            let words = format!("{}\n\n{}", style.words(&page.name), style.values());
            super::put(of, &format!("{REAL}/{stem}-style.md"), words.as_bytes())?;
        }
    }
    if !css.is_empty() {
        super::put(of, FONTS_CSS, css.as_bytes())?;
    }
    Ok(())
}

/// Put the pictures the person attached in the folder `of`, where a page can show them. Their
/// names there.
pub fn lay_given(of: &Path, with: &[std::path::PathBuf]) -> Vec<String> {
    let mut names = vec![];
    for (n, path) in with.iter().enumerate().take(PICTURES_CAP) {
        let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= ALL_CAP as u64);
        let Some(bytes) = small.then(|| std::fs::read(path).ok()).flatten() else {
            continue;
        };
        let end = end_of(&bytes).filter(|e| !["woff2", "woff", "ttf", "otf"].contains(e));
        let Some(end) = end else { continue };
        let stem = stem_of(&path.to_string_lossy().replace('\\', "/"));
        let stem = super::letters(&stem);
        let name = format!("{PICTURES}/given-{}-{stem}.{end}", n + 1);
        if super::put(of, &name, &bytes).is_ok() {
            names.push(name);
        }
    }
    names
}

/// A file's name Trek gave, and nothing that leads elsewhere.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && (name.bytes()).all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        && page::kind(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designs::tests::temp;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest of it";

    fn page() -> Real {
        let said = serde_json::json!({
            "title": "Lamps  by\nhand",
            "address": "https://elsewhere.example",
            "fetched": true,
            "words": [
                { "is": "h1", "words": "Light, made slowly" },
                { "is": "button", "words": "Buy a lamp", "to": "/shop?key=secret" },
            ],
            "pictures": [
                { "from": "https://lamps.example/img/hero.png?sig=abc", "what": "ground", "w": 1440, "h": 700 },
                { "from": "https://lamps.example/mark.png", "what": "logo", "w": 90, "h": 30, "file": "x" },
                { "from": "https://lamps.example/dot.png", "what": "picture", "w": 4, "h": 4 },
            ],
            "families": ["Karla"],
            "faces": [
                { "family": "Karla", "weight": "400", "range": "U+0370-03FF", "src": ["https://f.example/greek.woff2"] },
                { "family": "Karla", "weight": "400", "range": "U+0000-00FF", "src": ["https://f.example/latin.woff2"] },
            ],
            "leads": [{ "name": "Prices", "to": "https://lamps.example/prices?x=1" }],
        });
        Real::read(&said.to_string()).unwrap()
    }

    #[test]
    fn a_page_says_whats_on_it_and_nothing_of_what_trek_knows() {
        let r = page();
        assert_eq!(r.title, "Lamps by hand");
        assert!(
            r.address.is_empty() && !r.fetched,
            "those are Trek's to say"
        );
        assert!(r.pictures.iter().all(|p| p.file.is_empty()));
        assert_eq!(r.words[1].to, "/shop", "a key in an address is left out");
        assert_eq!(r.leads[0].to, "https://lamps.example/prices");
        assert!(Real::read("no").is_none());
    }

    #[test]
    fn the_logo_is_fetched_first_and_of_a_font_the_letters_most_pages_have() {
        assert_eq!(
            page().wanted(),
            [
                "https://lamps.example/mark.png",
                "https://lamps.example/img/hero.png?sig=abc",
                "https://f.example/latin.woff2",
            ]
        );
    }

    #[test]
    fn a_logo_that_borrows_its_shapes_is_whole_once_they_came() {
        let from = "https://lamps.example/mark.svg?v=1&w=2";
        let code = "<svg viewBox=\"0 0 9 9\"><use fill=\"red\" \
                    href=\"https://lamps.example/mark.svg?v=1&amp;w=2#post\"/><use \
                    href=\"https://lamps.example/mark.svg?v=1&amp;w=2#sign\"></use><use \
                    href=\"https://lamps.example/gone.svg#a\"/></svg>";
        let file = "<svg><defs><path id=\"post\" d=\"M1 1\"/><symbol id=\"sign\" \
                    viewBox=\"0 0 4 4\"><g><g/></g></symbol><g id=\"two\"><g><g/></g><glyph/></g></defs></svg>";
        let mut r = page();
        r.drawings = vec![Drawing {
            code: code.into(),
            borrows: vec![from.into()],
            logo: true,
            ..Drawing::default()
        }];
        assert_eq!(r.wanted()[0], from);
        let dir = temp();
        let came = BTreeMap::from([(from.to_string(), file.as_bytes().to_vec())]);
        r.take(dir.path(), &came).unwrap();
        assert_eq!(
            r.drawings[0].code,
            "<svg viewBox=\"0 0 9 9\"><g fill=\"red\"><path id=\"post\" d=\"M1 1\"/></g><g><svg \
             viewBox=\"0 0 4 4\" width=\"100%\" height=\"100%\"><g><g/></g></svg></g></svg>"
        );
        assert!(r.drawings[0].borrows.is_empty());
        let two = "<g id=\"two\"><g><g/></g><glyph/></g>";
        assert_eq!(shape(file, "two").unwrap(), two);
    }

    #[test]
    fn what_came_is_kept_by_whats_in_it_and_laid_where_an_agent_finds_it() {
        let (dir, of) = (temp(), temp());
        let mut r = page();
        let came = BTreeMap::from([
            (
                "https://lamps.example/img/hero.png?sig=abc".to_string(),
                PNG.to_vec(),
            ),
            // It says it's a picture, and is a page.
            (
                "https://lamps.example/mark.png".to_string(),
                b"<html>".to_vec(),
            ),
            (
                "https://f.example/latin.woff2".to_string(),
                b"wOF2 and on".to_vec(),
            ),
        ]);
        r.take(dir.path(), &came).unwrap();
        assert_eq!(r.pictures[0].name, "hero.png");
        assert_eq!(r.pictures[0].from, "https://lamps.example/img/hero.png");
        assert!(r.pictures[1].file.is_empty());
        r.keep(dir.path(), "home").unwrap();
        let kept = Real::kept(dir.path(), "home").unwrap();
        assert_eq!(kept, r);
        let pages = [Laid {
            name: "Home".into(),
            real: &kept,
        }];
        lay(dir.path(), of.path(), &pages, false).unwrap();
        assert_eq!(
            std::fs::read(of.path().join("pictures/hero.png")).unwrap(),
            PNG
        );
        let said = std::fs::read_to_string(of.path().join("real/1-home.md")).unwrap();
        assert!(said.contains("# Light, made slowly") && said.contains("pictures/hero.png"));
        let css = std::fs::read_to_string(of.path().join("fonts.css")).unwrap();
        assert!(css.contains("font-family: \"Karla\"") && css.contains(".woff2"));
        // Somebody else's: its words and its picture, and nothing to put on a page.
        let of = temp();
        lay(dir.path(), of.path(), &pages, true).unwrap();
        assert!(of.path().join("real/1-home.md").is_file());
        assert!(!of.path().join("pictures").exists() && !of.path().join("fonts.css").exists());
    }

    #[test]
    fn a_board_from_elsewhere_cant_name_a_file_outside_it() {
        let dir = temp();
        let mut r = page();
        r.pictures[0].name = "../../hero.png".into();
        r.pictures[0].file = "../secret".into();
        r.keep(dir.path(), "home").unwrap();
        let kept = Real::kept(dir.path(), "home").unwrap();
        assert!(kept.pictures[0].name.is_empty() && kept.pictures[0].file.is_empty());
    }

    #[test]
    fn attached_pictures_are_there_to_be_shown_and_a_document_isnt() {
        let (from, of) = (temp(), temp());
        let (shop, notes) = (from.path().join("Our shop.png"), from.path().join("a.pdf"));
        std::fs::write(&shop, PNG).unwrap();
        std::fs::write(&notes, b"%PDF-1.7").unwrap();
        let given = lay_given(of.path(), &[notes, shop]);
        assert_eq!(given.len(), 1);
        assert!(given[0].starts_with("pictures/given-2-") && given[0].ends_with(".png"));
        assert!(of.path().join(&given[0]).is_file());
    }
}
