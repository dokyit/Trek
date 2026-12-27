//! Built-in updater: check the release feed, download in the background, verify (SHA-256 +
//! minisign), unpack and inspect the new bundle, then swap it in place of the running one — on
//! "Restart to update" or when Trek quits, never during an agent turn.
//!
//! Manifest (`{channel}.json`, an asset on the channel's GitHub release):
//! ```json
//! { "version": "0.2.0", "notes": "…", "pub_date": "2026-10-01T00:00:00Z",
//!   "platforms": { "darwin-aarch64": { "url": "…/Trek-0.2.0-darwin-aarch64.app.tar.gz",
//!                                      "sha256": "…", "signature": "<minisign .minisig file>" } } }
//! ```
//! The signature's trusted comment is `Trek <version> <platform> built=<seconds>`; it must name the version the
//! manifest offers, so an older signed archive can't be served as a newer one.
//!
//! Channels on GitHub Releases (see docs/RELEASING.md): stable is the latest non-prerelease
//! release (`releases/latest/download/stable.json`); beta and nightly are prereleases under the
//! fixed tags `beta` and `nightly`, whose assets are replaced on every publish
//! (`releases/download/beta/beta.json`). Beta also sees stable releases, nightly sees both; a
//! version a channel doesn't carry (by its pre-release, `changelog::channel_of`) is never offered
//! on it, whichever feed has it.
//!
//! Linux (`linux::`): the artifact (`linux-x86_64`, `linux-aarch64`) is the AppImage itself, which
//! replaces itself; a `.deb` or the tarball doesn't update itself, and says so.
//!
//! Windows: the artifact (`windows-x86_64`) is a flat zip of `TREK_FILES`, and Trek is installed
//! as the folder holding them. Trek can't replace the folder it runs from, so `install` only gets
//! the staged copy ready and `trek-update.exe` (crates/trek-update) swaps it in once Trek has quit.
//!
//! macOS reads an app's privacy permissions (Accessibility, Screen Recording) through the file it
//! runs from. The swap here is a rename, which the kernel follows, and Trek quits right after; but
//! a bundle replaced or deleted by hand under a running Trek (`script/bundle.sh --install`, an
//! `rm -rf` and a copy) leaves that Trek refused every permission until it restarts, while System
//! Settings still shows them allowed. `replaced_on_disk` tells the permission rows, which then
//! offer "Restart Trek" (`restart`) in place of the pane.

use crate::settings::{Channel, Updates};
use anyhow::{Context as _, Result, anyhow, bail};
use futures::StreamExt;
use serde::Deserialize;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use trek_i18n::{Said, said};

/// Where official releases are published.
pub const OFFICIAL_FEED: &str = "https://github.com/dokyit/Trek/releases";

/// The release signing key (minisign) every build from this repository trusts. Forks that publish
/// their own releases build with `TREK_UPDATE_PUBKEY=<base64 key line>`.
const EMBEDDED_PUBLIC_KEY: &str = include_str!("../../../assets/update/minisign.pub");

pub fn public_key() -> &'static str {
    match option_env!("TREK_UPDATE_PUBKEY").map(str::trim) {
        Some(k) if !k.is_empty() => k,
        _ => key_line(EMBEDDED_PUBLIC_KEY),
    }
}

/// The base64 line of a `minisign.pub` file (skipping its comment), or the input if it's bare.
fn key_line(file: &str) -> &str {
    file.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("untrusted comment:"))
        .unwrap_or("")
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub pub_date: String,
    pub platforms: HashMap<String, Artifact>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Artifact {
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub signature: String,
}

#[derive(Debug, Clone)]
pub struct AvailableUpdate {
    pub version: semver::Version,
    /// When its code was committed, from its signature's trusted comment (`Build`).
    pub built: Option<i64>,
    pub notes: String,
    pub pub_date: String,
    pub artifact: Artifact,
}

impl AvailableUpdate {
    pub fn build(&self) -> Build {
        Build {
            version: self.version.clone(),
            built: self.built,
        }
    }
}

/// The manifest's name for the build this Trek should update to: its own architecture's, so each
/// Mac gets its own. An Intel build under Rosetta asks for the Apple-silicon one, and moves to it
/// with its next update.
pub fn platform_key() -> String {
    platform_key_for(
        std::env::consts::OS,
        std::env::consts::ARCH,
        under_rosetta(),
    )
}

fn platform_key_for(os: &str, arch: &str, rosetta: bool) -> String {
    let os = match os {
        "macos" => "darwin",
        other => other,
    };
    let arch = if rosetta { "aarch64" } else { arch };
    format!("{os}-{arch}")
}

/// Whether macOS is translating this Intel build on an Apple-silicon Mac.
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
fn under_rosetta() -> bool {
    let mut translated: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    // SAFETY: the name is a C string and the out pointers are valid for the sizes given. An Intel
    // Mac, which has no such name, fails the call.
    let result = unsafe {
        libc::sysctlbyname(
            c"sysctl.proc_translated".as_ptr(),
            (&raw mut translated).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    result == 0 && translated == 1
}

/// A build that isn't for Intel Macs never runs under Rosetta.
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
fn under_rosetta() -> bool {
    false
}

pub fn current_version() -> semver::Version {
    semver::Version::parse(crate::VERSION).expect("valid crate version")
}

/// When the code this Trek was built from was committed, in Unix seconds: `TREK_BUILT`, which the
/// release scripts compile in (script/lib/built.sh). None in a build that isn't a release's.
pub fn built() -> Option<i64> {
    built_from(option_env!("TREK_BUILT"))
}

fn built_from(value: Option<&str>) -> Option<i64> {
    value?.trim().parse().ok().filter(|&s: &i64| s > 0)
}

/// A release as the updater orders them (`Build::newer_than`): its version and, once releases
/// record it, when the code it was built from was committed.
///
/// Versions alone can't order releases of different channels: a nightly's pre-release
/// (`nightly.20261211`) sorts after every beta of its version (`beta.2`), so a nightly user was
/// never offered a beta cut later the same day, and a beta could be offered a nightly older than
/// itself. What a release contains orders them: a release's minisign trusted comment carries the
/// commit time as `built=<seconds>` (signed, like the version it names, so a manifest can't claim
/// an old archive is new), and each Trek has its own compiled in (`built`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub version: semver::Version,
    /// When the code it was built from was committed (Unix seconds); None for a release from
    /// before this was recorded, or a build that isn't a release.
    pub built: Option<i64>,
}

impl From<semver::Version> for Build {
    fn from(version: semver::Version) -> Self {
        Build {
            version,
            built: None,
        }
    }
}

impl Build {
    /// Whether this release brings more than `other`: built from later code when both say when
    /// theirs was committed; the version when they were built from the same code (a beta's
    /// commit released as stable) or either doesn't say. A release that doesn't say is from
    /// before releases did, so never newer than one that does.
    pub fn newer_than(&self, other: &Build) -> bool {
        match (self.built, other.built) {
            (Some(a), Some(b)) if a != b => a > b,
            (None, Some(_)) => false,
            _ => self.version > other.version,
        }
    }
}

/// This Trek, as the updater orders it.
pub fn this_build() -> Build {
    Build {
        version: current_version(),
        built: built(),
    }
}

/// The installed Trek of `version` (one updated while it's closed, `closed`): what's compiled in
/// here says when it was built only if it's this very version.
pub fn build_of(version: &semver::Version) -> Build {
    let this = this_build();
    if this.version == *version {
        this
    } else {
        version.clone().into()
    }
}

/// `built=<seconds>` in a release signature's trusted comment, if it has one.
fn built_in_comment(comment: &str) -> Option<i64> {
    comment
        .split_whitespace()
        .find_map(|w| w.strip_prefix("built="))
        .and_then(|s| built_from(Some(s)))
}

/// `built_in_comment` of a minisign signature file's text (not verified here: `download` checks
/// the signature, and that it says the same).
fn built_in_signature(text: &str) -> Option<i64> {
    let sig = minisign_verify::Signature::decode(text.trim()).ok()?;
    built_in_comment(&sig.trusted_comment())
}

/// Why this copy of Trek can't replace itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    /// Not a release: `cargo run`, or a bundle built locally with `script/bundle.sh`. Rebuilding
    /// is the update; a published release would replace the newer code it was built from.
    DevBuild,
    /// macOS runs a quarantined app from a read-only copy until it's moved out of Downloads.
    Translocated,
    /// Trek can't write where it's installed (a standard account with Trek in /Applications, a
    /// copy an administrator installed): an update could be downloaded but never installed.
    ReadOnlyLocation,
    /// Windows: Trek is in Program Files (or WindowsApps), which only an administrator changes.
    ProtectedFolder,
    /// Windows: Trek's folder holds more than Trek (it was unzipped straight into Downloads, say).
    /// An update replaces the whole folder, so it never happens there.
    SharedFolder,
    /// Windows: Trek's folder is a link (a junction or symlink) to another folder. An update
    /// would replace the link and not the folder behind it, so it never happens there.
    LinkedFolder,
    /// Windows: Trek is in a folder Windows's ransomware protection (Defender's Controlled folder
    /// access) guards. Defender lets only programs it trusts write there and judges each one on
    /// its own, so the `trek-update.exe` an update brings is turned away even when Trek isn't.
    GuardedFolder(KnownFolder),
    /// Linux: a package manager installed Trek (the `.deb`), and Trek never writes over what it
    /// installed: the next version is the next package.
    Packaged,
    /// Linux: the tarball, which nothing updates; the AppImage updates itself.
    NotAppImage,
}

impl Blocker {
    pub fn message(self) -> Said {
        self.cause().and(" ", self.advice())
    }

    /// What the user can do about it.
    fn advice(self) -> Said {
        match self {
            Blocker::DevBuild => said!("blocker-dev-do"),
            Blocker::Translocated => said!("blocker-translocated-do"),
            Blocker::ReadOnlyLocation => said!("blocker-read-only-do"),
            Blocker::ProtectedFolder => said!("blocker-protected-do"),
            Blocker::SharedFolder => said!("blocker-shared-do"),
            Blocker::LinkedFolder => said!("blocker-linked-do"),
            Blocker::GuardedFolder(_) => guarded_advice(
                std::env::var_os("USERPROFILE")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .as_deref(),
            ),
            Blocker::Packaged => said!("blocker-package-do"),
            Blocker::NotAppImage => said!("blocker-tarball-do"),
        }
    }

    /// Linux's `.deb` and tarball: Trek can't replace itself there, but it still looks for a newer
    /// version and says where to download it (`out_message`, `download_page`). Nothing downloads.
    pub fn notify_only(self) -> bool {
        matches!(self, Blocker::Packaged | Blocker::NotAppImage)
    }

    /// What a copy that only notifies (`notify_only`) says when `version` is out.
    pub fn out_message(self, version: &str) -> Said {
        match self {
            Blocker::Packaged => said!("blocker-package-out", version = version),
            _ => said!("blocker-tarball-out", version = version),
        }
    }

    /// Why Trek can't update itself, without what to do about it: `message`'s first sentence,
    /// for where Trek offers to do the moving itself (`movable`) and the advice would contradict
    /// the button.
    pub fn cause(self) -> Said {
        match self {
            Blocker::DevBuild => said!("blocker-dev"),
            Blocker::Translocated => said!("blocker-translocated"),
            Blocker::ReadOnlyLocation => said!("blocker-read-only"),
            Blocker::ProtectedFolder => said!("blocker-protected"),
            Blocker::SharedFolder => said!("blocker-shared"),
            Blocker::LinkedFolder => said!("blocker-linked"),
            Blocker::GuardedFolder(folder) => said!("blocker-guarded", guarded = folder.said()),
            Blocker::Packaged => said!("blocker-package"),
            Blocker::NotAppImage => said!("blocker-tarball"),
        }
    }

    /// Decided by whether Windows let Trek write just now, which can change while Trek runs: a
    /// check the user asks for asks again (`blocker_now`). The rest are where Trek is, which
    /// doesn't.
    pub fn may_pass(self) -> bool {
        matches!(self, Blocker::ReadOnlyLocation | Blocker::GuardedFolder(_))
    }

    /// Trek can leave the place it's in (`relocate`), on Windows: it copies its own files, which
    /// takes reading from where it is and writing where the user owns. Not a build run from a
    /// checkout, and not a folder that is only a link to where Trek really is.
    pub fn movable(self) -> bool {
        matches!(
            self,
            Blocker::ReadOnlyLocation
                | Blocker::ProtectedFolder
                | Blocker::SharedFolder
                | Blocker::GuardedFolder(_)
        )
    }
}

/// `GuardedFolder`'s advice, suggesting a folder in the user's profile (`home`), which
/// Controlled folder access doesn't guard.
fn guarded_advice(home: Option<&Path>) -> Said {
    let suggestion = home
        .map(|h| h.join("Trek").display().to_string())
        .unwrap_or_else(|| r"C:\Users\<you>\Trek".into());
    said!("blocker-guarded-do", folder = suggestion)
}

/// The folders Controlled folder access guards for every user unless told otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFolder {
    Documents,
    Desktop,
    Pictures,
    Videos,
    Music,
    Favorites,
}

impl KnownFolder {
    const ALL: [KnownFolder; 6] = [
        KnownFolder::Documents,
        KnownFolder::Desktop,
        KnownFolder::Pictures,
        KnownFolder::Videos,
        KnownFolder::Music,
        KnownFolder::Favorites,
    ];

    /// As File Explorer names it, in Trek's language.
    pub fn said(self) -> Said {
        match self {
            KnownFolder::Documents => said!("folder-documents"),
            KnownFolder::Desktop => said!("folder-desktop"),
            KnownFolder::Pictures => said!("folder-pictures"),
            KnownFolder::Videos => said!("folder-videos"),
            KnownFolder::Music => said!("folder-music"),
            KnownFolder::Favorites => said!("folder-favorites"),
        }
    }

    /// Its folder's name in the profile and in OneDrive.
    pub fn name(self) -> &'static str {
        match self {
            KnownFolder::Documents => "Documents",
            KnownFolder::Desktop => "Desktop",
            KnownFolder::Pictures => "Pictures",
            KnownFolder::Videos => "Videos",
            KnownFolder::Music => "Music",
            KnownFolder::Favorites => "Favorites",
        }
    }

    /// Its value under `HKCU\…\Explorer\User Shell Folders`.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn shell_folder_value(self) -> &'static str {
        match self {
            KnownFolder::Documents => "Personal",
            KnownFolder::Desktop => "Desktop",
            KnownFolder::Pictures => "My Pictures",
            KnownFolder::Videos => "My Video",
            KnownFolder::Music => "My Music",
            KnownFolder::Favorites => "Favorites",
        }
    }
}

/// The `Info.plist` key `script/release.sh` stamps release bundles with (`script/bundle.sh` on its
/// own leaves it out).
const RELEASE_KEY: &str = "TrekRelease";

/// Lets a bundle built locally update itself anyway (testing the updater).
pub const LOCAL_UPDATES_ENV: &str = "TREK_UPDATE_LOCAL_BUNDLE";

// Linux returns before the macOS half, which still compiles there (as Windows' halves do).
#[cfg_attr(target_os = "linux", allow(unreachable_code))]
pub fn blocker() -> Option<Blocker> {
    if cfg!(windows) {
        return windows_blocker(false);
    }
    #[cfg(target_os = "linux")]
    return linux::blocker();
    static RELEASE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let Some(bundle) = running_bundle() else {
        return Some(Blocker::DevBuild);
    };
    let release = *RELEASE.get_or_init(|| {
        std::env::var(LOCAL_UPDATES_ENV).is_ok_and(|v| v == "1") || is_release(&bundle)
    });
    blocker_for(&bundle, release)
}

/// `blocker`, asking Windows again if the answer was one that may pass (`Blocker::may_pass`): for
/// a check the user asked for. (macOS asks every time anyway.)
pub fn blocker_now() -> Option<Blocker> {
    if cfg!(windows) {
        windows_blocker(true)
    } else {
        blocker()
    }
}

/// Settled once, as the checks touch the disk and the Updates page asks on every frame; with
/// `again`, an answer that may pass is asked again. One create and one delete of a file, and a
/// registry value.
fn windows_blocker(again: bool) -> Option<Blocker> {
    static WINDOWS: std::sync::Mutex<Option<Option<Blocker>>> = std::sync::Mutex::new(None);
    let mut settled = WINDOWS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(b) = *settled
        && !(again && b.is_some_and(Blocker::may_pass))
    {
        return b;
    }
    let b = match install_root() {
        None => Some(Blocker::DevBuild),
        Some(root) => {
            let release =
                std::env::var(LOCAL_UPDATES_ENV).is_ok_and(|v| v == "1") || !is_cargo_output(&root);
            windows_blocker_for(
                &root,
                release,
                &protected_folders(),
                &guarded_folders(),
                controlled_folder_access(),
            )
        }
    };
    *settled = Some(b);
    b
}

fn blocker_for(bundle: &Path, release: bool) -> Option<Blocker> {
    if !release {
        Some(Blocker::DevBuild)
    } else if bundle.to_string_lossy().contains("/AppTranslocation/") {
        Some(Blocker::Translocated)
    } else if !writable(bundle) || !bundle.parent().is_some_and(writable) {
        // Installing renames the bundle out of its folder and a new one in.
        Some(Blocker::ReadOnlyLocation)
    } else {
        None
    }
}

/// Whether `app` is a published release (`RELEASE_KEY`).
fn is_release(app: &Path) -> bool {
    plist_value(app, RELEASE_KEY).is_ok_and(|v| v == "true")
}

#[cfg(unix)]
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: a valid NUL-terminated path that outlives the call.
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// A folder's read-only attribute doesn't stop files being created in it and there is no
/// `access(W_OK)` that honours ACLs, so try: create and remove a file in a folder, open a file
/// for writing (without truncating it).
#[cfg(windows)]
fn writable(path: &Path) -> bool {
    if path.is_dir() {
        probe_dir(path).is_ok()
    } else {
        std::fs::OpenOptions::new().write(true).open(path).is_ok()
    }
}

/// Create and remove a file in `dir`: whether Windows lets this program write there, ACLs and
/// Controlled folder access (which answers per program) both.
fn probe_dir(dir: &Path) -> std::io::Result<()> {
    let probe = dir.join(format!(".trek-write-test-{}", std::process::id()));
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map(drop);
    let _ = std::fs::remove_file(&probe);
    made
}

