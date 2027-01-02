//! The picture on the update card and over the window after the restart: a painting in square
//! cells, which comes and goes in squares of its own. Plain arithmetic over plain pixels; trek-app
//! loads the painting, asks for a picture at a moment, and puts it on screen.
//!
//! A spot of the picture first shows one big square (4 cells by 4), then four of 2 by 2, then the
//! painting's own cells. Which squares come first follows an even 8 by 8 order, so nothing
//! flickers and nothing that has come goes again. How far each spot has come is the caller's: for
//! the card it's the download, down the picture.

/// The painting's grid. Trek's own paintings are drawn on exactly this one.
pub const WIDE: usize = 480;
pub const TALL: usize = 300;

/// The even order squares come in: 0 to 1, each once in every 8 by 8.
fn order(x: usize, y: usize) -> f32 {
    // The usual ordered-dither square, built from its halves.
    let mut v = 0;
    for bit in 0..3 {
        let (a, b) = ((x >> bit) & 1, (y >> bit) & 1);
        v |= ((a ^ b) << 1 | b) << (2 * (2 - bit));
    }
    (v as f32 + 0.5) / 64.
}

/// A painting read once: its cells, their averages for the bigger squares, and its soft light,
/// which bends the edge so it follows the picture rather than a ruler.
pub struct Painting {
    cells: Vec<[u8; 3]>,
    twos: Vec<[u8; 3]>,
    fours: Vec<[u8; 3]>,
    light: Vec<f32>,
}

impl Painting {
    /// From a picture of any size, `rgba` in rows: cut to the grid's shape about its middle, each
    /// cell the average of what it covers. One of Trek's own has one colour per cell already.
    /// `None` if the numbers don't add up.
    pub fn new(width: usize, height: usize, rgba: &[u8]) -> Option<Painting> {
        if width == 0 || height == 0 || rgba.len() != width.checked_mul(height)?.checked_mul(4)? {
            return None;
        }
        let (w, h) = (width as f64, height as f64);
        let side = (w / WIDE as f64).min(h / TALL as f64);
        let (left, top) = ((w - side * WIDE as f64) / 2., (h - side * TALL as f64) / 2.);
        // At most 4 samples across a cell: as good to the eye as all of them.
        let steps = (side.ceil() as usize).clamp(1, 4);
        let mut cells = Vec::with_capacity(WIDE * TALL);
        for y in 0..TALL {
            for x in 0..WIDE {
                let mut sum = [0u32; 3];
                for j in 0..steps {
                    for i in 0..steps {
                        let at = |from: f64, n: usize, k: usize, max: usize| {
                            let v = from + (n as f64 + (k as f64 + 0.5) / steps as f64) * side;
                            (v as usize).min(max - 1)
                        };
                        let p = (at(top, y, j, height) * width + at(left, x, i, width)) * 4;
                        for (sum, v) in sum.iter_mut().zip(&rgba[p..p + 3]) {
                            *sum += u32::from(*v);
                        }
                    }
                }
                cells.push(sum.map(|v| (v / (steps * steps) as u32) as u8));
            }
        }
        let light = soft_light(&cells);
        Some(Painting {
            twos: average(&cells, 2),
            fours: average(&cells, 4),
            light,
            cells,
        })
    }
}

fn average(cells: &[[u8; 3]], k: usize) -> Vec<[u8; 3]> {
    let (w, h) = (WIDE / k, TALL / k);
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 3];
            for j in 0..k {
                for i in 0..k {
                    for (sum, v) in sum.iter_mut().zip(cells[(y * k + j) * WIDE + x * k + i]) {
                        *sum += u32::from(v);
                    }
                }
            }
            out.push(sum.map(|v| (v / (k * k) as u32) as u8));
        }
    }
    out
}

/// How light each part of the picture is, smoothed over its dots: 0 to 1.
fn soft_light(cells: &[[u8; 3]]) -> Vec<f32> {
    let mut light: Vec<f32> = cells
        .iter()
        .map(|[r, g, b]| {
            (f32::from(*r) * 0.2126 + f32::from(*g) * 0.7152 + f32::from(*b) * 0.0722) / 255.
        })
        .collect();
    for _ in 0..2 {
        light = blurred(&light, WIDE, TALL);
    }
    let (lo, hi) = light
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let range = (hi - lo).max(f32::EPSILON);
    light.iter().map(|v| (v - lo) / range).collect()
}

