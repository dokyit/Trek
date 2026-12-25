//! Videos in a thread: the files and links an answer or a message plays inline, and what
//! `watch_video` (trek-mcp's video tools) saw, so the user sees the same frames under a player.
//!
//! `watch_video` keeps each video it watches in a scratch folder of its own under
//! `video_cache_dir` (Trek hands it the folder as `ENV_VIDEO_DIR`), with a manifest, `watch.json`:
//!
//! ```json
//! { "source": "https://…", "video": "/…/download.mp4", "duration": 12.5, "width": 1920,
//!   "height": 1080, "start": 0, "end": 12.5,
//!   "frames": [{ "t": 0.5, "file": "frames/frame-001.jpg" }],
//!   "transcript": [{ "start": 1.2, "end": 3.4, "text": "…" }] }
//! ```
//!
//! and names it on the second line of what it answers (`Manifest: <path>`), which is how Trek
//! finds it from the tool's row.

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Where Trek tells `trek-mcp video` to keep what it watches.
pub const ENV_VIDEO_DIR: &str = "TREK_VIDEO_DIR";
/// Where Trek tells `trek-mcp video` dictation's speech model is kept, where dictation has a model
/// of its own (Windows, Linux): a transcript without whisper is made with it.
pub const ENV_DICTATION_DIR: &str = "TREK_DICTATION_DIR";
/// The manifest's name in each scratch folder.
pub const MANIFEST: &str = "watch.json";
/// The tool's name, as the server declares it.
pub const WATCH_TOOL: &str = "watch_video";
/// Trek's video server, as sessions name it.
pub const VIDEO_SERVER: &str = "trek-video";

/// What a session given the video watcher is told (the server's own instructions say how to call it).
pub const AGENT_INSTRUCTIONS: &str = "Video: you can't watch it yourself; for any question about a video file or https link, call Trek's `watch_video` tool for its frames and transcript. A Markdown link to a video on a line of its own plays inline for the user.";

/// The folder `watch_video` keeps its scratch folders in: the platform's cache folder for Trek
/// (`~/Library/Caches/dev.trek.Trek/videos` on a Mac), or the data folder's when Trek's data is
/// somewhere else (isolated, or `TREK_DATA_DIR`).
pub fn video_cache_dir() -> PathBuf {
    crate::paths::cache_dir().join("videos")
}

/// Whether a tool row titled `title` is a call to `watch_video`: `mcp__trek-video__watch_video`
/// (Claude, Codex as Trek names it), `trek-video_watch_video` (OpenCode), or the bare name.
pub fn is_watch_call(title: &str) -> bool {
    title == WATCH_TOOL
        || title.strip_suffix(WATCH_TOOL).is_some_and(|rest| {
            rest.ends_with("__") || rest.ends_with('_') && rest.contains(VIDEO_SERVER)
        })
}

/// One frame the model saw.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Seconds into the video.
    pub t: f64,
    pub path: PathBuf,
}

/// What a `watch_video` call watched.
#[derive(Debug, Clone, PartialEq)]
pub struct Watch {
    pub source: String,
    /// The video on disk (the user's own file, or the download), when it's still there.
    pub video: Option<PathBuf>,
    pub duration: Option<f64>,
    pub frames: Vec<Frame>,
}

#[derive(Deserialize)]
struct RawWatch {
    #[serde(default)]
    source: String,
    video: Option<PathBuf>,
    duration: Option<f64>,
    #[serde(default)]
    frames: Vec<RawFrame>,
}

#[derive(Deserialize)]
struct RawFrame {
    t: f64,
    file: Option<String>,
}

/// The manifest a `watch_video` answer names (`Manifest: <path>` on a line of its own).
pub fn manifest_in(output: &str) -> Option<PathBuf> {
    output
        .lines()
        .take(6)
        .find_map(|l| l.trim().strip_prefix("Manifest: "))
        .map(|p| PathBuf::from(p.trim()))
        .filter(|p| p.is_absolute() && p.file_name().is_some_and(|n| n == MANIFEST))
}

