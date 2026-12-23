# RustSpace

RustSpace is a Windows-only keyboard utility. The latest Windows installer is published on the [GitHub Releases page](https://github.com/cutbypham/rustspace/releases/latest).

RustSpace is a Windows keyboard utility inspired by [TouchCursor](https://github.com/martin-stone/touchcursor/). Hold **Space** to use the home-row navigation layer; tap Space by itself to type a space.

![RustSpace keyboard layout](assets/screenshot.png)

## Features

The Windows app runs a background process for the global keyboard hook and notification-area icon. It opens the settings window only when you launch RustSpace or choose Open from the tray. Hold Space to activate the key layer; tap Space alone to type a space. The default bindings are:

| Chord | Output |
| --- | --- |
| Space + A | Win + Ctrl + 1 |
| Space + S | Win + Ctrl + 2 |
| Space + D | Win + Ctrl + 3 |
| Space + F | Win + Ctrl + 4 |
| Space + Q | Win + Ctrl + 5 |
| Space + W | Win + Ctrl + 6 |
| Space + E | Win + Ctrl + 7 |
| Space + R | Win + Ctrl + 8 |
| Space + Insert | Backspace |
| Space + G | Delete |
| Space + H | Left |
| Space + J | Down |
| Space + K | Up |
| Space + L | Right |
| Space + I | Home |
| Space + O | End |

Use the key dropdowns to choose a binding, or click a key field and press a physical key to capture it. Letters, digits, punctuation, arrows, function keys, and special keys such as Insert, Backspace, Home, and Delete are supported. Choose Ctrl, Alt, Shift, and/or Win inline before the output key to send a chord such as Win+Ctrl+1. Space uses tap-mod behavior: tapping it sends Space; pressing a mapped key while Space is still down triggers that mapping immediately, with no hold timer. This follows the “hold on other key press” pattern used by [QMK Layer-Tap](https://github.com/qmk/qmk_firmware/blob/master/docs/tap_hold.md). Duplicate trigger keys are highlighted and can be removed with one action. The interface includes Light and Dark themes, an unsaved-changes indicator, and save/reset controls. **Start RustSpace with Windows** is enabled by default; startup launches the app hidden in the notification area. Settings are stored in `%APPDATA%\RustSpace\config.json` and applied immediately when saved. Physical Shift, Ctrl, and Alt pass through so they can combine with remapped navigation keys. The hook tracks key releases and ignores its own synthetic events.

Closing the settings window returns RustSpace to the notification area and exits the UI process; the background hook keeps running. Unsaved edits are restored when the settings window is reopened. Click the RustSpace tray icon to reopen settings; right-click it for Open and Exit options, or use **Quit program** in the settings window to exit both processes. Only one background process and one settings window can run at a time. Use **Check for updates** to check GitHub Releases and launch the installer when a newer version is available. Training mode and per-program rules are not implemented yet.

## Install and update

Download and run `RustSpace-Setup-vX.Y.Z.exe` from [Releases](https://github.com/cutbypham/rustspace/releases/latest). The per-user installer places RustSpace in `%LOCALAPPDATA%\Programs\RustSpace`; it does not require administrator access. The installer can also create a desktop shortcut. Your settings remain in `%APPDATA%\RustSpace\config.json` when RustSpace is updated.

To update from the app, open RustSpace and choose **Check for updates**. RustSpace checks the latest stable GitHub release, downloads its matching Windows installer, and starts it. The app exits while the installer updates the installed files. Releases include a SHA-256 checksum alongside the installer.

Each `vX.Y.Z` tag starts the Windows release workflow. It builds the x64 application, packages it with Inno Setup, and publishes the installer and checksum to GitHub Releases. To build locally, build the Windows target and compile `packaging/RustSpace.iss` with Inno Setup 6.

## Build and run

Requires the Rust toolchain and Windows. From this directory:

```powershell
cargo run --release --bin rustspace
```

The embedded app, taskbar, installer, and tray icons can be regenerated with `node assets/generate_icon.js`.

The app opens as `rustspace.exe`. The background process stays in the notification area when you close the settings window, and the settings UI exits until you open it again. Choose Exit from the tray icon menu to stop RustSpace.

## License

This repository currently uses the Unlicense. This is an independent Rust implementation of the documented behavior; it does not include source code from the upstream project.
