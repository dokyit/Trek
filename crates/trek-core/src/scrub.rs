//! What's taken out of a log line, a panic message or a backtrace before it is persisted as a crash report or leaves: secrets
//! agents were given (`crate::session_secrets`), anything shaped like a key or token, email
//! addresses, web addresses, IP addresses, paths, the login's name and the names of the user's
//! devices. The home folder is `~`; a project's folder and what's in it, and any other path that
//! could name the user's files, is `[path]`. Trek's own folders and the system's stay readable, as
//! they name nothing of the user's. An IP address says only what kind it was (`[lan ip]`,
//! `[tailnet ip]`, `[ip]`); this computer's own (`127.0.0.1`, `::1`) stays.

use std::sync::LazyLock;

/// A text with what mustn't leave taken out (`scrub`).
#[derive(Clone)]
pub struct Scrubber {
    /// The home folder, shown as `~`.
    home: Option<String>,
    /// Trek's data and log folders (which may have spaces in them: `Application Support`), and
    /// what each is shown as.
    trek_folders: Vec<(String, &'static str)>,
    /// The user's projects' folders, each with whatever path follows it: never shown, not even
    /// a file's name.
    projects: Vec<regex::Regex>,
    /// Values agents were given, `(name, value)`, as known when this was made.
    secrets: Vec<(String, String)>,
    /// Take out, too, the values known when a text is scrubbed (`with_live_secrets`).
    live_secrets: bool,
    /// What takes out keys and tokens by their shape (`redact_secrets`).
    shapes: fn(&str) -> String,
    /// Names that are the user's, each with what it's written as: the login's (from the home
    /// folder's own name) as `[user]`, and those of their devices (`with_names`) as `[name]`.
    names: Vec<(String, &'static str)>,
}

impl Scrubber {
    pub fn new(
        home: Option<String>,
        trek_folders: Vec<(String, &'static str)>,
        projects: &[String],
        secrets: Vec<(String, String)>,
        shapes: fn(&str) -> String,
    ) -> Scrubber {
        let mut folders: Vec<&str> = projects
            .iter()
            .map(|p| p.trim_end_matches(['/', '\\']))
            .filter(|p| p.len() > 1)
            .collect();
        // Longest first, so a folder inside another is matched whole.
        folders.sort_by_key(|p| std::cmp::Reverse(p.len()));
        let projects = folders
            .into_iter()
            .filter_map(|p| {
                let p = regex::escape(p);
                // Require a root boundary, preserving it when it isn't a path separator.
                // Spaces can be part of any filename; ambiguous trailing prose is removed too.
                regex::Regex::new(&format!(
                    r#"{p}(?:[/\\][^\r\n\t"'`,;:()\[\]<>|]*(?:{NAME_GOES_ON}[^\r\n\t"'`,;:()\[\]<>|]*)*|(?P<boundary>[\s"'`]|$))"#,
                ))
                .ok()
            })
            .collect();
        let mut trek_folders: Vec<_> = trek_folders
            .into_iter()
            .filter(|(f, _)| f.len() > 1)
            .collect();
        trek_folders.sort_by_key(|(f, _)| std::cmp::Reverse(f.len()));
        let home = home.filter(|h| h.len() > 1);
        let login = home
            .as_deref()
            .and_then(|h| h.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next())
            .filter(|n| usable_name(n) && !GENERIC_LOGINS.iter().any(|g| g.eq_ignore_ascii_case(n)))
            .map(|n| (n.to_string(), "[user]"));
        Scrubber {
            home,
            trek_folders,
            projects,
            secrets,
            live_secrets: false,
            shapes,
            names: login.into_iter().collect(),
        }
    }

    /// Also take out these names, which are the user's: their paired phones' and computers'
    /// (`Alex's iPhone`, and `Alex` in it). A name only a model's (`iPhone`, `MacBook Air`), or
    /// shorter than three letters, stays: it names no one, and is in too many lines.
    pub fn with_names(mut self, names: impl IntoIterator<Item = String>) -> Scrubber {
        for name in names {
            let name = name.trim();
            let owner = name
                .split_once(['\'', '\u{2019}'])
                .filter(|(_, rest)| rest.starts_with(['s', 'S']))
                .map(|(owner, _)| owner.trim());
            for n in [Some(name), owner].into_iter().flatten() {
                if usable_name(n)
                    && !GENERIC_DEVICES.iter().any(|g| g.eq_ignore_ascii_case(n))
                    && n.parse::<std::net::IpAddr>().is_err()
                    && !self.names.iter().any(|(k, _)| k.eq_ignore_ascii_case(n))
                {
                    self.names.push((n.to_string(), "[name]"));
                }
            }
        }
        // Longest first, so `Alex's iPhone` goes whole before `Alex` is looked for.
        self.names
            .sort_by_key(|(n, _)| std::cmp::Reverse(n.chars().count()));
        self
    }

    /// Also take out every value `session_secrets` knows at the time a text is scrubbed: one
    /// given after this scrubber was made (telemetry's is made once, at launch) goes too.
    pub fn with_live_secrets(mut self) -> Scrubber {
        self.live_secrets = true;
        self
    }

    pub fn scrub(&self, text: &str) -> String {
        let mut text = crate::session_secrets::scrub(text, &self.secrets).into_owned();
        if self.live_secrets {
            // The lock-free snapshot: a panic hook scrubs too.
            let known = crate::session_secrets::try_known();
            text = crate::session_secrets::scrub(&text, &known).into_owned();
        }
        text = redact_private_keys(&text);
        // The Mac's data volume by its other name: `/System/Volumes/Data/Users/me` is
        // `/Users/me`, not one of the system's own folders.
        text = text.replace(DATA_VOLUME, "/");
        text = (self.shapes)(&text);
        // Web addresses before emails, so a login in one (`https://me:pw@host`) goes with it.
        text = FILE_URL.replace_all(&text, "[url]").into_owned();
        text = URL
            .replace_all(&text, |c: &regex::Captures| web_address(&c[1], &c[2]))
            .into_owned();
        text = EMAIL.replace_all(&text, "[email]").into_owned();
        for project in &self.projects {
            text = project
                .replace_all(&text, |c: &regex::Captures| {
                    let boundary = c.name("boundary").map_or("", |m| m.as_str());
                    let path = &c[0][..c[0].len() - boundary.len()];
                    let (_, tail) = separate_path_tail(path);
                    // The permissive path matcher includes a separator after a path with spaces.
                    // Keep that separator visible instead of running `[path]` into the next
                    // already-scrubbed value (such as `[url]`).
                    let path = path.trim_end_matches(char::is_whitespace);
                    let gap = &c[0][path.len()..c[0].len() - boundary.len()];
                    format!("[path]{}{}{}", self.scrub(tail.trim_end()), gap, boundary)
                })
                .into_owned();
        }
        for (folder, name) in &self.trek_folders {
            text = text.replace(folder.as_str(), name);
        }
        // A crate's sources, on whichever machine built it, are the crate's: `gpui-0.2/src/x.rs`.
        text = REGISTRY.replace_all(&text, "").into_owned();
        let home = self.home.as_deref();
        text = UNIX_PATH
            .replace_all(&text, |c: &regex::Captures| {
                let path = &c[2];
                if SYSTEM.iter().any(|s| path.starts_with(s)) {
                    // A system path may be followed by a private one. Only keep its first
                    // token, then run the rest through the scrubber again.
                    if let Some(at) = path.find(char::is_whitespace) {
                        return format!("{}{}{}", &c[1], &path[..at], self.scrub(&path[at..]));
                    }
                }
                let (path, tail) = separate_path_tail(path);
                let trimmed = path.trim_end_matches(char::is_whitespace);
                let gap = &path[trimmed.len()..];
                format!(
                    "{}{}{}{}",
                    &c[1],
                    unix_path(trimmed, home),
                    self.scrub(tail),
                    gap
                )
            })
            .into_owned();
        text = WINDOWS_PATH
            .replace_all(&text, |c: &regex::Captures| {
                let path = &c[2];
                if path.to_ascii_lowercase().starts_with(r"c:\windows\") {
                    if let Some(at) = path.find(char::is_whitespace) {
                        return format!("{}{}{}", &c[1], &path[..at], self.scrub(&path[at..]));
                    }
                }
                let (path, tail) = separate_path_tail(path);
                let trimmed = path.trim_end_matches(char::is_whitespace);
                let gap = &path[trimmed.len()..];
                format!(
                    "{}{}{}{}",
                    &c[1],
                    windows_path(trimmed, home),
                    self.scrub(tail),
                    gap
                )
            })
            .into_owned();
        text = HOME_PATH
            .replace_all(&text, |c: &regex::Captures| {
                format!("{}~{}[path]", &c[1], &c[2])
            })
            .into_owned();
        // The home folder where no path was seen (`HOME=/Users/me`).
        if let Some(h) = home {
            text = text.replace(h, "~");
        }
        // Last, so a path or a web address with one in it went whole.
        text = ip_addresses(&text);
        for (name, with) in &self.names {
            text = replace_word(&text, name, with);
        }
        text
    }

    /// Scrub with multiline context, then keep the caller's line-oriented representation.
    pub fn lines(&self, lines: &[String]) -> Vec<String> {
        let joined = lines
            .iter()
            .map(|l| l.replace('\n', " "))
            .collect::<Vec<_>>()
            .join("\n");
        self.scrub(&joined).lines().map(str::to_owned).collect()
    }
}

/// A private key from its BEGIN line to its END line (or the text's end), PGP's `PRIVATE KEY
/// BLOCK` included; or an END line with the base64 lines right above it, of any length (a key's
/// last line is as short as what's left), when its BEGIN isn't there.
static PRIVATE_KEY: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----|\z)|(?m:^[A-Za-z0-9+/=]+\r?\n)*-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----",
    )
    .unwrap()
});

