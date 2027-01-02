//! Claude Code's list of steps, read from its tool calls: `TodoWrite` sends the whole list each
//! time; `TaskCreate` and `TaskUpdate` say one step each, and `TaskList` reads them all back. Their
//! shapes are in Claude Code's documentation (Agent SDK, "Todo tracking" and the tools' types). A
//! call counts once its result says it went through, and only the main agent's own: a sub-agent's
//! list is its own business.
//!
//! Which of them Claude has, if any, goes by its version and model: most sessions now have none,
//! and no list.

use serde_json::Value;
use std::collections::HashMap;
use trek_core::steps::{Change, Said, State};

/// The calls made and not answered yet, by id: the tool and its input.
#[derive(Default)]
pub(crate) struct ListCalls(HashMap<String, (String, Value)>);

impl ListCalls {
    /// What one line of Claude's output says of the list.
    pub(crate) fn read(&mut self, v: &Value) -> Vec<Change> {
        if !v["parent_tool_use_id"].is_null() {
            return vec![];
        }
        let blocks = v["message"]["content"].as_array().into_iter().flatten();
        match v["type"].as_str() {
            Some("assistant") => {
                for b in blocks.filter(|b| b["type"] == "tool_use") {
                    if let (Some(id), Some(name)) = (b["id"].as_str(), b["name"].as_str())
                        && matches!(name, "TodoWrite" | "TaskCreate" | "TaskUpdate" | "TaskList")
                    {
                        let call = (name.to_string(), b["input"].clone());
                        self.0.insert(id.to_string(), call);
                    }
                }
                vec![]
            }
            Some("user") if !self.0.is_empty() => {
                // What the tool gave back beside its words is the message's, whose one result
                // it then is.
                let results: Vec<&Value> = blocks.filter(|b| b["type"] == "tool_result").collect();
                let gave = match results.len() {
                    1 => &v["tool_use_result"],
                    _ => &Value::Null,
                };
                results
                    .into_iter()
                    .filter_map(|r| {
                        let (name, input) = self.0.remove(r["tool_use_id"].as_str()?)?;
                        let refused = r["is_error"] == true || gave["success"] == false;
                        (!refused).then(|| change(&name, &input, gave)).flatten()
                    })
                    .collect()
            }
            // What a turn cut off left unanswered stays so.
            Some("result") => {
                self.0.clear();
                vec![]
            }
            _ => vec![],
        }
    }
}

fn change(name: &str, input: &Value, gave: &Value) -> Option<Change> {
    match name {
        "TodoWrite" => {
            let said = |t: &Value| {
                let text = (text(&t["content"])).or_else(|| text(&t["activeForm"]))?;
                Some(Said {
                    id: None,
                    text,
                    state: state(&t["status"]).unwrap_or_default(),
                })
            };
            let todos = input["todos"].as_array()?;
            Some(Change::All(todos.iter().filter_map(said).collect()))
        }
        "TaskList" => Some(Change::All(
            (gave["tasks"].as_array()?.iter())
                .filter_map(|t| {
                    Some(Said {
                        id: Some(id(&t["id"])?),
                        text: text(&t["subject"])?,
                        state: state(&t["status"]).unwrap_or_default(),
                    })
                })
                .collect(),
        )),
        // Only what it gives back says which one it is.
        "TaskCreate" => Some(Change::Add(Said {
            id: Some(id(&gave["task"]["id"])?),
            text: text(&gave["task"]["subject"]).or_else(|| text(&input["subject"]))?,
            state: State::Pending,
        })),
        "TaskUpdate" => {
            let id = ["taskId", "id", "task_id"]
                .iter()
                .find_map(|k| id(&input[*k]))?;
            if input["status"] == "deleted" {
                return Some(Change::Remove(id));
            }
            let (state, text) = (state(&input["status"]), text(&input["subject"]));
            // (Who has it, and what waits for what, isn't in the list.)
            (state.is_some() || text.is_some()).then_some(Change::Set { id, state, text })
        }
        _ => None,
    }
}

fn text(v: &Value) -> Option<String> {
    (v.as_str().filter(|t| !t.trim().is_empty())).map(str::to_string)
}

fn id(v: &Value) -> Option<String> {
    text(v).or_else(|| v.as_u64().map(|n| n.to_string()))
}

