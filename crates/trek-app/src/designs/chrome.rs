//! What's round the board: the strip at the bottom, its menus, the shortcuts sheet, an empty
//! board's words, and the title bar's counts, zoom and `?`.

use super::moment::Do;
use super::work::Status;
use super::{
    Asking, CopyPage, DesignsView, ExportScreens, MenuOf, NextScreen, PreviousScreen, bring, draw,
};
use crate::assets::Lucide;
use crate::composer::look;
use crate::fluent;
use crate::scale::{height, radius, space, text, to_rems};
use crate::settings_view::level_name;
use crate::ui::{KeyboardReachable as _, Tip as _};
use crate::workspace::Scope;
use gpui_kit::accesskit::{Live, Role};
use gpui_kit::component::input::{Enter, Escape, Input, MoveDown, MoveUp};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::HandHolding;
use trek_core::designs;
use trek_core::designs::work::TAKES;
use trek_i18n::t;

/// The strip's own height, and how far it floats over the pane's edge.
const STRIP: f32 = 40.;
pub(super) const FLOATS: f32 = 18.;
/// A box in the strip's place (`say_box`), in points.
const BOX: f32 = 78.;
const MENU_WIDE: f32 = 260.;
/// A menu's row, and the line between two groups with its room.
const ROW: f32 = 28.;
const RULE: f32 = 9.;

/// A row of a menu: what it says, its key as a hint, and what it does.
struct Item {
    words: SharedString,
    key: SharedString,
    act: Act,
    icon: Option<crate::assets::Lucide>,
    /// A line stands over it: it begins a group.
    apart: bool,
    /// It's the one that's so now: the board that's open, the place that's picked.
    on: bool,
}

impl Item {
    /// The row for a screen reader: its words and how it stands, and its key if that's what's
    /// at its end.
    fn spoken(&self) -> (SharedString, Option<SharedString>) {
        let row = self.words.as_ref();
        let words = match (&self.act, self.on) {
            _ if self.key.is_empty() => return (self.words.clone(), None),
            (Act::Board(_), true) => t!("designs-row-open", row = row),
            (_, true) => t!("designs-row-picked", row = row),
            (Act::BuildAt(_), false) => t!("designs-row-unlock", row = row),
            _ => return (self.words.clone(), Some(self.key.clone())),
        };
        (words.into(), None)
    }
}

#[derive(Clone)]
pub(super) enum Act {
    Do(Do),
    BuildIn(std::path::PathBuf),
    BuildWhere(bool),
    BuildAt(HandHolding),
    New,
    /// The box, for a page that isn't there yet.
    Describe,
    Find,
    FromBrowser,
    PickFiles,
    ActualSize,
    WholeBoard,
    Selection,
    Closer,
    Further,
    Board(std::path::PathBuf),
    NewBoard,
    Rename,
    Archived,
    BringBack(String),
    /// The export's menu, for the whole board.
    ExportAll,
    ExportAs(super::export::As),
    Copy(super::export::Copied),
}

impl DesignsView {
    /// How far over the window's bottom edge toasts are clear of what floats there, and of what can
    /// be done with the picked page, where that stands in their way; and the middle of what they
    /// stand over.
    pub fn toasts_over(&self, window: &Window, cx: &App) -> (Pixels, Pixels) {
        // About as tall as one of two lines.
        const TOAST: f32 = 72.;
        let over = px(space::XXL + FLOATS + self.floor(cx));
        let pane = self.pane();
        let middle = pane.left() + px(self.middle().0);
        let Some(hung) = self.hung else {
            return (over, middle);
        };
        let foot = window.viewport_size().height;
        let there = foot - over;
        let above = foot - hung.top() + px(space::M);
        let meets = hung.top() < there && hung.bottom() > there - px(TOAST);
        match meets && above + px(TOAST) < pane.size.height {
            true => (above, hung.center().x),
            false => (over, middle),
        }
    }

    /// How tall what's at the board's foot is.
    pub(super) fn floor(&self, cx: &App) -> f32 {
        match self.asks_below() {
            true => STRIP,
            false if self.building.is_some() => BOX,
            false if self.from_browser || self.picked.len() > 1 => STRIP,
            false if self.chat_open => 0.,
            false => self.foot_tall(cx),
        }
    }

    /// What it asks for is written at the board's foot. What to find is, where the list of pages
    /// isn't out: that has a field of its own.
    fn asks_below(&self) -> bool {
        match self.asking {
            Some(Asking::Find) => !self.pages_out(),
            what => what.is_some(),
        }
    }

