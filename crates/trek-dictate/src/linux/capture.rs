//! The default microphone, recorded for Trek's on-device engine (`crate::local`) through libpulse:
//! PulseAudio's client library, which PipeWire answers as well (pipewire-pulse), so it's what
//! every desktop has. It's loaded as the microphone is first wanted, never linked: Trek starts on
//! a computer without it, and dictation says what's missing.
//!
//! One thread owns the library's loop, context and stream while the microphone is open, and turns
//! the loop itself a moment at a time, so being asked to stop is never waited on. Stopping, or
//! dropping the `Capture`, lets go of the microphone.

use crate::local::audio::{Format, Resampler, Sample};
use crate::local::recording::{Capture, Shared};
use crate::problem::Problem;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What Trek asks to record: the sound server mixes and resamples to it. 48 kHz is what nearly
/// every microphone runs at, so it's handed over as it is.
const FORMAT: Format = Format {
    rate: 48_000,
    channels: 1,
    sample: Sample::F32,
};
/// A packet's size: 50 ms, for a meter that moves with the voice.
const PACKET: u32 = 48_000 / 20 * 4;
/// The longest turn of the library's loop before the stop flag is looked at again.
const TURN: Duration = Duration::from_millis(50);
/// How long the sound server may take over each step of opening the microphone.
const STEP: Duration = Duration::from_secs(4);
/// A microphone that sends nothing for this long is gone, whatever its stream says.
const SILENT: Duration = Duration::from_secs(10);

/// Open the default microphone and start recording: back once it's recording, or with why it
/// can't. A muted microphone records silence, and the take would end with nothing.
pub fn start() -> Result<Capture, Problem> {
    Capture::open(record)
}

/// The recording thread: open the microphone, say so (or why not), then read packets until asked
/// to stop or the microphone goes away.
fn record(shared: &Shared, ready: mpsc::Sender<Result<Format, Problem>>) {
    match Recording::open(shared) {
        Err(problem) => {
            let _ = ready.send(Err(problem));
        }
        Ok(mut recording) => {
            let _ = ready.send(Ok(FORMAT));
            if let Err(problem) = recording.read(shared) {
                tracing::warn!("dictation: the recording stopped: {problem:?}");
                if let Ok(mut lost) = shared.lost.lock() {
                    *lost = Some(problem);
                }
            }
        }
    }
    shared.stopped.store(true, Ordering::Relaxed);
}

/// What an error number of the library's (`pa_context_errno`) means for dictation.
fn problem(code: c_int) -> Problem {
    match code {
        // PA_ERR_ACCESS: the server, or the desktop's sandbox portal in front of it, said no.
        1 => Problem::MicrophoneOff,
        // PA_ERR_NOENTITY: no such source.
        5 => Problem::NoMicrophone,
        // PA_ERR_CONNECTIONREFUSED, _TIMEOUT, _CONNECTIONTERMINATED, _INVALIDSERVER.
        6 | 8 | 11 | 13 => Problem::NoSoundServer,
        code => Problem::Code(code as u32),
    }
}

/// The default microphone as the server describes it: whether Trek can listen with it. A sink's
/// monitor (what the speakers play) is what's left as the default when there's no microphone.
fn usable(found: &Source) -> Result<(), Problem> {
    if !found.known || found.monitor {
        Err(Problem::NoMicrophone)
    } else if found.muted {
        Err(Problem::MicrophoneMuted)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Source {
    known: bool,
    monitor: bool,
    muted: bool,
}

// The library's types, as pulse/def.h, sample.h, channelmap.h, volume.h and introspect.h lay them
// out; its ABI (libpulse.so.0) hasn't changed them since 2008. Of the two `Info`s only the start
// is named: they're only ever read through the library's own pointers.

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct ChannelMap {
    channels: u8,
    map: [c_int; 32],
}

#[repr(C)]
struct Volume {
    channels: u8,
    values: [u32; 32],
}

#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

#[repr(C)]
struct ServerInfo {
    user_name: *const c_char,
    host_name: *const c_char,
    server_version: *const c_char,
    server_name: *const c_char,
    sample_spec: SampleSpec,
    default_sink_name: *const c_char,
    default_source_name: *const c_char,
}

#[repr(C)]
struct SourceInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
    sample_spec: SampleSpec,
    channel_map: ChannelMap,
    owner_module: u32,
    volume: Volume,
    mute: c_int,
    monitor_of_sink: u32,
}

/// PA_SAMPLE_FLOAT32LE and PA_SAMPLE_FLOAT32BE.
const FLOAT32: c_int = if cfg!(target_endian = "little") { 5 } else { 6 };
/// PA_STREAM_ADJUST_LATENCY: the packet size asked for is the whole path's.
const ADJUST_LATENCY: c_int = 0x2000;
const INVALID_INDEX: u32 = u32::MAX;
const CONTEXT_READY: c_int = 4;
const CONTEXT_FAILED: c_int = 5;
const STREAM_READY: c_int = 2;
const STREAM_FAILED: c_int = 3;
const OPERATION_RUNNING: c_int = 0;

type Raw = *mut c_void;
type ServerCb = extern "C" fn(Raw, *const ServerInfo, Raw);
type SourceCb = extern "C" fn(Raw, *const SourceInfo, c_int, Raw);

/// The functions Trek calls, looked up by name in the library, which stays loaded.
macro_rules! library {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Pulse { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }

        impl Pulse {
            fn load() -> Result<Pulse, libloading::Error> {
                // SAFETY: the system's own client library, by the name of the ABI these
                // signatures are of; it stays loaded, so what's looked up stays valid.
                unsafe {
                    let library = libloading::Library::new("libpulse.so.0")?;
                    let pulse = Pulse {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)*
                    };
                    std::mem::forget(library);
                    Ok(pulse)
                }
            }
        }
    };
}

