//! What the agents of a job posted on the board they share (`crate::team::board`). A lead has one
//! board, cleared as its next job begins.

use super::unread::json;
use super::{Store, whole};
use crate::team::{Kind, Post};
use anyhow::Result;
use rusqlite::{Connection, params};

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS team_posts (
  seq INTEGER PRIMARY KEY AUTOINCREMENT, lead_id TEXT NOT NULL, thread_id TEXT NOT NULL,
  name TEXT NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL, files TEXT NOT NULL,
  to_id TEXT, step INTEGER, steps INTEGER, at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS team_posts_by_lead ON team_posts (lead_id, seq);";

/// The board of `lead`'s job goes, whoever wrote there.
pub(super) fn clear(c: &Connection, lead: &str) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM team_posts WHERE lead_id = ?1", [lead])
}

impl Store {
    /// Put `post` on `lead`'s board. Its place there.
    pub fn post_to_team(&self, lead: &str, post: &Post) -> Result<i64> {
        let files = serde_json::to_string(&post.files)?;
        self.with(|c| {
            c.execute(
                "INSERT INTO team_posts (lead_id, thread_id, name, kind, text, files, to_id, at, step, steps)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    lead,
                    post.from,
                    post.name,
                    post.kind.key(),
                    post.text,
                    files,
                    post.to,
                    post.at,
                    post.step.map(|s| s.0),
                    post.step.map(|s| s.1)
                ],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    /// The post at `seq` goes: its board is full.
    pub fn drop_team_post(&self, seq: i64) -> Result<()> {
        self.with(|c| {
            c.execute("DELETE FROM team_posts WHERE seq = ?1", [seq])?;
            Ok(())
        })
    }

    /// `lead`'s board, oldest first. A post of a kind a newer Trek added is left out.
    pub fn team_posts(&self, lead: &str) -> Result<Vec<Post>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT seq, thread_id, name, kind, text, files, to_id, at, step, steps FROM team_posts
                 WHERE lead_id = ?1 ORDER BY seq",
            )?;
            let rows = st.query_map([lead], |r| {
                let Some(kind) = Kind::parse(&r.get::<_, String>(3)?) else {
                    return Ok(None);
                };
                Ok(Some(Post {
                    seq: r.get(0)?,
                    from: r.get(1)?,
                    name: r.get(2)?,
                    kind,
                    text: r.get(4)?,
                    files: json(r, 5)?,
                    to: r.get(6)?,
                    at: r.get(7)?,
                    step: (r.get::<_, Option<u8>>(8)?).zip(r.get(9)?),
                }))
            })?;
            let posts: Vec<Option<Post>> = whole(rows, "a team's post")?;
            Ok(posts.into_iter().flatten().collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(from: &str, text: &str) -> Post {
        Post {
            seq: 0,
            from: from.into(),
            name: "Port the parser".into(),
            kind: Kind::Changing,
            text: text.into(),
            files: vec!["src/a.rs".into()],
            to: Some("c".into()),
            step: Some((2, 5)),
            at: 7,
        }
    }

    #[test]
    fn a_board_keeps_its_posts_until_the_next_job() {
        let s = Store::in_memory().unwrap();
        s.open_team_job("lead", 1).unwrap();
        s.open_team_job("other", 1).unwrap();
        let first = s.post_to_team("lead", &post("a", "one")).unwrap();
        let second = s.post_to_team("lead", &post("b", "two")).unwrap();
        s.post_to_team("other", &post("z", "elsewhere")).unwrap();
        assert!(second > first);
        let posts = s.team_posts("lead").unwrap();
        assert_eq!(
            posts[0],
            Post {
                seq: first,
                ..post("a", "one")
            }
        );
        assert_eq!(posts.len(), 2);
        s.open_team_job("lead", 9).unwrap();
        assert!(s.team_posts("lead").unwrap().is_empty());
        assert_eq!(s.team_posts("other").unwrap().len(), 1);
        let mut jobs: Vec<(String, i64)> = (s.team_jobs().unwrap().into_iter())
            .map(|j| (j.lead, j.since))
            .collect();
        jobs.sort();
        assert_eq!(jobs, [("lead".into(), 9), ("other".into(), 1)]);
        // A place is never given twice, so what an agent has seen stays seen.
        assert!(s.post_to_team("lead", &post("a", "new")).unwrap() > second);
    }

    /// Two rows of one agent session become one: it's on the job it hasn't left, and nothing stays
    /// of the other.
    #[test]
    fn a_thread_merged_into_another_keeps_its_place_on_a_job() {
        use crate::store::TeamMember;
        for gone_is_on in [true, false] {
            let s = Store::in_memory().unwrap();
            let new = || {
                s.create_thread(
                    None,
                    crate::AgentId::ClaudeCode,
                    None,
                    crate::Effort::Medium,
                    crate::HandHolding::Auto,
                )
                .unwrap()
            };
            let (mut gone, mut kept) = (new(), new());
            gone.native_id = Some("sess".into());
            s.save_thread(&gone).unwrap();
            for (t, on) in [(&gone, gone_is_on), (&kept, !gone_is_on)] {
                let member = TeamMember {
                    thread: t.id.clone(),
                    lead: if on { "now" } else { "before" }.into(),
                    at: 1,
                    until: (!on).then_some(2),
                    earlier: vec![],
                    own: false,
                    halted: false,
                    turn: None,
                    stopping: false,
                };
                s.keep_team_member(&member).unwrap();
                s.hush(&t.id, true).unwrap();
                s.open_team_job(&t.id, 1).unwrap();
            }
            kept.native_id = Some("sess".into());
            s.save_thread(&kept).unwrap();
            let on: Vec<_> = (s.team_members().unwrap().into_iter())
                .map(|m| (m.thread, m.lead))
                .collect();
            assert_eq!(on, [(kept.id.clone(), "now".to_string())], "{gone_is_on}");
            assert_eq!(s.hushed().unwrap(), [kept.id.clone()]);
            assert_eq!(s.team_jobs().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_deleted_lead_takes_its_board_along() {
        let s = Store::in_memory().unwrap();
        s.open_team_job("lead", 1).unwrap();
        s.post_to_team("lead", &post("a", "one")).unwrap();
        s.post_to_team("lead", &post("b", "two")).unwrap();
        s.with(|c| super::super::deleted::clear(c, "a")).unwrap();
        assert_eq!(s.team_posts("lead").unwrap().len(), 1);
        let more = s.post_to_team("lead", &post("b", "three")).unwrap();
        s.drop_team_post(more).unwrap();
        assert_eq!(s.team_posts("lead").unwrap()[0].text, "two");
        // One that works on another's job now leads none.
        s.open_team_job("c", 1).unwrap();
        s.post_to_team("c", &post("c", "alone")).unwrap();
        s.drop_team_job("c").unwrap();
        assert!(s.team_posts("c").unwrap().is_empty());
        s.with(|c| super::super::deleted::clear(c, "lead")).unwrap();
        assert!(s.team_posts("lead").unwrap().is_empty() && s.team_jobs().unwrap().is_empty());
    }
}
