use std::sync::OnceLock;

use anyhow::Context;
use gpui_util::ResultExt;
use windows::{
    UI::{
        Color,
        ViewManagement::{UIColorType, UISettings},
    },
    Win32::{
        Foundation::*, Graphics::Dwm::*, System::LibraryLoader::LoadLibraryA,
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, PCSTR},
};

use crate::*;
use gpui::*;

pub(crate) trait HiLoWord {
    fn hiword(&self) -> u16;
    fn loword(&self) -> u16;
    fn signed_hiword(&self) -> i16;
    fn signed_loword(&self) -> i16;
}

impl HiLoWord for WPARAM {
    fn hiword(&self) -> u16 {
        ((self.0 >> 16) & 0xFFFF) as u16
    }

    fn loword(&self) -> u16 {
        (self.0 & 0xFFFF) as u16
    }

    fn signed_hiword(&self) -> i16 {
        ((self.0 >> 16) & 0xFFFF) as i16
    }

    fn signed_loword(&self) -> i16 {
        (self.0 & 0xFFFF) as i16
    }
}

impl HiLoWord for LPARAM {
    fn hiword(&self) -> u16 {
        ((self.0 >> 16) & 0xFFFF) as u16
    }

    fn loword(&self) -> u16 {
        (self.0 & 0xFFFF) as u16
    }

    fn signed_hiword(&self) -> i16 {
        ((self.0 >> 16) & 0xFFFF) as i16
    }

    fn signed_loword(&self) -> i16 {
        (self.0 & 0xFFFF) as i16
    }
}

pub(crate) unsafe fn get_window_long(hwnd: HWND, nindex: WINDOW_LONG_PTR_INDEX) -> isize {
    #[cfg(target_pointer_width = "64")]
    unsafe {
        GetWindowLongPtrW(hwnd, nindex)
    }
    #[cfg(target_pointer_width = "32")]
    unsafe {
        GetWindowLongW(hwnd, nindex) as isize
    }
}

pub(crate) unsafe fn set_window_long(
    hwnd: HWND,
    nindex: WINDOW_LONG_PTR_INDEX,
    dwnewlong: isize,
) -> isize {
    #[cfg(target_pointer_width = "64")]
    unsafe {
        SetWindowLongPtrW(hwnd, nindex, dwnewlong)
    }
    #[cfg(target_pointer_width = "32")]
    unsafe {
        SetWindowLongW(hwnd, nindex, dwnewlong as i32) as isize
    }
}

pub(crate) fn windows_credentials_target_name(url: &str) -> String {
    format!("zed:url={}", url)
}

pub(crate) fn load_cursor(style: CursorStyle) -> Option<HCURSOR> {
    static ARROW: OnceLock<SafeCursor> = OnceLock::new();
    static IBEAM: OnceLock<SafeCursor> = OnceLock::new();
    static CROSS: OnceLock<SafeCursor> = OnceLock::new();
    static HAND: OnceLock<SafeCursor> = OnceLock::new();
    static SIZEWE: OnceLock<SafeCursor> = OnceLock::new();
    static SIZENS: OnceLock<SafeCursor> = OnceLock::new();
    static SIZENWSE: OnceLock<SafeCursor> = OnceLock::new();
    static SIZENESW: OnceLock<SafeCursor> = OnceLock::new();
    static NO: OnceLock<SafeCursor> = OnceLock::new();
    let (lock, name) = match style {
        CursorStyle::IBeam | CursorStyle::IBeamCursorForVerticalLayout => (&IBEAM, IDC_IBEAM),
        CursorStyle::Crosshair => (&CROSS, IDC_CROSS),
        CursorStyle::PointingHand | CursorStyle::DragLink => (&HAND, IDC_HAND),
        CursorStyle::ResizeLeft
        | CursorStyle::ResizeRight
        | CursorStyle::ResizeLeftRight
        | CursorStyle::ResizeColumn => (&SIZEWE, IDC_SIZEWE),
        CursorStyle::ResizeUp
        | CursorStyle::ResizeDown
        | CursorStyle::ResizeUpDown
        | CursorStyle::ResizeRow => (&SIZENS, IDC_SIZENS),
        CursorStyle::ResizeUpLeftDownRight => (&SIZENWSE, IDC_SIZENWSE),
        CursorStyle::ResizeUpRightDownLeft => (&SIZENESW, IDC_SIZENESW),
        CursorStyle::OperationNotAllowed => (&NO, IDC_NO),
        _ => (&ARROW, IDC_ARROW),
    };
    Some(
        *(*lock.get_or_init(|| {
            HCURSOR(
                unsafe { LoadImageW(None, name, IMAGE_CURSOR, 0, 0, LR_DEFAULTSIZE | LR_SHARED) }
                    .log_err()
                    .unwrap_or_default()
                    .0,
            )
            .into()
        })),
    )
}

/// This function is used to configure the dark mode for the window built-in title bar.
pub(crate) fn configure_dwm_dark_mode(hwnd: HWND, appearance: WindowAppearance) {
    let dark_mode_enabled: BOOL = match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => true.into(),
        WindowAppearance::Light | WindowAppearance::VibrantLight => false.into(),
    };
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_mode_enabled as *const _ as _,
            std::mem::size_of::<BOOL>() as u32,
        )
        .log_err();
    }
}

