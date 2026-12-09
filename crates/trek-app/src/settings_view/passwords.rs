//! Settings › Passwords & Passkeys (macOS): what Trek's Browser keeps, and getting the user's
//! own in from another manager.
//!
//! - **Import**: another manager's export file (`trek_passkeys::import`): passwords from Apple
//!   Passwords, 1Password, Bitwarden, Chrome, Edge (Microsoft Authenticator's went there) and
//!   Firefox; passkeys from Bitwarden's JSON, the one export that carries them. Touch ID or the
//!   password confirms it before anything is kept, and the user is reminded the file is plain
//!   text, with a button that moves it to the Trash.
//! - **Saved passwords**: search, and for each Show, Copy, Edit and Delete. Show, Copy and Edit
//!   (which shows the password in its field) ask for Touch ID or the password first; a shown
//!   password hides itself again after [`SHOWN_FOR`], and a copied one is marked concealed (so
//!   clipboard managers leave it) and cleared from the clipboard after [`COPIED_FOR`] if it's
//!   still there.
//! - **Export**: every saved password as CSV, after Touch ID, to a file only the user can read.
//! - **Passkeys**: the list, with where each key is kept, and Delete.
//!
//! Nothing here reaches an agent: the page is Trek's own, and no tool or transcript reads it.

use super::{SettingsView, relative_ago};
use crate::scale::text;
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::*;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use trek_core::settings::Settings;
use trek_passkeys::import::{self, ImportError, Source};
use trek_passkeys::vault::{Entry, Merged, Vault};
use zeroize::Zeroizing;

/// How long a password shown in the list stays shown.
const SHOWN_FOR: Duration = Duration::from_secs(30);
/// How long a copied password stays on the clipboard.
const COPIED_FOR: Duration = Duration::from_secs(60);
/// The most rows the list draws; a search narrows the rest.
const ROWS: usize = 200;

/// Where an import stands. One at a time, for the whole app: the capture harness's
/// `browser passwords-import` and the page's button share it.
#[derive(Clone)]
pub enum Stage {
    Idle,
    Working(String),
    /// Bitwarden's password-protected export: its password is asked for (`wrong`: the last one
    /// wasn't it).
    NeedsPassword {
        file: PathBuf,
        wrong: bool,
    },
    Done(Report),
    Failed(String),
}

/// What an import did.
#[derive(Clone, Debug)]
pub struct Report {
    pub source: &'static str,
    pub passwords: Merged,
    pub passkeys: trek_passkeys::PasskeysMerged,
    pub skipped: Vec<String>,
    pub file: PathBuf,
    /// The file holds its passwords in plain text (every export but Bitwarden's
    /// password-protected one).
    pub plain: bool,
    pub trashed: bool,
}

impl Report {
    pub fn summary(&self) -> String {
        let p = self.passwords;
        let mut parts = vec![];
        let n =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        if p.added + p.updated + p.unchanged > 0 || self.passkeys.added + self.passkeys.already == 0
        {
            let mut s = format!("{} added", n(p.added, "password", "passwords"));
            if p.updated > 0 {
                s.push_str(&format!(", {} updated", p.updated));
            }
            if p.unchanged > 0 {
                s.push_str(&format!(", {} already saved", p.unchanged));
            }
            parts.push(s);
        }
        if self.passkeys.added + self.passkeys.already + self.passkeys.failed > 0 {
            let mut s = format!("{} added", n(self.passkeys.added, "passkey", "passkeys"));
            if self.passkeys.already > 0 {
                s.push_str(&format!(", {} Trek had already", self.passkeys.already));
            }
            if self.passkeys.failed > 0 {
                // This page is the Mac's alone, and the keys go to its Keychain.
                let n = self.passkeys.failed;
                s.push_str(&format!(", {n} the Keychain didn't take")); // words: ok
            }
            parts.push(s);
        }
        let mut out = format!("From {}: {}.", self.source, parts.join("; "));
        if !self.skipped.is_empty() {
            out.push_str(&format!(" Left out: {}.", self.skipped.join(", ")));
        }
        out
    }
}