fn state(v: &Value) -> Option<State> {
    Some(match v.as_str()? {
        "pending" => State::Pending,
        "in_progress" => State::Active,
        "completed" => State::Done,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use trek_core::steps::Steps;

    fn call(id: &str, name: &str, input: Value) -> Value {
        json!({"type":"assistant","parent_tool_use_id":null,"message":{"role":"assistant","content":[
            {"type":"tool_use","id":id,"name":name,"input":input}]}})
    }

    fn result(id: &str, gave: Value) -> Value {
        json!({"type":"user","parent_tool_use_id":null,"message":{"role":"user","content":[
            {"type":"tool_result","tool_use_id":id,"content":"ok"}]},"tool_use_result":gave})
    }

    fn list(lines: &[Value]) -> Vec<(String, State)> {
        let (mut calls, mut steps) = (ListCalls::default(), Steps::default());
        for line in lines {
            for c in calls.read(line) {
                steps.apply("claude", c, 0);
            }
        }
        (steps.steps.into_iter())
            .map(|s| (s.text, s.state))
            .collect()
    }

    fn is(text: &str, state: State) -> (String, State) {
        (text.into(), state)
    }

    #[test]
    fn todo_write_is_the_whole_list_once_it_went_through() {
        let todos = json!({"todos":[
            {"content":"Read code","status":"completed","activeForm":"Reading code"},
            {"content":"Fix bug","status":"in_progress","activeForm":"Fixing the bug"},
            {"content":"","status":"pending","activeForm":"Testing"}]});
        let mut calls = ListCalls::default();
        assert!(
            calls
                .read(&call("t1", "TodoWrite", todos.clone()))
                .is_empty()
        );
        assert_eq!(
            list(&[
                call("t1", "TodoWrite", todos.clone()),
                result("t1", json!({}))
            ]),
            [
                is("Read code", State::Done),
                is("Fix bug", State::Active),
                is("Testing", State::Pending)
            ]
        );
        let mut no = result("t1", json!("Error"));
        no["message"]["content"][0]["is_error"] = json!(true);
        assert!(list(&[call("t1", "TodoWrite", todos.clone()), no]).is_empty());
        // A sub-agent's.
        let mut theirs = call("t1", "TodoWrite", todos);
        theirs["parent_tool_use_id"] = json!("toolu_agent");
        assert!(list(&[theirs, result("t1", json!({}))]).is_empty());
    }

    #[test]
    fn tasks_are_made_changed_and_taken_off_one_at_a_time() {
        let create = |call_id: &str, id: &str, subject: &str| {
            [
                call(
                    call_id,
                    "TaskCreate",
                    json!({"subject":subject,"description":"…","activeForm":"Doing it"}),
                ),
                result(call_id, json!({"task":{"id":id,"subject":subject}})),
            ]
        };
        let update = |input: Value, ok: bool| {
            [
                call("u", "TaskUpdate", input.clone()),
                result(
                    "u",
                    json!({"success":ok,"taskId":input["taskId"],"updatedFields":["status"]}),
                ),
            ]
        };
        let mut lines = vec![];
        lines.extend(create("a", "1", "Read"));
        lines.extend(create("b", "2", "Write"));
        lines.extend(create("c", "3", "Test"));
        lines.extend(update(json!({"taskId":"1","status":"in_progress"}), true));
        lines.extend(update(json!({"taskId":"1","status":"completed"}), true));
        lines.extend(update(
            json!({"taskId":"2","status":"in_progress","subject":"Write it"}),
            true,
        ));
        lines.extend(update(json!({"taskId":"3","status":"deleted"}), true));
        lines.extend(update(json!({"taskId":"2","status":"completed"}), false));
        lines.extend(update(json!({"taskId":"2","addBlocks":["1"]}), true));
        let now = [is("Read", State::Done), is("Write it", State::Active)];
        assert_eq!(list(&lines), now);
        // Read back whole.
        lines.push(call("l", "TaskList", json!({})));
        lines.push(result(
            "l",
            json!({"tasks":[
                {"id":"1","subject":"Read","status":"completed","blockedBy":[]},
                {"id":"2","subject":"Write it","status":"completed","blockedBy":[]}]}),
        ));
        assert_eq!(
            list(&lines),
            [is("Read", State::Done), is("Write it", State::Done)]
        );
    }

    /// Without the id the result gives, a later update couldn't be told whose it is.
    #[test]
    fn a_task_with_no_id_is_left_out() {
        let lines = [
            call("a", "TaskCreate", json!({"subject":"Read"})),
            result("a", json!({"content":"Task created"})),
        ];
        assert!(list(&lines).is_empty());
    }
}
