//! A frozen main thread's stack on Windows, taken in the process: the watcher suspends the main
//! thread for a moment, walks its stack with the unwind tables every x64 binary carries
//! (`RtlLookupFunctionEntry`, `RtlVirtualUnwind`: no symbols needed to walk), and lets it go.
//! Frames are written as `module+offset`; a release is named from the PDB it saved
//! (`Trek-<version>-windows-x86_64.pdb.zip`), which the file's header identifies by its GUID and
//! age.
//!
//! While the main thread is suspended it may hold any lock, the heap's included, so the walk
//! allocates nothing and logs nothing: it fills a buffer made beforehand, and everything else
//! happens once the thread runs again.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// The main thread's id, noted by `remember_main` on it.
static MAIN: AtomicU32 = AtomicU32::new(0);

/// How many times the stack is taken, and how far apart: two seconds in all, as `sample` on a Mac.
const SAMPLES: usize = 10;
const EVERY: Duration = Duration::from_millis(200);
/// Frames kept from each stack, innermost first.
pub(super) const MAX_FRAMES: usize = 96;

type Handle = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn OpenThread(access: u32, inherit: i32, id: u32) -> Handle;
    fn SuspendThread(thread: Handle) -> u32;
    fn ResumeThread(thread: Handle) -> u32;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetThreadContext(thread: Handle, context: *mut Context) -> i32;
    fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut Handle) -> i32;
    fn GetModuleFileNameW(module: Handle, name: *mut u16, size: u32) -> u32;
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

#[cfg(target_arch = "x86_64")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn RtlLookupFunctionEntry(pc: u64, image_base: *mut u64, history: *mut c_void) -> *mut c_void;
    #[allow(clippy::too_many_arguments)]
    fn RtlVirtualUnwind(
        handler_type: u32,
        image_base: u64,
        pc: u64,
        function: *mut c_void,
        context: *mut Context,
        handler_data: *mut *mut c_void,
        establisher_frame: *mut u64,
        context_pointers: *mut c_void,
    ) -> *mut c_void;
}

const THREAD_SUSPEND_RESUME: u32 = 0x0002;
const THREAD_GET_CONTEXT: u32 = 0x0008;
const THREAD_QUERY_INFORMATION: u32 = 0x0040;
const FROM_ADDRESS: u32 = 0x4;
const UNCHANGED_REFCOUNT: u32 = 0x2;

/// x64's CONTEXT: 1,232 bytes, 16-aligned. Only the flags, RSP and RIP are read by name.
#[repr(C, align(16))]
pub(super) struct Context([u8; 1232]);

#[cfg(target_arch = "x86_64")]
impl Context {
    const FLAGS: usize = 0x30;
    const RSP: usize = 0x98;
    const RIP: usize = 0xF8;
    /// CONTEXT_AMD64 | CONTROL | INTEGER | FLOATING_POINT: what unwinding restores.
    const FULL: u32 = 0x0010_000B;

    fn get(&self, at: usize) -> u64 {
        u64::from_le_bytes(self.0[at..at + 8].try_into().unwrap_or_default())
    }

    fn set(&mut self, at: usize, v: u64) {
        self.0[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
}

/// Note the calling thread as the main one. Call on it.
pub(super) fn remember_main() {
    // SAFETY: no arguments; always succeeds.
    MAIN.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
}

/// The thread `id`'s stack, innermost first, into `frames`: how many were filled. Allocates
/// nothing while the thread is stopped.
#[cfg(target_arch = "x86_64")]
pub(super) fn walk(id: u32, frames: &mut [u64; MAX_FRAMES], context: &mut Context) -> usize {
    // SAFETY: plain Win32 calls on a handle this owns; `context` is aligned and as large as the
    // structure; the walk reads only the stopped thread's own stack and the loaded images'
    // unwind tables, and resumes the thread on every path.
    unsafe {
        let thread = OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
            0,
            id,
        );
        if thread.is_null() {
            return 0;
        }
        if SuspendThread(thread) == u32::MAX {
            CloseHandle(thread);
            return 0;
        }
        context.0.fill(0);
        context.0[Context::FLAGS..Context::FLAGS + 4].copy_from_slice(&Context::FULL.to_le_bytes());
        let mut n = 0;
        if GetThreadContext(thread, context) != 0 {
            while n < MAX_FRAMES {
                let pc = context.get(Context::RIP);
                if pc == 0 {
                    break;
                }
                frames[n] = pc;
                n += 1;
                let mut base = 0u64;
                let function = RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut());
                if function.is_null() {
                    // A leaf function: its return address is on top of the stack.
                    let sp = context.get(Context::RSP);
                    if sp == 0 || !sp.is_multiple_of(8) {
                        break;
                    }
                    let ret = *(sp as *const u64);
                    context.set(Context::RIP, ret);
                    context.set(Context::RSP, sp + 8);
                } else {
                    let mut data = std::ptr::null_mut();
                    let mut frame = 0u64;
                    RtlVirtualUnwind(
                        0,
                        base,
                        pc,
                        function,
                        context,
                        &mut data,
                        &mut frame,
                        std::ptr::null_mut(),
                    );
                }
                let sp = context.get(Context::RSP);
                if sp == 0 {
                    break;
                }
            }
        }
        ResumeThread(thread);
        CloseHandle(thread);
        n
    }
}

