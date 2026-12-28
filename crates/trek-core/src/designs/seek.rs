//! What a request is about that's there already: the site, the address or the project its words
//! name, to be looked at before anything is drawn (`real`).
//!
//! Nothing is guessed. An address is one the person wrote; a project's is one its own files give,
//! or that of a server running in its folder. When the words speak of something that's there and
//! nothing says where, that's asked.

use reqwest::Url;
use std::path::{Path, PathBuf};

/// Where the real thing is.
#[derive(Debug, Clone, PartialEq)]
pub enum At {
    Address(String),
    /// A page of the project's own that needs no server.
    File(PathBuf),
}

/// What the words name.
#[derive(Debug, Clone, PartialEq)]
pub enum Named {
    /// `like`: somebody else's, to be learned from.
    Address {
        at: String,
        like: bool,
    },
    Project {
        name: String,
        path: PathBuf,
    },
}

/// Ends of addresses that aren't also the ends of files or of names of tools.
const ENDS: &[&str] = &[
    "com", "org", "net", "io", "dev", "app", "ai", "co", "it", "de", "fr", "es", "uk", "eu", "ch",
    "at", "nl", "se", "no", "dk", "fi", "pl", "pt", "be", "ie", "ca", "us", "au", "nz", "jp", "in",
    "br", "mx", "ar", "cz", "gr", "info", "biz", "xyz", "site", "shop", "store", "blog", "tech",
    "design", "studio", "agency", "cloud", "online", "page", "website", "space", "life", "news",
    "gg", "tv", "to", "fm", "ly", "me", "edu", "gov", "example",
];

/// Tools people write about, by names that read as addresses.
const TOOLS: &[&str] = &["asp.net", "vb.net", "ado.net", "ml.net", "socket.io"];

/// What stands before an address that's named as an example.
const LIKE: &[&str] = &[
    "like",
    "inspired by",
    "in the style of",
    "similar to",
    "as good as",
    "the look of",
    "come",
    "come su",
    "ispirato a",
    "ispirata a",
    "nello stile di",
    "simile a",
];

/// The words an example's address may follow on: `like the prices page on example.com`.
const OF_IT: &[&str] = &[
    "on", "of", "from", "at", "di", "su", "da", "del", "sul", "dal",
];

/// Whether `before`, what's said up to an address since the one before it, makes that an example;
/// `was`: the one before it is one, and `a.com and b.com` are the same kind.
fn is_like(before: &str, was: bool) -> bool {
    // A sentence of its own says something else.
    let last = before.rsplit(['.', '!', '?', ';', '\n']).next();
    let said = spaced(last.unwrap_or_default());
    let and = [
        "",
        "and",
        "or",
        "e",
        "o",
        "ed",
        "plus",
        "and also",
        "as well as",
    ];
    if was && and.contains(&said.as_str()) && spaced(before) == said {
        return true;
    }
    let said = format!(" {said}");
    LIKE.iter().any(|l| {
        let Some((_, rest)) = said.rsplit_once(&format!(" {l}")) else {
            return false;
        };
        let words: Vec<&str> = rest.split_whitespace().collect();
        let whole = rest.is_empty() || rest.starts_with(' ');
        let own = ["for", "my", "our", "per", "mio", "nostro", "nostra", "mia"];
        whole
            && match words.last() {
                None => true,
                Some(last) => {
                    words.len() <= 6
                        && OF_IT.contains(last)
                        && !words.iter().any(|w| own.contains(w))
                }
            }
    })
}

/// `word` as an address someone wrote, whole or as people do (`example.com/prices`).
fn address(word: &str) -> Option<String> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '/' | '[' | ']'));
    // An @ before the path is somebody's address for mail, or a name to sign in with.
    let server = word.split_once("://").map_or(word, |(_, rest)| rest);
    let server = server.split(['/', '?', '#']).next().unwrap_or_default();
    if word.is_empty() || server.contains('@') || word.len() > 2000 {
        return None;
    }
    let lower = word.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Url::parse(word).ok()?.host_str().map(|_| word.to_string());
    }
    let host = lower.split(['/', '?', '#']).next().unwrap_or_default();
    let (name, port) = host
        .split_once(':')
        .map_or((host, None), |(n, p)| (n, Some(p)));
    if port.is_some_and(|p| p.parse::<u16>().is_err()) {
        return None;
    }
    let own = name == "localhost" || name.ends_with(".localhost") || name == "127.0.0.1";
    if own {
        return Some(format!("http://{word}"));
    }
    let labels: Vec<&str> = name.split('.').collect();
    let label = |l: &&str| {
        !l.is_empty()
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !l.starts_with('-')
    };
    // `Make it calm.It should…` is two sentences, and `ASP.NET` is no site.
    let written = server.split(':').next().unwrap_or_default();
    let small = written.rsplit('.').next().is_some_and(|end| {
        ["com", "org"].contains(&&*end.to_ascii_lowercase())
            || !end.contains(|c: char| c.is_ascii_uppercase())
    });
    let ends = labels.last().is_some_and(|l| ENDS.contains(l)) && !TOOLS.contains(&name);
    let ends = ends && (small || name.starts_with("www."));
    (labels.len() > 1 && labels.iter().all(|l| label(&l)) && ends)
        .then(|| format!("https://{word}"))
}