library! {
    pa_mainloop_new: fn() -> Raw;
    pa_mainloop_free: fn(Raw);
    pa_mainloop_get_api: fn(Raw) -> Raw;
    pa_mainloop_prepare: fn(Raw, c_int) -> c_int;
    pa_mainloop_poll: fn(Raw) -> c_int;
    pa_mainloop_dispatch: fn(Raw) -> c_int;
    pa_context_new: fn(Raw, *const c_char) -> Raw;
    pa_context_connect: fn(Raw, *const c_char, c_int, *const c_void) -> c_int;
    pa_context_disconnect: fn(Raw);
    pa_context_unref: fn(Raw);
    pa_context_get_state: fn(Raw) -> c_int;
    pa_context_errno: fn(Raw) -> c_int;
    pa_context_get_server_info: fn(Raw, ServerCb, Raw) -> Raw;
    pa_context_get_source_info_by_name: fn(Raw, *const c_char, SourceCb, Raw) -> Raw;
    pa_operation_get_state: fn(Raw) -> c_int;
    pa_operation_cancel: fn(Raw);
    pa_operation_unref: fn(Raw);
    pa_stream_new: fn(Raw, *const c_char, *const SampleSpec, *const ChannelMap) -> Raw;
    pa_stream_connect_record: fn(Raw, *const c_char, *const BufferAttr, c_int) -> c_int;
    pa_stream_disconnect: fn(Raw) -> c_int;
    pa_stream_unref: fn(Raw);
    pa_stream_get_state: fn(Raw) -> c_int;
    pa_stream_peek: fn(Raw, *mut *const c_void, *mut usize) -> c_int;
    pa_stream_drop: fn(Raw) -> c_int;
}

/// The library, loaded the first time it's there: installed while Trek runs, it's found at the
/// next click.
fn pulse() -> Option<&'static Pulse> {
    static LOADED: OnceLock<Pulse> = OnceLock::new();
    if let Some(pulse) = LOADED.get() {
        return Some(pulse);
    }
    match Pulse::load() {
        Ok(pulse) => Some(LOADED.get_or_init(|| pulse)),
        Err(e) => {
            tracing::warn!("dictation: no sound library: {e}");
            None
        }
    }
}

extern "C" fn on_server(_: Raw, info: *const ServerInfo, name: Raw) {
    // SAFETY: `name` is the `Option<CString>` `Recording::open` waits on this callback with;
    // the library hands out a valid description, or null when it failed.
    unsafe {
        if let Some(info) = info.as_ref()
            && !info.default_source_name.is_null()
        {
            *name.cast::<Option<CString>>() =
                Some(CStr::from_ptr(info.default_source_name).to_owned());
        }
    }
}

extern "C" fn on_source(_: Raw, info: *const SourceInfo, _end: c_int, found: Raw) {
    // SAFETY: as above, with the `Source` it waits with; null at the end of the list.
    unsafe {
        if let Some(info) = info.as_ref() {
            *found.cast::<Source>() = Source {
                known: true,
                monitor: info.monitor_of_sink != INVALID_INDEX,
                muted: info.mute != 0,
            };
        }
    }
}

/// The library's loop, context and stream, let go of in order. Only the thread that made it
/// uses it (the raw pointers keep it there).
struct Recording {
    pulse: &'static Pulse,
    main: Raw,
    context: Raw,
    stream: Raw,
}

