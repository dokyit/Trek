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

    fn label(self) -> &'static str {
        match self {
            Tab::Maps => "Maps",
            Tab::Sessions => "Sessions",
            Tab::Notebook => "Notebook",
            Tab::Books => "Books",
            Tab::Plan => "Plan",
            Tab::Progress => "Progress",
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
        let new_task = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Add a task, e.g. Past paper by Friday")
        });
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
            self.toast(format!("Couldn't switch learner: {e}"), cx);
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
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Their name"));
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
                        Err(e) => this.toast(format!("Couldn't add {name}: {e}"), cx),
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
            return self.toast(format!("Couldn't add it to the plan: {e}"), cx);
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
                        "Learners".into()
                    })
                    .tooltip("Who's studying: each learner has a study folder of their own")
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
                                PopupMenuItem::new("Add a learner…")
                                    .icon(L::UserPlus)
                                    .on_click(move |_, window, cx| {
                                        me2.update(cx, |this, cx| this.adding_learner(window, cx))
                                    }),
                            )
                            .when_some(about2, |menu, path| {
                                menu.item(
                                    PopupMenuItem::new(format!("About {name}"))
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
                    .child("Study"),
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
                    .label("Study folder")
                    .tooltip(
                        "Your maps, notebook, books, notes about you, and sources to learn from",
                    )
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
        let files = action_chip("study-add-files", L::Paperclip, "Files or folders", cx)
            .tip("Notes, PDFs, photos, problem sheets or a whole folder. Links can go in the text.")
            .on_click(move |_, window, cx| composer.update(cx, |c, cx| c.attach(window, cx)));
        let note = (!self.f.notes.is_empty()).then(|| {
            let notes = self.f.notes.clone();
            let me = cx.entity();
            let muted = theme.muted_foreground;
            // A menu needs a Button under it; drawn as the chips beside it are (a child, not
            // `.icon()` and `.label()`: the kit sizes those to the button).
            Button::new("study-add-note")
                .ghost()
                .h(px(32.))
                .px(px(12.))
                .rounded(px(fluent::control(radius::CONTROL)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .text_size(px(text::BODY))
                        .text_color(muted)
                        .child(Icon::new(L::NotebookPen).size(px(14.)).text_color(muted))
                        .child("A note"),
                )
                .tooltip("Give the tutor one of your Trek notes")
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
            action_chip("study-talk", L::Mic, "Talk", cx)
                .tip("Say it instead: your words go into the box above")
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
                    "Trek note".into(),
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
                        .child("From your study folder")
                        .when(included > 0, |el| {
                            el.child("·").child(
                                div()
                                    .text_color(theme.foreground)
                                    .child(format!("{included} included")),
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
                                        format!("{more} more")
                                    } else {
                                        "Fewer".to_string()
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
            parts.push(format!("{} new", c.new));
        }
        if c.missed > 0 {
            parts.push(format!("{} to retry", c.missed));
        }
        let line = if waiting == 0 {
            match self.f.next_review {
                Some(at) => format!(
                    "All done · more in {}",
                    study::review::interval_label((at - now_ms()).max(0))
                ),
                None => "All done for today".to_string(),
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
                .gap(px(14.))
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
                                .child("due"),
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
                                .child("Review"),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(if line.is_empty() {
                                    "Recall what you learned, just before you'd forget it".into()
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
                            .label("Review")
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
        let mut meta = vec![
            s.kind.label().to_string(),
            crate::time::relative(s.updated_at),
        ];
        if let Some(t) = s.map.and_then(|i| self.f.topics.get(i)) {
            meta.push(format!("{} on your map", plural(t.claims, "idea", "ideas")));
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
            .gap(px(14.))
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
                    .label("Continue")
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
                .child(section_title("Today", None, cx))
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
                                    .child(format!("On the plan today: {}", due_today.join(" · "))),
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
                0 => (*t, t.label().to_string()),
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
            return empty_note(
                "study-maps-empty",
                "Each Learn session leaves a map of what you learned: the ideas, what each rests on, \
                 and cards to recall them by. They show here.",
                cx,
            );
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
            .label("Map my notes")
            .tooltip("A Learn session that turns the notes and files you've ticked into a map")
            .on_click(cx.listener(|this, _, _, cx| {
                let picked = this.workspace.read(cx).study.picked.clone();
                if picked.is_empty() {
                    return this.toast(
                        "Tick the notes or files to map first, under the box above.".into(),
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
                    .child("Open a map to see how its ideas connect; tick one to build the next session on it")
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
        let mut facts = vec![plural(t.claims, "idea", "ideas")];
        match self.f.strengths.get(&slug) {
            Some(s) if s.with_cards > 0 => {
                if s.solid > 0 {
                    facts.push(format!("{} solid", s.solid));
                }
                if s.due > 0 {
                    facts.push(format!("{} due", s.due));
                }
                if s.new > 0 {
                    facts.push(format!("{} new", s.new));
                }
            }
            _ => facts.push(plural(t.links, "link", "links")),
        }
        if t.practiced > 0 {
            facts.push(format!("{} practised", t.practiced));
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
                            .tip("Build the next session on this map")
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
                            .label("Learn more")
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
                            .label("Practise")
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
                                .label("Review")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    review::open(&this.workspace, Some(deck.clone()), cx)
                                })),
                        )
                    }),
            )
            .tip("Open the map")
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
            return empty_note(
                "study-sessions-empty",
                "Each session opens as a thread in the sidebar and is listed here.",
                cx,
            );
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
                                s.kind.label(),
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
            return empty_note(
                "study-notebook-empty",
                "Session summaries, research reports, worked solutions and the answers you keep \
                 (Save to notebook, under any answer in a session) collect here.",
                cx,
            );
        }
        let kinds: Vec<EntryKind> = EntryKind::ALL
            .into_iter()
            .filter(|k| self.f.entries.iter().any(|e| e.kind == *k))
            .collect();
        let filter = self.notebook_kind;
        let me = cx.entity().downgrade();
        let chips = (kinds.len() > 1).then(|| {
            let mut options: Vec<(Option<EntryKind>, &'static str)> = vec![(None, "All")];
            options.extend(kinds.iter().map(|k| (Some(*k), k.label())));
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
                    .py(px(10.))
                    .gap(px(3.))
                    .cursor_pointer()
                    .hover(|st| st.bg(theme.list_hover))
                    .child(
                        h_flex()
                            .gap(px(10.))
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
                                        e.kind.label(),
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
            .gap(px(10.))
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
                .label("Write a book")
                .on_click(
                    cx.listener(|this, _, window, cx| this.pick_kind(Kind::Book, window, cx)),
                );
            return v_flex()
                .gap(px(12.))
                .items_start()
                .child(empty_note(
                    "study-books-empty",
                    "A Book session writes a book for you, a chapter at a time, with quizzes, \
                     flash cards and demos to work through. Say what it should teach and who it's for.",
                    cx,
                ))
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
                .p(px(14.))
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
                                .child(format!("{read} of {n} read")),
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
                        .child(div().font_medium().child(col.label()))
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
                    lines.push(plural(d.reviews_due as usize, "review due", "reviews due"));
                }
                if lines.is_empty() {
                    "Nothing planned".to_string()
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
            .label("Add to calendar")
            .tooltip("Save the plan and the days reviews fall due as a calendar file, and open it")
            .on_click(cx.listener(|this, _, _, cx| {
                let dir = study::dir();
                match tasks::write_ics(&dir, now_ms()) {
                    Ok(path) => {
                        crate::privacy::count_action("study-plan-ics");
                        cx.open_with_system(&path)
                    }
                    Err(e) => this.toast(format!("Couldn't write the calendar: {e}"), cx),
                }
            }));
        v_flex()
            .id("study-plan")
            .test_support()
            .w_full()
            .gap(px(20.))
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
                            .child("Next two weeks · dots are plans, numbers are reviews due")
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
            meta.push(format!("by {}", due_label(d)));
        }
        if let Some(m) = &t.map {
            meta.push(review::deck_title(m));
        }
        v_flex()
            .id(("study-task", i))
            .test_support()
            .group(group.clone())
            .p(px(10.))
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
                                        .tooltip(format!("Move to {}", c.label()))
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
                                        .tooltip(format!("Move to {}", c.label()))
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
                                    .tooltip("Remove")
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
        let tile = |label: &'static str, value: String| {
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
            .child(tile("day streak", streak.to_string()))
            .child(tile("reviews this week", week.to_string()))
            .child(tile("sessions this month", month.to_string()))
            .child(tile("ideas held solid", solid.to_string()));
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
            .gap(px(3.))
            .children(weeks.into_iter().map(|w| {
                v_flex().gap(px(3.)).children(w.iter().map(|d| {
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
            .label("Progress report")
            .tooltip("A page for a parent or teacher: what was studied, how well it's held, and what's next")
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
                    Err(e) => this.toast(format!("Couldn't write the report: {e}"), cx),
                }
            }));
        let about = Button::new("study-about")
            .ghost()
            .small()
            .icon(Icon::new(L::User))
            .label("About you")
            .tooltip("What the tutor knows about you: goals, background, how you learn, and a line for each session")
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
            .gap(px(20.))
            .child(tiles)
            .child(
                v_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child("Twelve weeks: sessions, reviews and problems each day"),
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
                                .child("How well each map is held"),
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
            .px(px(16.))
            .py(px(12.))
            .gap(px(12.))
            .rounded(px(fluent::surface(radius::CARD)))
            .bg(theme.foreground.opacity(0.03))
            .text_size(px(text::BODY))
            .text_color(theme.muted_foreground)
            .child(
                Icon::new(L::Map)
                    .size(px(14.))
                    .text_color(theme.muted_foreground),
            )
            .child(div().flex_1().min_w_0().child(
                "Learn starts from what you already know; Practice and Quiz test it; Solve, \
                 Research, Read, Book and Lesson make things to learn from. Each session opens as a \
                 thread in the sidebar and leaves a map of what you learned, with cards to review \
                 so it stays.",
            ))
            .into_any_element()
    }

    fn render_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
                .gap(px(14.))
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
                    .child("Study asks its questions in cards, and cards are off.")
                    .child(
                        Button::new("study-cards-settings")
                            .ghost()
                            .small()
                            .label("Turn on Interactive artifacts")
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
                .child("Study needs an agent that can read files, and none is signed in.")
                .child(
                    Button::new("study-agents-settings")
                        .ghost()
                        .small()
                        .label("Open Agents settings")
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
                    .pt(px(40.))
                    .pb(below)
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(COLUMN + 48.))
                            .mx_auto()
                            .gap(px(36.))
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
        StudyPage::Review { deck: None } => "Review".into(),
        StudyPage::Review { deck: Some(d) } => format!("Review · {}", review::deck_title(d)),
        StudyPage::Map { path } => map_title(path),
        StudyPage::Book { dir } => dir
            .file_name()
            .map(|n| review::deck_title(&n.to_string_lossy()))
            .unwrap_or_else(|| "Book".into()),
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
        (0, _) => format!("{} steps planned", t.of),
        (k, Some(label)) => format!("Step {k} of {} · {label}", t.of),
        (k, None) => format!("Step {k} of {}", t.of),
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
                .child(h_flex().w_full().gap(px(3.)).children(segments)),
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
                format!("{} questions", q.count),
                [5u8, 10, 15, 20]
                    .into_iter()
                    .map(|n| (format!("{n} questions"), n == q.count, n))
                    .collect(),
                move |n, cx| s(Box::new(move |o| o.quiz.count = n), cx),
                refocus.clone(),
                cx,
            ));
            use study::Difficulty as D;
            let word = |d: D| match d {
                D::Auto => "Any difficulty",
                D::Easy => "Easy",
                D::Medium => "Medium",
                D::Hard => "Hard",
            };
            let s = set.clone();
            pills.push(option_menu(
                "study-opt-difficulty",
                word(q.difficulty).to_string(),
                [D::Auto, D::Easy, D::Medium, D::Hard]
                    .into_iter()
                    .map(|d| (word(d).to_string(), d == q.difficulty, d))
                    .collect(),
                move |d, cx| s(Box::new(move |o| o.quiz.difficulty = d), cx),
                refocus.clone(),
                cx,
            ));
            const TYPES: [(&str, &str); 6] = [
                ("choice", "Multiple choice"),
                ("truefalse", "True or false"),
                ("fill", "Fill in the blank"),
                ("short", "Short answer"),
                ("code", "Code"),
                ("written", "Written"),
            ];
            let label = match q.types.len() {
                0 => "Mixed types".to_string(),
                1 => TYPES
                    .iter()
                    .find(|(k, _)| *k == q.types[0])
                    .map_or("1 type", |(_, w)| w)
                    .to_string(),
                n => format!("{n} types"),
            };
            let s = set.clone();
            pills.push(option_menu(
                "study-opt-types",
                label,
                TYPES
                    .iter()
                    .map(|(k, w)| (w.to_string(), q.types.iter().any(|t| t == k), k.to_string()))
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
                "Like a past paper",
                "Questions in the style of a past paper you attach, each labelled with what it's modelled on",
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
                "Ideas",
                "New ideas to pursue, each with why it's worth it, instead of a report",
                o.research.ideas,
                move |cx| s(Box::new(|o| o.research.ideas = !o.research.ideas), cx),
                refocus.clone(),
                cx,
            ));
            let s = set.clone();
            pills.push(option_toggle(
                "study-opt-deep",
                "Deeper",
                "More sub-topics and more sources, so it takes longer",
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
                "A page per idea",
                "An interactive page for each idea as well as the conversation",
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
                if o.lesson.audio { "Podcast" } else { "Video" }.to_string(),
                vec![
                    ("Narrated video".to_string(), !o.lesson.audio, false),
                    ("Two-voice podcast".to_string(), o.lesson.audio, true),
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
                    "Chapters: the tutor proposes".to_string()
                } else {
                    format!("{n} chapters")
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

/// An option with several values: a quiet pill naming the current one, a menu of the rest.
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
        .h(px(26.))
        .px(px(10.))
        .rounded(px(fluent::control(radius::CONTROL)))
        .border_1()
        .border_color(theme.foreground.opacity(0.1))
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

/// An option that's on or off: a quiet pill with a tick when on (ink, never ember).
fn option_toggle(
    id: &'static str,
    label: &'static str,
    tip: &'static str,
    on: bool,
    flip: impl Fn(&mut App) + 'static,
    refocus: Refocus,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .test_support()
        .h(px(26.))
        .px(px(10.))
        .gap(px(5.))
        .rounded_control()
        .border_1()
        .border_color(if on {
            theme.foreground.opacity(0.45)
        } else {
            theme.foreground.opacity(0.1)
        })
        .when(on, |el| el.bg(theme.foreground.opacity(0.06)))
        .text_size(px(text::LABEL))
        .text_color(if on {
            theme.foreground
        } else {
            theme.muted_foreground
        })
        .cursor_pointer()
        .hover(|s| s.text_color(theme.foreground))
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
        words.push(format!("{} solid", s.solid));
    }
    if s.due > 0 {
        words.push(format!("{} due", s.due));
    }
    if s.learning > 0 {
        words.push(format!("{} learning", s.learning));
    }
    if s.new > 0 {
        words.push(format!("{} new", s.new));
    }
    if s.with_cards == 0 {
        words.push(format!("{} ideas, no cards yet", s.claims));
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
fn empty_note(id: &'static str, words: &'static str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id(id)
        .test_support()
        .w_full()
        .px(px(16.))
        .py(px(14.))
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
        .map(|d| d.format("%a").to_string())
        .unwrap_or_default();
    (weekday, day)
}

/// A task's due date as people say it ("Sat 6 Dec"); anything else as written.
fn due_label(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| d.format("%a %-d %b").to_string())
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

/// A quiet pill that adds something to the session: an icon and what it adds.
fn action_chip(id: &'static str, icon: L, label: &'static str, cx: &App) -> Chip {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .test_support()
        .h(px(32.))
        .px(px(12.))
        .gap(px(8.))
        .rounded_control()
        .border_1()
        .border_color(theme.foreground.opacity(0.08))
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
            theme.foreground.opacity(0.25)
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
            .gap(px(5.))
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
        (Some(m), Kind::Learn) => format!("Learn · carrying on with {}", map_title(m)),
        (Some(m), k) => format!("{} · on {}", k.label(), map_title(m)),
        (None, k) => k.label().to_string(),
    };
    // What the learner set for it ("10 questions · hard"), as the options line says it.
    let what = match intro.options.line(intro.kind) {
        Some(line) => format!(
            "{what} · {}",
            line.trim_start_matches("Options: ").trim_end_matches('.')
        ),
        None => what,
    };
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
                        .child(k.clone()),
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
fn section_title(title: &'static str, count: Option<usize>, cx: &App) -> AnyElement {
    h_flex()
        .pb(px(8.))
        .gap(px(6.))
        .text_size(px(text::BODY))
        .child(div().font_medium().child(title))
        .when_some(count.filter(|n| *n > 1), |el, n| {
            el.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(n.to_string()),
            )
        })
        .into_any_element()
}

/// "1 idea", "12 ideas".
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