/// Writing in `dir` was refused (access denied), not merely failed.
fn write_refused(dir: &Path) -> bool {
    probe_dir(dir).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

/// The `.app` bundle we're running from, if any.
pub fn running_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

pub mod closed;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod relocate;

// ---------- a bundle replaced under a running Trek ----------

/// Device and inode of the file this process runs from, read at launch (`note_running_exe`).
#[cfg(target_os = "macos")]
static EXE_AT_LAUNCH: std::sync::OnceLock<Option<(u64, u64)>> = std::sync::OnceLock::new();

/// Note which file Trek runs from, for `replaced_on_disk`: at launch, while its path still names
/// the running file.
#[cfg(target_os = "macos")]
fn note_running_exe() {
    EXE_AT_LAUNCH.get_or_init(|| std::env::current_exe().ok().and_then(|exe| file_id(&exe)));
}

#[cfg(not(target_os = "macos"))]
fn note_running_exe() {}

/// Device and inode: the same file under any name, or `None` when no file is there.
#[cfg(target_os = "macos")]
fn file_id(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let m = std::fs::metadata(path).ok()?;
    Some((m.dev(), m.ino()))
}

/// Whether the bundle this Trek runs from was replaced or deleted since it started: an install
/// by hand over a running Trek (`script/bundle.sh --install`, an `rm -rf` and a copy). macOS
/// reads an app's privacy permissions (Accessibility, Screen Recording) through the file it runs
/// from, so every check then fails until Trek restarts, while System Settings still shows them
/// allowed. The updater's own swap is a rename, which the kernel follows, and Trek quits right
/// after. Never on Windows, where a running program's files can't be replaced.
pub fn replaced_on_disk() -> bool {
    #[cfg(target_os = "macos")]
    {
        let Some(at_launch) = EXE_AT_LAUNCH.get().copied().flatten() else {
            return false;
        };
        // Where the kernel says the running file is now (it follows renames).
        let Some(now) = path_of_pid(std::process::id()) else {
            return false;
        };
        replaced_since(at_launch, &now)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// `path` no longer names the file noted at launch: gone, or another file under its name.
#[cfg(target_os = "macos")]
fn replaced_since(at_launch: (u64, u64), path: &Path) -> bool {
    file_id(path) != Some(at_launch)
}

/// The path of the file `pid` runs from, as the kernel has it now.
#[cfg(target_os = "macos")]
pub fn path_of_pid(pid: u32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    let pid = libc::pid_t::try_from(pid).ok()?;
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is writable for the length passed.
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    let n = usize::try_from(n).ok().filter(|n| *n > 0)?;
    Some(PathBuf::from(OsStr::from_bytes(&buf[..n])))
}

/// Start this bundle again once this process has exited; the caller quits right after. The way
/// back to Trek's permissions after `replaced_on_disk`.
#[cfg(target_os = "macos")]
pub fn restart(foreground: bool) -> Result<()> {
    let bundle = running_bundle().context("not running from an app bundle (dev build)")?;
    relaunch(
        &Installed {
            bundle,
            backup: None,
            staged: None,
        },
        foreground,
    )
}

#[cfg(target_os = "linux")]
pub fn restart(foreground: bool) -> Result<()> {
    linux::restart(foreground, &crate::paths::updates_dir())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn restart(_foreground: bool) -> Result<()> {
    bail!("only a Mac Trek starts itself again")
}

/// Remove a `<bundle>.old` or `<bundle>.old-*` link left next to the running bundle: a bridge
/// that kept a replaced Trek's permissions alive until this restart (see `replaced_on_disk`).
/// Links only; a folder of that name is an update's (`clean_old_installs`).
#[cfg(target_os = "macos")]
fn remove_old_bundle_links(bundle: &Path) {
    let (Some(parent), Some(name)) = (bundle.parent(), bundle.file_name()) else {
        return;
    };
    let old = format!("{}.old", name.to_string_lossy());
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        let n = entry.file_name().to_string_lossy().into_owned();
        let ours = n == old || n.starts_with(&format!("{old}-"));
        if !ours || !entry.file_type().is_ok_and(|t| t.is_symlink()) {
            continue;
        }
        match std::fs::remove_file(entry.path()) {
            Ok(()) => tracing::info!("removed the link {}", entry.path().display()),
            Err(e) => tracing::warn!("couldn't remove the link {}: {e}", entry.path().display()),
        }
    }
}

// ---------- the Windows install folder ----------

/// Everything a Windows install holds: the release zip is flat, these and nothing else (assets
/// are embedded). `trek-update`'s `TREK_FILES` is the same list. A file added to the release
/// must be added here, in a release before the one that ships it: older versions refuse an update
/// with a file they don't know, and a folder holding one.
pub const TREK_FILES: &[&str] = &["trek.exe", "trek-mcp.exe", "trek-update.exe"];
const TREK_EXE: &str = "trek.exe";
const HELPER_EXE: &str = "trek-update.exe";

/// The folder Trek runs from on Windows: the one holding `trek.exe`, which an update replaces.
fn install_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe
        .to_str()
        .and_then(|s| s.strip_prefix(r"\\?\"))
        .map(PathBuf::from)
        .unwrap_or(exe);
    exe.parent().map(Path::to_path_buf)
}

/// A build cargo left where it built it (`target\debug`, its `deps`): a development build.
fn is_cargo_output(root: &Path) -> bool {
    root.ancestors()
        .take(2)
        .any(|d| d.join(".fingerprint").is_dir())
}

/// Program Files, wherever this Windows keeps it.
fn protected_folders() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect()
}

/// The folders Controlled folder access guards by default (`KnownFolder`), for this user: where
/// Windows says they are (in OneDrive when it backs them up), and their OneDrive twins either
/// way. Folders a user added to it are in a registry key only administrators can read.
fn guarded_folders() -> Vec<(KnownFolder, PathBuf)> {
    let dirs = directories::UserDirs::new();
    // SHGetKnownFolderPath, which follows a folder moved to OneDrive.
    let known = |f: KnownFolder| -> Option<PathBuf> {
        let dirs = dirs.as_ref()?;
        match f {
            KnownFolder::Documents => dirs.document_dir(),
            KnownFolder::Desktop => dirs.desktop_dir(),
            KnownFolder::Pictures => dirs.picture_dir(),
            KnownFolder::Videos => dirs.video_dir(),
            KnownFolder::Music => dirs.audio_dir(),
            KnownFolder::Favorites => None,
        }
        .map(Path::to_path_buf)
    };
    let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let onedrive = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from);
    let onedrive: Vec<PathBuf> = profile
        .iter()
        .map(|p| p.join("OneDrive"))
        .chain(onedrive)
        .collect();
    guarded_places(
        |f| known(f).into_iter().chain(shell_folder(f)).collect(),
        &onedrive,
    )
}

/// Each guarded folder where `known` says it is, and in each of the `onedrive` folders.
fn guarded_places(
    known: impl Fn(KnownFolder) -> Vec<PathBuf>,
    onedrive: &[PathBuf],
) -> Vec<(KnownFolder, PathBuf)> {
    let mut places: Vec<(KnownFolder, PathBuf)> = vec![];
    for f in KnownFolder::ALL {
        for p in known(f)
            .into_iter()
            .chain(onedrive.iter().map(|d| d.join(f.name())))
        {
            if p.is_absolute() && !places.iter().any(|(_, q)| inside(q, &p) && inside(&p, q)) {
                places.push((f, p));
            }
        }
    }
    places
}

/// A known folder as `HKCU\…\User Shell Folders` has it (`%USERPROFILE%` and the like expanded).
#[cfg(windows)]
fn shell_folder(f: KnownFolder) -> Option<PathBuf> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
        .ok()?;
    let raw: String = key.get_value(f.shell_folder_value()).ok()?;
    Some(PathBuf::from(expand_env(&raw, |k| std::env::var(k).ok())))
}

#[cfg(not(windows))]
fn shell_folder(_: KnownFolder) -> Option<PathBuf> {
    None
}

/// `%NAME%`s replaced by `var(NAME)`; one with no value stays as it is.
#[cfg_attr(not(windows), allow(dead_code))]
fn expand_env(s: &str, var: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else {
            break;
        };
        let name = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        match var(name).filter(|_| !name.is_empty()) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[start..start + len + 2]),
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

/// Whether Controlled folder access is keeping programs out of the guarded folders right now:
/// `Some(true)` when it's on and Defender is scanning in real time (it enforces nothing
/// otherwise), `Some(false)` when it's off, only auditing, or Defender isn't scanning, `None` when
/// Trek can't tell. (On this laptop everything it reads is readable without administrator
/// rights; the list of folders a user added to it isn't.)
#[cfg(windows)]
fn controlled_folder_access() -> Option<bool> {
    const KEY: &str = r"Windows Defender\Windows Defender Exploit Guard\Controlled Folder Access";
    let setting = cfa_setting(
        registry_dword(
            &format!(r"SOFTWARE\Policies\Microsoft\{KEY}"),
            "EnableControlledFolderAccess",
        ),
        registry_dword(
            &format!(r"SOFTWARE\Microsoft\{KEY}"),
            "EnableControlledFolderAccess",
        ),
    );
    cfa_enforced(setting, real_time_protection)
}

#[cfg(not(windows))]
fn controlled_folder_access() -> Option<bool> {
    None
}

/// A `REG_DWORD` under `HKLM`, in the 64-bit view where Defender keeps its own (`Err`: it
/// couldn't be read; `Ok(None)`: not set).
#[cfg(windows)]
fn registry_dword(key: &str, name: &str) -> Result<Option<u32>, ()> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    let key = match winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(key, KEY_READ | KEY_WOW64_64KEY)
    {
        Ok(k) => k,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    match key.get_value::<u32, _>(name) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// Whether Defender is scanning in real time: from the switches that turn it off (Windows
/// Security's, and Group Policy's) and from Windows Security's own account of the antivirus
/// products (`Provider\Av`, which Windows Security keeps for its page). `None`: can't tell.
#[cfg(windows)]
fn real_time_protection() -> Option<bool> {
    const DEFENDER: &str = r"SOFTWARE\Microsoft\Windows Defender";
    const POLICY: &str = r"SOFTWARE\Policies\Microsoft\Windows Defender";
    let off = [
        registry_dword(
            &format!(r"{DEFENDER}\Real-Time Protection"),
            "DisableRealtimeMonitoring",
        ),
        registry_dword(
            &format!(r"{POLICY}\Real-Time Protection"),
            "DisableRealtimeMonitoring",
        ),
        registry_dword(DEFENDER, "DisableAntiSpyware"),
        registry_dword(POLICY, "DisableAntiSpyware"),
        registry_dword(DEFENDER, "DisableAntiVirus"),
        registry_dword(POLICY, "DisableAntiVirus"),
    ];
    real_time_state(&off, antivirus_products())
}

/// Windows Security's list of antivirus products and their states: `(GUID, state)`.
#[cfg(windows)]
fn antivirus_products() -> Result<Vec<(String, u32)>, ()> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    let list = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Security Center\Provider\Av",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .map_err(|_| ())?;
    let mut products = vec![];
    for name in list.enum_keys().flatten() {
        // A product whose state can't be read is one Trek can't say anything about.
        let state = list
            .open_subkey_with_flags(&name, KEY_READ)
            .and_then(|k| k.get_value::<u32, _>("STATE"))
            .map_err(|_| ())?;
        products.push((name, state));
    }
    Ok(products)
}

/// Defender's own entry in Windows Security's list of antivirus products.
#[cfg_attr(not(windows), allow(dead_code))]
const DEFENDER_PRODUCT: &str = "{D68DDC3A-831F-4fae-9E44-DA132C1ACF46}";

/// Whether an antivirus product's state (`STATE`, Windows Security's `productState`: 0x61100 for
/// Defender on and up to date, 0x60100 off) says it's switched on.
#[cfg_attr(not(windows), allow(dead_code))]
fn product_is_on(state: u32) -> bool {
    state & 0xF000 == 0x1000
}

/// Is Defender scanning in real time? `off` are the values that switch it off (`Err`: couldn't be
/// read), `products` Windows Security's antivirus list. Off if anything says so. On only if
/// nothing is unreadable, Windows Security lists Defender as on and no other product claims to be
/// on too (Defender then runs passively under it, and enforces nothing). Anything else: `None`,
/// and a refused write decides.
#[cfg_attr(not(windows), allow(dead_code))]
fn real_time_state(
    off: &[Result<Option<u32>, ()>],
    products: Result<Vec<(String, u32)>, ()>,
) -> Option<bool> {
    if off.iter().any(|v| *v == Ok(Some(1))) {
        return Some(false);
    }
    let products = products.ok()?;
    let (defender, others): (Vec<_>, Vec<_>) = products
        .iter()
        .partition(|(guid, _)| guid.eq_ignore_ascii_case(DEFENDER_PRODUCT));
    match defender.first() {
        Some(&&(_, state)) if !product_is_on(state) => Some(false),
        Some(_)
            if off.iter().all(Result::is_ok)
                && !others.iter().any(|&&(_, state)| product_is_on(state)) =>
        {
            Some(true)
        }
        _ => None,
    }
}

/// `setting` (`cfa_setting`) turned into whether it enforces anything: only if it's on does
/// `real_time` (asked then) matter.
#[cfg_attr(not(windows), allow(dead_code))]
fn cfa_enforced(setting: Option<bool>, real_time: impl FnOnce() -> Option<bool>) -> Option<bool> {
    match setting {
        Some(true) => real_time(),
        other => other,
    }
}

/// `EnableControlledFolderAccess` from the policy and from Defender's own setting (`Err`: it
/// couldn't be read; `Ok(None)`: not set) to on, off, or unknown. 1 blocks; 0 is off, 2 audits,
/// 3 and 4 are about disk sectors, not folders.
#[cfg_attr(not(windows), allow(dead_code))]
fn cfa_setting(policy: Result<Option<u32>, ()>, setting: Result<Option<u32>, ()>) -> Option<bool> {
    match (policy, setting) {
        (Ok(Some(v)), _) => Some(v == 1),
        (Ok(None), Ok(v)) => Some(v == Some(1)),
        // The policy can't be read: the setting can still say it's on.
        (Err(()), Ok(Some(1))) => Some(true),
        _ => None,
    }
}

/// The guarded folder Trek is in, if Controlled folder access keeps updates out of it: it's on,
/// or, when Trek can't tell, writing there was just refused.
fn guarded_by(
    root: &Path,
    guarded: &[(KnownFolder, PathBuf)],
    cfa_on: Option<bool>,
) -> Option<KnownFolder> {
    let &(folder, _) = guarded.iter().find(|(_, p)| inside(root, p))?;
    let on =
        cfa_on.unwrap_or_else(|| write_refused(root) || root.parent().is_some_and(write_refused));
    on.then_some(folder)
}

fn windows_blocker_for(
    root: &Path,
    release: bool,
    protected: &[PathBuf],
    guarded: &[(KnownFolder, PathBuf)],
    cfa_on: Option<bool>,
) -> Option<Blocker> {
    let windows_apps = root
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"));
    if !release {
        Some(Blocker::DevBuild)
    } else if windows_apps || protected.iter().any(|p| inside(root, p)) {
        Some(Blocker::ProtectedFolder)
    } else if is_link(root) {
        Some(Blocker::LinkedFolder)
    } else if let Some(folder) = guarded_by(root, guarded, cfa_on) {
        Some(Blocker::GuardedFolder(folder))
    } else if !own_folder(root) {
        Some(Blocker::SharedFolder)
    } else if !writable(root) || !root.parent().is_some_and(writable) {
        // Installing renames the folder out of its parent and the update in.
        Some(Blocker::ReadOnlyLocation)
    } else {
        None
    }
}

/// `path` is `folder` or inside it, as Windows compares paths: whatever the case, with or
/// without `\\?\`.
fn inside(path: &Path, folder: &Path) -> bool {
    let parts = |p: &Path| -> Vec<String> {
        let s = p.to_string_lossy().to_lowercase();
        let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
        Path::new(s)
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect()
    };
    let (path, folder) = (parts(path), parts(folder));
    !folder.is_empty() && path.starts_with(&folder)
}

/// `path` itself is a symlink or junction (not merely reached through one).
fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// A folder of Trek's own: `trek.exe`, and nothing that isn't one of Trek's files.
fn own_folder(dir: &Path) -> bool {
    dir.join(TREK_EXE).is_file() && only_trek_files(dir)
}

/// Every entry is one of `TREK_FILES` (or the moment's probe `writable` makes); none is a folder.
fn only_trek_files(dir: &Path) -> bool {
    let Ok(mut entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.all(|e| {
        e.is_ok_and(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            e.file_type().is_ok_and(|t| t.is_file())
                && (TREK_FILES.contains(&name.as_str()) || name.starts_with(".trek-write-test-"))
        })
    })
}

/// How long after it starts a Trek leaves what an update left behind. `trek-update` watches the new
/// Trek for its first five seconds and puts the previous folder back if it dies: that folder must
/// still be there.
const CLEAN_OLD_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

/// `clean_old_installs`, once `delay` has passed, on a thread of its own.
fn clean_old_installs_later(
    root: PathBuf,
    delay: std::time::Duration,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        clean_old_installs(&root);
    })
}

/// Delete what updates left next to the install, now that this version runs: `<install>.old-*`,
/// the version an update replaced or one that failed to start. Only folders of Trek's files.
fn clean_old_installs(root: &Path) {
    let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else {
        return;
    };
    let prefix = format!("{}.old-", name.to_string_lossy().to_lowercase());
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        let leftover = entry
            .file_name()
            .to_string_lossy()
            .to_lowercase()
            .starts_with(&prefix);
        // `file_type` doesn't follow links: a junction is never a folder here.
        if !leftover
            || !entry.file_type().is_ok_and(|t| t.is_dir())
            || !only_trek_files(&entry.path())
        {
            continue;
        }
        match std::fs::remove_dir_all(entry.path()) {
            Ok(()) => tracing::info!("removed {}, left by an update", entry.path().display()),
            Err(e) => tracing::warn!(
                "couldn't remove {}, left by an update: {e}",
                entry.path().display()
            ),
        }
    }
}

fn channel_key(c: Channel) -> &'static str {
    match c {
        Channel::Stable => "stable",
        Channel::Beta => "beta",
        Channel::Nightly => "nightly",
    }
}

/// Manifest URLs for the chosen channel, newest channel first. `feed_url` is a GitHub releases
/// URL (`https://github.com/<owner>/<repo>/releases`), a template with `{channel}`, or one
/// manifest URL ending in `.json` used for every channel (each takes only the versions it offers:
/// `check`).
/// Where a copy that only notifies (`Blocker::notify_only`) sends the user for `version`: its
/// release on GitHub (a stable one's own tag, a beta's or nightly's moving one), which has the
/// .deb, the AppImage and the tarball. Built from the feed Trek reads and the version, never a
/// link the manifest gives. A feed that isn't GitHub's: the site's downloads.
pub fn download_page(updates: &Updates, version: &semver::Version) -> String {
    let Some(repo) = crate::changelog::github_repo(updates) else {
        return "https://trekdesktop.com/#install".into();
    };
    let tag = match crate::changelog::channel_of(version) {
        Channel::Stable => format!("v{version}"),
        c => channel_key(c).to_string(),
    };
    format!("https://github.com/{repo}/releases/tag/{tag}")
}

pub fn manifest_urls(updates: &Updates) -> Vec<String> {
    let feed = updates.feed_url.trim().trim_end_matches('/');
    let feed = if feed.is_empty() { OFFICIAL_FEED } else { feed };
    if feed.ends_with(".json") && !feed.contains("{channel}") {
        return vec![feed.to_string()];
    }
    let channels: &[Channel] = match updates.channel {
        Channel::Stable => &[Channel::Stable],
        Channel::Beta => &[Channel::Beta, Channel::Stable],
        Channel::Nightly => &[Channel::Nightly, Channel::Beta, Channel::Stable],
    };
    channels
        .iter()
        .map(|&c| {
            let key = channel_key(c);
            if feed.contains("{channel}") {
                feed.replace("{channel}", key)
            } else if c == Channel::Stable {
                format!("{feed}/latest/download/stable.json")
            } else {
                format!("{feed}/download/{key}/{key}.json")
            }
        })
        .collect()
}

pub(crate) fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(format!("Trek/{}", crate::VERSION))
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(60))
        // Never from https down to plain http on the way (anyone on the network could then
        // answer: the signature still holds, but not the size or the time it takes).
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 10 {
                a.error("too many redirects")
            } else if !web_ok(a.url()) {
                a.error("an update address may only send Trek on to an https address")
            } else {
                a.follow()
            }
        }))
        .build()?)
}

/// The most an update's download may be: a Trek is a few hundred MB.
const MAX_ARTIFACT: u64 = 1 << 30;
/// The most an update manifest may be.
const MAX_MANIFEST: usize = 1 << 20;

/// Whether the updater may fetch from `url`: https, or plain http on this computer (a feed a
/// developer serves, the tests' servers).
fn web_ok(url: &reqwest::Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => url.host_str().is_some_and(|h| {
            let h = h.trim_start_matches('[').trim_end_matches(']');
            h == "localhost"
                || h.parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        }),
        _ => false,
    }
}

/// Couldn't reach or read from the update server: worth retrying soon, unlike a release that
/// doesn't verify.
#[derive(Debug)]
struct NetError(Said);

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NetError {}

/// A network failure in a sentence, without reqwest's URL-and-cause chain.
fn net_error(e: reqwest::Error) -> anyhow::Error {
    let host = match e.url().and_then(|u| u.host_str()) {
        Some(host) => host.into(),
        None => said!("update-error-server"),
    };
    let message = if e.is_connect() {
        said!("update-error-connect", host = host)
    } else if e.is_timeout() {
        said!("update-error-slow", host = host)
    } else if let Some(status) = e.status() {
        said!(
            "update-error-answered",
            host = host,
            status = status.to_string()
        )
    } else {
        e.without_url().to_string().into()
    };
    anyhow::Error::new(NetError(message))
}

/// Why an update failed, for the user (`Said::of`, which doesn't know a `NetError`).
pub fn why(e: &anyhow::Error) -> Said {
    match e.downcast_ref::<NetError>() {
        Some(net) => net.0.clone(),
        None => Said::of(e.as_ref()),
    }
}

/// `what`, then `cause` after a colon.
fn because(what: Said, cause: impl std::fmt::Display) -> anyhow::Error {
    what.and(": ", cause.to_string()).into()
}

