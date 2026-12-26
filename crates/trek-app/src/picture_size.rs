//! How big a picture on disk is, before it's drawn: what says whether it can be, and how much room
//! it gets.
//!
//! This is asked while drawing, so the file is read on a thread of its own and waited for only
//! briefly: one whose bytes aren't here yet (iCloud has taken them off the disk, a network folder
//! has gone quiet) held the whole window for as long as the file took. "Not known yet" is an
//! answer of its own, never "can't be shown": whoever draws leaves the picture's place empty, and
//! the windows draw again by themselves once the size comes.
//!
//! Drawing a picture again never reads it again. What does, once: a text that names it is written
//! (`expect`), a turn ends, a thread is opened or the window comes to the front (`look_again`), as
//! the file may be another by now. One that is no picture, or isn't there, may still be being
//! written, or its disk not be there yet: it's looked at again after a pause that doubles
//! (`follow`), and once that was given up, when it's next drawn (`ask`).

use gpui_kit::App;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::oneshot;

/// What's known of a file that should be a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Known {
    /// The disk hasn't answered.
    NotYet,
    Picture(Header),
    /// It was read, and is nothing Trek draws.
    NotAPicture,
    /// There's no such file.
    Missing,
}

impl Known {
    /// A picture's width and height in pixels.
    pub fn pixels(self) -> Option<(u32, u32)> {
        match self {
            Known::Picture(header) => Some(header.pixels),
            _ => None,
        }
    }
}

/// What a picture's header says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Header {
    pub pixels: (u32, u32),
    /// How many pixels a point it was made at (`note_images::density`).
    pub density: f32,
}

/// Which writing of a file was read (when, and how long it was): another is another picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Stamp(Option<(SystemTime, u64)>);

impl Stamp {
    /// How long the file was.
    pub fn bytes(self) -> Option<u64> {
        self.0.map(|(_, len)| len)
    }
}

struct File {
    known: Known,
    stamp: Stamp,
    /// A thread is reading it.
    reading: bool,
    /// It has been read before, whatever came of it.
    answered: bool,
    /// When it was last begun to be read.
    began: Instant,
    /// What's known isn't what it was when the windows were last told.
    news: bool,
    /// Somebody has drawn from this.
    drawn: bool,
    /// `follow` is at it.
    followed: bool,
    done: Vec<oneshot::Sender<()>>,
}

static FILES: LazyLock<Mutex<HashMap<PathBuf, File>>> = LazyLock::new(Default::default);
static READ: Condvar = Condvar::new();
static NEWS: AtomicUsize = AtomicUsize::new(0);
/// When `look_again` was last called.
static LOOK: Mutex<Option<Instant>> = Mutex::new(None);

/// How long drawing waits for a picture it hasn't asked for before: far longer than a file on this
/// disk takes, and too short to notice when one never answers. Counted from when the file was first
/// asked for, so an answer full of slow ones holds it no longer than one does.
#[cfg(not(feature = "test-support"))]
const WAIT: Duration = Duration::from_millis(25);
/// In tests, as long as a file just written takes on a loaded runner: real time, which the test
/// executor's clock doesn't stop. One that's `held` back isn't waited for longer than in the app.
#[cfg(feature = "test-support")]
const WAIT: Duration = Duration::from_secs(10);

/// How long after a file was read a text naming it has it looked at again: a text being written is
/// read again with every word.
const STALE: Duration = Duration::from_secs(2);
/// How soon one that's no picture is looked at again, and then twice as long each time, up to
/// `LONGEST_PAUSE`; for `PATIENCE`, or until it's next drawn after that.
const FIRST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
const PATIENCE: Duration = Duration::from_secs(10 * 60);

fn files() -> MutexGuard<'static, HashMap<PathBuf, File>> {
    FILES.lock().unwrap_or_else(|e| e.into_inner())
}

/// What's known of the picture at `path`, for drawing it now: the windows are drawn again when
/// more is.
pub fn known(path: &Path, cx: &App) -> Known {
    drawn_from(path, cx).0
}

