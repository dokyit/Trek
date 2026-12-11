//! Where this computer says it is, for Link's row: agent payments are for US and Canadian
//! customers, and outside them the row is hidden (the owner's decision 6), unless a Link session
//! is already kept.
//!
//! - macOS: the system region (`AppleLocale`, `en_US` → `US`).
//! - Windows: the user's home location (`HKCU\Control Panel\International\Geo\Name`, the value
//!   `GetUserDefaultGeoName` reads).
//! - Linux: the territory of `LC_ALL`, `LC_MONETARY` or `LANG` (`en_CA.UTF-8` → `CA`).
//!
//! An isolated run (tests, the verify app) reads `TREK_REGION` first, so either case can be
//! shown whatever the Mac it runs on says.

use std::sync::OnceLock;

/// The variable an isolated run sets to stand in for the system region.
pub const TEST_ENV: &str = "TREK_REGION";

/// The two-letter region (`US`), if the system says.
pub fn code() -> Option<String> {
    if (cfg!(test) || crate::paths::isolated())
        && let Ok(r) = std::env::var(TEST_ENV)
    {
        return territory(&r).or_else(|| two_letters(&r));
    }
    static READ: OnceLock<Option<String>> = OnceLock::new();
    READ.get_or_init(system).clone()
}

/// Whether Link is offered here: US or Canada.
pub fn link_offered() -> bool {
    code().is_some_and(|c| c == "US" || c == "CA")
}

#[cfg(target_os = "macos")]
fn system() -> Option<String> {
    let out = crate::procs::command("/usr/bin/defaults")
        .args(["read", "-g", "AppleLocale"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    territory(String::from_utf8_lossy(&out.stdout).trim())
}

#[cfg(windows)]
fn system() -> Option<String> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("Control Panel\\International\\Geo")
        .ok()?;
    let name: String = key.get_value("Name").ok()?;
    two_letters(&name)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system() -> Option<String> {
    ["LC_ALL", "LC_MONETARY", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty() && v != "C" && v != "POSIX")
        .and_then(|v| territory(&v))
}

/// The territory of a locale name: `en_US`, `en_US.UTF-8`, `fr_CA@euro`, `en-CA` → `US`, `CA`.
pub fn territory(locale: &str) -> Option<String> {
    let base = locale.split(['.', '@']).next()?;
    let after = base.split(['_', '-']).nth(1)?;
    two_letters(after)
}

fn two_letters(s: &str) -> Option<String> {
    let s = s.trim();
    (s.len() == 2 && s.chars().all(|c| c.is_ascii_alphabetic())).then(|| s.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locales_territory_is_its_region() {
        assert_eq!(territory("en_US").as_deref(), Some("US"));
        assert_eq!(territory("en_CA.UTF-8").as_deref(), Some("CA"));
        assert_eq!(territory("fr_CA@euro").as_deref(), Some("CA"));
        assert_eq!(territory("en-GB").as_deref(), Some("GB"));
        assert_eq!(territory("en"), None);
        assert_eq!(territory("C"), None);
        assert_eq!(two_letters("us").as_deref(), Some("US"));
        assert_eq!(two_letters("USA"), None);
    }
}
