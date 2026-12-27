//! Study: learning anything with an agent as a one-to-one tutor. The page is one bounded column:
//!
//! - the title, who's studying (each learner has a study folder of their own) and the folder;
//! - the composer, the page's hero (the main window's: notes, PDFs, photos, folders, links, `@`
//!   files and the mic all reach the tutor; sending on this route calls
//!   `Workspace::start_study_with`), with the eight kinds of session in its header row and the
//!   chosen kind's options under them;
//! - what can come with the session: Files or folders, A note, Talk, then the study folder's
//!   sources as file cards to tick;
//! - Today: recall cards due for review, and the latest session to carry on with;
//! - the learner's things, a tab each: concept maps (each a small picture of its ideas, coloured
//!   by how well they're held), sessions, the notebook, books, the study plan and progress.
//!
//! Review, a map and a book open as pages of their own (`Route::StudyPage`), drawn here too.
//!
//! The folder is read off the main thread when the screen opens and whenever threads change while
//! it's open (a session's turn may have added to a map); frames only draw what was read.
//!
//! Motion is kept to state the learner caused: a tick fades in on a file or map chosen for the
//! session. Nothing moves on hover or when the page opens, and nothing when the system asks for
//! less motion.

mod book;
mod constellation;
mod map_view;
mod review;

use crate::composer::Composer;
use crate::fluent::{self, ControlExt as _};
use crate::scale::{radius, text};
use crate::ui;
use crate::ui::Tip as _;
use crate::workspace::{Route, StudyPage, Workspace};
use chrono::Datelike as _;
use constellation::Mark;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use trek_core::store::now_ms;
use trek_core::study::books::Book;
use trek_core::study::graph::Map;
use trek_core::study::learners::{self, Learner};
use trek_core::study::notebook::{Entry, EntryKind};
use trek_core::study::progress::{Day, Strength};
use trek_core::study::review::{Counts, Memory};
use trek_core::study::tasks::{self, Column, DayPlan};
use trek_core::study::{self, Intro, Kind, Session, Source, Topic};
use trek_i18n::t;

use crate::assets::Lucide as L;

/// The column's width: the composer and everything under it (plus the composer's own 24 px
/// padding each side).
const COLUMN: f32 = 760.;
/// File cards shown before "N more".
const FILE_CARDS: usize = 6;
/// Notes offered in the Note menu, the most recently changed first: the menu scrolls.
const NOTE_ROWS: usize = 200;
/// Characters of a file's name a card shows; longer names lose their middle, so the end (often
/// the part that tells files apart: a date, a number, the extension) shows.
const NAME_CHARS: usize = 34;
/// A chosen file's tick fades in: feedback, so short.
const TICK: Duration = Duration::from_millis(140);
/// Days of activity Progress shows: twelve weeks.
const ACTIVITY_DAYS: usize = 84;
/// Days ahead the plan's calendar shows.
const CALENDAR_DAYS: usize = 14;
/// The small picture on a map's card.
const THUMB: f32 = 56.;

/// A Trek note the learner can give a session: its file and its title.
#[derive(Debug, Clone, PartialEq)]
struct NoteRef {
    path: PathBuf,
    title: String,
}

/// The learner's things, a tab each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Maps,
    Sessions,
    Notebook,
    Books,
    Plan,
    Progress,
}

impl Tab {
    const ALL: [Tab; 6] = [
        Tab::Maps,
        Tab::Sessions,
        Tab::Notebook,
        Tab::Books,
        Tab::Plan,
        Tab::Progress,
    ];

    fn label(self) -> String {
        match self {
            Tab::Maps => t!("study-tab-maps"),
            Tab::Sessions => t!("study-tab-sessions"),
            Tab::Notebook => t!("study-tab-notebook"),
            Tab::Books => t!("study-tab-books"),
            Tab::Plan => t!("study-tab-plan"),
            Tab::Progress => t!("study-tab-progress"),
        }
    }
}

/// Everything the page shows from the study folder, read in one go off the main thread.
#[derive(Default, PartialEq)]
struct Folder {
    learners: Vec<Learner>,
    active: Option<Learner>,
    topics: Vec<Topic>,
    maps: Vec<Map>,
    memory: BTreeMap<String, Memory>,
    counts: Counts,
    next_review: Option<i64>,
    sessions: Vec<Session>,
    sources: Vec<Source>,
    notes: Vec<NoteRef>,
    entries: Vec<Entry>,
    books: Vec<Book>,
    tasks: Vec<tasks::Task>,
    calendar: Vec<DayPlan>,
    activity: Vec<Day>,
    strengths: BTreeMap<String, Strength>,
}

/// The page past the starter that's open: Review, a map or a book.
enum Sub {
    Review(Entity<review::ReviewPage>),
    Map(Entity<map_view::MapPage>),
    Book(Entity<book::BookPage>),
}

