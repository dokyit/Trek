//! Whatever an agent, a tool, a program in the terminal or a picture sends, Trek shows something
//! and goes on. Texts are made at random (`trek_test_fixtures::odd`), from the same seed each
//! time here; a long run (.github/workflows/odd-texts.yml) takes new ones:
//!
//!   TREK_ODD_SEED=7 TREK_ODD_SECONDS=1200 cargo test -p trek-app --test odd_texts
//!
//! A failure prints its text. A long run, whose log anyone can read, says only which test and
//! seed: with that seed in TREK_ODD_SEED and no seconds, the first text is the one. A used-up
//! stack ends the program before it says anything, so a long run also keeps the seed each test is
//! at in the folder TREK_ODD_AT names.

mod common;

use common::{Trek, open, run};
use gpui_kit::{SvgRenderer, TestAppContext};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use trek_agents::AgentEvent;
use trek_test_fixtures::odd::{self, Odd};

const DOCS: &[&str] = &[odd::ANSWER];

/// The seeds of one test, each with a place to put the text it is about to try.
struct Seeds {
    next: u64,
    left: u64,
    until: Option<Instant>,
}

impl Seeds {
    /// `few` seeds in an ordinary run; as many as fit in a long one.
    fn new(few: u64) -> Seeds {
        let set = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
        let seconds = set("TREK_ODD_SECONDS");
        Seeds {
            next: set("TREK_ODD_SEED").unwrap_or(1),
            left: if seconds.is_some() { u64::MAX } else { few },
            until: seconds.map(|s| Instant::now() + Duration::from_secs(s)),
        }
    }
}

impl Iterator for Seeds {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        if self.left == 0 || self.until.is_some_and(|t| Instant::now() >= t) {
            return None;
        }
        self.left -= 1;
        self.next += 1;
        Some(self.next - 1)
    }
}

/// What is being tried, to be printed if it fails.
#[derive(Clone)]
struct Said {
    test: &'static str,
    long: bool,
    seed: Arc<Mutex<u64>>,
    text: Arc<Mutex<String>>,
}

impl Said {
    fn new(test: &'static str) -> Said {
        let long = std::env::var_os("TREK_ODD_SECONDS").is_some();
        if long {
            // The panic's own message holds a piece of the text.
            std::panic::set_hook(Box::new(|_| {}));
        }
        Said {
            test,
            long,
            seed: Arc::default(),
            text: Arc::default(),
        }
    }

    fn start(&self, seed: u64) {
        *self.seed.lock().unwrap() = seed;
        self.text.lock().unwrap().clear();
        if let Some(folder) = std::env::var_os("TREK_ODD_AT") {
            let file = std::path::Path::new(&folder).join(self.test);
            std::fs::write(file, seed.to_string()).expect("the folder TREK_ODD_AT names");
        }
    }

    fn add(&self, what: &str, text: &str) {
        *self.text.lock().unwrap() += &format!("{what}: {text:?}\n");
    }

    /// `test`, saying what it was at when it failed.
    fn watch<R>(&self, test: impl FnOnce() -> R) -> R {
        catch_unwind(AssertUnwindSafe(test)).unwrap_or_else(|_| {
            let seed = self.seed.lock().unwrap();
            let failed = format!("{} failed at TREK_ODD_SEED={seed}", self.test);
            if self.long {
                println!("{failed}");
                panic!();
            }
            panic!("{failed}\n{}", self.text.lock().unwrap());
        })
    }
}

const TOOLS: &[&str] = &[
    "Bash",
    "Run command",
    "Read",
    "Edit",
    "Write",
    "MultiEdit",
    "Grep",
    "Glob",
    "Task",
    "Agent",
    "WebFetch",
    "WebSearch",
    "TodoWrite",
    "update_plan",
    "apply_patch",
    "exec_command",
    "ExitPlanMode",
    "AskUserQuestion",
    "Skill",
    "BashOutput",
    "browser_open",
    "computer screenshot",
    "mcp__github__issue_read",
    "mcp__trek-orchestrate__delegate_task",
    "",
    "é",
];

