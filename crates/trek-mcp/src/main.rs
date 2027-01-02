//! `trek-mcp` — a Model Context Protocol server over stdio.
//!
//! Usage: `trek-mcp computer` (computer use on macOS, Windows and Linux's X11), `trek-mcp simulator`
//! (iOS Simulator via `xcrun simctl` + AXe), `trek-mcp android` (Android phones and emulators
//! through adb), `trek-mcp video` (`watch_video`: frames and a
//! transcript of a video, through ffmpeg), `trek-mcp orchestrate` (sub-agents, run by the Trek
//! that started the agent), `trek-mcp browser` (browser use in that Trek's own Browser tool) or
//! `trek-mcp phone` (the user's real iPhone, through that Trek's iPhone tool). `trek-mcp remote`
//! and `trek-mcp filter` stand between an agent and an MCP server of the user's own.
//! JSON-RPC 2.0 messages are read from stdin and written to stdout, one per line. Logs go to
//! stderr only.

// Android phones and emulators through the Android SDK's adb, on every platform.
mod android;
// Trek's Browser tool, which has a web view on every platform (WebKitGTK on Linux).
mod browser;
// The user's own MCP servers, as Trek stands between them and an agent.
mod filter;
mod remote;
// Computer use: the Mac's, Windows' and (through X11 and AT-SPI) Linux's.
mod computer;
mod desktop;
mod keys;
mod orchestrate;
mod outline;
#[cfg(any(target_os = "macos", windows))]
mod phone;
mod rpc;
#[cfg(target_os = "macos")]
mod simulator;
mod util;
// The video watcher runs wherever ffmpeg does: macOS, Windows and Linux.
mod video;

const USAGE: &str = "\
trek-mcp — Trek's MCP server (stdio, JSON-RPC 2.0, newline-delimited)

