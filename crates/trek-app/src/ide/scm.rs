//! Source Control in the editor's side bar, as VS Code lays it out: the commit message and
//! Commit (what's staged, or everything when nothing is), then Staged Changes and Changes. A
//! click on a file opens its diff in an editor tab (the preview tab, as a click in the Explorer
//! does); its row has Stage or Unstage, and Discard (which asks first: tracked files go back to
//! the index's version, new ones to the Trash), and a context menu with the rest (Open File, Open
//! Changes, Copy Path, Reveal in Finder). Git runs off the main thread; once it's done the list,
//! the status bar's branch, the activity badge, the Explorer's marks and open diffs read again
//! at once (no waiting on a timer).

use super::IdeWorkbench;
use super::diff_view::DiffSource;
use crate::fluent::ControlExt as _;
use crate::palette;
use crate::scale::{text, to_rems};
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use trek_i18n::t;

/// The largest untracked file whose lines are counted.
const COUNT_LIMIT: u64 = 4 << 20;

/// What git is asked to do here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScmOp {
    Stage,
    Unstage,
    Discard,
    Commit,
    Push,
    Init,
}

impl ScmOp {
    /// What a toast says when it failed and git gave no reason of its own.
    pub(super) fn failed(self) -> String {
        let action = match self {
            ScmOp::Stage => "stage",
            ScmOp::Unstage => "unstage",
            ScmOp::Discard => "discard",
            ScmOp::Commit => "commit",
            ScmOp::Push => "push",
            ScmOp::Init => "init",
        };
        t!("scm-failed", action = action)
    }
}

/// A changed file, in one of the two lists.
#[derive(Debug, Clone, PartialEq)]
pub struct ScmFile {
    /// Relative to the repository's top folder.
    pub rel: String,
    /// `M`, `A`, `D`, `R`, `U` (untracked) or `!` (in conflict).
    pub status: char,
    pub added: i64,
    pub removed: i64,
}

impl ScmFile {
    /// Whether discarding it loses its changes for good: a file new to git goes to the Trash.
    fn discards_for_good(&self) -> bool {
        self.status != 'U'
    }
}

/// The repository's state, as read.
#[derive(Debug, Clone, Default)]
pub struct ScmState {
    pub repo: bool,
    /// The repository's top folder (as the IDE folder names it).
    pub top: Option<PathBuf>,
    pub branch: String,
    /// (behind, ahead) its upstream.
    pub upstream: Option<(u32, u32)>,
    pub staged: Vec<ScmFile>,
    pub changes: Vec<ScmFile>,
}

fn numstat(top: &Path, cached: bool) -> HashMap<String, (i64, i64)> {
    let mut args = vec!["diff", "--numstat", "-z", "-M", "--no-ext-diff"];
    if cached {
        args.push("--cached");
    }
    numstat_counts(&super::git::run(top, &args).unwrap_or_default())
}

