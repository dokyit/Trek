use super::*;
use std::collections::HashSet;

fn f(id: impl Into<String>, x: f32, y: f32, w: f32, h: f32) -> Frame {
    Frame {
        x,
        y,
        ..Frame::new(id.into(), "", super::super::Kind::Picture, (w, h))
    }
}

fn phone(id: impl Into<String>, x: f32, y: f32) -> Frame {
    f(id, x, y, 390., 844.)
}

/// Walk `keys` (l, r, u, d) from `from`.
fn go(frames: &[Frame], from: &str, keys: &str) -> String {
    let (mut id, mut walk) = (from.to_string(), None);
    for key in keys.chars() {
        let dir = match key {
            'l' => Dir::Left,
            'r' => Dir::Right,
            'u' => Dir::Up,
            _ => Dir::Down,
        };
        if let Some((to, w)) = step(frames, &id, dir, walk.clone()) {
            (id, walk) = (to, Some(w));
        }
    }
    id
}

struct Layout {
    name: &'static str,
    frames: Vec<Frame>,
    walks: &'static [(&'static str, &'static str, &'static str)],
}

fn layouts() -> Vec<Layout> {
    let l = |name, frames, walks| Layout {
        name,
        frames,
        walks,
    };
    let mut tall = vec![f("T", 0., 0., 500., 2700.)];
    let mut grid = vec![];
    let mut bricks = vec![];
    for (j, row) in ["A", "B", "C"].iter().enumerate() {
        let j = j as f32;
        for i in 0..4 {
            let x = i as f32;
            grid.push(phone(format!("{row}{}", i + 1), x * 490., j * 960.));
            let half = if j == 1. { 250. } else { 0. };
            bricks.push(f(
                format!("{row}{}", i + 1),
                x * 500. + half,
                j * 500.,
                400.,
                400.,
            ));
        }
        for c in 1..3 {
            tall.push(f(
                format!("{row}{c}"),
                100. + c as f32 * 490.,
                j * 920.,
                390.,
                820.,
            ));
        }
    }
    vec![
        l(
            "even grid",
            grid,
            &[
                ("A1", "rrr", "A4"),
                ("A2", "dd", "C2"),
                ("A2", "drul", "A2"),
                ("A4", "r", "A4"),
                ("C1", "l", "C1"),
            ],
        ),
        l(
            "one row, uneven heights",
            vec![
                phone("a", 0., 0.),
                f("b", 490., 0., 390., 420.),
                f("c", 980., 0., 1280., 800.),
                f("d", 2360., 0., 390., 300.),
                f("e", 2850., 0., 820., 1100.),
            ],
            &[("a", "rrrr", "e"), ("e", "llll", "a"), ("c", "l", "b")],
        ),
        l(
            "a frame straddles two rows",
            vec![
                phone("A1", 0., 0.),
                phone("A2", 490., 0.),
                f("S", 980., 400., 820., 1100.),
                phone("A3", 1900., 0.),
                phone("B1", 0., 960.),
                phone("B2", 490., 960.),
                phone("B3", 1900., 960.),
            ],
            &[
                ("A1", "rrr", "A3"),
                ("B1", "rrr", "B3"),
                ("A3", "lll", "A1"),
                ("B3", "lll", "B1"),
                ("A2", "rl", "A2"),
                ("B2", "rl", "B2"),
            ],
        ),
        l(
            "bricks",
            bricks,
            &[
                ("A1", "rrr", "A4"),
                ("A2", "dd", "C2"),
                ("A2", "du", "A2"),
                ("B3", "ll", "B1"),
            ],
        ),
        l(
            "columns of different heights",
            vec![
                f("a1", 0., 0., 400., 300.),
                f("a2", 0., 360., 400., 700.),
                f("a3", 0., 1120., 400., 280.),
                f("b1", 460., 0., 400., 620.),
                f("b2", 460., 680., 400., 300.),
                f("b3", 460., 1040., 400., 360.),
                f("c1", 920., 0., 400., 200.),
                f("c2", 920., 260., 400., 500.),
                f("c3", 920., 820., 400., 580.),
            ],
            &[
                ("a1", "dd", "a3"),
                ("b1", "dd", "b3"),
                ("a1", "rr", "c1"),
                ("a3", "rr", "c3"),
                ("a2", "rl", "a2"),
            ],
        ),
        l(
            "gaps where frames are missing",
            vec![
                phone("A1", 0., 0.),
                phone("A4", 1470., 0.),
                phone("B2", 490., 960.),
                phone("B4", 1470., 960.),
                phone("C1", 0., 1920.),
                phone("C3", 980., 1920.),
            ],
            &[
                ("A1", "r", "A4"),
                ("A1", "rl", "A1"),
                ("A1", "d", "C1"),
                ("B2", "r", "B4"),
                ("A4", "dl", "B2"),
            ],
        ),
        l(
            "a tall frame beside three rows",
            tall,
            &[
                ("A2", "ll", "T"),
                ("A2", "llrr", "A2"),
                ("C2", "llrr", "C2"),
                ("C1", "lr", "C1"),
                ("T", "r", "A1"),
            ],
        ),
        l(
            "two groups far apart",
            vec![
                phone("a", 0., 0.),
                phone("b", 490., 0.),
                phone("c", 0., 960.),
                phone("x", 9000., 5000.),
                phone("y", 9490., 5000.),
                phone("z", 9000., 5960.),
            ],
            &[
                ("b", "r", "x"),
                ("b", "rl", "b"),
                ("x", "r", "y"),
                ("x", "l", "c"),
            ],
        ),
        l(
            "a small frame tucked under a short one",
            vec![
                phone("form", 0., 0.),
                f("confirm", 490., 0., 390., 560.),
                f("refused", 490., 690., 390., 230.),
                phone("booked", 980., 0.),
            ],
            &[
                ("form", "rr", "booked"),
                ("confirm", "d", "refused"),
                ("refused", "l", "form"),
                ("confirm", "dlr", "refused"),
                ("refused", "r", "booked"),
            ],
        ),
        l(
            "frames on top of each other",
            vec![
                f("p", 0., 0., 600., 600.),
                f("q", 80., 60., 600., 600.),
                f("r", 160., 120., 600., 600.),
                f("s", 900., 0., 600., 600.),
            ],
            &[("p", "r", "q"), ("p", "rrr", "s"), ("p", "rrrlll", "p")],
        ),
        l(
            "tiny beside huge",
            vec![
                f("big", 0., 0., 1440., 3200.),
                f("t1", 1540., 40., 200., 120.),
                f("t2", 1540., 200., 200., 120.),
                f("t3", 1540., 3000., 200., 120.),
                f("wide", 0., 3300., 1740., 300.),
            ],
            &[
                ("t1", "dd", "t3"),
                ("t2", "lr", "t2"),
                ("big", "d", "wide"),
                ("t3", "d", "wide"),
                ("t3", "du", "t3"),
            ],
        ),
    ]
}

