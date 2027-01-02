//! Arguments as agents send them, put the way Trek's tools read them.
//!
//! An agent that calls a tool without its schema in front of it (a deferred tool, or one it
//! remembers from another server) guesses the names: `script` for `browser_eval`'s `js`,
//! `message` for `send_to_thread`'s `prompt`, `url` for `watch_video`'s `source`, `seconds` for
//! a wait, `direction` and `amount` for a scroll, numbers as strings. Each of those used to fail
//! the call; [`normalize`] renames and converts them first, so the call does what was meant.
//!
//! Only unambiguous cases: an alias is taken only when the real name is missing, a string only
//! becomes a number under a key that is always a number, and nothing the tool would read as it
//! is gets changed. Both ends run it (`trek-mcp` before a tool runs, and Trek for the calls it
//! answers), and running it twice changes nothing more.

use serde_json::{Map, Value, json};

/// Keys whose value is always a number in Trek's tools (top level, and in a `region`, `from` or
/// `to` point): a numeric string there is the number it spells.
const NUMERIC: &[&str] = &[
    "x",
    "y",
    "dx",
    "dy",
    "ms",
    "timeout_ms",
    "window_id",
    "count",
    "width",
    "height",
    "amount",
    "tab",
    "start",
    "end",
    "fps",
    "max",
    "pid",
    "seconds",
    "secs",
    "timeout_seconds",
    "duration",
    "clicks",
    "scroll_amount",
    "lines",
    "limit",
];

/// Keys whose value is always true or false: `"true"` and `"false"` there are those.
const BOOLEAN: &[&str] = &[
    "gone",
    "wait",
    "full_page",
    "worktree",
    "notify",
    "interactive_only",
    "menu_bar",
    "transcript",
    "projects",
];

/// For each tool, a key and the names agents use for it instead.
const ALIASES: &[(&str, &str, &[&str])] = &[
    // Browser use.
    (
        "browser_eval",
        "js",
        &[
            "script",
            "code",
            "expression",
            "javascript",
            "source",
            "function",
        ],
    ),
    ("browser_open", "url", &["href", "link", "address"]),
    ("browser_type", "text", &["value", "content", "input"]),
    (
        "browser_fill_secret",
        "reference",
        &["secret", "secret_ref", "uri"],
    ),
    ("browser_fill_secret", "why", &["reason"]),
    ("browser_press", "key", &["keys", "combo"]),
    ("browser_select", "option", &["value", "label", "choice"]),
    ("browser_switch", "tab", &["tab_id", "id"]),
    ("browser_close", "tab", &["tab_id", "id"]),
    // Orchestration.
    (
        "send_to_thread",
        "prompt",
        &["message", "text", "content", "body"],
    ),
    ("send_to_thread", "id", &["thread_id", "thread"]),
    (
        "send_to_thread",
        "when",
        &["mode", "delivery", "follow_up", "timing"],
    ),
    ("read_thread", "id", &["thread_id", "thread"]),
    ("thread_status", "id", &["thread_id", "thread"]),
    ("task_status", "id", &["task_id", "task"]),
    ("task_result", "id", &["task_id", "task"]),
    ("cancel_task", "id", &["task_id", "task"]),
    (
        "delegate_task",
        "prompt",
        &["message", "task", "text", "instructions"],
    ),
    (
        "start_thread",
        "prompt",
        &["message", "task", "text", "instructions"],
    ),
    (
        "handoff",
        "brief",
        &["prompt", "message", "text", "summary"],
    ),
    ("transcript_search", "query", &["q", "text", "search"]),
    ("team_post", "text", &["message", "content", "body", "note"]),
    ("team_post", "kind", &["type"]),
    ("team_post", "files", &["paths", "file", "path"]),
    ("team_post", "to", &["thread", "agent", "id"]),
    // Video.
    (
        "watch_video",
        "source",
        &["url", "path", "file", "video", "src", "link", "uri"],
    ),
    // Computer use.
    ("key", "combo", &["key", "keys", "shortcut"]),
    ("type_text", "text", &["value", "content", "string"]),
    ("scroll", "direction", &["scroll_direction"]),
    (
        "scroll",
        "amount",
        &["scroll_amount", "clicks", "lines", "distance"],
    ),
    // The Simulator.
    ("sim_type", "text", &["value", "content", "string"]),
];

/// Lines a computer-use scroll goes when it names a direction and no amount.
pub const SCROLL_LINES: i64 = 5;

