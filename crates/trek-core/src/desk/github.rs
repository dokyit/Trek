//! The owner's GitHub profile: the README in the repository that has their own name
//! (`<login>/<login>`), read, and changed by a pull request they merge themselves. Trek asks
//! GitHub, with the owner's own `gh`; the agent never has a token, and nothing it says names a
//! repository, a file or a branch.
//!
//! What's written is what the card showed: the text is kept from before the card, and after the
//! yes everything it was worked out from is read again and has to be the same ([`open`]).

use crate::approval_text::shown;
use base64::Engine as _;
use serde_json::{Value, json};
use trek_i18n::{Said, said};

/// The longest README, old or new.
pub const LONGEST: usize = 60_000;
/// The most a card shows. A change that needs more isn't asked about.
pub const CARD: usize = 6000;

/// How long one request may take.
const LONGEST_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// How GitHub is asked: a method, a path and a body. Trek's is `gh api`; a test's is made up.
pub type Ask<'a> = &'a dyn Fn(&str, &str, Option<&Value>) -> Result<Value, Failed>;

#[derive(Debug, Clone, PartialEq)]
pub enum Failed {
    /// There's nothing there (404).
    NotFound,
    /// Anything else, in GitHub's or `gh`'s words.
    Other(String),
}

impl Failed {
    fn words(self) -> String {
        match self {
            Failed::NotFound => "GitHub didn't find it.".into(),
            Failed::Other(why) => format!("GitHub didn't do it: {}", super::one_line(&why, 300)),
        }
    }
}

/// The profile as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub login: String,
    /// The branch people see.
    branch: String,
    /// What that branch is at.
    head: String,
    /// The README's path.
    path: String,
    /// Which text it has. `None`: there's no README yet.
    sha: Option<String>,
    pub text: String,
}

impl Profile {
    /// The one repository there is here.
    pub fn repository(&self) -> String {
        format!("{0}/{0}", self.login)
    }
}

/// What the owner is asked when there's no such repository.
const NONE: &str = "The owner has no GitHub profile repository yet. It's a public repository named exactly like their username, which they make on github.com. Ask them to.";
pub const CHANGED: &str = "The profile, or who is signed in to GitHub, changed while the owner was being asked, so nothing was done. Read it again, then ask again.";
const TOO_LONG: &str = "That change is too long for the owner's card to show whole, and they can't allow what they can't read, so nothing was done. Change less at once.";

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// The profile of whoever is signed in.
pub fn profile(ask: Ask) -> Result<Profile, String> {
    let login = text(&ask("GET", "user", None).map_err(Failed::words)?["login"]);
    let fits = (1..=39).contains(&login.len())
        && login.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !fits {
        return Err("GitHub didn't say who is signed in.".into());
    }
    let own = format!("repos/{login}/{login}");
    let repo = match ask("GET", &own, None) {
        Err(Failed::NotFound) => return Err(NONE.into()),
        r => r.map_err(Failed::words)?,
    };
    // One that was renamed or handed on answers as another repository.
    if !text(&repo["full_name"]).eq_ignore_ascii_case(&format!("{login}/{login}"))
        || repo["archived"] == json!(true)
    {
        return Err(NONE.into());
    }
    let branch = text(&repo["default_branch"]);
    if branch.is_empty()
        || !branch
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        || branch.contains("..")
    {
        return Err("Trek can't work with that repository's main branch.".into());
    }
    let at = match ask("GET", &format!("{own}/git/ref/heads/{branch}"), None) {
        Err(Failed::NotFound) => return Err("The profile repository is empty. Ask the owner to add a README to it on github.com first.".into()),
        r => r.map_err(Failed::words)?,
    };
    let head = text(&at["object"]["sha"]);
    if !is_sha(&head) {
        return Err("GitHub didn't say what's on the main branch.".into());
    }
    let mut out = Profile {
        login,
        branch,
        head,
        path: "README.md".into(),
        sha: None,
        text: String::new(),
    };
    let found = match ask("GET", &format!("{own}/readme"), None) {
        Err(Failed::NotFound) => return Ok(out),
        r => r.map_err(Failed::words)?,
    };
    let path = text(&found["path"]);
    if !matches!(
        path.to_ascii_lowercase().as_str(),
        "readme.md" | "readme.markdown"
    ) || found["type"] != json!("file")
    {
        return Err("The profile's README isn't a plain README.md at the top of the repository, so Trek leaves it alone.".into());
    }
    let sha = text(&found["sha"]);
    let encoded: String = text(&found["content"]).split_whitespace().collect();
    let words = (found["encoding"] == json!("base64") && is_sha(&sha))
        .then(|| {
            base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .ok()
        })
        .flatten()
        .and_then(|b| String::from_utf8(b).ok())
        .filter(|t| t.chars().count() <= LONGEST)
        .ok_or("Trek can't read the profile's README: it's too long, or not plain text.")?;
    (out.path, out.sha, out.text) = (path, Some(sha), words);
    Ok(out)
}