/// The sites and pages `words` name, in their order, each once.
pub fn addresses(words: &str) -> Vec<Named> {
    let mut out: Vec<Named> = vec![];
    let (mut before, mut was) = (String::new(), false);
    for word in words.split_whitespace() {
        let bare = word.trim_matches(['(', ')', ',', '"', '\'', '“', '”', '<', '>', ';']);
        let bare = bare.trim_end_matches(['.', ',', '!', '?', ':', ';', ')']);
        if let Some(at) = address(bare) {
            let like = is_like(&before, was);
            was = like;
            before.clear();
            let known = |n: &Named| matches!(n, Named::Address { at: was, .. } if *was == at);
            if !out.iter().any(known) && out.len() < 6 {
                out.push(Named::Address { at, like });
            }
            continue;
        }
        before.push_str(word);
        before.push(' ');
    }
    out
}

/// `words` with the address that `more` names in place of the one that's `shown` so: someone who's
/// told that nothing is there says where it is.
pub fn instead(words: &str, wrong: &str, more: &str) -> String {
    let Some(Named::Address { at: right, .. }) = addresses(more).into_iter().next() else {
        return words.to_string();
    };
    let mut from = 0;
    for word in words.split_whitespace() {
        let at = from + words[from..].find(word).unwrap_or_default();
        from = at + word.len();
        let bare = word.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '/');
        let at = from - bare.len();
        let bare = bare.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '/');
        if address(bare).is_some_and(|at| shown(&at) == wrong) {
            return format!("{}{right}{}", &words[..at], &words[at + bare.len()..]);
        }
    }
    words.to_string()
}

/// Names of folders that say nothing: someone who writes the word means the word.
const PLAIN: &[&str] = &[
    "app",
    "apps",
    "web",
    "website",
    "site",
    "page",
    "pages",
    "home",
    "homepage",
    "landing",
    "test",
    "tests",
    "demo",
    "project",
    "new",
    "design",
    "designs",
    "docs",
    "blog",
    "shop",
    "store",
    "api",
    "server",
    "client",
    "frontend",
    "backend",
    "code",
    "src",
    "untitled",
    "desktop",
    "dashboard",
    "portfolio",
    "game",
    "notes",
    "help",
    "support",
    "screen",
    "screens",
    "board",
];

/// The project `words` name, of those Trek knows. A name that's a plain word is taken for one
/// only where it's written as the project's is, large letter and all.
pub fn project(words: &str, projects: &[(String, PathBuf)]) -> Option<Named> {
    let whole = |name: &str, exact: bool| {
        let (text, name) = match exact {
            true => (words.to_string(), name.to_string()),
            false => (words.to_lowercase(), name.to_lowercase()),
        };
        text.match_indices(&name).any(|(at, _)| {
            let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '-');
            edge(text[..at].chars().next_back()) && edge(text[at + name.len()..].chars().next())
        })
    };
    let mut known: Vec<&(String, PathBuf)> = projects.iter().filter(|(n, _)| n.len() > 2).collect();
    // The longer name says more: `trek-notes` isn't `trek`.
    known.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
    let of = known.into_iter().find(|(name, _)| {
        let lower = name.to_lowercase();
        let spaced = lower.replace(['-', '_'], " ");
        let says = !PLAIN.contains(&lower.as_str());
        let odd = says && (existing(words) || name.contains(['-', '_', '.']) || lower != *name);
        match (says, odd) {
            (true, true) => whole(name, false) || (spaced != lower && whole(&spaced, false)),
            (true, false) => false,
            (false, _) => name.chars().any(char::is_uppercase) && whole(name, true),
        }
    });
    of.map(|(name, path)| Named::Project {
        name: name.clone(),
        path: path.clone(),
    })
}

