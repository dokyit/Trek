//! What the update card says and offers, for every state the updater can be in: plain values, from
//! the same view Settings › Updates shows (`describe_update`, `wait::with_running`), so the two
//! never disagree. The card is drawn by trek-app's `update_card`; its picture by `art`.

use crate::wait::{Hold, Moment};
use crate::{UpdateAction, UpdateStatus, UpdateView};
use trek_core::settings::Channel;
use trek_core::update::Blocker;
use trek_i18n::t;

/// What a button, or the link in the card's text, does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Do(UpdateAction),
    /// Only the card goes: what's under way carries on.
    Close,
    /// Don't offer this version again (a newer one is offered afresh).
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Filled: the step that gets the update in.
    Main,
    Outline,
    Plain,
    /// Plain, and quieter than the one before it.
    Quiet,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub label: String,
    pub press: Press,
    pub look: Look,
}

/// How far the card's picture has come. `To` is the download's own progress and nothing else.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Picture {
    /// The whole of it, dim: nothing has been downloaded.
    Dim,
    To(f32),
    Whole,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// The version in the big numerals: the one on offer, else the one running.
    pub version: String,
    pub head: String,
    pub line: String,
    /// A link at the end of `line`: going ahead at once, in words that say what it costs.
    pub link: Option<(String, UpdateAction)>,
    pub buttons: Vec<Button>,
    /// Something is being looked for or copied: the first button spins.
    pub busy: bool,
    pub picture: Picture,
}

/// Where an update got to before it failed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Failure {
    /// Only the check for one did.
    #[default]
    Check,
    /// This much had been downloaded.
    Download(f32),
    Install,
    /// It's installed, and Trek couldn't start itself again.
    Restart,
}

/// The rest of what the card goes by, beside the status and its view.
#[derive(Debug, Clone, Copy)]
pub struct About<'a> {
    pub running: &'a str,
    pub channel: Channel,
    pub auto_download: bool,
    pub blocker: Option<Blocker>,
    pub failure: Failure,
    /// The version on offer, which a failure doesn't name.
    pub offer: Option<&'a str>,
    /// The version the user chose Later for.
    pub later: Option<&'a str>,
    /// The card is open on what this version brought, just after an update.
    pub whats_new: Option<WhatsNew<'a>>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WhatsNew<'a> {
    /// The version before this one, if it's known.
    pub from: Option<&'a str>,
    pub today: bool,
}

fn button(label: String, press: Press, look: Look) -> Button {
    Button { label, press, look }
}

fn close(look: Look) -> Button {
    button(t!("updater-card-close"), Press::Close, look)
}

fn act(action: UpdateAction, look: Look) -> Button {
    button(action.label(), Press::Do(action), look)
}

/// The steps the view has, then a way to close the card.
fn steps(view: &UpdateView) -> Vec<Button> {
    let mut out: Vec<Button> = view
        .action
        .map(|a| {
            act(
                a,
                if a.is_primary() {
                    Look::Main
                } else {
                    Look::Outline
                },
            )
        })
        .into_iter()
        .chain(view.secondary.map(|a| act(a, Look::Plain)))
        .collect();
    out.push(close(if out.is_empty() {
        Look::Outline
    } else {
        Look::Plain
    }));
    out
}

