//! The list of steps an agent works through (its plan, or to-do list), as it last said it: which are
//! done, which it's on, what was added on the way, and how long each took where Trek saw it both
//! start and end. The composer draws it (`trek-app`'s `composer/steps_bar.rs`); the store keeps it
//! for after a restart.

use serde::{Deserialize, Serialize};

/// Where a step stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Pending,
    Active,
    Done,
}

/// A step as an agent says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// The agent's own name for it, where it has one: told apart by that, and by its words
    /// otherwise.
    pub id: Option<String>,
    pub text: String,
    pub state: State,
}

/// What an agent said of its list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The whole list, in place of the last one. None in it: there's no list any more.
    All(Vec<Said>),
    /// One more step, after the rest.
    Add(Said),
    /// What changed of step `id`.
    Set {
        id: String,
        state: Option<State>,
        text: Option<String>,
    },
    /// Step `id` is off the list.
    Remove(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    pub text: String,
    pub state: State,
    /// It joined a list that was under way.
    pub added: bool,
    /// When Trek saw it start (unix ms), while it's the one the agent is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub began: Option<i64>,
    /// How long it took (ms), where Trek saw it start and end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub took: Option<i64>,
}

/// Where a list stands, for its one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// The agent is on this step (an index).
    On(usize),
    /// So many are done, and it's on none of them.
    Done(usize),
    /// All are.
    All,
}

/// An agent's list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Steps {
    /// The agent whose it is (`AgentId::key`): another one in the thread has a list of its own.
    pub agent: String,
    pub steps: Vec<Step>,
    /// The user has asked for something else since. The agent may still go on with it, and then it
    /// shows again.
    pub past: bool,
}

/// The most of a step's words that are kept.
const WORDS: usize = 500;