USAGE:
    trek-mcp computer     computer use (screenshot, click, type, keys, windows)
    trek-mcp simulator    iOS Simulator control (simctl + AXe), macOS only
    trek-mcp android      Android phones and emulators (the Android SDK's adb)
    trek-mcp video        watch_video: a video's frames and transcript (needs ffmpeg)
    trek-mcp orchestrate  sub-agents: delegate work to other agents and models in Trek
    trek-mcp browser      browser use in Trek's Browser tool (run by the Trek that started the agent)
    trek-mcp phone        the user's real iPhone through Trek's iPhone tool
    trek-mcp remote NAME  a remote MCP server of the user's, called by the Trek that started the agent
    trek-mcp filter [--off TOOL]... [--late TOOL NOTE] -- COMMAND [ARGS]...
                          an MCP server of the user's, without the tools switched off in Trek;
                          --late: its other tools come once TOOL has been called
    trek-mcp phone-device the iPhone's apps and files over USB, no Xcode (run alone for help)
    trek-mcp predict-helper <out>
                          build the helper for Apple's on-device model (macOS; needs swiftc)
    trek-mcp dictate-helper <out>
                          build the helper dictation listens through (macOS; needs swiftc)
    trek-mcp mac-update [--status] [--app PATH]
                          update the installed Trek while it's closed (macOS)
    trek-mcp win-update [--status]
                          update the Trek beside it while it's closed (Windows; its scheduled task)
    trek-mcp --version
";

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    match arg.as_str() {
        "computer" => serve(Box::new(computer::Computer::default())),
        #[cfg(not(target_os = "macos"))]
        "simulator" | "sim" => {
            eprintln!("trek-mcp: the {arg} tools run only on macOS");
            std::process::exit(2);
        }
        #[cfg(target_os = "macos")]
        "simulator" | "sim" => serve(Box::new(simulator::Simulator::from_env())),
        "android" => serve(Box::new(android::Android::from_env())),
        "video" => serve(Box::new(video::Video::default())),
        // `watch_video`'s Speech pass, in a process of its own (see `video::speech_child`).
        #[cfg(target_os = "macos")]
        "transcribe" => match std::env::args().nth(2) {
            Some(file) => video::transcribe_cli(&file),
            None => {
                eprintln!("trek-mcp transcribe <audio file>");
                std::process::exit(2);
            }
        },
        "browser" => serve(Box::new(browser::Browser::from_env())),
        "remote" => match std::env::args().nth(2).filter(|n| !n.trim().is_empty()) {
            Some(name) => remote::serve(name),
            None => {
                eprintln!("trek-mcp remote <server name>");
                std::process::exit(2);
            }
        },
        "filter" => {
            let rest: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(filter::main(&rest));
        }
        // On Windows: its screen through CoreDevice's services, its apps and files through Apple
        // Mobile Device Service.
        #[cfg(any(target_os = "macos", windows))]
        "phone" => serve(Box::new(phone::Phone::from_env())),
        #[cfg(any(target_os = "macos", windows))]
        "phone-device" => {
            let rest: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(phone::device_cli(&rest));
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        "phone" | "phone-device" => {
            eprintln!("trek-mcp: the {arg} tools run only on macOS and Windows");
            std::process::exit(2);
        }
        // For script/bundle.sh: the helper that asks Apple's on-device model for the composer's
        // predicted next message, compiled into the app bundle (needs swiftc and a macOS 26 SDK).
        #[cfg(target_os = "macos")]
        "predict-helper" => {
            let Some(out) = std::env::args().nth(2) else {
                eprintln!("trek-mcp predict-helper <out>");
                std::process::exit(2);
            };
            std::process::exit(
                match trek_predict::apple::build_with_model(std::path::Path::new(&out)) {
                    Ok(()) => {
                        println!("Built {out}.");
                        0
                    }
                    Err(e) => {
                        eprintln!("trek-mcp predict-helper: {e}");
                        1
                    }
                },
            );
        }
        // For script/bundle.sh: the helper dictation listens through (needs swiftc, and a macOS 26
        // SDK for the recognizers it's for).
        #[cfg(target_os = "macos")]
        "dictate-helper" => {
            let Some(out) = std::env::args().nth(2) else {
                eprintln!("trek-mcp dictate-helper <out>");
                std::process::exit(2);
            };
            let out = std::path::Path::new(&out);
            // The same SDK has both frameworks.
            let xcode = trek_predict::apple::developer_dir();
            let built = trek_dictate::listen::build(out, xcode.as_deref()).and_then(|()| {
                if trek_dictate::listen::knows_the_recognizers(out) {
                    return Ok(());
                }
                let _ = std::fs::remove_file(out);
                Err("no Xcode here has the macOS 26 SDK its recognizers need.".into())
            });
            std::process::exit(match built {
                Ok(()) => {
                    println!("Built {}.", out.display());
                    0
                }
                Err(e) => {
                    eprintln!("trek-mcp dictate-helper: {e}");
                    1
                }
            });
        }
        #[cfg(target_os = "macos")]
        "mac-update" => {
            let rest: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(mac_update(&rest));
        }
        #[cfg(not(target_os = "macos"))]
        "mac-update" => {
            eprintln!("trek-mcp: the {arg} tools run only on macOS");
            std::process::exit(2);
        }
        #[cfg(windows)]
        "win-update" => {
            let status = std::env::args().skip(2).any(|a| a == "--status");
            let run = trek_core::update::closed::update_windows(!status);
            std::process::exit(match trek_core::runtime().block_on(run) {
                Ok(line) => {
                    println!("{line}");
                    0
                }
                Err(e) => {
                    println!("{e:#}");
                    1
                }
            });
        }
        #[cfg(not(windows))]
        "win-update" => {
            eprintln!("trek-mcp: the {arg} tools run only on Windows");
            std::process::exit(2);
        }
        "orchestrate" => {
            eprintln!(
                "trek-mcp {} (orchestrate) ready on stdio",
                env!("CARGO_PKG_VERSION")
            );
            orchestrate::serve(orchestrate::Orchestrate::from_env());
        }
        "--version" | "-V" => println!("trek-mcp {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "help" => print!("{USAGE}"),
        other => {
            eprintln!("trek-mcp: unknown or missing tool family {other:?}\n\n{USAGE}");
            std::process::exit(2);
        }
    }
}

/// `trek-mcp mac-update`: Trek's own updater for the installed app while Trek is closed
/// (`trek_core::update::closed`), for the phone updater's LaunchAgent. `--app` is the bundle (by
/// default the one this `trek-mcp` is in, else /Applications/Trek.app); `--status` says what it
/// would do. Prints one line; exits 1 when the update failed, 2 on bad arguments.
#[cfg(target_os = "macos")]
fn mac_update(args: &[String]) -> i32 {
    let mut status = false;
    let mut app = None;
    let mut args = args.iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--status" => status = true,
            "--app" => app = args.next().map(std::path::PathBuf::from),
            other => {
                eprintln!("trek-mcp mac-update: unknown argument {other:?}\n\n{USAGE}");
                return 2;
            }
        }
    }
    let app = app
        .or_else(trek_core::update::running_bundle)
        .unwrap_or_else(|| "/Applications/Trek.app".into());
    let run = trek_core::update::closed::update(&app, !status);
    match trek_core::runtime().block_on(run) {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(e) => {
            println!("{e:#}");
            1
        }
    }
}

