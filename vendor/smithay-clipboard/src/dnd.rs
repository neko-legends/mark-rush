//! File drag-and-drop, a MarkRush addition to smithay-clipboard.
//!
//! Drags arrive on the same `wl_data_device` as the clipboard selection, and
//! some compositors (Hyprland) only talk to one data device per client. So
//! the clipboard's data device also has to be the one that takes file drops:
//! a second data device elsewhere in the app would race it for both.

use std::sync::Mutex;

/// The mime type file managers offer dragged files as (RFC 2483).
pub(crate) const URI_LIST_MIME: &str = "text/uri-list";

/// A finished drop of files on one of the app's surfaces.
pub struct FileDrop {
    /// The raw `text/uri-list` payload: one URI per line.
    pub uri_list: String,
    /// Where it was dropped, surface-local in logical pixels.
    pub x: f64,
    pub y: f64,
}

type Handler = Box<dyn Fn(FileDrop) + Send>;

static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);

/// Accept `text/uri-list` drags and pass each drop to `handler`.
///
/// The handler runs on the clipboard thread, so it should only hand the drop
/// over (send it down a channel, request a repaint). Until a handler is set,
/// drags are refused.
pub fn set_file_drop_handler(handler: impl Fn(FileDrop) + Send + 'static) {
    *lock() = Some(Box::new(handler));
}

/// Stop accepting file drags.
pub fn clear_file_drop_handler() {
    *lock() = None;
}

pub(crate) fn accepts_drops() -> bool {
    lock().is_some()
}

pub(crate) fn deliver(drop: FileDrop) {
    if let Some(handler) = lock().as_ref() {
        handler(drop);
    }
}

fn lock() -> std::sync::MutexGuard<'static, Option<Handler>> {
    HANDLER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
