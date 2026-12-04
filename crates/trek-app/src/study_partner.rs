//! The Study partner in the app (`trek_core::bots::partner`): what New bot fills in when it's
//! picked, and its conversations started as study sessions, in the learner's study folder and in
//! no project, so the sidebar and Study list them with the rest.

use crate::workspace::{MakeThreadError, Prefs, Workspace};
use gpui_kit::Context;
use std::path::{Path, PathBuf};
use trek_core::bots::partner;
use trek_core::{skills, study};

/// What New bot starts a Study partner with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    /// Its standing instructions, naming the guide and the study folder.
    pub instructions: String,
    /// The folder its conversations work in.
    pub folder: PathBuf,
    /// The daily review nudge: when, and what it asks.
    pub schedule: String,
    pub routine: String,
}

/// The Study partner's template for this learner: the study folder made ready and the guide
/// written where the instructions say it is.
pub fn template() -> anyhow::Result<Template> {
    let folder = study::dir();
    study::ensure(&folder)?;
    let guide = skills::shipped(skills::STUDY)?;
    Ok(Template {
        instructions: partner::instructions(&guide, &folder),
        folder,
        schedule: partner::NUDGE.text(),
        routine: partner::ROUTINE.to_string(),
    })
}

/// Whether `folder` is the learner's study folder: a bot working there is a Study partner.
pub fn is_study_folder(folder: &Path) -> bool {
    folder == study::dir()
}

/// Start one of a Study partner's conversations: a thread in the study folder outside every
/// project (as `Workspace::start_study_with` makes a session), titled `title`, recorded as a
/// session on `ask`.
pub fn start_thread(
    ws: &mut Workspace,
    prefs: Prefs,
    first: &str,
    title: String,
    ask: &str,
    cx: &mut Context<Workspace>,
) -> Result<String, MakeThreadError> {
    let dir = study::dir();
    study::ensure(&dir).map_err(|e| MakeThreadError::Folder(e.to_string()))?;
    // The guide stays where its instructions say, and current.
    let _ = skills::shipped(skills::STUDY);
    let folder = dir.clone();
    let id =
        ws.make_thread(
            None,
            prefs,
            first,
            false,
            move |t| {
                // A thread in no project is given a chat folder of its own: this one works in the
                // study folder instead, so the empty one goes.
                if let Some(chat) = t.cwd.take().filter(|c| {
                    trek_core::paths::is_chat_dir(c) && *c != trek_core::paths::chats_dir()
                }) {
                    let _ = std::fs::remove_dir_all(chat);
                }
                t.cwd = Some(folder);
                t.title = title;
            },
            cx,
        )?;
    let _ = study::record(
        &dir,
        study::Session {
            thread: id.clone(),
            kind: study::Kind::Learn,
            topic: trek_core::import_title(ask),
            started_at: trek_core::store::now_ms(),
        },
    );
    Ok(id)
}