/// A step's words on one line.
fn words(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(WORDS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

impl Step {
    fn new(said: Said, now: i64) -> Step {
        Step {
            id: said.id,
            text: words(&said.text),
            began: (said.state == State::Active).then_some(now),
            state: said.state,
            ..Step::default()
        }
    }

    /// It's in `state` now.
    fn go(&mut self, state: State, now: i64) {
        let was = std::mem::replace(&mut self.state, state);
        if was == state {
            return;
        }
        let began = self.began.take();
        self.took = None;
        match state {
            State::Pending => {}
            State::Active => self.began = Some(now),
            // (A clock set back meanwhile measured nothing.)
            State::Done => self.took = began.map(|b| now - b).filter(|t| *t >= 0),
        }
    }
}

impl Steps {
    /// Take in what `agent` said at `now`. Whether anything changed.
    pub fn apply(&mut self, agent: &str, change: Change, now: i64) -> bool {
        let before = self.clone();
        if self.agent != agent {
            *self = Steps {
                agent: agent.to_string(),
                ..Steps::default()
            };
        }
        match change {
            Change::All(list) => self.replace(list, now),
            Change::Add(said) if !said.text.trim().is_empty() => {
                // The agent counts from one again, or begins something else once all was done.
                if self.find(said.id.as_deref()).is_some() || self.past && self.all_done() {
                    self.steps.clear();
                }
                let added = self.under_way();
                self.steps.push(Step {
                    added,
                    ..Step::new(said, now)
                });
                self.past = false;
            }
            Change::Add(_) => {}
            Change::Set { id, state, text } => {
                let Some(ix) = self.find(Some(&id)) else {
                    return *self != before;
                };
                if let Some(text) = text.map(|t| words(&t)).filter(|t| !t.is_empty()) {
                    self.steps[ix].text = text;
                }
                if let Some(state) = state {
                    self.steps[ix].go(state, now);
                }
                self.past = false;
            }
            Change::Remove(id) => {
                let Some(ix) = self.find(Some(&id)) else {
                    return *self != before;
                };
                self.steps.remove(ix);
            }
        }
        *self != before
    }

    fn find(&self, id: Option<&str>) -> Option<usize> {
        let id = id?;
        self.steps.iter().position(|s| s.id.as_deref() == Some(id))
    }

    /// Anything on it has started.
    fn under_way(&self) -> bool {
        self.steps.iter().any(|s| s.state != State::Pending)
    }

    fn all_done(&self) -> bool {
        self.steps.iter().all(|s| s.state == State::Done)
    }

    /// The agent sent its whole list again. Each step is the one it was before, by the agent's id
    /// for it or else by its words; one put in the place of another is that one reworded, unless
    /// their ids say otherwise, and only what's over and above was added.
    fn replace(&mut self, list: Vec<Said>, now: i64) {
        let under_way = self.under_way();
        let old = std::mem::take(&mut self.steps);
        let list: Vec<Said> = (list.into_iter())
            .map(|s| Said {
                text: words(&s.text),
                ..s
            })
            .filter(|s| !s.text.is_empty())
            .collect();
        let mut left: Vec<bool> = vec![true; old.len()];
        let same: Vec<Option<usize>> = list
            .iter()
            .map(|new| {
                let ix = (old.iter().zip(&left)).position(|(o, left)| {
                    *left
                        && match (&o.id, &new.id) {
                            (Some(a), Some(b)) => a == b,
                            _ => o.text == new.text,
                        }
                })?;
                left[ix] = false;
                Some(ix)
            })
            .collect();
        // Nothing of the old one is left: another list, none of it added to anything.
        let under_way = under_way && same.iter().any(Option::is_some);
        let unchanged = same.len() == old.len() && same.iter().all(Option::is_some);
        // The old list's place the new one has come to, for what was reworded there.
        let mut at = 0;
        self.steps = list
            .into_iter()
            .zip(same)
            .map(|(new, was)| {
                if let Some(ix) = was {
                    at = ix + 1;
                    let mut step = Step {
                        id: new.id.or_else(|| old[ix].id.clone()),
                        text: new.text,
                        ..old[ix].clone()
                    };
                    step.go(new.state, now);
                    return step;
                }
                let instead =
                    (old.get(at)).filter(|o| left[at] && (o.id.is_none() || new.id.is_none()));
                at += usize::from(instead.is_some());
                let mut step = Step::new(new, now);
                step.added = match instead {
                    Some(o) => under_way && o.added,
                    None => under_way,
                };
                // Reworded while the agent was on it, or something else: how long is unknown.
                if instead.is_some_and(|o| o.state == State::Active) {
                    step.began = None;
                }
                step
            })
            .collect();
        // One that was finished, said again once the user has gone on, is still finished.
        let again = unchanged && self.all_done() && old.iter().all(|s| s.state == State::Done);
        self.past &= again;
    }

    /// The turn is over, or Trek was closed: nothing is being worked on, and how long the step the
    /// agent was on takes won't be known.
    pub fn rest(&mut self) {
        for s in &mut self.steps {
            s.began = None;
        }
    }

    /// Whether `agent`, in the thread now, has a list to show.
    pub fn shows(&self, agent: &str) -> bool {
        !self.past && !self.steps.is_empty() && self.agent == agent
    }

    /// Where it stands, with the agent `working` or not: between turns it's on no step.
    pub fn stands(&self, working: bool) -> Stands {
        let on = (self.steps.iter()).position(|s| working && s.state == State::Active);
        match on {
            Some(ix) => Stands::On(ix),
            None if self.all_done() => Stands::All,
            None => Stands::Done(
                (self.steps.iter())
                    .filter(|s| s.state == State::Done)
                    .count(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::State::{Active, Done, Pending};
    use super::*;

    fn all(list: &[(&str, State)]) -> Change {
        Change::All(
            list.iter()
                .map(|(text, state)| Said {
                    id: None,
                    text: text.to_string(),
                    state: *state,
                })
                .collect(),
        )
    }

    fn add(id: &str, text: &str) -> Change {
        Change::Add(Said {
            id: Some(id.into()),
            text: text.into(),
            state: Pending,
        })
    }

    fn set(id: &str, state: State) -> Change {
        Change::Set {
            id: id.into(),
            state: Some(state),
            text: None,
        }
    }

    /// Each change, a second after the last.
    fn told(changes: impl IntoIterator<Item = Change>) -> Steps {
        let mut steps = Steps::default();
        for (i, c) in changes.into_iter().enumerate() {
            steps.apply("a", c, i as i64 * 1000);
        }
        steps
    }

    fn took(s: &Steps) -> Vec<Option<i64>> {
        s.steps.iter().map(|s| s.took).collect()
    }

    fn added(s: &Steps) -> Vec<&str> {
        (s.steps.iter().filter(|s| s.added))
            .map(|s| s.text.as_str())
            .collect()
    }

    #[test]
    fn a_step_has_a_time_only_where_it_was_seen_to_start_and_end() {
        let s = told([
            all(&[("A", Active), ("B", Pending), ("C", Pending)]),
            all(&[("A", Done), ("B", Active), ("C", Pending)]),
            all(&[("A", Done), ("B", Active), ("C", Pending)]),
            all(&[("A", Done), ("B", Done), ("C", Done)]),
        ]);
        // C was never said to start: ticked along with B, whose time it isn't.
        assert_eq!(took(&s), [Some(1000), Some(2000), None]);
        let s = told([all(&[("A", Pending)]), all(&[("A", Done)])]);
        assert_eq!(took(&s), [None], "never seen to start");
        let s = told([all(&[("A", Done), ("B", Active)])]);
        assert_eq!(took(&s), [None, None], "a list that came late");

        let mut s = told([all(&[("A", Active)])]);
        s.apply("a", all(&[("A", Done)]), -5000);
        assert_eq!(took(&s), [None], "the clock was set back");
    }

    #[test]
    fn a_turn_that_ends_leaves_no_step_under_way_and_no_time_for_it() {
        let mut s = told([all(&[("A", Done), ("B", Active), ("C", Pending)])]);
        assert_eq!(s.stands(true), Stands::On(1));
        s.rest();
        assert_eq!(s.stands(false), Stands::Done(1));
        // It goes on with it in the next turn.
        s.apply(
            "a",
            all(&[("A", Done), ("B", Active), ("C", Pending)]),
            9000,
        );
        assert_eq!(s.steps[1].began, None);
        s.apply("a", all(&[("A", Done), ("B", Done), ("C", Active)]), 9500);
        assert_eq!(took(&s), [None, None, None]);
        s.apply("a", all(&[("A", Done), ("B", Done), ("C", Done)]), 9700);
        assert_eq!(took(&s), [None, None, Some(200)]);
        assert_eq!(s.stands(true), Stands::All);
    }

    #[test]
    fn only_what_joins_a_list_under_way_was_added() {
        let first = all(&[("A", Active), ("B", Pending)]);
        let s = told([
            first.clone(),
            all(&[("A", Done), ("New", Active), ("B", Pending)]),
        ]);
        assert_eq!(added(&s), ["New"]);
        // It stays so as the list goes on.
        let s = told([
            first.clone(),
            all(&[("A", Done), ("New", Active), ("B", Pending)]),
            all(&[("A", Done), ("New", Done), ("B", Active)]),
        ]);
        assert_eq!(added(&s), ["New"]);
        assert_eq!(took(&s), [Some(1000), Some(1000), None]);

        let s = told([
            all(&[("A", Pending)]),
            all(&[("A", Pending), ("B", Pending)]),
        ]);
        assert!(added(&s).is_empty(), "nothing had started");
        let s = told([
            first.clone(),
            all(&[("X", Active), ("Y", Pending), ("Z", Pending)]),
        ]);
        assert!(added(&s).is_empty(), "another list altogether");
        let s = told([
            first.clone(),
            all(&[("New", Active), ("A", Done), ("B", Pending)]),
            all(&[("X", Active), ("Y", Pending), ("Z", Pending)]),
        ]);
        assert!(added(&s).is_empty(), "nor what took an added one's place");
        assert_eq!(s.steps.len(), 3);
    }

    #[test]
    fn a_step_put_in_anothers_place_is_that_one_reworded() {
        let s = told([
            all(&[("A", Done), ("B", Active), ("C", Pending)]),
            all(&[("A", Done), ("B, all of it", Active), ("D", Pending)]),
            all(&[("A", Done), ("B, all of it", Done), ("D", Active)]),
        ]);
        assert!(added(&s).is_empty());
        assert_eq!(took(&s), [None, None, None], "perhaps it's another step");
        // One reworded, and one more.
        let s = told([
            all(&[("A", Active), ("B", Pending)]),
            all(&[("A", Active), ("B2", Pending), ("C", Pending)]),
        ]);
        assert_eq!(added(&s), ["C"]);
    }

    #[test]
    fn a_step_with_an_id_of_its_own_is_no_other_reworded() {
        let list = |steps: &[(&str, State)]| {
            let said = |(id, state): &(&str, State)| Said {
                id: Some(id.to_string()),
                text: format!("Step {id}"),
                state: *state,
            };
            Change::All(steps.iter().map(said).collect())
        };
        let s = told([
            list(&[("a", Done), ("b", Active)]),
            list(&[("a", Done), ("c", Active)]),
            list(&[("a", Done), ("c", Done)]),
        ]);
        assert_eq!(took(&s), [None, Some(1000)]);
        assert_eq!(added(&s), ["Step c"]);
    }

    #[test]
    fn another_finished_list_shows_however_long_the_last_one_was() {
        let mut s = told([all(&[("A", Done), ("B", Done)])]);
        s.past = true;
        s.apply("a", all(&[("B", Done), ("A", Done)]), 1000);
        assert!(!s.shows("a"), "the same one again");
        s.apply("a", all(&[("A", Done), ("C", Done)]), 2000);
        assert!(s.shows("a"));
    }

    #[test]
    fn a_list_can_shrink_be_reordered_and_go() {
        let mut s = told([
            all(&[("A", Active), ("B", Pending), ("C", Pending)]),
            all(&[("A", Done), ("C", Active)]),
        ]);
        assert_eq!(took(&s), [Some(1000), None]);
        assert!(added(&s).is_empty());
        assert_eq!(s.stands(true), Stands::On(1));
        s.apply("a", all(&[("C", Active), ("A", Done)]), 3000);
        assert_eq!(took(&s), [None, Some(1000)]);
        assert_eq!(s.steps[0].began, Some(1000));
        assert!(s.apply("a", all(&[("  ", Active)]), 3000));
        assert!(!s.shows("a"), "no words, no step");
    }

    #[test]
    fn two_steps_of_the_same_words_stay_two() {
        let s = told([
            all(&[("Test", Active), ("Fix", Pending), ("Test", Pending)]),
            all(&[("Test", Done), ("Fix", Active), ("Test", Pending)]),
        ]);
        assert_eq!(took(&s), [Some(1000), None, None]);
        assert_eq!(s.steps[2].state, Pending);
    }

    #[test]
    fn steps_told_one_at_a_time_make_the_same_list() {
        let s = told([
            add("1", "A"),
            add("2", "B"),
            set("1", Active),
            set("1", Done),
            add("3", "C"),
            set("2", Active),
            set("2", Done),
            Change::Set {
                id: "3".into(),
                state: None,
                text: Some("C, properly".into()),
            },
        ]);
        assert_eq!(took(&s), [Some(1000), Some(1000), None]);
        assert_eq!(added(&s), ["C, properly"]);
        let mut s = s;
        assert!(!s.apply("a", set("9", Done), 0), "one Trek never heard of");
        assert!(s.apply("a", Change::Remove("3".into()), 0));
        assert_eq!(s.stands(true), Stands::All);
        // Counting from one again: a new list.
        s.apply("a", add("1", "Z"), 0);
        assert_eq!(s.steps.len(), 1);
        assert!(!s.steps[0].added);
    }

    #[test]
    fn a_list_from_before_shows_again_only_when_the_agent_goes_on_with_it() {
        let mut s = told([add("1", "A"), add("2", "B"), set("1", Done)]);
        assert!(s.shows("a") && !s.shows("another agent"));
        s.past = true;
        assert!(!s.shows("a"));
        s.apply("a", set("2", Active), 0);
        assert!(s.shows("a"));
        s.apply("a", set("2", Done), 0);
        s.past = true;
        // Only read again.
        let again = all(&[("A", Done), ("B", Done)]);
        s.apply("a", again, 0);
        assert!(!s.shows("a"));
        // And something else begun: what was done before isn't part of it.
        s.apply("a", add("3", "C"), 0);
        assert_eq!(s.steps.len(), 1);
        assert!(s.shows("a"));
        // Another agent's is its own, and it has none for a step Trek never heard of.
        assert!(s.clone().apply("b", set("1", Done), 0));
        s.apply("b", all(&[("C", Done), ("D", Active)]), 0);
        assert!(s.shows("b") && added(&s).is_empty());
    }

    #[test]
    fn words_come_on_one_line_and_not_without_end() {
        let s = told([all(&[
            ("Read\n  the\tfile ", Active),
            ("é".repeat(900).as_str(), Pending),
        ])]);
        assert_eq!(s.steps[0].text, "Read the file");
        assert_eq!(s.steps[1].text.chars().count(), WORDS + 1);
    }
}
