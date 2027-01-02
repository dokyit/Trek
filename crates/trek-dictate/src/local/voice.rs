//! Whether a sound is a voice: Silero VAD 6.2 (MIT, `assets/ggml-silero-v6.2.0.bin`, in the form
//! whisper.cpp publishes it), run here over the sound as it's recorded. Loudness alone
//! (`transcript::Speech`) takes a fan, a street or typing for speech, and Whisper, given those,
//! makes up words for them ("Thank you."). Its network is small: 0.3 M numbers, about a hundredth
//! of a second's work for a second of sound.
//!
//! Plain code, not whisper.cpp's copy of it: that one starts over at every call, where a take is
//! listened to as it grows, and leaves out the sound before each window the network was made
//! with. Every platform's tests run it.

use super::audio::RATE;
use super::transcript::{Speech, unspoken};
use std::ops::Range;
use std::sync::LazyLock;

/// Samples the network judges at a time (32 ms), and those before them it's shown as well.
const WINDOW: usize = 512;
const BEFORE: usize = 64;
/// Its spectrum: this many samples, every `HOP`, into `BINS` bands.
const SPECTRUM: usize = 256;
const HOP: usize = 128;
const BINS: usize = 129;
/// What it remembers from one window to the next.
const MEMORY: usize = 128;

/// A voice starts where the network is at least this sure of two windows in a row (64 ms)…
const SURE: f32 = 0.3;
/// …and goes on for as long as it's this sure.
const STILL: f32 = 0.15;
/// Loud sound this close to a voice is part of it: a soft first or last syllable. Beside
/// `transcript::PAD`, so 0.6 s either side.
pub const NEAR: usize = RATE as usize * 3 / 10;

static MODEL: &[u8] = include_bytes!("../../assets/ggml-silero-v6.2.0.bin");
static NET: LazyLock<Option<Net>> = LazyLock::new(|| Net::read(MODEL));

/// One layer's weights, a row per output, and what's added to each.
struct Layer {
    weights: Vec<f32>,
    bias: Vec<f32>,
}

impl Layer {
    /// `input` through the layer, into `out`.
    fn apply(&self, input: &[f32], out: &mut [f32]) {
        let rows = self.weights.chunks_exact(input.len());
        for ((out, row), bias) in out.iter_mut().zip(rows).zip(&self.bias) {
            *out = dot(row, input) + bias;
        }
    }
}

struct Net {
    /// The spectrum's waves, `2 * BINS` rows of `SPECTRUM`: cosines, then sines.
    waves: Vec<f32>,
    /// Four convolutions over three steps of time, each with its stride.
    encoder: [(Layer, usize); 4],
    from_input: Layer,
    from_memory: Layer,
    last: Layer,
}

/// The sum of `a` times `b`, eight at a time so the compiler uses the processor's wide registers.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0f32; 8];
    let (wide_a, rest_a) = a.as_chunks::<8>();
    let (wide_b, rest_b) = b.as_chunks::<8>();
    for (a, b) in wide_a.iter().zip(wide_b) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    let rest: f32 = rest_a.iter().zip(rest_b).map(|(a, b)| a * b).sum();
    sums.iter().sum::<f32>() + rest
}

fn sigmoid(x: f32) -> f32 {
    1. / (1. + (-x).exp())
}

/// A 16-bit float's value.
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1. } else { -1. };
    let (exponent, fraction) = (bits >> 10 & 0x1f, f32::from(bits & 0x3ff) / 1024.);
    match exponent {
        0 => sign * fraction * 2f32.powi(-14),
        e => sign * (1. + fraction) * 2f32.powi(i32::from(e) - 15),
    }
}

