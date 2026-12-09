//! A session's plan: the shortest path from what the learner holds to their goal, as a tutor
//! writes it in a `trek-plan` block (JSON: `goal`, `known` ideas, `steps` with what each
//! `needs`). Trek draws it as a `trek-viz` flow (`to_viz`), and reads the session's trail from the
//! latest plan and the latest card's step (`trail`): which steps are done, which is current.

use super::{Question, as_json, blocks, closed_json, questions_in};
use serde_json::Value;

/// The fence a tutor writes a plan in: ```` ```trek-plan ````.
pub const FENCE: &str = "trek-plan";

/// The title a plan's flow has: "Your path to self-attention".
const TITLE: &str = "Your path to ";

/// Whether a fence's info string names a plan block, however it's spelt: `trek-plan`,
/// `Trek-Plan`, `trek_plan`, `trekplan`, with anything after a space.
pub fn is_plan_fence(info: &str) -> bool {
    let word = info.split_whitespace().next().unwrap_or("");
    let word = word.to_ascii_lowercase().replace('_', "-");
    word == FENCE || word == "trekplan"
}

/// An idea the learner already holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub label: String,
}

/// A step on the path, and the ids (steps or known ideas) it needs first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    pub id: String,
    pub label: String,
    pub needs: Vec<String>,
}

/// A plan: where it goes, what the learner holds, and the steps in the order they're taught (the
/// goal last).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub goal: String,
    pub known: Vec<Node>,
    pub steps: Vec<Step>,
}

impl Plan {
    /// The plan `data` says: a `trek-plan` block's JSON as a model writes it, read as loosely as
    /// a question (`Question::read`): an object literal, other names for the fields (`nodes`,
    /// `path`, `requires`…), steps and known ideas as plain strings, cut off part way. Steps
    /// with no `needs` at all each need the one before. `None` when it has no steps.
    pub fn read(data: &str) -> Option<Plan> {
        let json = as_json(data.trim());
        let value: Value = serde_json::from_str(&json)
            .or_else(|_| serde_json::from_str(&closed_json(&json)))
            .ok()?;
        Plan::from_value(&value)
    }

