//! The characters' pictures: which there are, read when first needed, and cut to the size they're
//! drawn at. A portrait's slow moves (its breath, a lean) are cut into the picture rather than
//! stretched on screen, where a 46 pt portrait would jump a whole pixel at a time.
use super::Avatar;
use gpui_kit::*;
use image::RgbaImage;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use trek_i18n::Said;

/// The pictures' side, as `script/bots/pack.py` makes them.
const SIDE: u32 = 256;
/// Where the feet stand, as a share of the side.
pub(super) const FEET: f32 = 504. / 512.;
/// Room around a cut picture for a raised paw to lean into, as a share of the side.
pub(super) const MARGIN: f32 = 0.08;
/// One step of breath (how much taller) and of lean (how far the top of the head goes sideways).
pub(super) const BREATH: f32 = 0.003;
pub(super) const LEAN: f32 = 0.013;

pub(super) struct Who {
    /// The message of its name ([`Who::name`]).
    name: &'static str,
    /// Its name in the pictures' files; its rig and temper go by it too.
    pub key: &'static str,
    /// The message of what it wears when dressed ([`Who::wears`]).
    wears: &'static str,
    /// Its colour, for the tint behind its name.
    pub tint: u32,
}

const fn who(name: &'static str, key: &'static str, wears: &'static str, tint: u32) -> Who {
    Who {
        name,
        key,
        wears,
        tint,
    }
}

impl Who {
    pub fn name(&self) -> Said {
        Said::message(self.name, [])
    }

    /// What it wears when dressed.
    pub fn wears(&self) -> Said {
        Said::message(self.wears, [])
    }
}

/// In the order of `Avatar::look`'s numbers.
pub(super) const CAST: [Who; 8] = [
    who("bot-pal-kitten", "kitten", "bot-wears-scarf", 0x9b86d9),
    who("bot-pal-bunny", "bunny", "bot-wears-bow", 0x6fb9a0),
    who(
        "bot-pal-axolotl",
        "axolotl",
        "bot-wears-headphones",
        0xe88a9c,
    ),
    who("bot-pal-yeti", "yeti", "bot-wears-scarf", 0x6fa9d8),
    who("bot-pal-frog", "frog", "bot-wears-glasses", 0x7fae45),
    who("bot-pal-bear", "bear", "bot-wears-glasses", 0xe0b040),
    who("bot-pal-dragon", "dragon", "bot-wears-bow-tie", 0x2f9c93),
    who("bot-pal-fox", "fox", "bot-wears-beanie", 0xd99a66),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Pose {
    Open,
    Blink,
    Left,
    Right,
    Happy,
    Asleep,
    Busy,
    NeedsYou,
    Thinking,
    Sad,
    Patted,
    Delivering,
}

impl Pose {
    #[cfg(test)]
    const ALL: [Pose; 12] = [
        Pose::Open,
        Pose::Blink,
        Pose::Left,
        Pose::Right,
        Pose::Happy,
        Pose::Asleep,
        Pose::Busy,
        Pose::NeedsYou,
        Pose::Thinking,
        Pose::Sad,
        Pose::Patted,
        Pose::Delivering,
    ];

    fn key(self) -> &'static str {
        match self {
            Pose::Open => "open",
            Pose::Blink => "blink",
            Pose::Left => "left",
            Pose::Right => "right",
            Pose::Happy => "happy",
            Pose::Asleep => "asleep",
            Pose::Busy => "busy",
            Pose::NeedsYou => "needs-you",
            Pose::Thinking => "thinking",
            Pose::Sad => "sad",
            Pose::Patted => "patted",
            Pose::Delivering => "delivering",
        }
    }

    /// `Open` with other eyes: nothing else of the picture changes.
    pub(super) fn eyes_only(self) -> bool {
        matches!(self, Pose::Blink | Pose::Left | Pose::Right)
    }
}

/// One of Trek's characters, dressed or plain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Character {
    /// Its place in `CAST`.
    index: u8,
    dressed: bool,
}

