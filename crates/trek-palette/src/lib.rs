//! Trek's semantic colors beyond the GPUI Kit theme tokens: run-state beacons and hand-holding tints.
//! Ember for what needs you and Send, blue for work in progress, red for what broke, emerald for
//! what's done, and a colour of its own for each project (docs/COLOUR.md).

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Global, Hsla, rgb};

pub mod scale;

fn pick(cx: &App, (night, paper): (u32, u32)) -> Hsla {
    if cx.theme().mode.is_dark() {
        rgb(night).into()
    } else {
        rgb(paper).into()
    }
}

// (Night, Paper). The status colours double as small text (card states, diff counts), so their
// Paper values are dark enough to read on Paper's tinted surfaces (`tests`).
//
// One colour, one meaning (docs/COLOUR.md): ember is "needs you" (an approval, a question, a plan
// to review, a cut-off turn) and Send with the actions on a "needs you" card ("Approve and
// start", Allow), and nothing else. Work in progress is blue and moves; a warning that doesn't
// need the user yet is ink with its words or icon; red is what broke. There is no amber.

/// Ember, the site's values (`site/DESIGN.md`): marks and fills. No theme changes it.
const EMBER: (u32, u32) = (0xFF7A3D, 0xEE5A24);
/// Ember under the pointer.
const EMBER_HOVER: (u32, u32) = (0xFF8A52, 0xF26A37);
/// Text and icons on an ember fill.
const ON_EMBER: (u32, u32) = (0x1D1A2C, 0x1F1714);
/// "ember-ink": ember as body-size text and links. Paper's ember is 3.1:1 on Paper's surfaces,
/// short of AA, so text takes a deeper shade of the same hue (4.7:1 on the darkest of them);
/// Night's ember reads as it is.
const EMBER_INK: (u32, u32) = (0xFF7A3D, 0xC23F0F);
/// Working: calm blue (Night's on navy, Paper's on cool white).
pub const WORKING: (u32, u32) = (0x7DB3FF, 0x2563C9);
/// The main button and a switch that's on, in Trek's own themes: Harbour's blue, still (working
/// is the same blue and moves). A theme with an accent draws them in its accent. Never ember.
pub const ACTION: (u32, u32) = WORKING;
/// [`ACTION`] under the pointer, and held down.
pub const ACTION_HOVER: (u32, u32) = (0x94C1FF, 0x2F6FD6);
pub const ACTION_ACTIVE: (u32, u32) = (0x6BA5F5, 0x1F58B8);
/// Text and icons on an [`ACTION`] fill.
pub const ON_ACTION: (u32, u32) = (0x0A101C, 0xFFFFFF);
const INDIGO: (u32, u32) = (0x8B8CFF, 0x5B5BD6);
const EMERALD: (u32, u32) = (0x3FCF8E, 0x177D4E);
const RED: (u32, u32) = (0xFF5A5F, 0xCC343A);
const SKY: (u32, u32) = (0x5AA9FF, 0x2B6CC4);
/// A `/` command or skill accepted into the composer: plain blue text (its ghost completion is
/// the same blue, faded).
const TOKEN: (u32, u32) = (0x86ABF5, 0x3B6AC0);
/// Links in agent answers: ember-ink.
pub const LINK: (u32, u32) = EMBER_INK;

/// A Trek theme's accent and the ink drawn on it (`trek_core::themes`). It tints links, selection
/// the marks of what's chosen and the main button while the theme is in use; never "needs you" or
/// Send, which stay ember in every theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Accent {
    pub accent: Hsla,
    pub on_accent: Hsla,
}

/// The theme's accents for dark and light; `None` is Trek's own.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ThemeAccents {
    pub dark: Option<Accent>,
    pub light: Option<Accent>,
}

impl Global for ThemeAccents {}

/// Use `accents` from the next frame on (a theme applied, or a step of the switch to one).
pub fn set_theme_accents(accents: ThemeAccents, cx: &mut App) {
    if cx.try_global::<ThemeAccents>() != Some(&accents) {
        cx.set_global(accents);
    }
}

/// The theme's accent for the mode on screen, if it has one.
pub fn theme_accent(cx: &App) -> Option<Accent> {
    let accents = cx.try_global::<ThemeAccents>()?;
    if cx.theme().mode.is_dark() {
        accents.dark
    } else {
        accents.light
    }
}

