//! File drag-and-drop on Wayland.
//!
//! winit 0.30 only implements file drops on X11 and Windows, so on a Wayland
//! session (Omarchy/Hyprland) files dragged from a file manager never reached
//! egui. Drags arrive on the same Wayland object as the clipboard, and
//! Hyprland only serves one of those per app, so the drops are received by
//! the clipboard's own listener: the vendored smithay-clipboard
//! (vendor/smithay-clipboard, see its README). A second listener here used to
//! race it, and broke either paste or drops on each launch.

use std::path::PathBuf;
use std::sync::mpsc;

use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use smithay_clipboard::dnd;

/// Files dropped on the window, at a surface-local position in logical pixels.
pub struct WaylandDrop {
    pub paths: Vec<PathBuf>,
    pub logical_pos: (f64, f64),
}

pub struct WaylandDropTarget {
    drops: mpsc::Receiver<WaylandDrop>,
}

impl WaylandDropTarget {
    /// Starts accepting drops when the app runs on Wayland; `None` elsewhere.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        let RawDisplayHandle::Wayland(_) = cc.display_handle().ok()?.as_raw() else {
            return None;
        };

        let (drop_tx, drops) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        // Runs on the clipboard thread: only hand the drop to the UI thread.
        dnd::set_file_drop_handler(move |drop| {
            let paths = parse_uri_list(&drop.uri_list);
            if paths.is_empty() {
                return;
            }
            let sent = drop_tx.send(WaylandDrop {
                paths,
                logical_pos: (drop.x, drop.y),
            });
            if sent.is_ok() {
                ctx.request_repaint();
            }
        });

        Some(Self { drops })
    }

    pub fn take_drops(&self) -> Vec<WaylandDrop> {
        self.drops.try_iter().collect()
    }
}

impl Drop for WaylandDropTarget {
    fn drop(&mut self) {
        dnd::clear_file_drop_handler();
    }
}

/// Local paths from a `text/uri-list` payload (RFC 2483): one URI per line,
/// `#` comments; only `file:` URIs map to paths.
fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let rest = line.strip_prefix("file://")?;
            // Skip an optional host ("file://localhost/path").
            let path = &rest[rest.find('/')?..];
            Some(PathBuf::from(percent_decode(path)))
        })
        .collect()
}

fn percent_decode(text: &str) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    std::ffi::OsString::from_vec(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_uris() {
        let paths = parse_uri_list(
            "# comment\r\nfile:///home/a/My%20Notes.md\r\nfile://localhost/tmp/x.md\r\nhttps://e.com/y\r\n",
        );
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/home/a/My Notes.md"),
                PathBuf::from("/tmp/x.md")
            ]
        );
    }

    #[test]
    fn keeps_utf8_and_bad_escapes() {
        assert_eq!(percent_decode("/%E6%97%A5.md"), std::ffi::OsString::from("/日.md"));
        assert_eq!(percent_decode("/a%zz%4"), std::ffi::OsString::from("/a%zz%4"));
    }
}
