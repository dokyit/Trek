//! A frozen main thread's stack on Linux, taken in the process: the watcher sends the main thread a
//! signal, whose handler, running on that thread, walks the stack it interrupted with the unwind
//! tables every binary carries (`_Unwind_Backtrace`: no symbols needed to walk). Frames are written
//! as `module+offset`; a release is named from the `.debug` files it saved
//! (`Trek-<version>-linux-<arch>.debug.tar.gz`), which the file's build ID identifies.
//!
//! The interrupted thread may hold any lock, the heap's included, so the handler allocates nothing
//! and logs nothing: it fills a buffer that's there already. A main thread the kernel won't
//! interrupt (state D, a disk or a network share that doesn't answer) never runs the handler: then
//! there is no stack, and the log's line about the freeze names the kernel function it waits in.

use std::ffi::{c_int, c_void};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::stacks::{self, EVERY, MAX_FRAMES, SAMPLES};

/// The main thread's id, noted by `remember_main` on it once the handler is in place.
static MAIN: AtomicI32 = AtomicI32::new(0);

/// The profilers' signal: nothing else in Trek or its libraries uses it (WebKit's collector has
/// SIGUSR1 or SIGPWR). A program Trek starts gets the default back, as every caught signal does.
const SIGNAL: c_int = libc::SIGPROF;

/// How long a thread has to answer the signal, and then to finish a walk it began.
const ANSWER: Duration = Duration::from_millis(500);
const FINISH: Duration = Duration::from_secs(2);

/// Where a walk is: nobody asked, asked for, being written by the handler, there to read.
const IDLE: u8 = 0;
const ASKED: u8 = 1;
const WALKING: u8 = 2;
const DONE: u8 = 3;
static WALK: AtomicU8 = AtomicU8::new(IDLE);
static FRAMES: [AtomicU64; MAX_FRAMES] = [const { AtomicU64::new(0) }; MAX_FRAMES];
static COUNT: AtomicUsize = AtomicUsize::new(0);

// The unwinder std is linked with.
unsafe extern "C" {
    fn _Unwind_Backtrace(
        each: extern "C" fn(*mut c_void, *mut c_void) -> c_int,
        data: *mut c_void,
    ) -> c_int;
    fn _Unwind_GetIP(context: *mut c_void) -> usize;
}
const GO_ON: c_int = 0;
const END_OF_STACK: c_int = 5;

/// Note the calling thread as the main one, and have it answer the signal. Call on it.
pub(super) fn remember_main() {
    if !answer_the_signal() {
        tracing::info!("freeze watch: another handler has SIGPROF, so a freeze takes no stacks");
        return;
    }
    MAIN.store(this_thread(), Ordering::SeqCst);
}

fn this_thread() -> i32 {
    // SAFETY: no arguments; always succeeds.
    unsafe { libc::syscall(libc::SYS_gettid) as i32 }
}

/// Put the handler in place: false where the signal has one that isn't this.
fn answer_the_signal() -> bool {
    /// The unwinder loads what it needs the first time: now, not inside the handler.
    extern "C" fn first(_: *mut c_void, _: *mut c_void) -> c_int {
        END_OF_STACK
    }
    let ours = on_signal as extern "C" fn(c_int, *mut libc::siginfo_t, *mut c_void) as usize;
    // SAFETY: both structures are plain data that zeroes are valid for, and outlive the calls; the
    // handler has the three arguments SA_SIGINFO says it takes.
    unsafe {
        _Unwind_Backtrace(first, std::ptr::null_mut());
        let mut there: libc::sigaction = std::mem::zeroed();
        if libc::sigaction(SIGNAL, std::ptr::null(), &mut there) != 0 {
            return false;
        }
        if there.sa_sigaction == ours {
            return true;
        }
        if there.sa_sigaction != libc::SIG_DFL && there.sa_sigaction != libc::SIG_IGN {
            return false;
        }
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = ours;
        action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(SIGNAL, &action, std::ptr::null_mut()) == 0
    }
}

/// The walk inside the handler: the frames from where the signal came in, which the handler's own
/// are above.
struct Walker {
    interrupted: u64,
    n: usize,
}

extern "C" fn each_frame(context: *mut c_void, walker: *mut c_void) -> c_int {
    // SAFETY: the unwinder's context for this call, and `on_signal`'s own walker.
    let (pc, walker) = unsafe { (_Unwind_GetIP(context) as u64, &mut *walker.cast::<Walker>()) };
    if walker.n == 0 && pc != walker.interrupted {
        return GO_ON;
    }
    match FRAMES.get(walker.n) {
        Some(frame) if pc != 0 => {
            frame.store(pc, Ordering::Relaxed);
            walker.n += 1;
            GO_ON
        }
        _ => END_OF_STACK,
    }
}

