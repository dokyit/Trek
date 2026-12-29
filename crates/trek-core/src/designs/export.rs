//! Screens taken off a board, for people who don't have Trek: a web page that opens by itself, a
//! picture, or a PDF. Each file is called what its screen is called.
//!
//! A web page has all it loads in it, so that one file is the whole of it. What only a script of
//! its names can't be put in, and goes beside it under the name the script knows. Several pages
//! are a folder of them, and what leads from one to another on the board's pages leads there: by
//! the file its agent knew the other page as (`Frame::drawn`), or by what the link says.

use super::page::{ENTRY, Files, kind, named, within};
use super::part::{Kind as Of, attrs, find, tags};
use super::{Frame, Kept, letters};
use base64::Engine as _;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// A file to be written: its name, with `/` between folders, and what's in it.
pub type File = (String, Vec<u8>);

/// What each of `frames` is called as a file, without its ending: its own name, as far as every
/// system can write it, and no two alike.
pub fn names(frames: &[Frame]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in frames {
        let base = called(&f.name);
        let mut name = base.clone();
        for n in 2.. {
            let same = |o: &String| o.to_lowercase() == name.to_lowercase();
            if !out.iter().any(same) {
                break;
            }
            name = format!("{base} {n}");
        }
        out.push(name);
    }
    out
}

/// `name` as a file or a folder may be called on every system.
pub fn called(name: &str) -> String {
    let plain = |c: char| match c {
        '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
        c if c.is_control() => ' ',
        c => c,
    };
    let name: String = name.chars().map(plain).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(80).collect();
    // One that begins with a dot is hidden, and Windows drops one it ends with.
    let name = name.trim_matches(['.', ' ']).to_string();
    let stem = name.split('.').next().unwrap_or_default().to_lowercase();
    let port = |s: &str| {
        (s.strip_prefix("com").or(s.strip_prefix("lpt")))
            .is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    match stem.as_str() {
        "" => "Screen".into(),
        s if matches!(s, "con" | "prn" | "aux" | "nul") || port(s) => format!("{name} screen"),
        _ => name,
    }
}

/// `frames` of the board `kept` as web pages: the pages first, in their order, then what goes
/// beside them.
pub fn web(kept: &Kept, frames: &[Frame]) -> anyhow::Result<Vec<File>> {
    let names = names(frames);
    let mut pages = vec![];
    for (f, name) in frames.iter().zip(&names) {
        let files = match f.page {
            true => Files::kept(&kept.dir, &f.id)?,
            false => pictured(name, f, std::fs::read(super::base(&kept.dir, &f.id))?),
        };
        let (html, mut left) = inside(&files);
        if f.drawn.is_some() {
            // The others that were drawn with it have files of their own by now, if they go too.
            left.retain(|n| !(0..super::work::TAKES).any(|m| super::work::page_file(m) == *n));
        }
        pages.push(((html, left), files));
    }
    // Two pages that load different things by one name can't stand in one folder.
    let mut beside: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut folders: Vec<String> = vec![];
    // Two names that differ only in their capitals are one on most computers.
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let mut called = names.clone();
    for (m, (((_, left), files), name)) in pages.iter().zip(&names).enumerate() {
        let of = |n: &str| files.bytes(n).unwrap_or_default().to_vec();
        let taken = left.iter().any(|n| {
            (beside.iter()).any(|(there, what)| same(there, n) && (there != n || *what != of(n)))
                || names.iter().any(|page| same(&format!("{page}.html"), n))
        });
        // What it loads by its own name keeps that, and the page gives way.
        while left.iter().any(|n| same(&format!("{}.html", called[m]), n)) {
            called[m].push_str("-page");
        }
        let folder = match taken {
            true => format!("{name}/"),
            false => String::new(),
        };
        for n in left {
            beside.insert(format!("{folder}{n}"), of(n));
        }
        folders.push(folder);
    }
    let mut out = vec![];
    for (n, ((html, _), _)) in pages.iter().enumerate() {
        let to = |m: usize| {
            let up = if folders[n].is_empty() { "" } else { "../" };
            encoded(&format!("{up}{}{}.html", folders[m], called[m]))
        };
        let html = linked(html, n, frames, &to);
        out.push((
            format!("{}{}.html", folders[n], called[n]),
            html.into_bytes(),
        ));
    }
    out.extend(beside);
    Ok(out)
}

/// The page of the frame `f` as one text, to be pasted elsewhere: its links are as in a file of it
/// alone (`web`), as nobody else knows the names its agent knew the others by. `true`: its pictures weigh more
/// than anyone wants to paste (`most` bytes), and aren't in it.
pub fn text(kept: &Kept, f: &Frame, most: usize) -> anyhow::Result<(String, bool)> {
    let files = Files::kept(&kept.dir, &f.id)?;
    let (html, _) = inside(&files);
    let (html, bare) = match html.len() <= most {
        true => (html, false),
        false => (files.html(), true),
    };
    let alone = std::slice::from_ref(f);
    let to = |_| encoded(&format!("{}.html", called(&f.name)));
    Ok((linked(&html, 0, alone, &to), bare))
}

/// A page that shows one picture.
fn pictured(name: &str, f: &Frame, png: Vec<u8>) -> Files {
    let name = (name.replace('&', "&amp;").replace('<', "&lt;")).replace('"', "&quot;");
    let html = format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n<title>{name}</title>\n\
         <style>body {{ margin: 0 }} img {{ display: block; width: {}px; max-width: 100%; \
         margin: 0 auto }}</style>\n</head>\n<body>\n<img src=\"screen.png\" alt=\"{name}\">\n\
         </body>\n</html>\n",
        f.w.round()
    );
    Files::only(html).with("screen.png", png)
}

