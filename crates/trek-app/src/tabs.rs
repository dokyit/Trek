//! The tab strip along the top of the chat: the threads open in the project on screen, a "New
//! thread" tab while a draft is open there, and + for another. Click to bring a tab forward, ×
//! (or ⌘W) to close it, drag to reorder, ⌃Tab / ⌃⇧Tab to step through. See `workspace::tabs`.

use crate::fluent;
use crate::palette;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use crate::workspace::{Route, Workspace};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use trek_core::RunState;

pub const HEIGHT: f32 = 38.;
/// No tab narrower: past this the strip scrolls, rather than cutting titles to a letter or two.
pub const TAB_MIN_WIDTH: f32 = 120.;
const FADE: f32 = 28.;

thread_local! {
    /// The strip is drawn afresh each frame and there's one (in the main window): where it's
    /// scrolled to lives here.
    static SCROLL: ScrollHandle = ScrollHandle::new();
    /// The tab last brought into view, so a new front tab is scrolled to once, not every frame.
    static SHOWN_FRONT: RefCell<Option<(String, usize)>> = const { RefCell::new(None) };
    /// What the strip was last drawn with: whether it overflowed, and was scrolled off its start
    /// or its end. Measured after layout; a change draws it again (`watch_overflow`).
    static DRAWN: Cell<(bool, bool, bool)> = const { Cell::new((false, false, false)) };
}

/// Whether the strip's tabs overflow it, and whether some are cut off at its start and its end.
fn overflow(scroll: &ScrollHandle) -> (bool, bool, bool) {
    let max = scroll.max_offset().x;
    let at = -scroll.offset().x;
    let over = max > px(0.5);
    (over, over && at > px(0.5), over && at < max - px(0.5))
}

/// A tab being dragged to a new place in the strip.
#[derive(Clone)]
struct DraggedTab {
    id: String,
    title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px(px(10.))
            .h(px(28.))
            .flex()
            .items_center()
            .rounded(px(fluent::control(radius::BUTTON)))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .text_size(px(text::BODY))
            .text_color(theme.foreground)
            .child(self.title.clone())
    }
}

/// What a tab's thread is, for its glyph when nothing needs saying about its state.
#[derive(Clone)]
enum Kind {
    /// It waits on the user: for a plan's go-ahead, an answer, a secret or a yes.
    Asking(Option<AskKind>),
    /// A Study session.
    Study,
    /// A sub-agent's thread, run for another.
    SubAgent,
    /// A thread in its own worktree.
    Worktree,
    /// Any other thread: its agent.
    Agent(trek_core::AgentId),
}

#[derive(Clone, Copy)]
enum AskKind {
    Plan,
    Questions,
    Secret,
}

impl Kind {
    fn of(ws: &Workspace, t: &trek_core::store::Thread, study: &std::path::Path) -> Kind {
        if let Some(p) = ws.live.get(&t.id).and_then(|l| l.permissions.first()) {
            return Kind::Asking(p.prompt.as_ref().map(|p| match p {
                trek_agents::Prompt::Plan(_) => AskKind::Plan,
                trek_agents::Prompt::Questions(_) => AskKind::Questions,
                trek_agents::Prompt::Secret { .. } => AskKind::Secret,
            }));
        }
        if crate::sidebar::look::is_study(t, study) {
            Kind::Study
        } else if t.parent_id.is_some() {
            Kind::SubAgent
        } else if t.worktree.is_some() {
            Kind::Worktree
        } else {
            Kind::Agent(t.agent.clone())
        }
    }
}

