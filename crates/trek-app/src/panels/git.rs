//! Source control: branch, changed files with stats, a diff viewer, commit and push. For a thread
//! in a worktree it reviews what the thread changed against its base (its commits and what isn't
//! committed yet), and takes the work further: revert a file, commit, push, open a pull request,
//! merge into the base, remove the worktree. It also shows what one turn of a thread changed
//! (`show_turn`, from the card under the turn's answer): between the checkpoints around it.

use crate::diff_review::{self, Arrive, Card, DiffReview, Draft, Nav, ReviewHost};
use crate::fluent;
use crate::palette;
use crate::scale::{radius, text, to_rems};
use crate::ui::Tip as _;
use crate::workspace::{Scope, TurnRange, Workspace, WorkspaceEvent};
use gpui_kit::base::ScrollbarHandle;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
    WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use trek_core::file_kind::LineBreakdown;
use trek_core::worktree::{self, Change, MergeBlock, Review, Worktree};
use trek_i18n::{Said, said, t};

#[derive(Clone, Debug)]
pub struct FileChange {
    pub path: String,
    pub status: String,
    pub additions: i64,
    pub deletions: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub is_repo: bool,
    pub branch: String,
    /// (behind, ahead) its upstream.
    pub upstream: Option<(u32, u32)>,
    /// The repository has a remote at all, to push to.
    pub has_remote: bool,
    pub files: Vec<FileChange>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum LineKind {
    Add,
    Del,
    Hunk,
    Meta,
    Ctx,
    /// Something Trek says about the diff (it was cut short), not a line of it.
    Note,
}

pub fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    // No optional locks: a status refresh mustn't hold index.lock while a switch or commit runs.
    let out = trek_core::procs::command("git")
        .args(args)
        .current_dir(cwd)
        .env("PATH", trek_core::detect::login_path())
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Never wait on a prompt nobody can see (a login for a push, an editor for a merge
        // message): the action fails and says so instead of the button spinning for good.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .output()
        .map_err(|e| {
            // No git to run is the user's to fix, and says how.
            if trek_core::git::git_binary().is_err() {
                trek_core::git::GitMissing::said().into()
            } else {
                e.to_string()
            }
        })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// `git` for questions that change nothing: through `trek_core::git::read_only`, so the folder's
/// own config runs nothing (fsmonitor, hooks) and takes no lock.
pub fn git_read(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let out = trek_core::git::read_only(cwd)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// How long a failed git action's toast stays up: a sentence to read, and a click for the rest.
const FAILURE_LIFETIME: std::time::Duration = std::time::Duration::from_secs(12);

/// What a failed git or gh action says, in one plain line, and what git itself printed when that's
/// more (`None` when the line is all of it).
pub(crate) fn failure_text(raw: &str, fallback: &str) -> (String, Option<String>) {
    let raw = raw.trim();
    let said = trek_core::git::explain_failure(raw)
        .unwrap_or_else(|| crate::workspace::git_error(raw, fallback));
    let line = said.shown().into_owned();
    let detail = (!raw.is_empty() && raw != line && said != raw).then(|| {
        // The end is what matters (git prints its verdict last); long hook output is cut.
        const MAX: usize = 1_500;
        match raw.char_indices().rev().nth(MAX) {
            Some((at, _)) => format!("…{}", &raw[at..]),
            None => raw.to_string(),
        }
    });
    (line, detail)
}

/// The toast for a failed git or gh action: the plain line, kept long enough to read, and a click
/// shows everything git said.
pub(crate) fn failure_toast(raw: &str, fallback: &str) -> crate::toast::Toast {
    let (line, detail) = failure_text(raw, fallback);
    let Some(detail) = detail else {
        return crate::toast::Toast::error(line).lifetime(FAILURE_LIFETIME);
    };
    crate::toast::Toast::error(t!("git-failure-more", line = line))
        .lifetime(FAILURE_LIFETIME)
        .on_click(move |_, window, cx| {
            let detail = detail.clone();
            window.open_alert_dialog(cx, move |alert, _, _| {
                alert.title(t!("git-answer")).description(detail.clone())
            });
        })
}

/// "New branch…": ask for a name, then `git switch -c` in `cwd` (a dirty tree comes along, as git
/// does it). Said by toast, plainly; the branch chip and the overview read the new branch at once.
pub fn open_new_branch_dialog(
    ws: Entity<Workspace>,
    cwd: PathBuf,
    window: &mut Window,
    cx: &mut App,
) {
    use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
    use gpui_kit::component::input::InputEvent;
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("git-branch-name")));
    {
        let (ws, cwd) = (ws.clone(), cwd.clone());
        window
            .subscribe(&input, cx, move |input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let name = input.read(cx).value().to_string();
                    if create_branch(ws.clone(), cwd.clone(), &name, window, cx) {
                        window.close_dialog(cx);
                    }
                }
            })
            .detach();
    }
    let focus = input.clone();
    window.defer(cx, move |window, cx| {
        focus.update(cx, |s, cx| s.focus(window, cx))
    });
    window.open_dialog(cx, move |dialog, _, _| {
        let (input2, ws, cwd) = (input.clone(), ws.clone(), cwd.clone());
        dialog
            .title(t!("git-branch-new"))
            .w(px(440.))
            .child(Input::new(&input).small())
            .footer(
                DialogFooter::new()
                    .gap_2()
                    .child(
                        DialogClose::new().child(
                            Button::new("cancel-new-branch")
                                .small()
                                .ghost()
                                .label(t!("connections-cancel")),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("do-new-branch")
                                .small()
                                .primary()
                                .label(t!("git-branch-create"))
                                .on_click(move |_, window, cx| {
                                    let name = input2.read(cx).value().to_string();
                                    create_branch(ws.clone(), cwd.clone(), &name, window, cx);
                                }),
                        ),
                    ),
            )
    });
}

/// A branch name as typed: runs of spaces become dashes (git won't take them); `None` when
/// there's nothing to make a branch of.
fn branch_name(typed: &str) -> Option<String> {
    let name = typed.split_whitespace().collect::<Vec<_>>().join("-");
    (!name.is_empty() && !name.starts_with('-')).then_some(name)
}

/// Make the branch and switch to it; false (and a word on why) when it can't be tried.
fn create_branch(
    ws: Entity<Workspace>,
    cwd: PathBuf,
    typed: &str,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(name) = branch_name(typed) else {
        crate::toast::push(window, t!("git-branch-name-first"), cx);
        return false;
    };
    if let Some(why) = ws.read(cx).switch_blocked(&cwd) {
        crate::toast::push(window, why.shown().into_owned(), cx);
        return false;
    }
    let (dir, branch) = (cwd.clone(), name.clone());
    let work = cx
        .background_executor()
        .spawn(async move { git(&dir, &["switch", "-c", &branch]) });
    window
        .spawn(cx, async move |cx| {
            let result = work.await;
            let _ = cx.update(|window, cx| {
                match result {
                    Ok(_) => crate::toast::push(window, t!("git-branch-made", name = name), cx),
                    Err(e) => {
                        crate::toast::push(window, failure_toast(&e, &t!("git-branch-failed")), cx)
                    }
                }
                ws.update(cx, |ws, cx| ws.refresh_checkout(cwd, cx));
            });
        })
        .detach();
    true
}

/// The top of the repository holding `cwd`: `git status` and `git diff` name paths from it, and
/// `cwd` can be a folder inside the repository. `cwd` itself when git doesn't say.
fn repo_top(cwd: &Path) -> PathBuf {
    git_read(cwd, &["rev-parse", "--show-toplevel"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| cwd.to_path_buf())
}

pub fn snapshot(cwd: &Path) -> Snapshot {
    if git_read(cwd, &["rev-parse", "--is-inside-work-tree"]).is_err() {
        return Snapshot::default();
    }
    let top = repo_top(cwd);
    let branch = git_read(cwd, &["branch", "--show-current"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let upstream = git_read(cwd, &["rev-list", "--left-right", "--count", "@{u}...HEAD"])
        .ok()
        .and_then(|s| {
            let mut it = s.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
            Some((it.next()?, it.next()?))
        });
    // NUL-separated (`-z`): git prints a path with a non-ASCII or odd character quoted otherwise,
    // and the quoted text is no path.
    let numstat = git_read(cwd, &["diff", "HEAD", "--numstat", "-z"])
        .or_else(|_| git_read(cwd, &["diff", "--cached", "--numstat", "-z"]))
        .unwrap_or_default();
    let stats = parse_numstat(&numstat);
    let mut files = Vec::new();
    for (status, path) in parse_status(
        &git_read(cwd, &["status", "--porcelain=v1", "-z", "-uall"]).unwrap_or_default(),
    ) {
        let (additions, deletions) = match stats.get(&path) {
            Some(s) => *s,
            None if status == "??" => (
                untracked_text(&top.join(&path))
                    .map(|s| s.lines().count() as i64)
                    .unwrap_or(0),
                0,
            ),
            None => (0, 0),
        };
        files.push(FileChange {
            path,
            status,
            additions,
            deletions,
        });
    }
    let has_remote = git_read(cwd, &["remote"]).is_ok_and(|r| !r.trim().is_empty());
    Snapshot {
        is_repo: true,
        branch,
        upstream,
        has_remote,
        files,
    }
}

/// The line under a worktree's Create pull request button: why it can't be pressed, or what a
/// pull request made now leaves out (what isn't committed isn't in it).
fn pr_note(
    no_pr_yet: bool,
    block: Option<worktree::PrBlock>,
    ahead: usize,
    uncommitted: usize,
) -> Option<String> {
    if !no_pr_yet || ahead == 0 {
        return None;
    }
    match block {
        Some(block) => Some(block.explain().shown().into_owned()),
        None if uncommitted > 0 => Some(t!("git-pr-leaves-out", count = uncommitted)),
        None => None,
    }
}

/// What the panel's buttons do; the one under way is the panel's `busy`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Commit,
    Push,
    Pull,
    Merge,
    PullRequest,
    Revert,
    Initialize,
    /// Writing a commit message.
    Generate,
}

impl Op {
    /// The git command's name, for the ones that are just that.
    fn command(self) -> &'static str {
        match self {
            Op::Commit => "Commit",
            Op::Push => "Push",
            Op::Pull => "Pull",
            Op::Merge => "Merge",
            Op::PullRequest => "Pull request",
            Op::Revert => "Revert",
            Op::Initialize => "Initialize",
            Op::Generate => "Generate",
        }
    }

    fn done(self) -> String {
        match self {
            Op::PullRequest => t!("git-pr-done"),
            Op::Revert => t!("git-revert-done"),
            Op::Initialize => t!("git-init-done"),
            _ => t!("hub-git-done", command = self.command()),
        }
    }

    fn failed(self) -> String {
        match self {
            Op::PullRequest => t!("git-pr-failed"),
            Op::Revert => t!("git-revert-failed"),
            Op::Initialize => t!("git-init-failed"),
            _ => t!("hub-git-failed", command = self.command()),
        }
    }

    /// What a worktree's card says while it's under way.
    fn under_way(self, base: &str) -> String {
        match self {
            Op::Merge => t!("git-merging", base = base),
            Op::PullRequest => t!("git-pr-creating"),
            Op::Revert => t!("git-reverting"),
            Op::Generate => t!("git-generating"),
            _ => format!("{}…", self.command()),
        }
    }
}

/// What the footer's Push button is for the working tree on show, and what to say beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PushState {
    pub label: String,
    pub enabled: bool,
    pub note: Option<String>,
}

pub(crate) fn push_state(snap: &Snapshot) -> PushState {
    let state = |label: &str, enabled, note| PushState {
        label: label.to_string(),
        enabled,
        note,
    };
    if !snap.has_remote {
        state("Push", false, Some(t!("git-push-no-remote")))
    } else if snap.branch.is_empty() {
        state("Push", false, Some(t!("git-push-no-branch")))
    } else {
        match snap.upstream {
            // On the remote already: only what's ahead of it is left to push.
            Some((_, ahead)) if ahead > 0 => state(&format!("Push {ahead}"), true, None),
            Some(_) => state("Push", false, None),
            // The remote hasn't seen this branch: the first push starts it tracking.
            None => state(&t!("hub-publish"), true, None),
        }
    }
}

/// The (status, path) of each entry of `git status --porcelain=v1 -z`; a rename or copy is at its
/// new path.
fn parse_status(out: &str) -> Vec<(String, String)> {
    // No filtering by length: a rename's old path can be as short as `a.c`, and it must be there to
    // be skipped.
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    let mut files = Vec::new();
    while let Some(e) = entries.next() {
        let Some((xy, path)) = e
            .split_at_checked(2)
            .and_then(|(xy, rest)| Some((xy, rest.strip_prefix(' ')?)))
        else {
            continue;
        };
        // The old path of a rename follows its entry.
        if xy.starts_with(['R', 'C']) || xy.ends_with(['R', 'C']) {
            entries.next();
        }
        files.push((xy.trim().to_string(), path.to_string()));
    }
    files
}