/// Ember as a mark (a dot, an icon, a border): "needs you" or the main action. The same in every
/// theme.
pub fn ember(cx: &App) -> Hsla {
    pick(cx, EMBER)
}
/// Ember as a fill under [`on_ember`] text (Send, Allow, a count of what needs you).
pub fn ember_fill(cx: &App) -> Hsla {
    pick(cx, EMBER)
}
/// An ember fill under the pointer.
pub fn ember_hover(cx: &App) -> Hsla {
    pick(cx, EMBER_HOVER)
}
/// The ink on an [`ember_fill`]: dark in both modes (white on ember is under 3.5:1 in each).
pub fn on_ember(cx: &App) -> Hsla {
    pick(cx, ON_EMBER)
}
/// Ember as words ("Needs you", "Interrupted", a link): ember-ink.
pub fn ember_ink(cx: &App) -> Hsla {
    pick(cx, EMBER_INK)
}
pub fn indigo(cx: &App) -> Hsla {
    pick(cx, INDIGO)
}
pub fn emerald(cx: &App) -> Hsla {
    pick(cx, EMERALD)
}
pub fn red(cx: &App) -> Hsla {
    pick(cx, RED)
}
pub fn sky(cx: &App) -> Hsla {
    pick(cx, SKY)
}
/// The send button's fill, and the one main action beside it ("Approve and start", Allow): ember,
/// on every platform and in every theme.
pub fn send(cx: &App) -> Hsla {
    ember_fill(cx)
}
/// The glyph on a [`send`] fill.
pub fn on_send(cx: &App) -> Hsla {
    on_ember(cx)
}
/// What's chosen or in focus (the active tab's line, a selected row's mark, a drop target): the
/// theme's accent when it has one, otherwise the ink. Never ember: ember is for what needs you.
pub fn accent(cx: &App) -> Hsla {
    theme_accent(cx).map_or(cx.theme().foreground, |a| a.accent)
}
/// The ink on an [`accent`] fill (a count badge that isn't "needs you").
pub fn on_accent(cx: &App) -> Hsla {
    theme_accent(cx).map_or(cx.theme().background, |a| a.on_accent)
}
/// A warning that doesn't need the user yet (a context window three quarters full, a missing
/// folder, a modified file): the ink, with its words or icon saying what it is. Red is for what
/// broke; ember only once it needs them.
pub fn caution(cx: &App) -> Hsla {
    cx.theme().foreground
}
pub fn token(cx: &App) -> Hsla {
    pick(cx, TOKEN)
}
/// Links: ember-ink, or the theme's accent.
pub fn link(cx: &App) -> Hsla {
    if let Some(a) = theme_accent(cx) {
        return a.accent;
    }
    pick(cx, LINK)
}

/// Categorical hues for chart series, in a fixed order that keeps neighbours apart for
/// colour-blind readers (checked for adjacent-pair ΔE ≥ 8 under deutan/protan/tritan
/// simulation: `tests`). No ember and no amber: a series is never "needs you". Paper's emerald is
/// a step lighter than its text colour: these are marks, never text.
const SERIES: [(u32, u32); 6] = [
    (0x5AA9FF, 0x2B6CC4),
    (0xF472B6, 0xDB2777),
    (0x3FCF8E, 0x1F9D63),
    (0x8B8CFF, 0x5B5BD6),
    (0xA3E635, 0x5F8A0E),
    (0xC084FC, 0x9333EA),
];

/// Series `ix`'s mark colour (the order repeats past six; the schema allows no more).
pub fn series(ix: usize, cx: &App) -> Hsla {
    pick(cx, SERIES[ix % SERIES.len()])
}