/// Run before selecting/clipping diagnostics so PEM bodies cannot lose their header.
/// A partial block (including one whose BEGIN fell outside a log read) is removed too.
pub fn redact_private_keys(text: &str) -> String {
    // Every form names it, and most text has none.
    if !text.contains("PRIVATE KEY") {
        return text.to_string();
    }
    PRIVATE_KEY
        .replace_all(text, "[redacted private key]")
        .into_owned()
}

/// Where a private key begins or ends.
static KEY_EDGE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"-----(BEGIN|END) [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----").unwrap()
});

/// `line` without what a tool puts after it (a quote, a comma, `cat -A`'s `$` or `^M$`, a
/// written-out `\n`), cut where its last run of base64 begins.
fn last_run(line: &str) -> (&str, &str) {
    let mut line = line.trim_end();
    loop {
        let less = line.trim_end_matches(['"', '\'', ',', '$', '\\']);
        let less = less.strip_suffix("\\n").unwrap_or(less);
        let less = less.strip_suffix("^M").unwrap_or(less);
        if less.len() == line.len() {
            break;
        }
        line = less;
    }
    let base64 = |c: char| c.is_ascii_alphanumeric() || "+/=".contains(c);
    line.split_at(line.trim_end_matches(base64).len())
}

/// What's ahead of a key on its line, without what differs from line to line: line numbers, and
/// `rg` has `:` after a line it found and `-` after one beside it.
fn bare(ahead: &str) -> String {
    let same = |c: &char| !c.is_whitespace() && !c.is_ascii_digit() && !"|>:→-+".contains(*c);
    ahead.chars().filter(same).collect()
}

/// Whether `line` can be one of a private key's between its BEGIN and END: base64, a field
/// (`Proc-Type: …`) or nothing, after what's `ahead` of the key's other edge on its line too
/// (`12:`, a diff's `-`, a file's name), as `bare` has it. A long run of base64 is, whatever is ahead of it.
fn in_a_key(line: &str, ahead: &str) -> bool {
    const FIELDS: [&str; 6] = [
        "Version:",
        "Comment:",
        "Hash:",
        "Charset:",
        "Proc-Type:",
        "DEK-Info:",
    ];
    let (before, run) = last_run(line);
    let before = bare(before);
    (run.len() >= 40 || before.is_empty() || before == ahead)
        || FIELDS.iter().any(|f| line.contains(f))
}

/// `redact_secrets` for a text read by its line numbers: the lines stay where they are. One of
/// a private key's edges may be missing: then what's taken out with the other is as much as reads
/// like a key, not all the rest.
pub fn redact_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    // Looked for once: a text may have many a BEGIN and no END.
    let last_end = (KEY_EDGE.captures_iter(text))
        .filter(|e| &e[1] == "END")
        .last()
        .map_or(0, |e| e.get(0).unwrap().start());
    while let Some(edge) = KEY_EDGE.captures_at(text, at) {
        let (whole, begins) = (edge.get(0).unwrap(), &edge[1] == "BEGIN");
        let line = text[..whole.start()]
            .rfind('\n')
            .map_or(0, |n| n + 1)
            .max(at);
        let ahead = &bare(&text[line..whole.start()]);
        let (start, end) = match begins {
            true => {
                let close = (whole.end() <= last_end)
                    .then(|| KEY_EDGE.captures_iter(&text[whole.end()..]))
                    .and_then(|mut edges| edges.find(|e| &e[1] == "END"))
                    .and_then(|e| e.get(0));
                let end = match close {
                    Some(close) => whole.end() + close.end(),
                    // The rest of its own line too: a key written with "\n" in it.
                    None => {
                        let rest = &text[whole.end()..];
                        let own = rest.find('\n').map_or(rest.len(), |n| n + 1);
                        let more: usize = (rest[own..].split_inclusive('\n'))
                            .take_while(|l| in_a_key(l, ahead))
                            .map(str::len)
                            .sum();
                        whole.end() + own + more
                    }
                };
                (whole.start(), end)
            }
            false => {
                let above: usize = (text[at..line].split_inclusive('\n').rev())
                    .take_while(|l| in_a_key(l, ahead))
                    .map(str::len)
                    .sum();
                // What's ahead of it on its own line goes if it's the key's.
                let start = match above {
                    0 => whole.start(),
                    above => line - above,
                };
                (start, whole.end())
            }
        };
        out.push_str(&text[at..start]);
        out.push_str("[redacted private key]");
        out.extend(text[start..end].matches('\n'));
        at = end;
    }
    out.push_str(&text[at..]);
    redact_secrets(&out)
}

