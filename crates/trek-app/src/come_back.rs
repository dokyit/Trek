//! Back where the user was after an update. As Trek quits for one, [`leave`] notes the page, how
//! far each thread is scrolled, the tool in the panel and the threads in windows of their own
//! (`note`); the new version reads it (`Workspace::new`), goes there, and puts the rest back once
//! its window is up ([`finish`]). Every other launch opens as it always has.

pub mod note;

use crate::cover::Covered;
use crate::panels::RightPanel;
use crate::root::TrekWindow;
use crate::thread_window::ThreadWindow;
use crate::workspace::{Mode, PanelTool, Route, Scope, SettingsPage, Workspace};
use gpui_kit::{AnyWindowHandle, App, Context, Entity, Window};
use note::{Page, Panel, Place, ReturnNote};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Duration;
use trek_core::store::now_ms;
use trek_window_place::Placement;

/// A thread on another machine is known once that machine answers: how long it's waited for.
const MACHINE_WAIT: Duration = Duration::from_secs(20);
const MACHINE_LOOK: Duration = Duration::from_millis(400);

/// What's left to put back, as each view comes up.
#[derive(Default)]
pub struct CameBack {
    /// Places in transcripts nobody has gone to yet, and whether it's the thread's own window's.
    pub places: RefCell<Vec<(bool, Place)>>,
    /// The update's painting, for the main window to take off itself as it opens (`cover`).
    pub painting: Option<crate::cover::Making>,
    /// For when there's a window (`finish`).
    rest: Option<Rest>,
}

#[derive(Default)]
struct Rest {
    editor: Option<PathBuf>,
    /// Pages a window or the plugins have to be up for.
    later: Option<Page>,
    panel: Option<Panel>,
    windows: Vec<note::Window>,
}

impl CameBack {
    /// The place `scope`'s view had in `thread`, once.
    pub fn place_for(&self, thread: Option<&str>, scope: &Scope) -> Option<Place> {
        let own = matches!(scope, Scope::Thread(_));
        if !own && !scope.in_main_window() {
            return None;
        }
        let mut places = self.places.borrow_mut();
        let at = places
            .iter()
            .position(|(o, p)| *o == own && Some(p.thread.as_str()) == thread)?;
        Some(places.remove(at).1)
    }
}

/// The note for this launch, deleted as it's read. Not while another Trek has the data folder (it
/// may be the one that's about to restart), nor in a build that doesn't update itself and shares
/// the folder with one that does.
pub fn note_for_this_launch(alone: bool) -> Option<ReturnNote> {
    let ours = trek_core::update::blocker().is_none() || trek_core::paths::isolated();
    (alone && ours)
        .then(|| note::take(&note::path(), trek_core::VERSION, now_ms()))
        .flatten()
}

/// The first thing a launch does, a second before its window: with a note for it there, the
/// update's painting is begun (`cover::Making::ahead`), on a thread of its own. The note stays for
/// [`note_for_this_launch`], which decides; without one this is a look for a file.
pub fn look_ahead() -> Option<crate::cover::Making> {
    // A capture run isn't isolated yet, and has no business in the user's folder (`main`).
    let set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let capture = set("TREK_SHOT_DIR");
    if capture && !trek_core::paths::isolated() && !set("TREK_DATA_DIR") {
        return None;
    }
    let was = note::peek(&note::path(), trek_core::VERSION, now_ms())?.cover?;
    let settings = trek_core::paths::settings_file();
    let ours =
        move || capture || trek_core::paths::isolated() || trek_core::update::blocker().is_none();
    Some(crate::cover::Making::ahead(was, settings, ours))
}

/// Trek is about to restart as `version`: keep where the user is for it. Not being able to is no
/// reason to hold the update.
pub fn leave(ws: &Entity<Workspace>, version: String, cx: &mut App) {
    let note = here(ws, version, cx);
    if let Err(e) = note::write(&note::path(), &note) {
        tracing::warn!("return note: {e}");
    }
}

