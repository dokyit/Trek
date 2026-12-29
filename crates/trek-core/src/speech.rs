//! Read aloud: an answer (or any Markdown) spoken with the computer's own voice. macOS has `say`,
//! Windows its speech synthesizer through PowerShell, Linux `espeak-ng`, `espeak` or Speech
//! Dispatcher's `spd-say` where one is installed; with none of them there's nothing to offer.
//!
//! [`speakable`] turns Markdown into what's worth hearing (no code, no link targets, no maths
//! markers), [`Engine::plan`] says how a voice is run for it, and a [`Speaker`] speaks one thing
//! at a time. The text goes to the voice on its standard input, never in a command line, which
//! other users of the computer could read.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use trek_i18n::{Said, said};

/// Which voice, and how fast. None: the system's own choice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Voice {
    /// A voice's name as the system lists it ("Daniel", "Microsoft Zira Desktop").
    pub name: Option<String>,
    /// Words a minute.
    pub rate: Option<u32>,
}

/// A program that speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// macOS `say`.
    Say,
    /// Windows' `System.Speech` synthesizer, run by Windows PowerShell.
    Sapi,
    /// `espeak-ng`.
    EspeakNg,
    /// `espeak`.
    Espeak,
    /// Speech Dispatcher's `spd-say` (the desktop's own voice on most Linux systems).
    SpdSay,
}

/// How to run a voice for one utterance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Set on the process (a voice's name for PowerShell, so it's never part of the script).
    pub env: Vec<(String, String)>,
    /// Written to its standard input, then closed.
    pub stdin: String,
}

/// How a reading is going (`Speaker::poll`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    Speaking,
    /// Read to its end, or stopped, or never started.
    Over,
    /// The voice gave up, and why, as a sentence for the user.
    Failed(Said),
}

/// The environment variable the PowerShell script reads the voice's name from.
const VOICE_ENV: &str = "TREK_SPEECH_VOICE";

/// The longest line handed to `spd-say`, in bytes: it reads up to 16 KB at once and would cut a
/// longer one anywhere, in the middle of a letter too.
const SPD_LINE: usize = 4000;

/// How long a new reading waits for the last one to have been told to stop.
const QUIET_WAIT: Duration = Duration::from_secs(3);

impl Engine {
    /// The programs looked for, in order, on this system.
    pub fn candidates() -> &'static [Engine] {
        if cfg!(target_os = "macos") {
            &[Engine::Say]
        } else if cfg!(windows) {
            &[Engine::Sapi]
        } else {
            &[Engine::EspeakNg, Engine::Espeak, Engine::SpdSay]
        }
    }

    /// The program's name as it's found on the PATH.
    pub fn program(self) -> &'static str {
        match self {
            Engine::Say => "say",
            Engine::Sapi => "powershell",
            Engine::EspeakNg => "espeak-ng",
            Engine::Espeak => "espeak",
            Engine::SpdSay => "spd-say",
        }
    }

    /// How `program` (this engine, where it was found) speaks `text` in `voice`.
    pub fn plan(self, program: &Path, text: &str, voice: &Voice) -> Plan {
        // A name is the user's setting, but one that looks like a flag is still no name.
        let name = voice
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty() && !n.starts_with('-'));
        let rate = voice.rate.map(|r| r.clamp(80, 450));
        let mut args: Vec<String> = vec![];
        let mut env = vec![];
        let mut stdin = text.to_string();
        match self {
            Engine::Say => {
                if let Some(n) = name {
                    args.extend(["-v".into(), n.into()]);
                }
                if let Some(r) = rate {
                    args.extend(["-r".into(), r.to_string()]);
                }
                // `-f -`: the text is read from standard input.
                args.extend(["-f".into(), "-".into()]);
            }
            Engine::Sapi => {
                // The synthesizer's rate runs from -10 to 10, 0 being about 180 words a minute.
                let sapi = rate.map_or(0, |r| ((r as i32 - 180) / 18).clamp(-10, 10));
                if let Some(n) = name {
                    env.push((VOICE_ENV.to_string(), n.to_string()));
                }
                let script = format!(
                    "$ErrorActionPreference = 'Stop'; \
                     Add-Type -AssemblyName System.Speech; \
                     [Console]::InputEncoding = [System.Text.Encoding]::UTF8; \
                     $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                     if ($env:{VOICE_ENV}) {{ try {{ $s.SelectVoice($env:{VOICE_ENV}) }} catch {{}} }}; \
                     $s.Rate = {sapi}; \
                     $s.Speak([Console]::In.ReadToEnd())"
                );
                args.extend([
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-Command".into(),
                    script,
                ]);
            }
            Engine::EspeakNg | Engine::Espeak => {
                if let Some(n) = name {
                    args.extend(["-v".into(), n.into()]);
                }
                if let Some(r) = rate {
                    args.extend(["-s".into(), r.to_string()]);
                }
                args.push("--stdin".into());
            }
            Engine::SpdSay => {
                // `-e`: standard input, line by line; with `-w` it hands the server a line once
                // the one before has been spoken, so ending it leaves one line at most to stop.
                // Priority `text`, as when it's given text to say (`-e` alone would be `message`).
                if let Some(n) = name {
                    args.extend(["-y".into(), n.into()]);
                }
                if let Some(r) = rate {
                    // -100 to 100, 0 being the voice's default.
                    let spd = ((r as i32 - 180) * 100 / 270).clamp(-100, 100);
                    args.extend(["-r".into(), spd.to_string()]);
                }
                args.extend(["-P".into(), "text".into(), "-w".into(), "-e".into()]);
                stdin = spd_lines(text);
            }
        }
        Plan {
            program: program.to_path_buf(),
            args,
            env,
            stdin,
        }
    }

    /// The arguments that make this voice's server stop, where ending the program that asked isn't
    /// enough: Speech Dispatcher speaks what it was handed whether its client is there or not.
    /// It cancels what other programs are saying too; `spd-say` has no way to name one.
    fn quiet(self) -> Option<&'static [&'static str]> {
        (self == Engine::SpdSay).then_some(&["-C"])
    }

    /// Why this voice gave up, from what it wrote to standard error.
    fn failure(self, said: &str) -> Said {
        let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
        let (voice, line) = match self {
            Engine::Say => (said!("speech-voice-mac"), lines.next()),
            Engine::Sapi => (said!("speech-voice-windows"), lines.next()),
            // Linux's sound libraries grumble first; the program itself speaks last.
            _ => (self.program().into(), lines.next_back()),
        };
        match line {
            Some(line) => {
                let line: String = line.chars().take(200).collect();
                said!("speech-failed-why", voice = voice, why = line)
            }
            None => said!("speech-failed", voice = voice),
        }
    }
}

