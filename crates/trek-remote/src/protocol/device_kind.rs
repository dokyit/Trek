//! Which requests a paired device may send, by what kind of device it is.
//!
//! A phone (Trek on iPhone or Android, or the web remote) follows and steers the threads here. A
//! paired computer also starts threads for its own agents here, copies a project's ignored files
//! over, and carries threads and schedules across. Those are [`COMPUTERS_ONLY`].
//!
//! **A request added later is refused for phones until it's in [`PHONES`]**: the server looks its
//! `type` up here before it reads the rest, and `every_request_says_who_may_send_it` fails while
//! one is in neither list. What kind a device is, is settled when it pairs
//! (`DeviceRegistry::register_as`).

use super::feature;

/// What a phone may send (a computer may send these as well).
pub const PHONES: &[&str] = &[
    "pair",
    "hello",
    "ping",
    // Waking a computer. A phone can't send the packet: it has one of its computers do it.
    // (`wake_card` comes in place of `hello`, from no paired device.)
    "wake_info",
    "wake_peers",
    "wake",
    "in_use",
    "wake_card",
    // Threads.
    "subscribe",
    "unsubscribe",
    "transcript_before",
    "turn_action",
    "turn_preview",
    "send",
    "new_thread",
    "answer",
    "interrupt",
    "mark_seen",
    "typing",
    "set_prefs",
    "switch_preview",
    "thread_action",
    "queue_action",
    "card_action",
    "commands",
    "context_card",
    "side_chat",
    "sub_agent",
    "sub_agent_action",
    "background_output",
    "stop_background",
    "tool_output",
    "attachment",
    "media",
    "upload_part",
    "search",
    // Git, as the thread's own buttons do it.
    "git_status",
    "git_diff",
    "turn_diff",
    "set_viewed",
    "git_commit",
    "git_push",
    "git_branches",
    "git_switch",
    "worktree_merge",
    "worktree_remove",
    // Notes.
    "notes",
    "note",
    "create_note",
    "save_note",
    "delete_note",
    "note_asset",
    "add_note_image",
    "note_file",
    // The computer: its figures, settings, bots and connections.
    "usage",
    "use_reset",
    "basecamp",
    "settings",
    "set_settings",
    "rules",
    "rule_action",
    "rule_test",
    "always_allow",
    "icon",
    "bots",
    "bot_action",
    "bot_check",
    "bot_add",
    "bot_hire",
    "bot_kinds",
    "bot_edit",
    "bot_chat",
    "bot_send",
    "bot_seen",
    "bot_page",
    "connections",
    "connection_catalog",
    "connection_action",
    "phone_sign_in",
    "agent_sign_in",
    "update_phone",
    "web_push",
    "designs",
    "design",
    "design_picture",
    "pull_requests",
    "pull_requests_close",
    // What the computer runs on, for its mark in the app. A phone isn't told the home folder
    // (`MachineInfo::for_a_phone`).
    "machine_info",
    // A repository cloned as a new project: only into a folder that's new or empty, and none of
    // those `clone_folder_ok` keeps out of.
    "clone_project",
];

/// What only a paired computer may send: files put into a project, threads its agents start and
/// message, and work moved between the two.
pub const COMPUTERS_ONLY: &[&str] = &[
    "put_files",
    "agent_thread",
    "agent_send",
    "carry_ask",
    "carry_take",
    "carry_state",
    "carry_back",
    "carry_piece",
    "carry_done",
    "carry_stay",
    "carry_apart",
    "schedule",
];

/// The features a phone isn't told of: all of their requests are [`COMPUTERS_ONLY`]. `machines`
/// isn't one: the apps ask for `machine_info` and `clone_project` by it.
const COMPUTER_FEATURES: &[&str] = &[feature::AGENT_THREADS, feature::CARRY, feature::SCHEDULES];

/// Whether what a device says it runs on (`platform`) makes it a phone: Trek on iPhone (`ios`), on
/// Android (`android`), the web remote (`web`), an app from before they said, or any other that
/// isn't a computer Trek runs on (`std::env::consts::OS` there).
pub fn is_phone_platform(platform: Option<&str>) -> bool {
    !matches!(platform, Some("macos" | "windows" | "linux"))
}

/// Why a phone's request of this `type` isn't read any further; none when a phone may send it.
pub(crate) fn refused_for_a_phone(kind: &str) -> Option<String> {
    if PHONES.contains(&kind) {
        None
    } else if COMPUTERS_ONLY.contains(&kind) {
        Some(
            "Only a computer can do this. If this is one, pair the two again: choose Show pairing \
             code in Settings › Phone & Machines on the other computer, then Add a machine… on \
             this one."
                .into(),
        )
    } else {
        Some(format!("Unknown message type \"{kind}\""))
    }
}

/// `features` as a phone is told them.
pub(crate) fn features_for_a_phone(features: &mut Vec<String>) {
    features.retain(|f| !COMPUTER_FEATURES.contains(&f.as_str()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ClientMessage;

    /// Every `type` the protocol reads, as serde lists them for one it doesn't know.
    fn every_type() -> Vec<String> {
        let unknown = serde_json::json!({"type": "no such request"});
        let said = serde_json::from_value::<ClientMessage>(unknown)
            .unwrap_err()
            .to_string();
        let (_, listed) = said.split_once("expected one of ").expect(&said);
        listed
            .split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn every_request_says_who_may_send_it() {
        let types = every_type();
        assert!(types.len() > 80, "{types:?}");
        for kind in &types {
            let lists = [PHONES, COMPUTERS_ONLY]
                .iter()
                .filter(|l| l.contains(&kind.as_str()))
                .count();
            assert_eq!(
                lists, 1,
                "\"{kind}\" goes in PHONES or COMPUTERS_ONLY (one of them): may a phone send it?"
            );
        }
        for kind in PHONES.iter().chain(COMPUTERS_ONLY) {
            assert!(types.iter().any(|t| t == kind), "no request is \"{kind}\"");
        }
    }

    #[test]
    fn a_request_nobody_decided_on_is_refused_for_phones() {
        assert_eq!(refused_for_a_phone("send"), None);
        assert!(refused_for_a_phone("put_files").is_some());
        assert!(refused_for_a_phone("added_tomorrow").is_some());
    }

    #[test]
    fn phones_are_told_of_no_feature_they_cant_use() {
        let mut features: Vec<String> = feature::ALL.iter().map(|f| f.to_string()).collect();
        features_for_a_phone(&mut features);
        assert_eq!(features.len(), feature::ALL.len() - COMPUTER_FEATURES.len());
        assert!(features.iter().any(|f| f == feature::MACHINES));
        assert!(!features.iter().any(|f| f == feature::CARRY));
    }
}