/// A thread at work (its turn running, or waiting on its sub-agents): its loader, its clock, its
/// "Working" words, the phone's dot and the menu bar glyph. Calm blue, far from ember and red
/// for every reader (`tests`); the mark also moves (a turning loader).
pub fn working(cx: &App) -> Hsla {
    pick(cx, WORKING)
}
/// A thread waiting on the user (an approval, a question, a plan, a cut-off turn): ember, in every
/// mode and every theme. As words, [`needs_you_text`].
pub fn needs_you(cx: &App) -> Hsla {
    ember(cx)
}
/// "Needs you" as words ("Waiting for approval", "Interrupted"): ember-ink.
pub fn needs_you_text(cx: &App) -> Hsla {
    ember_ink(cx)
}
/// A thread whose turn failed: red, in every mode.
pub fn failed(cx: &App) -> Hsla {
    red(cx)
}
/// A thread's run-state colour, the same in the sidebar, the tabs and the IDE; `None` when idle.
pub fn run_state(state: trek_core::RunState, cx: &App) -> Option<Hsla> {
    match state {
        trek_core::RunState::Working => Some(working(cx)),
        trek_core::RunState::NeedsYou => Some(needs_you(cx)),
        trek_core::RunState::Failed => Some(failed(cx)),
        trek_core::RunState::Idle => None,
    }
}

/// The hues (degrees) a project takes from its name when none is chosen, in the order the name's
/// hash picks them: teal, green, magenta, rose, violet. Clear of ember and amber (10° to 60°),
/// red (0°) and the working blue (200° to 230°). The phone protocol keeps the same list
/// (`trek_remote::protocol::PROJECT_HUES`, held equal by trek-app's tests).
pub const PROJECT_HUES: [u16; 5] = [175, 145, 300, 335, 272];

/// A project's colour in `hue` for `dark` or Paper, as `0xRRGGBB`: its badge's fill, its row
/// marker and the tint of its folders. A badge's letters are [`PROJECT_LETTERS`] on it.
pub fn project_rgb(hue: u16, dark: bool) -> u32 {
    let h = (hue % 360) as f32;
    // Greens and teals look lighter than blues at one lightness: on Paper they go darker, to
    // keep white letters at 4.5:1.
    let (s, l) = if dark {
        (0.45, 0.6)
    } else if (90. ..=190.).contains(&h) {
        (0.5, 0.34)
    } else {
        (0.5, 0.42)
    };
    hsl_rgb(h, s, l)
}

/// The letters and icon on a project's badge: (Night, Paper).
pub const PROJECT_LETTERS: (u32, u32) = (0x0E0F14, 0xFFFFFF);

