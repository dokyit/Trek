//! Trek's own dictation on this computer (`engine`): Whisper over the microphone, on Windows for a
//! Trek without package identity and on Linux always. What it decides (the sound as Whisper wants
//! it, a take's text, the model's download) is plain code every platform's tests run. The
//! microphone, the download's request and the sentences are the platform's (`crate::host`:
//! `windows` or `linux`).

pub mod audio;
#[cfg(any(windows, target_os = "linux"))]
pub mod engine;
pub mod model;
pub mod recording;
pub mod transcript;
pub mod voice;
#[cfg(any(windows, target_os = "linux"))]
pub mod whisper;
