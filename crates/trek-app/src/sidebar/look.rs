//! How the sidebar draws (Figma "11 Sidebar options", Option 1 · Inbox first): its own sizes and
//! the small pieces every row is made of. Every row starts with the same state column, so a
//! thread's state, a project's badge, Study's cap and a device's glyph sit in one column and the
//! titles in the next; and every row ends on the same right-hand column, so a project's count, a
//! thread's time, a device's count and Settled's line up. Sections are small labels, never badges,
//! so a section never looks like a project. Colours are the theme's and the palette's; what isn't
//! a token yet lives here, not in the shared theme.

use crate::palette;
use crate::scale::{radius, text};
use crate::time::Since;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

/// How far a row's text sits in from its rounded hover box, on both sides: headings and rows line
/// up on it at the left, and whatever ends a row (a count, a time) lines up on it at the right.
pub const ROW_INSET: f32 = 10.;
/// The state column every row starts with (a dot, a loader, a badge, a glyph).
pub const MARK_W: f32 = 20.;
pub const MARK_H: f32 = 16.;
/// Between the state column and the title.
pub const MARK_GAP: f32 = 5.;
/// Where a title starts in its row box: past the inset and the state column. A project's name,
/// its threads' titles, an Inbox row's second line and "Show more" all start here.
pub const TEXT_INSET: f32 = ROW_INSET + MARK_W + MARK_GAP;
/// A thread, a project's header, a device, a section label: one line.
pub const LINE_H: f32 = 28.;
/// Titles and names.
pub const TITLE_SIZE: f32 = text::BODY;
/// An Inbox row's second line, "Show more", notes.
pub const META_SIZE: f32 = text::LABEL;
/// Section labels, and the right-hand column's counts and times.
pub const LABEL_SIZE: f32 = text::LABEL;
/// "Mark all read".
pub const SMALL_SIZE: f32 = text::META;
/// A quiet title, against one that's at work, open or unread at full strength.
pub const QUIET: f32 = 0.75;
/// A settled title: history, never work.
pub const SETTLED: f32 = 0.6;
/// What only adds to a title (a time, where an Inbox row is from), a step under the muted ink so
/// the titles lead.
pub const SECONDARY: f32 = 0.8;
/// The ink of [`SECONDARY`] text.
pub fn secondary(cx: &App) -> Hsla {
    cx.theme().muted_foreground.opacity(SECONDARY)
}
/// [`secondary`] in a row, which is full strength on the open one's fill.
pub fn secondary_in(open: bool, cx: &App) -> Hsla {
    if open {
        cx.theme().muted_foreground
    } else {
        secondary(cx)
    }
}
/// The row that's open, a thread's as a page's: one fill for both.
pub fn chosen_row(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(0.08)
}
/// The Inbox has no fill of its own: a row in it that's open is the filled one, as anywhere else.
pub const INBOX_WASH: f32 = 0.;
/// The Inbox's corners.
pub const INBOX_RADIUS: f32 = radius::BUTTON;
/// Between the nav rows and the Inbox (with the nav's and the list's own padding, 14).
pub const INBOX_TOP: f32 = 6.;
/// An Inbox row's hover box sits this far in from the Inbox's border; its text then starts (and
/// ends) where every other row's does.
pub const INBOX_ROW_MX: f32 = 0.;
/// The Inbox's border.
pub const INBOX_BORDER: f32 = 0.;
/// Between one group (a project, a device, the Inbox) and the next.
pub const GROUP_GAP: f32 = 4.;
/// Between what's above a section label and the label: the group's own gap, and this.
pub const SECTION_GAP: f32 = 12.;
/// A row's corners.
pub const ROW_RADIUS: f32 = radius::CONTROL;

/// What a row's state column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Quiet: nothing.
    None,
    /// Its turn runs, or it waits on its sub-agents: the blue loader, a step round each
    /// second as its clock ticks: blue and moving, never ember, which is kept for what needs the
    /// user.
    Working,
    /// It waits on the user (an approval, a question, a plan, a cut-off turn): ember.
    NeedsYou,
    /// Its turn or its checks failed: red.
    Failed,
    /// It finished and the user hasn't looked: emerald.
    Unread,
    /// Work still running in the background (a dev server, a watcher, sub-agents): a smaller dot
    /// in the ink. Work wears no colour.
    Background,
    /// A Study session: the cap, in Study's indigo.
    Study,
    Pinned,
    Snoozed,
}