/// Put `args` for `tool` the way the tool reads them (see the module's notes). `tool` is the
/// bare name (`browser_eval`), not the client's `mcp__…__` one.
pub fn normalize(tool: &str, args: &mut Value) {
    let Some(obj) = args.as_object_mut() else {
        return;
    };
    coerce(obj);
    for key in ["region", "from", "to"] {
        if let Some(Value::Object(inner)) = obj.get_mut(key) {
            coerce(inner);
        }
    }
    for (name, key, aliases) in ALIASES {
        if *name == tool && missing(obj, key) {
            if let Some(alias) = aliases.iter().find(|a| !missing(obj, a)) {
                let v = obj.remove(*alias).unwrap_or(Value::Null);
                obj.insert((*key).to_string(), v);
            }
        }
    }
    // A renamed value is read like one sent under its real name.
    coerce(obj);
    match tool {
        "wait" | "sim_wait" | "browser_wait" => waits(obj),
        "scroll" => scrolls(obj),
        "send_to_thread" => sends(obj),
        _ => {}
    }
}

/// `when` in the words agents have for it: what the composer calls it, or plainly what's meant.
fn sends(obj: &mut Map<String, Value>) {
    let Some(Value::String(when)) = obj.get_mut("when") else {
        return;
    };
    let said = when.trim().to_lowercase().replace([' ', '-'], "_");
    *when = match said.as_str() {
        "steer" | "join" | "immediately" => "now".into(),
        "queue" | "queued" | "later" | "after" | "turn_end" => "after_turn".into(),
        "stop" | "interrupt" | "interrupt_first" | "stop_then_send" => "stop_first".into(),
        _ => said,
    };
}

/// Whether `key` is absent, null or an empty string.
fn missing(obj: &Map<String, Value>, key: &str) -> bool {
    match obj.get(key) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(_) => false,
    }
}

fn coerce(obj: &mut Map<String, Value>) {
    for (key, v) in obj.iter_mut() {
        let Value::String(s) = v else { continue };
        let s = s.trim();
        if NUMERIC.contains(&key.as_str()) {
            if let Ok(n) = s.parse::<f64>()
                && n.is_finite()
            {
                *v = number(n);
            }
        } else if BOOLEAN.contains(&key.as_str()) {
            match s {
                "true" => *v = Value::Bool(true),
                "false" => *v = Value::Bool(false),
                _ => {}
            }
        }
    }
}

/// `n` as JSON: whole numbers as integers, so tools that read an integer get one.
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

/// A wait given in seconds: `seconds` is the time to wait, or, with something to wait for, how
/// long to wait for it.
fn waits(obj: &mut Map<String, Value>) {
    let looks_for = ["text", "element", "selector"]
        .iter()
        .any(|k| !missing(obj, k));
    if missing(obj, "timeout_ms")
        && let Some(s) = obj.get("timeout_seconds").and_then(Value::as_f64)
    {
        obj.remove("timeout_seconds");
        obj.insert("timeout_ms".into(), number((s * 1000.0).round()));
    }
    let Some((key, secs)) = ["seconds", "secs", "duration"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(Value::as_f64).map(|s| (*k, s)))
    else {
        return;
    };
    let ms = number((secs * 1000.0).round());
    let into = if looks_for { "timeout_ms" } else { "ms" };
    if missing(obj, into) {
        obj.remove(key);
        obj.insert(into.into(), ms);
    }
}