extern "C" fn on_signal(_: c_int, _: *mut libc::siginfo_t, context: *mut c_void) {
    if WALK
        .compare_exchange(ASKED, WALKING, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        // Sent by somebody else, or answered too late.
        return;
    }
    // SAFETY: with SA_SIGINFO the third argument is the interrupted thread's `ucontext_t`; the
    // walk reads that stack, this thread's own, and the loaded binaries' unwind tables. errno is
    // the interrupted code's, so it's put back.
    unsafe {
        let errno = libc::__errno_location();
        let kept = *errno;
        let interrupted = interrupted_at(&*context.cast::<libc::ucontext_t>());
        let mut walker = Walker { interrupted, n: 0 };
        _Unwind_Backtrace(each_frame, (&raw mut walker).cast());
        if walker.n == 0 {
            // The unwinder couldn't leave the handler: where the thread was is still known.
            FRAMES[0].store(interrupted, Ordering::Relaxed);
            walker.n = 1;
        }
        COUNT.store(walker.n, Ordering::Relaxed);
        *errno = kept;
    }
    WALK.store(DONE, Ordering::Release);
}

#[cfg(target_arch = "x86_64")]
fn interrupted_at(context: &libc::ucontext_t) -> u64 {
    context.uc_mcontext.gregs[libc::REG_RIP as usize] as u64
}

#[cfg(target_arch = "aarch64")]
fn interrupted_at(context: &libc::ucontext_t) -> u64 {
    context.uc_mcontext.pc
}

/// The stack of this process's thread `id`, innermost first; empty when it can't be interrupted.
fn walk(id: i32) -> Vec<u64> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    // One that was given up on may still be writing: its buffer isn't free.
    if WALK.load(Ordering::Acquire) == WALKING {
        return vec![];
    }
    WALK.store(ASKED, Ordering::Release);
    // SAFETY: plain numbers; a thread that's gone is an error, not another process's thread.
    let sent = unsafe { libc::syscall(libc::SYS_tgkill, libc::getpid(), id, SIGNAL) };
    let answered = sent == 0
        && (done_within(ANSWER) || {
            // Not begun: whoever answers from now on is too late, and walks nothing.
            WALK.compare_exchange(ASKED, IDLE, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
                && done_within(FINISH)
        });
    if !answered {
        let _ = WALK.compare_exchange(ASKED, IDLE, Ordering::AcqRel, Ordering::Acquire);
        return vec![];
    }
    let n = COUNT.load(Ordering::Relaxed).min(MAX_FRAMES);
    let frames = FRAMES[..n].iter().map(|f| f.load(Ordering::Relaxed));
    let frames = frames.collect();
    WALK.store(IDLE, Ordering::Release);
    frames
}

