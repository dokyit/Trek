//! What a board's style is: how the product on it looks, learned from one of its screens.
//!
//! ```text
//! designs/booking-app/style/
//!   learned.json    what was measured (`Measured`), and on which frame
//!   style.md        the same in a few plain words, which the person may change
//!   sheet.png       those words as a picture, in the product's own type
//! ```
//!
//! A screen is measured as it's drawn (`LEARN_JS`), by Trek and not by an agent: the same page
//! gives the same style every time. An agent that makes a screen is given the words, the
//! measurements (`Measured::values`), the learned frame's picture and its code, all four: with
//! the words alone what it makes is another product. Where the words say something else than what
//! was measured, the person changed them, and they hold (`Learned::told`).

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Run in Trek's own world of the page; answers a `Measured`.
pub const LEARN_JS: &str = include_str!("learn.js");
/// The page the style's picture is taken of: `Learned::sheet` puts what it shows in it.
const SHEET: &str = include_str!("sheet.html");
/// How wide that page is, in points.
pub const SHEET_WIDTH: f32 = 760.;

pub(super) const FOLDER: &str = "style";
pub(super) const LEARNED: &str = "learned.json";
const WORDS: &str = "style.md";
const PICTURE: &str = "sheet.png";
/// The most a page's answer, and the words, may weigh.
const ANSWER_CAP: usize = 256 << 10;
const WORDS_CAP: usize = 64 << 10;

/// Something the page has, how much of it there is, and what says so.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    pub is: String,
    pub n: f64,
    pub eg: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Type {
    pub family: String,
    pub size: f32,
    pub weight: u32,
    pub italic: bool,
    /// The line's height and the tracking, in parts of the size. 0: the font's own.
    pub line: f32,
    pub track: f32,
    pub caps: bool,
    pub upright: bool,
    pub ink: String,
    pub n: f64,
    pub eg: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Control {
    pub tag: String,
    pub tall: f32,
    pub side: f32,
    pub ground: String,
    pub ink: String,
    pub family: String,
    pub size: f32,
    pub weight: u32,
    pub track: f32,
    /// 999: round.
    pub corner: f32,
    pub line: f32,
    pub line_ink: String,
    pub n: f64,
    pub eg: Vec<String>,
}

/// One text where it stands among those it stands with.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    pub words: String,
    #[serde(flatten)]
    pub look: Type,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// How many lines it takes.
    pub rows: u32,
}

/// A few texts that stand together on the page, and what they stand on: none for the page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub ground: String,
    pub line: f32,
    pub line_ink: String,
    pub corner: f32,
    pub shadow: String,
    pub pad: f32,
    pub w: f32,
    pub h: f32,
    pub said: Vec<Said>,
}

/// A field with words in it, and its label.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Field {
    #[serde(flatten)]
    pub control: Control,
    pub label: Option<Said>,
    pub w: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Face {
    pub family: String,
    /// Its file, by its name from the page.
    pub file: String,
    pub weight: String,
    pub style: String,
    pub stretch: String,
    pub range: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Image {
    /// Its file, by its name from the page; none for one from elsewhere.
    pub file: String,
    /// Where it is on the page.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub corner: f32,
    pub shadow: String,
}

/// A page as it's drawn: what's used most first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Measured {
    pub width: f32,
    pub height: f32,
    /// Colours: `#RRGGBB`, or `#RRGGBB at 40 %`.
    pub ground: Vec<Used>,
    pub ink: Vec<Used>,
    pub line: Vec<Used>,
    #[serde(rename = "type")]
    pub kinds: Vec<Type>,
    pub gaps: Vec<Used>,
    pub pads: Vec<Used>,
    /// Corners, in points, or `round`.
    pub round: Vec<Used>,
    pub shade: Vec<Used>,
    pub controls: Vec<Control>,
    pub edges: Vec<Used>,
    pub faces: Vec<Face>,
    pub image: Option<Image>,
    /// To show it with: the page's title and what's right under it, a few of its parts as they
    /// stand there, buttons that are side by side, and a field.
    pub title: Vec<Said>,
    pub groups: Vec<Group>,
    pub rows: Vec<Vec<Control>>,
    pub field: Option<Field>,
}

/// A colour by the name the words give it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Swatch {
    pub name: String,
    pub hex: String,
}

