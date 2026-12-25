//! The computer that has a thread of another one's meanwhile (`super`): it takes it, works on it
//! as on any thread of its own, and gives it back when it's asked to. Only the device that sent a
//! thread can ask for it (`from`: the server's word for who's asking, never the message's), and a
//! move is taken once however often it's asked for.

use super::{Carried, FILE_EXT, Step, Visit, clean, files_of, make_files, remove, where_it_is};
use super::{work_in, work_out};
use crate::remote::uploads;
use crate::workspace::{MachineStart, Prefs, Workspace, WorkspaceEvent};
use base64::Engine as _;
use gpui_kit::{Context, Task};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use trek_core::carry::{self, Way};
use trek_core::lineage::{self, Link};
use trek_core::store::now_ms;
use trek_core::{AgentId, HandHolding};
use trek_remote as tr;

/// The most moves remembered as refused.
const REFUSED: usize = 64;

#[derive(Default)]
pub(crate) struct Taking {
    /// Moves being taken now, by who asked and their id.
    now: HashSet<(String, String)>,
    /// Moves this computer said it hasn't got: one of these that comes late isn't taken, as the
    /// other computer has gone on with it.
    refused: Vec<(String, String)>,
    /// Worktrees being made for the threads that are coming, no thread's yet.
    pub(super) planned: Vec<trek_core::worktree::Worktree>,
    /// Moves whose work is being packed for the way back.
    packing: HashSet<String>,
}

fn unknown() -> tr::HostError {
    tr::HostError::not_found("That thread isn't here")
}

/// Why nothing here can say more of a folder than git did.
fn failed(e: anyhow::Error) -> tr::HostError {
    tr::HostError::other(format!("{e:#}"))
}

impl Workspace {
    /// The thread move `req` made here, with its record.
    fn visit_of(&self, req: &tr::CarryMove) -> Option<(String, Visit)> {
        self.carries.records.iter().find_map(|(id, c)| match c {
            Carried::Visit(v) if v.move_id == req.move_id && v.from == req.from => {
                Some((id.clone(), v.clone()))
            }
            _ => None,
        })
    }

    /// `visit_of`, for a thread that's still here.
    fn visiting(&self, req: &tr::CarryMove) -> tr::HostResult<(String, Visit)> {
        self.visit_of(req)
            .filter(|(id, _)| {
                self.thread(id).is_some() || matches!(self.store.thread(id), Ok(Some(_)))
            })
            .ok_or_else(unknown)
    }

    fn carry_project(&self, id: &str) -> tr::HostResult<PathBuf> {
        self.project(id)
            .map(|p| p.path.clone())
            .ok_or_else(|| tr::HostError::not_found("No such project"))
    }

    /// `carry_ask`: which of the commits the project has.
    pub(crate) fn remote_carry_ask(
        &mut self,
        req: tr::CarryAsk,
        reply: tr::Reply<Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        let project = match self.carry_project(&req.project_id) {
            Ok(p) => p,
            Err(e) => {
                let _ = reply.send(Err(e));
                return;
            }
        };
        cx.background_executor()
            .spawn(async move {
                let _ = reply.send(carry::known(&project, &req.commits).map_err(failed));
            })
            .detach();
    }