const COMMANDS: &[&str] = &[
    "gh pr create --title \"A\" --base main",
    "gh pr create --fill && gh pr merge --auto",
    "gh pr merge 43 --squash",
    "gh pr checks 43 --watch",
    "gh pr view 43",
    "gh run watch 123456",
    "gh run watch \"$id\"",
    "gh run rerun 123456 --failed",
    "gh workflow run live.yml",
    "gh workflow run release.yml -f version=0.4.9 -f channel=beta",
    "gh release create v1.2.3",
    "gh api repos/o/r/actions/runs/123456/rerun -X POST",
    "git push -u origin feat/x",
    "git commit -m 'x'",
    "git merge main",
    "sed -i 's/a/b/' x",
    "cat <<'E'\nx\nE",
];

const PRINTED: &[&str] = &[
    "https://github.com/o/r/pull/43",
    "/pull/",
    "https://github.com/o/r/actions/runs/123456",
    "/actions/runs/",
    " · 123456",
    "https://github.com/o/r/releases/tag/v1.2.3",
    "\u{3000}",
    "\u{a0}",
    "\u{2003}",
    "\u{85}",
    "\"",
    "✓ ",
    "X ",
    "v0.4.9-beta.1",
    "error: ",
    "warning: ",
    "\u{1b}[31m",
    "\u{1b}[0m",
    "\u{1b}[38;5;999m",
    "\u{1b}[",
    "\r",
    "\n+",
    "\n-",
    "@@ -1,2 +3 @@",
    "diff --git a/x b/x\n",
    "--- a/x\n+++ b/x\n",
    " src/a.rs | 2 +-\n",
    "src/a.rs:12:3: ",
];

fn detail(o: &mut Odd) -> String {
    let text = o.text(DOCS, &[]);
    let json = match o.below(8) {
        0 => serde_json::json!({ "command": text, "description": o.marks(&[]) }),
        1 => {
            let new = o.text(DOCS, &[]);
            serde_json::json!({ "file_path": o.marks(&[]), "old_string": text, "new_string": new })
        }
        2 => {
            let doing = o.marks(&[]);
            let todo = serde_json::json!({ "content": text, "status": "in_progress", "activeForm": doing });
            serde_json::json!({ "todos": [todo] })
        }
        3 => serde_json::json!({ "query": text, "url": o.marks(&[]), "path": o.marks(&[]) }),
        4 => return o.bent(&serde_json::json!({ "command": text }).to_string(), &[]),
        5 => return o.marks(COMMANDS),
        6 => return format!("{} {}", o.one(COMMANDS), o.marks(PRINTED)),
        _ => return o.one(COMMANDS).to_string(),
    };
    json.to_string()
}

/// One thread: a few answers, thoughts, notices and tools, the answers streaming in.
fn a_thread(trek: &Trek, cx: &mut TestAppContext, o: &mut Odd, said: &Said) {
    let id = trek.quiet_thread(cx);
    let send = |cx: &mut TestAppContext, event| {
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![event], cx));
        trek.render(cx);
    };
    for k in 0..1 + o.below(4) {
        let text = o.text(DOCS, &[]);
        match o.below(7) {
            0..=2 => {
                said.add("answer", &text);
                let step = 1 + o.below(1 + text.len() / 3).max(text.len() / 40);
                let mut at = 0;
                while at < text.len() {
                    let to = text.ceil_char_boundary(at + step);
                    send(cx, AgentEvent::TextDelta(text[at..to].into()));
                    at = to;
                }
                if o.below(2) == 0 {
                    send(cx, AgentEvent::TextDone(text));
                }
            }
            3 => {
                said.add("thought", &text);
                send(cx, AgentEvent::ReasoningDelta(text));
            }
            4 => {
                said.add("notice", &text);
                send(cx, AgentEvent::Notice(text));
            }
            _ => {
                let title = match o.below(4) {
                    0 => o.marks(&[]),
                    _ => o.one(TOOLS).to_string(),
                };
                let (detail, output) = (detail(o), o.text(DOCS, PRINTED));
                said.add(&format!("tool {title:?}"), &detail);
                said.add("printed", &output);
                let (id, ok) = (format!("t{k}"), o.below(3) > 0);
                send(
                    cx,
                    AgentEvent::ToolStarted {
                        id: id.clone(),
                        title,
                        detail,
                    },
                );
                if o.below(5) > 0 {
                    send(cx, AgentEvent::ToolFinished { id, output, ok });
                }
            }
        }
    }
    let error = (o.below(4) == 0).then(|| o.text(DOCS, &[]));
    said.add("ended", error.as_deref().unwrap_or("well"));
    send(cx, AgentEvent::TurnComplete { error });
    trek.render(cx);
}

