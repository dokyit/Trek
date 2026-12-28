//! The pictures of a board's frames, as copies made for the size they're drawn at.
//!
//! GPUI draws one picture at any size, but with no smaller versions of it to choose from: a
//! 2880-pixel page drawn 300 pixels wide shimmers, and holds 20 MB, twice with its texture. So
//! each frame has two copies here:
//!
//! - **small**: `designs::SMALL_PX` on its long side, read for every frame of the board when it
//!   opens and kept. 200 of them are about 30 MB.
//! - **sharp**: exactly as many pixels wide as the frame is on screen once the view has come to
//!   rest, so its words are as crisp as the page's own. Only for frames on screen and those one
//!   arrow away, cut into bands of `BAND` rows: a long page has only the bands near the view,
//!   and the graphics card is handed a band at a time, never 20 MB within one frame.
//!
//! While the view moves, whatever copy there is gets drawn at the size of the moment.

use gpui_kit::RenderImage;
use image::RgbaImage;
use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Rows of one band of a sharp copy: as many as the smallest texture GPUI makes has, so a band
/// wider than that fills its own and one let go of frees it.
pub const BAND: u32 = 1024;
/// What the sharp copies that aren't on screen may weigh together with those that are. What's
/// on screen, and one arrow away, stays whatever it weighs. Each weighs as much again as a texture.
pub const SHARP_BUDGET: usize = 32 << 20;
/// What the graphics card is handed within one frame, at most, past the first band: a band of a
/// 2880-pixel page is 12 MB, about two milliseconds' copying.
pub const UPLOAD_PER_FRAME: usize = 8 << 20;
/// How wide a sharp copy is at most: well inside the largest texture every graphics card takes.
pub const WIDEST: u32 = 8192;
/// Pictures read and scaled at once.
const JOBS: usize = 3;

/// A piece of a picture, and whether the graphics card has it yet.
pub struct Piece {
    pub image: Arc<RenderImage>,
    pub bytes: usize,
    pub sent: Cell<bool>,
}

impl Piece {
    fn new(pixels: RgbaImage) -> Piece {
        let bytes = pixels.len();
        Piece {
            image: crate::pictures::as_drawn(pixels),
            bytes,
            sent: Cell::new(false),
        }
    }
}

/// A copy `width`×`height` pixels large, as many of its bands as were wanted.
pub struct Sharp {
    pub width: u32,
    pub height: u32,
    pub bands: Vec<Option<Piece>>,
    /// When it was last on screen or wanted (`Pictures::turn`).
    used: u64,
}

impl Sharp {
    /// The rows band `n` has.
    pub fn rows(&self, n: usize) -> Range<u32> {
        let from = n as u32 * BAND;
        from..(from + BAND).min(self.height)
    }

    fn bytes(&self) -> usize {
        self.bands.iter().flatten().map(|b| b.bytes).sum()
    }

    fn has(&self, want: &Want) -> bool {
        self.width == want.width
            && (want.bands.clone()).all(|n| self.bands.get(n).is_none_or(Option::is_some))
    }
}

/// A sharp copy that's wanted: how wide, and which bands.
#[derive(Debug, Clone, PartialEq)]
pub struct Want {
    pub id: String,
    pub width: u32,
    pub bands: Range<usize>,
}

#[derive(Default)]
pub struct Held {
    pub small: Option<Piece>,
    pub sharp: Option<Sharp>,
    /// How wide a sharp one was last wanted.
    wide: u32,
    /// Its picture's own size in pixels, once known.
    pub pixels: Option<(u32, u32)>,
    /// Its file can't be read: said on the board, and not tried again until it's opened anew.
    pub broken: bool,
}

/// Reading a frame's small copy, or making a sharp one.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Small(String),
    Sharp(Want),
}

impl Job {
    pub fn id(&self) -> &str {
        match self {
            Job::Small(id) => id,
            Job::Sharp(want) => &want.id,
        }
    }
}

pub enum Made {
    Small(Piece, (u32, u32)),
    Sharp {
        height: u32,
        bands: Vec<(usize, Piece)>,
    },
}

