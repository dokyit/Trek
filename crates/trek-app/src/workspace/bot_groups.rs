//! Group chats of Trek bots (Bots › New group, `crate::bots`): the rules are
//! `trek_core::bots::group`; this sends each bot its part in its own thread for the group and
//! brings what it answers back to the group when its turn ends.
//!
//! A bot's thread in a group is an ordinary Trek thread, so its approvals and questions reach
//! the Inbox, Needs you and the phone as any thread's do; the group waits on it meanwhile.

use super::Workspace;
use gpui_kit::Context;
use trek_core::bots::group::{self, Group, Member};
use trek_core::bots::{Platform, TrekBot};
use trek_core::settings::FollowUp;
use trek_core::store::Item;
use trek_i18n::{Said, said};

impl Workspace {
    pub(super) fn groups_save(&self) {
        if self.seal_pending() || self.second_here() {
            return;
        }
        // What's in the file is what the seal is of.
        match group::save(&self.groups_for_the_file()) {
            Ok(()) => self.seal_the_groups(),
            Err(e) => tracing::warn!("couldn't save bot groups: {e}"),
        }
    }

    pub fn group(&self, id: &str) -> Option<&Group> {
        self.bots.groups.iter().find(|g| g.id == id)
    }

    fn group_mut(&mut self, id: &str) -> Option<&mut Group> {
        self.bots.groups.iter_mut().find(|g| g.id == id)
    }

    /// Trek's bots, as a group's rules name them.
    pub fn group_members(&self) -> Vec<Member> {
        self.bots
            .bots
            .iter()
            .filter(|b| b.platform == Platform::Trek)
            .map(|b| Member {
                id: b.id.clone(),
                name: b.name.clone(),
                role: b.role(),
            })
            .collect()
    }

    /// Show group `id` on the Bots page.
    pub fn select_group(&mut self, id: &str, cx: &mut Context<Self>) {
        self.bots.group = Some(id.to_string());
        self.bots.staff.open = false;
        self.bots.picks += 1;
        if let Some(g) = self.group_mut(id) {
            g.seen = trek_core::store::now_ms();
        }
        self.groups_save();
        cx.notify();
    }

    /// The user is looking at group `id`: what's in it is seen.
    pub fn group_seen(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(g) = self.group_mut(id) else { return };
        if g.unread() > 0 {
            g.seen = trek_core::store::now_ms();
            self.groups_save();
            cx.notify();
        }
    }

    /// Make a group of Trek bots `members`, led by `lead` (marked lead, if it wasn't).
    pub fn group_add(
        &mut self,
        name: &str,
        members: Vec<String>,
        lead: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<String, Said> {
        self.bots_ensure(cx);
        if members
            .iter()
            .any(|m| self.bot(m).is_none_or(|b| b.platform != Platform::Trek))
        {
            return Err(said!("bot-group-only-trek"));
        }
        if let Some(why) = members.iter().filter_map(|m| self.bot(m)).find_map(|b| {
            self.bot_cant_join(b)
                .map(|w| Said::from(&b.name).and(": ", w))
        }) {
            return Err(why);
        }
        let g = Group::new(name, members, lead.clone())?;
        if let Some(l) = &lead {
            self.bot_mark_lead(l, true, cx);
        }
        let id = g.id.clone();
        self.bots.groups.push(g);
        self.groups_save();
        crate::privacy::count_action("bot-group-added");
        self.select_group(&id, cx);
        Ok(id)
    }

    /// Change group `id`'s name, bots and lead.
    pub fn group_edit(
        &mut self,
        id: &str,
        name: &str,
        members: Vec<String>,
        lead: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), Said> {
        group::check_members(&members, lead.as_deref())?;
        if let Some(l) = &lead {
            self.bot_mark_lead(l, true, cx);
        }
        let Some(g) = self.group_mut(id) else {
            return Err(said!("bot-group-gone"));
        };
        let gone: Vec<String> = g
            .members
            .iter()
            .filter(|m| !members.contains(m))
            .cloned()
            .collect();
        for m in gone {
            g.drop_member(&m);
        }
        g.members = members;
        g.lead = lead;
        if !name.trim().is_empty() {
            g.name = name.trim().to_string();
        }
        self.groups_save();
        cx.notify();
        Ok(())
    }

    /// Forget group `id`. Its bots' threads stay, as any thread.
    pub fn group_remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.bots.groups.retain(|g| g.id != id);
        if self.bots.group.as_deref() == Some(id) {
            self.bots.group = None;
        }
        self.groups_save();
        cx.notify();
    }