/// A box blur, 9 cells across, both ways.
fn blurred(from: &[f32], w: usize, h: usize) -> Vec<f32> {
    const R: usize = 4;
    let line = |n: usize, at: &dyn Fn(usize) -> f32, put: &mut dyn FnMut(usize, f32)| {
        let mut sum: f32 = (0..R.min(n)).map(at).sum();
        let mut count = R.min(n);
        for i in 0..n {
            if i + R < n {
                sum += at(i + R);
                count += 1;
            }
            if i > R {
                sum -= at(i - R - 1);
                count -= 1;
            }
            put(i, sum / count as f32);
        }
    };
    let mut across = vec![0.; w * h];
    for y in 0..h {
        line(w, &|x| from[y * w + x], &mut |x, v| across[y * w + x] = v);
    }
    let mut out = vec![0.; w * h];
    for x in 0..w {
        line(h, &|y| across[y * w + x], &mut |y, v| out[y * w + x] = v);
    }
    out
}

/// A picture ready for the screen: `pixels` in rows, blue first and the alpha last, as GPUI takes
/// them. The colours are whole: GPUI multiplies the alpha in as it draws.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Where the painting lies, in device pixels: a cell is a whole number of them, so its squares
/// stay square and even on every screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lay {
    cell: i32,
    left: i32,
    top: i32,
}

impl Lay {
    /// Cells `points` across or the next whole pixel up, about the same middle as `left` and `top`
    /// would give it at exactly `points`.
    fn new(points: f32, left: f32, top: f32, scale: f32) -> Lay {
        let cell = (points * scale - 0.01).ceil().max(1.);
        let over = |n: usize| n as f32 * (cell / scale - points) / 2.;
        Lay {
            cell: cell as i32,
            left: ((left - over(WIDE)) * scale).round() as i32,
            top: ((top - over(TALL)) * scale).round() as i32,
        }
    }
}

/// A square's colour over what's behind the picture.
fn fill(p: &mut Picture, x: i32, y: i32, side: i32, colour: [u8; 3], alpha: f32) {
    let (w, h) = (p.width as i32, p.height as i32);
    let (x0, x1) = (x.max(0), (x + side).min(w));
    if x0 >= x1 {
        return;
    }
    let [r, g, b] = colour;
    let pixel = [b, g, r, (255. * alpha).round() as u8];
    for y in y.max(0)..(y + side).min(h) {
        let from = (y * w + x0) as usize * 4;
        let to = (y * w + x1) as usize * 4;
        for at in p.pixels[from..to].chunks_exact_mut(4) {
            at.copy_from_slice(&pixel);
        }
    }
}

/// How the squares of one spot, `come` of the way (0 to 1), are drawn.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// On the card: big squares until they tile, then dim and soft, then the painting itself.
    Filling,
    /// Over the app: the squares thin out, so the app shows between them.
    Airy,
}

/// A square of the picture, in device pixels from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Square {
    pub x: i32,
    pub y: i32,
    pub side: i32,
    pub colour: [u8; 3],
    pub alpha: f32,
}

/// One thing `draw` puts down.
enum Mark {
    Square(Square),
    /// A spot where the painting has come all the way: its left, top and side, and its cells'
    /// block in the grid.
    Whole(i32, i32, i32, usize, usize),
}

