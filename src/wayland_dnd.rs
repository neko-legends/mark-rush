//! File drag-and-drop on Wayland.
//!
//! winit 0.30 only implements file drops on X11 and Windows, so on a Wayland
//! session (Omarchy/Hyprland) files dragged from a file manager never reached
//! egui. This listens on winit's own Wayland connection, on a separate event
//! queue and thread (the same approach smithay-clipboard takes), accepts
//! `text/uri-list` drags and hands the dropped paths to the app.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::JoinHandle;

use eframe::egui;
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use sctk::data_device_manager::data_device::{DataDevice, DataDeviceHandler};
use sctk::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use sctk::data_device_manager::data_source::DataSourceHandler;
use sctk::data_device_manager::{DataDeviceManagerState, WritePipe};
use sctk::reexports::calloop::channel::{self, Sender};
use sctk::reexports::calloop::EventLoop;
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::reexports::client::backend::{Backend, ObjectId};
use sctk::reexports::client::globals::registry_queue_init;
use sctk::reexports::client::protocol::wl_data_device::WlDataDevice;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;
use sctk::reexports::client::protocol::wl_data_source::WlDataSource;
use sctk::reexports::client::protocol::wl_seat::WlSeat;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy, QueueHandle};
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::seat::{Capability, SeatHandler, SeatState};
use sctk::{
    delegate_data_device, delegate_registry, delegate_seat, registry_handlers,
};

const URI_LIST_MIME: &str = "text/uri-list";

/// Files dropped on the window, at a surface-local position in logical pixels.
pub struct WaylandDrop {
    pub paths: Vec<PathBuf>,
    pub logical_pos: (f64, f64),
}

pub struct WaylandDropTarget {
    drops: mpsc::Receiver<WaylandDrop>,
    exit: Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl WaylandDropTarget {
    /// Starts listening when the app runs on Wayland; `None` elsewhere.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        let RawDisplayHandle::Wayland(handle) = cc.display_handle().ok()?.as_raw() else {
            return None;
        };
        let display: *mut c_void = handle.display.as_ptr();
        // SAFETY: the display is winit's wl_display, which outlives the app;
        // the worker thread is stopped and joined when this target is dropped.
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let connection = Connection::from_backend(backend);

        let (drop_tx, drops) = mpsc::channel();
        let (exit, exit_rx) = channel::channel();
        let ctx = cc.egui_ctx.clone();
        let thread = std::thread::Builder::new()
            .name("markrush-wayland-dnd".to_owned())
            .spawn(move || run(connection, exit_rx, drop_tx, ctx))
            .ok()?;

        Some(Self {
            drops,
            exit,
            thread: Some(thread),
        })
    }

    pub fn take_drops(&self) -> Vec<WaylandDrop> {
        self.drops.try_iter().collect()
    }
}

impl Drop for WaylandDropTarget {
    fn drop(&mut self) {
        let _ = self.exit.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    connection: Connection,
    exit_rx: channel::Channel<()>,
    drop_tx: mpsc::Sender<WaylandDrop>,
    ctx: egui::Context,
) {
    let Ok((globals, event_queue)) = registry_queue_init::<State>(&connection) else {
        return;
    };
    let qh = event_queue.handle();
    let Ok(data_device_manager) = DataDeviceManagerState::bind(&globals, &qh) else {
        eprintln!("MarkRush: compositor has no wl_data_device_manager; file drops disabled");
        return;
    };
    let Ok(mut event_loop) = EventLoop::<State>::try_new() else {
        return;
    };
    let loop_handle = event_loop.handle();

    let seat_state = SeatState::new(&globals, &qh);
    let mut state = State {
        registry_state: RegistryState::new(&globals),
        seat_state,
        data_device_manager,
        devices: HashMap::new(),
        connection: connection.clone(),
        drop_tx,
        ctx,
        exit: false,
    };
    for seat in state.seat_state.seats().collect::<Vec<_>>() {
        state.add_device(&qh, &seat);
    }

    if loop_handle
        .insert_source(exit_rx, |_, _, state: &mut State| state.exit = true)
        .is_err()
    {
        return;
    }
    if WaylandSource::new(connection, event_queue)
        .insert(loop_handle)
        .is_err()
    {
        return;
    }

    while !state.exit {
        if event_loop.dispatch(None, &mut state).is_err() {
            break;
        }
    }
}

struct State {
    registry_state: RegistryState,
    seat_state: SeatState,
    data_device_manager: DataDeviceManagerState,
    devices: HashMap<ObjectId, DataDevice>,
    connection: Connection,
    drop_tx: mpsc::Sender<WaylandDrop>,
    ctx: egui::Context,
    exit: bool,
}

impl State {
    fn add_device(&mut self, qh: &QueueHandle<Self>, seat: &WlSeat) {
        self.devices
            .entry(seat.id())
            .or_insert_with(|| self.data_device_manager.get_data_device(qh, seat));
    }