type Rgb = [f32; 3];

fn rgb(hex: &str) -> Option<Rgb> {
    let hex = hex.strip_prefix('#').filter(|h| h.len() == 6)?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some([16, 8, 0].map(|s| (v >> s & 255) as f32 / 255.))
}

/// Hue in degrees, saturation and lightness, as HSL has them.
fn hsl([r, g, b]: Rgb) -> (f32, f32, f32) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2., max - min);
    if d < 1e-4 {
        return (0., 0., l);
    }
    let s = d / (1. - (2. * l - 1.).abs()).max(1e-4);
    let h = match max {
        m if m == r => ((g - b) / d).rem_euclid(6.),
        m if m == g => (b - r) / d + 2.,
        _ => (r - g) / d + 4.,
    };
    (h * 60., s, l)
}

fn luminance(c: Rgb) -> f32 {
    let [r, g, b] = c.map(|v| match v <= 0.04045 {
        true => v / 12.92,
        false => ((v + 0.055) / 1.055).powf(2.4),
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// How far apart two colours are to read: 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn far(a: Rgb, b: Rgb) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

fn hue_name(c: Rgb) -> &'static str {
    match hsl(c).0 {
        h if !(12. ..345.).contains(&h) => "Red",
        h if h < 42. => "Orange",
        h if h < 68. => "Yellow",
        h if h < 160. => "Green",
        h if h < 195. => "Teal",
        h if h < 235. => "Blue",
        h if h < 262. => "Indigo",
        h if h < 300. => "Purple",
        _ => "Pink",
    }
}

/// A font's name as people say it.
fn face(family: &str) -> String {
    let first = family.split(',').next().unwrap_or("").trim();
    let first = first.trim_matches(['"', '\'']);
    match first.to_ascii_lowercase().as_str() {
        "" | "-apple-system" | "blinkmacsystemfont" | "system-ui" | "ui-sans-serif" => {
            "The system’s font".into()
        }
        "ui-monospace" => "The system’s mono font".into(),
        "ui-serif" => "The system’s serif font".into(),
        _ => first.to_string(),
    }
}

fn weight_name(w: u32) -> &'static str {
    match w {
        ..=349 => "light",
        350..=449 => "regular",
        450..=549 => "medium",
        550..=649 => "semibold",
        _ => "bold",
    }
}

/// `a, b and c`.
fn and(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

fn number(v: f32) -> String {
    let v = (v * 10.).round() / 10.;
    if v.fract() == 0. {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

impl Measured {
    /// A page's answer. It's a page's word: what isn't a colour or a size is left out, and
    /// nothing in it is long.
    pub fn read(answer: &str) -> Option<Measured> {
        if answer.len() > ANSWER_CAP {
            return None;
        }
        let mut m: Measured = serde_json::from_str(answer).ok()?;
        let sound = |v: f32| v.is_finite() && (0. ..100_000.).contains(&v);
        if !sound(m.width) || !m.height.is_finite() || m.width < 1. {
            return None;
        }
        let cut = |s: &mut String, n: usize| {
            if s.chars().nth(n).is_some() {
                *s = s.chars().take(n).collect();
            }
        };
        let egs = |eg: &mut Vec<String>| {
            eg.truncate(3);
            for e in eg {
                cut(e, 180);
                // One line of the words is one line.
                *e = e.split_whitespace().collect::<Vec<_>>().join(" ");
            }
        };
        let color = |s: &str| solid(s).is_some() || s.is_empty();
        m.ground.retain(|u| solid(&u.is).is_some());
        m.ink.retain(|u| solid(&u.is).is_some());
        m.kinds.retain(|t| sound(t.size) && color(&t.ink));
        m.controls.retain(|c| {
            sound(c.tall)
                && sound(c.size)
                && [&c.ground, &c.ink, &c.line_ink].iter().all(|v| color(v))
        });
        for list in [
            &mut m.ground,
            &mut m.ink,
            &mut m.line,
            &mut m.gaps,
            &mut m.pads,
            &mut m.round,
            &mut m.shade,
            &mut m.edges,
        ] {
            list.truncate(16);
            for u in list {
                cut(&mut u.is, 300);
                egs(&mut u.eg);
            }
        }
        m.kinds.truncate(24);
        m.controls.truncate(12);
        m.faces.truncate(24);
        for t in &mut m.kinds {
            cut(&mut t.family, 200);
            egs(&mut t.eg);
        }
        for c in &mut m.controls {
            cut(&mut c.family, 200);
            egs(&mut c.eg);
        }
        let plain = |c: &Control| {
            sound(c.tall)
                && sound(c.size)
                && !c.eg.is_empty()
                && [&c.ground, &c.ink, &c.line_ink].iter().all(|v| color(v))
        };
        let near = |v: f32| v.is_finite() && (-10. ..2_000.).contains(&v);
        let mut said = |t: &mut Said| {
            cut(&mut t.look.family, 200);
            t.look.eg.clear();
            cut(&mut t.words, 180);
            t.words = t.words.split_whitespace().collect::<Vec<_>>().join(" ");
            !t.words.is_empty()
                && sound(t.look.size)
                && color(&t.look.ink)
                && near(t.x)
                && near(t.y)
                && near(t.w)
        };
        m.title.truncate(2);
        m.title.retain_mut(&mut said);
        m.groups.truncate(2);
        m.groups.retain_mut(|g| {
            g.said.truncate(5);
            g.said.retain_mut(&mut said);
            cut(&mut g.shadow, 300);
            !g.said.is_empty()
                && [g.line, g.corner, g.pad, g.w, g.h].iter().all(|v| near(*v))
                && color(&g.ground)
                && color(&g.line_ink)
        });
        m.rows.truncate(12);
        for c in m.rows.iter_mut().flatten() {
            cut(&mut c.family, 200);
            egs(&mut c.eg);
        }
        m.rows
            .retain(|r| (1..5).contains(&r.len()) && r.iter().all(plain));
        if let Some(f) = &mut m.field {
            cut(&mut f.control.family, 200);
            egs(&mut f.control.eg);
            if f.label.as_mut().is_some_and(|l| !said(l)) {
                f.label = None;
            }
        }
        m.field = m.field.filter(|f| plain(&f.control) && near(f.w));
        (!m.ground.is_empty()).then_some(m)
    }

    fn page(&self) -> Rgb {
        (self.ground.iter())
            .find_map(|u| rgb(&u.is))
            .unwrap_or([1.; 3])
    }

    /// Its colours by name: the page, a card, the words, then what stands out.
    pub fn swatches(&self) -> Vec<Swatch> {
        let page = self.page();
        let mut out: Vec<(String, Rgb, String)> = vec![];
        let whole = (self.width * self.height.max(1.)) as f64;
        let vivid = |c: Rgb| {
            let (_, s, l) = hsl(c);
            s > 0.35 && (0.12..0.88).contains(&l)
        };
        if let Some(first) = self.ground.iter().find(|u| rgb(&u.is).is_some()) {
            out.push(("Page".into(), page, first.is.clone()));
        }
        let card = (self.ground.iter().skip(1))
            .filter(|u| u.n > whole * 0.03)
            .find(|u| rgb(&u.is).is_some_and(|c| far(c, page) > 0.02 && contrast(c, page) < 2.));
        if let Some(card) = card {
            if let Some(c) = rgb(&card.is) {
                out.push(("Card".into(), c, card.is.clone()));
            }
        }
        // Two that look the same are one, and so are two of one name.
        let mut add = |name: &str, hex: &str| {
            let Some(c) = rgb(hex) else { return };
            if !(out.iter()).any(|(n, o, _)| n == name || far(*o, c) < 0.06) {
                out.push((name.into(), c, hex.to_string()));
            }
        };
        let said: f64 = self.ink.iter().map(|u| u.n).sum();
        let mut plain: Vec<(f32, &Used)> = (self.ink.iter())
            .filter(|u| u.n > said * 0.04)
            .filter_map(|u| Some((contrast(rgb(&u.is).filter(|c| !vivid(*c))?, page), u)))
            .collect();
        plain.sort_by(|a, b| b.0.total_cmp(&a.0));
        if let Some((_, text)) = plain.first() {
            add("Text", &text.is);
        }
        let quiet = (plain.iter().skip(1))
            .filter(|(k, _)| *k < plain[0].0 * 0.7 && *k > 1.5)
            .max_by(|a, b| a.1.n.total_cmp(&b.1.n));
        if let Some((_, quiet)) = quiet {
            add("Quiet text", &quiet.is);
        }
        // Dark grounds and what's vivid, by how much of it there is.
        let dark = (self.ground.iter().skip(1))
            .filter(|u| u.n > whole * 0.05)
            .find(|u| rgb(&u.is).is_some_and(|c| !vivid(c) && contrast(c, page) >= 2.));
        if let Some(dark) = dark {
            add("Dark ground", &dark.is);
        }
        for u in (self.ground.iter().skip(1)).chain(&self.ink) {
            if let Some(c) = rgb(&u.is).filter(|c| vivid(*c)) {
                add(hue_name(c), &u.is);
            }
        }
        (out.into_iter().take(6))
            .map(|(name, _, hex)| Swatch { name, hex })
            .collect()
    }

    /// Its buttons, the main one first: filled in a colour that stands out, with words on it.
    /// A step of a page list or an entry of a menu is made like one, and comes after.
    fn buttons(&self) -> Vec<&Control> {
        let page = self.page();
        let mut all: Vec<&Control> = (self.controls.iter())
            .filter(|c| c.tag == "button" && c.eg.iter().any(|e| e.chars().count() > 2))
            .collect();
        all.sort_by_key(|c| {
            let filled = solid(&c.ground).is_some_and(|g| contrast(g, page) > 2.);
            std::cmp::Reverse(2 * u8::from(filled) + u8::from(c.corner > 0.))
        });
        all
    }

    /// The style in a few plain words, `from` the screen it was learned from: what the person
    /// reads and may change.
    pub fn words(&self, from: &str) -> String {
        let mut out = vec![
            format!("Learned from {from}."),
            String::new(),
            "Colour".into(),
        ];
        out.extend((self.swatches().iter()).map(|s| format!("{}: {}", s.name, s.hex)));

        out.extend([String::new(), "Type".into()]);
        let mut faces: Vec<(String, Vec<&Type>)> = vec![];
        for t in &self.kinds {
            let name = face(&t.family);
            match faces.iter_mut().find(|(n, _)| *n == name) {
                Some((_, list)) => list.push(t),
                None => faces.push((name, vec![t])),
            }
        }
        for (name, list) in faces.iter().take(4) {
            let mut sizes: Vec<f32> = list.iter().map(|t| t.size).collect();
            sizes.sort_by(|a, b| b.total_cmp(a));
            sizes.dedup();
            let few: Vec<String> = sizes.iter().take(6).map(|s| number(*s)).collect();
            let mut weights: Vec<u32> = list.iter().map(|t| t.weight).collect();
            weights.sort_unstable();
            let mut kinds: Vec<String> = weights
                .iter()
                .map(|w| weight_name(*w).to_string())
                .collect();
            kinds.dedup();
            if list.iter().any(|t| t.italic) {
                kinds.push("italic".into());
            }
            out.push(format!("{name}: {}. In {}.", few.join(", "), and(&kinds)));
        }
        let big = self.kinds.iter().max_by(|a, b| a.size.total_cmp(&b.size));
        if let Some(big) = big.filter(|t| t.size >= 28. && t.track < -0.005) {
            let by = number(-big.track * 100.);
            out.push(format!("Large words are set tight, {by} % closer."));
        }

        out.extend([String::new(), "Shape".into()]);
        let corners: Vec<String> = (self.round.iter().take(3)).map(|u| u.is.clone()).collect();
        if !corners.is_empty() {
            out.push(format!("Corners: {}", and(&corners)));
        }
        if let Some(b) = self.buttons().first() {
            let line = match b.line > 0. {
                true => format!(", with a line of {}", number(b.line)),
                false => String::new(),
            };
            let (tall, side) = (number(b.tall), number(b.side));
            out.push(format!("Buttons: {tall} high, {side} at each side{line}"));
        }
        if let Some(line) = self.line.first() {
            out.push(format!("Lines: {}", line.is));
        }
        let shades =
            (self.shade.iter()).filter(|u| !u.is.contains("inset") || u.is.contains("), "));
        let on: Vec<String> = (shades.flat_map(|u| u.eg.first()))
            .map(|e| match e.as_str() {
                "img" => "pictures".to_string(),
                e => format!("“{e}”"),
            })
            .take(2)
            .collect();
        out.push(match on.is_empty() {
            true => "No shadows.".into(),
            false => format!("Shadows: on {}", and(&on)),
        });

        let few = |list: &[Used]| {
            let mut v: Vec<f32> = (list.iter().take(6))
                .filter_map(|u| u.is.parse().ok())
                .collect();
            v.sort_by(f32::total_cmp);
            (v.iter().map(|v| number(*v)).collect::<Vec<_>>()).join(", ")
        };
        let (gaps, pads) = (few(&self.gaps), few(&self.pads));
        if !gaps.is_empty() || !pads.is_empty() {
            out.extend([String::new(), "Space".into()]);
            if !gaps.is_empty() {
                out.push(format!("Between things: {gaps}"));
            }
            if !pads.is_empty() {
                out.push(format!("Inside things: {pads}"));
            }
        }
        out.join("\n") + "\n"
    }

    /// Everything that was measured, for an agent.
    pub fn values(&self) -> String {
        use std::fmt::Write as _;
        let mut out = format!(
            "# How this product looks\n\nMeasured from its screen as drawn, {} points wide. What's \
             used most comes first.\n",
            number(self.width)
        );
        let eg = |eg: &[String]| match eg.is_empty() {
            true => String::new(),
            false => {
                let eg: Vec<String> = (eg.iter())
                    .map(|e| format!("“{}”", e.chars().take(40).collect::<String>()))
                    .collect();
                format!(": {}", eg.join(", "))
            }
        };
        let mut list = |title: &str, rows: Vec<String>| {
            if !rows.is_empty() {
                let _ = write!(out, "\n## {title}\n\n- {}\n", rows.join("\n- "));
            }
        };
        let whole = (self.width * self.height.max(1.)) as f64;
        let used = |u: &Used| format!("{}{}", u.is, eg(&u.eg));
        list(
            "Grounds",
            (self.ground.iter())
                .map(|u| match (u.n / whole * 100.).round().min(100.) {
                    0. => format!("{}, under 1 % of the screen{}", u.is, eg(&u.eg)),
                    n => format!("{}, {n} % of the screen{}", u.is, eg(&u.eg)),
                })
                .collect(),
        );
        list("Text colours", self.ink.iter().map(used).collect());
        list("Lines", self.line.iter().map(used).collect());
        list(
            "Type",
            (self.kinds.iter())
                .map(|t| {
                    let mut row = format!("{} {}px {}", t.family, number(t.size), t.weight);
                    if t.italic {
                        row += " italic";
                    }
                    if t.line > 0. {
                        let _ = write!(row, " line {}", t.line);
                    }
                    if t.track != 0. {
                        let _ = write!(row, " tracking {}em", t.track);
                    }
                    if t.caps {
                        row += " uppercase";
                    }
                    if t.upright {
                        row += " written downwards";
                    }
                    format!("{row}, {}{}", t.ink, eg(&t.eg))
                })
                .collect(),
        );
        list("Corners", self.round.iter().map(used).collect());
        list("Shadows", self.shade.iter().map(used).collect());
        list(
            "Buttons and fields",
            (self.controls.iter())
                .map(|c| {
                    let line = match c.line > 0. {
                        true => format!("{}px {}", number(c.line), c.line_ink),
                        false => "none".into(),
                    };
                    let ground = if c.ground.is_empty() {
                        "none"
                    } else {
                        &c.ground
                    };
                    let corner = match c.corner >= 999. {
                        true => "round".into(),
                        false => number(c.corner) + "px",
                    };
                    format!(
                        "{}: {}px tall, sides {}px, ground {ground}, text {} {}px {}, corner \
                         {corner}, line {line}{}",
                        c.tag,
                        number(c.tall),
                        number(c.side),
                        c.ink,
                        number(c.size),
                        c.weight,
                        eg(&c.eg)
                    )
                })
                .collect(),
        );
        let row = |list: &[Used]| {
            (list.iter().map(|u| u.is.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut space = vec![];
        for (what, list) in [
            ("Between things", &self.gaps),
            ("Inside things", &self.pads),
            ("Things line up on the left at", &self.edges),
        ] {
            if !list.is_empty() {
                space.push(format!("{what}: {} px", row(list)));
            }
        }
        list("Spacing", space);
        list(
            "Font files",
            (self.faces.iter())
                .filter(|f| !f.file.is_empty())
                .map(|f| {
                    let rest: Vec<&str> = [&f.weight, &f.style, &f.stretch]
                        .into_iter()
                        .map(String::as_str)
                        .filter(|v| !v.is_empty())
                        .collect();
                    format!("{}: {} ({})", f.family, f.file, rest.join(", "))
                })
                .collect(),
        );
        out
    }

    /// Every use of a colour in `to` becomes the one beside it, all at once: two may change
    /// places.
    fn recolour(&mut self, to: &[(Swatch, String)]) {
        let swap = |s: &mut String| {
            let Some((hex, rest)) = s.split_at_checked(7) else {
                return;
            };
            if let Some((_, now)) = to.iter().find(|(was, _)| was.hex == hex) {
                *s = format!("{now}{rest}");
            }
        };
        for u in self.ground.iter_mut().chain(&mut self.ink) {
            swap(&mut u.is);
        }
        for u in &mut self.line {
            if let Some((width, ink)) = u.is.split_once('#') {
                let mut ink = format!("#{ink}");
                swap(&mut ink);
                u.is = format!("{width}{ink}");
            }
        }
        for t in &mut self.kinds {
            swap(&mut t.ink);
        }
        let field = self.field.as_mut();
        let (field, label) =
            field.map_or((None, None), |f| (Some(&mut f.control), f.label.as_mut()));
        for c in (self.controls.iter_mut())
            .chain(self.rows.iter_mut().flatten())
            .chain(field)
        {
            for v in [&mut c.ground, &mut c.ink, &mut c.line_ink] {
                swap(v);
            }
        }
        for g in &mut self.groups {
            swap(&mut g.ground);
            swap(&mut g.line_ink);
        }
        for t in (self.title.iter_mut())
            .chain(self.groups.iter_mut().flat_map(|g| &mut g.said))
            .chain(label)
        {
            swap(&mut t.look.ink);
        }
    }
}

/// `#RRGGBB`, with or without ` at 40 %`: its colour.
fn solid(s: &str) -> Option<Rgb> {
    let (hex, rest) = s.split_at_checked(7)?;
    let rest = rest.strip_prefix(" at ").and_then(|r| r.strip_suffix(" %"));
    let sound = s.len() == 7 || rest.is_some_and(|n| n.parse::<u8>().is_ok_and(|n| n <= 100));
    rgb(hex).filter(|_| sound)
}

/// A board's style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Learned {
    /// The frame it was learned from, and what that was called.
    pub frame: String,
    pub from: String,
    pub measured: Measured,
    #[serde(skip)]
    pub words: String,
}

impl Learned {
    pub fn new(frame: &str, from: &str, measured: Measured) -> Learned {
        Learned {
            frame: frame.into(),
            from: from.into(),
            words: measured.words(from),
            measured,
        }
    }

    /// The board's in `dir`, if it has one.
    pub fn kept(dir: &Path) -> Option<Learned> {
        let of = dir.join(FOLDER);
        let read = |name: &str, cap: usize| {
            let bytes = std::fs::read(of.join(name)).ok()?;
            (bytes.len() <= cap).then_some(bytes)
        };
        let mut style: Learned = serde_json::from_slice(&read(LEARNED, ANSWER_CAP * 2)?).ok()?;
        // Read as a page's answer is: a board can come from anywhere.
        style.measured = Measured::read(&serde_json::to_string(&style.measured).ok()?)?;
        style.words = match read(WORDS, WORDS_CAP) {
            Some(words) => String::from_utf8_lossy(&words).into_owned(),
            None => style.measured.words(&style.from),
        };
        Some(style)
    }

    pub fn keep(&self, dir: &Path) -> std::io::Result<()> {
        let of = dir.join(FOLDER);
        crate::durable::make_folder(&of)?;
        let json = serde_json::to_vec_pretty(self)?;
        for (name, bytes) in [(LEARNED, &json[..]), (WORDS, self.words.as_bytes())] {
            let new = of.join(format!("{name}.new"));
            super::write_out(&new, bytes)?;
            crate::durable::rename(&new, &of.join(name))?;
        }
        Ok(())
    }

    /// The person changed the words since they were made.
    pub fn changed(&self) -> bool {
        self.words.trim() != self.measured.words(&self.from).trim()
    }

    /// Its colours as they were measured, each with what the person's words make of it:
    /// `Red: #D2432A` changed to another is another.
    fn chosen(&self) -> Vec<(Swatch, String)> {
        let now = |name: &str| {
            self.words.lines().find_map(|line| {
                let (said, rest) = line.split_once(':')?;
                let hex = rest.trim().get(..7)?;
                (said.trim().eq_ignore_ascii_case(name) && rgb(hex).is_some())
                    .then(|| hex.to_ascii_uppercase())
            })
        };
        (self.measured.swatches().into_iter())
            .map(|s| {
                let hex = now(&s.name).unwrap_or_else(|| s.hex.clone());
                (s, hex)
            })
            .collect()
    }

    /// What was measured, in the colours the person's words give, wherever each is used.
    pub fn told(&self) -> Measured {
        let mut told = self.measured.clone();
        told.recolour(&self.chosen());
        told
    }

    /// The style as an agent is given it: the words, which hold, and what was measured.
    pub fn given(&self) -> String {
        format!("{}\n\n{}", self.words.trim(), self.told().values())
    }

    /// A page that shows the style in its own type and colours, to be run beside the files of
    /// the frame it was learned from.
    pub fn sheet(&self) -> String {
        let swatches: Vec<Swatch> = (self.chosen().into_iter())
            .map(|(was, hex)| Swatch {
                name: was.name,
                hex,
            })
            .collect();
        let mut told = self.told();
        told.controls = told.buttons().into_iter().cloned().collect();
        let shows = serde_json::json!({ "swatches": swatches, "style": told });
        // Inside a script element: nothing in it may end that, or open a comment.
        let shows = shows.to_string().replace('<', "\\u003c");
        SHEET.replace("/*SHOWS*/null", &shows)
    }
}

/// Where the style's picture is kept.
pub fn picture(dir: &Path) -> std::path::PathBuf {
    dir.join(FOLDER).join(PICTURE)
}

/// Keep the style's picture, a PNG.
pub fn keep_picture(dir: &Path, png: &[u8]) -> std::io::Result<()> {
    let of = dir.join(FOLDER);
    crate::durable::make_folder(&of)?;
    let new = of.join(format!("{PICTURE}.new"));
    super::write_out(&new, png)?;
    crate::durable::rename(&new, &of.join(PICTURE))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page's answer, as `learn.js` gives it for a small page with everything on it.
    const ANSWER: &str = include_str!("learned.json");

    fn learned() -> Learned {
        Learned::new("f1", "Home", Measured::read(ANSWER).unwrap())
    }

    #[test]
    fn colours_are_told_apart_and_named() {
        let named: Vec<(String, String)> = (learned().measured.swatches().into_iter())
            .map(|s| (s.name, s.hex))
            .collect();
        let want = [
            ("Page", "#F3EEE3"),
            ("Text", "#1A1916"),
            ("Quiet text", "#6B665B"),
            ("Red", "#D2432A"),
        ];
        for (name, hex) in want {
            assert!(named.contains(&(name.into(), hex.into())), "{named:?}");
        }
        for (hex, name) in [
            ("#1A73E8", "Blue"),
            ("#27AE60", "Green"),
            ("#8E44AD", "Purple"),
            ("#FF7A3D", "Orange"),
        ] {
            assert_eq!(hue_name(rgb(hex).unwrap()), name);
        }
    }

    /// The words say what was measured, plainly.
    #[test]
    fn the_words_are_plain() {
        let words = learned().words;
        for line in [
            "Learned from Home.",
            "Page: #F3EEE3",
            "Buttons: 56 high, 30 at each side",
            "Shadows: on pictures",
        ] {
            assert!(words.lines().any(|l| l == line), "{line}\n{words}");
        }
        assert!(words.contains("Newsreader: 178, "), "{words}");
    }

    /// A colour changed in the words is changed wherever it was used, and only that one.
    #[test]
    fn the_persons_words_hold() {
        let mut style = learned();
        assert!(!style.changed());
        style.words = style
            .words
            .replace("Text: #1A1916", "text:  #102a43 for all of it");
        assert!(style.changed());
        let told = style.told();
        assert!(told.kinds.iter().any(|t| t.ink == "#102A43"));
        let values = told.values();
        assert!(!values.contains("#1A1916"), "{values}");
        assert!(values.contains("#D2432A"));
        // Its keys come in the order serde_json was built to keep.
        let sheet = style.sheet();
        assert!(
            [
                "\"hex\":\"#102A43\",\"name\":\"Text\"",
                "\"name\":\"Text\",\"hex\":\"#102A43\""
            ]
            .iter()
            .any(|said| sheet.contains(said))
        );
        // Words that say nothing of colour take nothing away.
        style.words = "Be calm.".into();
        assert_eq!(style.told(), style.measured);
    }

    /// The sample is made of what stands together on the page, in the colours the words give.
    #[test]
    fn the_sample_is_parts_of_the_page() {
        let mut style = learned();
        let m = &style.measured;
        let title: Vec<&str> = m.title.iter().map(|t| &*t.words).collect();
        assert_eq!(title, ["Hiroshige", "One Hundred Famous Views of Edo"]);
        let row: Vec<&str> = m.groups[0].said.iter().map(|t| &*t.words).collect();
        assert_eq!(
            row[1..],
            ["Edo by season, a guided walk", "Meet in Room 3, 40 minutes"]
        );
        assert_eq!(m.field, None, "the page has none");
        style.words = style.words.replace("Text: #1A1916", "Text: #102A43");
        let told = style.told();
        assert_eq!(told.title[0].look.ink, "#102A43");
        assert_eq!(told.groups[0].said[0].look.ink, "#102A43");
        // What isn't one is left out, and never stands in for another.
        let odd = serde_json::json!({
            "width": 1440, "height": 900, "ground": [{"is": "#FFFFFF", "n": 1}],
            "title": [{"words": " ", "size": 40}, {"words": "Home", "size": 40, "ink": "red"}],
            "groups": [{"w": 1e9, "said": [{"words": "a", "size": 12}]}, {"said": []}],
            "rows": [[], [{"tag": "button", "tall": 30, "size": 14, "eg": []}]],
            "field": {"tag": "field", "tall": 30, "size": 14, "eg": ["All"], "label": {"words": ""}},
        });
        let m = Measured::read(&odd.to_string()).unwrap();
        assert!(m.title.is_empty() && m.groups.is_empty() && m.rows.is_empty());
        assert_eq!(m.field.unwrap().label, None);
    }

    #[test]
    fn a_style_comes_back_as_it_was_kept() {
        let tmp = crate::designs::tests::Tmp::new();
        assert_eq!(Learned::kept(tmp.path()), None);
        let mut style = learned();
        style.words += "No icons.\n";
        style.keep(tmp.path()).unwrap();
        assert_eq!(Learned::kept(tmp.path()), Some(style));
    }

    /// What a page answers is its own word for it: nothing in it reaches further than a string.
    #[test]
    fn a_page_that_answers_badly_gives_no_style_or_a_sound_one() {
        for bad in ["", "null", "{}", "[1]", r##"{"width":1440,"height":1}"##] {
            assert_eq!(Measured::read(bad), None, "{bad}");
        }
        let long = "x".repeat(5000);
        let odd = serde_json::json!({
            "width": 1440, "height": 900,
            "ground": [{"is": "#FFFFFF", "n": 1}, {"is": "url(https://example.com)"}, {"is": "#12345é"}],
            "ink": [{"is": "#111111</script>"}],
            "type": [{"family": long, "size": 16, "ink": "#111111", "eg": ["</script><b>\n\nhi", long, "c", "d"]}],
            "controls": [{"tag": "button", "tall": -1}],
        });
        let m = Measured::read(&odd.to_string()).unwrap();
        assert_eq!((m.ground.len(), m.ink.len(), m.controls.len()), (1, 0, 0));
        assert_eq!(m.kinds[0].eg.len(), 3);
        assert!(m.kinds[0].eg.iter().all(|e| e.chars().count() <= 180));
        let style = Learned::new("f1", "A\nB", m);
        let sheet = style.sheet();
        assert_eq!(sheet.matches("</script>").count(), 1);
        assert!(!sheet.contains("/*SHOWS*/"));
        assert!(!style.measured.values().contains("\n\nhi"));
    }
}