    /// `carry_take`: the thread goes on here, in a worktree of its own with its commits and changed
    /// files as they were. `access` is what it had there, checked against this computer's lock.
    pub(crate) fn remote_carry_take(
        &mut self,
        req: tr::CarryTake,
        access: HandHolding,
        reply: tr::Reply<String>,
        cx: &mut Context<Self>,
    ) {
        let key = (req.from.clone(), req.move_id.clone());
        let mv = tr::CarryMove {
            move_id: req.move_id.clone(),
            from: req.from.clone(),
        };
        if let Some((id, _)) = self.visit_of(&mv) {
            let _ = reply.send(Ok(id));
            return;
        }
        let plan = match self.carry_plan(&req, access, &key) {
            Ok(p) => p,
            Err(e) => {
                let _ = reply.send(Err(e));
                return;
            }
        };
        self.carries.here.now.insert(key.clone());
        self.carries.here.planned.push(plan.worktree.clone());
        let task = cx.spawn(async move |this, cx| {
            let (work, bundle, talk) = (
                plan.work.clone(),
                req.bundle.clone(),
                req.transcript.clone(),
            );
            let (project, wt, copy) = (
                plan.project.clone(),
                plan.worktree.clone(),
                plan.copy.clone(),
            );
            let move_id = req.move_id.clone();
            let put = cx
                .background_executor()
                .spawn(async move {
                    let files = make_files(&move_id).map_err(failed)?;
                    let into = files.join("in.bundle");
                    uploads::move_to(&bundle, &into)?;
                    if let Some(t) = &talk {
                        uploads::move_to(t, &files.join("in.md"))?;
                    }
                    let done = carry::receive(&project, &move_id, Way::Out, &into, &work)
                        .and_then(|()| carry::check_out(&project, &wt, &work, &copy))
                        .map_err(failed);
                    remove(&into);
                    if done.is_err() {
                        let _ = carry::forget(&project, &move_id);
                        let _ = std::fs::remove_dir_all(&files);
                    }
                    done
                })
                .await;
            let taken = this.update(cx, |ws, cx| {
                ws.carries.here.now.remove(&key);
                (ws.carries.here.planned).retain(|w| w.path != plan.worktree.path);
                put.and_then(|()| ws.carry_start(req, plan, cx))
            });
            let _ = reply.send(taken.unwrap_or_else(|_| Err(tr::HostError::other("Trek closed"))));
        });
        self.keep(task);
    }

    /// Whether `req` can be taken, and as what.
    fn carry_plan(
        &mut self,
        req: &tr::CarryTake,
        access: HandHolding,
        key: &(String, String),
    ) -> tr::HostResult<Plan> {
        let here = crate::machines::this_name();
        if self.carries.here.refused.contains(key) {
            return Err(tr::HostError::conflict("That move was given up"));
        }
        if self.carries.here.now.contains(key) {
            return Err(tr::HostError::conflict("It's being taken now"));
        }
        let work =
            work_in(&req.work).ok_or_else(|| tr::HostError::bad_request("Those aren't commits"))?;
        let project = self.carry_project(&req.project_id)?;
        if !crate::workspace::in_repo(Some(&project)) {
            return Err(tr::HostError::bad_request(format!(
                "That project isn't a git repository on {here}"
            )));
        }
        let Some(start) = MachineStart::brought(&req.rules) else {
            return Err(tr::HostError::bad_request(format!(
                "A permission rule that came with it can't be read on {here}: update Trek there"
            )));
        };
        let agent = AgentId::from_key(&req.agent);
        if !self.ready_agents().contains(&agent) {
            return Err(tr::HostError::not_found(format!(
                "{} isn't set up on {here}",
                agent.display_name()
            )));
        }
        let models = self.models_for(&agent);
        let model = (req.model.clone())
            .filter(|m| {
                models.is_empty() || models.iter().any(|i| crate::composer::same_model(m, &i.id))
            })
            .or_else(|| crate::composer::default_model(&models).map(|m| m.id.clone()));
        if let Some(why) = self.at_limit(&agent, None, model.as_deref()) {
            return Err(tr::HostError::conflict(why));
        }
        let mut effort = (req.effort.as_deref())
            .and_then(trek_core::Effort::parse)
            .unwrap_or(self.draft_prefs.effort);
        if let Some(m) = (model.as_ref())
            .and_then(|id| {
                models
                    .iter()
                    .find(|m| crate::composer::same_model(id, &m.id))
            })
            .filter(|m| !m.efforts.is_empty())
        {
            effort = effort.clamp_to(&m.efforts);
        }
        let title: String = req.title.trim().chars().take(80).collect();
        let worktree = trek_core::worktree::plan(
            &trek_core::worktree::worktrees_dir(),
            &project,
            &title,
            &self.worktrees_taken(),
        )
        .map_err(failed)?;
        Ok(Plan {
            copy: self.project_prefs(&project).worktree_copy,
            prefs: Prefs {
                agent,
                model,
                effort,
                hand_holding: access,
                plan: req.plan,
                fast: false,
                worktree: false,
                account: None,
            },
            work,
            project,
            worktree,
            title,
            start,
        })
    }