/// `hsl(h, s, l)` as `0xRRGGBB` (h in degrees, s and l 0 to 1).
fn hsl_rgb(h: f32, s: f32, l: f32) -> u32 {
    let c = (1. - (2. * l - 1.).abs()) * s;
    let hp = h / 60.;
    let x = c * (1. - (hp % 2. - 1.).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = l - c / 2.;
    let to = |v: f32| ((v + m) * 255.).round().clamp(0., 255.) as u32;
    to(r) << 16 | to(g) << 8 | to(b)
}

/// A project's colour as a mark, in the mode on screen.
pub fn project(hue: u16, cx: &App) -> Hsla {
    rgb(project_rgb(hue, cx.theme().mode.is_dark())).into()
}

/// The letters on a project's badge, in the mode on screen.
pub fn project_letters(cx: &App) -> Hsla {
    pick(cx, PROJECT_LETTERS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance of `0xRRGGBB`.
    fn luminance(c: u32) -> f64 {
        let channel = |shift: u32| {
            let v = ((c >> shift) & 0xFF) as f64 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (hi, lo) = (
            luminance(a).max(luminance(b)),
            luminance(a).min(luminance(b)),
        );
        (hi + 0.05) / (lo + 0.05)
    }

    /// Paper's surfaces small text sits on, from the theme file.
    fn paper_surfaces() -> Vec<u32> {
        let themes: serde_json::Value =
            serde_json::from_str(include_str!("../../trek-assets/assets/themes/trek.json"))
                .unwrap();
        let paper = themes["themes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "Trek Paper")
            .expect("Trek Paper");
        [
            "background",
            "sidebar.background",
            "muted.background",
            "popover.background",
        ]
        .iter()
        .map(|k| {
            u32::from_str_radix(
                paper["colors"][*k]
                    .as_str()
                    .unwrap()
                    .trim_start_matches('#'),
                16,
            )
            .unwrap()
        })
        .collect()
    }

    /// Every opaque-or-translucent colour in theme `name` that's near-neutral (its channels within
    /// 0x30 of each other), as (key, 0xRRGGBB), except white, black and the ink on ember.
    fn neutrals(name: &str) -> Vec<(String, u32)> {
        let themes: serde_json::Value =
            serde_json::from_str(include_str!("../../trek-assets/assets/themes/trek.json"))
                .unwrap();
        let theme = themes["themes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .expect(name);
        theme["colors"]
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(k, v)| {
                let hex = v.as_str()?.trim_start_matches('#');
                let c = u32::from_str_radix(hex.get(..6)?, 16).ok()?;
                let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
                // The ink on an ember fill is ember-dark on purpose.
                let on_ember = k.ends_with("primary.foreground");
                let plain = c == 0xFFFFFF || c == 0;
                (r.max(g).max(b) - r.min(g).min(b) <= 0x30 && !on_ember && !plain)
                    .then(|| (k.clone(), c))
            })
            .collect()
    }

    #[test]
    fn night_is_navy_and_paper_is_cool() {
        // Night's surfaces and inks lean blue (navy below, a blue-white above), never the zinc
        // grey that read as "greyscaled out"; Paper's lean cool, never warm or tan.
        let night = neutrals("Trek Night");
        assert!(night.len() > 30, "{}", night.len());
        for (k, c) in night {
            let (r, g, b) = (
                (c >> 16) as i32 & 255,
                (c >> 8) as i32 & 255,
                c as i32 & 255,
            );
            assert!(
                b - r >= 8 && b >= g && g >= r,
                "Night {k} #{c:06X} isn't navy"
            );
        }
        let paper = neutrals("Trek Paper");
        assert!(paper.len() > 30, "{}", paper.len());
        for (k, c) in paper {
            let (r, g, b) = (
                (c >> 16) as i32 & 255,
                (c >> 8) as i32 & 255,
                c as i32 & 255,
            );
            assert!(
                b - r >= 4 && b >= g && g >= r,
                "Paper {k} #{c:06X} isn't cool"
            );
        }
        // The window, as trek-core's themes check text against.
        assert_eq!(colour("Trek Night", "background"), 0x0A101C);
        assert_eq!(colour("Trek Paper", "sidebar.background"), 0xF4F6FA);
    }

    /// Night's surfaces small text sits on.
    fn night_surfaces() -> Vec<u32> {
        [
            "background",
            "sidebar.background",
            "muted.background",
            "accent.background",
        ]
        .iter()
        .map(|k| colour("Trek Night", k))
        .collect()
    }

    /// Minimum CIELAB distance between `a` and `b` for any reader: full colour vision, deutan,
    /// protan and tritan.
    fn apart(a: u32, b: u32) -> f64 {
        (0..4)
            .map(|kind| {
                seen(a, kind)
                    .iter()
                    .zip(seen(b, kind))
                    .map(|(x, y)| (x - y).powi(2))
                    .sum::<f64>()
                    .sqrt()
            })
            .fold(f64::MAX, f64::min)
    }

    #[test]
    fn working_reads_as_text_and_never_as_needs_you_or_failed() {
        // "Working" words and its clock sit on every surface at AA.
        for bg in night_surfaces() {
            let c = contrast(WORKING.0, bg);
            assert!(c >= 4.5, "Night working on #{bg:06X}: {c:.2}:1");
        }
        for bg in paper_surfaces() {
            let c = contrast(WORKING.1, bg);
            assert!(c >= 4.5, "Paper working on #{bg:06X}: {c:.2}:1");
        }
        // Far from ember and red for every reader (the loader's shape says it too).
        for (mode, pick) in [
            ("Night", (|p: (u32, u32)| p.0) as fn((u32, u32)) -> u32),
            ("Paper", |p| p.1),
        ] {
            for (name, other) in [("ember", EMBER), ("red", RED), ("emerald", EMERALD)] {
                let d = apart(pick(WORKING), pick(other));
                assert!(d >= 15., "{mode}: working and {name} are {d:.1} apart");
            }
        }
    }

    #[test]
    fn project_colours_read_and_stay_clear_of_the_state_colours() {
        let picks: Vec<u16> = PROJECT_HUES.iter().copied().chain([200, 222]).collect();
        for dark in [true, false] {
            let letters = if dark {
                PROJECT_LETTERS.0
            } else {
                PROJECT_LETTERS.1
            };
            let sidebar = colour(
                if dark { "Trek Night" } else { "Trek Paper" },
                "sidebar.background",
            );
            for &h in &picks {
                let fill = project_rgb(h, dark);
                let c = contrast(letters, fill);
                assert!(c >= 4.5, "letters on {h}° ({dark}): {c:.2}:1");
                let c = contrast(fill, sidebar);
                assert!(c >= 3., "{h}° badge on the sidebar ({dark}): {c:.2}:1");
            }
            // The hues a name picks are clear of ember and red for every reader, and of the
            // working blue (a badge is a letter tile, but the colour alone shouldn't say it).
            let pick = |p: (u32, u32)| if dark { p.0 } else { p.1 };
            for &h in &PROJECT_HUES {
                let fill = project_rgb(h, dark);
                for (name, other, min) in [
                    ("ember", pick(EMBER), 20.),
                    ("red", pick(RED), 12.),
                    ("working", pick(WORKING), 9.5),
                ] {
                    let d = apart(fill, other);
                    assert!(d >= min, "{h}° and {name} ({dark}): {d:.1} apart");
                }
            }
        }
        // Never in ember's or amber's neighbourhood, nor red's.
        assert!(
            PROJECT_HUES
                .iter()
                .all(|h| !(0..=60).contains(h) && *h < 345)
        );
    }

    #[test]
    fn status_colours_are_readable_as_small_text_on_paper() {
        let surfaces = paper_surfaces();
        assert_eq!(surfaces.len(), 4);
        for (name, (_, paper)) in [
            ("ember-ink", EMBER_INK),
            ("indigo", INDIGO),
            ("emerald", EMERALD),
            ("red", RED),
            ("sky", SKY),
            ("token", TOKEN),
        ] {
            for bg in &surfaces {
                let ratio = contrast(paper, *bg);
                assert!(
                    ratio >= 4.5,
                    "{name} #{paper:06X} on #{bg:06X}: {ratio:.2}:1"
                );
            }
        }
    }

    /// A colour of theme `name` from the theme file, as 0xRRGGBB.
    fn colour(name: &str, key: &str) -> u32 {
        let themes: serde_json::Value =
            serde_json::from_str(include_str!("../../trek-assets/assets/themes/trek.json"))
                .unwrap();
        let theme = themes["themes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .expect(name);
        let hex = theme["colors"][key].as_str().expect(key);
        u32::from_str_radix(&hex.trim_start_matches('#')[..6], 16).unwrap()
    }

    #[test]
    fn red_buttons_and_red_text_both_read_in_each_theme() {
        // A red button's white text, at rest and under the pointer, and red text on the
        // window: no one red does both on Night, so buttons take `danger` and text takes `red`.
        for name in ["Trek Night", "Trek Paper"] {
            let ink = colour(name, "danger.foreground");
            for fill in ["danger.background", "danger.hover.background"] {
                let c = contrast(ink, colour(name, fill));
                assert!(c >= 4.5, "{name}: text on {fill} is {c:.2}:1");
            }
            let c = contrast(colour(name, "base.red"), colour(name, "background"));
            assert!(c >= 4.5, "{name}: red text on the window is {c:.2}:1");
        }
    }

    #[test]
    fn ember_is_the_site_s_ember_in_every_place_that_draws_it() {
        // site/DESIGN.md is the source. The theme file's main button is not ember: ember is
        // "needs you" and Send, and the main button is Harbour's blue.
        let design = include_str!("../../../site/DESIGN.md");
        for (key, value) in [
            ("ember", EMBER.1),
            ("ember-hover", EMBER_HOVER.1),
            ("on-ember", ON_EMBER.1),
            ("ember-night", EMBER.0),
            ("ember-hover-night", EMBER_HOVER.0),
            ("on-ember-night", ON_EMBER.0),
        ] {
            let line = format!("  {key}: \"#{value:06X}\"");
            assert!(design.contains(&line), "site/DESIGN.md has no {line}");
        }
        for (name, pick) in [
            ("Trek Night", (|p: (u32, u32)| p.0) as fn((u32, u32)) -> u32),
            ("Trek Paper", |p| p.1),
        ] {
            assert_eq!(colour(name, "primary.background"), pick(ACTION), "{name}");
            assert_eq!(
                colour(name, "primary.hover.background"),
                pick(ACTION_HOVER),
                "{name}"
            );
            assert_eq!(
                colour(name, "primary.active.background"),
                pick(ACTION_ACTIVE),
                "{name}"
            );
            assert_eq!(
                colour(name, "primary.foreground"),
                pick(ON_ACTION),
                "{name}"
            );
            for key in ["primary.background", "sidebar.primary.background"] {
                assert_ne!(colour(name, key), pick(EMBER), "{name} {key}");
            }
            for fill in [ACTION, ACTION_HOVER, ACTION_ACTIVE] {
                assert!(
                    contrast(pick(fill), pick(ON_ACTION)) >= 4.5,
                    "{name} #{:06X}",
                    pick(fill)
                );
            }
        }
    }

    #[test]
    fn ember_text_reads_where_it_sits() {
        // Ember fills carry their ink at AA in both modes.
        for fill in [EMBER, EMBER_HOVER] {
            assert!(contrast(fill.0, ON_EMBER.0) >= 4.5, "Night #{:06X}", fill.0);
            assert!(contrast(fill.1, ON_EMBER.1) >= 4.5, "Paper #{:06X}", fill.1);
        }
        // Paper's ember is too light for body text, which is why ember-ink exists.
        assert!(
            paper_surfaces()
                .iter()
                .any(|bg| contrast(EMBER.1, *bg) < 4.5)
        );
        // Night's ember-ink is its ember, and reads on Night's surfaces.
        assert_eq!(EMBER_INK.0, EMBER.0);
        for key in ["background", "sidebar.background", "muted.background"] {
            let c = contrast(EMBER_INK.0, colour("Trek Night", key));
            assert!(c >= 4.5, "ember on Night {key}: {c:.2}:1");
        }
    }

    /// CIELAB of `c` as a colour-blind reader of `kind` sees it (Machado 2009, severity 1).
    fn seen(c: u32, kind: usize) -> [f64; 3] {
        const M: [[[f64; 3]; 3]; 4] = [
            [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            [
                [0.367322, 0.860646, -0.227968],
                [0.280085, 0.672501, 0.047413],
                [-0.011820, 0.042940, 0.968881],
            ],
            [
                [0.152286, 1.052583, -0.204868],
                [0.114503, 0.786281, 0.099216],
                [-0.003882, -0.048116, 1.051998],
            ],
            [
                [1.255528, -0.076749, -0.178779],
                [-0.078411, 0.930809, 0.147602],
                [0.004733, 0.691367, 0.303900],
            ],
        ];
        let lin = |v: u32| {
            let v = (v & 255) as f64 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let rgb = [lin(c >> 16), lin(c >> 8), lin(c)];
        let m = M[kind];
        let [r, g, b] = [0, 1, 2]
            .map(|i| (m[i][0] * rgb[0] + m[i][1] * rgb[1] + m[i][2] * rgb[2]).clamp(0., 1.));
        let (x, y, z) = (
            0.4124 * r + 0.3576 * g + 0.1805 * b,
            0.2126 * r + 0.7152 * g + 0.0722 * b,
            0.0193 * r + 0.1192 * g + 0.9505 * b,
        );
        let f = |t: f64| {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16. / 116.
            }
        };
        let (fx, fy, fz) = (f(x / 0.95047), f(y), f(z / 1.08883));
        [116. * fy - 16., 500. * (fx - fy), 200. * (fy - fz)]
    }

    #[test]
    fn chart_series_stay_apart_for_colour_blind_readers_and_wear_no_ember() {
        for pick in [(|p: (u32, u32)| p.0) as fn((u32, u32)) -> u32, |p| p.1] {
            for pair in SERIES.windows(2) {
                for kind in 0..4 {
                    let (a, b) = (seen(pick(pair[0]), kind), seen(pick(pair[1]), kind));
                    let de = a
                        .iter()
                        .zip(b)
                        .map(|(x, y)| (x - y).powi(2))
                        .sum::<f64>()
                        .sqrt();
                    assert!(
                        de >= 8.,
                        "{:06X} beside {:06X}: ΔE {de:.1}",
                        pick(pair[0]),
                        pick(pair[1])
                    );
                }
            }
        }
        assert!(SERIES.iter().all(|s| *s != EMBER && *s != EMBER_INK));
    }

    #[test]
    fn white_never_sits_on_ember() {
        // White on ember is short of AA in both modes, so the ink on ember is dark in both (the
        // editor's Keep and the count badges once drew white).
        assert!(contrast(0xFFFFFF, EMBER.0) < 4.5);
        assert!(contrast(0xFFFFFF, EMBER.1) < 4.5);
    }
}