impl Net {
    /// The network in a ggml file: a header, then each tensor's shape, name and numbers.
    fn read(file: &[u8]) -> Option<Net> {
        let mut rest = file;
        let mut bytes = |n: usize| rest.split_off(..n);
        let mut word = || Some(u32::from_le_bytes(bytes(4)?.try_into().ok()?) as usize);
        if word()? != 0x6767_6d6c {
            return None;
        }
        // The kind of model by name, its version, its window, and the sizes of its layers.
        let name = word()?;
        bytes(name)?;
        bytes(5 * 4)?;
        let layers = u32::from_le_bytes(bytes(4)?.try_into().ok()?) as usize;
        bytes((layers * 3 + 4) * 4)?;

        let mut tensors = std::collections::HashMap::new();
        while let Some(head) = bytes(3 * 4) {
            let head: Vec<usize> = (head.as_chunks::<4>().0.iter())
                .map(|b| u32::from_le_bytes(*b) as usize)
                .collect();
            let [dimensions, name, kind] = head[..] else {
                return None;
            };
            let count = (bytes(dimensions * 4)?.as_chunks::<4>().0.iter())
                .map(|b| u32::from_le_bytes(*b) as usize)
                .product::<usize>();
            let name = std::str::from_utf8(bytes(name)?).ok()?;
            let numbers: Vec<f32> = if kind == 0 {
                let all = bytes(count * 4)?.as_chunks::<4>().0;
                all.iter().map(|b| f32::from_le_bytes(*b)).collect()
            } else {
                let all = bytes(count * 2)?.as_chunks::<2>().0;
                all.iter().map(|b| half(u16::from_le_bytes(*b))).collect()
            };
            tensors.insert(name, numbers);
        }
        let mut layer = |weights: &str, bias: &str, inputs: usize, outputs: usize| {
            let (weights, bias) = (tensors.remove(weights)?, tensors.remove(bias)?);
            (weights.len() == inputs * outputs && bias.len() == outputs)
                .then_some(Layer { weights, bias })
        };
        let mut step = |n: usize, inputs: usize, outputs: usize, stride: usize| {
            let part = |what| format!("_model.encoder.{n}.reparam_conv.{what}");
            let read = layer(&part("weight"), &part("bias"), inputs * 3, outputs)?;
            Some((read, stride))
        };
        let encoder = [
            step(0, BINS, 128, 1)?,
            step(1, 128, 64, 2)?,
            step(2, 64, 64, 2)?,
            step(3, 64, MEMORY, 1)?,
        ];
        let mut memory = |which: &str| {
            let part = |what| format!("_model.decoder.rnn.{what}_{which}");
            layer(&part("weight"), &part("bias"), MEMORY, 4 * MEMORY)
        };
        let (from_input, from_memory) = (memory("ih")?, memory("hh")?);
        let last = layer(
            "_model.decoder.decoder.2.weight",
            "_model.decoder.decoder.2.bias",
            MEMORY,
            1,
        )?;
        let waves = tensors.remove("_model.stft.forward_basis_buffer")?;
        (waves.len() == 2 * BINS * SPECTRUM).then_some(Net {
            waves,
            encoder,
            from_input,
            from_memory,
            last,
        })
    }
}

/// The network over a sound, window by window.
struct Voice {
    /// The samples before the window, then as much of the window as there is.
    sound: Vec<f32>,
    hidden: [f32; MEMORY],
    cell: [f32; MEMORY],
    windows: usize,
    /// Windows in a row it was sure of, and whether a voice is going on.
    sure: usize,
    going: bool,
    heard: Option<Range<usize>>,
}

impl Default for Voice {
    fn default() -> Self {
        Voice {
            sound: vec![0.; BEFORE],
            hidden: [0.; MEMORY],
            cell: [0.; MEMORY],
            windows: 0,
            sure: 0,
            going: false,
            heard: None,
        }
    }
}

impl Voice {
    fn push(&mut self, net: &Net, mut samples: &[f32]) {
        while !samples.is_empty() {
            let take = (BEFORE + WINDOW - self.sound.len()).min(samples.len());
            self.sound.extend_from_slice(&samples[..take]);
            samples = &samples[take..];
            if self.sound.len() == BEFORE + WINDOW {
                let chance = self.judge(net);
                self.note(chance);
                self.sound.drain(..WINDOW);
            }
        }
    }