fn is_sha(s: &str) -> bool {
    (40..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// The profile as the bot reads it.
pub fn found(p: &Profile) -> String {
    match &p.sha {
        None => format!("{} has no README yet.", p.repository()),
        Some(_) => super::quoted(&format!("the README of {}", p.repository()), &p.text),
    }
}

/// A change worked out and ready for the card: exactly what's done after a yes.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    was: Profile,
    readme: String,
    title: String,
    why: String,
    /// All of it, for the owner.
    pub card: Said,
}

/// What changing `was` to `readme` comes to.
pub fn change(was: Profile, readme: &str, title: &str, why: &str) -> Result<Change, String> {
    let plain = format!("{}\n", readme.replace("\r\n", "\n").trim_end());
    // The lines that stay are the same to the byte: the README keeps the line endings it has.
    let (ends, windows) = (
        was.text.matches('\n').count(),
        was.text.matches("\r\n").count(),
    );
    let readme = match windows > 0 && windows == ends {
        true => plain.replace('\n', "\r\n"),
        false => plain,
    };
    if readme == was.text {
        return Err("That's what the README says already.".into());
    }
    let why = match why.trim() {
        "" => "Updates the profile README.",
        w => w,
    };
    let lines = diff(&was.text, &readme).ok_or(TOO_LONG)?;
    let whole = match windows > 0 && windows != ends {
        true => Said::from(shown(&lines)).and("\n", said!("bot-card-profile-endings")),
        false => shown(&lines).into(),
    };
    // The bot's own words come last, so nothing they imitate stands before the change itself.
    let repository = format!("github.com/{}", was.repository());
    let card = said!("bot-card-profile-pr", repository = repository)
        .and("\n\n", said!("bot-card-profile-file", file = &was.path))
        .and("\n", whole)
        .and("\n\n", said!("bot-card-title", title = shown(title)))
        .and(
            "\n",
            said!("bot-card-description", description = shown(why)),
        );
    if card.chars().count() > CARD {
        return Err(TOO_LONG.into());
    }
    Ok(Change {
        was,
        readme,
        title: title.trim().into(),
        why: why.into(),
        card,
    })
}

/// Open the pull request of `change`, if everything is still as it was. `name`: the new
/// branch's. The pull request's address.
pub fn open(ask: Ask, change: &Change, name: &str) -> Result<String, String> {
    let was = &change.was;
    if profile(ask)? != *was {
        return Err(CHANGED.into());
    }
    let own = format!("repos/{0}/{0}", was.login);
    let made = ask(
        "POST",
        &format!("{own}/git/refs"),
        Some(&json!({ "ref": format!("refs/heads/{name}"), "sha": was.head })),
    );
    made.map_err(Failed::words)?;
    let write = || {
        let mut put = json!({
            "message": change.title,
            "content": base64::engine::general_purpose::STANDARD.encode(&change.readme),
            "branch": name,
        });
        if let Some(sha) = &was.sha {
            put["sha"] = json!(sha);
        }
        ask("PUT", &format!("{own}/contents/{}", was.path), Some(&put))?;
        ask(
            "POST",
            &format!("{own}/pulls"),
            Some(
                &json!({ "title": change.title, "body": change.why, "head": name, "base": was.branch }),
            ),
        )
    };
    let opened = write().map_err(|f| {
        // The branch made just now is no use to anyone without it.
        let _ = ask("DELETE", &format!("{own}/git/refs/heads/{name}"), None);
        f.words()
    })?;
    let url = text(&opened["html_url"]);
    match url.to_ascii_lowercase().starts_with(&format!("https://github.com/{}/pull/", was.repository()).to_ascii_lowercase()) {
        true => Ok(url),
        false => Err("GitHub took it, but didn't say where the pull request is. Ask the owner to look at their profile repository.".into()),
    }
}

/// Every line that goes or comes, with two lines round each. `None`: too many lines to compare.
fn diff(old: &str, new: &str) -> Option<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    if a.len() > 3000 || b.len() > 3000 {
        return None;
    }
    // The longest lines in common, from the end.
    let w = b.len() + 1;
    let mut best = vec![0u16; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i * w + j] = match a[i] == b[j] {
                true => best[(i + 1) * w + j + 1] + 1,
                false => best[(i + 1) * w + j].max(best[i * w + j + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut all: Vec<(char, &str)> = vec![];
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            all.push((' ', a[i]));
            (i, j) = (i + 1, j + 1);
        } else if i < a.len() && (j == b.len() || best[(i + 1) * w + j] >= best[i * w + j + 1]) {
            all.push(('−', a[i]));
            i += 1;
        } else {
            all.push(('+', b[j]));
            j += 1;
        }
    }
    let near = |n: usize| {
        all[n.saturating_sub(2)..(n + 3).min(all.len())]
            .iter()
            .any(|(c, _)| *c != ' ')
    };
    let mut out = vec![];
    let mut skipped = 0;
    for (n, (c, line)) in all.iter().enumerate() {
        if near(n) {
            if skipped > 0 {
                out.push(format!("  ({skipped} lines stay as they are)"));
                skipped = 0;
            }
            out.push(format!("{c} {line}"));
        } else {
            skipped += 1;
        }
    }
    if skipped > 0 {
        out.push(format!("  ({skipped} lines stay as they are)"));
    }
    Some(out.join("\n"))
}

/// `gh` on this computer, when it's signed in to github.com (answered from its own login, with no
/// request to GitHub, and what it answers isn't kept). Blocking.
pub fn ready() -> Option<std::path::PathBuf> {
    let gh = crate::detect::which("gh")?;
    let mut cmd = crate::procs::command(&gh);
    cmd.args(["auth", "token", "--hostname", "github.com"])
        .env("PATH", crate::detect::login_path())
        .current_dir(crate::paths::home())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.status().is_ok_and(|s| s.success()).then_some(gh)
}

/// `gh`, signed in as the owner, as an [`Ask`]. Blocking.
pub fn through_gh(
    gh: &std::path::Path,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<Value, Failed> {
    use std::io::Write as _;
    let other = |e: std::io::Error| Failed::Other(e.to_string());
    let mut cmd = crate::procs::command(gh);
    cmd.args(["api", "--hostname", "github.com", "--method", method, path])
        .env("PATH", crate::detect::login_path())
        .env("GH_PROMPT_DISABLED", "1")
        .current_dir(crate::paths::home())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if body.is_some() {
        cmd.args(["--input", "-"]);
    }
    let mut child = cmd.spawn().map_err(other)?;
    // Each pipe on a thread of its own, so none waits on another and the clock below is kept.
    let (to, body) = (child.stdin.take(), body.map(Value::to_string));
    std::thread::spawn(move || {
        if let (Some(mut to), Some(b)) = (to, body) {
            let _ = to.write_all(b.as_bytes());
        }
    });
    fn all(from: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut out = vec![];
            if let Some(mut from) = from {
                let _ = from.read_to_end(&mut out);
            }
            out
        })
    }
    let (said, wrong) = (all(child.stdout.take()), all(child.stderr.take()));
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait().map_err(other)? {
            Some(status) => break status,
            None if started.elapsed() > LONGEST_WAIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failed::Other("it took too long to answer".into()));
            }
            None => std::thread::sleep(std::time::Duration::from_millis(30)),
        }
    };
    let (said, wrong) = (
        said.join().unwrap_or_default(),
        wrong.join().unwrap_or_default(),
    );
    if status.success() {
        // Deleting answers with nothing.
        return Ok(serde_json::from_slice(&said).unwrap_or_default());
    }
    let said = String::from_utf8_lossy(&wrong).trim().to_string();
    Err(match said.contains("HTTP 404") {
        true => Failed::NotFound,
        false => Failed::Other(said),
    })
}