/// Where `part` is in `whole`, when it's a piece of it: the value of an attribute without one isn't.
fn range(whole: &str, part: &str) -> Option<Range<usize>> {
    let from = (part.as_ptr() as usize).checked_sub(whole.as_ptr() as usize)?;
    let to = from.checked_add(part.len())?;
    (to <= whole.len()).then_some(from..to)
}

/// The value of an attribute as it reads, and as it's written: in either kind of quotes.
fn plain(value: &str) -> String {
    (value.replace("&quot;", "\"").replace("&#34;", "\""))
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn written(value: &str) -> String {
    (value.replace('&', "&amp;").replace('"', "&quot;")).replace('\'', "&#39;")
}

/// `text` with each of `edits` in place of what stood there.
fn edited(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(at, _)| at.start);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, new) in edits {
        if at.start < from {
            continue;
        }
        out += &text[from..at.start];
        out += &new;
        from = at.end;
    }
    out + &text[from..]
}

/// The page with what it loads in it, and the names of what has to go beside it all the same.
fn inside(files: &Files) -> (String, BTreeSet<String>) {
    let html = files.html();
    let mut edits = vec![];
    let mut left = BTreeSet::new();
    let mut scripts = String::new();
    let all = tags(&html);
    for (n, tag) in all.iter().enumerate() {
        if tag.kind == Of::Close {
            continue;
        }
        if matches!(&*tag.name, "style" | "script") {
            // What's in one of these ends where the next tag begins: its own end.
            let to = all.get(n + 1).map_or(html.len(), |t| t.at.start);
            let words = &html[tag.at.end..to];
            match &*tag.name {
                "style" => edits.push((tag.at.end..to, css(words, "", files, 0))),
                _ => scripts += words,
            }
        }
        let link = matches!(&*tag.name, "a" | "area" | "use");
        for (name, value) in attrs(tag.attrs) {
            let new = match &*name {
                "src" | "poster" | "data" | "href" | "xlink:href" if !link => {
                    if tag.name == "script" {
                        let own = within("", value).and_then(|n| files.bytes(&n));
                        scripts += &own.map_or(Default::default(), String::from_utf8_lossy);
                    }
                    carried(value, "", files, 0)
                }
                "srcset" | "imagesrcset" => Some(srcset(value, files)),
                "style" if value.contains("url(") => {
                    let (was, new) = (plain(value), css(&plain(value), "", files, 0));
                    (new != was).then(|| written(&new))
                }
                name if name.starts_with("on") => {
                    scripts += value;
                    None
                }
                "xlink:href" | "href" if tag.name == "use" => {
                    left.extend(within("", bare(value)).filter(|n| files.bytes(n).is_some()));
                    None
                }
                _ => None,
            };
            let new = new.filter(|new| new != value);
            if let Some((new, at)) = new.zip(range(&html, value)) {
                let quoted = matches!(html[..at.start].chars().last(), Some('"' | '\''));
                let new = if quoted { new } else { format!("\"{new}\"") };
                edits.push((at, new));
            }
        }
    }
    let known = named(&scripts, "", 2_000);
    left.extend(known.into_iter().filter(|n| files.bytes(n).is_some()));
    left.remove(ENTRY);
    (edited(&html, edits), left)
}