/// `known`, and which writing of the file that's of.
pub fn drawn_from(path: &Path, cx: &App) -> (Known, Stamp) {
    #[cfg(any(test, feature = "test-support"))]
    let wait = if held::is(path) {
        Duration::from_millis(25)
    } else {
        WAIT
    };
    #[cfg(not(any(test, feature = "test-support")))]
    let wait = WAIT;
    let (known, stamp, follows) = ask(path, wait, look);
    if follows {
        follow(path.to_path_buf(), cx);
    }
    (known, stamp)
}

/// Have `path` read again, unless that was only just done: for a text that names it (one just
/// written, or opened again), as the file may be another by now.
pub fn expect(path: &Path) {
    let mut files = files();
    if (files.get(path)).is_none_or(|f| !f.reading && f.began.elapsed() >= STALE) {
        begin(&mut files, path, look);
    }
}

/// Have each picture read once more when it's next drawn, and each path looked for: a turn ended,
/// a thread was opened, or a window came to the front, and a file may be there by now.
pub fn look_again() {
    crate::system::lately::forget();
    *LOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// What's known of `path` without asking the disk for more.
pub fn so_far(path: &Path) -> Known {
    files().get(path).map_or(Known::NotYet, |f| f.known)
}

/// Goes up whenever the windows are told that something else is known of a picture.
pub fn news() -> usize {
    NEWS.load(Ordering::Relaxed)
}

/// The picture at `path`, as `stamp` has it, couldn't be drawn for all its header said (it's cut
/// short, or damaged).
pub fn undrawable(path: &Path, stamp: Stamp, cx: &App) {
    let follows = {
        let mut files = files();
        let Some(file) = files
            .get_mut(path)
            .filter(|f| f.stamp == stamp && matches!(f.known, Known::Picture(_)))
        else {
            return;
        };
        file.known = Known::NotAPicture;
        file.news = true;
        !std::mem::replace(&mut file.followed, true)
    };
    if follows {
        follow(path.to_path_buf(), cx);
    }
}

type Look = fn(&Path) -> (Known, Stamp);

/// What's known of `path`, waiting for its first answer until `wait` after it was asked for, and
/// whether the caller has to `follow` it.
fn ask(path: &Path, wait: Duration, look: Look) -> (Known, Stamp, bool) {
    let look_since = *LOOK.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = files();
    // One that's known isn't looked at again for being drawn; one that isn't, by `follow`, or here
    // once that has given up.
    if files.get(path).is_none_or(|f| {
        let due =
            look_since.is_some_and(|at| f.began < at) || !f.followed && unsettled(path, f.known);
        due && !f.reading && f.began.elapsed() >= STALE
    }) {
        begin(&mut files, path, look);
    }
    loop {
        let file = files.get_mut(path).expect("begun above");
        let left = wait.saturating_sub(file.began.elapsed());
        if file.reading && !file.answered && !left.is_zero() {
            files = READ
                .wait_timeout(files, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
            continue;
        }
        let first = !std::mem::replace(&mut file.drawn, true);
        if first && !file.reading {
            // It's drawn right the first time.
            file.news = false;
        }
        let follows = !file.followed && (file.reading || file.news || unsettled(path, file.known));
        file.followed |= follows;
        return (file.known, file.stamp, follows);
    }
}

/// Whether what's known of `path` may still get better by itself.
fn unsettled(path: &Path, known: Known) -> bool {
    match known {
        Known::NotYet => true,
        Known::Picture(_) => false,
        Known::NotAPicture | Known::Missing => crate::mentions::is_image(path),
    }
}

/// Read `path` on a thread of its own, unless one is at it.
fn begin(files: &mut HashMap<PathBuf, File>, path: &Path, look: Look) {
    let file = files.entry(path.to_path_buf()).or_insert_with(|| File {
        known: Known::NotYet,
        stamp: Stamp::default(),
        reading: false,
        answered: false,
        began: Instant::now(),
        news: false,
        drawn: false,
        followed: false,
        done: Vec::new(),
    });
    if file.reading {
        return;
    }
    file.began = Instant::now();
    let path = path.to_path_buf();
    // Without a thread to be had it stays unknown, and is asked for again.
    file.reading = std::thread::Builder::new()
        .name("image-size".into())
        .spawn(move || {
            let (known, stamp) =
                trek_caught::caught(|| look(&path)).unwrap_or((Known::NotAPicture, stamp(&path)));
            let mut files = self::files();
            let Some(file) = files.get_mut(&path) else {
                return;
            };
            // The same writing of it is as `undrawable` as it was.
            let same = stamp.0.is_some() && stamp == file.stamp && file.known != Known::NotYet;
            if !same && (known, stamp) != (file.known, file.stamp) {
                (file.known, file.stamp) = (known, stamp);
                file.news = true;
            }
            (file.reading, file.answered) = (false, true);
            for done in file.done.drain(..) {
                let _ = done.send(());
            }
            READ.notify_all();
        })
        .is_ok();
}

/// See `path` through until it's known to be a picture (or for as long as that's likely), having
/// the windows draw again whenever something else is known of it.
fn follow(path: PathBuf, cx: &App) {
    cx.spawn(async move |cx| {
        let began = cx.background_executor().now();
        let mut pause = FIRST_PAUSE;
        loop {
            let (done, read) = oneshot::channel();
            let (news, reading, more) = {
                let mut files = files();
                let Some(file) = files.get_mut(&path) else {
                    return;
                };
                let waited = cx.background_executor().now().duration_since(began);
                let more = file.reading || unsettled(&path, file.known) && waited < PATIENCE;
                file.followed = more;
                file.done.push(done);
                (std::mem::take(&mut file.news), file.reading, more)
            };
            if news {
                NEWS.fetch_add(1, Ordering::Relaxed);
                cx.update(|cx| cx.refresh_windows());
            }
            if !more {
                return;
            }
            if reading {
                let _ = read.await;
                continue;
            }
            // Something else may have it read meanwhile (`expect`).
            let timer = cx.background_executor().timer(pause);
            tokio::select! {
                _ = read => {}
                _ = timer => {
                    pause = (pause * 2).min(LONGEST_PAUSE);
                    begin(&mut files(), &path, look);
                }
            }
        }
    })
    .detach();
}

/// Read what `path` is, now.
fn look(path: &Path) -> (Known, Stamp) {
    #[cfg(any(test, feature = "test-support"))]
    held::wait(path);
    let stamp = stamp(path);
    let known = match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() => Known::NotAPicture,
        Ok(_) => match header(path) {
            Ok(pixels) => Known::Picture(Header {
                pixels,
                density: crate::note_images::density(path),
            }),
            Err(image::ImageError::IoError(e)) => failed(e.kind()),
            Err(_) => Known::NotAPicture,
        },
        Err(e) => failed(e.kind()),
    };
    (known, stamp)
}

/// What a file that couldn't be read is. Only one that was read, or may not be, is no picture: a
/// disk that failed to answer says nothing about it.
fn failed(kind: ErrorKind) -> Known {
    match kind {
        ErrorKind::NotFound | ErrorKind::NotADirectory => Known::Missing,
        ErrorKind::UnexpectedEof | ErrorKind::PermissionDenied | ErrorKind::InvalidData => {
            Known::NotAPicture
        }
        _ => Known::NotYet,
    }
}

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok();
    Stamp(meta.and_then(|m| Some((m.modified().ok()?, m.len()))))
}

