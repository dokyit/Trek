//! Back where the user was after an update's restart (`come_back`): the page, how far each thread
//! is scrolled, the tool in the panel, threads in windows of their own. A relaunch here is a new
//! workspace and window over the same database, given the note the last run left.

mod common;

use common::{Trek, launch, mock, new_project, run, settings, store_items, transcript};
use gpui_kit::{AppContext as _, Entity, ListOffset, TestAppContext, px};
use trek_app::come_back::{self, note};
use trek_app::cover::{Covered, Making};
use trek_app::thread_view::ThreadView;
use trek_app::workspace::{PanelTool, Route, SettingsPage};
use trek_core::store::{Store, now_ms};
use trek_core::{Effort, HandHolding};

/// The version the restart is for. A launch here is given it as its own, as the note asks.
const NEXT: &str = "99.0.0";

struct Run {
    db: std::path::PathBuf,
    project: std::path::PathBuf,
}

impl Run {
    fn new() -> Self {
        Run {
            db: new_project("come-back").join("trek.sqlite"),
            project: new_project("project"),
        }
    }

    fn store(&self) -> Store {
        Store::open(&self.db).expect("store")
    }

    /// A thread with a long conversation in it.
    fn thread(&self, title: &str) -> String {
        let store = self.store();
        let mut t = store
            .create_thread(
                Some(&self.project),
                mock(),
                None,
                Effort::Medium,
                HandHolding::Auto,
            )
            .expect("thread");
        t.title = title.into();
        store.save_thread(&t).expect("save");
        store_items(&store, &t.id, transcript(30));
        t.id
    }

    /// Trek starts, as `come_back` finds things: the note is read first, then the window opens.
    fn launch(&self, cx: &mut TestAppContext) -> Trek {
        let mut s = settings();
        s.user_projects.push(self.project.display().to_string());
        let note = note::take(&note::path(), NEXT, now_ms());
        let (ws, root, window) = launch(cx, self.store(), s);
        let trek = Trek {
            ws,
            root,
            window,
            project: self.project.clone(),
        };
        if let Some(note) = note {
            trek.update(cx, |ws, cx| ws.come_back(note, cx));
        }
        let ws = trek.ws.clone();
        cx.update(|cx| come_back::finish(&ws, true, cx));
        cx.run_until_parked();
        trek.render(cx);
        trek.render(cx);
        trek
    }
}

fn leave(trek: &Trek, cx: &mut TestAppContext) {
    let ws = trek.ws.clone();
    cx.update(|cx| come_back::leave(&ws, NEXT.into(), cx));
}

fn go(trek: &Trek, cx: &mut TestAppContext, route: Route) {
    trek.update(cx, |ws, cx| ws.navigate(route, cx));
    trek.render(cx);
    trek.render(cx);
}

fn route(trek: &Trek, cx: &TestAppContext) -> Route {
    trek.read(cx, |ws, _| ws.route.clone())
}

/// As a wheel leaves it: partway into a row.
fn scroll(view: &Entity<ThreadView>, row: usize, into: f32, cx: &mut TestAppContext) {
    view.update(cx, |v, cx| {
        v.list(cx).scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: px(into),
        });
        cx.notify();
    });
}

fn top(view: &Entity<ThreadView>, cx: &TestAppContext) -> (usize, f32) {
    cx.read(|cx| {
        let top = view.read(cx).list(cx).logical_scroll_top();
        (top.item_ix, top.offset_in_item.as_f32())
    })
}

#[test]
fn the_thread_its_place_and_the_panel_come_back_once() {
    run(async |cx| {
        let run = Run::new();
        let id = run.thread("Ship the parser");
        let trek = run.launch(cx);
        go(&trek, cx, Route::Thread(id.clone()));
        let view = trek.thread_view(cx);
        scroll(&view, 21, 13., cx);
        let root = trek.root.clone();
        trek.window(cx, |window, cx| {
            root.update(cx, |r, cx| {
                r.right_panel
                    .update(cx, |p, cx| p.open_tool(PanelTool::Git, window, cx))
            })
        });
        trek.render(cx);
        let was = top(&view, cx);
        assert_eq!(was, (21, 13.), "scrolled up, partway into a row");
        leave(&trek, cx);

        // What's kept is ids and positions.
        let said = std::fs::read_to_string(note::path()).expect("the note");
        assert!(trek_private::is_private(&note::path()).unwrap());
        for item in transcript(30) {
            let text = match item {
                trek_core::store::Item::User { text, .. }
                | trek_core::store::Item::Assistant { text } => text,
                trek_core::store::Item::Tool { title, detail, .. } => format!("{title} {detail}"),
                _ => continue,
            };
            for words in text.lines().filter(|l| l.len() > 12) {
                assert!(!said.contains(words), "{words:?} is in the note");
            }
        }
        assert!(!said.contains("Ship the parser"), "no titles either");

        let after = run.launch(cx);
        assert_eq!(route(&after, cx), Route::Thread(id));
        assert_eq!(top(&after.thread_view(cx), cx), was);
        let panel = cx.read(|cx| after.root.read(cx).right_panel.read(cx).in_front());
        assert_eq!(panel, Some((PanelTool::Git, false)));
        assert!(!note::path().exists());

        // The next start is a normal one.
        let again = run.launch(cx);
        assert_eq!(route(&again, cx), Route::Draft { project: None });
        let panel = cx.read(|cx| again.root.read(cx).right_panel.read(cx).in_front());
        assert_eq!(panel, None);
    });
}