/// `text` as `spd-say -e` can read it: no empty lines (it would wait for one to be spoken), none
/// longer than `SPD_LINE`, and none starting with `!-!`, which it runs as a command to the speech
/// server instead of saying it.
fn spd_lines(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut rest = line.trim();
        while !rest.is_empty() {
            let mut end = rest.len();
            if end > SPD_LINE {
                end = SPD_LINE;
                while !rest.is_char_boundary(end) {
                    end -= 1;
                }
                // After a sentence, else between words.
                let head = &rest[..end];
                end = match head.rfind(". ") {
                    Some(at) => at + 1,
                    None => head.rfind(' ').filter(|at| *at > 0).unwrap_or(end),
                };
            }
            if rest.starts_with("!-!") {
                out.push(' ');
            }
            out.push_str(rest[..end].trim_end());
            out.push('\n');
            rest = rest[end..].trim_start();
        }
    }
    out
}

/// The voice this system has, and where its program is: looked for once a launch.
pub fn engine() -> Option<(Engine, PathBuf)> {
    static FOUND: OnceLock<Option<(Engine, PathBuf)>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            Engine::candidates()
                .iter()
                .find_map(|e| crate::detect::which(e.program()).map(|p| (*e, p)))
        })
        .clone()
}

/// Whether anything can be read aloud here.
pub fn available() -> bool {
    engine().is_some()
}

/// Speaks one thing at a time: starting another stops the first.
#[derive(Default)]
pub struct Speaker {
    current: Mutex<Option<Current>>,
    /// Set once the last reading's server has been told to stop (`Engine::quiet`).
    quieting: Mutex<Option<Arc<AtomicBool>>>,
    /// Counts the stops: a reading asked for before the last one never starts (`turn`).
    turn: AtomicU64,
}

/// What's being read, and by what.
struct Current {
    child: Child,
    engine: Engine,
    program: PathBuf,
    /// What it wrote to standard error, as it comes.
    said: Arc<Mutex<Vec<u8>>>,
}

impl Speaker {
    pub const fn new() -> Speaker {
        Speaker {
            current: Mutex::new(None),
            quieting: Mutex::new(None),
            turn: AtomicU64::new(0),
        }
    }

    /// Stop what's being said, for the next reading: the turn to give `speak`.
    pub fn turn(&self) -> u64 {
        self.stop();
        self.turn.load(Ordering::SeqCst)
    }

    /// Speak `markdown` (made [`speakable`] first) with the system's voice, unless there has been
    /// a stop since `turn`. Nothing to say, or no voice: an error saying so.
    ///
    /// Not for the main thread: it waits for the last reading to have gone quiet.
    pub fn speak(&self, turn: u64, markdown: &str, voice: &Voice) -> Result<(), Said> {
        let text = speakable(markdown);
        if text.trim().is_empty() {
            return Err(said!("speech-nothing"));
        }
        let Some((engine, program)) = engine() else {
            return Err(said!("speech-no-voice"));
        };
        self.start(turn, engine, &program, &text, voice)
    }