/// The (added, deleted) lines of each path in `git diff --numstat -z`; a rename's path is its new one.
fn parse_numstat(out: &str) -> std::collections::HashMap<String, (i64, i64)> {
    let mut stats = std::collections::HashMap::new();
    let mut entries = out.split('\0');
    while let Some(e) = entries.next() {
        let mut parts = e.splitn(3, '\t');
        let (Some(added), Some(deleted), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        // A rename has an empty path here, then its old and new paths as entries of their own.
        let path = if path.is_empty() {
            entries.next();
            entries.next().unwrap_or_default()
        } else {
            path
        };
        stats.insert(
            path.to_string(),
            (added.parse().unwrap_or(0), deleted.parse().unwrap_or(0)),
        );
    }
    stats
}

/// `files`' lines by kind of file.
fn line_breakdown(files: &[FileChange]) -> LineBreakdown {
    let count = |n: i64| u32::try_from(n.max(0)).unwrap_or(u32::MAX);
    LineBreakdown::of(
        files
            .iter()
            .map(|f| (f.path.as_str(), count(f.additions), count(f.deletions))),
    )
}

/// A worktree's changes in the shape the file list draws (`U`ntracked shows as `??` does).
fn review_files(review: &Review) -> Vec<FileChange> {
    review
        .files
        .iter()
        .map(|c| FileChange {
            path: c.path.clone(),
            status: if c.status == 'U' {
                "??".into()
            } else {
                c.status.to_string()
            },
            additions: c.additions,
            deletions: c.deletions,
        })
        .collect()
}

/// A line of a diff, or a word of Trek's in its place. The viewed marks are kept by its English.
type Line = (LineKind, Said);

fn diff_lines(text: &Said) -> Vec<Line> {
    diff_body(text, false)
}

/// `diff_lines`; `in_hunk` when `text` starts inside a hunk (no file header before it). The
/// `---` and `+++` lines are a file's header only before its first hunk: inside one they are a
/// removed line starting `--` or an added line starting `++`.
fn diff_body(text: &Said, mut in_hunk: bool) -> Vec<Line> {
    let mut lines: Vec<Line> = text
        .lines()
        .take(DIFF_LINES)
        .map(|l| {
            if l.starts_with("diff ") {
                in_hunk = false;
            } else if l.starts_with("@@") {
                in_hunk = true;
            }
            let kind = if !in_hunk
                && (l.starts_with("+++")
                    || l.starts_with("---")
                    || l.starts_with("diff ")
                    || l.starts_with("index "))
            {
                LineKind::Meta
            } else if l.starts_with("@@") {
                LineKind::Hunk
            } else if l.starts_with('+') {
                LineKind::Add
            } else if l.starts_with('-') {
                LineKind::Del
            } else {
                LineKind::Ctx
            };
            (kind, l.into())
        })
        .filter(|(k, _)| *k != LineKind::Meta)
        .collect();
    // Said, not silent: what's past the cut is neither shown nor commented on.
    let total = text.lines().count();
    if total > DIFF_LINES {
        lines.push((
            LineKind::Note,
            said!("git-diff-cut", shown = DIFF_LINES, total = total),
        ));
    }
    // One line is the whole text: a note of Trek's stays the message it is.
    if let ([(_, line)], 1) = (&mut lines[..], total)
        && *line == text.as_str()
    {
        *line = text.clone();
    }
    lines
}

/// The most lines of one file's diff the panel draws.
const DIFF_LINES: usize = 5000;

/// How tall a line of the diff is (`uniform_list`: every row the same).
const DIFF_ROW: f32 = 19.;
/// Where a line's "+" (comment) sits: over the line's own + or − (the row's 12 px of padding,
/// then the sign), not half on it.
const PLUS_LEFT: f32 = 8.5;
/// A file row's xsmall icon button (Viewed, Revert).
const ROW_BUTTON: f32 = 20.;

/// A row of the diff list: a line of `GitPanel::diff`, or a row a comment's card covers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum DiffRow {
    Line(usize),
    Card {
        card: Card,
        part: usize,
        rows: usize,
    },
}

/// What the lines of one file's diff are, to move around on (`diff_review::Nav`): numbered from
/// each `@@` head. An untracked file's lines have no head and count from 1; what comes before the
/// first head otherwise is no line of the file (a mode, "Binary file", an error).
fn line_nav(lines: &[Line]) -> Vec<Nav> {
    let (mut old, mut new) = (1u32, 1u32);
    let mut hunk: Option<usize> = None;
    let mut nav = Vec::with_capacity(lines.len());
    for (kind, text) in lines {
        nav.push(match kind {
            LineKind::Hunk => {
                let (first_old, first_new) = hunk_starts(text).unwrap_or((old, new));
                (old, new) = (first_old, first_new);
                let n = hunk.map_or(0, |h| h + 1);
                hunk = Some(n);
                Nav::Hunk { file: 0, hunk: n }
            }
            LineKind::Add => {
                new += 1;
                Nav::Line {
                    file: 0,
                    hunk,
                    old: None,
                    new: Some(new - 1),
                    changed: true,
                }
            }
            LineKind::Del if hunk.is_some() => {
                old += 1;
                Nav::Line {
                    file: 0,
                    hunk,
                    old: Some(old - 1),
                    new: None,
                    changed: true,
                }
            }
            LineKind::Ctx if hunk.is_some() && !text.starts_with('\\') => {
                old += 1;
                new += 1;
                Nav::Line {
                    file: 0,
                    hunk,
                    old: Some(old - 1),
                    new: Some(new - 1),
                    changed: false,
                }
            }
            _ => Nav::Skip,
        });
    }
    nav
}

/// The first old and new line of the hunk with head `head` (`@@ -a,b +c,d @@`). An empty side
/// starts just after the line its head names.
fn hunk_starts(head: &str) -> Option<(u32, u32)> {
    let rest = head.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(' ')?;
    let new = rest.strip_prefix('+')?.split_once(' ')?.0;
    let side = |s: &str| -> Option<u32> {
        let (start, count) = match s.split_once(',') {
            Some((a, b)) => (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?),
            None => (s.parse::<u32>().ok()?, 1),
        };
        Some(if count == 0 { start + 1 } else { start })
    };
    Some((side(old)?, side(new)?))
}

/// An untracked file's text, when it's text and no larger than the cap `trek_core::worktree`
/// reads (the list is read again whenever the files change, and an agent's log or a dataset left
/// in the folder can run to gigabytes).
fn untracked_text(path: &Path) -> Option<String> {
    trek_core::worktree::read_untracked(path).ok()
}

fn file_diff(cwd: &Path, file: &FileChange) -> Vec<Line> {
    // The paths are the repository's, whatever folder `cwd` is in.
    let top = repo_top(cwd);
    let text = if file.status == "??" {
        match trek_core::worktree::read_untracked(&top.join(&file.path)) {
            Ok(s) => s
                .lines()
                .map(|l| format!("+{l}"))
                .collect::<Vec<_>>()
                .join("\n")
                .into(),
            Err(why) => why,
        }
    } else {
        // With only the new path in the pathspec git can't see a rename: the whole file reads as
        // added. Both paths, and it says what moved.
        let paths: Vec<String> = match renamed_from(&top, &file.path) {
            Some(old) => vec![old, file.path.clone()],
            None => vec![file.path.clone()],
        };
        let mut args = vec!["diff", "HEAD", "-M", "--"];
        args.extend(paths.iter().map(String::as_str));
        let mut plain = vec!["diff", "-M", "--"];
        plain.extend(paths.iter().map(String::as_str));
        let diff = git_read(&top, &args)
            .or_else(|_| git_read(&top, &plain))
            .unwrap_or_default();
        // A tracked binary is git's one line about it: said as the other paths say it.
        if diff.lines().any(|l| l.starts_with("Binary files ")) {
            said!("git-file-binary")
        } else {
            diff.into()
        }
    };
    // An untracked file's lines are all added ones, with no header: a `++i` is `+++i`.
    diff_body(&text, file.status == "??")
}

/// Where `path` was before, when this working tree renamed or copied it (`git mv`).
fn renamed_from(top: &Path, path: &str) -> Option<String> {
    let out = git_read(top, &["diff", "HEAD", "-M", "--name-status", "-z"]).ok()?;
    let mut entries = out.split('\0');
    while let Some(status) = entries.next() {
        if status.starts_with(['R', 'C']) {
            let (old, new) = (entries.next()?, entries.next()?);
            if new == path {
                return Some(old.to_string());
            }
        } else {
            entries.next();
        }
    }
    None
}

/// What a changed file's diff says as this panel reads it, for its viewed mark
/// (`diff_review::sig_of`), so the phone's marks (`remote::git`) and the panel's agree.
pub(crate) fn viewed_sig(cwd: &Path, file: &FileChange) -> String {
    sig_of_lines(&file_diff(cwd, file))
}

/// `viewed_sig` for a worktree's file against its base, from `worktree::file_diff`'s text.
pub(crate) fn viewed_sig_of_text(text: &Said) -> String {
    sig_of_lines(&diff_lines(text))
}

fn sig_of_lines(lines: &[Line]) -> String {
    diff_review::sig_of(lines.iter().map(|(_, t)| t.as_str()))
}

/// A pull request's description: the agent's last answer (it usually sums up the work), then the
/// branch's commits.
fn pr_body(summary: Option<&str>, commits: &[String]) -> String {
    let mut out = String::new();
    if let Some(s) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        let mut end = s.len().min(3000);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        out.push_str(&s[..end]);
        if end < s.len() {
            out.push('…');
        }
    }
    if !commits.is_empty() {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str("Commits:\n");
        for c in commits {
            out.push_str(&format!("- {c}\n"));
        }
    }
    out.trim_end().to_string()
}

