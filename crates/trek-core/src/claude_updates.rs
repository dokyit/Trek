//! What Claude writes between two tool calls. From Opus 5.5, Sonnet 5.5 and the first Fable on,
//! the API sends such text as a `thinking` block of its own, right before the call it introduces,
//! holding a sentence or two in place of the words themselves (shorter remarks stay `text`).
//! It's meant for the user, so it's a message, not a thought. Older models send it as `text`.
//!
//! Reasoning comes in `thinking` blocks too. Claude Code leaves those empty unless the user has it
//! show summaries of them (`showThinkingSummaries`). Then an update is told from a thought by its
//! place: it's the second of two in a row, before a call.

/// Added to a Claude session's notes: the words themselves never reach Trek, only the summary, so
/// a draft or a question written between two calls would be lost to the user. Tried on Opus 5.6
/// (Claude Code 2.1.358) with a draft asked for between two calls: whole in the final message
/// three times out of three, and none out of three without it.
pub const AGENT_NOTE: &str = "Text you write between tool calls may reach the user only as a \
    one-line summary. What they must read in full (a draft, a question, steps) goes in your final \
    message, after the last tool call.";

/// Whether `model` sends its text between tool calls as `thinking` blocks.
pub fn sends_updates(model: &str) -> bool {
    crate::catalog::claude_version(model).is_some_and(|(family, version)| match family.as_str() {
        "opus" | "sonnet" => version >= (5, 5),
        "fable" | "mythos" => true,
        _ => false,
    })
}

/// What a `thinking` block turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meant {
    /// For the user: a message.
    Update(String),
    Thought(String),
}

/// Reads one conversation's `thinking` blocks as they come. A block is held until what follows
/// it says what it was.
#[derive(Debug, Default)]
pub struct Updates {
    /// The model answering sends updates.
    on: bool,
    held: Option<String>,
    /// Another thought came right before the one held.
    second: bool,
    /// The session shows summaries of its reasoning: one was seen where no update goes.
    summaries: bool,
}

impl Updates {
    /// Whether blocks are held: off for a model that sends no updates, whose thoughts are thoughts.
    pub fn on(&self) -> bool {
        self.on
    }

    /// A message by `model` begins. Gives back what the one before left.
    pub fn message(&mut self, model: &str) -> Option<Meant> {
        let left = self.end();
        self.on = sends_updates(model);
        left
    }

    /// A whole `thinking` block. Gives back the one before it: a thought, as another follows.
    pub fn thinking(&mut self, text: &str) -> Option<Meant> {
        let text = text.trim();
        if !self.on || text.is_empty() {
            return None;
        }
        let before = self.held.replace(text.to_string());
        self.second = before.is_some();
        self.summaries |= self.second;
        before.map(Meant::Thought)
    }

    /// A tool call begins.
    pub fn call(&mut self) -> Option<Meant> {
        let text = self.held.take()?;
        Some(match self.second || !self.summaries {
            true => Meant::Update(text),
            false => Meant::Thought(text),
        })
    }

    /// Text begins: what came before it was a thought.
    pub fn text(&mut self) -> Option<Meant> {
        let thought = self.held.take().map(Meant::Thought);
        self.summaries |= thought.is_some();
        thought
    }

    /// The message ended, or was stopped.
    pub fn end(&mut self) -> Option<Meant> {
        self.held.take().map(Meant::Thought)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_claude_models_send_updates() {
        for id in [
            "claude-opus-5-6",
            "claude-opus-5-5[1m]",
            "claude-sonnet-5-6",
            "claude-fable-5",
            "claude-mythos-5-2",
            "us.anthropic.claude-opus-5-6-v1:0",
        ] {
            assert!(sends_updates(id), "{id}");
        }
        for id in [
            "claude-opus-5",
            "claude-opus-4-8",
            "claude-sonnet-5",
            "claude-haiku-5-5",
            "<synthetic>",
            "glm-5",
            "",
        ] {
            assert!(!sends_updates(id), "{id}");
        }
    }

    #[test]
    fn a_block_before_a_call_is_for_the_user_unless_it_is_reasoning() {
        let mut u = Updates::default();
        u.message("claude-opus-5-6");
        // Hidden reasoning, then the update.
        assert_eq!(u.thinking(""), None);
        assert_eq!(u.thinking("I've drafted it.\n\n"), None);
        assert_eq!(u.call(), Some(Meant::Update("I've drafted it.".into())));
        // Meant once, however many calls follow.
        assert_eq!(u.call(), None);

        // Summaries are on: one thought before a call is a thought, a second is the update.
        assert_eq!(u.thinking("Counting."), None);
        assert_eq!(u.text(), Some(Meant::Thought("Counting.".into())));
        u.message("claude-opus-5-6");
        u.thinking("Weighing it up.");
        assert_eq!(u.call(), Some(Meant::Thought("Weighing it up.".into())));
        u.thinking("Where next?");
        assert_eq!(
            u.thinking("Reading the second file."),
            Some(Meant::Thought("Where next?".into()))
        );
        assert_eq!(
            u.call(),
            Some(Meant::Update("Reading the second file.".into()))
        );

        // An older model's thoughts are left alone.
        u.message("claude-opus-4-8");
        assert_eq!((u.thinking("Hm."), u.call()), (None, None));
    }
}