/// An address without what's asked of it and where in it.
fn bare(address: &str) -> &str {
    address.split(['?', '#']).next().unwrap_or_default()
}

/// The file that `address` names in `folder`, as an address that has it whole.
fn carried(address: &str, folder: &str, files: &Files, deep: usize) -> Option<String> {
    let address = address.trim();
    if bare(address).is_empty() || address.starts_with("data:") {
        return None;
    }
    let name = within(folder, bare(address))?;
    let bytes = files.bytes(&name)?;
    let is = kind(&name)?;
    // A stylesheet's own files go with it. One that names itself would never end.
    let own = (name.ends_with(".css") && deep < 4).then(|| {
        let folder = name.rsplit_once('/').map_or("", |(f, _)| f);
        css(&String::from_utf8_lossy(bytes), folder, files, deep + 1).into_bytes()
    });
    let bytes = own.as_deref().unwrap_or(bytes);
    let end = address.find('#').map_or("", |n| &address[n..]);
    let is = is.replace("; ", ";");
    let words = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{is};base64,{words}{end}"))
}

/// The pictures of a `srcset`, each with the size it's for.
fn srcset(value: &str, files: &Files) -> String {
    if value.contains("data:") {
        return value.to_string();
    }
    let one = |one: &str| {
        let one = one.trim();
        let (address, size) = one.split_once(char::is_whitespace).unwrap_or((one, ""));
        let address = carried(address, "", files, 0).unwrap_or_else(|| address.to_string());
        format!("{address} {}", size.trim()).trim_end().to_string()
    };
    value.split(',').map(one).collect::<Vec<_>>().join(", ")
}

/// Rules read in `folder`, with the files they name in them.
fn css(words: &str, folder: &str, files: &Files, deep: usize) -> String {
    let mut edits = vec![];
    let mut from = 0;
    while let Some(at) = find(words, "url(", from) {
        from = at + 4;
        let Some(end) = words[from..].find(')').map(|n| from + n) else {
            break;
        };
        let address = words[from..end].trim().trim_matches(['"', '\'']);
        if let Some(new) = carried(address, folder, files, deep) {
            edits.push((from..end, format!("'{new}'")));
        }
        from = end;
    }
    // `@import "more.css"`, which needs no `url(`.
    let mut from = 0;
    while let Some(at) = find(words, "@import", from) {
        from = at + 7;
        let rest = words[from..].trim_start();
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        let Some((address, _)) = rest[1..].split_once(quote) else {
            continue;
        };
        let new = carried(address, folder, files, deep);
        edits.extend(range(words, address).zip(new));
    }
    edited(words, edits)
}

