//! Designs: a board of screens in the main pane, walked with the arrow keys (the files:
//! `trek_core::designs`). Screens come in from the Browser, or as pictures pasted and dropped.
//!
//! The board is painted, not laid out: its frames are pictures at places of their own
//! (`draw`), from copies made for the size they're shown at (`pics`). At rest it draws nothing.
//! The view moves by `go`, which knows where it will end, so the sharp copies for there are
//! being made while it's still on its way.

mod bring;
mod chat;
mod chrome;
pub(crate) mod draw;
mod export;
mod first;
mod float;
mod hand_over;
mod label;
pub mod live;
mod moment;
pub mod pane;
mod part;
mod pics;
mod real;
mod say;
mod style;
pub(crate) mod why;
mod work;
pub(crate) use work::is_waiting;

pub use bring::{Page, page_file};
pub use chrome::TitleWords;
#[cfg(feature = "shots")]
pub use export::As;
pub use say::floats;

use crate::composer::Composer;
use crate::workspace::{Route, Workspace, WorkspaceEvent};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use pics::{Pictures, Want};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};
use trek_core::designs::walk::{self, Dir, Walk};
use trek_core::designs::{self, Board, Frame, Kept};
use trek_i18n::{Said, said, t};

actions!(
    designs,
    [NextScreen, PreviousScreen, ExportScreens, CopyPage]
);

/// Tab is the board's while it has the keyboard: a key press alone would never reach it, as the
/// window binds Tab too.
pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("tab", NextScreen, Some("Designs")),
        // Trek's own elsewhere (a thread is settled, its folder copied): here they're the board's.
        KeyBinding::new("secondary-e", ExportScreens, Some("Designs")),
        KeyBinding::new("secondary-shift-c", CopyPage, Some("Designs")),
        KeyBinding::new("shift-tab", PreviousScreen, Some("Designs")),
    ]
}

/// What `e` says: Trek's own words as they are, anything else's in its own.
fn said_by(e: &anyhow::Error) -> Said {
    (e.downcast_ref::<Said>().cloned()).unwrap_or_else(|| e.to_string().into())
}

/// Whether `name` is still the one Trek gave, `said`, in whichever language it was in then.
fn is_called(name: &str, said: &Said) -> bool {
    said.everywhere().any(|given| given == name)
}

/// How long the view takes to get where it's going.
pub const GLIDE: Duration = Duration::from_millis(190);
/// The most of it one frame takes. The display wakes up when the view starts to move, and may be
/// two frames late then: the glide waits for it rather than hop.
const STRIDE: Duration = Duration::from_millis(25);
/// The view counts as at rest this long after the last wheel or pinch step.
const SETTLE: Duration = Duration::from_millis(90);
/// While it's panned, what came into view is made sharp this often.
const ON_THE_WAY: Duration = Duration::from_millis(120);
const MIN_ZOOM: f32 = 0.03;
const MAX_ZOOM: f32 = 4.;
/// How far ⌥ and an arrow move a frame, and how far an arrow reads on down a long page.
const NUDGE: f32 = 40.;
const READ_ON: f32 = 90.;
/// How far the pointer goes with the button down before it's dragging.
const DRAG: f32 = 4.;
const UNDO_STEPS: usize = 100;

/// Room kept clear round what the view is fitted to, in points: top, right, bottom, left.
type Pad = [f32; 4];
/// The whole board: its first row's names clear of the tools, its last of the box.
const WHOLE: Pad = [54., 26., 96., 26.];
/// One frame, open.
const OPEN: Pad = [48., 60., 84., 60.];
/// A frame walked to is brought at least this far inside: clear of what can be done with it,
/// which stands over it, and of the box.
const INSIDE: Pad = [50., 24., 104., 24.];

/// Where the view is: the board's point at the pane's corner, and the zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cam {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A rectangle of the board: x, y, width, height.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Area {
    fn of(f: &Frame) -> Area {
        Area {
            x: f.x,
            y: f.y,
            w: f.w,
            h: f.h,
        }
    }

    fn round<'a>(frames: impl IntoIterator<Item = &'a Frame>) -> Option<Area> {
        frames.into_iter().map(Area::of).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Area {
                x,
                y,
                w: (a.x + a.w).max(b.x + b.w) - x,
                h: (a.y + a.h).max(b.y + b.h) - y,
            }
        })
    }
}

impl Cam {
    /// `area` whole in `room`, `pad` clear round it and no larger than `most`.
    fn fit(area: Area, room: (f32, f32), [t, r, b, l]: Pad, most: f32) -> Cam {
        let (w, h) = ((room.0 - l - r).max(40.), (room.1 - t - b).max(40.));
        let z = (w / area.w).min(h / area.h).min(most).max(MIN_ZOOM);
        Cam {
            z,
            x: area.x + area.w / 2. - (l + w / 2.) / z,
            y: area.y + area.h / 2. - (t + h / 2.) / z,
        }
    }

    /// Close up on one frame, with its neighbours cut by the pane's edges: two thirds of the
    /// pane's width for a page, a little more of its height for a phone's.
    fn close(area: Area, room: (f32, f32)) -> Cam {
        let z = (room.0 * 0.69 / area.w)
            .min(room.1 * 0.717 / area.h)
            // A long page is read from its top, not shrunk to a ribbon.
            .max((room.0 * 0.4 / area.w).min(0.66))
            .min(1.);
        let mut cam = Cam {
            z,
            x: area.x + area.w / 2. - room.0 / 2. / z,
            y: area.y + area.h / 2. - (room.1 - 90.) / 2. / z,
        };
        cam.y = cam.y.min(area.y - INSIDE[0] / z);
        cam
    }

    /// The least this has to move for `area` to be inside: an axis it's already on stays, and
    /// one it isn't is centred, so what lies beyond the frame can be seen too.
    fn reveal(self, area: Area, room: (f32, f32)) -> Cam {
        let [t, r, b, l] = INSIDE;
        let (x, y) = ((area.x - self.x) * self.z, (area.y - self.y) * self.z);
        let (w, h) = (area.w * self.z, area.h * self.z);
        let mut to = self;
        if x < l || x + w > room.0 - r {
            to.x = area.x + area.w / 2. - room.0 / 2. / self.z;
        }
        if h > room.1 - t - b {
            // Taller than the pane: from its top.
            to.y = area.y - t / self.z;
        } else if y < t || y + h > room.1 - b {
            to.y = area.y + area.h / 2. - (t + (room.1 - t - b) / 2.) / self.z;
        }
        to
    }

    /// `area` still whole in a pane that was `was` and is `room` now: no closer than it has to be
    /// for that, and only if it was whole before. Someone who went in close stays there.
    fn narrowed(self, area: Area, was: (f32, f32), room: (f32, f32)) -> Cam {
        let wide = |room: (f32, f32)| room.0 - INSIDE[1] - INSIDE[3] + 0.5;
        let w = area.w * self.z;
        if w > wide(room) && w <= wide(was) {
            return Cam::fit(area, room, INSIDE, self.z);
        }
        self.reveal(area, room)
    }

    /// Zoomed by `k`, with the point `at` of the pane staying where it is.
    fn zoomed(self, k: f32, at: (f32, f32)) -> Cam {
        let z = (self.z * k).clamp(MIN_ZOOM, MAX_ZOOM);
        Cam {
            z,
            x: self.x + at.0 / self.z - at.0 / z,
            y: self.y + at.1 / self.z - at.1 / z,
        }
    }

    /// Part of the way, `k` of 1, from here to `to`: the middle of the pane goes in a straight
    /// line and the zoom by even steps.
    fn towards(self, to: Cam, k: f32, room: (f32, f32)) -> Cam {
        let mid = |c: Cam| (c.x + room.0 / 2. / c.z, c.y + room.1 / 2. / c.z);
        let (a, b) = (mid(self), mid(to));
        let z = self.z * (to.z / self.z).powf(k);
        Cam {
            z,
            x: a.0 + (b.0 - a.0) * k - room.0 / 2. / z,
            y: a.1 + (b.1 - a.1) * k - room.1 / 2. / z,
        }
    }

    /// The part of the board that's in the pane.
    fn sees(self, room: (f32, f32)) -> Area {
        Area {
            x: self.x,
            y: self.y,
            w: room.0 / self.z,
            h: room.1 / self.z,
        }
    }
}

struct Glide {
    from: Cam,
    to: Cam,
    /// How far along it was, and when.
    gone: Duration,
    at: Instant,
}

/// The board as it was, to go back to: what's undone is what the person did to it.
struct Was {
    board: Board,
    style: Option<trek_core::designs::style::Learned>,
    picked: Vec<String>,
    /// Steps with one key, one after the other, are one to undo (⌥→ held down).
    key: Option<String>,
}

enum Drag {
    /// The board under the pointer, from here.
    Board { at: Point<Pixels>, cam: Cam },
    /// The same with the hand, which only ever does that.
    Held { at: Point<Pixels>, cam: Cam },
    /// The picked frames: where each was, and whether they've started to move.
    Frames {
        at: Point<Pixels>,
        from: Vec<(String, f32, f32)>,
        moved: bool,
        /// By the name of their group: let go of where it was, they all stay picked.
        by_name: bool,
    },
}

/// What the strip at the bottom asks for, in place of what it offers.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Asking {
    Find,
    NameBoard,
    NameFrame,
    /// What the picked pages belong to, together.
    NameGroup,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum MenuOf {
    /// What can be done with the picked frame.
    Frame,
    /// Where it's built: the project, and in its folder or a worktree.
    Project,
    Where,
    /// What the agent that builds it may do unasked.
    Access,
    New,
    Zoom,
    Boards,
    Archived,
    /// What the picked screens, or the whole board, are to become.
    Export,
}

/// A key this soon after words were sent, or after another such, was meant for the box.
const TYPES_ON: Duration = Duration::from_millis(700);

/// How much of a glide, at the motion scale, `gone` is: 1 and over is all of it.
fn part_of_glide(gone: Duration) -> f32 {
    let all = crate::motion::scaled(GLIDE).as_secs_f32();
    if all > 0. {
        gone.as_secs_f32() / all
    } else {
        1.
    }
}

/// Windows' screen readers say an element's place among the others themselves. The Mac's isn't told
/// it, and Linux' leaves it out: there it's among the words.
const PLACE_IS_SAID: bool = cfg!(windows);

