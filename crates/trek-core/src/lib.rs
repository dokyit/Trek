//! Trek's engine: domain types, persistence, agent discovery, thread import and updates.
//! Nothing in this crate depends on the UI toolkit.

pub mod accounts;
pub mod agent_update;
pub mod android;
pub mod app_store_connect;
pub mod approval_text;
pub mod artifact;
pub mod basecamp;
pub mod bots;
pub mod browser_tabs;
pub mod carry;
pub mod catalog;
pub mod changelog;
pub mod changes;
pub mod checkpoint;
pub mod claude_updates;
pub mod custom_endpoint;
pub mod designs;
pub mod desk;
pub mod detect;
mod durable;
pub mod elevated;
pub mod feeds;
pub mod file_kind;
pub mod git;
pub mod google;
pub mod grok_build;
pub mod ground;
pub mod handover;
pub mod hunks;
pub mod import;
pub mod inline_edit;
pub mod interrupted;
pub mod keychain;
pub mod limit;
pub mod lineage;
pub mod mcp;
pub mod mcp_accounts;
pub mod mcp_catalog;
pub mod media;
pub mod media_tools;
pub mod node;
pub mod notes;
pub mod open_files;
pub mod open_in;
pub mod orchestrate;
pub mod paper;
pub mod paths;
pub mod payments;
pub mod permission_rules;
pub mod plugins;
pub mod pricing;
pub mod procs;
pub mod project_config;
pub mod queue;
pub mod quotes;
pub mod recover;
pub mod registry;
pub mod repo_facts;
pub mod restate;
pub mod rewind;
pub mod scrub;
pub mod seal;
pub mod secrets;
pub mod sent_drafts;
pub mod server_form;
pub mod session_log;
pub mod session_secrets;
pub mod settings;
pub mod skills;
pub mod speech;
pub mod staff;
pub mod steps;
pub mod store;
pub mod study;
pub mod team;
pub mod themes;
pub mod transcript;
pub mod types;
pub mod unread_file;
pub mod update;
pub mod verification;
pub mod visualization;
pub mod winget;
pub mod wipe;
pub mod worktree;

pub use types::*;

/// Title for a new thread from its first prompt.
pub fn import_title(text: &str) -> String {
    import::title_from(text)
}

use std::sync::LazyLock;

/// Shared tokio runtime for all I/O (subprocesses, HTTP, file scanning).
/// GPUI's executors are not tokio; UI code hands work to this runtime and
/// receives results over channels.
pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("trek-io")
            .enable_all()
            .build()
            .expect("tokio runtime")
    });
    &RT
}

pub const APP_NAME: &str = "Trek";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
