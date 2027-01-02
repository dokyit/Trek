//! `fixture <verb> …` — the small utilities tests used to get from shell tools:
//!   sleep <secs>           wait, then exit 0
//!   leave <secs>           exit 0 at once, and leave a `sleep` behind that holds stdout and stderr
//!   cat [--delay <secs>] [--stderr <text>]
//!                          wait, then stdin to stdout, then `text` on stderr
//!   ready-then-eof         "ready" on stdout, then read stdin to its end and exit 0
//!   echo <text…>           args joined by spaces on stdout, with a newline
//!   print <text…>          the same without the newline
//!   say-exit <code> <text…> `print`, then exit with `code` (a CLI that answers and fails)
//!   stderr <text…>         the same on stderr
//!   exit [<code>]          exit with `code` (0 when absent or not a number); later args ignored
//!   upper                  stdin, upper-cased, on stdout (a formatter for tests)
//!   fail <code> <line>…    each line on stderr, then exit with `code` (a formatter that rejects its input)
//!   record <dir> <code> <reply> <args…>
//!                          the args one per line into `dir/args` and stdin into `dir/stdin`, then
//!                          `reply` on stdout (on stderr when `code` isn't 0), and exit with `code`:
//!                          a CLI that notes what it was asked (a stand-in `gh gist`)
//!   -version, --version    a version line on stdout (a stand-in ffmpeg or yt-dlp that starts)
//!   fake-acp               run the stand-in ACP agent
//!   fake-mcp [<mode>]      run the stand-in MCP server
//!   asking [<port>]        run the stand-in remote MCP server that asks first (see `asking`)
//!   serve <dir> [<port>]   the files in `dir` over HTTP on 127.0.0.1 (see `serve`)
//!   minisign-keygen <dir>  a test update-signing key (see `minisign`); prints the key line
//!   minisign-sign <seed file> <file> <trusted comment>
//!                          sign `file` into `<file>.minisig` with that key
//!
//! Copied as `gh` (`gh.exe` on Windows), it's a stand-in GitHub CLI instead, on both platforms
//! (a shell script would be the Mac's alone): see `fake_gh`.

use std::io::{Read, Write};

pub fn run() -> i32 {
    if let Some(dir) = copied_as("gh") {
        return fake_gh(&dir, &std::env::args().skip(1).collect::<Vec<_>>());
    }
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("sleep") => {
            let secs: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
            std::thread::sleep(std::time::Duration::from_secs_f64(secs));
            0
        }
        Some("leave") => {
            let secs = args.next().unwrap_or_default();
            let me = std::env::current_exe().unwrap();
            #[allow(clippy::zombie_processes)] // To outlive this is what it's for.
            let _left = std::process::Command::new(me)
                .args(["sleep", &secs])
                .spawn()
                .unwrap();
            0
        }
        Some("cat") => {
            let rest: Vec<String> = args.collect();
            let flag = |name: &str| {
                rest.iter()
                    .position(|a| a == name)
                    .and_then(|i| rest.get(i + 1))
            };
            if let Some(secs) = flag("--delay") {
                std::thread::sleep(std::time::Duration::from_secs_f64(
                    secs.parse().unwrap_or(0.0),
                ));
            }
            let mut buf = Vec::new();
            std::io::stdin().lock().read_to_end(&mut buf).unwrap();
            let mut out = std::io::stdout().lock();
            out.write_all(&buf).unwrap();
            out.flush().unwrap();
            if let Some(text) = flag("--stderr") {
                eprintln!("{text}");
            }
            0
        }
        Some("ready-then-eof") => {
            // A stdin-reading agent in miniature: says it started, then reads until the end of
            // stdin and exits.
            println!("ready");
            std::io::stdout().flush().unwrap();
            std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink()).unwrap();
            0
        }
        Some("echo") => {
            println!("{}", args.collect::<Vec<_>>().join(" "));
            0
        }
        Some("print") => {
            print!("{}", args.collect::<Vec<_>>().join(" "));
            std::io::stdout().flush().unwrap();
            0
        }
        Some("say-exit") => {
            let code = args.next().and_then(|c| c.parse().ok()).unwrap_or(1);
            print!("{}", args.collect::<Vec<_>>().join(" "));
            std::io::stdout().flush().unwrap();
            code
        }
        Some("stderr") => {
            eprintln!("{}", args.collect::<Vec<_>>().join(" "));
            0
        }
        Some("upper") => {
            // A formatter in miniature: stdin, upper-cased, on stdout.
            let mut text = String::new();
            std::io::stdin().lock().read_to_string(&mut text).unwrap();
            let mut out = std::io::stdout().lock();
            out.write_all(text.to_uppercase().as_bytes()).unwrap();
            out.flush().unwrap();
            0
        }
        Some("fail") => {
            // A formatter that rejects its input: the lines after the code on stderr, then that code.
            let code = args.next().and_then(|c| c.parse().ok()).unwrap_or(1);
            for line in args {
                eprintln!("{line}");
            }
            code
        }
        Some("-version" | "--version") => {
            println!("fixture version 1");
            0
        }
        Some("exit") => args.next().and_then(|c| c.parse().ok()).unwrap_or(0),
        Some("record") => {
            let dir = std::path::PathBuf::from(args.next().unwrap_or_default());
            let code: i32 = args.next().and_then(|c| c.parse().ok()).unwrap_or(0);
            let reply = args.next().unwrap_or_default();
            let lines: String = args
                .map(|a| {
                    a + "
"
                })
                .collect();
            std::fs::write(dir.join("args"), lines).unwrap();
            let mut stdin = Vec::new();
            std::io::stdin().lock().read_to_end(&mut stdin).unwrap();
            std::fs::write(dir.join("stdin"), stdin).unwrap();
            if code == 0 {
                print!("{reply}");
                std::io::stdout().flush().unwrap();
            } else {
                eprint!("{reply}");
            }
            code
        }
        Some("fake-acp") => {
            crate::fake_acp::run();
            0
        }
        Some("fake-mcp") => {
            crate::fake_mcp::run(args.next());
            0
        }
        Some("asking") => crate::asking::run(args.next().and_then(|p| p.parse().ok()).unwrap_or(0)),
        Some("serve") => match args.next() {
            Some(dir) => crate::serve::run(
                dir.into(),
                args.next().and_then(|p| p.parse().ok()).unwrap_or(0),
            ),
            None => {
                eprintln!("fixture serve <dir> [<port>]");
                2
            }
        },
        Some("minisign-keygen") => match args
            .next()
            .map(|d| crate::minisign::keygen(std::path::Path::new(&d)))
        {
            Some(Ok(line)) => {
                println!("{line}");
                0
            }
            Some(Err(e)) => {
                eprintln!("fixture minisign-keygen: {e}");
                1
            }
            None => {
                eprintln!("fixture minisign-keygen <dir>");
                2
            }
        },
        Some("minisign-sign") => {
            let rest: Vec<String> = args.collect();
            let [seed, file, comment] = rest.as_slice() else {
                eprintln!("fixture minisign-sign <seed file> <file> <trusted comment>");
                return 2;
            };
            match crate::minisign::sign(seed.as_ref(), file.as_ref(), comment) {
                Ok(_) => 0,
                Err(e) => {
                    eprintln!("fixture minisign-sign: {e}");
                    1
                }
            }
        }
        other => {
            eprintln!(
                "fixture: expected sleep, cat, ready-then-eof, echo, print, stderr, exit, upper, fail, fake-acp, fake-mcp, serve, minisign-keygen or minisign-sign, not {other:?}"
            );
            2
        }
    }
}