/// `path` as an address says it.
fn encoded(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

/// The page of the `n`th of `frames` with its links leading to the others: `to` says where each
/// is. A link that leads nowhere outside its own site stays on the page it's on.
fn linked(html: &str, n: usize, frames: &[Frame], to: &dyn Fn(usize) -> String) -> String {
    let mut edits = vec![];
    let all = tags(html);
    for (m, tag) in all.iter().enumerate() {
        if tag.kind == Of::Close || !matches!(&*tag.name, "a" | "area") {
            continue;
        }
        let has = attrs(tag.attrs);
        let Some((_, value)) = has.iter().find(|(name, _)| name == "href") else {
            continue;
        };
        let end = (all[m + 1..].iter())
            .find(|t| t.kind == Of::Close && t.name == tag.name)
            .map_or(tag.at.end, |t| t.at.start);
        let label = (has.iter()).find(|(name, _)| name == "aria-label");
        let words = [
            said(&html[tag.at.end..end]),
            letters(label.map_or("", |l| l.1)),
        ];
        let new = match leads(value, &words, n, frames) {
            Leads::To(m) => {
                to(m)
                    + value
                        .find('#')
                        .map_or("", |at| &value[at..])
                        .trim_end_matches('#')
            }
            Leads::Nowhere => "#".into(),
            Leads::AsItSays => continue,
        };
        let Some(at) = range(html, value) else {
            continue;
        };
        let quoted = matches!(html[..at.start].chars().last(), Some('"' | '\''));
        edits.push((at, if quoted { new } else { format!("\"{new}\"") }));
    }
    let mut html = edited(html, edits);
    // A script of the page's that goes there: `location = 'page-2.html'`.
    for (m, other) in frames.iter().enumerate() {
        if let Some(file) = known_as(&frames[n], other) {
            for quote in ['"', '\'', '`'] {
                html = html.replace(&format!("{quote}{file}"), &format!("{quote}{}", to(m)));
            }
        }
    }
    // One of those drawn with it that isn't here: it stays on the page it's on, as a link does.
    if frames[n].drawn.is_some() {
        for file in (0..super::work::TAKES).map(super::work::page_file) {
            for quote in ['"', '\'', '`'] {
                html = html.replace(&format!("{quote}{file}"), &format!("{quote}#"));
            }
        }
    }
    html
}

/// The file that who drew `f` knew `other` as.
fn known_as(f: &Frame, other: &Frame) -> Option<String> {
    let (of, other) = (f.drawn.as_ref()?, other.drawn.as_ref()?);
    (of.by == other.by).then(|| super::work::page_file(other.n))
}

#[derive(Debug, PartialEq)]
enum Leads {
    To(usize),
    Nowhere,
    AsItSays,
}

/// Where a link on the `n`th of `frames` leads, that goes to `href` and says one of `words`.
fn leads(href: &str, words: &[String], n: usize, frames: &[Frame]) -> Leads {
    let href = href.trim();
    // The page it's on comes first: it's where a site's own bar leads on its own page.
    let order = || std::iter::once(n).chain((0..frames.len()).filter(move |m| *m != n));
    let path = bare(href);
    if let Some(m) = order().find(|m| known_as(&frames[n], &frames[*m]).as_deref() == Some(path)) {
        return Leads::To(m);
    }
    let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
    if let Some(m) = order().find(|m| {
        (frames[*m].from.as_deref())
            .is_some_and(|from| href.contains("//") && same(bare(from), path))
    }) {
        return Leads::To(m);
    }
    let elsewhere = href.contains("//")
        || (href.split_once(':')).is_some_and(|(s, _)| !s.contains(['/', '?', '#', '.']));
    if elsewhere || (href.len() > 1 && href.starts_with('#')) {
        return Leads::AsItSays;
    }
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let last = match last.rsplit_once('.') {
        Some((stem, "html" | "htm" | "php")) => stem,
        _ => last,
    };
    let last = match letters(last) {
        s if s == "index" || (s.is_empty() && path.contains('/')) => "home".into(),
        s => s,
    };
    let is = |m: &usize| {
        let name = letters(&frames[*m].name);
        !name.is_empty() && (name == last || words.contains(&name))
    };
    order().find(is).map_or(Leads::Nowhere, Leads::To)
}

/// The words of a piece of a page, as a name's are compared.
fn said(html: &str) -> String {
    let mut words = String::new();
    let mut from = 0;
    for tag in tags(html) {
        words += &html[from..tag.at.start];
        words.push(' ');
        from = tag.at.end;
    }
    letters(&(words + &html[from..]).replace("&amp;", "&"))
}

/// A screen's picture for a PDF: what it's called, how large the screen is in points, and its
/// pixels, three bytes each.
pub struct Sheet {
    pub name: String,
    pub size: (f32, f32),
    pub pixels: (u32, u32),
    pub rgb: Vec<u8>,
}

/// A PDF with a page for each screen, as large as the screen, and their names in its outline.
pub struct Pdf {
    out: Vec<u8>,
    /// Where each object begins, the first at 1.
    at: Vec<usize>,
    pages: Vec<(usize, String)>,
}

/// The objects whose numbers are known before anything is written.
const CATALOG: usize = 1;
const PAGES: usize = 2;
const OUTLINE: usize = 3;
const INFO: usize = 4;

impl Default for Pdf {
    fn default() -> Pdf {
        Pdf {
            out: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(),
            at: vec![0; INFO],
            pages: vec![],
        }
    }
}

impl Pdf {
    fn object(&mut self, n: usize, words: &str, stream: Option<&[u8]>) {
        self.at[n - 1] = self.out.len();
        self.out.extend(format!("{n} 0 obj\n{words}\n").bytes());
        if let Some(stream) = stream {
            self.out.extend(b"stream\n");
            self.out.extend(stream);
            self.out.extend(b"\nendstream\n");
        }
        self.out.extend(b"endobj\n");
    }

    fn next(&mut self) -> usize {
        self.at.push(0);
        self.at.len()
    }

    pub fn add(&mut self, sheet: Sheet) -> anyhow::Result<()> {
        use std::io::Write as _;
        /// The longest side a page of a PDF may have, and a screen's point in its points.
        const LONGEST: f32 = 14_400.;
        const POINT: f32 = 0.75;
        let (pw, ph) = sheet.pixels;
        anyhow::ensure!(
            sheet.rgb.len() == pw as usize * ph as usize * 3 && !sheet.rgb.is_empty(),
            trek_i18n::said!("designs-cause-picture-cut")
        );
        let k = POINT.min(LONGEST / sheet.size.0.max(sheet.size.1));
        let (w, h) = (sheet.size.0 * k, sheet.size.1 * k);
        let mut packed = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        packed.write_all(&sheet.rgb)?;
        let packed = packed.finish()?;
        let (picture, draws, page) = (self.next(), self.next(), self.next());
        self.object(
            picture,
            &format!(
                "<< /Type /XObject /Subtype /Image /Width {pw} /Height {ph} /ColorSpace \
                 /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>",
                packed.len()
            ),
            Some(&packed),
        );
        let does = format!("q {w:.2} 0 0 {h:.2} 0 0 cm /P Do Q");
        self.object(
            draws,
            &format!("<< /Length {} >>", does.len()),
            Some(does.as_bytes()),
        );
        self.object(
            page,
            &format!(
                "<< /Type /Page /Parent {PAGES} 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Resources \
                 << /XObject << /P {picture} 0 R >> >> /Contents {draws} 0 R >>"
            ),
            None,
        );
        self.pages.push((page, sheet.name));
        Ok(())
    }

    pub fn done(mut self, title: &str) -> Vec<u8> {
        let pages = std::mem::take(&mut self.pages);
        let rows: Vec<usize> = pages.iter().map(|_| self.next()).collect();
        for (n, (page, name)) in pages.iter().enumerate() {
            let mut words = format!(
                "<< /Title {} /Parent {OUTLINE} 0 R /Dest [{page} 0 R /Fit]",
                pdf_words(name)
            );
            if n > 0 {
                words += &format!(" /Prev {} 0 R", rows[n - 1]);
            }
            if let Some(next) = rows.get(n + 1) {
                words += &format!(" /Next {next} 0 R");
            }
            self.object(rows[n], &(words + " >>"), None);
        }
        let kids: Vec<String> = pages.iter().map(|(p, _)| format!("{p} 0 R")).collect();
        self.object(
            PAGES,
            &format!(
                "<< /Type /Pages /Count {} /Kids [{}] >>",
                kids.len(),
                kids.join(" ")
            ),
            None,
        );
        let ends = match (rows.first(), rows.last()) {
            (Some(first), Some(last)) => format!(" /First {first} 0 R /Last {last} 0 R"),
            _ => String::new(),
        };
        let count = rows.len();
        self.object(
            OUTLINE,
            &format!("<< /Type /Outlines{ends} /Count {count} >>"),
            None,
        );
        self.object(INFO, &format!("<< /Title {} >>", pdf_words(title)), None);
        self.object(
            CATALOG,
            &format!("<< /Type /Catalog /Pages {PAGES} 0 R /Outlines {OUTLINE} 0 R >>"),
            None,
        );
        let table = self.out.len();
        let size = self.at.len() + 1;
        let mut end = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for at in &self.at {
            end += &format!("{at:010} 00000 n \n");
        }
        end += &format!(
            "trailer\n<< /Size {size} /Root {CATALOG} 0 R /Info {INFO} 0 R >>\nstartxref\n\
             {table}\n%%EOF\n"
        );
        self.out.extend(end.bytes());
        self.out
    }
}

/// Words in a PDF, in any script.
fn pdf_words(words: &str) -> String {
    let units: String = (words.encode_utf16()).map(|u| format!("{u:04X}")).collect();
    format!("<FEFF{units}>")
}

/// Write `files` in the folder `into`, in a new folder called `name` there: never over one that's
/// there already. Where that is.
pub fn write_in(
    into: &std::path::Path,
    name: &str,
    files: &[File],
) -> std::io::Result<std::path::PathBuf> {
    let name = called(name);
    let mut n = 1;
    let dir = loop {
        let dir = into.join(match n {
            1 => name.clone(),
            n => format!("{name} {n}"),
        });
        match std::fs::create_dir(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1_000 => n += 1,
            Err(e) => return Err(e),
        }
    };
    for (name, bytes) in files {
        super::put(&dir, name, bytes)?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designs::{Board, Drawn, Kind, tests::temp};

    fn frame(id: &str, name: &str, drawn: Option<usize>) -> Frame {
        let mut f = Frame::new(id.into(), name, Kind::Web, (1440., 900.));
        f.page = true;
        f.drawn = drawn.map(|n| Drawn { by: "r1".into(), n });
        f
    }

    fn board(dir: &std::path::Path, pages: &[(&Frame, Files)]) -> Kept {
        for (f, files) in pages {
            files.keep(dir, &f.id).unwrap();
        }
        Kept {
            dir: dir.to_path_buf(),
            board: Board::default(),
        }
    }

    #[test]
    fn a_file_is_called_what_its_screen_is_and_no_two_alike() {
        let of = |names: &[&str]| {
            let frames: Vec<Frame> = names.iter().map(|n| frame("a", n, None)).collect();
            super::names(&frames)
        };
        assert_eq!(
            of(&["Sign up", "sign up", "Sign up"]),
            ["Sign up", "sign up 2", "Sign up 3"]
        );
        assert_eq!(
            of(&["Prices / 2027?", "价格", "..", "con", "COM1.x"]),
            [
                "Prices 2027",
                "价格",
                "Screen",
                "con screen",
                "COM1.x screen"
            ]
        );
    }

    #[test]
    fn a_page_has_all_it_loads_in_it() {
        let tmp = temp();
        let html = "<!doctype html><link rel=stylesheet href=css/a.css>\
             <style>body{background:url(\"photos/sea.png\")}</style>\
             <img src=\"photos/sea.png\" srcset=\"photos/sea.png 1x, big.png 2x\">\
             <div style=\"background:url('photos/sea.png')\"></div>\
             <img src=\"https://example.com/x.png\"><img src=\"gone.png\">\
             <script>show('later.png')</script>";
        let files = Files::only(html.into())
            .with("css/a.css", b"@font-face{src:url(../f.woff2)}".to_vec())
            .with("f.woff2", b"font".to_vec())
            .with("photos/sea.png", b"sea".to_vec())
            .with("big.png", b"big".to_vec())
            .with("later.png", b"later".to_vec());
        let f = frame("a", "Home", None);
        let kept = board(tmp.path(), &[(&f, files)]);
        let out = web(&kept, &[f.clone()]).unwrap();
        // Only what a script names is beside it.
        let names: Vec<&str> = out.iter().map(|(n, _)| &**n).collect();
        assert_eq!(names, ["Home.html", "later.png"]);
        let page = String::from_utf8(out[0].1.clone()).unwrap();
        let sea = "data:image/png;base64,c2Vh";
        assert_eq!(page.matches(sea).count(), 4, "{page}");
        assert!(page.contains(&format!("url('{sea}')")), "{page}");
        assert!(page.contains("data:image/png;base64,Ymln 2x"), "{page}");
        assert!(page.contains("https://example.com/x.png") && page.contains("gone.png"));
        assert!(!page.contains("css/a.css"));
        // The stylesheet has its font.
        let sheet = page.split("text/css;charset=utf-8;base64,").nth(1).unwrap();
        let sheet = sheet.split('"').next().unwrap();
        let sheet = base64::engine::general_purpose::STANDARD.decode(sheet);
        let sheet = String::from_utf8(sheet.unwrap()).unwrap();
        assert!(sheet.contains("data:font/woff2;base64,Zm9udA=="), "{sheet}");
        // Copied, it's one text; too heavy, it's as it was written.
        assert_eq!(text(&kept, &f, 1 << 20).unwrap().1, false);
        assert_eq!(text(&kept, &f, 10).unwrap(), (html.to_string(), true));
    }

    #[test]
    fn what_leads_from_page_to_page_still_does() {
        let tmp = temp();
        let home = "<a href=\"page-2.html\">See what it costs</a><a href='#'><b>Sign</b> up</a>\
             <a href=\"/pricing\">x</a><a href=/>Trek</a><a href=\"#faq\">Questions</a>\
             <a href=\"/press\">Press</a><a href=\"https://example.com/pricing\">Out</a>\
             <a href=\"mailto:a@example.com\">Write</a><button onclick=\"location='page-3.html'\">";
        let (a, b, c) = (
            frame("a", "Home", Some(0)),
            frame("b", "Pricing", Some(1)),
            frame("c", "Sign up", Some(2)),
        );
        let plain = |s: &str| Files::only(s.to_string());
        let kept = board(
            tmp.path(),
            &[
                (&a, plain(home)),
                (&b, plain("<a href=page-1.html>Back</a>")),
                (&c, plain("")),
            ],
        );
        let out = web(&kept, &[a.clone(), b, c]).unwrap();
        let page = |n: usize| String::from_utf8(out[n].1.clone()).unwrap();
        let home = page(0);
        let to: Vec<&str> = (home.split("href=").skip(1))
            .map(|s| s.split('>').next().unwrap().trim_matches(['"', '\'']))
            .collect();
        assert_eq!(
            to,
            [
                "Pricing.html",
                "Sign%20up.html",
                "Pricing.html",
                "Home.html",
                "#faq",
                "#",
                "https://example.com/pricing",
                "mailto:a@example.com"
            ]
        );
        assert!(home.contains("location='Sign%20up.html'"), "{home}");
        assert_eq!(page(1), "<a href=\"Home.html\">Back</a>");
        // Alone, what it led to isn't there.
        let alone = web(&kept, &[a.clone()]).unwrap();
        let alone = String::from_utf8(alone[0].1.clone()).unwrap();
        assert!(alone.contains("<a href=\"#\">See what"));
        // Copied, it reads the same: nobody else knows the names its agent gave the others.
        for most in [1 << 20, 10] {
            assert_eq!(text(&kept, &a, most).unwrap(), (alone.clone(), most == 10));
        }
        assert!(!alone.contains("page-"), "{alone}");
        assert!(alone.contains("location='#'"), "{alone}");
    }

    /// An attribute without a value, and a style in either kind of quotes.
    #[test]
    fn a_page_as_people_write_them_stays_whole() {
        let tmp = temp();
        let html = "<a href>Menu</a><img src><p style='background:url(sea.png)' id=one>\
             <p style=\"background:url(&quot;sea.png&quot;)\" id=two>";
        let f = frame("a", "Home", None);
        let files = Files::only(html.into()).with("sea.png", b"sea".to_vec());
        let kept = board(tmp.path(), &[(&f, files)]);
        let out = web(&kept, &[f]).unwrap();
        assert_eq!(out.len(), 1);
        let page = String::from_utf8(out[0].1.clone()).unwrap();
        let sea = "background:url(&#39;data:image/png;base64,c2Vh&#39;)";
        let whole =
            format!("<a href>Menu</a><img src><p style='{sea}' id=one><p style=\"{sea}\" id=two>");
        assert_eq!(page, whole);
    }

    /// Two pages name a file alike, and it isn't the same one.
    #[test]
    fn pages_with_different_files_of_one_name_stand_apart() {
        let tmp = temp();
        let of = |link: &str, bytes: &str| {
            Files::only(format!("<a href=#>{link}</a><script>a('x.png')</script>"))
                .with("x.png", bytes.as_bytes().to_vec())
        };
        let (a, b) = (frame("a", "One", None), frame("b", "Two", None));
        let kept = board(tmp.path(), &[(&a, of("Two", "1")), (&b, of("One", "2"))]);
        let out = web(&kept, &[a, b]).unwrap();
        let names: Vec<&str> = out.iter().map(|(n, _)| &**n).collect();
        assert_eq!(names, ["One.html", "Two/Two.html", "Two/x.png", "x.png"]);
        assert!(String::from_utf8_lossy(&out[0].1).contains("href=\"Two/Two.html\""));
        assert!(String::from_utf8_lossy(&out[1].1).contains("href=\"../One.html\""));
        // Written twice, the first stays as it is.
        let first = write_in(tmp.path(), "My board", &out).unwrap();
        let again = write_in(tmp.path(), "My board", &out).unwrap();
        assert!(first.ends_with("My board") && again.ends_with("My board 2"));
        assert_eq!(std::fs::read(again.join("Two/x.png")).unwrap(), b"2");
    }

    #[test]
    fn what_a_script_names_never_takes_a_screens_place() {
        let tmp = temp();
        // Drawn together: each knows the other's first file, which nobody wants beside the new one.
        let go = "<h1>Home</h1><button onclick=\"location='page-2.html'\">Prices</button>";
        let go = Files::only(go.into()).with("page-2.html", b"old".to_vec());
        let (home, prices) = (frame("a", "Home", Some(0)), frame("b", "Prices", Some(1)));
        // Brought in: what it loads is called as another screen is, and as itself.
        let odd = "<h1>About</h1><script>load('about.html'); load('home.HTML')</script>";
        let odd = (Files::only(odd.into()).with("about.html", b"part".to_vec()))
            .with("home.HTML", b"other".to_vec());
        let about = frame("c", "About", None);
        let pages = [
            (&home, go),
            (&prices, Files::only("<h1>Prices</h1>".into())),
            (&about, odd),
        ];
        let kept = board(tmp.path(), &pages);
        let names = |frames: &[&Frame]| -> Vec<String> {
            let frames: Vec<Frame> = frames.iter().map(|f| (*f).clone()).collect();
            let all = web(&kept, &frames).unwrap();
            all.into_iter().map(|(name, _)| name).collect()
        };
        assert_eq!(names(&[&home]), ["Home.html"], "one screen is one file");
        assert_eq!(
            names(&[&home, &prices, &about]),
            [
                "Home.html",
                "Prices.html",
                "About/About-page.html",
                "About/about.html",
                "About/home.HTML"
            ]
        );
    }

    #[test]
    fn a_pdf_has_a_page_for_each_screen_and_a_table_that_is_right() {
        let mut pdf = Pdf::default();
        for name in ["Home", "Prices"] {
            pdf.add(Sheet {
                name: name.into(),
                size: (1440., 30_000.),
                pixels: (2, 1),
                rgb: vec![9; 6],
            })
            .unwrap();
        }
        let cut = Sheet {
            name: String::new(),
            size: (1., 1.),
            pixels: (2, 2),
            rgb: vec![0; 3],
        };
        assert!(pdf.add(cut).is_err());
        let out = pdf.done("Café");
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("/Count 2 /Kids [7 0 R 10 0 R]"), "{text}");
        // No page is longer than one may be.
        assert!(text.contains("/MediaBox [0 0 691.20 14400.00]"), "{text}");
        assert!(text.contains("<FEFF00430061006600E9>"));
        // Every entry of the table is where its object begins.
        let find = |what: &[u8]| out.windows(what.len()).position(|w| w == what);
        let table = find(b"xref\n").unwrap();
        let rows = String::from_utf8_lossy(&out[table..]).into_owned();
        for (n, row) in rows
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with("n "))
            .enumerate()
        {
            let at: usize = row[..10].parse().unwrap();
            let begins = format!("{} 0 obj", n + 1);
            assert!(out[at..].starts_with(begins.as_bytes()), "{begins}");
        }
    }
}