#[derive(Default)]
pub struct Pictures {
    pub held: HashMap<String, Held>,
    /// Frames whose small copy is still to be read, the next one last.
    small: Vec<String>,
    /// Sharp copies wanted, the first first.
    sharp: Vec<Want>,
    running: Vec<Job>,
    turn: u64,
    /// Copies let go of, whose textures are to go too (`gone`).
    dropped: Vec<Arc<RenderImage>>,
    /// Sharp copies made so far (for measuring).
    pub made: usize,
}

impl Pictures {
    /// Read these frames' small copies, the first ones first. Ones held already are not read
    /// again, and those of frames no longer on the board are let go.
    pub fn show(&mut self, ids: &[String]) {
        let gone: Vec<String> = (self.held.keys())
            .filter(|id| !ids.contains(id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(held) = self.held.remove(&id) {
                self.dropped.extend(held.small.map(|p| p.image));
                self.drop_sharp(held.sharp);
            }
        }
        for id in ids {
            self.held.entry(id.clone()).or_default();
        }
        self.small = (ids.iter().rev())
            .filter(|id| {
                let held = &self.held[*id];
                held.small.is_none()
                    && !held.broken
                    && !self.running.contains(&Job::Small((*id).clone()))
            })
            .cloned()
            .collect();
    }

    /// The sharp copies wanted now, in this order: any wanted before and not started is off.
    pub fn want(&mut self, wants: Vec<Want>) {
        self.turn += 1;
        for want in &wants {
            if let Some(held) = self.held.get_mut(&want.id) {
                held.wide = want.width;
                if let Some(sharp) = &mut held.sharp {
                    sharp.used = self.turn;
                }
            }
        }
        self.sharp = wants;
        self.sharp.retain(|want| {
            let held = self.held.get(&want.id);
            held.is_some_and(|h| !h.broken && !h.sharp.as_ref().is_some_and(|s| s.has(want)))
                && !self.running.contains(&Job::Sharp(want.clone()))
        });
        self.trim();
    }

    /// The next thing to do off the main thread, if there's room for one more.
    pub fn next(&mut self) -> Option<Job> {
        if self.running.len() >= JOBS {
            return None;
        }
        let job = match self.small.pop() {
            Some(id) => Job::Small(id),
            None if self.sharp.is_empty() => return None,
            None => Job::Sharp(self.sharp.remove(0)),
        };
        self.running.push(job.clone());
        Some(job)
    }

    /// `job` ended. Whether anything to draw came of it.
    pub fn done(&mut self, job: &Job, made: anyhow::Result<Made>) -> bool {
        self.running.retain(|j| j != job);
        // Off the board since: nobody's to draw.
        let Some(held) = self.held.get_mut(job.id()) else {
            return false;
        };
        match (job, made) {
            (_, Err(why)) => {
                tracing::warn!("board picture {}: {why}", job.id());
                held.broken = true;
            }
            (Job::Small(_), Ok(Made::Small(piece, size))) => {
                held.pixels = Some(size);
                let old = held.small.replace(piece);
                self.dropped.extend(old.map(|p| p.image));
            }
            // For a size the view has left since, and there's another already.
            (Job::Sharp(want), Ok(Made::Sharp { .. }))
                if held.wide != want.width && held.sharp.is_some() => {}
            (Job::Sharp(want), Ok(Made::Sharp { height, bands })) => {
                self.made += 1;
                let same = (held.sharp.as_ref())
                    .is_some_and(|s| s.width == want.width && s.height == height);
                let old = if same { None } else { held.sharp.take() };
                let sharp = held.sharp.get_or_insert_with(|| Sharp {
                    width: want.width,
                    height,
                    bands: (0..height.div_ceil(BAND)).map(|_| None).collect(),
                    used: 0,
                });
                sharp.used = self.turn;
                for (n, piece) in bands {
                    if let Some(place) = sharp.bands.get_mut(n)
                        && place.is_none()
                    {
                        *place = Some(piece);
                    }
                }
                self.drop_sharp(old);
                self.trim();
            }
            _ => return false,
        }
        true
    }

    fn drop_sharp(&mut self, sharp: Option<Sharp>) {
        let bands = sharp.into_iter().flat_map(|s| s.bands).flatten();
        self.dropped.extend(bands.map(|b| b.image));
    }

    /// Let go of sharp copies nobody wanted this turn, the longest unwanted first, until the
    /// rest fits.
    fn trim(&mut self) {
        let mut total = self.weight().1;
        while total > SHARP_BUDGET {
            let oldest = (self.held.iter())
                .filter_map(|(id, h)| h.sharp.as_ref().map(|s| (s.used, id.clone())))
                .filter(|(used, _)| *used < self.turn)
                .min();
            let Some((_, id)) = oldest else { break };
            let sharp = self.held.get_mut(&id).and_then(|h| h.sharp.take());
            total -= sharp.as_ref().map_or(0, Sharp::bytes);
            self.drop_sharp(sharp);
        }
    }

    /// Everything goes: the board is no longer shown.
    pub fn clear(&mut self) {
        self.show(&[]);
        self.sharp.clear();
    }

    /// Copies let go of since last asked: their textures are the window's to drop.
    pub fn gone(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.dropped)
    }

