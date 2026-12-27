//! A real crash gives a minidump, as Trek's crash reporter takes one (`trek_telemetry::crashes`):
//! this program starts itself as an app, which starts itself as its reporter, is left alone until
//! the reporter sleeps, and then crashes. It has no test harness, since the reporter is the same
//! executable started again.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const NAME: &str = "a_crash_long_after_the_start_gives_a_minidump_at_once";
const REPORTER: &str = "TREK_TEST_CRASH_REPORTER";
/// The folder the app crashes in: set in the app and its reporter.
const FOLDER: &str = "TREK_TEST_CRASH_FOLDER";
/// Past the time a reporter looks often after it was last spoken to (vendor/minidumper).
const ALONE: Duration = Duration::from_secs(4);

fn main() {
    if let Some(folder) = std::env::var_os(FOLDER) {
        return app_or_reporter(PathBuf::from(folder));
    }
    // cargo-nextest asks what there is, and cargo's own run may name a test that isn't this one.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--list") {
        if !args.iter().any(|a| a == "--ignored") {
            println!("{NAME}: test");
        }
        return;
    }
    let wanted: Vec<&String> = (args.iter())
        // Not an option, nor an option's number (`--test-threads 1`).
        .filter(|a| !a.starts_with('-') && a.parse::<u32>().is_err())
        .collect();
    if !wanted.is_empty() && !wanted.iter().any(|w| NAME.contains(w.as_str())) {
        return;
    }
    crash_and_look();
    println!("test {NAME} ... ok");
}

fn app_or_reporter(folder: PathBuf) {
    let dumped = folder.join("dumped");
    let reporter = minidumper_child::MinidumperChild::new()
        .with_server_env_var(REPORTER.into())
        .with_crashes_dir(folder.join("dumps"))
        // A busy test machine may take long to start a process.
        .with_client_connect_timeout(Duration::from_secs(60))
        .on_minidump(move |dump, _| {
            // Whole before it's there to be seen.
            let part = dumped.with_extension("part");
            std::fs::write(&part, dump).unwrap();
            std::fs::rename(&part, &dumped).unwrap();
        });
    // Only the app comes back from this.
    let _reporter = reporter.spawn().expect("the crash reporter starts");
    std::thread::sleep(ALONE);
    std::fs::write(folder.join("crashing"), "").unwrap();
    // SAFETY: none: writing where nothing is mapped is the crash.
    unsafe { std::ptr::without_provenance_mut::<u32>(16).write_volatile(1) };
    unreachable!("the write crashes");
}

fn crash_and_look() {
    let folder = std::env::temp_dir().join(format!("trek-crash-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut app = Command::new(std::env::current_exe().unwrap())
        .env(FOLDER, &folder)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let status = app.wait().unwrap();
    assert!(!status.success(), "it crashed: {status}");
    let dumped = folder.join("dumped");
    let began = Instant::now();
    while !dumped.exists() && began.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let dump = std::fs::read(&dumped).expect("the reporter wrote a minidump");
    let at = |name: &str| -> SystemTime {
        let file = std::fs::metadata(folder.join(name)).unwrap();
        file.modified().unwrap()
    };
    let took = at("dumped").duration_since(at("crashing")).unwrap();
    println!(
        "a minidump of {} bytes, {took:?} after the crash",
        dump.len()
    );
    let read = minidump::Minidump::read(dump).expect("a minidump");
    read.get_stream::<minidump::MinidumpException>()
        .expect("it says what crashed");
    // On macOS the app gives up on it after 5 seconds; elsewhere it waits for as long as it takes.
    if cfg!(target_os = "macos") {
        assert!(took < Duration::from_secs(5), "{took:?} after the crash");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