    /// Mark Trek bot `id` a lead (or not).
    pub fn bot_mark_lead(&mut self, id: &str, lead: bool, cx: &mut Context<Self>) {
        if let Some(t) = self.bot_mut(id).and_then(|b| b.trek.as_mut()) {
            t.lead = lead;
        }
        self.bots_save();
        cx.notify();
    }

    /// A removed bot leaves its groups.
    pub(super) fn groups_drop_bot(&mut self, id: &str) {
        for g in self.bots.groups.iter_mut() {
            g.drop_member(id);
        }
        self.groups_save();
    }

    /// Why Trek bot `bot` can't join a group: it runs on a Google agent on a personal plan,
    /// which no bot may drive (`trek_core::google`). `None`: it can.
    pub fn bot_cant_join(&self, bot: &trek_core::bots::Bot) -> Option<Said> {
        let t = bot.trek.as_ref()?;
        Self::bot_refusal(&self.bot_agent(t), t.project.as_deref())
    }

    /// The threads bot `id` works in for groups.
    pub fn bot_group_threads(&self, id: &str) -> Vec<String> {
        self.bots
            .groups
            .iter()
            .filter_map(|g| g.threads.get(id).cloned())
            .collect()
    }

    /// The user says `text` in group `id`.
    pub fn group_send(&mut self, id: &str, text: &str, cx: &mut Context<Self>) {
        let members = self.group_members();
        let Some(g) = self.group_mut(id) else { return };
        g.say(text, &members);
        g.seen = trek_core::store::now_ms();
        self.groups_save();
        self.group_pump(id, cx);
        cx.notify();
    }

    /// Send each bot of group `id` whose thread is free the next piece of work waiting for it:
    /// its first starts its thread for the group, with who it is and who's in the group.
    fn group_pump(&mut self, id: &str, cx: &mut Context<Self>) {
        let members = self.group_members();
        let Some(ready) = self.group_mut(id).map(|g| g.take_ready()) else {
            return;
        };
        for out in ready {
            let Some(bot) = self.bot(&out.bot).cloned() else {
                continue;
            };
            // Held with the staff (paused, or at its day's limit): the group goes on without it.
            if let Some(why) = self.staff_halted(&out.bot) {
                self.group_failed(id, &out.bot, why, cx);
                continue;
            }
            let trek = bot.trek.clone().unwrap_or_default();
            let thread = self
                .group(id)
                .and_then(|g| g.threads.get(&out.bot).cloned())
                .filter(|t| self.thread(t).is_some());
            match thread {
                Some(thread) => {
                    let held = self.bot_apply_prefs(&bot, &thread, cx);
                    if let Some(why) = held.or_else(|| {
                        let t = self.thread(&thread)?;
                        trek_core::google::check(
                            &t.agent,
                            t.cwd.as_deref(),
                            trek_core::google::Driver::Bot,
                        )
                        .err()
                    }) {
                        self.group_failed(id, &out.bot, why, cx);
                        continue;
                    }
                    self.send_as(&thread, out.text.clone(), vec![], Some(FollowUp::Queue), cx);
                }
                None => {
                    let Some(g) = self.group(id).cloned() else {
                        return;
                    };
                    let Some(prefs) = self.bot_thread_prefs(&out.bot, &trek, cx) else {
                        let why = self
                            .bots
                            .errors
                            .get(&out.bot)
                            .cloned()
                            .unwrap_or_else(|| said!("bot-group-cannot-run"));
                        self.group_failed(id, &out.bot, why, cx);
                        continue;
                    };
                    let ask = format!("{}\n\n{}", group::intro(&g, &out.bot, &members), out.text);
                    let memory = self.bot_memory_brief(&out.bot);
                    let first = trek.first_message_remembering(&bot.name, &memory, &ask);
                    let title = format!("{}: {}", g.name, bot.name);
                    let made = self.make_thread(
                        trek.project.clone(),
                        prefs,
                        &first,
                        false,
                        move |t| {
                            t.title = title;
                            t.kept_from_muse = true;
                        },
                        cx,
                    );
                    match made {
                        Ok(thread) => {
                            if let Some(g) = self.group_mut(id) {
                                g.threads.insert(out.bot.clone(), thread.clone());
                            }
                            self.bot_note(
                                &out.bot,
                                said!("bot-log-joined-group", group = g.name),
                                false,
                            );
                            self.send_to(&thread, first, vec![], cx);
                        }
                        Err(e) => {
                            let why = said!("bot-group-no-thread", error = e.to_string());
                            self.group_failed(id, &out.bot, why, cx);
                            continue;
                        }
                    }
                }
            }
        }
        self.groups_save();
    }

