//! The board's chat in the panel beside it: the board's thread in the thread's own view, what's
//! being done as lines over the message box, and the message box whole. One of the panel's tools.

use super::DesignsView;
use super::chat::{Came, Seen, Versions};
use crate::assets::Lucide;
use crate::composer::look;
use crate::fluent;
use crate::scale::{height, radius, space, text, to_rems};
use crate::thread_view::{Around, ThreadView};
use crate::ui::{KeyboardReachable as _, Tip as _};
use crate::workspace::{Scope, Workspace};
use gpui_kit::accesskit::Role;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;
use std::time::Duration;
use trek_i18n::t;

/// Beside the thread and the box. The thread's own column is this much further in.
const BESIDE: f32 = space::M;
/// A version's small picture: a phone's page, and a window's.
const TALL: f32 = 76.;
const WIDE: f32 = 40.;

pub struct DesignPane {
    designs: Entity<DesignsView>,
    thread: Entity<ThreadView>,
    seen: Seen,
    /// It's the tool in front of an open panel. Going out of sight, the box is the board's again.
    shown: bool,
    /// Counts the seconds of what's being done.
    clock: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl DesignPane {
    pub fn new(
        designs: Entity<DesignsView>,
        workspace: Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = designs.update(cx, |d, cx| d.composer(window, cx));
        let thread = cx.new(|cx| ThreadView::new(composer, workspace, Scope::Design, window, cx));
        let around = Around {
            over: Rc::new({
                let designs = designs.downgrade();
                move |item, sent, cx| tag(&designs, item, sent, cx)
            }),
            end: Rc::new({
                let designs = designs.downgrade();
                move |item, cx| came(&designs, item, cx)
            }),
        };
        thread.update(cx, |t, _| t.around = Some(around));
        let subscriptions = vec![cx.observe(&designs, |this: &mut Self, designs, cx| {
            let seen = designs.read(cx).seen_in_chat();
            if seen != this.seen {
                this.seen = seen;
                // What's under an answer may be taller or shorter now.
                this.thread.update(cx, |t, cx| t.around_changed(cx));
                this.keep_time(cx);
                cx.notify();
            }
        })];
        let seen = designs.read(cx).seen_in_chat();
        Self {
            designs,
            thread,
            seen,
            shown: false,
            clock: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            self.keep_time(cx);
            cx.notify();
        }
    }

    fn keep_time(&mut self, cx: &mut Context<Self>) {
        if !self.shown || self.seen.lines.is_empty() {
            self.clock = None;
        } else if self.clock.is_none() {
            self.clock = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// While the thread of one request is shown: whose it is, and the way back.
    fn head(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let of = self.seen.worker.clone()?;
        let theme = cx.theme();
        let designs = self.designs.clone();
        Some(
            h_flex()
                .flex_none()
                .h(px(32.))
                .px(px(BESIDE))
                .gap(px(space::XS))
                .border_b_1()
                .border_color(theme.border)
                .text_size(to_rems(text::LABEL))
                .child(
                    quiet("design-chat-back", t!("designs-chat-back"), cx)
                        .px(px(space::S))
                        .child(Icon::new(IconName::ChevronLeft).size(px(look::ICON)))
                        .child(t!("designs-chat-title"))
                        .on_click(move |_, _, cx| designs.update(cx, |d, cx| d.watch(None, cx))),
                )
                .child(div().min_w_0().truncate().font_medium().child(of))
                .into_any_element(),
        )
    }

    /// What's being done, a line each. What turns while it's done is at the frame.
    fn lines(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let working = crate::palette::working(cx);
        let ember = crate::palette::needs_you(cx);
        let ember_text = crate::palette::needs_you_text(cx);
        (self.seen.lines.iter().enumerate())
            .map(|(n, line)| {
                let (to, stop) = (line.job.clone(), line.job.clone());
                let (d1, d2) = (self.designs.clone(), self.designs.clone());
                let took = crate::time::took(line.began.elapsed().as_secs() as u32);
                let ink = if line.needs { ember_text } else { working };
                h_flex()
                    .id(("design-chat-line", n))
                    .test_support()
                    .role(Role::Group)
                    .aria_label(line.words.clone())
                    .h(px(height::SMALL))
                    .pl(px(space::M))
                    .gap(px(space::M))
                    .text_size(to_rems(text::LABEL))
                    .when(line.needs, |el| el.child(dot(ember)))
                    .child(
                        div()
                            .id(("design-chat-follow", n))
                            .min_w_0()
                            .truncate()
                            .text_color(ink)
                            .child(line.words.clone())
                            .when(line.follow, |el| {
                                el.keyboard_reachable(cx)
                                    .role(Role::Link)
                                    .cursor_pointer()
                                    .hover(|s| s.underline())
                                    .tip(t!("designs-chat-follow"))
                                    .on_click(move |_, _, cx| {
                                        let to = Some(to.clone());
                                        d1.update(cx, |d, cx| d.watch(to, cx))
                                    })
                            })
                            .test_support(),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme.muted_foreground)
                            .font_features(crate::context_popover::figures())
                            .child(took),
                    )
                    .child(div().flex_1())
                    .child(
                        quiet(("design-chat-stop", n), t!("composer-stop"), cx)
                            .child(t!("composer-stop"))
                            .on_click(move |_, _, cx| d2.update(cx, |d, cx| d.stop_job(&stop, cx))),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// Which frame the box is about, where a thread's says which folder it's in.
    fn about(&self, cx: &App) -> AnyElement {
        let (name, size) = self.seen.about.clone();
        let muted = cx.theme().muted_foreground;
        h_flex()
            .id("design-chat-about")
            .test_support()
            .role(Role::Label)
            .aria_value(t!("designs-chat-about", screen = &*name))
            .h(px(28.))
            .px(px(look::ROW_START))
            .gap(px(space::S))
            .text_size(to_rems(text::LABEL))
            .text_color(muted)
            .child(Icon::new(Lucide::Frame).size(px(13.)).flex_none())
            .child(div().min_w_0().truncate().child(name))
            .child(div().flex_none().opacity(0.8).child(size))
            .into_any_element()
    }
}

impl Render for DesignPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("DesignPane");
        let nothing = !self.seen.said && self.seen.worker.is_none();
        let composer = self.designs.update(cx, |d, cx| d.composer(window, cx));
        let lines = self.lines(cx);
        v_flex()
            .id("design-chat")
            .test_support()
            .role(Role::Group)
            .aria_label(t!("designs-chat", board = &*self.seen.board))
            .size_full()
            .children(self.head(cx))
            .child(div().flex_1().min_h_0().map(|el| {
                match nothing {
                    true => el.child(
                        v_flex()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .px(px(space::XXL))
                            .text_center()
                            .text_size(to_rems(text::BODY))
                            .text_color(cx.theme().muted_foreground)
                            .child(t!("designs-chat-empty")),
                    ),
                    false => el.child(self.thread.clone()),
                }
            }))
            .child(
                v_flex()
                    .flex_none()
                    .px(px(BESIDE))
                    .pb(px(space::XS))
                    .children(lines)
                    // Sliding out of sight it's drawn at the board's foot already.
                    .when(self.shown, |el| {
                        el.pt(px(space::S)).child(composer).child(self.about(cx))
                    }),
            )
    }
}

fn dot(color: Hsla) -> Div {
    let round = px(3.); // scale: ok, a dot
    div().flex_none().size(px(6.)).rounded(round).bg(color)
}

fn quiet(
    id: impl Into<ElementId>,
    words: String,
    cx: &App,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let theme = cx.theme();
    let ink = theme.foreground;
    h_flex()
        .id(id)
        .keyboard_reachable(cx)
        .test_support()
        .role(Role::Button)
        .aria_label(words)
        .flex_none()
        .h(px(height::SMALL))
        .px(px(space::M))
        .gap(px(space::XS))
        .rounded(px(fluent::control(radius::BUTTON)))
        .text_size(to_rems(text::LABEL))
        .text_color(theme.muted_foreground)
        .cursor_pointer()
        .hover(move |s| s.bg(look::chip_fill(cx)).text_color(ink))
}

/// Over what was asked: the frame it's for, and when that was.
fn tag(
    designs: &WeakEntity<DesignsView>,
    item: &str,
    sent: Option<i64>,
    cx: &App,
) -> Option<AnyElement> {
    let name = designs.upgrade()?.read(cx).tag(item)?;
    let theme = cx.theme();
    let (designs, to) = (designs.clone(), item.to_string());
    let ink = theme.foreground;
    let label = t!("designs-chat-go-to", screen = &*name);
    Some(
        h_flex()
            .max_w_full()
            .gap(px(space::S))
            .text_size(to_rems(text::META))
            .text_color(theme.muted_foreground)
            .child(
                h_flex()
                    .id(SharedString::from(format!("design-tag-{item}")))
                    .keyboard_reachable(cx)
                    .test_support()
                    .role(Role::Link)
                    .aria_label(label.clone())
                    .min_w_0()
                    .gap(px(space::XS))
                    .cursor_pointer()
                    .hover(move |s| s.text_color(ink))
                    .tip(label)
                    .child(Icon::new(Lucide::Frame).size(px(11.)).flex_none())
                    .child(div().min_w_0().truncate().child(name))
                    .on_click(move |_, _, cx| {
                        let _ = designs.update(cx, |d, cx| d.to_said(&to, cx));
                    }),
            )
            .children(sent.map(|at| {
                div()
                    .flex_none()
                    .opacity(0.75)
                    .child(crate::time::clock(at))
            }))
            .into_any_element(),
    )
}

/// Under an answer: what came of what was asked, and what can be done about it now.
fn came(designs: &WeakEntity<DesignsView>, item: &str, cx: &App) -> Option<AnyElement> {
    let view = designs.upgrade()?;
    let what = view.read(cx).came_of(item);
    let muted = cx.theme().muted_foreground;
    let id = |of: &str| SharedString::from(format!("design-{of}-{item}"));
    let to = |act: fn(&mut DesignsView, String, &mut Window, &mut Context<DesignsView>),
              with: String| {
        let designs = designs.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = designs.update(cx, |d, cx| act(d, with.clone(), window, cx));
        }
    };
    let row = || h_flex().pt(px(space::XS)).ml(px(-space::M));
    let small = |icon: Lucide| Icon::new(icon).size(px(13.));
    Some(match what {
        Came::Nothing => return None,
        Came::Undo => row()
            .child(
                quiet(id("undo"), t!("designs-chat-undo-change"), cx)
                    .child(small(Lucide::Undo2))
                    .child(t!("toast-undo"))
                    .on_click(to(|d, _, _, cx| d.undo_from_chat(cx), String::new())),
            )
            .into_any_element(),
        Came::Undone => div()
            .pt(px(space::XS))
            .text_size(to_rems(text::LABEL))
            .text_color(muted)
            .child(t!("designs-chat-undone"))
            .into_any_element(),
        Came::Thread(thread) => row()
            .child(
                quiet(id("thread"), t!("designs-its-thread"), cx)
                    .child(small(Lucide::MessageSquare))
                    .child(t!("designs-its-thread"))
                    .on_click(to(|d, id, _, cx| d.watch_thread(&id, cx), thread)),
            )
            .into_any_element(),
        Came::Built(thread) => row()
            .child(
                quiet(id("built"), t!("designs-chat-built"), cx)
                    .child(small(Lucide::MessageSquare))
                    .child(t!("designs-chat-open-thread"))
                    .on_click(to(|d, id, _, cx| d.go_to_thread(id, cx), thread)),
            )
            .into_any_element(),
        Came::Versions { frame, all, now } => {
            let dir = view.read(cx).board_dir()?;
            versions(designs, item, &dir, frame, all, now, cx)
        }
    })
}

fn versions(
    designs: &WeakEntity<DesignsView>,
    item: &str,
    dir: &std::path::Path,
    frame: String,
    all: Vec<(String, SharedString, (f32, f32))>,
    now: Versions,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (muted, line, accent) = (
        theme.muted_foreground,
        theme.foreground.opacity(0.14),
        crate::palette::accent(cx),
    );
    let look_at = |at: Option<String>| {
        let (designs, frame) = (designs.clone(), frame.clone());
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let (frame, at) = (frame.clone(), at.clone());
            let _ = designs.update(cx, |d, cx| d.look_from_chat(frame, at, window, cx));
        }
    };
    let on = match &now {
        Versions::Choosing(on) => on.clone(),
        _ => None,
    };
    let pictures = all.iter().map(|(id, name, (w, h))| {
        let tall = if w > h { WIDE } else { TALL };
        // A long page's top: that's where it says what it is.
        let ratio = if w > h { 1.6 } else { 0.46 };
        let picked = on.as_ref() == Some(id);
        div()
            .id(SharedString::from(format!("design-version-{item}-{id}")))
            .keyboard_reachable(cx)
            .test_support()
            .role(Role::Button)
            .aria_label(name.clone())
            .flex_none()
            .w(px(tall * ratio))
            .h(px(tall))
            .rounded(px(radius::TAG))
            .border_1()
            .border_color(if picked { accent } else { line })
            .when(picked, |el| {
                el.shadow(vec![BoxShadow {
                    color: accent,
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(0.5),
                    inset: false,
                }])
            })
            .overflow_hidden()
            .cursor_pointer()
            .when(!picked, |el| el.hover(|s| s.border_color(muted)))
            .tip(name.clone())
            .child(
                img(trek_core::designs::small(dir, id))
                    .flex_none()
                    .w(px(tall * ratio))
                    .h(px(tall * ratio * h / w)),
            )
            .on_click(look_at(Some(id.clone())))
    });
    let name_of = |id: &String| (all.iter().find(|(i, ..)| i == id)).map(|(_, n, _)| n.clone());
    let ready = matches!(now, Versions::Ready);
    let words = match &now {
        Versions::Ready => t!("designs-chat-versions-ready"),
        Versions::Choosing(Some(id)) => t!(
            "designs-chat-choosing-picked",
            version = &*name_of(id).unwrap_or_default()
        ),
        Versions::Choosing(None) => t!("designs-chat-choosing"),
        Versions::Left => t!("designs-chat-none-chosen"),
        Versions::Kept(name) => t!("designs-chat-kept", version = &**name),
    };
    let choosing = matches!(now, Versions::Choosing(_));
    let theme = cx.theme();
    v_flex()
        .w_full()
        .pt(px(space::S))
        .gap(px(space::M))
        .when(!matches!(now, Versions::Kept(_)), |el| {
            el.child(h_flex().flex_wrap().gap(px(space::S)).children(pictures))
        })
        .child(
            h_flex()
                .min_h(px(height::SMALL))
                .gap(px(space::M))
                .text_size(to_rems(text::BODY))
                .when(ready, |el| el.child(dot(crate::palette::needs_you(cx))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(!ready, |el| el.text_color(muted))
                        .child(words),
                )
                .when(!choosing, |el| {
                    el.child(
                        h_flex()
                            .id(SharedString::from(format!("design-look-{item}")))
                            .keyboard_reachable(cx)
                            .test_support()
                            .role(Role::Button)
                            .aria_label(t!("designs-chat-look"))
                            .flex_none()
                            .h(px(height::SMALL))
                            .px(px(space::M))
                            .rounded(px(fluent::control(radius::BUTTON)))
                            .border_1()
                            .border_color(theme.border)
                            .text_size(to_rems(text::LABEL))
                            .text_color(theme.foreground)
                            .cursor_pointer()
                            .hover(|s| s.bg(look::chip_fill(cx)))
                            .child(t!("designs-look"))
                            .on_click(look_at(None)),
                    )
                }),
        )
        .into_any_element()
}
