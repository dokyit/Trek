//! What changed between releases: the notes of every published release on the update channel,
//! read from the GitHub Releases API of the feed's repository and kept on disk for offline use.
//! The updater's manifest only carries the newest release's notes; an update that skips versions
//! shows all of theirs, and after an update Trek shows what the new version brought.

use crate::settings::{Channel, Updates};
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// One published release.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: semver::Version,
    /// Markdown, as written for the release.
    pub notes: String,
    /// RFC 3339, empty if unknown.
    pub date: String,
    /// The release's page on GitHub.
    pub url: String,
    pub prerelease: bool,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    /// When its tag's build was made: for the rolling `nightly` and `beta` releases, rebuilt in
    /// place each time, the newest build's, while `published_at` stays at the first one's.
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
}

/// The section of a release's notes the update card shows by itself (docs/RELEASING.md, "Release
/// notes"). Optional, and the first when it's there.
const IN_SHORT: &str = "## In short";

/// A release's notes around their "In short" section: its lines, and the rest. `None` without one.
fn split_short(notes: &str) -> Option<(Vec<&str>, &str)> {
    let notes = notes.trim_start();
    let (head, under) = notes.split_once('\n')?;
    if head.trim_end() != IN_SHORT {
        return None;
    }
    let (short, rest) = match under.find("\n## ") {
        Some(at) => (&under[..at], &under[at + 1..]),
        None => (under, ""),
    };
    let lines = short
        .lines()
        .filter_map(|l| l.strip_prefix("- "))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    Some((lines, rest))
}

/// What a release brings in a few short lines, as written with it; empty when none were.
pub fn in_short(notes: &str) -> Vec<&str> {
    split_short(notes).map_or(vec![], |(lines, _)| lines)
}

/// The notes without their "In short" lines, which say again what the rest does.
pub fn in_full(notes: &str) -> &str {
    match split_short(notes) {
        Some((_, rest)) if !rest.trim().is_empty() => rest,
        _ => notes,
    }
}

/// Where the list saved for `repo` lives: each feed's repository has a file of its own, so one
/// feed's notes are never shown for another's releases.
fn cache_file(repo: &str) -> std::path::PathBuf {
    crate::paths::updates_dir().join(format!("changelog-{}.json", repo.replace('/', "-")))
}

/// `owner/repo` of a GitHub releases feed (`https://github.com/<owner>/<repo>/releases`); `None`
/// for other feeds, which have no release list to read.
pub fn github_repo(updates: &Updates) -> Option<String> {
    let feed = updates.feed_url.trim().trim_end_matches('/');
    let feed = if feed.is_empty() {
        crate::update::OFFICIAL_FEED
    } else {
        feed
    };
    let rest = feed
        .strip_prefix("https://github.com/")?
        .strip_suffix("/releases")?;
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    (parts.next().is_none() && !owner.is_empty() && !repo.is_empty())
        .then(|| format!("{owner}/{repo}"))
}

/// Every published release, newest first (`for_channel` picks a channel's): fetched, or the copy
/// saved by the last fetch when GitHub can't be reached.
pub async fn fetch(updates: &Updates) -> Result<Vec<Release>> {
    // A feed with no release list (or none of GitHub's) has no saved copy to fall back on.
    let cache = github_repo(updates).map(|repo| cache_file(&repo));
    match fetch_live(updates).await {
        Ok(all) => {
            if let (Some(cache), Ok(json)) = (&cache, serde_json::to_vec(&all)) {
                let _ = std::fs::write(cache, json);
            }
            Ok(all)
        }
        Err(e) => cache.and_then(|c| cached(&c)).ok_or(e),
    }
}

fn cached(path: &Path) -> Option<Vec<Release>> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

async fn fetch_live(updates: &Updates) -> Result<Vec<Release>> {
    let Some(repo) = github_repo(updates) else {
        bail!("this update feed has no release list")
    };
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=50");
    let resp = crate::update::http()?
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .with_context(|| format!("couldn't reach {url}"))?;
    let resp = resp
        .error_for_status()
        .with_context(|| format!("couldn't read {url}"))?;
    let releases: Vec<ApiRelease> = resp.json().await.context("unreadable release list")?;
    Ok(parse(releases))
}

/// A release's date: the later of when it was published and when its build was made. A rolling
/// release (the `nightly` tag, rebuilt each night) keeps its first `published_at` for good, so
/// that alone would date tonight's nightly to the day the tag was first published.
fn release_date(published: Option<&str>, created: Option<&str>) -> String {
    let parse = |s: Option<&str>| s.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
    match (parse(published), parse(created)) {
        (Some(p), Some(c)) if c > p => created.unwrap_or_default().to_string(),
        (Some(_), _) => published.unwrap_or_default().to_string(),
        (None, Some(_)) => created.unwrap_or_default().to_string(),
        (None, None) => String::new(),
    }
}