/// Lay `painting` over `size` device pixels. `come` says how far it has come at a point of them,
/// given the soft light there; each square that leaves goes to `put`.
fn draw(
    (width, height): (u32, u32),
    painting: &Painting,
    lay: Lay,
    way: Way,
    come: impl Fn(f32, f32, f32) -> f32,
    put: &mut dyn FnMut(Mark),
) {
    let c = lay.cell;
    let block = 4 * c;
    let first = |at: i32| (-at).div_euclid(block).max(0);
    let last = |at: i32, size: u32, cells: usize| {
        ((size as i32 - at).div_euclid(block) + 1).clamp(0, (cells / 4) as i32)
    };
    let each = |n: usize| (0..n).flat_map(move |j| (0..n).map(move |i| (i, j)));
    // By columns, so spots one above the other follow each other (`over`).
    for bx in first(lay.left)..last(lay.left, width, WIDE) {
        for by in first(lay.top)..last(lay.top, height, TALL) {
            let (x, y) = (lay.left + bx * block, lay.top + by * block);
            let (bx, by) = (bx as usize, by as usize);
            let half = block as f32 / 2.;
            let light = painting.light[(by * 4 + 2) * WIDE + bx * 4 + 2];
            let k = come(x as f32 + half, y as f32 + half, light);
            if k <= 0. {
                continue;
            }
            if k >= 1. {
                put(Mark::Whole(x, y, block, bx, by));
                continue;
            }
            let mut square =
                |x: i32, y: i32, side: i32, inset: f32, colour: [u8; 3], alpha: f32| {
                    let inset = (inset * c as f32).round() as i32;
                    put(Mark::Square(Square {
                        x: x + inset,
                        y: y + inset,
                        side: side - 2 * inset,
                        colour,
                        alpha,
                    }));
                };
            // The spot as one square of 4 cells, as four of 2, or as its own cells.
            let big = painting.fours[by * (WIDE / 4) + bx];
            let two = |i: usize, j: usize| painting.twos[(by * 2 + j) * (WIDE / 2) + bx * 2 + i];
            let one = |i: usize, j: usize| painting.cells[(by * 4 + j) * WIDE + bx * 4 + i];
            let at = |n: usize, side: i32| n as i32 * side;
            match way {
                Way::Filling if k < 0.36 => {
                    let k = k / 0.36;
                    if order(bx, by) < k * k * 1.25 {
                        square(x, y, block, 1. - 0.5 * (k * 1.1).min(1.), big, 0.68);
                    }
                }
                Way::Filling => {
                    let k = ((k - 0.45) / 0.55).clamp(0., 1.);
                    for (i, j) in each(2) {
                        let (x, y) = (x + at(i, 2 * c), y + at(j, 2 * c));
                        if order(bx * 2 + i, by * 2 + j) >= k {
                            square(x, y, 2 * c, 0., two(i, j), 0.64 + 0.36 * k);
                        } else {
                            for (a, b) in each(2) {
                                let colour = one(i * 2 + a, j * 2 + b);
                                square(x + at(a, c), y + at(b, c), c, 0., colour, 1.);
                            }
                        }
                    }
                }
                Way::Airy if k < 0.36 => {
                    if order(bx, by) < k / 0.36 * 0.5 {
                        square(x, y, block, 1. - 0.5 * k / 0.36, big, 1.);
                    }
                }
                Way::Airy if k < 0.64 => {
                    let d = 0.42 + (k - 0.36) / 0.28 * 0.4;
                    let inset = if d < 0.6 { 0.25 } else { 0. };
                    for (i, j) in each(2) {
                        if order(bx * 2 + i, by * 2 + j) < d {
                            let (x, y) = (x + at(i, 2 * c), y + at(j, 2 * c));
                            square(x, y, 2 * c, inset, two(i, j), 1.);
                        }
                    }
                }
                Way::Airy => {
                    let d = 0.7 + (k - 0.64) / 0.36 * 0.3;
                    for (i, j) in each(4) {
                        if order(bx * 4 + i, by * 4 + j) < d {
                            square(x + at(i, c), y + at(j, c), c, 0., one(i, j), 1.);
                        }
                    }
                }
            }
        }
    }
}

/// `draw` into a picture of its own.
fn painted(
    mut p: Picture,
    painting: &Painting,
    lay: Lay,
    way: Way,
    come: impl Fn(f32, f32, f32) -> f32,
) -> Picture {
    let size = (p.width, p.height);
    draw(size, painting, lay, way, come, &mut |mark| match mark {
        Mark::Square(s) => fill(&mut p, s.x, s.y, s.side, s.colour, s.alpha),
        Mark::Whole(x, y, block, bx, by) => {
            let cell = block / 4;
            for j in 0..4 {
                for i in 0..4 {
                    let colour = painting.cells[(by * 4 + j) * WIDE + bx * 4 + i];
                    let (x, y) = (x + i as i32 * cell, y + j as i32 * cell);
                    fill(&mut p, x, y, cell, colour, 1.);
                }
            }
        }
    });
    p
}

