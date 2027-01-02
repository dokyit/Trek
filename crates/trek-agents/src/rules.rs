//! The user's permission rules (`trek_core::permission_rules`) where Trek answers for an agent:
//! what each agent's request is, as a rule reads it, and what the rule's answer means.

use serde_json::Value;
use std::path::Path;
use trek_core::permission_rules::{self as rules, Call, PermissionRule, RuleAction};

/// What the rules say about a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ruling {
    /// No: `message` is for the agent, `note` for the transcript.
    Refuse {
        message: String,
        note: trek_i18n::Said,
    },
    /// A person decides, whatever the level says.
    Ask,
    /// Yes, without asking.
    Allow,
    /// No rule speaks: the thread's level decides.
    Level,
}

/// The ruling on `calls` together (one request can touch several files). A deny on any of them
/// refuses, an ask on any of them asks, and only an allow on all of them allows. `may_allow`:
/// false in a session that mustn't change anything (it only advises, or it's planning), where no
/// allow rule can overrule that; a deny and an ask still hold.
pub(crate) fn ruling(
    list: &[PermissionRule],
    calls: &[Call],
    cwd: &Path,
    may_allow: bool,
) -> Ruling {
    if list.is_empty() {
        return Ruling::Level;
    }
    let verdicts: Vec<_> = calls
        .iter()
        .map(|c| rules::decide(list, c, Some(cwd)))
        .collect();
    let named = |action| {
        verdicts
            .iter()
            .zip(calls)
            .find_map(|(v, call)| v.as_ref().filter(|v| v.action == action).map(|v| (v, call)))
    };
    if let Some((v, call)) = named(RuleAction::Deny) {
        let rule = &list[v.rule];
        return Ruling::Refuse {
            message: rules::refusal_for(rule, v),
            note: rules::stopped_note(rule, v, call),
        };
    }
    if named(RuleAction::Ask).is_some() {
        return Ruling::Ask;
    }
    let all_allowed = !calls.is_empty()
        && verdicts
            .iter()
            .all(|v| v.as_ref().is_some_and(|v| v.action == RuleAction::Allow));
    if all_allowed && may_allow {
        Ruling::Allow
    } else {
        Ruling::Level
    }
}

/// A tool call of Claude Code's, as a rule reads it.
pub(crate) fn claude_call(tool: &str, input: &Value) -> Call {
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    match tool {
        "Bash" | "PowerShell" | "Monitor" => Call {
            about: Some(text("description")).filter(|d| !d.trim().is_empty()),
            ..Call::command(tool, text("command"))
        },
        "Edit" | "MultiEdit" | "Write" => Call::edit(tool, text("file_path")),
        "NotebookEdit" => Call::edit(tool, text("notebook_path")),
        "WebFetch" => Call::fetch(tool, text("url")),
        other => Call::tool(other),
    }
}

/// Whether a person has to answer this tool of Claude Code's, whatever a rule says.
pub(crate) fn claude_needs_person(tool: &str) -> bool {
    matches!(tool, "AskUserQuestion" | "ExitPlanMode")
}

/// What an ACP agent's tool call acts on, from the fields that say so: never its title or a
/// description, which are the agent's own words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Acts {
    /// The command, whole. More than one: the ways it can be read, the first to be shown.
    pub commands: Vec<String>,
    /// The files it names.
    pub paths: Vec<String>,
    pub addresses: Vec<String>,
}

