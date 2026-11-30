//! Trek's semantic colors beyond the GPUI Kit theme tokens: run-state beacons and hand-holding tints.
//! Ember for what needs you and the one main action, red for what broke, emerald for what's done;
//! work in progress moves rather than changes colour, and everything else uses muted theme tokens.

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
// to review, a cut-off turn) and the one main action on a screen (Send, "Approve and start"),
// and nothing else. Work in progress is neutral and moves; a warning that doesn't need the user
// yet is neutral ink with its words or icon; red is what broke. There is no amber.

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
const INDIGO: (u32, u32) = (0x8B8CFF, 0x5B5BD6);
const EMERALD: (u32, u32) = (0x3FCF8E, 0x177D4E);
const RED: (u32, u32) = (0xFF5A5F, 0xCC343A);
const SKY: (u32, u32) = (0x5AA9FF, 0x2B6CC4);
/// A `/` command or skill accepted into the composer: plain blue text (its ghost completion is
/// the same blue, faded).
const TOKEN: (u32, u32) = (0x86ABF5, 0x3E6DC2);
/// Links in agent answers: ember-ink.
pub const LINK: (u32, u32) = EMBER_INK;

/// A Trek theme's accent and the ink drawn on it (`trek_core::themes`). It tints links, selection
/// and the marks of what's chosen while the theme is in use; never "needs you" or the main
/// button, which stay ember in every theme.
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
/// Ember as a fill under [`on_ember`] text (the main button, a count of what needs you).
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

/// PREVIEW ONLY (removed once the owner picks): the colour options under review, chosen with
/// `TREK_COLOUR_OPTION=a|b|c` (anything else is today's neutral working and grey projects).
pub struct ColourOption {
    /// (Night, Paper).
    pub working: Option<(u32, u32)>,
    /// The hues a project takes from its name when it has none of its own; empty: grey.
    pub project_hues: &'static [u16],
    /// Project badges as a solid fill with dark (Night) or white (Paper) letters, instead of a
    /// soft tint with coloured letters.
    pub solid: bool,
}

pub fn colour_option() -> &'static ColourOption {
    static OPT: std::sync::OnceLock<ColourOption> = std::sync::OnceLock::new();
    OPT.get_or_init(|| {
        match std::env::var("TREK_COLOUR_OPTION").as_deref() {
            // Lake: calm blue; auto project hues keep clear of it.
            Ok("a") => ColourOption {
                working: Some((0x6EA8FE, 0x2563C9)),
                project_hues: &[175, 145, 300, 335, 272],
                solid: true,
            },
            // Dusk: violet.
            Ok("b") => ColourOption {
                working: Some((0xA594FF, 0x6447D6)),
                project_hues: &[175, 145, 200, 335],
                solid: true,
            },
            // Harbour: blue on navy.
            Ok("c") => ColourOption {
                working: Some((0x7DB3FF, 0x2563C9)),
                project_hues: &[175, 145, 300, 335, 272],
                solid: true,
            },
            _ => ColourOption {
                working: None,
                project_hues: &[],
                solid: false,
            },
        }
    })
}

/// A thread at work (its turn running, or waiting on its sub-agents). Never ember. Its mark also
/// moves (a turning loader).
pub fn working(cx: &App) -> Hsla {
    match colour_option().working {
        Some(w) => pick(cx, w),
        None => cx.theme().foreground,
    }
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

    /// Every colour in theme `name` that's a grey (its channels within 0x20 of each other), as
    /// (key, 0xRRGGBB), translucent ones included by their colour.
    fn greys(name: &str) -> Vec<(String, u32)> {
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
                (r.max(g).max(b) - r.min(g).min(b) <= 0x20 && !on_ember).then(|| (k.clone(), c))
            })
            .collect()
    }

    #[test]
    fn each_theme_s_greys_are_one_family() {
        // Night's greys are zinc: red and green level, blue a touch above, never the blue-grey
        // of another theme. Paper's are warm: red over blue by a little, never a tan.
        let night = greys("Trek Night");
        assert!(night.len() > 30, "{}", night.len());
        for (k, c) in night {
            let (r, g, b) = (
                (c >> 16) as i32 & 255,
                (c >> 8) as i32 & 255,
                c as i32 & 255,
            );
            assert!(
                (g - r).abs() <= 1 && (0..=9).contains(&(b - r)),
                "Night {k} #{c:06X} isn't a zinc grey"
            );
        }
        let paper = greys("Trek Paper");
        assert!(paper.len() > 30, "{}", paper.len());
        for (k, c) in paper {
            let (r, g, b) = (
                (c >> 16) as i32 & 255,
                (c >> 8) as i32 & 255,
                c as i32 & 255,
            );
            assert!(
                (-2..=10).contains(&(r - b)) && g <= r.max(b) && g >= r.min(b),
                "Paper {k} #{c:06X} isn't a warm grey"
            );
        }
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
        // site/DESIGN.md is the source; the theme file's main-button tokens follow it.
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
            assert_eq!(colour(name, "primary.background"), pick(EMBER), "{name}");
            assert_eq!(
                colour(name, "primary.hover.background"),
                pick(EMBER_HOVER),
                "{name}"
            );
            assert_eq!(colour(name, "primary.foreground"), pick(ON_EMBER), "{name}");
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
