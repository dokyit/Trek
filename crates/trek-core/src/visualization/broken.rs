//! Blocks with something wrong with them still draw: the cases every reader shares
//! (`fixtures/viz-broken.json`, read by the phone's and the browser's tests too), and every slip
//! that can be made in a good block.

use super::*;
use serde_json::json;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
struct Case {
    name: String,
    block: String,
    viz: Value,
    notes: Vec<String>,
    whole: Vec<(String, String)>,
    asked: bool,
}

/// A drawing in one shape whichever reader wrote it: numbers as numbers, rows with their cells
/// named, and nothing a reader may leave out.
fn plainly(value: &Value) -> Value {
    match value {
        Value::Number(n) => json!(n.as_f64()),
        Value::Array(list) => list.iter().map(plainly).collect(),
        Value::Object(map) => map
            .iter()
            .filter(|(key, value)| {
                !matches!(key.as_str(), "children" | "items" if value == &&json!([]))
                    && !(key.as_str() == "area" && value == &&json!(false))
            })
            .map(|(key, value)| {
                let value = if key == "rows" {
                    let row = |row: &Value| match row {
                        Value::Array(_) => json!({ "cells": plainly(row) }),
                        _ => plainly(row),
                    };
                    value.as_array().unwrap().iter().map(row).collect()
                } else {
                    plainly(value)
                };
                (key.clone(), value)
            })
            .collect::<serde_json::Map<_, _>>()
            .into(),
        _ => value.clone(),
    }
}