static IMPORT: Mutex<Stage> = Mutex::new(Stage::Idle);
/// Counts the imports that kept something, so an open page reads its list again.
static IMPORTED: AtomicU64 = AtomicU64::new(0);

pub fn stage() -> Stage {
    IMPORT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_stage(stage: Stage) {
    if matches!(stage, Stage::Done(_)) {
        IMPORTED.fetch_add(1, Ordering::Relaxed);
    }
    *IMPORT.lock().unwrap_or_else(|e| e.into_inner()) = stage;
}

/// Back to no import (the capture harness's clean start).
#[cfg(feature = "shots")]
pub fn reset_stage() {
    set_stage(Stage::Idle);
    IMPORTED.fetch_add(1, Ordering::Relaxed);
}

impl Stage {
    /// For the capture harness's `state`: where the import stands, in words (never a secret).
    #[cfg(feature = "shots")]
    pub fn describe(&self) -> serde_json::Value {
        match self {
            Stage::Idle => serde_json::json!({"stage": "idle"}),
            Stage::Working(w) => serde_json::json!({"stage": "working", "says": w}),
            Stage::NeedsPassword { wrong, .. } => {
                serde_json::json!({"stage": "needs-password", "wrong": wrong})
            }
            Stage::Done(r) => serde_json::json!({
                "stage": "done",
                "says": r.summary(),
                "plain": r.plain,
                "trashed": r.trashed,
                "file_exists": r.file.exists(),
            }),
            Stage::Failed(w) => serde_json::json!({"stage": "failed", "says": w}),
        }
    }
}

/// Import `file` (with `password` for a protected export): read, then Touch ID, then kept.
/// Blocks on the user and the disk: call it off the main thread. The stage it ends at.
pub fn import_blocking(file: PathBuf, password: Option<Zeroizing<String>>) -> Stage {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    set_stage(Stage::Working(format!("Reading {name}…")));
    let done = |s: Stage| {
        set_stage(s.clone());
        s
    };
    match std::fs::metadata(&file) {
        Ok(m) if m.len() > import::MAX_FILE => {
            return done(Stage::Failed(ImportError::TooLarge.to_string()));
        }
        Ok(m) if !m.is_file() => return done(Stage::Failed("That isn't a file.".into())),
        Ok(_) => {}
        Err(e) => return done(Stage::Failed(format!("{name} can't be read: {e}."))),
    }
    let bytes = match std::fs::read(&file) {
        Ok(b) => Zeroizing::new(b),
        Err(e) => return done(Stage::Failed(format!("{name} can't be read: {e}."))),
    };
    let read = import::read(&bytes, password.as_ref().map(|p| p.as_str()));
    drop(bytes);
    let read = match read {
        Ok(r) => r,
        Err(ImportError::NeedsPassword) => {
            return done(Stage::NeedsPassword { file, wrong: false });
        }
        Err(ImportError::WrongPassword) => {
            return done(Stage::NeedsPassword { file, wrong: true });
        }
        Err(e) => return done(Stage::Failed(e.to_string())),
    };
    let source = read.source.unwrap_or(Source::Csv).name();
    if read.passwords.is_empty() && read.passkeys.is_empty() {
        let mut why = format!("{name} has no passwords or passkeys Trek can use.");
        let skipped: Vec<String> = read.skipped.iter().map(|(k, n)| k.words(*n)).collect();
        if !skipped.is_empty() {
            why.push_str(&format!(" Of its entries, {}.", skipped.join(", ")));
        }
        return done(Stage::Failed(why));
    }
    let Some(auth) = trek_passkeys::platform() else {
        return done(Stage::Failed(
            "This computer can't confirm it's you.".into(),
        ));
    };
    let count =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let what = match (read.passwords.len(), read.passkeys.len()) {
        (p, 0) => count(p, "password", "passwords"),
        (0, k) => count(k, "passkey", "passkeys"),
        (p, k) => format!(
            "{} and {}",
            count(p, "password", "passwords"),
            count(k, "passkey", "passkeys")
        ),
    };
    set_stage(Stage::Working("Confirm it’s you to import them…".into()));
    if let Err(e) = auth.verify(&format!("import {what} from {source}")) {
        return done(Stage::Failed(match e {
            trek_passkeys::KeyError::Cancelled => "Nothing was imported: you cancelled.".into(),
            trek_passkeys::KeyError::Failed(why) => format!("Nothing was imported: {why}."),
        }));
    }
    let now = trek_passkeys::now();
    let passwords = if read.passwords.is_empty() {
        Merged::default()
    } else {
        match Vault::default().merge(&read.passwords, source, now) {
            Ok(m) => m,
            Err(e) => return done(Stage::Failed(e.to_string())),
        }
    };
    let passkeys = if read.passkeys.is_empty() {
        Default::default()
    } else {
        match trek_passkeys::import_passkeys(
            &read.passkeys,
            source,
            auth.as_ref(),
            &trek_passkeys::Store::default(),
            now,
        ) {
            Ok(m) => m,
            Err(e) => return done(Stage::Failed(e)),
        }
    };
    tracing::info!(
        "passwords: imported from {source}: {} passwords added, {} updated; {} passkeys added",
        passwords.added,
        passwords.updated,
        passkeys.added
    );
    done(Stage::Done(Report {
        source,
        passwords,
        passkeys,
        skipped: read.skipped.iter().map(|(k, n)| k.words(*n)).collect(),
        file,
        plain: password.is_none(),
        trashed: false,
    }))
}

/// The page's own state.
pub(super) struct Page {
    search: Entity<InputState>,
    /// A protected export's password.
    file_password: Entity<InputState>,
    /// The list as last read (off the main thread); `None` before the first read.
    list: Option<Result<Vec<Entry>, String>>,
    reading: Option<Task<()>>,
    /// A password on show: its entry, the password, and since when.
    shown: Option<(String, Zeroizing<String>, Instant)>,
    editing: Option<Editing>,
    /// An entry Touch ID is up for, and for what.
    verifying: Option<String>,
    /// What the last action said (an export's file, an error).
    said: Option<(String, bool)>,
    /// `IMPORTED` when the list was read.
    read_after: u64,
}

struct Editing {
    id: String,
    origin: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
    note: Entity<InputState>,
}

impl Page {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsView>) -> Page {
        Page {
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Search passwords")),
            file_password: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder("The export's password")
            }),
            list: None,
            reading: None,
            shown: None,
            editing: None,
            verifying: None,
            said: None,
            read_after: 0,
        }
    }

    pub(super) fn search(&self) -> &Entity<InputState> {
        &self.search
    }

    /// The user left the page: nothing stays shown, and the list is read again on return.
    pub(super) fn leave(&mut self) {
        self.shown = None;
        self.editing = None;
        self.list = None;
        self.reading = None;
        self.said = None;
    }
}

