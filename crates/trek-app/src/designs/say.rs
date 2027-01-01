//! What hangs under the picked frame, and the box at the board's foot. What they're about and
//! what can be done is `moment`; what stands at the frame's label is `label`.

use super::chrome::Act;
use super::label::said;
use super::moment::{Do, Under};
use super::{Area, DesignsView};
use crate::composer::{BoardEvent, Composer};
use crate::scale::{height, radius, space, text, to_rems};
use crate::ui::Tip as _;
use crate::workspace::Scope;
use gpui_kit::accesskit::Role;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::designs::Frame;
use trek_core::designs::work::TAKES;
use trek_i18n::t;

/// The slim box: its width, and what it leaves of a narrow pane at either side.
const BOX: f32 = 560.;
const BESIDE: f32 = 16.;
/// From a frame's bottom edge to what hangs there.
pub(super) const HANGS: f32 = 12.;
/// A version's small picture, and between two of them.
const THUMB: f32 = 44.;
const THUMBS_APART: f32 = 6.;
/// The words under a version are never narrower than this, nor wider than reads well.
const REASON: (f32, f32) = (200., 480.);
const LINE: f32 = 20.;

impl DesignsView {
    /// The board's message box: there from the first time the board is shown, and the same one
    /// wherever it's drawn.
    pub fn composer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Composer> {
        if let Some(composer) = &self.composer {
            return composer.clone();
        }
        let workspace = self.workspace.clone();
        let composer = cx.new(|cx| Composer::new(workspace, Scope::Design, window, cx));
        self._subscriptions.push(cx.subscribe_in(
            &composer,
            window,
            |this, _, event: &BoardEvent, window, cx| match event {
                BoardEvent::LetGo => {
                    this.focus.focus(window, cx);
                    this.leave_pointing(cx)
                }
                BoardEvent::Leave => this.focus.focus(window, cx),
                BoardEvent::FromBrowser => this.act(Act::FromBrowser, window, cx),
                BoardEvent::PickFiles => this.act(Act::PickFiles, window, cx),
                BoardEvent::Walk(down) => {
                    this.focus.focus(window, cx);
                    this.walk_starters(*down, window, cx);
                }
            },
        ));
        self.composer = Some(composer.clone());
        composer
    }

    /// `/`: the caret goes into the box.
    pub(super) fn write(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let composer = self.composer(window, cx);
        composer.update(cx, |c, cx| c.focus(window, cx));
    }

    /// The choice of agent and model opens at the box, wherever that is.
    pub(super) fn pick_model(&mut self, cx: &mut Context<Self>) {
        self.picks_model = true;
        cx.notify();
    }

    /// The box hears what it's about now, wherever it's drawn.
    pub(super) fn tell_box(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Composer> {
        let about = self.about();
        let composer = self.composer(window, cx);
        composer.update(cx, |c, cx| c.set_on_board(about, window, cx));
        composer
    }

    /// The slim box at the board's foot.
    pub(super) fn slim_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let composer = self.tell_box(window, cx);
        div()
            .id("designs-message")
            .test_support()
            .occlude()
            .w(px(BOX.min(self.free().0 - 2. * BESIDE)))
            .child(composer)
            .into_any_element()
    }

    /// How tall what's at the board's foot is, as last drawn.
    pub(super) fn foot_tall(&self, cx: &App) -> f32 {
        const LEAST: f32 = 40.;
        let drawn = (self.composer.as_ref()).map(|c| c.read(cx).drawn_height().as_f32());
        drawn.unwrap_or_default().max(LEAST)
    }