#[test]
fn broken_blocks_draw_the_same_as_in_the_browser_and_on_the_phone() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../../fixtures/viz-broken.json")).unwrap();
    assert!(cases.len() > 80);
    let mut wrong = Vec::new();
    for case in cases {
        let drawn = read(&case.block);
        // As the web's Markdown hands it over, with the newline that ends its last line.
        assert_eq!(read(&format!("{}\n", case.block)), drawn, "{}", case.name);
        let viz = plainly(&serde_json::to_value(&drawn.visualization).unwrap());
        let want = plainly(&case.viz);
        if viz != want || drawn.notes != case.notes || drawn.whole != case.whole {
            wrong.push(format!(
                "{}\n  drew {viz} {:?} {:?}\n  want {want} {:?} {:?}",
                case.name, drawn.notes, drawn.whole, case.notes, case.whole
            ));
        }
        if parse(&case.block).is_ok() != case.asked {
            wrong.push(format!("{}: parses should be {}", case.name, case.asked));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A good block of every type, as its fields after the common ones.
pub(super) const GOOD: &[(&str, &str)] = &[
    (
        "bar",
        r#""bars":[{"label":"Lake","value":12.5,"tone":"accent"},{"label":"Pass","value":-3}],"x_label":"Place","y_label":"Height","unit":"m""#,
    ),
    (
        "line",
        r#""x_labels":["Mon","Tue","Wed"],"series":[{"label":"Walk","values":[1,2,3],"tone":"info"},{"label":"Ride","values":[4,5.5,6]}],"area":true,"y_label":"Distance","unit":"km""#,
    ),
    (
        "donut",
        r#""parts":[{"label":"Path","value":62},{"label":"Road","value":38,"tone":"warning"}],"unit":"%""#,
    ),
    (
        "stats",
        r#""tiles":[{"label":"Climb","value":"1,284 m","delta":"+12%","trend":[1,2,3],"tone":"positive"},{"label":"Huts","value":"4"}]"#,
    ),
    (
        "table",
        r#""columns":["Day","Distance"],"rows":[["Mon",12.5],{"cells":["Tue",8],"tone":"warning"}]"#,
    ),
    (
        "heatmap",
        r#""x_labels":["Mon","Tue"],"y_labels":["Lake","Pass"],"values":[[1,2],[3,4]]"#,
    ),
    (
        "treemap",
        r#""items":[{"label":"Lake","weight":12},{"label":"Pass","weight":8,"tone":"accent"}]"#,
    ),
    (
        "timeline",
        r#""ticks":["May","Jun","Jul"],"events":[{"label":"Survey","start":"May","end":"Jun","lane":"Crew","tone":"info"},{"label":"Open","start":"Jul"}]"#,
    ),
    (
        "flow",
        r#""nodes":[{"id":"a","label":"Car park","detail":"free","group":"Valley"},{"id":"b","label":"Hut","tone":"accent"}],"edges":[{"from":"a","to":"b","label":"path"}]"#,
    ),
    (
        "layers",
        r#""layers":[{"label":"Summit","detail":"rock","items":["Cairn","Cross"],"tone":"accent"},{"label":"Wood"}]"#,
    ),
    (
        "mockup",
        r#""nodes":[{"kind":"frame","device":"phone","text":"Trail","children":[{"kind":"tabs","value":"Map","children":[{"kind":"text","text":"Map"},{"kind":"text","text":"List"}]},{"kind":"toggle","text":"Offline","value":"on"},{"kind":"progress","text":"Climbed","value":"64%"}]}]"#,
    ),
];

fn block(kind: &str, body: &str) -> String {
    format!(r#"{{"version":1,"title":"Trail","summary":"A walk.","type":"{kind}",{body}}}"#)
}

/// What every drawing keeps to, whatever it was read from: the schema's own bounds, so a renderer
/// never meets a size or a shape it wasn't made for. Titles and summaries may be blank.
fn check(drawn: &Drawn, why: &str) {
    let why: String = why.chars().take(600).collect();
    assert!(
        drawn.notes.len() <= 6
            && drawn
                .notes
                .iter()
                .all(|note| !note.is_empty() && note.chars().count() < 400),
        "{why}: {:?}",
        drawn.notes
    );
    assert!(
        drawn.whole.iter().all(|(cut, _)| cut.ends_with('…')),
        "{why}"
    );
    if let VisualizationContent::Plain { text } = &drawn.visualization.content {
        assert!(text.chars().count() <= 4000, "{why}");
        assert!(!text.is_empty() || !drawn.notes.is_empty(), "{why}");
        return;
    }
    let mut filled = drawn.visualization.clone();
    for text in [&mut filled.title, &mut filled.summary] {
        if text.is_empty() {
            *text = "-".into();
        }
    }
    // A gap is a place with no value: the drawing leaves it out, and its note says so.
    let gaps = match &mut filled.content {
        VisualizationContent::Line { series, .. } => {
            series.iter_mut().flat_map(|s| &mut s.values).collect()
        }
        VisualizationContent::Heatmap { values, .. } => values.iter_mut().flatten().collect(),
        _ => Vec::new(),
    };
    let gaps: Vec<_> = gaps.into_iter().filter(|value| value.is_none()).collect();
    assert!(gaps.is_empty() || !drawn.notes.is_empty(), "{why}");
    gaps.into_iter().for_each(|value| *value = Some(0.0));
    if let Err(error) = validate(&filled) {
        panic!("{why}: {error}\n{filled:?}");
    }
}

/// `block` with each character deleted, doubled, swapped or cut at.
fn each_slip(block: &str, mut try_one: impl FnMut(&str)) {
    for i in 0..=block.len() {
        try_one(&block[..i]);
        try_one(&block[i..]);
        let Some(at) = block[i..].chars().next() else {
            break;
        };
        let (before, after) = (&block[..i], &block[i + 1..]);
        try_one(&format!("{before}{after}"));
        try_one(&format!("{before}{at}{at}{after}"));
        for with in "\"'{}[],:0- \n\\".chars() {
            try_one(&format!("{before}{with}{after}"));
        }
    }
}

/// `root` with each of its values removed, repeated, emptied, retyped or oversized.
fn each_value(root: &Value, mut try_one: impl FnMut(&str)) {
    fn walk(node: &Value, path: &str, all: &mut Vec<String>) {
        if !path.is_empty() {
            all.push(path.to_string());
        }
        match node {
            Value::Object(map) => map
                .iter()
                .for_each(|(key, node)| walk(node, &format!("{path}/{key}"), all)),
            Value::Array(list) => list
                .iter()
                .enumerate()
                .for_each(|(i, node)| walk(node, &format!("{path}/{i}"), all)),
            _ => {}
        }
    }
    let mut paths = Vec::new();
    walk(root, "", &mut paths);
    let numbers: Vec<u32> = (0..300).collect();
    let words: Vec<String> = numbers.iter().map(u32::to_string).collect();
    let values = [
        json!(null),
        json!(""),
        json!(" "),
        json!("x".repeat(9000)),
        json!("12%"),
        json!("-5"),
        json!("NaN"),
        json!("$4.2M"),
        json!(0),
        json!(-7),
        json!(1e300),
        json!(true),
        json!([]),
        json!([[]]),
        json!({}),
        json!({"a": {"b": [1, "c"]}}),
        json!(numbers),
        json!(words),
        json!([null, null]),
    ];
    for path in paths {
        let (parent, key) = path.rsplit_once('/').unwrap();
        for value in &values {
            let mut copy = root.clone();
            *copy.pointer_mut(&path).unwrap() = value.clone();
            try_one(&copy.to_string());
        }
        for times in [0, 2, 301] {
            let mut copy = root.clone();
            match copy.pointer_mut(parent).unwrap() {
                Value::Array(list) => {
                    let value = list.remove(key.parse().unwrap());
                    list.extend(std::iter::repeat_n(value, times));
                }
                Value::Object(map) if times == 0 => {
                    map.remove(key);
                }
                _ => continue,
            }
            try_one(&copy.to_string());
        }
    }
}

#[test]
fn nothing_done_to_a_good_block_stops_it_drawing() {
    let mut slowest = Duration::ZERO;
    let mut count = 0;
    for (kind, body) in GOOD {
        let good = block(kind, body);
        assert_eq!(parse(&good).unwrap().content.kind(), *kind);
        let mut try_one = |text: &str| {
            let start = Instant::now();
            let drawn = read(text);
            slowest = slowest.max(start.elapsed());
            count += 1;
            check(&drawn, text);
        };
        each_slip(&good, &mut try_one);
        each_value(&serde_json::from_str(&good).unwrap(), &mut try_one);
    }
    assert!(count > 30_000, "{count}");
    assert!(slowest < Duration::from_secs(2), "{slowest:?}");
}

#[test]
fn hostile_blocks_end_quickly() {
    let n = 300_000;
    let many = |count: usize, each: &dyn Fn(usize) -> String| {
        (0..count).map(each).collect::<Vec<_>>().join(",")
    };
    for text in [
        "{".repeat(n),
        "[".repeat(n),
        "\"".repeat(n),
        "{\"a\":".repeat(n / 5),
        "[{\"label\":\"".repeat(n / 11),
        "\"a\" ".repeat(n / 4),
        "\\".repeat(n),
        "/*".repeat(n / 2),
        "é“".repeat(n / 5),
        format!(
            r#"{{"type":"flow","edges":[{}]}}"#,
            r#"["a","b"],"#.repeat(n / 10)
        ),
        format!(
            r#"{{"type":"flow","edges":[{}]}}"#,
            many(n / 20, &|i| format!(r#"["a{i}","b{i}"]"#))
        ),
        format!(
            r#"{{"type":"table","rows":[{}]}}"#,
            many(n / 20, &|i| format!(r#"{{"a{i}":{i}}}"#))
        ),
        format!(
            r#"{{"type":"line","series":[{}]}}"#,
            many(n / 20, &|i| format!("[{i},{i}]"))
        ),
        format!(
            r#"{{"type":"mockup","nodes":{}"#,
            r#"[{"kind":"card","children":"#.repeat(n / 27)
        ),
        format!(
            r#"{{"type":"bar","bars":{{{}}}}}"#,
            many(n / 12, &|i| format!(r#""b{i}":{i}"#))
        ),
        (0..n / 8).map(|i| format!("\"{i}\n")).collect(),
        format!("{{{}}}", many(n / 12, &|i| format!(r#""k{i}":{i}"#))),
    ] {
        let start = Instant::now();
        check(&read(&text), &text);
        let took = start.elapsed();
        assert!(
            took < Duration::from_secs(5),
            "{:.60}: {took:?}",
            text.escape_debug().to_string()
        );
    }
}

/// Draws the blocks in the JSON list `TREK_VIZ_READ` names and writes what came of each beside
/// it, to compare with another reader's.
#[test]
#[ignore = "reads the file TREK_VIZ_READ names"]
fn read_blocks_from_a_file() {
    let path = std::env::var("TREK_VIZ_READ").unwrap();
    let blocks: Vec<String> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let drawn: Vec<Value> = blocks
        .iter()
        .map(|block| {
            let drawn = read(block);
            check(&drawn, block);
            json!({
                "viz": plainly(&serde_json::to_value(&drawn.visualization).unwrap()),
                "notes": drawn.notes.iter().map(|note| note.as_str()).collect::<Vec<_>>(),
                "whole": drawn.whole,
                "asked": parse(block).is_ok(),
            })
        })
        .collect();
    std::fs::write(format!("{path}.out"), serde_json::to_vec(&drawn).unwrap()).unwrap();
}
