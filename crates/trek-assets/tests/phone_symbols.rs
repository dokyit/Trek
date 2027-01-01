//! The phones draw Trek's symbols from the desktop's own icons. This holds them to it: when a
//! `Mark` (or an access level's, a tool's, a study session's or a chart's icon) gets another
//! drawing here, the iPhone's and Android's `TrekSymbol` and their drawings have to follow.
//!
//! To bring them up to date: change the names in both `TrekSymbol`s, then run
//! `swift ios/scripts/lucide-symbols.swift` and `python3 android/tools/trek-symbols.py`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use trek_assets::assets::Assets;

const IOS_LIST: &str = "ios/Trek/Design/Theme.swift";
const IOS_DRAWINGS: &str = "ios/Trek/Assets.xcassets/Lucide";
const ANDROID_LIST: &str = "android/app/src/main/java/dev/trek/mobile/ui/Symbols.kt";
const ANDROID_DRAWINGS: &str = "android/app/src/main/res/drawable";

/// Each `Mark`, and the phones' name for it, or why they have none.
const MARKS: [(&str, Result<&str, &str>); 32] = [
    ("NewThread", Ok("newThread")),
    ("Basecamp", Ok("basecamp")),
    ("Notes", Ok("notes")),
    ("Study", Ok("study")),
    ("Bots", Ok("bots")),
    ("Cv", Err("a bot's CV is given on the computer")),
    ("Agents", Ok("agents")),
    ("Models", Ok("models")),
    ("Skills", Ok("skills")),
    ("Plugins", Err("plugins are kept on the computer")),
    ("Extensions", Err("the Browser is on the computer")),
    ("Permissions", Ok("permissions")),
    ("Connections", Ok("connections")),
    ("Tools", Ok("tool")),
    ("Passwords", Ok("key")),
    ("Passkeys", Err("passkeys are kept on the computer")),
    (
        "Phone",
        Err("a phone draws itself, as the device it is (an iPhone, an iPad)"),
    ),
    ("Simulator", Err("the Simulator is on the computer")),
    ("Import", Err("threads are imported on the computer")),
    ("Project", Err("projects are set up on the computer")),
    ("General", Ok("general")),
    ("Appearance", Ok("appearance")),
    ("Notifications", Ok("notifications")),
    ("Shortcuts", Err("a phone has no keyboard shortcuts page")),
    ("Snapshots", Err("snapshots are kept on the computer")),
    ("Updates", Err("the store updates the phone's app")),
    ("Privacy", Ok("privacy")),
    ("About", Ok("about")),
    ("Setup", Err("the computer is set up on the computer")),
    ("Artifact", Ok("artifact")),
    ("WhatsNew", Err("the store says what's new")),
    ("Feedback", Ok("feedback")),
];

/// The desktop's other icons with a meaning: where each `match` is, and its arms by the phones' names.
#[rustfmt::skip]
const MATCHES: [(&str, &str, &[(&str, &str)]); 5] = [
    ("crates/trek-app/src/composer.rs", "fn hand_icon(", &[
        ("HandHolding::Supervised", "supervised"), ("HandHolding::AutoAcceptEdits", "edits"),
        ("HandHolding::Auto", "auto"), ("HandHolding::FullAccess", "fullAccess"),
    ]),
    ("crates/trek-app/src/activity.rs", "fn kind_icon(", &[
        ("ToolKind::Command", "command"), ("ToolKind::Edit", "edit"), ("ToolKind::Read", "read"),
        ("ToolKind::Search", "search"), ("ToolKind::WebSearch", "web"), ("ToolKind::Fetch", "web"),
        ("ToolKind::Other", "tool"), ("ToolKind::Agent", "subAgents"), ("ToolKind::Thought", "thought"),
    ]),
    ("crates/trek-app/src/background_strip.rs", "fn kind_icon(", &[
        ("BackgroundKind::Shell", "shell"), ("BackgroundKind::Monitor", "monitor"),
        ("BackgroundKind::Agent", "subAgents"), ("BackgroundKind::Other", "background"),
    ]),
    ("crates/trek-app/src/study.rs", "fn kind_icon(", &[
        ("Kind::Learn", "study"), ("Kind::Practice", "practice"), ("Kind::Quiz", "quiz"), ("Kind::Solve", "solve"),
        ("Kind::Research", "research"), ("Kind::Read", "studyRead"), ("Kind::Book", "book"), ("Kind::Lesson", "lesson"),
    ]),
    ("crates/trek-app/src/visualization/mod.rs", "fn kind_icon(", &[
        ("\"bar\"", "bars"), ("\"line\"", "lines"), ("\"donut\"", "donut"), ("\"stats\"", "stats"), ("\"table\"", "table"),
        ("\"heatmap\"", "heatmap"), ("\"treemap\"", "treemap"), ("\"timeline\"", "timeline"), ("\"flow\"", "flow"),
        ("\"layers\"", "layers"), ("\"mockup\"", "mockup"), ("\"text\"", "text"), ("_", "chart"),
    ]),
];

