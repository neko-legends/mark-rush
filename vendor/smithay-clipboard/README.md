# smithay-clipboard (vendored for MarkRush)

This is [smithay-clipboard](https://github.com/smithay/smithay-clipboard)
0.7.3 (MIT, see `LICENSE`) with one addition: it also receives file drags.
The root `Cargo.toml` swaps it in for the crates.io copy with
`[patch.crates-io]`, so egui's clipboard uses it too.

## Why it is vendored

A Wayland client reads the clipboard and receives drags through the same
object, a `wl_data_device`. Hyprland sends both to one data device per client:
the first one the client created. egui's clipboard (this crate) creates one,
and winit has no Wayland file drops, so MarkRush 26.12.4 created a second one
for drops. Whichever was created first got everything, so on each launch
either paste or file drops silently did nothing.

With one data device there is nothing to race: this copy handles the
clipboard as before and hands `text/uri-list` drops to the handler set with
`smithay_clipboard::dnd::set_file_drop_handler`.

## What differs from upstream

- `src/dnd.rs` is new.
- `src/state.rs`: `DataDeviceHandler::{enter, motion, drop_performed}` and
  `DataOfferHandler::source_actions` accept and read file drags instead of
  ignoring them (search for `dnd::`). Without a handler set they refuse drags,
  as upstream does.
- `src/lib.rs`: `pub mod dnd;`.
- `examples/` and the dev-dependencies are left out.

To move to a newer upstream release, copy its `src/` over this one and apply
those three changes again.