/// How a pull request's link reads: `owner/repo#12` for a GitHub one, else the link itself.
fn pr_label(url: &str) -> String {
    let path = url
        .trim_end_matches('/')
        .split_once("github.com/")
        .map(|(_, p)| p);
    match path.and_then(|p| p.rsplit_once("/pull/")) {
        Some((repo, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => {
            format!("{repo}#{n}")
        }
        _ => url.to_string(),
    }
}

/// The thread on screen runs in a worktree: what the panel reviews. (Not its title: a rename
/// mustn't start the review over.)
#[derive(Clone, Debug, PartialEq)]
struct Target {
    thread: String,
    project: PathBuf,
    wt: Worktree,
}

/// One turn's changes, shown in place of the working tree's (`GitPanel::show_turn`).
#[derive(Clone, Debug)]
struct TurnView {
    thread: String,
    from: TurnFrom,
    files: Vec<FileChange>,
    /// Where renamed files were, by where they are now.
    renamed: HashMap<String, String>,
}

/// Where a turn's diffs are read.
#[derive(Clone, Debug, PartialEq)]
enum TurnFrom {
    /// Between two snapshots in this computer's repository.
    Here(TurnRange),
    /// On the machine its thread runs on (`machines::truth`): the turn's end by item id, when
    /// that was (an id is a place in the transcript: after a rewind, another turn may have it),
    /// and the machine's name.
    There { end: String, at: i64, name: String },
}

/// A turn's files in the shape the file list draws, in the order its card lists them.
fn turn_files(
    changes: &trek_core::changes::TurnChanges,
) -> (Vec<FileChange>, HashMap<String, String>) {
    use trek_core::changes::FileStatus;
    let mut renamed = HashMap::new();
    let files = crate::changes_card::folders(changes)
        .into_iter()
        .flat_map(|(_, files)| files)
        .map(|f| {
            let status = match &f.status {
                FileStatus::Added => "A",
                FileStatus::Modified => "M",
                FileStatus::Deleted => "D",
                FileStatus::Renamed { from } => {
                    renamed.insert(f.path.clone(), from.clone());
                    "R"
                }
            };
            FileChange {
                path: f.path.clone(),
                status: status.into(),
                additions: f.added as i64,
                deletions: f.removed as i64,
            }
        })
        .collect();
    (files, renamed)
}

/// What a worktree thread changed, and what can be done with it.
#[derive(Clone, Debug)]
struct ReviewState {
    review: Review,
    merge_block: Option<MergeBlock>,
    /// What stands in the way of a pull request (no `gh`, no GitHub origin, no login), if anything.
    pr_block: Option<worktree::PrBlock>,
}

pub struct GitPanel {
    workspace: Entity<Workspace>,
    cwd: Option<PathBuf>,
    snap: Snapshot,
    /// Set for a thread in a worktree; `review` then holds what it changed (or why that failed).
    target: Option<Target>,
    review: Option<Result<ReviewState, Said>>,
    /// Open pull requests by branch, looked up once each (`None`: none open).
    prs: HashMap<String, Option<String>>,
    loading: bool,
    selected: Option<String>,
    diff: Vec<Line>,
    /// The file `diff` is of.
    diff_path: Option<String>,
    /// What the diff list draws, with comments' cards among the lines, and what each row is.
    diff_rows: std::rc::Rc<Vec<DiffRow>>,
    diff_nav: Vec<Nav>,
    /// The cards among the rows (`diff_review::card_ends`).
    diff_cards: Vec<(Card, usize)>,
    /// The row that sets how far a sideways scroll goes.
    diff_widest: Option<usize>,
    /// Comments, the cursor and the keys (`diff_review`).
    diff_review: DiffReview,
    /// The diff's own focus: its keys work while it has it.
    diff_focus: FocusHandle,
    /// The diff pane's scroll position (both axes); a new selection starts at the top left.
    diff_scroll: UniformListScrollHandle,
    message: Entity<InputState>,
    busy: Option<Op>,
    /// (branch, when) the branch card started drawing on; a change of branch or a new merge
    /// starts the draw-in over.
    graph_at: Option<(String, std::time::Instant)>,
    turns_seen: u64,
    /// The thread's worktree is being made (or made again): nothing to review yet.
    preparing: bool,
    /// The editor's Source Control: the IDE folder's changes, whatever thread is on screen.
    ide: bool,
    _subscriptions: Vec<Subscription>,
    _task: Option<Task<()>>,
    /// Reading the selected file's diff; a newer selection replaces it.
    _diff: Option<Task<()>>,
    /// Asking whether files marked viewed still say what they said (`recheck_viewed`).
    _viewed: Option<Task<()>>,
    /// A turn's changes on show instead of the working tree's, until closed or another thread
    /// comes on screen.
    turn: Option<TurnView>,
}

impl GitPanel {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with(workspace, false, window, cx)
    }

    fn with(
        workspace: Entity<Workspace>,
        ide: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let message = cx.new(|cx| InputState::new(window, cx).placeholder(t!("git-message")));
        let sub = cx.observe(&workspace, |this, ws, cx| {
            if ws.read(cx).review_notes_epoch != this.diff_review.seen_epoch {
                this.rebuild_diff_rows(cx);
            }
            let (cwd, turns, target, preparing, thread) = {
                let ws = ws.read(cx);
                // Another branch checked out counts as news too: the changed files are other ones.
                let thread = if this.ide {
                    None
                } else {
                    ws.current_thread().map(|t| t.id.clone())
                };
                (
                    this.cwd_in(ws),
                    ws.turns_finished + ws.files_epoch,
                    this.target(ws),
                    this.preparing(ws),
                    thread,
                )
            };
            if this
                .turn
                .as_ref()
                .is_some_and(|t| Some(&t.thread) != thread.as_ref())
            {
                this.close_turn(cx);
            }
            if cwd != this.cwd
                || turns != this.turns_seen
                || target != this.target
                || preparing != this.preparing
            {
                this.turns_seen = turns;
                this.refresh(cx);
            }
        });
        let mut this = Self {
            workspace,
            cwd: None,
            snap: Snapshot::default(),
            target: None,
            review: None,
            prs: HashMap::new(),
            loading: false,
            selected: None,
            diff: vec![],
            diff_path: None,
            diff_rows: Default::default(),
            diff_nav: vec![],
            diff_cards: vec![],
            diff_widest: None,
            diff_review: DiffReview::default(),
            diff_focus: cx.focus_handle(),
            diff_scroll: UniformListScrollHandle::new(),
            message,
            busy: None,
            graph_at: None,
            turns_seen: 0,
            preparing: false,
            ide,
            _subscriptions: vec![sub],
            _task: None,
            _diff: None,
            _viewed: None,
            turn: None,
        };
        this.refresh(cx);
        this
    }

    /// The diff pane's scroll offset, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn diff_offset(&self) -> Point<Pixels> {
        self.diff_scroll.offset()
    }

    /// Show what the turn ending at `end` (by item id) of `thread` changed, `path`'s diff open
    /// (else the first file's). A turn that wasn't counted from git has no diff to show: the
    /// working tree's changes show, `path` among them if it's there.
    pub fn show_turn(
        &mut self,
        thread: String,
        end: String,
        path: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some((from, changes)) = self.turn_from(&thread, &end, cx) else {
            self.close_turn(cx);
            if let Some(p) = path.filter(|p| self.snap.files.iter().any(|f| &f.path == p)) {
                self.select(p, cx);
            }
            return;
        };
        let (files, renamed) = turn_files(&changes);
        let first = path
            .filter(|p| files.iter().any(|f| &f.path == p))
            .or_else(|| files.first().map(|f| f.path.clone()));
        self.turn = Some(TurnView {
            thread,
            from,
            files,
            renamed,
        });
        self.selected = None;
        self.clear_diff();
        if let Some(p) = first {
            self.select(p, cx);
        }
        cx.notify();
    }

    /// What the turn ending at `end` of `thread` changed, and where its diffs are read.
    fn turn_from(
        &self,
        thread: &str,
        end: &str,
        cx: &App,
    ) -> Option<(TurnFrom, std::sync::Arc<trek_core::changes::TurnChanges>)> {
        let ws = self.workspace.read(cx);
        if !crate::machines::is_remote(thread) {
            let (range, changes) = ws.turn_range(thread, end)?;
            return Some((TurnFrom::Here(range), changes));
        }
        let live = ws.live.get(thread)?;
        let at = match live.items.get(live.items.position(end)?)? {
            trek_core::store::Item::TurnEnd { at, .. } => *at,
            _ => return None,
        };
        let from = TurnFrom::There {
            end: end.to_string(),
            at,
            name: ws.on_machine_in(&Scope::Thread(thread.to_string()))?,
        };
        Some((from, live.machine.changes.get(end)?.clone()))
    }

    /// Back to the working tree's changes.
    fn close_turn(&mut self, cx: &mut Context<Self>) {
        if self.turn.take().is_some() {
            self.selected = None;
            self.clear_diff();
            self._diff = None;
            cx.notify();
        }
    }

    /// The listed files' lines by kind of file, as the card over the counts breaks them down.
    pub fn line_breakdown(&self) -> LineBreakdown {
        line_breakdown(self.files())
    }

    /// The files listed: the turn's on show, else the working tree's.
    fn files(&self) -> &[FileChange] {
        match &self.turn {
            Some(t) => &t.files,
            None => &self.snap.files,
        }
    }

    /// The turn on show (its files) and the file selected, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn turn_shown(&self) -> Option<(Vec<String>, Option<String>)> {
        self.turn.as_ref().map(|t| {
            (
                t.files.iter().map(|f| f.path.clone()).collect(),
                self.selected.clone(),
            )
        })
    }

    fn target_in(ws: &Workspace) -> Option<Target> {
        let t = ws.current_thread()?;
        Some(Target {
            thread: t.id.clone(),
            project: ws.project_dir(t)?,
            wt: t.worktree.clone()?,
        })
    }

    /// The thread on screen is waiting for its worktree to be made.
    fn preparing_in(ws: &Workspace) -> bool {
        ws.current_thread()
            .and_then(|t| ws.live.get(&t.id))
            .is_some_and(|l| l.preparing)
    }

    /// The folder shown: the one on screen, or in the editor the IDE folder.
    fn cwd_in(&self, ws: &Workspace) -> Option<PathBuf> {
        if self.ide {
            ws.ide_root.clone()
        } else {
            ws.current_cwd()
        }
    }

    /// The worktree thread to review; the editor shows the folder's working tree instead.
    fn target(&self, ws: &Workspace) -> Option<Target> {
        if self.ide { None } else { Self::target_in(ws) }
    }

    fn preparing(&self, ws: &Workspace) -> bool {
        !self.ide && Self::preparing_in(ws)
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let (cwd, target, preparing) = {
            let ws = self.workspace.read(cx);
            (self.cwd_in(ws), self.target(ws), self.preparing(ws))
        };
        if target != self.target || preparing != self.preparing {
            self.review = None;
            self.selected = None;
            self.clear_diff();
            self._diff = None;
        }
        self.cwd = cwd;
        self.target = target.clone();
        self.preparing = preparing;
        let Some(cwd) = self.cwd.clone() else {
            self.snap = Snapshot::default();
            cx.notify();
            return;
        };
        if let Some(target) = target {
            // Until the worktree is made there's nothing to look at (and it isn't missing).
            if preparing {
                self.loading = false;
                self._task = None;
                cx.notify();
                return;
            }
            self.loading = true;
            cx.notify();
            self.refresh_review(target, cx);
            return;
        }
        self.loading = true;
        cx.notify();
        self._task = Some(cx.spawn(async move |this, cx| {
            let c = cwd.clone();
            let snap = cx
                .background_executor()
                .spawn(async move { snapshot(&c) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                this.snap = snap;
                this.files_changed(cx);
            });
        }));
    }

    fn refresh_review(&mut self, target: Target, cx: &mut Context<Self>) {
        let lookup_pr = !self.prs.contains_key(&target.wt.branch);
        // Once `gh` has been found signed in for this branch it isn't asked again; until then each
        // read asks (it's a local question), so a login made meanwhile is noticed.
        let pr_ready = !lookup_pr && matches!(&self.review, Some(Ok(s)) if s.pr_block.is_none());
        self._task = Some(cx.spawn(async move |this, cx| {
            let t = target.clone();
            let state = cx
                .background_executor()
                .spawn(async move {
                    if t.wt.is_missing() {
                        return Err("missing".into());
                    }
                    let review = worktree::review(&t.wt).map_err(|e| Said::of(e.as_ref()))?;
                    let pr_block = if pr_ready {
                        None
                    } else {
                        worktree::pr_block(&t.project)
                    };
                    Ok(ReviewState {
                        merge_block: worktree::merge_check(&t.project, &t.wt),
                        pr_block,
                        review,
                    })
                })
                .await;
            let can_pr = state.as_ref().is_ok_and(|s| s.pr_block.is_none());
            let _ = this.update(cx, |this, cx| {
                if this.target.as_ref() != Some(&target) {
                    return;
                }
                this.loading = false;
                this.snap = Snapshot {
                    is_repo: true,
                    branch: target.wt.branch.clone(),
                    upstream: None,
                    has_remote: true,
                    files: state
                        .as_ref()
                        .map(|s| review_files(&s.review))
                        .unwrap_or_default(),
                };
                this.review = Some(state);
                this.files_changed(cx);
            });
            // The open pull request, once per branch (it asks GitHub).
            if can_pr && lookup_pr {
                let wt = target.wt.clone();
                let pr = cx
                    .background_executor()
                    .spawn(async move { worktree::find_pr(&wt) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.prs.insert(target.wt.branch.clone(), pr);
                    cx.notify();
                });
            }
        }));
    }

    /// The file list changed: keep the selection if its file is still there.
    fn files_changed(&mut self, cx: &mut Context<Self>) {
        // A turn's files don't change with the working tree's.
        if self.turn.is_some() {
            cx.notify();
            return;
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|s| !self.snap.files.iter().any(|f| &f.path == s))
        {
            self.selected = None;
            self.clear_diff();
        }
        if let Some(sel) = self.selected.clone() {
            self.select(sel, cx);
        }
        self.recheck_viewed(cx);
        cx.notify();
    }

    fn merge_base(&self) -> Option<String> {
        match &self.review {
            Some(Ok(s)) => Some(s.review.merge_base.clone()),
            _ => None,
        }
    }

    fn change(&self, path: &str) -> Option<Change> {
        match &self.review {
            Some(Ok(s)) => s.review.files.iter().find(|c| c.path == path).cloned(),
            _ => None,
        }
    }

    fn select(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some(turn) = self.turn.clone() {
            self.select_in_turn(turn, path, cx);
            return;
        }
        let (Some(cwd), Some(file)) = (
            self.cwd.clone(),
            self.snap.files.iter().find(|f| f.path == path).cloned(),
        ) else {
            return;
        };
        // A worktree's diff is against where it left its base: its commits show too.
        let against_base = self
            .target
            .clone()
            .zip(self.merge_base())
            .zip(self.change(&path));
        let target = self.target.clone();
        self.selected = Some(path.clone());
        self.arrive_at(&path);
        self.diff_scroll.set_offset(point(px(0.), px(0.)));
        // Only the newest selection's diff lands: an older one still being read is dropped.
        self._diff = Some(cx.spawn(async move |this, cx| {
            let lines = cx
                .background_executor()
                .spawn(async move {
                    match against_base {
                        Some(((t, base), change)) => {
                            diff_lines(&worktree::file_diff(&t.wt, &base, &change))
                        }
                        None => file_diff(&cwd, &file),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.selected.as_deref() == Some(path.as_str()) && this.target == target {
                    this.set_diff(path, lines, cx);
                }
            });
        }));
        cx.notify();
    }

    /// `select` for a turn on show: the file's diff between the turn's snapshots.
    fn select_in_turn(&mut self, turn: TurnView, path: String, cx: &mut Context<Self>) {
        if !turn.files.iter().any(|f| f.path == path) {
            return;
        }
        self.selected = Some(path.clone());
        self.arrive_at(&path);
        self.diff_scroll.set_offset(point(px(0.), px(0.)));
        let old = turn.renamed.get(&path).cloned();
        let from = turn.from.clone();
        let p = path.clone();
        let word = |line: Said| vec![(LineKind::Ctx, line)];
        let shown = move |text: String| match text.lines().any(|l| l.starts_with("Binary files ")) {
            true => word(said!("git-file-binary")),
            false => diff_lines(&text.into()),
        };
        let read = match from {
            TurnFrom::Here(range) => cx.background_spawn(async move {
                let repo = trek_core::checkpoint::Repo::find(&range.repo)
                    .ok_or_else(|| anyhow::anyhow!(said!("git-gone")));
                match repo.and_then(|r| r.diff_patch(&range.from, &range.to, &p, old.as_deref())) {
                    Ok(text) => shown(text),
                    Err(e) => word(said!("git-diff-failed", error = Said::of(e.as_ref()))),
                }
            }),
            TurnFrom::There { end, name, .. } => {
                // It may take a while to come: the last file's diff isn't this one's.
                let arrive = self.diff_review.arrive.take();
                self.set_diff(
                    path.clone(),
                    word(said!("git-turn-reading", name = &name)),
                    cx,
                );
                self.diff_review.arrive = arrive;
                let diff = self
                    .workspace
                    .update(cx, |ws, cx| ws.machine_turn_diff(&turn.thread, &end, p, cx));
                cx.background_spawn(async move {
                    match diff.await {
                        Ok((text, cut)) => {
                            let mut lines = shown(text);
                            if cut {
                                lines.extend(word(said!("git-turn-cut", name = name)));
                            }
                            lines
                        }
                        Err(why) => word(why),
                    }
                })
            }
        };
        self._diff = Some(cx.spawn(async move |this, cx| {
            let lines = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.selected.as_deref() == Some(path.as_str())
                    && this.turn.as_ref().is_some_and(|t| t.from == turn.from)
                {
                    this.set_diff(path, lines, cx);
                }
            });
        }));
        cx.notify();
    }

    fn run(
        &mut self,
        op: Op,
        steps: Vec<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_then(op, steps, |_, _, _, _| {}, window, cx);
    }

    /// `run`, then `done` if every step succeeded.
    fn run_then(
        &mut self,
        op: Op,
        steps: Vec<Vec<String>>,
        done: impl FnOnce(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cwd) = self.cwd.clone() else { return };
        self.run_op(
            op,
            move || {
                let mut last = String::new();
                for step in steps {
                    let args: Vec<&str> = step.iter().map(String::as_str).collect();
                    last = git(&cwd, &args).map_err(|e| anyhow::anyhow!(e))?;
                }
                Ok(last)
            },
            done,
            window,
            cx,
        );
    }

    /// Run `work` off the UI thread with `op`'s button spinning; say how it went, then
    /// refresh. `done` gets what it returned.
    fn run_op<T: Send + 'static>(
        &mut self,
        op: Op,
        work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = Some(op);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok(v) => {
                        crate::toast::push(window, op.done(), cx);
                        done(this, v, window, cx);
                    }
                    Err(e) => crate::toast::push(
                        window,
                        failure_toast(&Said::of(e.as_ref()).shown(), &op.failed()),
                        cx,
                    ),
                }
                this.refresh(cx);
                // The branch chip, the changed count and the IDE's status bar read the same
                // checkout: read it now rather than at the next poll.
                if let Some(cwd) = this.cwd.clone() {
                    this.workspace
                        .update(cx, |ws, cx| ws.refresh_checkout(cwd, cx));
                }
            });
        })
        .detach();
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let msg = self.message.read(cx).value().trim().to_string();
        if msg.is_empty() {
            crate::toast::push(window, t!("git-message-first"), cx);
            return;
        }
        // The message goes once the commit is made: if a hook or signing turns it down, it's
        // still there to try again (unless the user has started another meanwhile).
        let sent = msg.clone();
        if let Some(t) = self.target.clone() {
            self.run_op(
                Op::Commit,
                move || worktree::commit(&t.wt.path, &msg),
                move |this, _, window, cx| this.committed(&sent, window, cx),
                window,
                cx,
            );
            return;
        }
        let steps = vec![
            vec!["add".into(), "-A".into()],
            vec!["commit".into(), "-m".into(), msg],
        ];
        self.run_then(
            Op::Commit,
            steps,
            move |this, _, window, cx| this.committed(&sent, window, cx),
            window,
            cx,
        );
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn message_text(&self, cx: &App) -> String {
        self.message.read(cx).value().to_string()
    }

    /// `message` was committed: the box empties, unless the user has started another meanwhile.
    fn committed(&mut self, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.message.read(cx).value().trim() == message {
            self.message.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    fn push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.target.clone() {
            self.run_op(
                Op::Push,
                move || worktree::push(&t.wt),
                |_, _, _, _| {},
                window,
                cx,
            );
            return;
        }
        let step = if self.snap.upstream.is_some() {
            vec!["push".to_string()]
        } else {
            vec!["push".into(), "-u".into(), "origin".into(), "HEAD".into()]
        };
        self.run(Op::Push, vec![step], window, cx);
    }

    /// Fast-forward to the upstream; one that would need a merge says so (`failure_text`).
    fn pull(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy_elsewhere = self.cwd.as_deref().is_some_and(|cwd| {
            self.workspace
                .read(cx)
                .working_in_checkout(cwd, "")
                .is_some()
        });
        if busy_elsewhere {
            crate::toast::push(window, t!("hub-pull-blocked"), cx);
            return;
        }
        self.run(
            Op::Pull,
            vec![vec!["pull".into(), "--ff-only".into()]],
            window,
            cx,
        );
    }

    /// Write a commit message from the worktree's diff with a small model.
    fn generate_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dir) = self.cwd.clone() else { return };
        self.busy = Some(Op::Generate);
        cx.notify();
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let context =
                tokio::task::spawn_blocking(move || worktree::commit_context(&dir, 8_000))
                    .await
                    .unwrap_or_default();
            let _ = tx
                .send(
                    trek_agents::generate_commit_message(&context)
                        .await
                        .map_err(|e| format!("{e:#}")),
                )
                .await;
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = rx.recv().await.unwrap_or_else(|_| Err("cancelled".into()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok(msg) => this
                        .message
                        .update(cx, |s, cx| s.set_value(msg, window, cx)),
                    Err(e) => crate::toast::push(
                        window,
                        crate::toast::Toast::error(t!("git-message-failed", error = e)),
                        cx,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn create_pr(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.target.clone() else { return };
        let ws = self.workspace.read(cx);
        let summary = ws.last_answer(&t.thread);
        let title = ws
            .thread(&t.thread)
            .map(|t| t.title.clone())
            .unwrap_or_default();
        let branch = t.wt.branch.clone();
        let (thread, dir, pr_title) = (t.thread.clone(), t.wt.path.clone(), title.clone());
        self.run_op(
            Op::PullRequest,
            move || {
                let body = pr_body(summary.as_deref(), &worktree::commit_subjects(&t.wt));
                worktree::create_pr(&t.wt, &title, &body)
            },
            move |this, url, _, cx| {
                cx.open_url(&url);
                // A pull request this thread opened: its failing checks are its to hear about.
                this.workspace.update(cx, |ws, cx| {
                    ws.pr_checks_track(&thread, &url, &dir, &pr_title, cx)
                });
                this.prs.insert(branch, Some(url));
            },
            window,
            cx,
        );
    }

    fn merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.target.clone() else { return };
        self.graph_at = Some((t.wt.branch.clone(), std::time::Instant::now()));
        self.busy = Some(Op::Merge);
        cx.notify();
        let task = self
            .workspace
            .update(cx, |ws, cx| ws.merge_worktree(&t.thread, cx));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok(Ok(())) => {}
                    Ok(Err(block)) => crate::toast::push(
                        window,
                        block.explain(&t.wt.base).shown().into_owned(),
                        cx,
                    ),
                    Err(e) => crate::toast::push(
                        window,
                        crate::toast::Toast::error(Said::of(e.as_ref()).shown().into_owned()),
                        cx,
                    ),
                }
                this.refresh(cx);
                // The branch chip, the changed count and the IDE's status bar read the same
                // checkout: read it now rather than at the next poll.
                if let Some(cwd) = this.cwd.clone() {
                    this.workspace
                        .update(cx, |ws, cx| ws.refresh_checkout(cwd, cx));
                }
            });
        })
        .detach();
    }

    /// Put a file back as it is on the base, after asking.
    fn confirm_revert(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(t), Some(base), Some(change)) =
            (self.target.clone(), self.merge_base(), self.change(&path))
        else {
            return;
        };
        let me = cx.entity().downgrade();
        let what = match change.status {
            'U' | 'A' => t!("git-revert-added"),
            'D' => t!("git-revert-deleted", base = &t.wt.base),
            _ => t!("git-revert-changed", base = &t.wt.base),
        };
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (me, t, base, change) = (me.clone(), t.clone(), base.clone(), change.clone());
            alert
                .title(t!("git-revert-title", path = &change.path))
                .description(what.clone())
                .confirm()
                .ok_text(t!("git-revert"))
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, window, cx| {
                    let (t, base, change) = (t.clone(), base.clone(), change.clone());
                    let _ = me.update(cx, |this, cx| {
                        this.run_op(
                            Op::Revert,
                            move || worktree::revert_file(&t.wt, &base, &change),
                            |_, _, _, _| {},
                            window,
                            cx,
                        )
                    });
                    true
                })
        });
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let (ahead, behind) = self.snap.upstream.map(|(b, a)| (a, b)).unwrap_or((0, 0));
        // A worktree's base may have moved on since the branch left it: merging then makes a
        // merge commit, and the branch hasn't seen what's new there.
        let base_ahead = match (&self.target, &self.review) {
            (Some(t), Some(Ok(s))) if s.review.behind > 0 => {
                Some((s.review.behind, t.wt.base.clone()))
            }
            _ => None,
        };
        h_flex()
            .px_3()
            .h(px(40.))
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .text_size(to_rems(text::LABEL))
            .child(
                Icon::new(crate::assets::Lucide::GitBranch)
                    .small()
                    .text_color(muted),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_medium()
                    .child(if self.snap.branch.is_empty() {
                        t!("git-detached-head")
                    } else {
                        self.snap.branch.clone()
                    }),
            )
            .when_some(self.target.as_ref(), |el, t| {
                el.child(
                    div()
                        .flex_none()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(t!("composer-worktree-base", base = &t.wt.base)),
                )
            })
            .when(ahead > 0, |el| {
                el.child(
                    div()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(format!("↑{ahead}")),
                )
            })
            .when(behind > 0, |el| {
                el.child(
                    div()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(format!("↓{behind}")),
                )
            })
            .when_some(base_ahead, |el, (n, base)| {
                let tip = t!("git-base-ahead", base = &base, count = n);
                el.child(
                    div()
                        .id("git-base-ahead")
                        .test_support()
                        .flex_none()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(format!("{base} ↑{n}"))
                        .tip(tip.clone()),
                )
            })
            .child(div().flex_1())
            .when(self.loading, |el| {
                el.child(Spinner::new().xsmall().color(muted))
            })
            .child(
                crate::ui::icon_button("git-refresh", IconName::RefreshCw, t!("git-refresh"))
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
    }

    fn file_list(&self, summary: String, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let total_add: i64 = self.files().iter().map(|f| f.additions).sum();
        let total_del: i64 = self.files().iter().map(|f| f.deletions).sum();
        let selected = self.selected.clone();
        let revertible = self.target.is_some() && self.turn.is_none();
        let key = self.notes_key(cx);
        let is_viewed = |path: &str, cx: &App| {
            key.as_ref().is_some_and(|key| {
                self.workspace
                    .read(cx)
                    .is_viewed(key, &self.viewed_name(path))
            })
        };
        let (viewed, listed) = self.viewed_counts(cx);
        v_flex()
            .id("git-files")
            .max_h(px(260.))
            .overflow_y_scroll()
            .py_1()
            .child(
                h_flex()
                    .px_3()
                    .py_1()
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(summary)
                    .when(listed > 0, |el| {
                        el.child(
                            div()
                                .id("git-viewed")
                                .test_support()
                                .pl_1()
                                .child(diff_review::viewed_label(viewed, listed)),
                        )
                    })
                    .child(div().flex_1())
                    // A clean tree has no totals to give: "+0 −0" only looks like something.
                    .when(!self.files().is_empty(), |el| {
                        el.child(crate::line_breakdown::hover(
                            "git-lines",
                            h_flex()
                                .child(
                                    div()
                                        .text_color(palette::emerald(cx))
                                        .child(format!("+{total_add}")),
                                )
                                .child(
                                    div()
                                        .pl_1()
                                        .text_color(palette::red(cx))
                                        .child(format!("−{total_del}")),
                                ),
                            self.line_breakdown(),
                        ))
                    })
                    // The rows' buttons after their counts (laid out even while hidden), as
                    // room here: the totals stand over the rows' numbers.
                    .children(
                        (0..1 + usize::from(revertible))
                            .map(|_| div().flex_none().ml_2().w(px(ROW_BUTTON))),
                    ),
            )
            .children(self.files().iter().map(|f| {
                let color = match f.status.as_str() {
                    "??" | "A" => palette::emerald(cx),
                    "D" => palette::red(cx),
                    _ => palette::caution(cx),
                };
                let letter = if f.status == "??" {
                    "U".to_string()
                } else {
                    f.status.chars().next().unwrap_or('M').to_string()
                };
                let path = f.path.clone();
                let is_sel = selected.as_ref() == Some(&f.path);
                let (dir, name) = match f.path.rsplit_once('/') {
                    Some((d, n)) => (format!("{d}/"), n.to_string()),
                    None => (String::new(), f.path.clone()),
                };
                let revert_path = f.path.clone();
                let viewed_path = f.path.clone();
                let viewed = is_viewed(&f.path, cx);
                h_flex()
                    .id(SharedString::from(format!("gf-{}", f.path)))
                    .test_support()
                    .group("git-file")
                    .relative()
                    .mx_1()
                    .px_2()
                    .h(px(28.))
                    .gap_2()
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .cursor_pointer()
                    .text_size(to_rems(text::LABEL))
                    .when(is_sel, |el| el.bg(theme.list_active))
                    .when(!is_sel, |el| el.hover(|s| s.bg(theme.list_hover)))
                    .children(fluent::selection_bar(is_sel, cx))
                    .child(
                        div()
                            .w(px(12.))
                            .text_size(to_rems(text::META))
                            .font_semibold()
                            .text_color(color)
                            .child(letter),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex_none()
                                    .when(viewed, |el| el.text_color(muted))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .pl_1()
                                    .truncate()
                                    .text_size(to_rems(text::META))
                                    .text_color(muted)
                                    .child(dir),
                            ),
                    )
                    .when(f.additions > 0 || f.deletions > 0, |el| {
                        el.child(crate::line_breakdown::hover(
                            format!("gf-lines-{}", f.path),
                            h_flex()
                                .gap_2()
                                .text_size(to_rems(text::META))
                                .when(f.additions > 0, |el| {
                                    el.child(
                                        div()
                                            .text_color(palette::emerald(cx))
                                            .child(format!("+{}", f.additions)),
                                    )
                                })
                                .when(f.deletions > 0, |el| {
                                    el.child(
                                        div()
                                            .text_color(palette::red(cx))
                                            .child(format!("−{}", f.deletions)),
                                    )
                                }),
                            line_breakdown(std::slice::from_ref(f)),
                        ))
                    })
                    // Marked viewed: the tick stays. Otherwise it's there on hover to mark it.
                    .child(
                        div()
                            .when(!viewed, |el| {
                                el.invisible().group_hover("git-file", |s| s.visible())
                            })
                            .child(
                                crate::ui::icon_button(
                                    SharedString::from(format!("gf-viewed-{}", f.path)),
                                    Icon::new(crate::assets::Lucide::Check)
                                        .when(viewed, |i| i.text_color(palette::emerald(cx))),
                                    if viewed {
                                        t!("git-viewed")
                                    } else {
                                        t!(
                                            "git-mark-viewed",
                                            keys = crate::keys::hint(crate::keys::Id::DiffViewed)
                                        )
                                    },
                                )
                                .xsmall()
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_viewed_path(viewed_path.clone(), cx);
                                    },
                                )),
                            ),
                    )
                    .when(revertible, |el| {
                        el.child(
                            div()
                                .invisible()
                                .group_hover("git-file", |s| s.visible())
                                .child(
                                    crate::ui::icon_button(
                                        SharedString::from(format!("gf-revert-{}", f.path)),
                                        IconName::Undo2,
                                        t!("git-revert-tip"),
                                    )
                                    .xsmall()
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.confirm_revert(revert_path.clone(), window, cx)
                                        },
                                    )),
                                ),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(path.clone(), cx);
                        this.diff_focus.focus(window, cx);
                    }))
            }))
    }

    fn diff_view(
        &mut self,
        empty: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Cards wrap to the width they're drawn at: measured again when that moves.
        let width = self.diff_list_width();
        if (width - self.diff_review.measured).abs() > 1. {
            self.diff_review.measured = width;
            if !self.diff_cards.is_empty() {
                self.compute_diff_rows(cx);
            }
        }
        let body = if self.selected.is_none() {
            let (viewed, listed) = self.viewed_counts(cx);
            let text: SharedString = if listed == 0 {
                empty.into()
            } else if viewed == listed {
                t!("git-all-viewed", count = listed).into()
            } else {
                t!("git-pick-file").into()
            };
            super::empty(text, cx).into_any_element()
        } else {
            let list = uniform_list(
                "git-diff",
                self.diff_rows.len(),
                cx.processor(|this, range, window, cx| this.render_diff_rows(range, window, cx)),
            )
            .size_full()
            .track_scroll(&self.diff_scroll)
            .with_width_from_item(self.diff_widest)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained);
            div()
                .id("git-diff-list")
                .size_full()
                .child(list)
                .vertical_scrollbar(&self.diff_scroll)
                .horizontal_scrollbar(&self.diff_scroll)
                .into_any_element()
        };
        let tray = diff_review::tray(self, cx);
        let focused = self.diff_focus.is_focused(window);
        diff_review::keys(
            v_flex()
                .id("git-diff-view")
                .size_full()
                .track_focus(&self.diff_focus),
            focused,
            cx,
        )
        .test_support()
        .child(div().flex_1().min_h_0().child(body))
        .children(tray)
        .into_any_element()
    }

    /// The rows of the diff list in `range`, drawn.
    fn render_diff_rows(
        &mut self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mono = theme.mono_font_family.clone();
        let add_bg = palette::emerald(cx).opacity(0.12);
        let del_bg = palette::red(cx).opacity(0.12);
        let focused = self.diff_focus.is_focused(window);
        let first_shown = range.start;
        let rows = self.diff_rows.clone();
        let card_w = diff_review::card_width(self.diff_list_width(), 12.);
        range
            .filter_map(|ix| rows.get(ix).map(|r| (ix, *r)))
            .map(|(ix, row)| match row {
                DiffRow::Card { card, part, rows } => diff_review::card_row(
                    self,
                    ix,
                    first_shown,
                    card,
                    part,
                    rows,
                    DIFF_ROW,
                    12.,
                    card_w,
                    cx,
                ),
                DiffRow::Line(i) => {
                    let Some((kind, text)) = self.diff.get(i) else {
                        return div().h(px(DIFF_ROW)).into_any_element();
                    };
                    let marks = self.diff_review.marks(&self.diff_nav, ix, focused);
                    let el = div()
                        .id(("git-diff-row", ix))
                        .px_3()
                        .h(px(DIFF_ROW))
                        .whitespace_nowrap()
                        .font_family(mono.clone())
                        .text_size(px(text::LABEL))
                        .when(*kind == LineKind::Add, |el| el.bg(add_bg))
                        .when(*kind == LineKind::Del, |el| el.bg(del_bg))
                        .when(matches!(kind, LineKind::Hunk | LineKind::Note), |el| {
                            el.text_color(theme.muted_foreground).bg(theme.muted)
                        })
                        .child(text.shown().into_owned());
                    match self.diff_nav.get(ix) {
                        Some(Nav::Line { .. }) => {
                            diff_review::line_chrome(el, ix, marks, PLUS_LEFT, DIFF_ROW, cx)
                                .test_support()
                                .into_any_element()
                        }
                        Some(Nav::Hunk { .. }) => {
                            diff_review::head_chrome(el, marks, cx).into_any_element()
                        }
                        _ => el.into_any_element(),
                    }
                }
            })
            .collect()
    }

    /// How wide the diff list is, as last drawn.
    fn diff_list_width(&self) -> f32 {
        self.diff_scroll
            .0
            .borrow()
            .base_handle
            .bounds()
            .size
            .width
            .as_f32()
    }

    /// `diff`, as just read, is `path`'s.
    fn set_diff(&mut self, path: String, lines: Vec<Line>, cx: &mut Context<Self>) {
        let same = self.diff_path.as_deref() == Some(path.as_str());
        self.diff = lines;
        self.diff_path = Some(path);
        if !same {
            self.diff_review.cursor = None;
            self.diff_review.anchor = None;
        }
        self.rebuild_diff_rows(cx);
        match self.diff_review.arrive.take() {
            Some(Arrive::First) => {
                self.diff_review.cursor = diff_review::first_stop(&self.diff_nav)
            }
            Some(Arrive::LastHunk) => {
                let head = diff_review::step_hunk(&self.diff_nav, None, -1);
                self.diff_review.cursor = head
                    .map(|h| diff_review::landing(&self.diff_nav, h))
                    .or_else(|| diff_review::first_stop(&self.diff_nav));
                if let Some(head) = head {
                    self.diff_scroll.scroll_to_item(head, ScrollStrategy::Top);
                }
            }
            // Read again under the user (the turn ended, a file changed): they stay where they were.
            None if same => {
                if let Some(cursor) = self.diff_review.cursor {
                    self.diff_scroll
                        .scroll_to_item(cursor, ScrollStrategy::Nearest);
                }
            }
            None => {}
        }
    }

    /// No diff on show.
    fn clear_diff(&mut self) {
        self.diff.clear();
        self.diff_path = None;
        self.diff_rows = Default::default();
        self.diff_nav.clear();
        self.diff_cards.clear();
        self.diff_widest = None;
        self.diff_review.cursor = None;
        self.diff_review.anchor = None;
    }

    /// `path` is on its way: when it's another file, the cursor starts on its first change.
    fn arrive_at(&mut self, path: &str) {
        if self.diff_path.as_deref() != Some(path) {
            self.diff_review.arrive = Some(Arrive::First);
        }
    }

    /// Put `path`'s lines' cards in the rows, and move comments the diff has moved.
    fn rebuild_diff_rows(&mut self, cx: &mut Context<Self>) {
        let moved = self.compute_diff_rows(cx);
        if !moved.is_empty() {
            if let Some(key) = self.notes_key(cx) {
                self.workspace
                    .update(cx, |ws, cx| ws.move_comments(&key, &moved, cx));
            }
        }
        self.diff_review.seen_epoch = self.workspace.read(cx).review_notes_epoch;
        self.take_reveal();
        cx.notify();
    }

    /// The diff list's rows as things stand; what moved under its comments.
    fn compute_diff_rows(&mut self, cx: &mut Context<Self>) -> Vec<(u64, u32, u32)> {
        let was = self.diff_review.remember(&self.diff_nav);
        let drafts = self.notes_key(cx).map_or_else(Vec::new, |key| {
            let ws = self.workspace.read(cx);
            ws.review_notes
                .get(&key)
                .map(|n| n.drafts.clone())
                .unwrap_or_default()
        });
        let nav = line_nav(&self.diff);
        let rows: Vec<DiffRow> = (0..self.diff.len()).map(DiffRow::Line).collect();
        let width = diff_review::card_width(self.diff_list_width().max(320.), 12.);
        let (placed, moved, editor_placed) = {
            let path = self.diff_path.clone();
            let path_of = move |_: usize| path.clone();
            let lines = &self.diff;
            let text_of = |ix: usize| vec![lines[ix].1.to_string()];
            diff_review::place_cards(
                &nav,
                &path_of,
                &text_of,
                &drafts,
                self.diff_review.editing.as_ref(),
                DIFF_ROW,
                width,
                cx,
            )
        };
        self.diff_cards = diff_review::card_ends(&placed);
        let (rows, nav) = diff_review::merge(rows, nav, &placed, |p, part| DiffRow::Card {
            card: p.card,
            part,
            rows: p.rows,
        });
        self.diff_widest = rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| match r {
                DiffRow::Line(l) => Some((i, self.diff[*l].1.chars().count())),
                DiffRow::Card { .. } => None,
            })
            .max_by_key(|(_, n)| *n)
            .map(|(i, _)| i);
        self.diff_rows = std::rc::Rc::new(rows);
        self.diff_nav = nav;
        self.diff_review.editing_placed = editor_placed;
        self.diff_review.restore(was, &self.diff_nav);
        moved
    }

    /// Scroll to the card waiting to be shown, if it's in the rows now.
    fn take_reveal(&mut self) {
        let Some(id) = self.diff_review.reveal else {
            return;
        };
        let end = self
            .diff_cards
            .iter()
            .find(|(card, _)| *card == Card::Draft(id))
            .map(|(_, end)| *end);
        if let Some(end) = end {
            self.diff_scroll
                .scroll_to_item(end, ScrollStrategy::Nearest);
            self.diff_review.reveal = None;
        }
    }

    /// What a file's viewed mark goes by: a turn's diff never changes, and isn't the same diff as
    /// the working tree's, so each turn has its own marks.
    fn viewed_name(&self, path: &str) -> String {
        match &self.turn {
            Some(t) => match &t.from {
                TurnFrom::Here(range) => format!("turn:{}:{path}", range.to),
                TurnFrom::There { end, at, .. } => format!("turn:{end}@{at}:{path}"),
            },
            None => path.to_string(),
        }
    }

    /// Of the files listed, how many are marked viewed, and how many there are.
    fn viewed_counts(&self, cx: &App) -> (usize, usize) {
        let listed = self.files().len();
        let Some(key) = self.notes_key(cx) else {
            return (0, listed);
        };
        let ws = self.workspace.read(cx);
        let viewed = self
            .files()
            .iter()
            .filter(|f| ws.is_viewed(&key, &self.viewed_name(&f.path)))
            .count();
        (viewed, listed)
    }

    /// What reads `path`'s diff, as the file list shows it (off the main thread).
    fn diff_reader(&self, path: &str) -> Option<Box<dyn FnOnce() -> Vec<Line> + Send>> {
        if let Some(turn) = &self.turn {
            // Another machine's isn't read again for a mark: a turn's diff never changes.
            let TurnFrom::Here(range) = turn.from.clone() else {
                return None;
            };
            let p = path.to_string();
            let old = turn.renamed.get(path).cloned();
            return Some(Box::new(move || {
                trek_core::checkpoint::Repo::find(&range.repo)
                    .and_then(|r| {
                        r.diff_patch(&range.from, &range.to, &p, old.as_deref())
                            .ok()
                    })
                    .map(|text| diff_lines(&text.into()))
                    .unwrap_or_default()
            }));
        }
        let cwd = self.cwd.clone()?;
        let file = self.snap.files.iter().find(|f| f.path == path)?.clone();
        let against_base = self
            .target
            .clone()
            .zip(self.merge_base())
            .zip(self.change(path));
        Some(Box::new(move || match against_base {
            Some(((t, base), change)) => diff_lines(&worktree::file_diff(&t.wt, &base, &change)),
            None => file_diff(&cwd, &file),
        }))
    }

    /// Files marked viewed that have changed since aren't viewed any more; a mark made from the
    /// list learns what its file says.
    fn recheck_viewed(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.notes_key(cx) else {
            return;
        };
        let jobs: Vec<_> = {
            let ws = self.workspace.read(cx);
            self.files()
                .iter()
                .filter_map(|f| {
                    let name = self.viewed_name(&f.path);
                    let was = ws.viewed_sig(&key, &name)?.to_string();
                    Some((name, was, self.diff_reader(&f.path)?))
                })
                .collect()
        };
        if jobs.is_empty() {
            return;
        }
        self._viewed = Some(cx.spawn(async move |this, cx| {
            let now = cx
                .background_executor()
                .spawn(async move {
                    jobs.into_iter()
                        .map(|(name, was, read)| {
                            let lines = read();
                            let sig = diff_review::sig_of(lines.iter().map(|(_, t)| t.as_str()));
                            (name, was, sig)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let ws = this.workspace.clone();
                ws.update(cx, |ws, cx| {
                    for (name, was, sig) in now {
                        if was == diff_review::SIG_UNKNOWN {
                            ws.set_viewed(&key, &name, Some(sig), cx);
                        } else if was != sig {
                            ws.set_viewed(&key, &name, None, cx);
                        }
                    }
                });
            });
        }));
    }

    /// The file's viewed mark on, or off.
    fn toggle_viewed_path(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(key) = self.notes_key(cx) else {
            return;
        };
        let name = self.viewed_name(&path);
        let sig = if self.workspace.read(cx).is_viewed(&key, &name) {
            None
        } else if self.diff_path.as_deref() == Some(path.as_str()) {
            Some(diff_review::sig_of(
                self.diff.iter().map(|(_, t)| t.as_str()),
            ))
        } else {
            Some(diff_review::SIG_UNKNOWN.to_string())
        };
        let unknown = sig.as_deref() == Some(diff_review::SIG_UNKNOWN);
        self.workspace
            .update(cx, |ws, cx| ws.set_viewed(&key, &name, sig, cx));
        if unknown {
            self.recheck_viewed(cx);
        }
    }

    /// The next file along from the one selected that isn't marked viewed.
    fn next_unviewed(&self, cx: &App) -> Option<String> {
        let key = self.notes_key(cx)?;
        let ws = self.workspace.read(cx);
        let files = self.files();
        let at = self
            .selected
            .as_ref()
            .and_then(|s| files.iter().position(|f| &f.path == s))
            .unwrap_or(0);
        files[at..]
            .iter()
            .chain(files[..at].iter())
            .find(|f| !ws.is_viewed(&key, &self.viewed_name(&f.path)))
            .map(|f| f.path.clone())
    }

    /// The diff takes the keys (the turn's card's Review, and clicking a file, bring them here).
    pub fn focus_diff(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.diff_focus.focus(window, cx);
    }

    /// The rows of the diff as text, for tests: a line's text, or `card` for a comment's rows.
    #[cfg(any(test, feature = "test-support"))]
    pub fn describe_diff(&self) -> Vec<String> {
        self.diff_rows
            .iter()
            .map(|r| match r {
                DiffRow::Line(l) => self.diff[*l].1.clone().into(),
                DiffRow::Card { .. } => "card".into(),
            })
            .collect()
    }

    /// The line under the cursor, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn cursor_line(&self) -> Option<String> {
        match self.diff_rows.get(self.diff_review.cursor?)? {
            DiffRow::Line(l) => Some(self.diff[*l].1.clone().into()),
            DiffRow::Card { .. } => None,
        }
    }

    /// The file selected, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn selected_file(&self) -> Option<String> {
        self.selected.clone()
    }

    /// The viewed count the header shows, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn viewed_shown(&self, cx: &App) -> (usize, usize) {
        self.viewed_counts(cx)
    }

    /// A turn's changes: its files and their diffs, and the way back to the working tree's.
    fn render_turn(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let n = self.files().len();
        let there = (self.turn.as_ref()).is_some_and(|t| matches!(t.from, TurnFrom::There { .. }));
        let header = h_flex()
            .px_3()
            .h(px(40.))
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .text_size(to_rems(text::LABEL))
            .child(
                Icon::new(crate::assets::Lucide::FileDiff)
                    .small()
                    .text_color(muted),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_medium()
                    .child(t!("git-turn-title")),
            )
            .child(div().flex_1())
            .child(
                Button::new("git-turn-close")
                    .small()
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .label(match there {
                        true => t!("palette-close"),
                        false => t!("git-turn-close"),
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.close_turn(cx))),
            );
        let summary = t!("git-turn-files", count = n);
        v_flex()
            .id("git-turn")
            .test_support()
            .size_full()
            .child(header)
            .child(self.file_list(summary, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(self.diff_view(t!("git-turn-none"), window, cx)),
            )
            .into_any_element()
    }

    /// A worktree thread whose folder is gone.
    fn missing(&self, t: &Target, cx: &mut Context<Self>) -> AnyElement {
        let (ws1, ws2, id1, id2) = (
            self.workspace.clone(),
            self.workspace.clone(),
            t.thread.clone(),
            t.thread.clone(),
        );
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .px_6()
            .gap_3()
            .text_center()
            .child(
                div()
                    .text_size(to_rems(text::LABEL))
                    .font_medium()
                    .child(t!("composer-worktree-missing")),
            )
            .child(
                div()
                    .text_size(to_rems(text::LABEL))
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("git-worktree-gone", branch = &t.wt.branch)),
            )
            .child(
                h_flex()
                    .gap_2()
                    // Where another app's worktree was is that app's to fill again.
                    .when(
                        self.workspace.read(cx).worktree_owner(&t.thread).is_none(),
                        |el| {
                            el.child(
                                Button::new("git-wt-recreate")
                                    .small()
                                    .outline()
                                    .label(t!("composer-worktree-recreate"))
                                    .on_click(move |_, _, cx| {
                                        let id = id1.clone();
                                        ws1.update(cx, |ws, cx| ws.recreate_worktree(&id, cx))
                                    }),
                            )
                        },
                    )
                    .child(
                        Button::new("git-wt-local")
                            .small()
                            .ghost()
                            .label(t!("composer-worktree-run-local"))
                            .on_click(move |_, _, cx| {
                                let id = id2.clone();
                                ws2.update(cx, |ws, cx| ws.run_in_project_folder(&id, cx))
                            }),
                    ),
            )
            .into_any_element()
    }

    /// Review of a worktree thread: its changes against the base, then commit, push, pull
    /// request, merge and remove.
    fn render_review(
        &mut self,
        t: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        if self.preparing {
            return v_flex()
                .id("git-wt-preparing")
                .test_support()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().small().color(theme.muted_foreground))
                .child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(t!("git-worktree-making", branch = t.wt.branch)),
                )
                .into_any_element();
        }
        let state = match self.review.clone() {
            Some(Err(e)) if e == "missing" => return self.missing(&t, cx),
            Some(Err(e)) => {
                return v_flex()
                    .size_full()
                    .child(self.header(cx))
                    .child(super::empty(e.shown().into_owned(), cx))
                    .into_any_element();
            }
            Some(Ok(s)) => Some(s),
            None => None,
        };
        let review = state.as_ref().map(|s| s.review.clone()).unwrap_or_default();
        let mut parts = Vec::new();
        if !review.files.is_empty() {
            parts.push(t!("composer-branch-changed", changed = review.files.len()));
        }
        if review.ahead > 0 {
            parts.push(t!("pr-commits", count = review.ahead));
        }
        if review.uncommitted > 0 {
            parts.push(t!("git-uncommitted", count = review.uncommitted));
        }
        let pr = self.prs.get(&t.wt.branch).cloned().flatten();
        let pr_block = state.as_ref().and_then(|s| s.pr_block);
        let block = state.as_ref().and_then(|s| s.merge_block.clone());
        let nothing_to_merge = block.as_ref() == Some(&MergeBlock::NothingToMerge);
        let generate = self.workspace.read(cx).can_write_with_claude();
        let busy = self.busy;
        let base = t.wt.base.clone();
        let (ws, id) = (self.workspace.clone(), t.thread.clone());

        let graph = {
            let end = super::branch_graph::end_state(review.ahead, block.as_ref(), busy.is_some());
            let label = match busy {
                Some(op) => op.under_way(&base),
                None => super::branch_graph::end_label(end, &base),
            };
            let since = match &self.graph_at {
                Some((b, at)) if *b == t.wt.branch => *at,
                _ => {
                    self.graph_at = Some((t.wt.branch.clone(), std::time::Instant::now()));
                    std::time::Instant::now()
                }
            };
            let clock = (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() % 1_000_000)
                .unwrap_or(0) as f32)
                / 1000.;
            super::branch_graph::card(
                super::branch_graph::GraphArgs {
                    base: &base,
                    branch: &t.wt.branch,
                    ahead: review.ahead,
                    behind: review.behind,
                    end,
                    label,
                    since,
                    animate: self.workspace.read(cx).motion(cx),
                    clock,
                },
                cx,
            )
        };

        let commit = v_flex()
            .p_3()
            .gap_2()
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .id("git-message")
                            .test_support()
                            .flex_1()
                            .child(Input::new(&self.message).small()),
                    )
                    .when(generate, |el| {
                        el.child(
                            crate::ui::icon_button(
                                "git-generate",
                                crate::assets::Lucide::Sparkles,
                                t!("git-message-write"),
                            )
                            .loading(busy == Some(Op::Generate))
                            .disabled(review.uncommitted == 0)
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.generate_message(window, cx)
                                }),
                            ),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("git-commit")
                            .small()
                            .primary()
                            .flex_1()
                            .loading(busy == Some(Op::Commit))
                            .disabled(review.uncommitted == 0)
                            .label(t!("git-commit-all"))
                            .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
                    )
                    .child(
                        Button::new("git-push")
                            .small()
                            .outline()
                            .loading(busy == Some(Op::Push))
                            .disabled(review.ahead == 0 || review.unpushed == Some(0))
                            .icon(IconName::ArrowUp)
                            .label(match review.unpushed {
                                Some(n) if n > 0 => format!("Push {n}"),
                                _ => "Push".into(),
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.push(window, cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .when(pr.is_none(), |el| {
                        el.child(
                            Button::new("git-pr")
                                .small()
                                .outline()
                                .flex_1()
                                .loading(busy == Some(Op::PullRequest))
                                .disabled(review.ahead == 0 || pr_block.is_some())
                                .icon(crate::assets::Lucide::GitPullRequestCreate)
                                .label(t!("git-pr-create"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.create_pr(window, cx)),
                                ),
                        )
                    })
                    .child(
                        Button::new("git-merge")
                            .small()
                            .outline()
                            .flex_1()
                            .loading(busy == Some(Op::Merge))
                            .disabled(nothing_to_merge)
                            .icon(crate::assets::Lucide::GitMerge)
                            .label(t!("git-merge-into", base = &base))
                            .on_click(cx.listener(|this, _, window, cx| this.merge(window, cx))),
                    ),
            )
            // Why there's no pull request to open, or what it would leave out.
            .when_some(
                pr_note(pr.is_none(), pr_block, review.ahead, review.uncommitted),
                |el, note| {
                    el.child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(note),
                    )
                },
            )
            // What stands in the way of merging (nothing to say when there's nothing to merge).
            .when_some(
                block.filter(|b| *b != MergeBlock::NothingToMerge),
                |el, b| {
                    el.child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(b.explain(&base).shown().into_owned()),
                    )
                },
            )
            // The pull request, as a link that opens it.
            .when_some(pr.clone(), |el, url| {
                let label = pr_label(&url);
                el.child(
                    h_flex()
                        .id("git-pr-link")
                        .test_support()
                        .gap(px(6.))
                        .min_w_0()
                        .cursor_pointer()
                        .text_size(to_rems(text::LABEL))
                        .text_color(theme.foreground.opacity(0.85))
                        .hover(|s| s.text_color(theme.foreground).underline())
                        .child(
                            Icon::new(crate::assets::Lucide::GitPullRequest)
                                .small()
                                .text_color(theme.muted_foreground),
                        )
                        .child(div().min_w_0().truncate().child(label))
                        .child(
                            Icon::new(IconName::ExternalLink)
                                .xsmall()
                                .text_color(theme.muted_foreground),
                        )
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            })
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("git-reveal")
                            .small()
                            .ghost()
                            .icon(IconName::FolderOpen)
                            .label(t!("platform-show-in-file-manager"))
                            .on_click({
                                let path = t.wt.path.clone();
                                move |_, _, cx| cx.reveal_path(&path)
                            }),
                    )
                    .child(div().flex_1())
                    // One another app keeps isn't Trek's to remove.
                    .when(
                        self.workspace.read(cx).worktree_owner(&id).is_none(),
                        |el| {
                            el.child(
                                Button::new("git-remove")
                                    .small()
                                    .ghost()
                                    .icon(crate::assets::Lucide::Trash)
                                    .destructive()
                                    .label(t!("git-worktree-remove"))
                                    .on_click(move |_, window, cx| {
                                        crate::worktree_ui::confirm_remove(
                                            ws.clone(),
                                            id.clone(),
                                            window,
                                            cx,
                                        )
                                    }),
                            )
                        },
                    ),
            );

        v_flex()
            .size_full()
            .child(self.header(cx))
            .child(graph)
            .child(self.file_list(
                if parts.is_empty() {
                    t!("git-no-changes")
                } else {
                    parts.join(" · ")
                },
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(self.diff_view(t!("git-no-changes-base"), window, cx)),
            )
            .child(commit)
            .into_any_element()
    }
}