pub fn card(status: &UpdateStatus, view: &UpdateView, moment: Moment, about: About) -> Card {
    let plain = |head: String, line: String, picture: Picture| Card {
        version: about.running.to_string(),
        head,
        line,
        link: None,
        buttons: steps(view),
        busy: view.busy,
        picture,
    };
    if let Some(new) = about.whats_new {
        let had = new
            .from
            .map(|from| match new.today {
                true => t!("updater-card-installed-today", from = from),
                false => t!("updater-card-had", from = from),
            })
            .unwrap_or_default();
        return Card {
            buttons: vec![close(Look::Outline)],
            busy: false,
            ..plain(t!("updater-whats-new"), had, Picture::Whole)
        };
    }
    // Where Trek is, it can't replace itself: why, and the way out if there's one.
    if about.blocker.is_some_and(|b| !b.notify_only()) {
        return plain(t!("updater-card-blocked"), view.line.clone(), Picture::Dim);
    }
    let found = |version: &str, line: String, buttons: Vec<Button>| Card {
        version: version.to_string(),
        head: t!("updater-card-found"),
        line,
        link: None,
        buttons,
        busy: view.busy,
        picture: Picture::Dim,
    };
    match status {
        UpdateStatus::Available { version } => {
            // Linux's .deb and tarball: the release's page is where the next step is.
            if view.action == Some(UpdateAction::OpenDownloadPage) {
                let buttons = vec![
                    act(UpdateAction::OpenDownloadPage, Look::Outline),
                    button(UpdateAction::Later.label(), Press::Close, Look::Plain),
                ];
                return found(version, view.line.clone(), buttons);
            }
            let line = crate::with(
                t!("updater-card-have", version = about.running),
                crate::from_steadier_channel(version, about.channel),
            );
            let mut buttons = vec![
                act(UpdateAction::Download, Look::Main),
                button(UpdateAction::Later.label(), Press::Close, Look::Plain),
            ];
            if !about.auto_download {
                buttons.push(button(t!("updater-card-skip"), Press::Skip, Look::Quiet));
            }
            found(version, line, buttons)
        }
        UpdateStatus::Coming { version } => found(version, view.line.clone(), steps(view)),
        // All of it is here, and Trek is checking it and unpacking it: that has no number.
        UpdateStatus::Downloading { version, progress } if *progress >= 1. => Card {
            version: version.clone(),
            busy: false,
            ..plain(
                t!("updater-card-checking"),
                t!("updater-card-checking-note"),
                Picture::Whole,
            )
        },
        UpdateStatus::Downloading { version, progress } => Card {
            version: version.clone(),
            busy: false,
            ..plain(
                // Down, not to the nearest: "100%" is said once all of it is here.
                t!(
                    "updater-card-downloading",
                    percent = format!("{:.0}", (progress * 100.).floor())
                ),
                t!("updater-card-downloading-note"),
                Picture::To(*progress),
            )
        },
        UpdateStatus::Ready { version, .. } => {
            let put_off = about.later == Some(version.as_str());
            let mut card = ready(view, moment, put_off);
            card.version = version.clone();
            card
        }
        UpdateStatus::RestartPending { version, .. } => {
            let mut card = waiting(view, moment);
            card.version = version.clone();
            card
        }
        UpdateStatus::Failed(_) => {
            let (head, picture) = match about.failure {
                Failure::Check => (t!("updater-card-check-failed"), Picture::Dim),
                Failure::Download(reached) => {
                    (t!("updater-card-download-failed"), Picture::To(reached))
                }
                Failure::Install => (t!("updater-card-install-failed"), Picture::Whole),
                Failure::Restart => (t!("updater-card-restart-failed"), Picture::Whole),
            };
            Card {
                version: about.offer.unwrap_or(about.running).to_string(),
                ..plain(head, view.line.clone(), picture)
            }
        }
        // Nothing on offer: what Settings › Updates says.
        UpdateStatus::Checking => plain(t!("updater-checking"), String::new(), Picture::Dim),
        UpdateStatus::UpToDate => plain(
            t!("updater-card-up-to-date"),
            view.line.clone(),
            Picture::Dim,
        ),
        UpdateStatus::Idle => plain(t!("updater-card-idle"), view.line.clone(), Picture::Dim),
    }
}

/// What going ahead now costs, as the link that does it.
fn now(moment: Moment) -> (String, UpdateAction) {
    let label = if moment.running.any() {
        t!("updater-card-stop", work = moment.running.named())
    } else if moment.unsaved > 0 {
        t!("updater-card-lose", files = moment.unsaved)
    } else {
        UpdateAction::InstallNow.label()
    };
    (label, UpdateAction::InstallNow)
}

/// Stopping what runs would lose edits too: said where the link that does both is.
fn edits_too(moment: Moment) -> Option<String> {
    (moment.running.any() && moment.unsaved > 0)
        .then(|| t!("updater-card-edits-too", files = moment.unsaved))
}