impl Character {
    /// The one a saved number means (`Avatar::Pal`).
    pub(crate) fn of(n: u8) -> Self {
        let (n, dressed) = Avatar::look(n);
        Self {
            index: n - 1,
            dressed,
        }
    }

    pub(super) fn who(self) -> &'static Who {
        &CAST[self.index as usize]
    }

    /// Its own number, so characters side by side don't blink and breathe together.
    pub(super) fn seed(self) -> u32 {
        self.index as u32 * 2 + self.dressed as u32
    }

    fn file(self, pose: Pose) -> String {
        let outfit = if self.dressed { "dressed" } else { "plain" };
        format!("bots/{}-{outfit}-{}.webp", self.who().key, pose.key())
    }

    fn bytes(self, pose: Pose) -> Option<std::borrow::Cow<'static, [u8]>> {
        crate::assets::Assets.load(&self.file(pose)).ok().flatten()
    }

    /// What a phone keeps its picture by: it changes whenever the picture does.
    pub(crate) fn key(self) -> String {
        static KEYS: [OnceLock<String>; 16] = [const { OnceLock::new() }; 16];
        KEYS[self.seed() as usize]
            .get_or_init(|| {
                // FNV-1a.
                let sum = self
                    .bytes(Pose::Open)
                    .unwrap_or_default()
                    .iter()
                    .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                        (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)
                    });
                format!("{}#{sum:016x}", self.file(Pose::Open))
            })
            .clone()
    }

    /// Its eyes as `script/bots/eyes.py` bakes them from its open picture, for a puppet to
    /// move (`trek_puppet::Eyes::from_bytes`). None: it has none.
    pub(super) fn eyes(self) -> Option<Vec<u8>> {
        let outfit = if self.dressed { "dressed" } else { "plain" };
        let file = format!("bots/{}-{outfit}.eyes", self.who().key);
        unpacked(&crate::assets::Assets.load(&file).ok().flatten()?)
    }

    /// The picture itself. The three that only move the eyes are a patch laid over `Open`.
    pub(super) fn picture(self, pose: Pose) -> Option<RgbaImage> {
        let read = |pose| {
            let image = image::load_from_memory(&self.bytes(pose)?).ok()?.to_rgba8();
            (image.dimensions() == (SIDE, SIDE)).then_some(image)
        };
        if !pose.eyes_only() {
            return read(pose);
        }
        let mut base = read(Pose::Open)?;
        image::imageops::overlay(&mut base, &read(pose)?, 0, 0);
        Some(base)
    }

    /// Its picture for a phone.
    pub(crate) fn png(self) -> Option<Vec<u8>> {
        const PHONE: u32 = 192;
        let image = image::imageops::resize(
            &self.picture(Pose::Open)?,
            PHONE,
            PHONE,
            image::imageops::FilterType::CatmullRom,
        );
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
        Some(bytes.into_inner())
    }
}

/// Baked eyes laid out plain, from the file, which keeps each eye's pictures packed as one
/// lossless WebP: four of them one under the other (the iris and how much of it, the white and
/// how much ball, the shut eye and how much eye at all, what is inside the ball). None: it
/// isn't such a file, or what came out isn't what was baked.
fn unpacked(file: &[u8]) -> Option<Vec<u8>> {
    let mut at = 0usize;
    let mut take = |n: usize| {
        let part = file.get(at..at.checked_add(n)?)?;
        at += n;
        Some(part)
    };
    let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    if take(4)? != b"TPE2" {
        return None;
    }
    let count = take(4)?;
    let mut out = b"TPE1".to_vec();
    out.extend_from_slice(count);
    for _ in 0..word(count).min(4) {
        let head = take(16)?;
        let (w, h) = (word(&head[8..]) as usize, word(&head[12..]) as usize);
        if !(1..=SIDE as usize).contains(&w) || !(1..=SIDE as usize).contains(&h) {
            return None;
        }
        out.extend_from_slice(head);
        // Its numbers and its three curves.
        out.extend_from_slice(take(40 + 12 * w)?);
        let sums = take(8)?;
        let (sum, len) = (word(sums), word(&sums[4..]) as usize);
        let packed = image::load_from_memory_with_format(take(len)?, image::ImageFormat::WebP)
            .ok()?
            .to_rgba8();
        if packed.dimensions() != (w as u32, 4 * h as u32) {
            return None;
        }
        let (px, from) = (packed.as_raw(), out.len());
        for i in 0..w * h {
            let of = |picture: usize| &px[(picture * w * h + i) * 4..][..4];
            let (shut, inside) = (of(2), of(3));
            out.extend_from_slice(of(0));
            out.extend_from_slice(of(1));
            out.extend_from_slice(&[shut[3], inside[0], shut[0], shut[1], shut[2]]);
        }
        let got = (out[from..].iter()).fold(0u32, |sum, b| sum.wrapping_add(*b as u32));
        if got != sum {
            return None;
        }
    }
    Some(out)
}

