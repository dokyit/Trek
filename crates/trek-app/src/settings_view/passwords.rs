//! Settings › Passwords & Keys › Website passwords (macOS and Linux) and Passkeys (macOS): what
//! Trek's Browser signs in with.
//!
//! - **Website passwords**: the switch, and once there are any: search, and for each Show, Copy, Edit and Delete. Show, Copy and Edit
//!   (which shows the password in its field) ask for Touch ID or the password first (Linux: the
//!   computer's password, each time); a shown
//!   password hides itself again after [`SHOWN_FOR`], and a copied one is marked concealed (so
//!   clipboard managers leave it) and cleared from the clipboard after [`COPIED_FOR`] if it's
//!   still there (Trek can't mark it on Linux, so the page says a clipboard manager may keep it).
//!   Where the computer has no safe place for them, or no way to ask that it's the user, the
//!   switch is off and its row says why.
//! - **Export**: every saved password as CSV, after Touch ID, to a file only the user can read.
//! - **Passkeys**: the list, once there are any, with where each key is kept, and Delete. Whether
//!   the Browser makes them is its own setting (Tools › Browser).
//!
//! Nothing here reaches an agent: the page is Trek's own, and no tool or transcript reads it.

use super::SettingsView;
use crate::panels::browser::{password_asks_an_administrator, waits};
use crate::scale::text;
use crate::time::in_a_sentence;
use crate::ui;
use crate::workspace::SettingsSection;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use trek_core::settings::Settings;
use trek_i18n::{Said, said, t};
use trek_passkeys::vault::{Entry, Vault, VaultError};
use zeroize::Zeroizing;

/// How long a password shown in the list stays shown.
const SHOWN_FOR: Duration = Duration::from_secs(30);
/// How long a copied password stays on the clipboard.
#[cfg(target_os = "macos")]
const COPIED_FOR: Duration = Duration::from_secs(60);
/// The most rows the list draws; a search narrows the rest.
const ROWS: usize = 200;

/// Counts the changes made to the list from outside the page (the Browser saving a password),
/// so an open page reads its list again.
static CHANGED: AtomicU64 = AtomicU64::new(0);

/// The list was changed somewhere else: an open page reads it again when next drawn.
pub fn list_changed() {
    CHANGED.fetch_add(1, Ordering::Relaxed);
}

/// The page's own state.
pub(super) struct Page {
    search: Entity<InputState>,
    /// The list as last read (off the main thread); `None` before the first read.
    list: Option<Result<Vec<Entry>, Said>>,
    reading: Option<Task<()>>,
    /// A password on show: its entry, the password, and since when.
    shown: Option<(String, Zeroizing<String>, Instant)>,
    editing: Option<Editing>,
    /// An entry Touch ID is up for, and for what.
    verifying: Option<String>,
    /// Why this computer can't have them (`passwords::why_off`), as last asked.
    off: Option<Said>,
    /// What the last action said (an export's file, an error).
    said: Option<(String, bool)>,
    /// `CHANGED` when the list was read.
    read_after: u64,
}

struct Editing {
    id: String,
    origin: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
    note: Entity<InputState>,
    /// Being saved: its key is in the Keychain, which can take seconds.
    saving: bool,
}

impl Page {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsView>) -> Page {
        Page {
            search: cx.new(|cx| InputState::new(window, cx)),
            list: None,
            reading: None,
            shown: None,
            editing: None,
            verifying: None,
            off: None,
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

/// Put `text` on the clipboard, and clear it after `COPIED_FOR` if it's still the one there.
#[cfg(target_os = "linux")]
fn copy_concealed(text: &str, cx: &mut App) {
    super::copy_for_a_minute(text, cx);
}

/// Mark `text` concealed on the clipboard (clipboard managers and Universal Clipboard leave it
/// alone), and clear it after `COPIED_FOR` if it's still the one there.
#[cfg(target_os = "macos")]
pub(crate) fn copy_concealed(text: &str, _: &mut App) {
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
    /// Read the list again, off the main thread.
    pub(super) fn passwords_refresh(&mut self, cx: &mut Context<Self>) {
        self.passwords.read_after = CHANGED.load(Ordering::Relaxed);
        let task = cx.spawn(async move |this, cx| {
            // The user came for the list, so the desktop may ask for the keyring's password.
            let read = waits(|| {
                let off = crate::panels::browser::passwords_off_here();
                (off, Vault::default().list().map_err(|e| e.said()))
            });
            let Ok((off, list)) = read.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.passwords.off = off;
                this.passwords.list = Some(list);
                this.passwords.reading = None;
                cx.notify();
            });
        });
        self.passwords.reading = Some(task);
    }