/// Whether `words` speak of something that's there already.
pub fn existing(words: &str) -> bool {
    let words = format!(" {} ", spaced(words));
    [
        "redesign",
        "redesigns",
        "re design",
        "redesigned",
        "rework",
        "revamp",
        "restyle",
        "overhaul",
        "makeover",
        "make over",
        "current site",
        "current page",
        "current website",
        "current homepage",
        "as it is now",
        "our site",
        "my site",
        "our homepage",
        "my homepage",
        "our home page",
        "my home page",
        "ridisegna",
        "ridisegnare",
        "riprogetta",
        "rifai",
        "restyling",
        "il nostro sito",
        "il mio sito",
        "la nostra home",
    ]
    .iter()
    .any(|w| words.contains(&format!(" {w} ")))
        || of_a_page(&words)
}

/// Words that speak of what's there only beside one for a page: there are buttons that refresh and
/// customers that exist.
fn of_a_page(words: &str) -> bool {
    let words: Vec<&str> = words.split_whitespace().collect();
    let page = |w: &&str| {
        [
            "site",
            "website",
            "page",
            "pages",
            "homepage",
            "home",
            "screen",
            "screens",
            "design",
            "sito",
            "pagina",
            "pagine",
            "schermata",
        ]
        .contains(w)
    };
    words.iter().enumerate().any(|(n, w)| match *w {
        "refresh" | "redo" | "existing" | "modernise" | "modernize" | "rinnova" | "rinnovare" => {
            words[n + 1..].iter().take(3).any(page)
        }
        "attuale" | "esistente" => n > 0 && page(&words[n - 1]),
        _ => false,
    })
}

/// Whether `words` ask for more pages of it than one.
pub fn several(words: &str) -> bool {
    let words = format!(" {} ", spaced(words));
    [
        "each page",
        "every page",
        "all pages",
        "all the pages",
        "all of the pages",
        "pages of",
        "whole site",
        "entire site",
        "whole website",
        "entire website",
        "all of it",
        "its pages",
        "pages",
        "ogni pagina",
        "tutte le pagine",
        "tutto il sito",
        "pagine",
        "intero sito",
    ]
    .iter()
    .any(|w| words.contains(&format!(" {w} ")))
}

