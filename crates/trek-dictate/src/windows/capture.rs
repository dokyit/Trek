//! The default microphone, recorded for Trek's on-device engine (`local`): WASAPI in shared mode,
//! on a thread of its own, in the endpoint's mix format, made into one channel of 16 kHz
//! (`local::audio`) as each packet comes, for the take's recording and its meter
//! (`local::recording`). Stopping, or dropping the `Capture`, lets go of the microphone.

use super::logic::Problem;
use crate::local::audio::{self, Format, Resampler};
use crate::local::recording::{Capture, Shared};
use ::windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use ::windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    IAudioCaptureClient, IAudioClient, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use ::windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use ::windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

/// WASAPI's buffer: room for this much sound between reads.
const BUFFER: Duration = Duration::from_millis(200);
/// The longest wait for a packet before the stop flag is looked at again.
const WAIT_MS: u32 = 50;

/// Open the default microphone and start recording: back once it's recording, or with why it
/// can't. A muted microphone records silence, and the take would end with nothing.
pub fn start() -> Result<Capture, Problem> {
    if super::winrt::microphone_muted() {
        return Err(Problem::MicrophoneMuted);
    }
    Capture::open(record)
}

/// The recording thread: open the microphone, say so (or why not), then read packets until
/// asked to stop or the microphone goes away.
fn record(shared: &Shared, ready: mpsc::Sender<Result<Format, Problem>>) {
    // SAFETY: the first COM call on this new thread, undone at its end.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut event = HANDLE::default();
    match open(&mut event) {
        Err(problem) => {
            let _ = ready.send(Err(problem));
        }
        Ok((client, capture, format)) => {
            let _ = ready.send(Ok(format));
            if let Err(e) = read(shared, &capture, event, format) {
                let problem = Problem::from_code(e.code().0);
                tracing::warn!("dictation: the recording stopped: {e}");
                if let Ok(mut lost) = shared.lost.lock() {
                    *lost = Some(problem);
                }
            }
            // SAFETY: the client this thread started.
            let _ = unsafe { client.Stop() };
        }
    }
    if !event.is_invalid() {
        // SAFETY: the event this thread made, closed once nothing waits on it.
        let _ = unsafe { CloseHandle(event) };
    }
    shared.stopped.store(true, Ordering::Relaxed);
    if com.is_ok() {
        // SAFETY: pairs the CoInitializeEx above; every COM object above is released.
        unsafe { CoUninitialize() };
    }
}

/// The default microphone in shared mode, its packets signalled on `event`, started.
fn open(event: &mut HANDLE) -> Result<(IAudioClient, IAudioCaptureClient, Format), Problem> {
    let problem = |e: ::windows::core::Error| Problem::from_code(e.code().0);
    let device = super::winrt::microphone().map_err(problem)?;
    // SAFETY: COM is initialized on this thread; every pointer below comes from the call that
    // returns it and is used while it's valid; the mix format is freed with the allocator it
    // came from, after Initialize has read it.
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(problem)?;
        let mix = client.GetMixFormat().map_err(problem)?;
        let format = read_format(mix);
        let initialized = format.ok_or(Problem::Code(0)).and_then(|_| {
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    BUFFER.as_nanos() as i64 / 100,
                    0,
                    mix,
                    None,
                )
                .map_err(problem)
        });
        CoTaskMemFree(Some(mix as *const _));
        initialized?;
        let format = format.ok_or(Problem::Code(0))?;
        *event = CreateEventW(None, false, false, None).map_err(problem)?;
        client.SetEventHandle(*event).map_err(problem)?;
        let capture: IAudioCaptureClient = client.GetService().map_err(problem)?;
        client.Start().map_err(problem)?;
        Ok((client, capture, format))
    }
}

/// The mix format a `WAVEFORMATEX` pointer describes (an extensible one by its sub-format).
///
/// # Safety
/// `mix` points at a `WAVEFORMATEX`, followed by the rest of a `WAVEFORMATEXTENSIBLE` when its
/// tag says so, as `GetMixFormat` hands them out.
unsafe fn read_format(mix: *const WAVEFORMATEX) -> Option<Format> {
    // SAFETY: as the caller promises; both structs are packed, so they're read unaligned.
    let ex = unsafe { mix.read_unaligned() };
    let mut tag = ex.wFormatTag;
    if tag == audio::WAVE_FORMAT_EXTENSIBLE && ex.cbSize >= 22 {
        // SAFETY: an extensible format's `cbSize` covers the rest of the struct.
        let ext = unsafe { (mix as *const WAVEFORMATEXTENSIBLE).read_unaligned() };
        // KSDATAFORMAT_SUBTYPE_PCM and _IEEE_FLOAT carry the plain tag in their GUID's first field.
        tag = ext.SubFormat.data1 as u16;
    }
    Format::from_wave(tag, ex.nChannels, ex.nSamplesPerSec, ex.wBitsPerSample)
}

/// Read packets as they come until asked to stop: each made into 16 kHz mono, metered, and
/// added to the recording.
fn read(
    shared: &Shared,
    capture: &IAudioCaptureClient,
    event: HANDLE,
    format: Format,
) -> ::windows::core::Result<()> {
    let mut resampler = Resampler::new(format.rate);
    let mut mono = Vec::new();
    let mut out = Vec::new();
    while !shared.stop.load(Ordering::Relaxed) {
        // SAFETY: the event this thread made, alive until it returns.
        let woke = unsafe { WaitForSingleObject(event, WAIT_MS) };
        if woke != WAIT_OBJECT_0 {
            continue;
        }
        loop {
            // SAFETY: the capture client on the thread that started it; GetBuffer's data is
            // read for exactly the frames it said, before ReleaseBuffer gives it back.
            let frames = unsafe { capture.GetNextPacketSize()? };
            if frames == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)? };
            mono.clear();
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                mono.resize(frames as usize, 0.);
            } else {
                let bytes = frames as usize * format.frame_bytes();
                // SAFETY: WASAPI handed `frames` whole frames at `data`.
                let packet = unsafe { std::slice::from_raw_parts(data, bytes) };
                audio::mono(packet, format, &mut mono);
            }
            unsafe { capture.ReleaseBuffer(frames)? };
            shared.take_in(&mono, &mut resampler, &mut out);
        }
    }
    Ok(())
}