    /// The main way on, where a frame's own things are: its key is in its tooltip.
    fn main(&self, what: Do, cx: &mut Context<Self>) -> AnyElement {
        let (id, _, words) = said(what);
        let theme = cx.theme();
        let hover = theme.primary_hover;
        h_flex()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(words.clone())
            .flex_none()
            .h(px(height::SMALL))
            .px(px(space::M))
            .rounded(px(crate::fluent::control(radius::BUTTON)))
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
            .text_size(to_rems(text::LABEL))
            .font_medium()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .active(|s| s.opacity(0.9))
            .tip(format!("{words}  {}", crate::keys::shared(what.key())))
            .child(words)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus.focus(window, cx);
                this.does(what, window, cx)
            }))
            .into_any_element()
    }

    fn quietly(&self, what: Do, cx: &mut Context<Self>) -> AnyElement {
        let (id, _, words) = said(what);
        // Return is the main one's, beside this.
        let key = match what.key() {
            "↩" | "" => String::new(), // `keys::shared` shows the others
            key => format!("  {}", crate::keys::shared(key)),
        };
        self.quiet(
            id,
            &words,
            "",
            false,
            move |this, window, cx| {
                this.focus.focus(window, cx);
                this.does(what, window, cx)
            },
            cx,
        )
        .text_color((cx.theme().muted_foreground).blend(cx.theme().foreground.opacity(0.5)))
        .tip(format!("{words}{key}"))
        .into_any_element()
    }

    /// What hangs under the picked frame: its new versions, or the one that's chosen's reason
    /// and what can be done with it. It moves with the frame, and keeps its own size.
    pub(super) fn hangs(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.hung = None;
        let under = self.under(cx)?;
        let f = self.one()?.clone();
        let pane = self.pane();
        let at = self.on_screen(Area::of(&f), pane);
        let (left, top) = (
            (at.left() - pane.left()).max(px(super::draw::STICK)),
            at.bottom() - pane.top() + px(HANGS),
        );
        let out = at.top() > pane.bottom() || at.right() < pane.left();
        if at.bottom() < pane.top() || out {
            return None;
        }
        let ready = matches!(under, Under::Ready { .. });
        let (what, wide, tall) = match under {
            Under::Ready {
                new,
                wide,
                agent,
                works,
            } => {
                let small = if wide { THUMB * 1.6 } else { THUMB * 0.46 };
                let row = new.len() as f32 * (small + THUMBS_APART) + 240.;
                (self.ready_row(&new, small, agent, works, cx), row, THUMB)
            }
            Under::Choosing { idea, here } => {
                let wide = at.size.width.as_f32().clamp(REASON.0, REASON.1);
                let tall = if idea.is_empty() { 0. } else { 2. * LINE + 10. };
                let what = self.chosen(idea, here, cx);
                (what, wide, tall + height::SMALL)
            }
            Under::Left { why, ways } => {
                let wide = at.size.width.as_f32().clamp(REASON.0, REASON.1);
                // About how many lines it takes: a letter is half as wide as it's high.
                let lines = (why.chars().count() as f32 * text::BODY * 0.52 / wide).ceil();
                let (main, others) = ways.split_first()?;
                let buttons = std::iter::once(self.main(*main, cx));
                let others = others.iter().map(|way| self.quietly(*way, cx));
                let buttons: Vec<_> = buttons.chain(others).collect();
                let row = h_flex().flex_wrap().children(buttons);
                let what = self.reason(why, row, cx);
                (what, wide, lines * LINE + 10. + height::SMALL)
            }
        };
        // A page longer than the pane has its foot out of sight: what hangs there stays above the
        // box then, over the page.
        let foot = self.room.1 - super::chrome::FLOATS - self.floor(cx);
        let held = top + px(tall) > px(foot);
        // Words held there stand with the box that answers them: as wide, and in line with it.
        let (left, wide) = match held && !ready {
            true => {
                let wide = BOX.min(self.free().0 - 2. * BESIDE);
                let left = self.middle().0 - wide / 2. + space::M;
                (px(left), wide - 2. * space::M - 2.)
            }
            false => (left, wide),
        };
        let top = match held {
            true => px(foot - tall - 3. * space::M).max(px(space::M)),
            false => top,
        };
        // Over a page that lies there it needs a ground of its own.
        let spot = Bounds {
            origin: pane.origin + point(left, top),
            size: size(px(wide), px(tall)),
        };
        self.hung = Some(spot);
        let covers = (self.frames().iter())
            .filter(|o| held || o.id != f.id)
            .any(|o| self.with_label(o, pane).intersects(&spot));
        let place = div()
            .id("designs-under")
            .test_support()
            .absolute()
            .left(left)
            .top(top)
            .block_mouse_except_scroll();
        let reason = !ready;
        let place = match reason {
            true => place.w(px(wide)),
            false => place,
        };
        Some(match covers {
            true => place
                .ml(px(-space::M))
                .mt(px(-space::HAIR))
                .w_auto()
                .child(self.floating(cx).p(px(space::M)).child(match reason {
                    true => div().w(px(wide)).child(what),
                    false => div().child(what),
                }))
                .into_any_element(),
            false => place.child(what).into_any_element(),
        })
    }

    /// Where a frame and its label are on screen.
    pub(super) fn with_label(&self, f: &Frame, pane: Bounds<Pixels>) -> Bounds<Pixels> {
        let mut at = self.on_screen(Area::of(f), pane);
        at.origin.y -= px(super::draw::LABEL_ROOM);
        at.size.height += px(super::draw::LABEL_ROOM);
        at
    }

    fn ready_row(
        &mut self,
        new: &[String],
        small: f32,
        agent: Option<SharedString>,
        works: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (muted, line) = (theme.muted_foreground, theme.foreground.opacity(0.14));
        let count = t!("designs-count-versions", count = new.len());
        let words = match (agent, works) {
            (Some(agent), true) if new.len() < TAKES => {
                t!("designs-versions-so-far", versions = count, agent = &*agent)
            }
            (Some(agent), _) => t!("designs-versions-by", versions = count, agent = &*agent),
            (None, _) => count,
        };
        let names: Vec<SharedString> = (new.iter())
            .map(|id| {
                let take = (self.at().into_iter().flat_map(|f| &f.takes)).find(|t| t.id == *id);
                take.map_or_else(|| t!("designs-a-version"), |t| t.name.clone())
                    .into()
            })
            .collect();
        let thumbs: Vec<AnyElement> = (new.iter().zip(names).enumerate())
            .map(|(n, (id, name))| {
                let to = id.clone();
                let picture = (self.pics.held.get(id)).and_then(|h| h.small.as_ref());
                div()
                    .id(("designs-version", n))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .flex_none()
                    .w(px(small))
                    .h(px(THUMB))
                    .rounded(px(radius::TAG))
                    .border_1()
                    .border_color(line)
                    .overflow_hidden()
                    .cursor_pointer()
                    .hover(|s| s.border_color(muted))
                    .tip(name)
                    // From its top left corner, as wide as fits: that's where it says what it is.
                    .children(picture.map(|s| {
                        let of = s.image.size(0);
                        let (w, h) = (of.width.0.max(1) as f32, of.height.0.max(1) as f32);
                        let k = (small / w).max(THUMB / h);
                        img(ImageSource::Render(s.image.clone()))
                            .flex_none()
                            .w(px(w * k))
                            .h(px(h * k))
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.look(cx);
                        this.pick(to.clone(), false, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        h_flex()
            .id("designs-ready")
            .test_support()
            .role(Role::Group)
            .aria_label(words.clone())
            .gap(px(space::L))
            .child(h_flex().gap(px(THUMBS_APART)).children(thumbs))
            .child(
                div()
                    .flex_none()
                    .text_size(to_rems(text::LABEL))
                    .text_color(muted)
                    .child(words),
            )
            .child(self.main(Do::Look, cx))
            .into_any_element()
    }

    fn chosen(&mut self, idea: String, here: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut ways = vec![];
        if here {
            ways.push(self.main(Do::Keep, cx));
        }
        ways.push(self.quietly(Do::KeepNone, cx));
        // Without a shape of its own a quiet one stands closer than it looks.
        let ways = h_flex()
            .when(!here, |el| el.ml(px(-space::M)))
            .children(ways);
        self.reason(idea, ways, cx)
    }

    /// Why, and what can be done about it.
    fn reason(&self, why: String, ways: Div, cx: &App) -> AnyElement {
        v_flex()
            .w_full()
            .gap(px(10.)) // scale: ok, the reason and what to do about it
            .when(!why.is_empty(), |el| {
                el.child(
                    div()
                        .id("designs-reason")
                        .text_size(to_rems(text::BODY))
                        .line_height(px(LINE))
                        .text_color(cx.theme().muted_foreground)
                        .child(why),
                )
            })
            .child(ways.gap(px(space::XS)))
            .into_any_element()
    }

    // ───────────────────────────── building it ─────────────────────────────

    /// What the agent that builds it may do unasked, as in any message box: its icon, and full
    /// access in the ink that says so.
    fn access(
        &self,
        open: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
        let level = self.build_level(cx);
        let ink = match level {
            trek_core::HandHolding::FullAccess => crate::palette::caution(cx),
            _ => cx.theme().muted_foreground,
        };
        let icon = crate::composer::hand_icon(level)
            .size(px(text::BODY))
            .text_color(ink);
        let words = crate::settings_view::level_name(level);
        self.control(
            "designs-build-access",
            Some(icon),
            &words,
            "",
            open,
            |this, _, cx| this.toggle_menu(super::MenuOf::Access, cx),
            cx,
        )
        .tip(crate::settings_view::level_note(level))
    }

    /// The box that hands what's picked to an agent of the person's own, in place of the message
    /// box: where it's built, and who does.
    pub(super) fn build_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use super::MenuOf;
        let composer = self.composer(window, cx);
        let model = composer.update(cx, |c, cx| c.model_control(window, cx));
        let muted = cx.theme().muted_foreground;
        let what = match self.picked.len() {
            1 => self.at().map(|f| f.name.clone()).unwrap_or_default(),
            n => t!("designs-count-screens", count = n),
        };
        let b = self.building.clone().unwrap_or_default();
        let project = match &b.project {
            Some(dir) => (dir.file_name()).map_or(String::new(), |n| n.to_string_lossy().into()),
            None => t!("designs-pick-project"),
        };
        let first = h_flex()
            .min_w_0()
            .gap(px(space::M))
            .text_size(to_rems(text::BODY))
            .child(
                div()
                    .max_w(px(300.))
                    .truncate()
                    .font_semibold()
                    .child(t!("designs-build-what", what = what)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(muted)
                    .child(t!("designs-build-gets")),
            )
            .into_any_element();
        let open = |of| self.menu.is_some_and(|(o, _)| o == of);
        let chevron = || {
            gpui_kit::component::Icon::new(gpui_kit::component::IconName::ChevronDown)
                .size(px(text::META))
                .text_color(muted)
        };
        let left = vec![
            self.quiet(
                "designs-build-in",
                &project,
                "",
                open(MenuOf::Project),
                |this, _, cx| this.toggle_menu(MenuOf::Project, cx),
                cx,
            )
            .child(chevron())
            .into_any_element(),
            self.quiet(
                "designs-build-where",
                &if b.worktree {
                    t!("composer-place-worktree")
                } else {
                    t!("designs-in-folder")
                },
                "",
                open(MenuOf::Where),
                |this, _, cx| this.toggle_menu(MenuOf::Where, cx),
                cx,
            )
            .child(chevron())
            .into_any_element(),
            self.access(open(MenuOf::Access), cx)
                .child(chevron())
                .into_any_element(),
            model,
        ];
        let right = vec![
            self.quiet(
                "designs-build-cancel",
                &t!("connections-cancel"),
                "Esc",
                false,
                |this, window, cx| this.leave_build(window, cx),
                cx,
            )
            .into_any_element(),
            self.main_button(
                "designs-build-go",
                &t!("designs-build"),
                "↩", // keys::shared in `main_button`
                |this, window, cx| this.go_build(window, cx),
                cx,
            ),
        ];
        self.say_box(first, left, right, cx)
    }
}

/// The shadow of what floats over the board.
pub fn floats(cx: &App) -> Vec<BoxShadow> {
    let dark = cx.theme().mode.is_dark();
    let cast = |alpha, down, blur, spread| BoxShadow {
        color: hsla(0., 0., 0., alpha),
        offset: point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    };
    vec![
        cast(if dark { 0.45 } else { 0.09 }, 6., 20., -4.),
        cast(if dark { 0.25 } else { 0.05 }, 1., 2., 0.),
    ]
}