fn header(path: &Path) -> image::ImageResult<(u32, u32)> {
    image::ImageReader::open(path)?
        .with_guessed_format()?
        .into_dimensions()
}

/// A picture's width and height, read from the file now: not while drawing.
pub fn pixels_now(path: &Path) -> Option<(u32, u32)> {
    header(path).ok()
}

/// Files a test has the disk take its time over.
#[cfg(any(test, feature = "test-support"))]
pub mod held {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub fn hold(path: &Path) {
        HELD.lock().unwrap().push(path.to_path_buf());
    }

    pub fn release(path: &Path) {
        HELD.lock().unwrap().retain(|p| p != path);
    }

    pub(crate) fn is(path: &Path) -> bool {
        HELD.lock().unwrap().iter().any(|p| p == path)
    }

    pub(crate) fn wait(path: &Path) {
        while is(path) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Header, Known, Look, Stamp, ask, begin, failed, files, look};
    use std::io::ErrorKind;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    const SHORT: Duration = Duration::from_millis(20);
    const LONG: Duration = Duration::from_secs(10);

    fn picture(w: u32, h: u32) -> Known {
        Known::Picture(Header {
            pixels: (w, h),
            density: 1.,
        })
    }

    fn slow(_: &Path) -> (Known, Stamp) {
        std::thread::sleep(Duration::from_millis(400));
        (picture(40, 30), Stamp::default())
    }

