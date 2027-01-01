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
/// A small icon at the right of a row, and the gap to the next.
pub const ICON_W: f32 = 14.;
pub const ICON_GAP: f32 = 6.;
/// Between an agent's logo, the next one and how many there are.
pub const LOGO_GAP: f32 = 4.;
/// The least the right-hand column takes after icons ("now", "12m", "3h"), so the same icon
/// stands at the same x in most rows.
pub const LAST_W: f32 = 26.;
/// What a title keeps beside its row's icons: about twelve letters.
pub const TITLE_KEEPS: f32 = 84.;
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
/// The ink of what only adds to a title (a time, where an Inbox row is from): the muted one
/// whole, as anything fainter falls under 4.5:1 on Paper, and a step firmer on the open row's fill.
pub fn secondary_in(open: bool, cx: &App) -> Hsla {
    crate::ui::muted_in(open, cx)
}
/// The row that's open, a thread's as a page's: one fill for both.
pub fn chosen_row(cx: &App) -> Hsla {
    crate::ui::chosen_place(cx)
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
/// Under a group with threads on show, so its rows read as its own; folded ones stay close.
pub const OPEN_GROUP_GAP: f32 = 12.;
/// Between what's above a section label and the label: the group's own gap, and this.
pub const SECTION_GAP: f32 = 12.;
/// A row's corners.
pub const ROW_RADIUS: f32 = radius::CONTROL;

/// How a thread stands, in front of its title; on its card, beside its words, with the two its row
/// says in words (paused, offline) and a folder that's gone (`Place`).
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
    /// Stopped at a usage limit, till it resets.
    Paused,
    /// Waiting for the connection.
    Offline,
    /// Its worktree's folder isn't there any more.
    NoFolder,
}

/// `mark` drawn: nothing for a quiet one.
pub fn glyph(mark: Mark, cx: &App) -> Option<AnyElement> {
    let theme = cx.theme();
    let dot = |size: f32, color: Hsla| div().flex_none().size(px(size)).rounded_full().bg(color);
    let icon = |icon: Icon, size: f32, color: Hsla| icon.size(px(size)).text_color(color);
    let quiet = |glyph: crate::assets::Lucide, size: f32| {
        Some(icon(Icon::new(glyph), size, theme.muted_foreground).into_any_element())
    };
    match mark {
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
        Mark::Unread => Some(
            icon(
                Icon::new(crate::assets::Lucide::Check),
                13.,
                palette::emerald(cx),
            )
            .into_any_element(),
        ),
        Mark::Background => Some(dot(6., palette::working(cx).opacity(0.7)).into_any_element()),
        Mark::Study => Some(
            icon(
                Icon::new(crate::assets::Lucide::GraduationCap),
                14.,
                palette::indigo(cx),
            )
            .into_any_element(),
        ),
        Mark::Pinned => quiet(crate::assets::Lucide::Pin, 12.),
        Mark::Snoozed => quiet(crate::assets::Lucide::Clock, 12.),
        Mark::Paused => quiet(crate::assets::Lucide::Pause, 12.),
        Mark::Offline => quiet(crate::assets::Lucide::WifiOff, 12.),
        Mark::NoFolder => quiet(crate::assets::Lucide::FolderX, 13.),
    }
}

/// The state column with `mark` in it, `id`'d when there's something in it.
pub fn mark(id: Option<SharedString>, mark: Mark, cx: &App) -> AnyElement {
    let column = h_flex()
        .flex_none()
        .w(px(MARK_W))
        .h(px(MARK_H))
        .items_center()
        .justify_center()
        .children(glyph(mark, cx));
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
            Mark::Paused => t!("sidebar-paused"),
            Mark::Offline => trek_core::recover::OFFLINE_TITLE.to_string(),
            Mark::NoFolder => t!("composer-worktree-missing"),
        })
    }
}

/// Where a thread works, when that isn't its project's own folder: one icon, always in the same
/// place among its row's icons. Each with what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Worktree(String),
    /// It has an open pull request.
    PullRequest(String),
    /// Its worktree's folder isn't there any more.
    NoFolder(String),
}