fn parse(releases: Vec<ApiRelease>) -> Vec<Release> {
    let mut out: Vec<Release> = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            // Stable and beta tags are `v<version>`; the nightly prerelease lives under the fixed
            // tag `nightly`, its title naming the version ("Trek 0.3.0-nightly.20261003 (nightly)").
            let version =
                version_in(&r.tag_name).or_else(|| r.name.as_deref().and_then(version_in))?;
            Some(Release {
                version,
                notes: r
                    .body
                    .unwrap_or_default()
                    .replace("\r\n", "\n")
                    .trim()
                    .to_string(),
                date: release_date(r.published_at.as_deref(), r.created_at.as_deref()),
                url: r.html_url,
                prerelease: r.prerelease,
            })
        })
        .collect();
    out.sort_by(|a, b| b.version.cmp(&a.version));
    out.dedup_by(|a, b| a.version == b.version);
    out
}

/// The first word of `text` that reads as a version, `v` prefix allowed.
fn version_in(text: &str) -> Option<semver::Version> {
    text.split(|c: char| c.is_whitespace() || c == '(' || c == ')')
        .find_map(|w| semver::Version::parse(w.trim_start_matches('v')).ok())
}

/// Whether `channel` offers `release`: stable gets releases, beta also betas, nightly everything.
pub fn on_channel(release: &Release, channel: Channel) -> bool {
    offers(channel, &release.version)
}

/// The channel `version` is published on, by its pre-release: none for stable, `beta.N` for beta,
/// anything else (`nightly.<date>`) for nightly.
pub fn channel_of(version: &semver::Version) -> Channel {
    let pre = version.pre.as_str();
    if pre.is_empty() {
        Channel::Stable
    } else if pre.starts_with("beta") {
        Channel::Beta
    } else {
        Channel::Nightly
    }
}

/// Whether `channel` offers `version`: stable gets releases, beta also betas, nightly everything.
pub fn offers(channel: Channel, version: &semver::Version) -> bool {
    match channel_of(version) {
        Channel::Stable => true,
        Channel::Beta => channel != Channel::Stable,
        Channel::Nightly => channel == Channel::Nightly,
    }
}

/// The channel's releases after `from` up to and including `to`, newest first: what an update
/// from `from` to `to` brings.
pub fn between<'a>(
    releases: &'a [Release],
    channel: Channel,
    from: &semver::Version,
    to: &semver::Version,
) -> Vec<&'a Release> {
    releases
        .iter()
        .filter(|r| r.version > *from && r.version <= *to && on_channel(r, channel))
        .collect()
}