fn blank(width: f32, height: f32, scale: f32) -> Picture {
    let side = |v: f32| (v * scale).round().max(1.) as u32;
    let (width, height) = (side(width), side(height));
    Picture {
        width,
        height,
        pixels: vec![0; width as usize * height as usize * 4],
    }
}

/// The card, in points. Its picture is the part from `PICTURE_FROM` to its right edge: the words
/// are left of that.
pub const CARD_WIDE: f32 = 852.;
pub const CARD_TALL: f32 = 450.;
pub const PICTURE_FROM: f32 = 320.;

/// How far the card's picture is, 0 to 1 each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Come {
    /// The whole picture, dim and soft: there once the card is open.
    pub dim: f32,
    /// The download, which brings it to full colour from the top down.
    pub full: f32,
}

/// The card's picture at `scale` device pixels to a point.
pub fn on_card(painting: &Painting, come: Come, scale: f32) -> Picture {
    let p = blank(CARD_WIDE - PICTURE_FROM, CARD_TALL, scale);
    let lay = Lay::new(1.5, 186. - PICTURE_FROM, 0., scale);
    let full = -60. + come.full * (CARD_TALL + 370.);
    let dim = -70. + come.dim * (CARD_TALL + 140.);
    painted(p, painting, lay, Way::Filling, |x, y, light| {
        let (x, y) = (x / scale + PICTURE_FROM, y / scale);
        let down = (full - (y + (light - 0.45) * 120.)) / 240.;
        let soft = ((dim - y) / 200.).min(0.45);
        // It thins out towards the words.
        let across = (x - (428. + (light - 0.4) * 90.)) / 130.;
        down.max(soft).min(across)
    })
}

/// A window the painting covers: its size in points, and its device pixels to a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pane {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

impl Pane {
    /// The painting about the window's middle, in cells of 3 points, or bigger where that leaves
    /// an edge bare.
    fn lay(self) -> Lay {
        let cell = (self.width / WIDE as f32)
            .max(self.height / TALL as f32)
            .max(3.);
        let middle = |room: f32, n: usize| (room - n as f32 * cell) / 2.;
        Lay::new(
            cell,
            middle(self.width, WIDE),
            middle(self.height, TALL),
            self.scale,
        )
    }
}

/// How the painting lies over a window, part of the way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cover {
    /// Out of the card (its left, top, right and bottom) and over the rest, 0 to 1.
    Spreading([f32; 4], f32),
    /// Off the app from the top down, 0 to 1.
    Clearing(f32),
}

/// What to draw of a painting over a window.
#[derive(Debug, Default)]
pub struct Over {
    /// Where the whole painting (`whole`) shows: left, top, width, height, in device pixels.
    pub strips: Vec<[i32; 4]>,
    /// The squares along its edge.
    pub squares: Vec<Square>,
}

/// The whole painting over `pane`, every cell of it.
pub fn whole(painting: &Painting, pane: Pane) -> Picture {
    let p = blank(pane.width, pane.height, pane.scale);
    painted(p, painting, pane.lay(), Way::Airy, |_, _, _| 1.)
}

