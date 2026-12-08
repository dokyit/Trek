//! What a working thread is doing, in words a glance can take: the iPhone's Live Activity says
//! "Running the trek-remote tests" or "Editing PhoneHost.swift", never the command it ran or a
//! folder on this Mac. `activity::op` keeps the call's own text for the transcript; this is the
//! line under a title on the Lock Screen.

use crate::activity::{self, ToolKind};
use trek_core::store::{Item, ToolStatus};
use trek_remote::protocol as tr;

/// The step under way, from the thread's items: the call running now, in words; between calls,
/// the agent's latest reasoning headline, or "Thinking".
pub fn current(items: &[Item]) -> Option<String> {
    for item in items.iter().rev() {
        match item {
            Item::Tool {
                title,
                detail,
                status: ToolStatus::Running,
                ..
            } => return Some(step(title, detail)),
            Item::User { .. } => break,
            _ => {}
        }
    }
    let trail = activity::trail(items);
    Some(
        trail
            .and_then(|t| t.headline)
            .unwrap_or_else(|| "Thinking".to_string()),
    )
}

/// How far through its plan the turn is, when the agent keeps one: the latest plan row since
/// the user last wrote. Its output lists the steps ("✓ Read code\n→ Fix it\n○ Test"); a row
/// without them says "2 of 5 steps done" or "All 5 steps done".
pub fn progress(items: &[Item]) -> Option<tr::StepProgress> {
    for item in items.iter().rev() {
        match item {
            Item::Tool {
                title,
                detail,
                output,
                ..
            } if title == "Update plan" => return plan_progress(detail, output),
            Item::User { .. } => break,
            _ => {}
        }
    }
    None
}

fn plan_progress(detail: &str, output: &str) -> Option<tr::StepProgress> {
    let marks: Vec<char> = output
        .lines()
        .filter_map(|l| l.trim_start().chars().next())
        .filter(|c| matches!(c, '✓' | '→' | '○'))
        .collect();
    if !marks.is_empty() {
        return Some(tr::StepProgress {
            done: marks.iter().filter(|c| **c == '✓').count() as u32,
            total: marks.len() as u32,
        });
    }
    let detail = detail.trim();
    if let Some(n) = detail
        .strip_prefix("All ")
        .and_then(|r| r.strip_suffix(" steps done"))
    {
        let n = n.parse().ok()?;
        return Some(tr::StepProgress { done: n, total: n });
    }
    let (done, rest) = detail.split_once(" of ")?;
    let total = rest.strip_suffix(" steps done")?;
    Some(tr::StepProgress {
        done: done.parse().ok()?,
        total: total.parse().ok()?,
    })
}

/// One tool call as a step, in words. Files by name only; commands by what they do.
pub fn step(title: &str, detail: &str) -> String {
    let detail = detail.trim();
    match activity::tool_kind(title) {
        ToolKind::Edit | ToolKind::Read => {
            let files: Vec<&str> = detail
                .split(", ")
                .map(file_name)
                .filter(|p| !p.is_empty())
                .collect();
            let verb = if title.starts_with("Wr") {
                "Writing"
            } else if title.starts_with("Edit") {
                "Editing"
            } else {
                "Reading"
            };
            match files.as_slice() {
                [] => format!("{verb} files"),
                [one] => format!("{verb} {one}"),
                [one, rest @ ..] => format!("{verb} {one} and {} more", rest.len()),
            }
        }
        ToolKind::Command => command(detail),
        ToolKind::Search => "Searching the project".to_string(),
        _ if title == "Delete" => format!("Deleting {}", file_name(detail)),
        _ if title == "Move" => format!("Moving {}", file_name(detail)),
        // An active plan step is the agent's own words for what it's on ("Fixing the bug").
        _ if title == "Update plan" && !detail.is_empty() && !detail.ends_with("steps done") => {
            clip(detail)
        }
        _ => clip(&activity::phrase(title, detail, None)),
    }
}

