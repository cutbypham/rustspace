# RustSpace Continuation Handoff

Updated 2026-12-17. Use this file to continue work in another chat.

## Copy and paste into the next chat

```text
Continue the existing RustSpace repository at C:\Users\master\repos\rustspace. Do not recreate the project. First inspect `git status`, the current branch, and the live RustSpace process state.

RustSpace is a Windows-only Rust keyboard utility built with eframe/egui. Current release is v0.2.8 at commit ced2896, tagged and published on GitHub. The latest changes split the resident keyboard hook/tray from the settings UI: the background agent owns the global hook and tray, and the eframe settings window starts only when opened and exits when closed. Keep the agent in the signed-in user's session; do not convert it to a Windows service. Expect one process while settings are closed and two while the settings UI is open. Only one agent and one settings window should run.

Preserve all existing behavior: Space tap-mod layer, mappings and modifier chords, key capture and dropdowns, special keys, duplicate warnings, unsaved indicator, Light/Dark toggle, startup registration, tray Open/Exit, hide-on-close behavior, single-instance behavior, update button, and the fixed 700x620 compact UI. Settings are in %APPDATA%\RustSpace\config.json. Unsaved edits are stored in draft.json when the settings UI closes and restored when reopened.

The main performance target is idle memory. With v0.2.7 after closing the settings UI, the background agent measured about 1.46 MB private working set (Get-Counter); the prior monolithic build measured about 51.4 MB. The v0.2.8 UI-open sample showed about 2.3 MB private bytes for the agent and 66.2 MB for the UI. Do not claim a v0.2.8 idle measurement: it was not repeated. The last observed v0.2.8 state had the settings UI open when Computer Use was stopped by the user. Recheck live state before acting.

Build with:
  cargo fmt --all
  cargo check --target x86_64-pc-windows-msvc
  cargo build --release --target x86_64-pc-windows-msvc --target-dir target\fixed-ui

For a release, bump Cargo.toml, Cargo.lock, and packaging/RustSpace.iss; commit and push main; push the matching annotated vX.Y.Z tag. .github/workflows/release-windows.yml builds the Windows installer and SHA-256 file and publishes the GitHub release. Verify the Actions run, release assets, and checksum. The user has repeatedly asked to ship and update the local installation; continue that workflow for requested releases. Preserve the user's APPDATA config during upgrades.

Do not make unrelated UI or settings changes. Explain what changed, what was built, release/local install status, and measured memory with the correct metric. Do not report a performance gain unless it was measured.
```

## Repository and release state

- Repository: `C:\Users\master\repos\rustspace`
- Branch: `main`
- Latest software commit: `ced2896` — `Release RustSpace 0.2.8 with preserved UI drafts`
- Latest tag/version: `v0.2.8` / `0.2.8`
- GitHub release: <https://github.com/cutbypham/rustspace/releases/tag/v0.2.8>
- v0.2.8 Windows Actions run: <https://github.com/cutbypham/rustspace/actions/runs/50025342922> (succeeded)
- Installer: `RustSpace-Setup-v0.2.8.exe`; SHA-256 is published beside it.
- Local install: `%LOCALAPPDATA%\Programs\RustSpace\rustspace.exe`, product version 0.2.8.
- The repository was clean at `ced2896` before this handoff document was expanded.

## Current application architecture

The single `rustspace.exe` supports three launch modes:

- No arguments: acquire the background-agent mutex. If no agent exists, this process installs the tray and keyboard hook, opens a child settings process, then pumps the Win32 message loop. If an agent already exists, start or focus the settings UI.
- `--background`: start only the hook/tray agent. Windows startup uses this mode, so no egui/graphics context is initialized on sign-in.
- `--ui`: start only the eframe settings window. A separate mutex prevents multiple settings windows.

The hook stays in the interactive user's process and message loop. It is not a Windows service. Closing the settings window exits the UI process while leaving the agent and tray active. Opening from the tray launches the UI again. **Quit program** and tray **Exit** close both sides. The agent handles `WM_CLOSE` for installer shutdown.