/// Tokens recognisable by their shape: Anthropic, OpenAI, GitHub, Slack, AWS, Google, GitLab,
/// npm, Stripe, Hugging Face, age, DigitalOcean, Shopify and Square keys, and JSON web tokens.
static TOKEN: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(concat!(
        r"\b(?:sk-ant-[A-Za-z0-9_\-]{10,}",
        r"|sk-(?:proj-|live-|test-)?[A-Za-z0-9_\-]{20,}",
        r"|gh[pousr]_[A-Za-z0-9]{20,}",
        r"|github_pat_[A-Za-z0-9_]{20,}",
        r"|xox[abposr]-[A-Za-z0-9\-]{10,}",
        r"|xapp-[A-Za-z0-9\-]{10,}",
        r"|[sr]k_(?:live|test)_[A-Za-z0-9]{16,}",
        r"|whsec_[A-Za-z0-9+/=]{20,}",
        r"|hf_[A-Za-z0-9]{30,}",
        r"|AGE-SECRET-KEY-1[A-Za-z0-9]{40,}",
        r"|dop_v1_[A-Fa-f0-9]{40,}",
        r"|shp(?:at|ca|pa|ss)_[A-Fa-f0-9]{32,}",
        r"|sq0csp-[A-Za-z0-9_\-]{20,}",
        r"|AKIA[0-9A-Z]{16}",
        r"|AIza[0-9A-Za-z_\-]{35}",
        r"|glpat-[A-Za-z0-9_\-]{20,}",
        r"|npm_[A-Za-z0-9]{36}",
        // A Telegram bot token (`123456789:AA…`), an xAI API key and a MausBot session.
        r"|[0-9]{6,12}:AA[A-Za-z0-9_\-]{30,}",
        r"|xai-[A-Za-z0-9]{20,}",
        r"|omb_sess_[A-Za-z0-9_\-]{20,}",
        r"|eyJ[A-Za-z0-9_\-]*\.[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]*)",
    ))
    .unwrap()
});

static BEARER: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\b(bearer|token|basic)(\s+)[A-Za-z0-9._~+/\-]{16,}=*").unwrap()
});

/// `API_KEY=…`, `"password": "…"`, `client_secret: …`: the name stays, the value goes. A value
/// in quotes is all of what's between them, spaces included (`password="my secret phrase"`).
static ASSIGNED: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r#"(?i)\b([A-Za-z0-9_\-]*(?:api[_\-]?key|secret|token|passw(?:or)?d|access[_\-]?key|private[_\-]?key)[A-Za-z0-9_\-]*)("?\s*[:=]\s*)(?:"(?P<dq>[^"\r\n]{8,})"|'(?P<sq>[^'\r\n]{8,})'|(?P<open>["']?)(?P<bare>[^\s"'`,;]{8,}))"#,
    )
    .unwrap()
});