/// `git diff --numstat -z` as (added, removed) by path. A rename is `a<TAB>r<TAB>` then the old
/// and the new path as entries of their own: counted under the new one, as its row is.
fn numstat_counts(out: &str) -> HashMap<String, (i64, i64)> {
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    let mut counts = HashMap::new();
    while let Some(e) = entries.next() {
        let mut parts = e.splitn(3, '\t');
        let (Some(a), Some(r), Some(p)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let path = if p.is_empty() {
            entries.next();
            entries.next()
        } else {
            Some(p)
        };
        if let Some(path) = path {
            counts.insert(
                path.to_string(),
                (a.parse().unwrap_or(0), r.parse().unwrap_or(0)),
            );
        }
    }
    counts
}

/// The old paths of the renames staged under `rels` (their new paths): unstaging a rename has
/// to put the old path back in the index too, or its deletion stays staged.
fn renamed_from(top: &Path, rels: &[String]) -> Vec<String> {
    let out = super::git::run(
        top,
        &[
            "diff",
            "--cached",
            "--name-status",
            "-z",
            "-M",
            "--diff-filter=R",
        ],
    )
    .unwrap_or_default();
    renamed_from_in(&out, rels)
}

/// `renamed_from` over `git diff --name-status -z` output: `R100`, the old path, the new path.
fn renamed_from_in(out: &str, rels: &[String]) -> Vec<String> {
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    let mut old = vec![];
    while let Some(status) = entries.next() {
        if !status.starts_with('R') {
            entries.next();
            continue;
        }
        if let (Some(from), Some(to)) = (entries.next(), entries.next()) {
            if rels.iter().any(|r| r == to) {
                old.push(from.to_string());
            }
        }
    }
    old
}

/// `git status --porcelain=v1 -z` as (index, worktree, path) per changed file. A rename or copy
/// is followed by an entry with just the old path (no `XY ` prefix, however short): skipped.
fn status_entries(out: &[u8]) -> Vec<(char, char, String)> {
    let mut entries = out.split(|b| *b == 0).filter(|e| !e.is_empty());
    let mut found = vec![];
    while let Some(e) = entries.next() {
        if e.len() < 4 {
            continue;
        }
        let (x, y) = (e[0] as char, e[1] as char);
        if x == 'R' || x == 'C' {
            entries.next();
        }
        found.push((x, y, String::from_utf8_lossy(&e[3..]).to_string()));
    }
    found
}

/// Read the repository holding `root`: its branch and the two lists.
pub fn read(root: &Path) -> ScmState {
    let Some(top) = super::git::top(root) else {
        return ScmState::default();
    };
    let branch = super::git::run(&top, &["branch", "--show-current"])
        .map(|b| b.trim().to_string())
        .unwrap_or_default();
    let upstream = super::git::run(
        &top,
        &["rev-list", "--left-right", "--count", "@{u}...HEAD"],
    )
    .ok()
    .and_then(|s| {
        let mut it = s.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
        Some((it.next()?, it.next()?))
    });
    let out = super::git::command(&top)
        .args(["status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
        .unwrap_or_default();
    let (staged_n, changes_n) = (numstat(&top, true), numstat(&top, false));
    let mut state = ScmState {
        repo: true,
        top: Some(top.clone()),
        branch,
        upstream,
        ..Default::default()
    };
    for (x, y, rel) in status_entries(&out) {
        let conflict = x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D');
        if conflict {
            state.changes.push(ScmFile {
                rel,
                status: '!',
                added: 0,
                removed: 0,
            });
            continue;
        }
        if x == '?' {
            let lines = std::fs::metadata(top.join(&rel))
                .ok()
                .filter(|m| m.len() <= COUNT_LIMIT)
                .and_then(|_| std::fs::read_to_string(top.join(&rel)).ok())
                .map_or(0, |t| t.lines().count() as i64);
            state.changes.push(ScmFile {
                rel,
                status: 'U',
                added: lines,
                removed: 0,
            });
            continue;
        }
        if x != ' ' {
            let (a, r) = staged_n.get(&rel).copied().unwrap_or_default();
            state.staged.push(ScmFile {
                rel: rel.clone(),
                status: if x == 'C' { 'A' } else { x },
                added: a,
                removed: r,
            });
        }
        if y != ' ' {
            let (a, r) = changes_n.get(&rel).copied().unwrap_or_default();
            state.changes.push(ScmFile {
                rel,
                status: y,
                added: a,
                removed: r,
            });
        }
    }
    state
}

/// Which list a row is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum List {
    Staged,
    Changes,
}

pub struct ScmView {
    workspace: Entity<Workspace>,
    workbench: WeakEntity<IdeWorkbench>,
    root: Option<PathBuf>,
    pub state: ScmState,
    loading: bool,
    /// Git at work: what's running (its button spins).
    busy: Option<ScmOp>,
    message: Entity<InputState>,
    /// The file whose diff is open, by (list, path).
    selected: Option<(bool, String)>,
    /// `files_epoch` + `turns_finished` as last read.
    seen: u64,
    run: u64,
    _read: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ScmView {
    pub fn new(
        workspace: Entity<Workspace>,
        workbench: WeakEntity<IdeWorkbench>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let message = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::keys::shared(&t!("scm-message")))
        });
        let subscriptions = vec![
            cx.observe(&workspace, |this, ws, cx| {
                let (root, seen) = {
                    let ws = ws.read(cx);
                    (
                        ws.ide_root.clone(),
                        ws.files_epoch + ws.turns_finished + ws.agent_edits,
                    )
                };
                if root != this.root || seen != this.seen {
                    this.seen = seen;
                    this.refresh(cx);
                }
            }),
            cx.subscribe_in(
                &message,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter {
                        secondary: true, ..
                    } = event
                    {
                        this.commit(window, cx);
                    }
                },
            ),
        ];
        let mut this = Self {
            workspace,
            workbench,
            root: None,
            state: ScmState::default(),
            loading: false,
            busy: None,
            message,
            selected: None,
            seen: 0,
            run: 0,
            _read: None,
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    /// Read the repository again (off the main thread).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.root = self.workspace.read(cx).ide_root.clone();
        let Some(root) = self.root.clone() else {
            self.state = ScmState::default();
            cx.notify();
            return;
        };
        self.run += 1;
        let run = self.run;
        self.loading = true;
        cx.notify();
        self._read = Some(cx.spawn(async move |this, cx| {
            let state = cx
                .background_executor()
                .spawn(async move { read(&root) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.run == run {
                    this.loading = false;
                    this.state = state;
                    cx.notify();
                }
            });
        }));
    }

    /// Run `op` (git, off the main thread) with `label`'s button spinning; then everything that
    /// shows git's state reads it again, at once.
    fn run_op(
        &mut self,
        label: ScmOp,
        op: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_then(label, op, |_, _, _| {}, window, cx);
    }

    /// `run_op`, then `done` when it worked.
    fn run_then(
        &mut self,
        label: ScmOp,
        op: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
        done: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(top) = self.state.top.clone() else {
            return;
        };
        self.busy = Some(label);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let t = top.clone();
            let result = cx.background_executor().spawn(async move { op(&t) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok(()) => done(this, window, cx),
                    // What git said, in a line, and a click for all of it.
                    Err(e) => crate::toast::push(
                        window,
                        crate::panels::git::failure_toast(&e, &label.failed()),
                        cx,
                    ),
                }
                this.git_moved(window, cx);
            });
        })
        .detach();
    }

    /// Git's state moved: the list, the status bar and badge, the Explorer and open diffs.
    pub fn git_moved(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.refresh(cx);
        if let Some(root) = self.root.clone() {
            self.workspace
                .update(cx, |ws, cx| ws.refresh_git_at(root, cx));
        }
        if let Some(wb) = self.workbench.upgrade() {
            wb.update(cx, |wb, cx| {
                wb.explorer.update(cx, |e, cx| e.refresh(cx));
                wb.reload_diffs(cx);
            });
        }
    }

    pub fn stage(&mut self, rels: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if rels.is_empty() {
            return;
        }
        self.run_op(
            ScmOp::Stage,
            move |top| {
                let mut args = vec!["add", "-A", "--"];
                args.extend(rels.iter().map(String::as_str));
                super::git::run(top, &args).map(|_| ())
            },
            window,
            cx,
        );
    }

    pub fn unstage(&mut self, rels: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if rels.is_empty() {
            return;
        }
        self.run_op(
            ScmOp::Unstage,
            move |top| {
                let moved = renamed_from(top, &rels);
                let paths: Vec<&str> = rels.iter().chain(&moved).map(String::as_str).collect();
                let mut args = vec!["restore", "--staged", "--"];
                args.extend(&paths);
                // Before the first commit there's no HEAD to restore from: take them out of the index.
                super::git::run(top, &args).or_else(|_| {
                    let mut args = vec!["rm", "--cached", "-r", "-q", "--"];
                    args.extend(&paths);
                    super::git::run(top, &args)
                })?;
                Ok(())
            },
            window,
            cx,
        );
    }

    /// Discard the Changes of `files`, after asking: tracked files go back to the index's
    /// version, new ones to the Trash.
    pub fn discard(&mut self, files: Vec<ScmFile>, window: &mut Window, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        let new = files.iter().filter(|f| f.status == 'U').count();
        let title = match files.as_slice() {
            [f] if f.status == 'U' => t!("scm-trash-title", file = name(&f.rel)),
            [f] => t!("scm-discard-title", file = name(&f.rel)),
            _ => t!("scm-discard-files-title", count = files.len()),
        };
        let detail = match (new, files.len()) {
            (0, _) => t!("scm-discard-note"),
            (n, total) if n == total => {
                t!("scm-discard-new-note")
            }
            _ => {
                t!("scm-discard-mixed-note")
            }
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &title,
            Some(&detail),
            &[
                PromptButton::new(t!("scm-discard")),
                PromptButton::cancel(t!("connections-cancel")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() != Some(0) {
                return;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.run_op(
                    ScmOp::Discard,
                    move |top| {
                        let (untracked, tracked): (Vec<ScmFile>, Vec<ScmFile>) =
                            files.into_iter().partition(|f| f.status == 'U');
                        if !tracked.is_empty() {
                            let mut args = vec!["restore", "--worktree", "--"];
                            args.extend(tracked.iter().map(|f| f.rel.as_str()));
                            super::git::run(top, &args)?;
                        }
                        for f in untracked {
                            crate::system::trash(&top.join(&f.rel))
                                .map_err(|e| format!("{}: {e:#}", f.rel))?;
                        }
                        Ok(())
                    },
                    window,
                    cx,
                );
            });
        })
        .detach();
    }

    /// Commit what's staged, or everything when nothing is.
    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let msg = self.message.read(cx).value().trim().to_string();
        if msg.is_empty() {
            self.workspace.update(cx, |_, cx| {
                cx.emit(crate::workspace::WorkspaceEvent::Toast {
                    message: t!("git-message-needed"),
                    undo: None,
                })
            });
            return;
        }
        if self.state.staged.is_empty() && self.state.changes.is_empty() {
            return;
        }
        let all = self.state.staged.is_empty();
        let sent = msg.clone();
        self.run_then(
            ScmOp::Commit,
            move |top| {
                if all {
                    super::git::run(top, &["add", "-A"])?;
                }
                super::git::run(top, &["commit", "-q", "-m", &msg]).map(|_| ())
            },
            // The box empties once the commit is in (unless something else was typed meanwhile).
            move |this, window, cx| {
                if this.message.read(cx).value().trim() == sent {
                    this.message.update(cx, |s, cx| s.set_value("", window, cx));
                }
            },
            window,
            cx,
        );
    }

    fn push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let upstream = self.state.upstream.is_some();
        self.run_op(
            ScmOp::Push,
            move |top| {
                super::git::run(
                    top,
                    if upstream {
                        &["push"]
                    } else {
                        &["push", "-u", "origin", "HEAD"]
                    },
                )
                .map(|_| ())
            },
            window,
            cx,
        );
    }

    /// Open `file`'s diff (from `list`) in an editor tab.
    pub fn open_changes(
        &mut self,
        file: &ScmFile,
        staged: bool,
        preview: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(top) = self.state.top.clone() else {
            return;
        };
        self.selected = Some((staged, file.rel.clone()));
        let source = DiffSource::Git {
            top,
            rel: file.rel.clone(),
            staged,
        };
        if let Some(wb) = self.workbench.upgrade() {
            window.defer(cx, move |window, cx| {
                wb.update(cx, |wb, cx| {
                    wb.open_diff_view(source, preview, window, cx);
                });
            });
        }
        cx.notify();
    }

    fn open_file(&self, rel: &str, cx: &mut Context<Self>) {
        let Some(top) = self.state.top.clone() else {
            return;
        };
        let path = top.join(rel);
        self.workspace
            .update(cx, |ws, cx| ws.open_editor(path, None, cx));
    }

    fn row(&self, file: &ScmFile, list: List, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let staged = list == List::Staged;
        let color = match file.status {
            'A' | 'U' => palette::emerald(cx),
            'D' | '!' => palette::red(cx),
            _ => palette::caution(cx),
        };
        let (dir, name) = match file.rel.rsplit_once('/') {
            Some((d, n)) => (d.to_string(), n.to_string()),
            None => (String::new(), file.rel.clone()),
        };
        let on = self.selected.as_ref() == Some(&(staged, file.rel.clone()));
        // Marked viewed in its diff (`diff_review`): the name dims, a tick says why.
        let viewed = self.state.top.as_deref().is_some_and(|top| {
            let name = if staged {
                format!("index:{}", file.rel)
            } else {
                file.rel.clone()
            };
            self.workspace
                .read(cx)
                .is_viewed(&crate::diff_review::folder_key(top), &name)
        });
        let key = format!("{}-{}", if staged { "staged" } else { "changes" }, file.rel);
        let group = SharedString::from(format!("scm-row-{key}"));
        let busy = self.busy.is_some();
        let action = |id: String, icon: Icon, tip: String| {
            crate::ui::icon_button(SharedString::from(id), icon, tip)
                .xsmall()
                .disabled(busy)
        };
        let (f1, f2, f3, f4) = (file.clone(), file.clone(), file.clone(), file.clone());
        let (rel, rel2) = (file.rel.clone(), file.rel.clone());
        let me = cx.weak_entity();
        let top = self.state.top.clone().unwrap_or_default();
        h_flex()
            .id(SharedString::from(format!("scm-file-{key}")))
            .test_support()
            .group(group.clone())
            .h(px(22.))
            .pl(px(16.))
            .pr(px(8.))
            .gap(px(6.))
            .text_size(px(text::BODY))
            .cursor_pointer()
            .when(on, |el| el.bg(theme.list_active))
            .when(!on, |el| el.hover(|s| s.bg(theme.list_hover)))
            .child(crate::file_icon::badge(&name, px(14.), cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_none()
                            .when(viewed, |el| el.text_color(muted))
                            .when(file.status == 'D', |el| el.line_through())
                            .child(name),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(muted)
                            .child(dir),
                    )
                    .when(viewed, |el| {
                        el.child(
                            Icon::new(crate::assets::Lucide::Check)
                                .flex_none()
                                .size(px(12.))
                                .text_color(palette::emerald(cx)),
                        )
                    }),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(2.))
                    .invisible()
                    .group_hover(group, |s| s.visible())
                    .child(
                        action(
                            format!("scm-open-{key}"),
                            Icon::new(IconName::File),
                            t!("open-file"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_file(&rel, cx);
                        })),
                    )
                    .when(!staged, |el| {
                        el.child(
                            action(
                                format!("scm-discard-{key}"),
                                Icon::new(crate::assets::Lucide::Undo2),
                                t!("scm-discard-changes"),
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.discard(vec![f1.clone()], window, cx);
                                },
                            )),
                        )
                    })
                    .child(if staged {
                        action(
                            format!("scm-unstage-{key}"),
                            Icon::new(IconName::Minus),
                            t!("scm-unstage-changes"),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.unstage(vec![rel2.clone()], window, cx);
                            },
                        ))
                    } else {
                        action(
                            format!("scm-stage-{key}"),
                            Icon::new(IconName::Plus),
                            t!("scm-stage-changes"),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.stage(vec![rel2.clone()], window, cx);
                            },
                        ))
                    }),
            )
            .child(
                div()
                    .w(px(12.))
                    .flex_none()
                    .text_size(px(text::META))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(file.status.to_string()),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                this.open_changes(&f2, staged, e.click_count() < 2, window, cx)
            }))
            .context_menu(move |menu, _, _| {
                let me1 = me.clone();
                let act = move |label: String,
                                f: Box<
                    dyn Fn(&mut ScmView, &mut Window, &mut Context<ScmView>),
                >| {
                    let me = me1.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let _ = me.update(cx, |this, cx| f(this, window, cx));
                    })
                };
                let for_good = f3.discards_for_good();
                let (open, changes, stage, discard) =
                    (f3.clone(), f3.clone(), f4.clone(), f4.clone());
                let path = top.join(&f3.rel);
                let (copy, reveal) = (path.display().to_string(), path.clone());
                let menu = menu
                    .min_w(px(200.))
                    .item(act(
                        t!("open-file"),
                        Box::new(move |this, _, cx| this.open_file(&open.rel, cx)),
                    ))
                    .item(act(
                        t!("scm-open-changes"),
                        Box::new(move |this, window, cx| {
                            this.open_changes(&changes, staged, false, window, cx)
                        }),
                    ))
                    .separator();
                let menu = if staged {
                    menu.item(act(
                        t!("scm-unstage-changes"),
                        Box::new(move |this, window, cx| {
                            this.unstage(vec![stage.rel.clone()], window, cx)
                        }),
                    ))
                } else {
                    menu.item(act(
                        t!("scm-stage-changes"),
                        Box::new(move |this, window, cx| {
                            this.stage(vec![stage.rel.clone()], window, cx)
                        }),
                    ))
                    .item(
                        act(
                            t!("scm-discard-changes"),
                            Box::new(move |this, window, cx| {
                                this.discard(vec![discard.clone()], window, cx)
                            }),
                        )
                        .when(for_good, |item| item.danger()),
                    )
                };
                menu.separator()
                    .item(
                        PopupMenuItem::new(t!("explorer-copy-path")).on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                        }),
                    )
                    .item(
                        PopupMenuItem::new(t!("platform-reveal-in-file-manager"))
                            .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                    )
            })
    }

    fn section(&self, list: List, cx: &mut Context<Self>) -> Option<AnyElement> {
        let files = match list {
            List::Staged => self.state.staged.clone(),
            List::Changes => self.state.changes.clone(),
        };
        if files.is_empty() && list == List::Staged {
            return None;
        }
        let theme = cx.theme().clone();
        let busy = self.busy.is_some();
        let title = match list {
            List::Staged => t!("scm-staged"),
            List::Changes => t!("hub-changes"),
        };
        let id = match list {
            List::Staged => "staged",
            List::Changes => "changes",
        };
        let rels: Vec<String> = files.iter().map(|f| f.rel.clone()).collect();
        let all = files.clone();
        let header = h_flex()
            .id(SharedString::from(format!("scm-section-{id}")))
            .test_support()
            .group(SharedString::from(format!("scm-section-{id}")))
            .h(px(24.))
            .px(px(8.))
            .gap(px(4.))
            .text_size(px(text::LABEL))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(Icon::new(IconName::ChevronDown).size(px(11.)))
            .child(div().flex_1().child(title.to_string()))
            .child(
                h_flex()
                    .gap(px(2.))
                    .invisible()
                    .group_hover(SharedString::from(format!("scm-section-{id}")), |s| {
                        s.visible()
                    })
                    .when(list == List::Changes && !files.is_empty(), |el| {
                        el.child(
                            crate::ui::icon_button(
                                "scm-discard-all",
                                crate::assets::Lucide::Undo2,
                                t!("scm-discard-all"),
                            )
                            .xsmall()
                            .disabled(busy)
                            .on_click(cx.listener(
                                move |this, _, window, cx| this.discard(all.clone(), window, cx),
                            )),
                        )
                        .child(
                            crate::ui::icon_button(
                                "scm-stage-all",
                                IconName::Plus,
                                t!("scm-stage-all"),
                            )
                            .xsmall()
                            .disabled(busy)
                            .on_click(cx.listener({
                                let rels = rels.clone();
                                move |this, _, window, cx| this.stage(rels.clone(), window, cx)
                            })),
                        )
                    })
                    .when(list == List::Staged, |el| {
                        el.child(
                            crate::ui::icon_button(
                                "scm-unstage-all",
                                IconName::Minus,
                                t!("scm-unstage-all"),
                            )
                            .xsmall()
                            .disabled(busy)
                            .on_click(cx.listener({
                                let rels = rels.clone();
                                move |this, _, window, cx| this.unstage(rels.clone(), window, cx)
                            })),
                        )
                    }),
            )
            .child(
                div()
                    .px(px(6.))
                    .rounded_control()
                    .bg(theme.foreground.opacity(0.1))
                    .text_size(px(text::META))
                    .child(files.len().to_string()),
            );
        let rows: Vec<AnyElement> = files
            .iter()
            .map(|f| self.row(f, list, cx).into_any_element())
            .collect();
        Some(v_flex().child(header).children(rows).into_any_element())
    }
}

