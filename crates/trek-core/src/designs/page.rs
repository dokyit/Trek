//! A frame that is a page: HTML an agent wrote, with the pictures, fonts and scripts beside it.
//!
//! ```text
//! designs/booking-app/frames/<id>/page.html    the page
//! designs/booking-app/frames/<id>/files.json   what it loads: each name, and which file that is
//! designs/booking-app/files/<hash>             those files, one of each, whichever pages have it
//! ```
//!
//! Nobody has checked what such a page does, so it's held as someone else's code. It's read into
//! memory whole (`Files`) before anything runs, and served from there by exact name: what runs it
//! has no path to the disk, so no name a page can make up leads out of its folder. What it may
//! load is its own files and nothing on the network (`policy`), until the user allows a host.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use trek_i18n::said;

/// The page itself, in its folder.
pub const ENTRY: &str = "page.html";
/// What it loads, in its frame's folder, and where those files are in the board's.
pub(super) const LIST: &str = "files.json";
const SHARED: &str = "files";
/// What a page and its files may weigh together, and how many there may be.
pub const WEIGHT_CAP: u64 = 32 << 20;
pub const FILES_CAP: usize = 400;
/// How often one run of a page may ask for its files, and for how much of them together.
pub const ASKS: u32 = 5_000;
pub const SERVED: u64 = 512 << 20;
/// How many names a page mentions are looked for beside it, and in how many folders it names.
const LOOKED_AT: usize = 20_000;
const FOLDERS: usize = 20;

/// The kinds of file a page may load, by the end of their names.
const KINDS: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("htm", "text/html; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("mjs", "text/javascript; charset=utf-8"),
    ("json", "application/json"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("mp3", "audio/mpeg"),
];

/// What the agents Trek runs read as their own settings, rules or instructions when it lies in
/// the folder they work in, without its ending. A page is someone else's words, and has no say
/// in how an agent works: no file of its has such a name, in any folder.
const AGENTS_OWN: &[&str] = &[
    "agent",
    "agents",
    "agents.local",
    "agents.override",
    "claude",
    "claude.local",
    "codex",
    "config",
    "copilot-instructions",
    "crush",
    "devin",
    "gemini",
    "gemini-extension",
    "grok",
    "hooks",
    "kilo",
    "kilocode",
    "kimi",
    "marketplace",
    "mcp",
    "opencode",
    "package",
    "plugin",
    "qwen",
    "qwen-extension",
    "rules",
    "settings",
    "settings.local",
    "skill",
    "tui",
];
/// The endings such a file has. A page's own `settings.js` or `agents.png` is no such file.
const READ_AS_OWN: &[&str] = &["json", "jsonc", "json5", "md", "toml", "yaml", "yml"];

/// Whether an agent working beside the file `name` would take it for one of its own.
fn agents_own(name: &str) -> bool {
    // As a disk that doesn't tell large letters from small ones compares them.
    let name = name.rsplit('/').next().unwrap_or(name);
    let name = name.to_uppercase().to_lowercase();
    let name = name.trim_end_matches(['.', ' ']);
    name.rsplit_once('.')
        .is_some_and(|(stem, end)| READ_AS_OWN.contains(&end) && AGENTS_OWN.contains(&stem))
}

pub(super) fn kind(name: &str) -> Option<&'static str> {
    if agents_own(name) {
        return None;
    }
    let (_, end) = name.rsplit_once('.')?;
    let end = end.to_ascii_lowercase();
    KINDS.iter().find(|(e, _)| *e == end).map(|(_, k)| *k)
}

/// A page and what it loads, in memory: each file's bytes by its name from the page's folder,
/// with `/` between folders.
#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct Files(BTreeMap<String, Vec<u8>>);