    /// How sure the network is that the window in `sound` is a voice, 0 to 1.
    fn judge(&mut self, net: &Net) -> f32 {
        // The end again, backwards, as the spectrum's last step runs past it.
        let mut sound = self.sound.clone();
        let end = sound.len() - 1;
        sound.extend((1..=BEFORE).map(|i| self.sound[end - i]));
        // A row of bands for each step of time.
        let mut steps: Vec<Vec<f32>> = sound
            .windows(SPECTRUM)
            .step_by(HOP)
            .map(|part| {
                let wave = |i: usize| dot(&net.waves[i * SPECTRUM..][..SPECTRUM], part);
                (0..BINS).map(|i| wave(i).hypot(wave(BINS + i))).collect()
            })
            .collect();
        for (layer, stride) in &net.encoder {
            let inputs = steps[0].len();
            // Each output band's weights are kept three steps to an input band.
            let mut around = vec![0.; inputs * 3];
            steps = (0..steps.len())
                .step_by(*stride)
                .map(|at| {
                    for (band, three) in around.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        let step = |at: Option<usize>| at.and_then(|at| steps.get(at));
                        let value = |at| step(at).map_or(0., |s: &Vec<f32>| s[band]);
                        *three = [
                            value(at.checked_sub(1)),
                            value(Some(at)),
                            value(Some(at + 1)),
                        ];
                    }
                    let mut out = vec![0.; layer.bias.len()];
                    layer.apply(&around, &mut out);
                    out.iter_mut().for_each(|x| *x = x.max(0.));
                    out
                })
                .collect();
        }
        let (mut gates, mut remembered) = ([0.; 4 * MEMORY], [0.; 4 * MEMORY]);
        net.from_input.apply(&steps[0], &mut gates);
        net.from_memory.apply(&self.hidden, &mut remembered);
        let gate = |which: usize, i: usize| {
            let at = which * MEMORY + i;
            gates[at] + remembered[at]
        };
        for i in 0..MEMORY {
            let (input, forget, new, output) = (gate(0, i), gate(1, i), gate(2, i), gate(3, i));
            self.cell[i] = sigmoid(forget) * self.cell[i] + sigmoid(input) * new.tanh();
            self.hidden[i] = sigmoid(output) * self.cell[i].tanh();
        }
        let mut chance = [0.];
        let shown = self.hidden.map(|h| h.max(0.));
        net.last.apply(&shown, &mut chance);
        sigmoid(chance[0])
    }

    fn note(&mut self, chance: f32) {
        self.sure = if chance >= SURE { self.sure + 1 } else { 0 };
        self.windows += 1;
        if self.sure >= 2 {
            self.going = true;
        } else if chance < STILL {
            self.going = false;
        }
        if self.going {
            let end = self.windows * WINDOW;
            let start = match &self.heard {
                Some(h) => h.start,
                None => end - 2 * WINDOW,
            };
            self.heard = Some(start..end);
        }
    }
}

/// When someone is speaking in a take: where the sound is louder than the room
/// ([`Speech`]) and there's a voice in it.
#[derive(Default)]
pub struct Spoken {
    loud: Speech,
    voice: Voice,
}

impl Spoken {
    /// The take's next samples.
    pub fn push(&mut self, samples: &[f32]) {
        self.loud.push(samples);
        if let Some(net) = &*NET {
            self.voice.push(net, samples);
        }
    }

    /// From the first speech to the end of the last, if any.
    pub fn heard(&self) -> Option<Range<usize>> {
        let loud = self.loud.heard()?;
        if NET.is_none() {
            return Some(loud);
        }
        let voice = self.voice.heard.as_ref()?;
        let start = loud.start.max(voice.start.saturating_sub(NEAR));
        let end = loud.end.min(voice.end + NEAR);
        (start < end).then_some(start..end)
    }