/// The manifest at `path`, read: frames that are still there, in the folder it's in (a frame's
/// file can't name anything outside it), and the video if it still is.
pub fn read_watch(path: &Path) -> Option<Watch> {
    let raw: RawWatch = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let dir = path.parent()?;
    let frames = raw
        .frames
        .into_iter()
        .filter_map(|f| {
            let file = f.file?;
            let rel = Path::new(&file);
            let inside = rel
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
            let path = dir.join(rel);
            (inside && f.t.is_finite() && path.is_file()).then_some(Frame { t: f.t, path })
        })
        .collect();
    Some(Watch {
        source: raw.source,
        video: raw.video.filter(|v| v.is_absolute() && v.is_file()),
        duration: raw.duration.filter(|d| d.is_finite()),
        frames,
    })
}

/// Whether `name` (a path or a URL's path) ends in a video kind Trek plays.
pub fn is_video_name(name: &str) -> bool {
    crate::notes::is_video(name)
}

/// `url` as a video Trek plays straight from the web: https, and its path ends in a video kind.
pub fn remote_video(url: &str) -> Option<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("https://")
        || url.len() > 4096
        || url.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '`')
        })
    {
        return None;
    }
    let rest = &url["https://".len()..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let path = rest[authority.len()..]
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    is_video_name(path).then(|| url.to_string())
}

/// A file as a message names it: `@path`, or `@"path"` when the path has whitespace (a mention
/// ends at whitespace otherwise, and `Quarterly Report.pdf` would be cut at the space).
pub fn mention_of(path: &str) -> String {
    if path.contains(char::is_whitespace) && !path.contains('"') {
        format!("@\"{path}\"")
    } else {
        format!("@{path}")
    }
}

/// The `@` words of a message: what follows the `@` up to whitespace, or up to the closing
/// quote after `@"`.
pub(crate) fn mention_words(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut at = 0;
    while let Some(i) = text[at..].find('@') {
        let start = at + i;
        // Only at the start of a word: `me@host` isn't a mention.
        let word_start = text[..start]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let rest = &text[start + 1..];
        let (word, used) = match rest.strip_prefix('"').filter(|_| word_start) {
            Some(quoted) => match quoted.find('"') {
                Some(end) => (&quoted[..end], end + 2),
                None => ("", quoted.len() + 1),
            },
            None => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                (&rest[..end], end)
            }
        };
        if word_start && !word.is_empty() {
            out.push(word);
        }
        at = start + 1 + used;
    }
    out
}

/// `text` with each `@path` mention `swap` gives another path for written as a mention of that
/// one (`mention_of`, so quoted when it has whitespace), in its place; the rest as it was. `swap`
/// sees the mention as written (without its quotes), and, when that gives nothing, without the
/// punctuation a sentence puts after it (`@a.mov,`), which then stays after the new mention.
pub fn rewrite_mentions(text: &str, mut swap: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut copied = 0;
    while let Some(i) = text[at..].find('@') {
        let start = at + i;
        let word_start = text[..start]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let rest = &text[start + 1..];
        let (word, used, quoted) = match rest.strip_prefix('"').filter(|_| word_start) {
            Some(q) => match q.find('"') {
                Some(end) => (&q[..end], end + 2, true),
                None => ("", q.len() + 1, true),
            },
            None => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                (&rest[..end], end, false)
            }
        };
        let end = start + 1 + used;
        if word_start && !word.is_empty() {
            let trimmed = word.trim_end_matches([',', '.', ';', ':', ')', '!', '?']);
            let swapped = swap(word).map(|p| (p, "")).or_else(|| {
                (!quoted && trimmed.len() < word.len() && !trimmed.is_empty())
                    .then(|| swap(trimmed).map(|p| (p, &word[trimmed.len()..])))
                    .flatten()
            });
            if let Some((path, after)) = swapped {
                out.push_str(&text[copied..start]);
                out.push_str(&mention_of(&path));
                out.push_str(after);
                copied = end;
            }
        }
        at = end.min(text.len()).max(start + 1);
    }
    out.push_str(&text[copied..]);
    out
}

/// The video files a message names as `@path` (how a file attached to a message is sent), on disk:
/// absolute, `~/`, or relative to `cwd`. In order, each once.
pub fn mentioned_videos(text: &str, cwd: Option<&Path>) -> Vec<PathBuf> {
    // The name first: every message on screen asks on every frame, and most of what it names
    // isn't a video, so only a video's name costs a look at the disk.
    mentioned_paths(text, cwd, |p| {
        is_video_name(&p.to_string_lossy()) && p.is_file()
    })
}