/// A tab's glyph and the word a screen reader gives it: what its thread waits on, the loader
/// while it works, a mark when it failed or finished unread (in the sidebar's colours), else
/// what kind of thread it is. One glyph says it, so tabs differ by what they hold rather than
/// all showing the same agent's logo with a dot beside it.
fn glyph(
    kind: &Kind,
    state: RunState,
    sub_asking: bool,
    unread: bool,
    cx: &App,
) -> (AnyElement, &'static str) {
    use crate::assets::Lucide;
    let theme = cx.theme();
    let icon = |icon: Lucide, color: Hsla| {
        Icon::new(icon)
            .size(px(13.))
            .text_color(color)
            .into_any_element()
    };
    let ember = palette::needs_you(cx);
    match (kind, state) {
        (Kind::Asking(Some(AskKind::Plan)), _) => {
            (icon(Lucide::ListChecks, ember), "Plan to review")
        }
        (Kind::Asking(Some(AskKind::Questions)), _) => (
            icon(Lucide::MessageCircleQuestionMark, ember),
            "Question for you",
        ),
        (Kind::Asking(Some(AskKind::Secret)), _) => (icon(Lucide::Key, ember), "Secret asked for"),
        (Kind::Asking(None), _) => (icon(Lucide::Hand, ember), "Waiting for approval"),
        (_, RunState::Idle) if sub_asking => (icon(Lucide::Hand, ember), "A sub-agent is asking"),
        // Still: a turning loader would redraw the whole window every frame.
        (_, RunState::Working) => (
            Icon::new(Lucide::LoaderCircle)
                .size(px(13.))
                .rotate(radians(crate::sidebar::look::loader_step()))
                .text_color(palette::working(cx))
                .into_any_element(),
            "Working",
        ),
        (_, RunState::NeedsYou) => (icon(Lucide::Hand, ember), "Needs you"),
        (_, RunState::Failed) => (icon(Lucide::CircleX, palette::failed(cx)), "Failed"),
        (_, RunState::Idle) if unread => {
            (icon(Lucide::CircleCheck, palette::emerald(cx)), "Finished")
        }
        (Kind::Study, _) => (icon(Lucide::GraduationCap, theme.muted_foreground), "Study"),
        (Kind::SubAgent, _) => (
            icon(Lucide::CornerDownRight, theme.muted_foreground),
            "Sub-agent",
        ),
        (Kind::Worktree, _) => (icon(Lucide::GitBranch, theme.muted_foreground), "Worktree"),
        (Kind::Agent(agent), _) => (
            crate::ui::agent_logo(agent, px(13.), cx).into_any_element(),
            "Thread",
        ),
    }
}

