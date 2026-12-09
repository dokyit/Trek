//! Learners: more than one person studying on the same computer (a parent and children, say),
//! each with a study folder of their own. The first learner's folder is the study folder itself;
//! each other one's is `learners/<slug>/` inside it. Who they are and who's studying now is
//! `learners.json` in the root:
//!
//! ```json
//! { "active": "sam", "learners": [{ "slug": "sam", "name": "Sam", "created_ms": 0 }],
//!   "default_name": "Me" }
//! ```

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// What the root folder's `.gitignore` must leave out: the other learners' folders and the list
/// of learners are not the first learner's work.
pub const IGNORED: &[&str] = &["learners/", "learners.json"];

/// A learner and their study folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learner {
    /// None for the first learner, whose folder is the root.
    pub slug: Option<String>,
    pub name: String,
    pub dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    slug: String,
    name: String,
    #[serde(default)]
    created_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Roster {
    #[serde(default)]
    active: Option<String>,
    #[serde(default)]
    learners: Vec<Record>,
    #[serde(default = "default_name")]
    default_name: String,
}

impl Default for Roster {
    fn default() -> Self {
        Roster {
            active: None,
            learners: vec![],
            default_name: default_name(),
        }
    }
}

fn default_name() -> String {
    "Me".into()
}

fn roster_file(root: &Path) -> PathBuf {
    root.join("learners.json")
}

fn load(root: &Path) -> Roster {
    let mut roster: Roster = std::fs::read(roster_file(root))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    // A slug that isn't one of Trek's would name a folder somewhere else.
    roster.learners.retain(|r| valid_slug(&r.slug));
    if roster.default_name.trim().is_empty() {
        roster.default_name = default_name();
    }
    roster
}

fn store(root: &Path, roster: &Roster) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(roster).map_err(std::io::Error::other)?;
    super::notebook::write_atomic(&roster_file(root), &json)
}

/// Whether `slug` names one folder in `learners/`: lowercase letters, digits and dashes.
fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !slug.starts_with('-')
}

/// The study folder of the learner `slug` (None: the first learner, the root itself).
pub fn dir_of(root: &Path, slug: Option<&str>) -> PathBuf {
    match slug {
        None => root.to_path_buf(),
        Some(s) if valid_slug(s) => root.join("learners").join(s),
        Some(s) => {
            let s = crate::skills::slug(s);
            root.join("learners")
                .join(if s.is_empty() { "learner".into() } else { s })
        }
    }
}

/// Every learner, the first one first, the rest in the order they were added.
pub fn all(root: &Path) -> Vec<Learner> {
    let roster = load(root);
    let mut out = vec![Learner {
        slug: None,
        name: roster.default_name.clone(),
        dir: root.to_path_buf(),
    }];
    out.extend(roster.learners.iter().map(|r| Learner {
        dir: dir_of(root, Some(&r.slug)),
        slug: Some(r.slug.clone()),
        name: r.name.clone(),
    }));
    out
}

/// Who's studying now: the first learner unless another was chosen (and is still there).
pub fn active(root: &Path) -> Learner {
    let roster = load(root);
    let mut all = all(root);
    let at = roster
        .active
        .as_deref()
        .and_then(|a| all.iter().position(|l| l.slug.as_deref() == Some(a)))
        .unwrap_or(0);
    all.swap_remove(at)
}

/// Make `slug` the learner who's studying (None: the first learner).
pub fn set_active(root: &Path, slug: Option<&str>) -> std::io::Result<()> {
    let mut roster = load(root);
    if let Some(s) = slug
        && !roster.learners.iter().any(|r| r.slug == s)
    {
        return Err(not_found(s));
    }
    if roster.active.as_deref() == slug {
        return Ok(());
    }
    roster.active = slug.map(str::to_string);
    store(root, &roster)
}

/// Add a learner called `name`, with a folder of their own (made here, but empty: the caller
/// makes it ready with `study::ensure`).
pub fn add(root: &Path, name: &str) -> std::io::Result<Learner> {
    let name = one_line(name);
    if name.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a learner needs a name",
        ));
    }
    let mut roster = load(root);
    let base = match crate::skills::slug(&name) {
        s if s.is_empty() => "learner".to_string(),
        _ => super::topic_slug(&name),
    };
    let taken = |s: &str| {
        roster.learners.iter().any(|r| r.slug == s) || root.join("learners").join(s).exists()
    };
    let mut slug = base.clone();
    let mut n = 2;
    while taken(&slug) {
        slug = format!("{base}-{n}");
        n += 1;
    }
    let dir = dir_of(root, Some(&slug));
    std::fs::create_dir_all(&dir)?;
    roster.learners.push(Record {
        slug: slug.clone(),
        name: name.clone(),
        created_ms: crate::store::now_ms(),
    });
    store(root, &roster)?;
    Ok(Learner {
        slug: Some(slug),
        name,
        dir,
    })
}

/// Call the learner `slug` (None: the first learner) `name`.
pub fn rename(root: &Path, slug: Option<&str>, name: &str) -> std::io::Result<()> {
    let name = one_line(name);
    if name.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a learner needs a name",
        ));
    }
    let mut roster = load(root);
    match slug {
        None => roster.default_name = name,
        Some(s) => match roster.learners.iter_mut().find(|r| r.slug == s) {
            Some(r) => r.name = name,
            None => return Err(not_found(s)),
        },
    }
    store(root, &roster)
}

/// Whether `path` is in a learner's study folder (the root, or a folder under it, which holds
/// every other learner's): how Trek knows a thread working there is a study session.
pub fn is_within(root: &Path, path: &Path) -> bool {
    if lexically_within(root, path) {
        return true;
    }
    match (std::fs::canonicalize(root), std::fs::canonicalize(path)) {
        (Ok(r), Ok(p)) => lexically_within(&r, &p),
        _ => false,
    }
}