#[inline]
pub(crate) fn logical_point(x: f32, y: f32, scale_factor: f32) -> Point<Pixels> {
    Point {
        x: px(x / scale_factor),
        y: px(y / scale_factor),
    }
}

/// Trek: where the cursor is as a window last saw it, given a fresh read of it, which may have
/// failed.
///
/// `GetCursorPos` fails with "Access is denied" whenever the input belongs to another desktop: the
/// secure desktop (the lock screen, a UAC prompt, Ctrl+Alt+Del) or a disconnected remote session.
/// That's how Windows works, not a fault: no window of ours can be hovered then, so the last
/// position read stands in (and a point off the window when there is none yet), and nothing is
/// logged; it went to Sentry as an error every time a window asked (TREK-DESKTOP-7). Any other
/// failure is still logged, and gets the same stand-in rather than the screen's top-left corner.
pub(crate) fn cursor_position_or_last(
    read: windows::core::Result<Point<Pixels>>,
    last: &std::cell::Cell<Option<Point<Pixels>>>,
) -> Point<Pixels> {
    match read {
        Ok(position) => {
            last.set(Some(position));
            position
        }
        Err(error) => {
            if !is_access_denied(&error) {
                log::error!("unable to get cursor position: {error}");
            }
            last.get().unwrap_or(CURSOR_OFF_WINDOW)
        }
    }
}

/// A position no window's content is under, for a cursor never seen.
pub(crate) const CURSOR_OFF_WINDOW: Point<Pixels> = Point {
    x: px(-1.0),
    y: px(-1.0),
};

/// Whether a call failed because the input belongs to another desktop (see
/// [`cursor_position_or_last`]).
fn is_access_denied(error: &windows::core::Error) -> bool {
    error.code() == E_ACCESSDENIED
}

// https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/apply-windows-themes
#[inline]
pub(crate) fn system_appearance() -> Result<WindowAppearance> {
    let ui_settings = UISettings::new()?;
    let foreground_color = ui_settings.GetColorValue(UIColorType::Foreground)?;
    // If the foreground is light, then is_color_light will evaluate to true,
    // meaning Dark mode is enabled.
    if is_color_light(&foreground_color) {
        Ok(WindowAppearance::Dark)
    } else {
        Ok(WindowAppearance::Light)
    }
}

#[inline(always)]
fn is_color_light(color: &Color) -> bool {
    ((5 * color.G as u32) + (2 * color.R as u32) + color.B as u32) > (8 * 128)
}

pub(crate) fn with_dll_library<R, F>(dll_name: PCSTR, f: F) -> Result<R>
where
    F: FnOnce(HMODULE) -> Result<R>,
{
    let library = unsafe {
        LoadLibraryA(dll_name).with_context(|| format!("Loading dll: {}", dll_name.display()))?
    };
    let result = f(library);
    unsafe {
        FreeLibrary(library)
            .with_context(|| format!("Freeing dll: {}", dll_name.display()))
            .log_err();
    }
    result
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in `gpui::test`, which `#[test]` would then name.
    use super::{CURSOR_OFF_WINDOW, cursor_position_or_last, is_access_denied};
    use gpui::{point, px};
    use std::cell::Cell;
    use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, ERROR_ACCESS_DENIED};

    #[test]
    fn cursor_position_keeps_the_last_one_while_another_desktop_has_the_input() {
        let last = Cell::new(None);
        // Nothing seen yet: a point off the window, so nothing is hovered.
        let denied = || Err(windows::core::Error::from(E_ACCESSDENIED));
        assert_eq!(cursor_position_or_last(denied(), &last), CURSOR_OFF_WINDOW);
        assert_eq!(last.get(), None);

        let seen = point(px(40.0), px(12.5));
        assert_eq!(cursor_position_or_last(Ok(seen), &last), seen);
        assert_eq!(last.get(), Some(seen));

        // The lock screen, a UAC prompt, Ctrl+Alt+Del: the last position stands.
        assert_eq!(cursor_position_or_last(denied(), &last), seen);
        // Another failure (logged) gets the same stand-in, not the screen's corner.
        let failed = Err(windows::core::Error::from(E_FAIL));
        assert_eq!(cursor_position_or_last(failed, &last), seen);

        let moved = point(px(41.0), px(13.0));
        assert_eq!(cursor_position_or_last(Ok(moved), &last), moved);
        assert_eq!(last.get(), Some(moved));
    }

    #[test]
    fn access_denied_is_what_get_cursor_pos_reports_on_the_secure_desktop() {
        // GetCursorPos fails with Win32 ERROR_ACCESS_DENIED (5), which the windows crate reports as
        // its HRESULT: 0x80070005, the code in the Sentry event.
        let from_win32 = windows::core::Error::from(ERROR_ACCESS_DENIED.to_hresult());
        assert_eq!(from_win32.code().0 as u32, 0x8007_0005);
        assert!(is_access_denied(&from_win32));
        assert!(!is_access_denied(&windows::core::Error::from(E_FAIL)));
    }
}