fn try_read(path: &str) -> std::io::Result<String> {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
}

fn read(path: &str) -> String {
    try_read(path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The iPhone's `TrekSymbol`: each name and its drawing ("lucide-tent"), with one name for another
/// (`static let edit = rename`) followed to its drawing.
fn iphone() -> BTreeMap<String, String> {
    let text = read(IOS_LIST);
    let list = text
        .split_once("enum TrekSymbol {")
        .expect("TrekSymbol in Theme.swift")
        .1;
    let raw: BTreeMap<&str, &str> = list
        .split("\n}")
        .next()
        .unwrap()
        .lines()
        .filter_map(|l| l.trim().strip_prefix("static let ")?.split_once(" = "))
        .filter(|(_, drawn)| *drawn != "[")
        .collect();
    raw.keys()
        .map(|name| {
            let mut drawn = raw[name];
            while !drawn.starts_with('"') {
                drawn = raw[drawn];
            }
            (name.to_string(), drawn.trim_matches('"').to_string())
        })
        .collect()
}

/// Android's, by the same names ("lucide_tent").
fn android() -> BTreeMap<String, String> {
    let text = read(ANDROID_LIST);
    let list = text
        .split_once("object TrekSymbol {")
        .expect("TrekSymbol in Symbols.kt")
        .1;
    list.lines()
        .filter_map(|l| l.trim().strip_prefix("val ")?.split_once(" = R.drawable."))
        .map(|(name, drawn)| (name.to_string(), drawn.to_string()))
        .collect()
}

/// An icon's name with nothing but its letters and digits, as the catalog's variant (`Grid3x3`),
/// its file ("grid-3x3") and Android's ("lucide_grid_3x3") all come down to one.
fn plain(name: &str) -> String {
    name.trim_start_matches("lucide")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The icon a line of desktop source names, after `Lucide::`, `IconName::`, `L::` or in "icons/…".
fn icon_in(line: &str) -> String {
    if let Some((_, file)) = line.split_once("\"icons/") {
        return format!("trek{}", plain(file.split_once(".svg").unwrap().0));
    }
    let drawn = line.rsplit_once("=>").map_or(line, |(_, d)| d);
    let name = ["Lucide::", "IconName::", "L::"]
        .iter()
        .find_map(|p| drawn.split_once(p))
        .unwrap_or_else(|| panic!("no icon in {line}"))
        .1;
    plain(
        name.split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap(),
    )
}

/// The arms of the first `match` after `start`, as written ("Kind::Quiz => L::ListChecks").
fn arms(source: &str, start: &str) -> Vec<String> {
    let body = source
        .split_once(start)
        .unwrap_or_else(|| panic!("{start} is gone"))
        .1;
    let end = body.find("\n    }").expect("the match ends");
    // An arm rustfmt breaks after its arrow is read as one line all the same.
    body[..end]
        .replace("=> {\n", "=> ")
        .replace("=>\n", "=> ")
        .lines()
        .filter(|l| l.contains("=>"))
        .map(|l| l.trim().to_string())
        .collect()
}

/// Both phones' name for an idea draws `icon`.
fn hold(problems: &mut Vec<String>, idea: &str, name: &str, icon: &str) {
    for (phone, list) in [("the iPhone", iphone()), ("Android", android())] {
        match list.get(name) {
            None => problems.push(format!("{phone} has no TrekSymbol.{name} ({idea})")),
            Some(drawn) if plain(drawn) != icon => problems.push(format!(
                "{idea} is \"{icon}\" on the desktop; {phone}'s TrekSymbol.{name} is \"{drawn}\""
            )),
            Some(_) => {}
        }
    }
}

const FIX: &str = "change TrekSymbol in ios/Trek/Design/Theme.swift and in android/…/ui/Symbols.kt, then run \
     `swift ios/scripts/lucide-symbols.swift` and `python3 android/tools/trek-symbols.py`";

#[test]
fn every_mark_is_the_same_on_the_phones_or_has_a_reason_not_to_be() {
    let mut problems = vec![];
    let drawn = arms(
        &read("crates/trek-app/src/icons.rs"),
        "fn path(self) -> SharedString {",
    );
    let known: BTreeMap<_, _> = MARKS.into();
    let marks: BTreeMap<&str, &str> = drawn
        .iter()
        .map(|arm| {
            let mark = arm
                .strip_prefix("Mark::")
                .expect("a Mark")
                .split(' ')
                .next()
                .unwrap();
            (mark, arm.as_str())
        })
        .collect();
    for (mark, arm) in &marks {
        match known.get(mark) {
            None => problems.push(format!(
                "Mark::{mark} is new: say in MARKS (crates/trek-assets/tests/phone_symbols.rs) what the phones call it, or why they don't show it"
            )),
            Some(Ok(name)) => hold(&mut problems, &format!("Mark::{mark}"), name, &icon_in(arm)),
            Some(Err(_)) => {}
        }
    }
    for gone in known.keys().filter(|m| !marks.contains_key(*m)) {
        problems.push(format!("Mark::{gone} is gone: take it out of MARKS"));
    }
    assert!(problems.is_empty(), "{problems:#?}\n{FIX}");
}

#[test]
fn access_tools_study_and_charts_are_the_same_on_the_phones() {
    let mut problems = vec![];
    for (file, start, names) in MATCHES {
        let mut left: BTreeSet<&str> = names.iter().map(|(arm, _)| *arm).collect();
        for arm in arms(&read(file), start) {
            for pattern in arm.split_once(" =>").unwrap().0.split(" | ") {
                match names.iter().find(|(a, _)| *a == pattern) {
                    None => problems.push(format!("{file}: {pattern} is new: name it in MATCHES")),
                    Some((_, name)) => {
                        left.remove(pattern);
                        hold(
                            &mut problems,
                            &format!("{file}: {pattern}"),
                            name,
                            &icon_in(&arm),
                        );
                    }
                }
            }
        }
        problems.extend(left.iter().map(|arm| format!("{file}: {arm} is gone")));
    }
    assert!(problems.is_empty(), "{problems:#?}\n{FIX}");
}

#[test]
fn the_iphone_and_android_have_the_same_symbols() {
    let ios: BTreeMap<_, _> = iphone().into_iter().map(|(n, d)| (n, plain(&d))).collect();
    let mut android = android();
    // The iPhone's chips take their weight from the font. Android has a heavier copy of each,
    // which has to be of the same drawing.
    let heavier: Vec<_> = android
        .keys()
        .filter(|n| n.ends_with("Semibold"))
        .cloned()
        .collect();
    for name in heavier {
        let copy = android.remove(&name).unwrap();
        let of = &android[name.trim_end_matches("Semibold")];
        assert_eq!(copy, format!("{of}_semibold"), "TrekSymbol.{name}");
    }
    let android: BTreeMap<_, _> = android.into_iter().map(|(n, d)| (n, plain(&d))).collect();
    assert!(ios.len() > 90, "{}", ios.len());
    assert_eq!(ios, android);
}

/// Each drawing says what it was made from (its "From:" line): the shapes of the desktop's icon.
#[test]
fn the_phones_drawings_are_made_from_the_desktops_icons() {
    let mut problems = vec![];
    let mut hold = |drawing: &str, file: String| {
        let icon = drawing.trim_end_matches("_semibold").replace('_', "-");
        let path = format!("icons/{}.svg", icon.split_once('-').unwrap().1);
        match gpui_kit::AssetSource::load(&Assets, &path) {
            Ok(Some(svg)) => {
                let from = format!(
                    "<!-- From: {} -->",
                    shapes(std::str::from_utf8(&svg).unwrap())
                );
                match try_read(&file) {
                    Ok(text) if text.contains(&from) => {}
                    Ok(_) => problems.push(format!("{file} isn't made from today's {path}")),
                    Err(e) => problems.push(format!("{file}: {e}")),
                }
            }
            _ => problems.push(format!("{drawing}: the desktop doesn't draw {path}")),
        }
    };
    for drawing in iphone().into_values().collect::<BTreeSet<_>>() {
        let file = format!("{IOS_DRAWINGS}/{drawing}.symbolset/{drawing}.svg");
        hold(&drawing, file);
    }
    for drawing in android().into_values().collect::<BTreeSet<_>>() {
        let file = format!("{ANDROID_DRAWINGS}/{drawing}.xml");
        hold(&drawing, file);
    }
    assert!(problems.is_empty(), "{problems:#?}\n{FIX}");
}

/// What stands under a "From:" line was drawn from it, as far as can be told without drawing it
/// again: Android has a path for each shape, and Lucide's own paths number for number, its arcs'
/// flags spaced out for Compose (circles and lines are only counted); the iPhone has all 27 weights
/// and sizes, none of them another icon's (a shape missing from them all is seen for lines only:
/// `the_iphones_drawings_have_their_icons_lines`).
#[test]
fn the_phones_drawings_draw_what_they_were_made_from() {
    let mut problems = vec![];
    for drawing in android().into_values().collect::<BTreeSet<_>>() {
        let file = format!("{ANDROID_DRAWINGS}/{drawing}.xml");
        let text = read(&file);
        let (from, body) = text
            .split_once("<!-- From: ")
            .and_then(|(_, rest)| rest.split_once(" -->"))
            .unwrap_or_else(|| panic!("{file} has no From: line"));
        let drawn: Vec<&str> = quoted(body, "android:pathData=\"").collect();
        let made: Vec<&str> = from.split_inclusive('>').collect();
        if drawn.len() != made.len() {
            problems.push(format!(
                "{file} draws {} shapes of {}",
                drawn.len(),
                made.len()
            ));
        }
        for (shape, path) in made.iter().zip(&drawn) {
            // Lucide's as SVG reads it; Android's as Compose does, a flag like any other number.
            let of = quoted(shape, " d=\"").next().map(|d| numbers(d, true));
            if shape.starts_with("<path") && of != Some(numbers(path, false)) {
                problems.push(format!("{file} draws {path} for {shape}"));
            }
        }
    }
    let mut seen = BTreeMap::new();
    for drawing in iphone().into_values().collect::<BTreeSet<_>>() {
        let file = format!("{IOS_DRAWINGS}/{drawing}.symbolset/{drawing}.svg");
        let text = read(&file);
        let symbols = text
            .split_once("<g id=\"Symbols\">")
            .unwrap_or_else(|| panic!("{file} has no symbols"))
            .1;
        let drawn: BTreeSet<&str> = quoted(symbols, " d=\"").filter(|d| !d.is_empty()).collect();
        if drawn.len() != 27 {
            problems.push(format!(
                "{file} has {} of 27 weights and sizes",
                drawn.len()
            ));
        }
        for path in drawn {
            if let Some(other) = seen.insert(path.to_string(), drawing.clone()) {
                problems.push(format!("{file} draws {other}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}\n{FIX}");
}

/// A `<line>` of an icon is where it belongs in the iPhone's drawing: its outline passes both ends.
/// (The script once read attribute names without their digits, so every `x1` was 0 and the line fell
/// out of the icon's corner: a pull request without its stem, a server without its lights.)
#[test]
fn the_iphones_drawings_have_their_icons_lines() {
    let (mut problems, mut lines) = (vec![], 0);
    for drawing in iphone().into_values().collect::<BTreeSet<_>>() {
        let file = format!("{IOS_DRAWINGS}/{drawing}.symbolset/{drawing}.svg");
        let text = read(&file);
        let from = text.split_once("<!-- From: ").unwrap().1;
        let from = from.split_once(" -->").unwrap().0;
        let regular = text.split_once("<g id=\"Regular-M\"").unwrap().1;
        let outline: Vec<f64> = numbers(quoted(regular, " d=\"").next().unwrap(), false)
            .into_iter()
            .filter_map(|n| n.parse().ok())
            .collect();
        for line in from
            .split_inclusive('>')
            .filter(|shape| shape.starts_with("<line"))
        {
            lines += 1;
            let at = |name: &str| -> f64 {
                let before = format!(" {name}=\"");
                let value = quoted(line, &before).next().unwrap();
                value.parse().unwrap()
            };
            for (x, y) in [(at("x1"), at("y1")), (at("x2"), at("y2"))] {
                // The script's medium size: 4.5 to a unit of Lucide's grid, its middle 36.3 over the
                // baseline, and a stroke of 8 (so the outline is 4 from the line's end).
                let (x, y) = (4.5 * x, 4.5 * (y - 12.0) - 36.3);
                if !outline.chunks(2).any(|p| (p[0] - x).hypot(p[1] - y) < 6.0) {
                    problems.push(format!("{file} doesn't draw {line}"));
                }
            }
        }
    }
    assert!(lines >= 5, "{lines}");
    assert!(problems.is_empty(), "{problems:#?}\n{FIX}");
}

/// The values of an attribute, `before` being its name up to the opening quote.
fn quoted<'a>(text: &'a str, before: &'a str) -> impl Iterator<Item = &'a str> {
    text.split(before)
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
}

/// Path data's letters and numbers, one by one. `packed`: an arc's two flags are a digit each,
/// whatever stands against them (`0 00-2.474`).
fn numbers(d: &str, packed: bool) -> Vec<&str> {
    let bytes = d.as_bytes();
    let (mut out, mut at, mut arc, mut n) = (vec![], 0, false, 0);
    while at < bytes.len() {
        let (start, first) = (at, bytes[at]);
        at += 1;
        if first.is_ascii_whitespace() || first == b',' {
            continue;
        }
        if first.is_ascii_alphabetic() {
            (arc, n) = (first.eq_ignore_ascii_case(&b'a'), 0);
        } else {
            let flag = packed && arc && matches!(n % 7, 3 | 4);
            let mut point = first == b'.';
            while !flag && at < bytes.len() {
                match bytes[at] {
                    b'0'..=b'9' => {}
                    b'.' if !point => point = true,
                    _ => break,
                }
                at += 1;
            }
            n += 1;
        }
        out.push(&d[start..at]);
    }
    out
}

/// An SVG's shapes as written, spaces evened out, one after another: what the generators write down.
fn shapes(svg: &str) -> String {
    let kinds = [
        "path", "rect", "circle", "ellipse", "line", "polyline", "polygon",
    ];
    svg.split('<')
        .filter(|tag| {
            kinds.contains(
                &tag.split(|c: char| !c.is_ascii_alphabetic())
                    .next()
                    .unwrap(),
            )
        })
        .map(|tag| {
            let tag = tag.split_inclusive('>').next().unwrap();
            format!("<{}", tag.split_whitespace().collect::<Vec<_>>().join(" "))
        })
        .collect()
}