/// Mark `text` concealed on the clipboard (clipboard managers and Universal Clipboard leave it
/// alone), and clear it after `COPIED_FOR` if it's still the one there.
fn copy_concealed(text: &str) {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;
    // AppKit's general pasteboard, from the main thread. This Mac only (never Universal
    // Clipboard), and marked concealed and transient so clipboard managers and history keep
    // nothing of it.
    let count = {
        let board = NSPasteboard::generalPasteboard();
        board.prepareForNewContentsWithOptions(
            objc2_app_kit::NSPasteboardContentsOptions::CurrentHostOnly,
        );
        board.setString_forType(
            &NSString::from_str(text),
            &NSString::from_str("public.utf8-plain-text"),
        );
        board.setString_forType(
            &NSString::from_str(""),
            &NSString::from_str("org.nspasteboard.ConcealedType"),
        );
        board.setString_forType(
            &NSString::from_str(""),
            &NSString::from_str("org.nspasteboard.TransientType"),
        );
        board.changeCount()
    };
    std::thread::spawn(move || {
        std::thread::sleep(COPIED_FOR);
        // NSPasteboard is thread safe for these calls.
        {
            let board = NSPasteboard::generalPasteboard();
            if board.changeCount() == count {
                board.clearContents();
            }
        }
    });
}

