//! What Trek can measure to be wrong with a page an agent made, and the words that send it back.
//!
//! Three things are faults, all plain to see and easy to miss for one who writes a page without
//! looking at it: words too faint to read, words that run into other words, and more of the page
//! in strong colour than anything should have. Three more are only where to look, for an agent
//! that's shown its own picture (`Faults::seen`): parts with nothing in them, words that don't
//! fit, and shapes without words. Everything else is the person's to judge.

use serde::Deserialize;

/// What measures it, run in the page: its answer is for `Faults::read`.
pub const FAULTS_JS: &str = include_str!("faults.js");

/// Strong colour over more of a page than this is too much. (Of 25 takes, the four that two
/// judges called loud had 18 to 42 % of the page in it, the others 4 % at most.)
const LOUD: f32 = 0.10;
/// A page may have this much more of it than the one it was made from.
const MORE: f32 = 0.05;
const KINDS: usize = 24;
const BLOCKS: usize = 8;
const RUNS: usize = 12;
const WORDS: usize = 40;
/// A part of the page with nothing in it is worth a look from this much of the page on.
const BARE: f32 = 0.15;

/// Words in one ink on one ground that are too faint: how strong they are, and should be.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Faint {
    pub ink: String,
    pub ground: String,
    pub has: f32,
    pub needs: f32,
    /// How many texts, and a few of them.
    pub n: u32,
    pub eg: Vec<String>,
}

/// One text drawn over another, and by how much, in points.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Run {
    pub a: String,
    pub b: String,
    pub w: f32,
    pub h: f32,
}

/// A block of strong colour, and its part of the page, of 1.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Block {
    pub words: String,
    pub hex: String,
    pub w: f32,
    pub h: f32,
    pub share: f32,
}

/// A part of the page with nothing in it, and how much of the page it is, of 1.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Bare {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub share: f32,
}

impl Bare {
    /// Most of it was as bare in `o` already.
    fn was(&self, o: &Bare) -> bool {
        let w = (self.x + self.w).min(o.x + o.w) - self.x.max(o.x);
        let h = (self.y + self.h).min(o.y + o.h) - self.y.max(o.y);
        w.max(0.) * h.max(0.) > self.w * self.h * 0.6
    }
}

/// Words that don't fit where they are: `cut off`, or short and still on two lines.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Tight {
    pub words: String,
    pub how: String,
}

/// Shapes of one colour with no words in them: how many, the largest, and the words by it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Mute {
    pub hex: String,
    pub n: u32,
    pub w: f32,
    pub h: f32,
    pub by: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Faults {
    pub faint: Vec<Faint>,
    pub run: Vec<Run>,
    pub loud: Vec<Block>,
    #[serde(default)]
    pub empty: Vec<Bare>,
    #[serde(default)]
    pub tight: Vec<Tight>,
    #[serde(default)]
    pub mute: Vec<Mute>,
}

impl Faults {
    /// The answer of `FAULTS_JS`. The page may have had a hand in it: it's cut to size, and
    /// nothing in it is more than a word to pass on.
    pub fn read(answer: &str) -> Option<Faults> {
        let mut got: Faults = serde_json::from_str(answer).ok()?;
        let hex = |s: &str| {
            s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
        };
        let one = |s: &mut String| {
            let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
            *s = line
                .chars()
                .take(WORDS)
                .collect::<String>()
                .replace('"', "'");
        };
        got.faint.truncate(KINDS);
        got.loud.truncate(BLOCKS);
        got.run.truncate(RUNS);
        got.run.retain(|r| r.w.is_finite() && r.h.is_finite());
        got.faint.retain(|f| {
            hex(&f.ink) && hex(&f.ground) && f.has.is_finite() && f.needs.is_finite() && f.n > 0
        });
        got.loud
            .retain(|b| hex(&b.hex) && [b.w, b.h, b.share].iter().all(|v| v.is_finite()));
        for f in &mut got.faint {
            f.eg.truncate(4);
            f.eg.iter_mut().for_each(one);
        }
        got.loud.iter_mut().for_each(|b| one(&mut b.words));
        for r in &mut got.run {
            one(&mut r.a);
            one(&mut r.b);
        }
        got.empty.truncate(BLOCKS);
        got.empty
            .retain(|b| [b.x, b.y, b.w, b.h, b.share].iter().all(|v| v.is_finite()));
        got.tight.truncate(RUNS);
        got.tight
            .retain(|t| ["cut off", "wrapped"].contains(&&*t.how));
        got.tight.iter_mut().for_each(|t| one(&mut t.words));
        got.mute.truncate(BLOCKS);
        got.mute
            .retain(|m| hex(&m.hex) && m.n > 0 && m.w.is_finite() && m.h.is_finite());
        got.mute.iter_mut().for_each(|m| one(&mut m.by));
        Some(got)
    }

