//! The user's presence, checked by the system before something only they may do (a purchase):
//! Touch ID or the login password on a Mac (`LAContext`, as the Browser's password fills ask),
//! Windows Hello on a PC (`UserConsentVerifier`), and the user's password through polkit on
//! Linux. Where none can be had, the answer is no: a purchase is never approved without it.
//!
//! An isolated run (tests, the verify app) never puts a prompt on the screen: a stand-in answers,
//! yes unless a test says otherwise (`set_stand_in`).

use std::sync::atomic::{AtomicBool, Ordering};

static STAND_IN_ALLOWS: AtomicBool = AtomicBool::new(true);

/// What the stand-in answers from now on (an isolated process only).
pub fn set_stand_in(allows: bool) {
    STAND_IN_ALLOWS.store(allows, Ordering::Relaxed);
}

/// How the approve button names the check here ("Approve with ..."), in the platform's words.
pub fn method() -> &'static str {
    crate::words::words().presence_check
}

/// Ask the system to confirm it's the user, for `reason` ("approve paying $12.00 to …"). Waits
/// on them: never on the main thread. `Err` says why not (cancelled, or no way to check here).
pub fn confirm(reason: &str) -> Result<(), String> {
    if trek_core::paths::isolated() {
        return if STAND_IN_ALLOWS.load(Ordering::Relaxed) {
            Ok(())
        } else {
            Err("You cancelled the check.".into())
        };
    }
    system(reason)
}

#[cfg(target_os = "macos")]
fn system(reason: &str) -> Result<(), String> {
    let auth = trek_passkeys::platform().ok_or("This Mac can't check it's you.")?;
    auth.verify(reason).map_err(|e| match e {
        trek_passkeys::KeyError::Cancelled => format!("You cancelled {}.", method()),
        trek_passkeys::KeyError::Failed(why) => format!("This Mac couldn't check it's you: {why}"),
    })
}

#[cfg(windows)]
fn system(reason: &str) -> Result<(), String> {
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    let available = UserConsentVerifier::CheckAvailabilityAsync()
        .and_then(|op| op.join())
        .map_err(|e| format!("{} isn't available: {e}", method()))?;
    if available != UserConsentVerifierAvailability::Available {
        return Err(format!(
            "Set up {} (a PIN, a face or a fingerprint) to approve purchases.",
            method()
        ));
    }
    let answer = UserConsentVerifier::RequestVerificationAsync(&windows::core::HSTRING::from(
        format!("Trek: {reason}"),
    ))
    .and_then(|op| op.join())
    .map_err(|e| format!("{} couldn't check it's you: {e}", method()))?;
    match answer {
        UserConsentVerificationResult::Verified => Ok(()),
        UserConsentVerificationResult::Canceled => Err(format!("You cancelled {}.", method())),
        _ => Err(format!("{} didn't confirm it's you.", method())),
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system(_reason: &str) -> Result<(), String> {
    // polkit asks for the password through the desktop's own agent, for this process.
    let pkcheck = trek_core::detect::which("pkcheck").ok_or(
        "This computer has no polkit to check it's you, so purchases can't be approved here.",
    )?;
    let status = trek_core::procs::command(pkcheck)
        .args([
            "--action-id",
            "org.freedesktop.policykit.exec",
            "--process",
            &std::process::id().to_string(),
            "--allow-user-interaction",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("polkit couldn't run: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("polkit didn't confirm it's you.".into())
    }
}