impl Files {
    /// The page at `html` with those files that it names. Nothing is searched for: a page lying
    /// among someone's own files (a desktop, a downloads folder) takes what it mentions by its
    /// path from there, never a link to somewhere else, never a hidden file, and nothing outside
    /// its folder.
    pub fn beside(html: &Path) -> anyhow::Result<Files> {
        let root = html.parent().unwrap_or(Path::new("."));
        let own = html.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let page = read_capped(html, WEIGHT_CAP)?;
        let mut weight = page.len() as u64;
        let mut files = BTreeMap::new();
        let mut looked = BTreeSet::new();
        // What a stylesheet or a script of the page's names comes too.
        let mut read = vec![(String::new(), String::from_utf8_lossy(&page).into_owned())];
        while let Some((folder, words)) = read.pop() {
            for name in named(&words, &folder, LOOKED_AT.saturating_sub(looked.len())) {
                if name == own || name == ENTRY || agents_own(&name) || looked.contains(&name) {
                    continue;
                }
                let there = real(root, &name);
                looked.insert(name.clone());
                let Some(path) = there else { continue };
                anyhow::ensure!(files.len() < FILES_CAP, said!("designs-cause-page-files"));
                let bytes = read_capped(&path, WEIGHT_CAP - weight)?;
                weight += bytes.len() as u64;
                if [".css", ".js", ".mjs", ".svg", ".html", ".htm"]
                    .iter()
                    .any(|e| name.ends_with(e))
                {
                    let folder = name.rsplit_once('/').map_or("", |(f, _)| f);
                    let words = String::from_utf8_lossy(&bytes).into_owned();
                    read.push((folder.to_string(), words));
                }
                files.insert(name, bytes);
            }
        }
        files.insert(ENTRY.to_string(), page);
        Ok(Files(files))
    }

    /// The page kept for the frame `id` of the board in `dir`.
    pub fn kept(dir: &Path, id: &str) -> anyhow::Result<Files> {
        let of = dir.join("frames").join(id);
        let page = read_capped(&of.join(ENTRY), WEIGHT_CAP)?;
        let list: BTreeMap<String, String> =
            serde_json::from_slice(&read_capped(&of.join(LIST), WEIGHT_CAP)?)?;
        anyhow::ensure!(list.len() < FILES_CAP, said!("designs-cause-page-files"));
        let mut weight = page.len() as u64;
        let mut files = BTreeMap::new();
        for (name, hash) in list {
            if agents_own(&name) {
                continue;
            }
            // Trek wrote the list, but a board can come from anywhere: no path is made of it.
            anyhow::ensure!(
                hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                said!("designs-cause-page-list")
            );
            let path = real(&dir.join(SHARED), &hash).ok_or_else(|| {
                anyhow::anyhow!(said!("designs-cause-page-missing", file = &name))
            })?;
            let bytes = read_capped(&path, WEIGHT_CAP - weight)?;
            weight += bytes.len() as u64;
            files.insert(name, bytes);
        }
        files.insert(ENTRY.to_string(), page);
        Ok(Files(files))
    }

    /// Write them into the board's folder as the frame `id`'s. A file another page of the board
    /// has already (a font, a picture) is written once: takes of one page share nearly all.
    pub fn keep(&self, dir: &Path, id: &str) -> std::io::Result<()> {
        let of = dir.join("frames").join(id);
        crate::durable::make_folder(&of)?;
        let mut list = BTreeMap::new();
        for (name, bytes) in &self.0 {
            if name == ENTRY || agents_own(name) {
                continue;
            }
            list.insert(name, share(dir, bytes)?);
        }
        super::write_out(&of.join(LIST), &serde_json::to_vec_pretty(&list)?)?;
        super::write_out(&of.join(ENTRY), self.0.get(ENTRY).map_or(&[][..], |b| b))
    }

    /// What's served for the path of an address: its kind and bytes. Only a name that was read
    /// is there; nothing is looked for.
    pub fn at(&self, path: &str) -> Option<(&'static str, &[u8])> {
        let name = decoded(path.trim_start_matches('/'))?;
        let name = if name.is_empty() { ENTRY } else { &name };
        let bytes = self.0.get(name)?;
        Some((kind(name)?, bytes))
    }