/// Where the user is now.
pub fn here(ws: &Entity<Workspace>, version: String, cx: &mut App) -> ReturnNote {
    let (main, windows) = {
        let ws = ws.read(cx);
        (ws.main_window, ws.thread_windows.clone())
    };
    let (mut places, mut panel, mut cover) = (vec![], None, None);
    let moves = ws.read(cx).motion(cx);
    if let Some(main) = main {
        in_window(main, cx, |trek: &TrekWindow, window, cx| {
            cover = moves.then(|| Covered::of(window, cx));
            let beside = trek.beside.as_ref().map(|b| &b.thread_view);
            places.extend(
                std::iter::once(&trek.thread_view)
                    .chain(beside)
                    .filter_map(|v| v.read(cx).place(cx)),
            );
            panel = trek
                .right_panel
                .read(cx)
                .in_front()
                .map(|(tool, full)| Panel {
                    tool: tool.label().to_string(),
                    full,
                });
        });
    }
    let active = cx.active_window();
    let mut windows: Vec<note::Window> = windows
        .into_iter()
        .map(|(thread, handle)| {
            let (mut at, mut place) = (None, None);
            in_window(handle, cx, |w: &ThreadWindow, window, cx| {
                at = Placement::of(window, cx);
                place = w.thread_view().read(cx).place(cx);
            });
            note::Window {
                thread,
                at,
                place,
                front: active == Some(handle),
            }
        })
        .collect();
    // The one in front last: each opens over the one before.
    windows.sort_by(|a, b| (a.front, &a.thread).cmp(&(b.front, &b.thread)));
    let ws = ws.read(cx);
    ReturnNote {
        format: note::FORMAT,
        version,
        from: trek_core::VERSION.to_string(),
        at: now_ms(),
        page: page_of(&ws.route),
        editor: ws.ide_root.clone().filter(|_| ws.ide()),
        places,
        panel,
        windows,
        cover,
    }
}

fn in_window<V: 'static>(handle: AnyWindowHandle, cx: &mut App, f: impl FnOnce(&V, &Window, &App)) {
    let _ = handle.update(cx, |root, window, cx| {
        let view = root
            .downcast::<gpui_kit::component::Root>()
            .ok()
            .and_then(|r| r.read(cx).view().clone().downcast::<V>().ok());
        if let Some(view) = view {
            f(view.read(cx), window, cx);
        }
    });
}

fn page_of(route: &Route) -> Page {
    match route {
        Route::Draft { project } => Page::Draft {
            project: project.clone(),
        },
        // Setting Trek up starts again by itself while it isn't done.
        Route::Onboarding => Page::Draft { project: None },
        Route::Thread(id) => Page::Thread { id: id.clone() },
        Route::Settings(page) => Page::Settings {
            page: page.label().to_string(),
        },
        Route::Basecamp => Page::Basecamp,
        Route::Notes => Page::Notes,
        Route::Designs => Page::Designs,
        Route::Study | Route::StudyPage(_) => Page::Study,
        Route::Bots => Page::Bots,
        Route::Editor { path } => Page::File { path: path.clone() },
        Route::Page { plugin, page } => Page::Plugin {
            plugin: plugin.clone(),
            page: page.clone(),
        },
    }
}

impl Workspace {
    /// Go where `note` says, as far as it's still there. What needs a window waits for one
    /// (`finish`). A page that's gone leaves Trek on the one it opens on anyway.
    pub fn come_back(&mut self, note: ReturnNote, cx: &mut Context<Self>) {
        if self.route == Route::Onboarding {
            return;
        }
        tracing::info!("back where an update from {} restarted Trek", note.from);
        let mut rest = Rest {
            editor: note.editor,
            panel: note.panel,
            windows: note.windows,
            ..Default::default()
        };
        let places = self.came_back.places.get_mut();
        places.extend(note.places.into_iter().map(|p| (false, p)));
        places.extend((rest.windows.iter_mut()).filter_map(|w| Some((true, w.place.take()?))));
        let route = match note.page {
            Page::Draft { project: None } => Some(Route::Draft { project: None }),
            Page::Draft {
                project: Some(path),
            } => (self.projects.iter().any(|p| p.path == path)).then_some(Route::Draft {
                project: Some(path),
            }),
            Page::Thread { id } if crate::machines::is_remote(&id) => {
                self.come_back_to_machine(id, cx);
                None
            }
            Page::Thread { id } => (self.thread(&id))
                .is_some_and(|t| t.archived_at.is_none())
                .then_some(Route::Thread(id)),
            Page::Settings { page } => (SettingsPage::ALL.into_iter())
                .find(|p| p.label() == page)
                .map(Route::Settings),
            Page::Basecamp => Some(Route::Basecamp),
            Page::Notes => Some(Route::Notes),
            Page::Designs => Some(Route::Designs),
            Page::Study => Some(Route::Study),
            Page::Bots => Some(Route::Bots),
            page @ (Page::File { .. } | Page::Plugin { .. }) => {
                rest.later = Some(page);
                None
            }
        };
        match route {
            Some(route) => self.navigate(route, cx),
            // Nothing to go beside.
            None if rest.later.is_none() => rest.panel = None,
            None => {}
        }
        self.came_back.rest = Some(rest);
    }