impl ReviewHost for GitPanel {
    fn review(&self) -> &DiffReview {
        &self.diff_review
    }

    fn review_mut(&mut self) -> &mut DiffReview {
        &mut self.diff_review
    }

    fn workspace_entity(&self) -> Entity<Workspace> {
        self.workspace.clone()
    }

    fn nav(&self) -> &[Nav] {
        &self.diff_nav
    }

    fn list_scroll(&self) -> &UniformListScrollHandle {
        &self.diff_scroll
    }

    fn diff_focus(&self) -> FocusHandle {
        self.diff_focus.clone()
    }

    /// The thread whose changes are on show; with none (a draft), the folder.
    fn notes_key(&self, cx: &App) -> Option<String> {
        if let Some(t) = &self.turn {
            return Some(t.thread.clone());
        }
        match self.workspace.read(cx).current_thread() {
            Some(t) if !self.ide => Some(t.id.clone()),
            _ => self.cwd.as_deref().map(diff_review::folder_key),
        }
    }

    fn path_of(&self, _: usize) -> Option<String> {
        self.diff_path.clone()
    }

    fn text_of(&self, ix: usize) -> Vec<String> {
        match self.diff_rows.get(ix) {
            Some(DiffRow::Line(l)) => vec![self.diff[*l].1.clone().into()],
            _ => vec![],
        }
    }