/// The screen the keyboard came to, for a screen reader.
struct Came {
    id: String,
    /// What was to be said of it then.
    words: String,
    /// And once it was come to and seen.
    since: String,
}

pub struct DesignsView {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    /// The board on screen; none before the page is first shown, or when it can't be read.
    kept: Option<Kept>,
    /// Why there's no board, in words.
    trouble: Option<Said>,
    /// The picked frames, the one with the keyboard last.
    picked: Vec<String>,
    walk: Option<Walk>,
    /// The frames an arrow would go to, and which arrow.
    near: HashMap<String, Dir>,
    cam: Cam,
    glide: Option<Glide>,
    /// The pane as last laid out, in points, and the window's scale.
    room: (f32, f32),
    corner: Point<Pixels>,
    scale: f32,
    /// Show the first frame as soon as the pane's size is known.
    arrive: bool,
    /// One frame is open: where the view goes back to.
    open: Option<Cam>,
    /// Since when a frame opened or closed, while the others fade.
    fading: Option<Instant>,
    pics: Pictures,
    settle: Option<Task<()>>,
    /// When sharp copies were last asked for.
    sharpened: Instant,
    undo: Vec<Was>,
    redo: Vec<Was>,
    dirty: bool,
    saving: Option<Task<()>>,
    drag: Option<Drag>,
    /// The button went down beside the open frame.
    beside: bool,
    asking: Option<Asking>,
    /// The frame `Asking::NameFrame` names, whatever is picked meanwhile.
    naming: Vec<String>,
    /// What stood in the field when it was asked for.
    asked_with: String,
    input: Entity<InputState>,
    menu: Option<(MenuOf, usize)>,
    menu_scroll: ScrollHandle,
    /// What's exported is the whole board, not what's picked.
    export_all: bool,
    /// The menu's row is to be scrolled into sight: the arrows went there, not the wheel.
    menu_sees: bool,
    /// The boards there are, read when their menu opens.
    boards: Vec<Kept>,
    sheet: bool,
    /// The strip offers what to take of the page in the Browser.
    from_browser: bool,
    /// How much of the page is being taken, until it's here or the task is dropped.
    taking: Option<(crate::panels::browser::bring::Take, Task<()>)>,
    /// What a screen reader is told of.
    said: SharedString,
    /// What was said last is which screen the keyboard came to. With the keyboard on the board, the
    /// screen has a screen reader's focus and says so itself (`here`), and once is enough.
    arrived: bool,
    /// How the screen the keyboard came to last was then.
    came: Option<Came>,
    /// Pictures and pages on their way in, the one being read first.
    coming: VecDeque<bring::Coming>,
    /// Pages to be pictured, each for the board in `.1`, and the one that's running for it.
    html: VecDeque<(std::path::PathBuf, std::path::PathBuf)>,
    picturing: Option<Task<()>>,
    /// The open frame's page, running, and what starts and hears it, by its frame.
    live: Option<live::Live>,
    running: Option<(String, Task<()>)>,
    /// The open frame's page that isn't running, and why.
    ended: Option<(String, String)>,
    style: style::Style,
    /// Agents at work on pages, of this board and of others.
    jobs: Vec<work::Job>,
    /// Who did what's on a frame last.
    did: HashMap<String, SharedString>,
    /// The takes of one page, in place of the board.
    choosing: Option<work::Choosing>,
    /// The parts of the open page, one of them to be changed alone.
    pointing: Option<part::Pointing>,
    /// The board's message box, once it was shown (`say::composer`).
    composer: Option<Entity<Composer>>,
    /// What was asked on this board, and whose thread the panel shows instead of the board's.
    chat: trek_core::designs::chat::Chat,
    chat_at: Option<String>,
    /// The panel has the message box now, not the board's foot; when that last changed.
    chat_open: bool,
    kept_in_view: Option<Instant>,
    /// The view before the chat came, and as its coming left it: closing goes back, if that's
    /// where it still is.
    before_chat: Option<(Cam, Cam)>,
    /// The board that was opened is empty: the box has the keyboard, as there's nothing to walk.
    greets: bool,
    /// The choice of agent and model is to open at the box.
    picks_model: bool,
    /// Where what hangs under the picked frame was drawn last, in the window.
    hung: Option<Bounds<Pixels>>,
    /// Trek has just asked which site a request is about: the answer goes in the box.
    asks_which: bool,
    /// The board was empty when it was last drawn, and what of its beginnings has the keyboard.
    blank: bool,
    starter: Option<usize>,
    chat_back: Option<Cam>,
    /// What's picked is about to be handed over to be built.
    building: Option<hand_over::Building>,
    /// Something of a board couldn't be saved, and nobody has been told.
    unsaid: Option<Said>,
    /// When words were last sent from the message box, or typed on after that (`typed_on`).
    went: Option<Instant>,
    built_in: Option<std::path::PathBuf>,
    /// The list of pages, and how it is.
    pages: Entity<float::Pages>,
    list: float::List,
    /// The hand is taken, to move the view with; and it's so for as long as Space is held.
    hand: bool,
    held_hand: bool,
    /// The groups' names as they were last drawn, and where: a press on one picks its pages.
    group_names: Vec<(String, Bounds<Pixels>)>,
    /// Where the board's name begins in the title bar: its menu hangs from there.
    pub name_at: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// Where the board was hit in the frame on screen: what covers it covers a running page.
    hit: Option<Hitbox>,
    /// A running page asks for one more frame every other one, so that `hit` is never old.
    asked: bool,
    _subscriptions: Vec<Subscription>,
}