    /// Speak `text` with `engine`, found at `program`.
    fn start(
        &self,
        turn: u64,
        engine: Engine,
        program: &Path,
        text: &str,
        voice: &Voice,
    ) -> Result<(), Said> {
        // The stop before this one mustn't reach what's said now.
        let told = lock(&self.quieting).clone();
        if let Some(told) = told {
            let until = Instant::now() + QUIET_WAIT;
            while !told.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        // Held until it's in place, so a stop comes either before it starts or after.
        let mut current = lock(&self.current);
        if self.turn.load(Ordering::SeqCst) != turn {
            return Ok(());
        }
        let (child, said) = spawn(&engine.plan(program, text, voice))
            .map_err(|e| engine.failure(&e.to_string()))?;
        *current = Some(Current {
            child,
            engine,
            program: program.to_path_buf(),
            said,
        });
        Ok(())
    }

    /// Stop speaking, if it is.
    pub fn stop(&self) {
        let now = {
            let mut current = lock(&self.current);
            self.turn.fetch_add(1, Ordering::SeqCst);
            current.take()
        };
        let Some(mut now) = now else {
            return;
        };
        let over = matches!(now.child.try_wait(), Ok(Some(_)));
        let _ = now.child.kill();
        let _ = now.child.wait();
        crate::procs::unregister(now.child.id() as i32);
        if let Some(args) = now.engine.quiet().filter(|_| !over) {
            let mut command = crate::procs::command(&now.program);
            command
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            // Started here, so a quit right after still sends it; waited for on a thread.
            if let Ok(mut child) = command.spawn() {
                let told = Arc::new(AtomicBool::new(false));
                *lock(&self.quieting) = Some(told.clone());
                std::thread::spawn(move || {
                    let _ = child.wait();
                    told.store(true, Ordering::SeqCst);
                });
            }
        }
    }

    /// How the reading is going. A failure is said once.
    pub fn poll(&self) -> Reading {
        let mut current = lock(&self.current);
        let ended = match current.as_mut() {
            None => return Reading::Over,
            Some(now) => match now.child.try_wait() {
                Ok(None) => return Reading::Speaking,
                Ok(Some(status)) => status.success(),
                Err(_) => true,
            },
        };
        let Some(now) = current.take() else {
            return Reading::Over;
        };
        crate::procs::unregister(now.child.id() as i32);
        if ended {
            return Reading::Over;
        }
        let said = String::from_utf8_lossy(&lock(&now.said)).into_owned();
        Reading::Failed(now.engine.failure(&said))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The speaker Trek reads aloud with.
pub fn speaker() -> &'static Speaker {
    static SPEAKER: Speaker = Speaker::new();
    &SPEAKER
}

/// Start `plan`'s program: in a process group of its own, tracked so it ends with Trek, its text
/// written to its standard input from a thread of its own (a long answer fills the pipe), and
/// what it writes to standard error kept (the first 64 KB) by another.
fn spawn(plan: &Plan) -> std::io::Result<(Child, Arc<Mutex<Vec<u8>>>)> {
    let mut command = crate::procs::command(&plan.program);
    command
        .args(&plan.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for (k, v) in &plan.env {
        command.env(k, v);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    crate::procs::register(child.id() as i32);
    if let Some(mut pipe) = child.stdin.take() {
        let text = plan.stdin.clone();
        std::thread::spawn(move || {
            let _ = pipe.write_all(text.as_bytes());
        });
    }
    let said = Arc::new(Mutex::new(vec![]));
    if let Some(mut pipe) = child.stderr.take() {
        let said = said.clone();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                let mut said = lock(&said);
                if said.len() < 64 * 1024 {
                    said.extend_from_slice(&chunk[..n]);
                }
            }
        });
    }
    Ok((child, said))
}

// ---------- what's worth hearing ----------

/// Markdown as it's read aloud: headings, paragraphs and list items as sentences; a table row by
/// row; inline code's text kept; a link's text without its address; images left out; maths
/// without its `$` markers (a few commands said in words); a code block as "Code block omitted.";
/// Trek's own blocks (`trek-…`) skipped, except a study card, which is read as its question and
/// options ("Option A, …").
pub fn speakable(md: &str) -> String {
    let lines: Vec<&str> = md.lines().collect();
    let mut out: Vec<String> = vec![];
    let mut para: Vec<String> = vec![];
    let flush = |para: &mut Vec<String>, out: &mut Vec<String>| {
        let joined = para.join(" ");
        let joined = squash(&joined);
        if !joined.is_empty() {
            out.push(joined);
        }
        para.clear();
    };
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        // A fenced block, to its closing fence (or the end).
        if let Some((mark, len, info)) = fence_open(t) {
            let mut body: Vec<&str> = vec![];
            i += 1;
            while i < lines.len() && !fence_closes(lines[i].trim(), mark, len) {
                body.push(lines[i]);
                i += 1;
            }
            i += 1;
            flush(&mut para, &mut out);
            let word = info
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if let Some(q) = study_card(info, &body.join("\n")) {
                out.push(question(&q));
            } else if word.starts_with("trek") {
                // Trek's own blocks (a chart, a plan) say nothing aloud.
            } else if matches!(word.as_str(), "math" | "latex" | "tex" | "katex") {
                let said = squash(&maths(&body.join(" ")));
                if !said.is_empty() {
                    out.push(sentence(&said));
                }
            } else {
                out.push("Code block omitted.".into());
            }
            continue;
        }
        if t.is_empty() {
            flush(&mut para, &mut out);
            i += 1;
            continue;
        }
        // Display maths, on one line or several.
        if let Some(rest) = t.strip_prefix("$$") {
            flush(&mut para, &mut out);
            let mut body = String::new();
            match rest.find("$$") {
                Some(end) => {
                    body.push_str(&rest[..end]);
                    i += 1;
                }
                None => {
                    body.push_str(rest);
                    i += 1;
                    while i < lines.len() {
                        let l = lines[i].trim();
                        i += 1;
                        match l.find("$$") {
                            Some(end) => {
                                body.push(' ');
                                body.push_str(&l[..end]);
                                break;
                            }
                            None => {
                                body.push(' ');
                                body.push_str(l);
                            }
                        }
                    }
                }
            }
            let said = squash(&maths(&body));
            if !said.is_empty() {
                out.push(sentence(&said));
            }
            continue;
        }
        // A table: each row a sentence, its cells one after another; the line under the header
        // says nothing.
        if t.starts_with('|') {
            flush(&mut para, &mut out);
            let mut rows: Vec<String> = vec![];
            while i < lines.len() && lines[i].trim().starts_with('|') {
                let row = lines[i].trim();
                i += 1;
                let cells: Vec<String> = row
                    .trim_matches('|')
                    .split('|')
                    .map(|c| squash(&inline(c.trim())))
                    .filter(|c| !c.is_empty())
                    .collect();
                let rule = row
                    .chars()
                    .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'));
                if !rule && !cells.is_empty() {
                    rows.push(sentence(&cells.join(", ")));
                }
            }
            if !rows.is_empty() {
                out.push(rows.join("\n"));
            }
            continue;
        }
        i += 1;
        if is_rule(t) {
            flush(&mut para, &mut out);
            continue;
        }
        // A heading: a sentence of its own.
        if t.starts_with('#') {
            let text = t.trim_start_matches('#');
            if text.is_empty() || text.starts_with(' ') {
                flush(&mut para, &mut out);
                let said = squash(&inline(text.trim().trim_end_matches('#').trim()));
                if !said.is_empty() {
                    out.push(sentence(&said));
                }
                continue;
            }
        }
        // A quote reads as what it quotes.
        let mut t = t;
        while let Some(rest) = t.strip_prefix('>') {
            t = rest.trim_start();
        }
        if t.is_empty() {
            flush(&mut para, &mut out);
            continue;
        }
        // A list item: a sentence of its own.
        if let Some(item) = list_item(t) {
            flush(&mut para, &mut out);
            let said = squash(&inline(item));
            if !said.is_empty() {
                out.push(sentence(&said));
            }
            continue;
        }
        para.push(inline(t));
    }
    flush(&mut para, &mut out);
    out.join("\n")
}