    fn placements(&self) -> &[(Card, usize)] {
        &self.diff_cards
    }

    fn rows_changed(&mut self, cx: &mut Context<Self>) {
        self.rebuild_diff_rows(cx);
    }

    /// One file shows at a time: the next in the list.
    fn go_to_file(&mut self, by: isize, _: &mut Window, cx: &mut Context<Self>) {
        let files = self.files();
        if files.is_empty() {
            return;
        }
        let at = self
            .selected
            .as_ref()
            .and_then(|s| files.iter().position(|f| &f.path == s));
        let next = match at {
            Some(at) if by > 0 => files.get(at + 1),
            Some(at) => at.checked_sub(1).and_then(|at| files.get(at)),
            None if by > 0 => files.first(),
            None => files.last(),
        };
        if let Some(next) = next.map(|f| f.path.clone()) {
            self.select(next, cx);
        }
    }

    fn ran_out_of_hunks(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.selected.clone();
        self.go_to_file(by, window, cx);
        if by < 0 && self.selected != before {
            self.diff_review.arrive = Some(Arrive::LastHunk);
        }
    }

    /// Marked by key, the next file not viewed comes up (none left: the diff pane says so).
    fn toggle_viewed(&mut self, advance: bool, _: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        self.toggle_viewed_path(path.clone(), cx);
        let Some(key) = self.notes_key(cx) else {
            return;
        };
        let now_viewed = self
            .workspace
            .read(cx)
            .is_viewed(&key, &self.viewed_name(&path));
        if advance && now_viewed {
            match self.next_unviewed(cx) {
                Some(next) => self.select(next, cx),
                None => {
                    self.selected = None;
                    self.clear_diff();
                    self._diff = None;
                }
            }
        }
        cx.notify();
    }

