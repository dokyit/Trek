//! A page that takes too much of the computer's memory is stopped.
//!
//! A frame's page (`NativeSurface::page`) can reach nothing, but it can still fill the memory
//! everything else needs. No engine ends one for that in time, so each page's own process is
//! weighed from here, where a page that never comes to rest is weighed too. Over `MOST`, that
//! process is ended, and nothing else with it: the view hears it as it hears a crash
//! (`Event::Ended`), and `lately` says which of the two it was.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What one page may take: several times what a page full of large pictures does.
pub const MOST: u64 = 1 << 30;
/// How often it's weighed.
const EVERY: Duration = Duration::from_millis(200);

/// When a page was last stopped for it.
static STOPPED: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether the page that has just ended was stopped for what it took.
pub fn lately() -> bool {
    let at = STOPPED.lock().ok().and_then(|at| *at);
    at.is_some_and(|at| at.elapsed() < Duration::from_secs(5))
}

/// Weigh the page behind `scales` for as long as somebody hears `events`.
pub async fn watch(
    scales: Scales,
    events: async_channel::WeakSender<super::native::Event>,
    cx: &gpui_kit::AsyncApp,
) {
    let heard = || events.upgrade().is_some_and(|e| !e.is_closed());
    while heard() {
        let theirs = scales.processes();
        let heavy = cx.background_executor().spawn(async move {
            #[cfg(target_os = "linux")]
            let theirs = [theirs, held(&running(), std::process::id())].concat();
            let over = |pid: &u32| weigh(*pid).is_some_and(|bytes| bytes > MOST);
            theirs.into_iter().filter(over).collect::<Vec<_>>()
        });
        for pid in heavy.await {
            tracing::warn!("a page took more than {} MB: stopped", MOST >> 20);
            if let Ok(mut at) = STOPPED.lock() {
                *at = Some(Instant::now());
            }
            end(pid);
        }
        cx.background_executor().timer(EVERY).await;
    }
}

/// Finds a page's process, without keeping its view.
#[cfg(target_os = "macos")]
pub struct Scales(objc2::rc::Weak<objc2::runtime::AnyObject>);

#[cfg(target_os = "macos")]
impl Scales {
    pub fn of(web: &wry::WebView) -> Self {
        use wry::WebViewExtMacOS as _;
        let view = web.webview();
        Self(objc2::rc::Weak::new(&view))
    }

    fn processes(&self) -> Vec<u32> {
        use objc2::{msg_send, sel};
        let Some(view) = self.0.load() else {
            return vec![];
        };
        // SAFETY: a live view, on the main thread; the selector is asked for first, takes nothing
        // and returns a `pid_t` (0: no process).
        let pid: i32 = unsafe {
            let can: bool = msg_send![&*view, respondsToSelector: sel!(_webProcessIdentifier)];
            match can {
                true => msg_send![&*view, _webProcessIdentifier],
                false => 0,
            }
        };
        (u32::try_from(pid).ok().filter(|pid| *pid > 0))
            .into_iter()
            .collect()
    }
}

/// Finds the processes of the pages that run where this one does: frames' pages have an engine
/// that nothing else uses.
#[cfg(windows)]
pub struct Scales(Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment8>);

#[cfg(windows)]
impl Scales {
    pub fn of(web: &wry::WebView) -> Self {
        use windows_61::core::Interface as _;
        use wry::WebViewExtWindows as _;
        Self(web.environment().cast().ok())
    }

    fn processes(&self) -> Vec<u32> {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_RENDERER,
        };
        let mut found = vec![];
        // SAFETY: COM calls on the thread that made the view; what's asked is written into
        // locals.
        let Some(all) = (self.0.as_ref()).and_then(|e| unsafe { e.GetProcessInfos() }.ok()) else {
            return found;
        };
        let mut count = 0;
        let _ = unsafe { all.Count(&mut count) };
        for i in 0..count {
            let (mut pid, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND::default());
            // SAFETY: as above.
            let read = unsafe {
                (all.GetValueAtIndex(i))
                    .and_then(|p| p.ProcessId(&mut pid).and_then(|()| p.Kind(&mut kind)))
            };
            if read.is_ok() && kind == COREWEBVIEW2_PROCESS_KIND_RENDERER && pid > 0 {
                found.push(pid as u32);
            }
        }
        found
    }
}

/// WebKitGTK doesn't say which process a view has. Frames' pages are the only ones Trek runs in
/// the system's sandbox, so theirs are found by that (`held`).
#[cfg(target_os = "linux")]
pub struct Scales;

#[cfg(target_os = "linux")]
impl Scales {
    pub fn of(_: &wry::WebView) -> Self {
        Self
    }

    fn processes(&self) -> Vec<u32> {
        vec![]
    }
}

/// A process: its id, its parent's, and its name.
#[cfg(any(target_os = "linux", test))]
type Process = (u32, u32, String);