    /// The files are in place: make the thread, keep where it's from, and send it the message.
    fn carry_start(
        &mut self,
        req: tr::CarryTake,
        plan: Plan,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<String> {
        let undo = (
            plan.project.clone(),
            plan.worktree.clone(),
            req.move_id.clone(),
        );
        let (wt, title, kept) = (plan.worktree.clone(), plan.title, req.kept_from_muse);
        let made = self.make_thread(
            Some(plan.project),
            plan.prefs,
            &req.message,
            false,
            move |t| {
                t.cwd = Some(wt.path.clone());
                t.worktree = Some(wt);
                t.kept_from_muse = kept;
                if !title.is_empty() {
                    t.title = title;
                }
            },
            cx,
        );
        let id = match made {
            Ok(id) => id,
            Err(e) => {
                drop_worktree(undo, cx);
                return Err(tr::HostError::other(e.to_string()));
            }
        };
        let talk = files_of(&req.move_id).join("in.md");
        let visit = Visit {
            move_id: req.move_id.clone(),
            from: req.from,
            name: req.computer.clone(),
            sent: plan.work,
            step: Step::Here,
            handover: format!(
                "This conversation began on another of the user's computers, {}, and goes on here. The files are as they were there: the same commits, with what wasn't committed still uncommitted, in a worktree of its own. Files git ignores (installed packages, build output, .env files) didn't come along.{}\n\n{}",
                req.computer,
                where_it_is(talk.is_file().then_some(talk.as_path())),
                req.handover,
            ),
        };
        // Rules that hold for it and where it's from are kept before it does anything: a thread
        // that ran on without them could never be asked back for.
        let kept = self.keep_machine_start(&id, plan.start)
            && self.keep_carried(&id, Some(Carried::Visit(visit)));
        if !kept {
            self.delete_thread(&id, cx);
            drop_worktree(undo, cx);
            return Err(tr::HostError::other("Trek couldn't save it"));
        }
        let row = lineage::row(
            Link::ContinuedFrom,
            &format!("{}{}", crate::workspace::SENT_FROM, req.move_id),
            &format!("“{}” on {}", req.title.trim(), req.computer),
        );
        self.carry_say(&id, row, cx);
        self.send_to(&id, req.message, vec![], cx);
        self.threads_gen += 1;
        cx.notify();
        Ok(id)
    }

    /// `carry_state`: the thread a move made here. A move that isn't here never will be: whoever
    /// asks goes on without it.
    pub(crate) fn remote_carry_state(&mut self, req: tr::CarryMove) -> tr::HostResult<String> {
        if let Some((id, _)) = self.visit_of(&req) {
            return Ok(id);
        }
        let key = (req.from, req.move_id);
        if self.carries.here.now.contains(&key) {
            return Err(tr::HostError::conflict("It's being taken now"));
        }
        let refused = &mut self.carries.here.refused;
        if !refused.contains(&key) {
            refused.push(key);
            if refused.len() > REFUSED {
                refused.remove(0);
            }
        }
        Err(unknown())
    }

    /// `carry_back`: stop the thread, close it here, and pack what it did.
    pub(crate) fn remote_carry_back(
        &mut self,
        req: tr::CarryMove,
        reply: tr::Reply<tr::CarryPack>,
        cx: &mut Context<Self>,
    ) {
        let (id, mut visit) = match self.visiting(&req) {
            Ok(v) => v,
            Err(e) => {
                let _ = reply.send(Err(e));
                return;
            }
        };
        let here = crate::machines::this_name();
        let refuse = match visit.step {
            Step::Here | Step::Packed => None,
            Step::Gone => Some("It's back already".to_string()),
            Step::Kept => Some(format!("It was kept on {here}")),
        };
        if let Some(why) = refuse {
            let _ = reply.send(Err(tr::HostError::conflict(why)));
            return;
        }
        let Some(thread) = self.thread(&id).cloned() else {
            // Archived here: its files may be gone with its worktree.
            let _ = reply.send(Err(tr::HostError::conflict(format!(
                "It was archived on {here}"
            ))));
            return;
        };
        let Some(dir) = thread.cwd.clone().filter(|d| d.is_dir()) else {
            let _ = reply.send(Err(tr::HostError::other(format!(
                "Its folder on {here} is gone"
            ))));
            return;
        };
        // Asked again while it's being packed, over a new connection: one at a time.
        if self.carries.here.packing.contains(&req.move_id) {
            let again = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let _ = this.update(cx, |ws, cx| ws.remote_carry_back(req, reply, cx));
            });
            self.keep(again);
            return;
        }
        visit.step = Step::Packed;
        let sent = visit.sent.clone();
        if !self.keep_carried(&id, Some(Carried::Visit(visit))) {
            let _ = reply.send(Err(tr::HostError::other("Trek couldn't save")));
            return;
        }
        self.carries.here.packing.insert(req.move_id.clone());
        let ended = self.carry_stop(&id, cx);
        let move_id = req.move_id.clone();
        let task = cx.spawn(async move |this, cx| {
            for e in ended {
                e.await;
            }
            let _ = this.update(cx, |ws, cx| ws.carry_stopped(&id, cx));
            let told = super::with_loaded(&this, cx, &id, |ws, _| {
                let t = ws.thread(&id)?;
                Some((ws.carry_story(t)?, ws.transcript_markdown(&id)))
            })
            .await
            .flatten();
            let packed = match told {
                None => Err(tr::HostError::other("Its conversation couldn't be read")),
                Some((handover, talk)) => {
                    cx.background_executor()
                        .spawn(async move { pack_back(&dir, &move_id, &sent, handover, &talk) })
                        .await
                }
            };
            let failed = packed.is_err();
            let _ = this.update(cx, |ws, cx| {
                ws.carries.here.packing.remove(&req.move_id);
                // It stays here: worked on again when the person says so.
                let packed = |v: &Visit| v.step == Step::Packed;
                if failed && ws.visit_of(&req).is_some_and(|(_, v)| packed(&v)) {
                    ws.carry_goes_on(&id, Step::Here, cx);
                }
            });
            let _ = reply.send(packed);
        });
        self.keep(task);
        cx.notify();
    }

    /// `carry_piece`: a piece of what was packed.
    pub(crate) fn remote_carry_piece(
        &mut self,
        req: tr::CarryPiece,
        reply: tr::Reply<tr::CarryBytes>,
        cx: &mut Context<Self>,
    ) {
        let mv = tr::CarryMove {
            move_id: req.move_id.clone(),
            from: req.from.clone(),
        };
        let packed = self
            .visiting(&mv)
            .and_then(|(_, v)| match v.step == Step::Packed {
                true => Ok(()),
                false => Err(tr::HostError::conflict("It isn't on its way back")),
            });
        if let Err(e) = packed {
            let _ = reply.send(Err(e));
            return;
        }
        let file = files_of(&req.move_id).join(match req.file {
            tr::CarryFile::Bundle => "back.bundle",
            tr::CarryFile::Transcript => "back.md",
        });
        cx.background_executor()
            .spawn(async move {
                let _ = reply.send(piece(&file, req.offset).map_err(|e| failed(e.into())));
            })
            .detach();
    }

    /// `carry_done`: it's in place on the computer it came from. Closed here from now on.
    pub(crate) fn remote_carry_done(
        &mut self,
        req: tr::CarryMove,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        let (id, mut visit) = self.visiting(&req)?;
        match visit.step {
            Step::Gone => return Ok(()),
            Step::Kept | Step::Here => {
                return Err(tr::HostError::conflict(format!(
                    "It was kept on {}",
                    crate::machines::this_name()
                )));
            }
            Step::Packed => {}
        }
        visit.step = Step::Gone;
        if !self.keep_carried(&id, Some(Carried::Visit(visit))) {
            return Err(tr::HostError::other("Trek couldn't save"));
        }
        if let Some(dir) = self.thread(&id).and_then(|t| t.cwd.clone()) {
            put_back_away(&dir, &req.move_id, cx).detach();
        }
        // Nothing more to do with it here: out of the way, as a finished thread is.
        self.mutate_thread(&id, cx, |t| {
            t.settled_at = Some(now_ms());
            t.pinned_at = None;
        });
        cx.notify();
        Ok(())
    }

    /// `carry_stay`: it couldn't be put in place there, so it goes on here.
    pub(crate) fn remote_carry_stay(
        &mut self,
        req: tr::CarryMove,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        let (id, visit) = self.visiting(&req)?;
        if visit.step == Step::Packed {
            self.carry_goes_on(&id, Step::Here, cx);
        }
        Ok(())
    }

    /// Thread `id` is worked on here again, at `step` (`Here`, or `Kept` for good).
    fn carry_goes_on(&mut self, id: &str, step: Step, cx: &mut Context<Self>) {
        let Some(Carried::Visit(v)) = self.carried(id) else {
            return;
        };
        let mut v = v.clone();
        v.step = step;
        let move_id = v.move_id.clone();
        self.keep_carried(id, Some(Carried::Visit(v)));
        for f in ["back.bundle", "back.md"] {
            remove(&files_of(&move_id).join(f));
        }
        self.carry_open_again(id, cx);
    }

    /// "Keep it here": the thread was on its way back, and the person has it go on here instead
    /// (the other computer never came for it, say).
    pub fn carry_keep_here(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(Carried::Visit(v)) = self.carried(id)
            && v.step == Step::Packed
        {
            let name = v.name.clone();
            self.carry_goes_on(id, Step::Kept, cx);
            cx.emit(WorkspaceEvent::Toast {
                message: format!("Goes on here. {name} can't bring it back any more."),
                undo: None,
            });
        }
    }
}