/// The painting over `pane` as far as `cover` has it.
pub fn over(painting: &Painting, pane: Pane, cover: Cover) -> Over {
    let Pane {
        width,
        height,
        scale,
    } = pane;
    let size = (
        (width * scale).round() as u32,
        (height * scale).round() as u32,
    );
    // The furthest anything is from the card, so the last corner is covered at 1.
    let far = match cover {
        Cover::Spreading([l, t, r, b], _) => {
            let across = l.max(width - r).max(0.);
            let down = t.max(height - b).max(0.);
            across.hypot(down) + 90. * 0.55 + 130.
        }
        Cover::Clearing(_) => 0.,
    };
    let come = |x: f32, y: f32, light: f32| {
        let (x, y) = (x / scale, y / scale);
        match cover {
            Cover::Spreading([l, t, r, b], k) => {
                let (dx, dy) = ((l - x).max(x - r).max(0.), (t - y).max(y - b).max(0.));
                (k * far - (dx.hypot(dy) + (light - 0.45) * 90.)) / 130.
            }
            Cover::Clearing(k) => {
                let front = -120. + k * (height + 345.);
                1. - (front - (y + (0.5 - light) * 150. - 20.)) / 170.
            }
        }
    };
    let mut out = Over::default();
    draw(
        size,
        painting,
        pane.lay(),
        Way::Airy,
        come,
        &mut |mark| match mark {
            Mark::Square(s) => out.squares.push(s),
            Mark::Whole(x, y, side, ..) => match out.strips.last_mut() {
                Some([left, top, _, tall]) if *left == x && *top + *tall == y => *tall += side,
                _ => out.strips.push([x, y, side, side]),
            },
        },
    );
    out
}

/// Trek's version in numerals of its own, as squares on an even grid. What follows a version's
/// numbers ("beta.2", "nightly") stands after them in smaller squares, on the same line.
pub struct Numerals {
    /// Where each square run is: left, top, width, height, in points.
    pub squares: Vec<[f32; 4]>,
    pub width: f32,
}

/// Rows in a numeral.
const ROWS: usize = 15;
/// The room the card has for them, up to where its picture begins.
pub const NUMERALS_WIDE: f32 = 416.;
/// The numerals' height, in points.
pub const NUMERALS_TALL: f32 = ROWS as f32 * 4.5;

/// The version's numerals, no wider than `room` points: smaller squares for a long one.
pub fn numerals(version: &str, room: f32) -> Numerals {
    // What a build adds to tell itself apart (a nightly's date) is said in words elsewhere.
    let (numbers, kind) = version.split_once('-').unwrap_or((version, ""));
    let kind = match kind.split_once('.') {
        Some(("nightly", _)) => "nightly",
        _ => kind,
    };
    let sizes = [
        (4.5, 2.),
        (4., 2.),
        (3.5, 1.5),
        (3., 1.5),
        (2.5, 1.),
        (2., 1.),
        (1.5, 1.),
    ];
    sizes
        .iter()
        // Well apart, or closer before they'd be any smaller.
        .flat_map(|(big, small)| [4., 2.].map(|apart| (*big, *small, apart)))
        .map(|(big, small, apart)| set(numbers, big, kind, small, apart))
        .find(|n| n.width <= room)
        .unwrap_or_else(|| set(numbers, 1., kind, 1., 2.))
}

/// `apart`: the numerals' own squares between them and `kind`.
fn set(numbers: &str, big: f32, kind: &str, small: f32, apart: f32) -> Numerals {
    let mut out = Numerals {
        squares: vec![],
        width: 0.,
    };
    // All on the numerals' own line, whatever their size.
    let mut put = |text: &str, side: f32, from: f32| {
        let mut x = from;
        for (i, glyph) in text.chars().filter_map(glyph).enumerate() {
            if i > 0 {
                x += 2. * side;
            }
            let rows: Vec<&str> = glyph.split('|').collect();
            // A tail ("g", "y") hangs below the line.
            let top = NUMERALS_TALL - ROWS as f32 * side;
            for (y, row) in rows.iter().enumerate() {
                let mut run = None;
                for (n, c) in row.chars().chain(['.']).enumerate() {
                    match (c == '#', run) {
                        (true, None) => run = Some(n),
                        (false, Some(start)) => {
                            out.squares.push([
                                x + start as f32 * side,
                                top + y as f32 * side,
                                (n - start) as f32 * side,
                                side,
                            ]);
                            run = None;
                        }
                        _ => {}
                    }
                }
            }
            x += rows.first().map_or(0, |r| r.len()) as f32 * side;
        }
        x
    };
    let mut width = put(numbers, big, 0.);
    if !kind.is_empty() {
        width = put(kind, small, width + apart * big);
    }
    out.width = width;
    out
}

