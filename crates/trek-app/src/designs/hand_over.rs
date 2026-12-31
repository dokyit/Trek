//! The picked designs handed to an agent that builds them for real, in a thread of the person's
//! own (`trek_core::designs::hand`).
//!
//! From there on it's a thread like any other: its project, its worktree, its agent and what it
//! may do are what the person picked. Nothing on the board changes.

use super::{Asking, DesignsView, MenuOf, said_by};
use crate::attachments;
use crate::workspace::{Prefs, Route, Scope};
use gpui_kit::*;
use std::path::PathBuf;
use trek_core::HandHolding;
use trek_core::designs::{Frame, hand, walk};
use trek_i18n::{Said, t};

/// Where what's picked is to be built.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Building {
    pub project: Option<PathBuf>,
    pub worktree: bool,
    /// What its agent may do unasked. None: what a new thread may, as that's set just then.
    pub level: Option<HandHolding>,
}

impl DesignsView {
    /// B: ask where the picked screens are to be built, in the place of the message box.
    pub(super) fn ask_build(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.choosing.is_some() {
            return self.tell(t!("designs-keep-one-first"), cx);
        }
        if self.picked.is_empty() {
            return self.say(t!("designs-pick-to-build"), cx);
        }
        let ws = self.workspace.read(cx);
        if ws.projects.is_empty() {
            return self.tell(t!("designs-add-project-first"), cx);
        }
        // The one that was last built in, or worked in.
        let last = self
            .built_in
            .clone()
            .filter(|b| ws.projects.iter().any(|p| p.path == *b));
        let project = last.or_else(|| ws.projects.first().map(|p| p.path.clone()));
        let repo = |dir: &PathBuf| ws.projects.iter().any(|p| p.path == *dir && p.is_repo);
        self.building = Some(Building {
            worktree: project.as_ref().is_some_and(repo),
            project,
            level: None,
        });
        self.asking = None::<Asking>;
        self.menu = None;
        self.focus.focus(window, cx);
        self.say(t!("designs-where-to-build"), cx);
    }

    /// The projects there are to build in.
    pub(super) fn build_places(&self, cx: &App) -> Vec<(PathBuf, String, bool)> {
        (self.workspace.read(cx).projects.iter())
            .map(|p| (p.path.clone(), p.name.clone(), p.is_repo))
            .collect()
    }

    pub(super) fn build_in(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let repo = self
            .build_places(cx)
            .into_iter()
            .any(|(p, _, repo)| p == dir && repo);
        if let Some(b) = &mut self.building {
            b.worktree = repo && (b.worktree || b.project.as_ref() != Some(&dir));
            b.project = Some(dir);
        }
        cx.notify();
    }

    /// What the agent that builds it may do unasked. A board's own agents have a level of theirs
    /// (`DesignsView::start`), which was picked for drawing or by nobody: it says nothing here.
    pub(super) fn build_level(&self, cx: &App) -> HandHolding {
        let ws = self.workspace.read(cx);
        let picked = self.building.as_ref().and_then(|b| b.level);
        match picked.unwrap_or(ws.draft_prefs.hand_holding) {
            // Locked meanwhile, or never unlocked.
            HandHolding::FullAccess if ws.full_access_in(&Scope::Design) != Ok(true) => {
                HandHolding::Auto
            }
            level => level,
        }
    }

    pub(super) fn build_at(&mut self, level: HandHolding, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        if level == HandHolding::FullAccess && ws.full_access_in(&Scope::Design) != Ok(true) {
            let route = Route::Settings(crate::workspace::SettingsPage::Permissions);
            return (self.workspace).update(cx, |ws, cx| ws.navigate(route, cx));
        }
        if let Some(b) = &mut self.building {
            b.level = Some(level);
        }
        cx.notify();
    }

    pub(super) fn leave_build(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.building = None;
        self.menu = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn go_build(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let level = self.build_level(cx);
        let Some(Building {
            project: Some(project),
            worktree,
            ..
        }) = self.building.take()
        else {
            return self.toggle_menu(MenuOf::Project, cx);
        };
        self.built_in = Some(project.clone());
        let mut prefs = self.workspace.read(cx).prefs_in(&Scope::Design);
        (prefs.worktree, prefs.hand_holding) = (worktree, level);
        self.build(project, prefs, String::new(), cx);
        cx.notify();
    }

    /// A key while it asks. The arrows still walk the board, and what's picked is what's built.
    pub(super) fn build_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &ev.keystroke;
        if k.modifiers.modified() {
            return false;
        }
        match k.key.as_str() {
            "enter" if !ev.is_held => self.go_build(window, cx),
            "escape" | "b" => self.leave_build(window, cx),
            _ => {}
        }
        true
    }

    /// Have the picked screens built in `project`, as `prefs` say; `more` is what the person adds.
    pub fn build(&mut self, project: PathBuf, prefs: Prefs, more: String, cx: &mut Context<Self>) {
        if self.choosing.is_some() {
            return self.say(t!("designs-keep-one-first"), cx);
        }
        let Some(kept) = self.kept.clone() else {
            return;
        };
        // As the board reads, whatever they were picked in.
        let frames: Vec<Frame> = (walk::reading(&kept.board.frames).iter())
            .filter(|id| self.picked.contains(id))
            .filter_map(|id| kept.board.frame(id).cloned())
            .collect();
        if frames.is_empty() {
            return self.say(t!("designs-pick-to-build"), cx);
        }
        let style = self.style.learned.clone();
        let workspace = self.workspace.clone();
        let dir = kept.dir.clone();
        let ids: Vec<String> = frames.iter().map(|f| f.id.clone()).collect();
        let what = match frames.as_slice() {
            [one] => one.name.clone(),
            all => t!("designs-count-screens", count = all.len()),
        };
        let place = (project.file_name()).map_or_else(
            || t!("designs-its-project"),
            |n| n.to_string_lossy().into_owned(),
        );
        let laid = cx.background_spawn(async move { hand::ready(&kept, &frames, style.as_ref()) });
        cx.spawn(async move |this, cx| {
            let sent = async {
                let mut handed = laid.await.map_err(|e| said_by(&e))?;
                let title = handed.title().shown().into_owned();
                let made = workspace.update(cx, |ws, cx| {
                    let named = title.clone();
                    ws.make_thread(Some(project), prefs, &title, false, |t| t.title = named, cx)
                });
                let id = match made {
                    Ok(id) => id,
                    Err(why) => {
                        cx.background_spawn(async move { handed.drop_it() }).await;
                        return Err(why.said());
                    }
                };
                let given = cx.background_spawn({
                    let id = id.clone();
                    async move {
                        handed.given_to(&id)?;
                        // A long page's picture is larger than an agent takes.
                        let pictures = (handed.pictures().iter())
                            .map(|p| attachments::fit_file(p, &handed.fitted()))
                            .collect::<anyhow::Result<Vec<_>>>()?;
                        anyhow::Ok((handed.words(&more), pictures))
                    }
                });
                let (words, pictures) = given.await.map_err(|e| said_by(&e))?;
                workspace.update(cx, |ws, cx| {
                    ws.send_to(&id, words, pictures, cx);
                    ws.navigate(Route::Thread(id.clone()), cx);
                });
                Ok::<_, Said>(id)
            };
            let sent = sent.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(why) = &sent {
                    this.tell(t!("designs-not-handed", why = why.shown()), cx)
                }
                this.note_built(&dir, ids, what, &place, sent, cx);
            });
        })
        .detach();
    }
}
