//! Pasting without holding the window. The app that copied something, or with Universal Clipboard
//! another device, hands it over only when it's asked for, and that can take many seconds. Trek
//! waits for it in the background: `App::read_clipboard` answers at once when the clipboard does,
//! which is nearly always, and else later. Nothing here calls `read_from_clipboard`, which waits
//! on the main thread.

use gpui_kit::{ClipboardItem, ClipboardRead, Context, Window};

/// Give `then` what's on the clipboard, pictures and files too, now if it answers at once, else
/// when it does. By then the user may have gone on: `then` checks that it still belongs where it
/// goes.
pub(crate) fn item<T: 'static>(
    this: &mut T,
    cx: &mut Context<T>,
    then: impl FnOnce(&mut T, Option<ClipboardItem>, &mut Context<T>) + 'static,
) {
    match cx.read_clipboard() {
        ClipboardRead::Now(item) => then(this, item, cx),
        ClipboardRead::Later(read) => cx
            .spawn(async move |this, cx| {
                let item = read.await;
                let _ = this.update(cx, |this, cx| then(this, item, cx));
            })
            .detach(),
    }
}

/// Give `then` the clipboard's text, now if it answers at once, else when it does. By then the
/// user may have gone on: `then` checks that the text still belongs where it goes.
pub(crate) fn text<T: 'static>(
    this: &mut T,
    cx: &mut Context<T>,
    then: impl FnOnce(&mut T, Option<String>, &mut Context<T>) + 'static,
) {
    match cx.read_clipboard() {
        ClipboardRead::Now(item) => then(this, item.and_then(|c| c.text()), cx),
        ClipboardRead::Later(read) => cx
            .spawn(async move |this, cx| {
                let text = read.await.and_then(|c| c.text());
                let _ = this.update(cx, |this, cx| then(this, text, cx));
            })
            .detach(),
    }
}

/// The same, for a `then` that needs the window.
pub(crate) fn text_in<T: 'static>(
    this: &mut T,
    window: &mut Window,
    cx: &mut Context<T>,
    then: impl FnOnce(&mut T, Option<String>, &mut Window, &mut Context<T>) + 'static,
) {
    match cx.read_clipboard() {
        ClipboardRead::Now(item) => then(this, item.and_then(|c| c.text()), window, cx),
        ClipboardRead::Later(read) => cx
            .spawn_in(window, async move |this, cx| {
                let text = read.await.and_then(|c| c.text());
                let _ = this.update_in(cx, |this, window, cx| then(this, text, window, cx));
            })
            .detach(),
    }
}

#[cfg(test)]
mod tests {
    /// One read on the main thread is all it takes to freeze the window.
    #[test]
    fn nothing_waits_for_the_clipboard_on_the_main_thread() {
        let call = concat!(".read_from_", "clipboard()");
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut found = vec![];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && std::fs::read_to_string(&path).unwrap().contains(call)
                {
                    found.push(path);
                }
            }
        }
        assert!(found.is_empty(), "use crate::clipboard: {found:?}");
    }
}