    /// The user goes on without bot `bot`'s answer (its thread stopped before it answered).
    pub fn group_skip(&mut self, id: &str, bot: &str, cx: &mut Context<Self>) {
        self.group_failed(id, bot, said!("bot-group-skipped"), cx);
    }

    fn group_failed(&mut self, id: &str, bot: &str, why: Said, cx: &mut Context<Self>) {
        let members = self.group_members();
        if let Some(g) = self.group_mut(id) {
            g.failed(bot, why, &members);
        }
        self.groups_save();
        // A round that was waiting on it may go on.
        self.group_pump(id, cx);
        cx.notify();
    }

    /// Thread `thread`'s turn ended: if it's a bot's in a group and answers what the group sent
    /// it, the answer goes to the group and on to the bots it names.
    pub(super) fn group_turn_ended(
        &mut self,
        thread: &str,
        interrupted: bool,
        paused: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((gid, bot, sent)) = self.bots.groups.iter().find_map(|g| {
            let (bot, _) = g.threads.iter().find(|(_, t)| *t == thread)?;
            let out = g.outs.iter().find(|o| &o.bot == bot && o.sent)?;
            Some((g.id.clone(), bot.clone(), out.text.clone()))
        }) else {
            return;
        };
        // Stopped at a usage limit: it answers when it goes on.
        if paused {
            return;
        }
        let items = self.bot_transcript(thread);
        // A turn the user started in the thread themselves isn't the group's.
        let Some((asked, answer)) = last_answer(&items) else {
            return;
        };
        if !asked.trim_end().ends_with(sent.trim()) {
            return;
        }
        let failed = self
            .thread(thread)
            .is_some_and(|t| t.run_state == trek_core::RunState::Failed);
        if interrupted || failed {
            let why = if interrupted {
                said!("bot-group-was-stopped")
            } else {
                said!("bot-group-thread-failed")
            };
            self.group_failed(&gid, &bot, why, cx);
            return;
        }
        let members = self.group_members();
        if let Some(g) = self.group_mut(&gid) {
            g.answered(&bot, thread, &answer, &members);
        }
        self.groups_save();
        self.group_pump(&gid, cx);
        cx.notify();
    }