/// A picture cut for one size, breath and lean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Cut {
    pub character: Character,
    pub pose: Pose,
    /// The portrait's side in the screen's own pixels.
    pub side: u32,
    /// In steps of `BREATH` and `LEAN`.
    pub breath: i8,
    pub lean: i8,
}

impl Cut {
    /// Standing still: what a portrait that never moves keeps showing.
    fn at_rest(&self) -> bool {
        self.breath == 0 && self.lean == 0 && !self.pose.eyes_only()
    }
}

struct Kept {
    image: Arc<RenderImage>,
    bytes: usize,
    used: Instant,
}

#[derive(Default)]
struct Store {
    /// The last few pictures read, whole.
    pictures: Vec<((Character, Pose), Arc<RgbaImage>)>,
    cuts: HashMap<Cut, Kept>,
    bytes: usize,
}

/// Whole pictures kept, 256 KB each: a portrait at work, breathing, cuts the same one again.
const PICTURES: usize = 16;
/// Past this many bytes, cuts unused for `STALE` go. One at rest stays: a view that isn't drawn
/// again still shows it.
const ROOM: usize = 24 << 20;
const STALE: Duration = Duration::from_secs(60);

thread_local! {
    // The app draws on one thread; every row shows the same pictures.
    static STORE: RefCell<Store> = RefCell::default();
}

/// The texture for `cut`, made the first time it's needed. None: there's no such picture.
pub(super) fn texture(cut: Cut, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    let now = Instant::now();
    let (image, gone) = STORE.with_borrow_mut(|store| {
        if let Some(kept) = store.cuts.get_mut(&cut) {
            kept.used = now;
            return Some((kept.image.clone(), vec![]));
        }
        let key = (cut.character, cut.pose);
        let source = match store.pictures.iter().position(|(k, _)| *k == key) {
            Some(i) => {
                let found = store.pictures.remove(i);
                store.pictures.push(found);
                store.pictures.last()?.1.clone()
            }
            None => {
                let picture = Arc::new(cut.character.picture(cut.pose)?);
                if store.pictures.len() >= PICTURES {
                    store.pictures.remove(0);
                }
                store.pictures.push((key, picture.clone()));
                picture
            }
        };
        let image = cut_out(&source, cut.side, cut.breath, cut.lean);
        let bytes = image.as_raw().len();
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(image)]));
        let mut gone = vec![];
        if store.bytes + bytes > ROOM {
            store.cuts.retain(|cut, kept| {
                let keep = cut.at_rest() || now - kept.used < STALE;
                if !keep {
                    store.bytes -= kept.bytes;
                    gone.push(kept.image.clone());
                }
                keep
            });
        }
        store.bytes += bytes;
        store.cuts.insert(
            cut,
            Kept {
                image: image.clone(),
                bytes,
                used: now,
            },
        );
        Some((image, gone))
    })?;
    for old in gone {
        cx.drop_image(old, Some(window));
    }
    Some(image)
}