/// Whether an update failed for a reason that may pass (offline, timeout, server error) rather
/// than because the release itself is bad.
pub fn is_transient(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.is::<NetError>())
}

async fn fetch_manifest(client: &reqwest::Client, url: &str) -> Result<Manifest> {
    let resp = client
        .get(url)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(net_error)?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        bail!(said!("update-error-no-release"));
    }
    let mut resp = resp.error_for_status().map_err(net_error)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(net_error)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_MANIFEST {
            bail!("the update manifest at {url} is too big to be one");
        }
    }
    serde_json::from_slice(&bytes).with_context(|| format!("unreadable update manifest at {url}"))
}

/// What a check found.
#[derive(Debug, Clone)]
pub enum Found {
    /// Nothing newer than this version.
    Nothing,
    /// The newest build for this platform newer than this one.
    Update(AvailableUpdate),
    /// A newer version is out, but not yet its build for this platform: each platform's build is
    /// added to the release on its own (the Mac's first, Windows's some minutes later).
    Coming(semver::Version),
}

/// The newest build for this platform newer than this one across the feeds or, if there's none, a
/// newer version whose build for this platform isn't out yet. Only versions `channel` offers count
/// (`changelog::offers`). Feeds that fail are skipped unless all of them do.
pub async fn check(urls: &[String], channel: Channel) -> Result<Found> {
    check_against(urls, channel, &this_build()).await
}

/// `check`, for the Trek `current` (the installed app, while Trek is closed: `closed`).
pub async fn check_against(urls: &[String], channel: Channel, current: &Build) -> Result<Found> {
    let client = http()?;
    let results = futures::future::join_all(urls.iter().map(|u| fetch_manifest(&client, u))).await;
    newest(
        results,
        current,
        skipped_version(&crate::paths::updates_dir()).as_ref(),
        channel,
    )
}

/// The version a rollback turned away from (`SKIP_MARKER`), if any.
fn skipped_version(updates: &Path) -> Option<semver::Version> {
    semver::Version::parse(
        std::fs::read_to_string(updates.join(SKIP_MARKER))
            .ok()?
            .trim(),
    )
    .ok()
}