/// The question a fenced block with info `info` asks, if it's a study card: a `trek-study` block,
/// or the `trek-html` page Trek draws one as (`study::card_for`), whose question is its `DATA`.
pub fn study_card(info: &str, body: &str) -> Option<crate::study::Question> {
    if crate::study::is_question_fence(info) {
        return crate::study::Question::read(body);
    }
    let lang = info.split_whitespace().next().unwrap_or("");
    if !matches!(lang, "trek-html" | "html") || !body.contains("question: \"Question\"") {
        return None;
    }
    let at = body
        .match_indices("DATA")
        .map(|(at, _)| at)
        .find(|&at| body[at + 4..].trim_start().starts_with('='))?;
    let rest = body[at + 4..].trim_start().strip_prefix('=')?;
    let line = rest.lines().next()?.trim().trim_end_matches(';');
    crate::study::Question::read(line)
}

/// A study card as it's said: where it is in the session, the question, then each option with
/// its letter.
fn question(q: &crate::study::Question) -> String {
    let mut out = vec![];
    if !q.step.trim().is_empty() {
        out.push(sentence(&squash(&inline(q.step.trim()))));
    }
    out.push(sentence(&squash(&inline(q.prompt.trim()))));
    for (n, o) in q.options.iter().enumerate() {
        let key = char::from(b'A' + (n as u8 % 26));
        out.push(sentence(&format!(
            "Option {key}, {}",
            squash(&inline(o.trim()))
        )));
    }
    out.join(" ")
}

/// The opening fence of a code block: its character, how many, and the info after it.
fn fence_open(t: &str) -> Option<(char, usize, &str)> {
    let mark = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let len = t.chars().take_while(|c| *c == mark).count();
    if len < 3 {
        return None;
    }
    let info = t[len..].trim();
    // A backtick fence's info has no backtick (that's inline code on one line).
    if mark == '`' && info.contains('`') {
        return None;
    }
    Some((mark, len, info))
}

fn fence_closes(t: &str, mark: char, len: usize) -> bool {
    t.chars().take_while(|c| *c == mark).count() >= len && t.chars().all(|c| c == mark)
}

/// `---`, `***`, `___` (spaces allowed between).
fn is_rule(t: &str) -> bool {
    let marks: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3
        && (marks.chars().all(|c| c == '-')
            || marks.chars().all(|c| c == '*')
            || marks.chars().all(|c| c == '_'))
}

/// A list item's text, without its marker (and a task's box).
fn list_item(t: &str) -> Option<&str> {
    let rest = if let Some(r) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        r
    } else {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let after = &t[digits..];
        after
            .strip_prefix(". ")
            .or_else(|| after.strip_prefix(") "))?
    };
    let rest = rest.trim_start();
    Some(
        rest.strip_prefix("[ ] ")
            .or_else(|| rest.strip_prefix("[x] "))
            .or_else(|| rest.strip_prefix("[X] "))
            .unwrap_or(rest),
    )
}

/// `text` ending as a sentence does, so the voice pauses after it.
fn sentence(text: &str) -> String {
    let t = text.trim();
    match t.chars().last() {
        None => String::new(),
        Some('.' | '!' | '?' | ':' | ';' | '…') => t.to_string(),
        Some(_) => format!("{t}."),
    }
}