    /// The thread is another machine's: gone to once that machine says it has it, unless the user
    /// has started on something else by then.
    fn come_back_to_machine(&mut self, id: String, cx: &mut Context<Self>) {
        let started = self.route.clone();
        cx.spawn(async move |this, cx| {
            for _ in 0..MACHINE_WAIT.as_millis() / MACHINE_LOOK.as_millis() {
                cx.background_executor().timer(MACHINE_LOOK).await;
                let over = this.update(cx, |this, cx| {
                    if this.route != started || this.has_typed() {
                        return true;
                    }
                    let there = this.thread(&id).is_some_and(|t| t.archived_at.is_none());
                    if there {
                        this.navigate(Route::Thread(id.clone()), cx);
                    }
                    there
                });
                if over.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }
}

/// Once the main window is up: the editor, a file or a plugin's page, the tool that was in the
/// panel, and the threads that had windows of their own. `focus`: Trek is the app in front.
pub fn finish(ws: &Entity<Workspace>, focus: bool, cx: &mut App) {
    let Some(rest) = ws.update(cx, |ws, _| ws.came_back.rest.take()) else {
        return;
    };
    let main = ws.read(cx).main_window;
    if let Some(Page::Plugin { plugin, page }) = &rest.later {
        crate::plugins::open_page(plugin, page, ws, cx);
    }
    if let Some(main) = main {
        let _ = main.update(cx, |root, window, cx| {
            let trek = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .and_then(|r| r.read(cx).view().clone().downcast::<TrekWindow>().ok());
            let Some(trek) = trek else { return };
            if let Some(Page::File { path }) = rest.later
                && path.is_file()
            {
                trek.update(cx, |t, cx| t.open_editor(path, None, window, cx));
            }
            if let Some(folder) = rest.editor {
                ws.update(cx, |ws, cx| {
                    ws.set_mode(Mode::Editor, cx);
                    ws.set_ide_root(folder, cx);
                });
            }
            let panel = trek.read(cx).right_panel.clone();
            if let Some(was) = rest.panel {
                panel.update(cx, |p, cx| put_back(p, &was, window, cx));
            }
        });
    }
    let front = rest.windows.iter().any(|w| w.front);
    let any = !rest.windows.is_empty();
    for w in &rest.windows {
        crate::thread_window::open_at(ws.clone(), &w.thread, focus, w.at.as_ref(), cx);
    }
    // They open in front of it; it goes back in front unless one of them was.
    if any
        && focus
        && !front
        && let Some(main) = main
    {
        let _ = main.update(cx, |_, window, cx| {
            crate::system::activate_window(window, cx)
        });
    }
}

fn put_back(
    panel: &mut RightPanel,
    was: &Panel,
    window: &mut Window,
    cx: &mut Context<RightPanel>,
) {
    let tool = PanelTool::offered()
        .into_iter()
        .find(|t| t.label() == was.tool);
    if let Some(tool) = tool {
        panel.open_tool(tool, window, cx);
        panel.full = was.full;
    }
}

/// The transcripts' places, for tests.
#[cfg(any(test, feature = "test-support"))]
pub fn place(view: &Entity<crate::thread_view::ThreadView>, cx: &App) -> Option<Place> {
    view.read(cx).place(cx)
}