pub struct StudyView {
    workspace: Entity<Workspace>,
    composer: Entity<Composer>,
    focus: FocusHandle,
    f: Folder,
    tab: Tab,
    /// The notebook's kind filter.
    notebook_kind: Option<EntryKind>,
    sub: Option<Sub>,
    /// The name of a learner being added, while it's typed.
    new_learner: Option<Entity<InputState>>,
    new_task: Entity<InputState>,
    /// Every file card shows, not just the first `FILE_CARDS`.
    files_open: bool,
    /// The folder has been read at least once.
    loaded: bool,
    /// On screen (the main window's route is Study or one of its pages).
    open: bool,
    /// `Workspace::threads_gen` when the folder was last read.
    read_at: Option<u64>,
    /// The composer notified since it was last laid out (see `Composer::element`).
    composer_changed: bool,
    _read: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

/// A session whose thread is still there, as the page shows it.
struct Shown {
    thread: String,
    kind: Kind,
    /// The thread's title without its kind ("Learn · Transformers" → "Transformers").
    title: String,
    updated_at: i64,
    /// The map it built, when one matches its topic.
    map: Option<usize>,
}

impl StudyView {
    pub fn new(
        workspace: Entity<Workspace>,
        composer: Entity<Composer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let new_task = cx.new(|cx| InputState::new(window, cx));
        let _subscriptions = vec![
            cx.observe(&workspace, |this, _, cx| this.sync(cx)),
            cx.observe(&composer, |this, _, cx| {
                this.composer_changed = true;
                cx.notify();
            }),
            cx.subscribe_in(&new_task, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.add_task(window, cx);
                }
            }),
        ];
        let mut this = Self {
            workspace,
            composer,
            focus: cx.focus_handle(),
            f: Folder::default(),
            tab: Tab::default(),
            notebook_kind: None,
            sub: None,
            new_learner: None,
            new_task,
            files_open: false,
            loaded: false,
            open: false,
            read_at: None,
            composer_changed: true,
            _read: None,
            _subscriptions,
        };
        this.sync(cx);
        this
    }

    /// What takes the keys on a Study page: the open page's own handle.
    pub fn page_focus(&self, cx: &App) -> FocusHandle {
        match &self.sub {
            Some(Sub::Review(p)) => p.read(cx).focus_handle().clone(),
            Some(Sub::Map(p)) => p.read(cx).focus_handle().clone(),
            Some(Sub::Book(p)) => p.read(cx).focus_handle().clone(),
            None => self.focus.clone(),
        }
    }

    /// Follow the route: read the folder on opening, and again when threads change while open;
    /// open the page a Study route names.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let route = ws.route.clone();
        let open = matches!(route, Route::Study | Route::StudyPage(_));
        let generation = ws.threads_gen;
        let opened = open && !self.open;
        self.open = open;
        // Back on the home from a page (Review, a map, a book): what was done there (cards rated,
        // chapters read) changes the home's counts without any thread changing.
        let back_home = matches!(route, Route::Study) && self.sub.is_some();
        let changed = opened || back_home || (open && self.read_at != Some(generation));
        if changed {
            self.read_at = Some(generation);
            self.refresh(cx);
        }
        match route {
            Route::StudyPage(page) => self.show_page(page, changed, cx),
            _ => self.sub = None,
        }
    }

    /// Open `page` (or keep it, read again when the folder may have changed).
    fn show_page(&mut self, page: StudyPage, changed: bool, cx: &mut Context<Self>) {
        let ws = self.workspace.clone();
        let same = match (&self.sub, &page) {
            (Some(Sub::Review(p)), StudyPage::Review { deck }) => {
                p.read(cx).deck() == deck.as_deref()
            }
            (Some(Sub::Map(p)), StudyPage::Map { path }) => p.read(cx).path() == path,
            (Some(Sub::Book(p)), StudyPage::Book { dir }) => p.read(cx).dir() == dir,
            _ => false,
        };
        if same {
            if changed {
                match &self.sub {
                    Some(Sub::Map(p)) => p.update(cx, |p, cx| p.reload(cx)),
                    Some(Sub::Book(p)) => p.update(cx, |p, cx| p.reload(cx)),
                    _ => {}
                }
            }
            return;
        }
        self.sub = Some(match page {
            StudyPage::Review { deck } => {
                Sub::Review(cx.new(|cx| review::ReviewPage::new(ws, deck, cx)))
            }
            StudyPage::Map { path } => Sub::Map(cx.new(|cx| map_view::MapPage::new(ws, path, cx))),
            StudyPage::Book { dir } => Sub::Book(cx.new(|cx| book::BookPage::new(ws, dir, cx))),
        });
        cx.notify();
    }

    /// Read the active learner's folder in the background.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move { read_folder() });
        self._read = Some(cx.spawn(async move |this, cx| {
            let f = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.f != f || !this.loaded {
                    this.f = f;
                    this.loaded = true;
                    cx.notify();
                }
            });
        }));
    }

    /// A new session carrying on with `t`'s map.
    fn start_on(&mut self, kind: Kind, t: &Topic, cx: &mut Context<Self>) {
        let (title, path) = (t.title.clone(), t.path.clone());
        self.workspace
            .update(cx, |ws, cx| ws.start_study(kind, title, Some(path), cx));
    }

    /// Tick or untick `path` for the next session, and give the keys back to the composer.
    fn toggle(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |ws, cx| ws.toggle_study_source(path, cx));
        self.composer.update(cx, |c, cx| c.focus(window, cx));
    }

    /// Pick the kind of the next session and put the keys in the composer.
    fn pick_kind(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |ws, cx| ws.set_study_kind(kind, cx));
        self.composer.update(cx, |c, cx| c.focus(window, cx));
    }

    /// Study as `slug` (None: the first learner) from now on.
    fn switch_learner(&mut self, slug: Option<String>, cx: &mut Context<Self>) {
        if let Err(e) = learners::set_active(&study::root(), slug.as_deref()) {
            self.toast(t!("study-learner-switch-failed", error = e.to_string()), cx);
            return;
        }
        crate::privacy::count_action("study-learner");
        self.workspace.update(cx, |ws, cx| {
            ws.study.picked.clear();
            cx.notify();
        });
        self.refresh(cx);
    }

    fn toast(&self, message: String, cx: &mut Context<Self>) {
        self.workspace.update(cx, |_, cx| {
            cx.emit(crate::workspace::WorkspaceEvent::Toast {
                message,
                undo: None,
            })
        });
    }

    /// Start typing a new learner's name.
    fn adding_learner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("study-learner-name")));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, input, e: &InputEvent, _, cx| match e {
                InputEvent::PressEnter { .. } => {
                    let name = input.read(cx).value().trim().to_string();
                    this.new_learner = None;
                    if name.is_empty() {
                        return cx.notify();
                    }
                    match learners::add(&study::root(), &name) {
                        Ok(l) => this.switch_learner(l.slug, cx),
                        Err(e) => this.toast(
                            t!(
                                "study-learner-add-failed",
                                name = &name,
                                error = e.to_string()
                            ),
                            cx,
                        ),
                    }
                }
                InputEvent::Blur => {
                    this.new_learner = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        self._subscriptions.push(sub);
        input.update(cx, |i, cx| i.focus(window, cx));
        self.new_learner = Some(input);
        cx.notify();
    }

    fn add_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.new_task.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        let task = tasks::parse(&format!("- [ ] {text}"))
            .into_iter()
            .next()
            .unwrap_or(tasks::Task {
                text: text.clone(),
                due: None,
                map: None,
                column: Column::Todo,
            });
        let dir = study::dir();
        if let Err(e) = study::ensure(&dir).and_then(|_| tasks::add(&dir, task)) {
            return self.toast(t!("study-plan-add-failed", error = e.to_string()), cx);
        }
        crate::privacy::count_action("study-plan-add");
        self.new_task
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.refresh(cx);
    }

    fn move_task(&mut self, index: usize, column: Column, cx: &mut Context<Self>) {
        let _ = tasks::move_to(&study::dir(), index, column);
        self.refresh(cx);
    }

    fn remove_task(&mut self, index: usize, cx: &mut Context<Self>) {
        let _ = tasks::remove(&study::dir(), index);
        self.refresh(cx);
    }

    /// Past sessions whose threads are still there, the newest first, each with the map it
    /// built if one matches.
    fn shown_sessions(&self, cx: &App) -> Vec<Shown> {
        let ws = self.workspace.read(cx);
        self.f
            .sessions
            .iter()
            .filter_map(|s| {
                let t = ws.thread(&s.thread)?;
                let title = Kind::ALL
                    .iter()
                    .find_map(|k| t.title.strip_prefix(&format!("{} · ", k.label())))
                    .unwrap_or(&t.title)
                    .to_string();
                let slug = study::topic_slug(&s.topic);
                let map = self.f.topics.iter().position(|m| {
                    m.title.eq_ignore_ascii_case(s.topic.trim())
                        || m.path
                            .file_stem()
                            .is_some_and(|f| f.to_string_lossy() == slug)
                });
                Some(Shown {
                    thread: s.thread.clone(),
                    kind: s.kind,
                    title,
                    updated_at: t.updated_at,
                    map,
                })
            })
            .collect()
    }

    /// The page's title, who's studying, and the study folder.
    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let learner = self.f.active.clone();
        let several = self.f.learners.len() > 1;
        let who: AnyElement = match &self.new_learner {
            Some(input) => div()
                .id("study-learner-name")
                .test_support()
                .w(px(180.))
                .child(Input::new(input).small())
                .into_any_element(),
            None => {
                let learners = self.f.learners.clone();
                let active = learner.as_ref().and_then(|l| l.slug.clone());
                let me = cx.entity();
                let name = learner
                    .as_ref()
                    .map(|l| l.name.clone())
                    .unwrap_or_else(|| "Me".into());
                let about = learner.as_ref().map(|l| l.dir.join("learner.md"));
                let ws = self.workspace.clone();
                Button::new("study-learner")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::User))
                    .label(if several {
                        name.clone()
                    } else {
                        t!("study-learners")
                    })
                    .tooltip(t!("study-learners-tip"))
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        let mut menu = menu.min_w(px(220.));
                        for l in &learners {
                            let (me, slug) = (me.clone(), l.slug.clone());
                            menu = menu.item(
                                PopupMenuItem::new(l.name.clone())
                                    .checked(l.slug == active)
                                    .on_click(move |_, _, cx| {
                                        me.update(cx, |this, cx| {
                                            this.switch_learner(slug.clone(), cx)
                                        })
                                    }),
                            );
                        }
                        let (me2, ws2, about2) = (me.clone(), ws.clone(), about.clone());
                        menu.separator()
                            .item(
                                PopupMenuItem::new(t!("study-learner-add"))
                                    .icon(L::UserPlus)
                                    .on_click(move |_, window, cx| {
                                        me2.update(cx, |this, cx| this.adding_learner(window, cx))
                                    }),
                            )
                            .when_some(about2, |menu, path| {
                                menu.item(
                                    PopupMenuItem::new(t!("study-learner-about", name = &name))
                                        .icon(L::FileText)
                                        .on_click(move |_, _, cx| {
                                            let path = path.clone();
                                            let _ = study::ensure(&study::dir());
                                            ws2.update(cx, |ws, cx| {
                                                ws.navigate(Route::Editor { path }, cx)
                                            })
                                        }),
                                )
                            })
                    })
                    .into_any_element()
            }
        };
        h_flex()
            .w_full()
            .gap(px(8.))
            .child(
                div()
                    .flex_none()
                    .text_size(px(text::DISPLAY_S))
                    .font_semibold()
                    .line_height(px(32.))
                    .child(t!("palette-study")),
            )
            .when_some(learner.filter(|_| several), |el, l| {
                el.child(
                    div()
                        .text_size(px(text::DISPLAY_S))
                        .line_height(px(32.))
                        .text_color(theme.muted_foreground)
                        .child(format!("· {}", l.name)),
                )
            })
            .child(div().flex_1())
            .child(who)
            .child(
                Button::new("study-folder")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::FolderOpen))
                    .label(t!("study-folder"))
                    .tooltip(t!("study-folder-tip"))
                    .on_click(|_, _, cx| {
                        let dir = study::dir();
                        let _ = study::ensure(&dir);
                        cx.open_with_system(&dir);
                    }),
            )
            .into_any_element()
    }

    /// What can come with the session: files or folders (the + menu's picker), a Trek note and
    /// the voice; under them the study folder's files and the notes chosen, as cards to tick.
    fn context(&self, picked: &[PathBuf], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let composer = self.composer.clone();
        let files = action_chip("study-add-files", L::Paperclip, t!("study-add-files"), cx)
            .tip(t!("study-add-files-tip"))
            .on_click(move |_, window, cx| composer.update(cx, |c, cx| c.attach(window, cx)));
        let note = (!self.f.notes.is_empty()).then(|| {
            let notes = self.f.notes.clone();
            let me = cx.entity();
            let muted = theme.muted_foreground;
            // A menu needs a Button under it; drawn as the chips beside it are (a child, not
            // `.icon()` and `.label()`: the kit sizes those to the button).
            Button::new("study-add-note")
                .ghost()
                .h(px(28.))
                .px(px(8.))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .text_size(px(text::BODY))
                        .text_color(muted)
                        .child(Icon::new(L::NotebookPen).size(px(14.)).text_color(muted))
                        .child(t!("study-add-note")),
                )
                .tooltip(t!("study-add-note-tip"))
                .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                    let picked = me.read(cx).workspace.read(cx).study.picked.clone();
                    let menu = menu.min_w(px(240.)).max_h(px(320.)).scrollable(true);
                    notes.iter().fold(menu, |menu, n| {
                        let (me, path) = (me.clone(), n.path.clone());
                        menu.item(
                            PopupMenuItem::new(n.title.clone())
                                .icon(L::StickyNote)
                                .checked(picked.contains(&n.path))
                                .on_click(move |_, window, cx| {
                                    me.update(cx, |this, cx| this.toggle(path.clone(), window, cx))
                                }),
                        )
                    })
                })
                .into_any_element()
        });
        let talk = crate::dictate::available().then(|| {
            let composer = self.composer.clone();
            action_chip("study-talk", L::Mic, t!("study-talk"), cx)
                .tip(t!("study-talk-tip"))
                .on_click(move |_, window, cx| {
                    composer.update(cx, |c, cx| {
                        c.focus(window, cx);
                        c.dictate(window, cx)
                    })
                })
        });

        // The cards: notes chosen first (they're only here once chosen), then the folder's files.
        let mut cards: Vec<AnyElement> = vec![];
        for (i, n) in self.f.notes.iter().enumerate() {
            if !picked.contains(&n.path) {
                continue;
            }
            let path = n.path.clone();
            cards.push(
                file_card(
                    SharedString::from(format!("study-note-{i}")),
                    L::StickyNote,
                    middle(&n.title, NAME_CHARS),
                    t!("study-file-note"),
                    true,
                    cx,
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.toggle(path.clone(), window, cx)),
                )
                .into_any_element(),
            );
        }
        let notes_shown = cards.len();
        for (i, s) in self.f.sources.iter().enumerate() {
            let path = s.path.clone();
            let name = s
                .path
                .file_name()
                .map_or_else(|| s.label.clone(), |n| n.to_string_lossy().to_string());
            // What it is and how big; its folder under sources/ is the tooltip (topic folders'
            // names are as long as the topics).
            let mut meta = vec![size_label(s.size)];
            if let Some(ext) = s.path.extension() {
                meta.insert(0, ext.to_string_lossy().to_uppercase());
            }
            cards.push(
                file_card(
                    SharedString::from(format!("study-source-{i}")),
                    file_icon(&s.path),
                    middle(&name, NAME_CHARS),
                    meta.join(" · "),
                    picked.contains(&s.path),
                    cx,
                )
                .tooltip({
                    let label = s.label.clone();
                    move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(window, cx)
                    }
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.toggle(path.clone(), window, cx)),
                )
                .into_any_element(),
            );
        }
        let total = cards.len();
        let limit = FILE_CARDS.max(notes_shown);
        let shown: Vec<AnyElement> = if self.files_open || total <= limit {
            cards
        } else {
            cards.into_iter().take(limit).collect()
        };
        let more = total - shown.len();
        let included = picked.len();
        let grid = (!shown.is_empty()).then(|| {
            v_flex()
                .id("study-library")
                .test_support()
                .w_full()
                .gap(px(8.))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(t!("study-files-title"))
                        .when(included > 0, |el| {
                            el.child("·").child(
                                div()
                                    .text_color(theme.foreground)
                                    .child(t!("study-files-included", count = included)),
                            )
                        })
                        .child(div().flex_1())
                        .when(more > 0 || (self.files_open && total > limit), |el| {
                            el.child(
                                div()
                                    .id("study-library-more")
                                    .test_support()
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(theme.foreground))
                                    .child(if more > 0 {
                                        t!("study-files-more", count = more)
                                    } else {
                                        t!("study-files-fewer")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.files_open = !this.files_open;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .grid()
                        .grid_cols(2)
                        .gap(px(8.))
                        .children(shown),
                )
        });
        v_flex()
            .w_full()
            .gap(px(16.))
            .child(
                h_flex()
                    .id("study-context")
                    .test_support()
                    .w_full()
                    .gap(px(8.))
                    .flex_wrap()
                    .items_center()
                    .child(files)
                    .children(note)
                    .children(talk),
            )
            .children(grid)
            .into_any_element()
    }

    /// Recall cards waiting: how many are due (in ember: they need the learner), new and missed,
    /// and one button. With none due, when the next ones are.
    fn review_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = &self.f.counts;
        let waiting = c.due + c.learning + c.new + c.missed;
        let has_cards = !self.f.memory.is_empty() || c.missed > 0;
        if !has_cards {
            return None;
        }
        let theme = cx.theme().clone();
        let ember = crate::palette::needs_you(cx);
        let due = c.due + c.learning;
        let mut parts = vec![];
        if c.new > 0 {
            parts.push(t!("study-count-new", count = c.new));
        }
        if c.missed > 0 {
            parts.push(t!("study-count-retry", count = c.missed));
        }
        let line = if waiting == 0 {
            match self.f.next_review {
                Some(at) => t!(
                    "study-review-done-until",
                    time = study::review::interval_label((at - now_ms()).max(0)).shown()
                ),
                None => t!("study-review-done-today"),
            }
        } else {
            parts.join(" · ")
        };
        Some(
            h_flex()
                .id("study-review-today")
                .test_support()
                .flex_1()
                .min_w_0()
                .p(px(16.))
                .gap(px(12.))
                .rounded(px(fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .cursor_pointer()
                .hover(|st| st.bg(theme.list_hover))
                .child(
                    v_flex()
                        .flex_none()
                        .w(px(40.))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_semibold()
                                .line_height(px(30.))
                                .text_color(if due > 0 { ember } else { theme.foreground })
                                .child(due.to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(text::META))
                                .text_color(theme.muted_foreground)
                                .child(t!("study-review-due-label")),
                        ),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(text::HEADING))
                                .font_medium()
                                .child(t!("study-review")),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(if line.is_empty() {
                                    t!("study-review-why")
                                } else {
                                    line
                                }),
                        ),
                )
                .when(waiting > 0, |el| {
                    el.child(
                        Button::new("study-review-start")
                            .outline()
                            .px(px(16.))
                            .label(t!("study-review-start"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                review::open(&this.workspace, None, cx)
                            })),
                    )
                })
                .on_click(cx.listener(|this, _, _, cx| review::open(&this.workspace, None, cx)))
                .into_any_element(),
        )
    }

    /// The latest session, to carry on with: what it was, when, what its map holds, and one
    /// button.
    fn continue_card(&self, s: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut meta = vec![kind_name(s.kind), crate::time::relative(s.updated_at)];
        if let Some(t) = s.map.and_then(|i| self.f.topics.get(i)) {
            meta.push(t!("study-continue-on-map", count = t.claims));
        }
        let open = {
            let id = s.thread.clone();
            move |this: &mut Self, cx: &mut Context<Self>| {
                let id = id.clone();
                this.workspace
                    .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
            }
        };
        let open2 = open.clone();
        h_flex()
            .id(SharedString::from(format!("study-session-{}", s.thread)))
            .test_support()
            .flex_1()
            .min_w_0()
            .p(px(16.))
            .gap(px(12.))
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.foreground.opacity(0.08))
            .cursor_pointer()
            .hover(|st| st.bg(theme.list_hover))
            .child(
                div()
                    .flex_none()
                    .size(px(40.))
                    .rounded(px(fluent::control(radius::BUTTON)))
                    .bg(theme.foreground.opacity(0.06))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(kind_icon(s.kind))
                            .size(px(18.))
                            .text_color(theme.foreground),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(text::HEADING))
                            .font_medium()
                            .child(s.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(meta.join(" · ")),
                    ),
            )
            .child(
                Button::new("study-continue")
                    .outline()
                    .px(px(16.))
                    .label(t!("study-continue"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        open(this, cx)
                    })),
            )
            .on_click(cx.listener(move |this, _, _, cx| open2(this, cx)))
            .into_any_element()
    }

    /// Today: what's due, and the latest session. Side by side when both are there.
    fn today(&self, latest: Option<&Shown>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = self.review_card(cx);
        let resume = latest.map(|s| self.continue_card(s, cx));
        if review.is_none() && resume.is_none() {
            return None;
        }
        let due_today: Vec<String> = self
            .f
            .calendar
            .first()
            .map(|d| d.tasks.iter().map(|t| t.text.clone()).collect())
            .unwrap_or_default();
        let theme = cx.theme().clone();
        Some(
            v_flex()
                .id("study-today")
                .test_support()
                .w_full()
                .child(section_title(t!("study-today"), None, cx))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .children(review)
                        .children(resume),
                )
                .when(!due_today.is_empty(), |el| {
                    el.child(
                        h_flex()
                            .id("study-today-plan")
                            .test_support()
                            .pt(px(8.))
                            .gap(px(6.))
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .cursor_pointer()
                            .hover(|s| s.text_color(theme.foreground))
                            .child(Icon::new(L::CalendarDays).size(px(13.)))
                            .child(
                                div()
                                    .truncate()
                                    .child(t!("study-today-plan", tasks = due_today.join(" · "))),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tab = Tab::Plan;
                                cx.notify();
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    /// The tabs' row.
    fn tabs(&self, sessions: usize, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity().downgrade();
        let count = |t: Tab| match t {
            Tab::Maps => self.f.topics.len(),
            Tab::Sessions => sessions,
            Tab::Notebook => self.f.entries.len(),
            Tab::Books => self.f.books.len(),
            Tab::Plan => self
                .f
                .tasks
                .iter()
                .filter(|t| t.column != Column::Done)
                .count(),
            Tab::Progress => 0,
        };
        let options: Vec<(Tab, String)> = Tab::ALL
            .iter()
            .map(|t| match count(*t) {
                0 => (*t, t.label()),
                n => (*t, format!("{} {n}", t.label())),
            })
            .collect();
        div()
            .id("study-tabs")
            .test_support()
            .child(ui::segmented(
                "study-tab",
                options,
                self.tab,
                move |t, _, cx| {
                    let _ = me.update(cx, |this, cx| {
                        this.tab = t;
                        cx.notify();
                    });
                },
                cx,
            ))
            .into_any_element()
    }

    /// Maps: two to a row, each its small picture, how well it's held, and what to do next.
    fn maps_tab(&self, picked: &[PathBuf], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if self.f.topics.is_empty() {
            return empty_note("study-maps-empty", t!("study-maps-empty"), cx);
        }
        let cards: Vec<AnyElement> = self
            .f
            .topics
            .iter()
            .enumerate()
            .map(|(i, t)| self.map_card(i, t, picked.contains(&t.path), cx))
            .collect();
        let map_notes = Button::new("study-map-notes")
            .ghost()
            .small()
            .icon(Icon::new(L::Sparkles))
            .label(t!("study-map-notes"))
            .tooltip(t!("study-map-notes-tip"))
            .on_click(cx.listener(|this, _, _, cx| {
                let picked = this.workspace.read(cx).study.picked.clone();
                if picked.is_empty() {
                    return this.toast(
                        t!("study-map-notes-none"),
                        cx,
                    );
                }
                this.workspace.update(cx, |ws, cx| {
                    ws.start_study_with(
                        Kind::Learn,
                        "Map my notes: turn what I've attached into a concept map, then check what I remember of it".into(),
                        None,
                        vec![],
                        picked,
                        cx,
                    )
                })
            }));
        v_flex()
            .id("study-maps")
            .test_support()
            .w_full()
            .gap(px(8.))
            .child(
                h_flex()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(t!("study-maps-how"))
                    .child(div().flex_1())
                    .child(map_notes),
            )
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(2)
                    .gap(px(8.))
                    .children(cards),
            )
            .into_any_element()
    }

    fn map_card(&self, i: usize, t: &Topic, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let accent = crate::palette::accent(cx);
        let slug = t
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let map = self.f.maps.iter().find(|m| m.slug == slug);
        let marks: Vec<Mark> = map
            .map(|m| {
                m.claims
                    .iter()
                    .map(|c| Mark::of(self.f.memory.get(&format!("{slug}#{}", c.id))))
                    .collect()
            })
            .unwrap_or_default();
        let edges = map.map(|m| m.edges()).unwrap_or_default();
        let has_cards = map.is_some_and(|m| !m.cards.is_empty());
        let mut facts = vec![t!("study-count-ideas", count = t.claims)];
        match self.f.strengths.get(&slug) {
            Some(s) if s.with_cards > 0 => {
                if s.solid > 0 {
                    facts.push(t!("study-count-solid", count = s.solid));
                }
                if s.due > 0 {
                    facts.push(t!("study-count-due", count = s.due));
                }
                if s.new > 0 {
                    facts.push(t!("study-count-new", count = s.new));
                }
            }
            _ => facts.push(t!("study-count-links", count = t.links)),
        }
        if t.practiced > 0 {
            facts.push(t!("study-count-practised", count = t.practiced));
        }
        let when = (t.updated_at > 0).then(|| crate::time::relative(t.updated_at));
        let path = t.path.clone();
        let tick_path = t.path.clone();
        let (go_on, practise) = (t.clone(), t.clone());
        let deck = slug.clone();
        v_flex()
            .id(SharedString::from(format!("study-map-{i}")))
            .test_support()
            .min_w_0()
            .p(px(12.))
            .gap(px(8.))
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(if on {
                accent.opacity(0.55)
            } else {
                theme.foreground.opacity(0.08)
            })
            .when(on, |el| el.bg(accent.opacity(0.06)))
            .cursor_pointer()
            .hover(|s| s.bg(theme.list_hover))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::BODY))
                            .font_medium()
                            .child(t.title.clone()),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("study-use-map-{i}")))
                            .test_support()
                            .flex_none()
                            .tip(t!("study-map-use"))
                            .child(tick_box(
                                SharedString::from(format!("study-use-map-{i}")),
                                on,
                                cx,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.toggle(tick_path.clone(), window, cx)
                            })),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!("study-map-thumb-{i}")))
                    .test_support()
                    .w_full()
                    .child(constellation::thumbnail(marks, edges, THUMB, cx)),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(
                        facts
                            .into_iter()
                            .chain(when)
                            .collect::<Vec<_>>()
                            .join(" · "),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(4.))
                    .ml(px(-6.))
                    .child(
                        Button::new(SharedString::from(format!("study-map-learn-{i}")))
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(L::BookOpen))
                            .label(t!("study-learn-more"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.start_on(Kind::Learn, &go_on, cx)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("study-map-practice-{i}")))
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(L::Repeat))
                            .label(t!("study-map-practise"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.start_on(Kind::Practice, &practise, cx)
                            })),
                    )
                    .when(has_cards, |el| {
                        el.child(
                            Button::new(SharedString::from(format!("study-map-review-{i}")))
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(L::Layers))
                                .label(t!("study-review-start"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    review::open(&this.workspace, Some(deck.clone()), cx)
                                })),
                        )
                    }),
            )
            .tip(t!("study-map-open"))
            .on_click(cx.listener(move |this, _, _, cx| {
                let path: PathBuf = path.clone();
                this.workspace.update(cx, |ws, cx| {
                    ws.navigate(Route::StudyPage(StudyPage::Map { path }), cx)
                })
            }))
            .into_any_element()
    }

    /// Every session, a row each between hairlines.
    fn sessions_tab(&self, all: &[Shown], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if all.is_empty() {
            return empty_note("study-sessions-empty", t!("study-sessions-empty"), cx);
        }
        let rows: Vec<AnyElement> = all
            .iter()
            .map(|s| {
                let id = s.thread.clone();
                h_flex()
                    .id(SharedString::from(format!("study-row-{}", s.thread)))
                    .test_support()
                    .h(px(40.))
                    .gap(px(12.))
                    .px(px(8.))
                    .text_size(px(text::BODY))
                    .cursor_pointer()
                    .hover(|st| st.bg(theme.list_hover))
                    .child(
                        Icon::new(kind_icon(s.kind))
                            .size(px(14.))
                            .text_color(theme.muted_foreground),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(s.title.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{} · {}",
                                kind_name(s.kind),
                                crate::time::relative(s.updated_at)
                            )),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = id.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
                    }))
                    .into_any_element()
            })
            .collect();
        div()
            .id("study-sessions")
            .test_support()
            .w_full()
            .child(ui::group(rows, cx))
            .into_any_element()
    }

    /// The notebook: summaries, reports, solutions, quizzes and answers kept, newest first, with
    /// a filter by kind when there's more than one.
    fn notebook_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if self.f.entries.is_empty() {
            return empty_note("study-notebook-empty", t!("study-notebook-empty"), cx);
        }
        let kinds: Vec<EntryKind> = EntryKind::ALL
            .into_iter()
            .filter(|k| self.f.entries.iter().any(|e| e.kind == *k))
            .collect();
        let filter = self.notebook_kind;
        let me = cx.entity().downgrade();
        let chips = (kinds.len() > 1).then(|| {
            let mut options: Vec<(Option<EntryKind>, String)> =
                vec![(None, t!("study-notebook-all"))];
            options.extend(kinds.iter().map(|k| (Some(*k), entry_name(*k))));
            ui::segmented(
                "study-notebook-kind",
                options,
                filter,
                move |k, _, cx| {
                    let _ = me.update(cx, |this, cx| {
                        this.notebook_kind = k;
                        cx.notify();
                    });
                },
                cx,
            )
        });
        let rows: Vec<AnyElement> = self
            .f
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| filter.is_none_or(|k| e.kind == k))
            .map(|(i, e)| {
                let path = e.path.clone();
                v_flex()
                    .id(("study-entry", i))
                    .test_support()
                    .px(px(8.))
                    .py(px(8.))
                    .gap(px(2.))
                    .cursor_pointer()
                    .hover(|st| st.bg(theme.list_hover))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                Icon::new(entry_icon(e.kind))
                                    .size(px(14.))
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(text::BODY))
                                    .child(e.title.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(format!(
                                        "{} · {}",
                                        entry_name(e.kind),
                                        crate::time::relative(e.created_ms)
                                    )),
                            ),
                    )
                    .when(!e.excerpt.is_empty(), |el| {
                        el.child(
                            div()
                                .pl(px(24.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .line_clamp(2)
                                .child(e.excerpt.clone()),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let path = path.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.navigate(Route::Editor { path }, cx))
                    }))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .id("study-notebook")
            .test_support()
            .w_full()
            .gap(px(8.))
            .children(chips)
            .child(ui::group(rows, cx))
            .into_any_element()
    }

    /// Books: a card each with how far through it the learner is.
    fn books_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if self.f.books.is_empty() {
            let write = Button::new("study-books-write")
                .outline()
                .small()
                .icon(Icon::new(L::BookOpen))
                .label(t!("study-book-write"))
                .on_click(
                    cx.listener(|this, _, window, cx| this.pick_kind(Kind::Book, window, cx)),
                );
            return v_flex()
                .gap(px(12.))
                .items_start()
                .child(empty_note("study-books-empty", t!("study-books-empty"), cx))
                .child(write)
                .into_any_element();
        }
        let cards = self.f.books.iter().enumerate().map(|(i, b)| {
            let read = b.chapters.iter().filter(|c| c.read).count();
            let n = b.chapters.len();
            let dir = b.dir.clone();
            v_flex()
                .id(("study-book-card", i))
                .test_support()
                .min_w_0()
                .p(px(12.))
                .gap(px(8.))
                .rounded(px(fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .cursor_pointer()
                .hover(|s| s.bg(theme.list_hover))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            Icon::new(L::BookOpen)
                                .size(px(14.))
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(text::BODY))
                                .font_medium()
                                .child(b.title.clone()),
                        ),
                )
                .when(!b.description.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .line_clamp(2)
                            .child(b.description.clone()),
                    )
                })
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .h(px(3.))
                                .rounded_full()
                                .bg(theme.foreground.opacity(0.08))
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(read as f32 / n.max(1) as f32))
                                        .rounded_full()
                                        .bg(theme.foreground.opacity(0.6)),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("study-book-read-count", read = read, total = n)),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let dir = dir.clone();
                    this.workspace.update(cx, |ws, cx| {
                        ws.navigate(Route::StudyPage(StudyPage::Book { dir }), cx)
                    })
                }))
        });
        div()
            .id("study-books")
            .test_support()
            .w_full()
            .grid()
            .grid_cols(2)
            .gap(px(8.))
            .children(cards)
            .into_any_element()
    }

    /// The study plan: a board of what to do, and the next two weeks with what's on each day and
    /// how many reviews fall due.
    fn plan_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let columns = Column::ALL.map(|col| {
            let items: Vec<AnyElement> = self
                .f
                .tasks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.column == col)
                .map(|(i, t)| self.task_card(i, t, cx))
                .collect();
            let n = items.len();
            v_flex()
                .id(SharedString::from(format!(
                    "study-plan-{}",
                    col.label().to_lowercase().replace(' ', "-")
                )))
                .test_support()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .pb(px(2.))
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(div().font_medium().child(column_name(col)))
                        .when(n > 0, |el| el.child(n.to_string())),
                )
                .when(col == Column::Todo, |el| {
                    el.child(
                        div()
                            .id("study-plan-add")
                            .test_support()
                            .child(Input::new(&self.new_task).small()),
                    )
                })
                .children(items)
        });
        let today = self.f.calendar.first().map(|d| d.date.clone());
        let days = self.f.calendar.iter().enumerate().map(|(i, d)| {
            let (weekday, day) = day_label(&d.date);
            let is_today = Some(&d.date) == today.as_ref();
            let tip = {
                let mut lines: Vec<String> = d.tasks.iter().map(|t| t.text.clone()).collect();
                if d.reviews_due > 0 {
                    lines.push(t!("study-plan-reviews-due", count = d.reviews_due));
                }
                if lines.is_empty() {
                    t!("study-plan-day-empty")
                } else {
                    lines.join("\n")
                }
            };
            v_flex()
                .id(("study-day", i))
                .test_support()
                .flex_1()
                .min_w_0()
                .py(px(8.))
                .gap(px(4.))
                .items_center()
                .rounded(px(fluent::control(radius::CONTROL)))
                .when(is_today, |el| el.bg(theme.foreground.opacity(0.05)))
                .tip(tip)
                .child(
                    div()
                        .text_size(px(text::META))
                        .text_color(theme.muted_foreground)
                        .child(weekday),
                )
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .when(is_today, |el| el.font_semibold())
                        .child(day),
                )
                .child(
                    h_flex()
                        .h(px(6.))
                        .gap(px(2.))
                        .children((0..d.tasks.len().min(3)).map(|_| {
                            div()
                                .size(px(4.))
                                .rounded_full()
                                .bg(theme.foreground.opacity(0.6))
                        })),
                )
                .child(
                    div()
                        .h(px(14.))
                        .text_size(px(text::META))
                        .text_color(theme.muted_foreground)
                        .when(d.reviews_due > 0, |el| el.child(d.reviews_due.to_string())),
                )
        });
        let ics = Button::new("study-plan-ics")
            .ghost()
            .small()
            .icon(Icon::new(L::CalendarPlus))
            .label(t!("study-plan-calendar"))
            .tooltip(t!("study-plan-calendar-tip"))
            .on_click(cx.listener(|this, _, _, cx| {
                let dir = study::dir();
                match tasks::write_ics(&dir, now_ms()) {
                    Ok(path) => {
                        crate::privacy::count_action("study-plan-ics");
                        cx.open_with_system(&path)
                    }
                    Err(e) => {
                        this.toast(t!("study-plan-calendar-failed", error = e.to_string()), cx)
                    }
                }
            }));
        v_flex()
            .id("study-plan")
            .test_support()
            .w_full()
            .gap(px(24.))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(px(12.))
                    .children(columns),
            )
            .child(
                v_flex()
                    .gap(px(6.))
                    .child(
                        h_flex()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(t!("study-plan-calendar-how"))
                            .child(div().flex_1())
                            .child(ics),
                    )
                    .child(
                        h_flex()
                            .id("study-calendar")
                            .test_support()
                            .w_full()
                            .gap(px(2.))
                            .children(days),
                    ),
            )
            .into_any_element()
    }

    fn task_card(&self, i: usize, t: &tasks::Task, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let col = t.column;
        let back = match col {
            Column::Todo => None,
            Column::Doing => Some(Column::Todo),
            Column::Done => Some(Column::Doing),
        };
        let on = match col {
            Column::Todo => Some(Column::Doing),
            Column::Doing => Some(Column::Done),
            Column::Done => None,
        };
        let group = SharedString::from(format!("study-task-{i}"));
        let mut meta = vec![];
        if let Some(d) = &t.due {
            meta.push(t!("study-plan-by", date = due_label(d)));
        }
        if let Some(m) = &t.map {
            meta.push(review::deck_title(m));
        }
        v_flex()
            .id(("study-task", i))
            .test_support()
            .group(group.clone())
            .p(px(12.))
            .gap(px(4.))
            .rounded(px(fluent::control(radius::BUTTON)))
            .border_1()
            .border_color(theme.foreground.opacity(0.08))
            .text_size(px(text::LABEL))
            .when(col == Column::Done, |el| {
                el.text_color(theme.muted_foreground)
            })
            .child(div().child(t.text.clone()))
            .child(
                h_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::META))
                            .text_color(theme.muted_foreground)
                            .child(meta.join(" · ")),
                    )
                    .child(
                        h_flex()
                            .invisible()
                            .group_hover(group, |s| s.visible())
                            .when_some(back, |el, c| {
                                el.child(
                                    Button::new(("study-task-back", i))
                                        .ghost()
                                        .xsmall()
                                        .icon(Icon::new(L::ChevronLeft))
                                        .tooltip(t!("study-plan-move", column = column_name(c)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.move_task(i, c, cx)
                                        })),
                                )
                            })
                            .when_some(on, |el, c| {
                                el.child(
                                    Button::new(("study-task-on", i))
                                        .ghost()
                                        .xsmall()
                                        .icon(Icon::new(L::ChevronRight))
                                        .tooltip(t!("study-plan-move", column = column_name(c)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.move_task(i, c, cx)
                                        })),
                                )
                            })
                            .child(
                                Button::new(("study-task-remove", i))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(L::X))
                                    .tooltip(t!("settings-remove"))
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.remove_task(i, cx)),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Progress: the streak, twelve weeks of activity, how well each map is held, the report for
    /// a parent or teacher, and what the tutor knows about the learner.
    fn progress_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let streak = study::progress::streak(&self.f.activity);
        let week: u32 = self
            .f
            .activity
            .iter()
            .rev()
            .take(7)
            .map(|d| d.reviews)
            .sum();
        let month: u32 = self
            .f
            .activity
            .iter()
            .rev()
            .take(30)
            .map(|d| d.sessions)
            .sum();
        let solid: usize = self.f.strengths.values().map(|s| s.solid).sum();
        let tile = |label: String, value: String| {
            v_flex()
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .gap(px(2.))
                .rounded(px(fluent::surface(radius::CARD)))
                .bg(theme.foreground.opacity(0.03))
                .child(
                    div()
                        .text_size(px(text::TITLE))
                        .font_semibold()
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
        };
        let tiles = h_flex()
            .id("study-progress-tiles")
            .test_support()
            .w_full()
            .gap(px(8.))
            .child(tile(t!("study-progress-streak"), streak.to_string()))
            .child(tile(t!("study-progress-week"), week.to_string()))
            .child(tile(t!("study-progress-month"), month.to_string()))
            .child(tile(t!("study-progress-solid"), solid.to_string()));
        // Twelve weeks, a column a week, Monday at the top; ink as deep as the day was busy.
        let max = self
            .f
            .activity
            .iter()
            .map(|d| d.total())
            .max()
            .unwrap_or(0)
            .max(1);
        let weeks: Vec<&[Day]> = self.f.activity.chunks(7).collect();
        let heat = h_flex()
            .id("study-activity")
            .test_support()
            .gap(px(4.))
            .children(weeks.into_iter().map(|w| {
                v_flex().gap(px(4.)).children(w.iter().map(|d| {
                    let n = d.total();
                    let a = if n == 0 {
                        0.06
                    } else {
                        0.25 + 0.65 * (n as f32 / max as f32)
                    };
                    div()
                        .size(px(11.))
                        .rounded(px(fluent::control(radius::TAG)))
                        .bg(theme.foreground.opacity(a))
                }))
            }));
        let rows: Vec<AnyElement> = self
            .f
            .topics
            .iter()
            .filter_map(|t| {
                let slug = t.path.file_stem()?.to_string_lossy().to_string();
                let s = self.f.strengths.get(&slug)?;
                Some(strength_row(&t.title, s, cx))
            })
            .collect();
        let report = Button::new("study-report")
            .outline()
            .small()
            .icon(Icon::new(L::FileText))
            .label(t!("study-report"))
            .tooltip(t!("study-report-tip"))
            .on_click(cx.listener(|this, _, _, cx| {
                let name = this
                    .f
                    .active
                    .as_ref()
                    .map(|l| l.name.clone())
                    .unwrap_or_else(|| "Me".into());
                match study::progress::write_report(&study::dir(), &name, now_ms()) {
                    Ok(path) => {
                        crate::privacy::count_action("study-report");
                        cx.open_with_system(&path)
                    }
                    Err(e) => this.toast(t!("study-report-failed", error = e.to_string()), cx),
                }
            }));
        let about = Button::new("study-about")
            .ghost()
            .small()
            .icon(Icon::new(L::User))
            .label(t!("study-about"))
            .tooltip(t!("study-about-tip"))
            .on_click(cx.listener(|this, _, _, cx| {
                let dir = study::dir();
                let _ = study::ensure(&dir);
                let path = dir.join("learner.md");
                this.workspace
                    .update(cx, |ws, cx| ws.navigate(Route::Editor { path }, cx))
            }));
        v_flex()
            .id("study-progress")
            .test_support()
            .w_full()
            .gap(px(24.))
            .child(tiles)
            .child(
                v_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(t!("study-progress-activity")),
                    )
                    .child(heat),
            )
            .when(!rows.is_empty(), |el| {
                el.child(
                    v_flex()
                        .gap(px(4.))
                        .child(
                            div()
                                .pb(px(4.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("study-progress-maps")),
                        )
                        .children(rows),
                )
            })
            .child(h_flex().gap(px(8.)).child(report).child(about))
            .into_any_element()
    }

    /// Before the first session: what the page will hold.
    fn first_time(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        h_flex()
            .id("study-how")
            .test_support()
            .w_full()
            .px(px(8.))
            .gap(px(8.))
            .items_start()
            .text_size(px(text::BODY))
            .text_color(theme.muted_foreground)
            .child(
                Icon::new(L::Map)
                    .size(px(14.))
                    .text_color(theme.muted_foreground),
            )
            .child(div().flex_1().min_w_0().child(t!("study-first-time")))
            .into_any_element()
    }

    fn render_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        ui::keep_placeholder(&self.new_task, t!("study-plan-add"), window, cx);
        let picked = self.workspace.read(cx).study.picked.clone();
        let sessions = self.shown_sessions(cx);
        let latest = sessions.first();
        // Nothing in the folder yet: no tabs, one line about what they'll hold.
        let first_time = self.loaded
            && latest.is_none()
            && self.f.topics.is_empty()
            && self.f.books.is_empty()
            && self.f.entries.is_empty()
            && self.f.tasks.is_empty();
        let header = self.header(cx);
        let context = self.context(&picked, cx);
        let today = self.today(latest, cx);
        let shelf = (!first_time).then(|| {
            let body = match self.tab {
                Tab::Maps => self.maps_tab(&picked, cx),
                Tab::Sessions => self.sessions_tab(&sessions, cx),
                Tab::Notebook => self.notebook_tab(cx),
                Tab::Books => self.books_tab(cx),
                Tab::Plan => self.plan_tab(cx),
                Tab::Progress => self.progress_tab(cx),
            };
            v_flex()
                .w_full()
                .gap(px(12.))
                .child(self.tabs(sessions.len(), cx))
                .child(body)
                .into_any_element()
        });
        let how = first_time.then(|| self.first_time(cx));
        // Its questions are cards: with them off, a session can't start.
        let cards_off = (!self
            .workspace
            .read(cx)
            .settings
            .general
            .interactive_artifacts)
            .then(|| {
                let workspace = self.workspace.clone();
                h_flex()
                    .id("study-cards-off")
                    .test_support()
                    .gap_2()
                    .items_center()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::caution(cx))
                    .child(t!("study-cards-off"))
                    .child(
                        Button::new("study-cards-settings")
                            .ghost()
                            .small()
                            .label(t!("study-cards-turn-on"))
                            .on_click(move |_, _, cx| {
                                workspace.update(cx, |ws, cx| {
                                    ws.navigate(
                                        Route::Settings(crate::workspace::SettingsPage::General),
                                        cx,
                                    )
                                })
                            }),
                    )
                    .into_any_element()
            });
        // A session reads files: with no signed-in agent that can, it can't start either.
        let no_agent = (!self.workspace.read(cx).study_agent_ready()).then(|| {
            let workspace = self.workspace.clone();
            h_flex()
                .id("study-no-agent")
                .test_support()
                .gap_2()
                .items_center()
                .text_size(px(text::LABEL))
                .text_color(crate::palette::caution(cx))
                .child(t!("study-no-agent"))
                .child(
                    Button::new("study-agents-settings")
                        .ghost()
                        .small()
                        .label(t!("study-agents-open"))
                        .on_click(move |_, _, cx| {
                            workspace.update(cx, |ws, cx| {
                                ws.navigate(
                                    Route::Settings(crate::workspace::SettingsPage::Agents),
                                    cx,
                                )
                            })
                        }),
                )
                .into_any_element()
        });
        let composer = Composer::element(&self.composer, &mut self.composer_changed, cx);
        // Bias the column above the middle when there's little in it: more room under it than
        // over it, so the composer sits in the page's upper third.
        let tall = window.viewport_size().height;
        let below = (tall * 0.18).clamp(px(48.), px(240.));
        let inset = |el: AnyElement| div().w_full().px(px(24.)).child(el);
        div()
            .id("study")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .min_h_full()
                    .justify_center()
                    .px(px(16.))
                    .pt(px(32.))
                    .pb(below)
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(COLUMN + 48.))
                            .mx_auto()
                            .gap(px(32.))
                            .child(
                                v_flex()
                                    .id("study-start")
                                    .test_support()
                                    .w_full()
                                    .gap(px(16.))
                                    .child(inset(header))
                                    .children(cards_off.map(inset))
                                    .children(no_agent.map(inset))
                                    .child(composer)
                                    .child(inset(context)),
                            )
                            .children(today.map(inset))
                            .children(shelf.map(inset))
                            .children(how.map(inset)),
                    ),
            )
            .into_any_element()
    }
}