/// Serve `tools` on stdin/stdout, one request at a time, until stdin closes. (`orchestrate`
/// serves itself, with calls side by side.)
fn serve(mut tools: Box<dyn rpc::ToolSet>) {
    use std::io::{BufRead, Write};

    eprintln!(
        "trek-mcp {} ({}) ready on stdio",
        env!("CARGO_PKG_VERSION"),
        tools.family()
    );

    let mut server = rpc::Server::new();
    let stdout = std::io::stdout();
    // Requests are read on a thread of their own, so that what a family does after an answer
    // (`ToolSet::after_reply`) can tell when the next one has arrived.
    let (lines, requests) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(line) => {
                    if lines.send(line).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    eprintln!("trek-mcp: stdin read error: {e}");
                    break;
                }
            }
        }
    });
    // Requests that arrived while the last answer's `after_reply` ran.
    let mut ahead = std::collections::VecDeque::new();
    loop {
        let line = match ahead.pop_front() {
            Some(line) => line,
            None => match requests.recv() {
                Ok(line) => line,
                Err(_) => break,
            },
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = server.handle_line(&line, tools.as_mut()) {
            let mut out = stdout.lock();
            // A call that changed the tools says so before it answers, so a client reading up
            // to its answer has heard.
            let changed = tools.take_tools_changed().then(rpc::tools_changed_line);
            if changed
                .map_or(Ok(()), |line| writeln!(out, "{line}"))
                .and_then(|_| writeln!(out, "{response}"))
                .and_then(|_| out.flush())
                .is_err()
            {
                break;
            }
        }
        tools.after_reply(&mut || {
            while let Ok(line) = requests.try_recv() {
                ahead.push_back(line);
            }
            !ahead.is_empty()
        });
    }
    eprintln!("trek-mcp: stdin closed, exiting");
}

/// What each tool family adds to every request of an agent given it: its server instructions
/// (Claude Code puts them in its system prompt) and its tool schemas (sent in full by agents that
/// don't defer MCP tools, such as OpenCode). docs/PROMPT_BUDGET.md has the measured tokens.
///
/// To raise a budget deliberately: re-measure (the doc says how), update its table, and set the
/// constant to the new size plus about 10% headroom. Every character goes out with every request
/// of every thread, so first look for words to cut: say a thing once, in the tool's description or
/// in the instructions, not both.
#[cfg(all(test, target_os = "macos"))]
mod prompt_budget {
    use crate::rpc::ToolSet;

    /// (family, instructions' chars, tool schemas' chars as MCP JSON) at most.
    const BUDGETS: &[(&str, usize, usize)] = &[
        ("computer", 985, 6_450),
        // 1,450 since background computer use answers with what changed (docs/PROMPT_BUDGET.md,
        // "2026-12-03: computer use answers with what changed").
        ("computer-background", 1_595, 7_775),
        // Instructions cut on 2026-11-13 (docs/PROMPT_BUDGET.md, "2026-11-13"): each says once what
        // the tool descriptions and Trek's notes don't (567, 143, 836, 630 and 1,037 chars).
        ("simulator", 625, 6_670),
        ("video", 160, 1_250),
        // 13,600 since the password managers' list_secrets, run_with_secrets and use_secret
        // (docs/PROMPT_BUDGET.md, "2026-12-10: secrets by reference"); 14,500 since list_threads'
        // and list_models' options ("2026-12-21").
        ("orchestrate", 920, 14_500),
        // With the board the agents of a job share, off by default (docs/PROMPT_BUDGET.md,
        // "2026-12-31").
        ("orchestrate-team", 920, 16_300),
        // 8,000 since browser_fill_secret (docs/PROMPT_BUDGET.md, "2026-12-13: sign-ins by
        // reference").
        ("browser", 700, 8_000),
        ("phone", 1_100, 8_150),
        // Before an iPhone has been connected: phone_status alone (docs/PROMPT_BUDGET.md,
        // "2026-11-14").
        ("phone-setup", 300, 700),
        (
            "android",
            super::android_budget::ANDROID.0,
            super::android_budget::ANDROID.1,
        ),
    ];
    /// Everything on (computer use in the background and every default family) together
    /// (43,800 measured after the cut of 2026-11-13; 44,883 before; 46,062 with the secret
    /// tools of 2026-12-10; 51,255 with Android's, which go only where there's an Android SDK;
    /// about 53,700 with `list_threads`' and `list_models`' options, "2026-12-21").
    const ALL_CHARS: usize = 54_500;