    fn from_value(value: &Value) -> Option<Plan> {
        let o = match value {
            Value::Array(a) => return a.iter().find_map(Plan::from_value),
            Value::Object(o) => o,
            _ => return None,
        };
        // Wrapped in a key of its own: `{"plan": {...}}`.
        if o.len() == 1
            && let Some(inner @ Value::Object(_)) = o.values().next()
        {
            return Plan::from_value(inner);
        }
        let get = |keys: &[&str]| -> Option<&Value> {
            keys.iter().find_map(|k| {
                o.iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(k))
                    .map(|(_, v)| v)
            })
        };
        let goal = text(get(&["goal", "target", "title", "aim"]));
        let list = |keys: &[&str]| match get(keys) {
            Some(Value::Array(a)) => a.clone(),
            _ => vec![],
        };
        let known: Vec<Node> = list(&["known", "have", "prior", "already", "holds"])
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                let (id, label, _) = node(v)?;
                Some(Node {
                    id: id.unwrap_or_else(|| format!("k{}", i + 1)),
                    label,
                })
            })
            .collect();
        let mut steps: Vec<Step> = vec![];
        for v in list(&["steps", "nodes", "path", "plan"]) {
            let Some((id, label, needs)) = node(&v) else {
                continue;
            };
            let id = id.unwrap_or_else(|| format!("s{}", steps.len() + 1));
            // No `needs` written at all: the step before.
            let needs =
                needs.unwrap_or_else(|| steps.last().map(|s| s.id.clone()).into_iter().collect());
            steps.push(Step { id, label, needs });
        }
        if steps.is_empty() {
            return None;
        }
        let goal = if goal.is_empty() {
            steps.last().map(|s| s.label.clone()).unwrap_or_default()
        } else {
            goal
        };
        Some(Plan { goal, known, steps })
    }

    /// The plan a `trek-viz` flow draws, when it's a plan's (`to_viz`, or a tutor's own flow
    /// titled "Your path to …" as an older guide asked for): known ideas are the nodes in the
    /// `known` group, the rest are steps in order, and each step needs what has an edge to it.
    pub fn from_viz(json: &str) -> Option<Plan> {
        let v: Value = serde_json::from_str(json.trim()).ok()?;
        if v.get("type").and_then(Value::as_str) != Some("flow") {
            return None;
        }
        let title = v.get("title").and_then(Value::as_str)?;
        let goal = title.strip_prefix(TITLE)?.trim().to_string();
        let edges: Vec<(String, String)> = v
            .get("edges")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|e| {
                        Some((
                            e.get("from")?.as_str()?.to_string(),
                            e.get("to")?.as_str()?.to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut plan = Plan {
            goal,
            ..Plan::default()
        };
        for n in v.get("nodes").and_then(Value::as_array)? {
            let id = n
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let label = n
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if n.get("group").and_then(Value::as_str) == Some("known") {
                plan.known.push(Node { id, label });
            } else {
                let needs = edges
                    .iter()
                    .filter(|(_, to)| *to == id)
                    .map(|(from, _)| from.clone())
                    .collect();
                plan.steps.push(Step { id, label, needs });
            }
        }
        (!plan.steps.is_empty()).then_some(plan)
    }
}

/// A value's text: a string, a number or a bool written out; empty for anything else.
fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// A node as a model writes it: a string (its label), or an object with an id, a label and what
/// it needs. (id, label, needs: `None` when it doesn't say). `None` without a label.
fn node(v: &Value) -> Option<(Option<String>, String, Option<Vec<String>>)> {
    let o = match v {
        Value::String(s) if !s.trim().is_empty() => return Some((None, s.trim().into(), None)),
        Value::Object(o) => o,
        _ => return None,
    };
    let get = |keys: &[&str]| -> Option<&Value> {
        keys.iter().find_map(|k| {
            o.iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(k))
                .map(|(_, v)| v)
        })
    };
    let label = text(get(&["label", "title", "name", "text", "idea", "step"]));
    if label.is_empty() {
        return None;
    }
    let id = Some(text(get(&["id", "key"]))).filter(|i| !i.is_empty());
    let needs = get(&[
        "needs",
        "requires",
        "after",
        "deps",
        "depends_on",
        "dependsOn",
        "prerequisites",
        "from",
    ])
    .map(|v| match v {
        Value::Array(a) => a
            .iter()
            .map(|n| text(Some(n)))
            .filter(|n| !n.is_empty())
            .collect(),
        Value::String(s) => s
            .split(',')
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect(),
        _ => vec![],
    });
    Some((id, label, needs))
}

/// Text cut to `max` characters at most, an ellipsis where it was cut.
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// `plan` as the `trek-viz` flow Trek draws: "Your path to <goal>", the known ideas in the
/// `known` group (positive), each step in order with the goal's step (the last) as the accent,
/// and an edge from what each step needs to it. Kept inside the flow's limits (nodes, edges,
/// text), ids made unique.
pub fn to_viz(plan: &Plan) -> String {
    use crate::visualization::{MAX_FLOW_EDGES, MAX_FLOW_NODES, MAX_SHORT_CHARS, MAX_TEXT_CHARS};
    let known = plan.known.len().min(MAX_FLOW_NODES / 3);
    let steps = plan.steps.len().min(MAX_FLOW_NODES - known);
    // Each node's id as the plan has it, and the id the flow gives it.
    let mut ids: Vec<(String, String)> = vec![];
    let mut fresh = |given: &str, fallback: String| -> String {
        let id = if given.is_empty()
            || given.chars().count() > MAX_SHORT_CHARS
            || ids.iter().any(|(_, used)| used == given)
        {
            fallback
        } else {
            given.to_string()
        };
        ids.push((given.to_string(), id.clone()));
        id
    };
    let mut nodes: Vec<Value> = vec![];
    for (i, k) in plan.known.iter().take(known).enumerate() {
        nodes.push(serde_json::json!({
            "id": fresh(&k.id, format!("known-{}", i + 1)),
            "label": cut(&k.label, MAX_TEXT_CHARS),
            "detail": "you have this",
            "group": "known",
            "tone": "positive",
        }));
    }
    for (i, s) in plan.steps.iter().take(steps).enumerate() {
        let mut node = serde_json::json!({
            "id": fresh(&s.id, format!("step-{}", i + 1)),
            "label": cut(&s.label, MAX_TEXT_CHARS),
            "detail": format!("step {}", i + 1),
        });
        if i + 1 == steps {
            node["tone"] = "accent".into();
        }
        nodes.push(node);
    }
    // What each node's plan id is in the flow (the first node with that id).
    let flow_id = |given: &str| -> Option<String> {
        ids.iter()
            .find(|(g, _)| g == given)
            .map(|(_, id)| id.clone())
    };
    let mut edges: Vec<Value> = vec![];
    let step_ids: Vec<String> = ids.iter().skip(known).map(|(_, id)| id.clone()).collect();
    for (s, to) in plan.steps.iter().take(steps).zip(&step_ids) {
        for need in &s.needs {
            if let Some(from) = flow_id(need).filter(|f| f != to)
                && edges.len() < MAX_FLOW_EDGES
                && !edges
                    .iter()
                    .any(|e| e["from"] == from.as_str() && e["to"] == to.as_str())
            {
                edges.push(serde_json::json!({ "from": from, "to": to }));
            }
        }
    }
    let n = plan.steps.len();
    serde_json::json!({
        "version": 1,
        "title": cut(&format!("{TITLE}{}", plan.goal), MAX_TEXT_CHARS),
        "summary": cut(&format!(
            "{n} step{} from what you already hold to {}.",
            if n == 1 { "" } else { "s" },
            plan.goal
        ), MAX_TEXT_CHARS),
        "type": "flow",
        "nodes": nodes,
        "edges": edges,
    })
    .to_string()
}

/// Where a card's `step` says the learner is: "Step 3 of 8 · Scaled scores" is (3, 8, "Scaled
/// scores"); "Question 2 of 10" is (2, 10, ""). `None` without "k of n" (n above 0).
pub fn step_of(step: &str) -> Option<(usize, usize, String)> {
    let re = regex::Regex::new(r"(?i)(\d+)\s*(?:of|/)\s*(\d+)").ok()?;
    let m = re.captures(step)?;
    let k: usize = m[1].parse().ok()?;
    let n: usize = m[2].parse().ok()?;
    if n == 0 {
        return None;
    }
    let rest = &step[m.get(0)?.end()..];
    let label = rest
        .trim_start()
        .trim_start_matches(['·', '-', '—', '–', ':', '|', '•'])
        .trim()
        .to_string();
    Some((k, n, label))
}

/// Where a step stands on the trail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Done,
    Current,
    Ahead,
}