    /// The take should end on its own ([`unspoken`]).
    pub fn over(&self) -> bool {
        unspoken(self.loud.samples(), self.heard().as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = RATE as usize;

    fn at(mut sound: Vec<f32>, db: f32) -> Vec<f32> {
        let power = sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32;
        let gain = 10f32.powf(db / 20.) / power.sqrt();
        sound.iter_mut().for_each(|s| *s *= gain);
        sound
    }

    /// Hiss, the same every time.
    fn hiss(samples: usize) -> Vec<f32> {
        let mut seed = 1u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed as f32 / 2f32.powi(31) - 1.
        };
        (0..samples).map(|_| next()).collect()
    }

    /// The hiss without its highs: a fan, or a road outside.
    fn rumble(samples: usize) -> Vec<f32> {
        let mut low = 0.;
        let smooth = |x| {
            low = 0.97 * low + 0.03 * x;
            low
        };
        hiss(samples).into_iter().map(smooth).collect()
    }

    /// Keys being typed: a burst of hiss five times a second.
    fn typing(samples: usize) -> Vec<f32> {
        let key = |(i, x)| if i % 3200 < 1280 { x } else { 0. };
        hiss(samples).into_iter().enumerate().map(key).collect()
    }

    /// The mains through a loudspeaker.
    fn hum(samples: usize) -> Vec<f32> {
        let wave = |t: f32, k: f32| (2. * std::f32::consts::PI * 50. * k * t).sin() / k;
        let at = |i: usize| i as f32 / RATE as f32;
        (0..samples)
            .map(|i| [1., 2., 3., 5.].iter().map(|k| wave(at(i), *k)).sum())
            .collect()
    }

    /// Someone saying "a, i, e, o, u" (1.2 s), as a throat makes it: pulses, falling in pitch,
    /// through the three resonances of each vowel.
    fn vowels() -> Vec<f32> {
        let mut said = vec![];
        let mut turn = 0.;
        for resonances in [
            [730., 1090., 2440.],
            [270., 2290., 3010.],
            [530., 1840., 2480.],
            [570., 840., 2410.],
            [300., 870., 2240.],
        ] {
            let length = SECOND * 18 / 100;
            let mut sound: Vec<f32> = (0..length)
                .map(|i| {
                    turn += (130. - 25. * i as f32 / length as f32) / RATE as f32;
                    if turn < 1. {
                        return 0.;
                    }
                    turn -= 1.;
                    1.
                })
                .collect();
            for (pitch, width) in resonances.into_iter().zip([80., 110., 160.]) {
                let circle = std::f32::consts::PI / RATE as f32;
                let ring = (-circle * width).exp();
                let back = 2. * ring * (2. * circle * pitch).cos();
                let (mut last, mut before) = (0., 0.);
                for s in &mut sound {
                    *s += back * last - ring * ring * before;
                    (before, last) = (last, *s);
                }
            }
            for (i, s) in sound.iter_mut().enumerate() {
                *s *= (i.min(length - i) as f32 / (0.03 * RATE as f32)).min(1.);
            }
            said.extend(sound);
            said.extend(vec![0.; SECOND * 6 / 100]);
        }
        said
    }

    fn heard(sound: &[f32]) -> Option<Range<usize>> {
        let mut spoken = Spoken::default();
        // In packets, as a microphone hands it over.
        sound.chunks(441).for_each(|packet| spoken.push(packet));
        spoken.heard()
    }

    /// The fault: a fan, a road, typing or a hum was given to Whisper, which made words of it.
    #[test]
    fn a_noisy_room_with_nobody_speaking_isnt_speech() {
        let long = 2 * SECOND;
        for (what, noise) in [
            ("hiss", at(hiss(long), -35.)),
            ("a fan", at(rumble(long), -30.)),
            ("typing", at(typing(long), -30.)),
            ("a hum", at(hum(long), -30.)),
        ] {
            let mut loud = Speech::default();
            loud.push(&noise);
            assert!(loud.heard().is_some(), "{what} is loud enough to try");
            assert_eq!(heard(&noise), None, "{what}");
        }
    }

    #[test]
    fn a_voice_is_speech_loud_or_quiet() {
        for db in [-20., -30., -42.] {
            let room = at(hiss(SECOND), -65.);
            let sound = [room.clone(), at(vowels(), db), room].concat();
            let heard = heard(&sound).unwrap_or_else(|| panic!("a voice at {db} dB"));
            let said = SECOND..SECOND + vowels().len();
            assert!(heard.start <= said.start + SECOND / 20, "{heard:?} at {db}");
            assert!(heard.end + SECOND / 10 >= said.end, "{heard:?} at {db}");
        }
    }

    /// Words at the very start and end of a take, with nothing around them.
    #[test]
    fn a_voice_that_fills_the_take_is_all_speech() {
        let said = at(vowels(), -25.);
        let heard = heard(&said).expect("a voice");
        assert!(heard.start <= SECOND / 20, "{heard:?}");
        assert!(heard.end + SECOND / 10 >= said.len(), "{heard:?}");
    }

    /// Over a fan that goes on after the last word, the take's speech is the words, so Whisper
    /// isn't given seconds of fan to end them with "Thank you."
    #[test]
    fn noise_before_and_after_a_voice_isnt_part_of_it() {
        let mut sound = at(rumble(6 * SECOND), -40.);
        let said = at(vowels(), -22.);
        let voice = 2 * SECOND..2 * SECOND + said.len();
        for (s, v) in sound[voice.clone()].iter_mut().zip(said) {
            *s += v;
        }
        let heard = heard(&sound).expect("a voice");
        let near = NEAR + SECOND / 2;
        assert!(heard.start <= voice.start, "{heard:?}");
        assert!(heard.start + near >= voice.start, "{heard:?}");
        assert!(heard.end + SECOND / 10 >= voice.end, "{heard:?}");
        assert!(heard.end <= voice.end + near, "{heard:?}");
    }
}