/// What a take was checked to be.
struct Plan {
    project: PathBuf,
    worktree: trek_core::worktree::Worktree,
    copy: Vec<String>,
    work: carry::Work,
    prefs: Prefs,
    title: String,
    start: MachineStart,
}

/// The thread couldn't be made: its worktree goes, with what came for it.
fn drop_worktree(
    (project, wt, move_id): (PathBuf, trek_core::worktree::Worktree, String),
    cx: &mut Context<Workspace>,
) {
    cx.background_executor()
        .spawn(async move {
            let changed = trek_core::worktree::removal(&project, &wt).uncommitted;
            if let Err(e) = trek_core::worktree::remove(&project, &wt, changed, true) {
                tracing::warn!("take away a worktree nothing came of: {e:#}");
            }
            let _ = carry::forget(&project, &move_id);
            let _ = std::fs::remove_dir_all(files_of(&move_id));
        })
        .detach();
}

/// It's back: the packed files go. The conversation that came with it stays, for its thread here.
fn put_back_away(dir: &Path, move_id: &str, cx: &mut Context<Workspace>) -> Task<()> {
    let (dir, move_id) = (dir.to_path_buf(), move_id.to_string());
    cx.background_executor().spawn(async move {
        let _ = carry::forget(&dir, &move_id);
        for f in ["back.bundle", "back.md"] {
            remove(&files_of(&move_id).join(f));
        }
    })
}