impl Acts {
    pub(crate) fn of(tc: &Value) -> Acts {
        let input = &tc["rawInput"];
        let texts = |keys: &[&str]| -> Vec<String> {
            keys.iter()
                .filter_map(|k| input[*k].as_str().filter(|s| !s.trim().is_empty()))
                .map(String::from)
                .collect()
        };
        let mut paths: Vec<String> = tc["locations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l["path"].as_str().map(String::from))
            .collect();
        if paths.is_empty() {
            paths = texts(&["path", "file_path", "filePath", "filepath"]);
        }
        Acts {
            commands: commands_in(input),
            paths,
            addresses: texts(&["url", "uri"]),
        }
    }

    /// These, and `earlier`'s where these say nothing: a question may leave out what the call it's
    /// about already said (Kimi's does).
    pub(crate) fn or(mut self, earlier: &Acts) -> Acts {
        for (own, before) in [
            (&mut self.commands, &earlier.commands),
            (&mut self.paths, &earlier.paths),
            (&mut self.addresses, &earlier.addresses),
        ] {
            if own.is_empty() {
                own.clone_from(before);
            }
        }
        self
    }
}

/// The command in a tool's raw input: a line, or a program with its arguments. None where it
/// holds no command, or two that differ.
fn commands_in(input: &Value) -> Vec<String> {
    use trek_core::mcp::quote;
    let read = |v: &Value| match v {
        Value::String(s) if !s.trim().is_empty() => vec![s.clone()],
        Value::Array(a) => {
            let words: Option<Vec<&str>> = a.iter().map(Value::as_str).collect();
            match words.unwrap_or_default().as_slice() {
                [] => vec![],
                [line] => vec![line.to_string()],
                // Run as it is, or joined into a line for a shell: the agent doesn't say which.
                words => {
                    let argv = words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ");
                    let line = words.join(" ");
                    let differ = argv != line;
                    std::iter::once(argv)
                        .chain(differ.then_some(line))
                        .collect()
                }
            }
        }
        _ => vec![],
    };
    let (command, cmd) = (read(&input["command"]), read(&input["cmd"]));
    let found = match (command.is_empty(), cmd.is_empty()) {
        (false, false) if command != cmd => return vec![],
        (false, _) => command,
        _ => cmd,
    };
    match &input["args"] {
        Value::Null => found,
        Value::Array(a) if a.is_empty() => found,
        // Arguments kept apart from their program.
        Value::Array(a) => {
            let args: Option<Vec<&str>> = a.iter().map(Value::as_str).collect();
            match (found.as_slice(), args) {
                ([program], Some(args)) if quote(program) == *program => {
                    let mut argv = vec![program.as_str()];
                    argv.extend(args);
                    read(&serde_json::json!(argv))
                }
                _ => vec![],
            }
        }
        _ => vec![],
    }
}

/// Names agents give their own tools of each kind, as a title may have them (Kimi's `Bash`).
const SHELL_TOOLS: &[&str] = &[
    "bash",
    "shell",
    "terminal",
    "powershell",
    "execute",
    "run_command",
    "run_shell_command",
    "run_terminal_command",
];
const EDIT_TOOLS: &[&str] = &[
    "edit",
    "write",
    "multiedit",
    "notebookedit",
    "apply_patch",
    "edit_file",
    "write_file",
    "replace",
];
const FETCH_TOOLS: &[&str] = &[
    "webfetch",
    "web_fetch",
    "fetch",
    "websearch",
    "web_search",
    "google_web_search",
];

/// The tool's name for an allow on it: the one the agent gives apart (`name`), else its title where
/// that is one. A command's, an edit's or a fetch's title is more often a sentence or the command.
pub(crate) fn acp_tool_name<'a>(kind: &'a str, name: &'a str, title: &'a str) -> &'a str {
    let own = match kind {
        _ if !name.is_empty() => return name,
        "execute" => SHELL_TOOLS,
        "edit" | "delete" | "move" => EDIT_TOOLS,
        "fetch" => FETCH_TOOLS,
        _ if title.is_empty() => return kind,
        _ => return title,
    };
    if own.contains(&title.to_lowercase().as_str()) {
        title
    } else {
        kind
    }
}

/// A tool call an ACP agent asked about, as rules read it. A move touches two files. `said`: what
/// it says of a command it doesn't send.
pub(crate) fn acp_calls(kind: &str, name: &str, acts: &Acts, said: &str) -> Vec<Call> {
    let each = |targets: &[String], call: fn(&str, String) -> Call| -> Vec<Call> {
        match targets {
            // It didn't say: a deny holds, no allow does.
            [] => vec![call(name, String::new())],
            targets => targets.iter().map(|t| call(name, t.clone())).collect(),
        }
    };
    match kind {
        "execute" if acts.commands.is_empty() => vec![Call {
            described: true,
            ..Call::command(name, said)
        }],
        "execute" => each(&acts.commands, Call::command),
        "edit" | "delete" | "move" => each(&acts.paths, Call::edit),
        "fetch" => each(&acts.addresses, Call::fetch),
        _ => vec![Call::tool(name)],
    }
}