/// GitHub's comparison of two tagged versions, for "all the changes" beyond the notes.
pub fn compare_url(repo: &str, from: &semver::Version, to: &semver::Version) -> String {
    format!("https://github.com/{repo}/compare/v{from}...v{to}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(tag: &str, name: &str, pre: bool) -> ApiRelease {
        ApiRelease {
            tag_name: tag.into(),
            name: Some(name.into()),
            body: Some(format!("notes for {name}\r\n")),
            published_at: Some("2026-10-03T14:25:06Z".into()),
            created_at: Some("2026-10-03T14:25:01Z".into()),
            html_url: format!("https://github.com/dokyit/Trek/releases/tag/{tag}"),
            prerelease: pre,
            draft: false,
        }
    }

    fn v(s: &str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    #[test]
    fn the_short_lines_come_out_of_the_notes_and_notes_without_them_stay_whole() {
        let notes =
            "## In short\n\n- Draw on a board\n-  Dictate \n\n## New\n- **Boards.** Draw.\n";
        assert_eq!(in_short(notes), ["Draw on a board", "Dictate"]);
        assert_eq!(in_full(notes), "## New\n- **Boards.** Draw.\n");
        for older in ["## New\n- Boards", "- faster", "", "## In short of\n- x"] {
            assert!(in_short(older).is_empty(), "{older}");
            assert_eq!(in_full(older), older);
        }
        // Only the short lines: they're all there is to read.
        assert_eq!(in_full("## In short\n- One"), "## In short\n- One");
        assert_eq!(in_short("## In short\n- One"), ["One"]);
    }

    #[test]
    fn a_rolling_release_is_dated_by_its_newest_build_not_its_first_publish() {
        // As GitHub has the `nightly` tag: published once in October, rebuilt every night.
        let mut nightly = api("nightly", "Trek 0.4.82-nightly.20261220 (nightly)", true);
        nightly.published_at = Some("2026-10-23T19:32:43Z".into());
        nightly.created_at = Some("2026-12-20T15:11:45Z".into());
        let stable = api("v0.2.0", "Trek 0.2.0", false);
        let all = parse(vec![nightly, stable]);
        assert_eq!(all[0].date, "2026-12-20T15:11:45Z");
        assert_eq!(
            all[1].date, "2026-10-03T14:25:06Z",
            "a tag's own: when it was published"
        );
        assert_eq!(
            release_date(None, Some("2026-12-20T15:11:45Z")),
            "2026-12-20T15:11:45Z"
        );
        assert_eq!(release_date(Some("not a date"), None), "");
    }

    #[test]
    fn releases_read_their_version_from_the_tag_or_the_nightly_title() {
        let mut draft = api("v9.0.0", "Trek 9.0.0", false);
        draft.draft = true;
        let all = parse(vec![
            api("v0.2.0", "Trek 0.2.0", false),
            api("nightly", "Trek 0.3.0-nightly.20261004 (nightly)", true),
            api("v0.2.1", "Trek 0.2.1", false),
            api("v0.3.0-beta.1", "Trek 0.3.0-beta.1 (beta)", true),
            api("misc", "Not a version", false),
            draft,
        ]);
        let versions: Vec<String> = all.iter().map(|r| r.version.to_string()).collect();
        assert_eq!(
            versions,
            ["0.3.0-nightly.20261004", "0.3.0-beta.1", "0.2.1", "0.2.0"]
        );
        assert_eq!(
            all[2].notes, "notes for Trek 0.2.1",
            "trimmed, with Unix line ends"
        );
    }

    #[test]
    fn each_channel_sees_its_own_releases_and_the_steadier_ones() {
        let all = parse(vec![
            api("v0.2.0", "Trek 0.2.0", false),
            api("v0.3.0-beta.1", "b", true),
            api("nightly", "Trek 0.3.0-nightly.1", true),
        ]);
        let names = |c| {
            all.iter()
                .filter(|r| on_channel(r, c))
                .map(|r| r.version.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Channel::Stable), ["0.2.0"]);
        assert_eq!(names(Channel::Beta), ["0.3.0-beta.1", "0.2.0"]);
        assert_eq!(
            names(Channel::Nightly),
            ["0.3.0-nightly.1", "0.3.0-beta.1", "0.2.0"]
        );
    }

    #[test]
    fn a_versions_pre_release_names_its_channel() {
        for (version, channel) in [
            ("0.4.16", Channel::Stable),
            ("0.4.17-beta.1", Channel::Beta),
            ("0.4.17-nightly.20261027", Channel::Nightly),
            ("0.4.17-nightly.20261027.2", Channel::Nightly),
            ("0.4.17-rc.1", Channel::Nightly),
        ] {
            assert_eq!(channel_of(&v(version)), channel, "{version}");
        }
        let offered = |c| {
            ["0.4.16", "0.4.17-beta.1", "0.4.17-nightly.20261027"]
                .into_iter()
                .filter(|s| offers(c, &v(s)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            offered(Channel::Stable),
            ["0.4.16"],
            "stable: releases only"
        );
        assert_eq!(offered(Channel::Beta), ["0.4.16", "0.4.17-beta.1"]);
        assert_eq!(
            offered(Channel::Nightly),
            ["0.4.16", "0.4.17-beta.1", "0.4.17-nightly.20261027"]
        );
    }

    #[test]
    fn an_update_brings_every_release_since_the_installed_one() {
        let all = parse(vec![
            api("v0.2.0", "a", false),
            api("v0.2.1", "b", false),
            api("v0.3.0-beta.1", "c", true),
            api("v0.3.0", "d", false),
            api("v0.3.1", "e", false),
        ]);
        let brought = |c| {
            between(&all, c, &v("0.2.0"), &v("0.3.0"))
                .iter()
                .map(|r| r.version.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            brought(Channel::Stable),
            ["0.3.0", "0.2.1"],
            "no betas on stable"
        );
        assert_eq!(brought(Channel::Beta), ["0.3.0", "0.3.0-beta.1", "0.2.1"]);
        assert!(between(&all, Channel::Stable, &v("0.3.1"), &v("0.3.1")).is_empty());
    }

    #[test]
    fn only_github_release_feeds_have_a_release_list() {
        let mut u = Updates::default();
        assert_eq!(github_repo(&u).as_deref(), Some("dokyit/Trek"));
        u.feed_url = "https://github.com/someone/fork/releases/".into();
        assert_eq!(github_repo(&u).as_deref(), Some("someone/fork"));
        u.feed_url = "http://127.0.0.1:8765/{channel}.json".into();
        assert_eq!(github_repo(&u), None);
        assert_eq!(
            compare_url("dokyit/Trek", &v("0.2.0"), &v("0.2.1")),
            "https://github.com/dokyit/Trek/compare/v0.2.0...v0.2.1"
        );
    }

    #[test]
    fn the_saved_list_survives_a_round_trip() {
        let all = parse(vec![api("v0.2.0", "Trek 0.2.0", false)]);
        let dir = std::env::temp_dir().join(format!("trek-changelog-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("changelog.json");
        std::fs::write(&path, serde_json::to_vec(&all).unwrap()).unwrap();
        assert_eq!(cached(&path), Some(all));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn each_feeds_repository_keeps_its_own_saved_list() {
        let official = cache_file("dokyit/Trek");
        let fork = cache_file("someone/fork");
        assert_ne!(official, fork);
        assert_eq!(fork.file_name().unwrap(), "changelog-someone-fork.json");
    }
}