    /// Whether the page, served at `origin`, may go to `url`: to itself, or to another that came
    /// with it. A link to one that didn't leaves it where it is, not on an engine's error page.
    pub fn goes(&self, url: &str, origin: &str) -> bool {
        let to = (url
            .get(..origin.len())
            .filter(|o| o.eq_ignore_ascii_case(origin)))
        .map(|_| &url[origin.len()..]);
        crate::artifact::navigation_allowed(url, origin)
            && to.is_none_or(|to| {
                let path = to.split(['?', '#']).next().unwrap_or_default();
                self.at(path).is_some()
            })
    }

    /// `html` alone, to be run as a page.
    pub fn only(html: String) -> Files {
        Files(BTreeMap::from([(ENTRY.to_string(), html.into_bytes())]))
    }

    /// The same files, with another in place of the one called `name`, or beside them.
    pub fn with(mut self, name: &str, bytes: Vec<u8>) -> Files {
        self.0.insert(name.to_string(), bytes);
        self
    }

    /// The file called `name`, as it is.
    pub fn bytes(&self, name: &str) -> Option<&[u8]> {
        self.0.get(name).map(|b| &b[..])
    }

    pub fn html(&self) -> String {
        (self.0.get(ENTRY)).map_or(String::new(), |b| String::from_utf8_lossy(b).into_owned())
    }

    /// Another when any of them is another, for as long as Trek runs.
    pub fn mark(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut mark = std::hash::DefaultHasher::new();
        self.hash(&mut mark);
        mark.finish()
    }