    /// Whether anything is being read, or is still to be.
    pub fn busy(&self) -> bool {
        !(self.running.is_empty() && self.small.is_empty() && self.sharp.is_empty())
    }

    /// What the small and the sharp copies weigh.
    pub fn weight(&self) -> (usize, usize) {
        let held = || self.held.values();
        (
            held().flat_map(|h| &h.small).map(|p| p.bytes).sum(),
            held().flat_map(|h| &h.sharp).map(Sharp::bytes).sum(),
        )
    }
}

/// Do `job` for the board in `dir`: off the main thread.
pub fn work(dir: &Path, job: &Job) -> anyhow::Result<Made> {
    let base = trek_core::designs::base(dir, job.id());
    match job {
        Job::Small(id) => {
            let size = image::image_dimensions(&base)?;
            let small = trek_core::designs::small(dir, id);
            let pixels = match image::open(&small) {
                Ok(small) => small.into_rgba8(),
                Err(_) => remake_small(&base, small)?,
            };
            Ok(Made::Small(Piece::new(pixels), size))
        }
        Job::Sharp(want) => {
            let whole = image::open(&base)?.into_rgba8();
            let made = sharp_of(&whole, want);
            free(whole.into_raw());
            Ok(made)
        }
    }
}

/// Free the pixels of a whole picture, and mean it: macOS keeps what an app frees for the app's
/// next use, half a gigabyte of a board of pages, and counts it as the app's.
pub fn free(bytes: Vec<u8>) {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: only reads a setting.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as usize;
        let from = bytes.as_ptr() as usize;
        let (first, end) = (
            from.next_multiple_of(page),
            (from + bytes.capacity()) / page * page,
        );
        if end > first {
            // SAFETY: whole pages of the vector's own, which nobody reads again: what this drops
            // is what's in them, and they're written before they're read by whoever has them next.
            unsafe { libc::madvise(first as *mut _, end - first, libc::MADV_FREE_REUSABLE) };
        }
    }
    drop(bytes);
}

fn sharp_of(whole: &RgbaImage, want: &Want) -> Made {
    let (height, bands) = bands_of(whole, want.width, want.bands.clone());
    let bands = (bands.into_iter())
        .map(|(n, pixels)| (n, Piece::new(pixels)))
        .collect();
    Made::Sharp { height, bands }
}

/// The small copy went missing or is cut short: made again from the picture, and kept.
fn remake_small(base: &Path, to: PathBuf) -> anyhow::Result<RgbaImage> {
    let whole = image::open(base)?.into_rgba8();
    let small = small_of(&whole);
    free(whole.into_raw());
    if let Err(why) = small.save_with_format(&to, image::ImageFormat::Png) {
        tracing::warn!("board picture {}: {why}", to.display());
    }
    Ok(small)
}

/// The small copy of a picture.
pub fn small_of(whole: &RgbaImage) -> RgbaImage {
    let (w, h) = whole.dimensions();
    let k = (trek_core::designs::SMALL_PX as f32 / w.max(h) as f32).min(1.);
    let (w, h) = (
        ((w as f32 * k).round() as u32).max(1),
        ((h as f32 * k).round() as u32).max(1),
    );
    image::imageops::thumbnail(whole, w, h)
}