    fn quick(_: &Path) -> (Known, Stamp) {
        (picture(8, 6), Stamp::default())
    }

    fn asked(path: &Path, wait: Duration, look: Look) -> Known {
        ask(path, wait, look).0
    }

    /// A file that takes its time doesn't hold the caller (drawing), and isn't called anything
    /// until the read ends; the one who asked first is told to follow it.
    #[test]
    fn a_slow_file_does_not_hold_the_caller() {
        let path = Path::new("/trek-test/pixels/slow.png");
        let began = Instant::now();
        let (known, _, follows) = ask(path, SHORT, slow);
        assert_eq!((known, follows), (Known::NotYet, true));
        let (known, _, follows) = ask(path, SHORT, slow);
        assert_eq!((known, follows), (Known::NotYet, false), "one is at it");
        assert!(
            began.elapsed() < Duration::from_millis(300),
            "{:?}",
            began.elapsed()
        );
        // As long as it takes: whoever asks second waits for the same read.
        assert_eq!(asked(path, LONG, slow), picture(40, 30));
        let again = Instant::now();
        assert_eq!(asked(path, SHORT, slow), picture(40, 30));
        assert!(again.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn a_quick_file_answers_at_once_whoever_asks() {
        let path = Path::new("/trek-test/pixels/quick.png");
        begin(&mut files(), path, quick);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    let (known, _, follows) = ask(path, LONG, quick);
                    assert_eq!((known, follows), (picture(8, 6), false));
                });
            }
        });
    }

    #[test]
    fn drawing_again_never_reads_again() {
        static LOOKS: AtomicUsize = AtomicUsize::new(0);
        fn counted(path: &Path) -> (Known, Stamp) {
            LOOKS.fetch_add(1, Ordering::Relaxed);
            match path.ends_with("gone.png") {
                true => (Known::Missing, Stamp::default()),
                false => quick(path),
            }
        }
        for name in ["good.png", "gone.png"] {
            let path = Path::new("/trek-test/again").join(name);
            LOOKS.store(0, Ordering::Relaxed);
            let first = ask(&path, LONG, counted);
            // The one that's gone is to be followed, by its first asker alone.
            assert_eq!(first.2, name == "gone.png");
            for _ in 0..100 {
                assert_eq!(ask(&path, LONG, counted), (first.0, first.1, false));
            }
            assert_eq!(LOOKS.load(Ordering::Relaxed), 1, "{name}");
        }
    }

    #[test]
    fn only_what_was_read_is_called_no_picture() {
        let dir = std::env::temp_dir().join(format!("trek-size-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("folder.png")).unwrap();
        let at = |name: &str| dir.join(name);
        std::fs::write(at("words.png"), b"not a picture").unwrap();
        std::fs::write(at("empty.png"), b"").unwrap();
        image::RgbImage::new(4, 2).save(at("good.png")).unwrap();
        let known = |name: &str| look(&at(name)).0;
        assert_eq!(known("good.png"), picture(4, 2));
        assert_eq!(known("words.png"), Known::NotAPicture);
        assert_eq!(known("empty.png"), Known::NotAPicture);
        assert_eq!(known("folder.png"), Known::NotAPicture);
        assert_eq!(known("gone.png"), Known::Missing);
        assert_eq!(known("words.png/in.png"), Known::Missing);
        for disk in [
            ErrorKind::TimedOut,
            ErrorKind::Interrupted,
            ErrorKind::Other,
        ] {
            assert_eq!(failed(disk), Known::NotYet, "{disk:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