    fn items(&self, of: MenuOf, cx: &App) -> Vec<Item> {
        let item = |words: String, key: &str, act| Item {
            words: words.into(),
            key: key.to_string().into(),
            act,
            icon: None,
            apart: false,
            on: false,
        };
        // One of several, of which `on` is picked.
        let choice = |words: String, on: bool, act| Item {
            on,
            ..item(words, if on { "✓" } else { "" }, act)
        };
        match of {
            MenuOf::Frame => {
                let picture = self.one().is_some_and(|f| !f.page);
                let groups = self.offers(cx).menu.into_iter().filter(|g| !g.is_empty());
                let rows = groups.enumerate().flat_map(|(n, group)| {
                    group.into_iter().enumerate().map(move |(m, what)| {
                        let (_, icon, words) = super::label::said(what);
                        Item {
                            words: match what {
                                Do::Point if picture => t!("designs-point-page").into(),
                                _ => words,
                            },
                            key: match what {
                                Do::AsItIs => t!("designs-press-hold", key = "O").into(),
                                _ => what.key().into(),
                            },
                            act: Act::Do(what),
                            icon: Some(icon),
                            apart: n > 0 && m == 0,
                            on: false,
                        }
                    })
                });
                rows.collect()
            }
            MenuOf::Project => {
                let at = self.building.as_ref().and_then(|b| b.project.as_ref());
                (self.build_places(cx).into_iter())
                    .map(|(dir, name, _)| choice(name, at == Some(&dir), Act::BuildIn(dir)))
                    .collect()
            }
            MenuOf::Where => {
                let b = self.building.clone().unwrap_or_default();
                let repo = (self.build_places(cx).iter())
                    .any(|(dir, _, repo)| Some(dir) == b.project.as_ref() && *repo);
                let here = Act::BuildWhere(false);
                let mut rows = vec![choice(t!("designs-in-folder"), !b.worktree, here)];
                if repo {
                    let new = Act::BuildWhere(true);
                    rows.insert(0, choice(t!("composer-place-worktree"), b.worktree, new));
                }
                rows
            }
            MenuOf::Access => {
                let full = self.workspace.read(cx).full_access_in(&Scope::Design) == Ok(true);
                let at = self.build_level(cx);
                let row = |level: HandHolding| {
                    let (words, act) = (level_name(level), Act::BuildAt(level));
                    match level {
                        HandHolding::FullAccess if !full && level != at => {
                            item(words, &t!("designs-unlock-access"), act)
                        }
                        _ => choice(words, level == at, act),
                    }
                };
                HandHolding::ALL.map(row).into()
            }
            MenuOf::New => vec![
                item(t!("designs-say-what"), "", Act::Describe),
                item(t!("designs-bring-browser"), "", Act::FromBrowser),
                item(t!("designs-bring-files"), "", Act::PickFiles),
            ],
            MenuOf::Zoom => vec![
                item(t!("palette-zoom-in"), "+", Act::Closer),
                item(t!("palette-zoom-out"), "−", Act::Further),
                item(t!("palette-zoom-reset"), "0", Act::ActualSize),
                item(t!("designs-whole-board"), "1", Act::WholeBoard),
                item(t!("designs-selection"), "2", Act::Selection),
            ],
            MenuOf::Boards => {
                let mut rows: Vec<Item> = (self.boards.iter())
                    .map(|b| {
                        let on = self.kept.as_ref().is_some_and(|k| k.dir == b.dir);
                        let key = if on {
                            t!("designs-board-open")
                        } else {
                            String::new()
                        };
                        Item {
                            on,
                            ..item(b.board.name.clone(), &key, Act::Board(b.dir.clone()))
                        }
                    })
                    .collect();
                if self.kept.is_some() {
                    rows.push(Item {
                        apart: true,
                        ..item(t!("designs-new-screen"), "N", Act::New)
                    });
                    if !self.frames().is_empty() {
                        rows.push(item(t!("designs-find"), "⌘F", Act::Find)); // keys::shared in `menu`
                    }
                }
                rows.push(Item {
                    apart: true,
                    ..item(t!("designs-new-board"), "", Act::NewBoard)
                });
                if self.kept.is_some() {
                    rows.push(item(t!("designs-rename-board"), "", Act::Rename));
                    if !self.frames().is_empty() {
                        rows.push(item(t!("designs-export-board"), "", Act::ExportAll));
                    }
                }
                if self
                    .kept
                    .as_ref()
                    .is_some_and(|k| !k.board.archived.is_empty())
                {
                    rows.push(item(t!("designs-archived-screens"), "", Act::Archived));
                }
                rows
            }
            MenuOf::Export => {
                let groups = self.export_rows().into_iter().enumerate();
                let rows = groups.flat_map(|(n, group)| {
                    let rows = group.into_iter().enumerate();
                    rows.map(move |(m, (words, key, act))| Item {
                        words: words.into(),
                        key: key.into(),
                        act,
                        icon: None,
                        apart: n > 0 && m == 0,
                        on: false,
                    })
                });
                rows.collect()
            }
            MenuOf::Archived => (self.kept.iter())
                .flat_map(|k| k.board.archived.iter().rev())
                .map(|f| item(f.name.clone(), "", Act::BringBack(f.id.clone())))
                .collect(),
        }
    }