impl Recording {
    /// The default microphone, recording. Given up as soon as the take is (`Shared::stop`).
    fn open(shared: &Shared) -> Result<Recording, Problem> {
        let pulse = pulse().ok_or(Problem::NoSoundServer)?;
        // SAFETY (all of `open`): every pointer handed to the library is one it made, checked for
        // null, and alive until `drop`; strings and structs outlive the calls that read them, and
        // what the callbacks write to outlives their operations (`wait_for`).
        let main = unsafe { (pulse.pa_mainloop_new)() };
        if main.is_null() {
            return Err(Problem::NoSoundServer);
        }
        let mut this = Recording {
            pulse,
            main,
            context: null_mut(),
            stream: null_mut(),
        };
        this.context =
            unsafe { (pulse.pa_context_new)((pulse.pa_mainloop_get_api)(main), c"Trek".as_ptr()) };
        if this.context.is_null() {
            return Err(Problem::NoSoundServer);
        }
        if unsafe { (pulse.pa_context_connect)(this.context, null(), 0, null()) } < 0 {
            return Err(this.failure());
        }
        this.until(shared, |this| {
            match unsafe { (pulse.pa_context_get_state)(this.context) } {
                CONTEXT_READY => Ok(true),
                CONTEXT_FAILED.. => Err(this.failure()),
                _ => Ok(false),
            }
        })?;

        let mut name: Option<CString> = None;
        let asked = unsafe {
            (pulse.pa_context_get_server_info)(this.context, on_server, (&raw mut name).cast())
        };
        this.wait_for(shared, asked)?;
        let name = name
            .filter(|name| !name.is_empty())
            .ok_or(Problem::NoMicrophone)?;
        let mut found = Source::default();
        let asked = unsafe {
            (pulse.pa_context_get_source_info_by_name)(
                this.context,
                name.as_ptr(),
                on_source,
                (&raw mut found).cast(),
            )
        };
        this.wait_for(shared, asked)?;
        usable(&found)?;

        let spec = SampleSpec {
            format: FLOAT32,
            rate: FORMAT.rate,
            channels: FORMAT.channels as u8,
        };
        this.stream =
            unsafe { (pulse.pa_stream_new)(this.context, c"Dictation".as_ptr(), &spec, null()) };
        if this.stream.is_null() {
            return Err(this.failure());
        }
        let buffer = BufferAttr {
            maxlength: u32::MAX,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: PACKET,
        };
        // The default source, by no name: the stream follows it if the user chooses another.
        let connected = unsafe {
            (pulse.pa_stream_connect_record)(this.stream, null(), &buffer, ADJUST_LATENCY)
        };
        if connected < 0 {
            return Err(this.failure());
        }
        this.until(shared, |this| {
            match unsafe { (pulse.pa_stream_get_state)(this.stream) } {
                STREAM_READY => Ok(true),
                STREAM_FAILED.. => Err(this.failure()),
                _ => Ok(false),
            }
        })?;
        Ok(this)
    }

    /// Why the library's last call failed.
    fn failure(&self) -> Problem {
        // SAFETY: a context the library made.
        problem(unsafe { (self.pulse.pa_context_errno)(self.context) })
    }

    /// One turn of the loop: wait up to `TURN` for the server, then run the callbacks.
    fn turn(&self) -> Result<(), Problem> {
        let p = self.pulse;
        // SAFETY: this thread's own loop, turned in the order the library asks for.
        let turned = unsafe {
            (p.pa_mainloop_prepare)(self.main, TURN.as_micros() as c_int) >= 0
                && (p.pa_mainloop_poll)(self.main) >= 0
                && (p.pa_mainloop_dispatch)(self.main) >= 0
        };
        turned.then_some(()).ok_or(Problem::NoSoundServer)
    }

    /// Turn the loop until `done`, a problem, `STEP` having passed, or the take given up.
    fn until(
        &self,
        shared: &Shared,
        done: impl Fn(&Self) -> Result<bool, Problem>,
    ) -> Result<(), Problem> {
        let end = Instant::now() + STEP;
        while !done(self)? {
            if shared.stop.load(Ordering::Relaxed) || Instant::now() > end {
                return Err(Problem::NoAnswer);
            }
            self.turn()?;
        }
        Ok(())
    }

    /// Wait for a question's answer. Whatever comes of it, its callback never runs after this.
    fn wait_for(&self, shared: &Shared, operation: Raw) -> Result<(), Problem> {
        if operation.is_null() {
            return Err(self.failure());
        }
        let p = self.pulse;
        let answered = self.until(shared, |_| {
            // SAFETY: the operation above, unreferenced only below.
            Ok(unsafe { (p.pa_operation_get_state)(operation) } != OPERATION_RUNNING)
        });
        // SAFETY: as above; cancelling one that's done does nothing.
        unsafe {
            (p.pa_operation_cancel)(operation);
            (p.pa_operation_unref)(operation);
        }
        answered
    }

