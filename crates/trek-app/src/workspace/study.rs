//! Study sessions (`trek_core::study`): a thread that follows the study guide Trek ships, in the
//! learner's study folder, started from the Study screen's composer (or a map's buttons).

use super::{Route, Scope, Workspace, WorkspaceEvent};
use gpui_kit::Context;
use std::path::PathBuf;
use trek_core::store::now_ms;
use trek_core::study::{self, Kind};
use trek_core::{AgentId, skills};

/// What the Study screen's composer starts: the kind of session, and which files already in
/// `sources/` go with it. Kept here so the composer's send sees the screen's choices.
#[derive(Debug, Clone, Default)]
pub struct StudyDraft {
    pub kind: Kind,
    /// Files in `sources/` ticked for the next session.
    pub picked: Vec<PathBuf>,
    /// How the next session of each kind is set up (a quiz's length, a lesson's medium…).
    pub options: study::Options,
}

impl Workspace {
    /// `scope` is the Study screen's composer: the main window's, on Study.
    pub fn is_study_in(&self, scope: &Scope) -> bool {
        *scope == Scope::Main && self.route == Route::Study
    }

    /// The thread in `scope` is a study session: it works in a learner's study folder. Its
    /// composer is for thinking out loud, not for a project's branch, changes or plan mode.
    pub fn is_study_session_in(&self, scope: &Scope) -> bool {
        self.thread_in(scope)
            .and_then(|t| t.cwd.as_deref())
            .is_some_and(is_study_folder)
    }

    /// How the next session of `kind` is set up, changed by the composer's options row.
    pub fn set_study_options(&mut self, options: study::Options, cx: &mut Context<Self>) {
        if self.study.options != options {
            self.study.options = options;
            cx.notify();
        }
    }