    pub(super) fn toggle_menu(&mut self, of: MenuOf, cx: &mut Context<Self>) {
        self.menu = match self.menu {
            Some((open, _)) if open == of => None,
            _ => {
                if of == MenuOf::Boards {
                    self.boards = designs::list_in(&designs::designs_dir());
                    // The open one may have a name that isn't on the disk yet.
                    if let Some(kept) = &self.kept {
                        for b in self.boards.iter_mut().filter(|b| b.dir == kept.dir) {
                            b.board.name.clone_from(&kept.board.name);
                        }
                    }
                }
                // The board that's open is where the arrows start from.
                let at = self.items(of, cx).iter().position(|i| i.on);
                Some((of, at.unwrap_or(0)))
            }
        };
        self.menu_sees = true;
        cx.notify();
    }

    /// The menu hangs at the picked frame's label.
    fn menu_at_frame(&self, of: MenuOf) -> bool {
        match of {
            MenuOf::Frame => true,
            MenuOf::Export => !self.export_all && self.one().is_some(),
            _ => false,
        }
    }

    /// The next row of the open menu, or the one before; round from either end.
    pub(super) fn menu_step(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some((of, at)) = self.menu else { return };
        let n = self.items(of, cx).len().max(1);
        self.menu = Some((of, (at + if back { n - 1 } else { 1 }) % n));
        self.menu_sees = true;
        cx.notify();
    }

    /// A key while a menu is open. A letter of the board's puts it away and is the board's.
    pub(super) fn menu_key(
        &mut self,
        k: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((of, at)) = self.menu else {
            return false;
        };
        let items = self.items(of, cx);
        match k.key.as_str() {
            "up" => self.menu_step(true, cx),
            "down" => self.menu_step(false, cx),
            "enter" | "space" => {
                if let Some(item) = items.into_iter().nth(at) {
                    self.act(item.act, window, cx);
                }
            }
            "escape" | "left" | "right" => self.menu = None,
            _ => {
                let own = match of {
                    MenuOf::Frame => ".",
                    MenuOf::Project | MenuOf::Where | MenuOf::Access | MenuOf::Export => "",
                    MenuOf::New => "n",
                    MenuOf::Zoom => "z",
                    MenuOf::Boards | MenuOf::Archived => "g",
                };
                self.menu = None;
                cx.notify();
                return k.key == own;
            }
        }
        cx.notify();
        true
    }