impl Render for StudyView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("Study");
        match &self.sub {
            Some(Sub::Review(p)) => p.clone().into_any_element(),
            Some(Sub::Map(p)) => p.clone().into_any_element(),
            Some(Sub::Book(p)) => p.clone().into_any_element(),
            None => self.render_home(window, cx),
        }
    }
}

/// Everything the page shows from the active learner's folder.
fn read_folder() -> Folder {
    let root = study::root();
    let dir = study::dir();
    let now = now_ms();
    let notes: Vec<NoteRef> = trek_core::notes::list_in(&trek_core::notes::notes_dir())
        .into_iter()
        .filter(|n| !n.body.trim().is_empty())
        .take(NOTE_ROWS)
        .map(|n| NoteRef {
            title: n.title(),
            path: n.path,
        })
        .collect();
    let (_, counts) = study::review::queue(&dir, now, None);
    Folder {
        learners: learners::all(&root),
        active: Some(learners::active(&root)),
        topics: study::topics(&dir),
        maps: study::graph::all(&dir),
        memory: study::review::memory(&dir, now),
        counts,
        next_review: study::review::next_learning_ms(&dir, now),
        sessions: study::sessions(&dir),
        sources: study::sources(&dir),
        notes,
        entries: study::notebook::entries(&dir),
        books: study::books::books(&dir),
        tasks: tasks::board(&dir),
        calendar: tasks::calendar(&dir, now, CALENDAR_DAYS),
        activity: study::progress::activity(&dir, ACTIVITY_DAYS, now),
        strengths: study::progress::strengths(&dir, now),
    }
}