/// The small icons at the right of a row, before its time, in this order: its pin (when its state
/// has the front), the agents helping in it, where it works, the computer it's on when that isn't
/// this one, and the pencil of a message typed and not sent. Grey, but for the agents' own logos,
/// with no box round them. Each says what it is to a screen reader, and on hover the row's card has
/// every one of them beside its words (a tooltip of its own would lie over that card).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Icons {
    pub pinned: bool,
    /// Who its helpers run on, each once, in the order they came; the first two are drawn.
    pub agents: Vec<trek_core::AgentId>,
    /// Room for one logo only. It still says them all.
    pub one_logo: bool,
    pub helpers: usize,
    pub place: Option<Place>,
    pub computer: Option<String>,
    pub unsent: bool,
}

impl Icons {
    /// How many logos are drawn.
    fn logos(&self) -> usize {
        self.agents.len().min(if self.one_logo { 1 } else { 2 })
    }

    /// How many helpers, where the logos alone don't say it: two of one maker, or a third.
    fn count(&self) -> Option<usize> {
        (self.helpers > self.logos()).then_some(self.helpers)
    }

    /// The room they take, with the gaps between them.
    pub fn width(&self) -> f32 {
        let one = |on: bool| on.then_some(ICON_W);
        let agents = (!self.agents.is_empty()).then(|| {
            let logos = self.logos() as f32;
            let count = self
                .count()
                .map_or(0., |n| LOGO_GAP + 7. * n.to_string().len() as f32);
            logos * ICON_W + (logos - 1.) * LOGO_GAP + count
        });
        let all = [
            one(self.pinned),
            agents,
            one(self.place.is_some()),
            one(self.computer.is_some()),
            one(self.unsent),
        ];
        let widths: Vec<f32> = all.into_iter().flatten().collect();
        widths.iter().sum::<f32>() + ICON_GAP * widths.len().saturating_sub(1) as f32
    }

    /// These in `room`, the least telling let go first, so the title keeps its letters: the second
    /// logo (the count stays), the pin (its place at the top says it), the other computer, a
    /// worktree that's there, the helpers, the pull request. What the user must act on never goes:
    /// a message not sent, a folder that's gone. The row's card always has them all.
    pub fn fit(mut self, room: f32) -> Self {
        for step in 0..6 {
            if self.width() <= room {
                break;
            }
            match step {
                0 => self.one_logo = true,
                1 => self.pinned = false,
                2 => self.computer = None,
                3 if matches!(self.place, Some(Place::Worktree(_))) => self.place = None,
                4 => self.agents.clear(),
                5 if matches!(self.place, Some(Place::PullRequest(_))) => self.place = None,
                _ => {}
            }
        }
        self
    }

    /// Drawn for thread `id`'s row, whose ids start with `row`; then `last`, which ends its line.
    pub fn then(self, row: &str, id: &str, last: Option<AnyElement>, cx: &App) -> Option<Div> {
        use crate::assets::Lucide;
        let muted = cx.theme().muted_foreground;
        let named = |what: &str, says: String| {
            h_flex()
                .id(SharedString::from(format!("{row}-{what}-{id}")))
                .test_support()
                .role(Role::Label)
                .aria_value(says)
                .flex_none()
                .min_w(px(ICON_W))
                .h(px(MARK_H))
                .gap(px(LOGO_GAP))
                .justify_center()
        };
        let icon = |what: &str, icon: Lucide, size: f32, says: String| {
            named(what, says)
                .child(Icon::new(icon).size(px(size)).text_color(muted))
                .into_any_element()
        };
        let count = self.count();
        let mut out = vec![];
        if self.pinned {
            out.push(icon("pinned", Lucide::Pin, 12., t!("mark-pinned")));
        }
        if !self.agents.is_empty() {
            let names: Vec<String> = (self.agents.iter())
                .map(|a| a.display_name().to_string())
                .collect();
            let says = format!(
                "{}: {}",
                t!("workers-count", count = self.helpers),
                names.join(", ")
            );
            let logos = (self.agents.iter().take(self.logos()))
                .map(|a| crate::ui::agent_logo(a, px(13.), cx));
            out.push(
                named("agents", says)
                    .children(logos)
                    .children(count.map(|n| {
                        div()
                            .text_size(px(LABEL_SIZE))
                            .text_color(muted)
                            .child(n.to_string())
                    }))
                    .into_any_element(),
            );
        }
        match self.place {
            Some(Place::Worktree(says)) => {
                out.push(icon("worktree", Lucide::GitBranch, 13., says));
            }
            Some(Place::PullRequest(says)) => {
                out.push(icon("pr", Lucide::GitPullRequest, 13., says));
            }
            Some(Place::NoFolder(says)) => {
                out.push(icon("no-folder", Lucide::FolderX, 13., says));
            }
            None => {}
        }
        if let Some(says) = self.computer {
            out.push(icon("computer", Lucide::Laptop, 13., says));
        }
        if self.unsent {
            out.push(icon("unsent", Lucide::Pencil, 12., t!("mark-unsent")));
        }
        if out.is_empty() && last.is_none() {
            return None;
        }
        let some = !out.is_empty();
        Some(
            h_flex()
                .flex_none()
                .gap(px(ICON_GAP))
                .children(out)
                .children(last.map(|last| {
                    h_flex()
                        .flex_none()
                        .when(some, |el| el.min_w(px(LAST_W)))
                        .justify_end()
                        .child(last)
                })),
        )
    }
}

