//! Trek's side of its helper, Trek Bots.app (`trek_apple`, docs/ground-worker.md): one request,
//! written to the helper over a socket only it and Trek hold, and one answer back.
//!
//! A test or capture build never starts the helper: it asks the stand-in store instead
//! ([`stand_in`]), so nothing there can reach a real calendar, contact, reminder or message.

use trek_apple::{Failure, Outcome, Part, Request};

/// The stand-in for Apple's apps in test and capture builds.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub mod stand_in {
    use std::sync::{Mutex, MutexGuard};
    pub use trek_apple::stand_in::{Store, calendar};

    static STORE: Mutex<Option<Store>> = Mutex::new(None);

    fn lock() -> MutexGuard<'static, Option<Store>> {
        STORE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Put `store` in place of Apple's apps, on any system. `None` takes it away.
    pub fn set(store: Option<Store>) {
        *lock() = store;
    }

    /// Whether one is in place.
    pub fn is_set() -> bool {
        lock().is_some()
    }

    /// Look at the store, or change it. One is put there if there's none.
    pub fn with<T>(f: impl FnOnce(&mut Store) -> T) -> T {
        f(lock().get_or_insert_with(Store::default))
    }
}

/// Whether a bot can be given Apple's apps here: on a Mac (or with a stand-in for them).
pub fn available() -> bool {
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    {
        stand_in::is_set()
    }
    #[cfg(not(any(test, feature = "test-support", feature = "shots")))]
    {
        cfg!(target_os = "macos")
    }
}

/// Ask for `request` and wait for the answer. Blocking: never on the main thread.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn ask(request: Request) -> Outcome {
    match stand_in::is_set() {
        true => stand_in::with(|s| s.answer(request)),
        false => Err(Failure::NotTrek),
    }
}

/// Ask for `request` and wait for the answer. Blocking: never on the main thread.
#[cfg(not(any(test, feature = "test-support", feature = "shots")))]
pub fn ask(request: Request) -> Outcome {
    #[cfg(target_os = "macos")]
    {
        helper::ask(&request)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = request;
        Err(Failure::NotTrek)
    }
}

/// The page of System Settings where the owner lets Trek Bots use `part`.
pub fn settings_page(part: Part) -> String {
    let pane = match part {
        Part::Contacts => "Privacy_Contacts",
        Part::Calendar => "Privacy_Calendars",
        Part::Reminders => "Privacy_Reminders",
        Part::Messages => "Privacy_Automation",
    };
    format!("x-apple.systempreferences:com.apple.preference.security?{pane}")
}

#[cfg(target_os = "macos")]
#[cfg_attr(
    any(test, feature = "test-support", feature = "shots"),
    allow(dead_code)
)]
mod helper {
    use super::{Failure, Outcome, Request};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    /// How long a request gets, and one that waits on macOS's own prompt.
    const WAIT: Duration = Duration::from_secs(60);
    const WAIT_FOR_OWNER: Duration = Duration::from_secs(6 * 60);
    /// The most an answer may hold.
    const LONGEST: u64 = 8 * 1024 * 1024;

    /// The helper inside this Trek's bundle.
    fn binary() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let contents = exe.parent()?.parent()?;
        let bin = contents
            .join("Helpers")
            .join(trek_apple::BUNDLE)
            .join("Contents/MacOS")
            .join(trek_apple::EXECUTABLE);
        bin.is_file().then_some(bin)
    }

    pub fn ask(request: &Request) -> Outcome {
        // What macOS allows is for the owner's Trek, which asks them. One started on a folder made
        // up for it, by an agent's shell say, has nobody to ask.
        if !trek_core::paths::owners_own() {
            return Err(Failure::OtherFolder);
        }
        // A build run outside its bundle has no helper, as one that isn't signed has none that
        // answers.
        let bin = binary().ok_or(Failure::NotTrek)?;
        run(
            Command::new(bin), // spawn: Trek's own helper, with none of Trek's environment
            request,
            match request {
                Request::Ask { .. } => WAIT_FOR_OWNER,
                _ => WAIT,
            },
        )
    }

    fn run(mut command: Command, request: &Request, wait: Duration) -> Outcome {
        let other = |e: std::io::Error| Failure::Other(e.to_string());
        let (mut ours, theirs) = UnixStream::pair().map_err(other)?;
        ours.set_read_timeout(Some(wait)).map_err(other)?;
        let mut child = command
            .env_clear()
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(other)?;
        // The child has its end, and `command` still holds a copy: the last of it has to go, or a
        // helper that died would never be seen to.
        drop(command);
        let answer = (|| {
            let mut line = serde_json::to_string(request).unwrap_or_default();
            line.push('\n');
            ours.write_all(line.as_bytes()).map_err(other)?;
            let mut said = String::new();
            BufReader::new(Read::by_ref(&mut ours).take(LONGEST))
                .read_line(&mut said)
                .map_err(|e| match e.kind() {
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => Failure::Late,
                    _ => other(e),
                })?;
            serde_json::from_str::<Outcome>(&said).map_err(|_| Failure::Stopped)?
        })();
        // It has answered and is on its way out, or it's stuck.
        let _ = child.kill();
        let _ = child.wait();
        answer
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use trek_apple::{Answer, Permission, Permissions};

        fn stand_in(script: &str) -> Command {
            let mut c = Command::new("/bin/sh"); // spawn: a stand-in helper for this test
            c.args(["-c", script]);
            c
        }

        #[test]
        fn one_request_goes_over_and_one_answer_comes_back() {
            let said = serde_json::to_string(&Outcome::Ok(Answer::Permissions(Permissions::all(
                Permission::Denied,
            ))))
            .unwrap();
            // It answers on the socket it was given as its input, only once asked.
            let script = format!(
                r#"IFS= read -r line; case "$line" in *permissions*) printf '%s\n' '{said}' >&0;; esac"#
            );
            let got = run(stand_in(&script), &Request::Permissions, WAIT);
            assert_eq!(
                got,
                Ok(Answer::Permissions(Permissions::all(Permission::Denied)))
            );
        }

        #[test]
        fn one_that_dies_or_hangs_is_an_answer_too() {
            let died = run(stand_in("exit 1"), &Request::Permissions, WAIT);
            assert!(
                matches!(died, Err(Failure::Stopped | Failure::Other(_))),
                "{died:?}"
            );
            let stuck = run(
                stand_in("exec sleep 60"),
                &Request::Permissions,
                Duration::from_millis(200),
            );
            assert_eq!(stuck, Err(Failure::Late));
        }
    }
}