fn ready(view: &UpdateView, moment: Moment, put_off: bool) -> Card {
    let later = match put_off {
        false => act(UpdateAction::Later, Look::Plain),
        true => close(Look::Plain),
    };
    let card = |line: String, link, first: Button| Card {
        version: String::new(),
        head: t!("updater-card-ready"),
        line,
        link,
        buttons: vec![first, later.clone()],
        busy: false,
        picture: Picture::Whole,
    };
    if view.choices.is_none() {
        let line = match put_off {
            false => t!("updater-card-ready-note"),
            true => t!("updater-card-on-quit-whenever"),
        };
        return card(line, None, act(UpdateAction::Restart, Look::Main));
    }
    let running = moment.running;
    let (why, wait) = if running.any() {
        let waits = match running.chats {
            0 => t!("updater-card-waits"),
            _ => t!("updater-card-never-mid-turn"),
        };
        (
            format!("{} {waits}", running.runs()),
            t!(
                "updater-card-install-when",
                work = running.named(),
                many = running.many()
            ),
        )
    } else {
        (
            format!(
                "{} {}",
                t!("updater-card-unsaved", files = moment.unsaved),
                t!("updater-card-can-wait", files = moment.unsaved)
            ),
            t!("updater-card-install-saved", files = moment.unsaved),
        )
    };
    let line = match put_off {
        true => format!("{} {why}", t!("updater-card-on-quit")),
        false => why,
    };
    card(
        crate::with(line, edits_too(moment)),
        Some(now(moment)),
        button(wait, Press::Do(UpdateAction::Restart), Look::Main),
    )
}

fn waiting(view: &UpdateView, moment: Moment) -> Card {
    let carry_on = t!("updater-card-carry-on");
    let line = match moment.hold() {
        Some(Hold::Unsaved) => {
            format!(
                "{} {carry_on}",
                t!("updater-card-unsaved", files = moment.unsaved)
            )
        }
        _ => carry_on,
    };
    Card {
        version: String::new(),
        head: view
            .choices
            .as_ref()
            .map_or_else(|| view.line.clone(), |c| c.wait.clone()),
        line: crate::with(line, edits_too(moment)),
        link: Some(now(moment)),
        buttons: vec![
            close(Look::Outline),
            button(
                t!("updater-card-not-yet"),
                Press::Do(UpdateAction::Later),
                Look::Plain,
            ),
        ],
        busy: false,
        picture: Picture::Whole,
    }
}

/// The short lines that say what a version brings: the ones written with it ("In short"), else the
/// first of its notes' own. Five at most.
pub fn short_lines(notes: &str) -> Vec<String> {
    const LINES: usize = 5;
    let written = trek_core::changelog::in_short(notes);
    if !written.is_empty() {
        return written.into_iter().take(LINES).map(unmarked).collect();
    }
    let (mut fenced, mut in_item) = (false, false);
    let mut items: Vec<String> = vec![];
    for l in notes.lines() {
        if l.trim_start().starts_with("```") {
            fenced = !fenced;
            in_item = false;
        } else if fenced {
        } else if let Some(item) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            items.push(item.to_string());
            in_item = true;
        } else if let Some(last) = items.last_mut().filter(|_| in_item)
            && l.starts_with(' ')
            && !l.trim().is_empty()
            && !["- ", "* "].iter().any(|b| l.trim_start().starts_with(b))
        {
            // The item goes on: a long line wrapped in the file.
            last.push(' ');
            last.push_str(l.trim());
        } else {
            in_item = false;
        }
    }
    items
        .iter()
        .map(|l| first_sentence(&unmarked(l)))
        .filter(|l| !l.is_empty())
        .take(LINES)
        .collect()
}