/// The title bar's words for a Study page.
pub fn page_title(page: &StudyPage) -> String {
    match page {
        StudyPage::Review { deck: None } => t!("study-review"),
        StudyPage::Review { deck: Some(d) } => t!("study-review-of", deck = review::deck_title(d)),
        StudyPage::Map { path } => map_title(path),
        StudyPage::Book { dir } => dir
            .file_name()
            .map(|n| review::deck_title(&n.to_string_lossy()))
            .unwrap_or_else(|| t!("study-kind-book")),
    }
}

/// A study session's trail, over its transcript: the plan's goal, a segment per step (ink for
/// done, the current one darker and named, faint for ahead) and where the learner is. `column`:
/// the transcript's width, so the strip lines up with the answers.
pub fn trail_strip(t: &study::plan::Trail, column: Pixels, cx: &App) -> AnyElement {
    use study::plan::Mark as M;
    let theme = cx.theme();
    let fg = theme.foreground;
    let current = t
        .steps
        .iter()
        .find(|(_, m)| *m == M::Current)
        .map(|(l, _)| l.clone());
    let where_ = match (t.at, current) {
        (0, _) => t!("study-trail-planned", count = t.of),
        (k, Some(label)) => t!("study-trail-step", step = k, total = t.of, label = label),
        (k, None) => t!("study-trail-step-unnamed", step = k, total = t.of),
    };
    let segments = t.steps.iter().enumerate().map(|(i, (label, mark))| {
        let (h, a) = match mark {
            M::Done => (3., 0.55),
            M::Current => (5., 0.9),
            M::Ahead => (3., 0.12),
        };
        div()
            .id(("study-trail-step", i))
            .flex_1()
            .min_w(px(6.))
            .h(px(12.))
            .flex()
            .items_center()
            .tip(format!("{}. {label}", i + 1))
            .child(div().w_full().h(px(h)).rounded_full().bg(fg.opacity(a)))
    });
    h_flex()
        .id("study-trail")
        .test_support()
        .w_full()
        .justify_center()
        .px(px(16.))
        .py(px(8.))
        .border_b_1()
        .border_color(fg.opacity(0.06))
        .child(
            v_flex()
                .w_full()
                .max_w(column)
                .gap(px(4.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .text_size(px(text::LABEL))
                        .child(
                            Icon::new(L::Route)
                                .size(px(13.))
                                .text_color(theme.muted_foreground),
                        )
                        .child(div().flex_none().font_medium().child(t.goal.clone()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(where_),
                        ),
                )
                .child(h_flex().w_full().gap(px(4.)).children(segments)),
        )
        .into_any_element()
}

/// The options of the next session of `kind`, under the kinds in the Study composer: a quiz's
/// length, difficulty, question types and whether it mimics a paper; research as ideas or
/// deeper; a page per idea; a lesson as video or podcast; how many chapters. `None` for a kind
/// with none.
/// Gives the keys back to the composer after a choice.
pub type Refocus = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// `refocus` gives the keys back to the composer after a choice.
pub fn options_row(
    ws: &Entity<Workspace>,
    kind: Kind,
    refocus: Refocus,
    cx: &App,
) -> Option<AnyElement> {
    let o = ws.read(cx).study.options.clone();
    let set = {
        let ws = ws.clone();
        move |f: Box<dyn Fn(&mut study::Options)>, cx: &mut App| {
            ws.update(cx, |ws, cx| {
                let mut o = ws.study.options.clone();
                f(&mut o);
                ws.set_study_options(o, cx)
            })
        }
    };
    let mut pills: Vec<AnyElement> = vec![];
    match kind {
        Kind::Quiz => {
            let q = &o.quiz;
            let s = set.clone();
            pills.push(option_menu(
                "study-opt-count",
                t!("study-count-questions", count = q.count),
                [5u8, 10, 15, 20]
                    .into_iter()
                    .map(|n| (t!("study-count-questions", count = n), n == q.count, n))
                    .collect(),
                move |n, cx| s(Box::new(move |o| o.quiz.count = n), cx),
                refocus.clone(),
                cx,
            ));
            use study::Difficulty as D;
            let word = |d: D| match d {
                D::Auto => t!("study-difficulty-any"),
                D::Easy => t!("study-difficulty-easy"),
                D::Medium => t!("study-difficulty-medium"),
                D::Hard => t!("study-difficulty-hard"),
            };
            let s = set.clone();
            pills.push(option_menu(
                "study-opt-difficulty",
                word(q.difficulty),
                [D::Auto, D::Easy, D::Medium, D::Hard]
                    .into_iter()
                    .map(|d| (word(d), d == q.difficulty, d))
                    .collect(),
                move |d, cx| s(Box::new(move |o| o.quiz.difficulty = d), cx),
                refocus.clone(),
                cx,
            ));
            let types = [
                ("choice", t!("study-type-choice")),
                ("truefalse", t!("study-type-truefalse")),
                ("fill", t!("study-type-fill")),
                ("short", t!("study-type-short")),
                ("code", t!("study-type-code")),
                ("written", t!("study-type-written")),
            ];
            let label = match q.types.len() {
                0 => t!("study-types-mixed"),
                1 => types
                    .iter()
                    .find(|(k, _)| *k == q.types[0])
                    .map_or_else(|| t!("study-types-count", count = 1), |(_, w)| w.clone()),
                n => t!("study-types-count", count = n),
            };
            let s = set.clone();
            pills.push(option_menu(
                "study-opt-types",
                label,
                types
                    .into_iter()
                    .map(|(k, w)| (w, q.types.iter().any(|t| t == k), k.to_string()))
                    .collect(),
                move |k: String, cx| {
                    s(
                        Box::new(move |o| match o.quiz.types.iter().position(|t| *t == k) {
                            Some(i) => {
                                o.quiz.types.remove(i);
                            }
                            None => o.quiz.types.push(k.clone()),
                        }),
                        cx,
                    )
                },
                refocus.clone(),
                cx,
            ));
            let s = set.clone();
            pills.push(option_toggle(
                "study-opt-mimic",
                t!("study-option-mimic"),
                t!("study-option-mimic-tip"),
                q.mimic,
                move |cx| s(Box::new(|o| o.quiz.mimic = !o.quiz.mimic), cx),
                refocus.clone(),
                cx,
            ));
        }
        Kind::Research => {
            let s = set.clone();
            pills.push(option_toggle(
                "study-opt-ideas",
                t!("study-option-ideas"),
                t!("study-option-ideas-tip"),
                o.research.ideas,
                move |cx| s(Box::new(|o| o.research.ideas = !o.research.ideas), cx),
                refocus.clone(),
                cx,
            ));
            let s = set.clone();
            pills.push(option_toggle(
                "study-opt-deep",
                t!("study-option-deep"),
                t!("study-option-deep-tip"),
                o.research.deep,
                move |cx| s(Box::new(|o| o.research.deep = !o.research.deep), cx),
                refocus.clone(),
                cx,
            ));
        }
        Kind::Learn => {
            let s = set.clone();
            pills.push(option_toggle(
                "study-opt-pages",
                t!("study-option-pages"),
                t!("study-option-pages-tip"),
                o.learn.pages,
                move |cx| s(Box::new(|o| o.learn.pages = !o.learn.pages), cx),
                refocus.clone(),
                cx,
            ));
        }
        Kind::Lesson => {
            let s = set.clone();
            pills.push(option_menu(
                "study-opt-medium",
                if o.lesson.audio {
                    t!("study-podcast")
                } else {
                    t!("study-lesson-video")
                },
                vec![
                    (t!("study-lesson-video-narrated"), !o.lesson.audio, false),
                    (t!("study-lesson-podcast-voices"), o.lesson.audio, true),
                ],
                move |audio, cx| s(Box::new(move |o| o.lesson.audio = audio), cx),
                refocus.clone(),
                cx,
            ));
        }
        Kind::Book => {
            let n = o.book.chapters;
            let word = |n: u8| {
                if n == 0 {
                    t!("study-chapters-any")
                } else {
                    t!("study-count-chapters", count = n)
                }
            };
            let s = set.clone();
            pills.push(option_menu(
                "study-opt-chapters",
                word(n),
                [0u8, 3, 5, 8, 12]
                    .into_iter()
                    .map(|c| (word(c), c == n, c))
                    .collect(),
                move |c, cx| s(Box::new(move |o| o.book.chapters = c), cx),
                refocus.clone(),
                cx,
            ));
        }
        _ => return None,
    }
    Some(
        h_flex()
            .id("study-options")
            .test_support()
            .gap(px(6.))
            .flex_wrap()
            .children(pills)
            .into_any_element(),
    )
}

/// An option with several values: a quiet button naming the current one, a menu of the rest.
fn option_menu<T: Clone + 'static>(
    id: &'static str,
    label: String,
    items: Vec<(String, bool, T)>,
    pick: impl Fn(T, &mut App) + Clone + 'static,
    refocus: Refocus,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    Button::new(id)
        .ghost()
        .small()
        .px(px(8.))
        .child(
            h_flex()
                .gap(px(4.))
                .text_size(px(text::LABEL))
                .text_color(theme.foreground)
                .child(label)
                .child(Icon::new(L::ChevronDown).size(px(12.)).text_color(muted)),
        )
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
            items
                .iter()
                .fold(menu.min_w(px(180.)), |menu, (word, on, v)| {
                    let (pick, v, refocus) = (pick.clone(), v.clone(), refocus.clone());
                    menu.item(PopupMenuItem::new(word.clone()).checked(*on).on_click(
                        move |_, window, cx| {
                            pick(v.clone(), cx);
                            refocus(window, cx)
                        },
                    ))
                })
        })
        .into_any_element()
}