/// The state column for `mark`, `id`'d when there's something in it.
pub fn mark(id: Option<SharedString>, mark: Mark, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let dot = |size: f32, color: Hsla| div().flex_none().size(px(size)).rounded_full().bg(color);
    let icon = |icon: Icon, size: f32, color: Hsla| icon.size(px(size)).text_color(color);
    let inner = match mark {
        Mark::None => None,
        Mark::Working => Some(
            icon(
                Icon::new(crate::assets::Lucide::LoaderCircle).rotate(radians(loader_step())),
                13.,
                palette::working(cx),
            )
            .into_any_element(),
        ),
        Mark::NeedsYou => Some(dot(7., palette::needs_you(cx)).into_any_element()),
        // A ring, not a dot: ember (asked) and red (broke) are close for tritan readers, so the
        // shape tells them apart too.
        Mark::Failed => Some(
            div()
                .flex_none()
                .size(px(8.))
                .rounded_full()
                .border_2()
                .border_color(theme.red)
                .into_any_element(),
        ),
        Mark::Unread => Some(dot(7., theme.success).into_any_element()),
        Mark::Background => Some(dot(6., palette::working(cx).opacity(0.7)).into_any_element()),
        Mark::Study => Some(
            icon(
                Icon::new(crate::assets::Lucide::GraduationCap),
                14.,
                palette::indigo(cx),
            )
            .into_any_element(),
        ),
        Mark::Pinned => Some(
            icon(
                Icon::new(crate::assets::Lucide::Pin),
                12.,
                theme.muted_foreground,
            )
            .into_any_element(),
        ),
        Mark::Snoozed => Some(
            icon(
                Icon::new(crate::assets::Lucide::Clock),
                12.,
                theme.muted_foreground,
            )
            .into_any_element(),
        ),
    };
    let column = h_flex()
        .flex_none()
        .w(px(MARK_W))
        .h(px(MARK_H))
        .items_center()
        .justify_center()
        .children(inner);
    // A screen reader reads the mark as its word, first in the row's name ("Needs you Fix the
    // login 5m"): on screen it's only a colour.
    let spoken = |column: Stateful<Div>, words: String| column.role(Role::Label).aria_value(words);
    match (id, mark.words()) {
        (Some(id), Some(words)) => spoken(column.id(id), words)
            .test_support()
            .into_any_element(),
        (None, Some(words)) => spoken(column.id("state-mark"), words).into_any_element(),
        _ => column.into_any_element(),
    }
}

/// The working loader's turn: an eighth more each second. The sidebar draws again when a working
/// row's clock ticks, so the loader steps with it at no cost of its own; a smoothly spinning one
/// would redraw the whole sidebar every frame.
pub fn loader_step() -> f32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    (secs % 8) as f32 * std::f32::consts::FRAC_PI_4
}

impl Mark {
    /// What the mark says, for a screen reader.
    pub fn words(self) -> Option<String> {
        Some(match self {
            Mark::None => return None,
            Mark::Working => t!("mark-working"),
            Mark::NeedsYou => t!("mark-needs-you"),
            Mark::Failed => t!("mark-failed"),
            Mark::Unread => t!("mark-unread"),
            Mark::Background => t!("mark-background"),
            Mark::Study => t!("mark-study"),
            Mark::Pinned => t!("mark-pinned"),
            Mark::Snoozed => t!("mark-snoozed"),
        })
    }
}