/// About how wide `words` are in the right-hand column.
pub fn trailing_width(words: &str) -> f32 {
    (7. * words.chars().count() as f32).max(LAST_W)
}

/// What `title` keeps beside its row's icons: itself when it's short, else its first letters.
pub fn title_keeps(title: &str) -> f32 {
    (7. * title.chars().count() as f32).min(TITLE_KEEPS)
}

/// The air under a group: more with threads on show.
pub fn group_gap(open: bool) -> f32 {
    if open { OPEN_GROUP_GAP } else { GROUP_GAP }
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
                            .text_color(theme.muted_foreground)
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
/// as one opaque colour. Nothing where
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

/// Whether `t`'s worktree has lost its folder. It looks on the disk, so a row asks once, for its
/// icon and its card both.
pub fn no_folder(t: &trek_core::store::Thread) -> bool {
    t.worktree.as_ref().is_some_and(|w| w.is_missing())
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
    use super::{Icons, Place, TEXT_INSET, phone_seen, study_title};
    use trek_core::AgentId;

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
    fn a_narrow_row_lets_the_least_telling_icons_go_first() {
        let all = Icons {
            pinned: true,
            agents: vec![AgentId::Codex, AgentId::OpenCode, AgentId::ClaudeCode],
            one_logo: false,
            helpers: 3,
            place: Some(Place::Worktree("here".into())),
            computer: Some("On W-Desk".into()),
            unsent: true,
        };
        assert_eq!(all.clone().fit(1_000.), all, "room for them all");
        // One step at a time, as the room goes.
        let mut left = vec![];
        let mut room = all.width();
        while room > 0. {
            let now = all.clone().fit(room);
            if left.last() != Some(&now) {
                left.push(now);
            }
            room -= 1.;
        }
        let steps: Vec<_> = (left.iter())
            .map(|i| (i.logos(), i.pinned, i.computer.is_some(), i.place.is_some()))
            .collect();
        assert_eq!(
            steps,
            [
                (2, true, true, true),
                (1, true, true, true),
                (1, false, true, true),
                (1, false, false, true),
                (1, false, false, false),
                (0, false, false, false),
            ]
        );
        assert!(left.iter().all(|i| i.unsent), "a message not sent stays");
        // So does a folder that's gone; a pull request goes last.
        let place = |place: Place| Icons {
            place: Some(place),
            ..all.clone()
        };
        let gone = place(Place::NoFolder("gone".into()));
        assert_eq!(gone.clone().fit(0.).place, gone.place);
        let pr = place(Place::PullRequest("#1".into()));
        assert!(pr.clone().fit(50.).place.is_some());
        assert!(pr.fit(0.).place.is_none());
    }

    #[test]
    fn helpers_are_counted_where_their_logos_do_not_say() {
        let icons = |agents: &[AgentId], helpers| Icons {
            agents: agents.to_vec(),
            helpers,
            ..Default::default()
        };
        assert_eq!(icons(&[AgentId::Codex], 1).count(), None);
        assert_eq!(icons(&[AgentId::Codex], 2).count(), Some(2));
        let two = [AgentId::Codex, AgentId::OpenCode];
        assert_eq!(icons(&two, 2).count(), None);
        assert_eq!(icons(&two, 3).count(), Some(3));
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