/// `words` small, with one space between two and nothing else.
fn spaced(words: &str) -> String {
    let letters = |c: char| if c.is_alphanumeric() { c } else { ' ' };
    let small: String = words.to_lowercase().chars().map(letters).collect();
    small.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Hosts that show a project and aren't its site.
const NOT_ITS: &[&str] = &[
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "npmjs.com",
    "www.npmjs.com",
    "crates.io",
    "docs.rs",
    "pypi.org",
    "example.com",
    "www.example.com",
    "readthedocs.io",
];

/// `said` in a project's own file as its site.
fn site(said: &str) -> Option<String> {
    let said = said.trim().trim_matches(['"', '\'']);
    let whole = match said.contains("://") {
        true => said.to_string(),
        false => format!("https://{said}"),
    };
    let mut url = Url::parse(&whole).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let public = !crate::custom_endpoint::is_private_host(&host)
        // `"homepage": "."` says that it can be served from anywhere.
        && host.trim_matches('.').contains('.');
    if !["http", "https"].contains(&url.scheme()) || !public || NOT_ITS.contains(&&*host) {
        return None;
    }
    let _ = (url.set_username(""), url.set_password(None));
    url.set_query(None);
    url.set_fragment(None);
    Some(url.to_string())
}

/// A small file of the project's, as text.
fn text(path: &Path) -> Option<String> {
    let there = std::fs::symlink_metadata(path).ok()?;
    (there.is_file() && there.len() < 1 << 20)
        .then(|| std::fs::read(path).ok())
        .flatten()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// What stands between `open` and `close` in `text`, the first time.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(open)?;
    rest.split_once(close).map(|(inside, _)| inside)
}

/// The page its `<link rel="canonical">` says it is.
fn canonical(html: &str) -> Option<String> {
    let at = html.to_ascii_lowercase().find("rel=\"canonical\"")?;
    let tag = html[..at].rfind('<')?;
    let tag = html[tag..].split_once('>')?.0;
    between(tag, "href=\"", "\"").and_then(site)
}

/// Where the project in `dir` can be seen, as its own files say: its site, or a page of it that
/// stands by itself. `runs`: the address of a server that runs in its folder now.
pub fn of_project(dir: &Path, runs: Option<String>) -> Option<At> {
    let folders = [
        "", "site", "public", "static", "docs", "web", "website", "www",
    ];
    let folders: Vec<PathBuf> = folders.iter().map(|f| dir.join(f)).collect();
    let mut found = None;
    for of in &folders {
        found = (text(&of.join("CNAME")).as_deref().and_then(site))
            .or_else(|| text(&of.join("index.html")).and_then(|t| canonical(&t)))
            .or_else(|| {
                let map = text(&of.join("sitemap.xml"))?;
                let first = Url::parse(&site(between(&map, "<loc>", "</loc>")?)?).ok()?;
                Some(format!("{}://{}/", first.scheme(), first.host_str()?))
            });
        if found.is_some() {
            break;
        }
    }
    let found = found.or_else(|| {
        let package = text(&dir.join("package.json"))?;
        let package: serde_json::Value = serde_json::from_str(&package).ok()?;
        package["homepage"].as_str().and_then(site)
    });
    let found = found.or_else(|| {
        ["Cargo.toml", "pyproject.toml"].iter().find_map(|name| {
            let lines = text(&dir.join(name))?;
            let line = (lines.lines())
                .find(|l| l.trim_start().to_lowercase().starts_with("homepage"))?
                .split_once('=')?;
            site(line.1)
        })
    });
    if let Some(at) = found.or(runs) {
        return Some(At::Address(at));
    }
    // A page that only starts a program shows nothing by itself.
    let alone = |html: &String| {
        let body = html.to_ascii_lowercase();
        let body = body.split_once("<body").map_or("", |(_, b)| b).to_string();
        !html.contains("type=\"module\"")
            || body.matches("<p").count() + body.matches("<h").count() > 2
    };
    (folders.iter().map(|f| f.join("index.html")))
        .find(|p| text(p).as_ref().is_some_and(alone))
        .map(At::File)
}

/// What a page is called on the board: by the menu that leads there, or by where it is.
pub fn page_name(address: &str, title: &str) -> String {
    let path = Url::parse(address).map_or(String::new(), |u| u.path().to_string());
    let last = path.split('/').rfind(|p| !p.is_empty()).unwrap_or_default();
    let last = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
    if last.is_empty() || last == "index" {
        return "Home".into();
    }
    let said = title
        .split(['|', '–', '—', '·'])
        .next()
        .unwrap_or_default()
        .trim();
    if (1..=30).contains(&said.chars().count()) {
        return said.to_string();
    }
    let words = last.replace(['-', '_'], " ");
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).take(40).collect(),
        None => "A page".into(),
    }
}

/// An address as it's said: without what a browser puts round it.
pub fn shown(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.trim_end_matches('/').chars().take(60).collect()
}

/// Whether a page at `from` may send a view on to `to`: to the web, and from the web never to
/// this computer or its network.
pub fn may_go(from: &str, to: &str) -> bool {
    let of = |a: &str| {
        let url = Url::parse(a).ok()?;
        let host = url.host_str()?.to_string();
        ["http", "https"]
            .contains(&url.scheme())
            .then(|| crate::custom_endpoint::is_private_host(&host))
    };
    match (of(from), of(to)) {
        (Some(from), Some(to)) => from || !to,
        _ => false,
    }
}

/// Whether `to` is at the same server as `from`, with or without a `www.`.
pub fn same_server(from: &str, to: &str) -> bool {
    let of = |a: &str| {
        let url = Url::parse(a).ok()?;
        let host = url.host_str()?.to_ascii_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
        Some((host, url.port_or_known_default()))
    };
    of(from).is_some_and(|f| Some(f) == of(to))
}

/// Whether Trek may open `address`, which only a board says: on the web, or at a server of this
/// computer or its network that the person `named` themselves. A board can come from anywhere.
pub fn may_open(address: &str, named: &[String]) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    ["http", "https"].contains(&url.scheme())
        && !host.is_empty()
        && (!crate::custom_endpoint::is_private_host(host)
            || named.iter().any(|n| same_server(n, address)))
}