/// A thread holds a message the user typed and didn't send: a pencil right after its title, in
/// the muted ink, which says so on hover and to a screen reader. It sits apart from the state column, so it never takes the place of what the
/// agent is doing (the loader, ember, red, emerald and the rest stay as they are).
pub fn unsent(id: String, cx: &App) -> AnyElement {
    use crate::ui::Tip as _;
    div()
        .id(SharedString::from(id))
        .test_support()
        .flex_none()
        .flex()
        .items_center()
        .role(Role::Label)
        .aria_value(t!("mark-unsent"))
        .tip(t!("mark-unsent"))
        .child(
            Icon::new(crate::assets::Lucide::Pencil)
                .size(px(11.))
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

/// What ends a row, in the right-hand column: a count, a time, a device's last word. Rows give it
/// the same right inset, so it ends at the same x in every one.
pub fn trailing(id: Option<String>, text: impl Into<SharedString>, color: Hsla) -> AnyElement {
    let el = div()
        .flex_none()
        .text_size(px(LABEL_SIZE))
        .text_color(color)
        .child(text.into());
    match id {
        Some(id) => el
            .id(SharedString::from(id))
            .test_support()
            .into_any_element(),
        None => el.into_any_element(),
    }
}

/// A section label: what a group is for ("Projects 4"). Medium, muted, its count fainter beside
/// it; never a badge, so a section never reads as a project. Air above it, a row's height itself.
pub fn section_label(
    id: &'static str,
    text: impl Into<SharedString>,
    count: Option<usize>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .id(id)
        .test_support()
        .pt(px(SECTION_GAP - GROUP_GAP))
        .child(
            h_flex()
                .mx_2()
                .px(px(ROW_INSET))
                .h(px(LINE_H))
                .gap(px(6.))
                .text_size(px(LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(text.into())
                .when_some(count.filter(|n| *n > 0), |el, n| {
                    el.child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(theme.muted_foreground.opacity(0.6))
                            .child(n.to_string()),
                    )
                }),
        )
}

/// The Inbox: what needs the user and what finished unread, under the nav. The box its rows are
/// laid out in; its frame (`inbox_card_look`) is painted by `motion::flip_frame`, which moves its
/// edges with the rows.
pub fn inbox_card() -> Div {
    v_flex()
        .mx_2()
        .mt(px(INBOX_TOP))
        .p(px(INBOX_BORDER))
        .pt(px(2. + INBOX_BORDER))
        .pb(px(4. + INBOX_BORDER))
}

/// The Inbox's frame as painted: nothing, at rest or as its rows move.
pub fn inbox_card_look(cx: &App) -> crate::motion::FrameLook {
    let theme = cx.theme();
    crate::motion::FrameLook {
        fill: theme.foreground.opacity(INBOX_WASH),
        border: gpui_kit::transparent_black(),
        border_width: px(INBOX_BORDER),
        radius: px(crate::fluent::surface(INBOX_RADIUS)),
    }
}

/// What a row carries under it while it goes up past others (`FlipRow::surface`): what it sits on,
/// as one opaque colour, the sidebar's or, in the Inbox, its card over the sidebar. Nothing where
/// the sidebar is see-through (glass, a picture): the rows it passes aren't painted under it
/// anyway, and a fill there would be a patch over what shows through.
pub fn passing_surface(see_through: bool, in_inbox: bool, cx: &App) -> Option<Hsla> {
    if see_through {
        return None;
    }
    let theme = cx.theme();
    let ground = theme.background.blend(theme.sidebar);
    let surface = if in_inbox {
        ground.blend(theme.foreground.opacity(INBOX_WASH))
    } else {
        ground
    };
    Some(Hsla { a: 1., ..surface })
}

/// The Inbox's header: its glyph, "Inbox" and how many it holds, and `action` ("Mark all read")
/// at the right, where every row's right-hand column is.
pub fn inbox_header(count: usize, action: Option<AnyElement>, cx: &App) -> Div {
    let theme = cx.theme();
    let inset = ROW_INSET - INBOX_BORDER;
    h_flex()
        .h(px(LINE_H))
        .pl(px(inset))
        .pr(px(inset))
        .gap(px(MARK_GAP))
        .child(
            h_flex()
                .flex_none()
                .w(px(MARK_W))
                .h(px(MARK_H))
                .justify_center()
                .child(
                    Icon::new(crate::assets::Lucide::Inbox)
                        .size(px(14.))
                        .text_color(theme.foreground),
                ),
        )
        .child(
            h_flex()
                .flex_1()
                .gap(px(6.))
                .text_size(px(LABEL_SIZE))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child(t!("sidebar-inbox")),
                )
                .when(count > 0, |el| {
                    el.child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(count.to_string()),
                    )
                }),
        )
        .children(action)
}

/// A device's glyph in the state column (a Mac's laptop, the phone), with its reach dot over its
/// corner, ringed in the sidebar's colour so it reads apart from the glyph.
pub fn device_glyph(phone: bool, reachable: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let dot = if reachable {
        theme.success
    } else {
        theme.muted_foreground.opacity(0.6)
    };
    div()
        .relative()
        .flex_none()
        .w(px(MARK_W))
        .h(px(MARK_H))
        .flex()
        .items_center()
        .justify_center()
        .child(
            Icon::new(if phone {
                crate::assets::Lucide::Smartphone
            } else {
                crate::assets::Lucide::Laptop
            })
            .size(px(15.))
            .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .absolute()
                .right(px(0.))
                .bottom(px(-1.))
                .size(px(8.))
                .rounded_full()
                .border_1()
                .border_color(theme.sidebar)
                .bg(dot),
        )
}

/// A quiet block on the titles' line: the empty inbox, a search with nothing found.
pub fn empty_note(
    id: &'static str,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .id(id)
        .test_support()
        .mx_2()
        .pl(px(TEXT_INSET))
        .pr(px(12.))
        .py(px(12.))
        .gap(px(2.))
        .child(
            div()
                .text_size(px(TITLE_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground.opacity(0.9))
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(META_SIZE))
                .text_color(theme.muted_foreground)
                .child(body.into()),
        )
}

/// A Study session's title without its kind ("Learn · Transformers" is "Transformers", Learn),
/// when it starts with one; else the title as it is, and no kind.
pub fn study_title(title: &str) -> (&str, Option<trek_core::study::Kind>) {
    for kind in trek_core::study::Kind::ALL {
        if let Some(rest) = title
            .strip_prefix(kind.label())
            .and_then(|r| r.strip_prefix(" · "))
            .filter(|r| !r.trim().is_empty())
        {
            return (rest, Some(kind));
        }
    }
    (title, None)
}

/// Whether `t` is a Study session: it works in the study folder (`workspace::study`).
pub fn is_study(t: &trek_core::store::Thread, study_dir: &std::path::Path) -> bool {
    // Any learner's folder: the first learner's is the root, the others' are inside it.
    t.project_id.is_none() && t.cwd.as_deref().is_some_and(|c| c.starts_with(study_dir))
}

/// What a paired phone's row says in the right-hand column: connected now, else how long ago it
/// was last seen ("2m ago"), else since when it's been paired.
pub fn phone_seen(connected: bool, last_seen: Option<i64>, paired_at: i64) -> String {
    if connected {
        return t!("sidebar-phone-connected");
    }
    let Some(at) = last_seen else {
        return t!(
            "sidebar-phone-paired",
            when = crate::time::relative(paired_at)
        );
    };
    match crate::time::since(at) {
        Since::Now => t!("time-just-now"),
        Since::Ago(time) => t!("time-ago", time = time.shown()),
        Since::On(date) => date.shown().into_owned(),
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: its `gpui_kit::*` brings GPUI's own `test` attribute in over the standard one.
    use super::{TEXT_INSET, phone_seen, study_title};

    #[test]
    fn a_session_title_gives_its_kind_back() {
        assert_eq!(
            study_title("Learn · the chain rule"),
            ("the chain rule", Some(trek_core::study::Kind::Learn))
        );
        assert_eq!(
            study_title("Practice · Transformers, heavy math"),
            (
                "Transformers, heavy math",
                Some(trek_core::study::Kind::Practice)
            )
        );
        // Renamed by the user, or nothing after the kind: the title as it is.
        assert_eq!(study_title("My own name"), ("My own name", None));
        assert_eq!(study_title("Learn · "), ("Learn · ", None));
        assert_eq!(study_title("Learning Rust"), ("Learning Rust", None));
    }

    #[test]
    fn titles_line_up_past_the_state_column() {
        // The nav rows (`ui::nav_row`) put their labels 35 pt into the row: so does every row here.
        assert_eq!(TEXT_INSET, 35.);
    }

    #[test]
    fn a_phone_says_how_long_ago_in_few_words() {
        let now = trek_core::store::now_ms();
        assert_eq!(phone_seen(true, Some(now - 600_000), now), "Connected");
        assert_eq!(phone_seen(false, Some(now - 120_000), now), "2m ago");
        assert_eq!(phone_seen(false, Some(now), now), "Just now");
        assert_eq!(phone_seen(false, None, now - 3 * 86_400_000), "Paired 3d");
    }
}
