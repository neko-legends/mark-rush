# MarkRush

MarkRush is a fast local Markdown viewer and editor for large files and large folders. It is built to open Markdown quickly and keep scrolling smooth even when a document has thousands of lines.

The app is written in Rust with egui/eframe and is intended to run on Windows, macOS, and Linux.

## Screenshot

![MarkRush screenshot](screenshot.webp)

## Features

- Open local folders with a native folder picker.
- Browse Markdown files in a cached, lazily loaded folder tree.
- Open folders or files from command-line arguments.
- Reopen the last folder and file on startup.
- Render large Markdown files as virtualized rows for responsive scrolling.
- Switch between rendered read mode and raw Markdown edit mode.
- Save with the Save button or `Ctrl+S`.
- Preview and print with the Print button or `Ctrl+P`.
- Prompt before discarding unsaved edits.
- Search with `Ctrl+F`, `Enter`, `Shift+Enter`, `F3`, and `Shift+F3`.
- Follow local file links, folder links, heading anchors, and external URLs.
- Adjust document font family and font size from the top toolbar.
- Show the active filename and full path in a dedicated header area.
- Keep the bottom status bar focused on line and character counts.
- Persist theme, wrap mode, document font, window size, and rendered scroll position.
- Start first launch at one-quarter of the current screen area, then remember user resizing.
- Includes Venice-style themes plus High Contrast.
- Bundles redistributable document fonts: Noto Sans, Noto Serif, Lora, Poppins, and Roboto Mono.
- Uses the shared Neko Legends language packs: fonts installed from the Control Center (Settings → Languages) render Japanese, Chinese, Korean, Cyrillic, Thai, and Arabic text in documents, and unlock the matching UI language in the 🌐 picker. MarkRush itself ships English only.
- Writes crash logs to the platform app config directory.

## Download

Windows releases include a portable executable and an optional user-level installer.

- Portable EXE: download and run the executable directly; no install step is required.
- Installer: installs to `%LOCALAPPDATA%\Programs\MarkRush`, creates a Start Menu shortcut, and registers an uninstall entry for the current user.

Linux releases include `markrush-linux-x86_64.zip`, holding the `markrush` executable (built on Ubuntu 22.04, so it runs on Arch/Omarchy and other current distros). Unzip it and run `./markrush`; Neko Legends Control Center installs it automatically. MarkRush runs natively on Wayland (e.g. Hyprland, window class `markrush`) and X11, and falls back to OpenGL if the GPU's Vulkan device cannot be created. Printing on Linux sends the document to the default CUPS printer with `lp`.

## Build From Source

Install Rust from [rustup.rs](https://rustup.rs/), then clone and build:

```powershell
git clone https://github.com/neko-legends/mark-rush.git
cd mark-rush
cargo build --release
```

The release executable is produced under:

```text
target/release/
```

For local development:

```powershell
cargo run
```

On Windows, the direct release executable is:

```powershell
.\target\release\markrush.exe
```

## Windows Portable Executable

To create a Windows portable executable with a SHA256 checksum:

```powershell
.\Build-Windows.ps1
```

The script defaults to the `v26.12.16` release stamp. Pass `-BuildStamp yyyyMMddHHmmss` to build a different dated release.

The package is written to:

```text
release/portable/
```

The Windows portable folder contains `markrush.exe` and a matching SHA256 checksum. The release binary embeds the app icon, generated version metadata, statically links the Microsoft C runtime so it can run without a separate Visual C++ runtime install, and uses the Windows GUI subsystem so double-clicking it does not open a blank console.

If Windows resource embedding fails, install the Visual Studio Build Tools or Windows SDK so Cargo can find the Windows resource compiler.

## Linux Zip

To create the Linux release zip with a SHA256 checksum:

```bash
./Build-Linux.sh
```

It uses the same build stamp default as the Windows scripts (pass `yyyyMMddHHmmss` as the first argument to override) and writes `release/linux/markrush-linux-x86_64.zip`.

## Windows Installer

To create a Windows setup executable with a SHA256 checksum:

```powershell
.\Build-Windows-Installer.ps1
```

The installer script uses the same `-BuildStamp` option as the portable build.

The installer build uses NSIS. If `makensis.exe` is not installed, the build script downloads a portable NSIS copy under `target/nsis`. The generated installer installs for the current user and does not require admin rights.

The installer package is written to:

```text
release/installer/
```

## Versioning

Release builds are stamped at compile time with a short date version plus git hash.

The full build version is shaped like:

```text
v26.5.19+gabcdef12
```

Meaning:

- `v26` = UTC build year, shortened to two digits
- `5` = UTC build month
- `19` = UTC build day
- `gabcdef12` = git commit hash
- `.dirty` is appended when the build was made with uncommitted tracked changes

For release binaries, commit first, then build so the executable contains the release commit hash.

## Development

Before committing code changes, run:

```powershell
cargo fmt
cargo check
```

Before handing off a release executable, run:

```powershell
cargo build --release
```

For Windows release packages, prefer:

```powershell
.\Build-Windows.ps1
```

The active app source is the Rust code in `src/`. The `reference/wpf` folder is kept only as an archived behavior reference from the original Windows implementation.

## License

MarkRush is released under the MIT License.

Bundled fonts in `assets/fonts` are distributed under the SIL Open Font License 1.1, with license text included next to each font file.
