//! What the update card (`crate::update_card`) asks of the workspace: what it says now, the short
//! lines about the version on it, which picture it wears, and a version skipped.

use super::*;
use crate::updater::card::{self, Card};

impl Workspace {
    /// The update card as things stand. `after`: it was opened on what this version brought.
    pub fn update_card(&self, after: bool, cx: &App) -> Card {
        let updates = &self.settings.updates;
        let offer = self.updater.offer.as_ref().map(|o| o.version.to_string());
        card::card(
            &self.updater.status,
            &self.update_view(cx),
            self.restart_moment(cx),
            card::About {
                running: trek_core::VERSION,
                channel: updates.channel,
                auto_download: updates.auto_download,
                blocker: self.update_blocker(),
                failure: self.updater.failure,
                offer: offer.as_deref(),
                later: self.updater.later.as_deref(),
                whats_new: after.then(|| card::WhatsNew {
                    from: self.updated_from().map(|u| u.from.as_str()),
                    today: self.updated_from().is_some_and(|u| today(u.at)),
                }),
            },
        )
    }

    /// This launch is the first of a new version: the sidebar's row says so. With the sidebar out
    /// of sight, a toast does, once the window is up to show it.
    pub fn updated(&mut self, from: String, cx: &mut Context<Self>) {
        let message = t!("launch-updated", version = trek_core::VERSION, from = &from);
        self.settings.updates.updated = Some(trek_core::settings::Updated {
            from,
            to: trek_core::VERSION.into(),
            at: now_ms(),
        });
        self.save_settings(cx);
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| {
                if this.sidebar_folded() || this.ide() {
                    cx.emit(WorkspaceEvent::Toast {
                        message,
                        undo: None,
                    })
                }
            });
        })
        .detach();
    }

    /// The update that brought the version running, if that's known.
    pub fn updated_from(&self) -> Option<&trek_core::settings::Updated> {
        (self.settings.updates.updated.as_ref()).filter(|u| u.to == trek_core::VERSION)
    }

    /// `action` restarts Trek the moment it's asked for, with nothing to wait for.
    pub fn restarts_at_once(&self, action: UpdateAction, cx: &App) -> bool {
        match (action, &self.updater.status) {
            (UpdateAction::Restart, UpdateStatus::Ready { .. }) => {
                let moment = self.restart_moment(cx);
                !moment.running.any() && moment.unsaved == 0
            }
            (
                UpdateAction::InstallNow,
                UpdateStatus::Ready { .. } | UpdateStatus::RestartPending { .. },
            )
            | (UpdateAction::RestartNow, UpdateStatus::RestartPending { .. }) => true,
            _ => false,
        }
    }

    /// An update is on its way or on offer: what the card is about, rather than what the last one
    /// brought.
    pub fn update_under_way(&self) -> bool {
        matches!(
            self.updater.status,
            UpdateStatus::Available { .. }
                | UpdateStatus::Downloading { .. }
                | UpdateStatus::Ready { .. }
                | UpdateStatus::RestartPending { .. }
        )
    }

    /// Settings › Updates has a way to the card: an update, one that failed, or a place Trek can't
    /// update from.
    pub fn update_has_details(&self) -> bool {
        self.update_under_way()
            || matches!(
                self.updater.status,
                UpdateStatus::Failed(_) | UpdateStatus::Coming { .. }
            )
            || self.update_blocker().is_some_and(|b| !b.notify_only())
    }

    /// What the version on the card brings, in a few short lines.
    pub fn update_lines(&self, after: bool) -> Vec<String> {
        if after {
            return self
                .updater
                .installed_release()
                .map(|r| card::short_lines(&r.notes))
                .unwrap_or_default();
        }
        let Some(offer) = &self.updater.offer else {
            return vec![];
        };
        card::short_lines(&offer.notes)
    }

    /// Everything the card's version brings: the releases since this one, or this one's own notes.
    /// With the link to read on.
    pub fn update_changes(&self, after: bool) -> Option<UpdateChanges> {
        let release = |r: &trek_core::changelog::Release| {
            (!r.url.is_empty()).then(|| (t!("updater-release"), r.url.clone()))
        };
        if after {
            let r = self.updater.installed_release()?;
            return Some(UpdateChanges {
                title: t!("updater-whats-new-in", version = r.version.to_string()),
                link: release(r),
                releases: vec![r.clone()],
            });
        }
        let changes = self.pending_changes()?;
        Some(UpdateChanges {
            title: match changes.releases.as_slice() {
                [one] => t!("updater-whats-new-in", version = one.version.to_string()),
                many => t!("updater-changes", count = many.len()),
            },
            link: changes
                .compare
                .map(|url| (t!("updater-compare"), url))
                .or_else(|| changes.releases.first().and_then(release)),
            releases: changes.releases,
        })
    }

    /// The user doesn't want this version: the sidebar stops offering it. Settings › Updates still
    /// does, and a newer one is offered as usual.
    pub fn skip_update(&mut self, cx: &mut Context<Self>) {
        if let UpdateStatus::Available { version } = &self.updater.status {
            self.settings.updates.skipped = version.clone();
            self.save_settings(cx);
            cx.notify();
        }
    }

    /// The version found is one the user skipped.
    pub fn update_skipped(&self) -> bool {
        matches!(&self.updater.status, UpdateStatus::Available { version }
            if *version == self.settings.updates.skipped)
    }

    /// The card's picture: the user's own background art, or the release's painting.
    pub fn update_art(&self, version: &str) -> String {
        crate::backgrounds::update_art(self.settings.appearance.background.as_deref(), version)
    }
}

/// `at` is today, where the user is.
fn today(at: i64) -> bool {
    use chrono::{DateTime, Local};
    DateTime::from_timestamp_millis(at)
        .is_some_and(|at| at.with_timezone(&Local).date_naive() == Local::now().date_naive())
}

/// See [`Workspace::update_changes`].
pub struct UpdateChanges {
    pub title: String,
    pub releases: Vec<trek_core::changelog::Release>,
    pub link: Option<(String, String)>,
}