fn done_within(time: Duration) -> bool {
    let until = Instant::now() + time;
    loop {
        if WALK.load(Ordering::Acquire) == DONE {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Whether the main thread's stacks can be taken here.
pub(super) fn can_sample() -> bool {
    MAIN.load(Ordering::SeqCst) != 0
}

/// Sample the main thread `SAMPLES` times into `path`; log its most frequent stack.
pub(super) fn sample_into(path: &Path) {
    let id = MAIN.load(Ordering::SeqCst);
    if id == 0 {
        return;
    }
    let mut taken: Vec<Vec<u64>> = Vec::with_capacity(SAMPLES);
    for i in 0..SAMPLES {
        let stack = walk(id);
        if !stack.is_empty() {
            taken.push(stack);
        }
        if i + 1 < SAMPLES {
            std::thread::sleep(EVERY);
        }
    }
    stacks::write(path, &taken, name_frames);
}

/// `module+0xoffset` for each frame, the offset as `addr2line` takes it.
fn name_frames(frames: &[u64]) -> Vec<String> {
    // The kernel's own list: asking the loader could wait on a lock the frozen thread holds.
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mapped = mapped(&maps);
    frames
        .iter()
        .map(
            |&pc| match mapped.iter().find(|m| (m.start..m.end).contains(&pc)) {
                Some(m) => format!("{}+{:#x}", m.name, pc - m.base),
                None => format!("{pc:#x}"),
            },
        )
        .collect()
}

/// A stretch of memory with a file (or the kernel's vdso) in it, and where that file starts.
#[derive(Debug, PartialEq)]
struct Mapped {
    start: u64,
    end: u64,
    base: u64,
    name: String,
}

/// `/proc/<pid>/maps`: `start-end perms offset device inode path`, a binary's segments one after
/// the other, the first of them at its start.
fn mapped(maps: &str) -> Vec<Mapped> {
    let mut out: Vec<Mapped> = vec![];
    let mut file: Option<(&str, u64)> = None;
    for line in maps.lines() {
        let mut rest = line;
        let mut fields = [""; 5];
        for field in &mut fields {
            let (word, after) = rest.split_once(' ').unwrap_or((rest, ""));
            (*field, rest) = (word, after.trim_start());
        }
        let hex = |s: &str| u64::from_str_radix(s, 16).ok();
        let range = fields[0].split_once('-');
        let Some((start, end)) = range.and_then(|(a, b)| Some((hex(a)?, hex(b)?))) else {
            continue;
        };
        if rest.is_empty() {
            // Memory of its own: a binary's zeroed data, which has no code.
            continue;
        }
        let base = match file {
            Some((path, base)) if path == rest => base,
            _ => start.saturating_sub(hex(fields[2]).unwrap_or(0)),
        };
        file = Some((rest, base));
        out.push(Mapped {
            start,
            end,
            base,
            name: file_name(rest),
        });
    }
    out
}

/// The last part of a path, without what the kernel adds once an update has replaced the file.
fn file_name(path: &str) -> String {
    let path = path.strip_suffix(" (deleted)").unwrap_or(path);
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// The main executable's file name, GNU build ID and load address, from its own headers in memory.
pub(crate) fn executable_image() -> Option<(String, String, usize)> {
    // SAFETY: the kernel hands every program the address, size and number of its own program
    // headers, which stay mapped with it, as do the segments they describe.
    unsafe {
        let headers = libc::getauxval(libc::AT_PHDR) as usize;
        let count = libc::getauxval(libc::AT_PHNUM) as usize;
        if headers == 0 || libc::getauxval(libc::AT_PHENT) as usize != size_of::<libc::Elf64_Phdr>()
        {
            return None;
        }
        let headers = std::slice::from_raw_parts(headers as *const libc::Elf64_Phdr, count);
        let own = headers.iter().find(|h| h.p_type == libc::PT_PHDR)?;
        let base = (headers.as_ptr() as usize).checked_sub(own.p_vaddr as usize)?;
        let id = headers
            .iter()
            .filter(|h| h.p_type == libc::PT_NOTE)
            .find_map(|h| {
                let at = (base + h.p_vaddr as usize) as *const u8;
                let notes = std::slice::from_raw_parts(at, h.p_memsz as usize);
                build_id(notes, h.p_align as usize)
            })?;
        let exe = std::env::current_exe().ok()?;
        Some((file_name(&exe.to_string_lossy()), id, base))
    }
}

/// The build ID among an ELF segment's notes, as `readelf -n` writes it.
fn build_id(notes: &[u8], align: usize) -> Option<String> {
    const NT_GNU_BUILD_ID: usize = 3;
    let align = if align == 8 { 8 } else { 4 };
    let word = |at: usize| {
        let bytes = notes.get(at..at + 4)?;
        Some(u32::from_ne_bytes(bytes.try_into().ok()?) as usize)
    };
    let mut at = 0;
    loop {
        let (name_len, len, kind) = (word(at)?, word(at + 4)?, word(at + 8)?);
        let name = at + 12;
        let desc = (name + name_len).next_multiple_of(align);
        if kind == NT_GNU_BUILD_ID && notes.get(name..name + name_len)? == b"GNU\0" {
            let id = notes.get(desc..desc + len)?;
            return Some(id.iter().map(|b| format!("{b:02x}")).collect());
        }
        at = (desc + len).next_multiple_of(align);
    }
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

    #[inline(never)]
    fn wait_here(stop: &std::sync::mpsc::Receiver<()>) {
        let _ = std::hint::black_box(stop.recv());
    }

    /// Whether one of `frames` is in the function that starts at `f`.
    fn in_function(frames: &[u64], f: usize) -> bool {
        let f = f as u64;
        frames.iter().any(|&pc| pc >= f && pc < f + 0x400)
    }

    #[test]
    fn a_busy_threads_stack_is_walked_to_the_function_it_spins_in() {
        assert!(
            answer_the_signal(),
            "the test process has a SIGPROF handler"
        );
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let s = stop.clone();
        let t = std::thread::spawn(move || {
            tx.send(this_thread()).unwrap();
            spin_here(&s);
        });
        let id = rx.recv().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let frames = walk(id);
        let again = walk(id);
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap();
        assert!(frames.len() >= 3, "a few frames deep: {frames:x?}");
        let spin = spin_here as fn(&AtomicBool) as usize;
        assert!(
            in_function(&frames[..2], spin),
            "the innermost frames are in spin_here ({spin:#x}): {frames:x?}"
        );
        assert!(in_function(&again[..2], spin), "and again: {again:x?}");
        // The offset is the function's place in the file, as addr2line looks it up.
        let exe = std::env::current_exe().unwrap();
        let named = name_frames(&frames[..1]);
        let head = format!("{}+0x", exe.file_name().unwrap().to_string_lossy());
        assert!(named[0].starts_with(&head), "{named:?}");
        let (_, _, base) = executable_image().expect("a build ID");
        assert!(named[0].ends_with(&format!("+{:#x}", frames[0] - base as u64)));
    }

    /// Most freezes: the main thread waits for something, inside the kernel.
    #[test]
    fn a_waiting_threads_stack_is_walked_and_it_goes_on_waiting() {
        assert!(
            answer_the_signal(),
            "the test process has a SIGPROF handler"
        );
        let (tx, rx) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let back = Arc::new(AtomicBool::new(false));
        let b = back.clone();
        let t = std::thread::spawn(move || {
            tx.send(this_thread()).unwrap();
            wait_here(&wait);
            b.store(true, Ordering::SeqCst);
        });
        let id = rx.recv().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let frames = walk(id);
        assert!(
            in_function(&frames, wait_here as fn(&_) as usize),
            "through the library it waits in: {:?}",
            name_frames(&frames)
        );
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            !back.load(Ordering::SeqCst),
            "the signal didn't end its wait"
        );
        go.send(()).unwrap();
        t.join().unwrap();
    }

    #[test]
    fn a_thread_that_is_gone_has_no_stack() {
        assert!(
            answer_the_signal(),
            "the test process has a SIGPROF handler"
        );
        let id = std::thread::spawn(this_thread).join().unwrap();
        assert_eq!(walk(id), Vec::<u64>::new());
    }

    #[test]
    fn the_executable_names_its_build_id() {
        let (name, id, base) = executable_image().expect("a build ID");
        let exe = std::env::current_exe().unwrap();
        assert_eq!(name, exe.file_name().unwrap().to_string_lossy());
        assert!(
            id.len() >= 16 && id.chars().all(|c| c.is_ascii_hexdigit()),
            "{id}"
        );
        assert!(base > 0 && base.is_multiple_of(4096), "{base:#x}");
        // As binutils reads it from the file, where they're there.
        if let Ok(out) = std::process::Command::new("readelf")
            .arg("-n")
            .arg(&exe)
            .output()
        {
            let out = String::from_utf8_lossy(&out.stdout).into_owned();
            assert!(out.contains(&format!("Build ID: {id}")), "{id} / {out}");
        }
    }

    #[test]
    fn a_build_id_is_found_after_other_notes() {
        let note = |name: &[u8], kind: u32, desc: &[u8]| {
            let mut out = vec![];
            for n in [name.len() as u32, desc.len() as u32, kind] {
                out.extend(n.to_ne_bytes());
            }
            out.extend(name);
            out.resize(out.len().next_multiple_of(4), 0);
            out.extend(desc);
            out.resize(out.len().next_multiple_of(4), 0);
            out
        };
        let abi = note(b"GNU\0", 1, &[0; 16]);
        let other = note(b"stapsdt\0", 3, &[1, 2, 3]);
        let id = note(b"GNU\0", 3, &[0xab, 0x01, 0xff]);
        let all = [abi.clone(), other, id.clone()].concat();
        assert_eq!(build_id(&all, 4).as_deref(), Some("ab01ff"));
        assert_eq!(build_id(&abi, 4), None);
        // Cut short, as no real one is: nothing, not a read past its end.
        assert_eq!(build_id(&id[..id.len() - 2], 4), None);
    }

    #[test]
    fn a_frame_is_named_by_its_file_and_its_place_in_it() {
        let maps = "\
55d000000000-55d000100000 r--p 00000000 08:01 11 /tmp/.mount_Trek a/usr/bin/trek (deleted)
55d000101000-55d000900000 r-xp 000ff000 08:01 11 /tmp/.mount_Trek a/usr/bin/trek (deleted)
55d000900000-55d000910000 rw-p 00000000 00:00 0
55d001000000-55d001100000 rw-p 00000000 00:00 0 [heap]
7f0000028000-7f00001bd000 r-xp 00028000 08:01 12 /usr/lib/x86_64-linux-gnu/libc.so.6
7ffd00000000-7ffd00002000 r-xp 00000000 00:00 0 [vdso]
";
        let found = mapped(maps);
        let name = |pc: u64| {
            let m = found.iter().find(|m| (m.start..m.end).contains(&pc))?;
            Some(format!("{}+{:#x}", m.name, pc - m.base))
        };
        assert_eq!(name(0x55d0_0010_1234).as_deref(), Some("trek+0x101234"));
        assert_eq!(name(0x7f00_0002_8010).as_deref(), Some("libc.so.6+0x28010"));
        assert_eq!(name(0x7ffd_0000_0a00).as_deref(), Some("[vdso]+0xa00"));
        assert_eq!(name(0x55d0_0090_0010), None);
    }
}