/// The rules on `calls`, and on the same calls under the `title` the agent gave them: a deny or an
/// ask may be about either, an allow only about what they are.
pub(crate) fn acp_ruling(
    list: &[PermissionRule],
    calls: &[Call],
    title: &str,
    cwd: &Path,
    may_allow: bool,
) -> Ruling {
    let own = ruling(list, calls, cwd, may_allow);
    if title.is_empty() || matches!(own, Ruling::Refuse { .. }) {
        return own;
    }
    let titled: Vec<Call> = calls
        .iter()
        .map(|c| Call {
            tool: title.to_string(),
            ..c.clone()
        })
        .collect();
    match ruling(list, &titled, cwd, false) {
        said @ (Ruling::Refuse { .. } | Ruling::Ask) => said,
        _ => own,
    }
}

/// `write_file`, `edit_file`, `bash`, `web_fetch` or `mcp` of Direct's on `target`, as a rule
/// reads it. MCP tools go by the name they have in other agents: `mcp__server__tool`. A command
/// runs in cmd.exe on a PC without Git Bash (direct/executor.rs), and is read as cmd.exe reads it.
pub(crate) fn direct_call(tool: &str, target: &str) -> Call {
    direct_call_on(
        tool,
        target,
        cfg!(windows) && !crate::direct::executor::runs_git_bash(),
    )
}

