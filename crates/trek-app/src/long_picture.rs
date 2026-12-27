//! Pictures too tall to be read whole at the height an answer or a note shows one: a page's
//! full-length screenshot, not a phone's screen. Drawn whole there it was a strip a few dozen
//! points wide. What's shown of it is its top, as wide as it may be, fading out where it's cut;
//! opened (`image_preview`) it starts at its top, fitted to the width, and scrolls. The phone has
//! the same rule (`LongPicture.swift`), and is sent the part of one it asks for
//! (`remote::attachments`).

use crate::scale::{radius, text};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex};
use gpui_kit::*;
use trek_i18n::t;

/// This many times as tall as it's wide: more than any phone's screen (a folded one's is 2.57).
pub const RATIO: f32 = 2.6;
/// One with fewer pixels across isn't blown up to the column's width: a ruler, a rule.
const NARROWEST: u32 = 240;
/// How much of what's shown fades out, from its foot up, and the most points of it.
const FADE: f32 = 0.28;
const LONGEST_FADE: f32 = 100.;

/// The corners of a picture inside its box's one-point border. The box clips to a rectangle, so
/// the picture has them itself.
pub const CORNER: Pixels = px(radius::BUTTON - 1.);

/// Whether a picture `pixels` big is a long one.
pub fn is_long((w, h): (u32, u32)) -> bool {
    w >= NARROWEST && h as f32 > w as f32 * RATIO
}

/// How big a long picture's top is drawn where one may be `widest` across and `tallest` high: a
/// point a pixel at most, and never taller than it's wide.
pub fn shown((w, _): (u32, u32), widest: f32, tallest: f32) -> Size<Pixels> {
    let w = (w as f32).min(widest).max(1.);
    size(px(w), px(w.min(tallest)))
}

/// A long picture's top in a box `shown` big (which clips it): `image` drawn as wide as that and
/// `ratio` times as tall (its own, or 1 for a copy of the top alone), fading into `behind`, what
/// the box lies on, with a word that there's more.
pub fn top(image: Img, ratio: f32, shown: Size<Pixels>, behind: Hsla, cx: &App) -> Div {
    let theme = cx.theme();
    // Inside the box's border.
    let wide = shown.width - px(2.);
    let fade = (shown.height.as_f32() * FADE).min(LONGEST_FADE);
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(
            image
                .absolute()
                .top_0()
                .left_0()
                .w(wide)
                .h(wide * ratio)
                .rounded(CORNER)
                .object_fit(ObjectFit::Fill),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(fade))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(behind.opacity(0.), 0.),
                    // All gone a corner's height from the foot: the box cuts square, and what's
                    // left there would show outside its border's round corners.
                    linear_color_stop(behind, 1. - CORNER.as_f32() / fade),
                )),
        )
        .child(
            h_flex()
                .absolute()
                .bottom(px(10.))
                .left_0()
                .w_full()
                .justify_center()
                .child(
                    h_flex()
                        .gap(px(4.))
                        .px(px(12.))
                        .py(px(4.))
                        .rounded(px(crate::fluent::control(radius::CONTROL)))
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.popover)
                        .text_size(px(text::LABEL))
                        .text_color(theme.foreground)
                        .child(Icon::new(IconName::ArrowDown).size(px(12.)))
                        .child(t!("long-picture-see-all")),
                ),
        )
}

/// What a screen reader says of the picture called `name`: of a long one, that only its top shows
/// and that opening it shows all of it.
pub fn label(name: &str, long: bool) -> SharedString {
    let name = match name.trim() {
        "" => t!("long-picture-unnamed"),
        name => name.to_string(),
    };
    if long {
        t!("long-picture-label", name = name).into()
    } else {
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::{is_long, label, shown};
    use gpui_kit::{px, size};

    #[test]
    fn a_pages_screenshot_is_long_and_a_phones_screen_isnt() {
        // The two it was found with.
        assert!(is_long((1440, 8686)) && is_long((390, 11716)));
        // An iPhone's, the tallest Android phones', and a folded one's outer screen.
        for screen in [(1179, 2556), (1440, 3200), (1080, 2520), (904, 2316)] {
            assert!(!is_long(screen), "{screen:?}");
        }
        assert!(!is_long((2880, 1800)));
        // A rule down a page isn't something to read.
        assert!(!is_long((40, 4000)) && !is_long((0, 0)));
    }

    #[test]
    fn its_top_is_as_wide_as_it_may_be_and_no_taller_than_the_cap() {
        assert_eq!(shown((1440, 8686), 480., 320.), size(px(480.), px(320.)));
        // Never scaled up past a point a pixel.
        assert_eq!(shown((390, 11716), 480., 320.), size(px(390.), px(320.)));
        // In a narrow column, a square.
        assert_eq!(shown((390, 11716), 260., 320.), size(px(260.), px(260.)));
    }

    #[test]
    fn a_screen_reader_hears_that_theres_more() {
        assert_eq!(label("The page", false), "The page");
        assert_eq!(label(" ", false), "Picture");
        let long = label("The page", true);
        assert!(long.starts_with("The page, long picture") && long.contains("see all of it"));
    }
}