/// `path` under `root` as written, `.` and `..` worked out, case aside on Windows.
fn lexically_within(root: &Path, path: &Path) -> bool {
    let (root, path) = (normal(root), normal(path));
    if root.is_empty() || root.len() > path.len() {
        return false;
    }
    root.iter().zip(&path).all(|(a, b)| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
        } else {
            a == b
        }
    })
}

/// A path's parts as strings, `.` dropped and `..` taking the part before away.
fn normal(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Prefix(p) => out.push(p.as_os_str().to_string_lossy().into_owned()),
            Component::RootDir => out.push("/".into()),
            Component::Normal(p) => out.push(p.to_string_lossy().into_owned()),
        }
    }
    out
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn not_found(slug: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("no learner \"{slug}\""),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("trek-study-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn the_first_learner_is_the_root() {
        let root = temp();
        let all = all(&root);
        assert_eq!(
            all,
            [Learner {
                slug: None,
                name: "Me".into(),
                dir: root.clone()
            }]
        );
        assert_eq!(active(&root), all[0]);
        assert!(!roster_file(&root).exists());
    }

    #[test]
    fn learners_are_added_switched_and_renamed() {
        let root = temp();
        let sam = add(&root, "  Sam  Smith ").unwrap();
        assert_eq!(sam.slug.as_deref(), Some("sam-smith"));
        assert_eq!(sam.name, "Sam Smith");
        assert_eq!(sam.dir, root.join("learners").join("sam-smith"));
        assert!(sam.dir.is_dir());
        // Same name again, a name with nothing for a slug, a folder already in the way.
        assert_eq!(
            add(&root, "Sam Smith").unwrap().slug.as_deref(),
            Some("sam-smith-2")
        );
        assert_eq!(add(&root, "李华").unwrap().slug.as_deref(), Some("learner"));
        std::fs::create_dir_all(root.join("learners").join("ada")).unwrap();
        assert_eq!(add(&root, "Ada").unwrap().slug.as_deref(), Some("ada-2"));
        assert!(add(&root, "   ").is_err());

        let names: Vec<_> = all(&root).into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["Me", "Sam Smith", "Sam Smith", "李华", "Ada"]);

        set_active(&root, Some("sam-smith")).unwrap();
        assert_eq!(active(&root), sam);
        assert_eq!(
            set_active(&root, Some("nobody")).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(active(&root), sam);
        rename(&root, Some("sam-smith"), "Sam").unwrap();
        rename(&root, None, "Parent").unwrap();
        assert!(rename(&root, Some("nobody"), "x").is_err());
        assert_eq!(active(&root).name, "Sam");
        assert_eq!(all(&root)[0].name, "Parent");
        set_active(&root, None).unwrap();
        assert_eq!(active(&root).slug, None);
        assert_eq!(active(&root).dir, root);

        // The file reads back as the spec writes it.
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(roster_file(&root)).unwrap()).unwrap();
        assert_eq!(json["active"], serde_json::Value::Null);
        assert_eq!(json["default_name"], "Parent");
        assert_eq!(json["learners"][0]["slug"], "sam-smith");
        assert!(json["learners"][0]["created_ms"].as_i64().unwrap() > 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_learner_who_has_gone_is_not_active() {
        let root = temp();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            roster_file(&root),
            r#"{"active": "gone", "learners": [{"slug": "../escape", "name": "Bad"}], "default_name": ""}"#,
        )
        .unwrap();
        assert_eq!(active(&root).slug, None);
        assert_eq!(active(&root).name, "Me");
        assert_eq!(all(&root).len(), 1);
        std::fs::write(roster_file(&root), "not json").unwrap();
        assert_eq!(all(&root).len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn folders_are_found_for_slugs() {
        let root = PathBuf::from("/data/study");
        assert_eq!(dir_of(&root, None), root);
        assert_eq!(
            dir_of(&root, Some("sam")),
            root.join("learners").join("sam")
        );
        assert_eq!(
            dir_of(&root, Some("../../etc")),
            root.join("learners").join("etc")
        );
        assert_eq!(
            dir_of(&root, Some("..")),
            root.join("learners").join("learner")
        );
    }

    #[test]
    fn paths_within_any_learners_folder_count() {
        let root = temp();
        let sam = add(&root, "Sam").unwrap();
        assert!(is_within(&root, &root));
        assert!(is_within(&root, &sam.dir));
        assert!(is_within(&root, &sam.dir.join("map")));
        assert!(is_within(&root, &root.join("x").join("..").join("map")));
        assert!(!is_within(&root, root.parent().unwrap()));
        assert!(!is_within(&root, &root.join("..").join("elsewhere")));
        let sibling = PathBuf::from(format!("{}-other", root.display()));
        assert!(!is_within(&root, &sibling));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn windows_paths_compare_by_their_parts() {
        if cfg!(windows) {
            assert!(lexically_within(
                Path::new(r"C:\Users\Sam\Trek\Study"),
                Path::new(r"c:\users\sam\trek\study\learners\ada\map")
            ));
            assert!(!lexically_within(
                Path::new(r"C:\Users\Sam\Trek\Study"),
                Path::new(r"C:\Users\Sam\Trek\StudyOther")
            ));
        } else {
            // A backslash is part of a name here, not a separator.
            assert!(!lexically_within(
                Path::new("/Users/sam/Trek/Study"),
                Path::new(r"/Users/sam/Trek/Study\..\x")
            ));
            assert!(lexically_within(
                Path::new("/Users/sam/Trek/Study/"),
                Path::new("/Users/sam/Trek/Study/./learners/ada")
            ));
        }
    }
}