/// `https://user:password@host`.
static URL_CREDENTIALS: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\b([a-z][a-z0-9+.\-]*://)[^\s/:@]+:[^\s/@]+@").unwrap());

const REDACTED: &str = "[redacted]";

/// `text` without what looks like a private key, an API key or token, or a password.
pub fn redact_secrets(text: &str) -> String {
    let text = redact_private_keys(text);
    let text = URL_CREDENTIALS.replace_all(&text, "${1}[redacted]@");
    let text = TOKEN.replace_all(&text, REDACTED);
    let text = BEARER.replace_all(&text, "${1}${2}[redacted]");
    let text = ASSIGNED.replace_all(&text, |c: &regex::Captures| {
        let (quote, value) = match (c.name("dq"), c.name("sq")) {
            (Some(v), _) => ("\"", v.as_str()),
            (_, Some(v)) => ("'", v.as_str()),
            _ => ("", &c["bare"]),
        };
        // A word ("token: the next one") isn't a secret: a value with a digit, or a long one, is,
        // and so is a phrase someone put in quotes as one.
        let secret = value != REDACTED
            && (value.chars().any(|ch| ch.is_ascii_digit())
                || value.chars().count() >= 16
                || (!quote.is_empty() && value.contains(char::is_whitespace)));
        if !secret {
            return c[0].to_string();
        }
        match quote {
            "" => format!("{}{}{}{REDACTED}", &c[1], &c[2], &c["open"]),
            _ => format!("{}{}{quote}{REDACTED}{quote}", &c[1], &c[2]),
        }
    });
    text.into_owned()
}

/// The Mac's data volume as the system itself sees it: everything under it is under `/` too.
const DATA_VOLUME: &str = "/System/Volumes/Data/";

/// Where a file's name goes on past a character a path usually ends at (`,;:()[]`), so the rest
/// of the name goes with the path instead of being left behind it: brackets closed and followed
/// by more of a name (`taxes (2024).pdf`, `Photos [old]/a.jpg`), or one of `,;:` with the name
/// going straight on (`a,b.txt`). Prose after a path is none of these: `x (os error 2)`,
/// `x: not found`, `x, y`, and neither are a line and column (`x.rs:12:5`) or a second path
/// (`/usr/bin:/bin`).
const NAME_GOES_ON: &str = r#"(?:[(\[][^()\[\]\r\n\t/\\<>"'`|*]*[)\]](?:[/\\\w]|\.[A-Za-z0-9])|[,;][^\s/\\~()\[\]<>"'`,;:*|]|:[^\s/\\~\d()\[\]<>"'`,;:*|])"#;

/// Where the system's own files are: they name nothing of the user's.
const SYSTEM: &[&str] = &[
    "/usr/",
    "/bin/",
    "/sbin/",
    "/opt/homebrew/",
    "/System/",
    "/Library/",
    "/Applications/",
    "/rustc/",
    "/dev/",
];

/// Hosts Trek itself, or the providers its agents talk to, contact: a web address on one of them
/// keeps its scheme and host (so "the update check to github.com failed" stays readable) and
/// loses everything after it. Any other web address is somewhere the user went, which is theirs.
const KNOWN_HOSTS: &[&str] = &[
    "github.com",
    "api.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "registry.npmjs.org",
    "formulae.brew.sh",
    "cdn.agentclientprotocol.com",
    "downloads.claude.ai",
    "nodejs.org",
    "huggingface.co",
    "us.i.posthog.com",
    "ntfy.sh",
    "trekdesktop.com",
    "api.anthropic.com",
    "api.openai.com",
    "generativelanguage.googleapis.com",
    "openrouter.ai",
    "api.deepseek.com",
    "api.x.ai",
    "api.mistral.ai",
    "api.groq.com",
    // This computer's own servers (a model server, a dev server): no name of anyone's.
    "localhost",
    "127.0.0.1",
];

/// A web address cut down to `[url]`, or to `https://host` when the host is a known one. What
/// ends a sentence after it (`.`, `,`, `:`) stays after it.
fn web_address(scheme: &str, rest: &str) -> String {
    let mut body = rest.trim_end_matches(['.', ',', ';', ':', '!', '?']);
    // Keep a log's closing wrapper, but consume balanced parentheses/brackets in the URL.
    while let Some(close) = body.chars().last().filter(|c| matches!(c, ')' | ']')) {
        let open = if close == ')' { '(' } else { '[' };
        if body.matches(close).count() <= body.matches(open).count() {
            break;
        }
        body = &body[..body.len() - 1];
    }
    let tail = &rest[body.len()..];
    let authority = body.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let plain = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    // `user:pass@host` is never kept, even on a known host.
    if plain && !authority.contains('@') && KNOWN_HOSTS.contains(&host.as_str()) {
        format!("{}://{authority}{tail}", scheme.to_ascii_lowercase())
    } else {
        format!("[url]{tail}")
    }
}

fn unix_path(path: &str, home: Option<&str>) -> String {
    if SYSTEM.iter().any(|s| path.starts_with(s)) {
        return path.to_string();
    }
    match home {
        Some(h) if path == h => "~".into(),
        Some(h) if path.starts_with(&format!("{h}/")) => "~/[path]".into(),
        _ => "[path]".into(),
    }
}

fn windows_path(path: &str, home: Option<&str>) -> String {
    let lower = path.to_ascii_lowercase();
    if lower.starts_with(r"c:\windows\") {
        return path.to_string();
    }
    match home.map(str::to_ascii_lowercase) {
        Some(h) if lower == h => "~".into(),
        Some(h) if lower.starts_with(&format!("{h}\\")) => r"~\[path]".into(),
        _ => "[path]".into(),
    }
}

/// The permissive path patterns allow spaces inside a filename. Split only the unambiguous
/// prose or a second absolute path that a diagnostic appends after the first one, so neither is
/// swallowed by the first replacement.
fn separate_path_tail(path: &str) -> (&str, &str) {
    for separator in [" and /", " or /"] {
        if let Some(at) = path.find(separator) {
            return (&path[..at], &path[at..]);
        }
    }
    for suffix in [
        " failed",
        " not found",
        " locked",
        " denied",
        " refused",
        " crashed",
    ] {
        if let Some(at) = path.find(suffix) {
            return (&path[..at], &path[at..]);
        }
    }
    (path, "")
}

/// A name long enough to take out wherever it is, as a word.
fn usable_name(name: &str) -> bool {
    name.chars().count() >= 3 && name.chars().any(char::is_alphabetic)
}

/// Logins that name no one (CI's, a shared account's), and are words in too many lines.
const GENERIC_LOGINS: &[&str] = &[
    "root",
    "admin",
    "administrator",
    "user",
    "users",
    "guest",
    "test",
    "runner",
    "runneradmin",
    "default",
    "public",
    "shared",
    "home",
    "build",
    "dev",
    "ubuntu",
    "vagrant",
];

/// A device's name when it's only its model's.
pub(crate) const GENERIC_DEVICES: &[&str] = &[
    "iPhone",
    "iPad",
    "iPod",
    "Mac",
    "iMac",
    "MacBook",
    "MacBook Air",
    "MacBook Pro",
    "Mac mini",
    "Mac Studio",
    "Mac Pro",
    "Android",
    "Pixel",
    "Phone",
    "Computer",
    "Desktop",
    "Laptop",
    "Windows",
    "Linux",
    "Web",
    "Browser",
    "Chrome",
    "Safari",
    "Firefox",
    "Trek",
    "localhost",
];

/// `text` with each `needle` (ASCII letters in any case: Windows' paths) as `with`.
pub fn replace_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    replace_where(text, needle, with, |_, _| true)
}

/// `text` with `name` (ASCII letters in any case) as `with` where it isn't part of a longer word.
pub fn replace_word(text: &str, name: &str, with: &str) -> String {
    replace_where(text, name, with, |before, after| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        !word(before) && !word(after)
    })
}

fn replace_where(
    text: &str,
    needle: &str,
    with: &str,
    keep: impl Fn(Option<char>, Option<char>) -> bool,
) -> String {
    if needle.is_empty() || text.len() < needle.len() {
        return text.to_string();
    }
    let lower = text.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(&lower_needle) {
        let start = at + found;
        let end = start + needle.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        out.push_str(&text[at..start]);
        if keep(before, after) {
            out.push_str(with);
        } else {
            out.push_str(&text[start..end]);
        }
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// `text` with each IP address written as the kind it is: `[lan ip]` (a private or link-local
/// one), `[tailnet ip]` (Tailscale's), or `[ip]` (any other, which can say where someone is).
/// This computer's own (`127.0.0.1`, `::1`, `0.0.0.0`) stays, as a known host does. A port after
/// an IPv4 address stays (`[lan ip]:7000`); what only looks like one (a version, a time, a Rust
/// path, a MAC address) doesn't parse as an address and stays as it is.
pub fn ip_addresses(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for m in IP_CANDIDATE.find_iter(text) {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if word(text[..m.start()].chars().next_back()) || word(text[m.end()..].chars().next()) {
            continue;
        }
        let Some((len, kind)) = ip_in(m.as_str()) else {
            continue;
        };
        out.push_str(&text[at..m.start()]);
        out.push_str(kind);
        at = m.start() + len;
    }
    out.push_str(&text[at..]);
    out
}

/// The address a candidate starts with (how long it is, and what it's written as), if it's one
/// to take out.
fn ip_in(candidate: &str) -> Option<(usize, &'static str)> {
    let mut tries = vec![candidate];
    // What ends a sentence after it.
    let trimmed = candidate.trim_end_matches(['.', ':']);
    if trimmed.len() < candidate.len() {
        tries.push(trimmed);
    }
    // An IPv4 address and its port.
    if let Some((host, port)) = trimmed.rsplit_once(':')
        && !port.is_empty()
        && port.chars().all(|c| c.is_ascii_digit())
    {
        tries.push(host);
    }
    for t in tries {
        let ip = match t.parse::<std::net::IpAddr>() {
            // A colon after an IPv6 address is part of it: only an IPv4 one has a port this way.
            Ok(std::net::IpAddr::V6(_)) if t.len() < trimmed.len() => continue,
            // `abc::def` is a path, not an address: a real one has a digit in it.
            Ok(std::net::IpAddr::V6(_)) if !t.chars().any(|c| c.is_ascii_digit()) => continue,
            Ok(ip) => ip,
            Err(_) => continue,
        };
        return ip_kind(ip).map(|kind| (t.len(), kind));
    }
    None
}

fn ip_kind(ip: std::net::IpAddr) -> Option<&'static str> {
    use std::net::IpAddr;
    let v4 = |ip: std::net::Ipv4Addr| {
        let [a, b, ..] = ip.octets();
        if ip.is_loopback() || ip.is_unspecified() {
            None
        } else if a == 100 && (64..128).contains(&b) {
            Some("[tailnet ip]")
        } else if ip.is_private() || ip.is_link_local() {
            Some("[lan ip]")
        } else {
            Some("[ip]")
        }
    };
    match ip {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return v4(mapped);
            }
            let s = ip.segments();
            if ip.is_loopback() || ip.is_unspecified() {
                None
            } else if s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0 {
                Some("[tailnet ip]")
            } else if s[0] & 0xffc0 == 0xfe80 || s[0] & 0xfe00 == 0xfc00 {
                Some("[lan ip]")
            } else {
                Some("[ip]")
            }
        }
    }
}