    /// Ask for Touch ID or the password (`reason`), `read` what it's for off the window's thread,
    /// then run `then` with it there. What can't be read is said on the page.
    fn passwords_verified<T: Send + 'static>(
        &mut self,
        id: &str,
        reason: String,
        cx: &mut Context<Self>,
        read: impl FnOnce(&Vault) -> Result<T, VaultError> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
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
            let found = match rx.recv().await {
                Ok(Ok(())) => {
                    let read = cx.background_spawn(async move { read(&Vault::default()) });
                    Some(read.await.map_err(|e| e.said()))
                }
                // A Mac's prompt says itself what's wrong.
                Ok(Err(trek_passkeys::KeyError::Failed(why))) if cfg!(target_os = "linux") => {
                    Some(Err(said!("passwords-not-confirmed", why = why)))
                }
                _ => None,
            };
            let _ = this.update(cx, |this, cx| {
                this.passwords.verifying = None;
                match found {
                    Some(Ok(found)) => then(this, found, cx),
                    Some(Err(why)) => {
                        this.passwords.said = Some((why.shown().into_owned(), true));
                        // They may be off by what was just found out.
                        if cfg!(target_os = "linux") {
                            this.passwords_refresh(cx);
                        }
                    }
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn passwords_show(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let id = entry.id.clone();
        let reason = t!(
            "passwords-reason-show",
            account = &entry.username,
            site = entry.site()
        );
        let its = id.clone();
        let read = move |vault: &Vault| vault.password(&its);
        self.passwords_verified(&entry.id.clone(), reason, cx, read, move |this, pw, cx| {
            if let Some(pw) = pw {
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
        let reason = t!(
            "passwords-reason-copy",
            account = &entry.username,
            site = entry.site()
        );
        let read = move |vault: &Vault| vault.password(&id);
        self.passwords_verified(&entry.id.clone(), reason, cx, read, move |this, pw, cx| {
            if let Some(pw) = pw {
                copy_concealed(&pw, cx);
                this.passwords.said = Some((t!("passwords-copied"), false));
            }
        });
    }

    fn passwords_edit(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        let entry = entry.clone();
        let reason = t!(
            "passwords-reason-edit",
            account = &entry.username,
            site = entry.site()
        );
        let handle = window.window_handle();
        let its = entry.id.clone();
        let read = move |vault: &Vault| Ok((vault.password(&its)?, vault.note(&its)?));
        self.passwords_verified(
            &entry.id.clone(),
            reason,
            cx,
            read,
            move |this, kept, cx| {
                let (Some(pw), note) = kept else {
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
                        saving: false,
                    };
                    this.passwords.editing = Some(editing);
                });
            },
        );
    }

    fn passwords_save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.passwords.editing.as_ref().filter(|e| !e.saving) else {
            return;
        };
        let read = |s: &Entity<InputState>, cx: &App| s.read(cx).value().to_string();
        let (id, origin, username) = (e.id.clone(), read(&e.origin, cx), read(&e.username, cx));
        let password = Zeroizing::new(read(&e.password, cx));
        let note = Zeroizing::new(read(&e.note, cx));
        if password.is_empty() {
            self.passwords.said = Some((t!("passwords-empty"), true));
            return cx.notify();
        }
        if let Some(e) = self.passwords.editing.as_mut() {
            e.saving = true;
        }
        let its = id.clone();
        let saved = cx.background_spawn(async move {
            let now = trek_passkeys::now();
            Vault::default().edit(&its, &origin, &username, &password, &note, now)
        });
        cx.spawn(async move |this, cx| {
            let saved = saved.await;
            let _ = this.update(cx, |this, cx| {
                // The one it's for, unless it was closed or another opened meanwhile.
                let mut editing = this.passwords.editing.take_if(|e| e.id == id);
                match saved {
                    Ok(_) => {
                        this.passwords.said = None;
                        this.passwords_refresh(cx);
                    }
                    Err(e) => {
                        if let Some(mut e) = editing.take() {
                            e.saving = false;
                            this.passwords.editing = Some(e);
                        }
                        this.passwords.said = Some((e.said().shown().into_owned(), true));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn passwords_remove(&mut self, id: String, cx: &mut Context<Self>) {
        let gone = cx.background_spawn(async move { Vault::default().remove(&id) });
        cx.spawn(async move |this, cx| {
            let gone = gone.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = gone {
                    this.passwords.said =
                        Some((t!("passwords-not-deleted", error = e.said().shown()), true));
                }
                this.passwords_refresh(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn passwords_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self
            .passwords
            .list
            .as_ref()
            .and_then(|l| l.as_ref().ok())
            .map_or(0, Vec::len);
        let reason = t!("passwords-reason-export", count = count);
        let handle = window.window_handle();
        self.passwords_verified(
            "export",
            reason,
            cx,
            |_| Ok(()),
            move |_, (), cx| {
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
                                let csv = Vault::default()
                                    .export_csv()
                                    .map_err(|e| e.said().shown().into_owned())?;
                                write_private(&path, csv.as_bytes())
                            }
                        })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        this.passwords.said = Some(match written {
                            Ok(()) => (
                                t!("passwords-exported", path = path.display().to_string()),
                                false,
                            ),
                            Err(e) => (t!("passwords-export-failed", error = e), true),
                        });
                        cx.notify();
                    });
                })
                .detach();
            },
        );
    }

    /// What the Browser signs in with: the switch, then the saved passwords when there are any.
    pub(super) fn website_passwords_section(
        &mut self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        if self.passwords.reading.is_none()
            && (self.passwords.list.is_none()
                || self.passwords.read_after != CHANGED.load(Ordering::Relaxed))
        {
            self.passwords_refresh(cx);
        }
        let off = self.passwords.off.clone();
        let on = !s.browser.passwords_off && off.is_none();
        let (about, list) = match (&self.passwords.list, &off) {
            (None, _) => (t!("connections-reading"), vec![]),
            (Some(list), Some(why)) => (why.shown().into_owned(), list.clone().unwrap_or_default()),
            (Some(Err(_)), None) => (t!("passwords-unreadable"), vec![]),
            (Some(Ok(list)), None) => (about_saved(on, list.len()), list.clone()),
        };
        let failed = match &self.passwords.list {
            Some(Err(why)) if off.is_none() => Some(
                div()
                    .id("passwords-error")
                    .pt(px(4.))
                    .text_size(px(text::BODY))
                    .text_color(theme.red)
                    .child(why.shown().into_owned())
                    .into_any_element(),
            ),
            _ => None,
        };
        let mut out = vec![
            self.section(
                Some(SettingsSection::WebsitePasswords),
                &t!("passwords-title"),
                &t!("passwords-note"),
                cx,
            ),
            ui::group(
                vec![Self::row_with(
                    t!("passwords-save"),
                    about,
                    failed,
                    self.switch("browser-passwords", on, |s, v| {
                        s.browser.passwords_off = !v;
                        crate::panels::browser::set_passwords(v);
                    })
                    .disabled(off.is_some()),
                    cx,
                )],
                cx,
            ),
        ];
        // A Linux keyring doesn't tell one of the user's programs from another, as a Mac's Keychain
        // does.
        if cfg!(target_os = "linux") && off.is_none() {
            out.push(
                div()
                    .id("passwords-keyring")
                    .test_support()
                    .pt(px(12.))
                    .child(Self::note(&t!("passwords-keyring-note"), cx))
                    .into_any_element(),
            );
        }
        // What an export or a delete just said stays, the list empty by now or not.
        let said = self.passwords.said.as_ref().map(|(said, bad)| {
            div()
                .id("passwords-said")
                .test_support()
                .pt(px(12.))
                .max_w(px(560.))
                .text_size(px(text::BODY))
                .text_color(if *bad {
                    theme.red
                } else {
                    theme.muted_foreground
                })
                .child(said.clone())
                .into_any_element()
        });
        if list.is_empty() {
            out.extend(said);
            return out;
        }
        let q = self.passwords.search.read(cx).value().to_lowercase();
        let export = Button::new("passwords-export")
            .small()
            .outline()
            .label(t!("passwords-export"))
            .on_click(cx.listener(|this, _, window, cx| this.passwords_export(window, cx)));
        out.push(
            h_flex()
                .pt(px(12.))
                .pb(px(8.))
                .gap(px(8.))
                .justify_between()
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
        out.extend(said);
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
                let field = |label: String, input: &Entity<InputState>| {
                    h_flex()
                        .gap(px(8.))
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
                        .child(field(t!("passwords-address"), &ed.origin))
                        .child(field(t!("passwords-user-name"), &ed.username))
                        .child(field(t!("passwords-password"), &ed.password))
                        .child(field(t!("passwords-field-note"), &ed.note))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .pl(px(98.)) // scale: ok, under the words, past the mark
                                .child(
                                    Button::new("password-edit-save")
                                        .small()
                                        .primary()
                                        .label(if ed.saving {
                                            t!("connections-saving")
                                        } else {
                                            t!("connections-save")
                                        })
                                        .disabled(ed.saving)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.passwords_save_edit(cx)
                                        })),
                                )
                                .child(
                                    Button::new("password-edit-cancel")
                                        .small()
                                        .ghost()
                                        .label(t!("connections-cancel"))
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
                t!("passwords-no-user-name")
            } else {
                entry.username.clone()
            }];
            about.push(t!(
                "passwords-added",
                when = in_a_sentence(entry.created as i64 * 1000)
            ));
            if let Some(used) = entry.last_used {
                about.push(t!(
                    "passwords-last-filled",
                    when = in_a_sentence(used as i64 * 1000)
                ));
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
                .gap(px(2.))
                .child(
                    Button::new(("password-show", ix))
                        .small()
                        .ghost()
                        .label(if revealed.is_some() {
                            t!("connections-hide")
                        } else {
                            t!("connections-show")
                        })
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
                        .ghost()
                        .label(t!("connections-copy"))
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| this.passwords_copy(&e2, cx))),
                )
                .child(
                    Button::new(("password-edit", ix))
                        .small()
                        .ghost()
                        .label(t!("connections-edit"))
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.passwords_edit(&e3, window, cx)
                        })),
                )
                .child(
                    Button::new(("password-delete", ix))
                        .small()
                        .ghost()
                        .destructive()
                        .label(t!("connections-delete"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            confirm_delete(cx.entity().downgrade(), &e4, window, cx);
                            let _ = this;
                        })),
                );
            let extra = revealed.map(|pw| {
                div()
                    .id(("password-shown", ix))
                    .test_support()
                    .pt(px(4.))
                    .font_family(theme.mono_font_family.clone())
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
                &t!("passwords-more", count = matching.len() - ROWS),
                cx,
            ));
        } else if matching.is_empty() {
            rows.push(Self::note(&t!("passwords-no-match"), cx));
        }
        out.push(ui::group(rows, cx));
        out
    }
}