/// A glyph's rows, drawn for Trek: 0 to 9, a dot, and the letters of "beta" and "nightly".
#[rustfmt::skip]
fn glyph(c: char) -> Option<&'static str> {
    Some(match c {
        '0' => "..#######..|.#########.|###.....###|###.....###|###.....###|###.....###|###.....###|###.....###|###.....###|###.....###|###.....###|###.....###|###.....###|.#########.|..#######..",
        '1' => "...###|..####|.#####|######|...###|...###|...###|...###|...###|...###|...###|...###|...###|...###|...###",
        '2' => "..#######..|.#########.|###.....###|........###|........###|.......####|......####.|.....####..|....####...|...####....|..####.....|.####......|####.......|###########|###########",
        '3' => "..#######..|.#########.|###.....###|........###|........###|........###|...#######.|...#######.|........###|........###|........###|........###|###.....###|.#########.|..#######..",
        '4' => "......####.|.....#####.|....######.|...#######.|..####.###.|.####..###.|####...###.|###....###.|###....###.|###########|###########|.......###.|.......###.|.......###.|.......###.",
        '5' => "###########|###########|###........|###........|###........|#########..|##########.|........###|........###|........###|........###|........###|###.....###|.#########.|..#######..",
        '6' => "..#######..|.#########.|###.....###|###........|###........|#########..|##########.|###.....###|###.....###|###.....###|###.....###|###.....###|###.....###|.#########.|..#######..",
        '7' => "###########|###########|........###|........###|.......###.|.......###.|......###..|......###..|.....###...|.....###...|....###....|....###....|...###.....|...###.....|...###.....",
        '8' => "..#######..|.#########.|###.....###|###.....###|###.....###|###.....###|.#########.|.#########.|###.....###|###.....###|###.....###|###.....###|###.....###|.#########.|..#######..",
        '9' => "..#######..|.#########.|###.....###|###.....###|###.....###|###.....###|###.....###|.##########|..#########|........###|........###|........###|###.....###|.#########.|..#######..",
        '.' => "...|...|...|...|...|...|...|...|...|...|...|...|###|###|###",
        'b' => "###.......|###.......|###.......|###.......|########..|#########.|###....###|###....###|###....###|###....###|###....###|###....###|###....###|#########.|########..",
        'e' => "..........|..........|..........|..........|..######..|.########.|###....###|###....###|##########|##########|###.......|###.......|###....###|.########.|..######..",
        't' => "........|..###...|..###...|..###...|########|########|..###...|..###...|..###...|..###...|..###...|..###...|..###...|..######|...#####",
        'a' => "..........|..........|..........|..........|..######..|.########.|.......###|.......###|..########|.#########|###....###|###....###|###....###|.#########|..########",
        'n' => "..........|..........|..........|..........|########..|#########.|###....###|###....###|###....###|###....###|###....###|###....###|###....###|###....###|###....###",
        'i' => "###|###|###|...|###|###|###|###|###|###|###|###|###|###|###",
        'g' => "..........|..........|..........|..........|..########|.#########|###....###|###....###|###....###|###....###|###....###|###....###|###....###|.#########|..########|.......###|.......###|.########.|.#######..",
        'h' => "###.......|###.......|###.......|###.......|########..|#########.|###....###|###....###|###....###|###....###|###....###|###....###|###....###|###....###|###....###",
        'l' => "###.|###.|###.|###.|###.|###.|###.|###.|###.|###.|###.|###.|###.|####|.###",
        'y' => "..........|..........|..........|..........|###....###|###....###|###....###|###....###|###....###|###....###|###....###|###....###|###....###|.#########|..########|.......###|.......###|.########.|.#######..",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A painting whose cells all differ, light at the top.
    fn painting() -> Painting {
        let rgba: Vec<u8> = (0..WIDE * TALL)
            .flat_map(|i| {
                let (x, y) = (i % WIDE, i / WIDE);
                [
                    (x / 2) as u8,
                    255 - (y * 255 / TALL) as u8,
                    (i % 7) as u8 * 30,
                    255,
                ]
            })
            .collect();
        Painting::new(WIDE, TALL, &rgba).unwrap()
    }

    fn alpha(p: &Picture, x: f32, y: f32, scale: f32) -> u8 {
        let (x, y) = ((x * scale) as usize, (y * scale) as usize);
        p.pixels[(y * p.width as usize + x) * 4 + 3]
    }

    /// How much of the picture's rows `from` to `to` (points) is in full colour, over its solid
    /// right part.
    fn full(p: &Picture, from: f32, to: f32, scale: f32) -> f32 {
        let (mut got, mut of) = (0, 0);
        for y in (from * scale) as usize..(to * scale) as usize {
            for x in (300. * scale) as usize..p.width as usize {
                of += 1;
                got += usize::from(p.pixels[(y * p.width as usize + x) * 4 + 3] == 255);
            }
        }
        got as f32 / of as f32
    }

    /// GPUI multiplies the alpha in as it draws: done here too, what's half there would go grey.
    #[test]
    fn a_square_half_there_keeps_its_colour() {
        let mut p = blank(4., 4., 1.);
        fill(&mut p, 1, 1, 2, [200, 120, 40], 0.5);
        assert_eq!(p.pixels[(4 + 1) * 4..][..4], [40, 120, 200, 128]);
        assert_eq!(p.pixels[..4], [0; 4]);
    }

    #[test]
    fn the_order_has_every_square_once() {
        let mut seen: Vec<i32> = (0..64)
            .map(|i| (order(i % 8, i / 8) * 64. - 0.5).round() as i32)
            .collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn a_picture_of_any_shape_fills_the_grid_and_a_wrong_one_is_turned_away() {
        let tall = Painting::new(30, 500, &[9; 30 * 500 * 4]).unwrap();
        assert!(tall.cells.iter().all(|c| *c == [9; 3]));
        assert!(Painting::new(10, 10, &[0; 12]).is_none());
        assert!(Painting::new(0, 10, &[]).is_none());
        // One of Trek's own, 5 pixels to a cell, comes back cell for cell.
        let big: Vec<u8> = (0..WIDE * 5 * TALL * 5)
            .flat_map(|i| {
                let (x, y) = (i % (WIDE * 5) / 5, i / (WIDE * 5) / 5);
                [(x % 251) as u8, (y % 241) as u8, 7, 255]
            })
            .collect();
        let own = Painting::new(WIDE * 5, TALL * 5, &big).unwrap();
        for (x, y) in [(0, 0), (479, 299), (123, 77)] {
            assert_eq!(
                own.cells[y * WIDE + x],
                [(x % 251) as u8, (y % 241) as u8, 7]
            );
        }
    }

    #[test]
    fn the_cards_picture_follows_the_download_down_and_covers_it_at_the_end() {
        let painting = painting();
        for scale in [1., 1.25, 1.5, 1.75, 2., 3.] {
            let at = |full| on_card(&painting, Come { dim: 1., full }, scale);
            let none = at(0.);
            assert_eq!(full(&none, 40., 440., scale), 0., "{scale}: dim, all of it");
            assert!(alpha(&none, 500., 440., scale) > 0, "{scale}: and there");
            let half = at(0.5);
            assert!(full(&half, 0., 60., scale) > 0.95, "{scale}: the top first");
            assert_eq!(
                full(&half, 420., 450., scale),
                0.,
                "{scale}: the foot not yet"
            );
            let whole = at(1.);
            assert_eq!(
                full(&whole, 0., 450., scale),
                1.,
                "{scale}: no cell left out"
            );
            assert_eq!(
                alpha(&whole, 2., 200., scale),
                0,
                "{scale}: none under the words"
            );
        }
    }

    #[test]
    fn more_downloaded_never_shows_less() {
        let painting = painting();
        let mut before = 0.;
        for i in 0..=20 {
            let p = on_card(
                &painting,
                Come {
                    dim: 1.,
                    full: i as f32 / 20.,
                },
                1.,
            );
            let now = full(&p, 0., 450., 1.);
            assert!(now >= before, "{i}: {now} after {before}");
            before = now;
        }
    }

    /// How much of the window the painting is over, by area.
    fn covered(over: &Over, pane: Pane) -> f32 {
        let (w, h) = (pane.width * pane.scale, pane.height * pane.scale);
        let inside = |x: i32, y: i32, wide: i32, tall: i32| {
            let part = |at: i32, size: i32, room: f32| {
                ((at + size) as f32).min(room) - (at as f32).max(0.)
            };
            part(x, wide, w).max(0.) * part(y, tall, h).max(0.)
        };
        let strips: f32 = over
            .strips
            .iter()
            .map(|[x, y, w, h]| inside(*x, *y, *w, *h))
            .sum();
        let squares: f32 = over
            .squares
            .iter()
            .map(|s| inside(s.x, s.y, s.side, s.side))
            .sum();
        (strips + squares) / (w * h)
    }

    const PANES: [Pane; 4] = [
        Pane {
            width: 1280.,
            height: 820.,
            scale: 2.,
        },
        Pane {
            width: 900.,
            height: 560.,
            scale: 1.25,
        },
        Pane {
            width: 2560.,
            height: 1400.,
            scale: 1.,
        },
        Pane {
            width: 1000.,
            height: 1600.,
            scale: 1.5,
        },
    ];

    #[test]
    fn the_painting_covers_any_window_whole_and_leaves_none_of_it_at_the_end() {
        let painting = painting();
        for pane in PANES {
            let p = whole(&painting, pane);
            assert!(p.pixels.chunks_exact(4).all(|p| p[3] == 255), "{pane:?}");
            let at = |cover| covered(&over(&painting, pane, cover), pane);
            let card = [214., 150., 1066., 600.];
            assert!((at(Cover::Clearing(0.)) - 1.).abs() < 0.01, "{pane:?}");
            assert_eq!(at(Cover::Clearing(1.)), 0., "{pane:?}: all gone");
            assert!(
                (at(Cover::Spreading(card, 1.)) - 1.).abs() < 0.01,
                "{pane:?}"
            );
            assert!(at(Cover::Spreading(card, 0.)) < 0.01, "{pane:?}");
        }
    }

    #[test]
    fn it_clears_from_the_top_and_never_comes_back() {
        let painting = painting();
        let pane = PANES[0];
        let mut before = 1.1;
        for i in 0..=20 {
            let o = over(&painting, pane, Cover::Clearing(i as f32 / 20.));
            let now = covered(&o, pane);
            assert!(now <= before, "{i}: {now} after {before}");
            before = now;
            // Few enough to draw each frame: the edge alone is squares.
            assert!(o.squares.len() < 12_000, "{i}: {} squares", o.squares.len());
            assert!(o.strips.len() < 400, "{i}: {} strips", o.strips.len());
        }
        let half = over(&painting, pane, Cover::Clearing(0.5));
        let top = half.strips.iter().map(|s| s[1]).min().unwrap();
        assert!(top > 400, "the top is clear halfway: {top}");
    }

    #[test]
    fn a_version_fits_its_room_at_any_length() {
        for version in [
            "0.4.84",
            "0.4.85-beta.2",
            "0.4.85-nightly.20270101",
            "10.12.104-beta.12",
        ] {
            let n = numerals(version, NUMERALS_WIDE);
            assert!(n.width <= NUMERALS_WIDE, "{version}: {}", n.width);
            let right = n.squares.iter().map(|s| s[0] + s[2]).fold(0., f32::max);
            assert!(
                right <= n.width && right > n.width - 12.,
                "{version}: {right}"
            );
        }
        // The usual ones at full size.
        for version in ["0.4.84", "0.4.85-beta.2", "0.4.85-nightly.20270101"] {
            assert_eq!(
                numerals(version, NUMERALS_WIDE).squares[0][3],
                4.5,
                "{version}"
            );
        }
        assert_eq!(
            numerals("0.4.85-nightly.20270101", NUMERALS_WIDE).width,
            numerals("0.4.85-nightly.20270102", NUMERALS_WIDE).width,
            "the day isn't spelled out"
        );
    }

    #[test]
    fn every_glyph_is_whole() {
        for c in "0123456789.betanightly".chars() {
            let rows: Vec<&str> = glyph(c).unwrap().split('|').collect();
            assert!(
                rows.len() == ROWS || (matches!(c, 'g' | 'y') && rows.len() == ROWS + 4),
                "{c}"
            );
            assert!(
                rows.iter().all(|r| r.len() == rows[0].len()),
                "{c}: {rows:?}"
            );
        }
    }
}