impl SettingsView {
    /// Tools › Browser: where the passwords and passkeys went.
    pub(super) fn passwords_link_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.workspace.downgrade();
        Self::row(
            "Passwords & Passkeys",
            "What Trek's Browser signs in with, and importing yours from another password manager.",
            Button::new("tools-passwords")
                .small()
                .outline()
                .label("Open")
                .on_click(move |_, _, cx| {
                    let _ = ws.update(cx, |ws, cx| {
                        ws.navigate(
                            crate::workspace::Route::Settings(
                                crate::workspace::SettingsPage::Passwords,
                            ),
                            cx,
                        )
                    });
                }),
            cx,
        )
    }

    /// Read the list again, off the main thread.
    pub(super) fn passwords_refresh(&mut self, cx: &mut Context<Self>) {
        self.passwords.read_after = IMPORTED.load(Ordering::Relaxed);
        let task = cx.spawn(async move |this, cx| {
            let list = cx
                .background_spawn(async move { Vault::default().list().map_err(|e| e.to_string()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.passwords.list = Some(list);
                this.passwords.reading = None;
                cx.notify();
            });
        });
        self.passwords.reading = Some(task);
    }

    /// Ask for Touch ID or the password (`reason`), then run `then` on the main thread.
    fn passwords_verified(
        &mut self,
        id: &str,
        reason: String,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let Some(auth) = trek_passkeys::platform() else {
            return;
        };
        if self.passwords.verifying.is_some() {
            return;
        }
        self.passwords.verifying = Some(id.to_string());
        cx.notify();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(auth.verify(&reason));
        });
        cx.spawn(async move |this, cx| {
            let ok = matches!(rx.recv().await, Ok(Ok(())));
            let _ = this.update(cx, |this, cx| {
                this.passwords.verifying = None;
                if ok {
                    then(this, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn passwords_show(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let id = entry.id.clone();
        let reason = format!(
            "show your password for {} on {}",
            entry.username,
            entry.site()
        );
        self.passwords_verified(&entry.id.clone(), reason, cx, move |this, cx| {
            if let Ok(Some(pw)) = Vault::default().password(&id) {
                this.passwords.shown = Some((id, pw, Instant::now()));
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SHOWN_FOR).await;
                    let _ = this.update(cx, |this, cx| {
                        if this
                            .passwords
                            .shown
                            .as_ref()
                            .is_some_and(|(_, _, at)| at.elapsed() >= SHOWN_FOR)
                        {
                            this.passwords.shown = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        });
    }

    fn passwords_copy(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let id = entry.id.clone();
        let reason = format!(
            "copy your password for {} on {}",
            entry.username,
            entry.site()
        );
        self.passwords_verified(&entry.id.clone(), reason, cx, move |this, _| {
            if let Ok(Some(pw)) = Vault::default().password(&id) {
                copy_concealed(&pw);
                this.passwords.said = Some((
                    "Password copied. It leaves the clipboard in a minute.".into(),
                    false,
                ));
            }
        });
    }

    fn passwords_edit(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        let entry = entry.clone();
        let reason = format!(
            "edit your password for {} on {}",
            entry.username,
            entry.site()
        );
        let handle = window.window_handle();
        self.passwords_verified(&entry.id.clone(), reason, cx, move |this, cx| {
            let vault = Vault::default();
            let (Ok(Some(pw)), Ok(note)) = (vault.password(&entry.id), vault.note(&entry.id))
            else {
                return;
            };
            let note = note.unwrap_or_default();
            let _ = handle.update(cx, |_, window, cx| {
                let mut field = |value: &str, masked: bool, cx: &mut App| {
                    let value = value.to_string();
                    cx.new(|cx| {
                        let mut s = InputState::new(window, cx).masked(masked);
                        s.set_value(value, window, cx);
                        s
                    })
                };
                let editing = Editing {
                    id: entry.id.clone(),
                    origin: field(&entry.origin, false, cx),
                    username: field(&entry.username, false, cx),
                    password: field(&pw, true, cx),
                    note: field(&note, false, cx),
                };
                this.passwords.editing = Some(editing);
            });
        });
    }

    fn passwords_save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.passwords.editing.as_ref() else {
            return;
        };
        let read = |s: &Entity<InputState>, cx: &App| s.read(cx).value().to_string();
        let (id, origin, username) = (e.id.clone(), read(&e.origin, cx), read(&e.username, cx));
        let password = Zeroizing::new(read(&e.password, cx));
        let note = Zeroizing::new(read(&e.note, cx));
        if password.is_empty() {
            self.passwords.said = Some(("A saved password can't be empty.".into(), true));
            return cx.notify();
        }
        match Vault::default().edit(
            &id,
            &origin,
            &username,
            &password,
            &note,
            trek_passkeys::now(),
        ) {
            Ok(_) => {
                self.passwords.editing = None;
                self.passwords.said = None;
                self.passwords_refresh(cx);
            }
            Err(e) => self.passwords.said = Some((e.to_string(), true)),
        }
        cx.notify();
    }

    fn passwords_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self
            .passwords
            .list
            .as_ref()
            .and_then(|l| l.as_ref().ok())
            .map_or(0, Vec::len);
        let reason = format!("export {count} saved passwords as plain text");
        let handle = window.window_handle();
        self.passwords_verified("export", reason, cx, move |_, cx| {
            let dir = std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join("Downloads"))
                .filter(|d| d.is_dir())
                .unwrap_or_else(std::env::temp_dir);
            let asked = cx.prompt_for_new_path(&dir, Some("Trek Passwords.csv"));
            let _ = handle;
            cx.spawn(async move |this, cx| {
                let Ok(Ok(Some(path))) = asked.await else {
                    return;
                };
                let written = cx
                    .background_spawn({
                        let path = path.clone();
                        async move {
                            let csv = Vault::default().export_csv().map_err(|e| e.to_string())?;
                            write_private(&path, csv.as_bytes())
                        }
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.passwords.said = Some(match written {
                        Ok(()) => (
                            format!(
                                "Exported to {}. It is plain text: anyone who can open it can read every password in it. Import it where you need it, then delete it.",
                                path.display()
                            ),
                            false,
                        ),
                        Err(e) => (format!("The export failed: {e}"), true),
                    });
                    cx.notify();
                });
            })
            .detach();
        });
    }

    fn passwords_pick_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| this.passwords_import(path, None, cx));
        })
        .detach();
    }

    /// Import `file` on a thread of its own, the page following along.
    pub(super) fn passwords_import(
        &mut self,
        file: PathBuf,
        password: Option<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        if matches!(stage(), Stage::Working(_)) {
            return;
        }
        set_stage(Stage::Working("Reading the file…".into()));
        cx.notify();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(import_blocking(file, password));
        });
        cx.spawn(async move |this, cx| {
            let _ = rx.recv().await;
            let _ = this.update(cx, |this, cx| {
                this.passwords_refresh(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn passwords_import_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let now = stage();
        let working = matches!(now, Stage::Working(_));
        let pick = Button::new("passwords-import")
            .small()
            .outline()
            .label("Import…")
            .loading(working)
            .disabled(working)
            .on_click(cx.listener(|this, _, window, cx| this.passwords_pick_file(window, cx)));
        let mut rows = vec![Self::row(
            "Import from another password manager",
            "Its export file: Apple Passwords (File › Export All Passwords), Chrome or Edge (where Microsoft Authenticator's passwords went), Firefox, 1Password (.1pux or CSV) or Bitwarden (.json or .csv). Passkeys come with Bitwarden's .json export, the one that includes them: to bring passkeys from Apple Passwords or 1Password, move them to Bitwarden on your iPhone first (Export to App), then export from Bitwarden.",
            pick,
            cx,
        )];
        let line = |id: &'static str, text: String, bad: bool| {
            div()
                .id(id)
                .py(px(10.))
                .max_w(px(560.))
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                .text_color(if bad { theme.red } else { theme.foreground })
                .child(text)
                .into_any_element()
        };
        match now {
            Stage::Idle => {}
            Stage::Working(what) => rows.push(line("passwords-import-status", what, false)),
            Stage::Failed(why) => rows.push(line("passwords-import-status", why, true)),
            Stage::NeedsPassword { file, wrong } => {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let unlock = Button::new("passwords-import-unlock")
                    .small()
                    .primary()
                    .label("Import")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let pw = Zeroizing::new(
                            this.passwords.file_password.read(cx).value().to_string(),
                        );
                        this.passwords
                            .file_password
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        this.passwords_import(file.clone(), Some(pw), cx);
                    }));
                rows.push(
                    v_flex()
                        .py(px(10.))
                        .gap(px(8.))
                        .child(line(
                            "passwords-import-status",
                            if wrong {
                                format!("That isn't {name}'s password. Try again.")
                            } else {
                                format!("{name} is protected by a password: the one you chose when you exported it from Bitwarden.")
                            },
                            wrong,
                        ))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .w(px(280.))
                                        .child(Input::new(&self.passwords.file_password).small()),
                                )
                                .child(unlock),
                        )
                        .into_any_element(),
                );
            }
            Stage::Done(report) => {
                let summary = report.summary();
                let mut col = v_flex().py(px(10.)).gap(px(8.)).child(line(
                    "passwords-import-status",
                    summary,
                    false,
                ));
                if report.plain && !report.trashed {
                    let file = report.file.clone();
                    col = col
                        .child(line(
                            "passwords-import-plain",
                            format!(
                                "{} holds your passwords in plain text: anyone who can open it can read them. Trek has them now, so the file can go.",
                                report.file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
                            ),
                            false,
                        ))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    Button::new("passwords-import-trash")
                                        .small()
                                        .primary()
                                        .label("Move It to the Trash")
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            let msg = match crate::system::trash(&file) {
                                                Ok(()) => {
                                                    if let Stage::Done(mut r) = stage() {
                                                        r.trashed = true;
                                                        set_stage(Stage::Done(r));
                                                    }
                                                    None
                                                }
                                                Err(e) => Some(format!("It couldn't be moved: {e:#}")),
                                            };
                                            if let Some(m) = msg {
                                                set_stage(Stage::Failed(m));
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("passwords-import-keep")
                                        .small()
                                        .outline()
                                        .label("Keep It")
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            set_stage(Stage::Idle);
                                            cx.notify();
                                        })),
                                ),
                        );
                } else if report.trashed {
                    col = col.child(line(
                        "passwords-import-plain",
                        "The export file is in the Trash. Empty the Trash to delete it for good."
                            .into(),
                        false,
                    ));
                }
                rows.push(col.into_any_element());
            }
        }
        vec![Self::heading("Import", cx), ui::group(rows, cx)]
    }

    fn passwords_list_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let q = self.passwords.search.read(cx).value().to_lowercase();
        let mut out = vec![];
        if self.passwords.list.is_some()
            && self.passwords.reading.is_none()
            && self.passwords.read_after != IMPORTED.load(Ordering::Relaxed)
        {
            self.passwords_refresh(cx);
        }
        let list = match &self.passwords.list {
            None => {
                if self.passwords.reading.is_none() {
                    self.passwords_refresh(cx);
                }
                out.push(Self::heading("Saved passwords", cx));
                out.push(Self::note("Reading…", cx));
                return out;
            }
            Some(Err(e)) => {
                out.push(Self::heading("Saved passwords", cx));
                out.push(
                    div()
                        .id("passwords-error")
                        .text_size(px(text::BODY))
                        .text_color(theme.red)
                        .child(e.clone())
                        .into_any_element(),
                );
                return out;
            }
            Some(Ok(list)) => list.clone(),
        };
        out.push(Self::heading(
            &format!("Saved passwords ({})", list.len()),
            cx,
        ));
        let export = Button::new("passwords-export")
            .small()
            .outline()
            .label("Export…")
            .disabled(list.is_empty())
            .on_click(cx.listener(|this, _, window, cx| this.passwords_export(window, cx)));
        out.push(
            h_flex()
                .pb(px(10.))
                .gap(px(8.))
                .child(
                    div().flex_1().max_w(px(360.)).child(
                        Input::new(&self.passwords.search).small().prefix(
                            Icon::new(IconName::Search)
                                .size(px(14.))
                                .text_color(theme.muted_foreground),
                        ),
                    ),
                )
                .child(export)
                .into_any_element(),
        );
        if let Some((said, bad)) = &self.passwords.said {
            out.push(
                div()
                    .id("passwords-said")
                    .pb(px(10.))
                    .max_w(px(560.))
                    .text_size(px(text::BODY))
                    .text_color(if *bad {
                        theme.red
                    } else {
                        theme.muted_foreground
                    })
                    .child(said.clone())
                    .into_any_element(),
            );
        }
        if list.is_empty() {
            out.push(Self::note(
                "None yet. Import them above, or sign in to a site in the Browser: Trek offers to save the password.",
                cx,
            ));
            return out;
        }
        let matching: Vec<&Entry> = list
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.origin.to_lowercase().contains(&q)
                    || e.username.to_lowercase().contains(&q)
                    || e.title.to_lowercase().contains(&q)
            })
            .collect();
        let mut rows = vec![];
        let shown = self.passwords.shown.clone();
        let verifying = self.passwords.verifying.clone();
        for (ix, entry) in matching.iter().take(ROWS).enumerate() {
            if let Some(ed) = self
                .passwords
                .editing
                .as_ref()
                .filter(|ed| ed.id == entry.id)
            {
                let field = |label: &'static str, input: &Entity<InputState>| {
                    h_flex()
                        .gap(px(10.))
                        .child(
                            div()
                                .w(px(90.))
                                .text_size(px(text::BODY))
                                .text_color(theme.muted_foreground)
                                .child(label),
                        )
                        .child(
                            div()
                                .flex_1()
                                .max_w(px(420.))
                                .child(Input::new(input).small()),
                        )
                };
                rows.push(
                    v_flex()
                        .id(("password-editing", ix))
                        .py(px(12.))
                        .gap(px(8.))
                        .child(field("Address", &ed.origin))
                        .child(field("User name", &ed.username))
                        .child(field("Password", &ed.password))
                        .child(field("Note", &ed.note))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .pl(px(100.))
                                .child(
                                    Button::new("password-edit-save")
                                        .small()
                                        .primary()
                                        .label("Save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.passwords_save_edit(cx)
                                        })),
                                )
                                .child(
                                    Button::new("password-edit-cancel")
                                        .small()
                                        .outline()
                                        .label("Cancel")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.passwords.editing = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .into_any_element(),
                );
                continue;
            }
            let mut about = vec![if entry.username.is_empty() {
                "no user name".to_string()
            } else {
                entry.username.clone()
            }];
            about.push(format!(
                "added {}",
                relative_ago(entry.created as i64 * 1000)
            ));
            if let Some(used) = entry.last_used {
                about.push(format!("last filled {}", relative_ago(used as i64 * 1000)));
            }
            if !entry.source.is_empty() {
                about.push(entry.source.clone());
            }
            let revealed = shown
                .as_ref()
                .filter(|(id, _, _)| *id == entry.id)
                .map(|(_, pw, _)| pw.to_string());
            let busy = verifying.as_deref() == Some(entry.id.as_str());
            let (e1, e2, e3, e4) = (
                (*entry).clone(),
                (*entry).clone(),
                (*entry).clone(),
                (*entry).clone(),
            );
            let controls = h_flex()
                .gap(px(6.))
                .child(
                    Button::new(("password-show", ix))
                        .small()
                        .outline()
                        .label(if revealed.is_some() { "Hide" } else { "Show" })
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this
                                .passwords
                                .shown
                                .as_ref()
                                .is_some_and(|(id, _, _)| *id == e1.id)
                            {
                                this.passwords.shown = None;
                                cx.notify();
                            } else {
                                this.passwords_show(&e1, cx)
                            }
                        })),
                )
                .child(
                    Button::new(("password-copy", ix))
                        .small()
                        .outline()
                        .label("Copy")
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| this.passwords_copy(&e2, cx))),
                )
                .child(
                    Button::new(("password-edit", ix))
                        .small()
                        .outline()
                        .label("Edit")
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.passwords_edit(&e3, window, cx)
                        })),
                )
                .child(
                    Button::new(("password-delete", ix))
                        .small()
                        .outline()
                        .label("Delete")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            confirm_delete(cx.entity().downgrade(), &e4, window, cx);
                            let _ = this;
                        })),
                );
            let extra = revealed.map(|pw| {
                div()
                    .id(("password-shown", ix))
                    .pt(px(4.))
                    .font_family("monospace")
                    .text_size(px(text::BODY))
                    .text_color(theme.foreground)
                    .child(pw)
                    .into_any_element()
            });
            rows.push(Self::row_with(
                entry.site().to_string(),
                about.join(" · "),
                extra,
                controls,
                cx,
            ));
        }
        if matching.len() > ROWS {
            rows.push(Self::note(
                &format!("{} more: search to find them.", matching.len() - ROWS),
                cx,
            ));
        } else if matching.is_empty() {
            rows.push(Self::note("No saved password matches.", cx));
        }
        out.push(ui::group(rows, cx));
        out
    }

    /// The page: the switches, Import, the saved passwords and Export, and the passkeys.
    pub(super) fn passwords_page(
        &mut self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = vec![ui::group(
            vec![Self::row(
                "Save and fill passwords",
                format!(
                    "Offer to save the passwords you sign in with in the Browser, and fill the ones kept here: only on the site each belongs to, never in a frame, and only after Touch ID or your password. They stay on {}, sealed under a key in your login keychain. Applies to new tabs.",
                    crate::words::words().this_computer
                ),
                self.switch("browser-passwords", !s.browser.passwords_off, |s, v| {
                    s.browser.passwords_off = !v;
                    crate::panels::browser::set_passwords(v);
                }),
                cx,
            )],
            cx,
        )];
        out.extend(self.passwords_import_section(cx));
        out.extend(self.passwords_list_section(cx));
        out.extend(self.passkeys_section(s, cx));
        out
    }
}

