//! The catalog's checks (docs/LOCALIZATION.md, "The checks"): every message parses, every key the
//! code asks for is in English with the arguments it names, a translation has the placeholders
//! English has and no keys English lacks, a listed language is complete, and names and key glyphs
//! come through a translation as they are.

use fluent_syntax::ast;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A message's placeholders and the terms it uses, as the checks compare them.
#[derive(Debug, Default, Clone, PartialEq)]
struct Shape {
    variables: BTreeSet<String>,
    terms: BTreeSet<String>,
    /// The other messages it names (`{ settings-page-models }`).
    messages: BTreeSet<String>,
    text: String,
}

/// Every message (and term, as `-name`) in a language: its key, file and shape.
fn messages(code: &str) -> (BTreeMap<String, (String, Shape)>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut problems = vec![];
    for (lang, file, text) in trek_i18n::FILES.iter().filter(|(l, _, _)| *l == code) {
        let resource = match fluent_syntax::parser::parse(*text) {
            Ok(r) => r,
            Err((r, errors)) => {
                for e in errors {
                    let line = text.get(..e.pos.start).map_or(0, |s| s.lines().count());
                    problems.push(format!("{lang}/{file}:{line}: {:?}", e.kind));
                }
                r
            }
        };
        // The platform files repeat the same terms once each: the Mac's speaks for them here, and
        // `platform_files_agree` compares the rest.
        if file.starts_with("os-") && *file != "os-mac.ftl" {
            continue;
        }
        for entry in resource.body {
            let (id, value, attributes, is_term) = match entry {
                ast::Entry::Message(m) => (m.id.name.to_string(), m.value, m.attributes, false),
                ast::Entry::Term(t) => {
                    (format!("-{}", t.id.name), Some(t.value), t.attributes, true)
                }
                _ => continue,
            };
            let mut shape = Shape::default();
            if let Some(p) = &value {
                walk_pattern(p, &mut shape);
            }
            if !is_term && !attributes.is_empty() {
                problems.push(format!(
                    "{lang}/{file}: {id} has attributes; Trek reads values only"
                ));
            }
            for a in &attributes {
                walk_pattern(&a.value, &mut shape);
            }
            if value.is_none() && !is_term {
                problems.push(format!("{lang}/{file}: {id} has no value"));
            }
            if out.insert(id.clone(), (file.to_string(), shape)).is_some() {
                problems.push(format!("{lang}/{file}: {id} is there twice"));
            }
        }
    }
    (out, problems)
}

fn walk_pattern(p: &ast::Pattern<&str>, shape: &mut Shape) {
    for e in &p.elements {
        match e {
            ast::PatternElement::TextElement { value } => shape.text.push_str(value),
            ast::PatternElement::Placeable { expression } => walk_expression(expression, shape),
        }
    }
}

fn walk_expression(e: &ast::Expression<&str>, shape: &mut Shape) {
    match e {
        ast::Expression::Select { selector, variants } => {
            walk_inline(selector, shape);
            for v in variants {
                walk_pattern(&v.value, shape);
            }
        }
        ast::Expression::Inline(i) => walk_inline(i, shape),
    }
}

fn walk_inline(i: &ast::InlineExpression<&str>, shape: &mut Shape) {
    match i {
        ast::InlineExpression::VariableReference { id } => {
            shape.variables.insert(id.name.to_string());
        }
        ast::InlineExpression::TermReference {
            id,
            attribute,
            arguments,
        } => {
            // A term's attribute only picks a variant (`-os.kind`): a language that needs no such
            // choice leaves it out. A term's value is a word the text shows.
            if attribute.is_none() {
                shape.terms.insert(format!("-{}", id.name));
            }
            if let Some(args) = arguments {
                for a in &args.positional {
                    walk_inline(a, shape);
                }
            }
        }
        ast::InlineExpression::FunctionReference { arguments, .. } => {
            for a in &arguments.positional {
                walk_inline(a, shape);
            }
            for a in &arguments.named {
                walk_inline(&a.value, shape);
            }
        }
        ast::InlineExpression::MessageReference { id, .. } => {
            shape.messages.insert(id.name.to_string());
        }
        ast::InlineExpression::Placeable { expression } => walk_expression(expression, shape),
        ast::InlineExpression::StringLiteral { value } => shape.text.push_str(value),
        _ => {}
    }
}

fn languages_with_catalogs() -> Vec<&'static str> {
    trek_i18n::LANGUAGES
        .iter()
        .map(|l| l.code)
        .filter(|c| trek_i18n::has_catalog(c))
        .collect()
}

