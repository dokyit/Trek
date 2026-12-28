//! A bot's CV, drafts and saved jobs: `bots/desk/<bot>/` in Trek's data folder. `CV.md` and each
//! draft are plain Markdown files; `desk.json` says what each draft is. No path here is made of
//! anything an agent wrote.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use trek_i18n::{Said, said};

/// The longest CV.
pub const LONGEST_CV: usize = 100_000;
/// The most drafts and jobs kept for one bot: the oldest go first, what the owner used after the rest.
const MOST: usize = 200;

/// What a draft is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[serde(rename = "linkedin-headline")]
    LinkedInHeadline,
    #[serde(rename = "linkedin-about")]
    LinkedInAbout,
    #[serde(rename = "linkedin-experience")]
    LinkedInExperience,
    GithubReadme,
    CoverLetter,
    EmailReply,
    /// A change to the CV it suggests: the CV itself is the owner's.
    CvLine,
    /// A cover letter and answers for a saved job.
    Application,
}

impl Kind {
    /// The ones a bot saves from the CV alone.
    pub const OF_CV: [Kind; 7] = [
        Kind::LinkedInHeadline,
        Kind::LinkedInAbout,
        Kind::LinkedInExperience,
        Kind::GithubReadme,
        Kind::CoverLetter,
        Kind::EmailReply,
        Kind::CvLine,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Kind::LinkedInHeadline => "linkedin-headline",
            Kind::LinkedInAbout => "linkedin-about",
            Kind::LinkedInExperience => "linkedin-experience",
            Kind::GithubReadme => "github-readme",
            Kind::CoverLetter => "cover-letter",
            Kind::EmailReply => "email-reply",
            Kind::CvLine => "cv-line",
            Kind::Application => "application",
        }
    }

    /// What the owner sees.
    pub fn label(self) -> &'static str {
        match self {
            Kind::LinkedInHeadline => "LinkedIn headline",
            Kind::LinkedInAbout => "LinkedIn About",
            Kind::LinkedInExperience => "LinkedIn experience",
            Kind::GithubReadme => "GitHub README",
            Kind::CoverLetter => "Cover letter",
            Kind::EmailReply => "Email reply",
            Kind::CvLine => "For your CV",
            Kind::Application => "Application",
        }
    }

    pub fn is_linkedin(self) -> bool {
        matches!(
            self,
            Kind::LinkedInHeadline | Kind::LinkedInAbout | Kind::LinkedInExperience
        )
    }

    /// The most characters the field it's for takes.
    pub fn most(self) -> Option<usize> {
        match self {
            Kind::LinkedInHeadline => Some(220),
            Kind::LinkedInAbout => Some(2600),
            Kind::LinkedInExperience => Some(2000),
            _ => None,
        }
    }
}

/// One draft, all but its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub at: i64,
    /// When the owner marked it as used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<i64>,
    /// The saved job it's for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    /// What the bot said it wasn't sure of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsure: Vec<String>,
    /// Names and numbers in it that nobody said ([`super::facts`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsaid: Vec<String>,
}

/// A job the bot found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub employer: String,
    pub link: String,
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub pay: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub at: i64,
    /// When the owner said they applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<i64>,
}

/// What a bot keeps for its owner, all but the texts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desk {
    /// Oldest first.
    #[serde(default)]
    pub drafts: Vec<Draft>,
    #[serde(default)]
    pub jobs: Vec<Job>,
    /// What work the owner is looking for, in their words.
    #[serde(default)]
    pub criteria: String,
}

impl Desk {
    pub fn draft(&self, id: &str) -> Option<&Draft> {
        self.drafts.iter().find(|d| d.id == id.trim())
    }

    pub fn job(&self, id: &str) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id.trim())
    }

    /// Drafts the owner hasn't used.
    pub fn waiting(&self) -> usize {
        self.drafts.iter().filter(|d| d.used.is_none()).count()
    }
}