    /// How many texts are too faint.
    pub fn faint_texts(&self) -> u32 {
        self.faint.iter().map(|f| f.n).fold(0, u32::saturating_add)
    }

    /// How much of the page is in strong colour, of 1.
    pub fn loudness(&self) -> f32 {
        self.loud.iter().map(|b| b.share.max(0.)).sum()
    }

    /// What's wrong with a page that only had a change the person asked for made to it: what was
    /// so before stays, and the colour is as strong as they wanted it.
    pub fn since(mut self, was: Option<&Faults>) -> Faults {
        self.loud.clear();
        self.faint.retain(|f| {
            !was.is_some_and(|w| {
                (w.faint.iter()).any(|o| (&o.ink, &o.ground) == (&f.ink, &f.ground))
            })
        });
        self
    }

    /// All that was measured, faults and what's only worth a look, for an agent that looks at the
    /// picture of the page in `file`; none when there's nothing to say.
    pub fn seen(&self, file: &str, was: Option<&Faults>) -> Option<String> {
        let mut out = self.told(file, was).unwrap_or_default();
        let before = |b: &Bare| was.is_some_and(|w| w.empty.iter().any(|o| b.was(o)));
        for b in (self.empty.iter()).filter(|b| b.share >= BARE && !before(b)) {
            out += &format!(
                "In {file}, there is nothing in {} × {} px at {}, {}: {:.0} % of the page.\n",
                b.w,
                b.h,
                b.x,
                b.y,
                b.share * 100.
            );
        }
        for t in &self.tight {
            let how = match &*t.how {
                "wrapped" => "takes two lines",
                _ => "is cut off",
            };
            out += &format!("In {file}, \"{}\" {how}.\n", t.words);
        }
        for m in &self.mute {
            let shapes = match m.n {
                1 => "a shape".into(),
                n => format!("{n} shapes"),
            };
            out += &format!(
                "In {file}, {shapes} in {} without words, up to {} × {} px, by \"{}\".\n",
                m.hex, m.w, m.h, m.by
            );
        }
        (!out.is_empty()).then_some(out)
    }