    /// The kind of session the Study screen's composer starts next.
    pub fn set_study_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.study.kind != kind {
            self.study.kind = kind;
            cx.notify();
        }
    }

    /// Tick or untick a file in `sources/` for the next session.
    pub fn toggle_study_source(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match self.study.picked.iter().position(|p| *p == path) {
            Some(i) => {
                self.study.picked.remove(i);
            }
            None => self.study.picked.push(path),
        }
        cx.notify();
    }

    /// Start a study session of `kind` on `topic` (in the learner's words) with the agent and model
    /// the composer has, and open it. `map`: the topic's concept map, when it carries on with one.
    pub fn start_study(
        &mut self,
        kind: Kind,
        topic: String,
        map: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.start_study_with(kind, topic, map, vec![], vec![], cx)
    }

    /// `start_study` from the composer: `text` is what the learner typed (or dictated), files in
    /// it named as `@path` and the `images` attached are copied into the study folder's
    /// `sources/<topic>/` and listed in the first message with the `picked` ones already there, so
    /// the tutor reads them. The images stay attached too. It works in the study folder, outside
    /// every project, so its maps are the learner's and not a project's.
    pub fn start_study_with(
        &mut self,
        kind: Kind,
        text: String,
        map: Option<PathBuf>,
        images: Vec<PathBuf>,
        picked: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let text = text.trim().to_string();
        if text.is_empty() && images.is_empty() && picked.is_empty() {
            return;
        }
        let prefs = self.study_prefs();
        if let Err(message) =
            self.begin_study(kind, &text, map, images.clone(), picked, prefs, true, cx)
        {
            // What was typed goes back to the composer when the session can't start.
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            });
            cx.emit(WorkspaceEvent::InsertIntoComposer(text));
            for image in images {
                cx.emit(WorkspaceEvent::AttachImage(image));
            }
        }
    }

    /// Start a study session of `kind` with `prefs` (its agent and model) and send its first
    /// message: the Study screen's composer (`start_study_with`, which opens it: `open`) and a
    /// phone's `new_thread.study` (which leaves the Mac's screen as it is) both start one here.
    /// The new thread's id, or why it couldn't start, in words for the learner.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_study(
        &mut self,
        kind: Kind,
        text: &str,
        map: Option<PathBuf>,
        images: Vec<PathBuf>,
        picked: Vec<PathBuf>,
        prefs: super::Prefs,
        open: bool,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let text = text.trim().to_string();
        if text.is_empty() && images.is_empty() && picked.is_empty() {
            return Err("Say what you want to study.".to_string());
        }
        // The tutor asks in cards: with them off the learner would see their HTML and couldn't
        // answer, so nothing starts, and what was typed stays.
        if !self.settings.general.interactive_artifacts {
            return Err("Study asks its questions in cards. Turn on Interactive artifacts in Settings › General to start a session.".to_string());
        }
        // A session reads the learner's files, which needs an agent that is signed in and works
        // with a folder: without one it would open a thread that fails on its first turn, and be
        // listed as a session that never ran.
        if !self.study_agent_ready_for(&prefs.agent) {
            return Err(
                "Study needs an agent that can read files. Sign in to one in Settings › Agents."
                    .to_string(),
            );
        }
        crate::privacy::count_action(match kind {
            Kind::Learn => "study-learn",
            Kind::Practice => "study-practice",
            Kind::Quiz => "study-quiz",
            Kind::Solve => "study-solve",
            Kind::Research => "study-research",
            Kind::Read => "study-read",
            Kind::Book => "study-book",
            Kind::Lesson => "study-lesson",
        });
        let dir = study::dir();
        let guide = study::ensure(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|_| skills::shipped(skills::STUDY))
            .map_err(|e| format!("Couldn't set up the study folder: {e}"))?;
        // The topic, for the title and the sources' folder: the text without the files, folders
        // and pages it names.
        let mentioned = trek_core::media::mentioned_files(&text, Some(&dir));
        let folders = trek_core::media::mentioned_dirs(&text, Some(&dir));
        let links = study::links_in(&text);
        let mut attached: Vec<PathBuf> = mentioned;
        attached.extend(images.iter().cloned());
        attached.extend(picked);
        let topic = {
            let words = study::words_of(&text);
            if words.is_empty() {
                attached
                    .iter()
                    .chain(&folders)
                    .filter_map(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .chain(links.iter().cloned())
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                words
            }
        };
        let (files, failed) = study::add_sources_reporting(&dir, &topic, &attached);
        // The session starts with what did go in; what didn't is named, not dropped quietly.
        if !failed.is_empty() {
            let names: Vec<String> = failed
                .iter()
                .filter_map(|f| f.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .collect();
            cx.emit(WorkspaceEvent::Toast {
                message: format!(
                    "Couldn't add {} to the session's sources.",
                    names.join(", ")
                ),
                undo: None,
            });
        }
        let with = study::Material {
            files,
            folders,
            links,
        };
        let asked = if text.is_empty() {
            topic.clone()
        } else {
            text.clone()
        };
        let options = self.study.options.clone();
        let first = study::prompt(kind, &guide, &dir, &asked, map.as_deref(), &with, &options);
        let title = study::title(kind, &topic);
        let folder = dir.clone();
        let id = self
            .make_thread(
                None,
                prefs,
                &first,
                false,
                move |t| {
                    // A thread in no project is given a chat folder of its own: this one works in
                    // the study folder instead, so the empty one goes.
                    if let Some(chat) = t.cwd.take().filter(|c| {
                        trek_core::paths::is_chat_dir(c) && *c != trek_core::paths::chats_dir()
                    }) {
                        let _ = std::fs::remove_dir_all(chat);
                    }
                    t.cwd = Some(folder);
                    t.title = title;
                },
                cx,
            )
            .map_err(|e| e.to_string())?;
        let _ = study::record(
            &dir,
            study::Session {
                thread: id.clone(),
                kind,
                topic,
                started_at: now_ms(),
            },
        );
        if open {
            self.navigate(Route::Thread(id.clone()), cx);
        }
        let first = study::with_session(&first, &id);
        self.send_to(&id, first, images, cx);
        Ok(id)
    }

    /// The study folder thread `id` works in, when it's a study session.
    pub fn study_folder_of(&self, id: &str) -> Option<PathBuf> {
        self.thread(id)
            .and_then(|t| t.cwd.clone())
            .filter(|c| is_study_folder(c))
    }

    /// A message going to study session `id`: when it's a card's answer the card graded wrong
    /// against its committed key, the question goes in the learner's bank to come back in Review.
    pub(super) fn study_message_sent(&mut self, id: &str, text: &str) {
        let Some(dir) = self.study_folder_of(id) else {
            return;
        };
        let Some(sent) = study::submission(text) else {
            return;
        };
        if sent.result() != Some(false) {
            return;
        }
        let Some(question) = self.last_answer(id).and_then(|a| study::last_question(&a)) else {
            return;
        };
        let topic = study::sessions(&dir)
            .into_iter()
            .find(|s| s.thread == id)
            .map(|s| s.topic)
            .unwrap_or_default();
        if let Err(e) = study::review::record_miss(&dir, id, &topic, question.to_json(), now_ms()) {
            tracing::warn!("couldn't keep a missed question: {e}");
        }
    }

    /// Ask `question` on the side of study session `id`: a side chat beside it, in the learner's
    /// folder, told the session's question is still open, shown in the tools panel. Whether it
    /// started.
    pub fn study_aside(&mut self, id: &str, question: &str, cx: &mut Context<Self>) -> bool {
        if self.study_folder_of(id).is_none() {
            return false;
        }
        let text = format!("{}{question}", study::ASIDE_HEAD);
        let Some(side) = self.start_side_chat_beside(id, text, vec![], cx) else {
            return false;
        };
        crate::privacy::count_action("study-aside");
        self.side_chat.show(&side);
        cx.emit(WorkspaceEvent::OpenTool(super::PanelTool::SideChat));
        true
    }

    /// Keep `text` (an answer in study session `id`) in the learner's notebook, and say so.
    pub fn save_to_notebook(&mut self, id: &str, text: &str, cx: &mut Context<Self>) {
        let dir = self.study_folder_of(id).unwrap_or_else(study::dir);
        let topic = study::sessions(&dir)
            .into_iter()
            .find(|s| s.thread == id)
            .map(|s| s.topic);
        let title = notebook_title(text, topic.as_deref());
        let saved = study::ensure(&dir).and_then(|_| {
            study::notebook::save(
                &dir,
                study::notebook::EntryKind::Saved,
                &title,
                Some(id),
                topic.as_deref(),
                text,
                now_ms(),
            )
        });
        crate::privacy::count_action("study-save-notebook");
        let message = match saved {
            Ok(_) => format!("Saved to your notebook: {title}"),
            Err(e) => format!("Couldn't save it to the notebook: {e}"),
        };
        cx.emit(WorkspaceEvent::Toast {
            message,
            undo: None,
        });
    }

    /// Whether a session can start: the agent it would use is signed in and can work with files.
    /// With none (nothing signed in, or only providers that run no tools), Study says so instead.
    pub fn study_agent_ready(&self) -> bool {
        self.study_agent_ready_for(&self.study_prefs().agent)
    }

    /// `study_agent_ready` for `agent`.
    pub fn study_agent_ready_for(&self, agent: &AgentId) -> bool {
        let agent = agent.clone();
        // `ready_agents` always offers Claude Code, signed in or not, so a CLI agent has to be
        // found ready by detection too.
        let detected = matches!(agent, AgentId::Direct(_))
            || self.agents.iter().any(|a| {
                a.agent == agent && a.availability == trek_core::detect::Availability::Ready
            });
        detected && self.ready_agents().contains(&agent) && study_agent_works(&agent)
    }

    /// The draft's agent and model, if it can work with files (the session reads the learner's
    /// sources and keeps their maps); else the user's default agent, or the first that can. Never
    /// in a worktree or plan mode.
    pub(crate) fn study_prefs(&self) -> super::Prefs {
        let works = study_agent_works;
        let ready = self.ready_agents();
        let mut p = self.draft_prefs.clone();
        if !(ready.contains(&p.agent) && works(&p.agent)) {
            let default = AgentId::from_key(&self.settings.general.default_agent);
            if ready.contains(&default) && works(&default) {
                p.agent = default;
                p.model = self.settings.general.default_model.clone();
            } else if let Some(a) = ready.into_iter().find(works) {
                p.agent = a;
                p.model = None;
            }
        }
        p.worktree = false;
        p.plan = false;
        p
    }
}