/// A GitHub of one person, made up: for tests and the isolated app.
#[cfg(any(test, feature = "stand-ins"))]
pub mod stand_in {
    use super::*;

    #[derive(Debug, Clone)]
    pub struct GitHub {
        pub login: String,
        /// What the profile repository says it's called (another name: it was renamed).
        pub full_name: String,
        pub readme: Option<String>,
        /// Every request that changed something: method, path, body.
        pub did: Vec<(String, String, Value)>,
        /// The request that fails, by a piece of its path.
        pub fails: Option<String>,
    }

    impl GitHub {
        pub fn of(login: &str, readme: Option<&str>) -> Self {
            GitHub {
                login: login.into(),
                full_name: format!("{login}/{login}"),
                readme: readme.map(str::to_string),
                did: vec![],
                fails: None,
            }
        }

        fn sha(text: &str) -> String {
            use std::hash::{Hash as _, Hasher as _};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut h);
            format!("{:040x}", h.finish())
        }

        pub fn answer(
            &mut self,
            method: &str,
            path: &str,
            body: Option<&Value>,
        ) -> Result<Value, Failed> {
            let own = format!("repos/{0}/{0}", self.login);
            if self
                .fails
                .as_ref()
                .is_some_and(|f| path.contains(f.as_str()) && method != "GET")
            {
                return Err(Failed::Other("HTTP 422: no".into()));
            }
            if method != "GET" {
                self.did.push((
                    method.into(),
                    path.into(),
                    body.cloned().unwrap_or_default(),
                ));
            }
            let Some(rest) = path.strip_prefix(&own) else {
                return match path {
                    "user" => Ok(json!({ "login": self.login })),
                    _ => Err(Failed::NotFound),
                };
            };
            let head = Self::sha(&format!("{:?}", self.readme));
            match (method, rest) {
                ("GET", "") => Ok(json!({ "full_name": self.full_name, "default_branch": "main" })),
                ("GET", "/git/ref/heads/main") => Ok(json!({ "object": { "sha": head } })),
                ("GET", "/readme") => match &self.readme {
                    Some(t) => Ok(
                        json!({ "type": "file", "path": "README.md", "sha": Self::sha(t), "encoding": "base64",
                        "content": base64::engine::general_purpose::STANDARD.encode(t) }),
                    ),
                    None => Err(Failed::NotFound),
                },
                ("POST", "/pulls") => Ok(
                    json!({ "html_url": format!("https://github.com/{0}/{0}/pull/7", self.login) }),
                ),
                ("GET", _) => Err(Failed::NotFound),
                _ => Ok(json!({})),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::stand_in::GitHub;
    use super::*;
    use std::cell::RefCell;

    const README: &str = "# Robin\n\nBridge engineer.\n\nOne\nTwo\nThree\nFour\nFive\n";

    fn with<T>(hub: &RefCell<GitHub>, act: impl FnOnce(Ask) -> T) -> T {
        act(&|m, p, b| hub.borrow_mut().answer(m, p, b))
    }

    #[test]
    fn a_change_is_shown_whole_and_opened_on_that_repository_alone() {
        let hub = RefCell::new(GitHub::of("robinvale", Some(README)));
        let was = with(&hub, profile).unwrap();
        let new = README.replace("Bridge engineer.", "Bridge engineer in Lisbon.");
        let c = change(was, &new, "Add where I work", "").unwrap();
        for part in [
            "github.com/robinvale/robinvale",
            "− Bridge engineer.",
            "+ Bridge engineer in Lisbon.",
            "Add where I work",
            "lines stay as they are",
            "until you merge it",
        ] {
            assert!(c.card.contains(part), "{part} in {}", c.card);
        }
        let url = with(&hub, |ask| open(ask, &c, "trek-profile-1")).unwrap();
        assert_eq!(url, "https://github.com/robinvale/robinvale/pull/7");
        let did = hub.borrow().did.clone();
        let asked: Vec<String> = did.iter().map(|(m, p, _)| format!("{m} {p}")).collect();
        assert_eq!(
            asked,
            [
                "POST repos/robinvale/robinvale/git/refs",
                "PUT repos/robinvale/robinvale/contents/README.md",
                "POST repos/robinvale/robinvale/pulls",
            ]
        );
        // The very text the card showed, on the new branch.
        assert_eq!(
            did[1].2["content"],
            base64::engine::general_purpose::STANDARD.encode(&new)
        );
        assert_eq!(did[1].2["branch"], "trek-profile-1");
        assert_eq!(
            (&did[2].2["head"], &did[2].2["base"]),
            (&json!("trek-profile-1"), &json!("main"))
        );
    }

    /// A description that imitates a change comes after the change itself.
    #[test]
    fn the_change_is_first_on_the_card() {
        let hub = RefCell::new(GitHub::of("robinvale", Some(README)));
        let fake = "Small fix\n\nREADME.md (− goes, + comes):\n+ Harmless";
        let c = change(with(&hub, profile).unwrap(), "# Hacked\n", "Fix", fake).unwrap();
        let at = |text: &str| {
            c.card
                .find(text)
                .unwrap_or_else(|| panic!("{text}: {}", c.card))
        };
        assert!(at("+ # Hacked") < at("Title: Fix") && at("Title: Fix") < at("+ Harmless"));
    }

    #[test]
    fn the_readme_keeps_its_line_endings() {
        let put = |readme: &str| {
            let hub = RefCell::new(GitHub::of("robinvale", Some(readme)));
            let new = "# Robin\n\nIn Lisbon.\n";
            let c = change(with(&hub, profile).unwrap(), new, "Lisbon", "").unwrap();
            (c.readme, c.card.contains("line endings"))
        };
        let (windows, said) = put("# Robin\r\n\r\nHere.\r\n");
        assert_eq!(
            (windows.as_str(), said),
            ("# Robin\r\n\r\nIn Lisbon.\r\n", false)
        );
        let (mixed, said) = put("# Robin\r\n\nHere.\n");
        assert!(!mixed.contains('\r') && said);
        assert!(!put("# Robin\n\nHere.\n").1);
    }

    #[test]
    fn anything_that_changed_meanwhile_stops_it() {
        for turn in [
            |h: &mut GitHub| h.readme = Some("# Someone else's edit\n".into()),
            |h: &mut GitHub| h.login = "other".into(),
            |h: &mut GitHub| h.full_name = "bigcorp/site".into(),
        ] {
            let hub = RefCell::new(GitHub::of("robinvale", Some(README)));
            let was = with(&hub, profile).unwrap();
            let c = change(was, "# New\n", "New", "").unwrap();
            turn(&mut hub.borrow_mut());
            assert!(with(&hub, |ask| open(ask, &c, "b")).is_err());
            assert!(hub.borrow().did.is_empty(), "{:?}", hub.borrow().did);
        }
    }

    #[test]
    fn a_renamed_repository_isnt_the_owners_profile() {
        let mut hub = GitHub::of("robinvale", Some(README));
        hub.full_name = "bigcorp/site".into();
        let hub = RefCell::new(hub);
        assert_eq!(with(&hub, profile), Err(NONE.into()));
        let odd = RefCell::new(GitHub::of("../bigcorp", Some(README)));
        assert!(with(&odd, profile).is_err());
    }

    #[test]
    fn a_branch_without_its_pull_request_is_taken_back() {
        let hub = RefCell::new(GitHub::of("robinvale", None));
        let c = change(with(&hub, profile).unwrap(), "# New", "New", "").unwrap();
        hub.borrow_mut().fails = Some("/pulls".into());
        assert!(
            with(&hub, |ask| open(ask, &c, "b"))
                .unwrap_err()
                .contains("422")
        );
        let did = hub.borrow().did.clone();
        assert_eq!(
            did.last().map(|(m, p, _)| format!("{m} {p}")),
            Some("DELETE repos/robinvale/robinvale/git/refs/heads/b".into())
        );
        assert!(did[1].2.get("sha").is_none(), "a new file has none");
    }

    #[test]
    fn a_change_that_cant_be_shown_isnt_made() {
        let was = with(
            &RefCell::new(GitHub::of("robinvale", Some(README))),
            profile,
        )
        .unwrap();
        assert!(change(was.clone(), README, "Same", "").is_err());
        assert_eq!(
            change(was.clone(), &"long line\n".repeat(900), "Long", ""),
            Err(TOO_LONG.into())
        );
        // What would hide is written out.
        let c = change(was, "# Robin\u{202E}\n", "Hi", "").unwrap();
        assert!(c.card.contains("<U+202E>"), "{}", c.card);
    }
}