    fn drag_offer(&self, data_device: &WlDataDevice) -> Option<DragOffer> {
        self.devices
            .values()
            .find(|device| device.inner() == data_device)
            .and_then(|device| device.data().drag_offer())
    }

    /// Accept (or refuse) the drag so the compositor will deliver the drop.
    fn update_acceptance(&self, data_device: &WlDataDevice) {
        let Some(offer) = self.drag_offer(data_device) else {
            return;
        };
        let has_uris = offer.with_mime_types(|types| types.iter().any(|t| t == URI_LIST_MIME));
        if has_uris {
            offer.accept_mime_type(offer.serial, Some(URI_LIST_MIME.to_owned()));
            offer.set_actions(DndAction::Copy, DndAction::Copy);
        } else {
            offer.accept_mime_type(offer.serial, None);
            offer.set_actions(DndAction::None, DndAction::None);
        }
    }
}

impl DataDeviceHandler for State {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        data_device: &WlDataDevice,
        _: f64,
        _: f64,
        _: &WlSurface,
    ) {
        self.update_acceptance(data_device);
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        data_device: &WlDataDevice,
        _: f64,
        _: f64,
    ) {
        self.update_acceptance(data_device);
    }

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        data_device: &WlDataDevice,
    ) {
        let Some(offer) = self.drag_offer(data_device) else {
            return;
        };
        let has_uris = offer.with_mime_types(|types| types.iter().any(|t| t == URI_LIST_MIME));
        if has_uris {
            if let Ok(pipe) = offer.receive(URI_LIST_MIME.to_owned()) {
                // The source only sees the request once it is flushed; it
                // writes from its own process, so reading here cannot deadlock.
                let _ = self.connection.flush();
                let mut file: std::fs::File = std::os::fd::OwnedFd::from(pipe).into();
                let mut text = String::new();
                if file.read_to_string(&mut text).is_ok() {
                    let paths = parse_uri_list(&text);
                    if !paths.is_empty() {
                        let _ = self.drop_tx.send(WaylandDrop {
                            paths,
                            logical_pos: (offer.x, offer.y),
                        });
                        self.ctx.request_repaint();
                    }
                }
            }
            offer.finish();
        }
        offer.destroy();
    }
}

impl DataOfferHandler for State {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        offer: &mut DragOffer,
        _: DndAction,
    ) {
        offer.set_actions(DndAction::Copy, DndAction::Copy);
    }

    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

// Required by delegate_data_device!; this listener never offers data.
impl DataSourceHandler for State {
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: String,
        _: WritePipe,
    ) {
    }
    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat) {
        self.add_device(qh, &seat);
    }
    fn new_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, _: Capability) {
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        _: Capability,
    ) {
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: WlSeat) {
        self.devices.remove(&seat.id());
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![SeatState];
}

delegate_registry!(State);
delegate_seat!(State);
delegate_data_device!(State);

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