/// The same numbers every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = (self.0 * 1_664_525 + 1_013_904_223) % (1 << 32);
        (self.0 as f64 / (1u64 << 32) as f64) as f32
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.roll() * n as f32) as usize).min(n - 1)
    }
}

/// `n` frames where nothing overlaps and everything else is up to chance.
fn scattered(seed: u64, n: usize) -> Vec<Frame> {
    const SIZES: [(f32, f32); 5] = [
        (390., 844.),
        (1280., 800.),
        (820., 1100.),
        (390., 300.),
        (600., 500.),
    ];
    let mut dice = Dice(seed);
    let mut out: Vec<Frame> = vec![];
    for _ in 0..4000 {
        if out.len() == n {
            break;
        }
        let (w, h) = SIZES[dice.below(SIZES.len())];
        let (x, y) = ((dice.roll() * 6000.).round(), (dice.roll() * 5000.).round());
        let a = f(format!("f{}", out.len()), x, y, w, h);
        if out.iter().all(|b| {
            a.x > b.x + b.w + 40.
                || b.x > a.x + a.w + 40.
                || a.y > b.y + b.h + 40.
                || b.y > a.y + a.h + 40.
        }) {
            out.push(a);
        }
    }
    out
}

/// What holds on any board. Returns how many ordered pairs can't be walked by arrows alone.
fn laws(name: &str, frames: &[Frame]) -> usize {
    let mut to: HashMap<&str, Vec<String>> = HashMap::new();
    for a in frames {
        for dir in Dir::ALL {
            let Some((id, walk)) = step(frames, &a.id, dir, None) else {
                continue;
            };
            let b = frames.iter().find(|x| x.id == id).unwrap();
            let by = match dir {
                Dir::Left => mid(a).0 - mid(b).0,
                Dir::Right => mid(b).0 - mid(a).0,
                Dir::Up => mid(a).1 - mid(b).1,
                Dir::Down => mid(b).1 - mid(a).1,
            };
            assert!(by > 0., "{name}: {} {dir:?} really goes that way", a.id);
            let back = step(frames, &id, dir.back(), Some(walk)).map(|(id, _)| id);
            assert_eq!(
                back.as_deref(),
                Some(a.id.as_str()),
                "{name}: {} {dir:?} and back",
                a.id
            );
            to.entry(&a.id).or_default().push(id);
        }
    }
    // Long walks, retraced key by key, end where they began.
    let mut dice = Dice(frames.len() as u64 * 7 + 3);
    for _ in 0..60 {
        let from = frames[dice.below(frames.len())].id.clone();
        let (mut id, mut walk) = (from.clone(), None::<Walk>);
        let mut did: Vec<Dir> = vec![];
        for _ in 0..14 {
            let dir = Dir::ALL[dice.below(4)];
            let before = walk.as_ref().map_or(0, |w| w.trail.len());
            if let Some((next, w)) = step(frames, &id, dir, walk.clone()) {
                if w.trail.len() < before {
                    did.pop();
                } else {
                    did.push(dir);
                }
                (id, walk) = (next, Some(w));
            }
        }
        for dir in did.into_iter().rev() {
            let (next, w) = step(frames, &id, dir.back(), walk).expect("the way back is there");
            (id, walk) = (next, Some(w));
        }
        assert_eq!(id, from, "{name}: a long walk from {from}, retraced");
    }
    let order = reading(frames);
    let once: HashSet<&String> = order.iter().collect();
    assert_eq!(
        (order.len(), once.len()),
        (frames.len(), frames.len()),
        "{name}: Tab visits each frame once"
    );
    let mut cut = 0;
    for a in frames {
        let mut met: HashSet<&str> = HashSet::from([a.id.as_str()]);
        let mut next = vec![a.id.as_str()];
        while let Some(at) = next.pop() {
            for n in to.get(at).into_iter().flatten() {
                if met.insert(n) {
                    next.push(n);
                }
            }
        }
        cut += frames.len() - met.len();
    }
    cut
}