/// A run of what an IP address is made of, with a `.` or `:` in it: `ip_in` says if it is one.
static IP_CANDIDATE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"[0-9A-Fa-f]*[.:][0-9A-Fa-f.:]*").unwrap());

/// A web address: a scheme, `://`, and up to a space, a quote or a bracket (a log line's own
/// `({url})`). It takes in `file://` addresses too, which hold paths.
static URL: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r#"([A-Za-z][A-Za-z0-9+.\-]*)://([^\s"'`<>]+)"#).unwrap());

/// A file URL, which can contain unescaped spaces.
static FILE_URL: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r#"(?i)file://[^\r\n\t"'`<>\[\]()]+"#).unwrap());

/// A crash's message without the text a panic quotes: Rust's own messages quote what they were
/// working on between backticks (``byte index 9 is not a char boundary; … of `<the text>` ``, up to
/// 256 characters of it), which may be what the user wrote or a file of theirs. What a report
/// needs is where and why, so a quoted span with a space in it or longer than a name is written
/// `[text]`; a name (`Option::unwrap()`, `None`) stays.
pub fn without_quoted_text(message: &str) -> String {
    QUOTED
        .replace_all(message, |c: &regex::Captures| {
            let inner = &c[1];
            if inner.chars().count() > 48 || inner.chars().any(char::is_whitespace) {
                "`[text]`".to_string()
            } else {
                c[0].to_string()
            }
        })
        .into_owned()
}

static QUOTED: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"`([^`]*)`").unwrap());

static EMAIL: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"[\p{L}\p{M}\p{N}._%+\-]+@[\p{L}\p{M}\p{N}\-]+(?:\.[\p{L}\p{M}\p{N}\-]+)*")
        .unwrap()
});

/// A crate in cargo's registry: everything up to the crate's own folder goes.
static REGISTRY: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"(?:[A-Za-z]:)?[^\s:()\[\]<>]*[/\\]\.cargo[/\\]registry[/\\]src[/\\][^/\\\s]+[/\\]",
    )
    .unwrap()
});

/// An absolute path of two or more parts, where a path can start (as `share::render` has it).
static UNIX_PATH: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(&format!(
        r#"(^|[\s(\[<"'`=:,*])(/[^\r\n\t/()\[\]<>"'`,;:*|]+(?:/[^\r\n\t/()\[\]<>"'`,;:*|]*)+(?:{NAME_GOES_ON}[^\r\n\t()\[\]<>"'`,;:*|]*)*)"#,
    ))
    .unwrap()
});

static WINDOWS_PATH: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(&format!(
        r#"(^|[\s(\[<"'`=,*])([A-Za-z]:\\[^\r\n\t\\()\[\]<>"'`,;*|]+(?:\\[^\r\n\t\\()\[\]<>"'`,;*|]*)+(?:{NAME_GOES_ON}[^\r\n\t()\[\]<>"'`,;*|]*)*)"#,
    ))
    .unwrap()
});