#[test]
fn every_file_parses() {
    let mut problems = vec![];
    for code in languages_with_catalogs() {
        problems.extend(messages(code).1);
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// Every language's folder is one Trek knows, and English has a catalog.
#[test]
fn every_folder_is_a_language() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        if entry.path().is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(
                trek_i18n::LANGUAGES.iter().any(|l| l.code == name),
                "locales/{name} isn't in LANGUAGES"
            );
        }
    }
    assert!(trek_i18n::has_catalog("en"));
}

/// A translation has no key English lacks, and each of its messages has English's placeholders
/// and terms: no more (it would show `{ $name }` unfilled) and no fewer (a fact left out).
#[test]
fn translations_match_english() {
    let (english, _) = messages("en");
    let mut problems = vec![];
    for code in languages_with_catalogs().into_iter().filter(|c| *c != "en") {
        let (theirs, _) = messages(code);
        for (key, (file, shape)) in &theirs {
            let Some((_, en)) = english.get(key) else {
                problems.push(format!("{code}/{file}: {key} isn't in English"));
                continue;
            };
            // A term's own parameters (a case: `-this-computer(case: "dat")`) are the language's.
            if !key.starts_with('-') && shape.variables != en.variables {
                problems.push(format!(
                    "{code}/{file}: {key} has {:?}, English has {:?}",
                    shape.variables, en.variables
                ));
            }
            // A term in English is a platform's own word ("this Mac"): a translation needs it too,
            // though it may use more (a case of its own).
            if !key.starts_with('-') && !en.terms.is_subset(&shape.terms) {
                problems.push(format!(
                    "{code}/{file}: {key} uses {:?}, English uses {:?}",
                    shape.terms, en.terms
                ));
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// A message or term another one names is in the same language: nothing stands in for it there, and
/// the user would read its key.
#[test]
fn what_a_message_names_is_in_its_language() {
    let mut problems = vec![];
    for code in languages_with_catalogs() {
        let (all, _) = messages(code);
        for (key, (file, shape)) in &all {
            for named in shape.messages.iter().chain(&shape.terms) {
                if !all.contains_key(named) {
                    problems.push(format!(
                        "{code}/{file}: {key} names {named}, which isn't there"
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// The platform files of a language have the same terms and term attributes (`-os.kind`), so a
/// message reads on every platform.
#[test]
fn platform_files_agree() {
    let mut problems = vec![];
    for code in languages_with_catalogs() {
        let mut seen: Vec<(&str, BTreeSet<String>)> = vec![];
        for (_, file, text) in trek_i18n::FILES
            .iter()
            .filter(|(l, f, _)| *l == code && f.starts_with("os-"))
        {
            let resource = fluent_syntax::parser::parse(*text).unwrap_or_else(|(r, _)| r);
            let terms = resource
                .body
                .iter()
                .flat_map(|e| match e {
                    ast::Entry::Term(t) => {
                        let name = t.id.name.to_string();
                        let attributes =
                            t.attributes.iter().map(|a| format!("{name}.{}", a.id.name));
                        std::iter::once(name.clone())
                            .chain(attributes)
                            .collect::<Vec<_>>()
                    }
                    _ => vec![],
                })
                .collect();
            seen.push((file, terms));
        }
        if seen.is_empty() {
            continue;
        }
        if seen.len() != 3 {
            problems.push(format!("{code}: {} platform files, not 3", seen.len()));
        }
        for (file, terms) in &seen[1..] {
            if *terms != seen[0].1 {
                problems.push(format!(
                    "{code}/{file}: {terms:?}, {}: {:?}",
                    seen[0].0, seen[0].1
                ));
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// Only English is ready while a main screen still has words outside the catalog: another
/// language would otherwise turn a system set to it into a mostly English Trek.
#[test]
fn no_language_but_english_is_ready_until_every_main_screen_is_in_the_catalog() {
    let missing: Vec<_> = trek_i18n::SCREENS
        .iter()
        .filter(|s| !s.in_catalog)
        .map(|s| s.name)
        .collect();
    if missing.is_empty() {
        return;
    }
    let ready: Vec<_> = trek_i18n::LANGUAGES
        .iter()
        .filter(|l| l.ready && l.code != "en")
        .map(|l| l.code)
        .collect();
    assert!(
        ready.is_empty(),
        "{ready:?} ready, but these screens aren't in the catalog yet: {missing:?}"
    );
}

/// A language the picker lists has every key English has.
#[test]
fn listed_languages_are_complete() {
    let english: BTreeSet<String> = messages("en").0.into_keys().collect();
    let mut problems = vec![];
    for language in trek_i18n::LANGUAGES
        .iter()
        .filter(|l| l.ready && l.code != "en")
    {
        let theirs: BTreeSet<String> = messages(language.code).0.into_keys().collect();
        let missing: Vec<_> = english.difference(&theirs).collect();
        if !missing.is_empty() {
            problems.push(format!("{} lacks {missing:?}", language.code));
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// Names Trek never translates: where English has one, the translation has it too.
fn names() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales/NAMES.txt");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn names_and_key_glyphs_come_through() {
    let (english, _) = messages("en");
    let names = names();
    let glyphs = |s: &str| {
        let mut g: Vec<char> = s.chars().filter(|c| "⌘⌥⇧⌃↩⌫⎋→←↑↓".contains(*c)).collect();
        g.sort();
        g
    };
    let mut problems = vec![];
    for code in languages_with_catalogs().into_iter().filter(|c| *c != "en") {
        for (key, (file, shape)) in messages(code).0 {
            let Some((_, en)) = english.get(&key) else {
                continue;
            };
            for name in &names {
                if has_word(&en.text, name) && !shape.text.contains(name.as_str()) {
                    problems.push(format!("{code}/{file}: {key} leaves out {name}"));
                }
            }
            if glyphs(&en.text) != glyphs(&shape.text) {
                problems.push(format!("{code}/{file}: {key} changes the keys shown"));
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// Whether `name` is in `text` as a word of its own ("Trek", not "Trekking").
fn has_word(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

// ─────────────────────────── the code's side ───────────────────────────

fn workspace_sources() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !matches!(
                    path.file_name().and_then(|n| n.to_str()),
                    Some("target" | "locales" | "fixtures" | ".git")
                ) {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let mut out = vec![];
    walk(&crates, &mut out);
    out
}

/// Each `t!("key", a = …, b = …)` or `said!` in the code: where, the key and the argument names.
fn calls() -> Vec<(String, String, BTreeSet<String>)> {
    let mut out = vec![];
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    for path in workspace_sources()
        .into_iter()
        .filter(|p| !p.starts_with(own))
    {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let bytes = text.as_bytes();
        let asks = ["t!(", "said!("]
            .into_iter()
            .flat_map(|name| text.match_indices(name));
        for (at, name) in asks {
            // `t!` itself, not `print!(` or `assert!(`.
            if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
                continue;
            }
            let rest = text[at + name.len()..].trim_start();
            let Some(rest) = rest.strip_prefix('"') else {
                continue;
            };
            let Some(end) = rest.find('"') else { continue };
            let key = &rest[..end];
            let after = &rest[end + 1..];
            let args = top_level_args(after);
            let line = text[..at].lines().count();
            out.push((format!("{}:{line}", path.display()), key.to_string(), args));
        }
    }
    out
}

/// The names of `name = value` arguments up to the call's closing parenthesis.
fn top_level_args(after_key: &str) -> BTreeSet<String> {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    let mut part = String::new();
    let mut parts = vec![];
    for c in after_key.chars() {
        if in_str {
            part.push(c);
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                part.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                part.push(c);
            }
            ')' | ']' | '}' if depth == 0 => {
                parts.push(std::mem::take(&mut part));
                break;
            }
            ')' | ']' | '}' => {
                depth -= 1;
                part.push(c);
            }
            ',' if depth == 0 => parts.push(std::mem::take(&mut part)),
            _ => part.push(c),
        }
    }
    parts
        .iter()
        .filter_map(|p| {
            let (name, _) = p.split_once('=')?;
            let name = name.trim();
            (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
                .then(|| name.to_string())
        })
        .collect()
}

#[test]
fn every_key_the_code_asks_for_is_in_english_with_its_arguments() {
    let (english, _) = messages("en");
    let calls = calls();
    assert!(!calls.is_empty(), "found no t! calls");
    let mut problems = vec![];
    for (place, key, args) in calls {
        match english.get(&key) {
            None => problems.push(format!("{place}: {key} isn't in English")),
            Some((_, shape)) if shape.variables != args => problems.push(format!(
                "{place}: {key} is given {args:?}, its text uses {:?}",
                shape.variables
            )),
            _ => {}
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// Every English message is asked for somewhere: by `t!`, or by its key as a string the code
/// hands to `trek_i18n::text`.
#[test]
fn every_english_key_is_used() {
    let (english, _) = messages("en");
    let mut sources = String::new();
    for path in workspace_sources() {
        if path.starts_with(Path::new(env!("CARGO_MANIFEST_DIR"))) {
            continue;
        }
        // A key named only in a comment isn't used.
        for line in std::fs::read_to_string(&path).unwrap_or_default().lines() {
            if !line.trim_start().starts_with("//") {
                sources.push_str(line);
                sources.push('\n');
            }
        }
    }
    let unused: Vec<_> = english
        .keys()
        .filter(|k| !k.starts_with('-'))
        .filter(|k| !sources.contains(&format!("\"{k}\"")))
        .collect();
    assert!(unused.is_empty(), "English keys nothing uses: {unused:?}");
}

// ─────────────────────────── the runtime ───────────────────────────

#[test]
fn a_message_formats_with_its_arguments_and_plurals() {
    assert_eq!(
        trek_i18n::t!("settings-general-settle-days", days = 1),
        "1 day"
    );
    assert_eq!(
        trek_i18n::t!("settings-general-settle-days", days = 3),
        "3 days"
    );
    assert_eq!(
        trek_i18n::t!("bot-steps-failed", steps = "3 steps", failed = 1),
        "3 steps, 1 failed"
    );
    assert_eq!(trek_i18n::t!("no-such-key"), "no-such-key");
}

#[test]
fn italian_uses_the_selected_platform_and_day_count() {
    trek_i18n::test::preview(true);
    trek_i18n::apply(Some("it"));
    let _pc = trek_words::pretend_os(trek_words::Os::Windows);
    assert_eq!(
        trek_i18n::t!("settings-general-keep-awake"),
        "Mantieni attivo il PC mentre gli agenti lavorano"
    );
    let days = |days: i32| trek_i18n::t!("settings-general-settle-days", days = days);
    assert_eq!(days(1), "1 giorno");
    assert_eq!(days(2), "2 giorni");
    trek_i18n::set(trek_i18n::english());
    trek_i18n::test::preview(false);
}

/// The files a new worktree didn't get, one or several, up to three of them by name.
#[test]
fn files_a_worktree_didnt_get_are_named_and_counted() {
    let said = |files: &str, more: usize, count: usize| {
        trek_i18n::t!(
            "notice-worktree-left-out",
            files = files,
            more = more,
            count = count
        )
    };
    assert_eq!(
        said(".env, .env.local", 0, 2),
        ".env, .env.local weren't copied into the worktree: they lead outside the project or are links to a folder."
    );
    assert_eq!(
        said("a, b, c", 2, 5),
        "a, b, c and 2 more weren't copied into the worktree: they lead outside the project or are links to a folder."
    );
    trek_i18n::test::preview(true);
    trek_i18n::apply(Some("it"));
    assert_eq!(
        said("a, b, c", 1, 4),
        "a, b, c e un altro non sono stati copiati nel worktree: portano fuori dal progetto o sono link a una cartella."
    );
    trek_i18n::set(trek_i18n::english());
    trek_i18n::test::preview(false);
}

#[test]
fn what_was_put_together_comes_apart_in_each_language() {
    use trek_i18n::{Said, said};
    let why = said!("designs-real-silent");
    let both = Said::from("lamps.example").and("\n", why.clone());
    let (at, came) = both.split("\n").unwrap();
    assert_eq!((at.as_str(), came.as_str()), ("lamps.example", &*why));
    trek_i18n::set(trek_i18n::by_code("it").unwrap());
    let (theirs, shown) = (why.shown().into_owned(), came.shown().into_owned());
    trek_i18n::set(trek_i18n::english());
    assert_eq!(shown, theirs);
    assert_ne!(shown, *why);
    // Read again from a file that has the English alone.
    let plain = Said::from(both.to_string());
    assert_eq!(plain.split("\n").unwrap().1, *why);
    assert!(why.split("\n").is_none());
}

/// A saved text keeps its English and follows the language it's read in, through JSON, joined to
/// other words, and with its secrets taken out.
#[test]
fn a_saved_text_shows_in_the_language_of_the_day() {
    use trek_i18n::{Said, said};
    let rule = said!("notice-rule-command", action = "Deny", pattern = "rm");
    let note = said!("notice-rule-stopped", what = "rm x", rule = rule);
    let whole = Said::from("boom").and(" · ", note);
    assert_eq!(
        whole,
        "boom · Your rule stopped `rm x` (Deny command `rm`)."
    );
    assert_eq!(whole.shown(), whole.as_str());
    let page = said!("designs-new-page");
    let everywhere: Vec<_> = page.everywhere().collect();
    assert_eq!(everywhere, ["New page", "Nuova pagina"]);
    assert_eq!(Said::from("boom").everywhere().count(), 1);

    let json = serde_json::to_string(&whole).unwrap();
    let read: Said = serde_json::from_str(&json).unwrap();
    assert_eq!(read, whole);
    let clean = read.clone().rewritten(|t| t.replace("rm x", "•••"));
    assert_eq!(clean, "boom · Your rule stopped `•••` (Deny command `rm`).");

    trek_i18n::test::preview(true);
    trek_i18n::apply(Some("it"));
    assert_eq!(
        read.shown(),
        "boom · La tua regola ha bloccato `rm x` (Nega il comando `rm`)."
    );
    assert!(!clean.shown().contains("rm x"));
    // Words of an agent's, a message a later build has and an argument that went stay in English.
    for (json, shown) in [
        (r#"{"text":"boom"}"#, "boom"),
        // Written by a build whose field was a string.
        (r#""boom""#, "boom"),
        (r#"{"text":"New","said":{"key":"no-such-key"}}"#, "New"),
        (r#"{"text":"New","said":{"later":true}}"#, "New"),
        (r#"{"text":"Old","said":{"key":"notice-restarted"}}"#, "Old"),
        // So does one that was damaged, or that says something else.
        (r#"{"text":"Old","said":[]}"#, "Old"),
        (r#"{"text":"Old","said":42}"#, "Old"),
        (r#"{"text":"Old","said":"wrong"}"#, "Old"),
        (r#"{"text":"Old","said":{},"said":{}}"#, "Old"),
        (
            r#"{"text":"Old","said":{"key":"notice-interrupted"}}"#,
            "Old",
        ),
    ] {
        let said: Said = serde_json::from_str(json).unwrap();
        assert_eq!(said.shown(), shown);
    }
    trek_i18n::set(trek_i18n::english());
    trek_i18n::test::preview(false);
}

#[test]
fn the_system_language_is_the_first_one_trek_lists() {
    trek_i18n::test::preview(true);
    let pick = |tags: &[&str]| trek_i18n::from_system(tags.iter().copied()).code;
    assert_eq!(pick(&["de-DE", "en-US"]), "de");
    assert_eq!(pick(&["en-GB", "de-DE"]), "en");
    assert_eq!(pick(&["ja_JP.UTF-8"]), "ja");
    assert_eq!(pick(&["it-IT", "en"]), "it");
    assert_eq!(pick(&["xx-YY"]), "en");
    trek_i18n::test::preview(false);
    // Not listed yet, so the system's German isn't taken.
    if !trek_i18n::by_code("de").unwrap().ready {
        assert_eq!(pick(&["de-DE"]), "en");
    }
}

#[test]
fn the_language_falls_back_to_english_key_by_key() {
    trek_i18n::test::preview(true);
    assert!(trek_i18n::set(trek_i18n::by_code("de").unwrap()));
    assert_eq!(trek_i18n::current().code, "de");
    // A key German has is German (the fallback itself is tested in the crate).
    assert_ne!(trek_i18n::t!("settings-page-general"), "General");
    trek_i18n::set(trek_i18n::english());
    assert_eq!(trek_i18n::t!("settings-page-general"), "General");
    trek_i18n::test::preview(false);
}

/// The platform's own words follow the platform Trek says it runs on, which tests can set.
#[test]
fn platform_words_follow_the_platform() {
    let blurb = |os| {
        let _pretend = trek_words::pretend_os(os);
        trek_i18n::t!("settings-general-keep-awake")
    };
    assert_eq!(
        blurb(trek_words::Os::Mac),
        "Keep the Mac awake while agents work"
    );
    assert_eq!(
        blurb(trek_words::Os::Windows),
        "Keep the PC awake while agents work"
    );
    assert_eq!(
        blurb(trek_words::Os::Linux),
        "Keep the computer awake while agents work"
    );
}

/// An error's words with those of its causes, each once: some say their cause themselves.
#[test]
fn an_error_says_each_cause_once() {
    #[derive(Debug)]
    struct Failed(&'static str, Option<Box<Failed>>);
    impl std::fmt::Display for Failed {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }
    impl std::error::Error for Failed {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1.as_deref().map(|e| e as _)
        }
    }
    let of = |top, cause, root| {
        let root = Some(Box::new(Failed(root, None)));
        let error = Failed(top, Some(Box::new(Failed(cause, root))));
        trek_i18n::Said::of(&error).to_string()
    };
    assert_eq!(of("not saved", "disk", "full"), "not saved: disk: full");
    assert_eq!(
        of("storage failure: code 5", "code 5", "denied"),
        "storage failure: code 5: denied"
    );
    assert_eq!(of("a: b: c", "b: c", "c"), "a: b: c");
}