/// The newest build above `current` across the feeds' manifests, `skipped` and versions `channel`
/// doesn't offer aside, else the newest version above it still waiting for this platform's build;
/// the first error only if every feed failed.
fn newest(
    results: Vec<Result<Manifest>>,
    current: &Build,
    skipped: Option<&semver::Version>,
    channel: Channel,
) -> Result<Found> {
    let mut best: Option<AvailableUpdate> = None;
    let mut coming: Option<semver::Version> = None;
    let mut first_error = None;
    let mut any_ok = false;
    for result in results {
        match result.and_then(|m| newer_than(m, current)) {
            Ok(found) => {
                any_ok = true;
                let version = match &found {
                    Found::Update(u) => Some(&u.version),
                    Found::Coming(v) => Some(v),
                    Found::Nothing => None,
                };
                // A feed offering what this channel doesn't carry (a nightly in the stable feed, or
                // the one manifest a `.json` feed serves every channel) offers it nothing.
                if let Some(v) = version.filter(|v| !crate::changelog::offers(channel, v)) {
                    tracing::info!(
                        "update feed offers {v}, which isn't on the {channel:?} channel"
                    );
                    continue;
                }
                match found {
                    Found::Update(u)
                        if skipped != Some(&u.version)
                            && best
                                .as_ref()
                                .is_none_or(|b| u.build().newer_than(&b.build())) =>
                    {
                        best = Some(u)
                    }
                    Found::Coming(v)
                        if skipped != Some(&v) && coming.as_ref().is_none_or(|c| v > *c) =>
                    {
                        coming = Some(v)
                    }
                    _ => {}
                }
            }
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    match (any_ok, first_error, best, coming) {
        (false, Some(e), _, _) => Err(e),
        (_, _, Some(u), _) => Ok(Found::Update(u)),
        (_, _, None, Some(v)) => Ok(Found::Coming(v)),
        _ => Ok(Found::Nothing),
    }
}

/// The manifest's build for this platform, if it's newer than `current` (`Build::newer_than`), or
/// that version if it's newer but has no build for this platform yet. Never a downgrade.
fn newer_than(manifest: Manifest, current: &Build) -> Result<Found> {
    let version = semver::Version::parse(manifest.version.trim().trim_start_matches('v'))?;
    let artifact = manifest.platforms.get(&platform_key()).cloned();
    // Without this platform's build yet, another's signature says when the release's code was
    // committed (every platform's is built from the same commit).
    let built = match &artifact {
        Some(a) => built_in_signature(&a.signature),
        None => {
            let mut others: Vec<_> = manifest.platforms.iter().collect();
            others.sort_by(|a, b| a.0.cmp(b.0));
            others
                .into_iter()
                .find_map(|(_, a)| built_in_signature(&a.signature))
        }
    };
    let offered = Build { version, built };
    if !offered.newer_than(current) {
        return Ok(Found::Nothing);
    }
    let Build { version, built } = offered;
    let Some(artifact) = artifact else {
        return Ok(Found::Coming(version));
    };
    Ok(Found::Update(AvailableUpdate {
        version,
        built,
        notes: manifest.notes.trim().to_string(),
        pub_date: manifest.pub_date,
        artifact,
    }))
}

/// Download into a new download folder, reporting progress in 0.0..=1.0. Returns the archive only
/// once its SHA-256 and minisign signature check out; a bad or cancelled download is deleted.
pub async fn download(
    update: &AvailableUpdate,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<PathBuf> {
    use sha2::Digest;
    use tokio::io::AsyncWriteExt;

    let url = reqwest::Url::parse(&update.artifact.url)
        .map_err(|_| anyhow!("the update's address is unreadable"))?;
    if !web_ok(&url) {
        bail!("the update isn't offered over https; it was not downloaded");
    }
    // Refuse before downloading anything if the release isn't signed for this version.
    let key = minisign_verify::PublicKey::from_base64(public_key())
        .context("this build's update key is invalid")?;
    let signature = signature_for(&update.artifact.signature, &update.version)?;
    // What the check ordered the release by must be what its signature says (`newer_than` read it
    // before the signature was checked).
    if built_in_comment(&signature.trusted_comment()) != update.built {
        bail!("the update's signature doesn't match what the feed offered; it was not downloaded");
    }
    let mut verifier = key
        .verify_stream(&signature)
        .context("the update isn't signed with this build's release key")?;

    let dir = new_download_dir(&crate::paths::updates_dir())?;
    let dest = dir.join(archive_name(&update.version));
    let result: Result<()> = async {
        let resp = http()?
            .get(&update.artifact.url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(net_error)?;
        let total = resp.content_length().unwrap_or(0);
        if total > MAX_ARTIFACT {
            bail!("the update is too big to be one ({total} bytes)");
        }
        let mut file = tokio::fs::File::create(&dest).await?;
        let mut hasher = sha2::Sha256::new();
        let mut got = 0u64;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            let chunk = chunk.map_err(net_error)?;
            hasher.update(&chunk);
            verifier.update(&chunk);
            file.write_all(&chunk).await?;
            got += chunk.len() as u64;
            if got > MAX_ARTIFACT {
                bail!("the update is too big to be one");
            }
            if total > 0 {
                progress(got as f32 / total as f32);
            }
        }
        file.flush().await?;
        let digest = hex::encode(hasher.finalize());
        if !digest.eq_ignore_ascii_case(update.artifact.sha256.trim()) {
            bail!("the download is damaged (checksum mismatch)");
        }
        verifier
            .finalize()
            .map_err(|_| anyhow!("the update's signature doesn't match; it was not installed"))?;
        Ok(())
    }
    .await;
    if let Err(e) = result {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return Err(e);
    }
    progress(1.0);
    Ok(dest)
}

/// What the download is saved as: the macOS app is a `.tar.gz`, the Windows folder a `.zip`,
/// and on Linux it's the AppImage itself.
fn archive_name(version: &semver::Version) -> String {
    if cfg!(windows) {
        format!("Trek-{version}.zip")
    } else if cfg!(target_os = "linux") {
        format!("Trek-{version}.AppImage")
    } else {
        format!("Trek-{version}.tar.gz")
    }
}

/// Decode a release signature and check its trusted comment names `version` and this build's
/// platform (`platform_key`). The comment is signed with the archive; the manifest that points at
/// the archive isn't, so without the platform one Mac's (or one Linux architecture's) signed build
/// could be offered to another, and installed there to not start.
fn signature_for(text: &str, version: &semver::Version) -> Result<minisign_verify::Signature> {
    if text.trim().is_empty() {
        bail!("the update isn't signed; it was not downloaded");
    }
    let sig = minisign_verify::Signature::decode(text.trim())
        .map_err(|_| anyhow!("the update's signature is unreadable"))?;
    comment_names(&sig.trusted_comment(), version, &platform_key())?;
    Ok(sig)
}

/// Whether a release signature's trusted comment (`Trek 0.4.67 darwin-aarch64`) is for
/// `version` on `platform`.
fn comment_names(comment: &str, version: &semver::Version, platform: &str) -> Result<()> {
    let v = version.to_string();
    let mut words = comment.split_whitespace();
    if !words.clone().any(|w| w.trim_start_matches('v') == v) {
        bail!("the update's signature is for another version");
    }
    if !words.any(|w| w == platform) {
        bail!("the update's signature is for another kind of computer ({platform} is this one)");
    }
    Ok(())
}

/// Check a whole file against a minisign signature (used where the bytes are already on disk).
pub fn verify_file(path: &Path, signature: &str, public_key: &str) -> Result<()> {
    let key =
        minisign_verify::PublicKey::from_base64(key_line(public_key)).context("bad public key")?;
    let sig = minisign_verify::Signature::decode(signature.trim()).context("bad signature")?;
    key.verify(&std::fs::read(path)?, &sig, false)
        .map_err(|_| anyhow!("signature verification failed"))
}

// ---------- staging and install ----------

/// A new folder for one download, `updates/download-<pid>-<n>.noindex/`: the archive, then the
/// unpacked app waiting to be installed. It's named after the process that owns it, so another
/// Trek sharing the data folder (a second copy, a dev build) leaves it alone. `.noindex` keeps
/// Spotlight from listing the waiting copy as a second Trek.
fn new_download_dir(updates: &Path) -> Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = updates.join(format!(
        "download-{}-{}.noindex",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The process that owns a download folder, if `name` is one.
fn download_owner(name: &str) -> Option<u32> {
    name.strip_prefix("download-")?
        .strip_suffix(".noindex")?
        .split('-')
        .next()?
        .parse()
        .ok()
}

/// The download folder a staged app sits in.
fn download_dir_of(staged: &Path) -> Option<&Path> {
    staged.parent().filter(|d| {
        d.file_name()
            .and_then(OsStr::to_str)
            .and_then(download_owner)
            .is_some()
    })
}

/// Delete a staged update that won't be installed (the channel changed under it). Blocking.
pub fn discard(staged: &Path) {
    if let Some(dir) = download_dir_of(staged) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Unpack a verified archive next to itself and inspect the bundle inside: the same app, exactly
/// `expected`, newer than this one, intact code signature, no quarantine. Returns the staged
/// `.app`; the archive is removed, and on failure the whole download folder. Blocking.
// Linux returns before the macOS half, which still compiles there (as Windows' halves do).
#[cfg_attr(target_os = "linux", allow(unreachable_code))]
pub fn stage(archive: &Path, expected: &Build, cancel: &AtomicBool) -> Result<PathBuf> {
    if cfg!(windows) {
        return stage_zip(archive, expected, &this_build(), cancel, exe_version);
    }
    // The signature `download` checked names `expected`: the AppImage is that version.
    #[cfg(target_os = "linux")]
    return linux::stage(archive);
    stage_for(archive, expected, running_bundle(), &this_build(), cancel)
}

/// macOS: `stage`, for the app at `bundle` (the running one, or the installed one while Trek is
/// closed: `closed`), whose version is `current`.
fn stage_for(
    archive: &Path,
    expected: &Build,
    bundle: Option<PathBuf>,
    current: &Build,
    cancel: &AtomicBool,
) -> Result<PathBuf> {
    let dir = archive.parent().context("the download has no folder")?;
    let result = (|| {
        let bundle = bundle.context("not running from an app bundle")?;
        run(
            "/usr/bin/tar",
            [
                OsStr::new("-xzf"),
                archive.as_os_str(),
                OsStr::new("-C"),
                dir.as_os_str(),
            ],
        )
        .context("couldn't unpack the update")?;
        let app = std::fs::read_dir(dir)?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .context("the update archive has no app in it")?;
        check_bundle(&app, &bundle_id(&bundle)?, expected, current)?;
        // Downloaded by Trek itself, so normally unquarantined; an archive fetched by a browser
        // would carry the flag into every file.
        let _ = std::process::Command::new("/usr/bin/xattr")
            .arg("-dr")
            .arg("com.apple.quarantine")
            .arg(&app)
            .output();
        run(
            "/usr/bin/codesign",
            [
                OsStr::new("--verify"),
                OsStr::new("--strict"),
                app.as_os_str(),
            ],
        )
        .context("the update's code signature is broken")?;
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        Ok(app)
    })();
    let _ = std::fs::remove_file(archive);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    result
}

fn run<'a>(program: &str, args: impl IntoIterator<Item = &'a OsStr>) -> Result<()> {
    let out = crate::procs::command(program).args(args).output()?;
    if !out.status.success() {
        bail!(
            "{program} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

fn plist_value(app: &Path, key: &str) -> Result<String> {
    let out = std::process::Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()?;
    if !out.status.success() {
        bail!("{} has no {key}", app.display());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn bundle_id(app: &Path) -> Result<String> {
    plist_value(app, "CFBundleIdentifier")
}

/// The bundle's full version: `CFBundleVersion` carries the semver (pre-release included).
fn bundle_version(app: &Path) -> Result<semver::Version> {
    let v = plist_value(app, "CFBundleVersion")?;
    semver::Version::parse(&v)
        .with_context(|| format!("the update has an unreadable version ({v})"))
}

fn check_bundle(app: &Path, id: &str, expected: &Build, current: &Build) -> Result<()> {
    let found = bundle_id(app)?;
    if found != id {
        bail!("the update is a different app ({found})");
    }
    check_version(&bundle_version(app)?, expected, current)
}

/// The most a Windows release may unpack to.
const MAX_UNPACKED: u64 = 1 << 30;

/// Windows: unpack a verified zip into `stage` next to it and check it: Trek's files and nothing
/// else, and a `trek.exe` of exactly `expected`, newer than `current`. Returns the staged folder;
/// the archive is removed, and on failure the whole download folder.
fn stage_zip(
    archive: &Path,
    expected: &Build,
    current: &Build,
    cancel: &AtomicBool,
    version_of: impl Fn(&Path) -> Result<semver::Version>,
) -> Result<PathBuf> {
    let dir = archive.parent().context("the download has no folder")?;
    let staged = dir.join("stage");
    let result = (|| {
        unpack_release_zip(archive, &staged, MAX_UNPACKED)?;
        check_version(&version_of(&staged.join(TREK_EXE))?, expected, current)?;
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        Ok(staged.clone())
    })();
    let _ = std::fs::remove_file(archive);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    result
}

/// Unpack a Windows release: each of `TREK_FILES` once, at the top, as a plain file, and nothing
/// else (no folders, no links, no other names), `limit` bytes at most. The names are the fixed
/// list, so nothing can land outside `into`.
fn unpack_release_zip(archive: &Path, into: &Path, limit: u64) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|_| anyhow!("the update isn't a zip archive"))?;
    if zip.len() > TREK_FILES.len() {
        bail!(
            "the update has more in it than Trek ({} entries)",
            zip.len()
        );
    }
    let _ = std::fs::remove_dir_all(into);
    std::fs::create_dir(into)?;
    let mut left = limit;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| anyhow!("couldn't unpack the update: {e}"))?;
        let name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        if !TREK_FILES.contains(&name.as_str()) || !entry.is_file() || entry.is_symlink() {
            bail!("the update has something in it that isn't Trek ({name})");
        }
        if entry.size() > left {
            bail!("the update is larger than Trek could be");
        }
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(into.join(&name))
            .with_context(|| format!("couldn't unpack {name} from the update"))?;
        // The size the archive states can lie: stop past what's left either way.
        let copied = std::io::copy(&mut std::io::Read::take(&mut entry, left + 1), &mut out)?;
        if copied > left {
            bail!("the update is larger than Trek could be");
        }
        left -= copied;
    }
    if let Some(missing) = TREK_FILES.iter().find(|f| !into.join(f).is_file()) {
        bail!("the update has no {missing} in it");
    }
    Ok(())
}

/// The version an update holds is the one its signature named (`expected`), and it brings more
/// than `current` (`Build::newer_than`, by what its signature says of its code).
fn check_version(found: &semver::Version, expected: &Build, current: &Build) -> Result<()> {
    if *found != expected.version {
        bail!(
            "the update contains version {found}, not {}",
            expected.version
        );
    }
    if !expected.newer_than(current) {
        bail!(
            "the update ({found}) isn't newer than this version ({})",
            current.version
        );
    }
    Ok(())
}

/// The full version of a `trek.exe`: the `ProductVersion` its version resource carries
/// (trek-app's build.rs writes the semver there, pre-release included).
#[cfg(windows)]
fn exe_version(exe: &Path) -> Result<semver::Version> {
    let v =
        exe_product_version(exe).with_context(|| format!("{} has no version", exe.display()))?;
    semver::Version::parse(v.trim())
        .with_context(|| format!("the update has an unreadable version ({v})"))
}

#[cfg(not(windows))]
fn exe_version(exe: &Path) -> Result<semver::Version> {
    bail!("{} has no version Trek can read here", exe.display())
}

/// The `ProductVersion` string of a Windows executable, in its first language.
#[cfg(windows)]
fn exe_product_version(exe: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    let wide = |s: &OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let path = wide(exe.as_os_str());
    // SAFETY: a NUL-terminated path; a buffer of at least the size asked for, DWORD-aligned like
    // the structures in it (so the UTF-16 strings in it are aligned); VerQueryValueW points into
    // that buffer, which outlives every read, for the length it reports.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u32; size.div_ceil(4) as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let query = |sub: &str| {
            let sub = wide(OsStr::new(sub));
            let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
            let found = VerQueryValueW(data.as_ptr().cast(), sub.as_ptr(), &mut ptr, &mut len) != 0
                && !ptr.is_null()
                && len > 0;
            found.then_some((ptr as *const u8, len))
        };
        // Language and code page, as two little-endian u16s.
        let (t, n) = query(r"\VarFileInfo\Translation")?;
        if n < 4 {
            return None;
        }
        let t = std::slice::from_raw_parts(t, 4);
        let (lang, codepage) = (
            u16::from_le_bytes([t[0], t[1]]),
            u16::from_le_bytes([t[2], t[3]]),
        );
        let (s, n) = query(&format!(
            r"\StringFileInfo\{lang:04x}{codepage:04x}\ProductVersion"
        ))?;
        // A string's length is in characters, its NUL included.
        let chars = std::slice::from_raw_parts(s.cast::<u16>(), n as usize);
        Some(
            String::from_utf16_lossy(chars)
                .trim_end_matches('\0')
                .to_string(),
        )
    }
}

/// What `install` left: the app to open, and the version it replaced, if it replaced one and
/// kept it. The relaunch puts that backup back only if the new app won't open.
#[derive(Debug, PartialEq)]
pub struct Installed {
    pub bundle: PathBuf,
    pub backup: Option<PathBuf>,
    /// Windows: the staged folder `trek-update` swaps in for `bundle` (the install folder) once
    /// Trek has quit. `None` when the install is already at least that version.
    pub staged: Option<PathBuf>,
}

/// Swap the staged bundle in for the running one and keep the old one as the single backup.
/// If anything fails before the swap, nothing has changed.
/// On Windows nothing moves yet: see `prepare_swap`.
// Linux returns before the macOS half, which still compiles there (as Windows' halves do).
#[cfg_attr(target_os = "linux", allow(unreachable_code))]
pub fn install(staged: &Path) -> Result<Installed> {
    if cfg!(windows) {
        let root = install_root().ok_or_else(|| said!("update-error-unknown-folder"))?;
        return prepare_swap(staged, &root, &crate::paths::updates_dir(), exe_version);
    }
    #[cfg(target_os = "linux")]
    return linux::install(staged, &crate::paths::updates_dir());
    let bundle = running_bundle().context("not running from an app bundle (dev build)")?;
    let backup = install_into(staged, &bundle, &crate::paths::updates_dir())?;
    Ok(Installed {
        bundle,
        backup,
        staged: None,
    })
}

/// Windows: Trek can't replace the folder it runs from, so the swap waits for `trek-update`,
/// started as Trek quits (`relaunch`, `swap_on_exit`). Here: the staged copy is still there, and
/// newer than the install (another copy of Trek may have updated it, or the user replaced it by
/// hand: then the download goes and nothing is swapped). The version that's running is noted for
/// "Trek updated" next time; a version that didn't install finds its own and says nothing.
fn prepare_swap(
    staged: &Path,
    root: &Path,
    updates: &Path,
    version_of: impl Fn(&Path) -> Result<semver::Version>,
) -> Result<Installed> {
    if !staged.join(TREK_EXE).is_file() {
        bail!(said!("update-error-gone"));
    }
    if let (Ok(installed), Ok(incoming)) = (
        version_of(&root.join(TREK_EXE)),
        version_of(&staged.join(TREK_EXE)),
    ) {
        if installed >= incoming {
            tracing::info!(
                "{} is already Trek {installed}; not installing {incoming}",
                root.display()
            );
            if let Some(dir) = download_dir_of(staged) {
                let _ = std::fs::remove_dir_all(dir);
            }
            return Ok(Installed {
                bundle: root.to_path_buf(),
                backup: None,
                staged: None,
            });
        }
    }
    let _ = std::fs::write(updates.join(UPDATED_MARKER), crate::VERSION);
    Ok(Installed {
        bundle: root.to_path_buf(),
        backup: None,
        staged: Some(staged.to_path_buf()),
    })
}

/// Quitting with an update ready: on Windows `install` only got it ready, and `trek-update` swaps
/// it in once Trek has exited, without starting Trek again. Nothing to do on macOS, where
/// `install` has swapped it already.
pub fn swap_on_exit(installed: &Installed) -> Result<()> {
    if cfg!(windows) {
        hand_over(installed, None)
    } else {
        Ok(())
    }
}

/// Windows: start `trek-update` to swap the staged folder in once this process has exited and,
/// with `relaunch` (in front or not), start Trek again.
fn hand_over(installed: &Installed, relaunch: Option<bool>) -> Result<()> {
    let root = &installed.bundle;
    let helper = match &installed.staged {
        // The staged copy's own helper: the install is renamed while it runs.
        Some(staged) => staged.join(HELPER_EXE),
        // Already up to date: only the restart, which the install's helper can do.
        None if relaunch.is_some() => root.join(HELPER_EXE),
        None => return Ok(()),
    };
    let to = installed
        .staged
        .as_deref()
        .and_then(|s| exe_version(&s.join(TREK_EXE)).ok())
        .map(|v| v.to_string())
        .unwrap_or_default();
    let vars = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
    let mut cmd = helper_command(
        &helper,
        std::process::id(),
        root,
        installed.staged.as_deref(),
        &to,
        &crate::paths::updates_dir(),
        relaunch,
        vars,
    );
    spawn_detached(&mut cmd).map_err(|e| {
        because(
            said!(
                "update-error-cant-start",
                program = helper.display().to_string()
            ),
            e,
        )
    })
}

/// The `trek-update` command line (see crates/trek-update). Like the macOS relaunch, the Trek it
/// starts keeps this one's setup but not its one-time launch flags (`RELAUNCH_KEEPS`), and opens
/// behind other windows unless this one was in front.
#[allow(clippy::too_many_arguments)]
fn helper_command(
    helper: &Path,
    pid: u32,
    root: &Path,
    staged: Option<&Path>,
    to: &str,
    updates: &Path,
    relaunch: Option<bool>,
    vars: impl Iterator<Item = (String, String)>,
) -> std::process::Command {
    // Not `procs::command`: the helper is started detached (`spawn_detached`), which is not the
    // same as windowless, and must stay so.
    let mut cmd = std::process::Command::new(helper); // spawn: detached
    cmd.arg("--pid")
        .arg(pid.to_string())
        .arg("--install")
        .arg(root)
        .arg("--from")
        .arg(crate::VERSION)
        .arg("--updates")
        .arg(updates);
    if let Some(staged) = staged {
        cmd.arg("--staged").arg(staged);
    }
    if !to.is_empty() {
        cmd.arg("--to").arg(to);
    }
    // The helper, and the Trek it starts, inherit the rest.
    for (k, _) in
        vars.filter(|(k, _)| k.starts_with("TREK_") && !RELAUNCH_KEEPS.contains(&k.as_str()))
    {
        cmd.env_remove(k);
    }
    if let Some(foreground) = relaunch {
        cmd.arg("--relaunch");
        if !foreground {
            cmd.env("TREK_BACKGROUND", "1");
        }
    }
    // Not the install: a process working in a folder keeps it from being renamed.
    if let Some(dir) = root.parent() {
        cmd.current_dir(dir);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd
}

/// Start the helper on its own: no console, and out of any job Trek runs in (a terminal's, an
/// editor's), which could end it as Trek exits.
#[cfg(windows)]
fn spawn_detached(cmd: &mut std::process::Command) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt as _;
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS,
    };
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
    if cmd.spawn().is_ok() {
        return Ok(());
    }
    // A job that can't be left.
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    cmd.spawn().map(drop)
}

#[cfg(not(windows))]
fn spawn_detached(cmd: &mut std::process::Command) -> std::io::Result<()> {
    cmd.spawn().map(drop)
}

/// Returns the backup of the replaced version, if there is one.
fn install_into(staged: &Path, bundle: &Path, updates: &Path) -> Result<Option<PathBuf>> {
    install_over(staged, bundle, updates, crate::VERSION)
}

/// `install_into`, noting `from` as the version replaced (for "Trek updated" at its next launch).
fn install_over(
    staged: &Path,
    bundle: &Path,
    updates: &Path,
    from: &str,
) -> Result<Option<PathBuf>> {
    let result = replace_bundle(staged, bundle, updates);
    if let Some(dir) = download_dir_of(staged) {
        let _ = std::fs::remove_dir_all(dir);
    }
    match result? {
        Replaced::No => Ok(None),
        Replaced::Yes { backup } => {
            let _ = std::fs::write(updates.join(UPDATED_MARKER), from);
            Ok(backup)
        }
    }
}

enum Replaced {
    /// The app on disk is already at least the staged version: another copy of Trek updated
    /// it, or the user installed a newer one by hand. Installing would downgrade it.
    No,
    Yes {
        backup: Option<PathBuf>,
    },
}

fn replace_bundle(staged: &Path, bundle: &Path, updates: &Path) -> Result<Replaced> {
    if !staged.exists() {
        bail!(said!("update-error-gone"));
    }
    if let (Ok(installed), Ok(incoming)) = (bundle_version(bundle), bundle_version(staged)) {
        if installed >= incoming {
            tracing::info!(
                "{} is already Trek {installed}; not installing {incoming}",
                bundle.display()
            );
            return Ok(Replaced::No);
        }
    }
    let parent = bundle.parent().context("app has no folder")?;
    let name = bundle.file_name().context("app has no name")?;
    // Next to the bundle, so the swap is a rename on one volume.
    let work = parent.join(format!(".{}.update", name.to_string_lossy()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir(&work).map_err(|e| {
        because(
            said!(
                "update-error-cant-write",
                folder = parent.display().to_string()
            ),
            e,
        )
    })?;
    let result = (|| {
        let incoming = work.join(name);
        move_dir(staged, &incoming)?;
        let replaced = swap(&incoming, bundle)?;
        let backup_dir = updates.join(PREVIOUS_DIR);
        let backup = backup_dir.join(name);
        let _ = std::fs::remove_dir_all(&backup);
        if std::fs::create_dir_all(&backup_dir).is_err() || move_dir(&replaced, &backup).is_err() {
            tracing::warn!("couldn't keep a backup of the previous version");
            return Ok(Replaced::Yes { backup: None });
        }
        Ok(Replaced::Yes {
            backup: Some(backup),
        })
    })();
    // A swap that couldn't put the current app back leaves it in `work`: the only copy then.
    if bundle.exists() {
        let _ = std::fs::remove_dir_all(&work);
    }
    result
}

/// Where the single backup of the version an update replaced is kept.
const PREVIOUS_DIR: &str = "previous.noindex";

/// Records the version an update replaced, so the new version can say it was just updated.
const UPDATED_MARKER: &str = "updated-from";

/// A version that was rolled back from: the relaunch helper writes it when the new app won't
/// open, and so can someone rolling back by hand (docs/RELEASING.md). Checks don't offer that
/// version again; a newer one is offered as usual.
pub const SKIP_MARKER: &str = "skip-version";

/// Rename, or copy then delete across volumes (`ditto` keeps signatures and attributes).
fn move_dir(from: &Path, to: &Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    run("/usr/bin/ditto", [from.as_os_str(), to.as_os_str()])
        .context("couldn't move the update into place")?;
    let _ = std::fs::remove_dir_all(from);
    Ok(())
}

/// Exchange two bundles; returns where the replaced one is now (in `incoming`'s place). On APFS
/// it's one atomic `renamex_np(RENAME_SWAP)` of their `Contents`, so the installed bundle's folder
/// stays the very one it was: the Dock's tile for it (which follows a folder that moves, as an
/// alias does) and Finder's references stay on the install rather than going with the old version
/// into the backup, which left a second Trek icon in the Dock after every update. Bundles without
/// a `Contents` are exchanged whole; elsewhere it's two renames.
fn swap(incoming: &Path, bundle: &Path) -> Result<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let exchange = |a: &Path, b: &Path| -> Result<bool> {
            let a = std::ffi::CString::new(a.as_os_str().as_bytes())?;
            let b = std::ffi::CString::new(b.as_os_str().as_bytes())?;
            // SAFETY: both are valid NUL-terminated paths that outlive the call.
            Ok(unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0)
        };
        let (from, to) = (incoming.join("Contents"), bundle.join("Contents"));
        if from.is_dir() && to.is_dir() && exchange(&from, &to)? {
            return Ok(incoming.to_path_buf());
        }
        if exchange(incoming, bundle)? {
            return Ok(incoming.to_path_buf());
        }
    }
    swap_by_rename(incoming, bundle)
}

/// The current app moves aside next to `incoming`, then `incoming` takes its place. If that
/// fails the current app goes back; if even that fails, the error says where it is.
fn swap_by_rename(incoming: &Path, bundle: &Path) -> Result<PathBuf> {
    let aside = incoming.with_extension("previous");
    std::fs::rename(bundle, &aside).context("couldn't move the current app aside")?;
    if let Err(e) = std::fs::rename(incoming, bundle) {
        if let Err(back) = std::fs::rename(&aside, bundle) {
            bail!(said!(
                "update-error-app-aside",
                error = e.to_string(),
                back = back.to_string(),
                path = aside.display().to_string()
            ));
        }
        return Err(e).context("couldn't install the update");
    }
    Ok(aside)
}

/// Waits for the old process to exit, then opens the new bundle; if that fails, puts the backup
/// back, records the new version as one to skip (so the version it went back to doesn't install
/// it again) and opens the backup instead. Arguments: pid, bundle, backup (empty: none), skip
/// marker, the new version, opener, then the opener's options.
const RELAUNCH_SCRIPT: &str = r#"
    pid=$1 bundle=$2 backup=$3 skip=$4 version=$5 opener=$6; shift 6
    while kill -0 "$pid" 2>/dev/null; do sleep 0.1; done
    "$opener" "$@" "$bundle" && exit 0
    if [ -n "$backup" ] && [ -d "$backup" ]; then
        /bin/mv "$bundle" "$bundle.failed" && /bin/mv "$backup" "$bundle" && /bin/rm -rf "$bundle.failed"
        printf '%s\n' "$version" > "$skip"
        "$opener" "$@" "$bundle"
    fi
"#;

fn relaunch_command(
    pid: u32,
    bundle: &Path,
    backup: Option<&Path>,
    skip: &Path,
    version: &str,
    opener: &str,
    open_args: &[String],
) -> std::process::Command {
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(RELAUNCH_SCRIPT)
        .arg("trek-relaunch")
        .arg(pid.to_string())
        .arg(bundle);
    cmd.arg(backup.map(Path::as_os_str).unwrap_or_default())
        .arg(skip)
        .arg(version)
        .arg(opener)
        .args(open_args);
    cmd
}

/// Start the installed bundle once this process has exited. If it can't be opened, the version
/// it replaced goes back in its place and that is opened instead; a bundle this update didn't
/// replace is never rolled back. The caller quits right after.
// Linux returns before the macOS half, which still compiles there (as Windows' halves do).
#[cfg_attr(target_os = "linux", allow(unreachable_code))]
pub fn relaunch(installed: &Installed, foreground: bool) -> Result<()> {
    if cfg!(windows) {
        // Windows swaps the folder only now, once this process has exited (`hand_over`).
        return hand_over(installed, Some(foreground));
    }
    #[cfg(target_os = "linux")]
    return linux::relaunch(installed, foreground, &crate::paths::updates_dir());
    let mut open_args: Vec<String> = vec!["-n".into()];
    if !foreground {
        open_args.push("-g".into());
    }
    // Carry Trek's own environment (TREK_DATA_DIR, …) over to the new process; `open` starts
    // apps with launchd's environment otherwise.
    for (k, v) in relaunch_env(foreground) {
        open_args.push("--env".into());
        open_args.push(format!("{k}={v}"));
    }
    let version = bundle_version(&installed.bundle)
        .map(|v| v.to_string())
        .unwrap_or_default();
    let skip = crate::paths::updates_dir().join(SKIP_MARKER);
    let mut helper = relaunch_command(
        std::process::id(),
        &installed.bundle,
        installed.backup.as_deref(),
        &skip,
        &version,
        "/usr/bin/open",
        &open_args,
    );
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        helper.process_group(0);
    }
    helper.spawn().context("couldn't schedule the relaunch")?;
    Ok(())
}

/// What the relaunched Trek runs with: where its data lives and how it's set up, never the
/// one-time launch flags (`TREK_MOCK_PROMPT`, `TREK_OPEN_*`, `TREK_ONBOARDING`, measurement aids),
/// which would fire again after every update.
/// (`TREK_UPDATE_PUBKEY` isn't one: it's read when Trek is built, never at run time.)
const RELAUNCH_KEEPS: &[&str] = &[
    "TREK_DATA_DIR",
    "TREK_UPDATE_AUTO_RESTART",
    LOCAL_UPDATES_ENV,
    "TREK_MOCK_AGENT",
    "TREK_AXE_PATH",
    "RUST_LOG",
];

fn relaunch_env(foreground: bool) -> Vec<(String, String)> {
    relaunch_env_from(std::env::vars(), foreground)
}

fn relaunch_env_from(
    vars: impl Iterator<Item = (String, String)>,
    foreground: bool,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = vars
        .filter(|(k, _)| RELAUNCH_KEEPS.contains(&k.as_str()))
        .collect();
    if !foreground {
        env.push(("TREK_BACKGROUND".into(), "1".into()));
    }
    env
}

/// Clear what interrupted updates left behind (download folders of processes that are gone) and
/// report the version this launch replaced, once, if it just updated. Only for a bundled Trek:
/// a dev build sharing the data folder must not take another copy's update or its message.
/// On Windows, also the folders an update left next to the install (`clean_old_installs`); on
/// Linux, the AppImage's desktop entry (`linux::integrate_desktop`).
pub fn after_launch() -> Option<String> {
    note_running_exe();
    if cfg!(windows)
        && let Some(root) = install_root()
    {
        clean_old_installs_later(root, CLEAN_OLD_AFTER);
    }
    #[cfg(target_os = "macos")]
    if let Some(bundle) = running_bundle() {
        remove_old_bundle_links(&bundle);
    }
    // The AppImage's desktop entry and `trek://` handler, where it is now.
    #[cfg(target_os = "linux")]
    linux::integrate_desktop();
    after_launch_in(&crate::paths::updates_dir())
}

/// What `trek-update` writes when it couldn't install an update (Windows): one sentence.
const INSTALL_FAILED: &str = "install-failed";

/// Why the last update didn't install, once, if `trek-update` couldn't install it.
pub fn take_install_failure() -> Option<Said> {
    take_install_failure_in(&crate::paths::updates_dir())
}

fn take_install_failure_in(updates: &Path) -> Option<Said> {
    let note = updates.join(INSTALL_FAILED);
    let text = std::fs::read_to_string(&note).ok()?;
    let _ = std::fs::remove_file(&note);
    Some(text.trim())
        .filter(|t| !t.is_empty())
        .map(install_failure)
}

/// `trek-update`'s sentence as a message of the catalog. The helper has no catalog, and another
/// version's may have written it, so it is read by its words; what isn't recognized stays as it is.
fn install_failure(text: &str) -> Said {
    let Some((what, why)) = text
        .strip_suffix('.')
        .and_then(|t| t.split_once(" didn't install: "))
    else {
        return text.into();
    };
    let version = match (what, what.strip_prefix("Trek ")) {
        (_, Some(version)) => version,
        ("the new version", None) => "none",
        _ => return text.into(),
    };
    said!(
        "update-failed-last",
        version = version,
        why = helper_reason(why)
    )
}

/// The reasons of `trek-update`'s the user can act on; the rest say what failed and that nothing
/// was changed.
fn helper_reason(why: &str) -> Said {
    if why == "Trek was still running after a minute; nothing was changed" {
        return said!("update-error-still-running");
    }
    let guarded = why
        .strip_prefix("Windows's ransomware protection (Controlled folder access) wouldn't let Trek put the update next to ")
        .and_then(|w| w.strip_suffix(" and update again; nothing was changed"))
        .and_then(|w| w.rsplit_once(". Move the Trek folder out of "));
    if let Some((install, folder)) = guarded {
        let folder = KnownFolder::ALL
            .into_iter()
            .find(|f| f.name() == folder)
            .map_or_else(|| folder.into(), KnownFolder::said);
        return said!("update-error-guarded", install = install, guarded = folder);
    }
    let maybe = why
        .strip_prefix("couldn't get the update next to ")
        .and_then(|w| w.strip_suffix(". If Windows's ransomware protection (Controlled folder access) guards that folder, move the Trek folder to one of its own and update again; nothing was changed"));
    match maybe {
        Some(place) => said!("update-error-maybe-guarded", place = place),
        None => why.into(),
    }
}

fn after_launch_in(updates: &Path) -> Option<String> {
    for entry in std::fs::read_dir(updates).into_iter().flatten().flatten() {
        if entry
            .file_name()
            .to_str()
            .and_then(download_owner)
            .is_some_and(|pid| !still_owned(pid, &entry.path()))
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let marker = updates.join(UPDATED_MARKER);
    let from = std::fs::read_to_string(&marker).ok()?;
    let _ = std::fs::remove_file(&marker);
    let from = from.trim().to_string();
    (from != crate::VERSION).then_some(from)
}

/// Whether the download folder `dir`, named for process `pid`, is still that process's: it runs,
/// and it isn't another process given the same id since. Windows hands a dead process's id to the
/// next one soon (a download from October stayed for weeks under a system service's id). A
/// process that started after the folder was made can't have made it; one whose start Trek can't
/// read (another user's) is taken for the owner.
fn still_owned(pid: u32, dir: &Path) -> bool {
    if !process_alive(pid) {
        return false;
    }
    let made = std::fs::metadata(dir)
        .and_then(|m| m.created())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    match (crate::procs::started_at(pid), made) {
        (Some(started), Some(made)) => !started_after(started, made),
        _ => true,
    }
}

/// A process that started at `started` came after something made at `made` (unix seconds, each
/// read to the second, so a second's slack).
fn started_after(started: i64, made: i64) -> bool {
    started > made + 1
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only asks whether the process exists. EPERM: it does, as another user's.
    let alive = unsafe { libc::kill(pid, 0) } == 0;
    alive || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: plain calls; the handle is checked before use and closed after. Access denied: it
    // exists, as another user's.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut code = 0u32;
        let read = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        !read || code == STILL_ACTIVE as u32
    }
}

#[cfg(not(any(unix, windows)))]
fn process_alive(_: u32) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_KEY: &str = include_str!("../tests/fixtures/update/test.pub");
    const FIXTURE_SIG: &str = include_str!("../tests/fixtures/update/archive.bin.minisig");

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/update")
            .join(name)
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("trek-update-test-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn manifest(v: &str) -> Manifest {
        Manifest {
            version: v.into(),
            notes: " - fixed things\n".into(),
            pub_date: String::new(),
            platforms: HashMap::from([(
                platform_key(),
                Artifact {
                    url: "u".into(),
                    sha256: "s".into(),
                    signature: String::new(),
                },
            )]),
        }
    }

    /// What a check found, in a word and a version.
    fn found(f: Found) -> (&'static str, String) {
        match f {
            Found::Nothing => ("nothing", String::new()),
            Found::Update(u) => ("update", u.version.to_string()),
            Found::Coming(v) => ("coming", v.to_string()),
        }
    }

    /// `manifest(v)` with only another platform's build in it.
    fn elsewhere(v: &str) -> Manifest {
        let mut m = manifest(v);
        let artifact = m.platforms.remove(&platform_key()).unwrap();
        m.platforms.insert(
            if cfg!(windows) {
                "darwin-aarch64".into()
            } else {
                "windows-x86_64".into()
            },
            artifact,
        );
        m
    }

    #[test]
    fn only_newer_versions_for_this_platform_count() {
        let current = Build::from(semver::Version::parse("0.2.0").unwrap());
        let newer = |m: Manifest| found(newer_than(m, &current).unwrap());
        assert_eq!(newer(manifest("0.1.9")).0, "nothing");
        assert_eq!(newer(manifest("0.2.0")).0, "nothing", "same version");
        assert_eq!(newer(manifest("0.2.1-beta.1")).0, "update");
        assert_eq!(
            newer(manifest("0.2.0-beta.3")).0,
            "nothing",
            "a prerelease of this version is older"
        );
        let Found::Update(u) = newer_than(manifest("v0.3.0"), &current).unwrap() else {
            panic!("0.3.0 is newer")
        };
        assert_eq!(
            (u.version.to_string(), u.notes.as_str()),
            ("0.3.0".into(), "- fixed things")
        );
        assert!(newer_than(manifest("soon"), &current).is_err());
    }

    #[test]
    fn each_mac_asks_for_the_build_of_its_own_architecture() {
        assert_eq!(
            platform_key_for("macos", "aarch64", false),
            "darwin-aarch64"
        );
        assert_eq!(platform_key_for("macos", "x86_64", false), "darwin-x86_64");
        assert_eq!(
            platform_key_for("windows", "x86_64", false),
            "windows-x86_64"
        );
        assert_eq!(
            platform_key_for("macos", "x86_64", true),
            "darwin-aarch64",
            "under Rosetta: the Mac's own architecture, not the build's"
        );
    }

    /// Only an Intel build gets here: under Rosetta on an Apple-silicon Mac, natively on an Intel one.
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    #[test]
    fn an_intel_build_knows_when_it_runs_under_rosetta() {
        let said = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-in", "sysctl.proc_translated"])
            .output()
            .unwrap()
            .stdout;
        let translated = String::from_utf8_lossy(&said).trim() == "1";
        assert_eq!(under_rosetta(), translated);
        assert_eq!(
            platform_key(),
            if translated {
                "darwin-aarch64"
            } else {
                "darwin-x86_64"
            }
        );
    }

    #[test]
    fn a_manifest_with_both_mac_builds_offers_this_macs() {
        let current = Build::from(semver::Version::parse("0.2.0").unwrap());
        let artifact = |url: &str| Artifact {
            url: url.into(),
            sha256: "s".into(),
            signature: String::new(),
        };
        let mut m = manifest("0.3.0");
        m.platforms.clear();
        for key in [
            "darwin-aarch64",
            "darwin-x86_64",
            "windows-x86_64",
            "linux-x86_64",
            "linux-aarch64",
        ] {
            m.platforms.insert(key.into(), artifact(key));
        }
        let Found::Update(u) = newer_than(m, &current).unwrap() else {
            panic!("0.3.0 is newer")
        };
        assert_eq!(u.artifact.url, platform_key());
    }

    #[test]
    fn a_newer_version_without_this_platforms_build_is_on_its_way_not_up_to_date() {
        // The Mac's release.sh writes the manifest; the Windows build is added to it some minutes later.
        let current = Build::from(semver::Version::parse("0.4.1-beta.1").unwrap());
        assert_eq!(
            found(newer_than(elsewhere("0.4.1-beta.2"), &current).unwrap()),
            ("coming", "0.4.1-beta.2".into())
        );
        assert_eq!(
            found(newer_than(elsewhere("0.4.1-beta.1"), &current).unwrap()).0,
            "nothing",
            "not newer: nothing, whatever's in it"
        );
        let mut empty = manifest("9.0.0");
        empty.platforms.clear();
        assert_eq!(
            found(newer_than(empty, &current).unwrap()),
            ("coming", "9.0.0".into())
        );

        // Across feeds: a build to install beats one on its way, whichever is newer; the newest of
        // those on their way is the one named.
        let feeds = |list: Vec<Manifest>| {
            found(
                newest(
                    list.into_iter().map(Ok).collect(),
                    &current,
                    None,
                    Channel::Nightly,
                )
                .unwrap(),
            )
        };
        assert_eq!(
            feeds(vec![elsewhere("0.4.1-beta.2"), manifest("0.4.0")]),
            ("coming", "0.4.1-beta.2".into())
        );
        assert_eq!(
            feeds(vec![elsewhere("0.5.0-beta.1"), elsewhere("0.4.1-beta.2")]),
            ("coming", "0.5.0-beta.1".into())
        );
        assert_eq!(
            feeds(vec![elsewhere("0.5.0-beta.1"), manifest("0.4.1")]),
            ("update", "0.4.1".into())
        );
        assert_eq!(
            feeds(vec![manifest("0.4.1-beta.1"), manifest("0.4.0")]),
            ("nothing", String::new())
        );
        // A version rolled back from isn't named either.
        let skipped = semver::Version::parse("0.4.1-beta.2").unwrap();
        assert_eq!(
            found(
                newest(
                    vec![Ok(elsewhere("0.4.1-beta.2"))],
                    &current,
                    Some(&skipped),
                    Channel::Nightly
                )
                .unwrap()
            )
            .0,
            "nothing"
        );
    }

    /// A .deb or tarball install is told of a new version and sent to its release's page, which
    /// Trek builds from its own feed (never a link from the manifest); the others either update
    /// themselves or say why they can't.
    #[test]
    fn a_copy_that_only_notifies_is_sent_to_the_release_page() {
        let v = |s: &str| semver::Version::parse(s).unwrap();
        let mut u = Updates::default();
        assert_eq!(
            download_page(&u, &v("0.4.64")),
            "https://github.com/dokyit/Trek/releases/tag/v0.4.64"
        );
        assert_eq!(
            download_page(&u, &v("0.4.64-beta.2")),
            "https://github.com/dokyit/Trek/releases/tag/beta"
        );
        assert_eq!(
            download_page(&u, &v("0.4.64-nightly.20261122")),
            "https://github.com/dokyit/Trek/releases/tag/nightly"
        );
        u.feed_url = "https://github.com/someone/fork/releases/".into();
        assert_eq!(
            download_page(&u, &v("1.0.0")),
            "https://github.com/someone/fork/releases/tag/v1.0.0"
        );
        u.feed_url = "https://example.com/trek.json".into();
        assert_eq!(
            download_page(&u, &v("1.0.0")),
            "https://trekdesktop.com/#install"
        );

        assert!(Blocker::Packaged.notify_only() && Blocker::NotAppImage.notify_only());
        for b in [
            Blocker::DevBuild,
            Blocker::Translocated,
            Blocker::ReadOnlyLocation,
            Blocker::ProtectedFolder,
            Blocker::SharedFolder,
            Blocker::LinkedFolder,
        ] {
            assert!(!b.notify_only(), "{b:?}");
        }
        assert_eq!(
            Blocker::Packaged.out_message("0.4.64"),
            "Trek 0.4.64 is out. This copy came from a .deb, so download the new .deb and install it to update."
        );
        assert!(
            Blocker::NotAppImage
                .out_message("0.4.64")
                .starts_with("Trek 0.4.64 is out.")
        );
    }

    #[test]
    fn channel_urls_follow_github_release_paths() {
        let mut u = Updates::default();
        assert_eq!(
            manifest_urls(&u),
            ["https://github.com/dokyit/Trek/releases/latest/download/stable.json"]
        );
        u.channel = Channel::Beta;
        assert_eq!(
            manifest_urls(&u),
            [
                "https://github.com/dokyit/Trek/releases/download/beta/beta.json",
                "https://github.com/dokyit/Trek/releases/latest/download/stable.json"
            ]
        );
        u.channel = Channel::Nightly;
        assert_eq!(manifest_urls(&u).len(), 3);
        assert_eq!(
            manifest_urls(&u)[0],
            "https://github.com/dokyit/Trek/releases/download/nightly/nightly.json"
        );
        u.feed_url = "http://127.0.0.1:8765/{channel}.json".into();
        assert_eq!(manifest_urls(&u)[1], "http://127.0.0.1:8765/beta.json");
        u.feed_url = "https://example.com/trek.json".into();
        assert_eq!(manifest_urls(&u), ["https://example.com/trek.json"]);
        u.feed_url = "  ".into();
        u.channel = Channel::Stable;
        assert_eq!(
            manifest_urls(&u),
            ["https://github.com/dokyit/Trek/releases/latest/download/stable.json"]
        );
    }

    #[test]
    fn embedded_release_key_is_valid() {
        assert!(minisign_verify::PublicKey::from_base64(public_key()).is_ok());
        assert_eq!(key_line(FIXTURE_KEY), FIXTURE_KEY.lines().nth(1).unwrap());
    }

    #[test]
    fn signatures_reject_tampering_and_other_keys() {
        let data = fixture("archive.bin");
        verify_file(&data, FIXTURE_SIG, FIXTURE_KEY).unwrap();
        let dir = scratch("sig");
        let tampered = dir.join("archive.bin");
        let mut bytes = std::fs::read(&data).unwrap();
        bytes[0] ^= 1;
        std::fs::write(&tampered, bytes).unwrap();
        assert!(verify_file(&tampered, FIXTURE_SIG, FIXTURE_KEY).is_err());
        assert!(
            verify_file(&data, FIXTURE_SIG, public_key()).is_err(),
            "release key must not accept the test key's signature"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `download` checks the bytes as they arrive, `verify_file` a whole file: both refuse another
    /// key, a changed file, and a signature this build's kind of key doesn't make.
    #[test]
    fn both_ways_to_check_a_signature_refuse_the_same() {
        use base64::Engine as _;
        use minisign_verify::{Error, PublicKey, Signature};
        let streamed = |key: &str, sig: &str, data: &[u8]| -> Result<(), Error> {
            let key = PublicKey::from_base64(key_line(key))?;
            let sig = Signature::decode(sig.trim())?;
            let mut verifier = key.verify_stream(&sig)?;
            for chunk in data.chunks(7) {
                verifier.update(chunk);
            }
            verifier.finalize()
        };
        let data = std::fs::read(fixture("archive.bin")).unwrap();
        streamed(FIXTURE_KEY, FIXTURE_SIG, &data).unwrap();
        let mut changed = data.clone();
        changed[0] ^= 1;
        assert!(matches!(
            streamed(FIXTURE_KEY, FIXTURE_SIG, &changed),
            Err(Error::InvalidSignature)
        ));
        assert!(matches!(
            streamed(public_key(), FIXTURE_SIG, &data),
            Err(Error::UnexpectedKeyId)
        ));

        // minisign's own example, over the word "test": a good signature in the old style, which
        // signs the file itself and not its hash.
        const OLD_KEY: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        const OLD_SIG: &str = "untrusted comment: signature from minisign secret key
RWQf6LRCGA9i59SLOFxz6NxvASXDJeRtuZykwQepbDEGt87ig1BNpWaVWuNrm73YiIiJbq71Wi+dP9eKL8OC351vwIasSSbXxwA=
trusted comment: timestamp:1555779966\tfile:test
QtKMXWyYcwdpZAlPF7tE2ENJkRd1ujvKjlj1m9RtHTBnZPa5WKU5uWRs5GoP5M/VqE81QFuMKI5k/SfNQUaOAA==";
        let dir = scratch("sig-kinds");
        let file = dir.join("test");
        std::fs::write(&file, "test").unwrap();
        PublicKey::from_base64(OLD_KEY)
            .unwrap()
            .verify(b"test", &Signature::decode(OLD_SIG).unwrap(), true)
            .expect("good, for whoever allows the old style");
        assert!(verify_file(&file, OLD_SIG, OLD_KEY).is_err());
        assert!(matches!(
            streamed(OLD_KEY, OLD_SIG, b"test"),
            Err(Error::UnsupportedLegacyMode)
        ));

        // The other kind of signature minisign 2 makes (`SL`), naming this key's id.
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut other = b"SL".to_vec();
        other.extend(&b64.decode(OLD_KEY).unwrap()[2..10]);
        other.extend([0u8; 7856]);
        let other = format!(
            "untrusted comment: test\n{}\ntrusted comment: test\n",
            b64.encode(other)
        );
        assert!(verify_file(&file, &other, OLD_KEY).is_err());
        assert!(matches!(
            streamed(OLD_KEY, &other, b"test"),
            Err(Error::UnexpectedAlgorithm)
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn updates_come_over_https() {
        let ok = |u: &str| web_ok(&reqwest::Url::parse(u).unwrap());
        assert!(ok(
            "https://github.com/dokyit/Trek/releases/download/x.json"
        ));
        assert!(ok("http://127.0.0.1:8765/beta.json"));
        assert!(ok("http://localhost:8765/beta.json"));
        assert!(ok("http://[::1]:8765/beta.json"));
        assert!(!ok("http://example.com/Trek.tar.gz"));
        assert!(!ok("http://10.0.0.1/Trek.tar.gz"));
        assert!(!ok("ftp://example.com/Trek.tar.gz"));
        assert!(!ok("file:///tmp/Trek.tar.gz"));
    }

    #[tokio::test]
    async fn a_plain_http_download_is_refused_before_anything_is_written() {
        let update = AvailableUpdate {
            version: semver::Version::parse("99.0.0").unwrap(),
            built: None,
            notes: String::new(),
            pub_date: String::new(),
            artifact: Artifact {
                url: "http://example.com/Trek.tar.gz".into(),
                sha256: String::new(),
                signature: String::new(),
            },
        };
        let err = download(&update, &AtomicBool::new(false), |_| {})
            .await
            .unwrap_err();
        assert!(err.to_string().contains("https"), "{err}");
    }

    /// A minisign signature file with this trusted comment (not a valid signature: what `newer_than`
    /// reads before `download` checks it).
    fn signature_saying(comment: &str) -> String {
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut sig = vec![0x45, 0x64];
        sig.extend([0u8; 72]);
        format!(
            "untrusted comment: test\n{}\ntrusted comment: {comment}\n{}\n",
            b64.encode(sig),
            b64.encode([0u8; 64])
        )
    }

    /// `manifest(v)`, its build signed as built at `built` (Unix seconds).
    fn built_manifest(v: &str, built: i64) -> Manifest {
        let mut m = manifest(v);
        for (platform, a) in &mut m.platforms {
            a.signature = signature_saying(&format!("Trek {v} {platform} built={built}"));
        }
        m
    }

    fn build(v: &str, built: Option<i64>) -> Build {
        Build {
            version: semver::Version::parse(v).unwrap(),
            built,
        }
    }

    // 2026-12-11 08:23 UTC, when that day's nightly was built, and 22:03, when beta.2 was.
    const MORNING: i64 = 1_796_977_380;
    const EVENING: i64 = 1_797_026_580;
    const NEXT_MORNING: i64 = MORNING + 24 * 60 * 60;

    #[test]
    fn releases_are_ordered_by_the_code_they_were_built_from_not_their_pre_release_name() {
        let nightly = build("0.4.81-nightly.20261211", Some(MORNING));
        let beta = build("0.4.81-beta.2", Some(EVENING));
        let next_nightly = build("0.4.81-nightly.20261212", Some(NEXT_MORNING));
        // Nightly → a beta cut later: newer, though "beta.2" sorts before "nightly.20261211".
        assert!(beta.version < nightly.version);
        assert!(
            beta.newer_than(&nightly),
            "a later beta is newer than the nightly"
        );
        assert!(
            !nightly.newer_than(&beta),
            "an earlier nightly isn't newer than the beta"
        );
        // Beta → a later nightly: newer; the same day's earlier one isn't.
        assert!(next_nightly.newer_than(&beta));
        assert!(!beta.newer_than(&next_nightly));
        // Same day, same code: a beta cut from the commit that day's nightly was built from brings
        // nothing new to the nightly; by version the nightly stays ahead.
        let same_code_beta = build("0.4.81-beta.2", Some(MORNING));
        assert!(!same_code_beta.newer_than(&nightly));
        assert!(!nightly.newer_than(&nightly), "never itself");
        // Stable vs pre-release: the beta's commit released as stable is newer than the beta...
        let stable = build("0.4.81", Some(EVENING));
        assert!(stable.newer_than(&beta));
        assert!(!beta.newer_than(&stable));
        // ...and than the nightlies before it, but not a nightly of later code.
        assert!(stable.newer_than(&nightly));
        assert!(!stable.newer_than(&next_nightly));
        assert!(next_nightly.newer_than(&stable));
        // A stable release of later code than a beta of the next version is newer, whatever the
        // versions say; and the next version's builds of later code are newer than it.
        assert!(build("0.4.82-beta.1", Some(NEXT_MORNING)).newer_than(&stable));
        assert!(
            build("0.4.81", Some(NEXT_MORNING)).newer_than(&build("0.4.82-beta.1", Some(EVENING)))
        );
    }

    #[test]
    fn releases_from_before_build_times_were_recorded_go_by_version() {
        let old = |v: &str| build(v, None);
        // Neither says: the version, as every Trek before this did.
        assert!(old("0.4.81").newer_than(&old("0.4.81-beta.2")));
        assert!(old("0.4.81-nightly.20261211").newer_than(&old("0.4.81-beta.2")));
        // This Trek doesn't say (a build that isn't a release's): the version.
        assert!(build("0.4.81-beta.2", Some(EVENING)).newer_than(&old("0.4.80")));
        assert!(!build("0.4.80", Some(EVENING)).newer_than(&old("0.4.81-beta.1")));
        // A release that doesn't say is from before releases did: older than any that does, so an
        // old signed archive with a higher version can't be served to a Trek that knows better.
        assert!(!old("0.4.81-nightly.20261211").newer_than(&build("0.4.81-beta.2", Some(EVENING))));
        assert!(!old("9.0.0").newer_than(&build("0.4.81-beta.2", Some(EVENING))));
    }

    #[test]
    fn a_nightly_user_is_offered_the_beta_cut_later_that_day() {
        // The feeds on the evening of 2026-12-11: that morning's nightly, the beta cut at 22:03
        // from a later main, and the last stable.
        let feeds = |nightly: Manifest| {
            vec![
                Ok(nightly),
                Ok(built_manifest("0.4.81-beta.2", EVENING)),
                Ok(built_manifest("0.4.80", MORNING - 7 * 24 * 60 * 60)),
            ]
        };
        let pick = |current: &Build, nightly: Manifest| {
            found(newest(feeds(nightly), current, None, Channel::Nightly).unwrap())
        };
        let this_mornings = || built_manifest("0.4.81-nightly.20261211", MORNING);
        let on_nightly = build("0.4.81-nightly.20261211", Some(MORNING));
        assert_eq!(
            pick(&on_nightly, this_mornings()),
            ("update", "0.4.81-beta.2".into())
        );
        // Once on the beta, that morning's nightly is older, whatever its version says...
        let on_beta = build("0.4.81-beta.2", Some(EVENING));
        assert_eq!(pick(&on_beta, this_mornings()).0, "nothing");
        // ...and the next nightly, of later code, is newer.
        assert_eq!(
            pick(
                &on_beta,
                built_manifest("0.4.81-nightly.20261212", NEXT_MORNING)
            ),
            ("update", "0.4.81-nightly.20261212".into())
        );
        // Across feeds the release of the latest code wins, not the highest version.
        let Found::Update(u) = newest(
            vec![
                Ok(built_manifest("0.4.81-nightly.20261211", MORNING)),
                Ok(built_manifest("0.4.81-beta.2", EVENING)),
            ],
            &build("0.4.80", Some(MORNING - 1)),
            None,
            Channel::Nightly,
        )
        .unwrap() else {
            panic!("both are newer than 0.4.80")
        };
        assert_eq!(
            (u.version.to_string(), u.built),
            ("0.4.81-beta.2".into(), Some(EVENING))
        );
        // A beta user never sees nightlies, whichever is newer.
        assert_eq!(
            found(
                newest(
                    feeds(built_manifest("0.4.81-nightly.20261212", NEXT_MORNING)),
                    &build("0.4.81-beta.1", Some(MORNING)),
                    None,
                    Channel::Beta
                )
                .unwrap()
            ),
            ("update", "0.4.81-beta.2".into())
        );
    }

    #[test]
    fn a_release_on_its_way_is_ordered_by_another_platforms_signature() {
        let mut beta = elsewhere("0.4.81-beta.2");
        for (platform, a) in &mut beta.platforms {
            a.signature =
                signature_saying(&format!("Trek 0.4.81-beta.2 {platform} built={EVENING}"));
        }
        let on_nightly = build("0.4.81-nightly.20261211", Some(MORNING));
        assert_eq!(
            found(newer_than(beta.clone(), &on_nightly).unwrap()),
            ("coming", "0.4.81-beta.2".into())
        );
        let on_next_nightly = build("0.4.81-nightly.20261212", Some(NEXT_MORNING));
        assert_eq!(
            found(newer_than(beta, &on_next_nightly).unwrap()).0,
            "nothing"
        );
    }

    #[test]
    fn the_build_time_is_read_from_the_signed_comment() {
        assert_eq!(
            built_in_comment("Trek 0.4.81-beta.2 darwin-aarch64 built=1797026580"),
            Some(1_797_026_580)
        );
        assert_eq!(built_in_comment("Trek 0.4.81-beta.2 darwin-aarch64"), None);
        assert_eq!(built_in_comment("Trek 0.4.81 darwin-aarch64 built="), None);
        assert_eq!(
            built_in_comment("Trek 0.4.81 darwin-aarch64 built=soon"),
            None
        );
        assert_eq!(
            built_in_comment("Trek 0.4.81 darwin-aarch64 built=-5"),
            None
        );
        assert_eq!(
            built_in_signature(&signature_saying("Trek 1.0.0 linux-x86_64 built=42")),
            Some(42)
        );
        assert_eq!(built_in_signature("not a signature"), None);
        // The version and platform checks read past it, as every Trek before this one does.
        let one = semver::Version::parse("1.0.0").unwrap();
        assert!(comment_names("Trek 1.0.0 linux-x86_64 built=42", &one, "linux-x86_64").is_ok());
        assert_eq!(built_from(Some(" 42\n")), Some(42));
        assert_eq!(built_from(Some("")), None);
        assert_eq!(built_from(None), None);
    }

    #[test]
    fn an_update_of_later_code_stages_whatever_its_version() {
        let nightly = build("0.4.81-nightly.20261211", Some(MORNING));
        let beta = build("0.4.81-beta.2", Some(EVENING));
        check_version(&beta.version, &beta, &nightly).unwrap();
        let older = check_version(&nightly.version, &nightly, &beta).unwrap_err();
        assert!(older.to_string().contains("isn't newer"), "{older}");
        let other = check_version(&nightly.version, &beta, &nightly).unwrap_err();
        assert!(other.to_string().contains("not 0.4.81-beta.2"), "{other}");
    }

    #[tokio::test]
    async fn a_download_whose_signature_says_another_build_time_is_refused() {
        let platform = platform_key();
        let update = AvailableUpdate {
            version: semver::Version::parse("99.0.0").unwrap(),
            built: Some(EVENING),
            notes: String::new(),
            pub_date: String::new(),
            artifact: Artifact {
                url: "https://example.invalid/Trek.tar.gz".into(),
                sha256: String::new(),
                signature: signature_saying(&format!(
                    "Trek 99.0.0 {platform} built={NEXT_MORNING}"
                )),
            },
        };
        let err = download(&update, &AtomicBool::new(false), |_| {})
            .await
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("doesn't match what the feed offered"),
            "{err}"
        );
    }

    #[test]
    fn a_signature_names_this_platform() {
        let v = |s: &str| semver::Version::parse(s).unwrap();
        let one = v("1.0.0");
        assert!(comment_names("Trek 1.0.0 linux-x86_64", &one, "linux-x86_64").is_ok());
        assert!(comment_names("Trek v1.0.0 darwin-aarch64", &one, "darwin-aarch64").is_ok());
        let other = comment_names("Trek 1.0.0 linux-aarch64", &one, "linux-x86_64").unwrap_err();
        assert!(
            other.to_string().contains("another kind of computer"),
            "{other}"
        );
        assert!(comment_names("Trek 1.0.0", &one, "darwin-x86_64").is_err());
        assert!(comment_names("Trek 1.0.0 darwin-aarch64x", &one, "darwin-aarch64").is_err());
        let older = comment_names("Trek 0.9.0 linux-x86_64", &one, "linux-x86_64").unwrap_err();
        assert!(older.to_string().contains("another version"), "{older}");
    }

    #[test]
    fn signature_must_name_the_offered_version() {
        let v = |s: &str| semver::Version::parse(s).unwrap();
        assert!(signature_for("", &v("1.0.0")).is_err());
        assert!(signature_for("garbage", &v("1.0.0")).is_err());
        // The fixture's trusted comment is "Trek test fixture": no version in it.
        assert!(
            signature_for(FIXTURE_SIG, &v("1.0.0"))
                .err()
                .unwrap()
                .to_string()
                .contains("another version")
        );
    }

    fn write_app(app: &Path, id: &str, version: &str) {
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleVersion</key><string>{version}</string></dict></plist>"#
        );
        std::fs::write(app.join("Contents/Info.plist"), plist).unwrap();
        std::fs::write(app.join("Contents/v"), version).unwrap();
    }

    fn contents(app: &Path) -> String {
        std::fs::read_to_string(app.join("Contents/v")).unwrap()
    }

    #[test]
    fn the_newest_feed_wins_and_failing_feeds_are_skipped() {
        let current = Build::from(semver::Version::parse("0.2.0").unwrap());
        let picked = newest(
            vec![
                Ok(manifest("0.3.0-beta.1")),
                Err(anyhow!("offline")),
                Ok(manifest("0.2.1")),
            ],
            &current,
            None,
            Channel::Beta,
        )
        .unwrap();
        assert_eq!(found(picked), ("update", "0.3.0-beta.1".into()));
        // A version rolled back from isn't offered again; the next best is.
        let skipped = semver::Version::parse("0.3.0-beta.1").unwrap();
        let picked = newest(
            vec![Ok(manifest("0.3.0-beta.1")), Ok(manifest("0.2.1"))],
            &current,
            Some(&skipped),
            Channel::Beta,
        )
        .unwrap();
        assert_eq!(found(picked), ("update", "0.2.1".into()));
        assert_eq!(
            found(
                newest(
                    vec![Ok(manifest("0.1.0")), Err(anyhow!("404"))],
                    &current,
                    None,
                    Channel::Stable
                )
                .unwrap()
            )
            .0,
            "nothing",
            "one feed answered: up to date"
        );
        let all_failed = newest(
            vec![Err(anyhow!("no release yet")), Err(anyhow!("offline"))],
            &current,
            None,
            Channel::Stable,
        );
        assert_eq!(all_failed.err().unwrap().to_string(), "no release yet");
    }

    #[test]
    fn each_channel_is_offered_its_own_and_steadier_releases_only() {
        // The feeds as published on 2026-10-26: beta and nightly behind the latest stable.
        let published = || {
            vec![
                Ok(manifest("0.4.15-nightly.20261025.2")),
                Ok(manifest("0.4.1-beta.4")),
                Ok(manifest("0.4.16")),
            ]
        };
        let pick = |current: &str, channel, feeds: Vec<Result<Manifest>>| {
            let current = Build::from(semver::Version::parse(current).unwrap());
            found(newest(feeds, &current, None, channel).unwrap())
        };
        for channel in [Channel::Stable, Channel::Beta, Channel::Nightly] {
            assert_eq!(
                pick("0.4.15", channel, published()),
                ("update", "0.4.16".into()),
                "no newer beta or nightly: the stable release, on {channel:?} too"
            );
        }
        // A nightly newer than the stable release: nightly users only.
        let ahead = || {
            vec![
                Ok(manifest("0.4.17-nightly.20261027")),
                Ok(manifest("0.4.17-beta.1")),
                Ok(manifest("0.4.16")),
            ]
        };
        assert_eq!(pick("0.4.16", Channel::Stable, ahead()).0, "nothing");
        assert_eq!(
            pick("0.4.16", Channel::Beta, ahead()),
            ("update", "0.4.17-beta.1".into())
        );
        assert_eq!(
            pick("0.4.16", Channel::Nightly, ahead()),
            ("update", "0.4.17-nightly.20261027".into())
        );
        // One manifest for every channel (a `.json` feed), or a feed serving the wrong channel's
        // release: a stable or beta user isn't given a nightly, built or on its way.
        for channel in [Channel::Stable, Channel::Beta] {
            assert_eq!(
                pick(
                    "0.4.16",
                    channel,
                    vec![Ok(manifest("0.4.17-nightly.20261027"))]
                ),
                ("nothing", String::new()),
                "{channel:?}"
            );
            assert_eq!(
                pick(
                    "0.4.16",
                    channel,
                    vec![Ok(elsewhere("0.4.17-nightly.20261027"))]
                )
                .0,
                "nothing",
                "{channel:?}"
            );
        }
        assert_eq!(
            pick(
                "0.4.16",
                Channel::Stable,
                vec![Ok(manifest("0.4.17-beta.1"))]
            )
            .0,
            "nothing"
        );
        // Running a nightly and back on stable: the next stable release, never a step back.
        assert_eq!(
            pick("0.4.15-nightly.20261025.2", Channel::Stable, published()),
            ("update", "0.4.16".into())
        );
        assert_eq!(
            pick(
                "0.4.17-nightly.20261027",
                Channel::Stable,
                vec![Ok(manifest("0.4.16"))]
            )
            .0,
            "nothing"
        );
    }

    #[test]
    fn network_failures_are_transient_and_bad_releases_are_not() {
        let net = anyhow::Error::new(NetError("couldn't connect to github.com".into()))
            .context("download");
        assert!(is_transient(&net));
        assert_eq!(why(&net), "couldn't connect to github.com");
        assert!(!is_transient(&anyhow!(
            "the update's signature doesn't match; it was not installed"
        )));
    }

    #[test]
    fn swap_exchanges_bundles() {
        let dir = scratch("swap");
        let (new, old) = (dir.join("incoming.app"), dir.join("Trek.app"));
        write_app(&new, "dev.trek.Trek", "new");
        write_app(&old, "dev.trek.Trek", "old");
        let replaced = swap(&new, &old).unwrap();
        assert_eq!(
            (contents(&old), contents(&replaced)),
            ("new".into(), "old".into())
        );
        // Nothing to swap with: an error, and the bundle is untouched.
        assert!(swap(&dir.join("missing.app"), &old).is_err());
        assert_eq!(contents(&old), "new");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The Dock's tile follows the bundle's folder wherever it moves: the folder at the install
    /// must stay the same one, or the tile goes with the old version into the backup and the
    /// relaunched Trek gets a second icon.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_update_keeps_the_installed_bundles_folder_in_place() {
        use std::os::unix::fs::MetadataExt as _;
        let dir = scratch("same-folder");
        let (apps, updates) = (dir.join("Applications"), dir.join("updates"));
        let bundle = apps.join("Trek.app");
        write_app(&bundle, "dev.trek.Trek", "0.2.0");
        let folder = std::fs::metadata(&bundle).unwrap().ino();
        let staged = new_download_dir(&updates).unwrap().join("Trek.app");
        write_app(&staged, "dev.trek.Trek", "0.2.1");
        let backup = install_into(&staged, &bundle, &updates).unwrap().unwrap();
        assert_eq!(contents(&bundle), "0.2.1");
        assert_eq!(contents(&backup), "0.2.0");
        assert_eq!(
            std::fs::metadata(&bundle).unwrap().ino(),
            folder,
            "the install is still the same folder"
        );
        assert_ne!(std::fs::metadata(&backup).unwrap().ino(), folder);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn swap_by_rename_puts_the_app_back_when_it_fails() {
        let dir = scratch("rename");
        let work = dir.join(".Trek.app.update");
        let (new, old) = (work.join("Trek.app"), dir.join("Trek.app"));
        write_app(&new, "dev.trek.Trek", "new");
        write_app(&old, "dev.trek.Trek", "old");
        let replaced = swap_by_rename(&new, &old).unwrap();
        assert_eq!(
            (contents(&old), contents(&replaced)),
            ("new".into(), "old".into())
        );
        assert!(replaced.starts_with(&work));
        assert!(swap_by_rename(&work.join("missing.app"), &old).is_err());
        assert_eq!(
            contents(&old),
            "new",
            "restored after a failed second rename"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn bundle_check_refuses_other_apps_versions_and_downgrades() {
        let dir = scratch("bundle");
        let app = dir.join("Trek.app");
        let v = |s: &str| semver::Version::parse(s).unwrap();
        write_app(&app, "dev.trek.Trek", "0.2.1");
        check_bundle(
            &app,
            "dev.trek.Trek",
            &v("0.2.1").into(),
            &v("0.2.0").into(),
        )
        .unwrap();
        assert!(
            check_bundle(
                &app,
                "dev.trek.Trek",
                &v("0.2.2").into(),
                &v("0.2.0").into()
            )
            .is_err(),
            "not the advertised version"
        );
        assert!(
            check_bundle(
                &app,
                "dev.trek.Trek",
                &v("0.2.1").into(),
                &v("0.2.1").into()
            )
            .is_err(),
            "not newer"
        );
        assert!(
            check_bundle(
                &app,
                "com.example.Other",
                &v("0.2.1").into(),
                &v("0.2.0").into()
            )
            .is_err(),
            "another app"
        );
        write_app(&app, "dev.trek.Trek", "0.3.0-beta.2");
        check_bundle(
            &app,
            "dev.trek.Trek",
            &v("0.3.0-beta.2").into(),
            &v("0.2.1").into(),
        )
        .unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn install_swaps_keeps_one_backup_and_never_downgrades() {
        let dir = scratch("install");
        let (apps, updates) = (dir.join("Applications"), dir.join("updates"));
        let bundle = apps.join("Trek.app");
        write_app(&bundle, "dev.trek.Trek", "0.2.0");
        let stage_new = |version: &str| {
            let app = new_download_dir(&updates).unwrap().join("Trek.app");
            write_app(&app, "dev.trek.Trek", version);
            app
        };

        let staged = stage_new("0.2.1");
        assert_eq!(
            install_into(&staged, &bundle, &updates).unwrap(),
            Some(updates.join("previous.noindex/Trek.app"))
        );
        assert_eq!(contents(&bundle), "0.2.1");
        assert_eq!(
            contents(&updates.join("previous.noindex/Trek.app")),
            "0.2.0"
        );
        assert!(
            !download_dir_of(&staged).unwrap().exists(),
            "the download folder is gone"
        );
        assert!(!apps.join(".Trek.app.update").exists());
        assert_eq!(
            std::fs::read_to_string(updates.join("updated-from")).unwrap(),
            crate::VERSION
        );

        // The next update replaces the backup: there's only ever one.
        install_into(&stage_new("0.2.2"), &bundle, &updates).unwrap();
        assert_eq!(
            (
                contents(&bundle),
                contents(&updates.join("previous.noindex/Trek.app"))
            ),
            ("0.2.2".into(), "0.2.1".into())
        );

        // Something newer is already installed (another copy updated it): left alone, staged copy dropped.
        std::fs::remove_file(updates.join("updated-from")).unwrap();
        let older = stage_new("0.2.1");
        assert_eq!(
            install_into(&older, &bundle, &updates).unwrap(),
            None,
            "no backup to roll back to"
        );
        assert_eq!(contents(&bundle), "0.2.2");
        assert!(!older.exists());
        assert!(
            !updates.join("updated-from").exists(),
            "nothing was installed"
        );

        let gone = updates.join("download-1-0.noindex/Trek.app");
        assert!(
            install_into(&gone, &bundle, &updates)
                .err()
                .unwrap()
                .to_string()
                .contains("gone")
        );
        assert_eq!(
            std::fs::read_dir(&apps).unwrap().count(),
            1,
            "only Trek.app next to the bundle"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn after_launch_clears_only_downloads_of_exited_processes() {
        let dir = scratch("after-launch");
        let mut exited = std::process::Command::new(trek_test_fixtures::bin("fixture"))
            .arg("exit")
            .spawn()
            .unwrap();
        exited.wait().unwrap();
        let mine = new_download_dir(&dir).unwrap();
        let theirs = dir.join(format!("download-{}-0.noindex", exited.id()));
        std::fs::create_dir_all(theirs.join("Trek.app")).unwrap();
        std::fs::create_dir_all(dir.join("previous.noindex/Trek.app")).unwrap();
        std::fs::write(dir.join("updated-from"), "0.0.1").unwrap();

        assert_eq!(after_launch_in(&dir).as_deref(), Some("0.0.1"));
        assert!(mine.exists(), "a running process's download stays");
        assert!(!theirs.exists());
        assert!(
            dir.join("previous.noindex/Trek.app").exists(),
            "the backup stays"
        );
        assert_eq!(after_launch_in(&dir), None, "reported once");
        std::fs::write(dir.join("updated-from"), crate::VERSION).unwrap();
        assert_eq!(after_launch_in(&dir), None, "not an update");
        assert_eq!(download_owner("download-123-4.noindex"), Some(123));
        assert_eq!(download_owner("previous.noindex"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Windows hands a dead process's id to the next one soon: a download folder named for an id
    /// isn't the process's that has it now when that process started after the folder was made.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn after_launch_clears_a_download_whose_id_is_another_process_s_now() {
        let dir = scratch("reused-id");
        let made = dir.join("download-made-0.noindex");
        std::fs::create_dir_all(made.join("stage")).unwrap();
        // Start times are read to the second, with a second's slack.
        std::thread::sleep(std::time::Duration::from_millis(2200));
        let mut later = std::process::Command::new(trek_test_fixtures::bin("fixture"))
            .args(["sleep", "30"])
            .spawn()
            .unwrap();
        // Renamed for the later process: a folder keeps the time it was made.
        let reused = dir.join(format!("download-{}-0.noindex", later.id()));
        std::fs::rename(&made, &reused).unwrap();
        let mine = new_download_dir(&dir).unwrap();

        after_launch_in(&dir);
        let _ = later.kill();
        let _ = later.wait();
        assert!(
            !reused.exists(),
            "older than the process with its id: not its"
        );
        assert!(mine.exists(), "this process's own download stays");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_process_that_started_after_a_folder_was_made_did_not_make_it() {
        assert!(started_after(1_000, 990));
        assert!(!started_after(990, 1_000), "started first: it may have");
        assert!(!started_after(1_001, 1_000), "a second's slack");
    }

    #[cfg(unix)]
    #[test]
    fn relaunch_helper_restores_the_backup_when_the_new_app_wont_open() {
        let dir = scratch("relaunch");
        let (bundle, backup) = (dir.join("Trek.app"), dir.join("previous.noindex/Trek.app"));
        write_app(&bundle, "dev.trek.Trek", "new");
        write_app(&backup, "dev.trek.Trek", "old");
        let mut exited = std::process::Command::new(trek_test_fixtures::bin("fixture"))
            .arg("exit")
            .spawn()
            .unwrap();
        exited.wait().unwrap();
        let skip = dir.join(SKIP_MARKER);
        // The "opener" is `fixture exit <code>`: the app opens or it doesn't.
        let fixture = trek_test_fixtures::bin("fixture");
        let fixture = fixture.to_str().unwrap();
        let helper = |backup: Option<&Path>, code: &str| {
            relaunch_command(
                exited.id(),
                &bundle,
                backup,
                &skip,
                "0.2.1",
                fixture,
                &["exit".into(), code.into()],
            )
            .status()
            .unwrap()
        };

        assert!(helper(Some(&backup), "0").success());
        assert_eq!(contents(&bundle), "new", "opened: nothing moves");
        assert!(backup.exists());
        assert!(!skip.exists());

        // Nothing was replaced (the app on disk was already newer): a backup from an earlier
        // update must not go back.
        helper(None, "1");
        assert_eq!(contents(&bundle), "new");
        assert!(backup.exists());

        helper(Some(&backup), "1");
        assert_eq!(contents(&bundle), "old", "the backup is back in place");
        assert!(!backup.exists());
        assert!(!dir.join("Trek.app.failed").exists());
        // The version it went back to won't install the one that failed again.
        assert_eq!(
            skipped_version(&dir).map(|v| v.to_string()).as_deref(),
            Some("0.2.1")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_releases_somewhere_writable_update_themselves() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = scratch("blocker");
        let app = dir.join("apps/Trek.app");
        write_app(&app, "dev.trek.Trek", "0.2.0");
        // script/bundle.sh on its own: a local build, whatever its version says.
        assert!(!is_release(&app));
        assert_eq!(blocker_for(&app, false), Some(Blocker::DevBuild));
        let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
        std::fs::write(
            app.join("Contents/Info.plist"),
            plist.replace("</dict>", "<key>TrekRelease</key><true/></dict>"),
        )
        .unwrap();
        assert!(is_release(&app));
        assert_eq!(blocker_for(&app, true), None);
        assert_eq!(
            blocker_for(
                Path::new("/private/var/folders/x/AppTranslocation/y/d/Trek.app"),
                true
            ),
            Some(Blocker::Translocated)
        );
        // A folder this user can't write to: nothing would ever install.
        std::fs::set_permissions(dir.join("apps"), std::fs::Permissions::from_mode(0o555)).unwrap();
        assert_eq!(blocker_for(&app, true), Some(Blocker::ReadOnlyLocation));
        std::fs::set_permissions(dir.join("apps"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn writable_means_files_can_be_created_there() {
        let dir = scratch("writable");
        assert!(writable(&dir));
        let file = dir.join("f");
        std::fs::write(&file, "x").unwrap();
        assert!(writable(&file));
        assert!(!writable(&dir.join("missing")));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "x",
            "probing leaves files alone"
        );
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "and leaves no probe behind"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---------- Windows ----------

    #[cfg(windows)]
    #[test]
    fn windows_builds_ask_for_the_windows_artifact() {
        assert_eq!(
            platform_key(),
            format!("windows-{}", std::env::consts::ARCH)
        );
        if cfg!(target_arch = "x86_64") {
            assert_eq!(platform_key(), "windows-x86_64");
        }
        // The test binary sits in cargo's output: a development build, which never updates.
        assert_eq!(blocker(), Some(Blocker::DevBuild));
        assert_eq!(
            archive_name(&semver::Version::new(0, 4, 1)),
            "Trek-0.4.1.zip"
        );
    }

    /// A Windows install: Trek's three files in a folder of their own.
    fn trek_folder(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        for f in TREK_FILES {
            std::fs::write(dir.join(f), *f).unwrap();
        }
    }

    #[test]
    fn a_windows_install_updates_only_as_a_release_in_a_folder_of_its_own_the_user_owns() {
        let dir = scratch("win-blocker");
        let (root, program_files) = (dir.join("Programs").join("Trek"), dir.join("Program Files"));
        trek_folder(&root);
        let protected = [program_files.clone()];
        // Nothing guarded by ransomware protection here (`a_windows_install_in_a_guarded_folder_says_so`).
        let blocker_for = |root: &Path, release: bool, protected: &[PathBuf]| {
            windows_blocker_for(root, release, protected, &[], Some(false))
        };
        assert_eq!(blocker_for(&root, true, &protected), None);
        assert_eq!(
            blocker_for(&root, false, &protected),
            Some(Blocker::DevBuild)
        );

        // Program Files, however it's spelled, and Windows's app store folder.
        let installed = program_files.join("Trek");
        trek_folder(&installed);
        assert_eq!(
            blocker_for(&installed, true, &protected),
            Some(Blocker::ProtectedFolder)
        );
        let shouting = PathBuf::from(installed.to_string_lossy().to_uppercase());
        assert_eq!(
            blocker_for(&shouting, true, &protected),
            Some(Blocker::ProtectedFolder)
        );
        let store = dir.join("WindowsApps").join("Trek_1.0_x64");
        trek_folder(&store);
        assert_eq!(
            blocker_for(&store, true, &[]),
            Some(Blocker::ProtectedFolder)
        );

        // Unzipped straight into Downloads: the folder isn't Trek's to replace.
        std::fs::write(root.join("holiday.jpg"), "x").unwrap();
        assert_eq!(
            blocker_for(&root, true, &protected),
            Some(Blocker::SharedFolder)
        );
        std::fs::remove_file(root.join("holiday.jpg")).unwrap();
        std::fs::create_dir(root.join("projects")).unwrap();
        assert_eq!(
            blocker_for(&root, true, &protected),
            Some(Blocker::SharedFolder)
        );
        std::fs::remove_dir(root.join("projects")).unwrap();
        std::fs::remove_file(root.join("trek-mcp.exe")).unwrap();
        assert_eq!(
            blocker_for(&root, true, &protected),
            None,
            "an older release's folder, without a file, is still Trek's own"
        );
        std::fs::remove_file(root.join("trek.exe")).unwrap();
        assert_eq!(
            blocker_for(&root, true, &protected),
            Some(Blocker::SharedFolder),
            "no trek.exe: not an install"
        );

        assert!(is_cargo_output(&{
            let target = dir.join("target").join("debug");
            std::fs::create_dir_all(target.join(".fingerprint")).unwrap();
            std::fs::create_dir_all(target.join("deps")).unwrap();
            target.join("deps")
        }));
        assert!(!is_cargo_output(&root));
        for b in [
            Blocker::ProtectedFolder,
            Blocker::SharedFolder,
            Blocker::GuardedFolder(KnownFolder::Desktop),
        ] {
            assert!(
                b.message().ends_with("to get updates."),
                "{b:?} says what to do"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Refuse creating files in `dir` (or allow it again), as Controlled folder access does to a
    /// program it doesn't trust: access denied.
    fn refuse_writes(dir: &Path, refuse: bool) {
        #[cfg(windows)]
        {
            // A deny entry for Everyone on the folder itself (not inherited): no file or folder
            // can be added to it.
            let mut icacls = std::process::Command::new("icacls");
            icacls.arg(dir);
            if refuse {
                icacls.args(["/deny", "*S-1-1-0:(WD,AD)"])
            } else {
                icacls.args(["/remove:d", "*S-1-1-0"])
            };
            let out = icacls.output().unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(
                dir,
                std::fs::Permissions::from_mode(if refuse { 0o555 } else { 0o755 }),
            )
            .unwrap();
        }
    }

    #[test]
    fn a_windows_install_in_a_guarded_folder_says_so() {
        let dir = scratch("win-guarded");
        let documents = dir.join("OneDrive").join("Documents");
        let root = documents
            .join("Trek")
            .join("Trek-0.4.1-beta.1-windows-x86_64");
        trek_folder(&root);
        let guarded = [
            (KnownFolder::Desktop, dir.join("OneDrive").join("Desktop")),
            (KnownFolder::Documents, documents.clone()),
        ];
        let blocked = |root: &Path, cfa_on: Option<bool>| {
            windows_blocker_for(root, true, &[], &guarded, cfa_on)
        };
        let in_documents = Some(Blocker::GuardedFolder(KnownFolder::Documents));

        // Controlled folder access on: certain, whether or not Trek itself may write there (each
        // program is judged on its own, and the helper an update brings is a new one).
        assert_eq!(blocked(&root, Some(true)), in_documents);
        assert_eq!(
            blocked(&root, Some(false)),
            None,
            "off, or only auditing: it updates as anywhere else"
        );
        assert_eq!(
            blocked(&root, None),
            None,
            "can't tell, and writing there works: it tries"
        );
        let elsewhere = dir.join("Trek");
        trek_folder(&elsewhere);
        assert_eq!(
            blocked(&elsewhere, Some(true)),
            None,
            "not in a guarded folder"
        );
        assert_eq!(
            blocked(&documents, Some(true)),
            in_documents,
            "unzipped straight into Documents"
        );

        // After Program Files and links, before a folder holding more than Trek: moving Trek to a
        // folder of its own deals with both.
        assert_eq!(
            windows_blocker_for(&root, true, &[documents.clone()], &guarded, Some(true)),
            Some(Blocker::ProtectedFolder)
        );
        std::fs::write(root.join("notes.txt"), "x").unwrap();
        assert_eq!(blocked(&root, Some(true)), in_documents);
        std::fs::remove_file(root.join("notes.txt")).unwrap();

        // Can't tell, and writing there is refused: guarded. Outside a guarded folder (or with it
        // off) the same refusal is a folder Trek can't write to.
        refuse_writes(&root, true);
        let (unknown, off) = (blocked(&root, None), blocked(&root, Some(false)));
        refuse_writes(&root, false);
        assert_eq!(
            (unknown, off),
            (in_documents, Some(Blocker::ReadOnlyLocation))
        );
        assert!(
            probe_dir(&root).is_ok() && std::fs::read_dir(&root).unwrap().count() == 3,
            "and the probe leaves nothing behind"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_guarded_folder_message_names_the_folder_and_one_to_move_to() {
        let m = Blocker::GuardedFolder(KnownFolder::Documents).message();
        assert!(m.starts_with("Trek is in Documents, which Windows's ransomware protection (Controlled folder access) guards, so it can't update itself there."), "{m}");
        assert!(guarded_advice(None).contains(r"such as C:\Users\<you>\Trek, to get updates."));
        if cfg!(windows) {
            assert_eq!(
                guarded_advice(Some(Path::new(r"C:\Users\alexj"))),
                r"Move the Trek folder to one of its own, such as C:\Users\alexj\Trek, to get updates."
            );
        }
        assert!(
            Blocker::GuardedFolder(KnownFolder::Music).may_pass()
                && Blocker::ReadOnlyLocation.may_pass()
        );
        assert!(
            !Blocker::SharedFolder.may_pass() && !Blocker::DevBuild.may_pass(),
            "where Trek is doesn't change while it runs"
        );
    }

    #[test]
    fn guarded_folders_are_where_windows_says_and_in_onedrive() {
        let p = |s: &str| {
            PathBuf::from(if cfg!(windows) {
                format!("C:{s}")
            } else {
                s.replace('\\', "/")
            })
        };
        // Documents moved to OneDrive (Known Folder Move); Favorites only in the registry.
        let known = |f: KnownFolder| match f {
            KnownFolder::Documents => vec![p(r"\Users\me\OneDrive\Documents")],
            KnownFolder::Favorites => vec![p(r"\Users\me\Favorites"), PathBuf::from("relative")],
            _ => vec![],
        };
        let places = guarded_places(
            known,
            &[p(r"\Users\me\OneDrive"), p(r"\Users\me\OneDrive - Work")],
        );
        let of = |f: KnownFolder| {
            places
                .iter()
                .filter(|(k, _)| *k == f)
                .map(|(_, path)| path.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of(KnownFolder::Documents),
            [
                p(r"\Users\me\OneDrive\Documents"),
                p(r"\Users\me\OneDrive - Work\Documents")
            ],
            "each once"
        );
        assert_eq!(
            of(KnownFolder::Pictures),
            [
                p(r"\Users\me\OneDrive\Pictures"),
                p(r"\Users\me\OneDrive - Work\Pictures")
            ]
        );
        assert_eq!(
            of(KnownFolder::Favorites)[0],
            p(r"\Users\me\Favorites"),
            "a relative path is never a guarded folder"
        );
        assert_eq!(places.len(), 1 + 6 * 2);
    }

    #[test]
    fn controlled_folder_access_is_on_only_when_it_blocks() {
        assert_eq!(cfa_setting(Ok(None), Ok(Some(1))), Some(true));
        assert_eq!(
            cfa_setting(Ok(None), Ok(Some(2))),
            Some(false),
            "audit mode blocks nothing"
        );
        assert_eq!(cfa_setting(Ok(None), Ok(Some(0))), Some(false));
        assert_eq!(
            cfa_setting(Ok(None), Ok(None)),
            Some(false),
            "never set: off"
        );
        assert_eq!(
            cfa_setting(Ok(Some(0)), Ok(Some(1))),
            Some(false),
            "Group Policy wins"
        );
        assert_eq!(cfa_setting(Ok(Some(1)), Err(())), Some(true));
        assert_eq!(cfa_setting(Err(()), Ok(Some(1))), Some(true));
        assert_eq!(
            cfa_setting(Err(()), Ok(Some(0))),
            None,
            "a policy Trek can't read may turn it on"
        );
        assert_eq!(cfa_setting(Ok(None), Err(())), None);
        assert_eq!(
            expand_env(r"%USERPROFILE%\Favorites", |k| (k == "USERPROFILE")
                .then(|| r"C:\Users\me".into())),
            r"C:\Users\me\Favorites"
        );
        assert_eq!(expand_env(r"%NOPE%\x %", |_| None), r"%NOPE%\x %");
    }

    #[test]
    fn controlled_folder_access_enforces_nothing_while_defender_isnt_scanning() {
        // A real laptop, 2026-10-11: the setting says on, real-time protection was switched off.
        let defender = |state: u32| (DEFENDER_PRODUCT.to_lowercase(), state);
        let (on, off_state) = (0x61100, 0x60100);
        assert!(product_is_on(on) && !product_is_on(off_state));
        let no_switches = [
            Ok(None),
            Ok(None),
            Ok(Some(0)),
            Ok(None),
            Ok(Some(0)),
            Ok(None),
        ];
        let third_party = ("{00000000-0000-0000-0000-000000000001}".to_string(), on);

        assert_eq!(
            real_time_state(&no_switches, Ok(vec![defender(on)])),
            Some(true)
        );
        // Switched off in Windows Security: its switch, or its entry in the antivirus list.
        let switched = [
            Ok(Some(1)),
            Ok(None),
            Ok(None),
            Ok(None),
            Ok(None),
            Ok(None),
        ];
        assert_eq!(
            real_time_state(&switched, Ok(vec![defender(on)])),
            Some(false)
        );
        assert_eq!(
            real_time_state(&switched, Err(())),
            Some(false),
            "whatever else can't be read"
        );
        assert_eq!(
            real_time_state(&no_switches, Ok(vec![defender(off_state)])),
            Some(false)
        );
        // Group Policy, or an antispyware switch an old installer left behind.
        for at in 0..no_switches.len() {
            let mut one = no_switches.clone();
            one[at] = Ok(Some(1));
            assert_eq!(
                real_time_state(&one, Ok(vec![defender(on)])),
                Some(false),
                "switch {at}"
            );
        }
        // Can't tell: a value or the list unreadable, Defender not in it, or another product on
        // beside it (Defender runs passively under it).
        let mut unreadable = no_switches.clone();
        unreadable[3] = Err(());
        assert_eq!(real_time_state(&unreadable, Ok(vec![defender(on)])), None);
        assert_eq!(real_time_state(&no_switches, Err(())), None);
        assert_eq!(real_time_state(&no_switches, Ok(vec![])), None);
        assert_eq!(
            real_time_state(&no_switches, Ok(vec![third_party.clone()])),
            None
        );
        assert_eq!(
            real_time_state(&no_switches, Ok(vec![defender(on), third_party.clone()])),
            None
        );
        assert_eq!(
            real_time_state(
                &no_switches,
                Ok(vec![defender(on), (third_party.0.clone(), off_state)])
            ),
            Some(true),
            "a product that's off beside it changes nothing"
        );
        assert_eq!(
            real_time_state(&no_switches, Ok(vec![defender(off_state), third_party])),
            Some(false),
            "primary elsewhere, Defender off"
        );

        // The setting only matters when it's on, and then only while Defender is scanning.
        let asked = std::cell::Cell::new(0);
        let enforced = |setting, real_time: Option<bool>| {
            asked.set(0);
            let answer = cfa_enforced(setting, || {
                asked.set(asked.get() + 1);
                real_time
            });
            (answer, asked.get())
        };
        assert_eq!(enforced(Some(true), Some(true)), (Some(true), 1));
        assert_eq!(
            enforced(Some(true), Some(false)),
            (Some(false), 1),
            "on, but nothing scans: nothing is guarded"
        );
        assert_eq!(
            enforced(Some(true), None),
            (None, 1),
            "can't tell: a refused write decides"
        );
        assert_eq!(
            enforced(Some(false), Some(true)),
            (Some(false), 0),
            "off or auditing: real-time protection isn't asked"
        );
        assert_eq!(enforced(None, Some(true)), (None, 0));
    }

    /// `trek-update` can't use Trek's list (it has no dependency on it), so it keeps its own: they
    /// must name the same folders, or the helper's words and Settings would disagree.
    #[cfg(windows)]
    #[test]
    fn the_helper_and_trek_guard_the_same_folders() {
        let same = |a: &Path, b: &Path| inside(a, b) && inside(b, a);
        let trek: Vec<(&str, PathBuf)> = guarded_folders()
            .into_iter()
            .map(|(f, p)| (f.name(), p))
            .collect();
        let helper = trek_update::guarded_folders();
        assert!(!helper.is_empty());
        for (name, path) in &helper {
            assert!(
                trek.iter().any(|(n, p)| n == name && same(p, path)),
                "Trek doesn't guard {name} {}: {trek:?}",
                path.display()
            );
        }
        for (name, path) in &trek {
            assert!(
                helper.iter().any(|(n, p)| n == name && same(p, path)),
                "the helper doesn't guard {name} {}: {helper:?}",
                path.display()
            );
        }
    }

    /// What this laptop says, for the record: run with `--ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "reads this machine's settings"]
    fn print_this_machines_guarded_folders() {
        println!(
            "controlled folder access enforced: {:?}",
            controlled_folder_access()
        );
        println!(
            "real-time protection: {:?}, antivirus products {:x?}",
            real_time_protection(),
            antivirus_products()
        );
        for (f, p) in guarded_folders() {
            println!("{f:?}: {}", p.display());
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_compare_as_windows_compares_them() {
        let pf = Path::new(r"C:\Program Files");
        assert!(inside(Path::new(r"c:\program files\Trek"), pf));
        assert!(inside(Path::new(r"\\?\C:\Program Files\Trek"), pf));
        assert!(inside(pf, pf));
        assert!(
            !inside(Path::new(r"C:\Program Files (x86)\Trek"), pf),
            "a sibling isn't inside"
        );
        assert!(!inside(Path::new(r"D:\Program Files\Trek"), pf));
        assert!(!inside(Path::new(r"C:\Users\me\Trek"), Path::new("")));
    }

    /// A zip with these entries: (name, contents); a name ending in `/` is a folder, `@target` a
    /// symlink to it.
    fn zip_of(path: &Path, entries: &[(&str, &str)]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in entries {
            if let Some(target) = body.strip_prefix('@') {
                z.add_symlink(*name, target, options).unwrap();
            } else if name.ends_with('/') {
                z.add_directory(*name, options).unwrap();
            } else {
                z.start_file(*name, options).unwrap();
                std::io::Write::write_all(&mut z, body.as_bytes()).unwrap();
            }
        }
        z.finish().unwrap();
    }

    const RELEASE: &[(&str, &str)] = &[
        ("trek.exe", "0.4.1"),
        ("trek-mcp.exe", "mcp"),
        ("trek-update.exe", "helper"),
    ];

    #[test]
    fn a_windows_release_unpacks_only_as_trek_s_flat_folder() {
        let dir = scratch("zip");
        let (archive, into) = (dir.join("a.zip"), dir.join("stage"));
        let unpack = |entries: &[(&str, &str)]| {
            zip_of(&archive, entries);
            unpack_release_zip(&archive, &into, 1 << 20).map_err(|e| e.to_string())
        };
        unpack(RELEASE).unwrap();
        assert_eq!(
            std::fs::read_to_string(into.join("trek-update.exe")).unwrap(),
            "helper"
        );
        assert_eq!(std::fs::read_dir(&into).unwrap().count(), 3);

        let refused = |entries: &[(&str, &str)], why: &str| {
            let e = unpack(entries).unwrap_err();
            assert!(e.contains(why), "{entries:?}: {e}");
        };
        refused(
            &[("trek.exe", "x"), ("trek-mcp.exe", "x")],
            "no trek-update.exe",
        );
        refused(
            &[
                ("Trek-0.4.1/trek.exe", "x"),
                ("Trek-0.4.1/trek-mcp.exe", "x"),
                ("Trek-0.4.1/trek-update.exe", "x"),
            ],
            "isn't Trek (Trek-0.4.1/trek.exe)",
        );
        refused(&[("../trek.exe", "x")], "isn't Trek");
        refused(&[("C:/Windows/trek.exe", "x")], "isn't Trek");
        refused(&[("trek.exe/", "")], "isn't Trek (trek.exe/)");
        refused(
            &[("trek.exe", "@C:/Windows/System32/cmd.exe")],
            "isn't Trek (trek.exe)",
        );
        refused(
            &[
                ("trek.exe", "x"),
                ("trek-mcp.exe", "x"),
                ("trek-update.exe", "x"),
                ("readme.txt", "x"),
            ],
            "more in it than Trek",
        );
        refused(&[("TREK.EXE", "x")], "isn't Trek");
        refused(&[(r"..\trek.exe", "x")], "isn't Trek");
        refused(&[(r"stage\trek.exe", "x")], "isn't Trek");
        refused(&[("trek.exe/..", "x")], "isn't Trek");
        refused(&[("trek.exe:evil", "x")], "isn't Trek");
        refused(&[("/trek.exe", "x")], "isn't Trek");
        assert!(
            !dir.join("trek.exe").exists() && !dir.join("evil").exists(),
            "nothing lands outside the stage folder"
        );
        let big = "x".repeat(600 * 1024);
        refused(
            &[("trek.exe", &big), ("trek-mcp.exe", &big)],
            "larger than Trek could be",
        );
        assert!(unpack(&[]).unwrap_err().contains("no trek.exe"));
        std::fs::write(&archive, "not a zip").unwrap();
        assert!(
            unpack_release_zip(&archive, &into, 1 << 20)
                .unwrap_err()
                .to_string()
                .contains("isn't a zip")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn staging_a_windows_release_checks_its_version_and_cleans_up_after_itself() {
        let updates = scratch("stage");
        let v = |s: &str| semver::Version::parse(s).unwrap();
        // The fake trek.exe says its version as its contents.
        let version_of =
            |exe: &Path| -> Result<semver::Version> { Ok(v(&std::fs::read_to_string(exe)?)) };
        let nobody = AtomicBool::new(false);
        let download = |entries: &[(&str, &str)]| {
            let archive = new_download_dir(&updates).unwrap().join("Trek-0.4.1.zip");
            zip_of(&archive, entries);
            archive
        };

        let archive = download(RELEASE);
        let staged = stage_zip(
            &archive,
            &v("0.4.1").into(),
            &v("0.4.0").into(),
            &nobody,
            version_of,
        )
        .unwrap();
        assert_eq!(staged, archive.with_file_name("stage"));
        assert!(!archive.exists(), "the archive is gone once unpacked");
        assert_eq!(
            download_dir_of(&staged),
            archive.parent(),
            "discard finds its download folder"
        );
        discard(&staged);
        assert!(!archive.parent().unwrap().exists());

        for (current, expected, why) in [
            ("0.4.0", "0.4.2", "contains version 0.4.1, not 0.4.2"),
            ("0.4.1", "0.4.1", "isn't newer"),
        ] {
            let archive = download(RELEASE);
            let e = stage_zip(
                &archive,
                &v(expected).into(),
                &v(current).into(),
                &nobody,
                version_of,
            )
            .unwrap_err();
            assert!(e.to_string().contains(why), "{e}");
            assert!(
                !archive.parent().unwrap().exists(),
                "a refused update leaves nothing behind"
            );
        }
        // The resource carries the whole semver, pre-release and all: a beta isn't its release.
        let beta = || {
            [
                ("trek.exe", "0.4.1-beta.1"),
                ("trek-mcp.exe", "x"),
                ("trek-update.exe", "x"),
            ]
        };
        let archive = download(&beta());
        assert!(
            stage_zip(
                &archive,
                &v("0.4.1-beta.1").into(),
                &v("0.4.0").into(),
                &nobody,
                version_of
            )
            .is_ok()
        );
        discard(&archive.with_file_name("stage"));
        let archive = download(&beta());
        assert!(
            stage_zip(
                &archive,
                &v("0.4.1").into(),
                &v("0.4.0").into(),
                &nobody,
                version_of
            )
            .unwrap_err()
            .to_string()
            .contains("not 0.4.1")
        );
        let archive = download(&[
            ("trek.exe", "0.4.1"),
            ("trek-mcp.exe", "x"),
            ("trek-update.exe", "x"),
            ("evil.dll", "x"),
        ]);
        assert!(
            stage_zip(
                &archive,
                &v("0.4.1").into(),
                &v("0.4.0").into(),
                &nobody,
                version_of
            )
            .is_err()
        );
        assert!(!archive.parent().unwrap().exists());
        let cancelled = AtomicBool::new(true);
        let archive = download(RELEASE);
        assert!(
            stage_zip(
                &archive,
                &v("0.4.1").into(),
                &v("0.4.0").into(),
                &cancelled,
                version_of
            )
            .is_err()
        );
        assert_eq!(std::fs::read_dir(&updates).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(updates);
    }

    #[cfg(windows)]
    #[test]
    fn versions_are_read_from_an_executables_version_resource() {
        // Every Windows DLL carries one, in four numbers rather than semver.
        let kernel32 =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\kernel32.dll");
        let v = exe_product_version(&kernel32).unwrap();
        assert!(v.starts_with("10.0."), "{v}");
        assert!(
            exe_version(&kernel32)
                .unwrap_err()
                .to_string()
                .contains("unreadable version")
        );
        assert!(
            exe_version(&fixture("archive.bin"))
                .unwrap_err()
                .to_string()
                .contains("has no version")
        );
    }

    #[test]
    fn installing_on_windows_waits_for_the_helper_unless_the_install_is_newer_already() {
        let dir = scratch("prepare");
        let (root, updates) = (dir.join("Trek"), dir.join("updates"));
        let v = |s: &str| semver::Version::parse(s).unwrap();
        let version_of =
            |exe: &Path| -> Result<semver::Version> { Ok(v(&std::fs::read_to_string(exe)?)) };
        trek_folder(&root);
        std::fs::write(root.join("trek.exe"), "0.4.0").unwrap();
        let stage_new = |version: &str| {
            let staged = new_download_dir(&updates).unwrap().join("stage");
            trek_folder(&staged);
            std::fs::write(staged.join("trek.exe"), version).unwrap();
            staged
        };

        let staged = stage_new("0.4.1");
        let installed = prepare_swap(&staged, &root, &updates, version_of).unwrap();
        assert_eq!(
            installed,
            Installed {
                bundle: root.clone(),
                backup: None,
                staged: Some(staged.clone())
            }
        );
        assert_eq!(
            std::fs::read_to_string(&root.join("trek.exe")).unwrap(),
            "0.4.0",
            "nothing moves while Trek runs"
        );
        assert_eq!(
            std::fs::read_to_string(updates.join(UPDATED_MARKER)).unwrap(),
            crate::VERSION
        );

        // Another copy of Trek got there first: the download goes, nothing is swapped.
        std::fs::remove_file(updates.join(UPDATED_MARKER)).unwrap();
        std::fs::write(root.join("trek.exe"), "0.4.2").unwrap();
        let older = stage_new("0.4.1");
        assert_eq!(
            prepare_swap(&older, &root, &updates, version_of)
                .unwrap()
                .staged,
            None
        );
        assert!(!download_dir_of(&older).unwrap().exists());
        assert!(!updates.join(UPDATED_MARKER).exists());
        assert!(
            prepare_swap(&older, &root, &updates, version_of)
                .unwrap_err()
                .to_string()
                .contains("gone")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_helper_is_told_what_to_swap_and_how_to_relaunch() {
        let (helper, root, staged, updates) = (
            Path::new("S/trek-update.exe"),
            Path::new("Apps/Trek"),
            Path::new("S"),
            Path::new("U"),
        );
        let vars = || {
            [
                ("TREK_DATA_DIR", "D"),
                ("TREK_MOCK_PROMPT", "plan"),
                ("TREK_BACKGROUND", "1"),
                ("RUST_LOG", "info"),
                ("PATH", "P"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
        };
        let args = |cmd: &std::process::Command| {
            cmd.get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        let env = |cmd: &std::process::Command| {
            cmd.get_envs()
                .map(|(k, v)| {
                    (
                        k.to_string_lossy().into_owned(),
                        v.map(|v| v.to_string_lossy().into_owned()),
                    )
                })
                .collect::<Vec<_>>()
        };

        let cmd = helper_command(
            helper,
            42,
            root,
            Some(staged),
            "0.4.1",
            updates,
            Some(false),
            vars(),
        );
        assert_eq!(cmd.get_program(), helper.as_os_str());
        assert_eq!(
            args(&cmd),
            [
                "--pid",
                "42",
                "--install",
                "Apps/Trek",
                "--from",
                crate::VERSION,
                "--updates",
                "U",
                "--staged",
                "S",
                "--to",
                "0.4.1",
                "--relaunch"
            ]
        );
        assert_eq!(
            cmd.get_current_dir(),
            Some(Path::new("Apps")),
            "never inside the install it renames"
        );
        let env = env(&cmd);
        assert!(
            env.contains(&("TREK_MOCK_PROMPT".into(), None)),
            "one-time flags don't fire again: {env:?}"
        );
        assert!(
            env.contains(&("TREK_BACKGROUND".into(), Some("1".into()))),
            "behind other windows, as this one was: {env:?}"
        );
        assert!(
            !env.iter().any(|(k, _)| k == "TREK_DATA_DIR" || k == "PATH"),
            "setup is inherited as it is: {env:?}"
        );

        // In front: no TREK_BACKGROUND, even though this launch had it.
        let cmd = helper_command(
            helper,
            42,
            root,
            Some(staged),
            "0.4.1",
            updates,
            Some(true),
            vars(),
        );
        assert!(env_of(&cmd, "TREK_BACKGROUND").is_some_and(|v| v.is_none()));
        // Quitting: swapped, not started.
        let cmd = helper_command(helper, 42, root, Some(staged), "", updates, None, vars());
        assert_eq!(args(&cmd).last().map(String::as_str), Some("S"));
    }

    fn env_of(cmd: &std::process::Command, key: &str) -> Option<Option<String>> {
        cmd.get_envs()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
    }

    #[test]
    fn what_updates_left_next_to_the_install_is_removed_and_nothing_else() {
        let dir = scratch("old");
        let root = dir.join("Trek");
        trek_folder(&root);
        for leftover in [
            "Trek.old-0.4.0",
            "trek.OLD-0.4.0-2",
            "Trek.old-failed-0.4.1",
        ] {
            trek_folder(&dir.join(leftover));
        }
        std::fs::create_dir(dir.join("Trek.old-empty")).unwrap();
        // Someone's own folders, whatever they're called, stay.
        let mine = dir.join("Trek.old-photos");
        std::fs::create_dir(&mine).unwrap();
        std::fs::write(mine.join("cat.jpg"), "x").unwrap();
        trek_folder(&dir.join("Trek.older"));
        trek_folder(&dir.join("Other.old-1"));
        std::fs::write(dir.join("Trek.old-notes.txt"), "x").unwrap();

        clean_old_installs(&root);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "Other.old-1",
                "Trek",
                "Trek.old-notes.txt",
                "Trek.old-photos",
                "Trek.older"
            ]
        );
        assert!(mine.join("cat.jpg").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_folder_named_like_a_leftover_that_holds_anything_of_theirs_survives() {
        let dir = scratch("old-mixed");
        let root = dir.join("Trek");
        trek_folder(&root);
        // Trek's three files and one more, or Trek's files inside a folder: not what an update left.
        let mixed = dir.join("Trek.old-backup");
        trek_folder(&mixed);
        std::fs::write(mixed.join("notes.txt"), "mine").unwrap();
        let nested = dir.join("Trek.old-nested");
        trek_folder(&nested.join("Trek"));
        let hidden = dir.join("Trek.old-hidden");
        trek_folder(&hidden);
        std::fs::write(hidden.join("desktop.ini"), "[.ShellClassInfo]").unwrap();
        clean_old_installs(&root);
        assert!(
            mixed.join("notes.txt").exists()
                && nested.join("Trek").join("trek.exe").exists()
                && hidden.join("desktop.ini").exists()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A junction `link` to `target`, made as a user would (`mklink /J`).
    #[cfg(windows)]
    fn junction(link: &Path, target: &Path) {
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "{}",
            String::from_utf8_lossy(&made.stdout)
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_leftover_that_is_a_junction_is_never_followed() {
        let dir = scratch("old-junction");
        let root = dir.join("Trek");
        trek_folder(&root);
        // A junction to somewhere that holds only Trek's files (the worst case: nothing in it
        // would stop the delete) and to a folder of the user's own.
        let (elsewhere, theirs) = (dir.join("elsewhere"), dir.join("theirs"));
        trek_folder(&elsewhere);
        std::fs::create_dir(&theirs).unwrap();
        std::fs::write(theirs.join("cat.jpg"), "x").unwrap();
        junction(&dir.join("Trek.old-0.4.0"), &elsewhere);
        junction(&dir.join("Trek.old-theirs"), &theirs);
        clean_old_installs(&root);
        for f in TREK_FILES {
            assert!(
                elsewhere.join(f).exists(),
                "{f} was deleted through a junction"
            );
        }
        assert!(theirs.join("cat.jpg").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_trek_folder_that_is_a_link_is_never_updated() {
        let dir = scratch("link-root");
        let (real, link) = (dir.join("real"), dir.join("Trek"));
        trek_folder(&real);
        assert_eq!(
            windows_blocker_for(&real, true, &[], &[], Some(false)),
            None
        );
        junction(&link, &real);
        assert!(is_link(&link) && !is_link(&real));
        // Before a guarded folder too: starting Trek from the folder itself comes first.
        let guarded = [(KnownFolder::Documents, dir.clone())];
        assert_eq!(
            windows_blocker_for(&link, true, &[], &guarded, Some(true)),
            Some(Blocker::LinkedFolder)
        );
        assert!(Blocker::LinkedFolder.message().ends_with("to get updates."));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn leftovers_are_cleared_a_while_after_start_not_during_the_helpers_watch() {
        // trek-update watches a new Trek for five seconds and may need the previous folder back.
        assert!(CLEAN_OLD_AFTER >= std::time::Duration::from_secs(15));
        let dir = scratch("old-later");
        let root = dir.join("Trek");
        trek_folder(&root);
        trek_folder(&dir.join("Trek.old-0.4.0"));
        let handle = clean_old_installs_later(root, std::time::Duration::from_millis(400));
        assert!(dir.join("Trek.old-0.4.0").exists(), "not at start");
        handle.join().unwrap();
        assert!(!dir.join("Trek.old-0.4.0").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_install_is_reported_once() {
        let dir = scratch("failed");
        assert_eq!(take_install_failure_in(&dir), None);
        std::fs::write(
            dir.join(INSTALL_FAILED),
            "Trek 0.4.1 didn't install: it's locked.\n",
        )
        .unwrap();
        assert_eq!(
            take_install_failure_in(&dir).as_deref(),
            Some("Trek 0.4.1 didn't install: it's locked.")
        );
        assert_eq!(take_install_failure_in(&dir), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `helper_reason` reads the helper's words: they must be the ones it writes, and its English
    /// the same.
    #[cfg(windows)]
    #[test]
    fn the_helpers_reasons_are_read_back() {
        let install = Path::new(r"C:\Users\me (x)\Documents\Trek");
        let denied = std::io::Error::from_raw_os_error(5);
        for (guarded, key) in [
            (Some("Documents"), "update-error-guarded"),
            (None, "update-error-maybe-guarded"),
        ] {
            let why = trek_update::refused_next_to(install, &denied, guarded);
            assert_eq!(helper_reason(&why), why);
            let text = format!("Trek 0.4.1 didn't install: {why}.");
            let read = install_failure(&text);
            assert_eq!(read, text);
            assert!(serde_json::to_string(&read).unwrap().contains(key));
        }
        let text = "the new version didn't install: Trek was still running after a minute; nothing was changed.";
        assert_eq!(install_failure(text), text);
    }

    #[test]
    fn relaunch_keeps_setup_but_not_launch_flags() {
        let vars = [
            ("TREK_DATA_DIR", "/tmp/trek-data"),
            ("TREK_UPDATE_PUBKEY", "RWQ…"),
            ("TREK_MOCK_AGENT", "1"),
            ("RUST_LOG", "warn,trek=info"),
            ("TREK_MOCK_PROMPT", "mock:long 60s"),
            ("TREK_OPEN_THREAD_WINDOW", "0199"),
            ("TREK_OPEN_SETTINGS", "updates"),
            ("TREK_OPEN_TOOL", "browser"),
            ("TREK_ONBOARDING", "1"),
            ("TREK_FORCE_ACTIVE", "1"),
            ("TREK_BACKGROUND", "1"),
            ("HOME", "/Users/me"),
        ];
        let from = |foreground| {
            relaunch_env_from(
                vars.iter().map(|(k, v)| (k.to_string(), v.to_string())),
                foreground,
            )
        };
        let keys = |env: Vec<(String, String)>| env.into_iter().map(|(k, _)| k).collect::<Vec<_>>();
        assert_eq!(
            keys(from(true)),
            ["TREK_DATA_DIR", "TREK_MOCK_AGENT", "RUST_LOG"]
        );
        // In the background it opens behind other apps again, whatever this launch was.
        let env = from(false);
        assert!(env.contains(&("TREK_DATA_DIR".into(), "/tmp/trek-data".into())));
        assert_eq!(env.last(), Some(&("TREK_BACKGROUND".into(), "1".into())));
        assert_eq!(
            env.iter().filter(|(k, _)| k == "TREK_BACKGROUND").count(),
            1
        );
    }

    #[test]
    fn a_blockers_cause_is_its_message_without_the_advice() {
        // Where Trek offers to move itself, the advice to move the folder by hand would
        // contradict the button: the cause is the first sentence, and only that.
        for b in [
            Blocker::ReadOnlyLocation,
            Blocker::ProtectedFolder,
            Blocker::SharedFolder,
            Blocker::GuardedFolder(KnownFolder::Documents),
        ] {
            let cause = b.cause();
            assert!(
                b.movable() && b.message().starts_with(cause.as_str()),
                "{b:?}: {cause}"
            );
            assert!(
                cause.ends_with("can't update itself.")
                    || cause.ends_with("can't update itself there."),
                "{b:?}: {cause}"
            );
            assert!(
                !cause.contains("to get updates")
                    && !cause.contains("Move ")
                    && !cause.contains("Put "),
                "{b:?}: {cause}"
            );
        }
        assert_eq!(
            Blocker::GuardedFolder(KnownFolder::Desktop).cause(),
            "Trek is in Desktop, which Windows's ransomware protection (Controlled folder access) guards, so it can't update itself there."
        );
        assert_eq!(Blocker::DevBuild.cause(), "This is a development build.");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod replaced_tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trek-replaced-test-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_renamed_is_the_same_but_one_replaced_or_removed_is_not() {
        let dir = scratch("same");
        let exe = dir.join("trek");
        std::fs::write(&exe, b"v1").unwrap();
        let id = file_id(&exe).unwrap();
        assert!(!replaced_since(id, &exe));
        let moved = dir.join("trek-moved");
        std::fs::rename(&exe, &moved).unwrap();
        assert!(!replaced_since(id, &moved), "a rename keeps the file");
        assert!(replaced_since(id, &exe), "gone from under its name");
        std::fs::write(&exe, b"v2").unwrap();
        assert!(replaced_since(id, &exe), "another file under its name");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn this_process_runs_from_where_it_started() {
        note_running_exe();
        assert!(!replaced_on_disk());
        let now = path_of_pid(std::process::id()).expect("the kernel knows our file");
        assert!(now.is_file(), "{}", now.display());
    }

    #[test]
    fn old_bundle_links_go_and_folders_and_other_apps_links_stay() {
        let dir = scratch("links");
        let bundle = dir.join("Trek.app");
        let target = dir.join("elsewhere");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, dir.join("Trek.app.old")).unwrap();
        std::os::unix::fs::symlink(&target, dir.join("Trek.app.old-0.4.26")).unwrap();
        std::os::unix::fs::symlink(&target, dir.join("Other.app.old")).unwrap();
        std::fs::create_dir_all(dir.join("Trek.app.old-folder")).unwrap();
        remove_old_bundle_links(&bundle);
        assert!(std::fs::symlink_metadata(dir.join("Trek.app.old")).is_err());
        assert!(std::fs::symlink_metadata(dir.join("Trek.app.old-0.4.26")).is_err());
        assert!(std::fs::symlink_metadata(dir.join("Other.app.old")).is_ok());
        assert!(dir.join("Trek.app.old-folder").is_dir());
        assert!(target.is_dir(), "the link's target is untouched");
        let _ = std::fs::remove_dir_all(dir);
    }
}