/// An option that's on or off: words, filled and ticked when on (ink, never ember).
fn option_toggle(
    id: &'static str,
    label: String,
    tip: String,
    on: bool,
    flip: impl Fn(&mut App) + 'static,
    refocus: Refocus,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .test_support()
        .h(px(24.))
        .px(px(8.))
        .gap(px(6.))
        .rounded_control()
        .when(on, |el| el.bg(ui::chosen_place(cx)))
        .when(!on, |el| {
            el.hover(|s| {
                s.bg(theme.foreground.opacity(0.04))
                    .text_color(theme.foreground)
            })
        })
        .text_size(px(text::LABEL))
        .text_color(if on {
            theme.foreground
        } else {
            theme.muted_foreground
        })
        .cursor_pointer()
        .tip(tip)
        .when(on, |el| el.child(Icon::new(L::Check).size(px(12.))))
        .child(label)
        .on_click(move |_, window, cx| {
            flip(cx);
            refocus(window, cx)
        })
        .into_any_element()
}

/// A map's strength as a bar: solid, learning, new and due (ember) in proportion, its name and
/// the numbers beside it.
fn strength_row(title: &str, s: &Strength, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let fg = theme.foreground;
    // Out of every idea on the map: what's held fills it, new cards and ideas without cards are
    // the empty track, so a map nothing has been learnt of reads empty.
    let n = s.claims.max(s.with_cards).max(1) as f32;
    let seg = |count: usize, color: Hsla| div().h_full().w(relative(count as f32 / n)).bg(color);
    let mut words = vec![];
    if s.solid > 0 {
        words.push(t!("study-count-solid", count = s.solid));
    }
    if s.due > 0 {
        words.push(t!("study-count-due", count = s.due));
    }
    if s.learning > 0 {
        words.push(t!("study-count-learning", count = s.learning));
    }
    if s.new > 0 {
        words.push(t!("study-count-new", count = s.new));
    }
    if s.with_cards == 0 {
        words.push(t!("study-count-no-cards", count = s.claims));
    }
    h_flex()
        .gap(px(12.))
        .text_size(px(text::LABEL))
        .child(
            div()
                .w(px(180.))
                .flex_none()
                .truncate()
                .child(title.to_string()),
        )
        .child(
            h_flex()
                .flex_1()
                .h(px(6.))
                .rounded_full()
                .overflow_hidden()
                .bg(fg.opacity(0.06))
                .child(seg(s.solid, fg.opacity(0.75)))
                .child(seg(s.learning, fg.opacity(0.35)))
                .child(seg(s.due, crate::palette::needs_you(cx))),
        )
        .child(
            div()
                .w(px(200.))
                .flex_none()
                .truncate()
                .text_color(theme.muted_foreground)
                .child(words.join(" · ")),
        )
        .into_any_element()
}