impl DesignsView {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let pages = {
            let (this, input) = (cx.entity().downgrade(), input.clone());
            cx.new(|cx| float::Pages::new(this, input, cx))
        };
        cx.on_app_quit(|this: &mut Self, _| {
            let _ = this.flush();
            async {}
        })
        .detach();
        cx.on_release(|this: &mut Self, cx| {
            let _ = this.flush();
            // Its window is closed: nobody looks at what those threads make until it's back.
            (this.workspace).update(cx, |ws, _| ws.board_works(vec![]));
        })
        .detach();
        let focus = cx.focus_handle();
        let subscriptions = vec![
            cx.subscribe_in(
                &workspace,
                window,
                |this, _, event: &WorkspaceEvent, window, cx| {
                    let WorkspaceEvent::DesignAsked { text, images } = event else {
                        return;
                    };
                    if this.asked_for(text.clone(), images.clone(), cx) {
                        // In the panel one goes on writing, as in any thread.
                        if !this.chat_open {
                            this.focus.focus(window, cx);
                        }
                    } else if let Some(composer) = &this.composer {
                        composer.update(cx, |c, cx| c.not_sent(text, images, window, cx));
                    }
                },
            ),
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::Change = event {
                    this.typed(window, cx)
                }
            }),
            // Space let go of in another app isn't heard of here.
            cx.observe_window_activation(window, |this, _, cx| {
                if std::mem::take(&mut this.held_hand) {
                    cx.notify();
                }
            }),
            // Nor in a field beside the board.
            cx.on_focus_out(&focus, window, |this, _, _, cx| {
                if std::mem::take(&mut this.held_hand) {
                    cx.notify();
                }
            }),
            // Left for another page: the pictures go, and come back with the board.
            cx.observe(&workspace, |this, _, cx| {
                let shown = this.shown(cx);
                if !shown {
                    this.live = None;
                    this.running = None;
                }
                if !shown && !this.pics.held.is_empty() {
                    this.pics.clear();
                    this.let_go(cx);
                }
            }),
        ];
        DesignsView {
            workspace,
            focus,
            kept: None,
            trouble: None,
            picked: vec![],
            walk: None,
            near: HashMap::new(),
            cam: Cam {
                x: 0.,
                y: 0.,
                z: 1.,
            },
            glide: None,
            room: (0., 0.),
            corner: Point::default(),
            scale: 1.,
            arrive: true,
            open: None,
            fading: None,
            pics: Pictures::default(),
            settle: None,
            sharpened: Instant::now(),
            undo: vec![],
            redo: vec![],
            dirty: false,
            saving: None,
            drag: None,
            beside: false,
            asking: None,
            naming: vec![],
            asked_with: String::new(),
            input,
            menu: None,
            menu_scroll: ScrollHandle::new(),
            export_all: false,
            menu_sees: false,
            boards: vec![],
            sheet: false,
            from_browser: false,
            taking: None,
            said: SharedString::default(),
            arrived: false,
            came: None,
            coming: VecDeque::new(),
            html: VecDeque::new(),
            picturing: None,
            live: None,
            running: None,
            ended: None,
            style: style::Style::default(),
            jobs: vec![],
            did: HashMap::new(),
            choosing: None,
            pointing: None,
            composer: None,
            chat: Default::default(),
            chat_at: None,
            chat_open: false,
            kept_in_view: None,
            before_chat: None,
            greets: false,
            picks_model: false,
            asks_which: false,
            hung: None,
            blank: false,
            starter: None,
            chat_back: None,
            building: None,
            unsaid: None,
            went: None,
            built_in: None,
            pages,
            list: float::List::default(),
            hand: false,
            held_hand: false,
            group_names: vec![],
            name_at: Default::default(),
            hit: None,
            asked: false,
            _subscriptions: subscriptions,
        }
    }

    /// The board is what the main window shows.
    fn shown(&self, cx: &App) -> bool {
        let ws = self.workspace.read(cx);
        ws.route == Route::Designs && !ws.ide()
    }

    /// The board has the keyboard, or its box where there's nothing to walk.
    pub fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.is_blank() {
            true => self.write(window, cx),
            false => self.focus.focus(window, cx),
        }
    }

    /// The frames on screen: the board's, or the takes there are to choose from.
    fn frames(&self) -> &[Frame] {
        if let Some(choosing) = &self.choosing {
            return &choosing.takes;
        }
        self.kept.as_ref().map_or(&[], |k| &k.board.frames)
    }

    fn frame(&self, id: &str) -> Option<&Frame> {
        self.frames().iter().find(|f| f.id == id)
    }

    /// The frame with the keyboard.
    fn at(&self) -> Option<&Frame> {
        self.picked.last().and_then(|id| self.frame(id))
    }

    /// The row the arrows are at in the open menu.
    pub fn menu_row(&self) -> Option<usize> {
        self.menu.map(|(_, at)| at)
    }

    /// What's picked, by name, the one with the keyboard last.
    pub fn picked_names(&self) -> Vec<String> {
        (self.picked.iter())
            .filter_map(|id| self.frame(id))
            .map(|f| f.name.clone())
            .collect()
    }

    pub fn board_name(&self) -> SharedString {
        (self.kept.as_ref()).map_or("Designs".into(), |k| k.board.name.clone().into())
    }

    // ───────────────────────────── the board ─────────────────────────────

    /// The page is being shown: a board is on it, with its pictures on their way.
    fn wake(&mut self, cx: &mut Context<Self>) {
        if self.kept.is_none() && self.trouble.is_none() {
            let dir = designs::designs_dir();
            let last = std::fs::read_to_string(dir.join("last")).unwrap_or_default();
            let mut boards = designs::list_in(&dir);
            let at =
                (boards.iter()).position(|b| b.dir.file_name().is_some_and(|n| n == last.trim()));
            // The one that was open is there and can't be: not passed over in silence.
            if at.is_none()
                && !last.trim().is_empty()
                && let Err(why) = designs::open(&dir.join(last.trim()))
                && dir.join(last.trim()).join("board.json").exists()
            {
                self.tell(
                    t!(
                        "designs-not-opened-named",
                        board = last.trim(),
                        why = said_by(&why).shown()
                    ),
                    cx,
                );
            }
            let at = at.unwrap_or(0);
            match (at < boards.len()).then(|| boards.swap_remove(at)) {
                Some(kept) => self.show(kept, cx),
                None => self.new_board(&first::unnamed().shown(), cx),
            }
        }
        // Drawn once more as it leaves, it stays let go of.
        if self.pics.held.is_empty() && !self.frames().is_empty() && self.shown(cx) {
            self.read_pictures(cx);
            self.run_open(cx);
        }
    }

    pub(crate) fn new_board(&mut self, name: &str, cx: &mut Context<Self>) {
        match designs::create_in(&designs::designs_dir(), name) {
            Ok(kept) => self.show(kept, cx),
            Err(why) => {
                self.trouble = Some(said!("designs-not-made", why = said_by(&why)));
                cx.notify();
            }
        }
    }

    /// Go to the board in `dir`: the open one stays as it is, its undo with it.
    fn go_to(&mut self, dir: &std::path::Path, cx: &mut Context<Self>) {
        if self.kept.as_ref().is_some_and(|k| k.dir == dir) {
            return;
        }
        match designs::open(dir) {
            Ok(kept) => self.show(kept, cx),
            Err(why) => self.tell(t!("designs-not-opened", why = said_by(&why).shown()), cx),
        }
    }

    pub fn show(&mut self, kept: Kept, cx: &mut Context<Self>) {
        if let Err(why) = self.flush() {
            // Left now, what was done to it would be lost.
            return self.tell(t!("designs-not-saved", why = said_by(&why).shown()), cx);
        }
        if let Some(name) = kept.dir.file_name() {
            let last = designs::designs_dir().join("last");
            let _ = std::fs::write(last, name.to_string_lossy().as_bytes());
        }
        self.pics.clear();
        self.let_go(cx);
        self.trouble = None;
        self.greets = kept.board.frames.is_empty();
        self.picked = (walk::reading(&kept.board.frames).into_iter())
            .take(1)
            .collect();
        self.said = t!(
            "designs-board-screens",
            board = &kept.board.name,
            count = kept.board.frames.len()
        )
        .into();
        self.chat = trek_core::designs::chat::Chat::open(&kept.dir);
        // A page that waits for a yes is what one comes back for.
        let waits = self.chat.notes.iter().rev().find_map(|n| {
            let wrong = n.left.as_ref()?.wrong.as_ref()?;
            let on = n.frames.iter().find(|id| kept.board.frame(id).is_some());
            on.filter(|_| wrong.fault.waits()).cloned()
        });
        if let Some(id) = waits {
            self.picked = vec![id];
        }
        self.chat_at = None;
        self.kept = Some(kept);
        self.show_chat(cx);
        self.read_style(cx);
        self.choosing = None;
        self.pointing = None;
        self.building = None;
        self.walk = None;
        self.open = None;
        self.glide = None;
        self.undo.clear();
        self.redo.clear();
        self.list.other_board();
        self.held_hand = false;
        self.arrive = true;
        self.clear_unmade(cx);
        self.note_cut_off(cx);
        self.tidy(cx);
        self.changed(cx);
        self.read_pictures(cx);
    }

    /// Clear the steps that the pages of the open board were drawn in, off the main thread.
    fn tidy(&self, cx: &mut Context<Self>) {
        let Some(kept) = &self.kept else { return };
        let undo = self.undo.iter().chain(&self.redo).map(|w| &w.board);
        let boards = std::iter::once(&kept.board).chain(undo);
        let jobs = self.jobs.iter();
        let in_use: HashSet<String> = (boards.flat_map(|b| b.ids()))
            .chain(jobs.flat_map(|j| std::iter::once(&j.frame).chain(j.here.iter().flatten())))
            .cloned()
            .collect();
        let dir = kept.dir.clone();
        cx.background_spawn(async move {
            // A board that nothing was brought to has no frames to go through.
            if !dir.join("frames").exists() {
                return;
            }
            if let Err(why) = designs::tidy::tidy(&dir, &in_use, designs::tidy::LEFT_FOR) {
                tracing::warn!("board {}: {why}", dir.display());
            }
        })
        .detach();
    }

    /// The frames or what's picked of them changed.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let there: HashSet<String> = self.frames().iter().map(|f| f.id.clone()).collect();
        self.picked.retain(|id| there.contains(id));
        self.near = match self.picked.last() {
            Some(id) if self.picked.len() == 1 => {
                walk::reachable(self.frames(), id, self.walk.as_ref())
            }
            _ => HashMap::new(),
        };
        if self.picked.is_empty() {
            self.building = None;
        }
        self.follow_pointing(cx);
        self.run_open(cx);
        self.drop_jobs(cx);
        if let Some(words) = self.unsaid.take() {
            self.tell(words.shown().into_owned(), cx);
        }
        cx.notify();
    }

    /// Before the board is changed: what to go back to. `key`: joins the step before of the
    /// same key.
    fn step(&mut self, key: Option<String>) {
        let Some(kept) = &self.kept else { return };
        let joins = key.is_some() && self.undo.last().is_some_and(|w| w.key == key);
        if !joins {
            self.undo.push(Was {
                board: kept.board.clone(),
                style: self.style.learned.clone(),
                picked: self.picked.clone(),
                key,
            });
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }

    fn undo(&mut self, back: bool, cx: &mut Context<Self>) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(was) = from.pop() else {
            let words = match back {
                true => t!("designs-nothing-to-undo"),
                false => t!("designs-nothing-to-redo"),
            };
            return self.say(words, cx);
        };
        // A change that's still being made: going back to before it stops it.
        let asked = (was.key.as_deref().filter(|_| back)).and_then(work::asked_by);
        let Some(kept) = &mut self.kept else { return };
        let before = std::mem::replace(&mut kept.board, was.board);
        // Undo goes to what it changed: what's there again or has moved, else what was picked.
        let changed: Vec<String> = (kept.board.frames.iter())
            .filter(|f| before.frame(&f.id) != Some(f))
            .map(|f| f.id.clone())
            .collect();
        to.push(Was {
            board: before,
            style: self.style.learned.clone(),
            picked: std::mem::replace(
                &mut self.picked,
                if changed.is_empty() {
                    was.picked
                } else {
                    changed
                },
            ),
            key: was.key,
        });
        self.style_was(was.style, cx);
        if let Some(job) = asked {
            self.stop_job(&job, cx);
        }
        self.walk = None;
        self.changed(cx);
        if self.picked.is_empty() {
            self.pick_first(cx);
        }
        self.read_pictures(cx);
        self.save(cx);
        self.follow(cx);
        let words = match back {
            true => t!("designs-undone"),
            false => t!("designs-redone"),
        };
        self.say(words, cx);
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        if self.saving.is_some() {
            return;
        }
        self.saving = Some(cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, _| {
                    let next = this.dirty.then(|| this.kept.clone()).flatten();
                    let next = next.map(designs::Save::of);
                    this.dirty = false;
                    if next.is_none() {
                        this.saving = None;
                    }
                    next
                });
                let Ok(Some(save)) = next else { return };
                let saved = cx.background_spawn(async move { save.write() }).await;
                if let Err(why) = saved {
                    let _ = this.update(cx, |this, cx| {
                        this.dirty = true;
                        this.saving = None;
                        this.tell(t!("designs-not-saved", why = said_by(&why).shown()), cx);
                    });
                    return;
                }
            }
        }));
    }

    /// Save what isn't yet, now. One that's being written is written again, after it or in its
    /// place (`designs::Save`).
    fn flush(&mut self) -> anyhow::Result<()> {
        if let Some(kept) = &self.kept {
            (self.style.flush(&kept.dir))
                .inspect_err(|why| tracing::warn!("style of {}: {why}", kept.dir.display()))?;
        }
        let pending = self.saving.take().is_some() || self.dirty;
        if let Some(kept) = self.kept.as_ref().filter(|_| pending) {
            self.dirty = true;
            designs::save(kept)
                .inspect_err(|why| tracing::warn!("board {}: {why}", kept.dir.display()))?;
        }
        self.dirty = false;
        Ok(())
    }

    fn say(&mut self, words: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.said = words.into();
        self.arrived = false;
        cx.notify();
    }

    /// Say it on screen too.
    fn tell(&mut self, words: impl Into<SharedString>, cx: &mut Context<Self>) {
        let words = words.into();
        self.say(words.clone(), cx);
        self.workspace.update(cx, |_, cx| {
            cx.emit(crate::workspace::WorkspaceEvent::Toast {
                message: words.to_string(),
                undo: None,
            })
        });
    }

    // ───────────────────────────── the pictures ─────────────────────────────

    /// Have every frame's small copy read, the ones nearest first.
    fn read_pictures(&mut self, cx: &mut Context<Self>) {
        let mid = {
            let seen = self.cam.sees(self.room);
            (seen.x + seen.w / 2., seen.y + seen.h / 2.)
        };
        let mut ids: Vec<(f32, String)> = (self.frames().iter())
            .map(|f| {
                let (dx, dy) = (f.x + f.w / 2. - mid.0, f.y + f.h / 2. - mid.1);
                (dx * dx + dy * dy, f.id.clone())
            })
            .collect();
        ids.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A place kept for a take has none yet.
        let mut ids: Vec<String> = (ids.into_iter().map(|(_, id)| id))
            .filter(|id| !work::is_waiting(id))
            .collect();
        // Among takes the board's own stay, to go back to; on the board, those takes that the
        // box shows small.
        let board = self.kept.iter().flat_map(|k| &k.board.frames);
        match self.choosing {
            Some(_) => ids.extend(board.map(|f| f.id.clone())),
            None => ids.extend(
                board
                    .filter(|f| f.fresh)
                    .flat_map(|f| f.takes.iter().map(|t| t.id.clone())),
            ),
        }
        self.pics.show(&ids);
        self.work(cx);
        self.sharpen(self.cam, cx);
    }

    /// Have sharp copies made for the view at `cam`: what's on screen there, then what one
    /// arrow would bring.
    fn sharpen(&mut self, cam: Cam, cx: &mut Context<Self>) {
        if self.room.0 <= 0. {
            return;
        }
        self.sharpened = Instant::now();
        let wants = self.wants(cam);
        self.pics.want(wants);
        self.work(cx);
    }

    fn wants(&self, cam: Cam) -> Vec<Want> {
        let mut wants: Vec<Want> = vec![];
        let mut add = |f: &Frame, seen: Area| {
            let pixels = (self.pics.held.get(&f.id))
                .and_then(|h| h.pixels)
                .unwrap_or((
                    (f.w * self.scale).round() as u32,
                    (f.h * self.scale).round() as u32,
                ));
            let width = ((f.w * cam.z * self.scale).round() as u32)
                .min(pixels.0)
                .min(pics::WIDEST);
            let small = designs::SMALL_PX as f32 / pixels.0.max(pixels.1) as f32;
            if width as f32 <= pixels.0 as f32 * small || wants.iter().any(|w| w.id == f.id) {
                return;
            }
            // The rows in view, and half a pane more either way for reading on.
            let height = pics::height_at(pixels, width) as f32;
            let row = |y: f32| ((y - f.y) / f.h * height).clamp(0., height);
            let (top, bottom) = (row(seen.y - seen.h / 2.), row(seen.y + seen.h * 1.5));
            let bands = (top as u32 / pics::BAND) as usize
                ..(bottom as u32).div_ceil(pics::BAND).max(1) as usize;
            wants.push(Want {
                id: f.id.clone(),
                width,
                bands,
            });
        };
        let seen = cam.sees(self.room);
        let on_screen = |f: &&Frame| {
            f.x < seen.x + seen.w
                && f.x + f.w > seen.x
                && f.y < seen.y + seen.h
                && f.y + f.h > seen.y
        };
        if let Some(at) = self.at() {
            add(at, seen);
        }
        // Held up in a take's place (O), it's as sharp at once.
        if let Some(was) = self.as_it_is() {
            add(&was, seen);
        }
        for f in self.frames().iter().filter(on_screen) {
            add(f, seen);
        }
        for f in self
            .frames()
            .iter()
            .filter(|f| self.near.contains_key(&f.id))
        {
            let there = self.reveal_from(cam, Area::of(f));
            add(f, there.sees(self.room));
        }
        wants
    }

    /// Start what there's room to do off the main thread.
    fn work(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        while let Some(job) = self.pics.next() {
            let dir = dir.clone();
            cx.spawn(async move |this, cx| {
                let made = cx.background_spawn({
                    let job = job.clone();
                    async move { pics::work(&dir, &job) }
                });
                let made = made.await;
                let _ = this.update(cx, |this, cx| {
                    let read = matches!(made, Ok(pics::Made::Small(..)));
                    if this.pics.done(&job, made) {
                        cx.notify();
                    }
                    // A picture's own size is known now: how sharp it can be is too.
                    if read && !this.pics.busy() {
                        this.sharpen(this.heading(), cx);
                    }
                    this.work(cx);
                });
            })
            .detach();
        }
    }

    /// Drop the textures of the copies that were let go of, once whatever is going on is over: in
    /// the middle of a key press or a frame its own window can't be reached, and would keep them.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        let gone = self.pics.gone();
        if gone.is_empty() {
            return;
        }
        cx.defer(move |cx| {
            for image in gone {
                cx.drop_image(image, None);
            }
        });
    }

    /// What the pictures weigh, small and sharp, and how many sharp ones were made.
    pub fn weight(&self) -> (usize, usize, usize) {
        let (small, sharp) = self.pics.weight();
        (small, sharp, self.pics.made)
    }

    /// Where the name of the group `name` is drawn, for tests.
    #[doc(hidden)]
    pub fn group_at(&self, name: &str) -> Option<Bounds<Pixels>> {
        let of = self.group_names.iter().find(|(n, _)| n == name);
        of.map(|(_, at)| *at)
    }

    /// The picked frame is where it can be seen, or the view is on its way there.
    pub fn picked_in_view(&self) -> bool {
        let to = self.heading();
        (self.at()).is_some_and(|f| self.reveal_from(to, Area::of(f)) == to)
    }

    /// One frame is open.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Everything on screen is as sharp as it gets, and nothing moves.
    pub fn at_rest(&self) -> bool {
        !self.pics.busy()
            && self.picturing.is_none()
            && self.style.making.is_none()
            && self.glide.is_none()
            && self.settle.is_none()
            && !self.arrive
    }

    // ───────────────────────────── the view ─────────────────────────────

    /// Where the view is, or is on its way to.
    fn heading(&self) -> Cam {
        self.glide.as_ref().map_or(self.cam, |g| g.to)
    }

    /// What of the pane is behind the list of pages and the tools: how far in from its left and
    /// from its top the view begins. One page that's open, and versions, have all of it.
    fn covered(&self) -> (f32, f32) {
        match self.open.is_some() || self.choosing.is_some() {
            true => (0., 0.),
            false if self.pages_out() => (float::BESIDE_PAGES, float::UNDER_TOOLS),
            false => (0., float::UNDER_TOOLS),
        }
    }

    /// How large the rest of the pane is.
    fn free(&self) -> (f32, f32) {
        let (left, top) = self.covered();
        ((self.room.0 - left).max(40.), (self.room.1 - top).max(40.))
    }

    /// The middle of it, in the pane.
    fn middle(&self) -> (f32, f32) {
        let ((left, top), (w, h)) = (self.covered(), self.free());
        (left + w / 2., top + h / 2.)
    }

    /// `cam` for the free part of the pane, as one for the pane itself.
    fn cam_beside(&self, cam: Cam) -> Cam {
        let (left, top) = self.covered();
        Cam {
            x: cam.x - left / cam.z,
            y: cam.y - top / cam.z,
            z: cam.z,
        }
    }

    /// The other way round.
    fn cam_within(&self, cam: Cam) -> Cam {
        let (left, top) = self.covered();
        Cam {
            x: cam.x + left / cam.z,
            y: cam.y + top / cam.z,
            z: cam.z,
        }
    }

    /// `Cam::fit`, `close` and `reveal`, in the free part of the pane.
    fn fit_to(&self, area: Area, pad: Pad) -> Cam {
        self.cam_beside(Cam::fit(area, self.free(), pad, 1.))
    }

    fn close_to(&self, area: Area) -> Cam {
        self.cam_beside(Cam::close(area, self.free()))
    }

    fn reveal_from(&self, cam: Cam, area: Area) -> Cam {
        let from = self.cam_within(cam);
        match from.reveal(area, self.free()) {
            // Not a hair from where it was: to and fro isn't exact.
            to if to == from => cam,
            to => self.cam_beside(to),
        }
    }

    fn go(&mut self, to: Cam, cx: &mut Context<Self>) {
        self.settle = None;
        if !crate::motion::enabled(cx) || self.arrive || to == self.cam {
            self.glide = None;
            self.cam = to;
        } else {
            self.glide = Some(Glide {
                from: self.cam,
                to,
                gone: Duration::ZERO,
                at: Instant::now(),
            });
        }
        self.sharpen(to, cx);
        cx.notify();
    }

    /// Follow the hand: there at once. What a pan brings into view is made sharp on the way; a
    /// zoom waits until it stops, as every step of it wants another size.
    fn drift(&mut self, to: Cam, cx: &mut Context<Self>) {
        self.glide = None;
        let panned = to.z == self.cam.z;
        self.cam = to;
        if panned && self.sharpened.elapsed() >= ON_THE_WAY {
            self.sharpen(to, cx);
        }
        self.settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                this.settle = None;
                this.sharpen(this.cam, cx);
            });
        }));
        cx.notify();
    }

    /// The pane is this large now, and its corner here. True: what's laid out over the board
    /// was so for another pane.
    fn laid_out(&mut self, bounds: Bounds<Pixels>, scale: f32, cx: &mut Context<Self>) -> bool {
        let room = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
        let moved = std::mem::replace(&mut self.corner, bounds.origin) != bounds.origin;
        if room == self.room && scale == self.scale && !self.arrive {
            return moved;
        }
        let (from, free) = (self.covered(), self.free());
        let was = std::mem::replace(&mut self.room, room);
        self.scale = scale;
        if std::mem::take(&mut self.arrive) {
            self.cam = match self.at() {
                Some(f) => self.close_to(Area::of(f)),
                None => self.close_to(Self::blank_area()),
            };
            self.glide = None;
        } else if self.is_blank() {
            self.cam = self.close_to(Self::blank_area());
            self.glide = None;
        } else if self.open.is_some() {
            self.cam = self.open_cam();
            self.glide = None;
        } else if (self.kept_in_view).is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
            // The chat came or went beside it: nothing moves but what would be out of sight.
            self.glide = None;
            if self.choosing.is_some() {
                self.cam = self.takes_cam();
            } else if let Some(back) = self.chat_back {
                self.cam = match self.at().map(Area::of) {
                    Some(area) => self.reveal_from(back, area),
                    None => back,
                };
            } else if let Some(area) = self.at().map(Area::of) {
                let now = self.cam_within(self.cam);
                let to = now.narrowed(area, free, self.free());
                if to != now {
                    self.cam = self.cam_beside(to);
                }
                if let Some((_, left)) = &mut self.before_chat {
                    *left = self.cam;
                }
            }
        } else {
            let there = self.at().map(Area::of);
            let there = there.filter(|a| {
                let now = Cam {
                    x: self.cam.x + from.0 / self.cam.z,
                    y: self.cam.y + from.1 / self.cam.z,
                    ..self.cam
                };
                now.reveal(*a, free) == now
            });
            // The middle of the pane stays the middle, and what was in sight isn't behind the list
            // of pages that has come out.
            self.cam.x += (was.0 - room.0) / 2. / self.cam.z;
            if let Some(area) = there {
                self.cam = self.reveal_from(self.cam, area);
            }
        }
        self.sharpen(self.heading(), cx);
        true
    }

    /// Where the view is at this moment; whether it's still moving.
    fn tick(&mut self) -> bool {
        if let Some(g) = &mut self.glide {
            g.gone += g.at.elapsed().min(STRIDE);
            g.at = Instant::now();
            let k = part_of_glide(g.gone);
            if k >= 1. {
                self.cam = g.to;
                self.glide = None;
            } else {
                self.cam = g.from.towards(g.to, 1. - (1. - k).powi(3), self.room);
            }
        }
        if self
            .fading
            .is_some_and(|at| part_of_glide(at.elapsed()) >= 1.)
        {
            self.fading = None;
        }
        self.glide.is_some() || self.fading.is_some()
    }

    /// Bring the frame with the keyboard into view, if it isn't.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(area) = self.at().map(Area::of) else {
            return;
        };
        let to = match self.open {
            Some(_) => self.open_cam(),
            None => self.reveal_from(self.heading(), area),
        };
        if to == self.heading() {
            self.sharpen(to, cx);
        } else {
            self.go(to, cx);
        }
    }

    fn whole_board(&mut self, cx: &mut Context<Self>) {
        let Some(area) = Area::round(self.frames()) else {
            return self.go(self.close_to(Self::blank_area()), cx);
        };
        self.leave_open(cx);
        let mut to = Cam::fit(area, self.free(), WHOLE, 1.);
        to.y = to.y.max(area.y - WHOLE[0] / to.z);
        self.go(self.cam_beside(to), cx);
    }

    fn to_selection(&mut self, cx: &mut Context<Self>) {
        let picked = self.picked.iter().filter_map(|id| self.frame(id));
        let Some(area) = Area::round(picked) else {
            return;
        };
        self.leave_open(cx);
        let to = match self.picked.len() {
            1 => self.close_to(area),
            _ => self.fit_to(area, WHOLE),
        };
        self.go(to, cx);
    }

    fn actual_size(&mut self, cx: &mut Context<Self>) {
        let middle = self.middle();
        let to = match self.at() {
            Some(f) => {
                let area = Area::of(f);
                Cam {
                    x: area.x + area.w / 2. - middle.0,
                    y: if area.h > self.free().1 - 60. {
                        area.y - self.covered().1 - INSIDE[0]
                    } else {
                        area.y + area.h / 2. - middle.1
                    },
                    z: 1.,
                }
            }
            None => {
                let c = self.heading();
                c.zoomed(1. / c.z, middle)
            }
        };
        self.go(to, cx);
    }

    fn zoom_step(&mut self, k: f32, cx: &mut Context<Self>) {
        let to = (self.heading()).zoomed(k, self.middle());
        self.go(to, cx);
    }

    // ───────────────────────────── one frame open ─────────────────────────────

    fn open_cam(&self) -> Cam {
        let Some(area) = self.at().map(Area::of) else {
            return self.cam;
        };
        let to = Cam::fit(area, self.room, OPEN, 1.);
        let width = Cam::fit(Area { h: 1., ..area }, self.room, OPEN, 1.);
        // A long page opens at a width it can be read at, from its top.
        if to.z >= width.z * 0.6 {
            return to;
        }
        Cam {
            y: area.y - OPEN[0] / width.z,
            ..width
        }
    }

    fn open_frame(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.at().map(|f| f.name.clone()) else {
            return self.pick_first(cx);
        };
        self.looked(cx);
        self.picked.drain(..self.picked.len() - 1);
        if self.open.is_none() {
            self.open = Some(self.heading());
            self.fade(cx);
        }
        self.changed(cx);
        self.go(self.open_cam(), cx);
        self.say(format!("{name}, open."), cx);
    }

    fn leave_open(&mut self, cx: &App) -> Option<Cam> {
        let back = self.open.take()?;
        self.pointing = None;
        self.live = None;
        self.running = None;
        self.ended = None;
        self.fade(cx);
        Some(back)
    }

    /// The other frames fade out or in from now, or are gone or there at once without motion.
    fn fade(&mut self, cx: &App) {
        self.fading = crate::motion::enabled(cx).then(Instant::now);
    }

    fn close_frame(&mut self, cx: &mut Context<Self>) {
        let Some(back) = self.leave_open(cx) else {
            return;
        };
        let to = match self.at() {
            Some(f) => self.reveal_from(back, Area::of(f)),
            None => back,
        };
        self.go(to, cx);
    }

    // ───────────────────────────── picking and walking ─────────────────────────────

    fn pick(&mut self, id: String, add: bool, cx: &mut Context<Self>) {
        self.looked(cx);
        self.walk = None;
        self.list.at = None;
        if !add {
            self.picked = vec![id];
        } else if self.picked.contains(&id) && self.picked.len() > 1 {
            self.picked.retain(|p| *p != id);
        } else {
            self.picked.retain(|p| *p != id);
            self.picked.push(id);
        }
        self.arrived(cx);
    }

    fn pick_none(&mut self, cx: &mut Context<Self>) {
        self.looked(cx);
        self.picked.clear();
        self.walk = None;
        self.changed(cx);
    }

    /// The keyboard is on another frame: its neighbours, and its name said.
    fn arrived(&mut self, cx: &mut Context<Self>) {
        self.changed(cx);
        let own = |(all, words, _)| if PLACE_IS_SAID { words } else { all };
        let on_the_way_in = self.spoken_here(cx);
        if let Some((all, ..)) = &on_the_way_in {
            self.say(all.clone(), cx);
            self.arrived = true;
        }
        self.looked(cx);
        self.came = self.at().map(|f| f.id.clone()).and_then(|id| {
            Some(Came {
                id,
                words: own(on_the_way_in?),
                since: own(self.spoken_here(cx)?),
            })
        });
    }

    /// The frame the keyboard is on has been seen, but for new takes, which are to be looked at.
    fn looked(&mut self, cx: &mut Context<Self>) {
        let new = |f: &&Frame| f.fresh && !f.takes.iter().any(|t| t.fresh);
        if self.choosing.is_none()
            && let Some(id) = self.at().filter(new).map(|f| f.id.clone())
        {
            self.seen(&id, cx);
        }
    }

    /// A frame for a screen reader: its name and how it stands, as its label has them, and which
    /// of the board's it is.
    fn spoken(&self, f: &Frame) -> (String, (usize, usize)) {
        let order = walk::reading(self.frames());
        let n = order.iter().position(|id| *id == f.id).unwrap_or(0) + 1;
        let kind = draw::kind_name(&f.kind);
        let stands = self.status(f).map(|s| format!(", {}", s.words()));
        let how = t!(
            "designs-spoken",
            screen = &f.name,
            stands = stands.unwrap_or_default(),
            kind = kind.to_lowercase(),
            width = f.w.round().to_string(),
            height = f.h.round().to_string()
        );
        (how, (n, order.len()))
    }

    /// What's written under it: why it isn't done and what Return does then, or a version's idea.
    fn spoken_under(&self, cx: &App) -> String {
        match self.under(cx) {
            Some(moment::Under::Left { why, ways }) => {
                let does = ways.first().map(|way| label::said(*way).2);
                let does =
                    does.map(|does| format!(" {}", t!("designs-spoken-return", action = &*does)));
                format!(" {why}{}", does.unwrap_or_default())
            }
            Some(moment::Under::Choosing { idea, .. }) if !idea.is_empty() => format!(" {idea}"),
            _ => String::new(),
        }
    }

    /// The screen the keyboard is on, with what's written under it, and its place among the
    /// others: which, and of how many.
    pub(super) fn spoken_here(&self, cx: &App) -> Option<(String, String, (usize, usize))> {
        let (how, (n, of)) = self.spoken(self.at()?);
        let under = self.spoken_under(cx);
        let all = t!("designs-spoken-place", screen = &how, n = n, all = of);
        let all = format!("{all}.{under}");
        Some((all, format!("{how}.{under}"), (n, of)))
    }

    /// What a screen reader was told last.
    #[cfg(any(test, feature = "test-support"))]
    pub fn said(&self) -> SharedString {
        self.said.clone()
    }

    fn pick_first(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = walk::reading(self.frames()).into_iter().next() {
            self.pick(id, false, cx);
            self.follow(cx);
        }
    }

    /// An arrow: `add` to what's picked.
    pub fn step_to(&mut self, dir: Dir, add: bool, cx: &mut Context<Self>) {
        let Some(from) = self.at().map(|f| f.id.clone()) else {
            return self.pick_first(cx);
        };
        if self.open.is_some() && !add && self.read_on(dir, cx) {
            return;
        }
        let Some((to, walk)) = walk::step(self.frames(), &from, dir, self.walk.clone()) else {
            let words = match dir {
                Dir::Left => t!("designs-none-left"),
                Dir::Right => t!("designs-none-right"),
                Dir::Up => t!("designs-none-above"),
                Dir::Down => t!("designs-none-below"),
            };
            return self.say(words, cx);
        };
        self.looked(cx);
        self.walk = Some(walk);
        if !add {
            self.picked = vec![to];
        } else if self.picked.contains(&to) {
            // Back the way it came: the last one is taken off again.
            self.picked.retain(|id| *id != from && *id != to);
            self.picked.push(to);
        } else {
            self.picked.push(to);
        }
        self.arrived(cx);
        self.follow(cx);
    }

    /// In an open page longer than the pane, up and down read on, until its end.
    fn read_on(&mut self, dir: Dir, cx: &mut Context<Self>) -> bool {
        let Some(area) = self.at().map(Area::of) else {
            return false;
        };
        let mut to = self.heading();
        let (top, bottom) = (
            area.y - OPEN[0] / to.z,
            area.y + area.h + OPEN[2] / to.z - self.room.1 / to.z,
        );
        let by = READ_ON / to.z;
        to.y = match dir {
            Dir::Down if to.y < bottom - 0.5 => (to.y + by).min(bottom),
            Dir::Up if to.y > top + 0.5 && bottom > top => (to.y - by).max(top),
            _ => return false,
        };
        self.go(to, cx);
        true
    }

    /// Tab: the next row of an open menu or the next frame; past the board's last one, and from
    /// the strip, on to the rest of the window.
    fn tabbed(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = false;
        let here = self.focus.is_focused(window);
        if here && self.menu.is_some() {
            self.menu_step(back, cx);
        } else if !(here && self.tab(back, cx)) {
            match back {
                true => window.focus_prev(cx),
                false => window.focus_next(cx),
            }
        }
    }

    /// Tab: the next frame as the board reads, or the one before. False past either end, where
    /// the keyboard goes on to the rest of the window.
    fn tab(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        if self.pointing.is_some() {
            return self.next_part(back, cx);
        }
        let order = walk::reading(self.frames());
        let at = self
            .at()
            .and_then(|f| order.iter().position(|id| *id == f.id));
        let to = match (at, back) {
            (None, _) => Some(0),
            (Some(n), false) => Some(n + 1),
            (Some(n), true) => n.checked_sub(1),
        };
        let Some(id) = to.and_then(|n| order.get(n).cloned()) else {
            return false;
        };
        self.pick(id, false, cx);
        self.follow(cx);
        true
    }

    // ───────────────────────────── changing the board ─────────────────────────────

    fn nudge(&mut self, dir: Dir, cx: &mut Context<Self>) {
        if self.picked.is_empty() {
            return;
        }
        let (dx, dy) = match dir {
            Dir::Left => (-NUDGE, 0.),
            Dir::Right => (NUDGE, 0.),
            Dir::Up => (0., -NUDGE),
            Dir::Down => (0., NUDGE),
        };
        self.step(Some(format!("nudge {}", self.picked.join(" "))));
        let picked = self.picked.clone();
        for f in self.kept.iter_mut().flat_map(|k| &mut k.board.frames) {
            if picked.contains(&f.id) {
                f.x += dx;
                f.y += dy;
            }
        }
        self.walk = None;
        self.changed(cx);
        self.save(cx);
        self.follow(cx);
    }

    fn archive(&mut self, cx: &mut Context<Self>) {
        if self.picked.is_empty() {
            return;
        }
        // The keyboard goes to the next one along, or the one before at the end.
        let order = walk::reading(self.frames());
        let at = (self.picked.last())
            .and_then(|id| order.iter().position(|o| o == id))
            .unwrap_or(0);
        let left = |id: &&String| !self.picked.contains(*id);
        let next = (order[at..].iter().find(left))
            .or_else(|| order[..at].iter().rev().find(left))
            .cloned();
        self.step(None);
        let picked = std::mem::take(&mut self.picked);
        let Some(kept) = &mut self.kept else { return };
        let (out, stay) = std::mem::take(&mut kept.board.frames)
            .into_iter()
            .partition::<Vec<Frame>, _>(|f| picked.contains(&f.id));
        kept.board.frames = stay;
        let words = match out.as_slice() {
            [one] => t!("designs-archived-one", screen = &one.name),
            many => t!("designs-archived", count = many.len()),
        };
        kept.board.archived.extend(out);
        self.picked.extend(next);
        self.walk = None;
        self.changed(cx);
        self.read_pictures(cx);
        self.save(cx);
        if self.frames().is_empty() {
            self.leave_open(cx);
        }
        self.follow(cx);
        self.tell(words, cx);
    }

    /// An archived frame comes back to where it was.
    fn bring_back(&mut self, id: &str, cx: &mut Context<Self>) {
        self.step(None);
        let Some(kept) = &mut self.kept else { return };
        let Some(at) = kept.board.archived.iter().position(|f| f.id == id) else {
            return;
        };
        let frame = kept.board.archived.remove(at);
        kept.board.frames.push(frame);
        self.pick(id.to_string(), false, cx);
        self.read_pictures(cx);
        self.save(cx);
        self.follow(cx);
    }

    /// A frame whose pictures are in the board's folder goes on it, beside the picked one.
    fn add(&mut self, mut frame: Frame, cx: &mut Context<Self>) {
        self.leave_takes(cx);
        self.step(None);
        let beside = self.at().map(|f| f.id.clone());
        let Some(kept) = &mut self.kept else { return };
        (frame.x, frame.y) = kept.board.place(beside.as_deref(), (frame.w, frame.h));
        let (id, name) = (frame.id.clone(), frame.name.clone());
        let first = kept.board.frames.is_empty();
        kept.board.frames.push(frame);
        self.leave_open(cx);
        self.pick(id, false, cx);
        self.read_pictures(cx);
        self.save(cx);
        if first {
            self.to_selection(cx);
        } else {
            self.follow(cx);
        }
        self.say(t!("designs-on-board", screen = name), cx);
    }

    // ───────────────────────────── asking for words ─────────────────────────────

    fn ask(&mut self, what: Asking, window: &mut Window, cx: &mut Context<Self>) {
        let (value, hint) = match what {
            Asking::Find => (String::new(), t!("designs-find")),
            Asking::NameBoard => (self.board_name().to_string(), t!("designs-name-board")),
            Asking::NameFrame => match self.at() {
                Some(f) => (f.name.clone(), t!("designs-name-screen")),
                None => return,
            },
            Asking::NameGroup if self.choosing.is_some() => return,
            Asking::NameGroup => {
                let mut of = (self.picked.iter()).filter_map(|id| Some(&self.frame(id)?.group));
                let Some(first) = of.next() else {
                    return;
                };
                // The name they have, if they all have the same.
                let name = first.clone().filter(|_| of.all(|g| g == first));
                (name.unwrap_or_default(), t!("designs-name-group"))
            }
        };
        self.menu = None;
        self.asking = Some(what);
        self.naming = match what {
            Asking::NameGroup => self.picked.clone(),
            _ => self.at().map(|f| f.id.clone()).into_iter().collect(),
        };
        self.asked_with.clone_from(&value);
        self.input.update(cx, |input, cx| {
            input.set_placeholder(hint, window, cx);
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx);
        cx.notify();
    }

    fn typed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.asking != Some(Asking::Find) {
            return;
        }
        if let Some(id) = self.found(cx).into_iter().next() {
            self.pick(id, false, cx);
            self.follow(cx);
        }
        cx.notify();
    }

    /// The frames the words in the find box name.
    fn found(&self, cx: &App) -> Vec<String> {
        let query = self.input.read(cx).value();
        if query.trim().is_empty() {
            return vec![];
        }
        designs::find(self.frames(), &query)
    }

    /// The next one found, or the one before.
    fn find_on(&mut self, back: bool, cx: &mut Context<Self>) {
        let found = self.found(cx);
        if found.is_empty() {
            return;
        }
        let at = self
            .at()
            .and_then(|f| found.iter().position(|id| *id == f.id));
        let n = match (at, back) {
            (None, _) => 0,
            (Some(n), false) => (n + 1) % found.len(),
            (Some(n), true) => (n + found.len() - 1) % found.len(),
        };
        self.pick(found[n].clone(), false, cx);
        self.follow(cx);
    }

    fn answered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.input.read(cx).value().trim().to_string();
        match self.asking {
            Some(Asking::NameBoard) if !words.is_empty() => {
                self.step(None);
                if let Some(kept) = &mut self.kept {
                    kept.board.name = words;
                }
                self.save(cx);
            }
            Some(Asking::NameFrame) if !words.is_empty() => {
                self.step(None);
                let at = self.naming.pop();
                if let Some(f) = (self.kept.iter_mut())
                    .flat_map(|k| &mut k.board.frames)
                    .find(|f| Some(&f.id) == at.as_ref())
                {
                    f.name = words;
                }
                self.save(cx);
            }
            // With no name they're in none.
            Some(Asking::NameGroup) => {
                let ids = std::mem::take(&mut self.naming);
                let name = Some(words).filter(|w| !w.is_empty());
                let changes = |f: &Frame| ids.contains(&f.id) && f.group != name;
                if self.frames().iter().any(changes) {
                    self.step(None);
                    for f in self.kept.iter_mut().flat_map(|k| &mut k.board.frames) {
                        if ids.contains(&f.id) {
                            f.group.clone_from(&name);
                        }
                    }
                    self.save(cx);
                }
            }
            _ => {}
        }
        self.stop_asking(window, cx);
    }

    /// A press elsewhere while it asks: what was written is taken as with Return, and a field
    /// nobody wrote in says nothing.
    fn done_asking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.asking {
            None => {}
            Some(_) if self.input.read(cx).value().as_ref() == self.asked_with => {
                self.stop_asking(window, cx)
            }
            Some(_) => self.answered(window, cx),
        }
    }

    fn stop_asking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    // ───────────────────────────── the hand ─────────────────────────────

    /// The point of the board under `at`.
    fn board_point(&self, at: Point<Pixels>) -> (f32, f32) {
        let p = at - self.corner;
        (
            self.cam.x + p.x.as_f32() / self.cam.z,
            self.cam.y + p.y.as_f32() / self.cam.z,
        )
    }

    /// Whether a point of the window is clear of the open frame and its label.
    fn off_open(&self, at: Point<Pixels>) -> bool {
        let (x, y) = self.board_point(at);
        let label = draw::LABEL_ROOM / self.cam.z;
        (self.at()).is_some_and(|f| x < f.x || x > f.x + f.w || y < f.y - label || y > f.y + f.h)
    }

    /// The frame at a point of the window, its label counted in: the one drawn on top.
    fn hit(&self, at: Point<Pixels>) -> Option<String> {
        let (x, y) = self.board_point(at);
        let label = draw::LABEL_ROOM / self.cam.z;
        if self.open.is_some() {
            return self.at().map(|f| f.id.clone());
        }
        (self.frames().iter().rev())
            .find(|f| x >= f.x && x < f.x + f.w && y >= f.y - label && y < f.y + f.h)
            .map(|f| f.id.clone())
    }

    /// The right button on a frame: its menu.
    fn menu_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking.is_some() || self.building.is_some() {
            return;
        }
        let Some(id) = self.hit(ev.position) else {
            return;
        };
        self.focus.focus(window, cx);
        if self.at().is_none_or(|f| f.id != id) || self.picked.len() > 1 {
            self.pick(id, false, cx);
        }
        self.menu = None;
        self.toggle_menu(MenuOf::Frame, cx);
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.done_asking(window, cx);
        self.focus.focus(window, cx);
        self.menu = None;
        self.tick();
        self.glide = None;
        if self.has_hand() {
            self.beside = false;
            self.drag = Some(Drag::Held {
                at: ev.position,
                cam: self.cam,
            });
            return cx.notify();
        }
        let hit = self.hit(ev.position);
        self.beside = self.open.is_some() && self.off_open(ev.position);
        self.point_to(ev.position, cx);
        // A group's name is all of its pages: they're picked by it, and go with it.
        let group = (self.group_names.iter()).find(|(_, at)| at.contains(&ev.position));
        let group = group
            .filter(|_| hit.is_none())
            .map(|(name, _)| name.clone());
        if let Some(name) = group {
            let of = designs::groups(self.frames()).into_iter();
            let pages = of
                .filter(|g| g.name.as_ref() == Some(&name))
                .flat_map(|g| g.frames);
            let pages: Vec<String> = pages.collect();
            match ev.modifiers.shift || ev.modifiers.secondary() {
                true => self.picked.retain(|id| !pages.contains(id)),
                false => self.picked.clear(),
            }
            self.picked.extend(pages);
            self.walk = None;
            self.arrived(cx);
            return self.drag_picked(ev.position, true, cx);
        }
        match hit {
            Some(id) if self.choosing.is_some() => {
                self.pick(id, false, cx);
                self.drag = Some(Drag::Board {
                    at: ev.position,
                    cam: self.cam,
                });
            }
            Some(id) if self.open.is_none() => {
                if ev.click_count == 2 {
                    self.pick(id, false, cx);
                    return self.open_frame(cx);
                }
                let add = ev.modifiers.shift || ev.modifiers.secondary();
                if add || !self.picked.contains(&id) {
                    self.pick(id, add, cx);
                } else {
                    // One of several picked: a drag takes them all, a click ends with this one.
                    self.picked.retain(|p| *p != id);
                    self.picked.push(id);
                    self.arrived(cx);
                }
                self.drag_picked(ev.position, false, cx);
            }
            _ => {
                self.drag = Some(Drag::Board {
                    at: ev.position,
                    cam: self.cam,
                })
            }
        }
        cx.notify();
    }

    /// The picked frames go with the pointer from here on.
    fn drag_picked(&mut self, at: Point<Pixels>, by_name: bool, cx: &mut Context<Self>) {
        let from = (self.picked.iter())
            .filter_map(|id| self.frame(id))
            .map(|f| (f.id.clone(), f.x, f.y))
            .collect();
        self.drag = Some(Drag::Frames {
            at,
            from,
            moved: false,
            by_name,
        });
        cx.notify();
    }

    fn mouse_moved(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        if ev.pressed_button.is_none() {
            return;
        }
        let z = self.cam.z;
        match &mut self.drag {
            Some(Drag::Board { at, cam } | Drag::Held { at, cam }) => {
                let by = ev.position - *at;
                let to = Cam {
                    x: cam.x - by.x.as_f32() / z,
                    y: cam.y - by.y.as_f32() / z,
                    z,
                };
                self.drift(to, cx);
            }
            Some(Drag::Frames {
                at, from, moved, ..
            }) => {
                let by = ev.position - *at;
                let (dx, dy) = (by.x.as_f32(), by.y.as_f32());
                if !*moved && dx.hypot(dy) < DRAG {
                    return;
                }
                let starts = !std::mem::replace(moved, true);
                let from = from.clone();
                if starts {
                    self.step(None);
                }
                for f in self.kept.iter_mut().flat_map(|k| &mut k.board.frames) {
                    if let Some((_, x, y)) = from.iter().find(|(id, ..)| *id == f.id) {
                        f.x = (x + dx / z).round();
                        f.y = (y + dy / z).round();
                    }
                }
                self.walk = None;
                self.changed(cx);
            }
            None => {}
        }
    }

    fn mouse_up(&mut self, ev: &MouseUpEvent, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some(Drag::Frames { moved: true, .. }) => {
                self.save(cx);
                self.sharpen(self.cam, cx);
            }
            Some(Drag::Frames { by_name: false, .. })
                if self.picked.len() > 1 && !ev.modifiers.shift && !ev.modifiers.secondary() =>
            {
                let last = self.picked.last().cloned();
                self.picked = last.into_iter().collect();
                self.arrived(cx);
            }
            // Beside the open page: back to the board.
            Some(Drag::Board { at, .. }) if self.beside => {
                let by = ev.position - at;
                if by.x.as_f32().hypot(by.y.as_f32()) < DRAG {
                    self.leave_pointing(cx);
                    self.close_frame(cx);
                }
            }
            // A click on the ground picks nothing; a drag of it only moved the view.
            Some(Drag::Board { at, .. }) if self.open.is_none() && self.choosing.is_none() => {
                let by = ev.position - at;
                if by.x.as_f32().hypot(by.y.as_f32()) < DRAG {
                    self.pick_none(cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn wheel(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<Self>) {
        self.tick();
        let by = ev.delta.pixel_delta(px(40.));
        let at = ev.position - self.corner;
        let to = if ev.modifiers.secondary() {
            let k = (by.y.as_f32() * 0.004).clamp(-0.5, 0.5).exp();
            self.cam.zoomed(k, (at.x.as_f32(), at.y.as_f32()))
        } else {
            // A wheel that only turns one way goes sideways with ⇧ held.
            let (dx, dy) = match ev.modifiers.shift && by.x == px(0.) {
                true => (by.y, px(0.)),
                false => (by.x, by.y),
            };
            Cam {
                x: self.cam.x - dx.as_f32() / self.cam.z,
                y: self.cam.y - dy.as_f32() / self.cam.z,
                z: self.cam.z,
            }
        };
        self.drift(to, cx);
    }

    fn pinch(&mut self, ev: &PinchEvent, cx: &mut Context<Self>) {
        self.tick();
        let at = ev.position - self.corner;
        let to = (self.cam).zoomed((1. + ev.delta).max(0.2), (at.x.as_f32(), at.y.as_f32()));
        self.drift(to, cx);
    }

    // ───────────────────────────── the keys ─────────────────────────────

    /// Words were sent from the message box, and the board has the keyboard: whoever types on
    /// doesn't mean its keys.
    pub(super) fn words_went(&mut self, cx: &App) {
        self.went = Some(cx.background_executor().now());
    }

    /// Whether `ev` is only more of what was being typed as the words went: a letter or ⌫ with
    /// no pause before it. Any other key, and a pause, and the keys are the board's again.
    fn typed_on(&mut self, ev: &KeyDownEvent, cx: &App) -> bool {
        let Some(went) = self.went.take() else {
            return false;
        };
        let k = &ev.keystroke;
        let m = k.modifiers;
        let typed = matches!(k.key.as_str(), "backspace" | "delete" | "space")
            || k.key.chars().count() == 1;
        let now = cx.background_executor().now();
        let on = typed
            && !(m.platform || m.control || m.alt || m.function)
            && now.duration_since(went) < TYPES_ON;
        if on {
            self.went = Some(now);
        }
        on
    }

    /// A key while the board has the keyboard. False: not the board's.
    fn key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let only_shift = !m.platform && !m.control && !m.alt && !m.function;
        let plain = only_shift && !m.shift;
        let command = m.secondary() && !m.alt && !(m.platform && m.control);
        let dir = match k.key.as_str() {
            "left" => Some(Dir::Left),
            "right" => Some(Dir::Right),
            "up" => Some(Dir::Up),
            "down" => Some(Dir::Down),
            _ => None,
        };
        if self.typed_on(ev, cx) {
            return true;
        }
        if self.sheet {
            // Any key of the board's puts the sheet away; Esc and ? do only that.
            self.sheet = false;
            cx.notify();
            if k.key == "escape" || k.key == "?" || k.key_char.as_deref() == Some("?") {
                return true;
            }
        }
        if self.menu.is_some() && self.menu_key(k, window, cx) {
            return true;
        }
        if self.choosing.is_some() {
            if command && k.key == "c" && !m.shift {
                self.copy(export::Copied::Picture, cx);
                return true;
            }
            return self.choosing_key(ev, window, cx);
        }
        if self.building.is_some() && dir.is_none() {
            return self.build_key(ev, window, cx);
        }
        if self.pointing.is_some() && self.pointing_key(ev, window, cx) {
            return true;
        }
        if self.is_blank() && plain && self.blank_key(&k.key, window, cx) {
            return true;
        }
        if let Some(dir) = dir {
            // Fn is held for an arrow on some keyboards, as far as the system says.
            let (shift, alt) = (m.shift, m.alt);
            if m.platform || m.control || (shift && alt) {
                return false;
            }
            match alt {
                true => self.nudge(dir, cx),
                false => self.step_to(dir, shift, cx),
            }
            return true;
        }
        if command {
            match (k.key.as_str(), m.shift) {
                ("c", false) => self.copy(export::Copied::Picture, cx),
                ("f", false) => self.ask(Asking::Find, window, cx),
                ("z", back) => self.undo(!back, cx),
                ("y", false) if !crate::keys::is_mac() => self.undo(false, cx),
                ("v", false) => self.paste(cx),
                ("g", false) => self.ask(Asking::NameGroup, window, cx),
                ("a", false) => {
                    self.picked = walk::reading(self.frames());
                    self.walk = None;
                    self.changed(cx);
                }
                _ => return false,
            }
            return true;
        }
        if only_shift && (k.key == "?" || k.key_char.as_deref() == Some("?")) {
            self.sheet = true;
            cx.notify();
            return true;
        }
        if only_shift && (k.key == "+" || k.key_char.as_deref() == Some("+")) {
            self.zoom_step(1.25, cx);
            return true;
        }
        // Where `/` is a shifted key it's still that key.
        if only_shift && (k.key == "/" || k.key_char.as_deref() == Some("/")) {
            if self.one().is_some() || self.picked.is_empty() {
                self.write(window, cx);
            }
            return true;
        }
        if !plain {
            return false;
        }
        if self.from_browser {
            use crate::panels::browser::bring::Take;
            let take = match k.key.as_str() {
                "v" => Some(Take::InView),
                "w" => Some(Take::Whole),
                "p" => Some(Take::Part),
                _ => None,
            };
            if let Some(take) = take {
                if !ev.is_held {
                    self.take(take, cx);
                }
                return true;
            }
            if k.key == "escape" {
                self.leave_browser(cx);
                return true;
            }
        }
        match k.key.as_str() {
            "enter" if self.takes_wait() => self.look(cx),
            "y" if self.rest_waits() && !ev.is_held => self.again(None, cx),
            "enter" if self.left_waits() && !ev.is_held => self.left_return(window, cx),
            "enter" if self.why_ended().is_some() => {
                if !ev.is_held {
                    self.run_again(cx)
                }
            }
            "escape" if self.takes_wait() => self.later(cx),
            "enter" => self.open_frame(cx),
            "escape" => {
                if self.open.is_some() {
                    self.close_frame(cx)
                } else if self.asking == Some(Asking::Find) {
                    self.stop_asking(window, cx)
                } else if self.picked.len() > 1 {
                    self.picked.drain(..self.picked.len() - 1);
                    self.arrived(cx);
                } else {
                    return false;
                }
            }
            // Held, it would put one after the other away.
            "backspace" | "delete" if !ev.is_held => self.archive(cx),
            "n" => self.toggle_menu(MenuOf::New, cx),
            "z" => self.toggle_menu(MenuOf::Zoom, cx),
            "g" => self.toggle_menu(MenuOf::Boards, cx),
            "v" => self.take_hand(false, cx),
            "h" => self.take_hand(true, cx),
            "space" if self.has_floats() => {
                if !std::mem::replace(&mut self.held_hand, true) {
                    cx.notify();
                }
            }
            "l" => self.to_pages(window, cx),
            "." if self.one().is_some() => self.toggle_menu(MenuOf::Frame, cx),
            "t" if !ev.is_held => self.takes(cx),
            "i" if !ev.is_held => self.improve(cx),
            "p" if !ev.is_held => self.point(cx),
            "b" if !ev.is_held => self.ask_build(window, cx),
            "f" => self.follow_agent(cx),
            "x" if !ev.is_held => self.stop_picked(cx),
            "0" => self.actual_size(cx),
            "1" => self.whole_board(cx),
            "2" => self.to_selection(cx),
            "=" => self.zoom_step(1.25, cx),
            "-" => self.zoom_step(0.8, cx),
            "f2" => self.ask(Asking::NameFrame, window, cx),
            _ => return false,
        }
        true
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let board = self.kept.as_ref().map(|k| k.dir.clone());
        crate::clipboard::item(self, cx, move |this, item, cx| {
            // It can come late, and goes on the board it was pasted on or nowhere.
            if this.kept.as_ref().map(|k| &k.dir) != board.as_ref() {
                return;
            }
            for entry in item.into_iter().flat_map(|item| item.into_entries()) {
                match entry {
                    ClipboardEntry::Image(image) => {
                        this.bring_picture(bring::Source::Bytes(image.bytes().to_vec()), cx)
                    }
                    ClipboardEntry::ExternalPaths(paths) => {
                        for path in paths.paths() {
                            this.bring_picture(bring::Source::File(path.clone()), cx);
                        }
                    }
                    _ => {}
                }
            }
        });
    }
}

/// For the `shots` build's `designs` commands.
#[cfg(feature = "shots")]
impl DesignsView {
    pub fn add_file(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.bring_picture(bring::Source::File(path), cx);
    }

    /// `at <name>`, `frames <n>` or `zoom <from>-<to>` in per cent.
    pub fn expect(&self, what: &str) -> anyhow::Result<()> {
        let (what, want) = what.split_once(' ').unwrap_or((what, ""));
        let got = match what {
            "at" => self.at().map(|f| f.name.clone()).unwrap_or_default(),
            "frames" => self.frames().len().to_string(),
            "live" => self.live.is_some().to_string(),
            // The part that's pointed at, by name; how many agents are at the board's pages.
            "part" => self.pointed().map_or(String::new(), |(_, p)| p.name()),
            "jobs" => self.jobs.len().to_string(),
            // What it was learned from, or nothing.
            "style" => (self.style.learned.as_ref()).map_or(String::new(), |s| s.from.clone()),
            "zoom" => {
                let z = self.heading().z * 100.;
                let (a, b) = want.split_once('-').unwrap_or((want, want));
                let (a, b): (f32, f32) = (a.parse()?, b.parse()?);
                anyhow::ensure!(z >= a - 0.5 && z <= b + 0.5, "zoom is {z}, not {want}");
                return Ok(());
            }
            _ => anyhow::bail!("designs expect at|frames|live|part|jobs|style|zoom"),
        };
        anyhow::ensure!(got == want, "designs: {what} is {got:?}, not {want:?}");
        Ok(())
    }
}

/// A new board of `n` frames in rows of twenty, from the pictures in `folder` in turn.
#[cfg(feature = "shots")]
pub fn filled(n: usize, folder: &std::path::Path) -> anyhow::Result<Kept> {
    let mut files: Vec<_> = (std::fs::read_dir(folder)?.flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort();
    anyhow::ensure!(!files.is_empty(), "no pictures in {}", folder.display());
    let mut read = vec![];
    for file in &files {
        let (w, _) = image::image_dimensions(file)?;
        let page = Page {
            name: (file.file_stem().unwrap_or_default().to_string_lossy()).replace('-', " "),
            address: String::new(),
            png: std::fs::read(file)?,
            width: w as f32 / 2.,
            part: false,
            style: None,
            real: None,
        };
        read.push(bring::page_frame(page)?);
    }
    let mut kept = designs::create_in(&designs::designs_dir(), "Speed")?;
    let (mut x, mut y, mut tall) = (0., 0., 0f32);
    for i in 0..n {
        let ready = &read[i % read.len()];
        let mut f = ready.frame.clone();
        f.id = format!("f{i}");
        f.from = None;
        if i > 0 && i % 20 == 0 {
            (x, y, tall) = (0., y + tall + designs::ROW_GAP, 0.);
        }
        (f.x, f.y) = (x, y);
        x += f.w + designs::GAP;
        tall = tall.max(f.h);
        designs::keep_pictures(&kept.dir, &f.id, &ready.base, &ready.small)?;
        kept.board.frames.push(f);
    }
    designs::save(&kept)?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: that would bring GPUI's `test` attribute over the standard one.
    use super::{Area, Cam, INSIDE, MAX_ZOOM, WHOLE};

    const ROOM: (f32, f32) = (1424., 848.);

    fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area { x, y, w, h }
    }

    #[test]
    fn close_up_is_two_thirds_for_a_page_and_a_little_more_for_a_phone() {
        assert!((Cam::close(area(0., 0., 1440., 900.), ROOM).z - 0.676).abs() < 0.005);
        assert!((Cam::close(area(0., 0., 390., 844.), ROOM).z - 0.72).abs() < 0.005);
        // A long page is read from its top.
        let long = Cam::close(area(0., 0., 1440., 9000.), ROOM);
        assert!(long.z > 0.35, "{long:?}");
        assert!((-long.y * long.z - INSIDE[0]).abs() < 0.5, "{long:?}");
    }

    #[test]
    fn a_frame_in_view_moves_nothing_and_one_outside_is_centred() {
        let cam = Cam {
            x: 0.,
            y: 0.,
            z: 0.5,
        };
        assert_eq!(cam.reveal(area(100., 100., 390., 844.), ROOM), cam);
        let to = cam.reveal(area(3000., 100., 390., 844.), ROOM);
        assert_eq!(to.y, cam.y, "the row stays where it is");
        assert_eq!(to.x + ROOM.0 / 2. / to.z, 3195.);
    }

    #[test]
    fn a_frame_that_was_whole_is_whole_in_a_narrower_pane() {
        let page = area(525., 0., 1440., 900.);
        let cam = Cam::close(page, ROOM);
        let small = (ROOM.0 * 0.5, ROOM.1);
        let to = cam.narrowed(page, ROOM, small);
        assert!(to.z < cam.z);
        assert_eq!(to.reveal(page, small), to, "all of it is in view");
        // It's whole at this zoom: only the view moves.
        let phone = area(1050., 0., 390., 844.);
        let near = Cam::close(phone, ROOM);
        assert_eq!(near.narrowed(phone, ROOM, small).z, near.z);
        // It wasn't whole before either.
        let into = cam.zoomed(3., (200., 300.));
        assert_eq!(into.narrowed(page, ROOM, small).z, into.z);
    }

    #[test]
    fn zooming_keeps_what_is_under_the_pointer() {
        let cam = Cam {
            x: 10.,
            y: 20.,
            z: 0.5,
        };
        let to = cam.zoomed(3., (200., 300.));
        assert!((cam.x + 200. / cam.z - (to.x + 200. / to.z)).abs() < 0.01);
        assert!((cam.y + 300. / cam.z - (to.y + 300. / to.z)).abs() < 0.01);
        assert_eq!(cam.zoomed(1000., (0., 0.)).z, MAX_ZOOM);
    }

    #[test]
    fn a_glide_starts_and_ends_where_it_says() {
        let a = Cam {
            x: 10.,
            y: 20.,
            z: 0.3,
        };
        let b = Cam {
            x: 900.,
            y: -50.,
            z: 0.9,
        };
        for (k, at) in [(0., a), (1., b)] {
            let c = a.towards(b, k, ROOM);
            assert!((c.x - at.x).abs() < 0.01 && (c.y - at.y).abs() < 0.01);
            assert!((c.z - at.z).abs() < 1e-4);
        }
    }

    #[test]
    fn a_whole_board_fits_the_pane() {
        let to = Cam::fit(area(-100., 50., 3540., 2044.), ROOM, WHOLE, 1.);
        let (left, right) = ((-100. - to.x) * to.z, (3440. - to.x) * to.z);
        assert!(left >= 25.9 && right <= ROOM.0 - 25.9, "{left} {right}");
        let (top, bottom) = ((50. - to.y) * to.z, (2094. - to.y) * to.z);
        assert!(top >= 53.9 && bottom <= ROOM.1 - 95.9, "{top} {bottom}");
    }
}
