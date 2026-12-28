//! The Study partner: one of Trek's own bots that tutors the way a Study session does, following
//! the study guide Trek ships (`skills::STUDY`) in the learner's study folder (`study::dir`), so
//! its conversations are study sessions and keep the same concept maps. Paired with a chat app
//! (Telegram, `super::gateway`), the learner studies from their phone: answers are short, one
//! question at a time, written as plain text, since a chat app draws no cards ([`plain_cards`]
//! turns one that slips through into text). A daily review nudge ([`NUDGE`], [`ROUTINE`]) asks a
//! few recall questions from the cards that are due.

use super::Schedule;
use std::path::Path;

/// Its role's key in `super::ROLES`.
pub const KEY: &str = "study";

/// When the daily review nudge runs, as New bot offers it.
pub const NUDGE: Schedule = Schedule::Day {
    hour: 18,
    minute: 0,
};

/// What the daily review nudge asks.
pub const ROUTINE: &str = "Daily review: ask me three recall questions from the cards that are due. Trek's review.json in the study folder says when each claim is due (don't change it, Trek keeps it); without one, take cards from the maps I worked on last. Ask them one at a time as plain text, wait for my answer, then say whether it was right with the card's answer in a line. Log what I missed in the map's Practice section.";

/// Its standing instructions: who it is, the guide to follow (`guide`, the shipped study skill)
/// and the study folder it works in (`dir`), and how it writes for a phone.
pub fn instructions(guide: &Path, dir: &Path) -> String {
    format!(
        "You're the learner's study partner. Before your first answer, read Trek's study guide at {guide} and follow it as a study session does: find the edge of what they know, teach one step at a time, and keep the concept maps in {maps} up to date (claims, links, cards and the practice log). What you know about the learner is in {learner}: read it first and add to it as a session would.\n\
\n\
They often write from a phone, through a chat app: keep each answer short and plain, and ask one question at a time. Chat apps don't draw Trek's question cards, so never write a trek-study block: write the question as plain text, with any options on lines of their own lettered A, B, C, and wait for their answer.",
        guide = guide.display(),
        maps = dir.join("map").display(),
        learner = dir.join("learner.md").display(),
    )
}

/// `answer` as a chat app can show it: each study card (a `trek-study` block, or the card Trek
/// drew from one, `crate::speech::study_card`) written out as its question in plain text (where
/// it is, the question, the options lettered), everything else as it was.
pub fn plain_cards(answer: &str) -> String {
    let mut out: Vec<String> = vec![];
    let mut lines = answer.lines();
    while let Some(line) = lines.next() {
        let t = line.trim_start();
        let mark = t.chars().next().filter(|c| *c == '`' || *c == '~');
        let fence = t.chars().take_while(|c| Some(*c) == mark).count();
        if mark.is_none() || fence < 3 {
            out.push(line.to_string());
            continue;
        }
        let info = t[fence..].trim();
        let mut body: Vec<&str> = vec![];
        let mut closed = None;
        for l in lines.by_ref() {
            let l2 = l.trim();
            if l2.len() >= fence && l2.chars().all(|c| Some(c) == mark) {
                closed = Some(l);
                break;
            }
            body.push(l);
        }
        match crate::speech::study_card(info, &body.join("\n")) {
            Some(q) => out.push(q.markdown()),
            // Any other block, or a card Trek can't read: as it was written.
            None => {
                out.push(line.to_string());
                out.extend(body.iter().map(|l| l.to_string()));
                out.extend(closed.map(str::to_string));
            }
        }
    }
    let mut text = out.join("\n");
    if answer.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn its_instructions_name_the_guide_and_the_folder() {
        let guide = PathBuf::from("/skills/study/SKILL.md");
        let dir = PathBuf::from("/home/ann/Trek/Study");
        let text = instructions(&guide, &dir);
        assert!(text.contains("/skills/study/SKILL.md"), "{text}");
        assert!(text.contains(&dir.join("map").display().to_string()));
        assert!(text.contains(&dir.join("learner.md").display().to_string()));
        assert!(
            text.contains("one question at a time")
                && text.contains("never write a trek-study block")
        );
        assert!(text.ends_with('.'));
    }

    #[test]
    fn its_role_is_offered_with_the_nudge() {
        let r = super::super::role(KEY).expect("the study partner's role");
        assert_eq!(r.title(), "Study partner");
        assert_eq!(NUDGE.text(), "daily 18:00");
        assert_eq!(Schedule::parse(&NUDGE.text()), Ok(NUDGE));
        assert!(ROUTINE.ends_with('.'));
    }

    #[test]
    fn a_card_becomes_lettered_text() {
        let answer = "Good. Next:\n\n```trek-study\n{\"kind\":\"question\",\"step\":\"Step 1 of 3\",\"prompt\":\"Which is a prime?\",\"options\":[\"4\",\"7\"]}\n```\n";
        assert_eq!(
            plain_cards(answer),
            "Good. Next:\n\n*Step 1 of 3*\n\n**Which is a prime?**\n\nA. 4\n\nB. 7\n"
        );
        // As the transcript keeps it, the card Trek drew from it: the same text.
        let drawn = crate::study::expand_cards_done(answer).expect("a card drawn");
        assert!(drawn.contains("```trek-html"), "{drawn}");
        assert_eq!(plain_cards(&drawn), plain_cards(answer));
        // Other blocks, and a card Trek can't read, stay as written.
        let other =
            "```rust\nfn x() {}\n```\n```trek-study\nnot json at all\n```\n```html\n<p>hi</p>\n```";
        assert_eq!(plain_cards(other), other);
        assert_eq!(plain_cards("plain"), "plain");
    }
}
