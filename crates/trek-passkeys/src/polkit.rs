//! Asking that it's the user, on Linux: polkit has the desktop's own agent ask for the password, in
//! a window of the desktop's, and says only whether it was right.
//!
//! The `.deb` brings an action of Trek's own (`script/linux/dev.trek.Trek.policy`), which asks for the
//! user's own password and says what for. An AppImage or a tarball can't put one in place, so there
//! it is the action `pkexec` asks by, which every polkit has and which takes an administrator's
//! password (the user's own, where they are one).
//!
//! A computer can be set up to say yes to an action without asking anyone. That tells Trek nothing of
//! who is there, so it counts as no.
//!
//! It confirms and nothing else: Trek makes no passkeys on Linux.

use crate::keys::{Authenticator, KeyError, NewKey};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use trek_i18n::{Said, said};

/// Trek's own action, and the one every polkit has.
const ACTIONS: [&str; 2] = ["dev.trek.Trek.confirm", "org.freedesktop.policykit.exec"];

/// Where the system's own programs are: folders only an administrator writes to (the last is
/// NixOS's). Never the user's `PATH`, which any program of theirs can put one of its own on.
const SYSTEM: [&str; 3] = ["/usr/bin", "/bin", "/run/current-system/sw/bin"];

/// Whether what polkit asks for here is an administrator's password, as last found.
static ADMINS: AtomicBool = AtomicBool::new(false);

/// When asking last found nothing to ask with. polkit says so only once asked, so for a while after
/// Trek takes it as so.
static NOTHING_ASKS: Mutex<Option<Instant>> = Mutex::new(None);
const TRIED_AGAIN: Duration = Duration::from_secs(120);

fn nothing_asks() -> std::sync::MutexGuard<'static, Option<Instant>> {
    NOTHING_ASKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether it's an administrator's password the user is asked for here (no action of Trek's own is
/// installed), as far as Trek has found.
pub fn asks_an_administrator() -> bool {
    ADMINS.load(Ordering::Relaxed)
}

/// Why Trek can't ask, when it just tried and the desktop had nothing to ask with.
pub fn found_nothing_to_ask_with() -> Option<Said> {
    let lately = nothing_asks().is_some_and(|at| at.elapsed() < TRIED_AGAIN);
    lately.then(|| said!("passwords-no-agent"))
}

pub struct Polkit;

impl Authenticator for Polkit {
    fn create(&self, _: &str) -> Result<NewKey, KeyError> {
        Err(KeyError::Failed("Trek makes no passkeys on Linux".into()))
    }

    fn sign(&self, _: &str, _: &[u8], _: &str) -> Result<Vec<u8>, KeyError> {
        Err(KeyError::Failed("Trek makes no passkeys on Linux".into()))
    }

    fn forget(&self, _: &str) {}

    /// The reason isn't shown: polkit takes no words from a program that isn't an administrator's,
    /// so a page's or an agent's can't get into the window either.
    fn verify(&self, _reason: &str) -> Result<(), KeyError> {
        let tools = Tools::here().map_err(KeyError::Failed)?;
        let action = tools.asks().map_err(KeyError::Failed)?;
        let answer = tools.check(action, true);
        *nothing_asks() = (answer == Some(2)).then(Instant::now);
        answered(answer)
    }
}

/// Whether Trek can ask here at all: why not, in words that follow "Trek can't confirm it's you:".
/// Nothing is put on the screen, so a desktop with nothing to ask with is found out only by asking
/// (`found_nothing_to_ask_with`).
pub fn can_ask() -> Result<(), Said> {
    if let Some(why) = found_nothing_to_ask_with() {
        return Err(why);
    }
    Tools::here()?.asks().map(|_| ())
}

/// polkit's own programs.
struct Tools {
    check: PathBuf,
    action: PathBuf,
}

impl Tools {
    fn here() -> Result<Tools, Said> {
        let find = |name: &str| {
            let mut paths = SYSTEM.iter().map(|dir| Path::new(dir).join(name));
            paths
                .find(|p| p.is_file())
                .ok_or_else(|| said!("passwords-no-polkit"))
        };
        Ok(Tools {
            check: find("pkcheck")?,
            action: find("pkaction")?,
        })
    }

    /// The first of `ACTIONS` this computer knows, if it asks the user about it.
    fn asks(&self) -> Result<&'static str, Said> {
        let known = |id: &&str| run(&self.action, &["--action-id", id]) == Some(0);
        let action = ACTIONS
            .into_iter()
            .find(known)
            .ok_or_else(|| said!("passwords-no-polkit"))?;
        ADMINS.store(action != ACTIONS[0], Ordering::Relaxed);
        would_ask(self.check(action, false)).map(|()| action)
    }

    /// `pkcheck`'s answer about this process for `action`, having the user asked or not.
    fn check(&self, action: &str, ask: bool) -> Option<i32> {
        let this = std::process::id().to_string();
        let mut args = vec!["--action-id", action, "--process", this.as_str()];
        if ask {
            args.push("--allow-user-interaction");
        }
        run(&self.check, &args)
    }
}