    pub(super) fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.focus.focus(window, cx);
        match act {
            Act::Do(what) => self.does(what, window, cx),
            Act::BuildIn(dir) => self.build_in(dir, cx),
            Act::BuildWhere(worktree) => {
                if let Some(b) = &mut self.building {
                    b.worktree = worktree;
                }
            }
            Act::BuildAt(level) => self.build_at(level, cx),
            Act::New => self.menu = Some((MenuOf::New, 0)),
            Act::Describe => {
                self.leave_takes(cx);
                self.leave_open(cx);
                self.leave_pointing(cx);
                self.pick_none(cx);
                self.write(window, cx);
            }
            Act::Find => self.ask(Asking::Find, window, cx),
            Act::FromBrowser => {
                // The page is taken where it is: the Browser opens beside the board.
                self.from_browser = true;
                self.workspace.update(cx, |_, cx| {
                    cx.emit(crate::workspace::WorkspaceEvent::OpenTool(
                        crate::workspace::PanelTool::Browser,
                    ))
                });
            }
            Act::PickFiles => self.pick_files(cx),
            Act::ActualSize => self.actual_size(cx),
            Act::WholeBoard => self.whole_board(cx),
            Act::Selection => self.to_selection(cx),
            Act::Closer => self.zoom_step(1.25, cx),
            Act::Further => self.zoom_step(0.8, cx),
            Act::Board(dir) => self.go_to(&dir, cx),
            // The keyboard is in its message box (`greets`): what's asked for first is what it's
            // about, and a name can wait.
            Act::NewBoard => self.new_board(&super::first::unnamed().shown(), cx),
            Act::Rename => self.ask(Asking::NameBoard, window, cx),
            Act::Archived => self.menu = Some((MenuOf::Archived, 0)),
            Act::BringBack(id) => self.bring_back(&id, cx),
            Act::ExportAll => self.ask_export(true, cx),
            Act::ExportAs(what) => self.export_as(what, cx),
            Act::Copy(what) => self.copy(what, cx),
        }
        cx.notify();
    }

    fn pick_files(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("designs-add").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let _ = this.update(cx, |this, cx| {
                    for path in paths {
                        this.bring_picture(bring::Source::File(path), cx);
                    }
                });
            }
        })
        .detach();
    }

    /// A quiet control: its words, and its key as a fainter letter after them.
    pub(super) fn quiet(
        &self,
        id: &'static str,
        words: &str,
        key: &str,
        on: bool,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
        self.control(id, None, words, key, on, act, cx)
    }

    /// `quiet` with an icon before its words, where they need one.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn control(
        &self,
        id: &'static str,
        icon: Option<Icon>,
        words: &str,
        key: &str,
        on: bool,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
        let theme = cx.theme();
        h_flex()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(words.to_string())
            .flex_none()
            .h(px(height::SMALL))
            .px(px(space::M))
            .gap(px(space::S))
            .rounded(px(fluent::control(radius::BUTTON)))
            .text_size(to_rems(text::LABEL))
            .text_color(theme.foreground)
            .cursor_pointer()
            .when(on, |el| el.bg(look::pressed(cx)))
            .hover(|s| s.bg(look::chip_fill(cx)))
            .children(icon)
            .child(words.to_string())
            .when(!key.is_empty(), |el| {
                el.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(crate::keys::shared(key)),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
    }

    /// What floats over the board: the one shadow there is on this page is its.
    pub(super) fn floating(&self, cx: &App) -> Div {
        div()
            .occlude()
            .bg(look::card_fill(cx))
            .border_1()
            .border_color(cx.theme().border)
            .rounded(px(fluent::surface(radius::CARD)))
            .shadow(super::floats(cx))
    }

    /// In the message box's place: what to take of the page in the Browser, or what can be done
    /// with several.
    fn strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let says = |words: SharedString| {
            div()
                .px(px(space::M))
                .text_size(to_rems(text::LABEL))
                .text_color(muted)
                .child(words)
        };
        let row = h_flex()
            .h(px(STRIP - 2.))
            .px(px(space::M))
            .gap(px(space::HAIR));
        let row = if self.from_browser {
            use crate::panels::browser::bring::Take;
            let take = |take| {
                move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| this.take(take, cx)
            };
            let words = match &self.taking {
                Some((take, _)) => bring::taking_words(*take),
                None => t!("designs-from-browser"),
            };
            let part = take(Take::Part);
            row.child(says(words.into()))
                .child(self.quiet(
                    "designs-in-view",
                    &t!("designs-in-view"),
                    "V",
                    false,
                    take(Take::InView),
                    cx,
                ))
                .child(self.quiet(
                    "designs-whole",
                    &t!("designs-whole-page"),
                    "W",
                    false,
                    take(Take::Whole),
                    cx,
                ))
                .child(self.quiet("designs-part", &t!("designs-a-part"), "P", false, part, cx))
                .child(self.quiet(
                    "designs-done",
                    &t!("designs-done"),
                    "Esc",
                    false,
                    |this, _, cx| this.leave_browser(cx),
                    cx,
                ))
        } else {
            row.child(says(t!("designs-picked", count = self.picked.len()).into()))
                .child(self.quiet(
                    "designs-build",
                    &t!("designs-build-these"),
                    "B",
                    false,
                    |this, window, cx| this.ask_build(window, cx),
                    cx,
                ))
                .child(self.quiet(
                    "designs-export",
                    &t!("designs-export"),
                    "⌘E", // keys::shared in `quiet`
                    self.menu.is_some_and(|(of, _)| of == MenuOf::Export),
                    |this, _, cx| this.ask_export(false, cx),
                    cx,
                ))
                .child(self.quiet(
                    "designs-to-group",
                    &t!("designs-to-group"),
                    "⌘G", // keys::shared in `quiet`
                    false,
                    |this, window, cx| this.ask(Asking::NameGroup, window, cx),
                    cx,
                ))
                .child(self.quiet(
                    "designs-archive",
                    &t!("thread-archive-confirm"),
                    "⌫", // keys::shared in `quiet`
                    false,
                    |this, _, cx| this.archive(cx),
                    cx,
                ))
        };
        self.floating(cx)
            .id("designs-strip")
            .test_support()
            .child(row)
            .into_any_element()
    }

    /// What's at the board's foot now.
    fn foot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // The panel has it, whatever else is here.
        if self.chat_open {
            self.tell_box(window, cx);
        }
        match self.asking {
            Some(what) if self.asks_below() => self.asking_strip(what, cx),
            _ if self.building.is_some() => self.build_box(window, cx),
            _ if self.from_browser || self.picked.len() > 1 => self.strip(cx),
            _ if self.chat_open => div().into_any_element(),
            _ => self.slim_box(window, cx),
        }
    }

    /// The strip while it asks for words: a name, or what to find.
    fn asking_strip(&mut self, what: Asking, cx: &mut Context<Self>) -> AnyElement {
        let found = (what == Asking::Find && !self.input.read(cx).value().trim().is_empty())
            .then(|| self.found(cx).is_empty());
        self.floating(cx)
            .id("designs-asks")
            .test_support()
            .w(px(420.))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.stop_asking(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                cx.stop_propagation();
                this.answered(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                this.find_on(false, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                this.find_on(true, cx);
            }))
            .child(
                h_flex()
                    .h(px(STRIP - 2.))
                    .px(px(space::M))
                    .gap(px(space::M))
                    .child(
                        Input::new(&self.input)
                            .appearance(false)
                            .small()
                            .flex_1()
                            .text_size(to_rems(text::BODY)),
                    )
                    .when(found == Some(true), |el| {
                        el.child(
                            div()
                                .px(px(space::S))
                                .text_size(to_rems(text::LABEL))
                                .text_color(cx.theme().muted_foreground)
                                .child(t!("designs-none-by-name")),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The screen the keyboard is on, for a screen reader: with the board's focus it has the
    /// reader's, so arriving on one is read, once, and so is what becomes of it while one is there.
    /// An open menu's row has it instead, or a field that's written in.
    fn here(&mut self, window: &Window, cx: &App) -> Option<AnyElement> {
        let reads = self.menu.is_none() && self.focus.is_focused(window);
        let (all, now, (n, of)) = self.spoken_here(cx).filter(|_| reads)?;
        let now = if super::PLACE_IS_SAID { now } else { all };
        let id = self.at()?.id.clone();
        // One that was ready isn't any more once it's looked at: what was so on the way in is what
        // there is to say, until something else about it changes.
        let came = self.came.as_ref();
        let came = came.filter(|came| came.id == id && came.since == now);
        let words = came.map_or(now, |came| came.words.clone());
        let f = self.at()?;
        let at = |board: f32, corner: f32| px((board - corner) * self.cam.z);
        let place = div()
            .absolute()
            .left(at(f.x, self.cam.x))
            .top(at(f.y, self.cam.y))
            .w(px(f.w * self.cam.z))
            .h(px(f.h * self.cam.z))
            .id(SharedString::from(format!("designs-at-{}", f.id)))
            .role(Role::ListBoxOption)
            .aria_label(words)
            .aria_position_in_set(n)
            .aria_size_of_set(of)
            .aria_active_descendant();
        Some(place.into_any_element())
    }

    fn menu(&mut self, of: MenuOf, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let items = self.items(of, cx);
        // More boards than fit: the row the arrows are at is in sight, lines counted as rows are.
        if std::mem::take(&mut self.menu_sees) {
            let lines = items.iter().take(at + 1).filter(|i| i.apart).count();
            self.menu_scroll.scroll_to_item(at + lines);
        }
        let (muted, line) = (cx.theme().muted_foreground, cx.theme().border);
        let mark = cx.theme().foreground.opacity(0.1);
        let rows: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .flat_map(|(n, item)| {
                let act = item.act.clone();
                let (called, key) = item.spoken();
                let rule = (item.apart).then(|| {
                    div()
                        .my(px(space::XS))
                        .mx(px(space::M))
                        .h(px(1.))
                        .bg(line)
                        .into_any_element()
                });
                let row = crate::ui::menu_row(("designs-menu", n), n == at, cx)
                    .test_support()
                    .role(Role::MenuItem)
                    .aria_label(called)
                    .when_some(key, |el, key| {
                        el.aria_keyshortcuts(crate::keys::shared(&key))
                    })
                    // The board keeps the keyboard, so a screen reader is told of the row.
                    .when(n == at, |el| el.aria_active_descendant())
                    // Where Return goes is plain to see: the menu's own shade for it is nearly
                    // that of its ground. The pointer moves the same mark.
                    .children((n == at).then(|| {
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(fluent::control(radius::BUTTON)))
                            .bg(mark)
                    }))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some((_, at)) = &mut this.menu
                            && *at != n
                        {
                            *at = n;
                            cx.notify();
                        }
                    }))
                    .children(item.icon.map(|icon| {
                        div()
                            .flex_none()
                            .pr(px(space::HAIR))
                            .child(Icon::new(icon).size(px(14.)).text_color(muted))
                    }))
                    .child(div().flex_1().min_w_0().truncate().child(item.words))
                    .child(
                        div()
                            .flex_none()
                            .text_size(to_rems(text::LABEL))
                            .text_color(muted)
                            .child(crate::keys::shared(&item.key)),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.act(act.clone(), window, cx)),
                    )
                    .into_any_element();
                rule.into_iter().chain([row])
            })
            .collect();
        self.floating(cx)
            .id("designs-menu")
            .test_support()
            .role(Role::Menu)
            .aria_label(match of {
                MenuOf::Frame => t!("designs-menu-screen"),
                MenuOf::Project => t!("settings-page-project"),
                MenuOf::Where => t!("hub-where"),
                MenuOf::Access => t!("bot-upkeep-may-do"),
                MenuOf::New => t!("designs-new-screen"),
                MenuOf::Zoom => t!("keys-zoom"),
                MenuOf::Boards => t!("designs-menu-boards"),
                MenuOf::Archived => t!("designs-menu-archived"),
                MenuOf::Export => t!("designs-export").trim_end_matches('…').to_string(),
            })
            .w(px(match of {
                _ if self.menu_at_frame(of) => super::label::MENU,
                _ => MENU_WIDE,
            }))
            .max_h(px(420.))
            .overflow_y_scroll()
            .track_scroll(&self.menu_scroll)
            .p(px(space::XS))
            .children(rows)
            .into_any_element()
    }

    fn sheet(&mut self, cx: &mut Context<Self>) -> AnyElement {
        // keys: localized where used
        let left = vec![
            (t!("designs-keys-walk"), "← → ↑ ↓".into()),
            (t!("designs-keys-next"), "⇥  ⇧⇥".into()),
            (
                t!("designs-keys-pick"),
                t!("designs-press-arrow", key = "⇧"),
            ),
            (
                t!("designs-keys-move"),
                t!("designs-press-arrow", key = "⌥"),
            ),
            (t!("designs-keys-open"), "↩".into()),
            (t!("designs-keys-leave"), "Esc".into()),
            (t!("designs-keys-list"), "L".into()),
            (t!("designs-find"), "⌘F".into()),
            (t!("designs-keys-name"), "F2".into()),
            (t!("keys-zoom"), "Z".into()),
            (t!("palette-zoom-reset"), "0".into()),
            (t!("designs-whole-board"), "1".into()),
            (t!("designs-selection"), "2".into()),
            (
                t!("designs-hand"),
                format!("H  {}", t!("designs-press-hold", key = t!("designs-space"))),
            ),
            (t!("designs-select"), "V".into()),
        ];
        let right = vec![
            (t!("designs-keys-change"), "/".into()),
            (t!("designs-five"), "T".into()),
            (
                t!("designs-keys-as-it-is"),
                t!("designs-press-hold", key = "O"),
            ),
            (t!("designs-improve"), "I".into()),
            (t!("designs-point"), "P".into()),
            (t!("designs-build-this"), "B".into()),
            (t!("designs-keys-all"), ".".into()),
            (t!("designs-new-screen"), "N".into()),
            (t!("designs-keys-follow"), "F  X".into()),
            (t!("designs-keys-export"), "⌘E".into()),
            (t!("designs-keys-copy"), "⌘C  ⇧⌘C".into()),
            (t!("designs-keys-paste"), "⌘V".into()),
            (t!("designs-to-group"), "⌘G".into()),
            (t!("designs-keys-boards"), "G".into()),
            (t!("thread-archive-confirm"), "⌫".into()),
            (t!("designs-keys-undo"), "⌘Z  ⇧⌘Z".into()),
        ];
        // keys: end
        let muted = cx.theme().muted_foreground;
        let column = |rows: Vec<(String, String)>| {
            v_flex()
                .flex_1()
                .min_w_0()
                .children(rows.into_iter().map(|(words, key)| {
                    h_flex()
                        .h(px(height::REGULAR))
                        .gap(px(space::L))
                        .text_size(to_rems(text::LABEL))
                        .child(div().flex_1().min_w_0().truncate().child(words))
                        .child(
                            div()
                                .flex_none()
                                .text_color(muted)
                                .child(crate::keys::shared(&key)),
                        )
                }))
        };
        self.floating(cx)
            .id("designs-shortcuts")
            .test_support()
            .role(Role::Dialog)
            .aria_label(t!("designs-shortcuts"))
            .w(px(620.))
            .max_w_full()
            .p(px(space::XL))
            .child(
                div()
                    .pb(px(space::M))
                    .text_size(to_rems(text::TITLE))
                    .font_semibold()
                    .child(t!("designs-shortcuts")),
            )
            .child(
                h_flex()
                    .items_start()
                    .gap(px(space::SECTION))
                    .child(column(left))
                    .child(column(right)),
            )
            .into_any_element()
    }

    /// The pages an agent is at, those that need the person, and those they haven't seen, each in
    /// the order they're read.
    fn standing(&self) -> [Vec<String>; 3] {
        let mut all = [vec![], vec![], vec![]];
        for id in designs::walk::reading(self.frames()) {
            let status = self.frame(&id).and_then(|f| self.status(f));
            let n = match status {
                Some(Status::Works(..)) => 0,
                Some(Status::Waits(..) | Status::Left(_)) => 1,
                Some(Status::New(_)) => 2,
                Some(Status::Rests(_)) | None => continue,
            };
            all[n].push(id);
        }
        all
    }

    /// The next of `ids` after the page that's picked, round from the last.
    fn to_next_of(&mut self, n: usize, cx: &mut Context<Self>) {
        let ids = &self.standing()[n];
        let at = (self.at()).and_then(|f| ids.iter().position(|id| *id == f.id));
        let next = at.map_or(0, |at| (at + 1) % ids.len());
        if let Some(id) = ids.get(next).cloned() {
            self.go_to_page(&id, cx);
        }
    }

    /// What the title bar says of the board, to be drawn again only when that changes.
    pub fn title_words(&self) -> TitleWords {
        (
            self.board_name(),
            format!("{}%", (self.cam.z * 100.).round()).into(),
            self.menu.is_some(),
            self.sheet,
            self.title_part(),
            self.counts(),
        )
    }

    fn counts(&self) -> [usize; 3] {
        match self.choosing.is_some() || self.open.is_some() {
            true => [0; 3],
            false => self.standing().map(|ids| ids.len()),
        }
    }

    /// What the title bar's path goes on to from the board.
    pub fn title_part(&self) -> Vec<SharedString> {
        match &self.choosing {
            Some(c) => {
                let words = match c.takes.len() {
                    TAKES => t!("designs-five"),
                    _ => t!("designs-versions"),
                };
                vec![c.name.clone(), words.into()]
            }
            None => vec![],
        }
    }

    /// How many pages stand so, which leads to the next of them.
    fn count(&self, n: usize, count: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        if count == 0 {
            return None;
        }
        let (id, words, ink) = match n {
            0 => (
                "designs-n-working",
                t!("designs-n-working", count = count),
                crate::palette::working(cx),
            ),
            1 => (
                "designs-n-need-you",
                t!("designs-n-need-you", count = count),
                crate::palette::needs_you_text(cx),
            ),
            _ => (
                "designs-n-new",
                t!("designs-n-new", count = count),
                crate::palette::emerald(cx),
            ),
        };
        let mark = match n {
            0 => crate::pr_card::ring_spinner(10., ink, cx),
            _ => div()
                .flex_none()
                .size(px(6.))
                .rounded_full()
                .bg(if n == 1 {
                    crate::palette::needs_you(cx)
                } else {
                    ink
                })
                .into_any_element(),
        };
        let over = look::chip_fill(cx);
        Some(
            h_flex()
                .id(id)
                .role(Role::Button)
                .aria_label(words.clone())
                .keyboard_reachable(cx)
                .test_support()
                .flex_none()
                .h(px(height::SMALL))
                .px(px(space::S))
                .gap(px(space::S))
                .rounded(px(fluent::control(radius::BUTTON)))
                .text_size(to_rems(text::LABEL))
                .text_color(ink)
                .cursor_pointer()
                .hover(move |s| s.bg(over))
                .child(mark)
                .child(words)
                .tip(t!("designs-to-next"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.done_asking(window, cx);
                    this.focus.focus(window, cx);
                    this.to_next_of(n, cx)
                }))
                .into_any_element(),
        )
    }

    /// The title bar's right end on this page: how the pages stand, how close the view is, and the
    /// keys.
    pub fn title_controls(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let zoom = format!("{}%", (self.cam.z * 100.).round());
        let muted = cx.theme().muted_foreground;
        let (menu, sheet) = (
            self.menu.is_some_and(|(of, _)| of == MenuOf::Zoom),
            self.sheet,
        );
        let counts = self.counts();
        let counts: Vec<_> = (counts.into_iter().enumerate())
            .filter_map(|(n, count)| self.count(n, count, cx))
            .collect();
        let shape = |id: &'static str, on: bool, cx: &App| {
            let over = look::chip_fill(cx);
            h_flex()
                .id(id)
                .role(Role::Button)
                .flex_none()
                .h(px(height::SMALL))
                .rounded(px(fluent::control(radius::BUTTON)))
                .text_size(to_rems(text::LABEL))
                .text_color(muted)
                .cursor_pointer()
                .when(on, |el| el.bg(look::pressed(cx)))
                .hover(move |s| s.bg(over))
        };
        let shortcuts = t!("designs-shortcuts");
        h_flex()
            .gap(px(space::HAIR))
            .children(counts)
            .child(
                shape("designs-zoom", menu, cx)
                    .aria_label(t!("designs-zoom-at", zoom = &zoom))
                    .aria_expanded(menu)
                    .keyboard_reachable(cx)
                    .test_support()
                    .px(px(space::S))
                    .child(zoom)
                    .tip(t!("keys-zoom"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.toggle_menu(MenuOf::Zoom, cx)
                    })),
            )
            .child(
                shape("designs-keys", sheet, cx)
                    .aria_label(shortcuts.clone())
                    .aria_expanded(sheet)
                    .keyboard_reachable(cx)
                    .test_support()
                    .w(px(height::SMALL))
                    .justify_center()
                    .child(Icon::new(Lucide::CircleQuestionMark).size(px(15.)))
                    .tip(format!("{shortcuts}  ?"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.sheet = !this.sheet;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// The board's name in the title bar, which leads to the others.
    pub fn boards_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.toggle_menu(MenuOf::Boards, cx);
    }
}

/// The board's name, the zoom, whether a menu and the shortcuts are open, what the path goes on to,
/// and how many pages are worked on, need the person and are new.
pub type TitleWords = (
    SharedString,
    SharedString,
    bool,
    bool,
    Vec<SharedString>,
    [usize; 3],
);

impl Render for DesignsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("DesignsView");
        self.wake(cx);
        if std::mem::take(&mut self.greets) {
            self.write(window, cx);
        }
        // Somebody who's typing elsewhere by now stays there.
        if std::mem::take(&mut self.asks_which) && self.focus.is_focused(window) {
            self.write(window, cx);
        }
        if std::mem::take(&mut self.picks_model) {
            // Its arrows and its search need the keyboard to be there.
            self.write(window, cx);
            let composer = self.composer(window, cx);
            composer.update(cx, |c, cx| c.open_models(cx));
        }
        self.follow_blank(cx);
        // What's laid out over the board goes where the frames are painted.
        self.tick();
        let view = cx.entity();
        let board = canvas(
            {
                let view = view.clone();
                move |bounds, window, cx| {
                    let scale = window.scale_factor();
                    if view.update(cx, |this, cx| this.laid_out(bounds, scale, cx)) {
                        window.request_animation_frame();
                    }
                    window.insert_hitbox(bounds, HitboxBehavior::Normal)
                }
            },
            move |bounds, hit, window, cx| {
                view.update(cx, |this, cx| {
                    this.paint(bounds, window, cx);
                    this.hit = Some(hit);
                });
            },
        )
        .absolute()
        .size_full();
        // Under the board's name in the title bar.
        let at_name = (self.name_at.get() - self.corner.x)
            .min(px(self.room.0 - MENU_WIDE - space::M))
            .max(px(space::M));
        let (over, middle) = self.toasts_over(window, cx);
        crate::root::place_toasts(over, Some(middle), window, cx);
        let here = self.here(window, cx);
        if self.arrived && here.is_some() {
            (self.arrived, self.said) = (false, SharedString::default());
        }
        let foot = self.foot(window, cx);
        let at_label = self.at_label(window, cx);
        let hangs = self.hangs(cx);
        let sheets = self.sheets(cx);
        let parts = self.parts_at_work(cx);
        let pages = self.page_list(cx);
        let tools = self.tools(cx);
        // The middle of what the list of pages leaves.
        let beside = px(self.covered().0);
        let floor = FLOATS + self.floor(cx) + space::M;
        let menu = (self.menu).map(|(of, at)| {
            let at_frame = self.menu_at_frame(of).then(|| {
                let rows = self.items(of, cx);
                let rules = rows.iter().filter(|i| i.apart).count() as f32;
                let tall = rows.len() as f32 * ROW + rules * RULE + 2. * space::XS + 2.;
                self.menu_at(tall, window, cx)
            });
            (of, at_frame, self.menu(of, at, cx))
        });
        let sheet = self.sheet.then(|| self.sheet(cx));
        let middle = (self.trouble.as_ref()).map(|why| {
            div()
                .text_size(to_rems(text::BODY))
                .child(why.shown().into_owned())
        });
        div()
            .id("designs")
            .test_support()
            .key_context("Designs")
            .role(Role::Application)
            .aria_label(self.board_name())
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(draw::ground(cx))
            .when(self.has_hand(), |el| {
                el.cursor(match self.drag.is_some() {
                    true => CursorStyle::ClosedHand,
                    false => CursorStyle::OpenHand,
                })
            })
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                // The strip's own field has its keys to itself.
                if this.focus.is_focused(window) && this.key(ev, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(
                |this, ev: &KeyUpEvent, _, cx| match ev.keystroke.key.as_str() {
                    "o" => this.hold(false, cx),
                    "space" if std::mem::take(&mut this.held_hand) => cx.notify(),
                    _ => {}
                },
            ))
            .on_action(
                cx.listener(|this, _: &NextScreen, window, cx| this.tabbed(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousScreen, window, cx| this.tabbed(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ExportScreens, _, cx| this.ask_export(false, cx)))
            .on_action(
                cx.listener(|this, _: &CopyPage, _, cx| this.copy(super::export::Copied::Html, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev, window, cx| this.mouse_down(ev, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev, window, cx| this.menu_down(ev, window, cx)),
            )
            .on_mouse_move(cx.listener(|this, ev, _, cx| this.mouse_moved(ev, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev, _, cx| this.mouse_up(ev, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, ev, _, cx| this.mouse_up(ev, cx)),
            )
            .on_scroll_wheel(cx.listener(|this, ev, _, cx| this.wheel(ev, cx)))
            .on_pinch(cx.listener(|this, ev, _, cx| this.pinch(ev, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.focus.focus(window, cx);
                for path in paths.paths() {
                    this.bring_picture(bring::Source::File(path.clone()), cx);
                }
            }))
            .child(board)
            .children(here)
            .when_some(middle, |el, middle| {
                el.child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(middle),
                )
            })
            .children(sheets)
            .children(parts)
            .children(hangs)
            .children(at_label)
            .children(pages)
            .children(tools)
            .child(
                h_flex()
                    .absolute()
                    .bottom(px(FLOATS))
                    .left(beside)
                    .right_0()
                    .justify_center()
                    .child(foot),
            )
            .when_some(menu, |el, (of, at, menu)| {
                let place = div().absolute();
                let at = at.unwrap_or_default();
                el.child(match of {
                    MenuOf::Frame => place.top(at.y).left(at.x).child(menu),
                    MenuOf::Export if self.menu_at_frame(of) => {
                        place.top(at.y).left(at.x).child(menu)
                    }
                    // The board's own, from its name.
                    MenuOf::Export if self.export_all => {
                        place.top(px(space::XS)).left(at_name).child(menu)
                    }
                    // From the button in the list of pages, beside it.
                    MenuOf::New if self.pages_out() => (place.top(px(super::float::TOP)))
                        .left(px(super::float::BESIDE_PAGES + space::M))
                        .child(menu),
                    MenuOf::Export
                    | MenuOf::New
                    | MenuOf::Project
                    | MenuOf::Where
                    | MenuOf::Access => place
                        .bottom(px(floor))
                        .left(beside)
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(menu),
                    MenuOf::Zoom => place.top(px(space::XS)).right(px(space::M)).child(menu),
                    MenuOf::Boards | MenuOf::Archived => {
                        place.top(px(space::XS)).left(at_name).child(menu)
                    }
                })
            })
            .when_some(sheet, |el, sheet| {
                el.child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(sheet),
                )
            })
            .child(
                div()
                    .id("designs-said")
                    .role(Role::Status)
                    .aria_live(Live::Polite)
                    .aria_label(self.said.clone())
                    .absolute()
                    .size_0(),
            )
    }
}