/// The folder this program is in, when it was started under the name `name` (a copy of it:
/// `gh`, `gh.exe`).
fn copied_as(name: &str) -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    (exe.file_stem()? == name).then(|| exe.parent().map(std::path::Path::to_path_buf))?
}

/// A made-up `gh` answering from files in `dir`, its own folder: `pr view` prints `view.json`,
/// `run view` `log.txt` (`run.json` asked with `--json`, when there is one), `run list`
/// `runs.json`, `api rate_limit` `rate.json`, a job's notes
/// (`api .../annotations`) `notes.txt`, and every call is noted in `calls`
/// (its arguments joined by spaces). `pr merge` puts `merged.json`, when there is one, in the place
/// of `view.json`; with `refuse` there, it's refused for what that says. With `offline` there, it
/// fails as `gh` does with no connection, with `signed-out` as it does with no login, and with
/// `signed-out-<host>` with none for that host.
fn fake_gh(dir: &std::path::Path, args: &[String]) -> i32 {
    let mut calls = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("calls"))
        .unwrap();
    writeln!(calls, "{}", args.join(" ")).unwrap();
    if dir.join("offline").exists() {
        eprintln!("error connecting to api.github.com");
        return 1;
    }
    let host = args.iter().skip_while(|a| *a != "--hostname").nth(1);
    let no_login = |h: &String| dir.join(format!("signed-out-{h}")).exists();
    if dir.join("signed-out").exists() || host.is_some_and(no_login) {
        eprintln!("To get started with GitHub CLI, please run:  gh auth login");
        return 4;
    }
    // Merged as GitHub has it from then on, when the test says what that looks like.
    if args.starts_with(&["pr".to_string(), "merge".to_string()]) {
        if let Ok(why) = std::fs::read_to_string(dir.join("refuse")) {
            eprintln!("{why}");
            return 1;
        }
        let _ = std::fs::copy(dir.join("merged.json"), dir.join("view.json"));
        return 0;
    }
    let json = args.iter().any(|a| a == "--json");
    let file = match (
        args.first().map(String::as_str),
        args.get(1).map(String::as_str),
    ) {
        (Some("pr"), Some("view")) => "view.json",
        // A run's state (`--json`) when there's a `run.json`, else its log.
        (Some("run"), Some("view")) if json && dir.join("run.json").exists() => "run.json",
        (Some("run"), Some("view")) => "log.txt",
        (Some("run"), Some("list")) => "runs.json",
        (Some("api"), Some("rate_limit")) => "rate.json",
        // The names of failed checks, which are asked for by number, or the lists themselves.
        (Some("api"), Some("graphql")) if args.iter().any(|a| a.contains("pullRequest(")) => {
            "names.json"
        }
        (Some("api"), Some("graphql")) => "graphql.json",
        (Some("api"), Some(path)) if path.ends_with("/annotations") => "notes.txt",
        _ => return 0,
    };
    let mut out = std::io::stdout().lock();
    out.write_all(&std::fs::read(dir.join(file)).unwrap_or_default())
        .unwrap();
    out.flush().unwrap();
    0
}