    fn families() -> Vec<(&'static str, Box<dyn ToolSet>)> {
        vec![
            ("computer", Box::new(crate::computer::Computer::default())),
            (
                "computer-background",
                Box::new(crate::computer::Computer::in_background()),
            ),
            (
                "simulator",
                Box::new(crate::simulator::Simulator::default()),
            ),
            ("video", Box::new(crate::video::Video::default())),
            (
                "orchestrate",
                Box::new(crate::orchestrate::Orchestrate::from_env()),
            ),
            (
                "orchestrate-team",
                Box::new(crate::orchestrate::Orchestrate::with_team()),
            ),
            ("browser", Box::new(crate::browser::Browser::from_env())),
            ("phone", Box::new(crate::phone::Phone::from_env())),
            ("phone-setup", Box::new(crate::phone::Phone::in_setup())),
            ("android", Box::new(crate::android::Android::default())),
        ]
    }

    #[test]
    fn prompt_budget_tool_families_stay_within_budget() {
        let mut all = 0;
        for (name, set) in families() {
            let (_, max_instructions, max_tools) =
                BUDGETS.iter().find(|(n, ..)| *n == name).copied().unwrap();
            let instructions = set.instructions().chars().count();
            let tools: usize = set
                .tools()
                .iter()
                .map(|t| t.to_json().to_string().chars().count())
                .sum();
            println!("{name}: instructions {instructions}, tools {tools}");
            assert!(
                instructions <= max_instructions,
                "trek-mcp {name}'s instructions grew to {instructions} chars (budget \
                 {max_instructions}); see prompt_budget in main.rs before raising it"
            );
            assert!(
                tools <= max_tools,
                "trek-mcp {name}'s tool schemas grew to {tools} chars (budget {max_tools}); see \
                 prompt_budget in main.rs before raising it"
            );
            if !["computer", "phone-setup", "orchestrate-team"].contains(&name) {
                all += instructions + tools;
            }
        }
        assert!(
            all <= ALL_CHARS,
            "trek-mcp's families grew to {all} chars together (budget {ALL_CHARS})"
        );
    }
}

/// The Android tools' budget, checked on every platform (they're served on all of them): the
/// same rule as `prompt_budget`'s.
#[cfg(test)]
mod android_budget {
    use crate::rpc::ToolSet;

    /// (instructions' chars, tool schemas' chars as MCP JSON) at most: 428 and 4,765 on
    /// 2026-12-10, plus about 10%.
    pub(crate) const ANDROID: (usize, usize) = (470, 5_250);

    #[test]
    fn android_stays_within_budget() {
        let set = crate::android::Android::default();
        let instructions = set.instructions().chars().count();
        let tools: usize = set
            .tools()
            .iter()
            .map(|t| t.to_json().to_string().chars().count())
            .sum();
        println!("android: instructions {instructions}, tools {tools}");
        assert!(
            instructions <= ANDROID.0,
            "trek-mcp android's instructions grew to {instructions} chars (budget {}); see \
             prompt_budget in main.rs",
            ANDROID.0
        );
        assert!(
            tools <= ANDROID.1,
            "trek-mcp android's tool schemas grew to {tools} chars (budget {}); see prompt_budget \
             in main.rs",
            ANDROID.1
        );
    }
}