    /// As the rest of the Agents' side sees it: the thread on screen, or the draft's first message.
    fn deliver(&mut self, text: String, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let target = self.turn.as_ref().map(|t| t.thread.clone()).or_else(|| {
            self.workspace
                .read(cx)
                .current_thread()
                .map(|t| t.id.clone())
        });
        let scope = target.map_or(Scope::Main, Scope::Thread);
        self.workspace
            .update(cx, |ws, cx| ws.send_comments_in(&scope, text, cx))
    }

    fn show_draft(&mut self, draft: &Draft, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(draft.path.as_str())
            && self.files().iter().any(|f| f.path == draft.path)
        {
            self.select(draft.path.clone(), cx);
        }
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |_, cx| cx.emit(WorkspaceEvent::FocusComposer));
    }
}

impl Render for GitPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::keep_placeholder(&self.message, t!("git-message"), window, cx);
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        if self.turn.is_some() {
            return self.render_turn(window, cx);
        }
        if self.cwd.is_none() {
            // A thread on another machine: its repository is there, and this panel reads this
            // computer's. Said as it is, rather than as if no project were open.
            let ws = self.workspace.read(cx);
            let hint = match ws.on_machine_in(&ws.harness_scope()) {
                Some(name) => t!("git-elsewhere", name = name),
                None => t!("git-no-project"),
            };
            return super::empty(hint, cx).into_any_element();
        }
        if let Some(t) = self.target.clone() {
            return self.render_review(t, window, cx);
        }
        if !self.snap.is_repo && !self.loading && trek_core::git::git_binary().is_err() {
            return super::empty(trek_core::git::GitMissing::said().shown().into_owned(), cx)
                .into_any_element();
        }
        if !self.snap.is_repo && !self.loading {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .text_color(muted)
                        .child(t!("git-no-repository")),
                )
                .child(
                    Button::new("git-init")
                        .small()
                        .outline()
                        .label(t!("git-init"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.run(Op::Initialize, vec![vec!["init".into()]], window, cx)
                        })),
                )
                .into_any_element();
        }
        let header = self.header(cx);
        let summary = match self.snap.files.len() {
            0 => t!("git-no-changes"),
            n => t!("composer-branch-changed", changed = n),
        };
        let files = self.file_list(summary, cx);
        let diff = self.diff_view(t!("git-clean"), window, cx);

        let chat = self
            .cwd
            .as_deref()
            .is_some_and(trek_core::paths::is_chat_dir);
        let push = push_state(&self.snap);
        let behind = self.snap.upstream.map_or(0, |(behind, _)| behind);
        let commit = v_flex()
            .p_3()
            .gap_2()
            .border_t_1()
            .border_color(theme.border)
            .child(Input::new(&self.message).small())
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("git-commit")
                            .small()
                            .primary()
                            .flex_1()
                            .loading(self.busy == Some(Op::Commit))
                            .disabled(self.snap.files.is_empty())
                            .label(t!("git-commit-all"))
                            .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
                    )
                    .child(
                        Button::new("git-push")
                            .small()
                            .outline()
                            .loading(self.busy == Some(Op::Push))
                            .disabled(!push.enabled)
                            .icon(IconName::ArrowUp)
                            .label(push.label.clone())
                            .on_click(cx.listener(|this, _, window, cx| this.push(window, cx))),
                    )
                    // Behind its upstream: a pull that only fast-forwards.
                    .when(behind > 0, |el| {
                        el.child(
                            Button::new("git-pull")
                                .small()
                                .outline()
                                .loading(self.busy == Some(Op::Pull))
                                .icon(IconName::ArrowDown)
                                .label(format!("Pull {behind}"))
                                .on_click(cx.listener(|this, _, window, cx| this.pull(window, cx))),
                        )
                    }),
            )
            .when_some(push.note, |el, note| {
                el.child(
                    div()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(note),
                )
            });

        v_flex()
            .size_full()
            .child(header)
            .child(files)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(diff),
            )
            // A chat without a project has Trek's own scratch repository: nothing to commit or push.
            .when(!chat, |el| el.child(commit))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LineKind, Nav, diff_lines, failure_text, hunk_starts, line_nav, parse_numstat,
        parse_status, pr_body, pr_label,
    };

    #[test]
    fn a_failed_git_action_is_one_plain_line_with_what_git_said_kept_for_a_click() {
        let raw = "fatal: 'origin' does not appear to be a git repository\nfatal: Could not read from remote repository.\n\nPlease make sure you have the correct access rights\nand the repository exists.";
        let (line, detail) = failure_text(raw, "Push failed");
        assert!(line.starts_with("This project has no remote"), "{line}");
        assert!(!line.contains('\n'));
        assert_eq!(detail.as_deref(), Some(raw));
        // Something git says in one line needs no second reading.
        let (line, detail) = failure_text("fatal: pathspec 'x' did not match", "Push failed");
        assert_eq!(line, "Pathspec 'x' did not match");
        assert!(detail.is_some());
        let (line, detail) = failure_text(
            "This repository has no origin remote to push to.",
            "Push failed",
        );
        assert_eq!(line, "This repository has no origin remote to push to.");
        assert_eq!(detail, None);
        // Nothing said at all falls back to the action's own words; a long log keeps its end.
        assert_eq!(
            failure_text("", "Pull failed"),
            ("Pull failed".into(), None)
        );
        let long = format!("{}\nthe verdict", "x".repeat(5_000));
        let (_, detail) = failure_text(&long, "Commit failed");
        let detail = detail.unwrap();
        assert!(detail.ends_with("the verdict") && detail.chars().count() < 1_600);
    }

    #[test]
    fn a_diffs_lines_are_numbered_from_their_hunks() {
        let lines = diff_lines(
            &"diff --git a/f b/f\nnew file mode 100644\n--- a/f\n+++ b/f\n@@ -2,3 +2,3 @@\n ctx\n-old\n+new\n ctx\n\\ No newline at end of file\n@@ -40 +40,2 @@\n same\n+more\n"
                .into(),
        );
        let nav = line_nav(&lines);
        let numbers: Vec<String> = nav
            .iter()
            .map(|n| match n {
                Nav::Line { old, new, hunk, .. } => {
                    format!("{}:{old:?}:{new:?}", hunk.unwrap())
                }
                Nav::Hunk { hunk, .. } => format!("head {hunk}"),
                Nav::Skip => "skip".into(),
                Nav::File { .. } => "file".into(),
            })
            .collect();
        assert_eq!(
            numbers,
            [
                "skip", // new file mode: no line of the file
                "head 0",
                "0:Some(2):Some(2)",
                "0:Some(3):None",
                "0:None:Some(3)",
                "0:Some(4):Some(4)",
                "skip", // no newline
                "head 1",
                "1:Some(40):Some(40)",
                "1:None:Some(41)",
            ]
        );
    }

    #[test]
    fn an_untracked_files_lines_count_from_one_and_a_note_is_no_line() {
        let lines = vec![(LineKind::Add, "+a".into()), (LineKind::Add, "+b".into())];
        assert!(matches!(
            line_nav(&lines)[1],
            Nav::Line {
                new: Some(2),
                hunk: None,
                ..
            }
        ));
        let note = vec![(LineKind::Ctx, "Binary file".into())];
        assert_eq!(line_nav(&note), [Nav::Skip]);
    }

    #[test]
    fn a_hunks_head_says_where_each_side_starts() {
        assert_eq!(hunk_starts("@@ -2,3 +5,4 @@ fn main"), Some((2, 5)));
        assert_eq!(hunk_starts("@@ -7 +7 @@"), Some((7, 7)));
        assert_eq!(hunk_starts("@@ -3,0 +4,2 @@"), Some((4, 4)));
        assert_eq!(hunk_starts("@@ -3,2 +2,0 @@"), Some((3, 3)));
        assert_eq!(hunk_starts("nonsense"), None);
    }

    #[test]
    fn pull_request_links_read_as_repo_and_number() {
        assert_eq!(
            pr_label("https://github.com/dokyit/Trek/pull/42"),
            "dokyit/Trek#42"
        );
        assert_eq!(
            pr_label("https://github.com/dokyit/Trek/pull/42/"),
            "dokyit/Trek#42"
        );
        assert_eq!(
            pr_label("https://example.com/merge/7"),
            "https://example.com/merge/7"
        );
    }

    #[test]
    fn pull_requests_describe_the_work_then_the_commits() {
        let commits = vec!["Add a verbose flag".to_string(), "Test it".to_string()];
        assert_eq!(
            pr_body(Some("  Added `--verbose`.\n"), &commits),
            "Added `--verbose`.\n\nCommits:\n- Add a verbose flag\n- Test it"
        );
        assert_eq!(
            pr_body(None, &commits[..1]),
            "Commits:\n- Add a verbose flag"
        );
        let long = "é".repeat(2000);
        let body = pr_body(Some(&long), &[]);
        assert!(body.ends_with('…') && body.len() <= 3003);
    }

    #[test]
    fn status_paths_come_unquoted_with_renames_at_their_new_path() {
        let out = " M résumé.md\0?? a \"b\".txt\0R  new.rs\0old.rs\0A  日本.txt\0";
        let files = parse_status(out);
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(s, p)| (s.as_str(), p.as_str()))
            .collect();
        assert_eq!(
            files,
            [
                ("M", "résumé.md"),
                ("??", "a \"b\".txt"),
                ("R", "new.rs"),
                ("A", "日本.txt")
            ]
        );
    }

    #[test]
    fn numstat_counts_are_keyed_by_the_real_path() {
        let stats =
            parse_numstat("3\t1\tr\u{e9}sum\u{e9}.md\0-\t-\timg.png\x000\t0\t\0old.rs\0new.rs\0");
        assert_eq!(stats.get("résumé.md"), Some(&(3, 1)));
        assert_eq!(stats.get("img.png"), Some(&(0, 0)));
        assert_eq!(stats.get("new.rs"), Some(&(0, 0)));
        assert_eq!(stats.len(), 3);
    }

    #[test]
    fn the_snapshot_of_a_repo_names_a_non_ascii_file_by_its_path() {
        let dir = std::env::temp_dir().join(format!("trek-git-panel-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run =
            |args: &[&str]| assert!(crate::panels::git::git(&dir, args).is_ok(), "git {args:?}");
        run(&["init", "-q"]);
        std::fs::write(dir.join("résumé.md"), "one\n").unwrap();
        run(&["add", "."]);
        run(&[
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "first",
        ]);
        std::fs::write(dir.join("résumé.md"), "one\ntwo\n").unwrap();
        std::fs::write(dir.join("é.txt"), "a\nb\nc\n").unwrap();
        let snap = super::snapshot(&dir);
        let by_path = |p: &str| {
            snap.files
                .iter()
                .find(|f| f.path == p)
                .unwrap_or_else(|| panic!("{p} missing from {:?}", snap.files))
        };
        assert_eq!(
            (
                by_path("résumé.md").additions,
                by_path("résumé.md").deletions
            ),
            (1, 0)
        );
        assert_eq!(by_path("é.txt").additions, 3);
        let diff = super::file_diff(&dir, by_path("résumé.md"));
        assert!(
            diff.iter().any(|(_, l)| l == "+two"),
            "no added line in the diff of résumé.md ({} lines)",
            diff.len()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_renamed_files_diff_says_it_was_renamed_instead_of_adding_every_line() {
        let dir = std::env::temp_dir().join(format!("trek-git-rename-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run =
            |args: &[&str]| assert!(crate::panels::git::git(&dir, args).is_ok(), "git {args:?}");
        run(&["init", "-q"]);
        std::fs::write(dir.join("old.txt"), "a\nb\nc\nd\ne\nf\ng\nh\n").unwrap();
        run(&["add", "."]);
        run(&[
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "first",
        ]);
        run(&["mv", "old.txt", "new.txt"]);
        let snap = super::snapshot(&dir);
        let file = snap.files.iter().find(|f| f.path == "new.txt").unwrap();
        let diff = super::file_diff(&dir, file);
        assert!(
            diff.iter().any(|(_, l)| l == "rename from old.txt"),
            "a rename says so: {diff:?}"
        );
        assert!(
            !diff.iter().any(|(k, _)| *k == LineKind::Add),
            "no line of a pure rename is 'added': {diff:?}"
        );
        // The runner never waits for an editor or a prompt.
        assert_eq!(
            crate::panels::git::git(&dir, &["var", "GIT_EDITOR"])
                .unwrap()
                .trim(),
            "true"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rename_from_a_short_path_does_not_swallow_the_next_file() {
        let files = parse_status("R  b.c\0a.c\0 M zzzz.txt\0");
        assert_eq!(
            files,
            [
                ("R".to_string(), "b.c".to_string()),
                ("M".to_string(), "zzzz.txt".to_string())
            ]
        );
    }

    #[test]
    fn the_push_button_says_what_pushing_would_do() {
        use super::{Snapshot, push_state};
        let snap = |remote, branch: &str, upstream| Snapshot {
            is_repo: true,
            branch: branch.into(),
            upstream,
            has_remote: remote,
            files: vec![],
        };
        // Nowhere to push: disabled, with the way to add one.
        let none = push_state(&snap(false, "main", None));
        assert!(!none.enabled && none.note.unwrap().contains("No remote"));
        // A remote that hasn't seen the branch: the first push publishes it.
        let new = push_state(&snap(true, "feat", None));
        assert_eq!(
            (new.label.as_str(), new.enabled, new.note),
            ("Publish branch", true, None)
        );
        // Tracking: the count ahead, and nothing to push when level or only behind.
        assert_eq!(
            push_state(&snap(true, "main", Some((0, 3)))).label,
            "Push 3"
        );
        assert!(!push_state(&snap(true, "main", Some((2, 0)))).enabled);
        assert!(!push_state(&snap(true, "", None)).enabled, "detached");
    }

    #[test]
    fn the_pull_request_button_says_why_it_cant_be_pressed_or_what_it_leaves_out() {
        use super::pr_note;
        use trek_core::worktree::PrBlock;
        let said = |no_pr, block, ahead, dirty| pr_note(no_pr, block, ahead, dirty);
        assert!(
            said(true, Some(PrBlock::SignedOut), 2, 0)
                .unwrap()
                .contains("gh auth login")
        );
        assert!(
            said(true, Some(PrBlock::NoGh), 2, 0)
                .unwrap()
                .contains("GitHub CLI")
        );
        // Nothing to open one for, or one is open already: nothing to say.
        assert_eq!(said(true, Some(PrBlock::NoGh), 0, 0), None);
        assert_eq!(said(false, Some(PrBlock::NoGh), 2, 0), None);
        // Open to open, with work left out of it.
        assert_eq!(
            said(true, None, 1, 1).as_deref(),
            Some("1 change is not committed, so not in the pull request.")
        );
        assert_eq!(
            said(true, None, 1, 3).as_deref(),
            Some("3 changes are not committed, so not in the pull request.")
        );
        assert_eq!(said(true, None, 1, 0), None);
    }

    #[test]
    fn a_new_branch_name_has_no_spaces_and_is_never_an_option() {
        use super::branch_name;
        assert_eq!(
            branch_name("  fix the  parser "),
            Some("fix-the-parser".into())
        );
        assert_eq!(branch_name("feature/login"), Some("feature/login".into()));
        assert_eq!(branch_name("   "), None);
        assert_eq!(branch_name("--force"), None);
    }

    #[test]
    fn a_diff_past_the_cap_says_it_was_cut_and_the_note_is_no_line_to_comment_on() {
        let mut text = String::from("@@ -0,0 +1,6000 @@");
        for i in 0..6000 {
            text.push_str(&format!("\n+line {i}"));
        }
        let lines = diff_lines(&text.into());
        assert_eq!(
            lines.len(),
            5001,
            "the cap's worth of lines (head included) and the note"
        );
        let (kind, note) = lines.last().unwrap();
        assert_eq!(*kind, LineKind::Note);
        assert_eq!(*note, "Showing the first 5000 of 6001 lines.");
        assert_eq!(*line_nav(&lines).last().unwrap(), Nav::Skip);
        // A short one has no note.
        assert!(
            diff_lines(&"@@ -1 +1 @@\n-a\n+b".into())
                .iter()
                .all(|(k, _)| *k != LineKind::Note)
        );
    }

    #[test]
    fn removed_lines_starting_dashes_and_added_ones_starting_pluses_show_in_a_diff() {
        let patch = "diff --git a/q.sql b/q.sql\nindex 1..2 100644\n--- a/q.sql\n+++ b/q.sql\n@@ -1,2 +1,2 @@\n--- legacy\n+++counter;\n ctx\ndiff --git a/r b/r\n--- a/r\n+++ b/r\n@@ -1 +1 @@\n-x\n+y\n";
        let kinds = diff_lines(&patch.into());
        let lines: Vec<(bool, &str)> = kinds
            .iter()
            .map(|(k, l)| (matches!(k, LineKind::Del | LineKind::Add), l.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                (false, "@@ -1,2 +1,2 @@"),
                (true, "--- legacy"),
                (true, "+++counter;"),
                (false, " ctx"),
                (false, "@@ -1 +1 @@"),
                (true, "-x"),
                (true, "+y"),
            ]
        );
    }

    #[test]
    fn a_folder_inside_the_repo_shows_its_diffs_and_untracked_files() {
        let dir = std::env::temp_dir().join(format!("trek-git-panel-sub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        let run =
            |args: &[&str]| assert!(crate::panels::git::git(&dir, args).is_ok(), "git {args:?}");
        run(&["init", "-q"]);
        std::fs::write(dir.join("app/a.txt"), "one\n").unwrap();
        run(&["add", "."]);
        run(&[
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "first",
        ]);
        std::fs::write(dir.join("app/a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(dir.join("app/new.txt"), "a\n++b\nc\n").unwrap();
        let sub = dir.join("app");
        let snap = super::snapshot(&sub);
        let by_path = |p: &str| {
            snap.files
                .iter()
                .find(|f| f.path == p)
                .unwrap_or_else(|| panic!("{p} missing from {:?}", snap.files))
        };
        assert_eq!(by_path("app/new.txt").additions, 3);
        let diff = super::file_diff(&sub, by_path("app/a.txt"));
        assert!(diff.iter().any(|(_, l)| l == "+two"), "{diff:?}");
        let new = super::file_diff(&sub, by_path("app/new.txt"));
        assert!(new.iter().any(|(_, l)| l == "+++b"), "{new:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