/// What the switch's row says of the passwords kept, `n` of them.
fn about_saved(on: bool, n: usize) -> String {
    match (on, n) {
        (true, 0) => t!("passwords-none-saved"),
        (false, 0) => t!("passwords-none-saved-off"),
        (false, n) => t!("passwords-saved-off", count = n),
        (true, n) if password_asks_an_administrator() => t!("passwords-saved-admin", count = n),
        (true, n) => t!("passwords-saved", count = n),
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
    let id = entry.id.clone();
    let title = if entry.username.is_empty() {
        t!("passwords-delete-title-no-user-name", site = entry.site())
    } else {
        t!(
            "passwords-delete-title",
            account = &entry.username,
            site = entry.site()
        )
    };
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (view, id) = (view.clone(), id.clone());
        use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
        alert
            .title(title.clone())
            .description(t!("passwords-delete-note"))
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new().child(
                            Button::new("password-delete-cancel")
                                .small()
                                .ghost()
                                .label(t!("connections-cancel")),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("password-delete-ok")
                                .small()
                                .with_variant(gpui_kit::component::button::ButtonVariant::Danger)
                                .label(t!("connections-delete"))
                                .on_click(move |_, _, cx| {
                                    let id = id.clone();
                                    let _ =
                                        view.update(cx, |this, cx| this.passwords_remove(id, cx));
                                }),
                        ),
                    ),
            )
    });
}