/// A computer-use scroll by `direction` (and `amount`), as the `dx`/`dy` lines it reads.
fn scrolls(obj: &mut Map<String, Value>) {
    let zero = |k: &str| obj.get(k).and_then(Value::as_f64).unwrap_or(0.0) == 0.0;
    if !(zero("dx") && zero("dy")) {
        return;
    }
    let Some(direction) = obj
        .get("direction")
        .and_then(Value::as_str)
        .map(|d| d.trim().to_ascii_lowercase())
    else {
        return;
    };
    let amount = obj
        .get("amount")
        .and_then(Value::as_f64)
        .map(f64::abs)
        .filter(|a| *a > 0.0)
        .unwrap_or(SCROLL_LINES as f64);
    let (key, sign) = match direction.as_str() {
        "down" => ("dy", 1.0),
        "up" => ("dy", -1.0),
        "right" => ("dx", 1.0),
        "left" => ("dx", -1.0),
        _ => return,
    };
    obj.remove("direction");
    obj.remove("amount");
    obj.insert(key.into(), number((amount * sign).round()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(tool: &str, args: Value) -> Value {
        let mut args = args;
        normalize(tool, &mut args);
        args
    }

    #[test]
    fn browser_eval_takes_its_script_under_any_usual_name() {
        for alias in [
            "script",
            "code",
            "expression",
            "javascript",
            "source",
            "function",
        ] {
            assert_eq!(
                n("browser_eval", json!({ alias: "document.title" })),
                json!({"js": "document.title"}),
                "{alias}"
            );
        }
        // The real name wins, and an alias beside it is left alone.
        assert_eq!(
            n("browser_eval", json!({"js": "1", "script": "2"})),
            json!({"js": "1", "script": "2"})
        );
        // An empty js is no js.
        assert_eq!(
            n("browser_eval", json!({"js": "", "code": "2"})),
            json!({"js": "2"})
        );
    }

    #[test]
    fn send_to_thread_takes_a_message_and_a_thread_id() {
        for alias in ["message", "text", "content", "body"] {
            assert_eq!(
                n("send_to_thread", json!({"id": "t1", alias: "Go on"})),
                json!({"id": "t1", "prompt": "Go on"}),
                "{alias}"
            );
        }
        assert_eq!(
            n(
                "send_to_thread",
                json!({"thread_id": "t1", "message": "Go on"})
            ),
            json!({"id": "t1", "prompt": "Go on"})
        );
        for (said, when) in [
            (json!({"when": "stop_first"}), "stop_first"),
            (json!({"mode": "steer"}), "now"),
            (json!({"delivery": "queue"}), "after_turn"),
            (json!({"when": "After turn"}), "after_turn"),
            (json!({"when": "interrupt"}), "stop_first"),
            (json!({"when": "tomorrow"}), "tomorrow"),
        ] {
            let mut args = json!({"id": "t1", "prompt": "Go on"});
            let more = said.as_object().unwrap().clone();
            args.as_object_mut().unwrap().extend(more);
            assert_eq!(
                n("send_to_thread", args),
                json!({"id": "t1", "prompt": "Go on", "when": when}),
            );
        }
        for tool in ["read_thread", "thread_status"] {
            assert_eq!(
                n(tool, json!({"thread_id": "t1"})),
                json!({"id": "t1"}),
                "{tool}"
            );
        }
        for tool in ["task_status", "task_result", "cancel_task"] {
            assert_eq!(
                n(tool, json!({"task_id": "s1"})),
                json!({"id": "s1"}),
                "{tool}"
            );
        }
        assert_eq!(
            n("handoff", json!({"summary": "Where it stands"})),
            json!({"brief": "Where it stands"})
        );
        assert_eq!(
            n("start_thread", json!({"title": "T", "message": "Do it"})),
            json!({"title": "T", "prompt": "Do it"})
        );
        // Another tool's names aren't touched.
        assert_eq!(
            n("list_threads", json!({"message": "x"})),
            json!({"message": "x"})
        );
    }

    #[test]
    fn watch_video_takes_a_url_or_a_path_as_its_source() {
        for alias in ["url", "path", "file", "video", "src", "link", "uri"] {
            assert_eq!(
                n("watch_video", json!({ alias: "https://x.com/a/status/1" })),
                json!({"source": "https://x.com/a/status/1"}),
                "{alias}"
            );
        }
        assert_eq!(
            n("watch_video", json!({"path": "/v.mp4", "fps": "2"})),
            json!({"source": "/v.mp4", "fps": 2})
        );
    }

    #[test]
    fn a_scroll_by_direction_and_amount_is_a_scroll_in_lines() {
        assert_eq!(
            n(
                "scroll",
                json!({"window_id": "17567", "x": 890, "y": 700, "direction": "down", "amount": "15"})
            ),
            json!({"window_id": 17567, "x": 890, "y": 700, "dy": 15})
        );
        assert_eq!(
            n(
                "scroll",
                json!({"x": 1, "y": 2, "direction": "up", "amount": 30})
            ),
            json!({"x": 1, "y": 2, "dy": -30})
        );
        assert_eq!(
            n(
                "scroll",
                json!({"x": 1, "y": 2, "direction": "Left", "clicks": 4})
            ),
            json!({"x": 1, "y": 2, "dx": -4})
        );
        assert_eq!(
            n(
                "scroll",
                json!({"x": 1, "y": 2, "scroll_direction": "right", "scroll_amount": 2})
            ),
            json!({"x": 1, "y": 2, "dx": 2})
        );
        // A direction alone goes the usual few lines.
        assert_eq!(
            n("scroll", json!({"x": 1, "y": 2, "direction": "down"})),
            json!({"x": 1, "y": 2, "dy": SCROLL_LINES})
        );
        // dx/dy given: they're what counts.
        assert_eq!(
            n(
                "scroll",
                json!({"x": 1, "y": 2, "dy": 3, "direction": "up"})
            ),
            json!({"x": 1, "y": 2, "dy": 3, "direction": "up"})
        );
        // Nonsense stays, for the tool to refuse.
        assert_eq!(
            n("scroll", json!({"x": 1, "y": 2, "direction": "sideways"})),
            json!({"x": 1, "y": 2, "direction": "sideways"})
        );
        // The browser's scroll reads direction itself.
        assert_eq!(
            n(
                "browser_scroll",
                json!({"direction": "down", "amount": 300})
            ),
            json!({"direction": "down", "amount": 300})
        );
    }

    #[test]
    fn a_wait_in_seconds_is_a_wait_in_milliseconds() {
        assert_eq!(n("wait", json!({"seconds": "20"})), json!({"ms": 20000}));
        assert_eq!(
            n("wait", json!({"window_id": "7232", "seconds": 2.5})),
            json!({"window_id": 7232, "ms": 2500})
        );
        assert_eq!(n("sim_wait", json!({"secs": 1})), json!({"ms": 1000}));
        assert_eq!(
            n("browser_wait", json!({"seconds": "4"})),
            json!({"ms": 4000})
        );
        // With something to wait for, seconds is how long to wait for it.
        assert_eq!(
            n("wait", json!({"text": "Done", "seconds": 30})),
            json!({"text": "Done", "timeout_ms": 30000})
        );
        assert_eq!(
            n(
                "browser_wait",
                json!({"selector": "#a", "timeout_seconds": 5})
            ),
            json!({"selector": "#a", "timeout_ms": 5000})
        );
        // ms given: left as it is.
        assert_eq!(
            n("wait", json!({"ms": 300, "seconds": 9})),
            json!({"ms": 300, "seconds": 9})
        );
    }

    #[test]
    fn keys_and_text_come_under_their_usual_names() {
        assert_eq!(
            n("key", json!({"window_id": "17567", "key": "return"})),
            json!({"window_id": 17567, "combo": "return"})
        );
        assert_eq!(
            n("key", json!({"keys": "cmd+a"})),
            json!({"combo": "cmd+a"})
        );
        assert_eq!(
            n("type_text", json!({"value": "hi"})),
            json!({"text": "hi"})
        );
        assert_eq!(n("sim_type", json!({"value": "hi"})), json!({"text": "hi"}));
        assert_eq!(
            n("browser_press", json!({"keys": "Enter"})),
            json!({"key": "Enter"})
        );
        assert_eq!(
            n("browser_type", json!({"ref": "e1", "value": "a"})),
            json!({"ref": "e1", "text": "a"})
        );
        assert_eq!(
            n("browser_open", json!({"href": "a.com"})),
            json!({"url": "a.com"})
        );
        assert_eq!(
            n("browser_select", json!({"ref": "e1", "value": "Rust"})),
            json!({"ref": "e1", "option": "Rust"})
        );
        assert_eq!(
            n("browser_close", json!({"tab_id": "3"})),
            json!({"tab": 3})
        );
        assert_eq!(
            n("transcript_search", json!({"q": "error"})),
            json!({"query": "error"})
        );
    }

    #[test]
    fn numbers_and_flags_sent_as_strings_are_read_as_such() {
        assert_eq!(
            n(
                "click",
                json!({"window_id": "7725", "x": "1376", "y": "756.5", "count": "3"})
            ),
            json!({"window_id": 7725, "x": 1376, "y": 756.5, "count": 3})
        );
        assert_eq!(
            n(
                "screenshot",
                json!({"region": {"x": "645", "y": "335", "width": "200", "height": "210"}})
            ),
            json!({"region": {"x": 645, "y": 335, "width": 200, "height": 210}})
        );
        assert_eq!(
            n("read_thread", json!({"id": "t", "wait": "true"})),
            json!({"id": "t", "wait": true})
        );
        // Text stays text, even when it spells a number or a flag.
        assert_eq!(n("type_text", json!({"text": "42"})), json!({"text": "42"}));
        assert_eq!(
            n("type_text", json!({"text": "true"})),
            json!({"text": "true"})
        );
        // Not numbers: left for the tool to refuse.
        assert_eq!(n("click", json!({"x": "left"})), json!({"x": "left"}));
        // Not an object: nothing to do.
        let mut v = json!("x");
        normalize("click", &mut v);
        assert_eq!(v, json!("x"));
    }

    #[test]
    fn normalizing_twice_changes_nothing_more() {
        for (tool, args) in [
            (
                "scroll",
                json!({"x": 1, "y": 2, "direction": "down", "amount": "15"}),
            ),
            ("wait", json!({"seconds": "20"})),
            (
                "send_to_thread",
                json!({"thread_id": "t", "message": "m", "mode": "steer"}),
            ),
            ("browser_eval", json!({"expression": "1"})),
        ] {
            let once = n(tool, args);
            assert_eq!(n(tool, once.clone()), once, "{tool}");
        }
    }
}
