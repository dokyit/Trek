//! Recordings through the Mac's dictation as a take would hear them: the sound goes to the helper
//! in real time, then ✓. For measuring words, names and waits (docs/PERFORMANCE.md, "Dictation"); no
//! microphone is opened.
//!
//!     dictate_bench <cases.json> <names.txt> <out.jsonl>
//!
//! `cases.json`: `[{"id": "…", "wav": "…16 kHz mono 16-bit"}]`. `names.txt`: a kind and a name a
//! line (`file voice.rs`). The helper has to be beside this program (`listen::BUNDLED`).

#[cfg(target_os = "macos")]
fn main() {
    use std::io::Write as _;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use trek_dictate::names::{Kind, Names};
    use trek_dictate::{Heard, listen, written};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let [cases, names_file, out] = args.as_slice() else {
        eprintln!("dictate_bench <cases.json> <names.txt> <out.jsonl>");
        std::process::exit(2);
    };
    let read = |p: &str| std::fs::read_to_string(p).expect("a readable file");
    let cases: Vec<serde_json::Value> = serde_json::from_str(&read(cases)).expect("cases");
    let mut names = Names::new();
    for line in read(names_file).lines() {
        let Some((kind, name)) = line.split_once(' ') else {
            continue;
        };
        let kind = match kind {
            "file" => Kind::File,
            "package" => Kind::Package,
            "symbol" => Kind::Symbol,
            "branch" => Kind::Branch,
            "model" => Kind::Model,
            "command" => Kind::Command,
            _ => continue,
        };
        names.add(kind, name);
    }
    let names = Arc::new(names);
    let mut out = std::fs::File::create(out).expect("the output");
    listen::warm("en_US");
    std::thread::sleep(Duration::from_secs(4));
    for case in &cases {
        let id = case["id"].as_str().unwrap_or_default();
        let bytes = std::fs::read(case["wav"].as_str().unwrap_or_default()).expect("the sound");
        let data = bytes.windows(4).position(|w| w == b"data").expect("a WAV") + 8;
        let sound: Vec<f32> = bytes[data..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.)
            .collect();
        let (heard, results) = async_channel::unbounded();
        let take = listen::open("en_US", 16_000., names.clone(), heard, Box::new(|| None))
            .expect("the helper");
        let start = Instant::now();
        let mut partials = Vec::new();
        let look = |partials: &mut Vec<serde_json::Value>| {
            while let Ok(h) = results.try_recv() {
                match h {
                    Heard::Partial(s) => {
                        let shown = written::write(&s, &names).text;
                        partials.push(serde_json::json!([start.elapsed().as_secs_f64(), shown]));
                    }
                    Heard::Final(s) => return Some(Ok(s)),
                    Heard::Failed(why) => return Some(Err(why)),
                }
            }
            None
        };
        for (n, part) in sound.chunks(800).enumerate() {
            let due = Duration::from_millis(50 * (n as u64 + 1));
            while start.elapsed() < due {
                look(&mut partials);
                std::thread::sleep(Duration::from_millis(2));
            }
            take.sound(part.to_vec());
        }
        let end = Instant::now();
        take.finish();
        let said = loop {
            match look(&mut partials) {
                Some(said) => break said,
                None if end.elapsed() > Duration::from_secs(10) => break Err("no answer".into()),
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        };
        let waited = end.elapsed().as_secs_f64();
        let line = match said {
            Ok(said) => {
                let started = Instant::now();
                let w = written::write(&said, &names);
                serde_json::json!({
                    "id": id, "raw": said.text, "pauses": said.pauses, "text": w.text,
                    "send": w.send, "final": waited, "partials": partials,
                    "writing_us": started.elapsed().as_micros() as u64,
                })
            }
            Err(why) => serde_json::json!({ "id": id, "text": "", "error": why.as_str() }),
        };
        println!("{id} | {}", line["text"]);
        writeln!(out, "{line}").expect("written");
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("The recognizers this measures are macOS's.");
}