#[test]
fn threads_with_anything_in_them_draw() {
    let mut seeds = Seeds::new(40).peekable();
    let mut n = 0;
    while seeds.peek().is_some() {
        // A new window now and then: a long run's threads would pile up in one.
        let some: Vec<u64> = seeds.by_ref().take(20).collect();
        n += some.len();
        let window = std::thread::Builder::new()
            // What a window's thread has.
            .stack_size(8 << 20)
            .spawn(move || {
                let said = Said::new("threads");
                let at = said.clone();
                said.watch(|| {
                    run(async move |cx| {
                        let trek = open(cx);
                        // Never the real `gh`.
                        let gone = std::path::PathBuf::from("/no/such/gh");
                        trek.update(cx, |ws, _| ws.pr_checks.set_gh_path(Some(gone)));
                        for seed in some {
                            at.start(seed);
                            a_thread(&trek, cx, &mut Odd::new(seed), &at);
                        }
                    })
                })
            })
            .unwrap();
        if let Err(e) = window.join() {
            std::panic::resume_unwind(e);
        }
    }
    println!("{n} threads drawn");
}

/// The parser itself, as `md` asks it: gpui-base shows a text it panics on as plain words, so the
/// threads above would not say. Each text as it streams in, a character at a time.
#[test]
fn any_answer_is_parsed() {
    let mut options = markdown::ParseOptions::gfm();
    options.constructs.math_text = true;
    options.constructs.math_flow = true;
    let said = Said::new("answers");
    let mut n = 0;
    for seed in Seeds::new(1000) {
        said.start(seed);
        let mut o = Odd::new(seed);
        let (text, step) = match o.below(8) {
            0 => {
                let text = o.text(DOCS, &[]);
                let step = 1 + text.len() / 8;
                (text, step)
            }
            _ => (o.lines(), 1),
        };
        said.add("answer", &text);
        said.watch(|| {
            let mut to = 0;
            while to < text.len() {
                to = text.ceil_char_boundary(to + step);
                markdown::to_mdast(&text[..to], &options).unwrap();
            }
        });
        n += 1;
    }
    println!("{n} answers parsed");
}

const ESCAPES: &[&str] = &[
    "\u{1b}[",
    "\u{1b}[A",
    "\u{1b}[2K",
    "\u{1b}[K",
    "\u{1b}[J",
    "\u{1b}[2J",
    "\u{1b}[H",
    "\r",
    "\u{1b}[99;99H",
    "\u{1b}[5;3H",
    "\u{1b}[3;9r",
    "\u{1b}[r",
    "\u{1b}[?1049h",
    "\u{1b}[?1049l",
    "\u{1b}[4@",
    "\u{1b}[65535@",
    "\u{1b}[3P",
    "\u{1b}[65535P",
    "\u{1b}[2L",
    "\u{1b}[65535L",
    "\u{1b}[2M",
    "\u{1b}[9X",
    "\u{1b}[3S",
    "\u{1b}[65535T",
    "\u{1b}M",
    "\u{1b}7",
    "\u{1b}8",
    "\u{1b}[38;2;1;2m",
    "\u{1b}[7m",
    "\u{1b}]0;t\u{7}",
    "\u{1b}]8;;http://a\u{7}",
    "\u{1b}[6n",
    "日本",
    "日",
    "👩‍👩‍👧",
    "e\u{301}",
    "\u{8}",
    "\t",
    "\r\n",
    "\n",
    "xxxxxxxxxxxxxxxxxxxx",
    "$ ",
    "\u{1b}c",
];