/// A shell command as what it does: the command that matters in a chain (not `cd`, not what
/// its output is piped through), then a phrase for well-known tools, else "Running <program>".
pub fn command(line: &str) -> String {
    let words = main_command(line);
    let Some(program) = words.first().map(|p| file_name(p).to_string()) else {
        return "Running a command".to_string();
    };
    let sub = words.get(1).map(String::as_str).unwrap_or_default();
    let third = words.get(2).map(String::as_str).unwrap_or_default();
    let has = |w: &str| words.iter().skip(1).any(|x| x == w);
    let flag = |f: &str| {
        words
            .iter()
            .position(|x| x == f)
            .and_then(|i| words.get(i + 1))
            .map(String::as_str)
    };
    let ios = || {
        let l = line.to_ascii_lowercase();
        l.contains("ios") || l.contains("iphone") || l.contains("simulator")
    };
    let phrase = match program.as_str() {
        "cargo" => {
            let package = flag("-p").or_else(|| flag("--package"));
            let of = |what: &str| match package {
                Some(p) => format!("{what} {p}"),
                None => what.to_string(),
            };
            match sub {
                "test" | "t" | "nextest" => match package {
                    Some(p) => format!("Running the {p} tests"),
                    None => "Running the Rust tests".to_string(),
                },
                "build" | "b" => of("Building"),
                "check" | "c" | "clippy" => of("Checking"),
                "fmt" => "Formatting the code".to_string(),
                "run" | "r" => of("Running"),
                _ => String::new(),
            }
        }
        "xcodebuild" if has("test") || has("test-without-building") => if ios() {
            "Running the iOS tests"
        } else {
            "Running the Xcode tests"
        }
        .to_string(),
        "xcodebuild" if has("archive") => "Archiving the app".to_string(),
        "xcodebuild" => if ios() {
            "Building the iOS app"
        } else {
            "Building in Xcode"
        }
        .to_string(),
        "swift" if sub == "test" => "Running the Swift tests".to_string(),
        "gh" => match (sub, third) {
            ("pr", "checks") if has("--watch") => "Waiting for CI".to_string(),
            ("pr", "checks") => "Checking CI".to_string(),
            ("run", "watch") => "Waiting for CI".to_string(),
            ("run", "view" | "list") => "Checking CI".to_string(),
            ("pr", "create") => "Opening a pull request".to_string(),
            ("pr", "merge") => "Merging the pull request".to_string(),
            ("pr", "view" | "diff") => "Reading the pull request".to_string(),
            ("pr", "edit") => "Updating the pull request".to_string(),
            ("workflow", "run") => "Starting a workflow".to_string(),
            ("release", _) => "Working on a release".to_string(),
            ("issue", _) => "Reading issues".to_string(),
            _ => "Checking GitHub".to_string(),
        },
        "git" => match sub {
            "push" => "Pushing the branch",
            "commit" => "Committing",
            "pull" => "Pulling",
            "fetch" => "Fetching",
            "rebase" => "Rebasing",
            "merge" => "Merging",
            "checkout" | "switch" => "Switching branches",
            "worktree" => "Setting up a worktree",
            "add" => "Staging changes",
            "clone" => "Cloning",
            _ => "Reviewing changes",
        }
        .to_string(),
        _ => String::new(),
    };
    if !phrase.is_empty() {
        return phrase;
    }
    match activity::command_phrase(&words.join(" ")) {
        "Exploring the project" => "Looking through the project".to_string(),
        "Running commands" | "Running a script" => {
            // A script run by an interpreter goes by the script's name.
            let script = matches!(
                program.as_str(),
                "python" | "python3" | "node" | "deno" | "ruby" | "bash" | "sh" | "zsh"
            )
            .then(|| words.iter().skip(1).find(|w| !w.starts_with('-')))
            .flatten()
            .map(|s| file_name(s).to_string());
            clip(&format!("Running {}", script.unwrap_or(program)))
        }
        other => other.to_string(),
    }
}