/// What an empty tab will hold, in a sentence.
fn empty_note(id: &'static str, words: String, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id(id)
        .test_support()
        .w_full()
        .px(px(16.))
        .py(px(12.))
        .rounded(px(fluent::surface(radius::CARD)))
        .bg(theme.foreground.opacity(0.03))
        .text_size(px(text::BODY))
        .text_color(theme.muted_foreground)
        .child(words)
        .into_any_element()
}

/// "2026-12-04" → ("Fri", "4").
fn day_label(date: &str) -> (String, String) {
    let day = date
        .rsplit('-')
        .next()
        .and_then(|d| d.parse::<u32>().ok())
        .map(|d| d.to_string())
        .unwrap_or_default();
    let weekday = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(weekday_name)
        .unwrap_or_default();
    (weekday, day)
}

/// "Fri".
fn weekday_name(d: chrono::NaiveDate) -> String {
    t!("time-weekday", weekday = d.weekday().number_from_monday())
}

/// A task's due date as people say it ("Sat 6 Dec"); anything else as written.
fn due_label(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| {
            t!(
                "study-plan-date",
                weekday = weekday_name(d),
                day = d.day(),
                month = crate::time::month(d.month()).shown()
            )
        })
        .unwrap_or_else(|_| date.to_string())
}