/// The emulator at the sizes Trek gives it, made larger and smaller between one piece of output
/// and the next, and read as the window reads it.
#[test]
fn a_terminal_takes_any_output_at_any_size() {
    let said = Said::new("terminal");
    let mut n = 0u64;
    said.watch(|| {
        for seed in Seeds::new(4000) {
            said.start(seed);
            let mut o = Odd::new(seed);
            let size = |o: &mut Odd| {
                (
                    [2, 3, 24, 60][o.below(4)],
                    [10, 11, 13, 80, 201][o.below(5)],
                )
            };
            let (rows, cols) = size(&mut o);
            said.add("terminal", &format!("{rows} by {cols}"));
            let mut terminal = vt100::Parser::new(rows, cols, [0, 5, 1000][o.below(3)]);
            for _ in 0..1 + o.below(8) {
                let start = Instant::now();
                match o.below(6) {
                    0 => {
                        let (rows, cols) = size(&mut o);
                        said.add("sized", &format!("{rows} by {cols}"));
                        terminal.screen_mut().set_size(rows, cols);
                    }
                    1 => {
                        let back = [0, 1, 3, usize::MAX][o.below(4)];
                        said.add("scrolled back", &back.to_string());
                        terminal.screen_mut().set_scrollback(back);
                    }
                    _ => {
                        let mut bytes = o.marks(ESCAPES).into_bytes();
                        if o.below(4) == 0 {
                            let at = o.below(bytes.len());
                            bytes[at] = o.below(256) as u8;
                        }
                        said.add("printed", &bytes.escape_ascii().to_string());
                        terminal.process(&bytes);
                    }
                }
                let screen = terminal.screen();
                let (rows, cols) = screen.size();
                let _ = screen.contents_formatted();
                let _ = screen.contents_between(0, 0, rows - 1, cols);
                screen.rows(0, cols).for_each(drop);
                let _ = screen.cell(rows - 1, cols - 1);
                assert!(
                    start.elapsed().as_secs() < 2,
                    "the screen was held {:?}",
                    start.elapsed()
                );
                n += 1;
            }
        }
    });
    println!("{n} pieces of terminal output");
}

const PICTURES: &[&str] = &[
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="M0 0L4 4a2 2 0 1 0 3 3z" stroke="red" stroke-width="2" stroke-dasharray="1 2"/><text x="1">é</text></svg>"##,
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><defs><linearGradient id="a"><stop offset="0" stop-color="#fff"/><stop offset="1"/></linearGradient><filter id="f"><feGaussianBlur stdDeviation="2"/></filter><clipPath id="c"><circle r="3"/></clipPath></defs><g transform="scale(2) rotate(9)" filter="url(#f)" clip-path="url(#c)"><rect width="9" height="9" fill="url(#a)"/><use href="#c"/></g></svg>"##,
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 20"><rect rx="3" width="100" height="20" fill="#555"/><g font-family="Verdana" font-size="11"><text x="32" y="15" textLength="50">build <tspan dx="2">passing</tspan></text></g><marker id="m"><path d="M0 0h9v9q1 1 2 2t3 3c1 2 3 4 5 6s7 8 9 9"/></marker><polyline points="0,0 5,5" marker-end="url(#m)"/><symbol id="s" viewBox="0 0 1 1"><ellipse rx="1" ry="2"/></symbol><use href="#s"/></svg>"##,
];

const PARTS: &[&str] = &[
    "<g>",
    "</g>",
    "<use href=\"#a\"/>",
    "<symbol id=\"a\">",
    "<mask id=\"m\">",
    "url(#f)",
    "&",
    " transform=\"matrix(0 0 0 0 0 0)\"",
    " width=\"0\"",
    " width=\"99999999\"",
    "<feTurbulence/>",
    "<image href=\"data:image/png;base64,AAAA\"/>",
    "<style>*{fill:red}</style>",
    "M",
    "a",
    "z",
    "<pattern id=\"p\" width=\"1e-9\" height=\"1\"/>",
    "NaN",
    "100%",
    "\"",
    "1e38",
    "-1",
    "0",
];

const NUMBERS: &[&str] = &[
    "0", "-1", "1e9", "1e15", "1e20", "1e38", "1e-20", "99999999", "3e5", "NaN", "50%", "7em",
];