/// The words of the command that matters: chains split on `&&`, `||` and `;`, the last link that
/// does something (not `cd`, `export`, `echo` and the like), the first stage of a pipe (what
/// `| tail` reads is the work), without environment assignments and wrappers like `timeout 60`.
fn main_command(line: &str) -> Vec<String> {
    let line = line
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ; ");
    let links: Vec<Vec<String>> = line
        .split("&&")
        .flat_map(|s| s.split("||"))
        .flat_map(|s| s.split(';'))
        .map(|s| s.split('|').next().unwrap_or_default())
        .map(words)
        .filter(|w| !w.is_empty())
        .collect();
    let noise = |w: &[String]| {
        matches!(
            w[0].as_str(),
            "cd" | "export"
                | "source"
                | "."
                | "set"
                | "echo"
                | "printf"
                | "sleep"
                | "true"
                | "unset"
                | "pushd"
                | "popd"
                | "mkdir"
                | "ulimit"
        )
    };
    links
        .iter()
        .rev()
        .find(|w| !noise(w))
        .or(links.last())
        .cloned()
        .unwrap_or_default()
}

fn words(segment: &str) -> Vec<String> {
    let all: Vec<String> = segment
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c| matches!(c, '"' | '\'' | '(' | ')'))
                .to_string()
        })
        .filter(|w| !w.is_empty() && !w.starts_with("2>") && w != ">" && !w.starts_with(">"))
        .collect();
    let mut i = 0;
    while i < all.len() {
        let w = all[i].as_str();
        if w.contains('=') && !w.starts_with('-') {
            i += 1;
        } else if matches!(
            w,
            "sudo" | "time" | "env" | "exec" | "command" | "nice" | "nohup" | "caffeinate"
        ) {
            i += 1;
            while all.get(i).is_some_and(|w| w.starts_with('-')) {
                i += 1;
            }
        } else if w == "timeout" || w == "gtimeout" {
            // `timeout 560 gh …`: its flags, then the duration.
            i += 1;
            while all.get(i).is_some_and(|w| w.starts_with('-')) {
                i += 1;
            }
            i += 1;
        } else if w == "lockf" || w == "flock" {
            // `lockf -k -t 3000 /tmp/x.lock cargo …`: flags (and `-t`'s value), then the file.
            i += 1;
            while let Some(f) = all.get(i).filter(|w| w.starts_with('-')) {
                i += if f == "-t" || f == "-w" { 2 } else { 1 };
            }
            i += 1;
        } else if w == "xcrun" && all.get(i + 1).is_some_and(|n| n == "xcodebuild") {
            i += 1;
        } else {
            break;
        }
    }
    all.into_iter().skip(i).collect()
}

/// The last part of a path, never the folders it's in: `/Users/x/a/b.rs` → `b.rs`.
fn file_name(path: &str) -> &str {
    let path = path.trim().trim_end_matches('/');
    path.rsplit('/').next().unwrap_or(path)
}