/// `source` at `side` pixels with `MARGIN` around it, taller by `breath` and leaning by `lean`,
/// its feet where they were, in the blue-first order GPUI draws.
fn cut_out(source: &RgbaImage, side: u32, breath: i8, lean: i8) -> RgbaImage {
    let margin = (side as f32 * MARGIN).round();
    let full = side as usize + 2 * margin as usize;
    let tall = 1. + breath as f32 * BREATH;
    // A soft thing keeps its size: narrower as it gets taller.
    let wide = 1. / tall.sqrt();
    let n = SIDE as usize;
    let px = SIDE as f32 / side as f32;
    let src: Vec<[f32; 4]> = source
        .pixels()
        .map(|p| {
            let a = p[3] as f32 / 255.;
            [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, a]
        })
        .collect();
    // Down the columns first, then along each row, which is where the lean goes.
    let rows: Vec<(f32, Vec<(usize, f32)>)> = (0..full)
        .map(|y| {
            let at = (y as f32 + 0.5 - margin) / side as f32;
            let from = FEET + (at - FEET) / tall;
            (FEET - at, taps(from * SIDE as f32, px / tall))
        })
        .collect();
    let mut out = RgbaImage::new(full as u32, full as u32);
    let mut row = vec![[0f32; 4]; n];
    for (y, (above, down)) in rows.iter().enumerate() {
        if down.is_empty() {
            continue;
        }
        row.fill([0.; 4]);
        for &(sy, w) in down {
            for (to, from) in row.iter_mut().zip(&src[sy * n..(sy + 1) * n]) {
                for (t, f) in to.iter_mut().zip(from) {
                    *t += f * w;
                }
            }
        }
        let shift = lean as f32 * LEAN * above;
        for x in 0..full {
            let at = (x as f32 + 0.5 - margin) / side as f32 - shift;
            let from = 0.5 + (at - 0.5) / wide;
            let mut sum = [0f32; 4];
            for (sx, w) in taps(from * SIDE as f32, px / wide) {
                for (s, f) in sum.iter_mut().zip(&row[sx]) {
                    *s += f * w;
                }
            }
            let a = sum[3].clamp(0., 1.);
            if a > 1. / 512. {
                let c = |v: f32| (v / a).clamp(0., 255.).round() as u8;
                out.put_pixel(
                    x as u32,
                    y as u32,
                    image::Rgba([c(sum[2]), c(sum[1]), c(sum[0]), (a * 255.).round() as u8]),
                );
            }
        }
    }
    out
}

/// The source pixels around `at` and how much of each, for a pixel `width` source pixels wide
/// (Catmull-Rom). Nothing outside the picture.
fn taps(at: f32, width: f32) -> Vec<(usize, f32)> {
    let width = width.max(1.);
    let (first, last) = (
        (at - 2. * width).floor() as i32,
        (at + 2. * width).ceil() as i32,
    );
    let mut sum = 0.;
    let mut out = Vec::with_capacity((last - first) as usize);
    for i in first..last {
        let d = ((i as f32 + 0.5 - at) / width).abs();
        let w = if d < 1. {
            (1.5 * d - 2.5) * d * d + 1.
        } else if d < 2. {
            ((-0.5 * d + 2.5) * d - 4.) * d + 2.
        } else {
            continue;
        };
        sum += w;
        if (0..SIDE as i32).contains(&i) {
            out.push((i as usize, w));
        }
    }
    for (_, w) in &mut out {
        *w /= sum;
    }
    out
}

#[cfg(test)]
mod tests {
    // By name: `gpui_kit::*` has a `test` of its own.
    use super::{Character, Pose, cut_out};
    use gpui_kit::AssetSource as _;

    fn everyone() -> impl Iterator<Item = Character> {
        (1..=16).map(Character::of)
    }