    /// The demo's group chat (`bots demo`): Maple leads Quill, Juniper and Wren. Maple split the
    /// user's request, both answered, Maple reported back; then the user asked Wren, at work now.
    /// Made-up threads, nothing sent to an agent.
    #[cfg(feature = "shots")]
    pub(super) fn groups_demo(&mut self, cx: &mut Context<Self>) {
        use super::bots::DemoEnd;
        use trek_core::bots::group::{Line, Out, Speaker};
        use trek_core::store::ToolStatus;
        let id_of = |ws: &Workspace, name: &str| {
            ws.bots
                .bots
                .iter()
                .find(|b| b.name == name)
                .map(|b| b.id.clone())
        };
        let (Some(maple), Some(quill), Some(juniper), Some(wren)) = (
            id_of(self, "Maple"),
            id_of(self, "Quill"),
            id_of(self, "Juniper"),
            id_of(self, "Wren"),
        ) else {
            return;
        };
        let Ok(mut g) = Group::new(
            "Launch notes",
            vec![maple.clone(), quill.clone(), juniper.clone(), wren.clone()],
            Some(maple.clone()),
        ) else {
            return;
        };
        let now = trek_core::store::now_ms();
        let min = 60_000;
        let members = self.group_members();
        let line = |n: &str, from: Speaker, text: &str, ago: i64, to: Vec<String>| Line {
            id: format!("demo-{n}"),
            at: now - ago * min,
            from,
            text: text.into(),
            to,
            answers: None,
            thread: None,
            report: false,
        };
        let ask = "Get the 0.4.75 notes ready for Thursday, and list what they fix.";
        let split = "Two parts.\n\n@Quill draft the notes from the twelve merged pull requests.\n\n@Juniper list the issues this release closes, for the notes.";
        let drafted = "Drafted RELEASE.md: twelve changes in four areas, each with its pull request. Publishing it waits for your OK.";
        let closes = "It closes five issues: #212, #230, #231, #244 and #251. Two of them are the same sidebar crash on macOS 27.";
        let report = "The notes are drafted in RELEASE.md and list the five issues they close. Publishing waits for your OK in Quill's thread.";
        let check = "@Wren check the three speed claims in RELEASE.md against the benchmarks.";
        // Each bot's thread in the group, as it would read.
        let mut threads = vec![];
        for (bot, asked, steps, answer, end, ago) in [
            (
                &maple,
                ask,
                vec![("Read the open milestone", ToolStatus::Done)],
                report,
                DemoEnd::Seen,
                30,
            ),
            (
                &quill,
                split,
                vec![
                    ("Read 12 merged pull requests", ToolStatus::Done),
                    ("Wrote RELEASE.md", ToolStatus::Done),
                ],
                drafted,
                DemoEnd::Seen,
                28,
            ),
            (
                &juniper,
                split,
                vec![("Read the milestone's issues", ToolStatus::Done)],
                closes,
                DemoEnd::Seen,
                27,
            ),
            (
                &wren,
                check,
                vec![
                    ("Read RELEASE.md", ToolStatus::Done),
                    ("Reading the benchmark runs", ToolStatus::Running),
                ],
                "",
                DemoEnd::Working,
                3,
            ),
        ] {
            let Some(b) = self.bot(bot).cloned() else {
                return;
            };
            let t = b.trek.clone().unwrap_or_default();
            let first = t.first_message(
                &b.name,
                &format!("{}\n\n{asked}", group::intro(&g, bot, &members)),
            );
            let title = format!("{}: {}", g.name, b.name);
            let Some(thread) =
                self.demo_thread(title, first, steps, answer, end, now - ago * min, cx)
            else {
                return;
            };
            g.threads.insert(bot.clone(), thread.clone());
            threads.push(thread);
        }
        let mut lines = vec![
            line("1", Speaker::You, ask, 30, vec![maple.clone()]),
            line(
                "2",
                Speaker::Bot(maple.clone()),
                split,
                29,
                vec![quill.clone(), juniper.clone()],
            ),
            line("3", Speaker::Bot(quill.clone()), drafted, 24, vec![]),
            line("4", Speaker::Bot(juniper.clone()), closes, 23, vec![]),
            line("5", Speaker::Bot(maple.clone()), report, 21, vec![]),
            line("6", Speaker::You, check, 3, vec![wren.clone()]),
        ];
        lines[2].answers = Some("demo-2".into());
        lines[2].thread = threads.get(1).cloned();
        lines[3].answers = Some("demo-2".into());
        lines[3].thread = threads.get(2).cloned();
        lines[4].report = true;
        lines[4].thread = threads.first().cloned();
        g.lines = lines;
        g.outs.push(Out {
            bot: wren.clone(),
            line: "demo-6".into(),
            text: check.into(),
            hop: 0,
            chain: vec![],
            request: "demo-6".into(),
            report: false,
            sent: true,
        });
        g.created = now - 3 * 24 * 60 * min;
        g.seen = now - 20 * min;
        self.bots.groups = vec![g];
        self.groups_save();
    }

    /// Whether a bot in group `g` needs the user (its thread asks), and whether one is at work.
    pub fn group_state(&self, g: &Group) -> (bool, bool) {
        let needing = self.threads_calling();
        let needs = g.threads.values().any(|t| needing.contains(t));
        let working = g.outs.iter().any(|o| o.sent)
            || g.threads
                .values()
                .any(|t| self.thread_state(t) == super::ThreadState::Working);
        (needs, working)
    }
}

/// The newest message sent to a thread and what the agent answered after it (its last words in
/// that turn).
pub fn last_answer(items: &[Item]) -> Option<(String, String)> {
    let at = items
        .iter()
        .rposition(|i| matches!(i, Item::User { aside: false, .. }))?;
    let Item::User { text, .. } = &items[at] else {
        return None;
    };
    let answer = items[at..]
        .iter()
        .rev()
        .find_map(|i| match i {
            Item::Assistant { text } if !text.trim().is_empty() => Some(text.trim().to_string()),
            _ => None,
        })
        .unwrap_or_default();
    Some((TrekBot::asked(text).to_string(), answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        }
    }

    #[test]
    fn a_turns_answer_is_its_last_words_after_the_newest_ask() {
        let items = vec![
            user("You are Quill, a bot.\n\nNow: The user wrote in the group:\n\nhi"),
            Item::Assistant {
                text: "Looking.".into(),
            },
            Item::Assistant {
                text: "Done: the notes are drafted.".into(),
            },
            user("second"),
            Item::Assistant {
                text: "Second answer".into(),
            },
        ];
        assert_eq!(
            last_answer(&items),
            Some(("second".into(), "Second answer".into()))
        );
        let first = &items[..3];
        let (asked, answer) = last_answer(first).unwrap();
        assert!(asked.ends_with("hi"));
        assert_eq!(answer, "Done: the notes are drafted.");
        assert_eq!(last_answer(&[]), None);
    }
}