/// The folder every bot's is in: kept from bots' own tools and commands.
pub fn root() -> PathBuf {
    crate::paths::data_dir().join("bots").join("desk")
}

/// Bot `bot`'s folder.
pub fn folder(bot: &str) -> PathBuf {
    folder_in(&root(), bot)
}

fn folder_in(root: &Path, bot: &str) -> PathBuf {
    root.join(plain(bot))
}

/// An id as a file's name: Trek's own are letters and digits.
fn plain(id: &str) -> String {
    let id: String = id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(64)
        .collect();
    match id.is_empty() {
        true => "none".into(),
        false => id,
    }
}

pub fn cv_path(bot: &str) -> PathBuf {
    folder(bot).join("CV.md")
}

pub fn draft_path(bot: &str, draft: &Draft) -> PathBuf {
    folder(bot)
        .join("drafts")
        .join(format!("{}-{}.md", draft.kind.id(), plain(&draft.id)))
}

/// The CV. `None`: the owner hasn't added one.
pub fn cv(bot: &str) -> Option<String> {
    let text = std::fs::read(cv_path(bot)).ok()?;
    let text = String::from_utf8_lossy(&text).into_owned();
    (!text.trim().is_empty()).then(|| text.chars().take(LONGEST_CV).collect())
}

/// Keep `text` as the CV.
pub fn set_cv(bot: &str, text: &str) -> Result<(), Said> {
    if text.trim().is_empty() {
        return Err(said!("bot-desk-empty-cv"));
    }
    if text.chars().count() > LONGEST_CV {
        return Err(said!("bot-cv-too-long"));
    }
    let _turn = turn(bot)?;
    write(&cv_path(bot), text.as_bytes())
}