/// Write `bytes` to `path` for the user alone to read (mode 600 from the start).
fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| e.to_string())?;
    // A file that was there already keeps its own mode through `open`: make it the user's alone
    // before a byte goes in.
    f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))
        .map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())
}

fn confirm_delete(
    view: WeakEntity<SettingsView>,
    entry: &Entry,
    window: &mut Window,
    cx: &mut App,
) {
    let (id, site, account) = (
        entry.id.clone(),
        entry.site().to_string(),
        if entry.username.is_empty() {
            "no user name".to_string()
        } else {
            entry.username.clone()
        },
    );
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (view, id) = (view.clone(), id.clone());
        use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
        alert
            .title(format!("Delete the password for {account} on {site}?"))
            .description(
                "Trek won't offer it on that site again. The account itself is not changed.",
            )
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new().child(
                            Button::new("password-delete-cancel")
                                .outline()
                                .label("Cancel"),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("password-delete-ok")
                                .with_variant(gpui_kit::component::button::ButtonVariant::Danger)
                                .label("Delete")
                                .on_click(move |_, _, cx| {
                                    if let Err(e) = Vault::default().remove(&id) {
                                        tracing::warn!("passwords: couldn't delete: {e}");
                                    }
                                    let _ = view.update(cx, |this, cx| {
                                        this.passwords_refresh(cx);
                                        cx.notify()
                                    });
                                }),
                        ),
                    ),
            )
    });
}

#[cfg(test)]
mod tests {
    // Named one by one: the glob of GPUI brings its own `test` attribute with it.
    use super::{Merged, PathBuf, Report};

    #[test]
    fn a_report_says_what_was_added_and_left_out() {
        let r = Report {
            source: "Bitwarden",
            passwords: Merged {
                added: 12,
                updated: 1,
                unchanged: 2,
            },
            passkeys: trek_passkeys::PasskeysMerged {
                added: 1,
                already: 0,
                failed: 0,
            },
            skipped: vec!["2 had no website address".into()],
            file: PathBuf::from("/tmp/x.json"),
            plain: true,
            trashed: false,
        };
        assert_eq!(
            r.summary(),
            "From Bitwarden: 12 passwords added, 1 updated, 2 already saved; 1 passkey added. Left out: 2 had no website address."
        );
    }
}