/// Other processors: no walk yet (an ARM64 build has no release, see docs/parity).
#[cfg(not(target_arch = "x86_64"))]
pub(super) fn walk(_id: u32, _frames: &mut [u64; MAX_FRAMES], _context: &mut Context) -> usize {
    0
}

/// The module `pc` is in: its file name and where it's loaded.
fn module_of(pc: u64) -> Option<(String, u64)> {
    let mut module: Handle = std::ptr::null_mut();
    // SAFETY: FROM_ADDRESS takes the address as the name; UNCHANGED_REFCOUNT leaves the module's
    // count alone, so nothing needs freeing. `buf` is as long as it says.
    unsafe {
        if GetModuleHandleExW(
            FROM_ADDRESS | UNCHANGED_REFCOUNT,
            pc as *const u16,
            &mut module,
        ) == 0
        {
            return None;
        }
        let mut buf = [0u16; 520];
        let len = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
        let path = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
        Some((name, module as u64))
    }
}

/// `module+0xoffset` for each frame.
pub(super) fn name_frames(frames: &[u64]) -> Vec<String> {
    frames
        .iter()
        .map(|&pc| match module_of(pc) {
            Some((name, base)) => format!("{name}+{:#x}", pc - base),
            None => format!("{pc:#x}"),
        })
        .collect()
}

/// The main executable's file name, PDB signature (GUID and age, as a symbol server keys it) and
/// load address, from its own debug directory in memory.
pub(crate) fn executable_image() -> Option<(String, String, usize)> {
    // SAFETY: a null name is the executable, loaded for as long as the process runs; every read
    // stays within the headers and the debug data the image maps, each offset checked against
    // the image's own sizes.
    unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as *const u8;
        if base.is_null() {
            return None;
        }
        let read32 = |at: usize| (base.add(at) as *const u32).read_unaligned();
        let read16 = |at: usize| (base.add(at) as *const u16).read_unaligned();
        let nt = read32(0x3C) as usize;
        if read32(nt) != 0x0000_4550 {
            return None;
        }
        let optional = nt + 24;
        // PE32+ only (x64 and ARM64): the data directories start 112 bytes in.
        if read16(optional) != 0x20B {
            return None;
        }
        let size_of_image = read32(optional + 56) as usize;
        let (dir_rva, dir_size) = (
            read32(optional + 112 + 6 * 8) as usize,
            read32(optional + 112 + 6 * 8 + 4) as usize,
        );
        let mut signature = None;
        let mut at = dir_rva;
        while dir_rva != 0 && at + 28 <= dir_rva + dir_size && at + 28 <= size_of_image {
            let (kind, size, data) = (
                read32(at + 12),
                read32(at + 16) as usize,
                read32(at + 20) as usize,
            );
            if kind == 2
                && data != 0
                && size >= 24
                && data + 24 <= size_of_image
                && read32(data) == 0x5344_5352
            {
                let guid = std::slice::from_raw_parts(base.add(data + 4), 16);
                let age = read32(data + 20);
                let d1 = u32::from_le_bytes(guid[0..4].try_into().ok()?);
                let d2 = u16::from_le_bytes(guid[4..6].try_into().ok()?);
                let d3 = u16::from_le_bytes(guid[6..8].try_into().ok()?);
                let rest: String = guid[8..].iter().map(|b| format!("{b:02X}")).collect();
                signature = Some(format!("{d1:08X}{d2:04X}{d3:04X}{rest}{age:X}"));
                break;
            }
            at += 28;
        }
        let name = module_of(base as u64).map(|(n, _)| n).unwrap_or_default();
        Some((name, signature?, base as usize))
    }
}