fn pack_back(
    dir: &Path,
    move_id: &str,
    sent: &carry::Work,
    handover: String,
    talk: &str,
) -> tr::HostResult<tr::CarryPack> {
    if let Some(b) = carry::blocked(dir) {
        return Err(tr::HostError::other(super::blocked_words(b)));
    }
    let files = make_files(move_id).map_err(failed)?;
    let (bundle, md) = (files.join("back.bundle"), files.join("back.md"));
    // Asked again after a dropped connection: as it is now.
    remove(&bundle);
    trek_private::write(&md, clean(talk).as_bytes()).map_err(|e| failed(e.into()))?;
    // It has what it sent.
    let known = [sent.files.clone(), sent.head.clone()];
    let pack = carry::pack(dir, move_id, Way::Back, &known, &bundle).map_err(failed)?;
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len());
    let bundle = len(&bundle).map_err(|e| failed(e.into()))?;
    if bundle > tr::MAX_UPLOAD {
        return Err(tr::HostError::other(format!(
            "It's more than {}, the most Trek sends at once",
            tr::upload_size_words(tr::MAX_UPLOAD)
        )));
    }
    Ok(tr::CarryPack {
        work: work_out(&pack.work),
        bundle,
        transcript: len(&md).map_err(|e| failed(e.into()))?,
        handover,
        stays: pack.stays,
    })
}

/// The bytes of `file` from `offset`, as many as go at once.
fn piece(file: &Path, offset: u64) -> std::io::Result<tr::CarryBytes> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut f = std::fs::File::open(file)?;
    f.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![];
    f.take(tr::MAX_CARRY_PIECE).read_to_end(&mut bytes)?;
    Ok(tr::CarryBytes {
        offset,
        data: base64::engine::general_purpose::STANDARD.encode(&bytes),
    })
}

/// Whether an upload is what's left of a move that was sent here and never taken.
pub(crate) fn is_leftover(path: &Path) -> bool {
    path.extension().is_some_and(|x| x == FILE_EXT)
}