fn entry_icon(kind: EntryKind) -> L {
    match kind {
        EntryKind::Summary => L::NotebookPen,
        EntryKind::Research => L::Search,
        EntryKind::Ideas => L::Lightbulb,
        EntryKind::Solve => L::SquareCheck,
        EntryKind::Saved => L::Bookmark,
        EntryKind::Quiz => L::ListChecks,
        EntryKind::Podcast => L::Headphones,
        EntryKind::Video => L::Video,
        EntryKind::Book => L::BookOpen,
    }
}

/// What a kind of session is called on screen; its titles hold the English one (`Kind::label`).
pub fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::Learn => t!("study-kind-learn"),
        Kind::Practice => t!("study-kind-practice"),
        Kind::Quiz => t!("study-kind-quiz"),
        Kind::Solve => t!("study-kind-solve"),
        Kind::Research => t!("study-kind-research"),
        Kind::Read => t!("study-kind-read"),
        Kind::Book => t!("study-kind-book"),
        Kind::Lesson => t!("study-kind-lesson"),
    }
}

/// What a kind of notebook entry is called on screen; its file holds the English one
/// (`EntryKind::label`).
fn entry_name(kind: EntryKind) -> String {
    match kind {
        EntryKind::Summary => t!("study-entry-summary"),
        EntryKind::Research => t!("study-kind-research"),
        EntryKind::Ideas => t!("study-entry-ideas"),
        EntryKind::Solve => t!("study-entry-solve"),
        EntryKind::Saved => t!("study-entry-saved"),
        EntryKind::Quiz => t!("study-kind-quiz"),
        EntryKind::Podcast => t!("study-podcast"),
        EntryKind::Video => t!("study-entry-video"),
        EntryKind::Book => t!("study-kind-book"),
    }
}

/// What a column of the plan is called on screen; `tasks.md` holds the English one
/// (`Column::label`).
fn column_name(column: Column) -> String {
    match column {
        Column::Todo => t!("study-plan-todo"),
        Column::Doing => t!("study-plan-doing"),
        Column::Done => t!("study-plan-done"),
    }
}

fn kind_icon(kind: Kind) -> L {
    match kind {
        Kind::Learn => L::GraduationCap,
        Kind::Practice => L::Repeat,
        Kind::Quiz => L::ListChecks,
        Kind::Solve => L::SquareFunction,
        Kind::Research => L::Search,
        Kind::Read => L::FileText,
        Kind::Book => L::BookOpen,
        Kind::Lesson => L::Video,
    }
}

/// The icon for a file by its kind: a picture, an archive, or a document.
fn file_icon(path: &Path) -> L {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "heic" | "webp" => L::Image,
        "zip" | "gz" | "tgz" | "tar" | "rar" | "7z" => L::Package,
        "md" | "txt" | "pdf" | "doc" | "docx" | "rtf" | "tex" => L::FileText,
        _ => L::File,
    }
}

