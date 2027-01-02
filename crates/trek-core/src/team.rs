//! The job several agents work on, as far as it's the same wherever it's read: how far each is,
//! by the to-do list it keeps, and the board they share (`board`).

mod board;
pub use board::*;

use crate::store::ToolStatus;

/// How far an agent is with its own to-do list: a step is done, under way or still to come.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Steps {
    pub done: usize,
    pub under_way: usize,
    pub all: usize,
}

impl Steps {
    /// Read from a plan update's output: a line a step, marked ✓, → or ○
    /// (`trek_agents::plan_row`). `None` for any other output.
    pub fn read(output: &str) -> Option<Steps> {
        let mut steps = Steps::default();
        for line in output.lines() {
            match line.split_once(' ')?.0 {
                "✓" => steps.done += 1,
                "→" => steps.under_way += 1,
                "○" => {}
                _ => return None,
            }
            steps.all += 1;
        }
        (steps.all > 0).then_some(steps)
    }

    /// From the calls of an agent's turn, oldest first, each a title, its detail, its output and
    /// how it went: whole lists ("Update plan"), or Claude Code's tasks, made and moved on one by
    /// one.
    pub fn of<'a>(
        calls: impl Iterator<Item = (&'a str, &'a str, &'a str, ToolStatus)>,
    ) -> Option<Steps> {
        let mut list = None;
        let mut tasks: Vec<(String, String)> = vec![];
        for (title, detail, output, status) in calls {
            match title {
                _ if status == ToolStatus::Denied => {}
                // A task moves once the call that moves it has gone through.
                "TaskUpdate" if status != ToolStatus::Done => {}
                // Codex says why first, a blank line above.
                "Update plan" => {
                    let steps = output.rsplit("\n\n").next().and_then(Steps::read);
                    list = steps.or(list);
                }
                "TaskCreate" => {
                    let id = (output.strip_prefix("Task #"))
                        .and_then(|o| o.split_once(" created"))
                        .map(|(id, _)| id.to_string());
                    tasks.extend(id.map(|id| (id, String::new())));
                }
                "TaskUpdate" => {
                    let Ok(said) = serde_json::from_str::<serde_json::Value>(detail) else {
                        continue;
                    };
                    let (id, status) = (said["taskId"].as_str(), said["status"].as_str());
                    if status == Some("deleted") {
                        tasks.retain(|(t, _)| Some(t.as_str()) != id);
                    } else if let (Some(status), Some(task)) = (
                        status,
                        tasks.iter_mut().find(|(t, _)| Some(t.as_str()) == id),
                    ) {
                        task.1 = status.to_string();
                    }
                }
                _ => {}
            }
        }
        let are = |status: &str| tasks.iter().filter(|(_, s)| s == status).count();
        list.or_else(|| {
            (!tasks.is_empty()).then(|| Steps {
                done: are("completed"),
                under_way: are("in_progress"),
                all: tasks.len(),
            })
        })
    }

    /// Its agent is done, and so is the step it was on.
    pub fn ended(self) -> Steps {
        Steps {
            done: self.done + self.under_way,
            under_way: 0,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_read_from_a_to_do_list_and_nothing_else() {
        let steps = |done, under_way, all| {
            Some(Steps {
                done,
                under_way,
                all,
            })
        };
        assert_eq!(
            Steps::read("✓ Read it\n→ Write it\n○ Test it"),
            steps(1, 1, 3)
        );
        assert_eq!(Steps::read("✓ Read it"), steps(1, 0, 1));
        for other in ["", "12 passed", "✓ one\nDone in 3 s", "✓"] {
            assert_eq!(Steps::read(other), None, "{other:?}");
        }
    }

    #[test]
    fn steps_come_from_lists_and_from_tasks() {
        let of = |calls: &[(&'static str, &'static str, &'static str)]| {
            Steps::of(calls.iter().map(|(t, d, o)| (*t, *d, *o, ToolStatus::Done)))
                .map(|s| (s.done, s.under_way, s.all))
        };
        let list = ("Update plan", "", "Tests next.\n\n✓ Read it\n→ Write it");
        assert_eq!(
            of(&[("Update plan", "", "○ Read it"), list]),
            Some((1, 1, 2))
        );
        // A test run's ticks are no to-do list.
        assert_eq!(of(&[("Run command", "pnpm test", "✓ a\n✓ b")]), None);
        let made = |n| ("TaskCreate", "{}", n);
        let moved = |said| ("TaskUpdate", said, "Updated task");
        let tasks = [
            made("Task #1 created successfully: Read it"),
            made("Task #2 created successfully: Write it"),
            made("Task #3 created successfully: Drop it"),
            moved(r#"{"taskId":"1","status":"completed"}"#),
            moved(r#"{"taskId":"2","status":"in_progress"}"#),
            moved(r#"{"taskId":"3","status":"deleted"}"#),
            moved(r#"{"taskId":"9","status":"completed"}"#),
        ];
        assert_eq!(of(&tasks), Some((1, 1, 2)));
        let steps = Steps::read("✓ Read it\n→ Write it").unwrap().ended();
        assert_eq!((steps.done, steps.under_way), (2, 0));
        // One that failed, or hasn't gone through yet, moved nothing.
        for status in [ToolStatus::Failed, ToolStatus::Running, ToolStatus::Denied] {
            let (made, moved) = (tasks[0], tasks[3]);
            let calls = [
                (made.0, made.1, made.2, ToolStatus::Done),
                (moved.0, moved.1, "", status),
            ];
            let steps = Steps::of(calls.into_iter()).unwrap();
            assert_eq!((steps.done, steps.all), (0, 1), "{status:?}");
        }
    }
}