/// `direct_call` where commands run in cmd.exe (`in_cmd`) or not.
pub(crate) fn direct_call_on(tool: &str, target: &str, in_cmd: bool) -> Call {
    match tool {
        "bash" if in_cmd => Call::command_in_cmd(tool, target),
        "bash" => Call::command(tool, target),
        "web_fetch" => Call::fetch(tool, target),
        "mcp" => {
            let (server, name) = target.split_once(' ').unwrap_or((target, ""));
            Call::tool(&format!("mcp__{server}__{name}"))
        }
        other => Call::edit(other, target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use trek_core::permission_rules::RuleKind;

    fn r(kind: RuleKind, pattern: &str, action: RuleAction) -> PermissionRule {
        PermissionRule::new(kind, pattern, action)
    }

    #[test]
    fn the_worst_answer_among_a_requests_calls_is_the_answer() {
        let list = [
            r(RuleKind::Edit, "*.lock", RuleAction::Deny),
            r(RuleKind::Edit, "*.md", RuleAction::Ask),
            r(RuleKind::Edit, "*.rs", RuleAction::Allow),
        ];
        let cwd = Path::new("/p");
        let edit = |p: &str| Call::edit("Write", p);
        let on = |paths: &[&str]| {
            let calls: Vec<Call> = paths.iter().map(|p| edit(p)).collect();
            ruling(&list, &calls, cwd, true)
        };
        assert_eq!(on(&["a.rs"]), Ruling::Allow);
        assert_eq!(on(&["a.rs", "b.rs"]), Ruling::Allow);
        assert_eq!(on(&["a.rs", "b.txt"]), Ruling::Level, "one isn't covered");
        assert_eq!(on(&["a.rs", "b.md"]), Ruling::Ask);
        assert!(matches!(
            on(&["a.rs", "b.md", "c.lock"]),
            Ruling::Refuse { .. }
        ));
        assert_eq!(on(&["b.txt"]), Ruling::Level);
        assert_eq!(on(&[]), Ruling::Level);
    }

    #[test]
    fn nothing_allows_in_a_session_that_mustnt_change_anything() {
        let list = [
            r(RuleKind::Command, "git status", RuleAction::Allow),
            r(RuleKind::Command, "rm", RuleAction::Deny),
            r(RuleKind::Command, "mv", RuleAction::Ask),
        ];
        let cwd = Path::new("/p");
        let on = |line: &str, may| ruling(&list, &[Call::command("Bash", line)], cwd, may);
        assert_eq!(on("git status", true), Ruling::Allow);
        assert_eq!(on("git status", false), Ruling::Level);
        assert!(matches!(on("rm x", false), Ruling::Refuse { .. }));
        assert_eq!(on("mv a b", false), Ruling::Ask);
    }

    #[test]
    fn a_refusal_says_which_rule_and_what_it_stopped() {
        let list = [r(RuleKind::Command, "rm", RuleAction::Deny)];
        let Ruling::Refuse { message, note } = ruling(
            &list,
            &[Call::command("Bash", "rm -rf x")],
            Path::new("/p"),
            true,
        ) else {
            panic!()
        };
        assert!(message.contains("Deny command `rm`"), "{message}");
        assert!(
            note.contains("rm -rf x") && note.contains("Deny command `rm`"),
            "{note}"
        );
        assert!(
            message.starts_with("Refused by a permission rule"),
            "{message}"
        );
        // A rule that only might apply, because a word can't be read, says that instead.
        let refused = |line: &str| match ruling(
            &[r(RuleKind::Command, "gh pr merge", RuleAction::Deny)],
            &[Call::command("Bash", line)],
            Path::new("/p"),
            true,
        ) {
            Ruling::Refuse { message, .. } => message,
            other => panic!("`{line}`: {other:?}"),
        };
        let unsure = refused("$G pr merge 1");
        assert!(
            unsure.starts_with("Trek can't tell what this line runs")
                && unsure.contains("Deny command `gh pr merge`"),
            "{unsure}"
        );
        assert!(refused("gh pr merge 1").starts_with("Refused by a permission rule"));
        // And a test with `[ … ]` runs: it isn't the rule's program.
        let line = r#"for p in a b; do d=$(ls | grep "$p"); [ -n "$d" ] && echo "$d"; done"#;
        assert_eq!(
            ruling(
                &[r(RuleKind::Command, "gh pr merge", RuleAction::Deny)],
                &[Call::command("Bash", line)],
                Path::new("/p"),
                true,
            ),
            Ruling::Level
        );
    }

    #[test]
    fn each_agents_tools_read_as_the_rule_kinds() {
        let input = json!({ "command": "ls", "file_path": "a.rs", "url": "https://x.y/" });
        assert_eq!(claude_call("Bash", &input), Call::command("Bash", "ls"));
        assert_eq!(claude_call("Write", &input), Call::edit("Write", "a.rs"));
        assert_eq!(
            claude_call("WebFetch", &input),
            Call::fetch("WebFetch", "https://x.y/")
        );
        assert_eq!(claude_call("mcp__g__x", &input), Call::tool("mcp__g__x"));
        assert_eq!(
            claude_call("NotebookEdit", &json!({ "notebook_path": "n.ipynb" })),
            Call::edit("NotebookEdit", "n.ipynb")
        );
        assert_eq!(
            direct_call_on("bash", "ls", false),
            Call::command("bash", "ls")
        );
        // Run by cmd.exe (a PC without Git Bash), it's read as cmd.exe reads it.
        assert_eq!(
            direct_call_on("bash", "ls", true),
            Call::command_in_cmd("bash", "ls")
        );
        assert_eq!(
            direct_call_on("edit_file", "a.rs", true),
            Call::edit("edit_file", "a.rs")
        );
        assert_eq!(
            direct_call("edit_file", "a.rs"),
            Call::edit("edit_file", "a.rs")
        );
        assert_eq!(
            direct_call("mcp", "github create"),
            Call::tool("mcp__github__create")
        );
        let of = |kind: &str, name: &str, tc: Value| acp_calls(kind, name, &Acts::of(&tc), "");
        assert_eq!(
            of(
                "move",
                "move",
                json!({ "locations": [{ "path": "/a" }, { "path": "/b" }] })
            ),
            vec![Call::edit("move", "/a"), Call::edit("move", "/b")]
        );
        assert_eq!(
            of(
                "execute",
                "bash",
                json!({ "rawInput": { "command": "ls" } })
            ),
            vec![Call::command("bash", "ls")]
        );
        assert_eq!(
            of("other", "mcp__x__y", json!({})),
            vec![Call::tool("mcp__x__y")]
        );
    }
}