/// `whole` scaled to `width`, only these bands of it: how tall all of it is, and each band's
/// pixels.
fn bands_of(whole: &RgbaImage, width: u32, bands: Range<usize>) -> (u32, Vec<(usize, RgbaImage)>) {
    let (w, h) = whole.dimensions();
    let width = width.clamp(1, w);
    let height = height_at((w, h), width);
    let last = height.div_ceil(BAND) as usize;
    let bands = bands.start.min(last)..bands.end.min(last);
    let across = weights(w, width);
    let down = weights(h, height);
    let made = bands
        .map(|n| {
            let (from, to) = (n as u32 * BAND, ((n as u32 + 1) * BAND).min(height));
            let band = if (width, height) == (w, h) {
                image::imageops::crop_imm(whole, 0, from, w, to - from).to_image()
            } else {
                scaled(whole, width, &across, &down[from as usize..to as usize])
            };
            (n, band)
        })
        .collect();
    (height, made)
}

/// For each of `to` pixels along a side of `from`: the first one it's made of, and how much of
/// that one and those after it (Catmull-Rom, wide enough to take in every one of them).
fn weights(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let step = from as f32 / to as f32;
    let wide = step.max(1.);
    let curve = |x: f32| {
        let x = x.abs();
        if x < 1. {
            1.5 * x * x * x - 2.5 * x * x + 1.
        } else if x < 2. {
            -0.5 * x * x * x + 2.5 * x * x - 4. * x + 2.
        } else {
            0.
        }
    };
    (0..to)
        .map(|n| {
            let mid = (n as f32 + 0.5) * step;
            let first = (mid - 2. * wide).floor().max(0.) as u32;
            let last = ((mid + 2. * wide).ceil() as u32).min(from);
            let mut parts: Vec<f32> = (first..last)
                .map(|at| curve((at as f32 + 0.5 - mid) / wide))
                .collect();
            let all: f32 = parts.iter().sum();
            parts.iter_mut().for_each(|p| *p /= all);
            (first as usize, parts)
        })
        .collect()
}

/// The rows `down` says of `whole`, `width` wide. A row at a time: scaling a page as a whole
/// takes a buffer of 50 MB, which macOS keeps for Trek long after.
fn scaled(
    whole: &RgbaImage,
    width: u32,
    across: &[(usize, Vec<f32>)],
    down: &[(usize, Vec<f32>)],
) -> RgbaImage {
    let stride = whole.width() as usize * 4;
    let pixels = whole.as_raw();
    let mut row = vec![0f32; stride];
    let mut out = Vec::with_capacity(width as usize * down.len() * 4);
    for (first, parts) in down {
        row.fill(0.);
        for (n, part) in parts.iter().enumerate() {
            let at = (first + n) * stride;
            for (sum, v) in row.iter_mut().zip(&pixels[at..at + stride]) {
                *sum += *v as f32 * part;
            }
        }
        for (first, parts) in across {
            let mut sum = [0f32; 4];
            for (px, part) in row[first * 4..].chunks_exact(4).zip(parts) {
                for (sum, v) in sum.iter_mut().zip(px) {
                    *sum += v * part;
                }
            }
            // Past either end is the end (`as` stops there).
            out.extend(sum.map(|v| (v + 0.5) as u8));
        }
    }
    RgbaImage::from_raw(width, down.len() as u32, out).unwrap_or_default()
}