/// Runs `test` on the stack a background thread has on a Mac, the smallest there is, where running
/// out of it ends the whole program (this one too).
fn on_a_background_stack(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new()
        .stack_size(512 << 10)
        .spawn(test);
    if let Err(e) = thread.unwrap().join() {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn a_picture_of_any_text_is_drawn_or_refused() {
    on_a_background_stack(|| {
        let said = Said::new("pictures");
        let svgs = SvgRenderer::new(Arc::new(()));
        let (mut n, mut drawn) = (0, 0);
        said.watch(|| {
            for seed in Seeds::new(400) {
                said.start(seed);
                let mut o = Odd::new(seed);
                let mut text = o.text(PICTURES, PARTS);
                // Most stay whole pictures with a number or two changed: it's what is drawn.
                if o.below(3) > 0 {
                    text = o.one(PICTURES).to_string();
                    for _ in 0..1 + o.below(4) {
                        let digits: Vec<usize> = text
                            .match_indices(|c: char| c.is_ascii_digit())
                            .map(|d| d.0)
                            .collect();
                        let at = digits[o.below(digits.len())];
                        text.replace_range(at..at + 1, o.one(NUMBERS));
                    }
                }
                said.add("picture", &text);
                n += 1;
                drawn += svgs.render_single_frame(text.as_bytes(), 1.).is_ok() as u32;
            }
        });
        println!("{n} pictures, {drawn} drawn");
        assert!(drawn > n / 5, "{drawn} of {n} drawn");
    });
}

fn svg(inside: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24">{inside}</svg>"#)
}

#[test]
fn a_deep_picture_is_drawn_on_a_stack_of_its_own() {
    on_a_background_stack(|| {
        let svgs = SvgRenderer::new(Arc::new(()));
        let dot = r#"<rect width="9" height="9"/>"#;
        for (open, close) in [("<g>", "</g>"), ("<svg>", "</svg>"), ("<a>", "</a>")] {
            for levels in [40, 400, 3000] {
                let text = svg(&format!(
                    "{}{dot}{}",
                    open.repeat(levels),
                    close.repeat(levels)
                ));
                // Up to the 1,024 levels the XML reader takes, and an error past them.
                let drawn = svgs.render_single_frame(text.as_bytes(), 1.).is_ok();
                assert!(drawn || levels > 400, "{levels} of {open}");
            }
        }
        // Each links to the next, so the drawing is as deep as they are many.
        let chain: String = (0..900)
            .map(|i| format!(r##"<g id="g{i}"><use href="#g{}"/></g>"##, i + 1))
            .collect();
        let _ = svgs.render_single_frame(svg(&format!("{chain}{dot}")).as_bytes(), 1.);
    });
}

/// Each panicked, or took minutes.
#[test]
fn a_picture_with_impossible_numbers_is_refused_or_drawn() {
    on_a_background_stack(|| {
        let svgs = SvgRenderer::new(Arc::new(()));
        for inside in [
            r#"<path d="M0 0a1e38 1e38 0 1 0 3 3z"/>"#,
            r#"<path d="M0 0L1e38 1e38" stroke="red" stroke-width="1e30"/>"#,
            r##"<filter id="f"><feGaussianBlur stdDeviation="2"/></filter><g transform="scale(1e15)" filter="url(#f)"><rect width="9" height="9"/></g>"##,
            r#"<rect width="9e999" height="9"/>"#,
        ] {
            let start = Instant::now();
            let _ = svgs.render_single_frame(svg(inside).as_bytes(), 1.);
            assert!(
                start.elapsed().as_secs() < 5,
                "{inside} took {:?}",
                start.elapsed()
            );
        }
    });
}

/// A picture from the web names a file on this computer: it isn't opened.
#[test]
fn a_picture_doesnt_open_the_files_it_names() {
    let file = common::new_project("picture").join("red.svg");
    let red = svg(r#"<rect width="24" height="24" fill="red"/>"#);
    std::fs::write(&file, &red).unwrap();
    let svgs = SvgRenderer::new(Arc::new(()));
    let paints = |text: &str| {
        let image = svgs.render_single_frame(text.as_bytes(), 1.).unwrap();
        image.as_bytes(0).unwrap().iter().any(|b| *b != 0)
    };
    assert!(paints(&red));
    let name = file.display();
    assert!(!paints(&svg(&format!(
        r#"<image width="24" height="24" href="{name}"/>"#
    ))));
    // One that carries its picture with it still shows it.
    let inner = red.replace('#', "%23").replace('"', "'");
    let own = format!(r#"<image width="24" height="24" href="data:image/svg+xml;utf8,{inner}"/>"#);
    assert!(paints(&svg(&own)));
}