/// Every file a message names as `@path`, on disk: absolute, `~/`, or relative to `cwd`. In
/// order, each once. (A study session copies them into its sources.)
pub fn mentioned_files(text: &str, cwd: Option<&Path>) -> Vec<PathBuf> {
    mentioned_paths(text, cwd, Path::is_file)
}

/// Every folder a message names as `@path` (the + menu's picker takes folders too), on disk. In
/// order, each once. (A study session reads them where they are.)
pub fn mentioned_dirs(text: &str, cwd: Option<&Path>) -> Vec<PathBuf> {
    mentioned_paths(text, cwd, Path::is_dir)
}

/// A message's own words, and the files sent with it: the `@path` mentions at its end that name
/// an absolute (or `~/`) path `exists` says is there, which is how the composer adds files to a
/// message. What's left is the words as written, without trailing whitespace. A mention among the
/// words (typed with the `@` picker, a relative path, one that's gone) stays in them, and so does
/// every mention before it.
pub fn split_attached(text: &str, exists: impl Fn(&Path) -> bool) -> (&str, Vec<PathBuf>) {
    split_attached_by(text, |raw| {
        let path = if let Some(home_relative) = raw.strip_prefix("~/") {
            crate::paths::home().join(home_relative)
        } else if Path::new(raw).is_absolute() {
            PathBuf::from(raw)
        } else {
            return None;
        };
        exists(&path).then_some(path)
    })
}

/// `split_attached`, where `file` says which file a mention (as written, without its `@` and
/// quotes) names, if one: a message of another computer's has paths as that one writes them.
pub fn split_attached_by(
    text: &str,
    file: impl Fn(&str) -> Option<PathBuf>,
) -> (&str, Vec<PathBuf>) {
    let mut rest = text.trim_end();
    let mut found = Vec::new();
    loop {
        let (start, raw) = match rest.strip_suffix('"') {
            // `@"a path with spaces"`.
            Some(body) => {
                let Some(open) = body.rfind("@\"") else { break };
                let raw = &body[open + 2..];
                if raw.contains('"') {
                    break;
                }
                (open, raw)
            }
            None => {
                let start = rest
                    .char_indices()
                    .rev()
                    .find(|(_, c)| c.is_whitespace())
                    .map_or(0, |(i, c)| i + c.len_utf8());
                let Some(raw) = rest[start..].strip_prefix('@') else {
                    break;
                };
                (start, raw)
            }
        };
        // Only at the start of a word: `me@host` isn't a mention.
        let word_start = rest[..start]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let Some(path) = file(raw).filter(|_| word_start) else {
            break;
        };
        found.push(path);
        rest = rest[..start].trim_end();
    }
    found.reverse();
    (rest, found)
}