fn name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

impl Render for ScmView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::keep_placeholder(
            &self.message,
            crate::keys::shared(&t!("scm-message")).to_string(),
            window,
            cx,
        );
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        if self.root.is_none() {
            return crate::panels::empty(t!("scm-no-folder"), cx).into_any_element();
        }
        if !self.state.repo {
            if self.loading {
                return div().size_full().into_any_element();
            }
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
                    Button::new("scm-init")
                        .small()
                        .outline()
                        .label(t!("scm-init"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            let Some(root) = this.root.clone() else {
                                return;
                            };
                            this.state.top = Some(root);
                            this.run_op(
                                ScmOp::Init,
                                |top| super::git::run(top, &["init", "-q"]).map(|_| ()),
                                window,
                                cx,
                            );
                        })),
                )
                .into_any_element();
        }
        let staged = !self.state.staged.is_empty();
        let nothing = !staged && self.state.changes.is_empty();
        let busy = self.busy;
        let (behind, ahead) = self.state.upstream.unwrap_or((0, 0));
        let branch = if self.state.branch.is_empty() {
            t!("ide-detached")
        } else {
            self.state.branch.clone()
        };
        let commit_label = if staged {
            "Commit".into()
        } else {
            t!("scm-commit-all")
        };
        let head = h_flex()
            .h(px(28.))
            .px(px(12.))
            .gap(px(6.))
            .text_size(px(text::LABEL))
            .text_color(muted)
            .child(Icon::new(crate::assets::Lucide::GitBranch).size(px(12.)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.foreground.opacity(0.85))
                    .child(branch),
            )
            .when(ahead + behind > 0, |el| {
                el.child(div().flex_none().child(format!("↓{behind} ↑{ahead}")))
            })
            .child(div().flex_1())
            .when(self.loading, |el| {
                el.child(Spinner::new().xsmall().color(muted))
            })
            .child(
                crate::ui::icon_button("scm-refresh", IconName::RefreshCw, t!("git-refresh"))
                    .xsmall()
                    .on_click(cx.listener(|this, _, window, cx| this.git_moved(window, cx))),
            );
        let commit = v_flex()
            .px(px(12.))
            .pb(px(8.))
            .gap(px(6.))
            .child(
                div()
                    .id("scm-message")
                    .test_support()
                    .child(Input::new(&self.message).small()),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(
                        Button::new("scm-commit")
                            .small()
                            .primary()
                            .flex_1()
                            .icon(IconName::Check)
                            .label(commit_label)
                            .loading(busy == Some(ScmOp::Commit))
                            .disabled(nothing || busy.is_some())
                            .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
                    )
                    .child(
                        Button::new("scm-push")
                            .small()
                            .outline()
                            .icon(IconName::ArrowUp)
                            .label(if ahead > 0 {
                                format!("Push {ahead}")
                            } else {
                                "Push".into()
                            })
                            .loading(busy == Some(ScmOp::Push))
                            .disabled(busy.is_some())
                            .on_click(cx.listener(|this, _, window, cx| this.push(window, cx))),
                    ),
            );
        let staged_section = self.section(List::Staged, cx);
        let changes_section = self.section(List::Changes, cx);
        v_flex()
            .id("scm")
            .test_support()
            .size_full()
            .child(head)
            .child(commit)
            .child(
                v_flex()
                    .id("scm-lists")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(8.))
                    .children(staged_section)
                    .children(changes_section)
                    .when(nothing && !self.loading, |el| {
                        el.child(
                            div()
                                .px(px(16.))
                                .py(px(6.))
                                .text_size(px(text::LABEL))
                                .text_color(muted)
                                .child(t!("git-clean")),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl ScmView {
    /// The two lists: "S M a.rs", "C U b.rs".
    pub fn describe(&self) -> Vec<String> {
        self.state
            .staged
            .iter()
            .map(|f| format!("S {} {}", f.status, f.rel))
            .chain(
                self.state
                    .changes
                    .iter()
                    .map(|f| format!("C {} {}", f.status, f.rel)),
            )
            .collect()
    }

    pub fn idle(&self) -> bool {
        !self.loading && self.busy.is_none()
    }

    pub fn set_message(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.message
            .update(cx, |s, cx| s.set_value(text.to_string(), window, cx));
    }

    pub fn file(&self, staged: bool, rel: &str) -> Option<ScmFile> {
        if staged {
            self.state.staged.iter()
        } else {
            self.state.changes.iter()
        }
        .find(|f| f.rel == rel)
        .cloned()
    }
}

#[cfg(test)]
mod status_tests {
    use super::{ScmFile, status_entries};

    /// Red in the menu is for what can't be had back: a new file goes to the Trash.
    #[test]
    fn only_a_file_git_knows_loses_its_changes_for_good() {
        for (status, for_good) in [('M', true), ('D', true), ('!', true), ('U', false)] {
            let file = ScmFile {
                rel: "a.rs".into(),
                status,
                added: 1,
                removed: 0,
            };
            assert_eq!(file.discards_for_good(), for_good, "{status}");
        }
    }

    #[test]
    fn a_rename_from_a_short_path_does_not_swallow_the_next_entry() {
        // `git mv a.c b.c` + an edit to zzzz.txt: the old path `a.c` is only 3 bytes.
        let got = status_entries(b"R  b.c\0a.c\0 M zzzz.txt\0");
        assert_eq!(
            got,
            vec![
                ('R', ' ', "b.c".to_string()),
                (' ', 'M', "zzzz.txt".to_string())
            ]
        );
        let got = status_entries(b"R  new name.rs\0old/long/path.rs\0?? x.txt\0A  y\0");
        assert_eq!(
            got.iter().map(|(_, _, p)| p.as_str()).collect::<Vec<_>>(),
            ["new name.rs", "x.txt", "y"]
        );
        assert!(status_entries(b"").is_empty());
    }

    #[test]
    fn a_renames_counts_and_old_path_are_read_from_git_output() {
        // A rename's numstat: the counts, then the old and the new path as entries of their own.
        let counts = super::numstat_counts("1\t2\t\0old name.rs\0new name.rs\0");
        assert_eq!(counts.get("new name.rs"), Some(&(1, 2)));
        assert!(!counts.contains_key("old name.rs"));
        let counts = super::numstat_counts("3\t0\tx.txt\0-\t-\timg.png\0");
        assert_eq!(counts.get("x.txt"), Some(&(3, 0)));
        assert_eq!(counts.get("img.png"), Some(&(0, 0)));
        // Only the renames under the rows being unstaged give their old paths back.
        let out = "R100\0a.rs\0b.rs\0M\0m.rs\0R090\0c.rs\0d.rs\0";
        assert_eq!(
            super::renamed_from_in(out, &["b.rs".to_string()]),
            vec!["a.rs".to_string()]
        );
        assert!(super::renamed_from_in(out, &["m.rs".to_string()]).is_empty());
    }
}
