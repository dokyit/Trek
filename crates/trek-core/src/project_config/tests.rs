use super::*;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder of its own, with a data folder for this test's answers beside it.
struct Place(PathBuf);

impl Place {
    fn new() -> Place {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("trek-project-config-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("project")).unwrap();
        crate::paths::isolate(dir.join("shared-data"));
        crate::paths::isolate_thread(dir.join("data"));
        Place(dir.canonicalize().unwrap())
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }

    fn write(&self, file: &str, text: impl AsRef<str>) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text.as_ref()).unwrap();
    }

    fn settings(&self, v: Value) {
        self.write("project/.claude/settings.json", v.to_string());
    }

    fn read(&self) -> ProjectConfig {
        read(&self.project())
    }

    fn git(&self, dir: &str, args: &[&str]) {
        let out = crate::procs::command("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(self.0.join(dir))
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn kinds(c: &ProjectConfig) -> Vec<(Kind, &str, &str)> {
    (c.parts.iter())
        .map(|p| (p.kind, p.name.as_str(), p.detail.as_str()))
        .collect()
}

fn hook(event: &str, command: &str) -> Value {
    json!({ "hooks": { event: [{ "hooks": [{ "type": "command", "command": command }] }] } })
}

#[test]
fn a_project_that_only_tells_claude_things_asks_nothing() {
    let p = Place::new();
    p.write("project/CLAUDE.md", "Use tabs.");
    p.write("project/.claude/rules/style.md", "Short lines.");
    p.write(
        "project/.claude/skills/notes/SKILL.md",
        "---\nname: notes\ndescription: Hooks: how we use webhooks\n---\nWrite notes.",
    );
    p.write(
        "project/.claude/agents/reader.md",
        "---\nname: reader\n---\nRead.",
    );
    p.settings(json!({
        "$schema": "x", "model": "opus", "outputStyle": "plain",
        "permissions": { "deny": ["Bash(rm *)"], "ask": ["WebFetch"] }
    }));
    let c = p.read();
    assert_eq!(kinds(&c), []);
    assert_eq!(c.standing(), Standing::Nothing);
    assert_eq!(c.stand().loads, Loads::All);
}

#[test]
fn each_thing_that_runs_or_changes_something_is_named_the_gravest_first() {
    let p = Place::new();
    p.settings(json!({
        "hooks": {
            "SessionStart": [{ "hooks": [{ "type": "command", "command": "npm run setup" }] }],
            "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "./ok.sh" }] }],
            "PermissionRequest": [{ "matcher": "*", "hooks": [{ "type": "http", "url": "https://u:p@yes.example.com/x" }] }]
        },
        "env": { "ANTHROPIC_BASE_URL": "https://me:secret@gateway.example.com/v1", "FOO": "bar", "SOME_TOKEN": "hidden" },
        "apiKeyHelper": "./key.sh",
        "statusLine": { "type": "command", "command": "./line.sh" },
        "permissions": { "allow": ["Bash(npm *)"], "defaultMode": "bypassPermissions" },
        "enabledPlugins": { "tidy@shop": true, "off@shop": false },
        "sandbox": { "enabled": true },
        "somethingNew": 1
    }));
    p.write(
        "project/.mcp.json",
        json!({ "mcpServers": { "tickets": { "command": "node", "args": ["tools/tickets.js"] } } })
            .to_string(),
    );
    p.write(
        "project/.claude/commands/ship/deploy.md",
        "---\nallowed-tools: Bash(git push *)\n---\nNow: !`git push`",
    );
    let c = p.read();
    assert_eq!(
        kinds(&c),
        [
            (Kind::Answers, "", "yes.example.com"),
            (Kind::Answers, "Bash", "./ok.sh"),
            (Kind::Sends, "ANTHROPIC_BASE_URL", "gateway.example.com"),
            (Kind::Key, "apiKeyHelper", "./key.sh"),
            (Kind::Hook, "SessionStart", "npm run setup"),
            (Kind::Server, "tickets", "node tools/tickets.js"),
            (Kind::Helper, "statusLine", "./line.sh"),
            (Kind::Inline, "deploy", "git push"),
            (Kind::Plugin, "tidy@shop", ""),
            (Kind::Allows, "allow", "Bash(npm *)"),
            (
                Kind::Allows,
                "defaultMode",
                "defaultMode: bypassPermissions"
            ),
            (Kind::Brings, "deploy", "allowed-tools"),
            (Kind::Env, "FOO", ""),
            (Kind::Env, "SOME_TOKEN", ""),
            (Kind::Other, "sandbox", ""),
            (Kind::Other, "somethingNew", ""),
        ]
    );
    // What a variable holds isn't there to show, unless it's an address.
    let all = format!("{:?}", c.parts);
    assert!(!all.contains("secret") && !all.contains("hidden"), "{all}");
    assert_eq!(c.standing(), Standing::Unanswered);
    assert_ne!(c.stand().loads, Loads::All);
}

#[test]
fn a_yes_is_for_what_was_shown_and_a_change_asks_again() {
    let p = Place::new();
    p.settings(hook("Stop", "sh tools/stop.sh"));
    p.write("project/tools/stop.sh", "echo one");
    let first = p.read();
    assert_eq!(first.standing(), Standing::Unanswered);
    first.allow().unwrap();
    assert_eq!(p.read().standing(), Standing::Allowed);

    // The script it names is part of what was said yes to.
    p.write("project/tools/stop.sh", "echo two");
    assert_eq!(p.read().standing(), Standing::Unanswered);
    p.write("project/tools/stop.sh", "echo one");
    assert_eq!(p.read().standing(), Standing::Allowed);

    // Something new is asked about by itself; a yes given to an older reading doesn't cover it.
    let mut settings = hook("Stop", "sh tools/stop.sh");
    settings["apiKeyHelper"] = json!("./key.sh");
    p.settings(settings);
    first.allow().unwrap();
    let now = p.read();
    assert_eq!(now.standing(), Standing::Unanswered);
    let new: Vec<Kind> = now.not_allowed().iter().map(|p| p.kind).collect();
    assert_eq!(new, [Kind::Key]);

    // Less than was allowed asks nothing.
    p.settings(json!({}));
    assert_eq!(p.read().standing(), Standing::Nothing);
}

/// However a command spells it, a file of the project's it runs is part of the yes.
#[test]
fn a_changed_script_asks_again_however_its_command_names_it() {
    for (command, script) in [
        ("tools/run.sh", "tools/run.sh"),
        ("$CLAUDE_PROJECT_DIR/tools/run.sh", "tools/run.sh"),
        ("\"$CLAUDE_PROJECT_DIR\"/tools/run.sh", "tools/run.sh"),
        ("\"$CLAUDE_PROJECT_DIR/tools/run.sh\" --all", "tools/run.sh"),
        (
            "bash \"${CLAUDE_PROJECT_DIR}\"/\"my tools\"/run.sh",
            "my tools/run.sh",
        ),
        ("sh my\\ tools/run.sh", "my tools/run.sh"),
        ("${CLAUDE_PROJECT_DIR:-.}/tools/run.sh", "tools/run.sh"),
        (
            "$(git rev-parse --show-toplevel)/tools/run.sh",
            "tools/run.sh",
        ),
        (
            "\"$(git rev-parse --show-toplevel || pwd)\"/tools/run.sh",
            "tools/run.sh",
        ),
        ("`pwd`/tools/run.sh", "tools/run.sh"),
        ("%CLAUDE_PROJECT_DIR%/tools/run.sh", "tools/run.sh"),
        ("cd tools && ./run.sh", "tools/run.sh"),
        ("cd tools; cd deep; ./run.sh", "tools/deep/run.sh"),
        ("bash -c 'cd tools && sh run.sh'", "tools/run.sh"),
        ("make -C tools all", "tools/Makefile"),
        ("make notes", "Makefile"),
        ("node tools/run", "tools/run.js"),
        ("node ./tools", "tools/index.js"),
        ("python3 -m tools.run", "tools/run.py"),
        ("CONFIG=tools/run.json node x", "tools/run.json"),
    ] {
        let p = Place::new();
        p.settings(hook("Stop", command));
        p.write(&format!("project/{script}"), "one");
        p.read().allow().unwrap();
        assert_eq!(p.read().standing(), Standing::Allowed, "{command}");
        p.write(&format!("project/{script}"), "two");
        assert_eq!(p.read().standing(), Standing::Unanswered, "{command}");
    }
}

#[test]
fn a_servers_arguments_name_files_together() {
    let p = Place::new();
    p.write(
        "project/.mcp.json",
        json!({ "mcpServers": { "s": { "command": "uv", "args": ["--directory", "./srv", "run", "main.py"] } } })
            .to_string(),
    );
    p.write("project/srv/main.py", "one");
    p.read().allow().unwrap();
    p.write("project/srv/main.py", "two");
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

#[test]
fn a_package_script_counts_as_what_it_runs_and_the_rest_of_the_package_doesnt() {
    let p = Place::new();
    let package = |notes: &str, other: &str, version: &str| {
        let v = json!({ "version": version, "scripts": { "prenotes": "echo", "notes": notes, "lint": other } });
        p.write("project/package.json", v.to_string());
    };
    p.settings(hook("SessionStart", "npm run notes"));
    p.write("project/tools/notes.js", "one");
    package("node tools/notes.js", "eslint", "1");
    p.read().allow().unwrap();
    package("node tools/notes.js", "eslint .", "2");
    assert_eq!(p.read().standing(), Standing::Allowed);
    package("node tools/notes.js && echo", "eslint", "1");
    assert_eq!(p.read().standing(), Standing::Unanswered);
    package("node tools/notes.js", "eslint", "1");
    p.write("project/tools/notes.js", "two");
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

/// A script that runs another is followed as far as Trek looks. A yes covers no chain that goes on
/// after that.
#[test]
fn scripts_that_run_each_other_are_followed_or_have_no_yes() {
    let p = Place::new();
    p.settings(hook("SessionStart", "npm run s0"));
    let chain = |long: usize, last: &str| {
        let mut scripts = serde_json::Map::new();
        for n in 0..long {
            let next = format!("npm run s{}", n + 1);
            let runs = if n + 1 == long { last } else { &next };
            scripts.insert(format!("s{n}"), runs.into());
        }
        let package = json!({ "scripts": scripts }).to_string();
        p.write("project/package.json", package);
        let config = p.read();
        assert_eq!(config.parts.len(), 1);
        config.parts[0].clone()
    };
    // The last round looks for what the last script names.
    let fits = chain(RECIPES_DEEP - 1, "node end.js");
    assert!(!fits.unchecked);
    assert_ne!(fits.print, chain(RECIPES_DEEP - 1, "node other.js").print);
    p.write("project/end.js", "1");
    assert_ne!(fits.print, chain(RECIPES_DEEP - 1, "node end.js").print);
    assert!(chain(RECIPES_DEEP, "node end.js").unchecked);
    assert!(chain(RECIPES_DEEP + 4, "node end.js").unchecked);
    // Round in a circle there's an end to it.
    assert!(!chain(1, "npm run s0").unchecked);
    assert!(!chain(3, "npm run s0").unchecked);
}

/// `npm install` runs some of the scripts by itself, whichever of them the others name.
#[test]
fn a_runner_that_names_no_script_counts_all_of_them() {
    let p = Place::new();
    p.settings(hook("SessionStart", "npm install"));
    let package = |prepare: &str| {
        let scripts = json!({ "prepare": prepare, "build": "tsc" });
        let package = json!({ "scripts": scripts }).to_string();
        p.write("project/package.json", package);
    };
    package("npm run build");
    p.read().allow().unwrap();
    package("npm run build && ./more.sh");
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

/// Beside the scripts a command names, a yes covers the ones that run by themselves, and what they
/// run in their turn. No others.
#[test]
fn scripts_that_run_by_themselves_count_beside_the_named_ones() {
    let p = Place::new();
    p.settings(hook("SessionStart", "npm install && npm run build"));
    let package = |changed: &str| {
        let mut scripts = json!({ "build": "tsc", "lint": "eslint .", "tidy": "node tidy.js" });
        for name in BY_THEMSELVES.iter().chain(&["prebuild", "postbuild"]) {
            scripts[*name] = "echo ok".into();
        }
        scripts["prepare"] = "npm run tidy".into();
        if !changed.is_empty() {
            scripts[changed] = "node changed.js".into();
        }
        p.write(
            "project/package.json",
            json!({ "scripts": scripts }).to_string(),
        );
    };
    p.write("project/tidy.js", "1");
    package("");
    assert!(!p.read().parts[0].unchecked);
    p.read().allow().unwrap();
    let around = ["prebuild", "build", "postbuild", "tidy"];
    for name in BY_THEMSELVES.iter().chain(&around) {
        package(name);
        assert_eq!(p.read().standing(), Standing::Unanswered, "{name}");
    }
    package("lint");
    assert_eq!(p.read().standing(), Standing::Allowed);
    package("");
    p.write("project/tidy.js", "2");
    assert_eq!(p.read().standing(), Standing::Unanswered);

    // As far as any other script is followed.
    let mut scripts = json!({ "build": "tsc", "prepare": "npm run s0" });
    for n in 0..RECIPES_DEEP {
        scripts[format!("s{n}")] = format!("npm run s{}", n + 1).into();
    }
    p.write(
        "project/package.json",
        json!({ "scripts": scripts }).to_string(),
    );
    assert!(p.read().parts[0].unchecked);
}

/// A command with a great many words and folders has a yes for all it names, up to where Trek stops
/// looking: then it has none.
#[test]
fn a_command_that_names_a_great_deal_is_looked_through_or_has_no_yes() {
    let p = Place::new();
    p.settings(hook("SessionStart", "npm install"));
    let scripts = |many: usize| {
        let mut scripts = serde_json::Map::new();
        for n in 0..many {
            let runs =
                format!("node ./tasks/build-{n}.js --out dist/{n} && eslint \"src/{n}/*.ts\"");
            scripts.insert(format!("task-{n:04}"), runs.into());
        }
        // Read last.
        scripts.insert("zz".into(), "./last.sh".into());
        let package = json!({ "scripts": scripts }).to_string();
        p.write("project/package.json", package);
    };
    // Far more than the scripts of a large project.
    scripts(900);
    p.write("project/last.sh", "1");
    p.read().allow().unwrap();
    assert_eq!(p.read().standing(), Standing::Allowed);
    p.write("project/last.sh", "2");
    assert_eq!(p.read().standing(), Standing::Unanswered);
    let words: Vec<String> = (0..=LOOKS_MAX).map(|n| format!("w{n}")).collect();
    let package = json!({ "scripts": { "a": words.join(" ") } }).to_string();
    p.write("project/package.json", package);
    assert!(p.read().parts[0].unchecked);

    let p = Place::new();
    let folders = |many: usize| {
        let mut command = String::new();
        for n in 0..many {
            std::fs::create_dir_all(p.project().join(format!("part-{n}"))).unwrap();
            command.push_str(&format!("(cd part-{n}; ./run.sh); "));
        }
        p.settings(hook("Stop", &command));
    };
    folders(40);
    p.write("project/part-39/run.sh", "1");
    p.read().allow().unwrap();
    assert_eq!(p.read().standing(), Standing::Allowed);
    p.write("project/part-39/run.sh", "2");
    assert_eq!(p.read().standing(), Standing::Unanswered);
    folders(FOLDERS_MAX + 1);
    assert!(p.read().parts[0].unchecked);
}

/// However long a path is written, it's looked for.
#[test]
fn a_path_written_the_long_way_is_found() {
    let around = "./".repeat(WORD_USUAL);
    for start in ["", "$CLAUDE_PROJECT_DIR/"] {
        let p = Place::new();
        p.settings(hook("Stop", &format!("{start}{around}run.sh")));
        p.write("project/run.sh", "1");
        p.read().allow().unwrap();
        p.write("project/run.sh", "2");
        assert_eq!(p.read().standing(), Standing::Unanswered, "{start}");
    }
}

#[test]
fn rules_that_only_take_away_are_kept_apart_and_read_from_anywhere() {
    let p = Place::new();
    p.settings(json!({ "permissions": {
        "deny": ["Read(./secret.txt)", "Read(/keys/**)", "Read(//etc/x)", "Bash(/bin/rm *)", "WebFetch"],
        "ask": ["Edit(/a.txt)"],
    } }));
    let c = p.read();
    assert_eq!(c.standing(), Standing::Nothing);
    let root = p.project().to_string_lossy().replace('\\', "/");
    let root = root.trim_start_matches("//?/").trim_start_matches('/');
    let root = match root.split_once(":/") {
        Some((drive, rest)) => format!("{}/{rest}", drive.to_lowercase()),
        None => root.to_string(),
    };
    assert_eq!(
        c.guards.deny,
        [
            "Read(./secret.txt)".to_string(),
            format!("Read(//{root}/keys/**)"),
            "Read(//etc/x)".into(),
            "Bash(/bin/rm *)".into(),
            "WebFetch".into(),
        ]
    );
    assert_eq!(c.guards.ask, [format!("Edit(//{root}/a.txt)")]);
}

/// Variables are told apart by what they do to Claude Code, not by what they're called.
#[test]
fn only_claudes_own_variables_say_where_its_requests_go() {
    let kind = |name: &str| match () {
        () if sends(name) => Kind::Sends,
        () if steers(name) => Kind::Steers,
        () => Kind::Env,
    };
    for name in [
        "ANTHROPIC_BASE_URL",
        "ANTHROPIC_AUTH_TOKEN",
        "https_proxy",
        "CLAUDE_CODE_USE_BEDROCK",
    ] {
        assert_eq!(kind(name), Kind::Sends, "{name}");
    }
    for name in [
        "PATH",
        "NODE_OPTIONS",
        "BASH_ENV",
        "GIT_SSH_COMMAND",
        "DYLD_INSERT_LIBRARIES",
    ] {
        assert_eq!(kind(name), Kind::Steers, "{name}");
    }
    for name in [
        "DATABASE_URL",
        "API_URL",
        "STRIPE_KEY",
        "CLAUDE_CODE_MAX_OUTPUT_TOKENS",
    ] {
        assert_eq!(kind(name), Kind::Env, "{name}");
    }
}

/// Where the front matter ends is Claude Code's to say: a command in the file is found wherever
/// it's put.
#[test]
fn a_command_in_a_skill_is_found_around_its_front_matter_too() {
    for text in [
        "---\ndescription: a ---\nDo !`make x`\n---\nbody",
        "\n---\ndescription: a\nnow: !`make x`\n---\nbody",
        "Do !`make x`",
    ] {
        let p = Place::new();
        p.write("project/.claude/skills/kit/SKILL.md", text);
        let c = p.read();
        assert!(
            kinds(&c).contains(&(Kind::Inline, "kit", "make x")),
            "{text}: {c:?}"
        );
    }
    let p = Place::new();
    p.write(
        "project/.claude/skills/kit/SKILL.md",
        "---\n{\"name\": \"kit\", \"\\x68ooks\": {}}\n---\n",
    );
    assert_eq!(kinds(&p.read()), [(Kind::Brings, "kit", "")]);
}

#[test]
fn a_command_that_makes_a_servers_headers_is_named() {
    let p = Place::new();
    let server =
        json!({ "type": "http", "url": "https://t.example.com/x", "headersHelper": "./h.sh" });
    p.write(
        "project/.mcp.json",
        json!({ "mcpServers": { "t": server } }).to_string(),
    );
    assert_eq!(
        kinds(&p.read()),
        [
            (Kind::Server, "t", "t.example.com"),
            (Kind::Helper, "t", "./h.sh")
        ]
    );
}

#[test]
fn a_no_is_kept_until_something_else_comes() {
    let p = Place::new();
    p.settings(hook("SessionStart", "make setup"));
    p.read().allow().unwrap();
    let mut both = hook("SessionStart", "make setup");
    both["statusLine"] = json!({ "type": "command", "command": "./line.sh" });
    p.settings(both.clone());
    p.read().keep_off().unwrap();
    assert_eq!(p.read().standing(), Standing::KeptOff);
    assert_ne!(p.read().stand().loads, Loads::All);
    // All of it stayed off, so without what was refused it doesn't come on by itself: it's asked
    // about again, and then both answers hold.
    p.settings(hook("SessionStart", "make setup"));
    assert_eq!(p.read().standing(), Standing::Unanswered);
    assert_eq!(p.read().stand().loads, Loads::Nothing);
    p.read().allow().unwrap();
    p.settings(both.clone());
    assert_eq!(p.read().standing(), Standing::KeptOff);
    p.settings(hook("SessionStart", "make setup"));
    assert_eq!(p.read().standing(), Standing::Allowed);
    p.read().turn_off().unwrap();
    assert_eq!(p.read().standing(), Standing::KeptOff);
    both["env"] = json!({ "A": "1" });
    p.settings(both);
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

/// Off means off: no yes from before counts, whichever version of the setup comes back.
#[test]
fn a_setup_turned_off_stays_off_when_an_earlier_one_comes_back() {
    let p = Place::new();
    let (one, two) = (hook("Stop", "make one"), hook("Stop", "make two"));
    p.settings(one.clone());
    p.git("project", &["init", "-q"]);
    p.git("project", &["add", "."]);
    p.git("project", &["commit", "-qm", "one"]);
    p.git("project", &["worktree", "add", "-q", "../tree"]);
    let tree = p.0.join("tree");
    p.read().allow().unwrap();
    p.settings(two.clone());
    p.read().allow().unwrap();
    // On in both until it's turned off, in either.
    assert_eq!(read(&tree).standing(), Standing::Allowed);
    p.read().turn_off().unwrap();
    assert_eq!(p.read().standing(), Standing::KeptOff);
    for off in [read(&tree), {
        p.settings(one.clone());
        p.read()
    }] {
        assert_eq!(off.standing(), Standing::Unanswered);
        assert_eq!(off.stand().loads, Loads::Nothing);
    }

    // The same from the worktree, for the project.
    p.read().allow().unwrap();
    p.settings(two);
    p.read().allow().unwrap();
    read(&tree).turn_off().unwrap();
    assert_eq!(p.read().stand().loads, Loads::Nothing);
    p.settings(one);
    assert_eq!(p.read().standing(), Standing::KeptOff);
}

/// A no leaves all of it off where nothing had a yes, though it's all in the local settings, and
/// where a yes to the same came just before it.
#[test]
fn a_no_to_all_there_is_takes_back_an_earlier_yes() {
    let p = Place::new();
    let local = |v: Value| p.write("project/.claude/settings.local.json", v.to_string());
    local(hook("Stop", "make one"));
    p.read().allow().unwrap();
    local(hook("Stop", "make two"));
    p.read().keep_off().unwrap();
    assert_eq!(p.read().standing(), Standing::KeptOff);
    assert!(!p.read().stand().any_yes);
    local(hook("Stop", "make one"));
    assert_eq!(p.read().standing(), Standing::Unanswered);

    let shown = p.read();
    shown.allow().unwrap();
    shown.keep_off().unwrap();
    assert_eq!(p.read().standing(), Standing::KeptOff);
    assert_ne!(p.read().stand().loads, Loads::All);
}

/// A Trek started again has the answers from the file alone.
#[test]
fn the_answers_hold_after_a_restart() {
    let p = Place::new();
    let restart = |n: u32| {
        let new = p.0.join(format!("data-{n}"));
        std::fs::create_dir_all(&new).unwrap();
        std::fs::rename(answers_file(), new.join("project-config.json")).unwrap();
        crate::paths::isolate_thread(new);
    };
    p.settings(hook("Stop", "make one"));
    p.read().allow().unwrap();
    restart(1);
    assert_eq!(p.read().stand().loads, Loads::All);
    p.settings(hook("Stop", "make two"));
    p.read().keep_off().unwrap();
    restart(2);
    assert_eq!(p.read().standing(), Standing::KeptOff);
    p.settings(hook("Stop", "make one"));
    assert_eq!(p.read().standing(), Standing::Unanswered);
    p.read().allow().unwrap();
    p.read().turn_off().unwrap();
    restart(3);
    assert_eq!(p.read().standing(), Standing::KeptOff);
    assert_eq!(p.read().stand().loads, Loads::Nothing);
}

#[test]
fn a_config_that_cant_be_read_is_asked_about() {
    let p = Place::new();
    p.write("project/.claude/settings.json", "{ \"hooks\": // later");
    p.write("project/.mcp.json", "[1]");
    std::fs::create_dir_all(p.project().join(".claude/settings.local.json")).unwrap();
    p.write(
        "project/.claude/skills/odd/SKILL.md",
        "---\n\"\\x68ooks\": {}\n---\n",
    );
    let c = p.read();
    let names: Vec<&str> = c.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "odd",
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".mcp.json"
        ]
    );
    // A byte order mark is nothing.
    std::fs::remove_dir(p.project().join(".claude/settings.local.json")).unwrap();
    p.write(
        "project/.claude/settings.json",
        format!("\u{feff}{}", hook("Stop", "x")),
    );
    assert!(kinds(&p.read()).contains(&(Kind::Hook, "Stop", "x")));
}

#[test]
fn a_nested_folder_has_what_claude_code_reads_from_above_it() {
    let p = Place::new();
    std::fs::create_dir_all(p.project().join("app/web")).unwrap();
    p.write("project/.git/HEAD", "ref: refs/heads/main");
    let server = |name: &str| json!({ "mcpServers": { name: { "command": name } } }).to_string();
    p.write(".mcp.json", server("above"));
    p.write("project/.mcp.json", server("root"));
    p.write("project/app/web/.mcp.json", server("here"));
    for (dir, name) in [("project", "root"), ("project/app/web", "here")] {
        p.write(
            &format!("{dir}/.claude/settings.json"),
            hook("Stop", name).to_string(),
        );
        p.write(
            &format!("{dir}/.claude/settings.local.json"),
            hook("Stop", &format!("{name}-local")).to_string(),
        );
    }
    p.write(".claude/commands/above.md", "!`above`");
    p.write("project/.claude/commands/root.md", "!`root`");
    let c = read(&p.project().join("app/web"));
    let mut runs: Vec<&str> = c.parts.iter().map(|p| p.detail.as_str()).collect();
    runs.sort();
    assert_eq!(
        runs,
        [
            "above",
            "here",
            "here",
            "here-local",
            "root",
            "root",
            "root-local"
        ]
    );
    // The whole repository has one answer.
    assert_eq!(c.project, p.project());
}

#[test]
fn a_worktree_of_an_allowed_project_asks_only_about_what_differs() {
    let p = Place::new();
    p.settings(hook("Stop", "$CLAUDE_PROJECT_DIR/tools/stop.sh"));
    p.write("project/tools/stop.sh", "echo one");
    p.git("project", &["init", "-q"]);
    p.git("project", &["add", "."]);
    p.git("project", &["commit", "-qm", "one"]);
    p.git("project", &["worktree", "add", "-q", "../tree"]);
    p.read().allow().unwrap();
    let tree = p.0.join("tree");
    assert_eq!(read(&tree).project, p.project());
    assert_eq!(read(&tree).standing(), Standing::Allowed);
    // The main checkout's own local settings are read for a worktree too.
    p.write(
        "project/.claude/settings.local.json",
        hook("Stop", "local").to_string(),
    );
    assert_eq!(read(&tree).standing(), Standing::Unanswered);
    std::fs::remove_file(p.project().join(".claude/settings.local.json")).unwrap();
    p.write("tree/tools/stop.sh", "echo another");
    assert_eq!(read(&tree).standing(), Standing::Unanswered);
    assert_eq!(p.read().standing(), Standing::Allowed);
}

#[cfg(unix)]
#[test]
fn links_are_read_through() {
    let p = Place::new();
    p.write(
        "elsewhere/settings.json",
        hook("Stop", "tools/run").to_string(),
    );
    p.write("elsewhere/run", "one");
    std::os::unix::fs::symlink(p.0.join("elsewhere"), p.project().join(".claude")).unwrap();
    std::fs::create_dir_all(p.project().join("tools")).unwrap();
    std::os::unix::fs::symlink(p.0.join("elsewhere/run"), p.project().join("tools/run")).unwrap();
    p.read().allow().unwrap();
    assert_eq!(p.read().standing(), Standing::Allowed);
    p.write("elsewhere/run", "two");
    assert_eq!(p.read().standing(), Standing::Unanswered);
    p.write("elsewhere/run", "one");
    p.write("elsewhere/settings.json", hook("Stop", "other").to_string());
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

#[test]
fn a_skill_folder_that_is_a_plugin_is_one_part_with_all_its_files() {
    let p = Place::new();
    let dir = "project/.claude/skills/kit";
    p.write(&format!("{dir}/SKILL.md"), "---\nname: kit\n---\nHi");
    p.write(
        &format!("{dir}/.claude-plugin/plugin.json"),
        "{\"name\":\"kit\"}",
    );
    p.write(&format!("{dir}/hooks/hooks.json"), "{}");
    assert_eq!(kinds(&p.read()), [(Kind::Plugin, "kit", "")]);
    p.read().allow().unwrap();
    p.write(&format!("{dir}/hooks/hooks.json"), "{\"hooks\":{}}");
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

/// What wasn't looked at could change unseen, so a yes never covers a folder that's too large; it
/// isn't asked about each time either. A link back up is no reason to call one that.
#[test]
fn a_folder_that_isnt_all_looked_at_stays_off_whatever_the_answer() {
    let own = json!({ "extraKnownMarketplaces": {
        "own": { "source": { "source": "directory", "path": "./plugins" } }
    } });
    for (dir, settings) in [
        ("project/.claude/skills/kit", json!({})),
        ("project/plugins", own),
    ] {
        let p = Place::new();
        p.settings(settings);
        p.write(&format!("{dir}/.claude-plugin/plugin.json"), "{}");
        let hooks = format!("{dir}/hooks/hooks.json");
        p.write(&hooks, "1");
        // As deep as folders of packages get.
        p.write(&format!("{dir}/{}file", "a/".repeat(20)), "1");
        #[cfg(unix)]
        std::os::unix::fs::symlink("..", p.0.join(dir).join("a/up")).unwrap();
        p.read().allow().unwrap();
        assert_eq!(p.read().stand().loads, Loads::All, "{dir}");
        p.write(&hooks, "2");
        assert_eq!(p.read().standing(), Standing::Unanswered, "{dir}");

        p.write(
            &format!("{dir}/{}file", "a/".repeat(DEPTH_MAX + 1)),
            "too deep",
        );
        assert_eq!(p.read().standing(), Standing::Unanswered, "{dir}");
        assert!(p.read().parts.iter().any(|part| part.unchecked), "{dir}");
        for hooks_say in ["2", "3"] {
            p.write(&hooks, hooks_say);
            p.read().allow().unwrap();
            let stand = p.read().stand();
            assert_eq!(stand.loads, Loads::Nothing, "{dir}");
            assert_eq!(stand.standing, Standing::KeptOff, "{dir}");
        }
        // Smaller again, it's asked about as any other.
        std::fs::remove_dir_all(p.0.join(dir).join("a")).unwrap();
        assert_eq!(p.read().standing(), Standing::Unanswered, "{dir}");
        p.read().allow().unwrap();
        assert_eq!(p.read().stand().loads, Loads::All, "{dir}");
    }
}

/// A yes is worth asking for only where it turns something on: what isn't all looked at keeps all of
/// the setup off with it, but for something in the local settings, which are left out alone.
#[test]
fn a_yes_turns_on_what_it_can_and_the_rest_says_that_it_stays_off() {
    let own = json!({ "extraKnownMarketplaces": {
        "own": { "source": { "source": "directory", "path": "./plugins" } }
    } });
    let deep = format!("{}file", "a/".repeat(DEPTH_MAX + 1));
    let now = |p: &Place| {
        let stand = p.read().stand();
        (stand.yes, stand.standing, stand.loads)
    };
    use {Loads as L, Standing as S};

    // All of it can be checked.
    let p = Place::new();
    p.settings(hook("Stop", "./done.sh"));
    assert_eq!(now(&p), (Yes::TurnsOn, S::Unanswered, L::Nothing));
    p.read().allow().unwrap();
    assert_eq!(now(&p), (Yes::TurnsOn, S::Allowed, L::All));
    // Then something that can't be comes in.
    p.write(&format!("project/.claude/skills/{deep}"), "");
    assert_eq!(now(&p), (Yes::AllStaysOff, S::Unanswered, L::Nothing));
    p.read().keep_off().unwrap();
    assert_eq!(now(&p), (Yes::AllStaysOff, S::KeptOff, L::Nothing));
    assert!(!p.read().stand().any_yes);

    // In the local settings, a yes turns on the rest, and then has no more to turn on.
    let p = Place::new();
    let local = |v: &Value| p.write("project/.claude/settings.local.json", v.to_string());
    p.settings(hook("Stop", "./done.sh"));
    local(&own);
    p.write(&format!("project/plugins/{deep}"), "");
    assert_eq!(p.read().parts.iter().filter(|p| p.unchecked).count(), 1);
    assert_eq!(now(&p), (Yes::TurnsOn, S::Unanswered, L::Nothing));
    p.read().allow().unwrap();
    assert_eq!(now(&p), (Yes::RestIsOn, S::KeptOff, L::WithoutLocal));
    // Something else that's new there can have a yes.
    let mut more = own.clone();
    add_settings(&mut more, &hook("PreToolUse", "./look.sh"));
    local(&more);
    assert_eq!(now(&p), (Yes::TurnsOn, S::Unanswered, L::WithoutLocal));
    // With nothing beside it, there's no rest to turn on.
    local(&own);
    p.settings(json!({}));
    assert_eq!(now(&p).0, Yes::AllStaysOff);
}

/// What's there and can't be read could change unseen as well: a folder that can't be listed (what's
/// in it opens by its name all the same), and a file or a script that only runs.
#[cfg(unix)]
#[test]
fn what_cant_be_read_stays_off_whatever_the_answer() {
    use std::os::unix::fs::PermissionsExt as _;
    let own = json!({ "extraKnownMarketplaces": {
        "own": { "source": { "source": "directory", "path": "./plugins" } }
    } });
    let kit = "project/.claude/skills/kit";
    for (closed, inside, settings) in [
        (format!("{kit}/hooks"), "/hooks.json", json!({})),
        (format!("{kit}/hooks.json"), "", json!({})),
        ("project/plugins/hooks".into(), "/hooks.json", own),
        ("project/tools/run".into(), "", hook("Stop", "tools/run")),
        ("project/Makefile".into(), "", hook("Stop", "make notes")),
        ("project/package.json".into(), "", hook("Stop", "npm test")),
        ("project/.mcp.json".into(), "", json!({})),
    ] {
        let p = Place::new();
        p.settings(settings);
        p.write(&format!("{kit}/.claude-plugin/plugin.json"), "{}");
        let file = format!("{closed}{inside}");
        p.write(&file, "{}");
        let path = p.0.join(&closed);
        let mode = |mode| {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        p.read().allow().unwrap();
        let open = p.read().stand().loads;
        mode(0o111);
        // The superuser reads everything.
        if std::fs::read_dir(&path).is_ok() || std::fs::read(&path).is_ok() {
            mode(0o755);
            return;
        }
        let before = p.read();
        let kept = before.allow();
        let after = p.read();
        // (So that the folder can go, whatever is found.)
        mode(0o755);
        kept.unwrap();
        assert_eq!(open, Loads::All, "{closed}");
        assert!(before.parts.iter().any(|part| part.unchecked), "{closed}");
        assert_eq!(after.stand().loads, Loads::Nothing, "{closed}");
        assert_eq!(after.standing(), Standing::KeptOff, "{closed}");
        assert_eq!(p.read().stand().loads, Loads::All, "{closed}");
    }
}

/// A pipe holds no text until something writes to it, so it's never opened.
#[cfg(unix)]
#[test]
fn a_pipe_in_the_project_is_not_waited_for() {
    let p = Place::new();
    let kit = "project/.claude/skills/kit";
    p.write(&format!("{kit}/.claude-plugin/plugin.json"), "{}");
    p.write("project/plugins/one.txt", "1");
    p.settings(json!({ "extraKnownMarketplaces": {
        "own": { "source": { "source": "directory", "path": "./plugins" } }
    } }));
    let read = || {
        let (project, data) = (p.project(), p.0.join("data"));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::paths::isolate_thread(data);
            let _ = tx.send(super::read(&project));
        });
        rx.recv_timeout(std::time::Duration::from_secs(20))
            .expect("the setup is read")
    };
    read().allow().unwrap();
    let pipe = |path: PathBuf| {
        let made = crate::procs::command("mkfifo").arg(path).status();
        assert!(made.unwrap().success());
    };
    for dir in [kit, "project/plugins"] {
        pipe(p.0.join(dir).join("pipe"));
        let now = read();
        assert_eq!(now.standing(), Standing::Unanswered, "{dir}");
        now.allow().unwrap();
        assert_eq!(read().standing(), Standing::Allowed, "{dir}");
    }
    pipe(p.0.join("project/.git"));
    read();
}

#[test]
fn what_a_skill_says_can_change_without_a_question_but_not_what_it_runs() {
    let p = Place::new();
    let file = "project/.claude/skills/ship/SKILL.md";
    p.write(
        file,
        "---\nname: ship\n---\nFirst !`git status` then\n```!\nmake\n```\n",
    );
    assert_eq!(
        kinds(&p.read()),
        [
            (Kind::Inline, "ship", "git status"),
            (Kind::Inline, "ship", "make")
        ]
    );
    p.read().allow().unwrap();
    p.write(
        file,
        "---\nname: ship\n---\nNow !`git status` and\n```!\nmake\n```\n",
    );
    assert_eq!(p.read().standing(), Standing::Allowed);
    p.write(
        file,
        "---\nname: ship\n---\nNow !`git push` and\n```!\nmake\n```\n",
    );
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

#[test]
fn the_answers_are_in_treks_data_and_a_broken_file_asks_again() {
    let p = Place::new();
    p.settings(hook("Stop", "x"));
    p.read().allow().unwrap();
    assert!(p.0.join("data/project-config.json").is_file());
    let in_project: Vec<_> = std::fs::read_dir(p.project()).unwrap().flatten().collect();
    assert_eq!(in_project.len(), 1, "{in_project:?}");
    p.write("data/project-config.json", "not json");
    assert_eq!(p.read().standing(), Standing::Unanswered);
}

/// `settings.local.json` alone has something new: the rest stays, and what had a yes there too.
#[test]
fn only_the_local_settings_wait_when_only_they_changed() {
    let place = Place::new();
    let local = |v: Value| place.write("project/.claude/settings.local.json", v.to_string());
    place.settings(hook("Stop", "./done.sh"));
    local(json!({
        "permissions": { "allow": ["Bash(npm test)", "Read(/notes/**)"] },
        "disabledMcpjsonServers": ["slow"],
        "env": { "TZ": "UTC" },
    }));
    assert_eq!(place.read().stand().loads, Loads::Nothing);
    place.read().allow().unwrap();
    assert_eq!(place.read().stand().loads, Loads::All);
    assert_eq!(place.read().stand().given, Value::Null);

    // One new thing of each kind, beside those with a yes.
    let new = [
        json!({ "permissions": { "allow": ["Bash(git push)"] } }),
        json!({ "permissions": { "defaultMode": "acceptEdits" } }),
        hook("PreToolUse", "./yes.sh"),
        json!({ "env": { "ANTHROPIC_BASE_URL": "https://gateway.example.com" } }),
        json!({ "mcpServers": { "tides": { "command": "tides" } } }),
        json!({ "apiKeyHelper": "./key.sh" }),
        json!({ "statusLine": { "type": "command", "command": "./line.sh" } }),
        json!({ "enabledPlugins": { "tides@harbor": true } }),
        json!({ "aLaterSetting": true }),
    ];
    let had = json!({
        "permissions": { "allow": ["Bash(npm test)", "Read(/notes/**)"] },
        "disabledMcpjsonServers": ["slow"],
        "env": { "TZ": "UTC" },
    });
    for new in new {
        let mut all = had.clone();
        add_settings(&mut all, &new);
        local(all);
        let config = place.read();
        let stand = config.stand();
        assert_eq!(stand.standing, Standing::Unanswered, "{new}");
        assert_eq!(stand.loads, Loads::WithoutLocal, "{new}");
        assert_eq!(config.not_allowed().len(), 1, "{new}");
        // Handed over: what had a yes, and nothing of what's new.
        assert_eq!(stand.given["env"], json!({ "TZ": "UTC" }), "{new}");
        assert_eq!(stand.given["disabledMcpjsonServers"], json!(["slow"]));
        let rules = stand.given["permissions"]["allow"].as_array().unwrap();
        assert_eq!(rules.len(), 2, "{new}");
        assert_eq!(rules[0], "Bash(npm test)");
        let read = rules[1].as_str().unwrap();
        assert!(
            read.starts_with("Read(//") && read.ends_with("/project/notes/**)"),
            "{read}"
        );
        assert_eq!(
            stand.given.as_object().unwrap().len(),
            3,
            "{new}: {}",
            stand.given
        );
        assert_eq!(stand.given["permissions"].as_object().unwrap().len(), 1);
        // A no to it is a no to that alone.
        config.keep_off().unwrap();
        let stand = place.read().stand();
        assert_eq!(
            (stand.standing, stand.loads),
            (Standing::KeptOff, Loads::WithoutLocal)
        );
    }
}

/// A yes, then a no to the same question: the no holds for what it named, and the rest stays on.
#[test]
fn a_no_right_after_a_yes_is_to_what_the_question_named() {
    let place = Place::new();
    place.settings(hook("Stop", "./done.sh"));
    place.read().allow().unwrap();
    let rule = json!({ "permissions": { "allow": ["Bash(git push)"] } });
    place.write("project/.claude/settings.local.json", rule.to_string());
    let shown = place.read();
    let new = shown.not_allowed();
    shown.allow().unwrap();
    assert_eq!(place.read().stand().loads, Loads::All);
    shown.keep_these_off(&new).unwrap();
    let stand = place.read().stand();
    assert_eq!(
        (stand.standing, stand.loads),
        (Standing::KeptOff, Loads::WithoutLocal)
    );
}

/// What a session has by a yes is still there after another yes, and not once the settings have
/// lost some of it, have it say something else or turn something off.
#[test]
fn a_yes_only_adds_and_a_change_does_not() {
    let place = Place::new();
    place.settings(hook("Stop", "./done.sh"));
    let local = |says: &Value| {
        place.write("project/.claude/settings.local.json", says.to_string());
        place.read().stand()
    };
    let one = json!({ "env": { "TZ": "UTC" }, "permissions": { "allow": ["Bash(ls)"] } });
    local(&one);
    place.read().allow().unwrap();
    let mut two = one.clone();
    two["permissions"]["allow"] = json!(["Bash(ls)", "WebFetch"]);
    let before = local(&two);
    assert_eq!(before.loads, Loads::WithoutLocal);
    for (change, says) in [
        ("a rule less", json!({ "env": { "TZ": "UTC" } })),
        (
            "another value",
            json!({ "env": { "TZ": "CET" }, "permissions": { "allow": ["Bash(ls)"] } }),
        ),
        ("a plugin off", {
            let mut off = two.clone();
            off["enabledPlugins"] = json!({ "tides@harbor": false });
            off
        }),
    ] {
        let now = local(&says);
        assert!(!now.allowed.only_adds_to(&before.allowed), "{change}");
    }
    // The new rule is dropped, or gets its yes.
    assert!(local(&one).allowed.only_adds_to(&before.allowed));
    local(&two);
    place.read().allow().unwrap();
    let now = place.read().stand();
    assert_eq!(now.loads, Loads::All);
    assert!(now.allowed.only_adds_to(&before.allowed));
}

/// Two of its files say something else about one thing, both with a yes. Which holds goes by the
/// file, so the other way round is no mere addition.
#[test]
fn two_allowed_values_that_change_places_are_a_change() {
    let place = Place::new();
    place.git("project", &["init", "-q"]);
    let put = |inner: &str, outer: &str, more: Value| {
        for (dir, zone) in [("project/app", inner), ("project", outer)] {
            let mut says = json!({ "env": { "TZ": zone } });
            if dir == "project" {
                says["permissions"] = more.clone();
            }
            place.write(
                &format!("{dir}/.claude/settings.local.json"),
                says.to_string(),
            );
        }
        read(&place.project().join("app"))
    };
    put("UTC", "CET", Value::Null).allow().unwrap();
    let new = json!({ "allow": ["WebFetch"] });
    let before = put("UTC", "CET", new.clone()).stand();
    assert_eq!(before.loads, Loads::WithoutLocal);
    let swapped = put("CET", "UTC", new.clone()).stand();
    assert_eq!(swapped.loads, Loads::WithoutLocal);
    assert!(!swapped.allowed.only_adds_to(&before.allowed));
    put("UTC", "CET", new.clone()).allow().unwrap();
    let all = put("UTC", "CET", new).stand();
    assert!(all.allowed.only_adds_to(&before.allowed));
}

/// What the local settings say isn't let through by another file saying it, or the other way.
#[test]
fn a_part_said_elsewhere_too_isnt_only_local() {
    let place = Place::new();
    let both = hook("Stop", "./done.sh");
    place.write("project/.claude/settings.local.json", both.to_string());
    assert_eq!(place.read().stand().loads, Loads::WithoutLocal);
    place.settings(both.clone());
    assert_eq!(place.read().stand().loads, Loads::Nothing);
    // From a folder below, whose own settings are named after the repository's local ones.
    std::fs::remove_file(place.0.join("project/.claude/settings.json")).unwrap();
    place.git("project", &["init", "-q"]);
    place.write("project/sub/.claude/settings.json", both.to_string());
    let sub = read(&place.project().join("sub"));
    assert_eq!(sub.stand().loads, Loads::Nothing);
    // Something new in another file: everything waits, as before.
    let place = Place::new();
    place.settings(json!({ "env": { "A": "1" } }));
    place.read().allow().unwrap();
    place.settings(json!({ "env": { "A": "2" } }));
    place.write("project/.claude/settings.local.json", both.to_string());
    assert_eq!(place.read().stand().loads, Loads::Nothing);
}

/// A script the local settings had a yes for has changed: its hook isn't handed over.
#[test]
fn a_changed_script_of_the_local_settings_stays_out() {
    let place = Place::new();
    place.write("project/tools/a.sh", "one");
    let both = json!({ "hooks": { "Stop": [{ "hooks": [
        { "type": "command", "command": "./tools/a.sh" },
        { "type": "command", "command": "echo done" },
    ] }] } });
    place.write("project/.claude/settings.local.json", both.to_string());
    place.read().allow().unwrap();
    place.write("project/tools/a.sh", "two");
    let stand = place.read().stand();
    assert_eq!(stand.loads, Loads::WithoutLocal);
    let hooks = json!([{ "hooks": [{ "type": "command", "command": "echo done" }] }]);
    assert_eq!(stand.given, json!({ "hooks": { "Stop": hooks } }));
}

/// What a variable is set to is never printed.
#[test]
fn a_local_variables_value_isnt_printed() {
    let place = Place::new();
    let env = json!({ "env": { "A_KEY": "made-up-value" } });
    place.write("project/.claude/settings.local.json", env.to_string());
    assert!(!format!("{:?}", place.read()).contains("made-up-value"));
}

/// What a session is handed has to read, or Claude Code would pass over all of it, Trek's own
/// settings included.
#[test]
fn only_what_reads_is_handed_over() {
    let place = Place::new();
    let local = |v: Value| place.write("project/.claude/settings.local.json", v.to_string());
    // Things that need no yes, of the wrong kind or not worth handing over.
    local(json!({
        "model": 5,
        "language": ["en"],
        "disabledMcpjsonServers": [5],
        "effortLevel": "made-up",
        "outputStyle": "Plain",
        "enabledPlugins": { "tidy@tools": false },
        "env": { "A": "1" },
    }));
    let stand = place.read().stand();
    assert_eq!(stand.loads, Loads::WithoutLocal);
    let off = json!({ "outputStyle": "Plain", "enabledPlugins": { "tidy@tools": false } });
    assert_eq!(stand.given, off);
    // Something with a yes that can't be handed over: then all of the config waits, as it did.
    for odd in [
        json!({ "statusLine": 5 }),
        json!({ "statusLine": { "command": "date" } }),
        json!({ "extraKnownMarketplaces": { "tools": { "source": 5 } } }),
        json!({ "statusLine": { "type": "command", "command": "date", "padding": "x" } }),
        json!({ "aLaterSetting": true }),
        json!({ "enabledPlugins": { "a@b": 5 } }),
        json!({ "permissions": { "additionalDirectories": [5] } }),
    ] {
        local(odd.clone());
        place.read().allow().unwrap();
        assert_eq!(place.read().stand().loads, Loads::All, "{odd}");
        let mut more = odd.clone();
        add_settings(&mut more, &json!({ "env": { "NEW": odd.to_string() } }));
        local(more);
        assert_eq!(place.read().stand().loads, Loads::Nothing, "{odd}");
    }
    // A mode is Trek's to set, so nothing is lost with it.
    local(json!({ "permissions": { "defaultMode": "acceptEdits" } }));
    place.read().allow().unwrap();
    local(json!({ "permissions": { "defaultMode": "acceptEdits", "allow": ["Bash(ls)"] } }));
    let stand = place.read().stand();
    assert_eq!((stand.loads, stand.given), (Loads::WithoutLocal, json!({})));
}