/// How tall a picture of `size` is at `width`.
pub fn height_at((w, h): (u32, u32), width: u32) -> u32 {
    ((h as f64 * width as f64 / w.max(1) as f64).round() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x % 256) as u8, (y / 8 % 256) as u8, 90, 255])
        })
    }

    fn want(id: &str, width: u32, bands: Range<usize>) -> Want {
        Want {
            id: id.into(),
            width,
            bands,
        }
    }

    fn make(p: &mut Pictures, whole: &RgbaImage) {
        while let Some(job) = p.next() {
            let made = match &job {
                Job::Small(_) => Made::Small(Piece::new(small_of(whole)), whole.dimensions()),
                Job::Sharp(want) => sharp_of(whole, want),
            };
            assert!(p.done(&job, Ok(made)));
        }
    }

    /// What's freed for good is only the memory: a picture made in the same place is whole.
    #[test]
    fn a_freed_pictures_memory_is_as_good_as_new() {
        for n in 0..4u8 {
            let len = (40 << 20) + n as usize * 4099;
            let bytes = vec![n + 1; len];
            assert!(bytes.iter().all(|b| *b == n + 1));
            free(bytes);
            let next = vec![0u8; len];
            assert!(next.iter().all(|b| *b == 0), "round {n}");
            free(next);
        }
        free(vec![]);
        free(vec![1; 10]);
    }

    #[test]
    fn bands_put_together_are_the_whole_picture_scaled() {
        let whole = picture(400, 3000);
        let (height, bands) = bands_of(&whole, 300, 0..99);
        assert_eq!(height, 2250);
        assert_eq!(bands.len(), 3);
        let rows: u32 = bands.iter().map(|(_, b)| b.height()).sum();
        assert_eq!(rows, 2250);
        // Where two bands meet nothing jumps: the rows either side are as the page has them.
        let above = bands[0].1.get_pixel(150, BAND - 1).0[1] as i32;
        let below = bands[1].1.get_pixel(150, 0).0[1] as i32;
        assert!((above - below).abs() <= 1, "{above} and {below}");
        // And it's scaled as the picture library would.
        let want =
            image::imageops::resize(&whole, 300, 2250, image::imageops::FilterType::CatmullRom);
        for (n, band) in &bands {
            for (x, y, px) in band.enumerate_pixels() {
                let want = want.get_pixel(x, y + *n as u32 * BAND);
                let off = (0..4).map(|c| px.0[c].abs_diff(want.0[c])).max();
                assert!(off <= Some(2), "{x},{y} of band {n}: {px:?}, not {want:?}");
            }
        }
        // At its own size it's the picture itself, pixel for pixel.
        let (_, own) = bands_of(&whole, 400, 1..2);
        assert_eq!(own[0].1.get_pixel(7, 3), whole.get_pixel(7, BAND + 3));
        // Never larger than it is.
        assert_eq!(bands_of(&whole, 9000, 0..1).1[0].1.width(), 400);
    }

    #[test]
    fn a_frames_copies_are_made_once_and_go_with_it() {
        let whole = picture(800, 600);
        let mut p = Pictures::default();
        p.show(&["a".into(), "b".into()]);
        make(&mut p, &whole);
        assert_eq!(p.weight().0, 2 * 256 * 192 * 4);
        p.want(vec![want("a", 400, 0..1)]);
        make(&mut p, &whole);
        assert_eq!((p.made, p.weight().1), (1, 400 * 300 * 4));
        p.want(vec![want("a", 400, 0..1)]);
        assert!(!p.busy(), "it's there already");
        p.show(&["b".into()]);
        assert_eq!(p.gone().len(), 2, "its small copy and its one band");
        assert_eq!(p.weight(), (256 * 192 * 4, 0));
    }

    #[test]
    fn a_long_page_gains_the_bands_scrolled_to() {
        let whole = picture(400, 4000);
        let mut p = Pictures::default();
        p.show(&["a".into()]);
        p.want(vec![want("a", 400, 0..2)]);
        make(&mut p, &whole);
        p.want(vec![want("a", 400, 1..3)]);
        make(&mut p, &whole);
        let sharp = p.held["a"].sharp.as_ref().unwrap();
        let there: Vec<bool> = sharp.bands.iter().map(Option::is_some).collect();
        assert_eq!(there[..4], [true, true, true, false]);
        assert!(p.gone().is_empty(), "what was there stays");
    }

    #[test]
    fn what_nobody_wants_goes_when_the_rest_doesnt_fit() {
        let whole = picture(2880, 1800);
        let ids: Vec<String> = (0..6).map(|n| n.to_string()).collect();
        let mut p = Pictures::default();
        p.show(&ids);
        for id in &ids {
            p.want(vec![want(id, 2880, 0..9)]);
            make(&mut p, &whole);
            assert!(p.weight().1 <= SHARP_BUDGET);
            assert!(p.held[id].sharp.is_some(), "the one wanted now is there");
        }
        // All on screen at once: all of them stay.
        p.want(ids.iter().map(|id| want(id, 2880, 0..9)).collect());
        make(&mut p, &whole);
        assert!(p.held.values().all(|h| h.sharp.is_some()));
    }

    #[test]
    fn a_picture_that_cant_be_read_is_tried_once() {
        let mut p = Pictures::default();
        p.show(&["a".into()]);
        let job = p.next().unwrap();
        p.done(&job, Err(anyhow::anyhow!("not a picture")));
        p.show(&["a".into()]);
        p.want(vec![want("a", 100, 0..1)]);
        assert!(p.next().is_none());
        assert!(p.held["a"].broken);
    }
}