fn mentioned_paths(text: &str, cwd: Option<&Path>, keep: fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for raw in mention_words(text) {
        let raw = raw.trim_end_matches([',', '.', ';', ':', ')', '!', '?']);
        let path = if let Some(rest) = raw.strip_prefix("~/") {
            crate::paths::home().join(rest)
        } else if Path::new(raw).is_absolute() {
            PathBuf::from(raw)
        } else if let Some(cwd) = cwd {
            cwd.join(raw)
        } else {
            continue;
        };
        // Another computer's (`\\server\share`): looking would connect there.
        if crate::paths::reaches_out(&path, cwd) {
            continue;
        }
        if keep(&path) && !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// Seconds as `m:ss` (`h:mm:ss` from an hour), for a frame's label.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.).floor() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mentions of this Mac's files become mentions of the other machine's copies, in place; a
    /// Windows path with spaces is quoted, punctuation after a mention stays, `me@host` and
    /// mentions it has nothing for are left as they are.
    #[test]
    fn mentions_are_rewritten_in_place() {
        let swap = |w: &str| match w {
            "/Users/me/clip.mov" => {
                Some(r"C:\Users\T\AppData\Roaming\Trek\uploads\Mac 2026 clip.mov".to_string())
            }
            "/Users/me/My Notes.txt" => Some("/Users/t/uploads/Mac notes.txt".to_string()),
            "~/a.pdf" => Some("/home/t/a.pdf".to_string()),
            _ => None,
        };
        assert_eq!(
            rewrite_mentions(
                "see @/Users/me/clip.mov, and @\"/Users/me/My Notes.txt\" then @~/a.pdf. mail me@/Users/me/clip.mov or @src/main.rs @/elsewhere",
                swap
            ),
            "see @\"C:\\Users\\T\\AppData\\Roaming\\Trek\\uploads\\Mac 2026 clip.mov\", and @\"/Users/t/uploads/Mac notes.txt\" then @/home/t/a.pdf. mail me@/Users/me/clip.mov or @src/main.rs @/elsewhere"
        );
        // Nothing to swap: the text as it was, to the byte.
        for text in ["", "@", "@\"unclosed", "plain words", "a @ b @@x"] {
            assert_eq!(rewrite_mentions(text, |_| None), text);
        }
        // And back: the other machine's path, quoted, to this Mac's.
        let there = r"C:\Users\T\AppData\Roaming\Trek\uploads\Mac 2026 clip.mov";
        let sent = format!("what's in this? {}", mention_of(there));
        assert_eq!(
            rewrite_mentions(&sent, |w| (w == there).then(|| "/Users/me/clip.mov".into())),
            "what's in this? @/Users/me/clip.mov"
        );
    }

    #[test]
    fn files_sent_with_a_message_are_the_mentions_at_its_end() {
        let here = |p: &Path| !p.to_string_lossy().contains("gone");
        // Absolute on every platform.
        let dir = std::env::temp_dir().join("x");
        let (a, b, gone) = (
            dir.join("clip.mov"),
            dir.join("Quarterly Report.pdf"),
            dir.join("gone.mov"),
        );
        let at = |p: &PathBuf| mention_of(&p.display().to_string());
        // As the composer writes them: after the words, the quoted one with its space.
        let text = format!("what's in these? {} {} ", at(&a), at(&b));
        assert!(at(&b).starts_with("@\""));
        assert_eq!(
            split_attached(&text, here),
            ("what's in these?", vec![a.clone(), b.clone()])
        );
        // Only files: no words left.
        assert_eq!(
            split_attached(&format!("{}\n", at(&a)), here),
            ("", vec![a.clone()])
        );
        // Another computer's, as it writes them.
        let theirs = r"C:\Users\me\log.txt";
        let known = |raw: &str| (raw == theirs).then(|| PathBuf::from(raw));
        assert_eq!(
            split_attached_by(&format!("why? @{theirs}"), known),
            ("why?", vec![PathBuf::from(theirs)])
        );
        // A mention among the words is part of them, and so is all before it.
        let inline = format!("see {} first, then", at(&a));
        assert_eq!(
            split_attached(&format!("{inline} {}", at(&a)), here),
            (inline.as_str(), vec![a.clone()])
        );
        // The `@` picker's relative mentions, a file that's gone and an address stay words.
        let gone_one = format!("the old one {}", at(&gone));
        let address = format!("mail me{}", at(&a));
        for text in [
            "fix @src/main.rs",
            gone_one.as_str(),
            address.as_str(),
            "plain words",
            "",
        ] {
            assert_eq!(split_attached(text, here), (text, vec![]), "{text:?}");
        }
        // A gone one stops the peeling: what's before it stays too.
        let stuck = format!("hi {} {}", at(&a), at(&gone));
        assert_eq!(split_attached(&stuck, here), (stuck.as_str(), vec![]));
        assert_eq!(
            split_attached("@~/Movies/a.mov", |_| true),
            ("", vec![crate::paths::home().join("Movies/a.mov")])
        );
    }

    #[test]
    fn watch_calls_are_known_by_any_agents_name_for_them() {
        assert!(is_watch_call("mcp__trek-video__watch_video"));
        assert!(is_watch_call("trek-video_watch_video"), "OpenCode's naming");
        assert!(is_watch_call("watch_video"));
        assert!(!is_watch_call("mcp__trek-video__watch_videos"));
        assert!(
            !is_watch_call("other_watch_video"),
            "another server's tool of the same name"
        );
        assert!(
            is_watch_call("mcp__someone__watch_video"),
            "Claude's naming, whoever serves it: the manifest decides"
        );
    }

    #[test]
    fn a_manifest_is_read_with_only_its_own_frames() {
        let dir = std::env::temp_dir().join(format!("trek-media-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("frames")).unwrap();
        std::fs::write(dir.join("frames/frame-001.jpg"), b"jpg").unwrap();
        std::fs::write(dir.join("frames/frame-002.jpg"), b"jpg").unwrap();
        let video = dir.join("download.mp4");
        std::fs::write(&video, b"mp4").unwrap();
        let manifest = dir.join(MANIFEST);
        let body = serde_json::json!({
            "source": "https://example.com/a.mp4", "video": video, "duration": 3.0, "width": 320, "height": 240, "start": 0, "end": 3,
            "frames": [{"t": 0.5, "file": "frames/frame-001.jpg"}, {"t": 1.5, "file": "../outside.jpg"}, {"t": 2.5, "file": "frames/frame-002.jpg"}, {"t": 2.9, "file": "frames/gone.jpg"}],
            "transcript": [{"start": 0.1, "end": 1.0, "text": "hi"}],
        });
        std::fs::write(&manifest, body.to_string()).unwrap();
        let output = format!(
            "Watched https://example.com/a.mp4\nManifest: {}\nVideo: 0:03.0 long",
            manifest.display()
        );
        assert_eq!(manifest_in(&output), Some(manifest.clone()));
        assert_eq!(manifest_in("Manifest: relative/watch.json"), None);
        assert_eq!(manifest_in("Manifest: /etc/passwd"), None);
        let w = read_watch(&manifest).unwrap();
        assert_eq!(w.source, "https://example.com/a.mp4");
        assert_eq!(w.video, Some(video.clone()));
        assert_eq!(w.duration, Some(3.));
        assert_eq!(
            w.frames,
            vec![
                Frame {
                    t: 0.5,
                    path: dir.join("frames/frame-001.jpg")
                },
                Frame {
                    t: 2.5,
                    path: dir.join("frames/frame-002.jpg")
                }
            ]
        );
        std::fs::remove_file(&video).unwrap();
        assert_eq!(
            read_watch(&manifest).unwrap().video,
            None,
            "a download cleared since"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_videos_are_https_links_to_video_files() {
        assert_eq!(
            remote_video("https://cdn.example.com/clip.mp4"),
            Some("https://cdn.example.com/clip.mp4".into())
        );
        assert!(remote_video("https://cdn.example.com/clip.WEBM?sig=1#t=3").is_some());
        assert!(remote_video("http://cdn.example.com/clip.mp4").is_none());
        assert!(remote_video("https://cdn.example.com/page.html").is_none());
        assert!(
            remote_video("https://cdn.example.com/?file=clip.mp4").is_none(),
            "the path decides, not the query"
        );
        assert!(remote_video("https://a@b.com/clip.mp4").is_none());
        assert!(remote_video("https://cdn.example.com/a\".mp4").is_none());
        assert!(remote_video("https://www.youtube.com/watch?v=x").is_none());
    }

    #[test]
    fn attached_videos_are_found_in_a_message() {
        let dir = std::env::temp_dir().join(format!("trek-media-mention-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mov");
        std::fs::write(&clip, b"x").unwrap();
        let text = format!(
            "What happens here? @{} and @clip.mov, again @{}. Not @notes.md or @gone.mp4",
            clip.display(),
            clip.display()
        );
        assert_eq!(mentioned_videos(&text, Some(&dir)), vec![clip.clone()]);
        assert!(
            mentioned_videos("@clip.mov", None).is_empty(),
            "relative needs a folder"
        );
        assert_eq!(mentioned_videos("@clip.mov", Some(&dir)), vec![clip]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn attached_videos_with_spaces_in_their_path_are_found() {
        let dir = std::env::temp_dir().join(format!("trek-media-spaced-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("My Clip.mp4");
        std::fs::write(&clip, b"x").unwrap();
        let said = format!("look {} please", mention_of(&clip.display().to_string()));
        assert!(said.contains("@\""), "{said}");
        assert_eq!(mentioned_videos(&said, Some(&dir)), vec![clip.clone()]);
        assert_eq!(
            mentioned_videos("see @\"My Clip.mp4\".", Some(&dir)),
            vec![clip]
        );
        assert_eq!(
            mention_of("/a/b.mp4"),
            "@/a/b.mp4",
            "no quotes without a space"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(0.5), "0:00");
        assert_eq!(clock(75.9), "1:15");
        assert_eq!(clock(3725.), "1:02:05");
    }

    #[test]
    fn the_cache_is_with_the_data_when_trek_is_isolated() {
        // trek-core's tests are isolated.
        assert!(video_cache_dir().starts_with(crate::paths::data_dir()));
        assert!(video_cache_dir().ends_with("cache/videos"));
    }
}