#[test]
fn hand_made_boards_walk_as_the_eye_would() {
    for Layout {
        name,
        frames,
        walks,
    } in layouts()
    {
        for (from, keys, want) in walks {
            assert_eq!(&go(&frames, from, keys), want, "{name}: {from} {keys}");
        }
        assert_eq!(
            laws(name, &frames),
            0,
            "{name}: every frame can be walked to"
        );
    }
}

#[test]
fn scattered_boards_keep_the_laws() {
    let (mut cut, mut pairs) = (0, 0);
    for seed in 1..=200 {
        let frames = scattered(seed, 18);
        cut += laws(&format!("scatter {seed}"), &frames);
        pairs += frames.len() * (frames.len() - 1);
    }
    // Tab and Find reach the few that arrows alone don't.
    assert!(cut * 100 < pairs, "{cut} of {pairs} pairs can't be walked");
}

#[test]
fn tab_reads_rows_left_to_right() {
    let of = |name: &str| {
        let all = layouts();
        let l = all.iter().find(|l| l.name == name).unwrap();
        reading(&l.frames).join(",")
    };
    assert_eq!(of("even grid"), "A1,A2,A3,A4,B1,B2,B3,B4,C1,C2,C3,C4");
    assert_eq!(of("a frame straddles two rows"), "A1,A2,S,A3,B1,B2,B3");
    assert_eq!(of("a tall frame beside three rows"), "T,A1,A2,B1,B2,C1,C2");
    assert_eq!(
        of("a small frame tucked under a short one"),
        "form,confirm,booked,refused"
    );
}

#[test]
fn a_frame_one_arrow_away_says_which_arrow() {
    let frames = layouts().remove(0).frames;
    let to = reachable(&frames, "B2", None);
    assert_eq!(to.len(), 4);
    assert_eq!(to["B1"], Dir::Left);
    assert_eq!(to["B3"], Dir::Right);
    assert_eq!(to["A2"], Dir::Up);
    assert_eq!(to["C2"], Dir::Down);
    assert_eq!(reachable(&frames, "A1", None).len(), 2);
}

#[test]
fn a_part_beside_a_page_is_in_its_row() {
    // A phone's page, a button from it and the whole of a long page, all from one top; and a
    // second row the long page reaches down past.
    let frames = [
        f("phone", 0., 0., 390., 844.),
        f("button", 525., 0., 122., 40.),
        f("long", 782., 0., 431., 3892.),
        f("below", 257., 1144., 390., 844.),
    ];
    let go = |from: &str, dir| step(&frames, from, dir, None).map(|(to, _)| to);
    assert_eq!(go("phone", Dir::Right).as_deref(), Some("button"));
    assert_eq!(go("button", Dir::Right).as_deref(), Some("long"));
    assert_eq!(go("long", Dir::Left).as_deref(), Some("button"));
    assert_eq!(reachable(&frames, "long", None)["button"], Dir::Left);
    // From the row below, the long page hands on to that row, as any tall one does.
    let (_, walk) = step(&frames, "below", Dir::Right, None).unwrap();
    assert_eq!(walk.at, "long");
}
