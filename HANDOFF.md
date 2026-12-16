# RustSpace handoff

Continue work in this existing RustSpace repository. Do not recreate the project from scratch.

## Project

- Windows-only Rust keyboard utility inspired by TouchCursor.
- GUI uses `eframe`/`egui`; Windows keyboard hook, tray icon, and startup registration are implemented in `src/main.rs`.
- App name and executable are `RustSpace` / `rustspace.exe`.
- Settings are saved to `%APPDATA%\RustSpace\config.json`, with migration from `%APPDATA%\TouchCursorRust\config.json`.

## Existing behavior

- Hold Space to activate source-key mappings; tap Space to type a space.
- Output mappings support Ctrl, Alt, Shift, and Win chords, including combinations such as Win+Ctrl+1.
- Key capture and dropdown selection support letters, digits, arrows, function keys, punctuation, and common special keys.
- Dropdowns support type-to-focus; there is no text-entry box.
- Duplicate trigger keys are warned about and can be removed; unsaved changes are shown.
- Light/Dark themes, startup with Windows (enabled by default), a tray icon, hide-on-window-close, reopen from tray, and Quit program are implemented.

## Latest UI request

- Use a fixed-size, non-resizable window to avoid the current clipping/black-area issue.
- Compact the mapping rows so more mappings fit.
- Keep the mapping scrollbar visible and scroll to a newly added row.
- Keep the existing one-button Light/Dark toggle and the other settings controls.

## Build

Run `cargo fmt --all` and `cargo check --target x86_64-pc-windows-msvc`. Build a release executable to a fresh target directory if an existing RustSpace process locks the old executable:

```powershell
cargo build --release --target x86_64-pc-windows-msvc --target-dir target\fixed-ui
```

This produces `target\fixed-ui\x86_64-pc-windows-msvc\release\rustspace.exe`.