/// Whether `dir` is a study folder: the first learner's or another's inside it.
pub fn is_study_folder(dir: &std::path::Path) -> bool {
    study::learners::is_within(&study::root(), dir)
}

/// Whether `agent` can work with the learner's folder: a provider that runs no tools can't (the
/// mock stands in for a real agent in tests).
pub(crate) fn study_agent_works(agent: &AgentId) -> bool {
    !matches!(agent, AgentId::Direct(p) if !trek_core::catalog::is_mock(p))
}

/// A notebook entry's title for an answer: its first heading, else its first line (cut at a
/// sentence or 72 characters), else the session's topic.
fn notebook_title(text: &str, topic: Option<&str>) -> String {
    // The prose: lines outside code and Trek's blocks.
    let mut fenced = false;
    let prose: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| {
            if l.starts_with("```") || l.starts_with("~~~") {
                fenced = !fenced;
                return false;
            }
            !fenced && !l.is_empty()
        })
        .collect();
    let lines = || prose.iter().copied();
    let heading = lines().find_map(|l| {
        l.strip_prefix('#')
            .map(|h| h.trim_start_matches('#').trim())
    });
    let line = heading.or_else(|| lines().next()).unwrap_or("");
    let line = line
        .split(". ")
        .next()
        .unwrap_or(line)
        .trim_end_matches('.');
    let mut title: String = line
        .chars()
        .filter(|c| !matches!(c, '*' | '_' | '`'))
        .take(72)
        .collect();
    if line.chars().count() > 72 {
        title.push('…');
    }
    if title.trim().is_empty() {
        topic.unwrap_or("Saved answer").to_string()
    } else {
        title.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::notebook_title;

    #[test]
    fn a_saved_answer_is_titled_by_its_heading_or_first_sentence() {
        assert_eq!(
            notebook_title("## Eigenvalues\nThey scale.", None),
            "Eigenvalues"
        );
        assert_eq!(
            notebook_title(
                "**Softmax** makes weights positive. Then it normalises.",
                None
            ),
            "Softmax makes weights positive"
        );
        assert_eq!(
            notebook_title("```trek-viz\n{}\n```", Some("Graphs")),
            "Graphs"
        );
    }
}