/// What the bot keeps. An index that can't be read is an error, so nothing is written over it.
pub fn load(bot: &str) -> Result<Desk, Said> {
    match std::fs::read(folder(bot).join("desk.json")) {
        Ok(b) => {
            serde_json::from_slice(&b).map_err(|e| said!("bot-desk-unread", why = e.to_string()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Desk::default()),
        Err(e) => Err(said!("bot-desk-unread", why = e.to_string())),
    }
}

fn save(bot: &str, desk: &Desk) -> Result<(), Said> {
    let bytes = serde_json::to_vec_pretty(desk).map_err(|e| e.to_string())?;
    write(&folder(bot).join("desk.json"), &bytes)
}

/// The bots removed while Trek runs. Held while anything is written, so the owner's click and a
/// bot's call come one after the other and neither is lost, and nothing of a bot that's gone is
/// made again by a call that was under way.
static GONE: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

type Gone = std::sync::MutexGuard<'static, std::collections::BTreeSet<PathBuf>>;

/// The turn to write to bot `bot`'s folder, if there's still such a bot.
fn turn(bot: &str) -> Result<Gone, Said> {
    let gone = GONE.lock().unwrap_or_else(|e| e.into_inner());
    match gone.contains(&folder(bot)) {
        true => Err(said!("bot-desk-bot-removed")),
        false => Ok(gone),
    }
}

/// Change what the bot keeps.
pub fn change<T>(bot: &str, act: impl FnOnce(&mut Desk) -> T) -> Result<T, Said> {
    let _turn = turn(bot)?;
    changed(bot, act)
}

/// [`change`], by whoever has the turn.
fn changed<T>(bot: &str, act: impl FnOnce(&mut Desk) -> T) -> Result<T, Said> {
    let mut desk = load(bot)?;
    let out = act(&mut desk);
    save(bot, &desk)?;
    Ok(out)
}

/// Keep `draft` with `text`, under an id of its own.
pub fn add_draft(bot: &str, mut draft: Draft, text: &str) -> Result<Draft, Said> {
    draft.id = new_id();
    draft.at = crate::store::now_ms();
    let _turn = turn(bot)?;
    write(
        &draft_path(bot, &draft),
        format!("{}\n", text.trim_end()).as_bytes(),
    )?;
    let (kept, gone) = changed(bot, |d| {
        d.drafts.push(draft.clone());
        let mut gone = vec![];
        while d.drafts.len() > MOST {
            let at = d.drafts.iter().position(|d| d.used.is_none()).unwrap_or(0);
            gone.push(d.drafts.remove(at));
        }
        (draft, gone)
    })?;
    for d in gone {
        let _ = std::fs::remove_file(draft_path(bot, &d));
    }
    Ok(kept)
}

/// One draft's text. `None`: its file is gone.
pub fn draft_text(bot: &str, draft: &Draft) -> Option<String> {
    let bytes = std::fs::read(draft_path(bot, draft)).ok()?;
    Some(String::from_utf8_lossy(&bytes).trim_end().to_string())
}

pub fn remove_draft(bot: &str, id: &str) -> Result<(), Said> {
    let gone = change(bot, |d| {
        let at = d.drafts.iter().position(|d| d.id == id)?;
        Some(d.drafts.remove(at))
    })?;
    if let Some(d) = gone {
        let _ = std::fs::remove_file(draft_path(bot, &d));
    }
    Ok(())
}

/// Keep `job`: the same page again is the same job, with what's new about it.
pub fn add_job(bot: &str, job: Job) -> Result<Job, Said> {
    change(bot, |d| {
        if let Some(old) = d.jobs.iter_mut().find(|j| j.link == job.link) {
            *old = Job {
                id: old.id.clone(),
                at: old.at,
                applied: old.applied,
                ..job
            };
            return old.clone();
        }
        let job = Job {
            id: new_id(),
            at: crate::store::now_ms(),
            ..job
        };
        d.jobs.push(job.clone());
        while d.jobs.len() > MOST {
            let at = d.jobs.iter().position(|j| j.applied.is_none()).unwrap_or(0);
            d.jobs.remove(at);
        }
        job
    })
}

/// Everything of a bot that's gone.
pub fn remove(bot: &str) {
    let mut gone = GONE.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_dir_all(folder(bot));
    gone.insert(folder(bot));
}

/// Empty the desk of a bot that stays (the isolated app's demo).
#[cfg(any(test, feature = "stand-ins"))]
pub fn clear(bot: &str) {
    let _turn = GONE.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_dir_all(folder(bot));
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
}

/// Written whole or not at all, and the owner's alone to read.
fn write(path: &Path, bytes: &[u8]) -> Result<(), Said> {
    let put = || -> std::io::Result<()> {
        let dir = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, path)
    };
    put().map_err(|e| said!("bot-desk-not-saved", why = e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_leaves_the_folder() {
        for id in ["../../etc", "a/b", "", "..", "C:\\x"] {
            let f = folder_in(Path::new("/d"), id);
            assert_eq!(f.parent(), Some(Path::new("/d")), "{id}: {f:?}");
        }
    }

    #[test]
    fn nothing_is_kept_for_a_bot_thats_gone() {
        let draft = || Draft {
            id: String::new(),
            kind: Kind::CoverLetter,
            title: "Letter".into(),
            at: 0,
            used: None,
            job: None,
            unsure: vec![],
            unsaid: vec![],
        };
        add_draft("gone1", draft(), "Hi").unwrap();
        assert!(folder("gone1").exists());
        remove("gone1");
        assert!(add_draft("gone1", draft(), "Hi").is_err());
        assert!(set_cv("gone1", "# CV").is_err());
        assert!(change("gone1", |d| d.criteria = "x".into()).is_err());
        assert!(!folder("gone1").exists());
    }

    #[test]
    fn a_kind_is_written_as_agents_name_it() {
        for k in Kind::OF_CV.into_iter().chain([Kind::Application]) {
            assert_eq!(serde_json::to_value(k).unwrap(), k.id());
        }
    }
}