/// A path already written from the home folder (`~/code/app`).
static HOME_PATH: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(&format!(
        r#"(^|[\s(\[<"'`=:,*])~([/\\])[^\r\n\t()\[\]<>"'`,;*|]+(?:{NAME_GOES_ON}[^\r\n\t()\[\]<>"'`,;*|]*)*"#,
    ))
    .unwrap()
});

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the app's shape matcher: takes out `sk-…` words.
    fn shapes(text: &str) -> String {
        text.split(' ')
            .map(|w| {
                if w.starts_with("sk-") {
                    "[redacted]"
                } else {
                    w
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn scrubber() -> Scrubber {
        Scrubber::new(
            Some("/Users/me".into()),
            vec![
                ("/Users/me/Library/Logs/Trek".into(), "[Trek logs]"),
                (
                    "/Users/me/Library/Application Support/dev.trek.Trek".into(),
                    "[Trek data]",
                ),
            ],
            &[
                "/Users/me/code/acme-secret".into(),
                "/Volumes/work/My Client/".into(),
            ],
            vec![("GITHUB_TOKEN".into(), "hunter2-value".into())],
            shapes,
        )
    }

    #[test]
    fn paths_say_where_without_naming_the_users_files() {
        let s = scrubber();
        // A project's folder never shows, nor what's in it.
        assert_eq!(
            s.scrub("open /Users/me/code/acme-secret/src/plan.rs: not found"),
            "open [path]: not found"
        );
        // Spaces and all; and no file's name anywhere else either.
        assert_eq!(
            s.scrub(
                "read /Volumes/work/My Client/notes.md, /Users/me/Desktop/taxes.pdf and /tmp/x/y"
            ),
            "read [path], ~/[path] and [path]"
        );
        assert_eq!(s.scrub("cwd ~/code/app/src"), "cwd ~/[path]");
        assert_eq!(s.scrub("HOME=/Users/me"), "HOME=~");
        // Trek's own folders, spaces and all, and the system's, stay readable.
        assert_eq!(
            s.scrub(
                "database: /Users/me/Library/Application Support/dev.trek.Trek/trek.sqlite locked"
            ),
            "database: [Trek data]/trek.sqlite locked"
        );
        assert_eq!(
            s.scrub("ran /opt/homebrew/bin/codex and /usr/bin/git"),
            "ran /opt/homebrew/bin/codex and /usr/bin/git"
        );
        // A crate's sources are named from the crate, on whichever machine built them.
        assert_eq!(
            s.scrub("at /Users/runner/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.7/src/window.rs:12"),
            "at gpui-pre-0.3.7/src/window.rs:12"
        );
        // Trek's own source paths are relative, and say nothing of the user.
        assert_eq!(
            s.scrub("panicked at crates/trek-app/src/root.rs:120:5"),
            "panicked at crates/trek-app/src/root.rs:120:5"
        );
    }

    #[test]
    fn web_addresses_keep_at_most_a_known_host() {
        let s = scrubber();
        // Where the user went is theirs: the whole address goes, path, query and all.
        assert_eq!(
            s.scrub("browser: https://bank.example/accounts/4417?tab=cards failed: NSURLErrorDomain -1003"),
            "browser: [url] failed: NSURLErrorDomain -1003"
        );
        assert_eq!(
            s.scrub("the page's process ended (https://intranet.acme-secret.com/wiki/Plan#top)"),
            "the page's process ended ([url])"
        );
        // A sentence going on after one is kept.
        assert_eq!(s.scrub("see https://example.org/a/b."), "see [url].");
        assert_eq!(
            s.scrub("went to http://192.168.1.20:8080/admin, then"),
            "went to [url], then"
        );
        assert_eq!(
            s.scrub("at /Users/me/private/file.rs https://private.example/path"),
            "at ~/[path] [url]"
        );
        // A file address holds a path, and goes whole.
        assert_eq!(s.scrub("open file:///Users/me/taxes.pdf"), "open [url]");
        // Trek's own hosts and the providers' APIs keep the host, never the path or query.
        assert_eq!(
            s.scrub("update check: https://github.com/dokyit/Trek/releases/latest/download/stable.json: 503"),
            "update check: https://github.com: 503"
        );
        assert_eq!(
            s.scrub("POST https://api.anthropic.com/v1/messages?beta=1 -> 401"),
            "POST https://api.anthropic.com -> 401"
        );
        assert_eq!(
            s.scrub("model server http://localhost:11434/api/tags refused"),
            "model server http://localhost:11434 refused"
        );
        // A look-alike host is not a known one, and neither is one with a login in front.
        assert_eq!(s.scrub("https://github.com.evil.example/x"), "[url]");
        assert_eq!(s.scrub("https://me:pw@github.com/x"), "[url]");
        assert_eq!(s.scrub("ws://localhost:3000/socket"), "[url]");
    }

    #[test]
    fn windows_paths_too() {
        let s = Scrubber::new(
            Some(r"C:\Users\me".into()),
            vec![],
            &[r"D:\work\client".into()],
            vec![],
            shapes,
        );
        assert_eq!(
            s.scrub(r"open C:\Users\me\code\app\x.rs failed"),
            r"open ~\[path] failed"
        );
        assert_eq!(
            s.scrub(r"open D:\work\client\x.rs failed"),
            r"open [path] failed"
        );
        assert_eq!(s.scrub(r"open E:\other\x.rs failed"), r"open [path] failed");
        assert_eq!(
            s.scrub(r"C:\Windows\System32\cmd.exe"),
            r"C:\Windows\System32\cmd.exe"
        );
    }

    /// A panic that quotes the user's text says where and why, not what the text was.
    #[test]
    fn a_crash_says_why_without_the_text_it_quoted() {
        // What `&s[..n]` says when `n` falls inside a character.
        let message = "byte index 9 is not a char boundary; it is inside 'é' (bytes 8..10) of `Dear Sam, the merger closes Friday`";
        assert_eq!(
            without_quoted_text(message),
            "byte index 9 is not a char boundary; it is inside 'é' (bytes 8..10) of `[text]`"
        );
        let long = format!("index out of bounds of `{}`[...]", "x".repeat(200));
        assert_eq!(
            without_quoted_text(&long),
            "index out of bounds of `[text]`[...]"
        );
        let named = "called `Option::unwrap()` on a `None` value";
        assert_eq!(without_quoted_text(named), named);
    }

    #[test]
    fn secrets_and_emails_never_leave() {
        let s = scrubber();
        let line = s.scrub(
            "token hunter2-value from me@example.com, key sk-abc123 and ann.lee+x@mail.co.uk",
        );
        assert_eq!(
            line,
            "token [GITHUB_TOKEN hidden] from [email], key [redacted] and [email]"
        );
        // Lines stay lines.
        assert_eq!(
            s.lines(&["a\nb hunter2-value".into()]),
            ["a b [GITHUB_TOKEN hidden]"]
        );
    }

    #[test]
    fn paths_with_spaces_and_project_prefixes_are_removed_completely() {
        let s = Scrubber::new(
            Some("/Users/me".into()),
            vec![],
            &[
                "/Users/me/code/app".into(),
                "/Volumes/work/My Client".into(),
            ],
            vec![],
            str::to_owned,
        );
        for (input, expected) in [
            (
                "open /Users/me/Library/Application Support/Slack/Cookies",
                "open ~/[path]",
            ),
            ("file:///Users/me/My File.pdf", "[url]"),
            (r"C:\Users\me\My Documents\x", "[path]"),
            ("/Users/me/code/app2/secret.txt", "~/[path]"),
            ("/Volumes/work/My Client/my docs/x.pdf", "[path]"),
            ("'/Users/me/code/app'", "'[path]'"),
            ("/Users/me/code/app end", "[path] end"),
            ("/Users/me/code/app", "[path]"),
            (
                "/usr/bin/git /Users/me/My File.pdf",
                "/usr/bin/git ~/[path]",
            ),
        ] {
            assert_eq!(s.scrub(input), expected, "{input}");
        }
        // This checks the project matcher itself, rather than letting the generic path
        // scrubber hide an incorrect prefix match.
        assert!(
            !s.projects
                .iter()
                .any(|p| p.is_match("/Users/me/code/app2/secret.txt"))
        );
    }

    #[test]
    fn urls_and_international_or_local_emails_are_removed_completely() {
        let s = scrubber();
        for url in [
            "http://[::1]:8080/private?token=secret",
            "https://example.com/a(b)c?private=yes",
            "https://example.com/a[b]c?private=yes",
        ] {
            assert_eq!(s.scrub(url), "[url]", "{url}");
        }
        assert_eq!(
            s.scrub("https://github.com/a(b)c?q=secret"),
            "https://github.com"
        );
        assert_eq!(
            s.scrub("élise@例え.テスト user@localhost"),
            "[email] [email]"
        );
    }

    #[test]
    fn multiline_private_keys_are_removed_before_lines_are_separated() {
        let s = scrubber();
        for kind in [
            "PRIVATE KEY",
            "RSA PRIVATE KEY",
            "EC PRIVATE KEY",
            "OPENSSH PRIVATE KEY",
        ] {
            let lines = vec![
                format!("WARN -----BEGIN {kind}-----"),
                "sensitiveBase64Body123456".into(),
                format!("-----END {kind}-----"),
                "after".into(),
            ];
            let output = s.lines(&lines).join("\n");
            assert!(!output.contains("sensitiveBase64"));
            assert!(output.contains("[redacted private key]") && output.ends_with("after"));
        }
    }

    /// The Mac's data volume by its other name is the same folders, not the system's.
    #[test]
    fn the_data_volumes_other_name_hides_nothing() {
        let s = scrubber();
        assert_eq!(
            s.scrub("open /System/Volumes/Data/Users/me/Desktop/taxes.pdf failed"),
            "open ~/[path] failed"
        );
        assert_eq!(
            s.scrub("open /System/Volumes/Data/Users/me/code/acme-secret/plan.rs failed"),
            "open [path] failed"
        );
        assert_eq!(
            s.scrub("open /System/Volumes/Data/Users/ann/notes.md"),
            "open [path]"
        );
        // The system's own stay.
        assert_eq!(
            s.scrub("load /System/Library/Frameworks/AppKit.framework/AppKit"),
            "load /System/Library/Frameworks/AppKit.framework/AppKit"
        );
    }

    #[test]
    fn a_keys_short_last_line_and_pgp_blocks_go_too() {
        // The BEGIN line fell outside what was read: the body's last line is short.
        let tail = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nc2hvcnQ=\n-----END PRIVATE KEY-----\nafter";
        assert_eq!(redact_private_keys(tail), "[redacted private key]\nafter");
        let inside = "INFO read the file\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nAb==\n-----END RSA PRIVATE KEY-----";
        assert_eq!(
            redact_private_keys(inside),
            "INFO read the file\n[redacted private key]"
        );
        let pgp = "x\n-----BEGIN PGP PRIVATE KEY BLOCK-----\nVersion: 1\n\nlQOYBGabcdefSecretBody\n=AbCd\n-----END PGP PRIVATE KEY BLOCK-----\ny";
        assert_eq!(redact_private_keys(pgp), "x\n[redacted private key]\ny");
        let pgp_tail = "lQOYBGabcdefSecretBody\n=AbCd\n-----END PGP PRIVATE KEY BLOCK-----";
        assert_eq!(redact_private_keys(pgp_tail), "[redacted private key]");
        // A public key isn't one, nor is talk of them.
        for plain in [
            "-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8A\n-----END PUBLIC KEY-----",
            "the PRIVATE KEY was not found\nnext line",
        ] {
            assert_eq!(redact_private_keys(plain), plain);
        }
    }

    /// A text read by its line numbers keeps them, and a key with one edge missing takes only what
    /// reads like a key along.
    #[test]
    fn a_keys_lines_are_hidden_where_they_are() {
        let edge = |what: &str| format!("-----{what} RSA {} KEY-----", "PRIVATE");
        let (begin, end) = (edge("BEGIN"), edge("END"));
        let body = format!("{}\n{}", "MIIEvQ".repeat(10), "c2hvcnQ=");
        let hidden = "[redacted private key]";
        for (text, shown) in [
            (
                format!("one\n{begin}\n{body}\n{end}\nsix"),
                format!("one\n{hidden}\n\n\n\nsix"),
            ),
            (
                format!("its words\n{body}\n{end}\nfive"),
                format!("its words\n{hidden}\n\n\nfive"),
            ),
            (
                format!("one\n{begin}\nDEK-Info: AES\n\n{body}\nand the rest stays\nhere"),
                format!("one\n{hidden}\n\n\n\n\nand the rest stays\nhere"),
            ),
            (
                format!("it looks for {begin}\nin each file, and stops.\n"),
                format!("it looks for {hidden}\nin each file, and stops.\n"),
            ),
            (
                format!("key = \"{begin}\\nMIIEvQ\\n\nnext line here"),
                format!("key = \"{hidden}\nnext line here"),
            ),
        ] {
            let out = redact_lines(&text);
            assert_eq!(out, shown);
            assert_eq!(out.lines().count(), text.lines().count());
        }
        // As tools print them, the other edge not among the lines.
        for (first, other, after) in [
            ("key.pem:1:", "key.pem-2-", ""),
            ("-", "-", ""),
            ("    \"", "    \"", "\","),
            ("", "", "$"),
            ("", "", "^M$"),
            ("   12\t", "   13\t", ""),
        ] {
            let lines: String = (body.lines())
                .map(|l| format!("{other}{l}{after}\n"))
                .collect();
            let blank = format!("{other}{after}\n");
            for text in [
                format!("{first}{begin}{after}\n{blank}{lines}the words after it\n"),
                format!("the words before it\n{lines}{first}{end}{after}\n"),
            ] {
                let out = redact_lines(&text);
                assert!(out.contains(" it\n") && out.contains(hidden), "{out}");
                assert!(!out.contains("MIIEvQ") && !out.contains("c2hvcnQ"), "{out}");
                assert_eq!(out.lines().count(), text.lines().count());
            }
        }
        // Many a BEGIN and no END: each is taken out without reading all the rest again.
        let begins = format!("{begin}\nand no key\n").repeat(20_000);
        let before = std::time::Instant::now();
        let out = redact_lines(&begins);
        assert_eq!(out, format!("{hidden}\nand no key\n").repeat(20_000));
        assert!(before.elapsed().as_secs() < 10, "{:?}", before.elapsed());
        let token = format!("ghp_{}", "a1B2".repeat(9));
        assert_eq!(
            redact_lines(&format!("a\nb {token}\nc")),
            "a\nb [redacted]\nc"
        );
    }

    #[test]
    fn more_providers_tokens_go_by_their_shape() {
        // Made-up tokens, each written in two pieces: whole, they look real enough that GitHub's
        // push protection refuses the commit.
        for token in [
            concat!("sk_", "live_4eC39HqLyjWDarjtT1zdp7dc"),
            concat!("rk_", "live_4eC39HqLyjWDarjtT1zdp7dc"),
            concat!("sk_", "test_4eC39HqLyjWDarjtT1zdp7dc"),
            concat!("whsec_", "MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw"),
            concat!("hf_", "abcdefghijklmnopqrstuvwxyzABCDEFGH"),
            concat!("xapp-", "1-A0123456789-0123456789012-abcdef0123456789"),
            concat!(
                "AGE-SECRET-KEY-",
                "1QQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQ"
            ),
            concat!(
                "dop_",
                "v1_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            ),
            concat!("shpat_", "0123456789abcdef0123456789abcdef"),
            concat!("sq0csp-", "0123456789abcdefghijABCDEFGHIJ_-0123456789a"),
        ] {
            assert_eq!(
                redact_secrets(&format!("sent {token} to the server")),
                "sent [redacted] to the server",
                "{token}"
            );
        }
        // Words that only start alike stay.
        for prose in [
            "the hf_hub download and sk_live_mode flag",
            "risk_test_cases and whsec_ are names",
            "an xapp-like prefix, dop_v1_ and shpat_ alone",
        ] {
            assert_eq!(redact_secrets(prose), prose);
        }
    }

    #[test]
    fn a_quoted_secret_goes_whole_spaces_and_all() {
        for (input, expected) in [
            (
                r#"password="my secret phrase" next"#,
                r#"password="[redacted]" next"#,
            ),
            (
                "login with password = 'correct horse' failed",
                "login with password = '[redacted]' failed",
            ),
            (
                r#"{"client_secret": "two words", "id": 4}"#,
                r#"{"client_secret": "[redacted]", "id": 4}"#,
            ),
            (r#"API_KEY="abc12345""#, r#"API_KEY="[redacted]""#),
            ("API_KEY=abc12345 rest", "API_KEY=[redacted] rest"),
        ] {
            assert_eq!(redact_secrets(input), expected, "{input}");
        }
        // Ordinary prose and short words in quotes stay as they are.
        for prose in [
            "the token: provided by you",
            "password: \"none\"",
            "the secret is that it rains, and the password is long gone",
            r#"token = "missing""#,
            "No password was given; the token expired",
        ] {
            assert_eq!(redact_secrets(prose), prose);
        }
    }

    /// An IP address says what kind it was and no more; what only looks like one stays.
    #[test]
    fn ip_addresses_say_only_their_kind() {
        let s = scrubber();
        for (input, expected) in [
            (
                "client connected peer=192.168.1.186:52344",
                "client connected peer=[lan ip]:52344",
            ),
            ("phone at 10.0.0.7.", "phone at [lan ip]."),
            ("via 100.101.102.103:7000", "via [tailnet ip]:7000"),
            (
                "routes [fd7a:115c:a1e0::1a2b]:7000",
                "routes [[tailnet ip]]:7000",
            ),
            ("from 2600:4040:a1b2:3c00::5 failed", "from [ip] failed"),
            ("link fe80::1c2d:3e4f%en0", "link [lan ip]%en0"),
            ("dns 8.8.8.8, then 1.1.1.1", "dns [ip], then [ip]"),
            ("mapped ::ffff:192.168.0.2", "mapped [lan ip]"),
            ("self-assigned 169.254.10.20", "self-assigned [lan ip]"),
        ] {
            assert_eq!(s.scrub(input), expected, "{input}");
        }
        for kept in [
            "listening on 127.0.0.1:7000 and [::1]:7000 and 0.0.0.0:7000",
            "bound to [::]:7000",
            "at 00:49:39.123 the version 0.4.81 of Chrome 120.0.6099.109 started",
            "Vec::new and trek_app::workspace and Option::unwrap and std::io",
            "abc::def is a path, cafe::bad too",
            "mac aa:bb:cc:dd:ee:ff, time 12:34:56, v1.2.3.4, 1.2.3.4.5",
            "~/[path]:12:5 in [Trek data]",
        ] {
            assert_eq!(s.scrub(kept), kept);
        }
    }

    /// The login's name, and the user's devices', go wherever they are, as words.
    #[test]
    fn the_users_names_go_but_a_models_stays() {
        let s = Scrubber::new(
            Some("/Users/jordan".into()),
            vec![],
            &[],
            vec![],
            str::to_owned,
        )
        .with_names([
            "Alex\u{2019}s iPhone".to_string(),
            "W-Desk".to_string(),
            "iPhone".to_string(),
            "MacBook Air".to_string(),
            "Al".to_string(),
            "192.168.1.5".to_string(),
        ]);
        assert_eq!(
            s.scrub(
                "paired Alex\u{2019}s iPhone; Alex's MacBook Air is W-desk, jordan and Jordansen"
            ),
            "paired [name]; [name]'s MacBook Air is [name], [user] and Jordansen"
        );
        assert_eq!(
            s.scrub("an iPhone, a MacBook Air and Al at 192.168.1.5"),
            "an iPhone, a MacBook Air and Al at [lan ip]"
        );
        // A login that names no one, or too short a one, stays.
        for home in ["/home/runner", "/Users/me", "C:\\Users\\admin"] {
            let s = Scrubber::new(Some(home.into()), vec![], &[], vec![], str::to_owned);
            assert_eq!(s.scrub("runner me admin"), "runner me admin");
        }
        let s = Scrubber::new(
            Some("C:\\Users\\Jordan".into()),
            vec![],
            &[],
            vec![],
            str::to_owned,
        );
        assert_eq!(s.scrub("signed in as JORDAN"), "signed in as [user]");
    }

    /// A file's name with brackets, a comma or a colon in it goes with its path, whole.
    #[test]
    fn a_name_with_punctuation_in_it_leaves_no_piece_behind() {
        let s = Scrubber::new(
            Some("/Users/me".into()),
            vec![],
            &["/Users/me/code/app".into()],
            vec![],
            str::to_owned,
        );
        for (input, expected) in [
            ("open /Users/me/taxes (2024).pdf", "open ~/[path]"),
            (
                "open /Users/me/taxes (2024).pdf failed",
                "open ~/[path] failed",
            ),
            ("open /Users/me/Photos (old)/cat.jpg", "open ~/[path]"),
            ("open /Users/me/docs/report[final].docx", "open ~/[path]"),
            ("open /Users/me/docs/a,b.txt", "open ~/[path]"),
            ("open /Users/me/docs/notes;draft.md", "open ~/[path]"),
            ("open /Users/me/docs/talk:slides.key", "open ~/[path]"),
            ("open /tmp/x/budget (final).xlsx", "open [path]"),
            ("open /Users/me/code/app/plan (v2).md", "open [path]"),
            (
                "open /Users/me/code/app/a,b.rs failed",
                "open [path] failed",
            ),
            ("cwd ~/docs/taxes (2024).pdf", "cwd ~/[path]"),
            (r"open C:\Users\me\taxes (2024).pdf", "open [path]"),
        ] {
            assert_eq!(s.scrub(input), expected, "{input}");
        }
        // What follows a path in prose is still there.
        for (input, expected) in [
            (
                "open /Users/me/x.txt (os error 2)",
                "open ~/[path] (os error 2)",
            ),
            (
                "open /Users/me/x.txt (No such file or directory).",
                "open ~/[path] (No such file or directory).",
            ),
            (
                "open /Users/me/x.txt: not found",
                "open ~/[path]: not found",
            ),
            ("at /Users/me/src/main.rs:12:5", "at ~/[path]:12:5"),
            ("read /tmp/a/b, then /tmp/c/d", "read [path], then [path]"),
            (
                "PATH=/usr/bin:/bin:/Users/me/bin",
                "PATH=/usr/bin:/bin:~/[path]",
            ),
            (
                "see [the file](/Users/me/a/b.md) and go on",
                "see [the file](~/[path]) and go on",
            ),
            ("(/Users/me/a/b.md), next", "(~/[path]), next"),
        ] {
            assert_eq!(s.scrub(input), expected, "{input}");
        }
    }
}
