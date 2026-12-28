//! The ad blocker is built in a process of its own, so what a build takes never lands in Trek's
//! memory, where the allocator kept hundreds of megabytes of it (`browser_adblock::build`).
//! This counts the bytes this process allocates while a build is prepared and opened, with the
//! real executable as the helper. One test: another beside it would be counted too.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use trek_app::panels::browser_adblock::{build, engine, lists};

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn took(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PEAK.fetch_max(live, Ordering::Relaxed);
}

// SAFETY: the system's allocator, counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        took(layout.size());
        // SAFETY: the caller's.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller's.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most bytes `work` had allocated at once, over what there was before it.
fn peak<T>(work: impl FnOnce() -> T) -> (T, usize) {
    let before = LIVE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let done = work();
    (done, PEAK.load(Ordering::Relaxed).saturating_sub(before))
}

/// A data folder with one made-up list of 30,000 filters.
fn folder(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("trek-blocker-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut text = String::new();
    for i in 0..15_000 {
        let _ = writeln!(text, "||ads{i}.example^$third-party");
        let _ = writeln!(text, "site{i}.example##.promo-{i}");
    }
    let path = lists::path(&base, &lists::DEFAULTS[0]);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    base
}

/// The engine as Trek gets it: prepared (by `helper`), then opened.
fn built(base: &Path, helper: Option<PathBuf>) -> (adblock::Engine, engine::Stats) {
    let keys = build::keys(base, "").unwrap();
    let stats = trek_core::runtime()
        .block_on(build::prepare(base, "", keys, false, helper))
        .unwrap();
    (build::open(base, keys).unwrap(), stats)
}

#[test]
fn a_build_of_the_ad_blocker_stays_out_of_trek_s_memory() {
    let trek = PathBuf::from(env!("CARGO_BIN_EXE_trek"));
    // Trek's runtime and an engine's own fixed parts are there before anything is counted.
    drop(built(&folder("first"), None));

    let base = folder("helper");
    let ((engine, stats), with_helper) = peak(|| built(&base, Some(trek)));
    assert_eq!(
        (stats.lists, stats.network, stats.webkit_lists),
        (1, 15_000, usize::from(build::WEBKIT))
    );
    let page = engine::page(&engine, "https://site7.example/");
    assert!(page.hide.contains(&".promo-7".to_string()), "{page:?}");
    drop(engine);

    // The same build in this process: what the helper keeps out.
    let own = folder("own");
    let (here, without) = peak(|| built(&own, None));
    drop(here);
    println!("peak: {with_helper} bytes with the helper, {without} without");
    assert!(
        with_helper * 4 < without,
        "a build took {with_helper} bytes of Trek's memory ({without} when made in it)"
    );

    // The lists as they were: nothing is made again, with a helper or without one.
    let (again, unchanged) = peak(|| built(&base, None));
    drop(again);
    assert!(
        unchanged <= with_helper + with_helper / 4,
        "unchanged lists took {unchanged} bytes ({with_helper} for a build)"
    );
    for name in ["first", "helper", "own"] {
        let _ = std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("trek-blocker-{}-{name}", std::process::id())),
        );
    }
}