/// A session's trail: the latest plan's steps, each marked, and where the learner is (`at` of
/// `of`, from 1; 0 before the first step).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trail {
    pub goal: String,
    pub steps: Vec<(String, Mark)>,
    pub at: usize,
    pub of: usize,
}

/// Every plan in `text` (an answer), with where its block starts: `trek-plan` blocks, and the
/// flows Trek drew from them (`Plan::from_viz`).
fn plans_in(text: &str) -> Vec<(usize, Plan)> {
    blocks(text)
        .into_iter()
        .filter_map(|(at, info, body)| {
            let lang = info
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let plan = if is_plan_fence(info) {
                Plan::read(body)
            } else if lang == "trek-viz" {
                Plan::from_viz(body)
            } else {
                None
            };
            plan.map(|p| (at, p))
        })
        .collect()
}

/// The session's trail from its tutor's answers (`answers`, in thread order, as the thread keeps
/// them): the latest plan, and the step of the latest card at or after it. A step whose label is
/// one of the plan's is that step; otherwise the card's own "k of n" says where. `None` before
/// there's a plan.
pub fn trail(answers: &[&str]) -> Option<Trail> {
    let (from, at_in, plan) = answers
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, a)| plans_in(a).pop().map(|(at, p)| (i, at, p)))?;
    let mut asked: Vec<Question> = vec![];
    for (j, a) in answers[from..].iter().enumerate() {
        asked.extend(
            questions_in(a)
                .into_iter()
                .filter(|(at, q)| (j > 0 || *at > at_in) && step_of(&q.step).is_some())
                .map(|(_, q)| q),
        );
    }
    let latest = asked.pop();
    let of = plan.steps.len();
    let at = match latest.as_ref().and_then(|q| step_of(&q.step)) {
        None => 0,
        Some((k, _, label)) => {
            let named = plan.steps.iter().position(|s| {
                !label.is_empty() && s.label.trim().eq_ignore_ascii_case(label.trim())
            });
            named.map_or(k.min(of), |i| i + 1)
        }
    };
    let steps = plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mark = match (i + 1).cmp(&at) {
                std::cmp::Ordering::Less => Mark::Done,
                std::cmp::Ordering::Equal => Mark::Current,
                std::cmp::Ordering::Greater => Mark::Ahead,
            };
            (s.label.clone(), mark)
        })
        .collect();
    Some(Trail {
        goal: plan.goal,
        steps,
        at,
        of,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = r#"{"goal": "Self-attention", "known": [{"id": "k1", "label": "Softmax over a row"}],
 "steps": [{"id": "s1", "label": "Dot products as similarity", "needs": []},
           {"id": "s2", "label": "Scaling by √d", "needs": ["s1"]},
           {"id": "s3", "label": "Weighted sum of values", "needs": ["s2", "k1"]}]}"#;

    #[test]
    fn a_plan_is_read_as_written_or_loosely() {
        let p = Plan::read(PLAN).expect("a plan");
        assert_eq!(p.goal, "Self-attention");
        assert_eq!(
            p.known,
            [Node {
                id: "k1".into(),
                label: "Softmax over a row".into()
            }]
        );
        assert_eq!(p.steps.len(), 3);
        assert_eq!(p.steps[2].needs, ["s2", "k1"]);
        // An object literal, steps as strings (each needing the one before), known as strings.
        let loose = "{goal: 'Chain rule', known: ['Derivatives of powers',], steps: ['Inner and outer', 'Rate times rate', 'Chain rule'],}";
        let p = Plan::read(loose).unwrap();
        assert_eq!(p.known[0].id, "k1");
        assert_eq!(
            p.steps.iter().map(|s| s.needs.clone()).collect::<Vec<_>>(),
            [vec![], vec!["s1".to_string()], vec!["s2".to_string()]]
        );
        // Other names, wrapped, cut off part way.
        let other = r#"{"plan": {"target": "X", "nodes": [{"key": "a", "title": "A", "requires": "b, c"}]}}"#;
        let p = Plan::read(other).unwrap();
        assert_eq!((p.goal.as_str(), p.steps[0].id.as_str()), ("X", "a"));
        assert_eq!(p.steps[0].needs, ["b", "c"]);
        let cut =
            r#"{"goal": "G", "steps": [{"id": "s1", "label": "One"}, {"id": "s2", "label": "Tw"#;
        assert_eq!(Plan::read(cut).unwrap().steps[1].label, "Tw");
        // No goal: the last step is it. No steps: no plan.
        assert_eq!(Plan::read(r#"{"steps": ["A", "B"]}"#).unwrap().goal, "B");
        assert_eq!(Plan::read(r#"{"goal": "G", "steps": []}"#), None);
        assert_eq!(Plan::read("not a plan"), None);
    }

    #[test]
    fn a_plan_draws_as_a_flow_trek_can_draw_and_reads_back() {
        let p = Plan::read(PLAN).unwrap();
        let viz = to_viz(&p);
        let drawn = crate::visualization::parse(&viz).expect("a flow Trek draws");
        assert_eq!(drawn.title, "Your path to Self-attention");
        let v: Value = serde_json::from_str(&viz).unwrap();
        let nodes = v["nodes"].as_array().unwrap();
        assert_eq!(nodes[0]["group"], "known");
        assert_eq!(nodes[0]["tone"], "positive");
        assert_eq!(nodes[3]["tone"], "accent");
        assert_eq!(nodes[1].get("tone"), None);
        assert_eq!(v["edges"].as_array().unwrap().len(), 3);
        assert_eq!(Plan::from_viz(&viz), Some(p));
        // Ids that clash or run long are made fresh; a need nothing names draws no edge.
        let messy = Plan {
            goal: "G".into(),
            known: vec![Node {
                id: "a".into(),
                label: "K".into(),
            }],
            steps: vec![
                Step {
                    id: "a".into(),
                    label: "One".into(),
                    needs: vec!["missing".into()],
                },
                Step {
                    id: "x".repeat(60),
                    label: "Two".into(),
                    needs: vec!["a".into()],
                },
            ],
        };
        let viz = to_viz(&messy);
        assert!(crate::visualization::parse(&viz).is_ok(), "{viz}");
        // A flow that isn't a plan's isn't read as one.
        assert_eq!(
            Plan::from_viz(
                r#"{"version":1,"title":"Routes","summary":"","type":"flow","nodes":[{"id":"a","label":"A"}],"edges":[]}"#
            ),
            None
        );
    }

    #[test]
    fn a_cards_step_says_where_the_learner_is() {
        assert_eq!(
            step_of("Step 3 of 8 · Scaled scores"),
            Some((3, 8, "Scaled scores".into()))
        );
        assert_eq!(step_of("Question 2 of 10"), Some((2, 10, String::new())));
        assert_eq!(step_of("S2/4 — Expand"), Some((2, 4, "Expand".into())));
        assert_eq!(step_of(""), None);
        assert_eq!(step_of("Step 1 of 0"), None);
    }

    #[test]
    fn the_trail_is_the_latest_plan_and_the_latest_step_after_it() {
        let card = |step: &str| {
            format!(
                "```trek-study\n{{\"kind\": \"check\", \"step\": \"{step}\", \"prompt\": \"Why?\", \"options\": []}}\n```"
            )
        };
        let plan = format!(
            "Here's the path.\n\n```trek-plan\n{PLAN}\n```\n\nStep 1 first:\n\n{}",
            card("Step 1 of 3 · Dot products as similarity")
        );
        // No plan yet: no trail.
        assert_eq!(trail(&["Probe.", &card("")]), None);
        let t = trail(&["Probe.", &plan]).unwrap();
        assert_eq!((t.at, t.of, t.goal.as_str()), (1, 3, "Self-attention"));
        assert_eq!(
            t.steps.iter().map(|(_, m)| *m).collect::<Vec<_>>(),
            [Mark::Current, Mark::Ahead, Mark::Ahead]
        );
        // A later card by the step's label; drawn as the thread keeps it (expanded) all the same.
        let later = card("Step 3 of 3 · Weighted sum of values");
        let kept = crate::study::expand_cards(&plan).unwrap();
        assert!(kept.contains("```trek-viz\n") && !kept.contains("trek-plan"));
        let t = trail(&[
            &kept,
            "Teaching.",
            &crate::study::expand_cards(&later).unwrap(),
        ])
        .unwrap();
        assert_eq!(t.at, 3);
        assert_eq!(
            t.steps.iter().map(|(_, m)| *m).collect::<Vec<_>>(),
            [Mark::Done, Mark::Done, Mark::Current]
        );
        // A label the plan doesn't have: the card's own numbers.
        let t = trail(&[&plan, &card("Step 2 of 3 · Something else")]).unwrap();
        assert_eq!(t.at, 2);
        // A card before the plan in the same answer doesn't count.
        let before = format!(
            "{}\n\n```trek-plan\n{PLAN}\n```",
            card("Step 2 of 3 · Scaling by √d")
        );
        assert_eq!(trail(&[&before]).unwrap().at, 0);
        // Re-planned: the new plan, and nothing before it.
        let replan =
            "```trek-plan\n{\"goal\": \"Heads\", \"steps\": [\"One head\", \"Many heads\"]}\n```";
        let t = trail(&[&plan, &later, replan]).unwrap();
        assert_eq!((t.goal.as_str(), t.at, t.of), ("Heads", 0, 2));
    }
}