/// The strip for the main window, or `None` where there's none (off threads and drafts, or a
/// draft with no tabs open in its project).
pub fn strip(workspace: &Entity<Workspace>, glass: bool, cx: &App) -> Option<AnyElement> {
    let ws = workspace.read(cx);
    // On Windows' glass the strip sits on a solid pane, so it's drawn as it is without glass.
    let glass = glass && !crate::ui::solid_panes(ws.glass());
    let tabs = ws.tabs_here();
    let draft = matches!(ws.route, Route::Draft { .. });
    if tabs.is_empty() {
        return None;
    }
    let front = match &ws.route {
        Route::Thread(id) => Some(id.clone()),
        _ => None,
    };
    let new_project = match &ws.route {
        Route::Thread(id) => ws.thread(id).and_then(|t| {
            if t.project_id.is_none() {
                None
            } else {
                ws.draft_folder(t)
            }
        }),
        Route::Draft { project } => project.clone(),
        _ => None,
    };
    let theme = cx.theme().clone();
    let needs = ws.waiting_on_sub_agents();
    let sub_needs: Vec<bool> = tabs.iter().map(|t| needs.contains(&t.id)).collect();
    let study = trek_core::study::root();
    let items: Vec<(String, SharedString, Kind, RunState, bool, bool)> = tabs
        .iter()
        .zip(sub_needs)
        .map(|(t, sub)| {
            (
                t.id.clone(),
                SharedString::from(t.title.clone()),
                Kind::of(ws, t, &study),
                t.run_state,
                t.is_unseen(),
                sub,
            )
        })
        .collect();
    let count = items.len();
    let scroll = SCROLL.with(|s| s.clone());
    // A tab newly in front (or the draft's) is scrolled into view, once.
    let front_ix = match &front {
        Some(id) => items.iter().position(|t| &t.0 == id),
        None => draft.then_some(count),
    };
    if let Some(ix) = front_ix {
        let key = (front.clone().unwrap_or_default(), count);
        if SHOWN_FRONT.with(|s| s.borrow().as_ref() != Some(&key)) {
            SHOWN_FRONT.with(|s| *s.borrow_mut() = Some(key));
            scroll.scroll_to_item(ix);
        }
    }
    let (over, cut_start, cut_end) = overflow(&scroll);
    DRAWN.with(|d| d.set((over, cut_start, cut_end)));
    // Every tab, for the overflow menu.
    let all: Vec<(String, SharedString, bool)> = items
        .iter()
        .map(|t| {
            (
                t.0.clone(),
                t.1.clone(),
                front.as_deref() == Some(t.0.as_str()),
            )
        })
        .collect();
    let mut row = h_flex()
        .id("tab-strip-tabs")
        .test_support()
        .size_full()
        .gap(px(2.))
        .overflow_x_scroll()
        .track_scroll(&scroll);
    for (ix, (id, title, kind, state, unseen, sub)) in items.into_iter().enumerate() {
        let active = front.as_deref() == Some(id.as_str());
        let glyph = glyph(&kind, state, sub, unseen && !active, cx);
        let (ws_open, ws_close, ws_drop) =
            (workspace.clone(), workspace.clone(), workspace.clone());
        let (open_id, close_id, drop_to) = (id.clone(), id.clone(), ix);
        let (ws_menu, menu_id, middle_id, ws_middle) = (
            workspace.downgrade(),
            id.clone(),
            id.clone(),
            workspace.clone(),
        );
        let dragged = DraggedTab {
            id: id.clone(),
            title: title.clone(),
        };
        let tab = h_flex()
            .id(SharedString::from(format!("tab-{id}")))
            .test_support()
            .group(SharedString::from(format!("tab-{id}")))
            .flex_none()
            .max_w(px(220.))
            .min_w(px(TAB_MIN_WIDTH))
            .h(px(28.))
            .pl(px(9.))
            .pr(px(4.))
            .gap(px(7.))
            .rounded(px(fluent::control(radius::BUTTON)))
            .text_size(px(text::BODY))
            .cursor_pointer()
            .when(active, |el| {
                el.bg(if glass {
                    theme.foreground.opacity(0.1)
                } else {
                    theme.foreground.opacity(0.075)
                })
                .text_color(theme.foreground)
                .font_weight(FontWeight::MEDIUM)
            })
            .when(!active, |el| {
                el.text_color(theme.muted_foreground).hover(|s| {
                    s.bg(theme.foreground.opacity(0.04))
                        .text_color(theme.foreground)
                })
            })
            .child(
                div()
                    .id(SharedString::from(format!("tab-glyph-{id}")))
                    .test_support()
                    .flex_none()
                    .role(Role::Label)
                    .aria_value(glyph.1)
                    .child(glyph.0),
            )
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(
                div()
                    .id(SharedString::from(format!("tab-close-{id}")))
                    .flex_none()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .when(!active, |el| {
                        el.invisible()
                            .group_hover(SharedString::from(format!("tab-{id}")), |s| s.visible())
                    })
                    .hover(|s| s.bg(theme.foreground.opacity(0.1)))
                    .child(
                        Icon::new(IconName::Close)
                            .xsmall()
                            .text_color(theme.muted_foreground),
                    )
                    .tip(crate::keys::shared(
                        "Close tab (⌘W)", // keys::shared
                    ))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        let id = close_id.clone();
                        ws_close.update(cx, |ws, cx| ws.close_tab(&id, cx));
                    }),
            )
            .on_click(move |_, _, cx| {
                let id = open_id.clone();
                ws_open.update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx));
            })
            // A middle click closes it, as in a browser.
            .on_mouse_up(MouseButton::Middle, move |_, _, cx| {
                let id = middle_id.clone();
                ws_middle.update(cx, |ws, cx| ws.close_tab(&id, cx));
            })
            .on_drag(dragged, |d: &DraggedTab, _, _, cx| cx.new(|_| d.clone()))
            .drag_over::<DraggedTab>(move |s, _, _, cx| s.bg(cx.theme().foreground.opacity(0.08)))
            .on_drop(move |d: &DraggedTab, _, cx| {
                let id = d.id.clone();
                ws_drop.update(cx, |ws, cx| ws.move_tab(&id, drop_to, cx));
            })
            // The row's menu, with closing first.
            .context_menu(move |menu, window, cx| {
                use crate::thread_menu;
                let Some(f) = ws_menu
                    .upgrade()
                    .and_then(|ws| thread_menu::Facts::read(ws.read(cx), &menu_id))
                else {
                    return menu;
                };
                let close = {
                    let (ws, id) = (ws_menu.clone(), menu_id.clone());
                    PopupMenuItem::new("Close tab").on_click(move |_, _, cx| {
                        let _ = ws.update(cx, |ws, cx| ws.close_tab(&id, cx));
                    })
                };
                let close_others = {
                    let (ws, id) = (ws_menu.clone(), menu_id.clone());
                    PopupMenuItem::new("Close other tabs")
                        .disabled(count < 2)
                        .on_click(move |_, _, cx| {
                            let _ = ws.update(cx, |ws, cx| ws.close_other_tabs(&id, cx));
                        })
                };
                let menu = menu
                    .min_w(px(210.))
                    .item(close)
                    .item(close_others)
                    .separator()
                    .item(thread_menu::open_in_new_window(&ws_menu, &menu_id))
                    .item(thread_menu::open_beside(&ws_menu, &menu_id))
                    .separator();
                thread_menu::state_items(menu, &ws_menu, &f, window, cx)
            });
        row = row.child(tab);
    }
    if draft {
        row = row.child(
            h_flex()
                .id("tab-draft")
                .test_support()
                .flex_none()
                .h(px(28.))
                .px(px(10.))
                .gap(px(7.))
                .rounded(px(fluent::control(radius::BUTTON)))
                .text_size(px(text::BODY))
                .font_weight(FontWeight::MEDIUM)
                .bg(theme.foreground.opacity(if glass { 0.1 } else { 0.075 }))
                .text_color(theme.foreground)
                .child(
                    Icon::new(crate::assets::Lucide::SquarePen)
                        .size(px(12.))
                        .text_color(theme.muted_foreground),
                )
                .child("New thread"),
        );
    }
    let ws_new = workspace.clone();
    // Tabs cut off at an edge fade out there, and a menu lists them all.
    let bg = crate::ui::panel_bg(ws.glass(), cx);
    let fade = |id: &'static str, left: bool| {
        let (from, to) = if left {
            (bg, bg.opacity(0.))
        } else {
            (bg.opacity(0.), bg)
        };
        div()
            .id(id)
            .test_support()
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(FADE))
            .when(left, |el| el.left_0())
            .when(!left, |el| el.right_0())
            .bg(linear_gradient(
                90.,
                linear_color_stop(from, 0.),
                linear_color_stop(to, 1.),
            ))
    };
    let tabs = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(row)
        .when(cut_start, |el| el.child(fade("tab-fade-start", true)))
        .when(cut_end, |el| el.child(fade("tab-fade-end", false)))
        .child(watch_overflow(scroll));
    let menu = over.then(|| {
        let ws = workspace.clone();
        crate::ui::icon_button("tab-overflow", IconName::ChevronDown, "All tabs")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                menu = menu
                    .min_w(px(220.))
                    .max_w(px(360.))
                    .max_h(px(420.))
                    .scrollable(true);
                for (id, title, active) in &all {
                    let (ws, id) = (ws.clone(), id.clone());
                    menu = menu.item(PopupMenuItem::new(title.clone()).checked(*active).on_click(
                        move |_, _, cx| {
                            let id = id.clone();
                            ws.update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx));
                        },
                    ));
                }
                menu
            })
    });
    Some(
        h_flex()
            .id("tab-strip")
            .test_support()
            .flex_none()
            .w_full()
            .h(px(HEIGHT))
            .px(px(6.))
            .gap(px(4.))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.06))
            .child(tabs)
            .children(menu)
            .child(
                crate::ui::icon_button(
                    "tab-new",
                    IconName::Plus,
                    if count > 0 {
                        "New thread in this project"
                    } else {
                        "New thread"
                    },
                )
                .on_click(move |_, _, cx| {
                    let project = new_project.clone();
                    ws_new.update(cx, |ws, cx| ws.navigate(Route::Draft { project }, cx))
                }),
            )
            .into_any_element(),
    )
}

/// Draws the strip again when what it was drawn with no longer holds once it's laid out (tabs
/// came to overflow it, or the scroll reached an edge), so the fades and the menu keep up.
fn watch_overflow(scroll: ScrollHandle) -> impl IntoElement {
    canvas(
        move |_, window, _| {
            if overflow(&scroll) != DRAWN.with(|d| d.get()) {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}
