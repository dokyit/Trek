//! Where Trek can't reach a page's sign-in: no script goes in, nothing comes out, and every line
//! Trek would run there answers nothing. A system's part (`macos.rs`) has these and `install`.

use super::super::frames;
use async_channel::Receiver;

/// A frame of a page, to fill in: there are none.
#[derive(Clone)]
pub enum Frame {}

pub fn take_frame(_tab: u64, _key: &str) -> Option<Frame> {
    None
}

pub fn in_world(
    _wv: &wry::WebView,
    _frame: Option<&Frame>,
    _script: &str,
    _args: &[(&str, &str)],
) -> Receiver<String> {
    nothing()
}

pub fn in_agents_frame(
    _wv: &wry::WebView,
    _frame: &frames::Frame,
    _script: &str,
    _args: &[(&str, &str)],
) -> Receiver<String> {
    nothing()
}

fn nothing() -> Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = tx.try_send(String::new());
    rx
}