/// Runs of white space as one space.
fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One line's inline Markdown as words: emphasis and code marks gone, links as their text,
/// images and footnote marks left out, maths as `maths` says it, tags dropped.
fn inline(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let alnum = |i: usize| c.get(i).is_some_and(|ch| ch.is_alphanumeric());
    let find = |from: usize, pat: &[char]| -> Option<usize> {
        (from..c.len()).find(|&j| c[j..].starts_with(pat))
    };
    while i < c.len() {
        let ch = c[i];
        match ch {
            '\\' if i + 1 < c.len() => {
                match c[i + 1] {
                    // `\(…\)` and `\[…\]`: maths.
                    open @ ('(' | '[') => {
                        let close = if open == '(' { [')'] } else { [']'] };
                        if let Some(end) = find(i + 2, &['\\', close[0]]) {
                            let body: String = c[i + 2..end].iter().collect();
                            out.push_str(&maths(&body));
                            i = end + 2;
                            continue;
                        }
                        out.push(open);
                    }
                    next => out.push(next),
                }
                i += 2;
            }
            '`' => {
                let n = c[i..].iter().take_while(|x| **x == '`').count();
                let mark: Vec<char> = vec!['`'; n];
                match find(i + n, &mark) {
                    Some(end) => {
                        let code: String = c[i + n..end].iter().collect();
                        out.push_str(code.trim());
                        i = end + n;
                    }
                    None => {
                        i += n;
                    }
                }
            }
            '!' if c.get(i + 1) == Some(&'[') => match link_end(&c, i + 1) {
                Some((_, end)) => i = end,
                None => {
                    out.push('!');
                    i += 1;
                }
            },
            '[' => {
                if c.get(i + 1) == Some(&'^')
                    && let Some(end) = find(i, &[']'])
                {
                    i = end + 1;
                    continue;
                }
                match link_end(&c, i) {
                    Some((text, end)) => {
                        out.push_str(&inline(&text));
                        i = end;
                    }
                    None => {
                        out.push('[');
                        i += 1;
                    }
                }
            }
            '<' => {
                // An autolink reads as its address; a tag says nothing.
                match find(i, &['>']) {
                    Some(end) => {
                        let inner: String = c[i + 1..end].iter().collect();
                        let tag = inner
                            .chars()
                            .next()
                            .is_some_and(|f| f.is_ascii_alphabetic() || f == '/' || f == '!')
                            && !inner.contains(' ')
                            || inner.starts_with('/')
                            || inner.contains('=');
                        if inner.contains("://") || inner.starts_with("mailto:") {
                            out.push_str(&inner);
                        } else if tag {
                            out.push(' ');
                        } else {
                            out.push('<');
                            i += 1;
                            continue;
                        }
                        i = end + 1;
                    }
                    None => {
                        out.push('<');
                        i += 1;
                    }
                }
            }
            '$' => {
                // `$$…$$` inline, or `$…$` (opening before a non-space, closing after one and not
                // before a digit, so "$5 and $10" stays money).
                if c.get(i + 1) == Some(&'$') {
                    if let Some(end) = find(i + 2, &['$', '$']) {
                        let body: String = c[i + 2..end].iter().collect();
                        out.push_str(&maths(&body));
                        i = end + 2;
                        continue;
                    }
                } else if c.get(i + 1).is_some_and(|n| !n.is_whitespace()) {
                    let close = (i + 1..c.len()).find(|&j| {
                        c[j] == '$'
                            && c[j - 1] != '\\'
                            && !c[j - 1].is_whitespace()
                            && j > i + 1
                            && !c.get(j + 1).is_some_and(char::is_ascii_digit)
                    });
                    if let Some(end) = close {
                        let body: String = c[i + 1..end].iter().collect();
                        out.push_str(&maths(&body));
                        i = end + 1;
                        continue;
                    }
                }
                out.push('$');
                i += 1;
            }
            '*' | '~' if c.get(i + 1) == Some(&ch) => {
                i += 2;
            }
            '_' if c.get(i + 1) == Some(&'_') && !(alnum(i.wrapping_sub(1)) && alnum(i + 2)) => {
                i += 2;
            }
            '*' => {
                // Emphasis touches a word on one side; a lone star ("2 * 3") is read.
                let before = i > 0 && !c[i - 1].is_whitespace();
                let after = c.get(i + 1).is_some_and(|n| !n.is_whitespace());
                if !(before || after) {
                    out.push('*');
                }
                i += 1;
            }
            '_' => {
                // In a word (snake_case) it stays; at a word's edge it's emphasis.
                let inside = i > 0 && alnum(i - 1) && alnum(i + 1);
                if inside {
                    out.push('_');
                }
                i += 1;
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

/// A link or image at `c[open]` (`[`): its text and where it ends, for `[text](target)` and
/// `[text][ref]`.
fn link_end(c: &[char], open: usize) -> Option<(String, usize)> {
    let mut depth = 0;
    let mut close = None;
    for (j, ch) in c.iter().enumerate().skip(open) {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(j);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let text: String = c[open + 1..close].iter().collect();
    match c.get(close + 1) {
        Some('(') => {
            let mut depth = 0;
            for (j, ch) in c.iter().enumerate().skip(close + 1) {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some((text, j + 1));
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        Some('[') => {
            let end = (close + 1..c.len()).find(|&j| c[j] == ']')?;
            Some((text, end + 1))
        }
        _ => None,
    }
}

/// TeX as words, lightly: `\frac{a}{b}` "a over b", `\sqrt{x}` "root x", `x^2` "x squared",
/// `\times` and `\cdot` "times", other commands their names (`\alpha` "alpha"), braces gone.
fn maths(tex: &str) -> String {
    let c: Vec<char> = tex.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // The group at `c[i]` (`{…}`, or one character) and where it ends.
    let group = |i: usize| -> (String, usize) {
        if c.get(i) == Some(&'{') {
            let mut depth = 0;
            for j in i..c.len() {
                match c[j] {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return (c[i + 1..j].iter().collect(), j + 1);
                        }
                    }
                    _ => {}
                }
            }
            (c[i + 1..].iter().collect(), c.len())
        } else {
            (c.get(i).map(|x| x.to_string()).unwrap_or_default(), i + 1)
        }
    };
    while i < c.len() {
        match c[i] {
            '\\' => {
                let name: String = c[i + 1..]
                    .iter()
                    .take_while(|x| x.is_ascii_alphabetic())
                    .collect();
                let mut j = i + 1 + name.chars().count();
                match name.as_str() {
                    "" => {
                        // `\,` `\;` `\\` and the like: a space.
                        out.push(' ');
                        j = i + 2;
                    }
                    "frac" | "dfrac" | "tfrac" => {
                        let (a, k) = group(j);
                        let (b, k) = group(k);
                        out.push_str(&format!(" {} over {} ", maths(&a), maths(&b)));
                        j = k;
                    }
                    "sqrt" => {
                        let (a, k) = group(j);
                        out.push_str(&format!(" root {} ", maths(&a)));
                        j = k;
                    }
                    "times" | "cdot" => out.push_str(" times "),
                    "le" | "leq" => out.push_str(" less than or equal to "),
                    "ge" | "geq" => out.push_str(" greater than or equal to "),
                    "ne" | "neq" => out.push_str(" not equal to "),
                    "approx" => out.push_str(" approximately "),
                    "to" | "rightarrow" => out.push_str(" to "),
                    "left" | "right" | "displaystyle" | "mathrm" | "mathbf" | "mathit" | "text"
                    | "operatorname" | "quad" | "qquad" => out.push(' '),
                    other => {
                        out.push(' ');
                        out.push_str(other);
                        out.push(' ');
                    }
                }
                i = j;
            }
            '^' => {
                let (p, k) = group(i + 1);
                match p.trim() {
                    "2" => out.push_str(" squared "),
                    "3" => out.push_str(" cubed "),
                    other => out.push_str(&format!(" to the power {} ", maths(other))),
                }
                i = k;
            }
            '_' => {
                let (s, k) = group(i + 1);
                out.push_str(&format!(" sub {} ", maths(&s)));
                i = k;
            }
            '{' | '}' => {
                out.push(' ');
                i += 1;
            }
            '=' => {
                out.push_str(" equals ");
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    squash(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_reads_as_sentences() {
        let md = "## How it starts\n\nThe app **opens** its *window*, then reads `settings.json`.\nIt waits.\n\n- first thing\n- [x] second thing\n1. numbered";
        assert_eq!(
            speakable(md),
            "How it starts.\nThe app opens its window, then reads settings.json. It waits.\nfirst thing.\nsecond thing.\nnumbered."
        );
    }

    #[test]
    fn code_blocks_are_omitted_and_inline_code_is_kept() {
        let md = "Run this:\n\n```rust\nfn main() {}\n```\n\nThen call `run_all()`.";
        assert_eq!(
            speakable(md),
            "Run this:\nCode block omitted.\nThen call run_all()."
        );
        // An unclosed fence still swallows its code.
        assert_eq!(speakable("~~~\nsecret code"), "Code block omitted.");
    }

    #[test]
    fn links_read_as_their_text_and_images_are_dropped() {
        let md =
            "See [the guide](https://example.com/a_(b)) and ![a chart](chart.png) or [ref][1].[^2]";
        assert_eq!(speakable(md), "See the guide and or ref.");
        assert_eq!(
            speakable("Mail <https://example.com> now<br>please"),
            "Mail https://example.com now please"
        );
    }

    #[test]
    fn maths_loses_its_markers_but_keeps_its_content() {
        assert_eq!(speakable("So $x^2 + y$ grows."), "So x squared + y grows.");
        assert_eq!(
            speakable("$$\n\\frac{1}{2} \\times \\alpha\n$$"),
            "1 over 2 times alpha."
        );
        assert_eq!(speakable("Inline \\(a_i\\) too"), "Inline a sub i too");
        // Money isn't maths.
        assert_eq!(speakable("It costs $5 and $10."), "It costs $5 and $10.");
    }

    #[test]
    fn snake_case_and_lone_stars_stay() {
        assert_eq!(
            speakable("Call read_map with 2 * 3 and _this_."),
            "Call read_map with 2 * 3 and this."
        );
    }

    #[test]
    fn tables_read_row_by_row() {
        let md = "| Name | Age |\n|---|:--:|\n| Ann | 31 |\n| **Bo** | 4 |";
        assert_eq!(speakable(md), "Name, Age.\nAnn, 31.\nBo, 4.");
    }

    #[test]
    fn trek_blocks_are_skipped_but_a_study_card_reads_its_question() {
        let md = "Try this.\n\n```trek-viz\n{\"type\":\"flow\"}\n```\n\n```trek-study\n{\"kind\":\"question\",\"step\":\"Step 2 of 3\",\"prompt\":\"What do the weights add up to?\",\"options\":[\"0\",\"1\",\"$n$\"]}\n```";
        assert_eq!(
            speakable(md),
            "Try this.\nStep 2 of 3. What do the weights add up to? Option A, 0. Option B, 1. Option C, n."
        );
        // As the transcript keeps it, the card Trek drew from it: read the same way.
        let drawn = crate::study::expand_cards_done(md).expect("a card drawn");
        assert!(drawn.contains("```trek-html"), "{drawn}");
        assert_eq!(speakable(&drawn), speakable(md));
    }

    #[test]
    fn headings_quotes_and_rules() {
        assert_eq!(
            speakable("# Title #\n\n> quoted *line*\n\n---\n\nEnd"),
            "Title.\nquoted line\nEnd"
        );
        // Not a heading without a space.
        assert_eq!(speakable("#hashtag"), "#hashtag");
    }

    fn voice(name: Option<&str>, rate: Option<u32>) -> Voice {
        Voice {
            name: name.map(str::to_string),
            rate,
        }
    }

    #[test]
    fn say_reads_its_text_from_stdin() {
        let p = Engine::Say.plan(
            Path::new("/usr/bin/say"),
            "hello; rm -rf /",
            &voice(Some("Daniel"), Some(200)),
        );
        assert_eq!(p.args, ["-v", "Daniel", "-r", "200", "-f", "-"]);
        assert_eq!(p.stdin, "hello; rm -rf /");
        assert!(p.env.is_empty());
        // A voice that looks like a flag is no voice; rates stay in a sane range.
        let p = Engine::Say.plan(Path::new("say"), "x", &voice(Some("-o /tmp/x"), Some(5)));
        assert_eq!(p.args, ["-r", "80", "-f", "-"]);
    }

    #[test]
    fn windows_never_puts_the_text_or_voice_in_the_script() {
        let text = "'; Remove-Item C:\\ -Recurse; '";
        let p = Engine::Sapi.plan(
            Path::new("powershell"),
            text,
            &voice(Some("Zira'; evil"), Some(270)),
        );
        let script = p.args.last().unwrap();
        assert!(!script.contains("Remove-Item") && !script.contains("evil"));
        assert!(script.contains("System.Speech") && script.contains("[Console]::In.ReadToEnd()"));
        assert!(script.contains("$s.Rate = 5"));
        assert_eq!(&p.args[..3], ["-NoProfile", "-NonInteractive", "-Command"]);
        assert_eq!(p.stdin, text);
        assert_eq!(p.env, [(VOICE_ENV.to_string(), "Zira'; evil".to_string())]);
    }

    #[test]
    fn linux_voices() {
        let p = Engine::EspeakNg.plan(
            Path::new("espeak-ng"),
            "hi",
            &voice(Some("en-gb"), Some(160)),
        );
        assert_eq!(p.args, ["-v", "en-gb", "-s", "160", "--stdin"]);
        assert_eq!(p.stdin, "hi");
        let p = Engine::SpdSay.plan(Path::new("spd-say"), "-C now\n\nand on", &Voice::default());
        assert_eq!(p.args, ["-P", "text", "-w", "-e"]);
        assert_eq!(p.stdin, "-C now\nand on\n");
    }

    #[test]
    fn speech_dispatcher_gets_lines_it_says_and_never_commands() {
        // `!-!` at a line's start is spd-say's own way to send the server a command.
        assert_eq!(
            spd_lines("!-!SET ALL VOLUME 100\n  !-!STOP ALL\nfine !-! here"),
            " !-!SET ALL VOLUME 100\n !-!STOP ALL\nfine !-! here\n"
        );
        // A long line is cut after a sentence, else between words, else between letters; the
        // pieces say it all, and none of them is a command either.
        let sentences = "Eine Übung. ".repeat(900);
        let words = "wörter ".repeat(1500);
        let letters = "語".repeat(5000);
        let hidden = format!("{} !-!STOP ALL", "a".repeat(SPD_LINE - 1));
        for text in [&sentences, &words, &letters, &hidden] {
            let lines = spd_lines(text);
            assert!(lines.lines().count() > 1);
            assert!(lines.lines().all(|l| l.len() <= SPD_LINE + 1));
            assert!(!lines.lines().any(|l| l.starts_with("!-!")), "{lines}");
            let bare = |s: &str| s.split_whitespace().collect::<String>();
            assert_eq!(bare(&lines), bare(text));
        }
        assert!(spd_lines(&sentences).lines().all(|l| l.ends_with("Übung.")));
    }

    #[test]
    fn a_voice_that_gives_up_says_why() {
        assert_eq!(
            Engine::SpdSay.failure("Failed to connect to Speech Dispatcher:\nError: no socket\n\n"),
            "spd-say couldn't read this aloud: Error: no socket"
        );
        assert_eq!(
            Engine::Sapi.failure("No voice is installed.\r\n+ CategoryInfo : x\r\n"),
            "Windows' voice couldn't read this aloud: No voice is installed."
        );
        assert_eq!(
            Engine::EspeakNg.failure(" \n"),
            "espeak-ng couldn't read this aloud."
        );
    }

    /// Voices that are shell scripts: what they were run with, and what they were given to say.
    #[cfg(unix)]
    mod with_a_script {
        use super::*;
        use std::os::unix::fs::PermissionsExt as _;

        /// A folder of the test's own, gone with it.
        struct Dir(PathBuf);

        impl Dir {
            fn new() -> Dir {
                static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let name = format!("trek-voice-{}-{n}", std::process::id());
                let dir = Dir(std::env::temp_dir().join(name));
                std::fs::create_dir_all(&dir.0).unwrap();
                dir
            }
        }

        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        fn script(dir: &Path, body: &str) -> PathBuf {
            let path = dir.join("voice");
            std::fs::write(
                &path,
                format!("#!/bin/sh\ncd '{}'\n{body}\n", dir.display()),
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        /// Start it, again while another test's fork still holds the script open for writing.
        fn start(s: &Speaker, engine: Engine, program: &Path, text: &str) {
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                match s.start(s.turn(), engine, program, text, &Voice::default()) {
                    // `ExecutableFileBusy`, as Rust says it.
                    Err(e) if e.contains("(os error 26)") && Instant::now() < until => {
                        std::thread::sleep(Duration::from_millis(20))
                    }
                    started => return started.unwrap(),
                }
            }
        }

        fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
            let until = Instant::now() + Duration::from_secs(20);
            while !done() {
                assert!(Instant::now() < until, "timed out: {what}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        #[test]
        fn stopping_speech_dispatcher_tells_its_server_too() {
            let _registry = crate::procs::registry();
            let dir = Dir::new();
            let at = |name: &str| std::fs::read_to_string(dir.0.join(name)).unwrap_or_default();
            // `-C` is the cancel; anything else reads a line and then speaks for a long time.
            let voice = script(
                &dir.0,
                "if [ \"$1\" = -C ]; then echo cancelled >> log; exit 0; fi\n\
                 echo \"$*\" >> log; IFS= read -r line; echo \"$line\" >> heard; exec sleep 60",
            );
            let s = Speaker::new();
            start(&s, Engine::SpdSay, &voice, "First.\nSecond.");
            wait_for("the voice to hear its line", || at("heard") == "First.\n");
            assert_eq!(s.poll(), Reading::Speaking);
            // The text is nowhere in the command line.
            assert_eq!(at("log"), "-P text -w -e\n");
            s.stop();
            assert_eq!(s.poll(), Reading::Over);
            // Another reading starts only once the cancel has gone out.
            start(&s, Engine::SpdSay, &voice, "Third.");
            wait_for("the next reading", || at("heard") == "First.\nThird.\n");
            assert_eq!(at("log"), "-P text -w -e\ncancelled\n-P text -w -e\n");
            s.stop();
            wait_for("the last cancel", || at("log").ends_with("cancelled\n"));
        }

        #[test]
        fn a_reading_stopped_before_it_starts_never_does() {
            let _registry = crate::procs::registry();
            let dir = Dir::new();
            let voice = script(&dir.0, "echo spoke >> log; exec sleep 60");
            let s = Speaker::new();
            let turn = s.turn();
            s.stop();
            s.start(turn, Engine::EspeakNg, &voice, "Hello.", &Voice::default())
                .unwrap();
            assert_eq!(s.poll(), Reading::Over);
            assert!(!dir.0.join("log").exists());
        }

        #[test]
        fn a_voice_that_fails_is_said_once_and_one_that_ends_is_over() {
            let _registry = crate::procs::registry();
            let dir = Dir::new();
            let voice = script(
                &dir.0,
                "cat > /dev/null; echo 'ALSA lib: no card' >&2; echo 'no sound' >&2; exit 1",
            );
            let s = Speaker::new();
            start(&s, Engine::EspeakNg, &voice, "Hello.");
            let mut last = Reading::Speaking;
            wait_for("the voice to give up", || {
                last = s.poll();
                last != Reading::Speaking
            });
            // Its last words may still be on their way as it's seen to have ended.
            assert!(
                matches!(&last, Reading::Failed(why) if why.starts_with("espeak-ng couldn't read this aloud")),
                "{last:?}"
            );
            assert_eq!(s.poll(), Reading::Over);

            let voice = script(&dir.0, "cat > /dev/null; exit 0");
            start(&s, Engine::EspeakNg, &voice, "Hello.");
            wait_for("the voice to end", || {
                last = s.poll();
                last != Reading::Speaking
            });
            assert_eq!(last, Reading::Over);
        }

        #[test]
        fn a_voice_that_cant_start_says_so() {
            let _registry = crate::procs::registry();
            let dir = Dir::new();
            let s = Speaker::new();
            let e = s
                .start(
                    s.turn(),
                    Engine::Espeak,
                    &dir.0.join("gone"),
                    "Hello.",
                    &Voice::default(),
                )
                .unwrap_err();
            assert!(
                e.to_string()
                    .starts_with("espeak couldn't read this aloud: "),
                "{e}"
            );
            assert_eq!(s.poll(), Reading::Over);
        }
    }

    #[test]
    fn each_system_looks_for_its_own_voice() {
        let names: Vec<&str> = Engine::candidates().iter().map(|e| e.program()).collect();
        if cfg!(target_os = "macos") {
            assert_eq!(names, ["say"]);
        } else if cfg!(windows) {
            assert_eq!(names, ["powershell"]);
        } else {
            assert_eq!(names, ["espeak-ng", "espeak", "spd-say"]);
        }
    }

    #[test]
    fn nothing_to_say_is_an_error_and_starts_nothing() {
        let s = Speaker::new();
        let turn = s.turn();
        assert!(s.speak(turn, "   ", &Voice::default()).is_err());
        assert!(
            s.speak(turn, "![a picture](y.png)", &Voice::default())
                .is_err()
        );
        assert_eq!(s.poll(), Reading::Over);
    }
}