    #[test]
    fn every_character_has_every_picture() {
        let mut missing = vec![];
        for c in everyone() {
            for pose in Pose::ALL {
                if c.picture(pose).is_none() {
                    missing.push(c.file(pose));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn eyes_that_are_not_what_was_baked_are_refused() {
        let file = crate::assets::Assets.load("bots/fox-dressed.eyes");
        let mut file = file.unwrap().unwrap().into_owned();
        assert!(super::unpacked(&file).is_some());
        assert!(super::unpacked(&file[..file.len() - 9]).is_none());
        assert!(super::unpacked(b"TPE1").is_none());
        // The sum of the first eye's pictures.
        let wide = u32::from_le_bytes(file[16..20].try_into().unwrap()) as usize;
        file[8 + 16 + 40 + 12 * wide] ^= 1;
        assert!(super::unpacked(&file).is_none());
    }

    #[test]
    fn the_pictures_stay_under_three_megabytes() {
        let all: usize = crate::assets::Assets
            .list("bots/")
            .unwrap()
            .iter()
            .map(|p| crate::assets::Assets.load(p).unwrap().unwrap().len())
            .sum();
        assert!(all < 3_000_000, "{all}");
    }

    #[test]
    fn a_phone_gets_each_look_by_a_key_of_its_own() {
        let mut keys: Vec<String> = everyone().map(Character::key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), 16);
        let image = image::load_from_memory(&Character::of(1).png().unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(image.dimensions(), (192, 192));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        assert_eq!(image.get_pixel(96, 120)[3], 255);
    }

    #[test]
    fn a_blink_changes_only_the_eyes() {
        for c in everyone() {
            let open = c.picture(Pose::Open).unwrap();
            for pose in [Pose::Blink, Pose::Left, Pose::Right] {
                let other = c.picture(pose).unwrap();
                let moved: Vec<u32> = open
                    .enumerate_pixels()
                    .filter(|(x, y, p)| other.get_pixel(*x, *y) != *p)
                    .map(|(_, y, _)| y)
                    .collect();
                assert!(!moved.is_empty(), "{}", c.file(pose));
                // The feet and the tips of the ears stay put.
                assert!(moved.iter().all(|y| *y < 200), "{}", c.file(pose));
            }
        }
    }

    #[test]
    fn a_swaying_paw_stays_inside_its_picture() {
        for c in everyone() {
            let source = c.picture(Pose::NeedsYou).unwrap();
            // The furthest a wave leans, either way.
            for lean in [-5, 5] {
                let cut = cut_out(&source, 96, 2, lean);
                let last = cut.width() - 1;
                let edge = (0..cut.height())
                    .flat_map(|y| [cut.get_pixel(0, y)[3], cut.get_pixel(last, y)[3]])
                    .max();
                assert_eq!(edge, Some(0), "{} leaning {lean}", c.file(Pose::NeedsYou));
            }
        }
    }

    #[test]
    fn breathing_and_leaning_keep_the_feet_where_they_were() {
        let source = Character::of(1).picture(Pose::Open).unwrap();
        // The lowest solid row, and the middle of the solid pixels in it and in the head.
        let measure = |breath, lean| {
            let cut = cut_out(&source, 92, breath, lean);
            let solid = |y: u32| -> Vec<u32> {
                (0..cut.width())
                    .filter(|x| cut.get_pixel(*x, y)[3] > 127)
                    .collect()
            };
            let rows: Vec<u32> = (0..cut.height())
                .filter(|y| !solid(*y).is_empty())
                .collect();
            let (top, bottom) = (rows[0], *rows.last().unwrap());
            let middle = |y: u32| {
                let s = solid(y);
                s.iter().sum::<u32>() as f32 / s.len() as f32
            };
            (top, bottom, middle(bottom - 2), middle(top + 20))
        };
        let (top, bottom, feet, head) = measure(0, 0);
        let (up, down) = (measure(6, 0), measure(-6, 0));
        assert!(up.0 < top && down.0 > top);
        assert!(up.1.abs_diff(bottom) <= 1 && down.1.abs_diff(bottom) <= 1);
        let leaning = measure(0, 4);
        assert!((leaning.2 - feet).abs() < 1., "{} {feet}", leaning.2);
        assert!(leaning.3 > head + 1.5, "{} {head}", leaning.3);
    }
}