/// Kept to what a line on the Lock Screen holds.
fn clip(text: &str) -> String {
    const MOST: usize = 48;
    let text = text.trim();
    if text.chars().count() <= MOST {
        return text.to_string();
    }
    let cut: String = text.chars().take(MOST - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_read_as_what_they_do() {
        let home = "cd \"/Users/me/Library/Application Support/dev.trek.Trek/worktrees/Trek/push-via-icloud-cloudkit\"";
        assert_eq!(
            command(&format!(
                "{home} && cargo test -p trek-remote 2>&1 | tail -30"
            )),
            "Running the trek-remote tests"
        );
        assert_eq!(command("cargo test --workspace"), "Running the Rust tests");
        assert_eq!(
            command(
                "CARGO_BUILD_JOBS=6 lockf -k -t 3000 /tmp/trek-cargo.lock cargo build -p trek-app"
            ),
            "Building trek-app"
        );
        assert_eq!(command("cargo clippy --all-targets"), "Checking");
        assert_eq!(
            command(
                "cd ios && xcodebuild test -scheme Trek -destination 'platform=iOS Simulator,name=iPhone 17'"
            ),
            "Running the iOS tests"
        );
        assert_eq!(
            command("xcodebuild -scheme Trek -sdk iphoneos build"),
            "Building the iOS app"
        );
        assert_eq!(
            command("timeout 560 gh pr checks 201 --watch"),
            "Waiting for CI"
        );
        assert_eq!(
            command("gh pr create --title x --body y"),
            "Opening a pull request"
        );
        assert_eq!(command("git push -u origin trek/x"), "Pushing the branch");
        assert_eq!(
            command("git status && git diff --stat"),
            "Reviewing changes"
        );
        assert_eq!(command("npm test"), "Running tests");
        assert_eq!(
            command("rg -n foo crates | head"),
            "Looking through the project"
        );
        assert_eq!(
            command("python3 /Users/me/scripts/stamp.py --dry"),
            "Running stamp.py"
        );
        assert_eq!(
            command("./bin/agent-cli status --json"),
            "Running agent-cli"
        );
        assert_eq!(
            command("/opt/homebrew/bin/ffmpeg -i a.mov b.mp4"),
            "Running ffmpeg"
        );
        assert_eq!(command(""), "Running a command");
    }

    #[test]
    fn never_a_folder() {
        for line in [
            "cd /Users/me/Developer/Trek && /Users/me/Developer/Trek/target/debug/trek --flag",
            "cd ~/Library/x && ls",
            "/Users/me/.cargo/bin/sccache --show-stats",
        ] {
            let said = command(line);
            assert!(
                !said.contains('/') && !said.contains('~'),
                "{line} → {said}"
            );
        }
        assert_eq!(
            step(
                "Edit",
                "/Users/me/Developer/Trek/ios/Trek/Phone/PhoneHost.swift"
            ),
            "Editing PhoneHost.swift"
        );
        assert_eq!(step("Write", "/tmp/notes.md"), "Writing notes.md");
        assert_eq!(
            step("Read", "src/a.rs, src/b.rs, src/c.rs"),
            "Reading a.rs and 2 more"
        );
    }

    #[test]
    fn other_calls_read_as_phrases() {
        assert_eq!(step("Run command", "cargo test"), "Running the Rust tests");
        assert_eq!(step("Search", "fn main"), "Searching the project");
        assert_eq!(step("Search the web", "rust"), "Searching the web");
        assert_eq!(step("Fetch", "https://docs.rs/serde"), "Reading docs.rs");
        assert_eq!(step("Update plan", "Fixing the bug"), "Fixing the bug");
        assert_eq!(step("Update plan", "2 of 5 steps done"), "Planning");
    }

    #[test]
    fn plan_progress_counts_steps() {
        let p = plan_progress("Fix it", "✓ Read code\n→ Fix it\n○ Test").unwrap();
        assert_eq!((p.done, p.total), (1, 3));
        let p = plan_progress("2 of 5 steps done", "").unwrap();
        assert_eq!((p.done, p.total), (2, 5));
        let p = plan_progress("All 4 steps done", "").unwrap();
        assert_eq!((p.done, p.total), (4, 4));
        assert!(plan_progress("Fix it", "Todos have been modified").is_none());
    }

    #[test]
    fn between_calls_it_is_thinking() {
        let tool = |status| Item::Tool {
            id: "t".into(),
            title: "Run command".into(),
            detail: "cd /x && cargo build".into(),
            output: String::new(),
            status,
        };
        assert_eq!(
            current(&[tool(ToolStatus::Running)]).as_deref(),
            Some("Building")
        );
        assert_eq!(
            current(&[tool(ToolStatus::Done)]).as_deref(),
            Some("Thinking")
        );
    }
}