    /// Read packets as they come until asked to stop: each made into 16 kHz, metered, and added
    /// to the recording.
    fn read(&mut self, shared: &Shared) -> Result<(), Problem> {
        let p = self.pulse;
        let mut resampler = Resampler::new(FORMAT.rate);
        let mut mono = Vec::new();
        let mut out = Vec::new();
        let mut heard = Instant::now();
        while !shared.stop.load(Ordering::Relaxed) {
            self.turn()?;
            // SAFETY: this thread's stream; what `peek` points at is read for exactly the bytes
            // it said, before `drop` gives it back.
            unsafe {
                if (p.pa_stream_get_state)(self.stream) != STREAM_READY {
                    // The server went, or took the stream away with its microphone.
                    return Err(Problem::NoMicrophone);
                }
                loop {
                    let mut data: *const c_void = null();
                    let mut bytes = 0usize;
                    if (p.pa_stream_peek)(self.stream, &mut data, &mut bytes) < 0 {
                        return Err(self.failure());
                    }
                    if bytes == 0 {
                        break;
                    }
                    let samples = bytes / FORMAT.frame_bytes();
                    mono.clear();
                    if data.is_null() {
                        // A hole: the server skipped this much, and its time still passed. Never
                        // more than a second of it, whatever the server says.
                        mono.resize(samples.min(FORMAT.rate as usize), 0.);
                    } else {
                        let packet = std::slice::from_raw_parts(data.cast::<u8>(), bytes);
                        crate::local::audio::mono(packet, FORMAT, &mut mono);
                    }
                    (p.pa_stream_drop)(self.stream);
                    shared.take_in(&mono, &mut resampler, &mut out);
                    heard = Instant::now();
                }
            }
            if heard.elapsed() > SILENT {
                return Err(Problem::NoMicrophone);
            }
        }
        Ok(())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let p = self.pulse;
        // SAFETY: each was made by the library and is let go of once, the loop last.
        unsafe {
            if !self.stream.is_null() {
                (p.pa_stream_disconnect)(self.stream);
                (p.pa_stream_unref)(self.stream);
            }
            if !self.context.is_null() {
                (p.pa_context_disconnect)(self.context);
                (p.pa_context_unref)(self.context);
            }
            (p.pa_mainloop_free)(self.main);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library's error numbers, and a default source that isn't a microphone to listen with,
    /// each become the sentence that says what to do.
    #[test]
    fn what_the_sound_server_says_is_a_problem_the_user_can_act_on() {
        assert_eq!(problem(1), Problem::MicrophoneOff);
        assert_eq!(problem(5), Problem::NoMicrophone);
        assert_eq!(problem(6), Problem::NoSoundServer);
        assert_eq!(problem(3), Problem::Code(3));
        let microphone = Source {
            known: true,
            ..Source::default()
        };
        assert_eq!(usable(&microphone), Ok(()));
        assert_eq!(usable(&Source::default()), Err(Problem::NoMicrophone));
        let monitor = Source {
            monitor: true,
            ..microphone
        };
        assert_eq!(usable(&monitor), Err(Problem::NoMicrophone));
        let muted = Source {
            muted: true,
            ..microphone
        };
        assert_eq!(usable(&muted), Err(Problem::MicrophoneMuted));
    }

    /// The layouts the library writes (its headers, on a 64-bit Linux).
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn the_librarys_structs_are_laid_out_as_its_headers_say() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<SampleSpec>(), 12);
        assert_eq!(size_of::<ChannelMap>(), 132);
        assert_eq!(size_of::<Volume>(), 132);
        assert_eq!(size_of::<BufferAttr>(), 20);
        assert_eq!(offset_of!(ServerInfo, default_source_name), 56);
        assert_eq!(offset_of!(SourceInfo, mute), 304);
        assert_eq!(offset_of!(SourceInfo, monitor_of_sink), 308);
    }

    /// Whatever this computer has (CI's has no sound server), opening the microphone ends soon,
    /// with a recording or with a reason, and lets go of it.
    #[test]
    fn opening_the_microphone_always_answers() {
        let began = Instant::now();
        match start() {
            Ok(capture) => drop(capture),
            Err(problem) => assert!(problem.sentence_on_linux().ends_with('.')),
        }
        assert!(began.elapsed() < Duration::from_secs(20));
    }
}