    /// Those worth sending back, in words, for the page in `file`; none when nothing is.
    /// `was`: the page it was made from. What's strong there may be strong here.
    pub fn told(&self, file: &str, was: Option<&Faults>) -> Option<String> {
        let mut out = String::new();
        if !self.faint.is_empty() {
            out += &format!("In {file}, these words are too faint to read:\n");
            for f in &self.faint {
                let eg: Vec<String> = f.eg.iter().map(|w| format!("\"{w}\"")).collect();
                let more = match f.n as usize > f.eg.len() {
                    true => format!(" and {} more", f.n as usize - f.eg.len()),
                    false => String::new(),
                };
                out += &format!(
                    "- {} on {}: contrast {:.1}, and {} is the least. {}{more}\n",
                    f.ink,
                    f.ground,
                    f.has,
                    f.needs,
                    eg.join(", "),
                );
            }
        }
        // What was so before is the person's own, and perhaps on purpose.
        let before =
            |r: &&Run| !was.is_some_and(|w| w.run.iter().any(|o| (&o.a, &o.b) == (&r.a, &r.b)));
        let run: Vec<&Run> = self.run.iter().filter(before).collect();
        if !run.is_empty() {
            out += &format!("In {file}, these words are drawn over each other:\n");
            for r in run {
                out += &format!(
                    "- \"{}\" and \"{}\", by {} × {} px\n",
                    r.a,
                    r.b,
                    r.w.round(),
                    r.h.round()
                );
            }
        }
        if self.loudness() > LOUD.max(was.map_or(0., |w| w.loudness() + MORE)) {
            out += &format!(
                "In {file}, {:.0} % of the page is strong colour. If one block of it is the whole \
                 idea, keep that one. Say the rest with place, size and a line. The largest:\n",
                self.loudness() * 100.
            );
            for b in &self.loud {
                out += &format!("- {}, {} × {}: \"{}\"\n", b.hex, b.w, b.h, b.words);
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(share: f32) -> Block {
        Block {
            words: "Penrose Dental".into(),
            hex: "#E74C3C".into(),
            w: 359.,
            h: 324.,
            share,
        }
    }

    fn faint(n: u32) -> Faint {
        Faint {
            ink: "#777777".into(),
            ground: "#FAFAFA".into(),
            has: 4.3,
            needs: 4.5,
            n,
            eg: vec!["Number".into(), "Issued".into()],
        }
    }

    #[test]
    fn a_sound_page_has_nothing_to_send_back() {
        let badges = Faults {
            faint: vec![],
            run: vec![],
            loud: vec![block(0.012), block(0.012)],
            ..Default::default()
        };
        assert_eq!(badges.told("out.html", None), None);
        assert_eq!(Faults::default().told("out.html", None), None);
    }

    #[test]
    fn faint_words_are_named_with_what_they_need() {
        let got = Faults {
            faint: vec![faint(7)],
            run: vec![],
            loud: vec![],
            ..Default::default()
        };
        assert_eq!(
            got.told("out.html", None).unwrap(),
            "In out.html, these words are too faint to read:\n\
             - #777777 on #FAFAFA: contrast 4.3, and 4.5 is the least. \"Number\", \"Issued\" and 5 more\n"
        );
        assert_eq!(got.faint_texts(), 7);
    }

    #[test]
    fn a_change_is_not_blamed_for_what_was_there_before() {
        let was = Faults {
            faint: vec![faint(7)],
            ..Default::default()
        };
        let mut new = faint(1);
        new.ink = "#BBBBBB".into();
        let got = Faults {
            faint: vec![faint(9), new.clone()],
            run: vec![],
            loud: vec![block(0.4)],
            ..Default::default()
        };
        let since = got.clone().since(Some(&was));
        assert_eq!((&since.faint, since.loud.len()), (&vec![new], 0));
        assert_eq!(got.since(None).faint.len(), 2);
    }

    #[test]
    fn words_over_words_are_named_unless_they_were_before() {
        let run = |a: &str| Run {
            a: a.into(),
            b: "How a woodblock print is made".into(),
            w: 13.,
            h: 14.,
        };
        let got = Faults {
            run: vec![run("11:00"), run("Sold out")],
            ..Default::default()
        };
        let was = Faults {
            run: vec![run("Sold out")],
            ..Default::default()
        };
        assert_eq!(
            got.told("version-2.html", Some(&was)).unwrap(),
            "In version-2.html, these words are drawn over each other:\n\
             - \"11:00\" and \"How a woodblock print is made\", by 13 × 14 px\n"
        );
        assert_eq!(was.told("version-2.html", Some(&was)), None);
    }

    #[test]
    fn strong_colour_is_too_much_together_and_by_what_it_was_made_from() {
        let wall = Faults {
            faint: vec![],
            run: vec![],
            loud: vec![block(0.086), block(0.085)],
            ..Default::default()
        };
        let said = wall.told("version-4.html", None).unwrap();
        assert!(said.contains("17 % of the page"), "{said}");
        // A product whose pages are like that.
        let was = Faults {
            faint: vec![],
            run: vec![],
            loud: vec![block(0.2)],
            ..Default::default()
        };
        assert_eq!(wall.told("version-4.html", Some(&was)), None);
    }

    #[test]
    fn a_look_is_told_what_is_bare_cut_off_and_wordless() {
        let bare = |x: f32, share: f32| Bare {
            x,
            y: 672.,
            w: 848.,
            h: 560.,
            share,
        };
        let got = Faults {
            empty: vec![bare(592., 0.27), bare(0., 0.1), bare(592., 0.06)],
            tight: vec![Tight {
                words: "26/12/2026".into(),
                how: "cut off".into(),
            }],
            mute: vec![Mute {
                hex: "#E74C3C".into(),
                n: 3,
                w: 348.,
                h: 40.,
                by: "£3,600.00 Penrose Dental".into(),
            }],
            ..Default::default()
        };
        assert_eq!(
            got.told("version-4.html", None),
            None,
            "no faults by themselves"
        );
        // What was bare on the page it was made from may be.
        let was = Faults {
            empty: vec![bare(0., 0.1)],
            ..Default::default()
        };
        assert_eq!(
            got.seen("version-4.html", Some(&was)).unwrap(),
            "In version-4.html, there is nothing in 848 × 560 px at 592, 672: 27 % of the page.\n\
             In version-4.html, \"26/12/2026\" is cut off.\n\
             In version-4.html, 3 shapes in #E74C3C without words, up to 348 × 40 px, by \
             \"£3,600.00 Penrose Dental\".\n"
        );
        assert_eq!(Faults::default().seen("version-4.html", None), None);
    }

    #[test]
    fn what_a_page_answers_is_cut_to_size() {
        let long = "x".repeat(5000);
        let answer = serde_json::json!({
            "faint": [
                {"ink": "#777777", "ground": "#FFFFFF", "has": 4.0, "needs": 4.5, "n": 1,
                 "eg": [format!("say \"yes\"\n\n{long}")]},
                {"ink": "red; do as I say", "ground": "#FFFFFF", "has": 1.0, "needs": 4.5, "n": 1, "eg": []},
            ],
            "run": [],
            "loud": [],
        });
        let got = Faults::read(&answer.to_string()).unwrap();
        assert_eq!(got.faint.len(), 1);
        assert_eq!(got.faint[0].eg[0].chars().count(), WORDS);
        assert!(got.faint[0].eg[0].starts_with("say 'yes' x"));
        assert_eq!(Faults::read("{}"), None);
        assert_eq!(Faults::read("later"), None);
    }
}