/// Whether `address` is one for signing in or up, by its own words.
pub fn signs_in(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    let first = url.host_str().and_then(|h| h.split('.').next());
    let path = url
        .path()
        .split('/')
        .map(|p| p.split('.').next().unwrap_or(p));
    path.chain(first).any(|p| {
        [
            "login",
            "log-in",
            "log_in",
            "signin",
            "sign-in",
            "sign_in",
            "auth",
            "oauth",
            "sso",
            "accounts",
            "signup",
            "sign-up",
            "sign_up",
            "register",
            "accedi",
            "registrati",
        ]
        .contains(&p.to_ascii_lowercase().as_str())
    })
}

/// The pages `leads` name that are worth seeing beside the first: its menu's before its foot's,
/// and none of those that are only about the law.
pub fn others(leads: &[super::real::Lead], most: usize) -> Vec<(String, String)> {
    let dull = |l: &&super::real::Lead| {
        let at = l.to.to_lowercase();
        ![
            "privacy", "terms", "legal", "cookie", "login", "signin", "sign-in", "logout",
            "imprint",
        ]
        .iter()
        .any(|w| at.contains(w))
    };
    let file = |l: &&super::real::Lead| {
        let last = l.to.rsplit('/').next().unwrap_or_default();
        !last.contains('.') || last.ends_with(".html") || last.ends_with(".htm")
    };
    let menu = leads.iter().filter(|l| !l.foot);
    let foot = leads.iter().filter(|l| l.foot);
    (menu.chain(foot).filter(dull).filter(file).take(most))
        .map(|l| (l.name.clone(), l.to.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::temp;
    use super::*;

    fn at(words: &str) -> Vec<(String, bool)> {
        (addresses(words).into_iter())
            .filter_map(|n| match n {
                Named::Address { at, like } => Some((at, like)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_address_is_one_the_person_wrote_and_never_a_file_or_a_mail() {
        let one = |a: &str| vec![(a.to_string(), false)];
        assert_eq!(
            at("Redesign example.com, please."),
            one("https://example.com")
        );
        assert_eq!(
            at("make (https://example.com/a?b=1) calmer"),
            one("https://example.com/a?b=1")
        );
        for same in [
            "https://example.com/@ann",
            "https://Example.COM",
            "https://acme.it",
        ] {
            let plain = same.trim_start_matches("https://");
            assert_eq!((at(same), at(plain)), (one(same), one(same)));
        }
        assert_eq!(
            at("the one at localhost:5173/book"),
            one("http://localhost:5173/book")
        );
        for not in [
            "write to ann@example.com",
            "in main.rs and README.md",
            "a page in Next.js",
            "e.g. a shop",
            "version 0.4.84",
            "Make it calm.It should be blue",
            "a page about ASP.NET",
            "https://ann@example.com/a",
        ] {
            assert_eq!(at(not), [], "{not}");
        }
        assert_eq!(
            at("A shop for lamps, inspired by example.org"),
            [("https://example.org".to_string(), true)]
        );
        let both = |like| {
            [
                ("https://a.com".to_string(), like),
                ("https://b.com".to_string(), like),
            ]
        };
        assert_eq!(at("A shop, inspired by a.com and b.com"), both(true));
        assert_eq!(at("Like the prices page on a.com, b.com"), both(true));
        assert_eq!(at("Redesign a.com and b.com"), both(false));
        assert_eq!(
            at("Make a shop like that. Redesign a.com and b.com"),
            both(false)
        );
        assert_eq!(
            at("Something like a menu for a.com"),
            [("https://a.com".to_string(), false)]
        );
    }

    #[test]
    fn an_address_that_was_wrong_makes_way_for_the_right_one() {
        assert_eq!(
            instead(
                "Redesign (exmaple.com), calmer.",
                "exmaple.com",
                "I meant example.com"
            ),
            "Redesign (https://example.com), calmer."
        );
        assert_eq!(
            instead("Redesign a.com", "a.com", "Without it, then"),
            "Redesign a.com"
        );
        assert_eq!(
            instead("Not data.com but a.com, a.com", "a.com", "b.com"),
            "Not data.com but https://b.com, a.com",
            "a longer one stays"
        );
    }

    #[test]
    fn a_dot_is_no_site() {
        for no in [".", "./", "..", "/", "https://."] {
            assert_eq!(site(no), None, "{no}");
        }
        assert_eq!(site("lamps.com").as_deref(), Some("https://lamps.com/"));
    }

    #[test]
    fn a_page_for_signing_in_says_so_in_whole_words() {
        for yes in [
            "https://a.com/login?next=/",
            "https://auth.a.com/",
            "https://a.com/sign-in.php",
        ] {
            assert!(signs_in(yes), "{yes}");
        }
        for no in [
            "https://a.com/authors/ann",
            "https://a.com/",
            "https://logins.a.com/a",
        ] {
            assert!(!signs_in(no), "{no}");
        }
    }

    #[test]
    fn a_board_leads_nowhere_into_the_network_by_itself() {
        let named = ["http://localhost:3000/".to_string()];
        assert!(may_open("https://example.com/", &[]));
        assert!(may_open("http://localhost:3000/a", &named));
        for not in [
            "http://192.168.1.1/",
            "http://localhost:9000/",
            "file:///a",
            "about:blank",
        ] {
            assert!(!may_open(not, &named), "{not}");
        }
        assert!(same_server("https://www.a.com/", "https://a.com/prices"));
        assert!(!same_server("https://a.com/", "https://b.a.com/"));
    }

    #[test]
    fn a_project_is_one_its_name_says() {
        let all = [
            ("Trek", "/p/Trek"),
            ("trek-notes", "/p/trek-notes"),
            ("site", "/p/site"),
            ("lantern", "/p/lantern"),
        ]
        .map(|(n, p)| (n.to_string(), PathBuf::from(p)));
        let of = |words: &str| match project(words, &all) {
            Some(Named::Project { name, .. }) => name,
            _ => String::new(),
        };
        assert_eq!(of("redesign each page of trek"), "Trek");
        assert_eq!(of("A cover for trek-notes"), "trek-notes");
        assert_eq!(of("redesign our site"), "");
        assert_eq!(
            of("A lantern shop"),
            "",
            "a word, where nothing is there yet"
        );
        assert_eq!(of("Rework lantern’s first screen"), "lantern");
        assert_eq!(of("A trekking club’s page"), "");
    }

    #[test]
    fn what_is_there_already_and_how_much_of_it_is_read_from_the_words() {
        assert!(existing("Redesign each page of Trek") && several("Redesign each page of Trek"));
        assert!(existing("Ridisegna il nostro sito"));
        assert!(existing("Refresh our prices page") && existing("Rendi più calmo il sito attuale"));
        for new in [
            "A booking page for a hairdresser",
            "A dashboard with a refresh button",
            "A page where existing customers log in",
            "An editor with undo and redo",
        ] {
            assert!(!existing(new), "{new}");
        }
        assert!(!several("Redesign the home page"));
    }

    #[test]
    fn a_projects_site_is_what_its_own_files_say() {
        let tmp = temp();
        let dir = tmp.path().join("p");
        let put = |name: &str, what: &str| {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, what).unwrap();
        };
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(of_project(&dir, None), None);
        let runs = Some("http://localhost:5173/".to_string());
        assert_eq!(
            of_project(&dir, runs.clone()),
            Some(At::Address("http://localhost:5173/".into()))
        );
        put(
            "package.json",
            r#"{ "homepage": "https://github.com/ann/lamps#readme" }"#,
        );
        assert_eq!(
            of_project(&dir, None),
            None,
            "where its code is isn't its site"
        );
        put("index.html", "<body><h1>Lamps</h1><p>One</p></body>");
        assert_eq!(
            of_project(&dir, None),
            Some(At::File(dir.join("index.html")))
        );
        put(
            "site/index.html",
            r#"<head><link rel="canonical" href="https://lamps.shop/"></head>"#,
        );
        assert_eq!(
            of_project(&dir, runs),
            Some(At::Address("https://lamps.shop/".into()))
        );
    }

    #[test]
    fn a_page_on_the_web_leads_nowhere_into_the_persons_network() {
        assert!(may_go("https://example.com/", "https://www.example.com/en"));
        for to in [
            "http://localhost:3000/",
            "http://192.168.1.1/",
            "file:///etc/hosts",
            "ftp://a.b/",
        ] {
            assert!(!may_go("https://example.com/", to), "{to}");
        }
        assert!(may_go("http://localhost:3000/", "http://localhost:3000/en"));
    }

    #[test]
    fn a_page_is_called_what_it_is() {
        assert_eq!(
            page_name("https://example.com/", "Lamps — light, by hand"),
            "Home"
        );
        assert_eq!(
            page_name("https://example.com/our-shop/", &"x".repeat(60)),
            "Our shop"
        );
        assert_eq!(
            page_name("https://example.com/a", "Prices | Lamps"),
            "Prices"
        );
        assert_eq!(shown("https://www.example.com/a/?k=1"), "example.com/a");
    }
}