Settings edits are sent from the UI to the tray/agent window: saved settings use `WM_COPYDATA`; the Enable checkbox uses a small custom message so it stays immediate without applying unrelated unsaved key edits. The keyboard hook does not make an IPC call for every key.

When a user closes the UI with unsaved edits, the UI writes `%APPDATA%\RustSpace\draft.json`. On reopen, that draft is restored and remains marked unsaved. Saving writes `config.json` and removes the draft. The normal settings file remains `%APPDATA%\RustSpace\config.json`; the legacy `%APPDATA%\TouchCursorRust\config.json` migration remains supported.

## Memory measurements and limits

Measurements made during the v0.2.7 local update:

| State | Metric | Measured |
| --- | --- | ---: |
| Old monolithic RustSpace | Private working set (`Get-Counter`) | about 51.4 MB |
| v0.2.7, settings closed | Private working set (`Get-Counter`) | about 1.46 MB |
| v0.2.7, settings closed | Total working set (`Get-Process`) | about 13.4 MB |
| v0.2.7, settings UI open | UI private bytes (`PrivateMemorySize64`) | about 66.6 MB |
| v0.2.8, settings UI open | Agent / UI private bytes | about 2.3 MB / 66.2 MB |

The user's AutoHotkey screenshot showed about 0.8 MB in Task Manager. The idle v0.2.7 agent was close, but it is not an exact same-build comparison. The v0.2.8 architecture is the same, with additional draft persistence and agent close handling, but its idle memory was not measured again. At the last observation, v0.2.8 had one agent and one open settings UI. The user stopped Computer Use with Escape, so no more desktop automation was performed in that turn. Check current processes before assuming the UI is still open.

## User requirements to preserve

- Windows-only Rust utility using eframe/egui; continue this repository rather than rebuilding it.
- Fixed 700x620, non-resizable settings window and compact mapping rows.
- Clear spacing between Ctrl/Alt/Shift/Win options; keep the Remove action on mapping rows.
- Space tap-mod behavior: a Space tap sends Space; pressing a mapped key while Space is down activates the mapping without a delay slider.
- Ctrl/Alt/Shift/Win output chords, key capture, type-to-focus dropdowns, special keys, duplicate warning/removal, unsaved indicator, Save changes, themes, and startup toggle.
- Settings remain in `%APPDATA%\RustSpace\config.json`; the user's saved mappings/startup/theme were preserved across v0.2.8 install (17 mappings, enabled and startup enabled, Light theme at the last config check).
- Tray icon and taskbar/app identity remain intact; closing the UI leaves the background hook running.
- Preserve single-instance behavior: one background agent, at most one UI. Two PIDs are intentional while the UI is open.
- Check for updates downloads the published Windows installer. Keep the GitHub release workflow and installer/checksum assets working.

## Release and local-update procedure

1. Inspect `git status` and the current process/config state. Do not overwrite the user's settings.
2. Make the requested change; format and run the user's requested Windows checks/build commands.
3. Bump the package version in `Cargo.toml`, its package entry in `Cargo.lock`, and the fallback version in `packaging/RustSpace.iss`.
4. Commit and push `main`, create and push an annotated tag matching the package (`vX.Y.Z`).
5. Wait for `.github/workflows/release-windows.yml` to succeed. Verify the published installer and `.sha256` asset.
6. Download the release installer, verify SHA-256, install per-user, then confirm the installed product version and that the APPDATA config is unchanged.
7. If measuring idle memory, close only the settings UI and measure the remaining agent's **private working set** separately from its total working set. State the metric and version in the report.

An earlier manual install of v0.2.7 could not close the old v0.2.6 hidden UI, which canceled `WM_CLOSE`; that old process had to be stopped before install. v0.2.8 adds a close handler to the agent, and its normal in-app updater also sends the agent's quit message. If an old process blocks installation, inspect which version is running and preserve config before closing it.

## Build commands

```powershell
cargo fmt --all
cargo check --target x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc --target-dir target\fixed-ui
```

The release executable is `target\fixed-ui\x86_64-pc-windows-msvc\release\rustspace.exe`.
