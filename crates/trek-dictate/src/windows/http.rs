//! The speech model's request over WinHTTP, so the system's proxy settings and certificates apply.

use crate::local::model::{Fetch, Resume, Spec, range_start, resume};
use ::windows::Win32::Networking::WinHttp::*;
use ::windows::core::{HSTRING, PCWSTR, w};
use std::io::{Seek, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/// A WinHTTP handle, closed when it goes.
struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a handle WinHTTP gave out, closed once.
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn last_error() -> u32 {
    ::windows::core::Error::from_thread().code().0 as u32 & 0xFFFF
}

/// Request the rest of the file and append it to `file`, which has `have` bytes of it.
pub fn get(
    spec: &Spec,
    file: &mut std::fs::File,
    mut have: u64,
    cancelled: &AtomicBool,
    progress: &dyn Fn(u64),
) -> Result<(), Fetch> {
    let url = spec.url.strip_prefix("https://").ok_or(Fetch::Status(0))?;
    let (host, path) = url.split_at(url.find('/').ok_or(Fetch::Status(0))?);
    let agent = HSTRING::from(format!("Trek/{}", env!("CARGO_PKG_VERSION")));
    // SAFETY: every call below gets handles WinHTTP gave out and are still open (each
    // `Handle` outlives its children), and buffers that outlive the call.
    unsafe {
        let session = Handle(WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(Fetch::network(last_error(), false));
        }
        // Resolve, connect, send, receive: a stalled connection gives up after 30 s.
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000);
        let connection = Handle(WinHttpConnect(
            session.0,
            &HSTRING::from(host),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if connection.0.is_null() {
            return Err(Fetch::network(last_error(), false));
        }
        let request = Handle(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(Fetch::network(last_error(), false));
        }
        if have > 0 {
            let range: Vec<u16> = format!("Range: bytes={have}-").encode_utf16().collect();
            let _ = WinHttpAddRequestHeaders(request.0, &range, WINHTTP_ADDREQ_FLAG_ADD);
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .and_then(|()| WinHttpReceiveResponse(request.0, std::ptr::null_mut()))
            .map_err(|e| Fetch::network(e.code().0 as u32 & 0xFFFF, false))?;

        let mut status = 0u32;
        let mut len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|_| Fetch::Interrupted)?;
        let mut range = [0u16; 128];
        let mut len = std::mem::size_of_val(&range) as u32;
        let range = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_RANGE,
            PCWSTR::null(),
            Some(range.as_mut_ptr() as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )
        .ok()
        .and_then(|()| range_start(&String::from_utf16_lossy(&range[..len as usize / 2])));
        match resume(have, status, range) {
            Resume::Append => {}
            Resume::Restart => {
                file.set_len(0).map_err(|e| Fetch::writing(&e))?;
                file.seek(std::io::SeekFrom::Start(0))
                    .map_err(|e| Fetch::writing(&e))?;
                have = 0;
                progress(0);
            }
            Resume::Complete => return Ok(()),
            Resume::Failed(status) => return Err(Fetch::Status(status)),
        }

        let mut buf = vec![0u8; 256 << 10];
        loop {
            if cancelled.load(Ordering::Relaxed) {
                return Err(Fetch::Cancelled);
            }
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut read,
            )
            .map_err(|e| Fetch::network(e.code().0 as u32 & 0xFFFF, true))?;
            if read == 0 {
                break;
            }
            file.write_all(&buf[..read as usize])
                .map_err(|e| Fetch::writing(&e))?;
            have += read as u64;
            progress(have);
        }
    }
    file.flush().map_err(|e| Fetch::writing(&e))?;
    if have == spec.bytes {
        Ok(())
    } else {
        // The response ended short (or long) of the file.
        Err(Fetch::Interrupted)
    }
}