/// A line of markdown as plain words: emphasis, code marks and links' addresses taken away.
fn unmarked(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('[') {
        let (before, link) = rest.split_at(at);
        out.push_str(before);
        match link.split_once("](").and_then(|(label, after)| {
            let (_, after) = after.split_once(')')?;
            Some((label.strip_prefix('[')?, after))
        }) {
            Some((label, after)) => {
                out.push_str(label);
                rest = after;
            }
            None => {
                out.push('[');
                rest = &link[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// Up to the first full stop that ends a sentence, without it. A note's own title ("**Boards.**
/// Draw…") is a sentence of its own, and the best short line there is.
fn first_sentence(line: &str) -> String {
    let line = line.trim();
    let end = line
        .match_indices(['.', ':'])
        .find(|(at, _)| line[at + 1..].starts_with(' '))
        .map_or(line.len(), |(at, _)| at);
    line[..end].trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::describe_update;
    use crate::wait::{Running, with_running};
    use std::path::PathBuf;

    const NEW: &str = "0.5.0";

    fn at(running: usize, unsaved: usize) -> Moment {
        Moment {
            running: Running {
                chats: running,
                ..Default::default()
            },
            unsaved,
            ..Default::default()
        }
    }

    fn about() -> About<'static> {
        About {
            running: "0.4.84",
            channel: Channel::Stable,
            auto_download: true,
            blocker: None,
            failure: Failure::default(),
            offer: None,
            later: None,
            whats_new: None,
        }
    }

    fn of(status: UpdateStatus, moment: Moment, about: About) -> Card {
        let view = with_running(
            describe_update(&status, true, about.blocker, about.channel),
            &status,
            moment,
            about.later,
        );
        card(&status, &view, moment, about)
    }

    fn ready() -> UpdateStatus {
        UpdateStatus::Ready {
            version: NEW.into(),
            staged: PathBuf::from("/tmp/Trek.app"),
        }
    }

    fn pending() -> UpdateStatus {
        UpdateStatus::RestartPending {
            version: NEW.into(),
            staged: PathBuf::from("/tmp/Trek.app"),
        }
    }

    fn available() -> UpdateStatus {
        UpdateStatus::Available {
            version: NEW.into(),
        }
    }

    fn downloading(progress: f32) -> UpdateStatus {
        UpdateStatus::Downloading {
            version: NEW.into(),
            progress,
        }
    }

    fn labels(card: &Card) -> Vec<&str> {
        card.buttons.iter().map(|b| b.label.as_str()).collect()
    }

    fn presses(card: &Card) -> Vec<Press> {
        card.buttons.iter().map(|b| b.press).collect()
    }

    #[test]
    fn a_version_found_can_be_skipped_only_with_automatic_download_off() {
        let c = of(available(), at(0, 0), about());
        assert_eq!(
            (c.version.as_str(), c.line.as_str()),
            (NEW, "You have 0.4.84.")
        );
        assert_eq!(c.head, "A new version of Trek");
        assert_eq!(labels(&c), ["Download", "Later"]);
        assert_eq!(c.picture, Picture::Dim);
        let by_hand = About {
            auto_download: false,
            ..about()
        };
        let c = of(available(), at(0, 0), by_hand);
        assert_eq!(labels(&c), ["Download", "Later", "Skip this version"]);
        assert_eq!(c.buttons[2].press, Press::Skip);
        // Linux's packages never download by themselves, and have nothing to skip.
        let deb = About {
            blocker: Some(Blocker::Packaged),
            ..by_hand
        };
        let c = of(available(), at(0, 0), deb);
        assert_eq!(labels(&c), ["Open the download page", "Later"]);
        assert!(c.line.contains("This copy came from a .deb"), "{}", c.line);
    }

    #[test]
    fn a_stable_release_on_beta_says_what_it_is() {
        let c = of(
            available(),
            at(0, 0),
            About {
                channel: Channel::Beta,
                ..about()
            },
        );
        assert!(
            c.line.starts_with("You have 0.4.84. It's a stable release"),
            "{}",
            c.line
        );
    }

    #[test]
    fn the_picture_is_the_download_and_nothing_else() {
        let c = of(downloading(0.586), at(0, 0), about());
        assert_eq!(c.head, "Downloading · 58%");
        assert_eq!(c.picture, Picture::To(0.586));
        assert_eq!(presses(&c), [Press::Close]);
        // Never 100% while some is missing.
        assert_eq!(
            of(downloading(0.999), at(0, 0), about()).head,
            "Downloading · 99%"
        );
        // All here: checked and unpacked, which has no number.
        let c = of(downloading(1.), at(0, 0), about());
        assert_eq!(c.head, "Checking the download");
        assert!(!c.line.contains('%'));
        assert_eq!(c.picture, Picture::Whole);
    }

    #[test]
    fn ready_restarts_or_waits_for_the_quit() {
        let c = of(ready(), at(0, 0), about());
        assert_eq!(labels(&c), ["Restart to update", "Later"]);
        assert_eq!(
            presses(&c),
            [
                Press::Do(UpdateAction::Restart),
                Press::Do(UpdateAction::Later)
            ]
        );
        assert_eq!(c.link, None);
        // Later chosen: it says what happens now, and there's nothing left to put off.
        let put_off = About {
            later: Some(NEW),
            ..about()
        };
        let c = of(ready(), at(0, 0), put_off);
        assert_eq!(labels(&c), ["Restart to update", "Close"]);
        assert!(
            c.line.starts_with("It installs when you quit."),
            "{}",
            c.line
        );
        let c = of(ready(), at(1, 0), put_off);
        assert!(
            c.line
                .starts_with("It installs when you quit. 1 thread is running."),
            "{}",
            c.line
        );
    }

    #[test]
    fn with_threads_running_waiting_is_the_button_and_stopping_them_a_link_that_says_so() {
        let c = of(ready(), at(2, 0), about());
        assert_eq!(labels(&c), ["Install when 2 threads finish", "Later"]);
        assert_eq!(c.buttons[0].press, Press::Do(UpdateAction::Restart));
        assert_eq!(
            c.link,
            Some((
                "Stop 2 threads and install".into(),
                UpdateAction::InstallNow
            ))
        );
        assert_eq!(
            labels(&of(ready(), at(1, 0), about()))[0],
            "Install when 1 thread finishes"
        );
    }

    #[test]
    fn edits_not_saved_are_named_wherever_going_ahead_would_lose_them() {
        let c = of(ready(), at(0, 2), about());
        assert!(
            c.line.starts_with("2 files have edits you haven't saved."),
            "{}",
            c.line
        );
        assert_eq!(labels(&c)[0], "Install once they're saved");
        assert_eq!(c.link.unwrap().0, "Install now and lose them");
        let one = of(ready(), at(0, 1), about());
        assert!(one.line.starts_with("1 file has edits"), "{}", one.line);
        assert_eq!(labels(&one)[0], "Install once it's saved");
        // Threads and edits both: the link stops the threads, so the line has to say the rest.
        for status in [ready(), pending()] {
            let c = of(status, at(2, 1), about());
            assert_eq!(c.link.as_ref().unwrap().0, "Stop 2 threads and install");
            assert!(c.line.contains("1 file"), "{}", c.line);
        }
    }

    #[test]
    fn a_wait_chosen_can_be_called_off_or_cut_short_whatever_it_waits_for() {
        for (moment, head, link) in [
            (
                at(2, 0),
                "Installs when 2 threads finish",
                "Stop 2 threads and install",
            ),
            (
                at(0, 2),
                "Installs once your edits are saved",
                "Install now and lose them",
            ),
            (
                Moment {
                    typing: true,
                    ..Default::default()
                },
                "Installs once you've stopped typing",
                "Install now",
            ),
            (at(0, 0), "Installs in a moment", "Install now"),
        ] {
            let c = of(pending(), moment, about());
            assert_eq!(c.head, head);
            assert_eq!(c.link, Some((link.to_string(), UpdateAction::InstallNow)));
            assert_eq!(labels(&c), ["Close", "Don't install yet"]);
            assert_eq!(c.buttons[1].press, Press::Do(UpdateAction::Later));
        }
    }

    #[test]
    fn a_failure_says_which_step_and_leaves_the_picture_where_it_stopped() {
        let failed = || UpdateStatus::Failed("Couldn't update to Trek 0.5.0: offline".into());
        let with = |failure| About {
            failure,
            offer: Some(NEW),
            ..about()
        };
        let c = of(failed(), at(0, 0), with(Failure::Download(0.31)));
        assert_eq!(c.head, "The update didn't download");
        assert_eq!(c.line, "Couldn't update to Trek 0.5.0: offline");
        assert_eq!((c.version.as_str(), c.picture), (NEW, Picture::To(0.31)));
        assert_eq!(labels(&c), ["Check now", "Close"]);
        for (failure, head) in [
            (Failure::Check, "Couldn't check for updates"),
            (Failure::Install, "The update didn't install"),
            (Failure::Restart, "Trek didn't restart"),
        ] {
            assert_eq!(of(failed(), at(0, 0), with(failure)).head, head);
        }
    }

    #[test]
    fn a_place_it_cant_update_from_gives_the_reason_and_the_way_out() {
        for blocker in [
            Blocker::DevBuild,
            Blocker::Translocated,
            Blocker::ReadOnlyLocation,
            Blocker::ProtectedFolder,
            Blocker::SharedFolder,
            Blocker::LinkedFolder,
        ] {
            let about = About {
                blocker: Some(blocker),
                ..about()
            };
            let status = UpdateStatus::Idle;
            let view = describe_update(&status, true, Some(blocker), Channel::Stable);
            let c = card(&status, &view, at(0, 0), about);
            assert_eq!(c.head, "Trek can't update from here");
            assert_eq!(c.line, view.line, "{blocker:?}: the reason Settings gives");
            assert_eq!(c.version, "0.4.84");
            // Every step Settings has, and a way to close it.
            let steps: Vec<Press> = view
                .action
                .into_iter()
                .chain(view.secondary)
                .map(Press::Do)
                .chain([Press::Close])
                .collect();
            assert_eq!(presses(&c), steps, "{blocker:?}");
        }
    }

    #[test]
    fn the_states_with_nothing_on_offer_say_what_settings_says() {
        for status in [
            UpdateStatus::Idle,
            UpdateStatus::UpToDate,
            UpdateStatus::Coming {
                version: NEW.into(),
            },
        ] {
            let view = describe_update(&status, true, None, Channel::Stable);
            let c = card(&status, &view, at(0, 0), about());
            assert_eq!(c.line, view.line);
            assert_eq!(labels(&c), ["Check now", "Close"], "nothing to download");
        }
        let c = of(UpdateStatus::Checking, at(0, 0), about());
        assert!(c.busy);
    }

    #[test]
    fn after_an_update_it_says_which_version_was_here_before() {
        let after = |from, today| About {
            whats_new: Some(WhatsNew { from, today }),
            ..about()
        };
        let c = of(
            UpdateStatus::UpToDate,
            at(0, 0),
            after(Some("0.4.82"), true),
        );
        assert_eq!(c.head, "What's new");
        assert_eq!(c.line, "Installed today. You had 0.4.82.");
        assert_eq!(c.version, "0.4.84");
        assert_eq!(labels(&c), ["Close"]);
        let c = of(
            UpdateStatus::UpToDate,
            at(0, 0),
            after(Some("0.4.82"), false),
        );
        assert_eq!(c.line, "You had 0.4.82.");
        assert_eq!(
            of(UpdateStatus::UpToDate, at(0, 0), after(None, true)).line,
            ""
        );
    }

    #[test]
    fn the_short_lines_are_the_written_ones_else_the_notes_first() {
        let wrapped = "## New\n- A long line that\n  goes on. And more.\n  - under it\n\n  apart";
        assert_eq!(short_lines(wrapped), ["A long line that goes on"]);
        let written = "## In short\n- One\n- Two\n\n## New\n- Three";
        assert_eq!(short_lines(written), ["One", "Two"]);
        let many = format!("## In short\n{}", "- x\n".repeat(9));
        assert_eq!(short_lines(&many).len(), 5);
        let notes = "## New\n\n\
            - **Boards.** Draw on one.\n  - how: press B\n\
            - Continue a thread on [another computer](https://example.com/a). It asks first.\n\
            ```\n- not a line\n```\n\
            ## Fixed\n* `esc` closes version 0.4.84 of the card\n";
        assert_eq!(
            short_lines(notes),
            [
                "Boards",
                "Continue a thread on another computer",
                "esc closes version 0.4.84 of the card"
            ]
        );
        assert!(short_lines("Just a paragraph.").is_empty());
    }
}
