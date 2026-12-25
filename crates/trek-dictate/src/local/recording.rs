//! A take's recording as the on-device engine (`engine`) reads it: the sound so far, which grows
//! as the microphone's packets come (`Shared`), and the microphone itself, open on a thread of its
//! own while a `Capture` lives. Each platform's `capture` brings the thread's body (`Record`).

use super::audio::{Format, Resampler};
use crate::problem::Problem;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

/// How long the microphone may take to open.
const OPEN: Duration = Duration::from_secs(5);

/// A recording thread's body: open the microphone, say so (or why not), then `Shared::take_in`
/// each packet until `Shared::stop`, and set `Shared::stopped` once the microphone is let go of.
pub type Record = fn(&Shared, mpsc::Sender<Result<Format, Problem>>);

/// What the recording thread shares.
#[derive(Default)]
pub struct Shared {
    /// The sound so far: one channel at 16 kHz.
    pub audio: Mutex<Vec<f32>>,
    /// Where each packet's loudness goes (0 to 1, as f32 bits, the loudest kept): the take's
    /// meter, once a take has the recording.
    pub meter: Mutex<Option<Arc<AtomicU32>>>,
    /// Why the recording stopped by itself (the microphone went away), if it did.
    pub lost: Mutex<Option<Problem>>,
    /// Asked to stop.
    pub stop: AtomicBool,
    /// Stopped: the microphone is let go of.
    pub stopped: AtomicBool,
}

impl Shared {
    /// A recording that's already complete (a file's), stopped.
    pub fn recorded(sound: Vec<f32>) -> Shared {
        let shared = Shared {
            audio: Mutex::new(sound),
            ..Shared::default()
        };
        shared.stop.store(true, Ordering::Relaxed);
        shared.stopped.store(true, Ordering::Relaxed);
        shared
    }

    /// Stop recording: the microphone is let go of within a packet or two. What was recorded
    /// stays.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Why the recording stopped by itself, if it did.
    pub fn lost(&self) -> Option<Problem> {
        self.lost.lock().ok().and_then(|l| l.clone())
    }

    /// A packet of the microphone's, one channel at the rate `resampler` was made for: metered,
    /// and added to the recording. `out` is only room to work in.
    pub fn take_in(&self, mono: &[f32], resampler: &mut Resampler, out: &mut Vec<f32>) {
        out.clear();
        resampler.push(mono, out);
        if out.is_empty() {
            return;
        }
        let level = crate::loudness(out).to_bits();
        if let Some(meter) = self.meter.lock().ok().and_then(|m| m.clone()) {
            // Non-negative floats order as their bits do: the loudest packet wins.
            meter.fetch_max(level, Ordering::Relaxed);
        }
        if let Ok(mut audio) = self.audio.lock() {
            audio.extend_from_slice(out);
        }
    }

    /// A copy of the sound from sample `from` on.
    pub fn since(&self, from: usize) -> Vec<f32> {
        self.slice(from..usize::MAX)
    }

    /// A copy of the sound in `range` (as much of it as there is).
    pub fn slice(&self, range: std::ops::Range<usize>) -> Vec<f32> {
        self.audio
            .lock()
            .map(|a| {
                let end = range.end.min(a.len());
                a[range.start.min(end)..end].to_vec()
            })
            .unwrap_or_default()
    }
}

/// The microphone, recording.
pub struct Capture {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Capture {
    /// Open the microphone on a thread of its own, where `record` keeps it open: it says it's
    /// recording (or why it can't) through the sender, then feeds the `Shared` until it's asked
    /// to stop. Back once it's recording, or with why it can't.
    pub fn open(record: Record) -> Result<Capture, Problem> {
        let shared = Arc::new(Shared::default());
        let (ready, opened) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("trek-dictate-mic".into())
            .spawn({
                let shared = shared.clone();
                move || record(&shared, ready)
            })
            .map_err(|_| Problem::NoAnswer)?;
        let capture = Capture {
            shared,
            thread: Some(thread),
        };
        match opened.recv_timeout(OPEN) {
            Ok(Ok(format)) => {
                tracing::info!("dictation: recording the microphone ({format:?})");
                Ok(capture)
            }
            Ok(Err(problem)) => Err(problem),
            // Dropping the capture stops the thread, whenever it gets that far.
            Err(_) => Err(Problem::NoAnswer),
        }
    }

    pub fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// Stop recording: the microphone is let go of within a packet or two. What was recorded
    /// stays.
    pub fn stop(&self) {
        self.shared.stop();
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording thread's packets reach the take: resampled, metered, and kept after it stops.
    #[test]
    fn packets_are_metered_and_kept() {
        fn tone(shared: &Shared, ready: mpsc::Sender<Result<Format, Problem>>) {
            let format = Format {
                rate: 48_000,
                channels: 1,
                sample: super::super::audio::Sample::F32,
            };
            let _ = ready.send(Ok(format));
            let mut resampler = Resampler::new(format.rate);
            let mut out = Vec::new();
            while !shared.stop.load(Ordering::Relaxed) {
                shared.take_in(&[0.5; 4_800], &mut resampler, &mut out);
                std::thread::sleep(Duration::from_millis(1));
            }
            shared.stopped.store(true, Ordering::Relaxed);
        }
        let capture = Capture::open(tone).expect("it opens");
        let shared = capture.shared().clone();
        let meter = Arc::new(AtomicU32::new(0));
        *shared.meter.lock().unwrap() = Some(meter.clone());
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while (shared.since(0).len() < 3_200 || meter.load(Ordering::Relaxed) == 0)
            && std::time::Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(capture);
        assert!(shared.stopped.load(Ordering::Relaxed), "let go of");
        assert!(shared.since(0).len() >= 3_200, "a third of 48 kHz");
        assert!(f32::from_bits(meter.load(Ordering::Relaxed)) > 0.5);
        assert_eq!(shared.slice(0..10).len(), 10);
    }

    #[test]
    fn a_microphone_that_cant_open_says_why() {
        fn none(shared: &Shared, ready: mpsc::Sender<Result<Format, Problem>>) {
            let _ = ready.send(Err(Problem::NoMicrophone));
            shared.stopped.store(true, Ordering::Relaxed);
        }
        assert_eq!(Capture::open(none).err(), Some(Problem::NoMicrophone));
    }
}