    pub fn weight(&self) -> usize {
        self.0.values().map(Vec::len).sum()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

/// Keep `bytes` among the files the pages of the board in `dir` share, once, and say which it is.
pub(super) fn share(dir: &Path, bytes: &[u8]) -> std::io::Result<String> {
    let shared = dir.join(SHARED);
    crate::durable::make_folder(&shared)?;
    let hash = hash(bytes);
    let path = shared.join(&hash);
    let there = std::fs::symlink_metadata(&path)
        .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64);
    if !there {
        // Whole or not at all: other pages will trust the name.
        let part = shared.join(format!("{hash}.{}", uuid::Uuid::now_v7().simple()));
        super::write_out(&part, bytes)?;
        std::fs::rename(&part, &path)?;
    }
    Ok(hash)
}

/// The shared file `hash` of the board in `dir`.
pub(super) fn shared(dir: &Path, hash: &str) -> Option<Vec<u8>> {
    let sound = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
    let path = real(&dir.join(SHARED), hash).filter(|_| sound)?;
    read_capped(&path, WEIGHT_CAP).ok()
}

/// Lay the page of the frame `id` of the board in `dir` out in the folder `into`, with its files
/// beside it under their own names, for an agent to work on.
pub fn lay(dir: &Path, id: &str, into: &Path) -> anyhow::Result<()> {
    let files = Files::kept(dir, id)?;
    std::fs::create_dir_all(into)?;
    for (name, bytes) in &files.0 {
        // Trek made these names, but a board can come from anywhere.
        let plain =
            |p: &str| !p.is_empty() && !p.starts_with('.') && !p.contains(['\\', ':', '\0']);
        anyhow::ensure!(
            name.split('/').all(plain),
            said!("designs-cause-page-elsewhere")
        );
        super::put(into, name, bytes)?;
    }
    Ok(())
}

fn hash(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let hash = sha2::Sha256::digest(bytes);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

fn read_capped(path: &Path, cap: u64) -> anyhow::Result<Vec<u8>> {
    use std::io::Read as _;
    let file = std::fs::File::open(path)?;
    anyhow::ensure!(file.metadata()?.is_file(), said!("designs-cause-not-page"));
    let mut bytes = vec![];
    file.take(cap + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() as u64 <= cap, said!("designs-cause-page-large"));
    Ok(bytes)
}

/// The file `name` leads to in `root`: a file there, reached through no link.
fn real(root: &Path, name: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    let mut is = None;
    for part in name.split('/') {
        path.push(part);
        // As the entry is itself, not what it leads to.
        let entry = std::fs::symlink_metadata(&path).ok()?.file_type();
        if entry.is_symlink() {
            return None;
        }
        is = Some(entry);
    }
    is.filter(|is| is.is_file()).map(|_| path)
}

/// The files that `words`, a page or what it loads from `folder`, may be naming, by their path
/// from the page: each run of characters that ends as a file's name does, read from there and
/// from the page's own folder (a script's names are read from the page), and in every folder
/// `words` names by itself, as a script puts `"photos/"` and a name together. `most` of them, the
/// ones that stand there whole first: a page can be written to name any number.
pub(super) fn named(words: &str, folder: &str, most: usize) -> BTreeSet<String> {
    const ENDS: &[char] = &[
        '"', '\'', '`', '(', ')', '<', '>', '=', ',', ';', '{', '}', '|', '\\', '\n', '\r', '\t',
    ];
    /// Longer than any path here.
    const LONG: usize = 300;
    // In the order they stand there, each once.
    let mut names = vec![];
    let mut known = HashSet::new();
    // The first by name, as many as are looked in.
    let mut folders = BTreeSet::new();
    // What stands before the byte `at`, back to where it can have begun.
    let before = |at: usize| {
        let mut from = at.saturating_sub(LONG);
        while !words.is_char_boundary(from) {
            from += 1;
        }
        let run = &words[from..at];
        run.rfind(ENDS).map_or(run, |i| {
            &run[i + run[i..].chars().next().map_or(1, char::len_utf8)..]
        })
    };
    for (dot, _) in words.match_indices('.') {
        let end = words[dot + 1..]
            .find(|c: char| !c.is_ascii_alphanumeric())
            .map_or(words.len(), |n| dot + 1 + n);
        if end - dot > 6 || kind(&words[dot..end]).is_none() {
            continue;
        }
        let run = before(dot);
        let run = run.trim_start();
        let whole = format!("{run}{}", &words[dot..end]);
        // Without quotes a space ends a name; within them it may be part of it.
        let last = whole.rsplit_once(' ').map(|(_, last)| last.to_string());
        for name in last.into_iter().chain([whole]) {
            if known.insert(name.clone()) {
                names.push(name);
            }
        }
        if names.len() >= most {
            break;
        }
    }
    for quote in ["/\"", "/'", "/`", "/$"] {
        for (slash, _) in words.match_indices(quote) {
            folders.insert(before(slash).trim_start().to_string());
            if folders.len() > FOLDERS {
                folders.pop_last();
            }
        }
    }
    let folders: Vec<String> = folders.iter().filter_map(|f| within("", f)).collect();
    let plain = (names.iter()).flat_map(|name| [within(folder, name), within("", name)]);
    let put_together = (names.iter()).flat_map(|name| folders.iter().map(|f| within(f, name)));
    let mut out = BTreeSet::new();
    for name in plain.chain(put_together).flatten() {
        if out.len() >= most {
            break;
        }
        out.insert(name);
    }
    out
}

/// `name` as an address read in `folder`: its path from the page. None: it leads out of the
/// page's folder, to a hidden file, or is no path.
pub(super) fn within(folder: &str, name: &str) -> Option<String> {
    if name.contains("://") || name.starts_with("//") || name.contains('\0') {
        return None;
    }
    let name = decoded(name)?;
    let folder = if name.starts_with('/') { "" } else { folder };
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p if p.starts_with('.') || p.contains(['\\', ':']) => return None,
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// `%20` and its like as the characters they stand for. None: no text comes of it.
fn decoded(path: &str) -> Option<String> {
    let mut out = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let two = [bytes.next()?, bytes.next()?];
        out.push(u8::from_str_radix(std::str::from_utf8(&two).ok()?, 16).ok()?);
    }
    String::from_utf8(out).ok()
}

/// The Content-Security-Policy a frame's page is served with. Its own files, its own code, and
/// what it makes in memory; of the network nothing, not even the hosts a thread's cards may load
/// from unasked (`artifact::net::OPEN_SOURCES`), except `hosts`, each allowed by the user.
/// It can't `fetch` its own files, as it couldn't from the disk: what is sent with a request to
/// Trek would be read into Trek's own memory.
/// No frames, no plugins, no forms. That the page can't go anywhere else is the app's to refuse
/// (`artifact::navigation_allowed`).
pub fn policy(hosts: &[String]) -> String {
    let s: String = (crate::artifact::net::clean_hosts(hosts).iter())
        .map(|h| format!(" https://{h}"))
        .collect();
    let w = s.replace("https://", "wss://");
    format!(
        "default-src 'none'; script-src 'self' 'unsafe-inline' 'unsafe-eval' blob:{s}; \
         style-src 'self' 'unsafe-inline'{s}; img-src 'self' data: blob:{s}; \
         font-src 'self' data:{s}; media-src 'self' data: blob:{s}; \
         connect-src data: blob:{s}{w}; worker-src blob:; manifest-src 'none'; \
         frame-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'; webrtc 'block'"
    )
}

/// The `Connection-Allowlist` header beside it, for the engines that know it (Chromium): the
/// same, for connections no policy directive covers.
pub fn connections(hosts: &[String]) -> String {
    let hosts: String = (crate::artifact::net::clean_hosts(hosts).iter())
        .map(|h| format!(" \"https://{h}/*\" \"wss://{h}/*\""))
        .collect();
    format!("(response-origin{hosts})")
}

/// What the page may use of the machine: nothing.
pub const PERMISSIONS: &str = "camera=(), microphone=(), geolocation=(), display-capture=(), \
     clipboard-read=(), clipboard-write=(), usb=(), serial=(), hid=(), bluetooth=(), midi=(), \
     payment=(), publickey-credentials-get=(), screen-wake-lock=(), web-share=()";

#[cfg(test)]
mod tests {
    use super::super::tests::Tmp;
    use super::*;

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_page_goes_only_to_what_came_with_it() {
        let files = Files::only("<h1>One</h1>".into()).with("two.html", b"Two".to_vec());
        let at = "http://trek-artifact.ab12";
        for to in ["", "/", "/?day=2", "/#end", "/two.html", "/two.html#end"] {
            assert!(files.goes(&format!("{at}{to}"), at), "{to}");
        }
        assert!(files.goes("about:blank", at) && files.goes("HTTP://Trek-artifact.ab12/", at));
        for to in ["/about", "/two", "/../two.html", ".example.com/", ":80/"] {
            assert!(!files.goes(&format!("{at}{to}"), at), "{to}");
        }
        for to in [
            "https://example.com/",
            "file:///C:/",
            "data:text/html,x",
            "é",
            "",
        ] {
            assert!(!files.goes(to, at), "{to}");
        }
    }

    #[test]
    fn a_page_takes_what_it_names_and_nothing_else_beside_it() {
        let tmp = Tmp::new();
        let at = |p: &str| tmp.path().join("in").join(p);
        write(
            &at("home.html"),
            b"<link rel=stylesheet href=look.css><img src='files/a%20garden.jpg'><img src=link.png>",
        );
        write(&at("look.css"), b"@font-face{src:url(files/f.woff2)}");
        write(&at("files/a garden.jpg"), b"jpg");
        write(&at("files/f.woff2"), b"font");
        write(&at("tax-return.png"), b"private");
        write(&at("keys.txt"), b"private");
        write(&at(".env.json"), b"private");
        write(&tmp.path().join("outside.png"), b"private");
        #[cfg(unix)]
        std::os::unix::fs::symlink(tmp.path().join("outside.png"), at("link.png")).unwrap();
        let files = Files::beside(&at("home.html")).unwrap();
        assert_eq!(
            files.names().collect::<Vec<_>>(),
            [
                "files/a garden.jpg",
                "files/f.woff2",
                "look.css",
                "page.html"
            ]
        );
        // Kept with a board, it's the same page.
        let board = tmp.path().join("board");
        files.keep(&board, "f1").unwrap();
        assert_eq!(Files::kept(&board, "f1").unwrap(), files);
    }

    /// Two pages with one font and a page of its own each: the font is on the disk once, and a
    /// board that names a file elsewhere gets nothing.
    #[test]
    fn a_file_two_pages_have_is_kept_once() {
        let tmp = Tmp::new();
        let at = |p: &str| tmp.path().join("in").join(p);
        write(
            &at("a.html"),
            b"<img src=a.png><style>src:url(f.woff2)</style>",
        );
        write(
            &at("b/b.html"),
            b"<img src=a.png><style>src:url(fonts/g.woff2)</style>",
        );
        write(&at("a.png"), b"one picture");
        write(&at("b/a.png"), b"another");
        write(&at("f.woff2"), b"the font");
        write(&at("b/fonts/g.woff2"), b"the font");
        let board = tmp.path().join("board");
        let (a, b) = (at("a.html"), at("b/b.html"));
        for (id, html) in [("f1", &a), ("f2", &b), ("f3", &a)] {
            let files = Files::beside(html).unwrap();
            files.keep(&board, id).unwrap();
            assert_eq!(Files::kept(&board, id).unwrap(), files);
        }
        let shared = std::fs::read_dir(board.join(SHARED)).unwrap().count();
        assert_eq!(shared, 3, "two pictures and a font");

        write(&tmp.path().join("private"), b"private");
        for out in ["../../private", "/etc/hosts", ""] {
            let list = serde_json::json!({ "a.png": out }).to_string();
            write(&board.join("frames/f1").join(LIST), list.as_bytes());
            assert!(Files::kept(&board, "f1").is_err(), "{out}");
        }
    }

    /// A page can name what an agent beside it would read as its own settings: it isn't taken in,
    /// and from a board that has one already it isn't given to an agent.
    #[test]
    fn no_file_of_a_pages_is_an_agents_own() {
        let tmp = Tmp::new();
        let at = |p: &str| tmp.path().join("in").join(p);
        let own = [
            "opencode.json",
            "sub/OpenCode.JSON",
            "mcp.json",
            "Package.json",
        ];
        let fine = ["data.json", "agents.png", "settings.js"];
        let all = own.iter().chain(&fine);
        let named: String = all.clone().map(|n| format!("\"{n}\" ")).collect();
        write(&at("p.html"), named.as_bytes());
        for name in all {
            write(&at(name), b"{}");
        }
        let files = Files::beside(&at("p.html")).unwrap();
        let mut taken = fine.to_vec();
        taken.push(ENTRY);
        taken.sort_unstable();
        assert_eq!(files.names().collect::<Vec<_>>(), taken);

        let board = tmp.path().join("board");
        let files = files.with("opencode.json", b"{}".to_vec());
        files.keep(&board, "f1").unwrap();
        // As one that was written before, or by someone else.
        let list = board.join("frames/f1").join(LIST);
        let kept = std::fs::read_to_string(&list).unwrap();
        assert!(!kept.contains("opencode"), "{kept}");
        let hash = hash(b"{}");
        std::fs::write(&list, format!("{{\"a/opencode.json\": \"{hash}\"}}")).unwrap();
        let into = tmp.path().join("work");
        lay(&board, "f1", &into).unwrap();
        assert!(into.join(ENTRY).is_file());
        assert!(!into.join("a").exists());
        for name in [
            "AGENTS.md",
            "x/CLAUDE.md",
            "gemini.md",
            "opencode.jsonc",
            "MCP.JSON",
        ] {
            assert!(agents_own(name), "{name}");
        }
    }

    /// A page of nothing but names is looked through as far as any other, and no further.
    #[test]
    fn a_page_that_names_a_great_many_files_is_read_only_so_far() {
        let most = 50;
        let words: String = (0..5_000).map(|n| format!("'{n}.png' 'f{n}/' ")).collect();
        let names = named(&words, "", most);
        assert_eq!(names.len(), most);
        assert!(
            names.contains("0.png") && names.contains("49.png"),
            "{names:?}"
        );
        // The same one over and over is one.
        let words = "'a.png' ".repeat(5_000) + "'b.png'";
        assert_eq!(Vec::from_iter(named(&words, "", most)), ["a.png", "b.png"]);
    }

    /// Same names further down, a name inside another's, a folder and a name put together by a
    /// script, and an address written from a stylesheet's own folder.
    #[test]
    fn what_a_page_names_is_read_by_its_path_from_there() {
        let tmp = Tmp::new();
        let at = |p: &str| tmp.path().join("in").join(p);
        write(
            &at("p.html"),
            b"<script src=./data.js></script><link href='css/look.css?v=2'>\
              <img srcset=\"one.png 1x, two.png 2x\"><a href=https://example.com/far.png>",
        );
        write(
            &at("data.js"),
            b"show('photos/' + name); const all = ['sea.jpg', `sky.jpg`]",
        );
        write(
            &at("css/look.css"),
            b"a{background:url(../img/back.svg)} b{src:url(f.woff2)}",
        );
        for name in [
            "one.png",
            "two.png",
            "photos/sea.jpg",
            "photos/sky.jpg",
            "img/back.svg",
            "css/f.woff2",
        ] {
            write(&at(name), b"here");
        }
        for name in [
            "a.js",
            "other/data.js",
            "other/look.css",
            "other/sea.jpg",
            "back.svg",
            "far.png",
        ] {
            write(&at(name), b"someone's own");
        }
        write(&tmp.path().join("up.png"), b"private");
        let files = Files::beside(&at("p.html")).unwrap();
        assert_eq!(
            files.names().collect::<Vec<_>>(),
            [
                "css/f.woff2",
                "css/look.css",
                "data.js",
                "img/back.svg",
                "one.png",
                "page.html",
                "photos/sea.jpg",
                "photos/sky.jpg",
                "two.png",
            ]
        );
        for out in [
            "../up.png",
            "a/../../up.png",
            "https://x.com/a.png",
            "//x/a.png",
            ".a/b.png",
        ] {
            assert_eq!(within("", out), None, "{out}");
        }
    }

    #[test]
    fn only_a_name_that_was_read_is_served() {
        let tmp = Tmp::new();
        write(&tmp.path().join("board.json"), b"{}");
        write(
            &tmp.path().join("p/page.html"),
            b"<img src=a.png> board.json",
        );
        write(&tmp.path().join("p/a.png"), b"png");
        let files = Files::beside(&tmp.path().join("p/page.html")).unwrap();
        assert_eq!(files.at("/").unwrap().0, "text/html; charset=utf-8");
        assert_eq!(files.at("/a.png"), Some(("image/png", &b"png"[..])));
        assert_eq!(files.at("/%61.png"), files.at("/a.png"));
        for out in [
            "/../board.json",
            "/%2e%2e/board.json",
            "/..%2fboard.json",
            "/./a.png",
            "//etc/hosts",
            "/etc/hosts",
            "/%",
            "/%ff",
            "/a.png%00",
            "/\0",
        ] {
            assert_eq!(files.at(out), None, "{out}");
        }
    }

    #[test]
    fn a_page_that_is_too_much_is_refused() {
        let tmp = Tmp::new();
        let page = tmp.path().join("page.html");
        let file = std::fs::File::create(&page).unwrap();
        file.set_len(WEIGHT_CAP + 1).unwrap();
        assert!(Files::beside(&page).is_err());
        assert!(Files::beside(tmp.path()).is_err(), "a folder");
    }

    #[test]
    fn the_policy_names_no_host_until_one_is_allowed() {
        for policy in [policy(&[]), connections(&[])] {
            for word in ["http", "ws", "*", "cdn"] {
                assert!(!policy.contains(word), "{policy}");
            }
        }
        let allowed = ["img.example.com".to_string(), "x.com; script-src *".into()];
        let policy = policy(&allowed);
        assert!(policy.contains("img-src 'self' data: blob: https://img.example.com;"));
        assert!(!policy.contains('*'), "{policy}");
        assert_eq!(
            connections(&allowed),
            "(response-origin \"https://img.example.com/*\" \"wss://img.example.com/*\")"
        );
    }
}