/// At the end of a thread, it's at its end again, and goes on following what's written there.
#[test]
fn a_thread_read_to_its_end_opens_at_its_end() {
    run(async |cx| {
        let run = Run::new();
        let id = run.thread("Long one");
        let trek = run.launch(cx);
        go(&trek, cx, Route::Thread(id.clone()));
        leave(&trek, cx);
        let after = run.launch(cx);
        assert_eq!(route(&after, cx), Route::Thread(id));
        let view = after.thread_view(cx);
        assert!(cx.read(|cx| view.read(cx).list(cx).is_following_tail()));
    });
}

#[test]
fn a_thread_in_its_own_window_gets_it_back_with_its_own_place() {
    run(async |cx| {
        let run = Run::new();
        let (main, own) = (run.thread("Main"), run.thread("Own"));
        let trek = run.launch(cx);
        go(&trek, cx, Route::Thread(main.clone()));
        scroll(&trek.thread_view(cx), 9, 4., cx);
        // The same thread in both: each has its own place in it.
        for (id, row) in [(&own, 15), (&main, 30)] {
            let window = trek.open_thread_window(cx, id);
            trek.render_in(cx, window);
            scroll(&own_view(window, cx), row, 2., cx);
            trek.render_in(cx, window);
        }
        leave(&trek, cx);

        let after = run.launch(cx);
        assert_eq!(route(&after, cx), Route::Thread(main.clone()));
        assert_eq!(top(&after.thread_view(cx), cx), (9, 4.));
        for (id, row) in [(&own, 15), (&main, 30)] {
            let window = after
                .read(cx, |ws, _| ws.thread_windows.get(id).copied())
                .expect("its window is back");
            after.render_in(cx, window);
            after.render_in(cx, window);
            assert_eq!(top(&own_view(window, cx), cx), (row, 2.));
        }
    });
}

fn own_view(window: gpui_kit::AnyWindowHandle, cx: &mut TestAppContext) -> Entity<ThreadView> {
    cx.update_window(window, |root, _, cx| {
        root.downcast::<gpui_kit::component::Root>()
            .unwrap()
            .read(cx)
            .view()
            .clone()
            .downcast::<trek_app::thread_window::ThreadWindow>()
            .unwrap()
            .read(cx)
            .thread_view()
            .clone()
    })
    .expect("window")
}

/// Deleted or archived since (from a phone, by another Trek): Trek opens as it always does.
#[test]
fn a_thread_thats_gone_leaves_trek_on_its_usual_page() {
    run(async |cx| {
        let run = Run::new();
        let (deleted, archived) = (run.thread("Deleted"), run.thread("Archived"));
        for id in [deleted.clone(), archived.clone()] {
            let trek = run.launch(cx);
            go(&trek, cx, Route::Thread(id.clone()));
            let window = trek.open_thread_window(cx, &id);
            trek.render_in(cx, window);
            leave(&trek, cx);
            if id == deleted {
                run.store().delete_thread(&id).expect("delete");
            } else {
                let mut t = run.store().thread(&id).unwrap().unwrap();
                t.archived_at = Some(now_ms());
                run.store().save_thread(&t).expect("archive");
            }
            let after = run.launch(cx);
            assert_eq!(route(&after, cx), Route::Draft { project: None });
            let windows = after.read(cx, |ws, _| ws.thread_windows.len());
            assert_eq!(windows, 0);
        }
    });
}

#[test]
fn every_other_page_comes_back_too() {
    run(async |cx| {
        let run = Run::new();
        let project = run.store().ensure_project(&run.project).unwrap().path;
        std::fs::write(project.join("notes.txt"), "hello").unwrap();
        for page in [
            Route::Settings(SettingsPage::Appearance),
            Route::Basecamp,
            Route::Notes,
            Route::Designs,
            Route::Study,
            Route::Bots,
            Route::Draft {
                project: Some(project.clone()),
            },
            Route::Editor {
                path: project.join("notes.txt"),
            },
        ] {
            let trek = run.launch(cx);
            go(&trek, cx, page.clone());
            leave(&trek, cx);
            let after = run.launch(cx);
            assert_eq!(route(&after, cx), page);
        }
        // Each settings page is found by the name it's noted by.
        for (ix, page) in SettingsPage::ALL.into_iter().enumerate() {
            let at = (SettingsPage::ALL.iter()).position(|p| p.label() == page.label());
            assert_eq!(at, Some(ix), "{page:?}");
        }
    });
}

/// The painting begun as the process starts is the one the window gets, and the note it was begun
/// from is still there for the launch itself. With no note nothing is begun.
#[test]
fn an_updates_painting_is_begun_before_the_app_is() {
    run(async |cx| {
        let trek = Run::new().launch(cx);
        assert!(come_back::look_ahead().is_none(), "a normal start");
        let ws = trek.ws.clone();
        let mut left = cx.update(|cx| come_back::here(&ws, trek_core::VERSION.into(), cx));
        left.from = "0.0.1".into();
        let was = Covered {
            dark: true,
            width: 800.,
            height: 600.,
            scale: 1.,
        };
        left.cover = Some(was.clone());
        note::write(&note::path(), &left).expect("note");
        let at_launch = |was: &Covered| {
            Making::at_launch(Some(was), trek_core::VERSION, &settings())
                .expect("a painting for this launch")
        };

        let begun = come_back::look_ahead().expect("a painting");
        assert!(note::path().exists(), "the launch reads the note itself");
        assert!(at_launch(&was).is(&begun), "not made twice");
        assert!(!at_launch(&was).is(&begun), "one launch, one painting");
        let begun = come_back::look_ahead().expect("a painting");
        let other = Covered {
            width: 840.,
            ..was.clone()
        };
        assert!(!at_launch(&other).is(&begun), "another window's");
        assert!(note::take(&note::path(), trek_core::VERSION, now_ms()).is_some());
        assert!(come_back::look_ahead().is_none(), "the note is gone");
    });
}