/// Of `all`, the web processes in a sandbox that `trek` started.
#[cfg(any(target_os = "linux", test))]
fn held(all: &[Process], trek: u32) -> Vec<u32> {
    let by_id: std::collections::HashMap<u32, &Process> = all.iter().map(|p| (p.0, p)).collect();
    // The system keeps 15 letters of a name.
    let web = all.iter().filter(|p| p.2 == "WebKitWebProces");
    web.filter(|p| {
        let (mut at, mut sandboxed) = (p.1, false);
        for _ in 0..8 {
            if at == trek {
                return sandboxed;
            }
            let Some(parent) = by_id.get(&at) else {
                return false;
            };
            sandboxed |= parent.2 == "bwrap";
            at = parent.1;
        }
        false
    })
    .map(|p| p.0)
    .collect()
}

/// One line of `/proc/<pid>/stat`. A name can have anything in it, a bracket too.
#[cfg(any(target_os = "linux", test))]
fn process(stat: &str) -> Option<Process> {
    let (pid, rest) = stat.split_once(" (")?;
    let (name, rest) = rest.rsplit_once(") ")?;
    let parent = rest.split(' ').nth(1)?;
    Some((pid.parse().ok()?, parent.parse().ok()?, name.into()))
}

/// What `/proc/<pid>/status` says a process has to itself, in memory and swapped out.
#[cfg(any(target_os = "linux", test))]
fn own(status: &str) -> Option<u64> {
    let of = |name: &str| {
        let line = status.lines().find_map(|l| l.strip_prefix(name))?;
        let kb = line.trim_start_matches(':').trim().strip_suffix("kB")?;
        kb.trim().parse::<u64>().ok()
    };
    let parts = ["RssAnon", "RssShmem", "VmSwap"].map(of);
    let sum: u64 = parts.iter().flatten().sum();
    parts.iter().any(Option::is_some).then_some(sum * 1024)
}

#[cfg(target_os = "linux")]
fn running() -> Vec<Process> {
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|e| process(&std::fs::read_to_string(e.path().join("stat")).ok()?))
        .collect()
}

/// What process `pid` has of the computer's memory, in bytes.
fn weigh(pid: u32) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
        // SAFETY: the buffer is the struct this flavour fills, and is read only if it was.
        unsafe {
            let done =
                libc::proc_pid_rusage(pid as i32, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast());
            (done == 0).then(|| usage.assume_init().ri_phys_footprint)
        }
    }
    #[cfg(target_os = "linux")]
    {
        own(&std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        // SAFETY: plain calls on a handle that's checked, used once and closed; the counters are
        // as large as they say.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            counters.cb = size;
            let done = K32GetProcessMemoryInfo(process, (&raw mut counters).cast(), size);
            CloseHandle(process);
            (done != 0).then_some(counters.PrivateUsage as u64)
        }
    }
}

/// End process `pid` at once: a page that's busy hears nothing gentler.
fn end(pid: u32) {
    #[cfg(unix)]
    // SAFETY: a plain call; the process was there, and was a page's, a moment ago.
    unsafe {
        libc::kill(pid as i32, libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };
        // SAFETY: plain calls on a handle that's checked, used once and closed.
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !process.is_null() {
                TerminateProcess(process, 1);
                CloseHandle(process);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_is_weighed_from_outside() {
        let before = weigh(std::process::id()).unwrap();
        let full = std::hint::black_box(vec![7u8; 64 << 20]);
        let after = weigh(std::process::id()).unwrap();
        assert!(
            before > 0 && after > before + (32 << 20),
            "{before} {after}"
        );
        drop(full);
        assert_eq!(weigh(u32::MAX - 7), None);
    }

    #[test]
    fn only_a_page_in_trek_s_own_sandbox_is_found() {
        let named = |pid, parent, name: &str| (pid, parent, name.to_string());
        let all = [
            named(10, 1, "trek"),
            named(20, 10, "bwrap"),
            named(21, 20, "bwrap"),
            named(22, 21, "WebKitWebProces"),
            // A tab of the Browser's has none, and somebody else's page isn't Trek's.
            named(30, 10, "WebKitWebProces"),
            named(40, 1, "bwrap"),
            named(41, 40, "WebKitWebProces"),
            named(23, 21, "WebKitNetworkPr"),
        ];
        assert_eq!(held(&all, 10), [22]);
    }

    #[test]
    fn what_linux_says_of_a_process_is_read() {
        let stat = "4242 (a) b (c) S 17 4242 4242 0 -1 4194560";
        assert_eq!(process(stat), Some((4242, 17, "a) b (c".into())));
        let status = "Name:\tx\nVmRSS:\t 900 kB\nRssAnon:\t 100 kB\nRssFile:\t 700 kB\n\
                      RssShmem:\t 20 kB\nVmSwap:\t 3 kB\n";
        assert_eq!(own(status), Some(123 * 1024));
        assert_eq!(own("Name:\tkthreadd\n"), None);
    }
}