/// How `program` ended, with nothing of it shown. The path is the system's, never a page's.
fn run(program: &Path, args: &[&str]) -> Option<i32> {
    trek_core::procs::command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()
        .and_then(|s| s.code())
}

/// What `pkcheck` says without asking anyone (its manual, "Return value"): 0 is yes already, 1 is
/// never, 2 is that the user has to be asked.
fn would_ask(code: Option<i32>) -> Result<(), Said> {
    match code {
        Some(2) => Ok(()),
        Some(0) => Err(said!("passwords-never-asks")),
        Some(1) => Err(said!("passwords-may-not-ask")),
        _ => Err(said!("passwords-polkit-silent")),
    }
}

/// What it says once the user was asked: 0 is the right password; 1 is wrong ones, 3 the window
/// closed; 2 is that nothing was there to ask with.
fn answered(code: Option<i32>) -> Result<(), KeyError> {
    match code {
        Some(0) => Ok(()),
        Some(1 | 3) => Err(KeyError::Cancelled),
        Some(2) => Err(KeyError::Failed(said!("passwords-no-agent"))),
        _ => Err(KeyError::Failed(said!("passwords-polkit-silent"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_password_the_user_gave_is_a_yes() {
        assert_eq!(answered(Some(0)), Ok(()));
        for no in [1, 3] {
            assert_eq!(answered(Some(no)), Err(KeyError::Cancelled));
        }
        assert_eq!(
            answered(Some(2)),
            Err(KeyError::Failed(said!("passwords-no-agent")))
        );
        // An error of polkit's, and one a signal ended.
        for broken in [Some(127), None] {
            assert!(matches!(answered(broken), Err(KeyError::Failed(_))));
        }
    }

    #[test]
    fn a_computer_that_says_yes_unasked_confirms_nobody() {
        assert_eq!(would_ask(Some(2)), Ok(()));
        assert_eq!(would_ask(Some(0)), Err(said!("passwords-never-asks")));
        for no in [Some(1), Some(127), None] {
            assert!(would_ask(no).is_err());
        }
    }

    /// Stand-ins for polkit's programs, in a folder of the test's own: `pkaction` knows `known`,
    /// and `pkcheck` answers `unasked`, or `asked` when it may put up the window.
    fn tools(dir: &Path, known: &str, unasked: i32, asked: i32) -> Tools {
        use std::os::unix::fs::PermissionsExt as _;
        let write = |name: &str, text: String| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        Tools {
            action: write("pkaction", format!("#!/bin/sh\n[ \"$2\" = \"{known}\" ]\n")),
            check: write(
                "pkcheck",
                format!(
                    "#!/bin/sh\n[ \"$2\" = \"{known}\" ] || exit 127\ncase \"$*\" in *--allow-user-interaction*) exit {asked};; esac\nexit {unasked}\n"
                ),
            ),
        }
    }

    #[test]
    fn it_asks_by_treks_own_action_or_the_one_every_polkit_has() {
        let dir = std::env::temp_dir().join(format!("trek-polkit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for action in ACTIONS {
            let t = tools(&dir, action, 2, 0);
            assert_eq!(t.asks(), Ok(action));
            assert_eq!(answered(t.check(action, true)), Ok(()));
        }
        assert_eq!(
            tools(&dir, "someone.elses", 2, 0).asks(),
            Err(said!("passwords-no-polkit"))
        );
        assert_eq!(
            tools(&dir, ACTIONS[0], 0, 0).asks(),
            Err(said!("passwords-never-asks"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