/// `name` in at most `max` characters: the start and the end, with the middle let go.
fn middle(name: &str, max: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max {
        return name.to_string();
    }
    let tail = (max - 1) * 2 / 5;
    let head = max - 1 - tail;
    let start: String = chars[..head].iter().collect();
    let end: String = chars[chars.len() - tail..].iter().collect();
    format!("{}…{}", start.trim_end(), end.trim_start())
}

/// "820 B", "14 KB", "2.3 MB".
fn size_label(bytes: u64) -> String {
    const K: f64 = 1024.;
    let b = bytes as f64;
    if b < K {
        format!("{bytes} B")
    } else if b < K * K {
        format!("{:.0} KB", b / K)
    } else if b < K * K * K {
        format!("{:.1} MB", b / (K * K))
    } else {
        format!("{:.1} GB", b / (K * K * K))
    }
}

/// A chip the page lays out, findable by its id in tests and the shots harness.
type Chip = gpui_kit::base::ObservedElement<Stateful<Div>>;

/// A quiet button that adds something to the session: an icon and what it adds.
fn action_chip(id: &'static str, icon: L, label: String, cx: &App) -> Chip {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .test_support()
        .h(px(28.))
        .px(px(8.))
        .gap(px(6.))
        .rounded_control()
        .text_size(px(text::BODY))
        .text_color(theme.muted_foreground)
        .cursor_pointer()
        .hover(|s| {
            s.bg(theme.foreground.opacity(0.04))
                .text_color(theme.foreground)
        })
        .active(|s| s.bg(theme.foreground.opacity(0.08)))
        .child(
            Icon::new(icon)
                .size(px(14.))
                .text_color(theme.muted_foreground),
        )
        .child(label)
}

/// The square that says a file or map goes with the next session; its tick fades in.
fn tick_box(id: SharedString, on: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let accent = crate::palette::accent(cx);
    div()
        .size(px(16.))
        .rounded(px(radius::TAG))
        .border_1()
        .border_color(if on {
            accent
        } else {
            gpui_kit::component::face::mark(cx).rest.edge
        })
        .when(on, |el| el.bg(accent))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |el| {
            let tick = Icon::new(L::Check)
                .size(px(11.))
                .text_color(theme.background);
            el.child(if !crate::motion::enabled(cx) {
                tick.into_any_element()
            } else {
                let bg = theme.background;
                tick.with_animation(
                    SharedString::from(format!("{id}-tick")),
                    crate::motion::timed(TICK),
                    move |i, t| i.text_color(bg.opacity(t)),
                )
                .into_any_element()
            })
        })
        .into_any_element()
}

/// A file the session can take: its kind's icon, its name (middle let go), what it is, and the
/// tick that includes it.
fn file_card(id: SharedString, icon: L, name: String, meta: String, on: bool, cx: &App) -> Chip {
    let theme = cx.theme();
    let accent = crate::palette::accent(cx);
    h_flex()
        .id(id.clone())
        .test_support()
        .min_w_0()
        .h(px(56.))
        .px(px(12.))
        .gap(px(12.))
        .rounded(px(fluent::surface(radius::CARD)))
        .border_1()
        .border_color(if on {
            accent.opacity(0.55)
        } else {
            theme.foreground.opacity(0.08)
        })
        .when(on, |el| el.bg(accent.opacity(0.06)))
        .cursor_pointer()
        .hover(|s| s.bg(theme.list_hover))
        .child(
            Icon::new(icon)
                .size(px(16.))
                .text_color(theme.muted_foreground),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(div().truncate().text_size(px(text::BODY)).child(name))
                .child(
                    div()
                        .truncate()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(meta),
                ),
        )
        .child(tick_box(id, on, cx))
}

/// What the learner set for a session, for its bubble ("10 questions", "hard"): what the prompt's
/// own line says (`Options::line`), only what differs from the usual.
fn options_set(o: &study::Options, kind: Kind) -> Vec<String> {
    use study::Difficulty as D;
    let mut set = vec![];
    match kind {
        Kind::Quiz if o.quiz != study::QuizOptions::default() => {
            let q = &o.quiz;
            set.push(t!("study-count-questions", count = q.count));
            match q.difficulty {
                D::Auto => {}
                D::Easy => set.push(t!("study-intro-easy")),
                D::Medium => set.push(t!("study-intro-medium")),
                D::Hard => set.push(t!("study-intro-hard")),
            }
            let types: Vec<String> = q
                .types
                .iter()
                .filter_map(|k| {
                    Some(match k.as_str() {
                        "choice" => t!("study-intro-choice"),
                        "truefalse" => t!("study-intro-truefalse"),
                        "fill" => t!("study-intro-fill"),
                        "short" => t!("study-intro-short"),
                        "code" => t!("study-intro-code"),
                        "written" => t!("study-intro-written"),
                        _ => return None,
                    })
                })
                .collect();
            if !types.is_empty() {
                set.push(types.join(", "));
            }
            if q.mimic {
                set.push(t!("study-intro-mimic"));
            }
        }
        Kind::Research => {
            if o.research.ideas {
                set.push(t!("study-intro-ideas"));
            }
            if o.research.deep {
                set.push(t!("study-intro-deep"));
            }
        }
        Kind::Learn if o.learn.pages => set.push(t!("study-intro-pages")),
        Kind::Lesson if o.lesson.audio => set.push(t!("study-intro-audio")),
        Kind::Book if o.book.chapters > 0 => {
            set.push(t!("study-count-chapters", count = o.book.chapters));
        }
        _ => {}
    }
    set
}

/// A study session's first message in its thread: the kind, what was asked, and what came with
/// it, as chips (the instructions to the tutor stay out of sight).
pub fn intro_bubble(intro: &Intro, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| p.display().to_string())
    };
    let chip = |icon: L, label: String| {
        h_flex()
            .h(px(22.))
            .max_w(px(240.))
            .px(px(8.))
            .gap(px(6.))
            .rounded_control()
            .bg(theme.foreground.opacity(0.06))
            .text_size(px(text::LABEL))
            .text_color(muted)
            .child(Icon::new(icon).size(px(12.)).text_color(muted))
            .child(div().min_w_0().truncate().child(label))
            .into_any_element()
    };
    let map_dir = study::map_dir(&study::dir());
    let mut chips: Vec<AnyElement> = vec![];
    for f in &intro.with.files {
        let (icon, label) = if f.starts_with(&map_dir) {
            (L::Map, map_title(f))
        } else {
            (file_icon(f), middle(&name(f), 32))
        };
        chips.push(chip(icon, label));
    }
    for d in &intro.with.folders {
        chips.push(chip(L::FolderOpen, name(d)));
    }
    for l in &intro.with.links {
        let shown = l
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.")
            .trim_end_matches('/')
            .to_string();
        chips.push(chip(L::Link, shown));
    }
    let what = match (&intro.map, intro.kind) {
        (Some(m), Kind::Learn) => t!("study-intro-learn-on", map = map_title(m)),
        (Some(m), k) => t!("study-intro-on", kind = kind_name(k), map = map_title(m)),
        (None, k) => kind_name(k),
    };
    let what = std::iter::once(what)
        .chain(options_set(&intro.options, intro.kind))
        .collect::<Vec<_>>()
        .join(" · ");
    v_flex()
        .id("study-intro")
        .test_support()
        .gap(px(6.))
        .child(
            h_flex()
                .gap(px(6.))
                .text_size(px(text::LABEL))
                .text_color(muted)
                .child(
                    Icon::new(kind_icon(intro.kind))
                        .size(px(13.))
                        .text_color(muted),
                )
                .child(what),
        )
        .when(!intro.topic.is_empty(), |el| {
            el.child(div().child(intro.topic.clone()))
        })
        .when(!chips.is_empty(), |el| {
            el.child(h_flex().pt(px(2.)).gap(px(6.)).flex_wrap().children(chips))
        })
        .into_any_element()
}

/// What a field a question card sent is called on screen; the message holds the English one.
fn field_name(field: &str) -> String {
    match field {
        "Answer" => t!("study-sent-answer"),
        "Result" => t!("study-sent-result"),
        "Confidence" => t!("study-sent-confidence"),
        "Status" => t!("study-sent-status"),
        "Asking for" => t!("study-sent-asking"),
        "Working" => t!("study-sent-working"),
        other => other.to_string(),
    }
}

/// What a question card sent, in the learner's bubble: the card's label over its fields, each
/// value typeset as the answers are (Markdown and `$…$` maths: an option is the tutor's words,
/// maths and all). `ix` keys the fields' text views.
pub fn submission_bubble(
    sent: &study::Submission,
    ix: usize,
    size: Pixels,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let fields = sent
        .fields
        .iter()
        .enumerate()
        .filter(|(_, (k, v))| !(k == "Working" && v.trim() == "(none)"));
    v_flex()
        .id(("study-sent", ix))
        .test_support()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(text::LABEL))
                .text_color(muted)
                .child(sent.head.clone()),
        )
        .children(fields.map(|(i, (k, v))| {
            h_flex()
                .items_start()
                .gap(px(8.))
                .child(
                    div()
                        .flex_none()
                        .w(px(84.))
                        .pt(px(2.))
                        .text_size(px(text::LABEL))
                        .text_color(muted)
                        .child(field_name(k)),
                )
                .child(div().flex_1().min_w_0().child(crate::md::keyed(
                    SharedString::from(format!("study-sent-{ix}-{i}")),
                    v.clone(),
                    None,
                    None,
                    size,
                    false,
                    false,
                    None,
                    cx,
                )))
        }))
        .into_any_element()
}

/// A map's name from its file: "gradient-descent.md" → "Gradient descent" (the heading would
/// need a read on every frame; the name is enough for a chip).
fn map_title(path: &Path) -> String {
    let words = path
        .file_stem()
        .map(|s| s.to_string_lossy().replace(['-', '_'], " "))
        .unwrap_or_default();
    let mut chars = words.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A section's title, with a count beside it.
fn section_title(title: impl Into<SharedString>, count: Option<usize>, cx: &App) -> AnyElement {
    h_flex()
        .pb(px(8.))
        .gap(px(6.))
        .text_size(px(text::BODY))
        .child(div().font_medium().child(title.into()))
        .when_some(count.filter(|n| *n > 1), |el, n| {
            el.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(n.to_string()),
            )
        })
        .into_any_element()
}