/// Sample the main thread `SAMPLES` times into `path`; log its most frequent stack.
pub(super) fn sample_into(path: &Path) {
    let id = MAIN.load(Ordering::SeqCst);
    if id == 0 {
        return;
    }
    let mut frames = Box::new([0u64; MAX_FRAMES]);
    let mut context = Box::new(Context([0; 1232]));
    let mut stacks: Vec<Vec<u64>> = Vec::with_capacity(SAMPLES);
    for i in 0..SAMPLES {
        let n = walk(id, &mut frames, &mut context);
        if n > 0 {
            stacks.push(frames[..n].to_vec());
        }
        if i + 1 < SAMPLES {
            std::thread::sleep(EVERY);
        }
    }
    let image = crate::binary_image();
    let text = report(&stacks, &image, name_frames);
    if let Err(e) = std::fs::write(path, &text) {
        tracing::warn!("freeze: couldn't write {} ({e})", path.display());
        return;
    }
    match heaviest(&stacks) {
        Some((count, stack)) => {
            let shown = name_frames(&stack[..stack.len().min(12)]);
            tracing::warn!(
                "freeze: the main thread's heaviest stack ({count} of its {} samples) in {image}, innermost first: {}",
                stacks.len(),
                shown.join(" < ")
            );
        }
        None => tracing::warn!("freeze: the main thread's stack couldn't be read"),
    }
}

/// The stack seen most often, and how often.
pub(super) fn heaviest(stacks: &[Vec<u64>]) -> Option<(usize, Vec<u64>)> {
    let mut best: Option<(usize, &Vec<u64>)> = None;
    for s in stacks {
        let count = stacks.iter().filter(|o| *o == s).count();
        if best.is_none_or(|(c, _)| count > c) {
            best = Some((count, s));
        }
    }
    best.map(|(c, s)| (c, s.clone()))
}

/// The file: each distinct stack with how many samples it was in, most first, then which Trek.
pub(super) fn report(
    stacks: &[Vec<u64>],
    image: &str,
    name: impl Fn(&[u64]) -> Vec<String>,
) -> String {
    let mut distinct: Vec<(usize, &Vec<u64>)> = vec![];
    for s in stacks {
        match distinct.iter_mut().find(|(_, d)| *d == s) {
            Some((c, _)) => *c += 1,
            None => distinct.push((1, s)),
        }
    }
    distinct.sort_by_key(|d| std::cmp::Reverse(d.0));
    let mut out = format!(
        "The main thread, {} samples {} ms apart, innermost frame first.\n",
        stacks.len(),
        EVERY.as_millis()
    );
    for (count, stack) in distinct {
        out.push_str(&format!("\n{count} of {}:\n", stacks.len()));
        for (i, frame) in name(stack).into_iter().enumerate() {
            out.push_str(&format!("  {i:>2} {frame}\n"));
        }
    }
    out.push_str(&format!("\nTrek: {image}\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    #[inline(never)]
    fn spin_here(stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            std::hint::spin_loop();
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn a_busy_threads_stack_is_walked_to_the_function_it_spins_in() {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let s = stop.clone();
        let t = std::thread::spawn(move || {
            // SAFETY: no arguments.
            tx.send(unsafe { GetCurrentThreadId() }).unwrap();
            spin_here(&s);
        });
        let id = rx.recv().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let mut frames = Box::new([0u64; MAX_FRAMES]);
        let mut context = Box::new(Context([0; 1232]));
        let n = walk(id, &mut frames, &mut context);
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap();
        assert!(n >= 3, "a few frames deep: {n}");
        let spin = spin_here as fn(&AtomicBool) as usize as u64;
        assert!(
            frames[..2]
                .iter()
                .any(|&pc| pc >= spin && pc < spin + 0x400),
            "the innermost frames are in spin_here ({spin:#x}): {:x?}",
            &frames[..n]
        );
        let named = name_frames(&frames[..1]);
        assert!(named[0].contains(".exe+0x"), "{named:?}");
    }

    #[test]
    fn the_executable_names_its_pdb() {
        let (name, signature, base) = executable_image().expect("a PE32+ image");
        assert!(name.to_lowercase().ends_with(".exe"), "{name}");
        assert!(
            signature.len() >= 33 && signature.chars().all(|c| c.is_ascii_hexdigit()),
            "{signature}"
        );
        assert!(base > 0);
    }

    #[test]
    fn the_report_puts_the_most_seen_stack_first() {
        let stacks = vec![vec![1, 2], vec![3, 4], vec![3, 4]];
        assert_eq!(heaviest(&stacks), Some((2, vec![3, 4])));
        let text = report(&stacks, "Trek 1.0 (x86_64)", |s| {
            s.iter().map(|f| format!("m+{f:#x}")).collect()
        });
        let first = text.find("2 of 3").unwrap();
        let second = text.find("1 of 3").unwrap();
        assert!(first < second, "{text}");
        assert!(
            text.contains("m+0x3") && text.ends_with("Trek: Trek 1.0 (x86_64)\n"),
            "{text}"
        );
    }
}
